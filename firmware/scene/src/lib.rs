//! The companion's scenes, ported from design/companion.js.
//!
//! The JavaScript design stays in charge: tools/firmware-test.js checks that
//! every frame here has exactly the same pixels.
#![no_std]
#![allow(clippy::too_many_arguments)]

pub mod art;
pub mod companion;
pub mod display;
pub mod frame;
mod screens;
pub mod themes;
mod words;

use art::*;
use core::f64::consts::PI;
pub use companion::{Companion, Look};
pub use frame::{Frame, H, W};
use frame::{glyph, in_round, round, text_width};
use themes::{air, Air, hat, hat_on, props, Theme};
use words::{mission_lines, wrap};

/// An age for things that never happened, or happened too long ago to matter.
pub const LONG_AGO: i64 = 1 << 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene { Boot, Calm, Happy, Curious, Surprised, Love, Sad, Focused, Asleep, Minecraft, Cyberpunk, Gta, Batman, Fortnite, Music, Player, Controller, Keyboard, Clock, Weather, Focus, Message, Alone, Goodbye, Away, Pc, Notice, Call }

impl Scene {
    pub fn from_name(name: &str) -> Option<Scene> {
        use Scene::*;
        Some(match name {
            "boot" => Boot, "calm" => Calm, "happy" => Happy, "curious" => Curious, "surprised" => Surprised,
            "love" => Love, "sad" => Sad, "focused" => Focused, "asleep" => Asleep,
            "minecraft" => Minecraft, "cyberpunk" => Cyberpunk, "gta" => Gta, "batman" => Batman, "fortnite" => Fortnite,
            "music" => Music, "player" => Player, "controller" => Controller, "keyboard" => Keyboard,
            "clock" => Clock, "weather" => Weather, "focus" => Focus, "message" => Message, "alone" => Alone, "goodbye" => Goodbye, "away" => Away,
            "pc" => Pc, "notice" => Notice, "call" => Call,
            _ => return None,
        })
    }
}

/// What the PC reports. Ages are milliseconds since the last change.
#[derive(Clone, Copy)]
pub struct Data<'a> {
    pub wanted: Option<u8>,
    pub mission: &'a [u8],
    pub mission_age: i64,
    pub dead: bool,
    pub dead_age: i64,
    pub profile: Option<u8>,
    pub profile_age: i64,
    /// The music: milliseconds since a beat, and between beats. 0 means unknown.
    pub beat: i64,
    pub period: i64,
    pub dress: Crowd,
    pub theme: Option<&'static Theme>,
    /// What the weather on the screen is, see Air::choose.
    pub air: Option<&'static Air>,
    pub song: Song<'a>,
    /// Milliseconds between spoken lines, 0 for never.
    pub every: i64,
    /// Who speaks and what, instead of the built-in lines.
    pub who: &'a [u8],
    pub say: &'a [u8],
    pub info: Info<'a>,
    pub pc: Pc,
    /// The app that has a notification.
    pub notice: &'a [u8],
    /// Whether you are in a call, and cannot be heard there.
    pub call: bool,
    pub muted: bool,
    pub craft: Craft,
    pub craft_age: i64,
}

/// How the PC is doing: percent, degrees and frames per second.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Pc { pub cpu: i32, pub cpu_temp: Option<i32>, pub gpu: Option<i32>, pub gpu_temp: Option<i32>, pub memory: i32, pub fps: Option<i32> }

/// What the Minecraft mod tells. Two health is one heart, and a creeper hisses.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Craft { pub health: Option<i32>, pub night: bool, pub creeper: bool }
impl Craft {
    fn low(&self) -> bool { self.health.is_some_and(|h| h <= 6) }
}

/// The rows of a cover. Bit x is the pixel in column x.
pub type Cover = [u64; COVER as usize];
pub const COVER: i32 = 44;

/// What is playing. No title means nothing is, and no length means it is unknown.
#[derive(Clone, Copy, Default)]
pub struct Song<'a> {
    pub title: &'a [u8],
    pub artist: &'a [u8],
    /// In milliseconds.
    pub pos: i64,
    pub length: i64,
    pub paused: bool,
    pub cover: Option<&'a Cover>,
}

/// What the information screens show. Empty means unknown.
#[derive(Clone, Copy, Default)]
pub struct Info<'a> {
    pub time: &'a [u8],
    pub date: &'a [u8],
    pub temp: &'a [u8],
    pub sky: Sky,
    pub left: &'a [u8],
    pub done: i32, // percent
    pub round: &'a [u8],
    pub note: &'a [u8],
}
pub use screens::Sky;

impl Default for Data<'_> {
    fn default() -> Self {
        Data {
            wanted: None, mission: b"", mission_age: LONG_AGO, dead: false, dead_age: LONG_AGO, profile: None,
            profile_age: LONG_AGO, beat: 0, period: 0, dress: Crowd::NOBODY, theme: None, air: None, song: Song::default(), every: TALK_EVERY, who: b"", say: b"", info: Info::default(),
            pc: Pc::default(), notice: b"", call: false, muted: false, craft: Craft::default(), craft_age: LONG_AGO,
        }
    }
}

// ---------------------------------------------------------------------- life
fn ease(x: f64) -> f64 {
    if x < 0.0 { 0.0 } else if x > 1.0 { 1.0 } else { x * x * (3.0 - 2.0 * x) }
}
fn wave(t: i64, period: i64) -> f64 {
    libm::sin(t as f64 / period as f64 * 2.0 * PI)
}
fn sway(t: i64, period: i64, size: f64) -> i32 {
    round(wave(t, period) * size)
}
fn gaze(t: i64) -> (i32, i32) {
    let (i, n) = ((t / 1300) as usize, LOOKS.len());
    let k = ease((t % 1300) as f64 / 160.0);
    let (a, b) = (LOOKS[(i + n - 1) % n], LOOKS[i % n]);
    (round(a.0 + (b.0 - a.0) * k), round(a.1 + (b.1 - a.1) * k))
}
fn blink(t: i64) -> f64 {
    let p = (t + 1200) % 4100;
    let one = |q: i64| match q {
        0..=79 => 1.0 - q as f64 / 80.0,
        80..=109 => 0.0,
        110..=210 => (q - 110) as f64 / 100.0,
        _ => 1.0,
    };
    let first = one(p - 3500);
    if t / 4100 % 3 == 2 { first.min(one(p - 3780)) } else { first }
}

// ---------------------------------------------------------------------- face
#[derive(Clone, Copy, PartialEq)]
enum Eyes { Open, Closed, Heart }

#[derive(Clone, Copy)]
struct Mood {
    w: i32, h: i32, mini_w: i32,
    top: f64, slant: f64, cheek: f64,
    eyes: Eyes,
    mouth: (Art, Art), // full size, mini
    blush: bool,
    pupil: (i32, i32),
    tilt: bool,
    corner: Option<i32>,
}

const SMILE: (Art, Art) = (MOUTH_SMILE, MINI_SMILE);
const SMALL: (Art, Art) = (MOUTH_SMALL, MINI_SMALL);
const SMIRK: (Art, Art) = (MOUTH_SMIRK, MINI_SMIRK);

const BASE: Mood = Mood {
    w: 24, h: 26, mini_w: 10, top: 0.0, slant: 0.0, cheek: 0.0, eyes: Eyes::Open, mouth: SMILE,
    blush: true, pupil: (14, 18), tilt: false, corner: None,
};

fn mood(scene: Scene) -> Mood {
    match scene {
        Scene::Happy => Mood { w: 26, h: 24, cheek: 0.62, mouth: (MOUTH_GRIN, MINI_GRIN), ..BASE },
        Scene::Curious => Mood { mouth: SMALL, tilt: true, blush: false, ..BASE },
        Scene::Surprised => Mood { w: 26, h: 28, mouth: (MOUTH_OH, MINI_OH), blush: false, pupil: (8, 10), ..BASE },
        Scene::Love => Mood { eyes: Eyes::Heart, ..BASE },
        Scene::Sad => Mood { h: 24, top: 0.16, slant: -0.36, mouth: (MOUTH_FROWN, MINI_FROWN), blush: false, pupil: (12, 14), ..BASE },
        Scene::Focused => Mood { top: 0.24, slant: 0.1, mouth: (MOUTH_TONGUE, MINI_TONGUE), blush: false, pupil: (12, 14), ..BASE },
        Scene::Asleep => Mood { eyes: Eyes::Closed, mouth: (MOUTH_BREATH, MINI_BREATH), ..BASE },
        _ => BASE,
    }
}

/// `up` is how much higher the face sits when it wears no hat.
struct Pose { mini: bool, at: i32, gap: i32, look: Option<(i32, i32)>, open: f64, no_blink: bool, outfit: bool, mouth: bool, dy: i32, up: i32 }
const FULL: Pose = Pose { mini: false, at: 64, gap: 24, look: None, open: 1.0, no_blink: false, outfit: false, mouth: true, dy: 0, up: 0 };
const MINI: Pose = Pose { mini: true, at: 21, gap: 9, ..FULL };

/// side is -1 (left) or 1 (right). open from 0 to 1 squashes the eye for blinks.
fn eye(f: &mut Frame, cx: i32, cy: i32, side: i32, m: &Mood, open: f64, look: (i32, i32), mini: bool) {
    let w = m.w;
    let h = (round(m.h as f64 * open / 2.0) * 2).max(if mini { 2 } else { 4 });
    let (x0, y0) = (cx - w / 2, cy - h / 2);
    let corner = m.corner.unwrap_or(if mini { 4 } else { 10 });
    let lids = open > 0.5 && (m.top != 0.0 || m.slant != 0.0);
    let r = w as f64 * 0.62;
    let yc = h as f64 * (1.0 - m.cheek) + r;
    for i in 0..w {
        let from_middle = i as f64 + 0.5 - w as f64 / 2.0;
        let lid = m.top * h as f64 - from_middle * side as f64 * m.slant;
        for j in 0..h {
            if !in_round(i, j, w, h, corner) || (lids && (j as f64) < lid) { continue }
            if m.cheek != 0.0 && open > 0.5 {
                let dy = j as f64 + 0.5 - yc;
                if from_middle * from_middle + dy * dy < r * r { continue }
            }
            f.set(x0 + i, y0 + j, true);
        }
    }
    if (open < 0.75 && !(m.corner.is_some() && h >= 10)) || m.cheek != 0.0 { return }
    let lid = m.top * h as f64 / 2.0;
    if mini {
        let px = cx + look.0.signum() * 2;
        let py = cy as f64 + lid + look.1 as f64;
        f.round(px - 3, round(py - 4.0), 6, 8, 3, false);
        f.rect(px, round(py - 3.0), 2, 2, true);
        return;
    }
    let (pw, ph) = (m.pupil.0, if m.corner.is_some() { m.pupil.1.min(h - 6) } else { m.pupil.1 });
    let px = round((cx - pw / 2) as f64 + look.0 as f64 * 0.4);
    let py = round(cy as f64 - ph as f64 / 2.0 + lid + look.1 as f64);
    f.round(px, py, pw, ph, if m.corner.is_some() { 0 } else { 7 }, false);
    if pw < 10 { f.rect(px + pw - 5, py + 2, 3, 3, true); return }
    if m.corner.is_some() { f.rect(px + pw - 6, py + 2, 4, 4, true); return }
    f.disc((px + pw) as f64 - 5.5, py as f64 + 4.5, 2.6, true); // the glint keeps it alive
    if pw > 12 { f.rect(px + 3, py + ph - 6, 2, 2, true) }
}

fn closed_eye(f: &mut Frame, cx: i32, cy: i32, w: i32, depth: f64, thick: i32) {
    for i in 0..w {
        let u = (i as f64 + 0.5 - w as f64 / 2.0) / (w as f64 / 2.0);
        let y = cy as f64 + depth * libm::sqrt(1.0 - u * u) - depth / 2.0;
        f.rect(cx - w / 2 + i, round(y), 1, thick, true);
    }
}

fn face(f: &mut Frame, name: Scene, t: i64, m: Mood, pose: Pose) {
    let (mini, cx) = (pose.mini, pose.at);
    let look = pose.look.unwrap_or_else(|| match name {
        Scene::Calm => gaze(t),
        Scene::Focused => (0, 1),
        _ => (0, 0),
    });
    let open = pose.open.min(if name == Scene::Surprised || pose.no_blink { 1.0 } else { blink(t) });
    let bob = match name {
        Scene::Happy => round(libm::fabs(wave(t, 900)) * -2.0) + 1,
        Scene::Asleep => sway(t, 3600, 0.9),
        _ => pose.dy,
    } - if f.theme.is_some() { 0 } else { pose.up };
    if !pose.outfit { hat(f, cx, 15) } // hidden under a helmet

    let ey = if mini { 35 + bob + look.1.signum() } else { 33 + bob + look.1 };
    let ex = if mini { look.0.signum() } else { look.0 };
    for side in [-1, 1] {
        let (mut e, mut dy) = (m, 0);
        if m.tilt {
            dy = side * -2;
            if side < 0 { e.w -= 4; e.h -= 6; e.pupil = (12, 14) }
        }
        if mini { e.w = m.mini_w; e.h = round(e.h as f64 * 0.27) * 2 }
        let (x, y) = (cx + side * pose.gap + ex, ey + dy);
        match m.eyes {
            Eyes::Closed if mini => closed_eye(f, x, y + 1, 10, 3.0, 2),
            Eyes::Closed => closed_eye(f, x, y + 3, 22, 7.0, 3),
            Eyes::Heart if open > 0.5 => {
                let beat = if t % 1000 < 140 { -1 } else { 0 };
                f.art(HEART, x - 11, y - 9 + beat);
                f.disc(x as f64 - 5.5, y as f64 - 4.5 + beat as f64, 1.6, false);
            }
            _ => eye(f, x, y, side, &e, open, look, mini),
        }
    }
    if m.blush && !mini {
        for side in [-1, 1] {
            for j in 0..4 {
                for i in 0..10 {
                    if (i + j) % 2 == 0 && in_round(i, j, 10, 4, 2) { f.set(cx + side * 45 - 5 + i, 48 + j + bob, true) }
                }
            }
        }
    }
    if pose.mouth {
        let mut art = if mini { m.mouth.1 } else { m.mouth.0 };
        if name == Scene::Asleep && !mini && wave(t, 3600) > 0.0 { art = MOUTH_SMALL }
        let y = if mini { 47 } else { 54 } - art.len() as i32 / 2 + bob;
        let x = cx - art[0].len() as i32 / 2 + if mini { 0 } else { round(look.0 as f64 / 3.0) };
        f.art(art, x, y);
    }
    if !mini { accents(f, name, t, cx) }
}

fn accents(f: &mut Frame, name: Scene, t: i64, cx: i32) {
    match name {
        Scene::Curious => f.text(b"?", 107, 1 + sway(t, 1600, 1.0), 2),
        Scene::Surprised => for x in [103, 109] {
            f.round(x, 1, 3, 8, 1, true);
            f.rect(x, 11, 3, 3, true);
        },
        Scene::Asleep => for i in 0..3 {
            let p = (t as f64 / 3600.0 + i as f64 / 3.0) % 1.0;
            let s = if p > 0.45 { 2 } else { 1 };
            f.text(b"z", round(80.0 + p * 38.0), round(9.0 - p * 14.0) - (s - 1) * 2, s);
        },
        Scene::Love => for (x, offset) in [(92, 0.0), (30, 0.5)] {
            let p = (t as f64 / 2000.0 + offset) % 1.0;
            if p < 0.8 {
                f.art(&[".##.##.", "#######", "#######", ".#####.", "..###..", "...#..."], x + sway(t, 1400, 1.0), round(10.0 - p * 12.0));
            }
        },
        Scene::Sad => { // one tear: wells up, then falls
            let p = (t % 2600) as f64 / 2600.0;
            let y = 45 + round((p - 0.35).max(0.0) * 18.0);
            let tear: Art = &["..##..", "..##..", ".####.", ".#.###", ".#####", "..###."];
            if p > 0.1 { f.art(if p < 0.2 { &tear[3..] } else { tear }, cx + 35, y) }
        }
        _ => {}
    }
}

// ------------------------------------------------------------------- outfits
/// The wanted level, filling from the right. Unlit stars are dots.
fn stars(f: &mut Frame, game: Scene, level: Option<u8>, step: i32) {
    let Some(level) = level else { return };
    let n = if game == Scene::Gta { 6 } else { 5 };
    for i in 0..n {
        let x = 127 - (n - i) * step + step - 7;
        if i >= n - level as i32 { f.art(STAR, x, 4) } else { f.rect(x + 3, 7, 1, 1, true) }
    }
}

fn helmet(f: &mut Frame, x: i32, top: [i32; 5], tall: [i32; 5], w: i32) {
    for (r, row) in HELMET.iter().enumerate() {
        for (c, i) in row.bytes().zip(0..) {
            if c == b'#' { f.rect(x + i * w, top[r], w, tall[r], true) }
        }
    }
    hat(f, x + 4 * w, 12);
}

/// Colour becomes texture: solid or checkered.
fn pickaxe(f: &mut Frame, x: i32, y: i32) {
    for (row, r) in PICKAXE.iter().zip(0..) {
        for (tone, c) in row.bytes().zip(0..) {
            if tone == b'.' { continue }
            for j in y + r * 3..y + r * 3 + 3 {
                for i in x + c * 3..x + c * 3 + 3 {
                    if matches!(tone, b'B' | b'L') || (i + j) % 2 == 0 { f.set(i, j, true) }
                }
            }
        }
    }
}

fn hearts(f: &mut Frame, health: Option<i32>, t: i64) {
    let Some(health) = health else { return };
    for i in 0..10 {
        let shake = if health <= 6 && health > 0 { ((t / 90 * (i as i64 + 3)) >> 1) % 2 } else { 0 };
        f.art(HEARTS[(health - i * 2).clamp(0, 2) as usize], 82 + i % 5 * 9, 1 + if i > 4 { 8 } else { 0 } + shake as i32);
    }
}

fn minecraft(f: &mut Frame, t: i64, open: f64, d: &Data) {
    let (c, top, tall) = (&d.craft, [1, 6, 11, 16, 23], [5, 5, 5, 7, 7]);
    let wear = Mood { w: 16, h: 20, pupil: (12, 14), corner: Some(2), blush: false, mouth: (MOUTH_BLOCK, MINI_SMILE), ..BASE };
    if !c.creeper { hearts(f, c.health, t) }
    if c.creeper { // it hisses, flashes and grows
        let (on, shiver) = ((t / 180 % 2) as i32, (t / 60 % 2) as i32);
        helmet(f, 4 + shiver, top, tall, 9);
        let wear = Mood { pupil: (8, 10), mouth: (MOUTH_OH, MINI_OH), ..wear };
        face(f, Scene::Calm, t, wear, Pose { open, no_blink: open == 1.0, at: 40 + shiver, gap: 18, outfit: true, look: Some((3, 0)), ..FULL });
        f.rect(91 - on, 27 - on, 24 + on * 2, 24 + on * 2, true);
        for (row, y) in CREEPER.iter().zip(0..) {
            for (p, x) in row.bytes().zip(0..) { if p == b'.' { f.rect(91 + x * 3, 27 + y * 3, 3, 3, false) } }
        }
        return;
    }
    let low = c.low();
    if c.night || low { // nobody digs now
        let shiver = if low && t % 1500 < 400 { (t / 60 % 2) as i32 } else { 0 };
        helmet(f, 4 + shiver, top, tall, 9);
        let (wear, x) = if low { (Mood { mouth: (MOUTH_FROWN, MINI_FROWN), ..wear }, 0) } else { (wear, gaze(t).0) };
        face(f, Scene::Calm, t, wear, Pose { open, at: 40 + shiver, gap: 18, outfit: true, look: Some((x, 1)), ..FULL });
        if low { f.art(SWEAT, 71, 24 + round((t % 1700) as f64 / 1700.0 * 22.0)) }
        if c.night {
            f.big_art(FLAMES[(t / 160 % 3) as usize], 94, 20, 2);
            f.big_art(TORCH, 98, 32, 2);
        } else { pickaxe(f, 87, 23) }
        return;
    }
    let st = t % 1100; // wind up, strike, rest
    let k = match st {
        0..=449 => -ease(st as f64 / 450.0),
        450..=539 => -1.0 + 2.0 * (st - 450) as f64 / 90.0,
        _ => 1.0 - ease((st - 700) as f64 / 300.0),
    };
    let hit = st > 540 && st < 900;
    helmet(f, 4, top, tall, 9);
    face(f, Scene::Calm, t, wear, Pose { open, at: 40, gap: 18, outfit: true, look: Some((hit as i32, 1)), ..FULL });
    pickaxe(f, round(84.0 + k * 3.0), round(20.0 + k * 3.0));
    if hit {
        let p = (st - 540) as f64 / 360.0;
        for (x, y) in [(-6.0, 3.0), (3.0, -7.0), (7.0, 1.0)] {
            f.rect(round(118.0 + x * p), round(53.0 + y * p + 6.0 * p * p), 2, 2, true);
        }
    }
}

/// The aviators with the glint that sweeps across them.
fn aviators(f: &mut Frame, y0: i32, t: i64, opaque: bool) {
    for (j, y) in (0..AVIATORS.len()).zip(y0..H) {
        let row = &mut f.rows[y as usize];
        if opaque { *row &= !GLASS[j] }
        *row |= AVIATORS[j] | (glint(t, -30.0, j as i32) & GLASS[j]);
    }
}

/// The columns x of row j that the glint covers: 0 < x + j - sweep < 5.
fn glint(t: i64, start: f64, j: i32) -> u128 {
    let sweep = (t % 3400) as f64 / 3400.0 * 150.0 + start;
    let (from, to) = (libm::floor(sweep) as i32 + 1 - j, libm::ceil(sweep) as i32 + 5 - j);
    (from.max(0)..to.min(W)).fold(0, |row, x| row | 1 << x)
}

/// What it wears for some music: a picture that moves with the head, where a glint
/// may show, and what stands still.
pub struct Dress {
    pub name: &'static str,
    /// Its own eyes show, there is no hat of its own or headband, it wears a cap, it nods less,
    /// and its eyelids hang a little.
    eyes: bool, bare: bool, cap: bool, calm: bool, lids: bool,
    /// A portrait: narrower, and perhaps with eyes to shut.
    human: bool, blink: bool,
    /// Where its head begins, and where a hat goes, large and small.
    top: i32, brow: i32, mini_brow: i32,
    lit: &'static [u128], glass: &'static [u128], still: &'static [u128],
    /// The same for the small face, which does not nod.
    mini: &'static [u128], mini_glass: &'static [u128],
}

/// Everyone on a song, in order.
#[derive(Clone, Copy)]
pub struct Crowd([Option<&'static Dress>; 12]);

impl Crowd {
    pub const NOBODY: Crowd = Crowd([None; 12]);
    /// From names like "kanye+jay".
    pub fn from_names(names: &str) -> Crowd {
        let mut all = Crowd::NOBODY;
        let known = names.split('+').take(12).filter_map(|name| DRESSES.iter().find(|d| d.name == name));
        for (to, dress) in all.0.iter_mut().zip(known) { *to = Some(dress) }
        all
    }
    fn len(&self) -> usize { self.0.iter().flatten().count() }
}

fn shine(f: &mut Frame, glass: &[u128], n: i32, t: i64) {
    for (glass, j) in glass.iter().zip(0..H - n) { f.rows[(j + n) as usize] |= glass & glint(t, -3.0, j) }
}

/// The small face, in the look that goes with the music.
fn small_face(f: &mut Frame, name: Scene, t: i64, look: Option<(i32, i32)>, dress: Crowd) {
    let pose = Pose { look, ..MINI };
    // They take turns.
    let Some(l) = dress.0[(t / 8000) as usize % dress.len().max(1)] else { return face(f, name, t, mood(name), Pose { up: 5, ..pose }) };
    if l.eyes {
        face(f, name, t, mood(name), Pose { mouth: false, outfit: l.bare, ..pose });
    } else if !l.bare {
        hat(f, 21, 15);
    }
    f.picture(l.mini, 0);
    shine(f, l.mini_glass, 0, t);
    l.shut(f, 21, 0, blink(t));
    if l.bare { hat_on(f, 21, l.mini_brow, 0) }
}

impl Dress {
    /// Shuts the eyes of a portrait.
    fn shut(&self, f: &mut Frame, at: i32, n: i32, open: f64) {
        for x in [at - 12, at + 2] {
            if !self.blink || open >= 0.5 { return }
            f.rect(x, 32 + n, 10, 5, true);
            f.rect(x + 1, 34 + n, 8, 1, false);
        }
    }

    /// The headband on a portrait: over the hair or the hat, with a dark edge, down to the
    /// cups. Nothing sticks up above it.
    fn hoop(&self, f: &mut Frame, at: i32, n: i32, a: i32) {
        if !self.human { return }
        let (foot, b) = (30, 31 - self.top);
        let within = |x: i32, y: i32, k: i32| (x * (b - k)).pow(3) + (y * (a - k)).pow(3) < ((a - k) * (b - k)).pow(3);
        for y in 0..=b + 3 {
            for x in 0..=a {
                if (!within(x, y, -1) && y < b - 4) || within(x, y, 3) { continue }
                let lit = within(x, y, 0) && !within(x, y, 2);
                f.set(at + x, foot - y + n, lit);
                f.set(at - 1 - x, foot - y + n, lit);
            }
        }
    }

    fn draw(&self, f: &mut Frame, n: i32, t: i64) {
        f.picture(self.still, 0);
        f.picture(self.lit, n);
        shine(f, self.glass, n, t);
    }
}

/// Bands of the picture slip sideways.
fn tear(f: &mut Frame, seed: i64) {
    for y in 16..H as usize {
        let slip = [0i32, 4, 0, -5, 0, 3][(y / 5 + (seed % 6) as usize) % 6];
        f.rows[y] = f.rows[y].rotate_left(slip.rem_euclid(W) as u32);
    }
}

fn cyberpunk(f: &mut Frame, t: i64, open_line: bool, wanted: Option<u8>) {
    stars(f, Scene::Cyberpunk, wanted, 9);
    hat(f, 64, 15 - open_line as i32);
    if open_line {
        f.picture(&BEARD, 0);
        f.lift(10);
        aviators(f, 16, t, true);
    } else {
        aviators(f, 20, t, false);
        f.picture(&BEARD, 0);
    }
    let p = t % 4200; // Night City interference
    if p >= 3900 && p / 60 % 2 == 0 { tear(f, p / 60) }
}

/// GTA 6's Criminal Profile: calm at first, worse at every step.
struct Profile { silencer: bool, shots: i64, every: i64, blood: usize, fire: bool, wear: Mood }
const CROOK: Mood = Mood { w: 22, blush: false, ..BASE };
const COOL: Profile = Profile { silencer: false, shots: 0, every: 1, blood: 0, fire: false, wear: CROOK };
const PROFILES: [Profile; 5] = [
    Profile { silencer: true, wear: Mood { top: 0.36, pupil: (12, 14), mouth: (MOUTH_POISE, MINI_POISE), ..CROOK }, ..COOL },
    Profile { wear: Mood { top: 0.34, slant: 0.2, pupil: (12, 14), mouth: (MOUTH_FLAT, MINI_FLAT), ..CROOK }, ..COOL },
    Profile { shots: 1, every: 2400, blood: 5, wear: Mood { top: 0.32, slant: 0.45, pupil: (10, 12), mouth: (MOUTH_TEETH, MINI_TEETH), ..CROOK }, ..COOL },
    Profile { shots: 3, every: 2000, blood: 9, wear: Mood { h: 28, top: 0.08, slant: 0.3, pupil: (8, 10), tilt: true, mouth: (MOUTH_MANIC, MINI_MANIC), ..CROOK }, ..COOL },
    Profile { shots: 1, every: 400, blood: 14, fire: true, wear: Mood { top: 0.3, slant: 0.7, cheek: 0.01, mouth: (MOUTH_FANGS, MINI_FANGS), ..CROOK }, ..COOL },
];

fn fire(f: &mut Frame, cx: i32, t: i64) {
    let n = t / 130 % 4;
    for (row, y) in (if n % 2 == 0 { FIRE_0 } else { FIRE_1 }).iter().zip(3..) {
        let len = row.len() as i32;
        for (c, i) in row.bytes().zip(0..) {
            if c == b'#' { f.set(cx - 7 + if n < 2 { i } else { len - 1 - i }, y, true) }
        }
    }
}

fn gun(f: &mut Frame, x: i32, y: i32) {
    f.art(PISTOL, x, y);
    f.round(x - 4, y + 9, 13, 12, 5, false);
    f.round(x - 3, y + 10, 11, 10, 4, true); // the hand
    for dy in [13, 16] { f.rect(x + 3, y + dy, 5, 1, false) }
}

fn gta(f: &mut Frame, t: i64, open: f64, open_line: bool, d: &Data) {
    let bob = sway(t, 2400, 0.9);
    if let Some(p) = d.profile.and_then(|p| PROFILES.get(p as usize)) {
        let twitch = if p.fire { (t / 90 % 2) as i32 } else if p.wear.tilt && t % 1700 < 240 { (t / 60 % 2) as i32 * 2 - 1 } else { 0 };
        let (cx, q) = (44 + twitch, t % p.every);
        let shot = q < p.shots * 330 && q % 330 < 80;
        let (gx, gy) = (if shot { 90 } else { 93 }, 32 + bob - shot as i32);
        if p.fire { fire(f, cx, t) }
        face(f, Scene::Calm, t, p.wear, Pose { open, at: cx, gap: 20, outfit: p.fire, look: Some((2, 0)), ..FULL });
        for &(x, y, r) in &BLOOD[..p.blood] {
            if r > 2 { f.art(DROP, x, y) } else { f.rect(x, y, r, r, true) }
        }
        gun(f, gx, gy);
        if p.silencer { f.rect(gx + 26, gy + 1, 8, 4, true) }
        if shot { f.art(FLASH, gx + 28, gy) }
    } else {
        let wear = Mood { top: 0.3, pupil: (12, 14), mouth: SMIRK, ..CROOK };
        face(f, Scene::Calm, t, wear, Pose { open, at: 44, gap: 20, look: Some((2, 0)), ..FULL });
        gun(f, 94, 32 + bob);
    }
    stars(f, Scene::Gta, d.wanted, 9);
    if open_line { f.lift(3) }
}

/// Batman's eyes are white, and slant. Lids close them from above.
fn bat_eyes(f: &mut Frame, cx: i32, y: i32, open: f64, art: Art, gap: i32) {
    let (n, w) = (art.len() as i32, art[0].len() as i32);
    let cut = round((1.0 - open) * n as f64).min(n - 1);
    for (row, y) in art.iter().zip(y..).skip(cut as usize) {
        for (c, i) in row.bytes().zip(0..) {
            if c == b'#' { f.set(cx - gap - w + i, y, true); f.set(cx + gap + w - 1 - i, y, true) }
        }
    }
}

/// Still, watching, and now and then he narrows his eyes.
fn batman(f: &mut Frame, t: i64, open: f64) {
    hat(f, 64, 18);
    f.picture(&COWL, 0);
    bat_eyes(f, 64 + gaze(t).0.signum(), 28, open, if (4201..5600).contains(&(t % 6400)) { BAT_SQUINT } else { BAT_EYE }, 6);
}

/// Fortnite: holds a SCAR, and fires a burst now and then.
fn fortnite(f: &mut Frame, t: i64, open: f64) {
    let q = t % 5200 - 3600;
    let shot = (0..480).contains(&q) && q % 160 < 70;
    let (gx, gy) = (if shot { 66 } else { 69 }, 32 + sway(t, 2400, 0.9) - shot as i32);
    let wear = Mood { top: if q > -300 && q < 700 { 0.4 } else { 0.15 }, w: 20, h: 26, pupil: (12, 14), blush: false, mouth: SMIRK, ..BASE };
    face(f, Scene::Calm, t, wear, Pose { open, at: 35, gap: 17, look: Some((2, 0)), ..FULL });
    f.art(SCAR, gx, gy);
    for (x, y) in [(gx + 12, gy + 11), (gx + 35, gy + 8)] { // the hands
        f.round(x - 1, y - 1, 11, 9, 4, false);
        f.round(x, y, 9, 7, 3, true);
        for dy in [2, 4] { f.rect(x + 4, y + dy, 4, 1, false) }
    }
    if shot { f.art(FLASH, gx + 52, gy + 2) }
}

// ---------------------------------------------------------------------- acts
/// How far the head is down: all the way on the beat, up in between. Without a
/// known beat it only sways a little.
fn nod(t: i64, d: &Data) -> i32 {
    let period = if d.period > 0 { d.period } else { 1400 };
    let p = (if d.period > 0 { d.beat } else { t }).rem_euclid(period) as f64 / period as f64;
    let k = if p < 0.35 { 1.0 - ease(p / 0.35) } else if p > 0.8 { ease((p - 0.8) / 0.2) } else { 0.0 };
    round(k * if d.period > 0 { 5.0 } else { 2.0 })
}

/// The last thing it does before a board is wiped. Five seconds, then again.
fn goodbye(f: &mut Frame, t: i64, open: f64) {
    const HAND: Art = &[
        ".......##........", "...##.####.##....", "..####.####.##...", "..####.####.###..", "..####.####.###..", "..####.####.###..",
        "..####.####.###..", "..####.####.###..", "..#############..", "..#############..", "###############..", "###############..",
        ".##############..", "..#############..", "...###########...", "....#########....", ".....#######.....", ".....#######.....",
    ];
    let sad = mood(Scene::Sad);
    let eyes = if t % 5000 > 3500 { Eyes::Closed } else { sad.eyes };
    face(f, Scene::Sad, t, Mood { pupil: (14, 16), eyes, ..sad }, Pose { at: 46, open, ..FULL });
    let tilt = wave(t, 840) * 6.0;
    for j in 0..HAND.len() { // it leans from the wrist
        f.art(&HAND[j..j + 1], 100 + round(tilt * (17 - j as i32) as f64 / 17.0), 25 + j as i32);
    }
}

/// Out on the desktop of the PC. A portal opens, he is pulled in, and it stays open for him.
fn away(f: &mut Frame, t: i64) {
    const SAY: &[u8] = b"Out for a walk";
    let (k, left, turn) = (ease(t as f64 / 400.0), 1.0 - ease((t - 450) as f64 / 650.0), t as f64 / 1800.0);
    if t > 1300 { f.text(SAY, 64 - text_width(SAY) / 2, 3, 1) }
    if k > 0.0 {
        for y in 18..63 {
            for x in 40..88 {
                let (u, v) = ((x as f64 + 0.5 - 64.0) / (20.0 * k), (y as f64 + 0.5 - 40.5) / (22.0 * k));
                let r = libm::sqrt(u * u + v * v);
                if r > 1.0 { continue }
                let arm = libm::atan2(v, u) / (2.0 * PI) * 3.0 + r * 1.7 - turn;
                if r > 0.9 || r > 0.2 && r < 0.8 && arm - libm::floor(arm) < 0.4 { f.set(x, y, true) }
            }
        }
    }
    if left > 0.0 {
        for side in [-1, 1] {
            let (w, h) = (2 * round(12.0 * left), 2 * round(13.0 * left));
            let (x, y) = (64 + side * round(24.0 * left), 40 - round(7.0 * left));
            f.round(x - w / 2 - 2, y - h / 2 - 2, w + 4, h + 4, 10, false);
            f.round(x - w / 2, y - h / 2, w, h, 10, true);
            if w > 12 { f.round(x - 6, y - 7, 12, 14, 6, false) }
        }
    }
}

/// In a call: the headset with its microphone. Crossed out when that is muted.
fn call(f: &mut Frame, t: i64, open: f64, muted: bool) {
    let talk = !muted && t % 5200 < 2600;
    for x in 30..98 {
        let u = (x as f64 + 0.5 - 64.0) / 34.0;
        f.rect(x, round(41.0 - 24.0 * libm::sqrt(1.0 - u * u)), 1, if libm::fabs(x as f64 + 0.5 - 64.0) > 29.0 { 5 } else { 3 }, true);
    }
    hat(f, 64, 15);
    let wear = Mood { w: 20, h: 22, blush: false, pupil: (12, 14), mouth: if talk && t / 170 % 3 != 0 { (MOUTH_SMALL, MINI_SMALL) } else { SMILE }, ..BASE };
    face(f, Scene::Calm, t, wear, Pose { open, outfit: true, dy: 2, gap: 14, ..FULL });
    for (x, line) in [(25, 33), (92, 94)] {
        f.round(x, 28, 11, 23, 4, true);
        f.rect(line, 31, 1, 17, false);
    }
    for i in 0..=18 { f.rect(29 + i, round(51.0 + 9.0 * libm::sin(i as f64 / 18.0 * PI / 2.0)), 2, 2, true) } // the boom
    f.round(47, 57, 8, 6, 2, true);
    f.art(if muted { MIC_OFF } else { MIC }, 110, 1);
    if talk { for i in 0..2 { if t / 260 % 3 > i { f.art(WAVE[i as usize], 119 + i as i32 * 4, 3 - i as i32 * 2) } } }
}

fn paw(f: &mut Frame, x: i32, y: i32, w: i32, h: i32) {
    f.round(x - 1, y - 1, w + 2, h + 2, 5, false);
    f.round(x, y, w, h, 4, true);
}

/// Small faces next to each other: two or three with headphones, or four that just
/// fit. When there are more, they take turns.
fn group(f: &mut Frame, t: i64, open: f64, all: &[Option<&'static Dress>], n: i32) {
    let pages = all.len().div_ceil(4);
    let page = (t / 5000) as usize % pages;
    let now = &all[page * all.len() / pages..(page + 1) * all.len() / pages];
    let places: &[i32] = match now.len() { 2 => &[36, 92], 3 => &[21, 64, 107], _ => &[16, 48, 80, 112] };
    let (half, band) = (if now.len() > 3 { 15 } else { 21 }, if now.len() == 2 { 23 } else { 18 });
    for (look, &at) in now.iter().flatten().zip(places) {
        if !look.bare { hat(f, at, 15 + n) }
        if look.eyes {
            let wear = Mood { cheek: 0.55, ..mood(Scene::Calm) };
            face(f, Scene::Calm, t, wear, Pose { open, at, outfit: true, dy: n, mouth: false, look: Some((0, 0)), ..MINI });
        }
        for x in at - band..if look.cap || now.len() > 3 { 0 } else { at + band } {
            let u = (x as f64 + 0.5 - at as f64) / (band as f64 + 0.5);
            f.rect(x, round((32 + n) as f64 - 15.0 * libm::sqrt(1.0 - u * u)), 1, 2, true);
        }
        let place = |row: u128| (row >> (21 - half) & ((1 << (2 * half)) - 1)) << (at - half);
        for (row, j) in look.mini.iter().zip(0..H - n) { f.rows[(j + n) as usize] |= place(*row) }
        for (glass, j) in look.mini_glass.iter().zip(0..H - n) { f.rows[(j + n) as usize] |= place(glass & glint(t, -3.0, j)) }
        if now.len() < 4 { look.hoop(f, at, n, if now.len() == 2 { 23 } else { 20 }) }
        look.shut(f, at, n, open);
        if look.bare { hat_on(f, at, look.mini_brow, n) }
        if now.len() == 2 {
            for (x, joint) in [(at - 26, at - 23), (at + 19, at + 21)] {
                f.round(x - 1, 28 + n, 9, 17, 3, false);
                f.round(x, 29 + n, 7, 15, 3, true);
                if look.human { f.rect(joint, 28 + n, 2, 1, true) }
            }
        } else if now.len() == 3 {
            for (x, gap) in [(at - 21, 0), (at + 17, 1)] {
                f.rect(x - gap, 29 + n, 5, 14, false);
                f.round(x, 29 + n, 4, 14, 1, true);
                f.rect(x + 1, 30 + n, 2, 12, false);
            }
        }
    }
}

/// One line of text in a box of its own. What does not fit scrolls: wait, scroll,
/// wait, start over.
fn ticker(f: &mut Frame, text: &[&[u8]], t: i64, x0: i32, w: i32, y: i32, middle: bool) {
    let letters = || text.iter().flat_map(|part| part.iter());
    let width = letters().map(|&c| glyph(c).len() as i32 + 1).sum::<i32>() - 1;
    let extra = (width - w).max(0) as i64;
    let p = t % (5000 + extra * 40);
    let mut x = x0 + if middle && extra == 0 { (w - width) / 2 } else { 0 } - ((p - 2500).div_euclid(40)).clamp(0, extra) as i32;
    for &c in letters() {
        for &bits in glyph(c) {
            if (x0..x0 + w).contains(&x) {
                for j in 0..8 { if bits >> j & 1 == 1 { f.set(x, y + j, true) } }
            }
            x += 1;
        }
        x += 1;
    }
}

/// "1:23" or "1:02:03", at the left or right end of the bottom line.
fn duration(f: &mut Frame, ms: i64, right: bool) {
    let s = ms / 1000;
    let (h, m) = (s / 3600, s / 60 % 60);
    let digit = |n: i64| b'0' + (n % 10) as u8;
    let all = [digit(h / 10), digit(h), b':', digit(m / 10), digit(m), b':', digit(s % 60 / 10), digit(s)];
    let text = &all[if h > 9 { 0 } else if h > 0 { 1 } else if m > 9 { 3 } else { 4 }..];
    f.text(text, if right { W - text_width(text) } else { 0 }, 56, 1);
}

/// The classic one: cover, title, artist, dancing bars and how far the song is.
fn music_player(f: &mut Frame, t: i64, d: &Data) {
    let s = &d.song;
    f.rect(0, 0, COVER + 2, COVER + 2, true);
    f.rect(1, 1, COVER, COVER, false);
    match s.cover {
        Some(cover) => for (row, to) in cover.iter().zip(&mut f.rows[1..]) { *to |= ((row & ((1 << COVER) - 1)) as u128) << 1 },
        None => f.art(NOTE, 16, 17),
    }
    ticker(f, &[if s.title.is_empty() { b"No music" } else { s.title }], t, 51, 77, 4, false);
    if !s.artist.is_empty() { ticker(f, &[s.artist], t, 51, 77, 18, false) }
    if s.title.is_empty() { return }
    f.art(if s.paused { PAUSE } else { PLAY }, 51, 35);
    let kick = if d.period > 0 { 1.0 - (d.beat as f64 / d.period as f64 * 1.6).min(1.0) } else { 0.5 };
    for i in 0..13 {
        let k = if s.paused { 0.0 } else { 0.5 + 0.25 * wave(t, 610 + i * 83) + 0.25 * wave(t, 1130 - i * 47) };
        let n = 1 + round(k * (2.0 + 2.0 * kick) * if i % 4 == 1 { 1.0 } else { 0.85 });
        for j in 0..n { f.rect(63 + i as i32 * 5, 43 - j * 3, 4, 2, true) }
    }
    if s.length <= 0 { return }
    let pos = s.pos.clamp(0, s.length);
    let at = round(pos as f64 / s.length as f64 * 123.0);
    f.rect(0, 51, W, 1, true);
    f.rect(0, 50, at + 2, 3, true);
    f.round(at, 49, 5, 5, 2, true);
    duration(f, pos, false);
    duration(f, s.length, true);
}

fn music(f: &mut Frame, t: i64, open: f64, d: &Data) {
    let (dress, many) = (d.dress.0[0], d.dress.len());
    let is = |what: fn(&Dress) -> bool| dress.is_some_and(what);
    let n = nod(t, d) >> (many > 1 || is(|l| l.calm)) as i32;
    if many > 1 { return group(f, t, open, &d.dress.0[..many], n) }
    for x in 30..if is(|l| l.cap) { 0 } else { 98 } { // the headband
        let from_middle = x as f64 + 0.5 - 64.0;
        let u = from_middle / 34.0;
        let top = (16 + n) as f64 + 24.0 - 24.0 * libm::sqrt(1.0 - u * u);
        f.rect(x, round(top), 1, if libm::fabs(from_middle) > 29.0 { 5 } else { 3 }, true);
    }
    if !is(|l| l.bare) { hat(f, 64, 14 + n) }
    if dress.is_none_or(|l| l.eyes) {
        let lids = is(|l| l.lids);
        let wear = Mood { w: 20, h: 22, cheek: if lids { 0.0 } else { 0.55 }, top: if lids { 0.3 } else { 0.0 }, blush: false, ..BASE };
        face(f, Scene::Calm, t, wear, Pose { open, outfit: true, dy: n + 1, gap: 14, look: Some((0, 0)), mouth: dress.is_none(), ..FULL });
    }
    if let Some(dress) = dress { dress.draw(f, n, t) }
    if let Some(look) = dress.filter(|l| l.human) {
        look.hoop(f, 64, n, 24);
        look.shut(f, 64, n, open);
        for (x, seam, joint) in [(37, 43, 40), (82, 84, 86)] {
            f.round(x - 1, 27 + n, 11, 20, 4, false);
            f.round(x, 28 + n, 9, 18, 3, true);
            f.rect(seam, 31 + n, 1, 12, false);
            f.rect(joint, 27 + n, 2, 1, true);
        }
    } else {
        for (x, seam) in [(25, 33), (92, 94)] {
            f.round(x, 27 + n, 11, 23, 4, true);
            f.rect(seam, 30 + n, 1, 17, false);
        }
    }
    if let Some(look) = dress.filter(|l| l.bare) { hat_on(f, 64, look.brow, n) }
    props(f, 63);
    // The sun or the moon goes before a note.
    let notes = if f.air.is_some_and(|a| !a.corner.is_empty()) { 1 } else { 2 };
    for (art, x, offset) in [(NOTES_0, 8, 0.0), (NOTES_1, 112, 0.5)].into_iter().take(notes) { // notes drift up in the corners
        let p = (t as f64 / 2600.0 + offset) % 1.0;
        if p < 0.8 { f.art(art, x + sway(t, 1300, 1.5), round(7.0 - p * 8.0)) }
    }
}

/// The face above whatever it plays with. `keen` narrows its eyes.
fn player(f: &mut Frame, t: i64, open: f64, look: i32, keen: bool) {
    let (top, slant) = if keen { (0.26, 0.22) } else { (0.1, 0.0) };
    let wear = Mood { h: 22, top, slant, pupil: (12, 14), blush: false, ..BASE };
    face(f, Scene::Calm, t, wear, Pose { open, dy: -4, gap: 22, look: Some((look, 1)), mouth: false, ..FULL });
    f.art(if keen { MOUTH_FLAT } else { MOUTH_TONGUE }, 58, if keen { 41 } else { 39 });
}

fn controller(f: &mut Frame, t: i64, open: f64) {
    const PATH: [(f64, f64); 8] = [(0.0, 0.0), (2.0, 0.0), (2.0, -1.0), (0.0, 0.0), (-2.0, 0.0), (-2.0, 1.0), (0.0, 1.0), (0.0, -1.0)];
    let (i, k) = ((t / 420) as usize, ease((t % 420) as f64 / 120.0));
    let (a, b) = (PATH[(i + 7) % 8], PATH[i % 8]);
    let (sx, sy) = (round(a.0 + (b.0 - a.0) * k), round(a.1 + (b.1 - a.1) * k));
    let (mash, tap, x) = (t % 5200 > 3700, (t / 110 % 2) as i32, sx.signum());
    player(f, t, open, sx * 2, mash);
    for (g, on) in [(0, true), (2, false)] { // the outline, then its inside
        f.round(33 + x + g, 46 + g, 62 - 2 * g, 13 - 2 * g, 6 - g, on);
        for cx in [40.5, 86.5] { f.disc(cx + x as f64, 55.5, (8 - g) as f64, on) }
    }
    f.rect(42 + x, 51, 6, 2, true);
    f.rect(44 + x, 49, 2, 6, true);
    f.disc(55.5 + (x + sx) as f64, 53.5 + sy as f64, 2.5, true);
    f.disc(71.5 + (x - sx) as f64, 53.5 - sy as f64, 2.5, true);
    for ((bx, by), b) in [(82, 48), (85, 51), (82, 54), (79, 51)].into_iter().zip(0..) {
        if !mash || (b + tap) % 2 == 1 { f.rect(bx + x, by, 2, 2, true) }
    }
    paw(f, 26 + x, 50 - if mash { tap } else { 0 }, 10, 11);
    paw(f, 92 + x, 50 - if mash { 1 - tap } else { 0 }, 10, 11);
}

fn keyboard(f: &mut Frame, t: i64, open: f64) {
    let step = t / 170;
    let (tap, aim, mx, key) = ((step % 2) as i32, t % 4600 > 3300, sway(t, 1900, 3.0), (step * 7 % 24) as i32);
    player(f, t, open, mx, aim);
    f.round(18, 46, 66, 17, 3, true);
    f.round(19, 47, 64, 15, 2, false);
    for r in 0..3 {
        for c in 0..8 {
            let (x, y) = (22 + c * 7 + r * 2, 49 + r * 4);
            if r * 8 + c == key { f.set(x + 2, y + 1, true) } else { f.rect(x, y, 5, 2, true) }
        }
    }
    f.rect(38, 57, 25, 3, false);
    f.rect(39, 58, 23, 2, true); // the space bar
    paw(f, 28 + [0, 0, 5, 5, 2][(t / 510 % 5) as usize], 50 + tap, 12, 10);
    f.round(97 + mx, 45, 15, 18, 6, true);
    f.round(98 + mx, 46, 13, 16, 5, false);
    f.rect(104 + mx, 48, 1, 4, true);
    if aim && tap == 1 { f.rect(100 + mx, 48, 3, 4, true) }
    paw(f, 99 + mx, 54, 13, 9);
}

// -------------------------------------------------------------------- speech
const PX: i32 = 49; // the panel to the right of the small face
const PW: i32 = 76;
pub(crate) const TALK_FIRST: i64 = 2500;
pub(crate) const TALK_LAST: i64 = 5000;
pub(crate) const TALK_EVERY: i64 = 30000;
pub(crate) const BUBBLE: i32 = 64;

fn small(f: &mut Frame, game: Scene, t: i64, open: f64, talking: bool, d: &Data) {
    let pose = Pose { open, ..MINI };
    match game {
        Scene::Minecraft => {
            helmet(f, 5, [8, 13, 18, 23, 28], [5; 5], 4);
            let wear = Mood { mini_w: 8, mouth: if talking { SMALL } else { SMILE }, ..BASE };
            face(f, Scene::Calm, t, wear, Pose { outfit: true, look: Some((0, 1)), ..pose });
        }
        Scene::Cyberpunk => {
            stars(f, game, d.wanted, 8);
            hat(f, 21, 15);
            f.picture(if talking { &JOHNNY_TALKS } else { &JOHNNY }, 0);
        }
        Scene::Batman => {
            hat(f, 21, 30);
            f.picture(if talking { &SMALL_COWL_TALKS } else { &SMALL_COWL }, 0);
            bat_eyes(f, 21, 36, open, BAT_MINI, 3);
        }
        Scene::Fortnite => {
            let wear = Mood { top: 0.1, mouth: if talking { SMALL } else { SMIRK }, ..BASE };
            face(f, Scene::Calm, t, wear, Pose { look: Some((0, 0)), ..pose });
        }
        _ => {
            let p = d.profile.and_then(|p| PROFILES.get(p as usize));
            let burning = p.is_some_and(|p| p.fire);
            if burning { fire(f, 21, t) }
            let mut wear = match p {
                Some(p) => Mood { top: p.wear.top * 0.6, slant: p.wear.slant, cheek: p.wear.cheek, mouth: p.wear.mouth, ..BASE },
                None => Mood { top: 0.15, mouth: SMIRK, ..BASE },
            };
            if talking { wear.mouth = SMALL }
            face(f, Scene::Calm, t, wear, Pose { outfit: burning, look: Some((0, 0)), ..pose });
            stars(f, game, d.wanted, 8);
        }
    }
}

/// Random lines step through the list by a stride picked from the seed, so
/// nothing repeats until every line has been used.
fn line_for(game: Scene, turn: i64, seed: i64) -> &'static str {
    let say = match game { Scene::Minecraft => SAY_MINECRAFT, Scene::Cyberpunk => SAY_CYBERPUNK, Scene::Batman => SAY_BATMAN, Scene::Fortnite => SAY_FORTNITE, _ => SAY_GTA };
    let n = say.len() as i64;
    let i = if game == Scene::Minecraft { (seed + turn * (1 + seed % (n - 1))) % n } else { turn % n };
    say[i as usize]
}

fn first(text: &[u8], n: i64) -> &[u8] {
    &text[..n.clamp(0, text.len() as i64) as usize]
}

fn bubble(f: &mut Frame) {
    f.round(PX, 20, PW, 36, 5, true);
    f.round(PX + 1, 21, PW - 2, 34, 4, false);
    f.rect(PX, 33, 1, 7, false);
    for i in 0..4 { f.set(PX - 1 - i, 33 + i, true); f.set(PX - 1 - i, 39 - i, true) }
}

fn speak(f: &mut Frame, game: Scene, t: i64, open: f64, text: &[u8], open_line: bool, d: &Data) {
    let (lines, typed) = (wrap(text), t / 70);
    small(f, game, t, open, typed < text.len() as i64 && t / 140 % 2 == 0, d);
    let who = match game { Scene::Minecraft => WHO_MINECRAFT, Scene::Cyberpunk => WHO_CYBERPUNK, Scene::Batman => WHO_BATMAN, Scene::Fortnite => WHO_FORTNITE, _ => WHO_GTA };
    f.text(if d.who.is_empty() { who.as_bytes() } else { d.who }, PX, 5, 1);
    bubble(f);
    let width = text_width(text) * 2;
    if lines.len() == 1 && width <= BUBBLE {
        f.text(first(text, typed), PX + (PW - width) / 2, 31, 2);
    } else {
        let (mut left, y) = (typed, round(38.0 - (lines.len() as f64 * 10.0 - 3.0) / 2.0));
        for (line, i) in lines.iter().zip(0..) {
            f.text(first(line, left), PX + 6, y + i * 10, 1);
            left -= line.len() as i64 + 1;
        }
    }
    if open_line { f.lift(2) }
}

// ------------------------------------------------------------------- mission
const ANNOUNCE: i64 = 6000;

fn new_mission(f: &mut Frame, game: Scene, t: i64, open: f64, d: &Data) {
    small(f, game, t, open, false, d);
    f.text(b"Job", PX, 5, 1);
    let lines = mission_lines(d.mission);
    let h = lines.len() as f64 * 11.0 - 4.0;
    let (y, k) = (round(39.0 - h / 2.0), ease(t as f64 / 300.0)); // the bar grows, then the title types in
    f.rect(PX, round(39.0 - (h / 2.0 + 3.0) * k), 2, round((h + 6.0) * k), true);
    let mut left = (t - 200).div_euclid(35);
    for (line, i) in lines.iter().zip(0..) {
        f.text(first(line, left), PX + 6, y + i * 11, 1);
        left -= line.len() as i64;
    }
}

fn mission_bar(f: &mut Frame, title: &[u8], t: i64) {
    let width = text_width(title);
    let extra = (width - (W - 2)).max(0) as i64;
    let p = t % (5000 + extra * 40); // wait, scroll, wait, start over
    let scrolled = ((p - 2500).div_euclid(40)).clamp(0, extra) as i32;
    let mut x = W - 1 - width.min(W - 2) - scrolled;
    for &c in title {
        let g = glyph(c);
        if x > -8 && x < W { f.text(&[c], x, 56, 1) }
        x += g.len() as i32 + 1;
    }
}

// --------------------------------------------------------------------- death
fn cross_eye(f: &mut Frame, x: i32, y: i32, r: i32) {
    for i in -r..=r {
        f.rect(x + i - 2, y + i, 4, 1, true);
        f.rect(x - i - 2, y + i, 4, 1, true);
    }
}

fn flatlined(f: &mut Frame, a: i64) {
    if a < 2400 {
        hat(f, 64, 15);
        f.picture(&BEARD_DEAD, 0);
        if a >= 600 { for x in [43, 85] { cross_eye(f, x, 31, 6) } }
        let fall = ((a - 600) as f64 / 600.0).max(0.0);
        if fall < 1.0 { f.picture(&AVIATORS, 20 + round(44.0 * fall * fall)) }
        if a < 600 || (a > 1500 && a < 1800) || a > 2200 { tear(f, a / 60) }
        return;
    }
    let pulse = |x: i32| match x % 40 {
        p @ 14..=27 if x <= 78 => [0, -2, -3, -2, 0, 3, -12, -5, 7, 3, 0, -2, -3, -1][p as usize - 14],
        _ => 0,
    };
    let t = a - 2400;
    let head = (t / 14).min(127) as i32;
    hat(f, 64, 15);
    f.text(first(b"FLATLINED", t / 90), 64 - text_width(b"FLATLINED"), 20, 2);
    for x in 0..=head {
        let (y0, y1) = (50 + pulse((x - 1).max(0)), 50 + pulse(x));
        f.rect(x, y0.min(y1), 1, (y1 - y0).abs() + 2, true);
    }
    if head < 127 || a % 1000 < 500 { f.rect(head.min(124), 48 + pulse(head), 4, 6, true) }
}

fn wasted(f: &mut Frame, a: i64) {
    if a < 2200 {
        let hurt = a >= 300;
        let cx = 44 + if hurt { 0 } else if a / 50 % 2 == 1 { 2 } else { -2 };
        hat(f, cx, 15);
        for side in [-1, 1] {
            if hurt { cross_eye(f, cx + side * 20, 33, 7) }
            else { eye(f, cx + side * 20, 33, side, &Mood { w: 22, pupil: (8, 10), ..BASE }, 1.0, (0, 0), false) }
        }
        if hurt { f.rect(cx - 7, 54, 14, 2, true) } else { f.art(MOUTH_SMALL, cx - 3, 53) }
        let p = (a - 300).max(0) as f64 / 450.0;
        let hop = (p - 1.4) / 0.4;
        let y = if p < 1.0 { round(32.0 + 16.0 * p * p) } else { 48 - round(5.0 * (1.0 - hop * hop).max(0.0)) };
        f.art(PISTOL, 94, y);
        return;
    }
    let t = a - 2200;
    let shake = if t > 180 && t < 480 { if t / 50 % 2 == 1 { 1 } else { -1 } } else { 0 };
    hat(f, 64, 15);
    let half = round(56.0 * ease(t as f64 / 180.0));
    for y in [20, 58] { f.rect(64 - half, y, half * 2, 2, true) }
    let x = (128 - text_width(b"WASTED") * 3).div_euclid(2) + shake;
    if t > 90 { f.text(b"WASTED", x, 29, 3) }
}

/// He turns red, falls over like everything in there does, and goes up in smoke.
fn you_died(f: &mut Frame, a: i64) {
    if a < 1200 {
        let drop = ((a - 500) as f64 / 500.0).clamp(0.0, 1.0);
        let (n, shake) = (round(44.0 * drop * drop), if a >= 400 { 0 } else if a / 50 % 2 == 1 { 2 } else { -2 });
        for x in [44, 84] {
            if a < 500 { f.rect(x + shake - 8, 24, 16, 18, true); f.rect(x + shake - 5, 28, 10, 12, false) } else { cross_eye(f, x, 33, 6) }
        }
        f.rect(58 + shake, 54, 12, 2, true);
        let mut g = Frame { theme: f.theme, ..Frame::default() };
        helmet(&mut g, 28, [1, 6, 11, 16, 23], [5, 5, 5, 7, 7], 9);
        for y in 0..(H - n) as usize { f.rows[y + n as usize] |= if shake < 0 { g.rows[y] >> 2 } else { g.rows[y] << shake } }
        return;
    }
    if a < 1900 {
        let p = (a - 1200) as f64 / 700.0;
        let (r, up) = (round(7.0 * (1.0 - p)), round(p * 14.0));
        let size = 1 + (r + 1) / 2;
        for ((x, y), i) in [(34, 40), (52, 30), (64, 44), (78, 28), (92, 42)].into_iter().zip(0..) {
            for (dx, dy) in [(0, 0), (r, -4), (-r, -6)] { f.rect(x + dx, y + dy - up + i % 2 * 3, size, size, true) }
        }
        return;
    }
    let (t, say) = (a - 1900, b"You Died!");
    f.text(first(say, t / 60), 64 - text_width(say), 22, 2);
    if t > 700 {
        f.rect(24, 46, 80, 13, true);
        f.rect(25, 47, 78, 11, false);
        f.text(b"Respawn", 64 - text_width(b"Respawn") / 2, 49, 1);
        if t % 1400 < 900 { for x in [26, 101] { f.rect(x, 48, 1, 9, true) } }
    }
}

// -------------------------------------------------------------------- scenes
const CUT: i64 = 110;
const OPEN: i64 = 170;

fn game(f: &mut Frame, name: Scene, t: i64, open: f64, seed: i64, d: &Data) {
    let modded = matches!(name, Scene::Cyberpunk | Scene::Gta);
    if d.dead && (modded || name == Scene::Minecraft) {
        match name { Scene::Gta => wasted(f, d.dead_age), Scene::Cyberpunk => flatlined(f, d.dead_age), _ => you_died(f, d.dead_age) }
        return;
    }
    let p = if d.every > 0 { t % d.every } else { LONG_AGO };
    let on_mission = modded && !d.mission.is_empty();
    let fresh = on_mission && d.mission_age < ANNOUNCE;
    // It blinks between pictures: the lids close near every change.
    let mut near = d.profile_age.min(d.dead_age).min(d.craft_age);
    if fresh {
        near = near.min(d.mission_age).min(ANNOUNCE - d.mission_age);
    } else {
        near = near.min((p - TALK_FIRST).abs()).min((p - TALK_FIRST - TALK_LAST).abs());
        if on_mission { near = near.min(d.mission_age - ANNOUNCE) }
    }
    let lids = open.min(near as f64 / CUT as f64);
    if fresh { new_mission(f, name, d.mission_age, lids, d); return }
    let busy = name == Scene::Minecraft && (d.craft.creeper || d.craft.low()); // no time for jokes
    if !busy && (TALK_FIRST..TALK_FIRST + TALK_LAST).contains(&p) {
        speak(f, name, p - TALK_FIRST, lids, if d.say.is_empty() { line_for(name, t / d.every, seed).as_bytes() } else { d.say }, on_mission, d);
    } else {
        match name {
            Scene::Minecraft => minecraft(f, t, lids, d),
            Scene::Cyberpunk => cyberpunk(f, t, on_mission, d.wanted),
            Scene::Batman => batman(f, t, lids),
            Scene::Fortnite => fortnite(f, t, lids),
            _ => gta(f, t, lids, on_mission, d),
        }
    }
    if on_mission { mission_bar(f, d.mission, t) }
}

/// How much higher the face sits without a hat, to be in the middle.
const UP: i32 = 2;

/// Two shut eyes appear, and then they open.
fn boot(f: &mut Frame, t: i64) {
    if t < 1500 {
        hat(f, 64, 15);
        let w = 2 * round(11.0 * ease(t as f64 / 700.0));
        let y = 36 - if f.theme.is_some() { 0 } else { UP };
        for x in [40, 88] { if w > 0 { closed_eye(f, x, y, w, 7.0 * w as f64 / 22.0, 3) } }
        return;
    }
    let name = if t > 2300 { Scene::Happy } else { Scene::Calm };
    let open = ease((t - 1500) as f64 / 350.0);
    face(f, name, t, mood(name), Pose { open, up: UP, look: Some((0, 0)), mouth: t > 1900, no_blink: true, ..FULL });
}

/// How open the eyes are: blinking, unless the scene is changing.
fn lids(open: f64, t: i64) -> f64 {
    if open < 1.0 { open } else { blink(t) }
}

fn draw(f: &mut Frame, scene: Scene, t: i64, open: f64, seed: i64, d: &Data) {
    match scene {
        Scene::Boot => boot(f, t),
        Scene::Minecraft | Scene::Cyberpunk | Scene::Gta | Scene::Batman | Scene::Fortnite => game(f, scene, t, lids(open, t), seed, d),
        Scene::Music => music(f, t, lids(open, t), d),
        Scene::Player => music_player(f, t, d),
        Scene::Controller => controller(f, t, lids(open, t)),
        Scene::Keyboard => keyboard(f, t, lids(open, t)),
        Scene::Goodbye => goodbye(f, t, lids(open, t)),
        Scene::Away => away(f, t),
        Scene::Call => call(f, t, lids(open, t), d.muted),
        Scene::Pc => screens::pc(f, t, &d.pc, d.dress),
        Scene::Notice => screens::notice(f, t, d.notice),
        Scene::Clock | Scene::Weather | Scene::Focus | Scene::Message | Scene::Alone => screens::screen(f, scene, t, &d.info, d.dress),
        _ => {
            face(f, scene, t, mood(scene), Pose { open, up: UP, no_blink: open < 1.0, ..FULL });
            props(f, 63);
        }
    }
}

/// One frame. `t` runs all the time; `since` counts from the change of scene.
/// Scenes change through a blink: shut on the old one, open on the new one.
pub fn render(scene: Scene, from: Option<Scene>, t: i64, since: i64, seed: i64, d: &Data) -> Frame {
    let mut f = Frame { theme: d.theme, air: d.air, ..Frame::default() };
    match from {
        Some(old) if since < CUT => draw(&mut f, old, t, 1.0 - since as f64 / CUT as f64, seed, d),
        Some(_) => draw(&mut f, scene, since, ease((since - CUT) as f64 / OPEN as f64), seed, d),
        None => draw(&mut f, scene, since, 1.0, seed, d),
    }
    air(&mut f, t);
    // During a game a small headset in the corner says that you are in a call.
    if d.call && !d.dead && matches!(scene, Scene::Minecraft | Scene::Cyberpunk | Scene::Gta | Scene::Batman | Scene::Fortnite | Scene::Controller | Scene::Keyboard) {
        f.rect(0, 0, 11, 11, false);
        f.art(if d.muted { MIC_OFF } else { HEADSET }, 1, 1);
    }
    f
}
