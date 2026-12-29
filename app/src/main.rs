//! The companion's helper app. It lives next to the clock, and
//! its window is only there while you use it.
//!
//!     --background   start without opening the window
//!     --quit         close the copy that is running, for the installer
#![windows_subsystem = "windows"]

mod arduino;
mod beat;
mod browser;
mod cover;
mod craft;
mod engine;
mod health;
mod minecraft;
mod mods;
mod notices;
mod pico;
#[cfg_attr(not(windows), allow(dead_code))] // only Windows has a way out so far
mod roam;
mod settings;
mod songs;
mod sound;
#[cfg(test)]
mod uno;
mod update;
mod weather;
mod window;
mod watch;
// What each system does in its own way. All of them have the same functions.
#[cfg_attr(windows, path = "windows/mod.rs")]
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
#[cfg_attr(target_os = "macos", path = "mac/mod.rs")]
mod os;
#[cfg(unix)]
mod unix;

use engine::{Engine, State};
use serde_json::{json, Value};
use settings::{plain, Settings};
use std::{env, fs, path::PathBuf, sync::{atomic::{AtomicI32, AtomicIsize, Ordering}, Arc, Condvar, Mutex}, thread, time::{Duration, Instant}};
use watch::Found;
use weather::Weather;

const NAME: &str = "Grodd";
/// What it was called up to version 1.6.0.
const OLD_NAME: &str = "Desktop Companion";

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Program { pub exe: String, pub title: String, pub folder: String, pub process: u32 }

/// What is open right now. `pad` is how long ago a controller was used, in seconds
/// like `idle`, and `games` are the files Windows knows to be games. `call` is 1 in a call,
/// and 2 when nobody hears you there.
#[derive(Clone, Default)]
pub struct Seen { pub front: Option<Program>, pub open: Vec<Program>, pub idle: f64, pub pad: Option<f64>, pub games: Arc<Vec<String>>, pub music: Option<sound::Music>, pub call: u8, pub craft: Option<craft::Craft>, pub health: Option<health::Health> }

#[derive(Clone, Copy)]
pub struct Today { pub hour: u16, pub minute: u16, pub weekday: u16, pub day: u16, pub month: u16, pub year: u16 }

/// Counts something, and lets threads wait for the next one.
#[derive(Default)]
pub struct Signal(Mutex<u64>, Condvar);
impl Signal {
    fn ring(&self) {
        *self.0.lock().unwrap() += 1;
        self.1.notify_all();
    }
    fn wait(&self, seen: u64, most: Duration) -> u64 {
        *self.1.wait_timeout_while(self.0.lock().unwrap(), most, |n| *n == seen).unwrap().0
    }
}

/// The buttons on the Pico or Arduino, by what they say when they are pressed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button { View, Previous, Pause, Next }
impl Button {
    pub fn named(name: &str) -> Option<Button> {
        Some(match name { "button" => Button::View, "previous" => Button::Previous, "pause" => Button::Pause, "next" => Button::Next, _ => return None })
    }
}

pub struct App {
    file: PathBuf,
    start: Instant,
    settings: Mutex<Settings>,
    engine: Mutex<Engine>,
    weather: Mutex<Weather>,
    /// What is playing, how controllers looked last, and which games Windows knows.
    music: Mutex<Option<sound::Music>>,
    /// The program it listened to last, which the music buttons are for.
    pub player: Mutex<String>,
    /// The app's own window, or 0.
    pub window: AtomicIsize,
    /// Songs it knows, and how much faster you just asked it to nod: -1 for half the speed.
    pub songs: Mutex<songs::Songs>,
    pub speed: AtomicI32,
    pads: Mutex<os::Pads>,
    games: Mutex<(f64, Arc<Vec<String>>)>,
    /// What the Minecraft mod told and when, whether you are in a call, and how the PC is doing.
    pub craft: Mutex<Option<(craft::Craft, f64)>>,
    pub call: Mutex<u8>,
    pub health: Mutex<health::Watch>,
    pub notices: Mutex<notices::Notices>,
    pub jobs: Mutex<mods::Jobs>,
    pub pico: Mutex<pico::Pico>,
    pub arduino: Mutex<arduino::Arduino>,
    pub update: Mutex<update::Update>,
    pub state: Mutex<State>,
    /// Rings when there is a new state, and when the settings changed.
    pub changed: Signal,
    asked: Signal,
}

impl App {
    fn new(folder: PathBuf) -> App {
        let file = folder.join("settings.json");
        let settings = Settings::load(&file);
        if !file.exists() { let _ = settings.save(&file); } // before the window makes its folder
        App {
            settings: Mutex::new(settings), file, start: Instant::now(), engine: Default::default(), weather: Default::default(),
            songs: Mutex::new(songs::Songs::load(folder.join("songs.json"))), speed: Default::default(), music: Default::default(), player: Default::default(), window: Default::default(), pads: Default::default(), games: Default::default(), update: Default::default(), craft: Default::default(), call: Default::default(), health: Default::default(), notices: Default::default(), jobs: Default::default(), pico: Default::default(), arduino: Default::default(), state: Default::default(), changed: Default::default(), asked: Default::default(),
        }
    }
    /// Seconds that never jump. They start high, so "long ago" fits before them.
    pub fn now(&self) -> f64 {
        1e6 + self.start.elapsed().as_secs_f64()
    }
    fn folder(&self) -> &std::path::Path {
        self.file.parent().unwrap()
    }
    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// Called with what is playing, and with None when it stops.
    pub fn hear(&self, music: Option<sound::Music>) {
        *self.music.lock().unwrap() = music;
        self.asked.ring();
    }

    /// Something is new, so look again right away.
    pub fn wake(&self) { self.asked.ring() }

    /// An app has a new notification.
    pub fn notify(&self, name: &str) {
        let playing = self.state.lock().unwrap().playing;
        self.engine.lock().unwrap().notify(&self.settings(), name, playing, self.now());
        self.asked.ring();
    }

    fn think(&self) {
        let (s, mut seen, now) = (self.settings(), os::look(), self.now());
        seen.music = self.music.lock().unwrap().clone();
        seen.craft = self.craft.lock().unwrap().filter(|c| now - c.1 < craft::GONE).map(|c| c.0);
        (seen.call, seen.health) = (*self.call.lock().unwrap(), self.health.lock().unwrap().now);
        {
            let mut games = self.games.lock().unwrap();
            if now - games.0 > 30.0 { *games = (now, Arc::new(os::games())) }
            seen.games = games.1.clone();
        }
        // Controllers are only looked at during a game that needs it.
        if s.on("follow") && watch::other_game(&s, &seen).is_some() { seen.pad = self.pads.lock().unwrap().look(now) }
        let weather = if s.on("weather.on") { self.weather.lock().unwrap().current(s.get("weather.town"), now) } else { None };
        {
            // Kept until the state is stored, so an older one never replaces a newer one.
            let mut engine = self.engine.lock().unwrap();
            let state = engine.think(&s, &seen, weather, now, os::today());
            {
                let mut h = self.health.lock().unwrap();
                if state.scene == "pc" { h.want(now) }
                h.play(state.game.filter(|_| seen.craft.is_none())); // Minecraft says it itself
            }
            *self.state.lock().unwrap() = state;
        }
        self.changed.ring();
    }

    /// Keeps the weather fresh. Returns seconds until the next look.
    fn update_weather(&self) -> f64 {
        let s = self.settings();
        let town = s.get("weather.town").clone();
        if !s.on("weather.on") || town.is_null() { return 3600.0 }
        {
            let w = self.weather.lock().unwrap();
            let left = w.at + weather::FRESH - self.now();
            if w.town == town && w.reading.is_some() && left > 0.0 { return left }
        }
        let reading = weather::now(&town);
        let mut w = self.weather.lock().unwrap();
        if reading.is_some() || w.town != town {
            *w = Weather { town, reading, at: self.now(), failed: reading.is_none() };
        } else {
            w.failed = true;
        }
        if reading.is_some() { weather::FRESH } else { 60.0 }
    }

    fn change(&self, new: impl FnOnce(&Settings) -> Settings) -> Result<Value, String> {
        {
            let mut s = self.settings.lock().unwrap();
            *s = new(&s);
            s.save(&self.file).map_err(|e| format!("The settings could not be saved: {e}"))?;
        }
        self.asked.ring();
        Ok(self.everything())
    }

    fn everything(&self) -> Value {
        json!({"system": os::SYSTEM, "settings": self.settings().0, "login": os::at_login(), "mods": mods::status()})
    }

    /// He left for the desktop, or came back.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn set_out(&self, out: bool) {
        self.engine.lock().unwrap().out = out;
        self.think();
    }

    /// A button on the Pico or Arduino, or in the window.
    pub fn press(&self, button: Button) {
        if button != Button::View {
            self.engine.lock().unwrap().touch(self.now());
            self.asked.ring();
            return sound::control(self, button);
        }
        let away = { let s = self.state.lock().unwrap(); s.scene == "away" && !s.look.off };
        if away { // calls him home
            self.engine.lock().unwrap().touch(self.now());
            let _ = self.change(|s| s.with(&json!({"roam": {"on": false}})));
            return self.think();
        }
        let next = self.engine.lock().unwrap().press(&self.settings(), self.now());
        // It changes even when it cannot be saved.
        if let Some(view) = next { let _ = self.change(|s| s.with(&json!({"view": view}))); }
        self.think();
    }

    /// Waves goodbye on the screen, for engine::FAREWELL seconds.
    pub fn farewell(&self) {
        self.engine.lock().unwrap().farewell(self.now());
        self.think();
    }

    /// Answers the window. `name` is what it wants, `q` the details.
    pub fn answer(self: &Arc<Self>, name: &str, q: &Value) -> Result<Value, String> {
        let text = |key: &str| q[key].as_str().unwrap_or("");
        let engine = |act: &dyn Fn(&mut Engine, &Settings, f64)| {
            act(&mut self.engine.lock().unwrap(), &self.settings(), self.now());
            self.asked.ring();
        };
        match name {
            "state" => {
                let mut out = serde_json::to_value(&*self.state.lock().unwrap()).unwrap();
                let music = self.music.lock().unwrap().clone();
                out["music"] = music.map_or(Value::Null, |m| json!({"name": m.name, "title": m.title, "heard": m.heard, "period": m.beat.map(|b| (b.1 * 1000.0).round()), "next": m.beat.map(|b| (b.0 - self.now()).rem_euclid(b.1) * 1000.0)}));
                if q["pc"] == true { self.health.lock().unwrap().want(self.now()) }
                {
                    let h = self.health.lock().unwrap();
                    out["vitals"] = json!(h.now); // health is the one in a game
                    out["barred"] = h.barred.into();
                    out["crafting"] = self.craft.lock().unwrap().is_some_and(|c| self.now() - c.1 < craft::GONE).into();
                    out["calling"] = (*self.call.lock().unwrap()).into();
                    out["trouble"] = self.notices.lock().unwrap().trouble.into();
                    out["jobs"] = mods::jobs(&self.jobs.lock().unwrap());
                }
                let song = self.state.lock().unwrap().song.clone();
                out["song"] = song.map_or(Value::Null, |p| json!({"title": p.song.title, "artist": p.song.artist, "pos": (p.at(self.now()) * 1000.0).round(), "length": (p.song.length * 1000.0).round(), "paused": p.held.is_some(),
                    "cover": p.song.cover.map(|c| c.map(|r| format!("{r:011x}")).to_vec())}));
                out["roam"] = self.settings().on("roam.on").into();
                out["covered"] = os::covered(self.window.load(Ordering::Relaxed)).into();
                out["songs"] = self.songs.lock().unwrap().count().into();
                out["update"] = self.update.lock().unwrap().status();
                out["device"] = self.pico.lock().unwrap().status();
                out["arduino"] = self.arduino.lock().unwrap().status();
                let (s, w) = (self.settings(), self.weather.lock().unwrap());
                out["weather"] = json!({"ready": w.current(s.get("weather.town"), self.now()).is_some(), "error": w.failed.then_some("Can't reach the weather service")});
                return Ok(out);
            }
            "everything" => return Ok(self.everything()),
            "settings" => return self.change(|s| s.with(q)),
            "reset" => return self.change(|_| Settings::default()),
            "login" => {
                os::set_login(q["on"] == true)?;
                return Ok(self.everything());
            }
            "mod" => {
                mods::change(self, text("name"), q["on"] == true)?;
                return Ok(self.everything());
            }
            "towns" => {
                let name = text("name").trim();
                return Ok(json!({"towns": weather::towns(name).ok_or("Can't reach the weather service")?}));
            }
            "programs" => {
                let mut open = os::look().open;
                open.retain(|p| !p.title.is_empty() && !["explorer.exe", "textinputhost.exe", "applicationframehost.exe", "grodd.exe", "desktop companion.exe", "grodd"].contains(&&*p.exe.to_lowercase()));
                open.sort_by_key(|p| p.exe.to_lowercase());
                open.dedup_by_key(|p| p.exe.to_lowercase());
                return Ok(json!({"programs": open.iter().map(|p| json!({"exe": p.exe, "title": p.title})).collect::<Vec<_>>()}));
            }
            "speed" => { self.speed.fetch_add(if q["faster"] == true { 1 } else { -1 }, Ordering::Relaxed); }
            "forget" => self.songs.lock().unwrap().forget(),
            "sounds" => return Ok(json!({"programs": sound::programs().iter().map(|(exe, loud)| json!({"exe": exe, "loud": loud, "known": watch::music_app(&self.settings(), exe).is_some()})).collect::<Vec<_>>()})),
            "say" => engine(&|e, s, now| e.say(s, &plain(text("text")).chars().take(48).collect::<String>(), now)),
            "focus" => {
                engine(&|e, s, now| e.control(s, text("action"), now));
                if text("action") == "start" { self.change(|s| s.with(&json!({"view": "focus"})))?; }
            }
            "press" => self.press(Button::named(text("button")).unwrap_or(Button::View)),
            "hold" => {
                let small = |key: &str, most| q[key].as_u64().filter(|n| *n <= most).map(|n| n as u8);
                let example = Found { wanted: small("wanted", 6), profile: small("profile", 4), dead: q["dead"] == true, mission: q["mission"].as_str().map(plain),
                    health: small("health", 20), night: q["night"] == true, creeper: q["creeper"] == true };
                engine(&|e, _, _| e.hold(q["scene"].as_str(), example.clone()));
            }
            "count_frames" => if !os::health::allow() { return Err("Your computer did not allow that".into()) },
            "notice_settings" => if cfg!(windows) { os::browse("ms-settings:privacy-notifications") },
            "mod_file" => { // for a launcher that it does not find
                let file = self.folder().join("Grodd for Minecraft.jar");
                fs::write(&file, minecraft::MOD).map_err(|e| e.to_string())?;
                os::reveal(&file);
            }
            "check" => {
                let app = self.clone();
                thread::spawn(move || update::check(&app, false));
            }
            "look" => {
                let app = self.clone();
                thread::spawn(move || update::look(&app));
            }
            "update" => {
                let app = self.clone();
                thread::spawn(move || update::install(app));
            }
            "install" => {
                let app = self.clone();
                thread::spawn(move || pico::install(app, false));
            }
            "mourn" => engine(&|e, _, now| e.mourn(q["on"] == true, now)),
            "wipe" => {
                let app = self.clone();
                thread::spawn(move || pico::install(app, true));
            }
            "install_arduino" => arduino::install(self, false),
            "wipe_arduino" => arduino::install(self, true),
            _ => return Err("Unknown request".into()),
        }
        Ok(json!({}))
    }
}

/// Brings the settings and songs along from the folder with the old name, and clears
/// away what it made there itself. Anything else in there stays.
fn move_in(old: &std::path::Path, new: &std::path::Path) {
    if !old.is_dir() { return }
    let _ = fs::create_dir_all(new);
    for file in ["settings.json", "songs.json"] {
        let (from, to) = (old.join(file), new.join(file));
        if from.is_file() && !to.exists() && fs::rename(&from, &to).is_err() { let _ = fs::copy(&from, &to); }
    }
    if !new.join("settings.json").exists() && old.join("settings.json").exists() { return }
    let _ = fs::remove_dir_all(old.join("window")); // only what the window keeps for itself
    let _ = fs::remove_dir_all(old.join("update")); // still in use right after an update, so then the next time
    let _ = fs::remove_dir(old);
}

#[cfg(test)]
#[test]
fn moves_in() {
    let place = env::temp_dir().join(format!("grodd-move-{}", std::process::id()));
    let (old, new) = (place.join("old"), place.join("new"));
    let put = |f: &str, text: &str| { let f = old.join(f); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, text).unwrap() };
    move_in(&old, &new);
    assert!(!new.exists(), "nothing to move");
    for (f, text) in [("settings.json", "mine"), ("songs.json", "songs"), ("window/a/b", "x"), ("update/Setup.exe", "x")] { put(f, text) }
    move_in(&old, &new);
    assert_eq!((fs::read_to_string(new.join("settings.json")).unwrap(), fs::read_to_string(new.join("songs.json")).unwrap(), old.exists()), ("mine".into(), "songs".into(), false));
    put("settings.json", "older"); put("my notes.txt", "keep");
    move_in(&old, &new);
    assert_eq!((fs::read_to_string(new.join("settings.json")).unwrap(), old.join("my notes.txt").exists()), ("mine".into(), true), "never over newer ones, and nothing of yours goes");
    fs::remove_dir_all(place).unwrap();
}

/// Asks the running copy to close, and waits until it has.
fn quit(show: &str, stop: &str) {
    let (stop, there) = os::Bell::new(stop);
    if !there { return }
    stop.ring();
    for _ in 0..100 {
        if !os::Bell::new(show).1 { return }
        thread::sleep(Duration::from_millis(100));
    }
}

fn main() {
    // A copy with its own settings folder, such as a test, is separate from the usual one.
    let own = env::var("COMPANION_DATA").ok();
    // Still the old name, so that it notices and can close a copy from before it was called Grodd.
    let name = |what: &str| format!("DesktopCompanion{what}{}", own.as_deref().unwrap_or("").replace(['\\', '/', ':'], "_"));
    if env::args().any(|a| a == "--quit") { return quit(&name("Show"), &name("Quit")) }
    let Some(bell) = os::Bell::first(&name("Show")) else { return };
    let (stop, _) = os::Bell::new(&name("Quit"));
    let place = os::data();
    if let (None, Some(place)) = (&own, &place) { move_in(&place.join(OLD_NAME), &place.join(NAME)) }
    // The installer cannot remove the old program's folder while it is started from there.
    if let Some(programs) = env::current_exe().ok().as_deref().and_then(|e| e.parent()?.parent()) { let _ = fs::remove_dir(programs.join(OLD_NAME)); } // only if empty
    let folder = own.map(PathBuf::from).or_else(|| Some(place?.join(NAME)));
    let Some(folder) = folder else { return os::alert("Your computer did not say where settings are kept.") };
    let app = Arc::new(App::new(folder.clone()));

    let a = app.clone();
    thread::spawn(move || {
        let mut seen = 0;
        // Says hello, unless you are in the middle of a game.
        a.think();
        if !a.state.lock().unwrap().playing {
            let (s, now) = (a.settings(), a.now());
            a.engine.lock().unwrap().say(&s, &engine::hello(&s), now);
        }
        loop {
            a.think();
            seen = a.asked.wait(seen, Duration::from_millis(400));
        }
    });
    let a = app.clone();
    thread::spawn(move || {
        let mut seen = 0;
        loop {
            let wait = a.update_weather();
            seen = a.asked.wait(seen, Duration::from_secs_f64(wait.max(1.0)));
        }
    });
    let a = app.clone();
    thread::spawn(move || sound::run(a));
    let a = app.clone();
    thread::spawn(move || health::run(&a));
    let a = app.clone();
    thread::spawn(move || notices::run(&a));
    let a = app.clone();
    thread::spawn(move || craft::run(&a));
    let a = app.clone();
    thread::spawn(move || pico::run(a));
    let a = app.clone();
    thread::spawn(move || arduino::run(a));
    let a = app.clone();
    thread::spawn(move || update::run(&a));
    #[cfg(windows)]
    {
        let a = app.clone();
        thread::spawn(move || os::roam::run(a));
    }

    let hidden = env::args().any(|a| a == "--background");
    window::run(app, bell, stop, folder.join("window"), !hidden);
}
