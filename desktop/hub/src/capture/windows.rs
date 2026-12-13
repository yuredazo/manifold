use super::{Captured, ShareKind, Shareable, StartRequest, emit};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null_mut;
use std::time::Duration;
use ::windows::Win32::Foundation::HMODULE;
use ::windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use ::windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device};
use ::windows::core::Interface;

// The same bit as kLanternTag in bridge.cpp, which sends these handles to the Lantern capturer.
const LANTERN_TAG: i64 = 1 << 59;
const SIZE_TRIES: u32 = 4;

#[repr(C)]
struct RawEntry {
    handle: i64,
    title: *const c_char,
    process: *const c_char,
    window_class: *const c_char,
    device: *const c_char,
    width: i32,
    height: i32,
    primary: i32,
}

#[repr(C)]
struct RawStart {
    handle: i64,
    width: i32,
    height: i32,
    bitrate_kbps: i32,
    audio: i32,
    picture: i32,
    cursor: i32,
    client_only: i32,
    alpha: i32,
    fps: i32,
    device: *const c_char,
}

type EntrySink = extern "C" fn(*mut c_void, *const RawEntry);

#[repr(C)]
struct LanternCalls {
    open: extern "C" fn(*const c_char, *mut c_void) -> *mut c_void,
    frame: extern "C" fn(*mut c_void, *mut *mut c_void, *mut i32, *mut i32) -> i32,
    close: extern "C" fn(*mut c_void),
}

unsafe extern "C" {
    fn capture_set_sinks(
        video: extern "C" fn(i64, i64, i32, *const u8, usize),
        audio: extern "C" fn(i64, i64, *const u8, usize),
        closed: extern "C" fn(i64),
    );
    fn capture_set_lantern(calls: LanternCalls);
    fn capture_list_windows(sink: EntrySink, context: *mut c_void);
    fn capture_list_displays(sink: EntrySink, context: *mut c_void);
    fn capture_list_cameras(sink: EntrySink, context: *mut c_void);
    fn capture_list_spouts(sink: EntrySink, context: *mut c_void);
    fn capture_start(request: *const RawStart) -> i32;
    fn capture_stop(handle: i64);
    fn capture_bitrate(handle: i64, kbps: i32);
    fn capture_keyframe(handle: i64);
}

extern "C" fn on_video(handle: i64, timestamp: i64, keyframe: i32, data: *const u8, size: usize) {
    let data = unsafe { std::slice::from_raw_parts(data, size) }.to_vec();
    emit(Captured::Video { handle, timestamp, keyframe: keyframe != 0, data });
}

extern "C" fn on_audio(handle: i64, timestamp: i64, data: *const u8, size: usize) {
    let data = unsafe { std::slice::from_raw_parts(data, size) }.to_vec();
    emit(Captured::Audio { handle, timestamp, data });
}

extern "C" fn on_closed(handle: i64) {
    emit(Captured::Closed(handle));
}

extern "C" fn lantern_open(name: *const c_char, device: *mut c_void) -> *mut c_void {
    let Some(device) = (unsafe { ID3D11Device::from_raw_borrowed(&device) }) else { return null_mut() };
    match lantern::Receiver::open(&text(name), device) {
        Ok(receiver) => Box::into_raw(Box::new(receiver)).cast(),
        Err(_) => null_mut(),
    }
}

extern "C" fn lantern_frame(receiver: *mut c_void, texture: *mut *mut c_void, width: *mut i32, height: *mut i32) -> i32 {
    let receiver = unsafe { &mut *receiver.cast::<lantern::Receiver>() };
    match receiver.frame() {
        Ok(Some(frame)) => {
            unsafe {
                *texture = frame.texture.as_raw();
                *width = frame.width as i32;
                *height = frame.height as i32;
            }
            1
        }
        Ok(None) => 0,
        Err(_) => -1,
    }
}

extern "C" fn lantern_close(receiver: *mut c_void) {
    drop(unsafe { Box::from_raw(receiver.cast::<lantern::Receiver>()) });
}

fn gpu_device() -> Option<ID3D11Device> {
    let mut device = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    }
    .ok()?;
    device
}

// Lantern lists names only; a receiver learns the size from the shared textures once a finished frame is there.
fn read_lantern_size(name: &str, device: &ID3D11Device) -> Option<(i32, i32)> {
    let mut receiver = lantern::Receiver::open(name, device).ok()?;
    for _ in 0..SIZE_TRIES {
        if let Ok(Some(frame)) = receiver.frame() {
            return Some((frame.width as i32, frame.height as i32));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn fnv1a(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(16_777_619))
}

fn text(pointer: *const c_char) -> String {
    if pointer.is_null() { String::new() } else { unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned() }
}

struct Collecting {
    kind: ShareKind,
    found: Vec<Shareable>,
}

extern "C" fn collect(context: *mut c_void, entry: *const RawEntry) {
    let collecting = unsafe { &mut *(context as *mut Collecting) };
    let entry = unsafe { &*entry };
    collecting.found.push(Shareable {
        handle: entry.handle,
        title: text(entry.title),
        process: text(entry.process),
        window_class: text(entry.window_class),
        width: entry.width,
        height: entry.height,
        kind: collecting.kind,
        primary: entry.primary != 0,
        device: text(entry.device),
    });
}

pub struct Backend {
    lantern_device: Option<ID3D11Device>,
    lantern_sizes: HashMap<String, (i32, i32)>,
}

impl Backend {
    pub fn new() -> Self {
        unsafe {
            let _ = ::windows::Win32::System::Com::CoInitializeEx(None, ::windows::Win32::System::Com::COINIT_MULTITHREADED);
            capture_set_sinks(on_video, on_audio, on_closed);
            capture_set_lantern(LanternCalls { open: lantern_open, frame: lantern_frame, close: lantern_close });
        }
        Self { lantern_device: None, lantern_sizes: HashMap::new() }
    }

    fn lantern_senders(&mut self) -> Vec<Shareable> {
        let names = lantern::senders().unwrap_or_default();
        self.lantern_sizes.retain(|name, _| names.contains(name));
        names
            .into_iter()
            .map(|name| {
                let (width, height) = self.lantern_size(&name).unwrap_or((0, 0));
                Shareable {
                    handle: LANTERN_TAG | i64::from(fnv1a(&name)),
                    title: name,
                    process: String::new(),
                    window_class: String::new(),
                    width,
                    height,
                    kind: ShareKind::Lantern,
                    primary: false,
                    device: String::new(),
                }
            })
            .collect()
    }

    // Read once per sender, since opening one makes Direct3D devices and the shares are checked every two seconds.
    fn lantern_size(&mut self, name: &str) -> Option<(i32, i32)> {
        if let Some(size) = self.lantern_sizes.get(name) {
            return Some(*size);
        }
        if self.lantern_device.is_none() {
            self.lantern_device = gpu_device();
        }
        let size = read_lantern_size(name, self.lantern_device.as_ref()?)?;
        self.lantern_sizes.insert(name.to_string(), size);
        Some(size)
    }

    pub fn list(&mut self, kind: ShareKind) -> Vec<Shareable> {
        if kind == ShareKind::Lantern {
            return self.lantern_senders();
        }
        let mut collecting = Collecting { kind, found: Vec::new() };
        let context = &mut collecting as *mut Collecting as *mut c_void;
        unsafe {
            match kind {
                ShareKind::Window => capture_list_windows(collect, context),
                ShareKind::Display => capture_list_displays(collect, context),
                ShareKind::Camera => capture_list_cameras(collect, context),
                ShareKind::Spout => capture_list_spouts(collect, context),
                ShareKind::Lantern => {}
            }
        }
        collecting.found
    }

    pub fn start(&mut self, request: &StartRequest) -> bool {
        let device = CString::new(request.device.replace('\0', "")).unwrap_or_default();
        let raw = RawStart {
            handle: request.handle,
            width: request.width,
            height: request.height,
            bitrate_kbps: request.bitrate_kbps,
            audio: request.audio as i32,
            picture: request.picture as i32,
            cursor: request.cursor as i32,
            client_only: request.client_only as i32,
            alpha: request.alpha as i32,
            fps: request.fps,
            device: device.as_ptr(),
        };
        unsafe { capture_start(&raw) != 0 }
    }

    pub fn stop(&mut self, handle: i64) {
        unsafe { capture_stop(handle) }
    }

    pub fn bitrate(&mut self, handle: i64, kbps: i32) {
        unsafe { capture_bitrate(handle, kbps) }
    }

    pub fn keyframe(&mut self, handle: i64) {
        unsafe { capture_keyframe(handle) }
    }
}
