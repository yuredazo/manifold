use super::{HIDDEN_FLAG, LocalTime};
use std::ffi::c_void;
use std::net::{Ipv4Addr, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::path::PathBuf;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Networking::WinSock::{AF_INET, SO_RCVBUF, SOCKADDR_IN, SOCKET, SOL_SOCKET, setsockopt};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcess, OpenProcessToken, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

const CF_UNICODETEXT: u32 = 13;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_SHARE_READ: u32 = 0x1;

// Only administrators can change files under Program Files, so a program there can't have its exe or DLLs swapped by
// another program the user runs. The elevated helpers trust the hub only from such a place.
pub fn in_program_files() -> bool {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath};
    let Ok(exe) = std::env::current_exe() else { return false };
    let Ok(folder) = (unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KNOWN_FOLDER_FLAG(0), None) }) else { return false };
    let root = unsafe { folder.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(folder.0 as *const c_void)) };
    if root.is_empty() {
        return false;
    }
    exe.to_string_lossy().to_lowercase().starts_with(&format!("{}\\", root.to_lowercase()))
}

// Every IPv4 address of an adapter that is up, without loopback, so a VPN such as Tailscale is listed too.
pub fn local_addresses() -> Vec<Ipv4Addr> {
    let mut size = 16 * 1024u32;
    for _ in 0..3 {
        let mut buffer = vec![0u8; size as usize];
        let first = buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let status = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(first), &mut size) };
        if status == 111 {
            continue;
        }
        if status != 0 {
            return vec![];
        }
        let mut found = Vec::new();
        let mut adapter = first;
        while !adapter.is_null() {
            let current = unsafe { &*adapter };
            if current.OperStatus == IfOperStatusUp {
                let mut unicast = current.FirstUnicastAddress;
                while !unicast.is_null() {
                    let entry = unsafe { &*unicast };
                    let socket = entry.Address.lpSockaddr;
                    if !socket.is_null() && unsafe { (*socket).sa_family } == AF_INET {
                        let address = unsafe { &*(socket as *const SOCKADDR_IN) };
                        let ip = Ipv4Addr::from(u32::from_be(unsafe { address.sin_addr.S_un.S_addr }));
                        if !ip.is_loopback() && !ip.is_link_local() && !found.contains(&ip) {
                            found.push(ip);
                        }
                    }
                    unicast = entry.Next;
                }
            }
            adapter = current.Next;
        }
        return found;
    }
    vec![]
}

// A bare program name is also looked up in this app's folder, which the user can write to, and the hub may run as
// administrator, so the Windows tools it starts are named by their full path.
pub fn system_program(relative: &str) -> PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    let directory = if length > 0 && length < buffer.len() { String::from_utf16_lossy(&buffer[..length]) } else { r"C:\Windows\System32".to_string() };
    PathBuf::from(directory).join(relative)
}

pub fn local_time() -> LocalTime {
    let time = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    LocalTime {
        year: time.wYear as u32,
        month: time.wMonth as u32,
        day: time.wDay as u32,
        hour: time.wHour as u32,
        minute: time.wMinute as u32,
        second: time.wSecond as u32,
        millisecond: time.wMilliseconds as u32,
    }
}

pub fn window_alive(handle: i64) -> bool {
    unsafe { IsWindow(Some(HWND(handle as isize as *mut c_void))) }.as_bool()
}

pub fn open_url(url: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
}

// Counts every change to the clipboard, so a poll can tell a new copy from the same one without reading it.
pub fn clipboard_change() -> Option<u32> {
    Some(unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() })
}

pub fn clipboard_text(max_bytes: usize) -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = (|| {
            let memory = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
            // UTF-16 takes at most twice the bytes of UTF-8 for the same text, plus the terminator.
            if windows::Win32::System::Memory::GlobalSize(memory) > max_bytes * 2 + 2 {
                return None;
            }
            let units = GlobalLock(memory) as *const u16;
            if units.is_null() {
                return None;
            }
            let length = (0..).take_while(|&at| *units.add(at) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(units, length));
            let _ = GlobalUnlock(memory);
            Some(text)
        })();
        let _ = CloseClipboard();
        text
    }
}

pub fn copy_text(text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) {
            let target = GlobalLock(memory) as *mut u16;
            if !target.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
                let _ = GlobalUnlock(memory);
                if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))).is_err() {
                    let _ = GlobalFree(Some(HGLOBAL(memory.0)));
                }
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}

// The elevated copy's exit code. None when the prompt was refused or the copy could not be started.
pub fn run_elevated_and_wait(argument: &str) -> Option<u32> {
    let exe = HSTRING::from(std::env::current_exe().ok()?.as_os_str());
    let parameters = HSTRING::from(argument);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).ok()?;
        if info.hProcess.is_invalid() {
            return None;
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0;
        let finished = GetExitCodeProcess(info.hProcess, &mut code).is_ok();
        let _ = CloseHandle(info.hProcess);
        finished.then_some(code)
    }
}

// Starts this copy again with Explorer's rights, as from the Start menu. At sign-in Explorer may not be up yet.
pub fn start_as_user(arguments: &str) -> bool {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TokenPrimary,
    };
    use windows::Win32::System::Threading::{
        CREATE_PROCESS_LOGON_FLAGS, CreateProcessWithTokenW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    use windows::core::PWSTR;

    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(folder) = exe.parent() else { return false };
    let mut shell = unsafe { GetShellWindow() };
    for _ in 0..20 {
        if !shell.is_invalid() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        shell = unsafe { GetShellWindow() };
    }
    if shell.is_invalid() {
        return false;
    }
    let mut process_id = 0u32;
    unsafe { GetWindowThreadProcessId(shell, Some(&mut process_id)) };
    let Ok(explorer) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }) else { return false };
    let explorer = unsafe { OwnedHandle::from_raw_handle(explorer.0) };
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(HANDLE(explorer.as_raw_handle()), TOKEN_DUPLICATE, &mut token) }.is_err() {
        return false;
    }
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let mut primary = HANDLE::default();
    let access = TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
    if unsafe { DuplicateTokenEx(HANDLE(token.as_raw_handle()), access, None, SecurityImpersonation, TokenPrimary, &mut primary) }.is_err() {
        return false;
    }
    let primary = unsafe { OwnedHandle::from_raw_handle(primary.0) };
    let mut command: Vec<u16> = format!("\"{}\" {arguments}", exe.display()).encode_utf16().chain(std::iter::once(0)).collect();
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    let created = unsafe {
        CreateProcessWithTokenW(
            HANDLE(primary.as_raw_handle()),
            CREATE_PROCESS_LOGON_FLAGS(0),
            &HSTRING::from(exe.as_os_str()),
            Some(PWSTR(command.as_mut_ptr())),
            PROCESS_CREATION_FLAGS(0),
            None,
            &HSTRING::from(folder.as_os_str()),
            &startup,
            &mut started,
        )
    };
    if created.is_err() {
        return false;
    }
    unsafe {
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
    }
    true
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Manifold");

fn autostart_command() -> String {
    let exe = std::env::current_exe().map(|path| path.display().to_string()).unwrap_or_default();
    format!("\"{exe}\" {HIDDEN_FLAG}")
}

fn run_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
    let mut key = HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, access, &mut key) }.ok().ok()?;
    Some(key)
}

// Only true while the entry starts this very copy, so a hub that was moved offers to start itself again.
pub fn autostart_enabled() -> bool {
    let Some(key) = run_key(KEY_QUERY_VALUE) else { return false };
    let mut buffer = [0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    let read = unsafe { RegQueryValueExW(key, RUN_VALUE, None, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if read.is_err() {
        return false;
    }
    let text = String::from_utf16_lossy(&buffer[..(size as usize / 2)]);
    text.trim_end_matches('\0') == autostart_command()
}

pub fn set_autostart(on: bool) {
    let Some(key) = run_key(KEY_SET_VALUE) else { return };
    unsafe {
        if on {
            let units: Vec<u16> = autostart_command().encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(units.as_ptr() as *const u8, units.len() * 2);
            let _ = RegSetValueExW(key, RUN_VALUE, None, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(key, RUN_VALUE);
        }
        let _ = RegCloseKey(key);
    }
}

fn schtasks(arguments: &[&str]) -> Option<String> {
    let output = Command::new(system_program("schtasks.exe")).args(arguments).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn task_starts_this_copy(name: &str) -> bool {
    let exe = std::env::current_exe().map(|path| path.display().to_string()).unwrap_or_default();
    schtasks(&["/Query", "/TN", name, "/XML"]).is_some_and(|xml| xml.contains(&escape_xml(&exe)))
}

pub fn task_exists(name: &str) -> bool {
    schtasks(&["/Query", "/TN", name]).is_some()
}

pub fn delete_task(name: &str) -> bool {
    schtasks(&["/Delete", "/F", "/TN", name]).is_some()
}

pub fn run_task(name: &str) {
    let _ = schtasks(&["/Run", "/TN", name]);
}

pub fn end_task(name: &str) {
    let _ = schtasks(&["/End", "/TN", name]);
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// Runs at sign-in for this user only, with the highest rights the user has, with no time limit and at normal priority:
// Task Scheduler's defaults would stop the program after three days and run it below normal priority.
pub fn create_task(name: &str, arguments: &str, description: &str) -> bool {
    use std::io::{Read, Write};
    use std::os::windows::fs::OpenOptionsExt;

    let Ok(exe) = std::env::current_exe() else { return false };
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>{description}</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{arguments}</Arguments></Exec></Actions>
</Task>
"#,
        description = escape_xml(description),
        user = escape_xml(&user),
        exe = escape_xml(&exe.display().to_string()),
        arguments = escape_xml(arguments),
    );
    // schtasks reads a task file as UTF-16 with a byte order mark.
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    // The temp folder belongs to the user, and schtasks reads the file as administrator. It is held shut to writers
    // while schtasks runs, and checked after the reopen, which other programs could have raced.
    let path = std::env::temp_dir().join(format!("manifold-task-{}.xml", std::process::id()));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut file| file.write_all(&bytes)).is_ok();
    let held = written.then(|| std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&path).ok()).flatten();
    let created = held.is_some_and(|mut file| {
        let mut back = Vec::new();
        file.read_to_end(&mut back).is_ok() && back == bytes && schtasks(&["/Create", "/F", "/TN", name, "/XML", &path.display().to_string()]).is_some()
    });
    let _ = std::fs::remove_file(&path);
    created
}

struct Internet(*mut c_void);

impl Drop for Internet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

// A GET over HTTPS through WinHTTP, which Windows already has, so the hub carries no TLS library of its own.
pub fn https_get(host: &str, path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    unsafe {
        let session = Internet(WinHttpOpen(w!("Manifold"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err("Windows could not start a web request".into());
        }
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 20_000, 20_000);
        let connection = Internet(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if connection.0.is_null() {
            return Err(format!("could not reach {host}"));
        }
        let accept = [w!("*/*"), PCWSTR::null()];
        let request = Internet(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            accept.as_ptr(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(format!("could not reach {host}"));
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|_| format!("could not reach {host}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| format!("{host} did not answer"))?;
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(|_| format!("{host} sent no status"))?;
        if status != 200 {
            return Err(format!("{host} answered {status}"));
        }
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 16 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read).map_err(|_| format!("{host} stopped answering"))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > max_bytes {
                return Err(format!("{host} sent more than expected"));
            }
        }
        Ok(body)
    }
}

const RECEIVE_BUFFER_BYTES: i32 = 4 * 1024 * 1024;

// A keyframe arrives as hundreds of packets at once, and the default holds about 50. Windows silently drops the rest, sound included.
pub fn widen_receive_buffer(socket: &UdpSocket) {
    unsafe { setsockopt(SOCKET(socket.as_raw_socket() as usize), SOL_SOCKET, SO_RCVBUF, Some(&RECEIVE_BUFFER_BYTES.to_ne_bytes())) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_keyframe_waits_in_the_receive_buffer() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        widen_receive_buffer(&receiver);
        receiver.set_read_timeout(Some(std::time::Duration::from_millis(200))).unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..1_000 {
            sender.send_to(&[0; 1_200], receiver.local_addr().unwrap()).unwrap();
        }
        let mut buffer = [0; 2_048];
        assert_eq!((0..1_000).filter(|_| receiver.recv_from(&mut buffer).is_ok()).count(), 1_000);
    }
}
