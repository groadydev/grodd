//! Out on the desktop: what he looks like there, and what he gets up to. Nothing here
//! knows about Windows, which is in windows/roam.rs.
use scene::{frame::in_round, themes::Theme};

/// The picture he is drawn on, in his own large pixels. His feet stand at FEET.
pub const W: i32 = 96;
pub const H: i32 = 80;
pub const FEET: (i32, i32) = (48, 68);
/// How much room he needs above what he stands on, sprout included.
pub const TALL: i32 = 46;
/// How far he is from his middle to his side.
const HALF: i32 = 17;
/// What he turns around in a somersault: this far above his feet.
const MIDDLE: i32 = 22;

type Color = u32; // 0xRRGGBB
const WHITE: Color = 0xf4f4f2;
const SHADE: Color = 0xd4d4d2;
const DARK: Color = 0x161618;
const LINE: Color = 0x2b2b30;
const RED: Color = 0xd3202a;
const DEEP: Color = 0x9c141d;
const GLOW: Color = 0xe8f3ff;

pub struct Picture { px: Vec<u32>, clip: (i32, i32) }
impl Picture {
    fn new() -> Picture { Picture { px: vec![0; (W * H) as usize], clip: (0, W) } }
    fn set(&mut self, x: i32, y: i32, c: Color) {
        if x >= self.clip.0 && x < self.clip.1 && (0..H).contains(&y) { self.px[(y * W + x) as usize] = 0xff00_0000 | c }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        for j in y..y + h { for i in x..x + w { self.set(i, j, c) } }
    }
    fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
        for j in 0..h { for i in 0..w { if in_round(i, j, w, h, r) { self.set(x + i, y + j, c) } } }
    }
    /// The same with a dark line around it, so that he shows on any wallpaper.
    fn lined(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
        self.round(x - 1, y - 1, w + 2, h + 2, r + 1, LINE);
        self.round(x, y, w, h, r, c);
    }
    fn art(&mut self, rows: &[&str], x: i32, y: i32, c: Color) {
        for (row, j) in rows.iter().zip(0..) { for (b, i) in row.bytes().zip(0..) { if b == b'#' { self.set(x + i, y + j, c) } } }
    }
    /// 0xAARRGGBB, where the dots that nothing is drawn on are 0.
    pub fn at(&self, x: i32, y: i32) -> u32 { self.px[(y * W + x) as usize] }
    /// Every dot from somewhere else.
    fn moved(&mut self, from: impl Fn(i32, i32) -> (i32, i32)) {
        let old = std::mem::take(&mut self.px);
        self.px = (0..W * H).map(|n| {
            let (x, y) = from(n % W, n / W);
            if (0..W).contains(&x) && (0..H).contains(&y) { old[(y * W + x) as usize] } else { 0 }
        }).collect();
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Eyes { #[default] Open, Shut, Glad, Wide, Heart }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Mouth { #[default] Smile, Grin, Oh, Frown, Flat }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Arms { #[default] Down, Wave, Up, Swing, Climb }

/// Everything that decides how he looks. Two that are the same draw the same picture.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Pose {
    /// Where he goes: -1, 0 or 1. The visor turns that way.
    turn: i32,
    /// Quarters of a step while he walks.
    step: Option<i32>,
    up: i32, // how high he is off the ground
    squash: i32,
    seated: bool,
    eyes: Eyes,
    mouth: Mouth,
    look: (i32, i32),
    arms: Arms,
    wag: i32, // how far the sprout leans
    phones: bool,
    hat: Option<usize>,
    /// Small things in the air: what, and how far along, in tenths.
    air: Option<(Air, i32)>,
    /// How open the portal is, in tenths, its turn, and how far out of it he is, in dots.
    portal: Option<(i32, i32, i32)>,
    /// On which side of him the portal is.
    side: i32,
    /// How far he is through a somersault, in sixteenths.
    spin: i32,
    /// He leans forward when he runs.
    lean: i32,
}
#[derive(Clone, Copy, PartialEq)]
enum Air { Hearts, Sleep, Notes, Surprise, Dust }

const HEART: &[&str] = &["##.##", "#####", "#####", ".###.", "..#.."];
const NOTE: &[&str] = &["..####", "..#..#", "..#..#", "###.##", "###.##"];
const ZED: &[&str] = &["####", "..#.", ".#..", "####"];

fn portal(p: &mut Picture, x: i32, open: i32, turn: i32) {
    let (rx, ry) = (8.0 * open as f64 / 10.0, 25.0 * open as f64 / 10.0);
    if open < 1 { return }
    let y = FEET.1 - 24;
    for j in -26..=26 {
        for i in -9..=9 {
            let (u, v) = (i as f64 / rx, j as f64 / ry);
            let r = (u * u + v * v).sqrt();
            if r > 1.0 { continue }
            let arm = (v.atan2(u) / std::f64::consts::TAU * 2.0 + r * 1.5 - turn as f64 / 12.0).rem_euclid(1.0);
            p.set(x + i, y + j, if r > 0.86 { 0x6a4bff } else if r > 0.7 { 0x9be7ff } else if arm < 0.3 { 0x5a3fd6 } else { 0x17102e });
        }
    }
}

pub fn draw(pose: &Pose) -> Picture {
    let mut p = Picture::new();
    let mut x = FEET.0;
    if let Some((open, turn, out)) = pose.portal {
        let at = FEET.0 + pose.side * 26;
        portal(&mut p, at, open, turn);
        // He comes through it, so only the part on this side shows.
        x += pose.side * out;
        p.clip = if pose.side < 0 { (at, W) } else { (0, at + 1) };
        if out >= 26 + HALF + 6 { return p }
    }
    let ground = FEET.1 - pose.up;
    let sit = if pose.seated { 3 } else { 0 };
    let bob = pose.step.map_or(0, |s| s % 2);
    let (wide, tall) = (30 + pose.squash * 2, 29 - pose.squash * 2);
    let top = ground - 4 - tall + sit - bob;
    let (left, turn) = (x - wide / 2, pose.turn * 2);

    // The feet. Those of someone who sits hang in front.
    for (side, i) in [(-1, 0), (1, 2)] {
        let (mut dx, mut dy) = (0, 0);
        if let Some(s) = pose.step {
            let k = (s + i).rem_euclid(4);
            (dx, dy) = ([-2, 0, 2, 0][k as usize] * pose.turn, if k == 1 { -2 } else { 0 });
        }
        if pose.seated { dy = 1 }
        p.lined(x + side * 8 - 5 + turn + dx, ground - 6 + dy, 10, 6, 3, DARK);
    }
    // The arms, behind the body.
    let shoulder = top + 14;
    for side in [-1, 1] {
        let edge = if side < 0 { left - 3 } else { left + wide - 3 };
        let swing = pose.step.map_or(0, |s| if (s / 2 % 2 == 0) == (side < 0) { 1 } else { -1 });
        match pose.arms {
            Arms::Up => p.lined(edge, shoulder - 9, 6, 11, 3, WHITE),
            Arms::Wave if side > 0 => p.lined(edge + 2 + pose.wag.signum(), shoulder - 10, 6, 11, 3, WHITE),
            Arms::Climb => p.lined(edge + if side == pose.turn { side * 3 } else { 0 }, shoulder - if swing > 0 { 11 } else { 4 }, 6, 11, 3, WHITE),
            Arms::Swing => p.lined(edge, shoulder - 1 + pose.wag.signum() * side, 6, 9, 3, WHITE),
            _ => p.lined(edge, shoulder + swing, 6, 9, 3, WHITE),
        }
    }
    // The sprout, or a hat instead.
    if pose.hat.is_none() {
        let lean = pose.wag.clamp(-2, 2);
        p.rect(x - 2 + lean / 2, top - 5, 4, 5, LINE);
        for (dx, leaf) in [(-9, &[".####...", "######..", "#######.", ".#######", "...#####"]), (1, &["...####.", "..######", ".#######", "#######.", "#####..."])] {
            for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] { p.art(leaf, x + dx + lean + ox, top - 10 + oy, LINE) }
        }
        p.rect(x - 1 + lean / 2, top - 6, 2, 6, DEEP);
        p.art(&[".####...", "######..", "#######.", ".#######", "...#####"], x - 9 + lean, top - 10, RED);
        p.art(&["...####.", "..######", ".#######", "#######.", "#####..."], x + 1 + lean, top - 10, RED);
        p.art(&["##..", "..##"], x - 7 + lean, top - 8, DEEP);
        p.art(&["..##", "##.."], x + 3 + lean, top - 8, DEEP);
    }
    // The body, with the base under it.
    p.lined(left, top, wide, tall, 11, WHITE);
    for j in 0..tall {
        for i in 0..wide {
            if !in_round(i, j, wide, tall, 11) { continue }
            if j >= tall - 2 { p.set(left + i, top + j, DARK) } else if i >= wide - 3 || j >= tall - 4 { p.set(left + i, top + j, SHADE) }
        }
    }
    // The visor and the face.
    let (vx, vy) = (x - 12 + turn, top + 4);
    p.round(vx, vy, 24, 14, 5, DARK);
    face(&mut p, pose, vx + 12, vy);
    for i in -1..=1 { p.rect(x + i * 7 - 1 + turn, vy + 17, 3, 3, RED); p.rect(x + i * 7 - 1 + turn, vy + 19, 3, 1, DEEP) }
    if pose.phones {
        for i in 0..wide + 2 {
            let u = (i as f64 + 0.5 - (wide + 2) as f64 / 2.0) / ((wide + 2) as f64 / 2.0);
            let y = top + 9 - (12.0 * (1.0 - u * u).sqrt()).round() as i32;
            p.rect(left - 1 + i, y, 1, if u.abs() > 0.85 { 4 } else { 2 }, LINE);
        }
        for ex in [left - 4, left + wide - 2] { p.lined(ex, top + 6, 6, 10, 3, RED) }
    }
    if let Some(theme) = pose.hat.and_then(|n| scene::art::THEMES.get(n)) { hat(&mut p, theme, x, top) }

    if let Some((what, n)) = pose.air {
        let k = n as f64 / 10.0;
        match what {
            Air::Hearts => for (dx, o) in [(-22, 0.0), (18, 0.4), (-3, 0.7)] {
                let q = (k + o) % 1.0;
                if q < 0.8 { p.art(HEART, x + dx, top - 6 - (q * 14.0) as i32, 0xff4d6d) }
            },
            Air::Notes => for (dx, o) in [(-26, 0.0), (22, 0.5)] {
                let q = (k + o) % 1.0;
                if q < 0.8 { p.art(NOTE, x + dx + ((q * 9.0).sin() * 1.5) as i32, top + 4 - (q * 14.0) as i32, 0x7a5cff) }
            },
            Air::Sleep => for o in [0.0, 0.5] {
                let q = (k + o) % 1.0;
                if q < 0.85 { p.art(ZED, x + 17 + (q * 10.0) as i32, top + 1 - (q * 13.0) as i32, 0x7a5cff) }
            },
            Air::Surprise => for dx in [-23, 21] { p.rect(x + dx, top - 2, 2, 6, RED); p.rect(x + dx, top + 6, 2, 2, RED) },
            Air::Dust => for (o, y) in [(0.0, 2), (0.35, 5), (0.7, 3)] {
                let q = (k + o) % 1.0;
                let size = if q < 0.5 { 3 } else { 2 };
                if q < 0.8 { p.lined(x - pose.turn.signum() * (15 + (q * 14.0) as i32), FEET.1 - y - (q * 5.0) as i32, size, size, 1, SHADE) }
            },
        }
    }
    if pose.lean != 0 { p.moved(|x, y| (x - pose.lean * (FEET.1 - y).max(0) / 7, y)) }
    if pose.spin % 16 != 0 {
        let (sin, cos) = (pose.spin as f64 / 16.0 * std::f64::consts::TAU).sin_cos();
        let (cx, cy) = (FEET.0 as f64, (FEET.1 - MIDDLE) as f64);
        p.moved(|x, y| {
            let (u, v) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
            ((cx + u * cos + v * sin).floor() as i32, (cy - u * sin + v * cos).floor() as i32)
        });
    }
    p
}

fn face(p: &mut Picture, pose: &Pose, x: i32, y: i32) {
    let (lx, ly) = pose.look;
    for side in [-1, 1] {
        let ex = x + side * 5 - 2 + lx; // each eye is five wide
        match pose.eyes {
            Eyes::Shut => p.art(&["#...#", ".###."], ex, y + 6, GLOW),
            Eyes::Glad => p.art(&[".###.", "#...#"], ex, y + 5, GLOW),
            Eyes::Heart => p.art(HEART, ex, y + 3, 0xff4d6d),
            Eyes::Open | Eyes::Wide => {
                let h = if pose.eyes == Eyes::Wide { 8 } else { 7 };
                p.round(ex, y + 2 + ly.max(0), 5, h, 2, GLOW);
                let big = pose.eyes == Eyes::Open;
                let (px, py) = (ex + 1 + (lx > 0) as i32, y + 4 + ly.max(0) + ly);
                p.rect(px, py, if big && lx == 0 { 3 } else { 2 }, if big { 4 } else { 3 }, DARK);
                p.set(px + (lx == 0 && big) as i32, py, GLOW); // the glint
            }
        }
    }
    let art: &[&str] = match pose.mouth {
        Mouth::Smile => &["#..#", ".##."],
        Mouth::Grin => &["####", ".##."],
        Mouth::Oh => &[".##.", ".##."],
        Mouth::Frown => &[".##.", "#..#"],
        Mouth::Flat => &["####"],
    };
    p.art(art, x - 2 + lx, y + 11, GLOW);
}

/// The hat that everyone wears with a theme, in his own red.
fn hat(p: &mut Picture, theme: &Theme, x: i32, top: i32) {
    let (main, rest) = if theme.name == "winter" { (WHITE, RED) } else { (RED, LINE) }; // Santa's has white fur
    let y = top + 4 - theme.hat.lit.len() as i32;
    for ((lit, hide), j) in theme.hat.lit.iter().zip(theme.hat.hide).zip(y..) {
        for i in 0..32 {
            if lit >> i & 1 == 1 { p.set(x - 16 + i, j, main) } else if hide >> i & 1 == 1 { p.set(x - 16 + i, j, rest) }
        }
    }
}

// ------------------------------------------------------------------ the life
/// Something to stand on: the top of a window or of something in it, or the taskbar with 0
/// as its number.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Ledge {
    pub id: isize, pub x0: f64, pub x1: f64, pub y: f64,
    /// It is in a window, where he should not stay in the way.
    pub part: bool,
    /// The left and right side of the window, where he can climb, and how far down they go.
    pub walls: [Option<f64>; 2],
    pub low: f64,
}
impl Ledge {
    fn holds(&self, x: f64) -> bool { self.x0 <= x && x <= self.x1 }
}

/// One stretch of a route.
#[derive(Clone, Copy, Debug)]
enum Move {
    /// Through the air, and down on this one at x.
    Leap { x: f64, y: f64 },
    /// Onto a side of a window: which one, and where he gets hold of it.
    Scale { id: isize, side: usize, x: f64, y: f64 },
}

/// What the rest of the app knows, which decides his mood.
#[derive(Clone, Default)]
pub struct Mind { pub scene: String, pub theme: String, pub beat: Option<(f64, f64)> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act { Arrive, Stand, Walk(f64), Air, Land, Sit, Sleep, Wave, Dance, Petted, Held, Leave, Gone,
    // Parkour.
    Run(f64), Climb, Hang, Vault, Roll, Cheer }

pub struct Roamer {
    /// Where his feet are, on the screen.
    pub x: f64,
    pub y: f64,
    vx: f64,
    vy: f64,
    act: Act,
    since: f64,
    until: f64,
    turn: i32,
    /// What he stands on.
    pub on: isize,
    /// After this portal he comes out of another one, instead of being home.
    trip: bool,
    going_home: bool,
    walked: f64,
    /// How large his pixels are.
    k: f64,
    dice: u64,
    /// Does he do more than walk and hop?
    pub parkour: bool,
    /// Where he is going, and how many more moves that may take.
    goal: Option<Ledge>,
    moves: i32,
    next: Option<Move>,
    /// In the air: how high what he wants to land on is, how long it takes, and which way he spins.
    aim: Option<f64>,
    flight: f64,
    spin: i32,
    /// The side of a window he is on, or in the air towards.
    wall: Option<(isize, usize, f64)>,
    /// Where he began to pull himself up.
    from: (f64, f64),
}

const G: f64 = 620.0; // his pixels per second, per second
const PORTAL: f64 = 1.6; // seconds to come out of one

impl Roamer {
    pub fn new(x: f64, y: f64, k: f64, now: f64, dice: u64) -> Roamer {
        Roamer { x, y, vx: 0.0, vy: 0.0, act: Act::Arrive, since: now, until: now + PORTAL, turn: -1, on: 0, trip: false, going_home: false, walked: 0.0, k, dice: dice | 1,
            parkour: true, goal: None, moves: 0, next: None, aim: None, flight: 0.0, spin: 0, wall: None, from: (x, y) }
    }
    fn roll(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 11) as f64 / (1u64 << 53) as f64
    }
    fn between(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.roll() }
    fn start(&mut self, act: Act, now: f64, seconds: f64) { (self.act, self.since, self.until) = (act, now, now + seconds) }

    /// Into the air, with nothing planned.
    fn fall(&mut self, vx: f64, vy: f64, now: f64) {
        (self.vx, self.vy, self.aim, self.flight, self.spin, self.wall) = (vx, vy, None, 0.0, 0, None);
        self.start(Act::Air, now, 1e9);
    }

    pub fn gone(&self) -> bool { self.act == Act::Gone }
    /// How many milliseconds can pass until he has to be looked at again.
    pub fn pause(&self) -> u32 { match self.act { Act::Air | Act::Held | Act::Run(_) | Act::Climb | Act::Vault | Act::Roll => 15, Act::Stand | Act::Sit => 60, Act::Sleep => 200, _ => 30 } }
    /// He is on the move, so what is around him matters.
    pub fn busy(&self) -> bool { self.goal.is_some() || self.flying() }
    pub fn flying(&self) -> bool { matches!(self.act, Act::Air | Act::Held | Act::Climb | Act::Hang | Act::Vault) }
    pub fn size(&mut self, k: f64) { self.k = k }

    /// Goes home through a portal, once he is on his feet.
    pub fn go_home(&mut self) { self.going_home = true }
    /// Changed your mind before he was gone.
    pub fn stay(&mut self) { self.going_home = false }

    pub fn pet(&mut self, now: f64) {
        if !matches!(self.act, Act::Arrive | Act::Leave | Act::Gone | Act::Air | Act::Held | Act::Climb | Act::Hang | Act::Vault) { self.goal = None; self.start(Act::Petted, now, 1.8) }
    }
    /// Can he be picked up? Not halfway through a portal.
    pub fn hold(&mut self, now: f64) -> bool {
        if matches!(self.act, Act::Arrive | Act::Leave | Act::Gone) { return false }
        self.goal = None;
        self.start(Act::Held, now, 1e9);
        true
    }
    pub fn held_at(&mut self, x: f64, y: f64) { if self.act == Act::Held { (self.x, self.y) = (x, y) } }
    pub fn drop(&mut self, vx: f64, vy: f64, now: f64) {
        if self.act != Act::Held { return }
        self.fall(vx.clamp(-1200.0, 1200.0), vy.clamp(-1200.0, 1200.0), now);
    }
    /// The window under him moved, and he goes along.
    pub fn ride(&mut self, dx: f64, dy: f64) {
        if matches!(self.act, Act::Air | Act::Held) { return }
        self.x += dx;
        self.y += dy;
        self.from = (self.from.0 + dx, self.from.1 + dy);
        if let Act::Walk(to) | Act::Run(to) = &mut self.act { *to += dx }
        if let Some(g) = self.goal.as_mut().filter(|g| g.id == self.on) { g.x0 += dx; g.x1 += dx; g.y += dy }
    }

    pub fn tick(&mut self, now: f64, dt: f64, ledges: &[Ledge], mind: &Mind) {
        let dt = dt.min(0.1);
        let here = ledges.iter().find(|l| l.id == self.on && l.holds(self.x) && (l.y - self.y).abs() < 2.0).copied();
        match self.act {
            Act::Gone | Act::Held => return,
            Act::Air => return self.fly(now, dt, ledges),
            Act::Climb | Act::Hang | Act::Vault => return self.climb(now, dt, ledges),
            _ => {}
        }
        // Comes and goes in peace. Otherwise he falls when nothing is under him.
        if here.is_none() && !matches!(self.act, Act::Arrive | Act::Leave) {
            return self.fall(0.0, 0.0, now);
        }
        let asleep = mind.scene == "asleep";
        match self.act {
            Act::Arrive if now >= self.until => { self.trip = false; self.start(Act::Wave, now, 1.6); return }
            Act::Leave if now >= self.until => {
                let trip = std::mem::take(&mut self.trip) && !self.going_home;
                if !trip { self.act = Act::Gone; return }
                let n = (self.roll() * ledges.len() as f64) as usize;
                let Some(l) = ledges.get(n) else { self.act = Act::Gone; return };
                let room = 30.0 * self.k;
                let x = if l.x1 - l.x0 > room * 2.0 { self.between(l.x0 + room, l.x1 - room) } else { (l.x0 + l.x1) / 2.0 };
                (self.x, self.y, self.on) = (x, l.y, l.id);
                self.turn = -self.turn;
                self.start(Act::Arrive, now, PORTAL);
                return;
            }
            Act::Arrive | Act::Leave => return,
            _ => {}
        }
        let Some(here) = here else { return };
        if self.going_home { self.goal = None; self.start(Act::Leave, now, PORTAL); return }
        if asleep { self.goal = None }
        if asleep && !matches!(self.act, Act::Sleep | Act::Petted) { self.start(Act::Sleep, now, 1e9) }
        if let Act::Walk(to) = self.act {
            let step = 17.0 * self.k * dt;
            self.walked += step;
            let left = to - self.x;
            self.turn = if left < 0.0 { -1 } else { 1 };
            if left.abs() > step { self.x += step * self.turn as f64; return }
            self.x = to;
            if !here.holds(self.x + self.turn as f64) { // at the edge: over it, or a seat with a view
                if here.id != 0 && self.roll() < 0.5 {
                    self.x += self.turn as f64 * 2.0;
                    self.fall(self.turn as f64 * 30.0 * self.k, -60.0 * self.k, now);
                } else { let s = self.between(6.0, 16.0); self.start(Act::Sit, now, s) }
                return;
            }
            let s = self.between(1.5, 5.0);
            self.start(Act::Stand, now, s);
        }
        if let Act::Run(to) = self.act {
            let (step, left) = (62.0 * self.k * dt * ((now - self.since) / 0.25).clamp(0.3, 1.0), to - self.x);
            self.walked += step;
            self.turn = if left < 0.0 { -1 } else { 1 };
            if left.abs() > step { self.x += step * self.turn as f64; return }
            self.x = to.clamp(here.x0, here.x1);
            match self.next.take() { Some(m) => self.launch(now, m), None => self.start(Act::Stand, now, 0.4) }
            return;
        }
        if self.act == Act::Roll {
            let to = self.x + self.turn as f64 * 80.0 * self.k * dt;
            self.x = to.clamp(here.x0, here.x1);
        }
        if self.act == Act::Sleep && !asleep { self.start(Act::Wave, now, 1.5) }
        if now < self.until { return }
        if self.goal.is_some() { self.go_on(now, here, ledges) } else { self.decide(now, here, ledges, mind) }
    }

    fn decide(&mut self, now: f64, here: Ledge, ledges: &[Ledge], mind: &Mind) {
        let n = self.roll();
        let music = mind.scene == "music";
        // In a window he is in the way of what you do there, so he does not stay.
        if here.part && (mind.scene == "focused" || n < 0.6) {
            let left = if self.parkour { self.set_off(now, here, ledges, mind.scene == "focused") } else { self.jump(now, here, ledges) };
            if left { return }
        }
        // While you work he mostly keeps still, so he is not in the way.
        if mind.scene == "focused" && self.act != Act::Sit && n < 0.8 { let s = self.between(40.0, 120.0); return self.start(Act::Sit, now, s) }
        if music && self.act != Act::Dance && n < 0.75 { let s = self.between(12.0, 30.0); return self.start(Act::Dance, now, s) }
        let n = self.roll();
        if n < 0.14 && !ledges.is_empty() { // off to somewhere else
            self.trip = true;
            return self.start(Act::Leave, now, PORTAL);
        }
        if n < 0.40 {
            if !self.parkour { if self.jump(now, here, ledges) { return } }
            else if self.set_off(now, here, ledges, mind.scene == "focused") { return }
            else if n > 0.32 && !here.part { return self.somersault(now) }
        }
        if n < 0.48 && !here.part { let s = self.between(5.0, 14.0); return self.start(Act::Sit, now, s) }
        if n < 0.54 { return self.start(Act::Wave, now, 1.8) }
        let far = self.between(25.0, 140.0) * self.k * if self.roll() < 0.5 { -1.0 } else { 1.0 };
        let to = (self.x + far).clamp(here.x0, here.x1);
        if (to - self.x).abs() < 4.0 * self.k { let s = self.between(1.5, 4.0); return self.start(Act::Stand, now, s) }
        self.start(Act::Walk(to), now, 1e9);
    }

    /// A leap onto something near, if there is anything.
    fn jump(&mut self, now: f64, here: Ledge, ledges: &[Ledge]) -> bool {
        let near: Vec<(f64, Ledge)> = ledges.iter().filter(|l| **l != here).filter_map(|l| {
            let x = self.x.clamp(l.x0 + 8.0 * self.k, (l.x1 - 8.0 * self.k).max(l.x0 + 8.0 * self.k));
            ((x - self.x).abs() < 110.0 * self.k && (l.y - self.y).abs() > 1.0 && self.y - l.y < 120.0 * self.k).then_some((x, *l))
        }).collect();
        if near.is_empty() { return false }
        let (x, l) = near[(self.roll() * near.len() as f64) as usize % near.len()];
        self.leap(now, x, l.y);
        true
    }

    /// Just over the higher of the two, and then down onto it. Tells how long that takes.
    fn leap(&mut self, now: f64, x: f64, y: f64) -> f64 {
        let g = G * self.k;
        let rise = (self.y - y).max(0.0) + 10.0 * self.k;
        let vy = (2.0 * g * rise).sqrt();
        let time = vy / g + (2.0 * (rise + y - self.y).max(0.0) / g).sqrt();
        if (x - self.x).abs() > 1.0 { self.turn = if x < self.x { -1 } else { 1 } }
        self.fall((x - self.x) / time, -vy, now);
        (self.aim, self.flight) = (Some(y), time);
        time
    }

    /// A backflip on the spot, for no reason.
    fn somersault(&mut self, now: f64) {
        let vy = 215.0 * self.k;
        self.fall(0.0, -vy, now);
        (self.flight, self.spin) = (2.0 * vy / (G * self.k), -self.turn);
    }

    // --------------------------------------------------------------- parkour
    /// How to get from one to another: where to jump, and how. None when it is too far.
    fn reach(&self, a: &Ledge, b: &Ledge, x: f64, ledges: &[Ledge]) -> Option<(f64, Move, f64)> {
        let (k, rise) = (self.k, a.y - b.y);
        if a == b { return None }
        let leap = || {
            let from = if x < b.x0 { x.max(b.x0 - 40.0 * k).min(a.x1) } else if x > b.x1 { x.min(b.x1 + 40.0 * k).max(a.x0) } else { x };
            let on = (8.0 * k).min((b.x1 - b.x0) / 2.0);
            let ahead = if x < (b.x0 + b.x1) / 2.0 { 25.0 } else { -25.0 } * k;
            let to = (from + ahead).clamp(b.x0 + on, b.x1 - on);
            ((to - from).abs() < 110.0 * k && rise < 100.0 * k).then_some((from, Move::Leap { x: to, y: b.y }, to))
        };
        let scale = || (0..2).filter_map(|side| {
            let toward = if side == 0 { 1.0 } else { -1.0 };
            let at = b.walls[side]? - toward * (HALF + 3) as f64 * k;
            let from = (at - toward * 30.0 * k).clamp(a.x0, a.x1);
            // Close enough, on the right side of it, on a screen, and hanging low enough.
            let good = (at - from) * toward > 5.0 * k && (at - from).abs() < 100.0 * k && b.low > a.y - 60.0 * k && ledges.iter().any(|l| l.id == 0 && l.holds(at));
            let y = (a.y - 32.0 * k).min(b.low - 4.0 * k).max(b.y + 45.0 * k);
            (good && rise > 50.0 * k).then_some((from, Move::Scale { id: b.id, side, x: at, y }, if side == 0 { b.x0 } else { b.x1 }))
        }).min_by(|p, q| (p.0 - x).abs().total_cmp(&(q.0 - x).abs()));
        scale().or_else(leap)
    }

    /// The first move of the shortest way to a place.
    fn route(&self, here: Ledge, goal: &Ledge, ledges: &[Ledge]) -> Option<(f64, Move)> {
        let there = |l: &Ledge| l.id == goal.id && (l.y - goal.y).abs() < 6.0 && l.x0 < goal.x1 && goal.x0 < l.x1;
        let mut seen: Vec<bool> = ledges.iter().map(|l| *l == here).collect();
        let mut line = std::collections::VecDeque::from([(here, self.x, None)]);
        while let Some((at, x, first)) = line.pop_front() {
            for (l, seen) in ledges.iter().zip(&mut seen) {
                if *seen { continue }
                let Some((from, m, to)) = self.reach(&at, l, x, ledges) else { continue };
                *seen = true;
                let first = first.or(Some((from, m)));
                if there(l) { return first }
                line.push_back((*l, to, first));
            }
        }
        None
    }

    /// Picks somewhere to go and begins. Not onto what is in a window when he should keep out of the way.
    fn set_off(&mut self, now: f64, here: Ledge, ledges: &[Ledge], polite: bool) -> bool {
        let places: Vec<Ledge> = ledges.iter().filter(|l| **l != here && !(polite && l.part)).copied().collect();
        for _ in 0..4 {
            if places.is_empty() { return false }
            let goal = places[(self.roll() * places.len() as f64) as usize % places.len()];
            if self.route(here, &goal, ledges).is_some() {
                (self.goal, self.moves) = (Some(goal), 9);
                self.go_on(now, here, ledges);
                return true;
            }
        }
        false
    }

    /// The next move, or a cheer because he made it. What is open may have changed since the last one.
    fn go_on(&mut self, now: f64, here: Ledge, ledges: &[Ledge]) {
        let Some(goal) = self.goal else { return };
        if here.id == goal.id && (here.y - goal.y).abs() < 6.0 { self.goal = None; return self.start(Act::Cheer, now, 1.1) }
        self.moves -= 1;
        let way = if self.moves < 0 { None } else { self.route(here, &goal, ledges) };
        let Some((from, m)) = way else { self.goal = None; return self.start(Act::Stand, now, 0.8) };
        self.next = Some(m);
        self.start(Act::Run(from), now, 1e9);
    }

    fn launch(&mut self, now: f64, m: Move) {
        match m {
            Move::Leap { x, y } => {
                let time = self.leap(now, x, y);
                if time > 0.45 && self.roll() < 0.55 { self.spin = self.turn }
            }
            Move::Scale { id, side, x, y } => {
                let time = ((x - self.x).abs() / (170.0 * self.k)).max(0.22);
                self.turn = if x < self.x { -1 } else { 1 };
                self.fall((x - self.x) / time, (y - self.y) / time - G * self.k * time / 2.0, now);
                self.wall = Some((id, side, x));
            }
        }
    }

    /// Up the side of a window, and over the edge.
    fn climb(&mut self, now: f64, dt: f64, ledges: &[Ledge]) {
        let k = self.k;
        let found = self.wall.and_then(|(id, side, _)| ledges.iter().find_map(|l| (l.id == id).then_some(l.walls[side]?).map(|w| (*l, side, w))));
        let Some((l, side, wall)) = found.filter(|f| self.y < f.0.low + 40.0 * k) else { return self.fall(0.0, 0.0, now) }; // it closed, or moved away
        let toward = if side == 0 { 1.0 } else { -1.0 };
        let (beside, hanging) = (wall - toward * (HALF + 3) as f64 * k, l.y + 34.0 * k);
        self.turn = toward as i32;
        match self.act {
            Act::Climb => {
                (self.x, self.y) = (beside, self.y - 46.0 * k * dt);
                self.walked += 46.0 * k * dt;
                if self.y <= hanging { self.y = hanging; return self.start(Act::Hang, now, 0.4) }
                if now < self.until { return }
                self.until = now + 0.35;
                // Is there another window behind him? Then he kicks off, onto that one.
                let other = 1 - side;
                let kick = ledges.iter().find_map(|o| {
                    let x = o.walls[other]? + toward * (HALF + 3) as f64 * k;
                    let gap = (beside - x) * toward;
                    (o.id != l.id && gap > 12.0 * k && gap < 100.0 * k && o.y + 60.0 * k < self.y && o.low > self.y - 20.0 * k).then_some((o.id, x))
                });
                if let Some((id, x)) = kick.filter(|_| self.moves > 0) {
                    if self.roll() < 0.7 { self.moves -= 1; self.launch(now, Move::Scale { id, side: other, x, y: self.y - 26.0 * k }) }
                }
            }
            Act::Hang => {
                (self.x, self.y) = (beside, hanging);
                if now >= self.until { self.from = (self.x, self.y); self.start(Act::Vault, now, 0.32) }
            }
            _ => {
                let t = ((now - self.since) / 0.32).min(1.0);
                let to = if side == 0 { l.x0 } else { l.x1 };
                // Up first, and then in.
                self.y = self.from.1 + (l.y - self.from.1) * (t * 1.5).min(1.0);
                self.x = self.from.0 + (to - self.from.0) * ((t - 0.4) / 0.6).max(0.0);
                if t >= 1.0 { (self.x, self.y, self.wall) = (to, l.y, None); self.start(Act::Land, now, 0.2) }
            }
        }
    }

    fn fly(&mut self, now: f64, dt: f64, ledges: &[Ledge]) {
        let before = self.y;
        self.vy = (self.vy + G * self.k * dt).min(1500.0);
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        // The taskbars are the floor. Off the side of the screens there is a wall.
        let floors = || ledges.iter().filter(|l| l.id == 0);
        // A leap can take him over the gap to the next screen.
        let (first, last) = (floors().map(|l| l.x0).fold(f64::MAX, f64::min), floors().map(|l| l.x1).fold(f64::MIN, f64::max));
        let over = self.aim.is_some() && now - self.since < self.flight + 0.2 && first < self.x && self.x < last;
        if !over && !floors().any(|l| l.holds(self.x)) {
            let edge = floors().flat_map(|l| [l.x0, l.x1]).min_by(|a, b| (a - self.x).abs().total_cmp(&(b - self.x).abs()));
            let Some(edge) = edge else { return };
            (self.x, self.vx) = (edge, 0.0);
        }
        if let Some((id, _, x)) = self.wall {
            if (self.x - x) * self.vx.signum() >= 0.0 || now - self.since > 1.0 {
                (self.x, self.on, self.vx, self.vy) = (x, id, 0.0, 0.0);
                self.start(Act::Climb, now, 1e9);
                self.until = now + 0.3;
            }
            return;
        }
        let floor = floors().find(|l| l.holds(self.x)).copied();
        let landed = if self.vy <= 0.0 { None } else {
            ledges.iter().filter(|l| l.holds(self.x) && before <= l.y + 0.5 && self.y >= l.y && self.aim.map_or(true, |y| l.y >= y - 6.0)).min_by(|a, b| a.y.total_cmp(&b.y)).copied()
        }.or(floor.filter(|l| self.y > l.y)); // dropped below it
        if let Some(l) = landed {
            // Fast and forward: he rolls on, if there is room.
            let ahead = if self.vx < 0.0 { self.x - l.x0 } else { l.x1 - self.x };
            let roll = self.parkour && self.aim.is_some() && self.vy > 270.0 * self.k && self.vx.abs() > 12.0 * self.k && ahead > 40.0 * self.k;
            (self.y, self.on, self.vx, self.vy) = (l.y, l.id, 0.0, 0.0);
            if roll { self.start(Act::Roll, now, 0.5) } else { self.start(Act::Land, now, if self.goal.is_some() { 0.16 } else { 0.5 }) }
        }
    }

    pub fn pose(&self, now: f64, mind: &Mind) -> Pose {
        let t = now - self.since;
        let tenth = |period: f64| (now.rem_euclid(period) / period * 10.0) as i32;
        let blink = now.rem_euclid(4.1) > 3.95;
        let glance = [0, 0, -1, -1, 0, 1, 1, 0][(now / 1.3) as usize % 8];
        let sway = [0, 1, 1, 0, -1, -1][(now / 0.45) as usize % 6];
        let base = Pose {
            wag: sway, eyes: if blink { Eyes::Shut } else { Eyes::Open }, side: -self.turn,
            hat: scene::art::THEMES.iter().position(|h| h.name == mind.theme),
            ..Pose::default()
        };
        let feel = match &*mind.scene { // what his face does when he has nothing to do
            "happy" => Pose { eyes: Eyes::Glad, mouth: Mouth::Grin, ..base },
            "sad" => Pose { mouth: Mouth::Frown, look: (0, 1), ..base },
            "love" => Pose { eyes: Eyes::Heart, ..base },
            "surprised" => Pose { eyes: Eyes::Wide, mouth: Mouth::Oh, ..base },
            "focused" => Pose { mouth: Mouth::Flat, ..base },
            "music" => Pose { phones: true, ..base },
            _ => base,
        };
        match self.act {
            Act::Arrive | Act::Leave => {
                // The portal opens, he goes through, and it closes. Leaving is the same backwards.
                let t = if self.act == Act::Arrive { t } else { PORTAL - t }.clamp(0.0, PORTAL);
                let open = ((t / 0.3).min((PORTAL - t) / 0.25).clamp(0.0, 1.0) * 10.0) as i32;
                let k = ((t - 0.3) / 0.9).clamp(0.0, 1.0);
                let walking = k > 0.0 && k < 1.0;
                Pose { portal: Some((open, (now * 14.0) as i32 % 12, ((1.0 - k) * 50.0) as i32)), step: walking.then_some((now / 0.12) as i32 % 4),
                    turn: if walking { if self.act == Act::Arrive { self.turn } else { -self.turn } } else { 0 }, eyes: if walking { Eyes::Open } else { feel.eyes }, ..feel }
            }
            Act::Walk(_) => Pose { turn: self.turn, step: Some((self.walked / (3.0 * self.k)) as i32 % 4), look: (self.turn, 0), ..feel },
            Act::Run(_) => Pose { turn: self.turn, step: Some((self.walked / (5.0 * self.k)) as i32 % 4), look: (self.turn, 0), arms: Arms::Swing, wag: -self.turn * 2, lean: self.turn, air: Some((Air::Dust, tenth(0.4))), mouth: Mouth::Grin, ..feel },
            Act::Climb => Pose { turn: self.turn, step: Some((self.walked / (6.0 * self.k)) as i32 % 4), look: (self.turn, -1), arms: Arms::Climb, wag: -self.turn, mouth: Mouth::Flat, eyes: Eyes::Open, ..feel },
            Act::Hang => Pose { turn: self.turn, look: (self.turn, -1), step: Some(1), arms: Arms::Climb, wag: sway, mouth: Mouth::Oh, eyes: Eyes::Open, ..feel },
            Act::Vault => Pose { turn: self.turn, look: (self.turn, 0), arms: if t < 0.16 { Arms::Up } else { Arms::Down }, lean: self.turn, seated: true, eyes: Eyes::Shut, mouth: Mouth::Flat, ..feel },
            Act::Roll => Pose { spin: self.turn * ((t / 0.5).min(1.0) * 16.0) as i32, seated: true, squash: 1, eyes: Eyes::Glad, ..feel },
            Act::Cheer => { let hop = (t / 0.36).fract(); Pose { arms: Arms::Up, up: if t < 0.72 { (hop * (1.0 - hop) * 20.0) as i32 } else { 0 }, eyes: Eyes::Glad, mouth: Mouth::Grin, ..feel } }
            Act::Air if self.spin != 0 => {
                // Out of the crouch, once around, and ready to land.
                let q = ((t / self.flight - 0.12) / 0.72).clamp(0.0, 1.0);
                Pose { spin: self.spin * (q * 16.0) as i32, seated: q > 0.0 && q < 1.0, arms: if q > 0.0 && q < 1.0 { Arms::Down } else { Arms::Up }, eyes: Eyes::Glad, mouth: Mouth::Grin, turn: self.turn, ..feel }
            }
            Act::Air if self.wall.is_some() || self.aim.is_some() => Pose { arms: Arms::Up, look: (self.turn, if self.vy > 0.0 { 1 } else { -1 }), mouth: Mouth::Grin, turn: self.turn, wag: 0, lean: self.turn, ..feel },
            Act::Air => Pose { arms: Arms::Up, eyes: Eyes::Wide, mouth: Mouth::Oh, look: (0, if self.vy > 0.0 { 1 } else { -1 }), turn: self.turn * (self.vx != 0.0) as i32, wag: 0, ..feel },
            Act::Land => Pose { squash: if t < 0.09 { 2 } else if t < 0.2 { 1 } else { 0 }, eyes: if t < 0.3 { Eyes::Shut } else { feel.eyes }, ..feel },
            Act::Sit => Pose { seated: true, look: (glance, 0), ..feel },
            Act::Sleep => Pose { seated: true, eyes: Eyes::Shut, mouth: Mouth::Flat, air: Some((Air::Sleep, tenth(4.0))), wag: 0, squash: (now.rem_euclid(3.2) > 1.6) as i32, ..base },
            Act::Wave => Pose { arms: Arms::Wave, wag: if tenth(0.5) < 5 { 1 } else { -1 }, mouth: Mouth::Grin, ..feel },
            Act::Dance => {
                let (at, period) = mind.beat.unwrap_or((0.0, 1.2));
                let p = (now - at).rem_euclid(period) / period;
                let left = ((now - at) / period) as i64 % 2 == 0;
                let side = if left { 1 } else { -1 };
                Pose { squash: (p < 0.3) as i32, eyes: Eyes::Glad, phones: true, arms: Arms::Swing, wag: side, turn: side * mind.beat.is_some() as i32, air: Some((Air::Notes, tenth(2.6))), ..base }
            }
            Act::Petted => {
                let hop = (t / 0.45).fract();
                Pose { up: if t < 1.35 { (hop * (1.0 - hop) * 24.0) as i32 } else { 0 }, eyes: Eyes::Glad, mouth: Mouth::Grin, arms: Arms::Up, air: Some((Air::Hearts, (t * 6.0) as i32 % 10)), ..feel }
            }
            Act::Held => Pose { arms: Arms::Up, eyes: Eyes::Wide, mouth: Mouth::Oh, step: Some((now / 0.16) as i32 % 4), air: (t < 0.7).then_some((Air::Surprise, 0)), wag: sway * 2, ..feel },
            _ => Pose { look: (glance, 0), ..feel },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: Ledge = Ledge { id: 0, x0: 40.0, x1: 1880.0, y: 1032.0, part: false, walls: [None; 2], low: 0.0 };
    const WINDOW: Ledge = Ledge { id: 7, x0: 300.0, x1: 900.0, y: 700.0, part: false, walls: [Some(280.0), Some(920.0)], low: 1000.0 };
    fn mind(scene: &str) -> Mind { Mind { scene: scene.into(), ..Mind::default() } }
    fn run(r: &mut Roamer, now: &mut f64, seconds: f64, ledges: &[Ledge], m: &Mind, mut each: impl FnMut(&Roamer)) {
        for _ in 0..(seconds * 30.0) as usize { *now += 1.0 / 30.0; r.tick(*now, 1.0 / 30.0, ledges, m); each(r) }
    }

    #[test]
    fn wanders_everywhere_and_never_gets_lost() {
        for (seed, scene) in [(1, "calm"), (2, "music"), (3, "happy"), (99, "focused"), (12345, "calm")] {
            let (mut now, ledges) = (100.0, [WINDOW, FLOOR]);
            let mut r = Roamer::new(1500.0, FLOOR.y, 3.0, now, seed);
            let (mut on_window, mut acts) = (0, std::collections::HashSet::new());
            run(&mut r, &mut now, 3000.0, &ledges, &mind(scene), |r| {
                assert!((FLOOR.x0..=FLOOR.x1).contains(&r.x) && r.y <= FLOOR.y + 0.5 && r.y > 0.0, "{} {}", r.x, r.y);
                on_window += (r.on == 7) as usize;
                acts.insert(format!("{:?}", r.act).chars().take_while(|c| *c != '(').collect::<String>());
            });
            assert!(on_window > 300, "{scene}: he never climbed up");
            for a in ["Arrive", "Leave", "Walk", "Air", "Land", "Sit", "Climb"] { assert!(acts.contains(a), "{scene}: no {a}") }
            assert_eq!(acts.contains("Dance"), scene == "music");
        }
    }

    /// Two windows close together, one that floats, and things in the first.
    fn course() -> Vec<Ledge> {
        let window = |id, a: f64, b: f64, y, low| Ledge { id, x0: a + 24.0, x1: b - 24.0, y, low, walls: [Some(a), Some(b)], part: false };
        let part = |x0, x1, y| Ledge { id: 7, x0, x1, y, part: true, ..Ledge::default() };
        vec![window(7, 300.0, 800.0, 420.0, 1000.0), window(8, 1000.0, 1400.0, 380.0, 1010.0), window(9, 1500.0, 1800.0, 600.0, 760.0),
            part(340.0, 460.0, 560.0), part(500.0, 760.0, 640.0), part(420.0, 700.0, 820.0), FLOOR]
    }

    #[test]
    fn does_parkour() {
        let (mut acts, mut spins, mut kicks, mut stood) = (std::collections::HashMap::<String, usize>::new(), 0, 0, std::collections::HashSet::new());
        for seed in 1..9 {
            let (mut now, course) = (0.0, course());
            let mut r = Roamer::new(1450.0, FLOOR.y, 3.0, now, seed * 7919);
            let (mut before, mut wall) = (Act::Gone, None);
            run(&mut r, &mut now, 900.0, &course, &mind("calm"), |r| {
                assert!((FLOOR.x0..=FLOOR.x1).contains(&r.x) && r.y <= FLOOR.y + 0.5 && r.y > 100.0, "{} {} {:?}", r.x, r.y, r.act);
                if std::mem::discriminant(&r.act) != std::mem::discriminant(&before) {
                    *acts.entry(format!("{:?}", r.act).chars().take_while(|c| *c != '(').collect()).or_default() += 1;
                    if r.act == Act::Air && r.spin != 0 { spins += 1 }
                    if before == Act::Climb && r.act == Act::Air && r.wall.is_some() && r.wall != wall { kicks += 1 }
                    if matches!(r.act, Act::Cheer) { stood.insert((r.on, r.y as i32)); }
                }
                (before, wall) = (r.act, r.wall);
            });
        }
        println!("{acts:?}, {spins} somersaults, {kicks} kicks");
        for a in ["Run", "Climb", "Hang", "Vault", "Roll", "Cheer", "Land"] { assert!(acts.get(a).is_some_and(|n| *n > 5), "{a}: {acts:?}") }
        assert!(spins > 20 && kicks > 5, "{spins} {kicks}");
        assert_eq!(stood.len(), course().len(), "he made it to every place: {stood:?}");
    }

    #[test]
    fn keeps_out_of_your_way() {
        let (mut now, course) = (0.0, course());
        let mut r = Roamer::new(1450.0, FLOOR.y, 3.0, now, 42);
        let mut inside = 0;
        run(&mut r, &mut now, 3000.0, &course, &mind("focused"), |r| inside += (matches!(r.act, Act::Stand | Act::Sit | Act::Walk(_)) && course.iter().any(|l| l.part && l.y == r.y)) as i32);
        assert!(inside < 3000 * 30 / 20, "{inside}");
        r.parkour = false;
        run(&mut r, &mut now, 30.0, &course, &mind("calm"), |_| {});
        run(&mut r, &mut now, 900.0, &course, &mind("calm"), |r| assert!(!matches!(r.act, Act::Run(_) | Act::Climb | Act::Roll) && r.spin == 0));
    }

    #[test]
    fn leaps_to_the_other_screen() {
        let floors = [FLOOR, Ledge { x0: -1180.0, x1: -54.0, y: 1024.0, ..FLOOR }];
        let (mut now, mut there) = (0.0, 0);
        for seed in 1..6 {
            let mut r = Roamer::new(200.0, FLOOR.y, 3.0, now, seed * 31);
            run(&mut r, &mut now, 600.0, &floors, &mind("calm"), |r| {
                there += (r.act == Act::Cheer && r.x < 0.0) as i32;
                assert!((-1180.0..=1880.0).contains(&r.x) && r.y < 1033.0);
            });
        }
        assert!(there > 30, "{there}");
    }

    #[test]
    fn the_wall_goes_away() {
        let (mut now, m) = (0.0, mind("calm"));
        let mut r = Roamer::new(200.0, FLOOR.y, 3.0, now, 5);
        r.launch(now, Move::Scale { id: 7, side: 0, x: 220.0, y: 940.0 });
        run(&mut r, &mut now, 0.6, &[WINDOW, FLOOR], &m, |_| {});
        assert_eq!((r.act, r.x, r.on), (Act::Climb, 220.0, 7));
        let y = r.y;
        r.ride(30.0, 10.0); // you drag it
        assert_eq!((r.x, r.y), (250.0, y + 10.0));
        r.tick(now, 0.03, &[FLOOR], &m); // and close it
        assert_eq!((r.act, r.wall), (Act::Air, None));
        run(&mut r, &mut now, 2.0, &[FLOOR], &m, |_| {});
        assert_eq!(r.y, FLOOR.y);
    }

    #[test]
    fn falls_rides_and_goes_home() {
        let (mut now, m) = (0.0, mind("calm"));
        let mut r = Roamer::new(500.0, WINDOW.y, 3.0, now, 5);
        r.on = 7;
        run(&mut r, &mut now, 2.0, &[WINDOW, FLOOR], &m, |_| {});
        assert_eq!((r.y, r.act), (WINDOW.y, Act::Wave));
        let moved = Ledge { y: 650.0, x0: 320.0, x1: 920.0, ..WINDOW };
        r.ride(20.0, -50.0);
        r.tick(now, 0.03, &[moved, FLOOR], &m);
        assert_eq!((r.x, r.y, r.act), (520.0, 650.0, Act::Wave), "along with the window");
        r.tick(now, 0.03, &[FLOOR], &m);
        assert_eq!(r.act, Act::Air, "the window closed");
        run(&mut r, &mut now, 2.0, &[FLOOR], &m, |_| {});
        assert_eq!((r.y, r.on), (FLOOR.y, 0));
        r.go_home();
        run(&mut r, &mut now, 4.0, &[FLOOR], &m, |_| {});
        assert!(r.gone());
    }

    #[test]
    fn can_be_picked_up() {
        let (mut now, m) = (0.0, mind("calm"));
        let mut r = Roamer::new(500.0, FLOOR.y, 3.0, now, 5);
        assert!(!r.hold(now), "not in a portal");
        run(&mut r, &mut now, 2.0, &[FLOOR], &m, |_| {});
        assert!(r.hold(now));
        r.held_at(1870.0, 300.0);
        run(&mut r, &mut now, 1.0, &[FLOOR], &m, |_| {});
        assert_eq!((r.x, r.y), (1870.0, 300.0));
        r.drop(9e9, 0.0, now); // thrown at the wall
        run(&mut r, &mut now, 3.0, &[FLOOR], &m, |r| assert!(r.x <= FLOOR.x1));
        assert_eq!(r.y, FLOOR.y);
        r.pet(now);
        assert_eq!(r.act, Act::Petted);
        r.hold(now);
        r.held_at(600.0, 5000.0); // let go below the taskbar
        r.drop(0.0, 0.0, now);
        run(&mut r, &mut now, 1.0, &[FLOOR], &m, |_| {});
        assert_eq!(r.y, FLOOR.y);
    }

    #[test]
    fn sleeps_when_you_are_away() {
        let mut now = 0.0;
        let mut r = Roamer::new(500.0, FLOOR.y, 3.0, now, 5);
        run(&mut r, &mut now, 60.0, &[FLOOR], &mind("asleep"), |_| {});
        assert_eq!(r.act, Act::Sleep);
        run(&mut r, &mut now, 0.1, &[FLOOR], &mind("calm"), |_| {});
        assert_eq!(r.act, Act::Wave);
    }

    /// Every pose, in rows, for a look at them: ROAM_SHEET=file cargo test poses
    #[test]
    fn poses_fit() {
        let mut all: Vec<Pose> = Vec::new();
        let mut add = |act: Act, scene: &str, theme: &str, times: [f64; 6]| for t in times {
            let mut r = Roamer::new(0.0, 0.0, 3.0, 0.0, 1);
            (r.act, r.turn, r.walked, r.vx, r.vy) = (act, if act == Act::Arrive { 1 } else { -1 }, t * 51.0, 1.0, 1.0);
            all.push(r.pose(t, &Mind { scene: scene.into(), theme: theme.into(), beat: Some((0.0, 0.5)) }));
        };
        let few = [0.1, 0.5, 1.0, 1.5, 3.0, 4.0];
        add(Act::Arrive, "calm", "", [0.15, 0.5, 0.7, 0.9, 1.1, 1.5]);
        add(Act::Walk(0.0), "calm", "", [0.0, 0.18, 0.36, 0.54, 0.72, 0.9]);
        for scene in ["calm", "happy", "sad", "love", "surprised"] { add(Act::Stand, scene, "", few) }
        add(Act::Sit, "focused", "", few);
        add(Act::Sleep, "asleep", "", few);
        add(Act::Dance, "music", "", [0.05, 0.3, 0.55, 0.8, 1.05, 1.3]);
        add(Act::Air, "calm", "", few);
        add(Act::Held, "calm", "", few);
        add(Act::Land, "calm", "", [0.0, 0.1, 0.15, 0.25, 0.35, 0.45]);
        add(Act::Petted, "calm", "", [0.1, 0.2, 0.4, 0.6, 1.0, 1.6]);
        add(Act::Wave, "calm", "", few);
        add(Act::Run(0.0), "calm", "", [0.0, 0.1, 0.2, 0.3, 0.4, 0.5]);
        add(Act::Climb, "calm", "", [0.0, 0.12, 0.24, 0.36, 0.48, 0.6]);
        add(Act::Vault, "calm", "", [0.0, 0.05, 0.1, 0.2, 0.25, 0.3]);
        add(Act::Hang, "calm", "", few);
        add(Act::Cheer, "calm", "", [0.1, 0.18, 0.3, 0.5, 0.8, 1.0]);
        add(Act::Roll, "calm", "", [0.05, 0.12, 0.2, 0.28, 0.36, 0.44]);
        for theme in Theme::names().collect::<Vec<_>>() { add(Act::Stand, "calm", theme, few) }
        let pictures: Vec<Picture> = all.iter().map(draw).collect();
        for (p, i) in pictures.iter().zip(0..) {
            assert!(p.px.iter().any(|c| *c != 0), "{i} is empty");
            for x in 0..W { assert!(p.at(x, 0) == 0 && p.at(x, H - 1) == 0, "{i} is cut off") }
            for y in 0..H { assert!(p.at(0, y) == 0 && p.at(W - 1, y) == 0, "{i} is cut off at a side") }
        }
        let Ok(file) = std::env::var("ROAM_SHEET") else { return };
        let out: Vec<u8> = pictures.iter().flat_map(|p| p.px.iter().flat_map(|c| c.to_le_bytes())).collect();
        std::fs::write(file, out).unwrap();
    }
}
