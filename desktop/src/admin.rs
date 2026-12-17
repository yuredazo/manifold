use crate::secure::RawInput;
use crate::system;

const HELPER_FLAG: &str = "--admin-input";
const INSTALL_FLAG: &str = "--install-admin-input";
const REMOVE_FLAG: &str = "--remove-admin-input";
const TASK_NAME: &str = "Manifold admin input";

unsafe extern "C" {
    fn admin_helper_run() -> i32;
    fn admin_input_start();
    fn admin_send_input(inputs: *const RawInput, count: i32) -> i32;
}

// Windows drops input aimed at a program running as administrator unless the sender runs as administrator too. The hub
// never does; a helper started elevated at sign-in sends its mouse and keyboard input instead.
pub fn run_mode(arguments: &[String]) -> Option<i32> {
    Some(match arguments.get(1)?.as_str() {
        HELPER_FLAG => unsafe { admin_helper_run() },
        INSTALL_FLAG => install(),
        REMOVE_FLAG => remove(),
        _ => return None,
    })
}

pub fn installed() -> bool {
    system::task_starts_this_copy(TASK_NAME)
}

// Runs as administrator, in the elevated child the hub starts.
fn install() -> i32 {
    if !system::in_program_files() {
        return 2;
    }
    if !system::create_task(TASK_NAME, HELPER_FLAG, "Lets Manifold control programs that run as administrator.") {
        return 1;
    }
    system::run_task(TASK_NAME);
    0
}

pub fn remove() -> i32 {
    system::end_task(TASK_NAME);
    i32::from(!system::delete_task(TASK_NAME) && system::task_exists(TASK_NAME))
}

pub fn set_installed(on: bool) -> bool {
    system::run_elevated_and_wait(if on { INSTALL_FLAG } else { REMOVE_FLAG }) == Some(0)
}

// An update by Lostscapes ends the helper, and its task would start it again only at the next sign-in.
pub fn start() {
    std::thread::spawn(|| system::run_task(TASK_NAME));
    unsafe { admin_input_start() };
}

// False when the helper is not connected, and the caller sends the input itself.
pub fn send(inputs: &[RawInput]) -> bool {
    unsafe { admin_send_input(inputs.as_ptr(), inputs.len() as i32) != 0 }
}
