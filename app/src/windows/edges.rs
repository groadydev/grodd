//! Things in windows that he can stand on: the straight upper edges of buttons, cards and
//! pictures. They are found in a picture of the part of the screen around him. It is looked
//! through once and never kept, and only the places of the lines leave this file.
use std::{mem::{size_of, zeroed}, ptr::null_mut};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

/// From x0 to x1, with something else above y than from y on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Line { pub x0: i32, pub x1: i32, pub y: i32 }

/// The edges in a part of the screen. He himself is at `him`, where what is behind him is not known.
pub fn look(area: RECT, him: RECT, k: i32) -> Vec<Line> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w < 32 || h < 32 { return Vec::new() }
    #[cfg(test)]
    let picture = match &*tests::STAND_IN.lock().unwrap() { Some(f) => Some(f(area)), None => picture(area) };
    #[cfg(not(test))]
    let picture = picture(area);
    let Some(px) = picture else { return Vec::new() };
    let hidden = |x: i32, y: i32| him.left - area.left <= x && x < him.right - area.left && him.top - area.top <= y && y < him.bottom - area.top;
    let mut lines = find(&px, w, h, 18 * k, hidden);
    for l in &mut lines { l.x0 += area.left; l.x1 += area.left; l.y += area.top }
    choose(lines, 14 * k)
}

/// What a part of the screen looks like now.
fn picture(area: RECT) -> Option<Vec<u32>> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let mut px: Vec<u32> = vec![0; (w * h) as usize];
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(dc, bitmap);
        let mut good = BitBlt(dc, 0, 0, w, h, screen, area.left, area.top, SRCCOPY) != 0;
        SelectObject(dc, before);
        let mut about: BITMAPINFO = zeroed();
        about.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() };
        good &= GetDIBits(dc, bitmap, 0, h as u32, px.as_mut_ptr().cast(), &mut about, DIB_RGB_COLORS) == h;
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        good.then_some(px)
    }
}

fn apart(a: u32, b: u32) -> i32 {
    (0..3).map(|i| ((a >> (i * 8) & 255) as i32 - (b >> (i * 8) & 255) as i32).abs()).sum()
}

/// Rows where one even color lies on another, for at least `least` dots. Text and photos are
/// too uneven for that.
fn find(px: &[u32], w: i32, h: i32, least: i32, hidden: impl Fn(i32, i32) -> bool) -> Vec<Line> {
    let mut out = Vec::new();
    for y in 1..h {
        let (above, below) = (&px[((y - 1) * w) as usize..][..w as usize], &px[(y * w) as usize..][..w as usize]);
        // Where it began, both colors there, and how much of it could be seen.
        let mut run: Option<(i32, u32, u32, i32)> = None;
        for x in 0..=w {
            let dots = (x < w).then(|| (above[x as usize], below[x as usize]));
            if run.is_none() && dots.is_none_or(|(a, b)| a == b) { continue }
            let unknown = x < w && (hidden(x, y - 1) || hidden(x, y));
            if let Some((_, a, b, seen)) = &mut run {
                if unknown { continue }
                if dots.is_some_and(|(p, q)| apart(p, *a) <= 10 && apart(q, *b) <= 10) { *seen += 1; continue }
            }
            if let Some((x0, _, _, seen)) = run.take() { if x - x0 >= least && seen >= least / 2 { out.push(Line { x0, x1: x, y }) } }
            if let Some((a, b)) = dots.filter(|(a, b)| !unknown && apart(*a, *b) >= 14) { run = Some((x, a, b, 1)) }
        }
    }
    out
}

/// The longest ones first, and nothing too close above or below those. The lower edge of a
/// button is as long as the upper one, which is the one to stand on.
fn choose(mut lines: Vec<Line>, room: i32) -> Vec<Line> {
    lines.sort_by_key(|l| (l.x0 - l.x1, l.y));
    let mut out: Vec<Line> = Vec::new();
    for l in lines {
        if out.len() == 40 { break }
        let mut close = out.iter_mut().filter(|o| (o.y - l.y).abs() < room && o.x0 < l.x1 && l.x0 < o.x1);
        match (close.next(), close.next()) {
            (None, _) => out.push(l),
            (Some(o), None) if l.y < o.y && (l.x1 - l.x0) * 10 > (o.x1 - o.x0) * 8 => *o = l,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A picture for a desktop that nobody sees, which has none of its own.
    pub static STAND_IN: std::sync::Mutex<Option<fn(RECT) -> Vec<u32>>> = std::sync::Mutex::new(None);

    #[test]
    fn finds_buttons_but_not_text() {
        let (w, h) = (400, 200);
        let mut px = vec![0xffffff; (w * h) as usize];
        let mut rect = |x0: i32, y0: i32, x1: i32, y1: i32, c: u32| for y in y0..y1 { for x in x0..x1 { px[(y * w + x) as usize] = c } };
        rect(50, 60, 250, 100, 0xd0d0d0); // a button with a border
        rect(51, 61, 249, 99, 0xf0f0f0);
        rect(260, 60, 290, 80, 0); // too small
        for i in 0..90 { rect(60 + i * 2, 150, 61 + i * 2, 160, 0x202020) } // like text
        for i in 0..200 { rect(100 + i, 120, 101 + i, 121, 0x10101 * (i as u32 * 7 % 256)) } // like a photo
        let all = choose(find(&px, w, h, 54, |_, _| false), 14);
        assert_eq!(all, [Line { x0: 50, x1: 250, y: 60 }, Line { x0: 51, x1: 249, y: 99 }]);
        // He stands on it, and hides the middle.
        let him = |x: i32, y: i32| (120..180).contains(&x) && y < 60;
        assert_eq!(choose(find(&px, w, h, 54, him), 14)[0], Line { x0: 50, x1: 250, y: 60 });
        assert!(find(&px, w, h, 54, |_, _| true).is_empty());
    }

    /// Shows a small window for a second: cargo test sees_the_screen -- --ignored --nocapture
    #[test]
    #[ignore]
    fn sees_the_screen() {
        use windows_sys::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
        let wide = crate::os::wide;
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let w = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("Static").as_ptr(), wide("").as_ptr(), WS_POPUP, 200, 200, 420, 260, null_mut(), null_mut(), null_mut(), std::ptr::null());
            for (x, y, l) in [(40, 60, 160), (220, 140, 170)] { CreateWindowExW(0, wide("Button").as_ptr(), wide("OK").as_ptr(), WS_CHILD | WS_VISIBLE, x, y, l, 40, w, null_mut(), null_mut(), std::ptr::null()); }
            ShowWindow(w, SW_SHOWNOACTIVATE);
            for _ in 0..60 {
                let mut m: MSG = zeroed();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            let all = look(RECT { left: 200, top: 200, right: 620, bottom: 460 }, zeroed(), 3);
            DestroyWindow(w);
            println!("{all:?}");
            for (x0, y) in [(240, 260), (420, 340)] { assert!(all.iter().any(|l| (l.y - y).abs() < 4 && (l.x0 - x0).abs() < 10), "nothing at {x0}, {y}") }
            // How long a whole look takes. Only the number of edges is told.
            let clock = std::time::Instant::now();
            let n = look(RECT { left: 100, top: 100, right: 1120, bottom: 820 }, zeroed(), 3).len();
            println!("{n} edges in a large part of the screen, in {:?}", clock.elapsed());
        }
    }
}
