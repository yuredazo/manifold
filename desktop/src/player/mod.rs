mod decoder;
mod render;
mod speaker;

use crate::hub::Input;
use decoder::{Decoder, Picture};
use render::Renderer;
use speaker::{AacDecoder, HoleFiller, Speaker};
use std::cell::Cell;
use std::sync::Once;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, GetMonitorInfoW, GetStockObject, HBRUSH, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ValidateRect,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F11};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("ManifoldViewer");
const MAX_WIDTH: f64 = 960.0;
const MAX_HEIGHT: f64 = 720.0;

pub enum PlayerInput {
    Video { data: Vec<u8>, keyframe: bool },
    Audio { timestamp: i32, frame: Vec<u8> },
    Alpha(bool),
    Retitle(String),
    Resumed,
    Close,
}

pub struct PlayerConfig {
    pub stream_id: u16,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub sound_only: bool,
    pub with_audio: bool,
    pub audio_buffer_ms: usize,
    pub hidden_from_capture: bool,
}

struct Wake(HANDLE);

unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

impl Drop for Wake {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub struct PlayerHandle {
    inputs: Sender<PlayerInput>,
    wake: std::sync::Arc<Wake>,
}

impl PlayerHandle {
    #[cfg(test)]
    pub fn unattached() -> Self {
        Self { inputs: channel().0, wake: std::sync::Arc::new(Wake(HANDLE::default())) }
    }

    pub fn send(&self, input: PlayerInput) {
        if self.inputs.send(input).is_ok() {
            unsafe {
                let _ = SetEvent(self.wake.0);
            }
        }
    }
}

impl Drop for PlayerHandle {
    fn drop(&mut self) {
        self.send(PlayerInput::Close);
    }
}

pub fn spawn(config: PlayerConfig, events: Sender<Input>) -> PlayerHandle {
    let (inputs, receiver) = channel();
    let wake = std::sync::Arc::new(Wake(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default()));
    let waker = wake.clone();
    let _ = std::thread::Builder::new().name(format!("player {}", config.stream_id)).spawn(move || {
        let stream_id = config.stream_id;
        if let Err(error) = run(config, receiver, &waker) {
            eprintln!("player: {error}");
        }
        let _ = events.send(Input::PlayerClosed(stream_id));
    });
    PlayerHandle { inputs, wake }
}

thread_local! {
    static CLOSED: Cell<bool> = const { Cell::new(false) };
    static RESIZED: Cell<bool> = const { Cell::new(false) };
    static EXPOSED: Cell<bool> = const { Cell::new(false) };
    static WINDOWED: Cell<Option<WINDOWPLACEMENT>> = const { Cell::new(None) };
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_CLOSE => {
            CLOSED.set(true);
            LRESULT(0)
        }
        WM_SIZE => {
            RESIZED.set(true);
            LRESULT(0)
        }
        WM_PAINT => {
            unsafe {
                let _ = ValidateRect(Some(window), None);
            }
            EXPOSED.set(true);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_KEYDOWN if wparam.0 == VK_F11.0 as usize => {
            // Bit 30 is set while the key is held down, and a held F11 would flicker.
            if lparam.0 & (1 << 30) == 0 {
                set_fullscreen(window, WINDOWED.get().is_none());
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            set_fullscreen(window, false);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn monitor_of(window: HWND) -> Option<MONITORINFO> {
    let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut monitor) }.as_bool().then_some(monitor)
}

fn set_fullscreen(window: HWND, on: bool) {
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) };
    let frame = WS_OVERLAPPEDWINDOW.0 as isize;
    if on {
        let mut placement = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let Some(screen) = monitor_of(window).map(|monitor| monitor.rcMonitor) else { return };
        if WINDOWED.get().is_some() || unsafe { GetWindowPlacement(window, &mut placement) }.is_err() {
            return;
        }
        WINDOWED.set(Some(placement));
        unsafe {
            SetWindowLongPtrW(window, GWL_STYLE, style & !frame);
            let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
            let _ = SetWindowPos(window, Some(HWND_TOP), screen.left, screen.top, width, height, SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
    } else if let Some(placement) = WINDOWED.take() {
        unsafe {
            SetWindowLongPtrW(window, GWL_STYLE, style | frame);
            let _ = SetWindowPlacement(window, &placement);
            let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
    }
}

// Swaps the window's sides around its centre, smaller if the screen is too short for it. False while it fills the screen
// or is minimized, so it is tried again once it is a window.
fn turn_window(window: HWND) -> bool {
    if WINDOWED.get().is_some() || unsafe { IsZoomed(window).as_bool() || IsIconic(window).as_bool() } {
        return false;
    }
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    let Some(work) = monitor_of(window).map(|monitor| monitor.rcWork) else { return false };
    if unsafe { GetWindowRect(window, &mut outer).is_err() || GetClientRect(window, &mut inner).is_err() } {
        return false;
    }
    let turned = turned_rect(outer, (inner.right, inner.bottom), work);
    unsafe { SetWindowPos(window, None, turned.left, turned.top, turned.right - turned.left, turned.bottom - turned.top, SWP_NOZORDER | SWP_NOACTIVATE) }.is_ok()
}

fn turned_rect(outer: RECT, inner: (i32, i32), work: RECT) -> RECT {
    let border = (outer.right - outer.left - inner.0, outer.bottom - outer.top - inner.1);
    let room = (work.right - work.left - border.0, work.bottom - work.top - border.1);
    let scale = (room.0 as f64 / inner.1.max(1) as f64).min(room.1 as f64 / inner.0.max(1) as f64).min(1.0);
    let (width, height) = ((inner.1 as f64 * scale) as i32 + border.0, (inner.0 as f64 * scale) as i32 + border.1);
    let left = ((outer.left + outer.right - width) / 2).min(work.right - width).max(work.left);
    let top = ((outer.top + outer.bottom - height) / 2).min(work.bottom - height).max(work.top);
    RECT { left, top, right: left + width, bottom: top + height }
}

fn open_window(config: &PlayerConfig) -> windows::core::Result<HWND> {
    static REGISTER: Once = Once::new();
    let instance = unsafe { GetModuleHandleW(None)? };
    REGISTER.call_once(|| unsafe {
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
    });
    let dpi = unsafe { GetDpiForSystem() } as f64 / 96.0;
    let fit = (MAX_WIDTH / config.width as f64).min(MAX_HEIGHT / config.height as f64).min(1.0);
    let mut frame = RECT { left: 0, top: 0, right: (config.width as f64 * fit * dpi) as i32, bottom: (config.height as f64 * fit * dpi) as i32 };
    unsafe { AdjustWindowRectEx(&mut frame, WS_OVERLAPPEDWINDOW, false, WINDOW_EX_STYLE(0))? };
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            &HSTRING::from(config.title.as_str()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            frame.right - frame.left,
            frame.bottom - frame.top,
            None,
            None,
            Some(instance.into()),
            None,
        )?
    };
    unsafe {
        // Only a preview of this PC's own share: it may show the display it sits on, and other players stay capturable by OBS and the like.
        if config.hidden_from_capture {
            let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
        }
        let _ = ShowWindow(window, SW_SHOWNORMAL);
    }
    Ok(window)
}

struct Screen {
    decoder: Decoder,
    renderer: Renderer,
    window: HWND,
    // Pictures before the first keyframe cannot be decoded, and one after an error waits for the next.
    waiting_for_keyframe: bool,
    window_wide: bool,
    picture_wide: bool,
}

fn run(config: PlayerConfig, inputs: Receiver<PlayerInput>, wake: &Wake) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut picture = if config.sound_only {
        None
    } else {
        let window = open_window(&config)?;
        let renderer = Renderer::new(window, config.alpha)?;
        let decoder = Decoder::new(Some(&renderer.device)).or_else(|_| Decoder::new(None))?;
        let wide = config.width >= config.height;
        Some(Screen { decoder, renderer, window, waiting_for_keyframe: true, window_wide: wide, picture_wide: wide })
    };
    let speaker = config.with_audio.then(|| Speaker::new(config.audio_buffer_ms));
    let mut sound = if config.with_audio { AacDecoder::new().ok() } else { None };
    let mut holes = HoleFiller::default();
    let mut decoded: Vec<Picture> = Vec::new();
    let mut pcm: Vec<i16> = Vec::new();
    loop {
        unsafe { MsgWaitForMultipleObjects(Some(&[wake.0]), false, INFINITE, QS_ALLINPUT) };
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if CLOSED.get() {
            break;
        }
        loop {
            match inputs.try_recv() {
                Ok(PlayerInput::Video { data, keyframe }) => {
                    let Some(shown) = picture.as_mut() else { continue };
                    if shown.waiting_for_keyframe && !keyframe {
                        continue;
                    }
                    shown.waiting_for_keyframe = false;
                    if shown.decoder.decode(&data, keyframe, &mut decoded).is_err() {
                        shown.waiting_for_keyframe = true;
                    }
                }
                Ok(PlayerInput::Audio { timestamp, frame }) => {
                    if let (Some(decoder), Some(speaker)) = (sound.as_mut(), speaker.as_ref()) {
                        pcm.clear();
                        if let Ok(Some(timestamp)) = decoder.decode(timestamp, &frame, &mut pcm) {
                            holes.fill(timestamp, &mut pcm);
                            speaker.push(&pcm);
                        }
                    }
                }
                Ok(PlayerInput::Alpha(alpha)) => {
                    if let Some(shown) = picture.as_mut() {
                        shown.renderer.stacked = alpha;
                        shown.waiting_for_keyframe = true;
                        decoded.clear();
                    }
                }
                Ok(PlayerInput::Retitle(title)) => {
                    if let Some(shown) = &picture {
                        unsafe {
                            let _ = SetWindowTextW(shown.window, &HSTRING::from(title.as_str()));
                        }
                    }
                }
                Ok(PlayerInput::Resumed) => {
                    if let Some(speaker) = &speaker {
                        speaker.clear();
                        holes = HoleFiller::default();
                    }
                }
                Ok(PlayerInput::Close) | Err(TryRecvError::Disconnected) => {
                    CLOSED.set(true);
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        if CLOSED.get() {
            break;
        }
        let Some(shown) = picture.as_mut() else { continue };
        let mut redraw = EXPOSED.replace(false);
        if RESIZED.replace(false) {
            let _ = shown.renderer.resize();
            redraw = true;
        }
        // Only the newest picture is drawn, so a burst after a stall does not pile up behind the display's refresh.
        if let Some(latest) = decoded.pop() {
            decoded.clear();
            if shown.renderer.upload(&latest).is_ok() {
                redraw = true;
                if let Some((width, height)) = shown.renderer.picture_size().filter(|(width, height)| width != height) {
                    shown.picture_wide = width > height;
                }
            }
        }
        if shown.picture_wide != shown.window_wide && turn_window(shown.window) {
            shown.window_wide = shown.picture_wide;
        }
        if redraw {
            let _ = shown.renderer.draw();
        }
    }
    if let Some(shown) = picture {
        unsafe {
            let _ = DestroyWindow(shown.window);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn a_turned_window_swaps_its_sides_around_its_centre() {
        let outer = RECT { left: 700, top: 100, right: 1116, bottom: 859 };
        let turned = turned_rect(outer, (400, 720), WORK);
        assert_eq!((turned.right - turned.left - 16, turned.bottom - turned.top - 39), (720, 400));
        assert_eq!((turned.left + turned.right) / 2, (outer.left + outer.right) / 2);
    }

    #[test]
    fn a_turned_window_stays_inside_the_screen() {
        let outer = RECT { left: 0, top: 200, right: 1616, bottom: 1139 };
        let turned = turned_rect(outer, (1600, 900), WORK);
        assert!(turned.left >= WORK.left && turned.top >= WORK.top && turned.right <= WORK.right && turned.bottom <= WORK.bottom);
        let (width, height) = ((turned.right - turned.left - 16) as f64, (turned.bottom - turned.top - 39) as f64);
        assert!((width / height - 9.0 / 16.0).abs() < 0.01);
    }
}
