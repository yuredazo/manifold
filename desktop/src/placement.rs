use crate::store::Storage;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos};

const FILE: &str = "window.position";

fn parse(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.trim().split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

// The title bar has to be on a monitor, or the window could not be dragged back after one was unplugged.
fn reachable((x, y): (i32, i32)) -> bool {
    !unsafe { MonitorFromPoint(POINT { x: x.saturating_add(60), y: y.saturating_add(20) }, MONITOR_DEFAULTTONULL) }.is_invalid()
}

// Read and set in screen pixels, since iced's scaled ones differ between monitors with different scaling.
pub fn restore(window: u64) {
    let Some((x, y)) = Storage::open().read(FILE).as_deref().and_then(parse).filter(|at| reachable(*at)) else { return };
    let _ = unsafe { SetWindowPos(HWND(window as usize as *mut _), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub fn save(window: u64) {
    let window = HWND(window as usize as *mut _);
    let mut place = RECT::default();
    if unsafe { IsIconic(window).as_bool() || GetWindowRect(window, &mut place).is_err() } || !reachable((place.left, place.top)) {
        return;
    }
    Storage::open().write(FILE, &format!("{} {}", place.left, place.top));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_survives_saving_and_a_broken_one_is_ignored() {
        assert_eq!(parse("-1200 40"), Some((-1200, 40)));
        for text in ["", "12", "a b", "1.5 2", "1 2 3"] {
            assert_eq!(parse(text), None, "'{text}'");
        }
    }

    #[test]
    fn a_window_off_every_monitor_is_not_reachable() {
        assert!(!reachable((1_000_000, 1_000_000)));
        assert!(!reachable((i32::MAX, i32::MAX)));
    }
}
