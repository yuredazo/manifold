#include <aclapi.h>
#include <sddl.h>
#include <windows.h>

#include <cstdint>
#include <mutex>
#include <string>
#include <thread>

#include "secure_link.h"

using namespace secure_link;

namespace {

constexpr DWORD kRetryMs = 2000;
constexpr DWORD kMouseFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_LEFTUP | MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_RIGHTUP |
                              MOUSEEVENTF_MIDDLEDOWN | MOUSEEVENTF_MIDDLEUP | MOUSEEVENTF_XDOWN | MOUSEEVENTF_XUP | MOUSEEVENTF_WHEEL |
                              MOUSEEVENTF_HWHEEL | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
constexpr DWORD kKeyFlags = KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP | KEYEVENTF_SCANCODE | KEYEVENTF_UNICODE;

DWORD OwnSession() {
  DWORD session = 0;
  ProcessIdToSessionId(GetCurrentProcessId(), &session);
  return session;
}

std::wstring PipeName(DWORD session) { return L"\\\\.\\pipe\\manifold-admin-input-" + std::to_wstring(session); }

std::wstring OwnUserSid() {
  HANDLE token = nullptr;
  if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return {};
  std::wstring sid;
  BYTE buffer[256];
  DWORD size = 0;
  if (GetTokenInformation(token, TokenUser, buffer, sizeof(buffer), &size)) {
    LPWSTR text = nullptr;
    if (ConvertSidToStringSidW(reinterpret_cast<TOKEN_USER*>(buffer)->User.Sid, &text)) {
      sid = text;
      LocalFree(text);
    }
  }
  CloseHandle(token);
  return sid;
}

std::wstring ImagePath(HANDLE process) {
  wchar_t path[MAX_PATH * 2]{};
  DWORD length = MAX_PATH * 2;
  return QueryFullProcessImageNameW(process, 0, path, &length) ? std::wstring(path, length) : std::wstring();
}

// Administrators own the pipe, which only an elevated process can arrange, and its medium label lets the hub, which runs
// without elevation, write to it. The user gets read and write-data rights but not the right to add pipe instances.
HANDLE CreatePipe(DWORD session, const std::wstring& user) {
  const std::wstring sddl = L"O:BAD:P(A;;GA;;;BA)(A;;0x0012008b;;;" + user + L")S:(ML;;NW;;;ME)";
  PSECURITY_DESCRIPTOR descriptor = nullptr;
  if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.c_str(), SDDL_REVISION_1, &descriptor, nullptr)) return INVALID_HANDLE_VALUE;
  SECURITY_ATTRIBUTES attributes{sizeof(attributes), descriptor, FALSE};
  HANDLE pipe = CreateNamedPipeW(PipeName(session).c_str(), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                                 PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, kPipeBuffer, kPipeBuffer, 0,
                                 &attributes);
  LocalFree(descriptor);
  return pipe;
}

bool WaitForClient(HANDLE pipe) {
  OVERLAPPED overlapped{};
  overlapped.hEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
  if (!overlapped.hEvent) return false;
  DWORD done = 0;
  const bool connected = ConnectNamedPipe(pipe, &overlapped) || GetLastError() == ERROR_PIPE_CONNECTED ||
                         (GetLastError() == ERROR_IO_PENDING && GetOverlappedResult(pipe, &overlapped, &done, TRUE));
  CloseHandle(overlapped.hEvent);
  return connected;
}

bool FromThisProgram(HANDLE pipe, DWORD session) {
  ULONG client_session = 0;
  ULONG process_id = 0;
  if (!GetNamedPipeClientSessionId(pipe, &client_session) || client_session != session || !GetNamedPipeClientProcessId(pipe, &process_id)) return false;
  HANDLE client = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, process_id);
  if (!client) return false;
  const std::wstring theirs = ImagePath(client);
  CloseHandle(client);
  const std::wstring ours = ImagePath(GetCurrentProcess());
  return !ours.empty() && CompareStringOrdinal(theirs.c_str(), -1, ours.c_str(), -1, TRUE) == CSTR_EQUAL;
}

void Inject(const Input& input) {
  INPUT entry{};
  if (input.type == INPUT_MOUSE) {
    entry.type = INPUT_MOUSE;
    entry.mi.dx = input.dx;
    entry.mi.dy = input.dy;
    entry.mi.mouseData = input.data;
    entry.mi.dwFlags = input.flags & kMouseFlags;
  } else if (input.type == INPUT_KEYBOARD) {
    entry.type = INPUT_KEYBOARD;
    entry.ki.wScan = input.scan;
    entry.ki.dwFlags = input.flags & kKeyFlags;
  } else {
    return;
  }
  SendInput(1, &entry, sizeof(entry));
}

void Serve(HANDLE pipe) {
  Header header{};
  Hello hello{};
  if (!Transfer(pipe, &header, sizeof(header), false) || header.kind != static_cast<uint32_t>(Kind::kHello) || header.size != sizeof(Hello) ||
      !Transfer(pipe, &hello, sizeof(hello), false) || hello.protocol != kProtocol) {
    return;
  }
  while (Transfer(pipe, &header, sizeof(header), false) && header.kind == static_cast<uint32_t>(Kind::kInput) && header.size == sizeof(Input)) {
    Input input{};
    if (!Transfer(pipe, &input, sizeof(input), false)) return;
    Inject(input);
  }
}

std::mutex lock;
std::once_flag started;
HANDLE pipe = nullptr;

// Any program of the user's can create this pipe name while the helper is not running, and would then receive the
// phone's typing. Only an elevated process can make Administrators the owner of what it creates.
bool OwnedByAdministrators(HANDLE opened) {
  PSID owner = nullptr;
  PSECURITY_DESCRIPTOR descriptor = nullptr;
  if (GetSecurityInfo(opened, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, &owner, nullptr, nullptr, nullptr, &descriptor) != ERROR_SUCCESS) return false;
  const bool administrators = owner && IsWellKnownSid(owner, WinBuiltinAdministratorsSid);
  LocalFree(descriptor);
  return administrators;
}

void Connect() {
  const std::wstring name = PipeName(OwnSession());
  while (true) {
    HANDLE opened = CreateFileW(name.c_str(), GENERIC_READ | FILE_WRITE_DATA, 0, nullptr, OPEN_EXISTING,
                                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
    if (opened != INVALID_HANDLE_VALUE) {
      Hello hello{kProtocol, {}};
      if (OwnedByAdministrators(opened) && WriteMessage(opened, Kind::kHello, &hello, sizeof(hello))) {
        {
          std::lock_guard<std::mutex> guard(lock);
          pipe = opened;
        }
        uint8_t never = 0;
        Transfer(opened, &never, sizeof(never), false);
        std::lock_guard<std::mutex> guard(lock);
        pipe = nullptr;
      }
      CloseHandle(opened);
    }
    Sleep(kRetryMs);
  }
}

}  // namespace

extern "C" {

int32_t admin_helper_run() {
  const DWORD session = OwnSession();
  const std::wstring user = OwnUserSid();
  if (user.empty()) return 1;
  while (true) {
    HANDLE created = CreatePipe(session, user);
    if (created == INVALID_HANDLE_VALUE) {
      if (GetLastError() == ERROR_ACCESS_DENIED) return 0;
      Sleep(kRetryMs);
      continue;
    }
    if (WaitForClient(created) && FromThisProgram(created, session)) Serve(created);
    DisconnectNamedPipe(created);
    CloseHandle(created);
  }
}

void admin_input_start() {
  std::call_once(started, [] { std::thread(Connect).detach(); });
}

int32_t admin_send_input(const Input* inputs, int32_t count) {
  std::lock_guard<std::mutex> guard(lock);
  if (!pipe) return 0;
  for (int32_t i = 0; i < count; ++i) {
    if (!WriteMessage(pipe, Kind::kInput, &inputs[i], sizeof(Input))) return 0;
  }
  return 1;
}

}  // extern "C"
