//! Remembers how fast a song is and where its beats land, so the companion is on the
//! beat right away the next time. A song is kept under a fingerprint, not its name.
use crate::windows::sha256;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap}, fs, path::PathBuf};

/// The beats are noted once in this many seconds of a song, since live drummers drift.
const PART: f64 = 10.0;
const MOST: usize = 3000;

/// A beat, and the seconds between beats. Where the beat is counted from depends on
/// the use: from the start of the song, or by the app's clock.
pub type Beat = (f64, f64);

#[derive(Clone, Default, PartialEq, Debug)]
struct Song {
    /// How it sounds: the seconds between beats, and a beat for each part.
    period: f64,
    parts: BTreeMap<u32, Beat>,
    /// The seconds between nods, once you have chosen a speed yourself.
    chosen: Option<f64>,
    /// Higher is more recent.
    used: u64,
}

#[derive(Default)]
pub struct Songs {
    file: PathBuf,
    all: HashMap<String, Song>,
    /// How far off remembered beats usually are, as a part of a beat. Some music apps
    /// are vague about where they are in a song, and then only the speed is used.
    off: f64,
    clock: u64,
    /// How many times everything was forgotten.
    emptied: u32,
    changed: bool,
}

/// The same for the same song, without saying which one it is.
pub fn fingerprint(artist: &str, title: &str, seconds: f64) -> Option<String> {
    if title.trim().is_empty() { return None }
    let text = format!("{}\n{}\n{}", artist.trim().to_lowercase(), title.trim().to_lowercase(), (seconds / 2.0).round());
    sha256(text.as_bytes()).map(|s| s[..24].into())
}

/// How far a is after the nearest b, for things that repeat.
fn apart(a: f64, b: f64, period: f64) -> f64 {
    let off = a - b;
    off - (off / period).round() * period
}

impl Songs {
    pub fn load(file: PathBuf) -> Songs {
        let saved: Value = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let period = |v: &Value| v.as_f64().filter(|p| (0.2..=3.0).contains(p));
        let mut out = Songs { file, off: saved["off"].as_f64().unwrap_or(0.0).clamp(0.0, 0.5), ..Songs::default() };
        // Up to 1.6.2 it settled too quickly, so of those only the speeds you chose are kept.
        let old = saved["version"] != 2;
        if old { out.off = 0.0 }
        for (key, s) in saved["songs"].as_object().into_iter().flatten() {
            let Some(p) = period(&s["period"]) else { continue };
            if old && s["chosen"].is_null() { continue }
            let parts = s["parts"].as_array().filter(|_| !old).into_iter().flatten().filter_map(|b| Some((b[0].as_u64()? as u32, (b[1].as_f64()?, period(&b[2])?)))).collect();
            let used = s["used"].as_u64().unwrap_or(0);
            out.clock = out.clock.max(used);
            out.all.insert(key.clone(), Song { period: p, parts, chosen: period(&s["chosen"]), used });
        }
        out
    }

    pub fn save(&mut self) {
        if !self.changed { return }
        self.changed = false;
        while self.all.len() > MOST {
            let Some(oldest) = self.all.iter().min_by_key(|(_, s)| s.used).map(|(k, _)| k.clone()) else { break };
            self.all.remove(&oldest);
        }
        let short = |v: f64| (v * 1e5).round() / 1e5;
        let songs: serde_json::Map<String, Value> = self.all.iter().map(|(key, s)| (key.clone(), json!({
            "period": short(s.period), "chosen": s.chosen.map(short), "used": s.used,
            "parts": s.parts.iter().map(|(n, b)| json!([n, short(b.0), short(b.1)])).collect::<Vec<_>>(),
        }))).collect();
        if let Some(folder) = self.file.parent() { let _ = fs::create_dir_all(folder); }
        let part = self.file.with_extension("tmp");
        if fs::write(&part, json!({"version": 2, "off": short(self.off), "songs": songs}).to_string()).is_ok() { let _ = fs::rename(part, &self.file); }
    }

    pub fn count(&self) -> usize { self.all.len() }

    pub fn forget(&mut self) {
        (self.all, self.off, self.changed) = (HashMap::new(), 0.0, false);
        self.emptied += 1;
        let _ = fs::remove_file(&self.file);
    }

    /// The beat of this song around here, counted from its start.
    fn near(&self, key: &str, at: f64) -> Option<Beat> {
        let song = self.all.get(key)?;
        let n = (at.max(0.0) / PART) as u32;
        [Some(n), n.checked_sub(1), Some(n + 1)].into_iter().flatten().find_map(|n| song.parts.get(&n)).copied()
    }

    fn learn(&mut self, key: &str, at: f64, beat: Beat) {
        self.clock += 1;
        let song = self.all.entry(key.into()).or_default();
        if song.period == 0.0 || (song.period / beat.1 - 1.0).abs() > 0.03 { song.period = beat.1 }
        // One close to here, so that small mistakes in the speed do not add up.
        let close = beat.0 + ((at - beat.0) / beat.1).round() * beat.1;
        song.parts.insert((at.max(0.0) / PART) as u32, (close, beat.1));
        (song.used, self.changed) = (self.clock, true);
    }
}

/// Follows one song from its start to its end.
#[derive(Default)]
pub struct Guide {
    key: Option<String>,
    /// How far the remembered beats were off this time, once that is known.
    shift: Option<f64>,
    /// The last beat that was heard, and how many in a row agreed on the speed.
    heard: Option<Beat>,
    steady: u32,
    /// The seconds between nods you want.
    chosen: Option<f64>,
    emptied: u32,
    given: Option<Beat>,
    /// The same before your choice of speed.
    plain: Option<Beat>,
}

impl Guide {
    pub fn new(songs: &Songs, key: Option<String>) -> Guide {
        let chosen = key.as_ref().and_then(|k| songs.all.get(k)?.chosen);
        Guide { key, chosen, emptied: songs.emptied, ..Guide::default() }
    }

    /// How fast the song is known to sound, in seconds between beats.
    #[cfg(test)]
    fn period(&self, songs: &Songs) -> Option<f64> {
        songs.all.get(self.key.as_ref()?).map(|s| s.period)
    }

    /// After a jump to another place in the song, what was heard no longer counts.
    pub fn jumped(&mut self) {
        (self.heard, self.steady, self.given, self.plain) = (None, 0, None, None);
    }

    /// Nods half or twice as often from now on, and remembers it.
    pub fn speed(&mut self, songs: &mut Songs, times: f64) {
        let Some((_, period)) = self.given else { return };
        let new = period / times;
        if !(0.22..=2.6).contains(&new) { return }
        self.chosen = Some(new);
        if let Some(song) = self.key.as_ref().and_then(|k| songs.all.get_mut(k)) { (song.chosen, songs.changed) = (Some(new), true) }
    }

    /// The beat to nod to, by the app's clock. `began` is when the song would have
    /// started, had it played from its start without a break.
    pub fn next(&mut self, songs: &mut Songs, began: Option<f64>, heard: Option<Beat>, now: f64) -> Option<Beat> {
        if self.emptied != songs.emptied { (self.emptied, self.chosen, self.shift, self.plain) = (songs.emptied, None, None, None) }
        let place = self.key.clone().zip(began);
        let known = place.as_ref().and_then(|(key, began)| songs.near(key, now - began).map(|b| (began + b.0, b.1)));
        self.steady = match (self.heard, heard) {
            (Some(a), Some(b)) if (a.1 / b.1 - 1.0).abs() < 0.03 && apart(b.0, a.0, b.1).abs() < 0.15 * b.1 => self.steady + 1,
            _ => 0,
        };
        self.heard = heard;
        if let Some(h) = heard.filter(|_| self.steady >= 4) {
            if let Some(k) = known.filter(|k| (k.1 / h.1 - 1.0).abs() < 0.03) {
                let mut off = apart(h.0, k.0, h.1);
                // Too far for an app that is vague about the place: what it remembers is wrong.
                if off.abs() > 0.25 * h.1 && self.shift.is_none_or(|s| apart(off, s, h.1).abs() > 0.25 * h.1) {
                    if let Some(song) = self.key.as_ref().and_then(|k| songs.all.get_mut(k)) { song.parts.clear() }
                    (off, self.shift) = (0.0, Some(0.0));
                }
                self.shift = Some(match self.shift {
                    Some(old) => old + 0.2 * apart(off, old, h.1),
                    None => { songs.off += 0.3 * (off.abs() / h.1 - songs.off); off }
                });
            }
            if let Some((key, began)) = &place {
                // Kept as if the app told the place as it did the first time.
                let shift = *self.shift.get_or_insert(0.0);
                songs.learn(key, now - began - shift, (h.0 - began - shift, h.1));
                if let (Some(c), Some(song)) = (self.chosen, songs.all.get_mut(key)) { song.chosen = Some(c) }
            }
        }
        let beat = heard.or_else(|| match self.shift {
            Some(shift) => known.map(|k| (k.0 + shift, k.1)),
            None => known.filter(|_| songs.off < 0.2),
        // Once it has the beat of a song, it keeps going while it listens, also when
        // it gets to a part it does not remember.
        }).or(self.plain);
        self.plain = beat;
        self.given = beat.map(|b| self.paced(b));
        self.given
    }

    /// The beat of the song as it was just given, at the speed of the song.
    pub fn known(&self) -> Option<Beat> { self.plain }

    /// The same beat at the speed you chose: every second or fourth one, or some in between.
    fn paced(&self, (at, period): Beat) -> Beat {
        let Some(chosen) = self.chosen else { return (at, period) };
        let times = (chosen / period).log2().round().clamp(-2.0, 2.0).exp2();
        let slow = period * times;
        if times <= 1.0 { return (at, slow) }
        // Keeps to the same ones as before.
        let before = self.given.map_or(at, |g| g.0);
        let best = (0..times as i32).map(|i| at + i as f64 * period)
            .min_by(|a, b| apart(*a, before, slow).abs().total_cmp(&apart(*b, before, slow).abs())).unwrap_or(at);
        (best, slow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs(name: &str) -> Songs {
        let file = std::env::temp_dir().join(format!("companion-songs-{}-{name}.json", std::process::id()));
        let _ = fs::remove_file(&file);
        Songs::load(file)
    }
    /// Plays from one place to another. The first beat of the song is at 0.2.
    fn play(s: &mut Songs, g: &mut Guide, began: f64, from: f64, to: f64, period: f64) -> Option<Beat> {
        let (mut at, mut last) = (from, None);
        while at < to {
            let now = began + at;
            let beat = began + 0.2 + ((at - 0.2) / period).floor() * period;
            last = g.next(s, Some(began), Some((beat, period)), now);
            at += 0.5;
        }
        last
    }
    fn on_beat(beat: Beat, began: f64, period: f64) -> bool {
        apart(beat.0, began + 0.2, period).abs() < 0.01 && (beat.1 / period - 1.0).abs() < 0.01
    }

    #[test]
    fn knows_a_song_the_second_time() {
        let mut s = songs("second");
        let key = fingerprint("Someone", "A song", 200.0);
        let mut g = Guide::new(&s, key.clone());
        assert_eq!(g.next(&mut s, Some(100.0), None, 101.0), None, "never heard before");
        play(&mut s, &mut g, 100.0, 0.0, 60.0, 0.5);
        s.save();
        let mut s = Songs::load(s.file.clone());
        assert_eq!((s.count(), fs::read_to_string(&s.file).unwrap().contains("song\"")), (1, false), "no names in the file");
        let mut g = Guide::new(&s, key);
        assert_eq!(g.period(&s), Some(0.5));
        let b = g.next(&mut s, Some(900.0), None, 900.4).expect("at once");
        assert!(on_beat(b, 900.0, 0.5));
        assert!(on_beat(g.next(&mut s, Some(870.0), None, 912.0).unwrap(), 870.0, 0.5), "after skipping ahead");
        assert!(on_beat(g.next(&mut s, Some(870.0), None, 990.0).unwrap(), 870.0, 0.5), "keeps going into a part it never heard");
        g.jumped();
        assert!(g.next(&mut s, Some(700.0), None, 912.0).is_none(), "skipped to a part it never heard");
        s.forget();
        assert_eq!((s.count(), s.file.exists()), (0, false));
    }

    #[test]
    fn learns_when_the_place_is_off() {
        let mut s = songs("off");
        let key = fingerprint("", "Vague", 200.0);
        let mut g = Guide::new(&s, key.clone());
        play(&mut s, &mut g, 100.0, 0.0, 60.0, 0.5);
        // The app says it is 0.1 seconds further than it is.
        let mut g = Guide::new(&s, key.clone());
        for i in 0..10 {
            let now = 900.0 + i as f64 / 2.0;
            g.next(&mut s, Some(899.9), Some((now.floor() + 0.2, 0.5)), now);
        }
        let quiet = g.next(&mut s, Some(899.9), None, 930.0).unwrap();
        assert!(on_beat(quiet, 900.0, 0.5), "the rest of the song uses what it learned: {quiet:?}");
        // One that is all over the place is not trusted with the beat, only with the speed.
        s.off = 0.3;
        let mut g = Guide::new(&s, key);
        assert_eq!((g.next(&mut s, Some(900.0), None, 901.0), g.period(&s)), (None, Some(0.5)));
    }

    #[test]
    fn half_and_double_speed() {
        let mut s = songs("speed");
        let key = fingerprint("A", "B", 100.0);
        let mut g = Guide::new(&s, key.clone());
        play(&mut s, &mut g, 0.0, 0.0, 10.0, 0.4);
        g.speed(&mut s, 0.5);
        let a = play(&mut s, &mut g, 0.0, 10.0, 15.0, 0.4).unwrap();
        let b = play(&mut s, &mut g, 0.0, 15.0, 21.3, 0.4).unwrap();
        assert!((a.1 - 0.8).abs() < 1e-9 && apart(a.0, b.0, 0.8).abs() < 0.01, "always the same beats: {a:?} {b:?}");
        s.save();
        let mut s = Songs::load(s.file.clone());
        let mut g = Guide::new(&s, key.clone());
        assert!((g.next(&mut s, Some(50.0), None, 51.0).unwrap().1 - 0.8).abs() < 1e-6, "remembered");
        // Even if it is heard at another speed the next time.
        assert!((play(&mut s, &mut g, 50.0, 1.0, 9.0, 0.8).unwrap().1 - 0.8).abs() < 1e-6);
        g.speed(&mut s, 2.0); g.next(&mut s, Some(50.0), Some((60.0, 0.4)), 60.0);
        g.speed(&mut s, 2.0);
        assert!(g.next(&mut s, Some(50.0), Some((60.0, 0.4)), 60.0).unwrap().1 > 0.39, "no faster than anybody could nod");
        s.forget();
        play(&mut s, &mut g, 50.0, 1.0, 9.0, 0.4);
        assert_eq!(s.all.values().next().unwrap().chosen, None, "forgotten in the middle of a song");
        s.forget();
        // Without a name it works until the song is over.
        let mut g = Guide::new(&s, None);
        g.next(&mut s, None, Some((1.0, 0.5)), 1.0);
        g.speed(&mut s, 0.5);
        assert_eq!((g.next(&mut s, None, Some((2.0, 0.5)), 2.0).unwrap().1, s.count()), (1.0, 0));
    }

    #[test]
    fn a_broken_file_is_no_problem() {
        let file = songs("broken").file;
        for text in ["{", "[]", r#"{"off": 9, "songs": {"a": 1, "b": {"period": 0}, "c": {"period": 0.5, "parts": [1, [2], [3, 1.0, "x"]]}}}"#] {
            fs::write(&file, text).unwrap();
            assert!(Songs::load(file.clone()).count() <= 1);
        }
        let _ = fs::remove_file(file);
        assert_eq!((fingerprint("x", " ", 1.0), fingerprint("A ", "b", 200.0) == fingerprint("a", "B", 200.4)), (None, true));
    }
}
