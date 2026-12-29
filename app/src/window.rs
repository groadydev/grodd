//! The window, its own title bar, and the icon next to the clock.
use crate::os::{self, alert, browse, Bell};
use crate::{App, NAME};
use serde_json::Value;
use std::{borrow::Cow, path::PathBuf, sync::Arc, thread};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{ResizeDirection, Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use wry::http::{header::CONTENT_TYPE, Request, Response};
use wry::{WebContext, WebView, WebViewBuilder};

/// The page, all of it inside the program.
const FILES: [(&str, &str, &[u8]); 5] = [
    ("/", "text/html; charset=utf-8", include_bytes!("../ui/index.html")),
    ("/app.css", "text/css; charset=utf-8", include_bytes!("../ui/app.css")),
    ("/app.js", "text/javascript; charset=utf-8", include_bytes!("../ui/app.js")),
    ("/companion.js", "text/javascript; charset=utf-8", include_bytes!("../../design/companion.js")),
    ("/icon.png", "image/png", include_bytes!("../../images/icon.png")),
];
const PAGE: &str = if cfg!(windows) { "http://companion.localhost/" } else { "companion://localhost/" };

enum Ask { Show, Quit, Roam, Tick, Page(String) }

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
        os::window::rest(&self.view, away);
    }
}

fn open(app: &Arc<App>, on: &EventLoopWindowTarget<Ask>, tell: &EventLoopProxy<Ask>, web: &mut WebContext) -> Result<Open, String> {
    let window = os::window::prepare(WindowBuilder::new()
        .with_title(NAME)
        .with_inner_size(LogicalSize::new(1060.0, 760.0))
        .with_min_inner_size(LogicalSize::new(560.0, 420.0))
        .with_visible(false))                // until the page is drawn
        .build(on)
        .map_err(|e| e.to_string())?;
    if let Some(monitor) = window.current_monitor() {
        let (screen, own) = (monitor.size(), window.outer_size());
        let middle = |all: u32, part: u32| (all.saturating_sub(part) / 2) as i32;
        window.set_outer_position(tao::dpi::PhysicalPosition::new(monitor.position().x + middle(screen.width, own.width), monitor.position().y + middle(screen.height, own.height)));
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
        .with_url(PAGE);
    let view = os::window::view(builder, &window)?;
    here.window.store(os::window::number(&window), std::sync::atomic::Ordering::Relaxed);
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
    let mut events = EventLoopBuilder::<Ask>::with_user_event();
    let events = os::window::events(&mut events);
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
    let roam_item = CheckMenuItem::new("Out on the desktop", true, false, None);
    let _ = menu.append(&show_item);
    if cfg!(windows) { let _ = menu.append(&roam_item); }
    let _ = menu.append_items(&[&PredefinedMenuItem::separator(), &quit_item]);
    let t = tell.clone();
    let (quit, roam) = (quit_item.id().clone(), roam_item.id().clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let _ = t.send_event(if e.id == quit { Ask::Quit } else if e.id == roam { Ask::Roam } else { Ask::Show });
    })));
    let t = tell.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = t.send_event(Ask::Show); }
        // The menu is about to open, so the tick in it has to be right.
        if let TrayIconEvent::Click { button: MouseButton::Right, button_state: MouseButtonState::Down, .. } = e { let _ = t.send_event(Ask::Tick); }
    }));

    let mut web = None::<WebContext>;
    let mut menu = Some(menu);
    let (mut tray, mut current): (_, Option<Open>) = (None, None);
    events.run(move |event, on, flow| {
        *flow = ControlFlow::Wait;
        let mut wanted = false;
        match event {
            Event::NewEvents(StartCause::Init) => {
                os::window::begin();
                let icon = os::window::tray_icon();
                let mut b = TrayIconBuilder::new().with_tooltip(NAME).with_menu_on_left_click(false);
                if let Some(menu) = menu.take() { b = b.with_menu(Box::new(menu)) }
                if let Some(icon) = icon { b = b.with_icon(icon) }
                tray = b.build().ok();
                wanted = show;
            }
            Event::UserEvent(Ask::Show) => wanted = true,
            Event::UserEvent(Ask::Roam) => { let _ = app.change(|s| s.with(&serde_json::json!({"view": if s.text("view") == "walk" { "character" } else { "walk" }}))); }
            Event::UserEvent(Ask::Tick) => roam_item.set_checked(app.settings().text("view") == "walk"),
            Event::UserEvent(Ask::Quit) => { crate::os::health::stop(); tray = None; *flow = ControlFlow::Exit }
            Event::UserEvent(Ask::Page(what)) => match &*what {
                "close" => { current = None; os::window::shown(on, false) } // the companion itself carries on
                "quit" => { crate::os::health::stop(); tray = None; *flow = ControlFlow::Exit }
                _ => if let Some(o) = &current { obey(o, &what) },
            },
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => { current = None; os::window::shown(on, false) }
            Event::Reopen { .. } => wanted = true,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => if let Some(o) = &mut current { o.rest() },
            _ => {}
        }
        if wanted {
            os::window::shown(on, true);
            if let Some(o) = &current {
                o.window.set_minimized(false);
                o.window.set_visible(true);
                o.window.set_focus();
            } else {
                // Linux wants a new one of these for every window.
                if cfg!(target_os = "linux") { web = None }
                let web = web.get_or_insert_with(|| WebContext::new(Some(folder.clone())));
                match os::window::insist(&folder, || open(&app, on, &tell, web)) {
                    Ok(o) => current = Some(o),
                    Err(e) => alert(&e),
                }
            }
        }
        let _ = &tray;
    });
}
