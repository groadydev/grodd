//! The windows as Wayland tells them, and how long you have been away. Raspberry Pi's
//! desktop, Sway, Hyprland and others tell about windows. GNOME and KDE only tell about
//! programs made for X11, which the other file is for.
use super::notices::bus;
use std::{env, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex, Once}, thread::{sleep, spawn}, time::{Duration, Instant}};
use wayland_client::{backend::ObjectId, event_created_child, globals::{registry_queue_init, GlobalListContents}, protocol::{wl_registry::WlRegistry, wl_seat::WlSeat}, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1::{self, ExtIdleNotificationV1}, ext_idle_notifier_v1::ExtIdleNotifierV1};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1}, zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1}};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Window { pub app: String, pub title: String, pub front: bool }
/// None for what this desktop does not tell.
#[derive(Clone, Default)]
pub struct Shown { pub windows: Option<Vec<Window>>, pub idle: Option<f64> }

/// Away only counts after this long.
const AWAY: Duration = Duration::from_secs(2);

/// What it told so far. `away` is since when, once it tells that at all.
#[derive(Default)]
struct Told { windows: Option<Vec<(ObjectId, Window)>>, away: Option<Option<Instant>> }
static TOLD: Mutex<Told> = Mutex::new(Told { windows: None, away: None });

pub fn look() -> Shown {
    static START: Once = Once::new();
    START.call_once(|| if env::var_os("WAYLAND_DISPLAY").is_some() {
        spawn(|| loop {
            let _ = follow();
            *TOLD.lock().unwrap() = Told::default();
            sleep(Duration::from_secs(10));
        });
    });
    let told = TOLD.lock().unwrap();
    Shown { windows: told.windows.as_ref().map(|all| all.iter().map(|w| w.1.clone()).collect()), idle: told.away.map(|a| a.map_or(0.0, |at| at.elapsed().as_secs_f64())) }
}

/// GNOME has a way of its own to ask that.
pub fn gnome_idle() -> Option<f64> {
    static NO: AtomicBool = AtomicBool::new(false);
    if NO.load(Relaxed) || env::var_os("WAYLAND_DISPLAY").is_none() { return None }
    let ask = || -> zbus::Result<u64> { bus()?.call_method(Some("org.gnome.Mutter.IdleMonitor"), "/org/gnome/Mutter/IdleMonitor/Core", Some("org.gnome.Mutter.IdleMonitor"), "GetIdletime", &())?.body().deserialize() };
    let found = ask().ok();
    if found.is_none() { NO.store(true, Relaxed) }
    found.map(|ms| ms as f64 / 1000.0)
}

struct Reader;

fn follow() -> Result<(), Box<dyn std::error::Error>> {
    let to = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Reader>(&to)?;
    let q = queue.handle();
    let windows = globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(&q, 1..=3, ());
    let away = globals.bind::<ExtIdleNotifierV1, _, _>(&q, 1..=1, ()).ok().zip(globals.bind::<WlSeat, _, _>(&q, 1..=1, ()).ok()).map(|(n, seat)| n.get_idle_notification(AWAY.as_millis() as u32, &seat, &q, ()));
    if windows.is_err() && away.is_none() { loop { std::thread::park() } } // this desktop never will
    {
        let mut told = TOLD.lock().unwrap();
        if windows.is_ok() { told.windows = Some(Vec::new()) }
        if away.is_some() { told.away = Some(None) }
    }
    loop { queue.blocking_dispatch(&mut Reader)?; }
}

fn change(id: ObjectId, act: impl FnOnce(&mut Window)) {
    if let Some((_, w)) = TOLD.lock().unwrap().windows.iter_mut().flatten().find(|w| w.0 == id) { act(w) }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Reader {
    fn event(_: &mut Self, _: &ZwlrForeignToplevelManagerV1, event: manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            manager::Event::Toplevel { toplevel } => if let Some(all) = &mut TOLD.lock().unwrap().windows { all.push((toplevel.id(), Window::default())) },
            manager::Event::Finished => TOLD.lock().unwrap().windows = None,
            _ => {}
        }
    }
    event_created_child!(Reader, ZwlrForeignToplevelManagerV1, [manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())]);
}
impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Reader {
    fn event(_: &mut Self, w: &ZwlrForeignToplevelHandleV1, event: handle::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            handle::Event::Title { title } => change(w.id(), |w| w.title = title),
            handle::Event::AppId { app_id } => change(w.id(), |w| w.app = app_id),
            // Numbers of four bytes, of which 2 is for the one you use.
            handle::Event::State { state } => change(w.id(), |w| w.front = state.chunks_exact(4).any(|s| s == 2u32.to_ne_bytes())),
            handle::Event::Closed => {
                if let Some(all) = &mut TOLD.lock().unwrap().windows { all.retain(|o| o.0 != w.id()) }
                w.destroy();
            }
            _ => {}
        }
    }
}
impl Dispatch<ExtIdleNotificationV1, ()> for Reader {
    fn event(_: &mut Self, _: &ExtIdleNotificationV1, event: ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        TOLD.lock().unwrap().away = Some(match event { ext_idle_notification_v1::Event::Idled => Instant::now().checked_sub(AWAY), _ => None });
    }
}
macro_rules! quiet { ($($what:ty: $data:ty),*) => { $(impl Dispatch<$what, $data> for Reader {
    fn event(_: &mut Self, _: &$what, _: <$what as Proxy>::Event, _: &$data, _: &Connection, _: &QueueHandle<Self>) {}
})* } }
quiet!(WlRegistry: GlobalListContents, WlSeat: (), ExtIdleNotifierV1: ());
