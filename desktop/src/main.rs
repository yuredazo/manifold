#![windows_subsystem = "windows"]

mod admin;
mod capture;
mod discovery;
mod hub;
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
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{ICON_BIG, ICON_SMALL, LoadIconW, SendMessageW, WM_SETICON};
use windows::core::{PCWSTR, w};

// A hub started hidden has no window to bring back but the tray icon, so it always has one.
static STARTED_HIDDEN: AtomicBool = AtomicBool::new(false);
const OLD_TASK: &str = "Manifold";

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

// Earlier versions could run the whole hub as administrator, started at sign-in by a task. A hub started with those
// rights moves that setup over once and starts again with Explorer's, so the hub itself never runs elevated.
fn leave_elevation(hidden: bool) -> bool {
    if system::task_exists(OLD_TASK) && system::delete_task(OLD_TASK) {
        system::set_autostart(true);
    }
    if store::take_run_as_admin(&store::Storage::open()) {
        admin::install();
    }
    system::start_as_user(if hidden { system::HIDDEN_FLAG } else { "" })
}

fn run(hidden: bool) {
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
    let hidden = arguments.iter().any(|arg| arg == system::HIDDEN_FLAG);
    if system::is_elevated() && leave_elevation(hidden) {
        return;
    }
    // Two hubs would fight over the UDP port and the identity file, so a second launch only brings up the first.
    // The handle stays open for the life of the process.
    let _single = unsafe { CreateMutexW(None, true, w!("Local\\dev.mkzk.manifold.hub")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        tray::show_running_hub();
        return;
    }
    STARTED_HIDDEN.store(hidden, Ordering::Relaxed);
    run(hidden);
}
