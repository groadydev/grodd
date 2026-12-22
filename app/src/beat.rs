//! Finds the beat in music: how fast it is, and when the next one comes.
//!
//! It settles on one speed for a song and stays with it, as somebody nodding along
//! would. Half and double the speed are the same beat, so the one that is comfortable
//! to nod to is used, and breaks and fills do not change it.
use std::collections::VecDeque;

pub const RATE: u32 = 44_100;
/// Everything is measured in steps of 10 ms.
const STEP: usize = RATE as usize / 100;
const KEPT: usize = 1200;
const FIRST_LOOK: usize = 300;
/// How long it listens before it settles on a beat.
const LISTEN: u64 = 1000;
/// The steps between two nods: 130 down to 65 a minute. Any speed fits in here once,
/// after halving or doubling it.
const FASTEST: f32 = 46.0;
const SLOWEST: f32 = 92.0;
/// Speeds are compared this finely.
const FINE: f32 = 0.25;
const SPEEDS: usize = ((SLOWEST - FASTEST) / FINE) as usize;
fn speed(i: usize) -> f32 { FASTEST + i as f32 * FINE }

/// A beat, in steps since the start, and the steps between beats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat { pub at: f64, pub period: f64 }

#[derive(Default)]
pub struct Tracker {
    filters: [f32; 3],
    sums: [f32; 3],
    filled: usize,
    usual: [f32; 3],
    before: [f32; 3],
    /// How much louder each step was than the one before it: where notes start.
    starts: VecDeque<f32>,
    pub steps: u64,
    /// What it nods to, once it is sure, and the step at which it settled on it.
    beat: Option<Beat>,
    since: u64,
    /// What it was the last time.
    hint: Option<Beat>,
    /// How much speaks for each speed, over the last while.
    votes: Vec<f32>,
    /// The step it last looked, and since when another speed or place seemed better.
    looked: u64,
    speed: Option<(f32, u64)>,
    place: Option<(f64, u64)>,
}

/// The same speed, or half or twice of it, within the comfortable range.
fn comfortable(mut period: f64) -> f64 {
    while period < FASTEST as f64 * 0.97 { period *= 2.0 }
    while period > SLOWEST as f64 * 1.03 { period /= 2.0 }
    period
}

/// How far a is after the nearest b, for things that repeat.
fn apart(a: f64, b: f64, period: f64) -> f64 {
    let off = a - b;
    off - (off / period).round() * period
}

/// The value between two steps.
fn at(v: &[f32], p: f32) -> f32 {
    let i = p as usize;
    if i + 1 >= v.len() { 0.0 } else { v[i] + (v[i + 1] - v[i]) * (p - i as f32) }
}

impl Tracker {
    pub fn feed(&mut self, sound: impl Iterator<Item = f32>) {
        for x in sound {
            // Bass, middle and treble. A kick drum counts the most.
            self.filters[0] += 0.02 * (x - self.filters[0]);
            self.filters[1] += 0.02 * (self.filters[0] - self.filters[1]);
            self.filters[2] += 0.3 * (x - self.filters[2]);
            let bands = [self.filters[1], self.filters[2] - self.filters[1], x - self.filters[2]];
            for (sum, b) in self.sums.iter_mut().zip(bands) { *sum += b * b }
            self.filled += 1;
            if self.filled == STEP {
                self.step(self.sums);
                (self.sums, self.filled) = ([0.0; 3], 0);
            }
        }
    }

    fn step(&mut self, power: [f32; 3]) {
        let mut start = 0.0;
        for (i, weight) in [2.0, 0.6, 0.6].into_iter().enumerate() {
            // Compared with how loud it usually is, so the volume does not matter.
            self.usual[i] = if self.steps == 0 { power[i] } else { self.usual[i] + 0.005 * (power[i] - self.usual[i]) };
            let level = (1.0 + 10.0 * power[i] / (self.usual[i] + 1e-12)).ln();
            if self.steps > 0 { start += weight * (level - self.before[i]).max(0.0) }
            self.before[i] = level;
        }
        self.steps += 1;
        self.starts.push_back(start);
        if self.starts.len() > KEPT { self.starts.pop_front(); }
    }

    /// Starts from a beat that is already known, for a song it remembers. That one is
    /// only used if the music agrees.
    pub fn expect(&mut self, beat: Beat) {
        if self.beat.is_none() { self.hint = Some(beat) }
    }

    /// The beat right now, or None as long as it has not found one. It listens for at
    /// least ten seconds, and goes on trying until it is sure.
    pub fn beat(&mut self) -> Option<Beat> {
        let since = self.steps - self.looked;
        if self.starts.len() < FIRST_LOOK || since < 20 { return self.beat }
        self.looked = self.steps;
        let last = (self.steps - 1) as f64;
        if let Some(b) = &mut self.beat { b.at += ((last - b.at) / b.period).floor() * b.period }

        let heard = Heard::new(&self.starts);
        // Nothing to go by, as in a quiet part. Then it just keeps going.
        let Some(alike) = heard.alike() else { return self.beat };
        let fade = 0.5f32.powf(since as f32 / 400.0);
        self.votes.resize(SPEEDS, 0.0);
        for (i, v) in self.votes.iter_mut().enumerate() { *v = *v * fade + repeats(&alike, speed(i)).max(0.0) * (1.0 - fade) }
        let best = (0..SPEEDS).max_by(|a, b| self.votes[*a].total_cmp(&self.votes[*b])).unwrap_or(0);
        let new = speed(best);
        let clear = repeats(&alike, new);
        let strong = clear > 0.12;

        let Some(old) = self.beat else {
            // A soft beat counts too, if it is the same speed that keeps coming up.
            let since = self.speed.filter(|s| (s.0 / new - 1.0).abs() < 0.03).map_or(self.steps, |s| s.1);
            self.speed = Some((new, since));
            let same = clear > 0.04 && self.steps - since >= 600;
            if self.steps < LISTEN || !(strong || same) { return None }
            // The parts of what it heard have to point to the same beat. After a long
            // while most of them will do.
            let (sum, period, back) = heard.search(new, 1.0);
            let found = Beat { at: last - back as f64 + 0.5, period: period as f64 };
            let agree = heard.agree(period, back);
            if agree < if self.steps < LISTEN * 2 { 0.75 } else { 0.5 } { return None }
            // What it remembers says which of two equally good places it is.
            let hint = self.hint.filter(|h| (h.period / found.period - 1.0).abs() < 0.03).map(|h| {
                let off = apart(h.at, found.at, found.period);
                (off, heard.near(period, (back as f64 - off).rem_euclid(found.period) as f32))
            });
            self.beat = Some(match hint {
                Some((off, there)) if off.abs() > 0.12 * found.period && there > 0.85 * sum => Beat { at: found.at + off, ..found },
                _ => found,
            });
            (self.hint, self.speed, self.place, self.since) = (None, None, None, self.steps);
            return self.beat;
        };

        // Another speed has to be clearly better, and stay so for a while. Shortly after
        // it settled it is quicker to change its mind.
        let fresh = self.steps - self.since < LISTEN;
        let (better, wait) = if fresh { (1.2, 400) } else { (1.35, 800) };
        let near = (0..SPEEDS).filter(|i| (speed(*i) as f64 / old.period - 1.0).abs() < 0.03).map(|i| self.votes[i]).fold(0.0, f32::max);
        if strong && (new as f64 / comfortable(old.period) - 1.0).abs() > 0.04 && self.votes[best] > better * near {
            let since = self.speed.filter(|s| (s.0 / new - 1.0).abs() < 0.03).map_or(self.steps, |s| s.1);
            self.speed = Some((new, since));
            if self.steps - since >= wait {
                let (_, period, back) = heard.search(new, 1.0);
                (self.speed, self.place, self.since) = (None, None, self.steps);
                self.beat = Some(Beat { at: last - back as f64 + 0.5, period: period as f64 });
                return self.beat;
            }
        } else { self.speed = None }

        let (sum, period, back) = heard.search(old.period as f32, 0.6);
        if sum <= 0.0 { return self.beat }
        let found = last - back as f64 + 0.5;
        let off = apart(found, old.at, old.period);
        if off.abs() < 0.12 * old.period {
            // Small corrections come gently, so a nod is never cut short.
            self.beat = Some(Beat { at: old.at + 0.15 * off, period: old.period + 0.1 * (period as f64 - old.period) });
            self.place = None;
        } else if sum < better * heard.near(old.period as f32, (last + 0.5 - old.at).rem_euclid(old.period) as f32) {
            self.place = None;
        } else {
            // Somewhere else, such as between the beats: only if it is clearly better for a while.
            let since = self.place.filter(|p| apart(found, p.0, old.period).abs() < 0.1 * old.period).map_or(self.steps, |p| p.1);
            self.place = Some((found, since));
            if self.steps - since >= wait * 5 / 8 { (self.beat, self.place) = (Some(Beat { at: found, period: old.period }), None) }
        }
        self.beat
    }
}

/// What it heard lately, to look for a beat in.
struct Heard { x: Vec<f32> }

/// How well the music repeats after this long, and after more of the same. Most music
/// also has something halfway.
fn repeats(alike: &[f32], p: f32) -> f32 {
    let (mut sum, mut count) = (0.4 * at(alike, p / 2.0), 0.4);
    for k in 1..=4 {
        if p * k as f32 + 1.0 < alike.len() as f32 { sum += at(alike, p * k as f32); count += 1.0 }
    }
    sum / count / alike[0]
}

impl Heard {
    /// Smoothed a little, so a drummer may be a few milliseconds off.
    fn new(starts: &VecDeque<f32>) -> Heard {
        let raw: Vec<f32> = starts.iter().copied().collect();
        let (n, mean) = (raw.len(), raw.iter().sum::<f32>() / raw.len() as f32);
        Heard { x: (0..n).map(|i| (raw[i.saturating_sub(1)] + 2.0 * raw[i] + raw[(i + 1).min(n - 1)]) / 4.0 - mean).collect() }
    }

    /// How much the music is like itself this many steps earlier.
    fn alike(&self) -> Option<Vec<f32>> {
        let (x, n) = (&self.x, self.x.len());
        let out: Vec<f32> = (0..=(SLOWEST as usize * 4 + 8).min(n * 2 / 3))
            .map(|lag| (lag..n).map(|i| x[i] * x[i - lag]).sum::<f32>() / (n - lag) as f32).collect();
        (out[0] > 1e-6).then_some(out)
    }

    /// How much starts on beats this far apart, the last of them `back` steps ago.
    /// What came later counts more.
    fn fall(&self, p: f32, back: f32) -> f32 {
        let (mut sum, mut weight, mut i) = (0.0, 1.0, self.x.len() as f32 - 1.0 - back);
        while i >= 0.0 { sum += weight * at(&self.x, i); weight *= 0.93; i -= p }
        sum
    }
    fn near(&self, p: f32, back: f32) -> f32 {
        (-3..=3).map(|d| self.fall(p, (back + d as f32).rem_euclid(p))).fold(f32::MIN, f32::max)
    }

    /// Where the beats fall best, with the speed fine-tuned along the way.
    fn search(&self, p: f32, wide: f32) -> (f32, f32, f32) {
        (-6..=6).map(|i| p * (1.0 + i as f32 * 0.0025 * wide))
            .flat_map(|p| (0..(p * 2.0) as usize).map(move |b| (p, b as f32 / 2.0)))
            .map(|(p, b)| (self.fall(p, b), p, b))
            .max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, p, 0.0))
    }

    /// How many of its parts, of some three seconds each, have their hits on these beats too.
    fn agree(&self, p: f32, back: f32) -> f32 {
        let (n, beats) = (self.x.len() as f32, (300.0 / p).round());
        let (mut good, mut all) = (0.0, 0.0);
        let mut end = n - 1.0 - back + p * 0.3;
        while end - beats * p >= 0.0 {
            let sum = |shift: f32| (0..beats as i32).map(|k| (-2..=2).map(|d| at(&self.x, (end - p * 0.3 - k as f32 * p + shift + d as f32).max(0.0))).fold(f32::MIN, f32::max)).sum::<f32>();
            // Compared with places between the beats.
            let here = sum(0.0);
            let others = [0.25, 0.5, 0.75].map(|s| sum(-s * p)).into_iter().fold(f32::MIN, f32::max);
            all += 1.0;
            if here > 0.0 && here >= others { good += 1.0 }
            end -= (beats / 2.0).ceil() * p;
        }
        if all < 3.0 { 0.0 } else { good / all }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    /// Pretend music: kick, snare, hi-hats between the beats, a bass line and some noise.
    pub fn song(bpm: f32, first: f32, seconds: f32, loud: f32) -> Vec<f32> {
        let mut noise = 12345u32;
        (0..(seconds * RATE as f32) as usize).map(|i| {
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let hiss = noise as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let t = i as f32 / RATE as f32 - first;
            let beats = t * bpm / 60.0;
            let since = |every: f32, offset: f32| (beats - offset).rem_euclid(every) * 60.0 / bpm;
            let kick = (2.0 * PI * 55.0 * since(1.0, 0.0)).sin() * (-since(1.0, 0.0) * 18.0).exp();
            let snare = hiss * (-since(2.0, 1.0) * 25.0).exp() * 0.5;
            let hat = hiss * (-since(1.0, 0.5) * 60.0).exp() * 0.35;
            let bass = (2.0 * PI * [82.0, 98.0, 73.0, 110.0][(beats / 4.0).max(0.0) as usize % 4] * t).sin() * 0.25;
            loud * (kick + snare + hat + bass + hiss * 0.03)
        }).collect()
    }

    #[test]
    fn follows_the_beat() {
        for (bpm, first, loud) in [(72.0, 0.1, 1.0), (90.0, 0.3, 0.5), (100.0, 0.05, 0.01), (118.0, 0.2, 1.0), (128.0, 0.33, 0.2), (140.0, 0.0, 1.0)] {
            let mut t = Tracker::default();
            let mut worst = 0f64;
            for (i, part) in song(bpm, first, 20.0, loud).chunks(RATE as usize / 2).enumerate() {
                t.feed(part.iter().copied());
                let Some(b) = t.beat() else { assert!(i < 24, "{bpm}: nothing after {i} halves"); continue };
                assert!(i >= 18, "{bpm}: it did not listen long enough");
                let nods = if bpm > 131.0 { bpm / 2.0 } else { bpm };
                assert!((6000.0 / b.period - nods as f64).abs() < 1.0, "{bpm} was heard as {}", 6000.0 / b.period);
                let beats = (b.at / 100.0 - first as f64) * bpm as f64 / 60.0;
                worst = worst.max((beats - beats.round()).abs() * 60_000.0 / bpm as f64);
            }
            assert!(worst < 35.0, "{bpm}: {worst} ms off");
        }
    }

    #[test]
    fn hears_no_beat_where_there_is_none() {
        let mut t = Tracker::default();
        t.feed(std::iter::repeat_n(0.0, RATE as usize * 8));
        assert!(t.beat().is_none(), "silence");
        let mut t = Tracker::default();
        t.feed((0..RATE as usize * 8).map(|i| (i as f32 * 0.05).sin()));
        assert!(t.beat().is_none(), "one long note");
        let (mut t, mut noise) = (Tracker::default(), 1u32);
        t.feed((0..RATE as usize * 8).map(|_| { noise = noise.wrapping_mul(1664525).wrapping_add(1013904223); noise as f32 / u32::MAX as f32 - 0.5 }));
        assert!(t.beat().is_none(), "noise");
    }

    #[test]
    fn keeps_up_when_the_song_changes() {
        let mut t = Tracker::default();
        for (bpm, seconds) in [(124.0, 12.0), (92.0, 26.0)] {
            for part in song(bpm, 0.2, seconds, 0.6).chunks(RATE as usize / 2) { t.feed(part.iter().copied()); t.beat(); }
            assert!((6000.0 / t.beat().unwrap().period - bpm as f64).abs() < 1.0);
        }
    }

    #[test]
    fn stays_with_a_song() {
        // Drums that drop out for a while, a part at half time, and one with hits between the beats.
        let (bpm, first) = (96.0, 0.2);
        let (full, busy, slow) = (song(bpm, first, 60.0, 0.5), song(bpm * 2.0, first, 60.0, 0.5), song(bpm / 2.0, first, 60.0, 0.5));
        let mut t = Tracker::default();
        let mut found: Option<Beat> = None;
        for half in 0..120 {
            let part = half * RATE as usize / 2..(half + 1) * RATE as usize / 2;
            t.feed(part.map(|i| match half / 2 {
                15..23 => (i as f32 * 0.03).sin() * 0.1 + (i as f32 * 0.041).sin() * 0.1,
                28..38 => busy[i],
                43..53 => slow[i],
                _ => full[i],
            }));
            let Some(b) = t.beat() else { assert!(found.is_none() && half < 24, "lost it after {half} halves"); continue };
            found = Some(b);
            assert!((6000.0 / b.period - bpm as f64).abs() < 1.5, "{half}: {}", 6000.0 / b.period);
            if half > 14 {
                let off = apart(b.at / 100.0, first as f64, 60.0 / bpm as f64);
                assert!(off.abs() < 0.05, "{half}: {off}");
            }
        }
    }

    #[test]
    fn starts_from_what_it_knows() {
        let mut t = Tracker::default();
        t.expect(Beat { at: 20.0, period: 60.0 });
        for (half, part) in song(100.0, 0.2, 18.0, 0.5).chunks(RATE as usize / 2).enumerate() {
            t.feed(part.iter().copied());
            let Some(b) = t.beat() else { assert!(half < 24); continue };
            assert!((b.period - 60.0).abs() < 0.5 && apart(b.at, 20.0, 60.0).abs() < 4.0, "{b:?}");
        }
    }

    /// Compares versions on measurements of real songs: how often the speed changes.
    #[test]
    #[ignore]
    fn real() {
        let Ok(file) = std::env::var("REAL") else { return };
        let v: Vec<f32> = std::fs::read(file).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let (mut t, mut was, mut none) = (Tracker::default(), None::<Beat>, 0);
        for (i, p) in v.chunks_exact(3).enumerate() {
            t.step([p[0], p[1], p[2]]);
            if i % 40 != 0 { continue }
            let b = t.beat();
            if let (Some(a), Some(b)) = (was, b) {
                let moved = b.at - a.at - ((b.at - a.at) / b.period).round() * b.period;
                if (a.period / b.period - 1.0).abs() > 0.04 { println!("{:.1} s: {:.1} -> {:.1}", i as f32 / 100.0, 6000.0 / a.period, 6000.0 / b.period) }
                else if moved.abs() > 6.0 { println!("{:.1} s: moved {:.0} ms", i as f32 / 100.0, moved * 10.0) }
            } else if was.is_some() != b.is_some() { println!("{:.1} s: {:?}", i as f32 / 100.0, b.map(|b| 6000.0 / b.period)) }
            none += b.is_none() as u32;
            was = b;
        }
        // How much louder the hits are at the nods than elsewhere, and where they are the loudest.
        let (mut t, mut all, mut line) = (Tracker::default(), Vec::new(), String::new());
        for p in v.chunks_exact(3) { t.step([p[0], p[1], p[2]]); all.push(*t.starts.back().unwrap()) }
        t = Tracker::default();
        for (i, p) in v.chunks_exact(3).enumerate() {
            t.step([p[0], p[1], p[2]]);
            if i % 40 == 0 { t.beat(); }
            let (Some(b), true) = (t.beat, i % 1500 == 1499) else { continue };
            let mean = all[i - 1499..=i].iter().sum::<f32>() / 1500.0;
            let fold = |d: f64| { let (mut s, mut c, mut x) = (0.0, 0.0, b.at + d); while x > (i - 1490) as f64 { if x < i as f64 { s += at(&all, x as f32); c += 1.0 } x -= b.period } s / c / mean };
            let top = (0..b.period as i32).max_by(|a, c| fold(*a as f64).total_cmp(&fold(*c as f64))).unwrap() as f64;
            line += &format!("{:.0} s: {:.0} bpm x{:.1} (loudest x{:.1} at {:+.0}%)\n", i as f32 / 100.0, 6000.0 / b.period, (-3..=3).map(|d| fold(d as f64)).fold(0.0, f32::max), fold(top), apart(top, 0.0, b.period) / b.period * 100.0);
        }
        print!("{line}");
        println!("{} s, without a beat {:.0} s, at the end {:?}", v.len() / 300, none as f32 * 0.4, was.map(|b| 6000.0 / b.period));
    }

    #[test]
    fn a_wrong_memory_does_not_last() {
        let mut t = Tracker::default();
        t.expect(Beat { at: 50.0, period: 60.0 }); // half a beat off
        t.feed(song(100.0, 0.2, 15.0, 0.5).into_iter());
        let b = t.beat().unwrap();
        assert!(apart(b.at, 20.0, 60.0).abs() < 4.0, "{b:?}");
        let mut t = Tracker::default();
        t.expect(Beat { at: 20.0, period: 80.0 });
        t.feed(song(100.0, 0.2, 15.0, 0.5).into_iter());
        assert!((t.beat().unwrap().period - 60.0).abs() < 0.5);
    }

    #[test]
    fn a_strange_start_does_not_fool_it() {
        // Six seconds of hits at another speed before the song gets going.
        let (intro, main) = (song(131.0, 0.0, 6.0, 0.4), song(97.0, 0.2, 40.0, 0.5));
        let mut t = Tracker::default();
        t.feed(intro.into_iter());
        for (half, part) in main.chunks(RATE as usize / 2).enumerate() {
            t.feed(part.iter().copied());
            let b = t.beat();
            if half > 36 { assert!((6000.0 / b.unwrap().period - 97.0).abs() < 1.0, "{half}: {b:?}") }
        }
    }

    #[test]
    fn random_hits_are_no_beat() {
        // Like talking or a film: a hit now and then, at no particular time.
        let (mut nodding, mut all) = (0, 0);
        for seed in 1..=12u32 {
            let (mut t, mut r) = (Tracker::default(), seed.wrapping_mul(0x9E37_79B9));
            let mut next = 0;
            for i in 0..4000 {
                r ^= r << 13; r ^= r >> 17; r ^= r << 5;
                if i == next { next = i + 12 + r as usize % 90 }
                t.step(if next - i > 9 && i + 3 > next { [1.0; 3] } else { [0.01 + (r >> 20) as f32 * 1e-6; 3] });
                if i % 40 == 0 { all += 1; if t.beat().is_some() { nodding += 1 } }
            }
        }
        println!("nodding {nodding} of {all}");
        assert!(nodding * 3 < all, "nodding {nodding} of {all}");
    }
}
