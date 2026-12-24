//! What only the window on macOS needs.
pub use crate::unix::window::{insist, rest, tray_icon};
use tao::dpi::LogicalPosition;
use tao::event_loop::{EventLoop, EventLoopBuilder, EventLoopWindowTarget};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS, EventLoopWindowTargetExtMacOS, WindowBuilderExtMacOS};
use tao::window::{Window, WindowBuilder};
use tray_icon::menu::{Menu, PredefinedMenuItem, Submenu};
use wry::{WebView, WebViewBuilder};

/// It only has a place in the Dock while its window is open.
pub fn events<T: 'static>(b: &mut EventLoopBuilder<T>) -> EventLoop<T> {
    let mut events = b.build();
    events.set_activation_policy(ActivationPolicy::Accessory);
    events
}
pub fn shown<T: 'static>(on: &EventLoopWindowTarget<T>, open: bool) {
    on.set_activation_policy_at_runtime(if open { ActivationPolicy::Regular } else { ActivationPolicy::Accessory });
}

/// Without a menu bar, copy and paste do not work in the window.
pub fn begin() {
    let (own, edit, window) = (Submenu::new(crate::NAME, true), Submenu::new("Edit", true), Submenu::new("Window", true));
    let line = PredefinedMenuItem::separator;
    let _ = own.append_items(&[&PredefinedMenuItem::hide(None), &PredefinedMenuItem::hide_others(None), &line(), &PredefinedMenuItem::quit(None)]);
    let _ = edit.append_items(&[&PredefinedMenuItem::undo(None), &PredefinedMenuItem::redo(None), &line(), &PredefinedMenuItem::cut(None), &PredefinedMenuItem::copy(None), &PredefinedMenuItem::paste(None), &PredefinedMenuItem::select_all(None)]);
    let _ = window.append_items(&[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::close_window(None)]);
    let all = Menu::new();
    let _ = all.append_items(&[&own, &edit, &window]);
    all.init_for_nsapp();
    std::mem::forget(all); // it is there for as long as the program is
}

/// With macOS's own three buttons, on the page's title bar.
pub fn prepare(b: WindowBuilder) -> WindowBuilder {
    b.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true).with_traffic_light_inset(LogicalPosition::new(14.0, 20.0))
}

pub fn number(_window: &Window) -> isize { 0 }

pub fn view(b: WebViewBuilder, window: &Window) -> Result<WebView, String> { b.build(window).map_err(|e| e.to_string()) }
