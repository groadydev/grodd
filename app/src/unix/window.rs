//! What the window needs on Linux and macOS.
use std::path::Path;
use wry::WebView;

pub fn picture(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let p = image::load_from_memory(include_bytes!("../../../images/icon.png")).ok()?;
    Some((p.resize(size, size, image::imageops::FilterType::Triangle).to_rgba8().into_raw(), size, size))
}
pub fn tray_icon() -> Option<tray_icon::Icon> { let (p, w, h) = picture(32)?; tray_icon::Icon::from_rgba(p, w, h).ok() }

pub fn rest(_view: &WebView, _away: bool) {}

/// Opens the window. Fails with what to tell.
pub fn insist<T>(_folder: &Path, mut open: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    open().map_err(|e| format!("The window could not open.\n\n{e}"))
}
