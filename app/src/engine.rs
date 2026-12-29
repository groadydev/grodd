//! Decides what the companion shows. The preview and the Pico both get the result.
use crate::settings::{Settings, MOODS, OUTFITS, PLAYS, VIEWS};
use crate::{health::Health, sound::Song};
use crate::watch::{self, Doing, Found};
use crate::os::{Seen, Today};
use serde::Serialize;

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MIX: [&str; 8] = ["calm", "happy", "curious", "calm", "love", "happy", "calm", "surprised"];
/// How it introduces itself.
pub fn hello(s: &Settings) -> String {
    match s.text("name").trim() { "" => "Hello!".into(), name => format!("Hi, I'm {name}!") }
}

const SCREENS: [&str; 8] = ["clock", "weather", "pc", "focus", "message", "notice", "call", "boot"];
const AWAY: f64 = 300.0; // seconds without input that count as a break

#[derive(Clone, Serialize, Default)]
pub struct Info { pub time: String, pub date: String, pub temp: String, pub sky: &'static str, pub left: String, pub done: i64, pub round: String, pub note: String }
#[derive(Clone, Serialize, Default)]
pub struct Talk { pub every: i64, pub who: String, pub say: String }
#[derive(Clone, Serialize, Default)]
pub struct Look { pub brightness: u8, pub level: i64, pub flip: bool, pub invert: bool, pub off: bool }
#[derive(Clone, Serialize)]
pub struct Timer { pub phase: &'static str, pub round: i64, pub paused: bool, pub left: i64 }

/// The song on the screen. It stays there, held at its place, when the music stops.
#[derive(Clone, PartialEq, Debug)]
pub struct Playing { pub song: Song, pub held: Option<f64> }
impl Playing {
    /// How far it is, in seconds.
    pub fn at(&self, now: f64) -> f64 { self.held.unwrap_or(now - self.song.began).clamp(0.0, self.song.length.max(0.0)) }
}

#[derive(Clone, Serialize, Default)]
pub struct State {
    pub scene: String,
    /// What he does out on the desktop, while the scene says that he is away.
    #[serde(skip)]
    pub doing: String,
    pub reason: String, pub wanted: Option<u8>, pub dead: bool, pub mission: Option<String>, pub profile: Option<u8>,
    pub announce: bool, pub info: Info, pub talk: Talk, pub look: Look, pub pinned: Option<String>, pub playing: bool, pub timer: Option<Timer>,
    /// When there was a beat, and the seconds between beats.
    #[serde(skip)]
    pub beat: Option<(f64, f64)>,
    /// What it wears for this music, if anything.
    pub dress: String,
    /// The theme that everyone wears, or nothing.
    pub theme: String,
    /// The weather on the screen: a name, "none", or nothing for what goes with the theme.
    pub air: String,
    #[serde(skip)]
    pub song: Option<Playing>,
    /// The view that was chosen with the button.
    pub view: String,
    /// How the PC is doing, while that shows.
    pub pc: Option<Health>,
    /// The app that has a notification.
    pub notice: String,
    /// 1 in a call, and 2 when nobody hears you there.
    pub call: u8,
    /// In Minecraft.
    pub health: Option<u8>, pub night: bool, pub creeper: bool,
    /// The game that is open, to count its frames.
    #[serde(skip)]
    pub game: Option<u32>,
}

struct Focus { working: bool, round: i64, length: f64, left: f64, ends: Option<f64> } // no end while paused

/// How long it waves before a board is wiped, in seconds.
pub const FAREWELL: f64 = 4.2;
#[derive(Clone, Copy)]
struct Grief { leaving: bool, until: f64 }

/// Presses closer together than this, in seconds, are repeated ones.
const AGAIN: f64 = 0.7;

#[derive(Default)]
pub struct Engine {
    /// He is out on the desktop, so his own screen is empty.
    pub out: bool,
    /// A game is open, so he does not go out.
    playing: bool,
    /// A board may be wiped, or is about to be.
    grief: Option<Grief>,
    /// A scene chosen by hand, with example values for a game.
    pin: Option<(String, Found)>,
    /// A note, and when it goes away.
    note: Option<(String, f64)>,
    /// The app with a new notification, and when that goes away.
    notice: Option<(String, f64)>,
    /// The view so far, when the button was last pressed, whether the screen went dark,
    /// and whether there is weather to show.
    view: String,
    touched: Option<f64>,
    /// When the button last changed the view.
    stepped: Option<f64>,
    dark: bool,
    forecast: bool,
    song: Option<Playing>,
    /// Since when a music app plays without saying what.
    nameless: Option<f64>,
    focus: Option<Focus>,
    /// Since when you have been at the PC, for reminders.
    active_since: Option<f64>,
    spoken: (String, i64, String),
}

/// The month and day of Easter Sunday.
fn easter(year: i32) -> (i32, i32) {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let n = h + l - 7 * ((a + 11 * h + 22 * l) / 451) + 114;
    (n / 31, n % 31 + 1)
}

/// The theme that goes with a day, if there is one.
fn season(t: Today) -> Option<&'static str> {
    let (month, day, days) = (t.month as i32, t.day as i32, |m: i32, d: i32| m * 31 + d);
    let (m, d) = easter(t.year as i32);
    // From Good Friday to Easter Monday. March has 31 days, so this counts right.
    if (days(m, d) - 2..=days(m, d) + 1).contains(&days(month, day)) { return Some("easter") }
    Some(match (month, day) {
        (12, 31) | (1, 1) => "newyear",
        (12, _) => "winter",
        (2, 14) => "valentine",
        (6, 19..=25) if t.weekday == 5 => "midsummer", // the eve, always a Friday, and the day after
        (6, 20..=26) if t.weekday == 6 => "midsummer",
        (6, 15..) | (7, _) | (8, ..=15) => "summer",
        (10, 25..) => "halloween",
        (9, 15..) | (10 | 11, _) => "autumn",
        _ => return None,
    })
}

/// Is "HH:MM" between two others? They may be on each side of midnight.
fn within(now: &str, start: &str, end: &str) -> bool {
    if start <= end { start <= now && now < end } else { now >= start || now < end }
}

impl Engine {
    pub fn say(&mut self, s: &Settings, text: &str, now: f64) {
        self.note = (!text.is_empty()).then(|| (text.to_string(), now + s.number("notes.seconds") as f64));
    }

    /// Something wants your attention. What does not show now is not kept for later either.
    pub fn notify(&mut self, s: &Settings, app: &str, playing: bool, now: f64) {
        let focusing = self.focus.as_ref().is_some_and(|f| f.working && f.ends.is_some());
        let hidden = s.list("notices.hidden").iter().any(|n| n.as_str().is_some_and(|n| n.eq_ignore_ascii_case(app)));
        if hidden || !s.on("notices.on") || playing && !s.on("notices.in_games") || focusing && !s.on("notices.in_focus") { return }
        self.notice = Some((app.into(), now + s.number("notices.seconds") as f64));
    }

    /// The button: the next of VIEWS, leaving out those with nothing to show. While there is
    /// music, one press swaps the character and the player, and pressing again at once goes
    /// on from there. It is the only thing that changes the view. A dark screen lights up
    /// first, and a note is put away first.
    pub fn press(&mut self, s: &Settings, now: f64) -> Option<&'static str> {
        self.touched = Some(now);
        if std::mem::take(&mut self.dark) || self.note.take().is_some() || self.notice.take().is_some() { return None }
        let again = self.stepped.replace(now).is_some_and(|at| (0.0..AGAIN).contains(&(now - at)));
        let mut shown = match self.pin.take() { // goes on from what is on the screen
            Some((scene, _)) => VIEWS.iter().position(|v| **v == *scene).unwrap_or(0),
            None => VIEWS.iter().position(|v| *v == s.text("view")).unwrap_or(0),
        };
        if shown < 2 && self.song.is_some() {
            if !again { return Some(VIEWS[1 - shown]) }
            shown = 1; // past both
        }
        (1..=VIEWS.len()).map(|n| VIEWS[(shown + n) % VIEWS.len()]).find(|v| match *v {
            "player" => self.song.is_some(),
            "weather" => self.forecast,
            "walk" => cfg!(any(windows, test)) && !self.playing, // only Windows has a way out so far
            _ => true,
        })
    }

    /// One of the music buttons. Somebody is there, so a dark screen lights up.
    pub fn touch(&mut self, now: f64) {
        (self.touched, self.dark) = (Some(now), false);
    }

    /// Keeps the last song when the music stops, at the place where it stopped.
    fn listen(&mut self, s: &Settings, seen: &Seen, now: f64) {
        if !s.on("follow") || !s.on("music.on") { (self.song, self.nameless) = (None, None); return }
        if let Some(song) = seen.music.as_ref().and_then(|m| m.song.clone()) {
            (self.song, self.nameless) = (Some(Playing { song, held: None }), None);
            return;
        }
        if let Some(p) = &mut self.song { if p.held.is_none() { p.held = Some(p.at(now)) } }
        // Some apps never say what they play, so then the app's name has to do.
        self.nameless = seen.music.as_ref().map(|_| self.nameless.unwrap_or(now));
        if let (Some(m), Some(true)) = (&seen.music, self.nameless.map(|at| now - at >= 5.0)) {
            self.song = Some(Playing { song: Song { title: crate::settings::plain(&m.name), ..Song::default() }, held: None });
        }
    }

    pub fn hold(&mut self, scene: Option<&str>, example: Found) {
        self.pin = scene.filter(|s| MOODS.contains(s) || OUTFITS.contains(s) || PLAYS.contains(s) || SCREENS.contains(s) || *s == "music" || *s == "player").map(|s| (s.to_string(), example));
    }

    /// Sad for a moment, while you think about wiping a board. The window repeats it.
    pub fn mourn(&mut self, on: bool, now: f64) {
        if !matches!(self.grief, Some(Grief { leaving: true, .. })) { self.grief = on.then_some(Grief { leaving: false, until: now + 3.0 }) }
    }

    /// Waves until the board is wiped, and a little longer.
    pub fn farewell(&mut self, now: f64) {
        self.grief = Some(Grief { leaving: true, until: now + FAREWELL + 1.0 });
    }

    pub fn control(&mut self, s: &Settings, action: &str, now: f64) {
        match (action, &mut self.focus) {
            ("start", _) => self.begin(s, true, 1, now),
            ("stop", _) => self.focus = None,
            ("skip", Some(_)) => self.advance(s, now),
            ("pause", Some(f)) => match f.ends {
                Some(ends) => { f.left = (ends - now).max(0.0); f.ends = None }
                None => f.ends = Some(now + f.left),
            },
            _ => {}
        }
    }

    fn begin(&mut self, s: &Settings, working: bool, round: i64, now: f64) {
        let length = s.number(if working { "focus.work" } else { "focus.rest" }) as f64 * 60.0;
        self.focus = Some(Focus { working, round, length, left: length, ends: Some(now + length) });
    }

    fn advance(&mut self, s: &Settings, now: f64) {
        let Some(f) = &self.focus else { return };
        let (working, round) = (f.working, f.round);
        if !working {
            self.begin(s, true, round + 1, now);
            self.say(s, "Back to it!", now);
        } else if round >= s.number("focus.rounds") {
            self.focus = None;
            self.say(s, "All done. Well done!", now);
        } else {
            self.begin(s, false, round, now);
            self.say(s, "Time for a break!", now);
        }
    }

    pub fn think(&mut self, s: &Settings, seen: &Seen, weather: Option<(f64, &'static str)>, now: f64, today: Today) -> State {
        let Doing { mut scene, mut reason, report, process } = if s.on("follow") { watch::pick(s, seen) } else {
            Doing { scene: "calm".into(), reason: "Not following your PC".into(), report: None, process: None }
        };
        let mut found = report.map(|r| watch::read(&r)).unwrap_or_default();
        if let Some(c) = seen.craft.filter(|_| scene == "minecraft") {
            found = Found { health: c.health, dead: c.dead, night: c.night, creeper: c.creeper, ..found };
        }
        let (playing, asleep) = (OUTFITS.contains(&&*scene) || PLAYS.contains(&&*scene), scene == "asleep");

        if self.focus.as_ref().is_some_and(|f| f.ends.is_some_and(|e| now >= e)) { self.advance(s, now) }
        self.remind(s, now, seen.idle, playing);
        if self.note.as_ref().is_some_and(|n| now >= n.1) { self.note = None }
        if self.notice.as_ref().is_some_and(|n| now >= n.1) { self.notice = None }

        (self.forecast, self.playing) = (weather.is_some(), playing);
        self.listen(s, seen, now);
        let view = s.text("view");
        if self.view != view { // picked another one, so an example has to go
            if !self.view.is_empty() { self.pin = None }
            self.view = view.into();
        }
        if scene == "calm" { scene = match s.text("mood") { "mix" => MIX[(now / 45.0) as usize % MIX.len()], mood => mood }.to_string() }
        match view {
            "player" => {
                reason = match (&seen.music, &self.song) { (Some(m), _) => format!("Listening to {}", m.name), (_, Some(_)) => "Paused".into(), _ => "No music".into() };
                scene = "player".into();
            }
            "weather" if weather.is_some() => (scene, reason) = ("weather".into(), "Showing the weather".into()),
            "clock" | "weather" => (scene, reason) = ("clock".into(), "Showing the clock".into()), // until there is weather
            "pc" => (scene, reason) = ("pc".into(), "Showing your PC".into()),
            "focus" => {
                reason = self.focus.as_ref().map_or("Ready to focus".into(), |f| format!("{}{}", if f.working { "Focusing" } else { "On a break" }, if f.ends.is_none() { ", paused" } else { "" }));
                scene = "focus".into();
            }
            _ => {}
        }
        if let Some((held, example)) = &self.pin {
            (scene, found, reason) = (held.clone(), example.clone(), "Showing what you picked".into());
        }
        if let Some((app, _)) = &self.notice { (scene, reason) = ("notice".into(), format!("{app} has something for you")) }
        if self.note.is_some() { (scene, reason) = ("message".into(), "Showing a note".into()) }

        // Goes before everything else, also when it was resting.
        self.grief = self.grief.filter(|g| now < g.until);
        if let Some(g) = &self.grief {
            (scene, reason) = if g.leaving { ("goodbye".into(), "Saying goodbye".into()) } else { ("sad".into(), "Hoping you change your mind".into()) };
        }

        let mut info = Self::clock(s, today);
        info.note = self.note.as_ref().map_or_else(|| hello(s), |n| n.0.clone());
        if let Some((celsius, sky)) = weather {
            (info.temp, info.sky) = (degrees(celsius, s.text("weather.unit") == "F"), sky);
        } else if self.pin.is_some() && scene == "weather" {
            (info.temp, info.sky) = ("21".into(), "sun"); // an example, until there is a town
        }
        let timer = self.focus.as_ref().map(|f| {
            let left = f.ends.map_or(f.left, |e| (e - now).max(0.0));
            let whole = (left + 0.999) as i64;
            info.left = format!("{:02}:{:02}", whole / 60, whole % 60);
            info.done = (100.0 * (1.0 - left / f.length)).round() as i64;
            info.round = if f.working { format!("{}/{}", f.round, s.number("focus.rounds")) } else { "Break".into() };
            Timer { phase: if f.working { "work" } else { "rest" }, round: f.round, paused: f.ends.is_none(), left: left.round() as i64 }
        });

        if timer.is_none() && scene == "focus" { // what the timer would start with
            (info.left, info.round) = (format!("{:02}:00", s.number("focus.work")), format!("1/{}", s.number("focus.rounds")));
        }

        // Pressing the button lights the screen up again, for as long as moving the mouse would.
        let untouched = self.touched.map_or(seen.idle, |at| seen.idle.min(now - at));
        let resting = self.grief.is_none() && (scene == "asleep" || asleep && view != "character" && self.note.is_none() && self.notice.is_none() && self.focus.is_none());
        let look = self.screen(s, today, resting, untouched);
        self.dark = look.off;
        let wear = s.on("wear.calendar").then(|| season(today)).flatten().unwrap_or(s.text("wear.theme"));
        let air = match weather { Some((_, sky)) if s.on("wear.outside") => sky, _ => s.text("wear.air") };
        let mut out = State { reason, info, look, air: if air == "theme" { String::new() } else { air.into() }, theme: if wear == "none" { String::new() } else { wear.into() }, pinned: self.pin.as_ref().map(|p| p.0.clone()), view: view.into(), song: self.song.clone(), playing, timer, announce: true, beat: seen.music.as_ref().and_then(|m| m.beat), dress: seen.music.as_ref().map_or(String::new(), |m| m.dress.clone()), ..State::default() };
        out.call = if self.pin.is_some() && scene == "call" { 1 } else if s.on("discord.on") { seen.call } else { 0 };
        out.notice = self.notice.as_ref().map_or(String::new(), |n| n.0.clone());
        if scene == "notice" && out.notice.is_empty() { out.notice = "Discord".into() } // an example
        out.game = process;
        out.pc = (scene == "pc").then(|| {
            let fps = seen.craft.and_then(|c| c.fps).filter(|_| playing && seen.craft.is_some());
            Health { fps: if process.is_some() { fps.or(seen.health.and_then(|h| h.fps)) } else { None }, ..seen.health.unwrap_or_default() }
        });
        if OUTFITS.contains(&&*scene) {
            let on = |key: &str| s.on(&format!("games.{scene}.{key}"));
            out.wanted = found.wanted.filter(|_| on("stars"));
            out.mission = found.mission.filter(|_| on("mission"));
            out.dead = found.dead && on("death");
            out.health = found.health.filter(|_| on("hearts"));
            (out.night, out.creeper) = (found.night && on("react"), found.creeper && on("react"));
            out.profile = found.profile.filter(|_| on("profile"));
            out.announce = on("announce");
            let lines: Vec<&str> = s.list(&format!("games.{scene}.lines")).iter().filter_map(|l| l.as_str()).collect();
            if on("speak") && !lines.is_empty() {
                let every = s.number("talk_seconds");
                out.talk = Talk { every, who: s.text(&format!("games.{scene}.who")).into(), say: self.line(&scene, &lines, every, now) };
            }
        }
        out.doing = scene.clone();
        // There is only one of him. The clock and the other screens still show.
        if self.out && self.pin.is_none() && self.grief.is_none() && (scene == "music" || MOODS.contains(&&*scene)) {
            (scene, out.reason) = ("away".into(), "Out on your desktop".into());
        }
        out.scene = scene;
        out
    }

    /// A new line each time, in random order, never the same twice in a row.
    fn line(&mut self, game: &str, lines: &[&str], every: i64, now: f64) -> String {
        let turn = now as i64 / every;
        if self.spoken.0 != game || self.spoken.1 != turn || !lines.contains(&&*self.spoken.2) {
            let fresh: Vec<&&str> = lines.iter().filter(|l| **l != self.spoken.2).collect();
            let choice = if fresh.is_empty() { lines[0] } else { fresh[random() as usize % fresh.len()] };
            self.spoken = (game.into(), turn, choice.into());
        }
        self.spoken.2.clone()
    }

    fn remind(&mut self, s: &Settings, now: f64, idle: f64, playing: bool) {
        let since = *self.active_since.get_or_insert(now);
        if !s.on("notes.remind") || idle >= AWAY {
            self.active_since = Some(now);
        } else if now - since >= s.number("notes.minutes") as f64 * 60.0 && (s.on("notes.in_games") || !playing) {
            self.active_since = Some(now);
            self.say(s, s.text("notes.text"), now);
        }
    }

    fn screen(&self, s: &Settings, today: Today, resting: bool, idle: f64) -> Look {
        let mut level = s.number("screen.brightness");
        let time = format!("{:02}:{:02}", today.hour, today.minute);
        if s.on("screen.night") && within(&time, s.text("screen.night_from"), s.text("screen.night_to")) {
            level = level.min(s.number("screen.night_brightness"));
        }
        let after = s.number("screen.off_minutes") as f64 * 60.0;
        Look {
            // Eyes notice changes in dim light more, so the low end gets finer steps.
            brightness: (255.0 * (level as f64 / 100.0).powi(2)).round().max(1.0) as u8, level,
            flip: s.on("screen.flip"), invert: s.on("screen.invert"),
            off: level == 0 || (resting && self.pin.is_none() && after > 0.0 && idle >= after),
        }
    }

    fn clock(s: &Settings, t: Today) -> Info {
        let time = if s.number("clock.hours") == 24 { format!("{:02}:{:02}", t.hour, t.minute) } else {
            format!("{:2}:{:02}", if t.hour % 12 == 0 { 12 } else { t.hour % 12 }, t.minute)
        };
        let (month, weekday) = (MONTHS[(t.month as usize + 11) % 12], DAYS[t.weekday as usize % 7]);
        let date = if s.on("clock.month_first") { format!("{weekday} {month} {}", t.day) } else { format!("{weekday} {} {month}", t.day) };
        Info { time, date, sky: "cloud", left: "00:00".into(), ..Info::default() }
    }
}

fn degrees(celsius: f64, fahrenheit: bool) -> String {
    let n = if fahrenheit { celsius * 1.8 + 32.0 } else { celsius };
    (n.round() as i64).to_string()
}

fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pico, os::Program};
    use serde_json::{json, Value};

    struct World { e: Engine, s: Settings, seen: Seen, weather: Option<(f64, &'static str)>, now: f64, today: Today, dir: std::path::PathBuf }
    impl World {
        fn new(name: &str) -> World {
            let dir = std::env::temp_dir().join(format!("companion-test-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut w = World { e: Engine::default(), s: Settings::default(), seen: Seen::default(), weather: None, now: 1_000_055.0,
                today: Today { hour: 13, minute: 5, weekday: 2, day: 22, month: 12, year: 2026 }, dir };
            w.see();
            w
        }
        fn set(&mut self, patch: Value) -> &mut Self { self.s = self.s.with(&patch); self }
        fn see(&mut self) -> State { self.e.think(&self.s, &self.seen, self.weather, self.now, self.today) }
        fn press(&mut self) -> &mut Self {
            if let Some(view) = self.e.press(&self.s, self.now) { self.set(json!({"view": view})); }
            self
        }
        fn front(&mut self, exe: &str) {
            self.seen.front = Some(Program { exe: exe.into(), title: String::new(), folder: self.dir.to_string_lossy().into(), process: 9 });
        }
        fn play(&mut self) {
            std::fs::write(self.dir.join("vise.log"), "companion_wanted=3 dead=1 profile=2 mission=A job\n").unwrap();
            self.front("vodka.exe");
        }
        fn scenes(&mut self, seconds: i64) -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for _ in 0..seconds {
                self.now += 1.0;
                let scene = self.see().scene;
                if out.last() != Some(&scene) { out.push(scene) }
            }
            out
        }
    }
    impl Drop for World { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

    #[test]
    fn game_switches() {
        let mut w = World::new("switches");
        w.play();
        let s = w.see();
        assert_eq!((&*s.scene, s.wanted, s.dead, s.profile, s.mission.as_deref(), s.announce), ("gta", Some(3), true, Some(2), Some("A job"), true));
        assert!(["Okay", "Cool", "Yeah"].contains(&&*s.talk.say));
        let s = w.set(json!({"games": {"gta": {"stars": false, "death": false, "profile": false, "mission": false, "announce": false, "speak": false}}})).see();
        assert_eq!((&*s.scene, s.wanted, s.dead, s.profile, s.mission, s.announce, s.talk.every), ("gta", None, false, None, None, false, 0));
        assert_ne!(w.set(json!({"games": {"gta": {"on": false}}})).see().scene, "gta");
        assert_ne!(w.set(json!({"games": {"gta": {"on": true}}, "follow": false})).see().scene, "gta");
    }

    #[test]
    fn views_only_change_by_hand() {
        let mut w = World::new("views");
        w.weather = Some((-3.4, "snow"));
        assert_eq!(w.scenes(4000), ["calm"], "no clock or weather that comes by itself");
        assert_eq!(w.see().info.temp, "-3");
        let mut mix = w.set(json!({"mood": "mix"})).scenes(400);
        mix.sort(); mix.dedup();
        assert!(mix.len() > 3);
        for view in ["player", "clock", "weather", "pc", "focus"] {
            w.set(json!({"view": view}));
            w.seen = Seen::default();
            assert_eq!(w.scenes(300), [view]);
            w.front("Code.exe"); assert_eq!(w.see().scene, view);
            w.play(); assert_eq!(w.see().scene, view, "not even for a game");
            w.seen.music = Some(crate::sound::Music::default()); assert_eq!(w.see().scene, view);
            w.seen = Seen { idle: 4000.0, ..Seen::default() }; assert_eq!(w.see().scene, view);
        }
        w.set(json!({"view": "weather"})).weather = None;
        assert_eq!(w.see().scene, "clock", "until there is weather again");
        w.weather = Some((1.0, "sun"));
        assert_eq!(w.see().scene, "weather");
    }

    #[test]
    fn sleep_and_screen_off() {
        let mut w = World::new("sleep");
        w.seen.idle = 299.0;
        assert_ne!(w.see().scene, "asleep");
        w.seen.idle = 300.0;
        assert_eq!((&*w.see().scene, w.see().look.off), ("asleep", false));
        w.seen.idle = 1800.0;
        assert!(w.see().look.off);
        assert!(!w.set(json!({"screen": {"off_minutes": 0}})).see().look.off);
        assert_ne!(w.set(json!({"sleep_minutes": 0})).see().scene, "asleep");
        w.play();
        assert!(!w.set(json!({"screen": {"off_minutes": 1}, "sleep_minutes": 1})).see().look.off, "a controller game is not being away");
    }

    #[test]
    fn night() {
        assert!(within("23:00", "22:00", "07:00") && within("06:59", "22:00", "07:00") && !within("07:00", "22:00", "07:00"));
        assert!(within("13:00", "12:00", "14:00") && !within("11:59", "12:00", "14:00"));
        let mut w = World::new("night");
        assert_eq!(w.set(json!({"screen": {"night": true}})).see().look.level, 60);
        w.today.hour = 23;
        assert_eq!(w.see().look.level, 10);
        assert!(w.set(json!({"screen": {"night_brightness": 0}})).see().look.off);
        assert_eq!(w.set(json!({"screen": {"night": false, "brightness": 100}})).see().look.brightness, 255);
    }

    #[test]
    fn focus_timer() {
        let mut w = World::new("focus");
        w.set(json!({"focus": {"work": 1, "rest": 1, "rounds": 2}, "notes": {"seconds": 5}, "view": "focus"}));
        w.e.control(&w.s, "start", w.now);
        w.now += 15.0;
        let i = w.see().info;
        assert_eq!((&*i.left, i.done, &*i.round), ("00:45", 25, "1/2"));
        w.e.control(&w.s, "pause", w.now);
        w.now += 500.0;
        assert_eq!(w.see().info.left, "00:45");
        w.e.control(&w.s, "pause", w.now);
        w.now += 50.0;
        assert_eq!(w.see().scene, "message");
        w.now += 6.0;
        assert_eq!((&*w.see().info.round, &*w.see().reason), ("Break", "On a break"));
        assert_eq!(w.scenes(130), ["focus", "message", "focus", "message", "focus"], "and it stays there");
        assert!(w.see().timer.is_none());
        assert_eq!(w.see().info.left, "01:00");
    }

    #[test]
    fn says_goodbye() {
        let mut w = World::new("goodbye");
        w.set(json!({"view": "clock"}));
        w.e.say(&w.s, "Hi", w.now);
        w.seen.idle = 1e5; // the screen is dark
        w.now += 30.0;
        w.e.mourn(true, w.now);
        let s = w.see();
        assert_eq!((&*s.scene, s.look.off), ("sad", false));
        w.e.mourn(false, w.now);
        assert_eq!(w.see().scene, "clock", "you changed your mind");
        w.e.mourn(true, w.now);
        w.now += 4.0;
        assert_eq!(w.see().scene, "clock", "the window is gone");
        w.play();
        w.e.farewell(w.now);
        w.e.mourn(false, w.now);
        w.e.mourn(true, w.now);
        w.now += FAREWELL;
        let s = w.see();
        assert_eq!((&*s.scene, s.wanted), ("goodbye", None), "also during a game");
        assert!(pico::lines(&s, w.now, 0x0235).contains("\ncompanion\tgoodbye\t") && pico::lines(&s, w.now, 0x0234).contains("\ncompanion\tsad\t"));
        w.now += 1.1;
        assert_eq!(w.see().scene, "clock");
    }

    #[test]
    fn leaves_an_empty_screen() {
        let mut w = World::new("away");
        w.set(json!({"view": "walk"}));
        assert_eq!(w.see().scene, "calm", "until the portal opens");
        w.e.out = true;
        let s = w.see();
        assert_eq!((&*s.scene, &*s.doing), ("away", "calm"));
        assert!(pico::lines(&s, w.now, 0x0241).contains("\ncompanion\taway\t") && pico::lines(&s, w.now, 0x0240).contains("\ncompanion\tcalm\t"));
        w.e.hold(Some("love"), Found::default());
        assert_eq!(w.see().scene, "love", "an example goes first");
        w.e.hold(None, Found::default());
        assert_eq!(w.set(json!({"view": "clock"})).see().scene, "clock");
        w.set(json!({"view": "character"}));
        w.e.mourn(true, w.now);
        assert_eq!(w.see().scene, "sad", "back to say goodbye");
        w.now += 4.0;
        w.play();
        assert_eq!(w.see().scene, "gta");
        w.set(json!({"view": "focus"})).see();
        assert_eq!(w.press().see().view, "character", "no walks during a game");
        w.e.out = false;
        w.seen.front = None;
        assert_eq!(w.see().scene, "calm");
    }

    #[test]
    fn has_a_name() {
        let mut w = World::new("name");
        assert_eq!(w.see().info.note, "Hi, I'm Grodd!");
        assert_eq!(w.set(json!({"name": "Björn"})).see().info.note, "Hi, I'm Bjorn!");
        assert_eq!(w.set(json!({"name": " "})).see().info.note, "Hello!");
    }

    #[test]
    fn notes_and_reminders() {
        let mut w = World::new("notes");
        w.e.say(&w.s, "Hi", w.now);
        assert_eq!((&*w.see().scene, &*w.see().info.note), ("message", "Hi"));
        w.now += 12.0;
        assert_ne!(w.see().scene, "message");
        w.set(json!({"notes": {"remind": true, "minutes": 5}}));
        assert_eq!(w.scenes(320), ["calm", "message", "calm"]);
        w.play();
        assert_eq!(w.scenes(700), ["gta"]);
        w.seen.front = None;
        assert_eq!(w.see().scene, "message", "it waits until the game is over");
    }

    #[test]
    fn holding_a_scene() {
        let mut w = World::new("hold");
        w.e.hold(Some("gta"), Found { wanted: Some(5), profile: Some(4), ..Found::default() });
        let s = w.see();
        assert_eq!((&*s.scene, s.wanted, s.profile, s.pinned.as_deref()), ("gta", Some(5), Some(4), Some("gta")));
        w.e.hold(Some("nonsense"), Found::default());
        assert!(w.see().pinned.is_none());
    }

    #[test]
    fn the_button() {
        let mut w = World::new("button");
        let press = |w: &mut World| { w.press().now += 1.0; w.see().scene };
        assert_eq!([press(&mut w), press(&mut w), press(&mut w), press(&mut w)], ["clock", "pc", "focus", "calm"], "no music or weather, so they are skipped");
        assert_eq!((&*w.see().view, w.press().see().view.as_str()), ("walk", "character"), "out for a walk, and home again");
        w.weather = Some((3.0, "sun"));
        assert_eq!([press(&mut w), press(&mut w), press(&mut w), press(&mut w), press(&mut w)], ["clock", "weather", "pc", "focus", "calm"]);
        w.press().now += 1.0; // home from the walk
        // Music adds the player, and it stays when the music stops.
        let song = Song { title: "A song".into(), began: w.now - 30.0, length: 200.0, ..Song::default() };
        w.seen.music = Some(crate::sound::Music { name: "Spotify".into(), song: Some(song), ..Default::default() });
        assert_eq!(w.see().scene, "music");
        assert_eq!([press(&mut w), press(&mut w), press(&mut w)], ["player", "music", "player"], "one press swaps them");
        let quick = |w: &mut World| { w.press().now += 0.3; w.see().scene };
        w.now += 1.0;
        assert_eq!([quick(&mut w), quick(&mut w), quick(&mut w), quick(&mut w), quick(&mut w), quick(&mut w), quick(&mut w), quick(&mut w)], ["music", "clock", "weather", "pc", "focus", "music", "music", "clock"]);
        w.now += 1.0;
        assert_eq!([press(&mut w), press(&mut w), press(&mut w), press(&mut w), press(&mut w)], ["weather", "pc", "focus", "music", "music"], "the others go on with slow presses too");
        assert_eq!([quick(&mut w), quick(&mut w)], ["player", "clock"], "from either of them");
        w.set(json!({"view": "player"})).now += 1.0;
        w.seen.music = None;
        assert_eq!((&*w.see().scene, &*w.see().reason), ("player", "Paused"));
        assert_eq!([press(&mut w), press(&mut w)], ["calm", "player"], "also while it is paused");
        assert_eq!([quick(&mut w), quick(&mut w)], ["calm", "clock"]);
        w.now += 1.0;
        // Two presses at the same moment both count.
        w.press().press();
        assert_eq!(w.see().scene, "pc");
        let s = w.press().see();
        assert_eq!((&*s.scene, &*s.info.left, &*s.info.round), ("focus", "25:00", "1/4"));
        // Games, notes and scenes held from the window.
        w.play(); w.see();
        assert_eq!([press(&mut w), press(&mut w)], ["gta", "player"]);
        w.seen.front = None;
        w.e.say(&w.s, "Hi", w.now);
        assert_eq!(w.see().scene, "message");
        assert_eq!(press(&mut w), "player", "the note goes first");
        w.e.say(&w.s, "Hi", w.now);
        w.see();
        assert_eq!([quick(&mut w), quick(&mut w), quick(&mut w)], ["player", "calm", "clock"], "putting a note away is not the first of them");
        w.set(json!({"view": "player"})).now += 1.0;
        w.see();
        w.e.hold(Some("clock"), Found::default());
        assert_eq!((&*w.see().scene, w.see().pinned.as_deref(), &*w.see().view), ("clock", Some("clock"), "player"));
        assert_eq!(press(&mut w), "weather", "goes on from what is on the screen");
        w.e.hold(Some("sad"), Found::default());
        assert_eq!(w.see().scene, "sad");
        assert_eq!(w.set(json!({"view": "focus"})).see().scene, "focus", "picking a view lets go");
        w.e.hold(Some("sad"), Found::default());
        w.e.hold(None, Found::default());
        assert_eq!(w.see().scene, "focus");
    }

    #[test]
    fn the_player() {
        let mut w = World::new("player");
        w.set(json!({"view": "player"}));
        assert_eq!((&*w.see().reason, w.see().song), ("No music", None));
        let song = Song { title: "A song".into(), artist: "Someone".into(), began: w.now - 30.0, length: 200.0, cover: Some(std::array::from_fn(|y| y as u64)) };
        w.seen.music = Some(crate::sound::Music { name: "Spotify".into(), song: Some(song), ..Default::default() });
        let s = w.see();
        assert_eq!(&*s.reason, "Listening to Spotify");
        let lines = pico::lines(&s, w.now + 2.0, 0x0232);
        assert!(lines.contains("\nsong\tA song\tSomeone\t32000\t200000\t0\ncover\t0\t00000000000") && lines.contains("\ncover\t33\t00000000021") && lines.ends_with("companion\tplayer\t-\t0\t-\t\n"), "{lines}");
        assert!(lines.lines().all(|l| l.len() <= 192) && lines.len() < 2000);
        assert!(pico::lines(&s, w.now, 0x0231).ends_with("\ncompanion\tmusic\t-\t0\t-\t\n") && !pico::lines(&s, w.now, 0x0231).contains("song"), "older firmware nods");
        w.seen.music = None;
        w.see();
        w.now += 500.0;
        assert!(pico::lines(&w.see(), w.now, 0x0232).contains("\t30000\t200000\t1\n"), "waits where it stopped");
        // An app that does not say what it plays.
        w.seen.music = Some(crate::sound::Music { name: "Winamp".into(), ..Default::default() });
        assert_eq!(w.see().song.unwrap().song.title, "A song");
        w.now += 5.0;
        let p = w.see().song.unwrap();
        assert_eq!((&*p.song.title, p.held, p.at(w.now)), ("Winamp", None, 0.0));
        assert_eq!(w.set(json!({"music": {"on": false}})).see().song, None);
    }

    #[test]
    fn the_button_and_a_running_timer() {
        let mut w = World::new("button-timer");
        w.e.control(&w.s, "start", w.now);
        assert_eq!(w.scenes(200), ["calm"], "the timer goes on behind the character");
        assert!(w.see().timer.is_some_and(|t| t.left <= 1300));
        assert_eq!(w.press().see().scene, "clock");
        assert_eq!(w.press().press().see().scene, "focus");
        assert_ne!(w.see().info.left, "25:00");
    }

    #[test]
    fn has_weather_on_the_screen() {
        let mut w = World::new("air");
        assert_eq!(w.see().air, "", "what goes with the theme");
        assert_eq!(w.set(json!({"wear": {"air": "hail", "theme": "cat"}})).see().air, "hail");
        assert!(pico::lines(&w.see(), w.now, 0x0234).contains("\ntheme\tcat\thail\n"));
        assert_eq!(w.set(json!({"wear": {"air": "sunny"}})).see().air, "hail", "only weather that exists");
        assert_eq!(w.set(json!({"wear": {"outside": true}})).see().air, "hail", "until there is weather outside");
        for sky in ["sun", "moon", "cloud", "fog", "rain", "storm", "snow"] {
            w.weather = Some((3.0, sky));
            assert_eq!(w.see().air, sky);
            assert!(scene::themes::Air::names().any(|a| a == sky));
        }
        assert_eq!(w.set(json!({"wear": {"outside": false, "air": "none"}})).see().air, "none");
    }

    /// All the way from the settings to the picture on the Pico and the Arduino.
    #[test]
    fn themes_reach_the_screen() {
        let song = Song { title: "A song".into(), artist: "Someone".into(), began: 1_000_000.0, length: 200.0, cover: Some(std::array::from_fn(|y| y as u64)) };
        for playing in [None, Some(song.clone()), Some(Song { cover: None, ..song })] {
            for view in ["character", "player", "clock"] {
                let picture = |wear: Value| {
                    let mut w = World::new("reach");
                    w.set(json!({"view": view, "wear": wear}));
                    w.seen.music = playing.clone().map(|song| crate::sound::Music { name: "Spotify".into(), song: Some(song), ..Default::default() });
                    let (s, mut c) = (w.see(), scene::Companion::new(0));
                    for ms in [0, 4000, 5000] {
                        for l in pico::lines(&s, w.now, u16::MAX).lines() { c.hear(l.as_bytes(), ms) }
                        c.show(ms, 7);
                    }
                    c.show(5100, 7).rows
                };
                let plain = picture(json!({}));
                assert!(plain == picture(json!({})));
                for wear in [json!({"theme": "pirate"}), json!({"air": "snow"})] {
                    assert!(plain != picture(wear.clone()), "{wear} on {view}, song: {}", playing.is_some());
                }
            }
        }
    }

    #[test]
    fn wears_a_theme() {
        let mut w = World::new("wears");
        assert_eq!(w.see().theme, "");
        assert_eq!(w.set(json!({"wear": {"theme": "pirate"}})).see().theme, "pirate");
        assert!(w.set(json!({"wear": {"theme": "nonsense"}})).see().theme == "pirate", "only themes that exist");
        let s = w.see();
        assert!(pico::lines(&s, w.now, 0x0234).contains("\ntheme\tpirate\t\n") && !pico::lines(&s, w.now, 0x0233).contains("theme"));
        // The calendar goes first, and what was picked is for the other days.
        assert_eq!(w.set(json!({"wear": {"calendar": true}})).see().theme, "winter");
        for (year, month, day, weekday, want) in [
            (2026, 12, 31, 4, "newyear"), (2027, 1, 1, 5, "newyear"), (2027, 1, 2, 6, "pirate"), (2027, 2, 14, 0, "valentine"),
            (2027, 3, 25, 4, "pirate"), (2027, 3, 26, 5, "easter"), (2027, 3, 29, 1, "easter"), (2027, 3, 30, 2, "pirate"),
            (2026, 4, 3, 5, "easter"), (2026, 4, 6, 1, "easter"), (2026, 6, 19, 5, "midsummer"), (2026, 6, 20, 6, "midsummer"), (2026, 6, 21, 0, "summer"),
            (2026, 8, 16, 0, "pirate"), (2026, 9, 15, 2, "autumn"), (2026, 10, 31, 6, "halloween"), (2026, 11, 1, 0, "autumn"),
        ] {
            w.today = Today { year, month, day, weekday, ..w.today };
            assert_eq!(w.see().theme, want, "{year}-{month}-{day}");
        }
        assert_eq!([2024, 2025, 2026, 2027, 2038].map(easter), [(3, 31), (4, 20), (4, 5), (3, 28), (4, 25)]);
    }

    #[test]
    fn the_button_wakes_a_dark_screen() {
        let mut w = World::new("button-dark");
        for (view, scene) in [("character", "asleep"), ("clock", "clock")] {
            w.set(json!({"view": view})).seen.idle = 4000.0;
            w.now += 4000.0;
            assert!(w.see().look.off);
            let s = w.press().see();
            assert_eq!((&*s.scene, s.look.off), (scene, false), "only lights up");
            w.now += 1801.0;
            assert!(w.see().look.off, "nobody is there, so it goes dark again");
            w.seen.idle = 0.0;
            assert!(!w.see().look.off);
        }
    }

    #[test]
    fn clock_and_degrees() {
        let mut w = World::new("clock");
        assert_eq!((&*w.see().info.time, &*w.see().info.date), ("13:05", "Tue 22 Dec"));
        w.set(json!({"clock": {"hours": 12, "month_first": true}}));
        assert_eq!((&*w.see().info.time, &*w.see().info.date), (" 1:05", "Tue Dec 22"));
        w.today.hour = 0;
        assert_eq!(w.see().info.time, "12:05");
        assert_eq!([-0.4, -3.6, 21.4].map(|t| degrees(t, false)), ["0", "-4", "21"]);
        assert_eq!(degrees(-40.0, true), "-40");
    }

    #[test]
    fn what_the_pico_gets() {
        let mut w = World::new("pico");
        w.play();
        let s = w.set(json!({"talk_seconds": 20, "screen": {"brightness": 100, "flip": true}, "games": {"gta": {"lines": ["Hi"]}}})).see();
        assert_eq!(pico::lines(&s, w.now, 0x0220), "look\t255\t1\t0\t0\t1\ntalk\t20\tJason\tHi\ninfo\t13:05\tTue 22 Dec\t\tcloud\t00:00\t0\t\tHi, I'm Grodd!\nbeat\t0\t0\ncompanion\tgta\t3\t1\t2\tA job\n");
        assert!(pico::lines(&World::new("quiet").see(), w.now, 0x0220).ends_with("companion\tcalm\t-\t0\t-\t\n"));
    }

    #[test]
    fn music_and_other_games() {
        let mut w = World::new("music");
        w.seen.music = Some(crate::sound::Music { name: "Spotify".into(), beat: Some((w.now - 0.1, 0.5)), ..Default::default() });
        w.seen.idle = 4000.0;
        let s = w.see();
        assert_eq!((&*s.scene, &*s.reason, s.look.off, s.playing), ("music", "Listening to Spotify", false, false));
        assert!(pico::lines(&s, w.now, 0x0220).ends_with("\nbeat\t400\t500\ncompanion\tmusic\t-\t0\t-\t\n"));
        w.seen.music.as_mut().unwrap().dress = "kanye".into();
        assert!(pico::lines(&w.see(), w.now, 0x0220).contains("\t500\t1\tkanye\ncompanion"));
        assert!(pico::lines(&s, w.now + 30.0, 0x0220).contains("beat\t400\t500"), "always the next one");
        assert!(pico::lines(&s, w.now, 0x0210).ends_with("companion\thappy\t-\t0\t-\t\n"), "older firmware does not know music");
        w.seen.front = Some(Program { exe: "fm.exe".into(), title: "FM".into(), folder: r"C:\steamapps\common\fm".into(), process: 9 });
        let s = w.see();
        assert_eq!((&*s.scene, s.playing, s.talk.every), ("keyboard", true, 0));
        w.seen = Seen::default();
        w.seen.music = Some(crate::sound::Music { name: "Spotify".into(), dress: "kanye".into(), ..Default::default() });
        w.e.hold(Some("clock"), Found::default());
        let s = w.see();
        assert_eq!((&*s.scene, &*s.dress), ("clock", "kanye"), "the small face wears it too");
        for scene in ["music", "controller", "keyboard"] { w.e.hold(Some(scene), Found::default()); assert_eq!(w.see().scene, scene) }
    }

    #[test]
    fn notifications() {
        let mut w = World::new("notices");
        w.e.notify(&w.s, "Vesktop", false, w.now);
        let s = w.see();
        assert_eq!((&*s.scene, &*s.notice, &*s.reason), ("notice", "Vesktop", "Vesktop has something for you"));
        let lines = pico::lines(&s, w.now, 0x0239);
        assert!(lines.contains("\nnotice\tVesktop\n") && lines.ends_with("\ncompanion\tnotice\t-\t0\t-\t\n"));
        assert!(pico::lines(&s, w.now, 0x0238).contains("\tVesktop\nbeat") && pico::lines(&s, w.now, 0x0238).ends_with("\ncompanion\tmessage\t-\t0\t-\t\n"), "older firmware shows a note");
        w.e.say(&w.s, "Hi", w.now);
        assert_eq!(w.see().scene, "message", "your own go first");
        w.press();
        assert_eq!(w.see().scene, "notice");
        w.press();
        assert_eq!(w.see().scene, "calm", "the button puts it away");
        w.e.notify(&w.s, "Vesktop", false, w.now);
        w.now += 5.0;
        assert_eq!(w.see().scene, "calm", "and so does time");
        let mut shows = |patch: Value, app: &str, playing: bool| { let s = w.s.with(&patch); w.e.notice = None; w.e.notify(&s, app, playing, w.now); w.e.notice.is_some() };
        assert!(!shows(json!({"notices": {"on": false}}), "Vesktop", false) && !shows(json!({"notices": {"hidden": ["vesktop"]}}), "Vesktop", false));
        assert!(shows(json!({}), "Vesktop", true) && !shows(json!({"notices": {"in_games": false}}), "Vesktop", true));
        w.e.notice = None;
        w.e.control(&w.s, "start", w.now);
        w.e.notify(&w.s, "Vesktop", false, w.now);
        assert!(w.e.notice.is_none(), "not while you focus");
    }

    #[test]
    fn in_a_call() {
        let mut w = World::new("call");
        w.seen.call = 2;
        w.seen.idle = 4000.0;
        let s = w.see();
        assert_eq!((&*s.scene, s.call, s.look.off), ("call", 2, false));
        assert!(pico::lines(&s, w.now, 0x0239).contains("\ncall\t2\n") && pico::lines(&s, w.now, 0x0238).ends_with("\ncompanion\tcalm\t-\t0\t-\t\n"));
        w.play();
        assert_eq!((&*w.see().scene, w.see().call), ("gta", 2), "a small one during a game");
        assert_eq!(w.set(json!({"discord": {"on": false}})).see().call, 0);
        assert_eq!(w.set(json!({"discord": {"on": true}, "view": "clock"})).see().scene, "clock");
    }

    #[test]
    fn plays_minecraft_along() {
        use crate::craft::Craft;
        let mut w = World::new("craft");
        w.seen.front = Some(Program { exe: "javaw.exe".into(), title: "Minecraft 26.3".into(), process: 5, ..Program::default() });
        let s = w.see();
        assert_eq!((&*s.scene, s.health, s.night, s.dead, s.game), ("minecraft", None, false, false, Some(5)), "without the mod");
        w.seen.craft = Some(Craft { fps: Some(144), health: Some(5), dead: false, night: true, creeper: true });
        let s = w.see();
        assert_eq!((s.health, s.night, s.creeper, s.dead), (Some(5), true, true, false));
        assert!(pico::lines(&s, w.now, 0x0239).contains("\ncraft\t5\t1\t1\n") && !pico::lines(&s, w.now, 0x0238).contains("craft\t5"));
        let s = w.set(json!({"games": {"minecraft": {"hearts": false, "react": false}}})).see();
        assert_eq!((s.health, s.night, s.creeper), (None, false, false));
        w.seen.craft = Some(Craft { dead: true, health: Some(0), ..Craft::default() });
        assert!(w.see().dead && !w.set(json!({"games": {"minecraft": {"death": false}}})).see().dead);
        // Its own frames go before what Windows counts.
        w.set(json!({"view": "pc"})).seen.craft = Some(Craft { fps: Some(144), ..Craft::default() });
        w.seen.health = Some(Health { cpu: 7, cpu_temp: None, gpu: Some(97), gpu_temp: Some(71), memory: 48, fps: Some(90) });
        let s = w.see();
        assert_eq!((&*s.scene, s.pc.unwrap().fps), ("pc", Some(144)));
        assert!(pico::lines(&s, w.now, 0x0239).contains("\npc\t7\t-\t97\t71\t48\t144\n"));
        assert!(pico::lines(&s, w.now, 0x0238).ends_with("\ncompanion\tclock\t-\t0\t-\t\n"));
        w.play();
        w.seen.craft = None;
        assert_eq!(w.see().pc.unwrap().fps, Some(90));
        w.seen.front = None;
        assert_eq!(w.see().pc.unwrap().fps, None, "no game");
        assert_eq!(w.set(json!({"view": "character"})).see().pc, None);
    }

    #[test]
    fn settings() {
        let s = Settings::default();
        assert_eq!(s, s.with(&s.0), "every default is allowed");
        for bad in [json!({"screen": {"brightness": 500, "flip": 1, "night_from": "25:00"}}), json!({"screen": null}), json!({"mood": ["calm"]}),
            json!({"what": 1}), json!({"programs": "x"}), json!({"programs": [{"name": "a"}]}), json!({"weather": {"town": {"name": "x"}}}),
            json!({"talk_seconds": true}), json!({"focus": 5}), json!({"music": {"apps": [{"name": "x"}]}}), json!({"theme": {"color": "red;}", "style": "beos"}}), json!([1])] {
            assert_eq!(s, s.with(&bad), "{bad}");
        }
        let w = World::new("file");
        let file = w.dir.join("new folder/settings.json");
        s.with(&json!({"screen": {"flip": true}, "theme": {"color": "#12ab9f"}, "games": {"gta": {"lines": ["Caf\u{e9}\tnow", "", "x".repeat(90)]}}})).save(&file).unwrap();
        let again = Settings::load(&file);
        assert_eq!((again.on("screen.flip"), again.number("screen.brightness"), again.text("theme.color")), (true, 60, "#12ab9f"));
        assert_eq!(*again.get("games.gta.lines"), json!(["Cafe now", "x".repeat(48)]));
        std::fs::write(&file, "{broken").unwrap();
        assert_eq!(Settings::load(&file), s);
    }
}
