use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::HSTRING;

// Lostscapes looks for this lock to tell whether Manifold runs before it installs an update.
const LOCK: &str = r"Local\dev.mkzk.Manifold.instance";
const WAKE: &str = r"Local\dev.mkzk.Manifold.wake";

pub struct Instance {
    lock: HANDLE,
    wake: HANDLE,
}

// Safety: kernel handles are not tied to the thread that opened them.
unsafe impl Send for Instance {}

impl Instance {
    pub fn acquire() -> Option<Self> {
        Self::acquire_named(LOCK, WAKE)
    }

    fn acquire_named(lock: &str, wake: &str) -> Option<Self> {
        let (lock_name, wake_name) = (HSTRING::from(lock), HSTRING::from(wake));
        unsafe {
            let lock = CreateMutexW(None, false, &lock_name).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(lock);
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                if let Ok(event) = CreateEventW(None, false, false, &wake_name) {
                    let _ = SetEvent(event);
                    let _ = CloseHandle(event);
                }
                return None;
            }
            let Ok(wake) = CreateEventW(None, false, false, &wake_name) else {
                let _ = CloseHandle(lock);
                return None;
            };
            Some(Self { lock, wake })
        }
    }

    pub fn on_wake(self, show: impl Fn() + Send + 'static) {
        let _ = std::thread::Builder::new().name("wake".into()).spawn(move || {
            while self.wait(INFINITE) {
                show();
            }
        });
    }

    fn wait(&self, milliseconds: u32) -> bool {
        unsafe { WaitForSingleObject(self.wake, milliseconds) == WAIT_OBJECT_0 }
    }

}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.wake);
            let _ = CloseHandle(self.lock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Instance;

    #[test]
    fn a_second_copy_is_refused_and_wakes_the_first() {
        let suffix = std::process::id();
        let (lock, wake) = (format!(r"Local\dev.mkzk.Manifold.test.lock.{suffix}"), format!(r"Local\dev.mkzk.Manifold.test.wake.{suffix}"));
        let first = Instance::acquire_named(&lock, &wake).expect("first copy");
        assert!(!first.wait(0));
        assert!(Instance::acquire_named(&lock, &wake).is_none());
        assert!(first.wait(0));
        drop(first);
        assert!(Instance::acquire_named(&lock, &wake).is_some());
    }
}
