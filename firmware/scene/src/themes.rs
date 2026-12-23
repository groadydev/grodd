//! Themes: a hat for everyone, something in the air, and two small things in the corners.
use crate::art::{AIRS, Art, BOLT, SPRIG_BUD, SPRIG_CALM, SPRIG_DROOP, SPRIG_HEART, SPRIG_PERKY, SPROUT_BUD, SPROUT_DROOP, SPROUT_HEART, SPROUT_PERKY, THEMES};
use crate::frame::{Frame, H, W};

/// A small picture that hides what is behind it, 32 wide. Bit x is column x.
pub struct Stamp { pub lit: &'static [u32], pub hide: &'static [u32] }

pub struct Air {
    pub name: &'static str,
    /// A sun or a moon in the top right corner, which may turn.
    pub corner: &'static [Art],
    pub bolt: bool,
    pub motion: Motion,
}

impl Air {
    /// By its own name. An empty one is what goes with the theme, and "none" is nothing.
    pub fn choose(name: &str, theme: Option<&Theme>) -> Option<&'static Air> {
        let find = |name| AIRS.iter().find(|a| a.name == name);
        if name == "none" { None } else { find(name).or_else(|| find(theme?.air)) }
    }
    pub fn names() -> impl Iterator<Item = &'static str> {
        AIRS.iter().map(|a| a.name)
    }
}

pub enum Motion {
    /// Falls, rises, or crosses the screen when `across` is not 0. `step` is how many
    /// milliseconds a pixel takes.
    Drift { n: i64, step: i64, across: i64, sway: bool, up: bool, flap: bool, art: &'static [Art] },
    Twinkle { n: i64, art: &'static [Art] },
    Fireworks,
}

pub struct Theme {
    pub name: &'static str,
    pub hat: Stamp,
    /// Where the sprout grows out of the hat, from its middle and top.
    pub twig: (i32, i32),
    pub air: &'static str,
    pub left: Art,
    pub right: Art,
}

impl Theme {
    pub fn from_name(name: &str) -> Option<&'static Theme> {
        THEMES.iter().find(|t| t.name == name)
    }
    pub fn names() -> impl Iterator<Item = &'static str> {
        THEMES.iter().map(|t| t.name)
    }
    fn tall(&self) -> i32 { self.hat.lit.len() as i32 - 2 }
}

fn stamp(f: &mut Frame, s: &Stamp, x: i32, y: i32) {
    let place = |row: u32| if x < 0 { row as u128 >> -x } else { (row as u128) << x };
    for ((&lit, &hide), y) in s.lit.iter().zip(s.hide).zip(y..) {
        if !(0..H).contains(&y) { continue }
        let row = &mut f.rows[y as usize];
        *row = *row & !place(hide) | place(lit);
    }
}

/// `sprout` is the big sprout it stands for. `low` is the row the hat ends on.
pub fn hat(f: &mut Frame, theme: &Theme, sprout: Art, cx: i32, low: i32) {
    let top = (low - theme.tall() + 1).max(0);
    let sprig = if sprout == SPROUT_PERKY { &SPRIG_PERKY } else if sprout == SPROUT_DROOP { &SPRIG_DROOP }
        else if sprout == SPROUT_BUD { &SPRIG_BUD } else if sprout == SPROUT_HEART { &SPRIG_HEART } else { &SPRIG_CALM };
    stamp(f, sprig, cx - 16 + theme.twig.0, top + theme.twig.1 - 1);
    stamp(f, &theme.hat, cx - 16, top - 1);
}

/// The same on a head that begins at row `brow`, n lower.
pub fn hat_on(f: &mut Frame, theme: &Theme, sprout: Art, cx: i32, brow: i32, n: i32) {
    hat(f, theme, sprout, cx, (brow + 6).max(theme.tall() - 1) + n);
}

/// The two things in the corners, where there is room.
pub fn props(f: &mut Frame, low: i32) {
    let Some(theme) = f.theme else { return };
    for (art, right) in [(theme.left, false), (theme.right, true)] {
        let (w, h) = (art[0].len() as i32, art.len() as i32);
        let (x, y) = (if right { W - w } else { 0 }, low - h + 1);
        let box_ = ((1u128 << w) - 1) << x;
        if f.rows[y as usize..=low as usize].iter().all(|row| row & box_ == 0) { f.art(art, x, y) }
    }
}

/// Spreads `row` sideways through the bits of `room`.
fn flow(mut row: u128, room: u128) -> u128 {
    row &= room;
    if row == 0 || row == room { return row }
    let (mut left, mut right) = (room, room);
    let (mut a, mut b) = (row, row);
    for n in [1, 2, 4, 8, 16, 32, 64] {
        a |= left & (a << n);
        left &= left << n;
        b |= right & (b >> n);
        right &= right >> n;
    }
    a | b
}

/// Where the air is: dark pixels that reach the edge of the screen, not too close to
/// anything lit. So nothing floats through an eye, a cover or a letter.
fn open_air(f: &Frame) -> [u128; H as usize] {
    const N: usize = H as usize;
    let edges = 1u128 | 1 << (W - 1);
    let mut out = [0; N];
    for (y, out) in out.iter_mut().enumerate() { *out = flow(if y == 0 || y == N - 1 { u128::MAX } else { edges }, !f.rows[y]) }
    loop {
        let mut changed = false;
        for y in (1..N).chain((0..N - 1).rev().map(|y| y + N)) {
            let (y, from) = if y < N { (y, y - 1) } else { (y - N, y - N + 1) };
            let more = out[from] & !f.rows[y] & !out[y];
            if more != 0 { out[y] = flow(out[y] | more, !f.rows[y]); changed = true }
        }
        if !changed { break }
    }
    let wide = |y: usize| { let r = f.rows[y]; r | r << 1 | r << 2 | r >> 1 | r >> 2 };
    for (y, out) in out.iter_mut().enumerate() {
        for near in y.saturating_sub(2)..(y + 3).min(N) { *out &= !wide(near) }
    }
    out
}

pub fn air(f: &mut Frame, t: i64) {
    const SPARK: [(i64, i64); 8] = [(10, 0), (7, 7), (0, 10), (-7, 7), (-10, 0), (-7, -7), (0, -10), (7, -7)];
    let Some(air) = f.air else { return };
    let free = open_air(f);
    let mut put = |x: i64, y: i64| {
        if (0..W as i64).contains(&x) && (0..H as i64).contains(&y) { f.rows[y as usize] |= 1 << x & free[y as usize] }
    };
    let mut draw = |art: Art, x: i64, y: i64| {
        for (row, j) in art.iter().zip(y..) {
            for (c, i) in row.bytes().zip(x..) { if c == b'#' { put(i, j) } }
        }
    };
    if !air.corner.is_empty() {
        let art = air.corner[(t / 700) as usize % air.corner.len()];
        draw(art, W as i64 - art[0].len() as i64, 0);
    }
    if air.bolt && matches!(t % 3700, 0..110 | 170..330) {
        let c = t / 3700;
        draw(BOLT, if c % 2 == 1 { 4 + c * 13 % 12 } else { 104 + c * 7 % 12 }, 0);
    }
    match air.motion {
        Motion::Fireworks => for i in 0..2 {
            let p = t + i * 1300;
            let (c, q) = (p / 2600, p % 2600);
            let (x, top) = (if i == 1 { 100 } else { 6 } + c * 13 % 22, 12 + c * 7 % 14);
            if q < 700 {
                let y = 64 - (64 - top) * q / 700;
                for j in 0..4 { put(x, y + j) }
                continue;
            }
            if q >= 1900 { continue }
            let (r, fall) = (2 + (q - 700) / 90, (q - 700) / 350);
            for k in [1, 2] {
                for (dx, dy) in SPARK {
                    let (x, y) = (x + dx * r / (10 * k), top + dy * r / (10 * k) + fall);
                    if q > 1500 && (x + y) % 2 != 0 { continue } // they go out
                    put(x, y);
                    if k < 2 { put(x + 1, y) }
                }
            }
        },
        Motion::Twinkle { n, art } => for i in 0..n {
            let life = 1500 + i % 4 * 400;
            let p = t + i * 431;
            let (c, big) = (p / life, if i % 3 != 0 { 1 } else { 2 });
            let art = art[[0, 1, big, 1, 0][(p % life * 5 / life) as usize]];
            let m = art.len() as i64 / 2;
            draw(art, (i * 47 + c * 59) % 128 - m, (i * 29 + c * 31) % 64 - m);
        },
        Motion::Drift { n, step, across, sway, up, flap, art } => for i in 0..n {
            let s = step + i * 7 % 5 * (step >> 3);
            let art = art[(if flap { t / 160 + i } else { i }) as usize % art.len()];
            let wide = art[0].len() as i64;
            let span = if across > 0 { W as i64 + wide } else { 76 };
            let p = (t + i * 1709) / s + i * (span / n);
            let (k, c) = (p % span, p / span);
            if across > 0 { draw(art, k - wide, (i * 23 + c * 17) % across); continue }
            let x = (i * 53 + c * 37 + 5) % 128 + if sway { [0, 1, 2, 1][((k >> 3) + i & 3) as usize] } else { 0 };
            draw(art, x, if up { 67 - k } else { k - 8 });
        },
    }
}
