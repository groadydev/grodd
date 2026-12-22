//! Finds the beat in music: how fast it is, and when the next one comes.
//!
//! It settles on one speed for a song and stays with it, as somebody nodding along
//! would. Half and double the speed are the same beat, so the one that is comfortable
//! to nod to is used, and breaks and fills do not change it.
use std::collections::VecDeque;

pub const RATE: u32 = 44_100;
/// Everything is measured in steps of 10 ms.
const STEP: usize = RATE as usize / 100;
const KEPT: usize = 1000;
const NEEDED: usize = 350;
/// The steps between two nods: 130 down to 65 a minute. Any speed fits in here once,
/// after halving or doubling it.
const FASTEST: f32 = 46.0;
const SLOWEST: f32 = 92.0;
/// Speeds are compared this finely.
const FINE: f32 = 0.25;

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
    /// What it nods to, once it is sure.
    beat: Option<Beat>,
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

    /// Starts from a beat that is already known, for a song it remembers.
    pub fn expect(&mut self, beat: Beat) {
        if self.beat.is_none() { self.beat = Some(beat) }
    }

    /// The beat right now, or None as long as it has not found one.
    pub fn beat(&mut self) -> Option<Beat> {
        let n = self.starts.len();
        if n < NEEDED { return None }
        let since = self.steps - self.looked;
        if since < 20 { return self.beat }
        self.looked = self.steps;
        let last = (self.steps - 1) as f64;
        if let Some(b) = &mut self.beat { b.at += ((last - b.at) / b.period).floor() * b.period }

        // Smoothed a little, so a drummer may be a few milliseconds off.
        let raw: Vec<f32> = self.starts.iter().copied().collect();
        let mean = raw.iter().sum::<f32>() / n as f32;
        let x: Vec<f32> = (0..n).map(|i| (raw[i.saturating_sub(1)] + 2.0 * raw[i] + raw[(i + 1).min(n - 1)]) / 4.0 - mean).collect();
        let alike: Vec<f32> = (0..=(SLOWEST as usize * 4 + 8).min(n * 2 / 3))
            .map(|lag| (lag..n).map(|i| x[i] * x[i - lag]).sum::<f32>() / (n - lag) as f32).collect();
        // Nothing to go by, as in a quiet part. Then it just keeps going.
        if alike[0] <= 1e-6 { return self.beat }

        // How well the music repeats after this long, and after more of the same. Most
        // music also has something halfway.
        let repeats = |p: f32| {
            let (mut sum, mut count) = (0.4 * at(&alike, p / 2.0), 0.4);
            for k in 1..=4 {
                if p * k as f32 + 1.0 < alike.len() as f32 { sum += at(&alike, p * k as f32); count += 1.0 }
            }
            sum / count / alike[0]
        };
        let speeds = ((SLOWEST - FASTEST) / FINE) as usize;
        let of = |i: usize| FASTEST + i as f32 * FINE;
        let fade = 0.5f32.powf(since as f32 / 400.0);
        self.votes.resize(speeds, 0.0);
        for (i, v) in self.votes.iter_mut().enumerate() { *v = *v * fade + repeats(of(i)).max(0.0) * (1.0 - fade) }
        let best = (0..speeds).max_by(|a, b| self.votes[*a].total_cmp(&self.votes[*b])).unwrap_or(0);
        let near = |p: f64| (0..speeds).filter(|i| (of(*i) as f64 / comfortable(p) - 1.0).abs() < 0.03).map(|i| self.votes[i]).fold(0.0, f32::max);

        // Another speed has to be clearly better, and stay so for a while.
        let new = of(best);
        let strong = repeats(new) > 0.12;
        let wait = match self.beat {
            None => strong.then_some(100),
            Some(b) => (strong && (new as f64 / comfortable(b.period) - 1.0).abs() > 0.04 && self.votes[best] > 1.35 * near(b.period)).then_some(800),
        };
        self.speed = wait.map(|_| self.speed.filter(|s| (s.0 / new - 1.0).abs() < 0.03).map_or((new, self.steps), |s| (new, s.1)));
        let settled = self.speed.zip(wait).is_some_and(|(s, wait)| self.steps - s.1 >= wait);
        let from = if settled { new as f64 } else { self.beat?.period };

        // Where the beats fall, with the speed fine-tuned along the way.
        let fall = |p: f32, back: f32| {
            let (mut sum, mut weight, mut i) = (0.0, 1.0, n as f32 - 1.0 - back);
            while i >= 0.0 { sum += weight * at(&x, i); weight *= 0.93; i -= p }
            sum
        };
        let search = |p: f32| (0..(p * 2.0) as usize).map(|b| b as f32 / 2.0).map(|b| (fall(p, b), p, b)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, p, 0.0));
        let (sum, period, back) = (-6..=6).map(|i| search(from as f32 * (1.0 + i as f32 * 0.0015))).max_by(|a, b| a.0.total_cmp(&b.0))?;
        let found = last - back as f64 + 0.5;
        if settled {
            (self.speed, self.place) = (None, None);
            self.beat = Some(Beat { at: found, period: period as f64 });
            return self.beat;
        }
        let old = self.beat?;
        if sum <= 0.0 { return self.beat }
        let off = apart(found, old.at, old.period);
        if off.abs() < 0.12 * old.period {
            // Small corrections come gently, so a nod is never cut short.
            self.beat = Some(Beat { at: old.at + 0.15 * off, period: old.period + 0.1 * (period as f64 - old.period) });
            self.place = None;
        } else {
            // Somewhere else, such as between the beats: only if it is clearly better for a while.
            let here = (-3..=3).map(|d| fall(old.period as f32, (last + 0.5 - old.at + d as f64).rem_euclid(old.period) as f32)).fold(f32::MIN, f32::max);
            if sum < 1.35 * here { self.place = None; return self.beat }
            let since = self.place.filter(|p| apart(found, p.0, old.period).abs() < 0.1 * old.period).map_or(self.steps, |p| p.1);
            self.place = Some((found, since));
            if self.steps - since >= 500 { (self.beat, self.place) = (Some(Beat { at: found, period: old.period }), None) }
        }
        self.beat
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
                let Some(b) = t.beat() else { assert!(i < 12, "{bpm}: nothing after {i} halves"); continue };
                if i < 14 { continue }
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
            let Some(b) = t.beat() else { assert!(found.is_none() && half < 14, "lost it after {half} halves"); continue };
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
        for (half, part) in song(100.0, 0.2, 15.0, 0.5).chunks(RATE as usize / 2).enumerate() {
            t.feed(part.iter().copied());
            let Some(b) = t.beat() else { assert!(half < 8); continue };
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
}
