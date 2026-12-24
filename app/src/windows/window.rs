//! What only the window on Windows needs.
use super::clear_leftovers;
use std::{fs, path::Path, thread::sleep, time::Duration};
use tao::event_loop::{EventLoop, EventLoopBuilder, EventLoopWindowTarget};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use wry::{MemoryUsageLevel, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

pub fn events<T: 'static>(b: &mut EventLoopBuilder<T>) -> EventLoop<T> { b.build() }
pub fn begin() {}
pub fn shown<T: 'static>(_on: &EventLoopWindowTarget<T>, _open: bool) {}

pub fn prepare(b: WindowBuilder) -> WindowBuilder {
    let icon = |size| Icon::from_resource(1, Some(tao::dpi::PhysicalSize::new(size, size))).ok();
    b.with_decorations(false) // the page draws the title bar, to fit the theme
        .with_undecorated_shadow(true)
        .with_window_icon(icon(32))
        .with_taskbar_icon(icon(256))
}

pub fn tray_icon() -> Option<tray_icon::Icon> { tray_icon::Icon::from_resource(1, Some((32, 32))).ok() }

pub fn number(window: &Window) -> isize { window.hwnd() }

/// Lets go of memory while nobody sees the page.
pub fn rest(view: &WebView, away: bool) {
    let _ = view.set_memory_usage_level(if away { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal });
}

pub fn view(b: WebViewBuilder, window: &Window) -> Result<WebView, String> {
    unsafe {
        DwmSetWindowAttribute(window.hwnd() as _, DWMWA_WINDOW_CORNER_PREFERENCE as _, &DWMWCP_ROUND as *const _ as _, 4);
    }
    // The first is what wry always asks for. The rest saves the memory of the graphics
    // card's part, which a page this simple does not need.
    const LIGHT: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --disable-software-rasterizer";
    let b = b.with_browser_accelerator_keys(false).with_additional_browser_args(LIGHT);
    #[cfg(debug_assertions)]
    let b = match std::env::var("COMPANION_DEBUG") {
        Ok(port) => b.with_additional_browser_args(format!("{LIGHT} --remote-debugging-port={port} --remote-allow-origins=*")),
        Err(_) => b,
    };
    b.build(window).map_err(|e| e.to_string())
}

/// After a crash, the old window still holds on to the files in its folder. This opens a
/// new one, and clears the old one away first if it has to. Fails with what to tell.
pub fn insist<T>(folder: &Path, mut open: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let mine = folder.join("grodd.pid"); // whose window it is
    let busy = |e: &str| e.contains("0x800700AA");
    let mut tries = 0;
    loop {
        match open() {
            Ok(o) => { let _ = fs::write(&mine, std::process::id().to_string()); return Ok(o) }
            Err(e) if busy(&e) && tries < 10 => {
                if tries == 0 { clear_leftovers(fs::read_to_string(&mine).ok().and_then(|id| id.parse().ok()).unwrap_or(0)) }
                tries += 1;
                sleep(Duration::from_millis(300));
            }
            Err(e) if busy(&e) => return Err("The window from last time did not close. Restart the PC, then open Grodd again.".into()),
            Err(e) => return Err(format!("The window could not open. It needs WebView2, a free part of Windows. You do not need the Edge browser.\n\n{e}")),
        }
    }
}
