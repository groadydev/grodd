//! The information screens: clock, weather, focus timer and notes.
use crate::art::SWEAT;
use crate::frame::{round, text_width, DEGREE};
use crate::words::wrap;
use crate::{bubble, ease, face, first, mood, paw, small_face, ticker, Crowd, Frame, Info, Mood, Pc, Pose, Scene, FULL, PW, PX};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sky { Sun, Moon, #[default] Cloud, Fog, Rain, Storm, Snow }

impl Sky {
    pub fn from_name(name: &str) -> Option<Sky> {
        Some(match name {
            "sun" => Sky::Sun, "moon" => Sky::Moon, "cloud" => Sky::Cloud, "fog" => Sky::Fog,
            "rain" => Sky::Rain, "storm" => Sky::Storm, "snow" => Sky::Snow,
            _ => return None,
        })
    }
    fn name(self) -> &'static [u8] {
        match self {
            Sky::Sun => b"Sunny", Sky::Moon => b"Clear", Sky::Cloud => b"Cloudy", Sky::Fog => b"Fog",
            Sky::Rain => b"Rain", Sky::Storm => b"Storm", Sky::Snow => b"Snow",
        }
    }
}

fn digit(f: &mut Frame, d: u8, x: i32, y: i32) {
    let hollow = |f: &mut Frame, yy: i32, h: i32| {
        f.round(x, yy, 15, h, 5, true);
        f.round(x + 4, yy + 4, 7, h - 8, 2, false);
    };
    let mid = y + 11;
    match d {
        b'0' => hollow(f, y, 27),
        b'1' => {
            f.rect(x + 6, y, 4, 27, true);
            f.rect(x + 3, y + 3, 3, 4, true);
            for (i, j) in [(5, 2), (5, 1), (4, 2)] { f.set(x + i, y + j, true) }
            f.rect(x + 2, y + 23, 12, 4, true);
        }
        b'2' => {
            hollow(f, y, 15);
            hollow(f, mid, 16);
            f.rect(x, y + 6, 4, 5, false);
            f.rect(x + 11, y + 15, 4, 8, false);
            f.rect(x, y + 23, 15, 4, true);
            f.rect(x + 4, mid, 8, 4, true);
            for (i, j) in [(4, 10), (10, 15), (10, 22)] { f.set(x + i, y + j, false) }
        }
        b'3' => {
            hollow(f, y, 15);
            hollow(f, mid, 16);
            f.rect(x, y + 6, 4, 15, false);
            for j in [10, 15] { f.set(x + 4, y + j, false) }
        }
        b'4' => {
            f.rect(x, y, 4, 17, true);
            f.rect(x, y + 15, 15, 4, true);
            f.rect(x + 9, y + 7, 4, 20, true);
        }
        b'5' => {
            hollow(f, mid - 1, 17);
            f.rect(x, y + 15, 4, 6, false);
            f.rect(x, y, 4, 14, true);
            f.rect(x, y, 14, 4, true);
        }
        b'6' => {
            hollow(f, y, 27);
            f.rect(x + 11, y + 6, 4, 6, false);
            hollow(f, mid - 1, 17);
            f.rect(x, y + 6, 4, 12, true);
        }
        b'7' => {
            f.rect(x, y, 15, 4, true);
            f.rect(x + 11, y + 4, 4, 4, true);
            for j in 0..19 { f.rect(x + 11 - (j / 2).min(6), y + 8 + j, 4, 1, true) }
        }
        b'8' => { hollow(f, y, 15); hollow(f, mid, 16) }
        b'9' => {
            hollow(f, y, 27);
            f.rect(x, y + 16, 4, 5, false);
            hollow(f, y, 17);
            f.rect(x + 11, y + 6, 4, 14, true);
        }
        _ => {}
    }
}

fn big_time(f: &mut Frame, time: &[u8], colon: bool) {
    if time.len() < 5 { return }
    for (i, x) in [(0, 0), (1, 18), (3, 43), (4, 61)] { digit(f, time[i], PX + x, 20) }
    if colon { for y in [27, 37] { f.round(PX + 36, y, 4, 4, 1, true) } }
}

fn cloud(f: &mut Frame, x: i32, y: i32) {
    for (on, g) in [(true, 0), (false, 2)] {
        for (cx, cy, r) in [(8.5, 11.5, 7.5), (16.5, 8.5, 8.5), (22.5, 13.5, 5.5)] {
            f.disc(x as f64 + cx, y as f64 + cy, r - g as f64, on);
        }
        f.rect(x + 8, y + 12 + g, 15, 7 - 2 * g, on);
    }
}

fn sky(f: &mut Frame, kind: Sky, x: i32, y: i32, t: i64) {
    let (fx, fy) = (x as f64, y as f64);
    match kind {
        Sky::Sun => {
            f.disc(fx + 13.5, fy + 13.5, 6.6, true);
            for a in 0..8 {
                let turn = a as f64 * core::f64::consts::PI / 4.0;
                let mut r = 9.5 + (t / 500 % 2) as f64;
                while r <= if a % 2 == 1 { 12.5 } else { 13.5 } {
                    f.rect(round(fx + 13.0 + libm::cos(turn) * r), round(fy + 13.0 + libm::sin(turn) * r), 2, 2, true);
                    r += 0.5;
                }
            }
            return;
        }
        Sky::Moon => {
            f.disc(fx + 13.5, fy + 14.5, 10.5, true);
            f.disc(fx + 18.5, fy + 10.5, 9.5, false);
            for (i, dx, dy) in [(0, 19, 5), (1, 24, 13)] {
                if t / 700 % 3 != i { f.art(&[".#.", "###", ".#."], x + dx, y + dy) }
            }
            return;
        }
        _ => cloud(f, x, y + if kind == Sky::Cloud { 4 } else { 0 }),
    }
    match kind {
        Sky::Fog => {
            let o = [0, 1, 2, 1][(t / 600 % 4) as usize];
            f.rect(x + 2 + o, y + 22, 21, 2, true);
            f.rect(x + 8 - o, y + 26, 21, 2, true);
        }
        Sky::Storm if t % 1600 > 200 => {
            f.art(&["...###", "..###.", ".#####", "...##.", "..##..", ".##...", ".#...."], x + 11, y + 20);
        }
        Sky::Rain | Sky::Snow => for i in 0..3 {
            let p = ((t / if kind == Sky::Rain { 90 } else { 260 } + i as i64 * 3) % 8) as i32;
            let (dx, dy) = (x + 6 + i * 7, y + 20 + p);
            if kind == Sky::Rain {
                f.rect(dx + 1, dy, 1, 2, true);
                f.rect(dx, dy + 2, 1, 2, true);
            } else {
                f.art(&[".#.", "###", ".#."], dx + (p >> 2 & 1), dy);
            }
        },
        _ => {}
    }
}

/// A number with something after it, right-aligned.
fn number(f: &mut Frame, n: Option<i32>, after: &[u8], right: i32, y: i32) {
    let mut text = [b'-'; 12];
    let mut at = text.len();
    let mut put = |c| { at -= 1; text[at] = c };
    match n {
        Some(n) => {
            for &c in after.iter().rev() { put(c) }
            let mut n = n.clamp(0, 9999);
            loop { put(b'0' + (n % 10) as u8); n /= 10; if n == 0 { break } }
        }
        None => put(b'-'),
    }
    f.text(&text[at..], right - text_width(&text[at..]), y, 1);
}

/// How the PC is doing. He sweats along when it works hard or gets hot.
pub fn pc(f: &mut Frame, t: i64, d: &Pc, dress: Crowd) {
    let busy = d.cpu.max(d.gpu.unwrap_or(0)) >= 90 || d.cpu_temp.max(d.gpu_temp).unwrap_or(0) >= 85;
    small_face(f, if busy { Scene::Sad } else if d.fps.is_some() { Scene::Happy } else { Scene::Calm }, t, None, dress);
    if busy {
        for (x, o) in [(0, 0.0), (38, 0.5)] { f.art(SWEAT, x, 20 + round((t as f64 / 1500.0 + o) % 1.0 * 26.0)) }
    }
    f.text(b"PC", PX, 5, 1);
    if d.fps.is_some() { number(f, d.fps, b" fps", PX + PW, 5) }
    for ((name, part, temp), y) in [(b"CPU", Some(d.cpu), d.cpu_temp), (b"GPU", d.gpu, d.gpu_temp), (b"RAM", Some(d.memory), None)].into_iter().zip([18, 34, 50]) {
        f.text(name, PX, y, 1);
        number(f, part, b"%", PX + PW, y);
        if temp.is_some() { number(f, temp, &[DEGREE], PX + 45, y) }
        f.rect(PX, y + 9, PW, 4, true);
        f.rect(PX + 1, y + 10, PW - 2, 2, false);
        if let Some(n) = part.filter(|n| *n > 0) { f.rect(PX + 1, y + 10, round((PW - 2) as f64 * n as f64 / 100.0).max(1), 2, true) }
    }
}

/// Something wants your attention. He holds up a sign with the app's name, and no more than that.
pub fn notice(f: &mut Frame, t: i64, name: &[u8]) {
    let say = if name.is_empty() { b"Hello" } else { name };
    let (up, seen) = (round(26.0 * (1.0 - ease(t as f64 / 350.0))), t > 1500 && t % 4000 > 1500);
    let wear = Mood { h: 20, pupil: (12, 14), blush: false, ..mood(Scene::Calm) };
    face(f, Scene::Calm, t, wear, Pose { dy: -5, gap: 22, outfit: true, mouth: false, look: Some((0, if seen { 2 } else { -2 })), ..FULL });
    if t / 300 % 2 == 0 && t < 2400 {
        for x in [2, 122] { f.round(x, 3, 3, 8, 1, true); f.rect(x, 13, 3, 3, true) }
    }
    f.round(14, 42 + up, 100, 21, 3, false);
    f.round(15, 43 + up, 98, 20, 3, true);
    f.round(16, 44 + up, 96, 18, 2, false);
    if up == 0 {
        let width = text_width(say);
        if width * 2 <= 84 { f.text(say, 64 - width, 46, 2) } else { ticker(f, &[say], t, 22, 84, 49, true) }
    }
    for x in [9, 108] { paw(f, x, 47 + up, 11, 11) }
}

pub fn screen(f: &mut Frame, scene: Scene, t: i64, d: &Info, dress: Crowd) {
    match scene {
        Scene::Clock => {
            small_face(f, Scene::Calm, t, None, dress);
            f.text(d.date, PX, 5, 1);
            big_time(f, d.time, t % 1000 < 600);
            if !d.temp.is_empty() {
                f.text(d.temp, PX, 54, 1);
                let x = PX + text_width(d.temp) + 1;
                f.text(&[DEGREE, b' '], x, 54, 1);
                f.text(d.sky.name(), x + 8, 54, 1);
            }
        }
        Scene::Weather => {
            let shiver = if d.sky == Sky::Snow && t % 1800 < 500 { (t / 60 % 2) as i32 } else { 0 };
            let name = match d.sky { Sky::Sun => Scene::Happy, Sky::Storm => Scene::Surprised, _ => Scene::Calm };
            small_face(f, name, t, Some((shiver, if d.sky == Sky::Rain { -1 } else { 0 })), dress);
            f.text(b"Outside", PX, 5, 1);
            let minus = d.temp.first() == Some(&b'-');
            let n = if minus { &d.temp[1..] } else { d.temp };
            if n.len() < 3 { sky(f, d.sky, PX, 20, t) }
            let mut x = PX + PW - 2 - n.len() as i32 * 18 - if n.len() < 2 { 10 } else { 0 };
            if minus { f.rect(x - if n.first() == Some(&b'1') { 5 } else { 7 }, 32, 5, 3, true) }
            for &c in n {
                digit(f, c, x, 20);
                x += 18;
            }
            f.art(&[".##.", "#..#", "#..#", ".##."], x - 2, 20);
            f.text(d.sky.name(), PX, 54, 1);
        }
        Scene::Focus => {
            let rest = d.round == b"Break";
            small_face(f, if rest { Scene::Happy } else { Scene::Focused }, t, None, dress);
            f.text(if rest { d.round } else { b"Focus" }, PX, 5, 1);
            if !rest { f.text(d.round, PX + PW - text_width(d.round), 5, 1) }
            big_time(f, d.left, true);
            f.round(PX, 54, PW, 7, 3, true);
            f.round(PX + 1, 55, PW - 2, 5, 2, false);
            f.round(PX + 2, 56, round((PW - 4) as f64 * d.done as f64 / 100.0).max(3), 3, 1, true);
        }
        Scene::Alone => { // no PC to be found
            small_face(f, Scene::Asleep, t, None, Crowd::NOBODY);
            for o in [0.0, 0.5] {
                let p = (t as f64 / 3600.0 + o) % 1.0;
                if p < 0.8 { f.text(b"z", 29 + round(p * 10.0), 8 - round(p * 15.0), 1) }
            }
            let lines: [&[u8]; 5] = [b"No pc found.", b"Connect Grodd", b"to a pc with", b"the \"Grodd\"", b"app."];
            for (line, y) in lines.iter().zip([5, 21, 32, 43, 54]) { f.text(line, PX, y, 1) }
        }
        _ => {
            small_face(f, Scene::Happy, t, None, dress);
            f.text(b"Hey!", PX, 5, 1);
            bubble(f);
            let lines = wrap(d.note);
            let y0 = round(38.0 - (lines.len().min(3) as f64 * 10.0 - 3.0) / 2.0);
            let mut left = t / 55; // types itself in
            for (line, i) in lines.iter().take(3).zip(0..) {
                f.text(first(line, left), PX + 7, y0 + i * 11 - 1, 1);
                left -= line.len() as i64;
            }
        }
    }
}
