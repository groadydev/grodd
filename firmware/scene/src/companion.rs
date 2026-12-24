//! Follows the messages from the PC and decides what to show.
use crate::words::TITLE_MAX;
use crate::themes::{Air, Theme};
use crate::{render, Cover, Craft, Data, Pc, Crowd, Frame, Info, Scene, Sky, Song, COVER, LONG_AGO, TALK_EVERY, TALK_FIRST, TALK_LAST};

/// Every scene stays at least this long: the wake-up plays to its end, and
/// others open their eyes before the next one.
const WAKE_UP: i64 = 3400;
const HOLD: i64 = 400;
/// How long after the PC goes quiet it falls asleep, saying why, and goes dark.
const SLEEP: i64 = 10_000;
const DARK: i64 = 600_000;

/// A short text kept in place.
#[derive(Clone, Copy, PartialEq)]
struct Text<const N: usize>([u8; N], usize);

impl<const N: usize> Text<N> {
    const EMPTY: Self = Text([0; N], 0);
    fn new(text: &str) -> Self {
        let mut out = Self::EMPTY;
        for (to, &from) in out.0.iter_mut().zip(text.as_bytes()) { *to = from; out.1 += 1 }
        out
    }
    fn get(&self) -> &[u8] {
        &self.0[..self.1]
    }
}

/// How the screen itself behaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look { pub brightness: u8, pub flip: bool, pub invert: bool, pub off: bool }

/// Everything the PC decides.
#[derive(Clone, Copy)]
struct State {
    scene: Scene,
    wanted: Option<u8>,
    dead: bool,
    profile: Option<u8>,
    mission: Text<TITLE_MAX>,
    announce: bool,
    every: i64,
    who: Text<16>,
    say: Text<64>,
    time: Text<5>,
    date: Text<16>,
    temp: Text<4>,
    sky: Sky,
    left: Text<5>,
    done: i32,
    round: Text<5>,
    note: Text<64>,
    pc: Pc,
    notice: Text<24>,
    call: bool,
    muted: bool,
    craft: Craft,
}

pub struct Companion {
    scene: Scene,
    from: Option<Scene>,
    changed: i64,
    seed: i64,
    now: State,
    /// The line being spoken. A new one waits until it is finished.
    say: Text<64>,
    /// When the PC last said something, if it ever did.
    heard: Option<i64>,
    began: i64,
    dead_at: i64,
    profile_at: i64,
    mission_at: i64,
    craft_at: i64,
    /// When there was a beat, and the time between beats.
    beat: (i64, i64),
    dress: Crowd,
    theme: Option<&'static Theme>,
    air: Option<&'static Air>,
    title: Text<64>,
    artist: Text<64>,
    /// When the song would have started, or how far it is when it is paused.
    song_at: i64,
    paused: bool,
    length: i64,
    cover: Option<Cover>,
    look: Look,
}

impl Companion {
    pub fn new(now: i64) -> Self {
        Companion {
            scene: Scene::Boot, from: None, changed: now, seed: 0, heard: None, began: now, say: Text::EMPTY,
            dead_at: -LONG_AGO, profile_at: -LONG_AGO, mission_at: -LONG_AGO, craft_at: -LONG_AGO, beat: (0, 0), dress: Crowd::NOBODY, theme: None, air: None,
            title: Text::EMPTY, artist: Text::EMPTY, song_at: 0, paused: true, length: 0, cover: None,
            look: Look { brightness: 0x8f, flip: false, invert: false, off: false },
            now: State {
                scene: Scene::Calm, wanted: None, dead: false, profile: None, mission: Text::EMPTY, announce: true,
                every: TALK_EVERY, who: Text::EMPTY, say: Text::EMPTY, time: Text::EMPTY, date: Text::EMPTY,
                temp: Text::EMPTY, sky: Sky::Cloud, left: Text::EMPTY, done: 0, round: Text::EMPTY, note: Text::EMPTY,
                pc: Pc::default(), notice: Text::EMPTY, call: false, muted: false, craft: Craft::default(),
            },
        }
    }

    /// One line from app/src/pico.rs: a word, then its values, with tabs between.
    /// A dash or nothing means unknown. Lines that make no sense are ignored.
    pub fn hear(&mut self, line: &[u8], now: i64) {
        let Ok(line) = core::str::from_utf8(line) else { return };
        let mut parts = line.trim_end_matches(['\r', '\n']).split('\t');
        let kind = parts.next().unwrap_or("");
        let mut p = [""; 8];
        let mut n = 0;
        for (to, from) in p.iter_mut().zip(parts) { *to = from; n += 1 }
        let number = |s: &str, max: i64| s.parse().ok().filter(|n| (0..=max).contains(n));
        match (kind, n) {
            ("look", 5..) => {
                self.look = Look {
                    brightness: number(p[0], 255).unwrap_or(0x8f) as u8, flip: p[1] == "1", invert: p[2] == "1", off: p[3] == "1",
                };
                self.now.announce = p[4] == "1";
            }
            ("talk", 3..) => {
                // Shorter than this and it would never stop talking.
                self.now.every = number(p[0], 86_400).map_or(TALK_EVERY, |s| if s == 0 { 0 } else { s.max(10) * 1000 });
                (self.now.who, self.now.say) = (Text::new(p[1]), Text::new(p[2]));
            }
            ("info", 8..) => {
                (self.now.time, self.now.date, self.now.temp) = (Text::new(p[0]), Text::new(p[1]), Text::new(p[2]));
                self.now.sky = Sky::from_name(p[3]).unwrap_or_default();
                (self.now.left, self.now.done) = (Text::new(p[4]), number(p[5], 100).unwrap_or(0) as i32);
                (self.now.round, self.now.note) = (Text::new(p[6]), Text::new(p[7]));
            }
            // How soon the next beat is, the time between beats, a 1 that
            // older firmware takes for a goatee, and who to look like.
            ("beat", 2..) => {
                self.beat = (now + number(p[0], 5000).unwrap_or(0), number(p[1], 5000).unwrap_or(0));
                self.dress = Crowd::from_names(p[3]);
            }
            // The name of a theme, or nothing, and of the weather, see Air::choose.
            ("theme", 1..) => {
                self.theme = Theme::from_name(p[0]);
                self.air = Air::choose(p[1], self.theme);
            }
            // Title, artist, how far it is and how long, in milliseconds, and a 1 when paused.
            ("song", 5..) => {
                (self.title, self.artist, self.paused) = (Text::new(p[0]), Text::new(p[1]), p[4] == "1");
                let pos = number(p[2], 360_000_000).unwrap_or(0);
                self.song_at = if self.paused { pos } else { now - pos };
                self.length = number(p[3], 359_999_000).unwrap_or(0);
            }
            // Some rows of the cover, from this one on, 11 hex digits each. Without
            // them there is no cover.
            ("cover", 2..) => {
                let from = number(p[0], COVER as i64 - 1).unwrap_or(0) as usize;
                if p[1].is_empty() { self.cover = None } else {
                    let cover = self.cover.get_or_insert([0; COVER as usize]);
                    for (row, i) in cover[from..].iter_mut().zip(0..) {
                        let Some(bits) = p[1].get(i * 11..i * 11 + 11).and_then(|h| u64::from_str_radix(h, 16).ok()) else { break };
                        *row = bits;
                    }
                }
            }
            // Percent, degrees, percent, degrees, percent and frames per second.
            ("pc", 6..) => {
                let n = |i: usize, most| number(p[i], most).map(|n| n as i32);
                self.now.pc = Pc { cpu: n(0, 100).unwrap_or(0), cpu_temp: n(1, 150), gpu: n(2, 100), gpu_temp: n(3, 150), memory: n(4, 100).unwrap_or(0), fps: n(5, 9999) };
            }
            ("notice", 1..) => self.now.notice = Text::new(p[0]),
            // A 1 during a call, or a 2 when nobody hears you.
            ("call", 1..) => (self.now.call, self.now.muted) = (p[0] != "0", p[0] == "2"),
            // Health, and a 1 at night and when a creeper hisses.
            ("craft", 3..) => {
                let craft = Craft { health: number(p[0], 20).map(|n| n as i32), night: p[1] == "1", creeper: p[2] == "1" };
                if (craft.night, craft.creeper) != (self.now.craft.night, self.now.craft.creeper) { self.craft_at = now }
                self.now.craft = craft;
            }
            ("companion", 5..) => {
                let Some(scene) = Scene::from_name(p[0]) else { return };
                let mission = Text::new(p[4]);
                let profile = number(p[3], 4).map(|n| n as u8);
                self.follow(scene, number(p[1], 6).map(|n| n as u8), p[2] == "1", profile, mission, now);
            }
            _ => return,
        }
        self.heard = Some(now);
    }

    fn follow(&mut self, scene: Scene, wanted: Option<u8>, dead: bool, profile: Option<u8>, mission: Text<TITLE_MAX>, now: i64) {
        // What is already going on when a game appears is not news.
        let appeared = scene != self.now.scene;
        let at = if appeared { -LONG_AGO } else { now };
        if mission != self.now.mission || appeared { self.mission_at = at }
        if dead != self.now.dead || appeared { self.dead_at = at }
        if profile != self.now.profile || appeared { self.profile_at = at }
        if appeared { self.craft_at = at }
        self.now = State { scene, wanted, dead, profile, mission, ..self.now };
    }

    /// The picture for this moment. `random` picks the next splash text.
    pub fn show(&mut self, now: i64, random: u32) -> Frame {
        if self.silent(now) > SLEEP && self.now.scene != Scene::Alone {
            self.follow(Scene::Alone, None, false, None, Text::EMPTY, now);
        }
        if self.scene != self.now.scene && now - self.changed >= if self.scene == Scene::Boot { WAKE_UP } else { HOLD } {
            self.from = Some(self.scene).filter(|&s| s != Scene::Boot);
            (self.scene, self.changed, self.seed) = (self.now.scene, now, (random % 1_000_000) as i64);
        }
        let s = &self.now;
        let since = now - self.changed;
        let talking = s.every > 0 && (TALK_FIRST..TALK_FIRST + TALK_LAST).contains(&(since % s.every));
        if !talking || self.say.1 == 0 { self.say = s.say }
        let d = Data {
            wanted: s.wanted, mission: s.mission.get(), dead: s.dead, profile: s.profile,
            mission_age: if s.announce { now - self.mission_at } else { LONG_AGO },
            dead_age: now - self.dead_at, profile_age: now - self.profile_at,
            beat: if self.beat.1 > 0 { (now - self.beat.0).rem_euclid(self.beat.1) } else { 0 }, period: self.beat.1, dress: self.dress, theme: self.theme, air: self.air,
            song: Song { title: self.title.get(), artist: self.artist.get(), pos: if self.paused { self.song_at } else { now - self.song_at }, length: self.length, paused: self.paused, cover: self.cover.as_ref() },
            every: s.every, who: s.who.get(), say: self.say.get(),
            info: Info {
                time: s.time.get(), date: s.date.get(), temp: s.temp.get(), sky: s.sky,
                left: s.left.get(), done: s.done, round: s.round.get(), note: s.note.get(),
            },
            pc: s.pc, notice: s.notice.get(), call: s.call, muted: s.muted, craft: s.craft, craft_age: now - self.craft_at,
        };
        render(self.scene, self.from, now, since, self.seed, &d)
    }

    pub fn look(&self, now: i64) -> Look {
        Look { off: self.look.off || self.silent(now) > DARK, ..self.look }
    }

    /// Is the PC there to hear about the button? It talks at least once a second.
    pub fn connected(&self, now: i64) -> bool {
        self.heard.is_some_and(|heard| now - heard < 3000)
    }

    /// Since the start when there never was a PC.
    fn silent(&self, now: i64) -> i64 {
        now - self.heard.unwrap_or(self.began)
    }
}
