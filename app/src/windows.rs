//! The few things the app asks Windows for directly.
use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::*, Networking::WinHttp::*, Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE}, Storage::FileSystem::*, System::{Registry::*, SystemInformation::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn narrow(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    OsString::from_wide(&text[..end]).to_string_lossy().into_owned()
}

// ------------------------------------------------------------------ windows
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Program { pub exe: String, pub title: String, pub folder: String }

/// What is open right now.
#[derive(Clone, Default)]
pub struct Seen { pub front: Option<Program>, pub open: Vec<Program>, pub idle: f64 }

fn describe(window: HWND) -> Option<Program> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() { return None }
        let (mut path, mut size) = ([0u16; 1024], 1024);
        let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if found == 0 { return None }
        let mut title = [0u16; 512];
        GetWindowTextW(window, title.as_mut_ptr(), 512);
        let path = narrow(&path);
        let (folder, exe) = path.rsplit_once('\\')?;
        Some(Program { exe: exe.into(), title: narrow(&title), folder: folder.into() })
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
        }
    }
}

#[derive(Clone, Copy)]
pub struct Today { pub hour: u16, pub minute: u16, pub weekday: u16, pub day: u16, pub month: u16 }

pub fn today() -> Today {
    let mut t = unsafe { std::mem::zeroed::<SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut t) };
    Today { hour: t.wHour, minute: t.wMinute, weekday: t.wDayOfWeek, day: t.wDay, month: t.wMonth }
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
        let open = Web(WinHttpOpen(wide("desktop-companion").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null_mut(), null_mut(), 0));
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

pub fn alert(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Desktop Companion").as_ptr(), MB_ICONERROR); }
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
