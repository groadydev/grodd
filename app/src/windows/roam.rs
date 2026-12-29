//! The see-through window he walks around in, and what there is to stand on.
use super::{edges::{self, Line}, wide};
use crate::roam::{self, Ledge, Mind, Pose, Roamer, FEET, H, TALL, W};
use crate::App;
use serde_json::json;
use std::{cell::RefCell, mem::{size_of, zeroed}, ptr::{null, null_mut}, sync::{mpsc::{channel, TryRecvError}, Arc}, thread::sleep, time::Duration};
use windows_sys::core::BOOL;
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

/// How often he looks at what is open, in seconds.
const LOOK: f64 = 0.25;

pub fn run(app: Arc<App>) {
    loop {
        // He goes at once when you ask, but waits a moment after a game or a film, in case it goes on.
        let mut wait = 0;
        loop {
            sleep(Duration::from_millis(150));
            if !wanted(&app) { wait = 0; continue }
            if busy(&app) { wait = 20; continue }
            if app.state.lock().unwrap().doing.is_empty() { continue } // just started
            if wait == 0 { break }
            wait -= 1;
        }
        app.set_out(true);
        sleep(Duration::from_millis(1100)); // the portal on his own screen takes him first
        walk(&app, None);
        app.set_out(false);
    }
}

fn wanted(app: &App) -> bool { app.settings.lock().unwrap().text("view") == "walk" }

/// Something fills the screen, such as a game. Then he is not in the way.
fn busy(app: &App) -> bool { app.state.lock().unwrap().playing || full_screen() }

// ------------------------------------------------------------------ the mouse
#[derive(Clone, Copy)]
enum Mouse { Down, Move, Up, Lost, Menu }
thread_local!(static MOUSE: RefCell<Vec<Mouse>> = const { RefCell::new(Vec::new()) });

unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let tell = |m| { MOUSE.with(|all| all.borrow_mut().push(m)); 0 };
    match message {
        WM_LBUTTONDOWN => { SetCapture(window); tell(Mouse::Down) }
        WM_MOUSEMOVE => tell(Mouse::Move),
        WM_LBUTTONUP => { tell(Mouse::Up); ReleaseCapture(); 0 }
        WM_CAPTURECHANGED => tell(Mouse::Lost),
        WM_RBUTTONUP => tell(Mouse::Menu),
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT, // what you type keeps going where it went
        _ => DefWindowProcW(window, message, w, l),
    }
}

// ------------------------------------------------------------------ the window
struct Pane { window: HWND, dc: HDC, bitmap: HBITMAP, before: HGDIOBJ, bits: *mut u32, k: i32 }
impl Pane {
    unsafe fn new() -> Option<Pane> {
        let (class, me) = (wide("GroddOut"), GetModuleHandleW(null()));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), hInstance: me, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_HAND), ..zeroed() }); // only works the first time, which is enough
        let window = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), wide("Grodd").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), me, null());
        if window.is_null() { return None }
        Some(Pane { window, dc: CreateCompatibleDC(null_mut()), bitmap: null_mut(), before: null_mut(), bits: null_mut(), k: 0 })
    }
    /// A picture of the right size, for pixels of k by k.
    unsafe fn size(&mut self, k: i32) {
        if self.k == k { return }
        self.clear();
        let mut about: BITMAPINFO = zeroed();
        about.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: W * k, biHeight: -H * k, biPlanes: 1, biBitCount: 32, ..zeroed() };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(self.dc, &about, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() { return }
        self.before = SelectObject(self.dc, bitmap);
        (self.bitmap, self.bits, self.k) = (bitmap, bits.cast(), k);
    }
    unsafe fn clear(&mut self) {
        if self.bitmap.is_null() { return }
        SelectObject(self.dc, self.before);
        DeleteObject(self.bitmap);
        (self.bitmap, self.bits, self.k) = (null_mut(), null_mut(), 0);
    }
    /// Puts his feet at x, y. Without a pose he looks as he did.
    unsafe fn show(&mut self, x: f64, y: f64, pose: Option<&Pose>) {
        if self.bits.is_null() { return }
        let k = self.k;
        let at = POINT { x: x.round() as i32 - FEET.0 * k, y: y.round() as i32 - FEET.1 * k };
        let Some(pose) = pose else {
            SetWindowPos(self.window, null_mut(), at.x, at.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            return;
        };
        let picture = roam::draw(pose);
        let wide = (W * k) as usize;
        let out = std::slice::from_raw_parts_mut(self.bits, wide * (H * k) as usize);
        for y in 0..H {
            let row = y as usize * k as usize * wide;
            for x in 0..W { out[row + (x * k) as usize..][..k as usize].fill(picture.at(x, y)) }
            for more in 1..k as usize { out.copy_within(row..row + wide, row + more * wide) }
        }
        let (size, from) = (SIZE { cx: W * k, cy: H * k }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(self.window, null_mut(), &at, &size, self.dc, &from, 0, &blend, ULW_ALPHA);
    }
}
impl Drop for Pane {
    fn drop(&mut self) { unsafe { self.clear(); DeleteDC(self.dc); DestroyWindow(self.window); } }
}

// ------------------------------------------------------------- what is out there
unsafe fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    let n = GetClassNameW(window, name.as_mut_ptr(), 64);
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}
unsafe fn cloaked(window: HWND) -> bool { // such as on another virtual desktop
    let mut hidden = 0u32;
    DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, &mut hidden as *mut _ as _, 4) == 0 && hidden != 0
}
/// Where a window really is, without its invisible edges.
unsafe fn place(window: HWND) -> Option<RECT> {
    let mut r: RECT = zeroed();
    if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || cloaked(window) { return None }
    (DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as _, size_of::<RECT>() as u32) == 0 || GetWindowRect(window, &mut r) != 0).then_some(r)
}
/// The screens, whole and without the taskbar. The main one goes first.
fn screens() -> Vec<(RECT, RECT)> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
        if GetMonitorInfoW(m, &mut i) != 0 {
            let list = &mut *(list as *mut Vec<(RECT, RECT)>);
            if i.dwFlags & MONITORINFOF_PRIMARY != 0 { list.insert(0, (i.rcMonitor, i.rcWork)) } else { list.push((i.rcMonitor, i.rcWork)) }
        }
        1
    }
    let mut all = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), &mut all as *mut _ as LPARAM); }
    all
}

fn full_screen() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() || ["Progman", "WorkerW", "GroddOut", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"].contains(&&*class_of(front)) { return false }
        // A maximised window with a title bar covers everything too when the taskbar hides itself.
        if IsZoomed(front) != 0 && GetWindowLongPtrW(front, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION { return false }
        let Some(r) = place(front) else { return false };
        screens().iter().any(|(m, _)| r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
    }
}

/// The parts of a line that none of the windows in front hides.
fn bare(x0: i32, x1: i32, y: i32, front: &[RECT]) -> Vec<(i32, i32)> {
    let mut left = vec![(x0, x1)];
    for r in front.iter().filter(|r| r.top <= y && y < r.bottom) {
        left = left.into_iter().flat_map(|(a, b)| [(a, b.min(r.left)), (a.max(r.right), b)]).filter(|(a, b)| a < b).collect();
    }
    left
}

/// How far down a side of a window shows, from its upper corner.
fn shows(x: i32, r: &RECT, front: &[RECT]) -> i32 {
    front.iter().filter(|f| f.left <= x && x < f.right && f.bottom > r.top).map(|f| f.top.max(r.top)).min().unwrap_or(r.bottom).min(r.bottom)
}

/// The windows that hide what is behind them, from the front to the back.
type Tops = Vec<(isize, RECT)>;

/// Everything he can stand on, with pixels of size k. The taskbars go last.
fn ledges(own: HWND, k: f64, climb: bool) -> (Vec<Ledge>, Tops) {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        if IsWindowVisible(window) != 0 { (*(list as *mut Vec<HWND>)).push(window) } // from the front to the back
        1
    }
    let (screens, side) = (screens(), 18.0 * k);
    let (mut out, mut tops) = (Vec::new(), Vec::new());
    if climb {
        let (mut all, mut front): (Vec<HWND>, Vec<RECT>) = (Vec::new(), Vec::new());
        unsafe { EnumWindows(Some(collect), &mut all as *mut _ as LPARAM); }
        for window in all {
            if window == own { continue }
            let Some(r) = (unsafe { place(window) }) else { continue };
            let (style, more) = unsafe { (GetWindowLongPtrW(window, GWL_STYLE) as u32, GetWindowLongPtrW(window, GWL_EXSTYLE) as u32) };
            let real = style & (WS_CAPTION | WS_THICKFRAME) != 0 && more & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT) == 0;
            if real {
                for (_, work) in &screens {
                    if r.top >= work.bottom - 8 || (r.top as f64) < work.top as f64 + TALL as f64 * k { continue }
                    for (a, b) in bare(r.left.max(work.left), r.right.min(work.right), r.top, &front) {
                        let (x0, x1) = (a as f64 + 8.0 * k, b as f64 - 8.0 * k); // his feet, not his arms
                        if x1 - x0 <= 24.0 * k { continue }
                        // The sides he can climb: those that show, with a place for him next to them.
                        let beside = (40.0 * k) as i32;
                        let (left, right) = (shows(r.left, &r, &front), shows(r.right - 1, &r, &front));
                        let walls = [(a == r.left && r.left - beside > work.left).then_some(r.left as f64), (b == r.right && r.right + beside < work.right).then_some(r.right as f64)];
                        let low = [(walls[0], left), (walls[1], right)].iter().filter(|w| w.0.is_some()).map(|w| w.1).min().unwrap_or(r.top);
                        out.push(Ledge { id: window as isize, x0, x1, y: r.top as f64, walls, low: low as f64, part: false })
                    }
                }
            }
            if more & (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP) == 0 && !["Progman", "WorkerW"].contains(&&*unsafe { class_of(window) }) { front.push(r) } else if !real { continue }
            tops.push((window as isize, r));
        }
    }
    out.extend(screens.iter().map(|(_, w)| Ledge { id: 0, x0: w.left as f64 + side, x1: w.right as f64 - side, y: w.bottom as f64, ..Ledge::default() }));
    (out, tops)
}

/// What was found in a window, where that window was then, and when.
#[derive(Clone, Copy)]
struct Part { id: isize, corner: (i32, i32), line: Line, at: f64 }

/// Those found before that were out of sight this time, because he hides them or because they
/// are too far away. He counts on them for a few seconds more.
fn still_there(old: &[Part], new: &[Part], area: RECT, him: RECT, now: f64) -> Vec<Part> {
    old.iter().filter(|p| {
        let l = p.line;
        let hidden = (l.x1.min(him.right) - l.x0.max(him.left)) * 3 > l.x1 - l.x0 && him.top <= l.y && l.y <= him.bottom;
        let outside = l.y <= area.top || l.y >= area.bottom || l.x0 < area.left || l.x1 > area.right;
        now - p.at < 4.0 && (hidden || outside) && !new.iter().any(|n| n.id == p.id && (n.line.y - l.y).abs() < 20 && n.line.x0 < l.x1 && l.x0 < n.line.x1)
    }).copied().collect()
}

/// Which window each line is in. The upper edge of a window itself, and what is too high up
/// for him, does not count.
fn parts(lines: Vec<Line>, tops: &Tops, k: f64, at: f64) -> Vec<Part> {
    lines.into_iter().filter_map(|line| {
        let x = (line.x0 + line.x1) / 2;
        let (id, r) = tops.iter().find(|(_, r)| r.left <= x && x < r.right && r.top <= line.y && line.y < r.bottom)?;
        ((line.y - r.top) as f64 > 12.0 * k && (r.bottom - line.y) as f64 > 6.0 * k).then_some(Part { id: *id, corner: (r.left, r.top), line, at })
    }).collect()
}

/// The part of the screen around him to look at.
fn around(x: f64, y: f64, k: f64) -> RECT {
    let near = screens().iter().map(|s| s.1).find(|w| w.left as f64 <= x && x <= w.right as f64 && w.top as f64 <= y && y <= w.bottom as f64 + 1.0);
    let Some(w) = near else { return RECT { left: 0, top: 0, right: 0, bottom: 0 } };
    RECT { left: w.left.max((x - 170.0 * k) as i32), right: w.right.min((x + 170.0 * k) as i32), top: (w.top + (TALL as f64 * k) as i32).max((y - 130.0 * k) as i32), bottom: w.bottom.min((y + 110.0 * k) as i32) }
}

// ------------------------------------------------------------------ out and about
/// From one portal to the other. `most` is how long that may take, for a test.
fn walk(app: &App, most: Option<f64>) {
    let Some(mut pane) = (unsafe { Pane::new() }) else { return };
    let cursor = || unsafe { let mut p = POINT { x: 0, y: 0 }; GetCursorPos(&mut p); (p.x as f64, p.y as f64) };
    let read = |mind: &mut Mind| { let s = app.state.lock().unwrap(); if mind.scene != s.doing || mind.theme != s.theme || mind.beat != s.beat { *mind = Mind { scene: s.doing.clone(), theme: s.theme.clone(), beat: s.beat } } };
    let settings = || { let s = app.settings.lock().unwrap(); (match s.text("roam.size") { "small" => 2.0, "large" => 4.0, _ => 3.0 }, s.on("roam.climb"), s.text("view") == "walk", s.on("roam.parkour"), s.on("roam.parts")) };
    let Some((_, first)) = screens().first().copied() else { return };
    let begin = app.now();
    let x = first.left as f64 + (first.right - first.left) as f64 * 0.8;
    unsafe { SetWindowPos(pane.window, null_mut(), x as i32, first.top + 100, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE); } // to learn how large things are there
    let mut him = Roamer::new(x, first.bottom as f64, 3.0, begin, begin.to_bits() ^ unsafe { GetMessageTime() } as u64);
    let (mut mind, mut land, mut last): (Mind, Vec<Ledge>, f64) = (Mind::default(), Vec::new(), begin);
    let (mut looked, mut shown, mut stood) = (f64::MIN, None::<(Pose, i32, i32)>, None::<(isize, RECT)>);
    // Someone else looks for edges, one picture at a time, for as long as this goes on.
    let (ask, asks) = channel::<(RECT, RECT, i32)>();
    let (tell, found) = channel();
    std::thread::spawn(move || for (area, him, k) in asks { if tell.send(edges::look(area, him, k)).is_err() { return } });
    let (mut inner, mut asked): (Vec<Part>, Option<(f64, RECT, RECT)>) = (Vec::new(), None);
    let mut glanced = f64::MIN;
    // Where the mouse went down, how far off his feet that was, and where it was lately.
    let (mut grip, mut trail): (Option<(f64, f64, bool)>, Vec<(f64, f64, f64)>) = (None, Vec::new());
    loop {
        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, him.pause(), QS_ALLINPUT);
            let mut m: MSG = zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
        }
        let now = app.now();
        if now - looked >= LOOK {
            looked = now;
            let (size, climb, on, parkour, inside) = settings();
            him.parkour = parkour;
            let k = (size * unsafe { GetDpiForWindow(pane.window) }.max(96) as f64 / 96.0).round().max(1.0);
            if pane.k != k as i32 { unsafe { pane.size(k as i32) } him.size(k); shown = None; }
            if busy(app) || most.is_some_and(|m| now - begin > m) { return } // at once
            if on { him.stay() } else { him.go_home() }
            let tops;
            (land, tops) = ledges(pane.window, k, climb);
            // What is in the windows is looked up on the side, because it can take a moment.
            match found.try_recv() {
                Ok(lines) => {
                    let mut new = parts(lines, &tops, k, now);
                    if let Some((_, area, body)) = asked.take() { new.extend(still_there(&inner, &new, area, body, now)) }
                    inner = new;
                }
                Err(TryRecvError::Disconnected) => inner.clear(),
                Err(TryRecvError::Empty) => {}
            }
            if !(inside && climb) { inner.clear() } else if asked.is_none_or(|a| now - a.0 > 5.0) && now - glanced > if him.busy() || inner.iter().any(|p| p.id == him.on) { 0.45 } else { 2.0 } {
                glanced = now;
                let body = 24.0 * k;
                let him_at = RECT { left: (him.x - body) as i32, right: (him.x + body) as i32, top: (him.y - 60.0 * k) as i32, bottom: (him.y + if him.on == 0 || him.flying() { 12.0 * k } else { 0.0 }) as i32 };
                let area = around(him.x, him.y, k);
                if ask.send((area, him_at, k as i32)).is_ok() { asked = Some((now, area, him_at)) }
            }
            for p in &inner {
                let Some((_, r)) = tops.iter().find(|t| t.0 == p.id) else { continue };
                let (dx, dy, on) = (r.left - p.corner.0, r.top - p.corner.1, 6.0 * k);
                land.push(Ledge { id: p.id, x0: (p.line.x0 + dx) as f64 + on, x1: (p.line.x1 + dx) as f64 - on, y: (p.line.y + dy) as f64, part: true, ..Ledge::default() });
            }
            read(&mut mind);
        }
        // Along with the window he stands on, while you drag it.
        if him.on != 0 {
            let r = unsafe { place(him.on as HWND) };
            match (stood, r) {
                (Some((id, a)), Some(b)) if id == him.on => {
                    let (dx, dy) = ((b.left - a.left) as f64, (b.top - a.top) as f64);
                    if dx != 0.0 || dy != 0.0 {
                        him.ride(dx, dy);
                        for l in land.iter_mut().filter(|l| l.id == id) { l.x0 += dx; l.x1 += dx; l.y += dy }
                    }
                }
                (_, None) => land.retain(|l| l.id != him.on),
                _ => {}
            }
            stood = r.map(|r| (him.on, r));
        } else { stood = None }

        for what in MOUSE.with(|all| std::mem::take(&mut *all.borrow_mut())) {
            let (x, y) = cursor();
            match what {
                Mouse::Down => { grip = Some((x, y, false)); trail.clear() }
                Mouse::Move => if let Some((gx, gy, held)) = &mut grip {
                    if !*held && (x - *gx).abs() + (y - *gy).abs() > 6.0 { *held = him.hold(now); if *held { (*gx, *gy) = (*gx - him.x, *gy - him.y) } }
                    if *held {
                        him.held_at(x - *gx, y - *gy);
                        trail.push((now, x, y));
                        trail.retain(|t| now - t.0 < 0.12);
                    }
                },
                Mouse::Up | Mouse::Lost => if let Some((.., held)) = grip.take() {
                    if held {
                        let (a, b) = (trail.first().copied().unwrap_or((now, x, y)), (now, x, y));
                        let time = (b.0 - a.0).max(0.03);
                        him.drop((b.1 - a.1) / time, (b.2 - a.2) / time, now);
                    } else if matches!(what, Mouse::Up) { him.pet(now) }
                },
                Mouse::Menu => if menu(pane.window) { let _ = app.change(|s| s.with(&json!({"view": "character"}))); looked = f64::MIN; },
            }
        }
        him.tick(now, now - last, &land, &mind);
        last = now;
        if him.gone() { return }

        let (pose, x, y) = (him.pose(now, &mind), him.x.round() as i32, him.y.round() as i32);
        let same = shown.is_some_and(|s| s.0 == pose);
        if !same || shown.is_some_and(|s| (s.1, s.2) != (x, y)) { unsafe { pane.show(him.x, him.y, (!same).then_some(&pose)) } }
        if shown.is_none() { unsafe { ShowWindow(pane.window, SW_SHOWNOACTIVATE); } }
        shown = Some((pose, x, y));
    }
}

/// A right click. True when he should go home.
fn menu(window: HWND) -> bool {
    unsafe {
        let (m, (x, y)) = (CreatePopupMenu(), { let mut p = POINT { x: 0, y: 0 }; GetCursorPos(&mut p); (p.x, p.y) });
        AppendMenuW(m, MF_STRING, 1, wide("Go home").as_ptr());
        SetForegroundWindow(window); // or it would not close when you click next to it
        let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, x, y, 0, window, null());
        DestroyMenu(m);
        chosen == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::HiDpi::*;

    #[test]
    fn stands_where_nothing_is_in_front() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert_eq!(bare(0, 100, 50, &[]), [(0, 100)]);
        assert_eq!(bare(0, 100, 50, &[r(20, 0, 40, 60), r(80, 50, 200, 60), r(0, 51, 100, 90), r(0, 0, 100, 50)]), [(0, 20), (40, 80)]);
        assert_eq!(bare(0, 100, 50, &[r(-5, 0, 105, 60)]), []);
    }

    #[test]
    fn remembers_what_he_hides() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let part = |x0, x1, y, at| Part { id: 7, corner: (0, 0), line: Line { x0, x1, y }, at };
        let (area, him) = (r(0, 0, 1000, 800), r(400, 300, 540, 480));
        let old = [part(420, 500, 480, 9.0), part(700, 900, 480, 9.0), part(1100, 1200, 480, 9.0), part(420, 500, 480, 2.0)];
        let kept: Vec<i32> = still_there(&old, &[], area, him, 10.0).iter().map(|p| p.line.x0).collect();
        assert_eq!(kept, [420, 1100], "not the one that is gone, nor the old one");
        assert_eq!(still_there(&old, &[part(410, 600, 481, 10.0)], area, him, 10.0).len(), 1);
        let tops = vec![(3, r(500, 200, 800, 600)), (7, r(0, 100, 1000, 700))];
        let found: Vec<isize> = parts(vec![Line { x0: 550, x1: 700, y: 400 }, Line { x0: 100, x1: 300, y: 400 }, Line { x0: 100, x1: 300, y: 101 }, Line { x0: 100, x1: 300, y: 750 }], &tops, 3.0, 0.0).iter().map(|p| p.id).collect();
        assert_eq!(found, [3, 7]);
        assert_eq!((shows(0, &tops[1].1, &[tops[0].1]), shows(600, &tops[1].1, &[tops[0].1])), (700, 200));
    }

    /// Lets him out on the real desktop for a while: cargo test roams_for_real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn roams_for_real() {
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        let folder = std::env::temp_dir().join(format!("grodd-roam-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let app = Arc::new(App::new(folder.clone()));
        app.change(|s| s.with(&json!({"view": "walk", "roam": {"parts": true}}))).unwrap();
        app.state.lock().unwrap().doing = std::env::var("ROAM_SCENE").unwrap_or("calm".into());
        let time = || unsafe { let mut t: [FILETIME; 4] = zeroed(); let [a, b, c, d] = &mut t; windows_sys::Win32::System::Threading::GetThreadTimes(windows_sys::Win32::System::Threading::GetCurrentThread(), a, b, c, d); (t[2].dwLowDateTime as u64 + t[3].dwLowDateTime as u64) as f64 / 1e7 };
        let look = std::time::Instant::now();
        let all = ledges(null_mut(), 3.0, true).0;
        println!("{} places to stand, found in {:?}; full screen: {}", all.len(), look.elapsed(), full_screen());
        let (a, began) = (app.clone(), time());
        std::thread::spawn(move || { sleep(Duration::from_secs(40)); let _ = a.change(|s| s.with(&json!({"view": "character"}))); });
        // A window to climb on, which moves once and then closes.
        std::thread::spawn(|| unsafe {
            let w = CreateWindowExW(0, wide("Static").as_ptr(), wide("Climb").as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 1100, 420, 600, 560, null_mut(), null_mut(), null_mut(), null());
            for (x, y, w2) in [(40, 120, 200), (300, 200, 220), (60, 300, 160), (280, 380, 260)] { CreateWindowExW(0, wide("Button").as_ptr(), wide("").as_ptr(), WS_CHILD | WS_VISIBLE, x, y, w2, 40, w, null_mut(), null_mut(), null()); }
            let other = CreateWindowExW(0, wide("Static").as_ptr(), wide("").as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 500, 480, 400, 500, null_mut(), null_mut(), null_mut(), null());
            for i in 0..3600 {
                let mut m: MSG = zeroed();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
                if i > 900 && i < 930 { SetWindowPos(w, null_mut(), 1100 - (i - 900) * 2, 420, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
                sleep(Duration::from_millis(10));
            }
            DestroyWindow(other);
            DestroyWindow(w);
        });
        // Where his feet are, twice a second.
        std::thread::spawn(|| unsafe {
            loop {
                sleep(Duration::from_millis(500));
                let (w, mut r) = (FindWindowW(wide("GroddOut").as_ptr(), null()), zeroed::<RECT>());
                if !w.is_null() && GetWindowRect(w, &mut r) != 0 { print!("{},{} ", (r.left + r.right) / 2, r.top + (r.bottom - r.top) * FEET.1 / H) }
            }
        });
        sleep(Duration::from_millis(300));
        println!("{:?}", ledges(null_mut(), 3.0, true).0);
        if std::env::var_os("ROAM_HIDDEN").is_some() {
            // Gray windows with white buttons, where those are.
            *edges::tests::STAND_IN.lock().unwrap() = Some(|area| {
                let mut px = vec![0x204060; ((area.right - area.left) * (area.bottom - area.top)) as usize];
                let mut paint = |r: RECT, c: u32| for y in r.top.max(area.top)..r.bottom.min(area.bottom) { for x in r.left.max(area.left)..r.right.min(area.right) { px[((y - area.top) * (area.right - area.left) + x - area.left) as usize] = c } };
                unsafe {
                    let w = FindWindowW(wide("Static").as_ptr(), wide("Climb").as_ptr());
                    if let Some(r) = place(w) { paint(r, 0xe0e0e0) }
                    let mut b = null_mut();
                    loop {
                        b = FindWindowExW(w, b, wide("Button").as_ptr(), null());
                        if w.is_null() || b.is_null() { return px }
                        let mut r = zeroed();
                        GetWindowRect(b, &mut r);
                        paint(r, 0xffffff);
                    }
                }
            });
        }
        let (look, area) = (std::time::Instant::now(), around(1400.0, 800.0, 3.0));
        let lines = edges::look(area, RECT { left: 0, top: 0, right: 0, bottom: 0 }, 3);
        println!("{} edges, found in {:?}: {:?}", lines.len(), look.elapsed(), lines.iter().take(12).collect::<Vec<_>>());
        let clock = std::time::Instant::now();
        walk(&app, Some(55.0));
        println!();
        println!("home after {:?}, using {:.2} % of a core", clock.elapsed(), (time() - began) / clock.elapsed().as_secs_f64() * 100.0);
        assert!(full_screen() || clock.elapsed().as_secs_f64() > 40.0 && clock.elapsed().as_secs_f64() < 54.0);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
