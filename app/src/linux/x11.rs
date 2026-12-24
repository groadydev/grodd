//! The windows as X11 tells them. Under Wayland that is only for programs made for X11,
//! which most games are.
use super::program_of;
use crate::Program;
use std::{env, sync::Mutex, time::{Duration, Instant}};
use x11rb::{connection::Connection, errors::ReplyError, protocol::{screensaver::ConnectionExt as _, xproto::{Atom, AtomEnum, ConnectionExt as _, Window}}, rust_connection::RustConnection};

#[derive(Default)]
pub struct Shown { pub windows: Vec<Program>, pub front: Option<Program>, pub idle: Option<f64> }

struct Screen { to: RustConnection, root: Window, atoms: [Atom; 5] }

impl Screen {
    fn open() -> Option<Screen> {
        env::var_os("DISPLAY")?;
        let (to, n) = x11rb::connect(None).ok()?;
        let root = to.setup().roots.get(n)?.root;
        let atom = |name: &str| Some(to.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
        let atoms = [atom("_NET_CLIENT_LIST")?, atom("_NET_ACTIVE_WINDOW")?, atom("_NET_WM_NAME")?, atom("_NET_WM_PID")?, atom("UTF8_STRING")?];
        Some(Screen { to, root, atoms })
    }

    fn look(&self) -> Result<Shown, ReplyError> {
        let [list, active, name, pid, utf8] = self.atoms;
        let ids = |window, what, kind: Atom, most| -> Result<Vec<u32>, ReplyError> {
            Ok(self.to.get_property(false, window, what, kind, 0, most)?.reply()?.value32().map(|v| v.collect()).unwrap_or_default())
        };
        let text = |window, what, kind: Atom| -> Result<String, ReplyError> {
            Ok(String::from_utf8_lossy(&self.to.get_property(false, window, what, kind, 0, 128)?.reply()?.value).trim_end_matches('\0').into())
        };
        let front = ids(self.root, active, AtomEnum::WINDOW.into(), 1)?.first().copied().filter(|w| *w != 0);
        let mut out = Shown::default();
        for w in ids(self.root, list, AtomEnum::WINDOW.into(), 1024)? {
            // A window can close while we look.
            let one = || -> Result<Program, ReplyError> {
                let mut title = text(w, name, utf8)?;
                if title.is_empty() { title = text(w, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())? }
                let process = ids(w, pid, AtomEnum::CARDINAL.into(), 1)?.first().copied().unwrap_or(0);
                let (folder, exe) = match program_of(process).filter(|_| process != 0) {
                    Some(p) => p,
                    None => (String::new(), text(w, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())?.split('\0').next_back().unwrap_or("").into()),
                };
                Ok(Program { exe, title, folder, process })
            };
            match one() {
                Ok(p) => { if front == Some(w) { out.front = Some(p.clone()) } out.windows.push(p) }
                Err(ReplyError::ConnectionError(e)) => return Err(e.into()),
                Err(_) => {}
            }
        }
        out.idle = self.to.screensaver_query_info(self.root)?.reply().ok().map(|i| i.ms_since_user_input as f64 / 1000.0);
        Ok(out)
    }
}

pub fn look() -> Shown {
    static OPEN: Mutex<(Option<Screen>, Option<Instant>)> = Mutex::new((None, None));
    let mut open = OPEN.lock().unwrap();
    if open.0.is_none() && open.1.is_none_or(|at| at.elapsed() > Duration::from_secs(10)) { *open = (Screen::open(), Some(Instant::now())) }
    match open.0.as_ref().map(Screen::look) {
        Some(Ok(shown)) => shown,
        Some(Err(_)) => { open.0 = None; Shown::default() }
        None => Shown::default(),
    }
}
