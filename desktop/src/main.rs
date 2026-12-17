#![windows_subsystem = "windows"]

mod admin;
mod capture;
mod discovery;
mod hub;
mod instance;
mod placement;
mod player;
mod remote;
mod secure;
mod sharing;
mod store;
mod system;
mod tray;
mod view;
mod watching;

use hub::{Command, Hub, Input};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{ICON_BIG, ICON_SMALL, LoadIconW, SendMessageW, WM_SETICON};
use windows::core::PCWSTR;

// Lostscapes runs this as administrator before it deletes the files; the manifest's "cleanup" tells it the hub can.
const UNINSTALL_FLAG: &str = "--uninstall";

// A hub started hidden has no window to bring back but the tray icon, so it always has one.
static STARTED_HIDDEN: AtomicBool = AtomicBool::new(false);

// iced reports a window by winit's id, which on Windows is the window handle.
pub fn set_window_icon(raw: u64) {
    let window = HWND(raw as usize as *mut _);
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        if let Ok(icon) = LoadIconW(Some(instance.into()), PCWSTR(1 as _)) {
            SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icon.0 as isize)));
            SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize)));
        }
    }
}

fn run(hidden: bool, instance: instance::Instance) {
    // wgpu otherwise loads the Vulkan driver beside Direct3D 12, about 90 MB more for the same window.
    // Set before any other thread starts, which is what makes set_var sound.
    if std::env::var_os("WGPU_BACKEND").is_none() {
        unsafe { std::env::set_var("WGPU_BACKEND", "dx12") };
    }
    let (out, inputs) = channel();
    let (events, received) = iced::futures::channel::mpsc::unbounded();
    let publish = events.clone();
    let hub = Hub::new(store::Storage::open(), out.clone(), inputs, move |snapshot| {
        tray::sync(snapshot.close_to_tray || STARTED_HIDDEN.load(Ordering::Relaxed), snapshot.paused);
        let _ = publish.unbounded_send(view::Event::Snapshot(std::sync::Arc::new(snapshot)));
    });
    let network = std::thread::Builder::new().name("network".into()).spawn(move || hub.run()).expect("network thread");
    let woken = events.clone();
    instance.on_wake(move || {
        let _ = woken.unbounded_send(view::Event::Show);
    });
    let (show, exit, pause) = (events.clone(), events, out.clone());
    tray::start(tray::Actions {
        show: Box::new(move || {
            let _ = show.unbounded_send(view::Event::Show);
        }),
        pause: Box::new(move |paused| {
            let _ = pause.send(Input::Command(Command::Pause(paused)));
        }),
        exit: Box::new(move || {
            let _ = exit.unbounded_send(view::Event::Quit);
        }),
    });
    tray::sync(hidden, false);
    let _ = view::run(hidden, out.clone(), received);
    let _ = out.send(Input::Command(Command::Quit));
    let _ = network.join();
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    if let Some(code) = secure::run_mode(&arguments).or_else(|| admin::run_mode(&arguments)) {
        std::process::exit(code);
    }
    if arguments.get(1).is_some_and(|flag| flag == UNINSTALL_FLAG) {
        let (input, desktop) = (admin::remove(), secure::remove());
        std::process::exit(if input != 0 { input } else { desktop });
    }
    let hidden = arguments.iter().any(|arg| arg == system::HIDDEN_FLAG);
    // The hub itself never runs elevated; elevated work lives in the admin input helper and the secure desktop service.
    if system::is_elevated() && system::start_as_user(if hidden { system::HIDDEN_FLAG } else { "" }) {
        return;
    }
    // Two hubs would fight over the UDP port and the identity file, so a second launch only brings up the first.
    let Some(instance) = instance::Instance::acquire() else { return };
    STARTED_HIDDEN.store(hidden, Ordering::Relaxed);
    run(hidden, instance);
}
