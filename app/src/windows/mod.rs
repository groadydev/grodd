//! What the app asks Windows for directly.
pub mod cable;
pub mod health;
pub mod notices;
pub mod roam;
mod edges;
pub mod sound;
pub mod update;
pub mod window;

pub use crate::{Program, Seen, Today};
use crate::NAME;
use std::{env, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::*, Media::Multimedia::*, Networking::WinHttp::*, Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE}, Storage::FileSystem::*, System::{Registry::*, SystemInformation::*, Threading::*},
    UI::{Input::{KeyboardAndMouse::*, XboxController::*}, Shell::ShellExecuteW, WindowsAndMessaging::*},
};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn narrow(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    OsString::from_wide(&text[..end]).to_string_lossy().into_owned()
}

/// Which system this is, for the window.
pub const SYSTEM: &str = "windows";

/// Some parts of Windows need this on every thread that uses them.
pub fn ready() {
    use windows::Win32::System::Com::*;
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
}

// ------------------------------------------------------------------ windows
/// The folder and file name of a running program.
pub fn program_of(id: u32) -> Option<(String, String)> {
    let (mut path, mut size) = ([0u16; 1024], 1024);
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() { return None }
        let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if found == 0 { return None }
    }
    narrow(&path).rsplit_once('\\').map(|(folder, exe)| (folder.into(), exe.into()))
}

/// Ends the window parts that a copy of Grodd left behind when it crashed. They never
/// close by themselves, and no new window can open until they do.
pub fn clear_leftovers(of: u32) {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    if of == 0 || program_of(of).is_some() { return } // still running, so they are in use
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE { return }
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut more = Process32FirstW(all, &mut p);
        while more != 0 {
            if p.th32ParentProcessID == of && narrow(&p.szExeFile).eq_ignore_ascii_case("msedgewebview2.exe") {
                let process = OpenProcess(PROCESS_TERMINATE, 0, p.th32ProcessID);
                if !process.is_null() { TerminateProcess(process, 1); CloseHandle(process); }
            }
            more = Process32NextW(all, &mut p);
        }
        CloseHandle(all);
    }
}

fn describe(window: HWND) -> Option<Program> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let (folder, exe) = program_of(id)?;
        let mut title = [0u16; 512];
        GetWindowTextW(window, title.as_mut_ptr(), 512);
        Some(Program { exe, title: narrow(&title), folder, process: id })
    }
}

pub fn look() -> Seen {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        if IsWindowVisible(window) != 0 { (*(list as *mut Vec<HWND>)).push(window) }
        1
    }
    unsafe {
        let mut all: Vec<HWND> = Vec::new();
        EnumWindows(Some(collect), &mut all as *mut _ as LPARAM);
        let front = GetForegroundWindow();
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut last);
        Seen {
            front: if front.is_null() { None } else { describe(front) },
            open: all.into_iter().filter_map(describe).collect(),
            idle: GetTickCount().wrapping_sub(last.dwTime) as f64 / 1000.0,
            ..Seen::default()
        }
    }
}

/// If the window you are using lies over all of this one, as a game does. Ones that can
/// be seen through do not count.
pub fn covered(window: isize) -> bool {
    unsafe {
        let (own, front) = (window as HWND, GetForegroundWindow());
        if window == 0 || front.is_null() || front == own || IsIconic(front) != 0 { return false }
        if GetWindowLongPtrW(front, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP) != 0 { return false }
        let (mut a, mut b): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        GetWindowRect(own, &mut a) != 0 && GetWindowRect(front, &mut b) != 0 && b.left <= a.left && b.top <= a.top && b.right >= a.right && b.bottom >= a.bottom
    }
}

/// Every game Windows has noticed on this PC, for its Game Bar.
pub fn games() -> Vec<String> {
    const LIST: &str = r"System\GameConfigStore\Children";
    let Some(list) = Key::user(LIST) else { return Vec::new() };
    list.names().iter().filter_map(|name| Key::user(&format!(r"{LIST}\{name}"))?.text("MatchedExeFullPath")).filter(|p| !p.is_empty()).collect()
}

/// Notices when a controller is used, by comparing it with the last look.
#[derive(Default)]
pub struct Pads { before: Vec<(u32, u32, [i32; 4])>, used: Option<f64> }
impl Pads {
    /// How long ago that was, in seconds.
    pub fn look(&mut self, now: f64) -> Option<f64> {
        let mut all = Vec::new();
        unsafe {
            for i in 0..4 {
                let mut s = std::mem::zeroed::<XINPUT_STATE>();
                if XInputGetState(i, &mut s) != 0 { continue }
                let g = s.Gamepad;
                all.push((i, g.wButtons as u32, [g.sThumbLX, g.sThumbLY, g.sThumbRX, g.sThumbRY].map(i32::from)));
                all.push((i + 100, (g.bLeftTrigger > 60) as u32 | (g.bRightTrigger > 60) as u32 * 2, [0; 4]));
            }
            for i in 0..joyGetNumDevs().min(16) { // others, such as PlayStation controllers
                let mut s = JOYINFOEX { dwSize: size_of::<JOYINFOEX>() as u32, dwFlags: 0xff /* everything */, ..std::mem::zeroed() };
                if joyGetPosEx(i, &mut s) != 0 { continue }
                all.push((i + 200, s.dwButtons ^ s.dwPOV << 16, [s.dwXpos, s.dwYpos, s.dwZpos, s.dwRpos].map(|v| v as i32)));
            }
        }
        self.compare(all, now)
    }
    fn compare(&mut self, all: Vec<(u32, u32, [i32; 4])>, now: f64) -> Option<f64> {
        // Sticks are never quite still, so small moves do not count.
        let moved = |a: &(u32, u32, [i32; 4])| self.before.iter().any(|b| a.0 == b.0 && (a.1 != b.1 || a.2.iter().zip(b.2).any(|(x, y)| (x - y).abs() > 6000)));
        if all.iter().any(moved) { self.used = Some(now) }
        self.before = all;
        self.used.map(|at| now - at)
    }
}

#[cfg(test)]
#[test]
fn notices_a_controller() {
    let mut p = Pads::default();
    assert_eq!(p.compare(vec![(0, 0, [0; 4])], 10.0), None, "plugged in is not used");
    assert_eq!(p.compare(vec![(0, 0, [900, -700, 0, 0])], 11.0), None, "a loose stick");
    assert_eq!(p.compare(vec![(0, 1, [0; 4])], 12.0), Some(0.0));
    assert_eq!(p.compare(vec![(0, 1, [0; 4])], 15.0), Some(3.0));
    assert_eq!(p.compare(vec![(0, 1, [0, 20000, 0, 0])], 16.0), Some(0.0));
    assert_eq!(p.compare(vec![], 20.0), Some(4.0));
}

pub fn today() -> Today {
    let mut t = unsafe { std::mem::zeroed::<SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut t) };
    Today { hour: t.wHour, minute: t.wMinute, weekday: t.wDayOfWeek, day: t.wDay, month: t.wMonth, year: t.wYear }
}

// ----------------------------------------------------------------- registry
pub struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) { unsafe { RegCloseKey(self.0); } }
}
impl Key {
    fn open(root: HKEY, path: &str, access: u32) -> Option<Key> {
        let mut key = null_mut();
        (unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, access, &mut key) } == 0).then_some(Key(key))
    }
    pub fn machine(path: &str) -> Option<Key> { Self::open(HKEY_LOCAL_MACHINE, path, KEY_READ) }
    pub fn user(path: &str) -> Option<Key> { Self::open(HKEY_CURRENT_USER, path, KEY_READ) }
    pub fn user_write(path: &str) -> Option<Key> { Self::open(HKEY_CURRENT_USER, path, KEY_SET_VALUE) }

    /// A text value. A list of texts comes with a line for each.
    pub fn text(&self, name: &str) -> Option<String> {
        let (mut data, mut size) = (vec![0u16; 4096], 8192);
        let found = unsafe { RegQueryValueExW(self.0, wide(name).as_ptr(), null_mut(), null_mut(), data.as_mut_ptr().cast(), &mut size) };
        if found != 0 { return None }
        data.truncate(size as usize / 2);
        Some(String::from_utf16_lossy(&data).trim_end_matches('\0').replace('\0', "\n"))
    }
    /// Every text in this key, whatever its name.
    pub fn texts(&self) -> Vec<String> {
        (0..).map_while(|i| {
            let (mut name, mut named, mut data, mut size) = ([0u16; 512], 512, [0u16; 512], 1024);
            let found = unsafe { RegEnumValueW(self.0, i, name.as_mut_ptr(), &mut named, null_mut(), null_mut(), data.as_mut_ptr().cast(), &mut size) };
            (found == 0).then(|| narrow(&data))
        }).collect()
    }
    pub fn names(&self) -> Vec<String> {
        (0..).map_while(|i| {
            let (mut name, mut size) = ([0u16; 256], 256);
            let found = unsafe { RegEnumKeyExW(self.0, i, name.as_mut_ptr(), &mut size, null_mut(), null_mut(), null_mut(), null_mut()) };
            (found == 0).then(|| narrow(&name))
        }).collect()
    }
    pub fn set(&self, name: &str, value: Option<&str>) -> bool {
        unsafe {
            match value {
                Some(v) => { let v = wide(v); RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2) == 0 }
                None => matches!(RegDeleteValueW(self.0, wide(name).as_ptr()), 0 | ERROR_FILE_NOT_FOUND),
            }
        }
    }
}

// ------------------------------------------------------------------- drives
/// The removable drive with this name, such as E:\.
pub fn drive_named(wanted: &str) -> Option<String> {
    let present = unsafe { GetLogicalDrives() };
    (2..26).filter(|i| present >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i as u8) as char)).find(|root| unsafe {
        let (path, mut name) = (wide(root), [0u16; 64]);
        GetDriveTypeW(path.as_ptr()) == 2
            && GetVolumeInformationW(path.as_ptr(), name.as_mut_ptr(), 64, null_mut(), null_mut(), null_mut(), null_mut(), 0) != 0
            && narrow(&name) == wanted
    })
}

// --------------------------------------------------------------------- web
struct Web(*mut core::ffi::c_void);
impl Drop for Web {
    fn drop(&mut self) { if !self.0.is_null() { unsafe { WinHttpCloseHandle(self.0); } } }
}

pub fn fetch(host: &str, path: &str) -> Option<String> {
    String::from_utf8(download(host, path, 1_000_000)?).ok()
}

/// Gets something over HTTPS, with the certificates and proxy Windows uses. None if
/// that fails, or if it is larger than `most` bytes.
pub fn download(host: &str, path: &str, most: usize) -> Option<Vec<u8>> {
    unsafe {
        let open = Web(WinHttpOpen(wide("grodd").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null_mut(), null_mut(), 0));
        if open.0.is_null() { return None }
        WinHttpSetTimeouts(open.0, 10_000, 10_000, 10_000, 10_000);
        let site = Web(WinHttpConnect(open.0, wide(host).as_ptr(), 443, 0));
        if site.0.is_null() { return None }
        let ask = Web(WinHttpOpenRequest(site.0, wide("GET").as_ptr(), wide(path).as_ptr(), null_mut(), null_mut(), null_mut(), WINHTTP_FLAG_SECURE));
        if ask.0.is_null() || WinHttpSendRequest(ask.0, null_mut(), 0, null_mut(), 0, 0, 0) == 0 || WinHttpReceiveResponse(ask.0, null_mut()) == 0 {
            return None;
        }
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null_mut(), &mut status as *mut _ as *mut _, &mut size, null_mut());
        if status != 200 { return None }
        let mut out = Vec::new();
        loop {
            let (mut part, mut got) = ([0u8; 8192], 0);
            if WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut got) == 0 || out.len() > most { return None }
            if got == 0 { return Some(out) }
            out.extend_from_slice(&part[..got as usize]);
        }
    }
}

pub fn sha256(data: &[u8]) -> Option<String> {
    let mut sum = [0u8; 32];
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null_mut(), 0, data.as_ptr() as _, data.len() as u32, sum.as_mut_ptr(), 32) };
    (done == 0).then(|| sum.iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens a page in the user's own browser.
pub fn browse(url: &str) {
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null_mut(), null_mut(), SW_SHOWNORMAL); }
}

/// Shows a file in its folder.
pub fn reveal(file: &std::path::Path) {
    let what = format!("/select,\"{}\"", file.display());
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), wide(&what).as_ptr(), null_mut(), SW_SHOWNORMAL); }
}

/// Runs something after Windows has asked for an administrator. False when that was refused.
pub fn as_administrator(program: &str, what: &str) -> bool {
    unsafe { ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(program).as_ptr(), wide(what).as_ptr(), null_mut(), SW_HIDE) as isize > 32 }
}

pub fn alert(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Grodd").as_ptr(), MB_ICONERROR); }
}

// ------------------------------------------------------------- only one copy
/// Rings when somebody starts the app again, so the first copy can come forward.
pub struct Bell(isize);
impl Bell {
    /// None when another copy is running already. That one has been rung.
    pub fn first(name: &str) -> Option<Bell> {
        let (bell, others) = Bell::new(name);
        if !others { return Some(bell) }
        unsafe { AllowSetForegroundWindow(ASFW_ANY); }
        bell.ring();
        None
    }
    /// The bell with this name, and whether another copy had it already.
    pub fn new(name: &str) -> (Bell, bool) {
        unsafe {
            let bell = CreateEventW(null_mut(), 0, 0, wide(name).as_ptr());
            let others = GetLastError() == ERROR_ALREADY_EXISTS;
            (Bell(bell as isize), others)
        }
    }
    pub fn ring(&self) {
        unsafe { SetEvent(self.0 as HANDLE); }
    }
    pub fn wait(&self) {
        unsafe { WaitForSingleObject(self.0 as HANDLE, INFINITE); }
    }
}
impl Drop for Bell {
    fn drop(&mut self) { unsafe { CloseHandle(self.0 as HANDLE); } }
}

// --------------------------------------------------------- starting with Windows
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn login_command() -> Option<String> {
    Some(format!("\"{}\" --background", env::current_exe().ok()?.display()))
}
pub fn at_login() -> bool {
    Key::user(RUN).and_then(|k| k.text(NAME)).is_some_and(|v| Some(v) == login_command())
}
pub fn set_login(on: bool) -> Result<(), String> {
    let command = login_command();
    let done = Key::user_write(RUN).is_some_and(|k| k.set(NAME, command.as_deref().filter(|_| on)));
    if done { Ok(()) } else { Err("Windows did not allow that".into()) }
}

/// Where programs keep what is theirs.
pub fn data() -> Option<PathBuf> { env::var_os("LOCALAPPDATA").map(PathBuf::from) }

/// Steam's own folder.
pub fn steam() -> Vec<PathBuf> { Key::user(r"Software\Valve\Steam").and_then(|k| k.text("SteamPath")).map(PathBuf::from).into_iter().collect() }

/// Unpacks a zip file. False when it is damaged.
pub fn unpack(file: &std::path::Path, to: &std::path::Path) -> std::io::Result<bool> {
    use std::os::windows::process::CommandExt;
    let tar = env::var("SystemRoot").unwrap_or(r"C:\Windows".into()) + r"\System32\tar.exe"; // comes with Windows
    Ok(std::process::Command::new(tar).arg("-xf").arg(file).arg("-C").arg(to).creation_flags(0x0800_0000 /* no window */).status()?.success())
}
