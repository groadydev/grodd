//! What only the window on Linux needs.
pub use crate::unix::window::{insist, picture, rest, tray_icon};
use tao::event_loop::{EventLoop, EventLoopBuilder, EventLoopWindowTarget};
use tao::platform::unix::{EventLoopBuilderExtUnix, WindowExtUnix};
use tao::window::{Icon, Window, WindowBuilder};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix};

/// The name ties the window to the icon in the menu.
pub fn events<T: 'static>(b: &mut EventLoopBuilder<T>) -> EventLoop<T> { b.with_app_id("com.groadydev.grodd").build() }
pub fn begin() {}
pub fn shown<T: 'static>(_on: &EventLoopWindowTarget<T>, _open: bool) {}

pub fn prepare(b: WindowBuilder) -> WindowBuilder {
    b.with_decorations(false) // the page draws the title bar, to fit the theme
        .with_window_icon(picture(128).and_then(|(p, w, h)| Icon::from_rgba(p, w, h).ok()))
}

pub fn number(_window: &Window) -> isize { 0 }

pub fn view(b: WebViewBuilder, window: &Window) -> Result<WebView, String> {
    b.build_gtk(window.default_vbox().ok_or("There is no place for the page")?).map_err(|e| e.to_string())
}
