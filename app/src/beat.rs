//! Finds the beat in music: how fast it is, and when the next one comes.
use std::collections::VecDeque;

pub const RATE: u32 = 44_100;
/// Everything is measured in steps of 10 ms.
const STEP: usize = RATE as usize / 100;
const KEPT: usize = 800;
const NEEDED: usize = 350;
/// From 166 down to 60 beats a minute.
const FASTEST: f32 = 36.0;
const SLOWEST: f32 = 100.0;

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
    beat: Option<Beat>,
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
            if self.filled == STEP { self.step() }
        }
    }

    fn step(&mut self) {
        let mut start = 0.0;
        for (i, weight) in [2.0, 0.6, 0.6].into_iter().enumerate() {
            let power = self.sums[i];
            // Compared with how loud it usually is, so the volume does not matter.
            self.usual[i] = if self.steps == 0 { power } else { self.usual[i] + 0.005 * (power - self.usual[i]) };
            let level = (1.0 + 10.0 * power / (self.usual[i] + 1e-12)).ln();
            if self.steps > 0 { start += weight * (level - self.before[i]).max(0.0) }
            self.before[i] = level;
        }
        (self.sums, self.filled) = ([0.0; 3], 0);
        self.steps += 1;
        self.starts.push_back(start);
        if self.starts.len() > KEPT { self.starts.pop_front(); }
    }

    /// The beat right now, or None when there is no steady one.
    pub fn beat(&mut self) -> Option<Beat> {
        self.beat = self.find();
        self.beat
    }

    fn find(&self) -> Option<Beat> {
        let n = self.starts.len();
        if n < NEEDED { return None }
        let raw: Vec<f32> = self.starts.iter().copied().collect();
        let mean = raw.iter().sum::<f32>() / n as f32;
        // Smoothed a little, so a drummer may be a few milliseconds off.
        let x: Vec<f32> = (0..n).map(|i| (raw[i.saturating_sub(1)] + 2.0 * raw[i] + raw[(i + 1).min(n - 1)]) / 4.0 - mean).collect();
        let alike: Vec<f32> = (0..=(SLOWEST as usize * 4 + 1).min(n / 2 + 100))
            .map(|lag| (lag..n).map(|i| x[i] * x[i - lag]).sum::<f32>() / (n - lag) as f32).collect();
        if alike[0] <= 1e-6 { return None }
        let at = |v: &[f32], p: f32| {
            let i = p as usize;
            if i + 1 >= v.len() { 0.0 } else { v[i] + (v[i + 1] - v[i]) * (p - i as f32) }
        };
        // How well the music repeats after this long, and after twice, three and four times that.
        let repeats = |p: f32| {
            let (mut sum, mut count) = (0.0, 0.0);
            for k in 1..=4 {
                if p * k as f32 + 1.0 < alike.len() as f32 { sum += at(&alike, p * k as f32); count += 1.0 }
            }
            sum / count / alike[0]
        };
        // Of a beat, half of it and twice it, people nod to the one nearest 105 a minute.
        let score = |p: f32| {
            let far = (p / 57.0).log2() / 0.5;
            let known = self.beat.is_some_and(|b| (b.period as f32 / p - 1.0).abs() < 0.03);
            repeats(p) * (-0.5 * far * far).exp() * if known { 1.2 } else { 1.0 }
        };
        let best = |from: f32, to: f32, step: f32| {
            (0..=((to - from) / step) as usize).map(|i| from + i as f32 * step).max_by(|a, b| score(*a).total_cmp(&score(*b)))
        };
        let rough = best(FASTEST, SLOWEST, 0.25)?;
        if repeats(rough) < 0.12 { return None }

        // Where the beats fall, with the speed fine-tuned along the way.
        let fall = |p: f32, back: f32| {
            let (mut sum, mut weight, mut i) = (0.0, 1.0, n as f32 - 1.0 - back);
            while i >= 0.0 { sum += weight * at(&x, i); weight *= 0.93; i -= p }
            sum
        };
        let mut found = (f32::MIN, rough, 0.0);
        for i in -8..=8 {
            let p = rough + i as f32 * 0.08;
            for back in 0..(p * 2.0) as usize {
                let back = back as f32 / 2.0;
                let sum = fall(p, back);
                if sum > found.0 { found = (sum, p, back) }
            }
        }
        let (sum, period, back) = found;
        let last = (self.steps - 1) as f64;
        let mut new = Beat { at: last - back as f64 + 0.5, period: period as f64 };
        if let Some(old) = self.beat.filter(|b| (b.period / new.period - 1.0).abs() < 0.03) {
            // Small corrections come gently. A jump to another place needs a good reason.
            let next = old.at + ((last - old.at) / old.period).floor() * old.period;
            let mut off = new.at - next;
            off -= (off / new.period).round() * new.period;
            if off.abs() < 0.15 * new.period {
                new = Beat { at: next + 0.4 * off, period: old.period + 0.4 * (new.period - old.period) };
            } else if sum < 1.15 * fall(period, (last + 0.5 - next).rem_euclid(new.period) as f32) {
                new.at = next;
            }
        }
        Some(new)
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
                let Some(b) = t.beat() else { assert!(i < 8, "{bpm}: nothing after {i} halves"); continue };
                if i < 14 { continue }
                assert!((6000.0 / b.period - bpm as f64).abs() < 1.0, "{bpm} was heard as {}", 6000.0 / b.period);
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
        for (bpm, seconds) in [(124.0, 12.0), (92.0, 14.0)] {
            for part in song(bpm, 0.2, seconds, 0.6).chunks(RATE as usize / 2) { t.feed(part.iter().copied()); t.beat(); }
            assert!((6000.0 / t.beat().unwrap().period - bpm as f64).abs() < 1.0);
        }
    }
}
