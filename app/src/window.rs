//! The window, its own title bar, and the icon next to the clock.
use crate::windows::{clear_leftovers, alert, browse, Bell};
use crate::{App, NAME};
use serde_json::Value;
use std::{borrow::Cow, path::PathBuf, sync::Arc, thread};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, ResizeDirection, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use wry::http::{header::CONTENT_TYPE, Request, Response};
use wry::{MemoryUsageLevel, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// The page, all of it inside the program.
const FILES: [(&str, &str, &[u8]); 5] = [
    ("/", "text/html; charset=utf-8", include_bytes!("../ui/index.html")),
    ("/app.css", "text/css; charset=utf-8", include_bytes!("../ui/app.css")),
    ("/app.js", "text/javascript; charset=utf-8", include_bytes!("../ui/app.js")),
    ("/companion.js", "text/javascript; charset=utf-8", include_bytes!("../../design/companion.js")),
    ("/icon.png", "image/png", include_bytes!("../../images/icon.png")),
];
const PAGE: &str = "http://companion.localhost/";

enum Ask { Show, Quit, Page(String) }

fn respond(app: &Arc<App>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let reply = |status: u16, kind: &str, body: Cow<'static, [u8]>| Response::builder().status(status).header(CONTENT_TYPE, kind)
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'")
        .body(body).unwrap();
    let path = request.uri().path();
    if let Some((_, kind, file)) = FILES.iter().find(|f| f.0 == path) { return reply(200, kind, Cow::Borrowed(file)) }
    let Some(name) = path.strip_prefix("/api/") else { return reply(404, "text/plain", Cow::Borrowed(b"")) };
    let asked: Value = serde_json::from_slice(request.body()).unwrap_or(Value::Null);
    let (status, body) = match app.answer(name, &asked) {
        Ok(v) => (200, v),
        Err(e) => (400, serde_json::json!({"error": e})),
    };
    reply(status, "application/json", Cow::Owned(body.to_string().into_bytes()))
}

struct Open { view: WebView, window: Window, away: bool }
impl Open {
    /// Minimised, nobody sees the page, so it stops drawing and lets go of memory.
    fn rest(&mut self) {
        let away = self.window.is_minimized();
        if away == self.away { return }
        self.away = away;
        let _ = self.view.set_visible(!away);
        let _ = self.view.set_memory_usage_level(if away { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal });
    }
}

fn open(app: &Arc<App>, on: &EventLoopWindowTarget<Ask>, tell: &EventLoopProxy<Ask>, web: &mut WebContext) -> Result<Open, String> {
    let icon = |size| Icon::from_resource(1, Some(tao::dpi::PhysicalSize::new(size, size))).ok();
    let window = WindowBuilder::new()
        .with_title(NAME)
        .with_inner_size(LogicalSize::new(1060.0, 760.0))
        .with_min_inner_size(LogicalSize::new(560.0, 420.0))
        .with_decorations(false)             // the page draws the title bar, to fit the theme
        .with_undecorated_shadow(true)
        .with_visible(false)                 // until the page is drawn
        .with_window_icon(icon(32))
        .with_taskbar_icon(icon(256))
        .build(on)
        .map_err(|e| e.to_string())?;
    if let Some(monitor) = window.current_monitor() {
        let (screen, own) = (monitor.size(), window.outer_size());
        let middle = |all: u32, part: u32| (all.saturating_sub(part) / 2) as i32;
        window.set_outer_position(tao::dpi::PhysicalPosition::new(monitor.position().x + middle(screen.width, own.width), monitor.position().y + middle(screen.height, own.height)));
    }
    unsafe {
        DwmSetWindowAttribute(window.hwnd() as _, DWMWA_WINDOW_CORNER_PREFERENCE as _, &DWMWCP_ROUND as *const _ as _, 4);
    }
    let (here, app, tell) = (app, app.clone(), tell.clone());
    let builder = WebViewBuilder::new_with_web_context(web)
        .with_asynchronous_custom_protocol("companion".into(), move |_, request, responder| {
            let app = app.clone();
            thread::spawn(move || responder.respond(respond(&app, &request)));
        })
        .with_ipc_handler(move |request| { let _ = tell.send_event(Ask::Page(request.body().clone())); })
        .with_navigation_handler(|url| url.starts_with(PAGE))
        .with_new_window_req_handler(|url, _| {
            if url.starts_with("https://") { browse(&url) }
            wry::NewWindowResponse::Deny
        })
        .with_browser_accelerator_keys(false)
        .with_url(PAGE);
    // The first is what wry always asks for. The rest saves the memory of the graphics
    // card's part, which a page this simple does not need.
    const LIGHT: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --disable-software-rasterizer";
    let builder = builder.with_additional_browser_args(LIGHT);
    #[cfg(debug_assertions)]
    let builder = match std::env::var("COMPANION_DEBUG") {
        Ok(port) => builder.with_additional_browser_args(format!("{LIGHT} --remote-debugging-port={port} --remote-allow-origins=*")),
        Err(_) => builder,
    };
    let view = builder.build(&window).map_err(|e| e.to_string())?;
    here.window.store(window.hwnd(), std::sync::atomic::Ordering::Relaxed);
    Ok(Open { view, window, away: false })
}

/// What the page's own title bar and edges ask for.
fn obey(o: &Open, what: &str) {
    let w = &o.window;
    match what {
        "ready" => { w.set_visible(true); w.set_focus(); let _ = o.view.focus(); }
        "drag" => { let _ = w.drag_window(); }
        "minimize" => w.set_minimized(true),
        "maximize" => w.set_maximized(!w.is_maximized()),
        _ => {
            use ResizeDirection::*;
            let edge = match what { "n" => North, "s" => South, "e" => East, "w" => West, "ne" => NorthEast, "nw" => NorthWest, "se" => SouthEast, "sw" => SouthWest, _ => return };
            if !w.is_maximized() { let _ = w.drag_resize_window(edge); }
        }
    }
}

pub fn run(app: Arc<App>, bell: Bell, stop: Bell, folder: PathBuf, show: bool) {
    let events = EventLoopBuilder::<Ask>::with_user_event().build();
    let tell = events.create_proxy();
    let t = tell.clone();
    thread::spawn(move || loop {
        bell.wait();
        let _ = t.send_event(Ask::Show);
    });

    let t = tell.clone();
    thread::spawn(move || {
        stop.wait();
        let _ = t.send_event(Ask::Quit);
    });

    let (menu, show_item, quit_item) = (Menu::new(), MenuItem::new(format!("Open {NAME}"), true, None), MenuItem::new("Quit", true, None));
    let _ = menu.append_items(&[&show_item, &PredefinedMenuItem::separator(), &quit_item]);
    let t = tell.clone();
    let quit = quit_item.id().clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let _ = t.send_event(if e.id == quit { Ask::Quit } else { Ask::Show });
    })));
    let t = tell.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = t.send_event(Ask::Show); }
    }));

    let mine = folder.join("grodd.pid"); // whose window it is
    let mut web = WebContext::new(Some(folder));
    let mut menu = Some(menu);
    let (mut tray, mut current): (_, Option<Open>) = (None, None);
    events.run(move |event, on, flow| {
        *flow = ControlFlow::Wait;
        let mut wanted = false;
        match event {
            Event::NewEvents(StartCause::Init) => {
                let icon = tray_icon::Icon::from_resource(1, Some((32, 32))).ok();
                let mut b = TrayIconBuilder::new().with_tooltip(NAME).with_menu_on_left_click(false);
                if let Some(menu) = menu.take() { b = b.with_menu(Box::new(menu)) }
                if let Some(icon) = icon { b = b.with_icon(icon) }
                tray = b.build().ok();
                wanted = show;
            }
            Event::UserEvent(Ask::Show) => wanted = true,
            Event::UserEvent(Ask::Quit) => { crate::health::stop(); tray = None; *flow = ControlFlow::Exit }
            Event::UserEvent(Ask::Page(what)) => match &*what {
                "close" => current = None,   // the companion itself carries on
                "quit" => { crate::health::stop(); tray = None; *flow = ControlFlow::Exit }
                _ => if let Some(o) = &current { obey(o, &what) },
            },
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => current = None,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => if let Some(o) = &mut current { o.rest() },
            _ => {}
        }
        if wanted {
            if let Some(o) = &current {
                o.window.set_minimized(false);
                o.window.set_visible(true);
                o.window.set_focus();
            } else {
                // After a crash, the old window still holds on to the files.
                let busy = |e: &str| e.contains("0x800700AA");
                let mut tries = 0;
                let opened = loop {
                    match open(&app, on, &tell, &mut web).map_err(|e| e.to_string()) {
                        Err(e) if busy(&e) && tries < 10 => {
                            if tries == 0 { clear_leftovers(std::fs::read_to_string(&mine).ok().and_then(|id| id.parse().ok()).unwrap_or(0)) }
                            tries += 1;
                            std::thread::sleep(std::time::Duration::from_millis(300));
                        }
                        done => break done,
                    }
                };
                match opened {
                    Ok(o) => { let _ = std::fs::write(&mine, std::process::id().to_string()); current = Some(o) }
                    Err(e) if busy(&e) => alert("The window from last time did not close. Restart the PC, then open Grodd again."),
                    Err(e) => alert(&format!("The window could not open. It needs WebView2, a free part of Windows. You do not need the Edge browser.\n\n{e}")),
                }
            }
        }
        let _ = &tray;
    });
}
