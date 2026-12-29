//! Every setting: its default, what is allowed, and the file it lives in.
use serde_json::{json, Value};
use std::{fs, io, path::Path};
use unicode_normalization::UnicodeNormalization;

pub const MOODS: [&str; 8] = ["calm", "happy", "curious", "surprised", "love", "sad", "focused", "asleep"];
pub const OUTFITS: [&str; 5] = ["minecraft", "cyberpunk", "gta", "batman", "fortnite"];
/// What the button steps through. The first one is the character itself.
pub const VIEWS: [&str; 7] = ["character", "player", "clock", "weather", "pc", "focus", "walk"];
/// The two general ways to play, for games without an outfit. In the settings both
/// are "game", since the companion sees for itself which one it is.
pub const PLAYS: [&str; 2] = ["controller", "keyboard"];
/// The look that fits the system.
const STYLE: &str = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "material" };
const COLORS: [&str; 12] = ["blue", "teal", "green", "yellow", "orange", "red", "pink", "purple", "graphite", "nightcity", "vice", "overworld"];
#[cfg(target_os = "macos")]
const EDITORS: [(&str, &str); 8] = [
    ("VS Code", "Visual Studio Code"), ("Cursor", "Cursor"), ("Xcode", "Xcode"), ("IntelliJ IDEA", "IntelliJ IDEA*"),
    ("PyCharm", "PyCharm*"), ("Godot", "Godot*"), ("Blender", "Blender"), ("Fusion", "Autodesk Fusion*"),
];
#[cfg(target_os = "linux")]
const EDITORS: [(&str, &str); 8] = [
    ("VS Code", "code"), ("Cursor", "cursor"), ("Geany", "geany"), ("IntelliJ IDEA", "idea*"),
    ("PyCharm", "pycharm*"), ("Godot", "godot*"), ("Blender", "blender"), ("Thonny", "thonny"),
];
#[cfg(windows)]
const EDITORS: [(&str, &str); 8] = [
    ("VS Code", "Code.exe"), ("Cursor", "Cursor.exe"), ("Visual Studio", "devenv.exe"), ("IntelliJ IDEA", "idea64.exe"),
    ("PyCharm", "pycharm64.exe"), ("Godot", "godot*.exe"), ("Blender", "blender.exe"), ("Fusion", "Fusion360.exe"),
];
const SPLASHES: [&str; 31] = [
    "Also try Terraria!", "Awesome!", "100% pure!", "Made in Sweden!", "Punching wood!", "Never dig down!", "Ride the pig!",
    "That's no moon!", "Exploding creepers!", "Buckets of lava!", "Falling off cliffs!", "Spiders everywhere!", "Now in 3D!",
    "90% bug free!", "Call your mother!", "Random splash!", "Holy cow, man!", "Fat free!", "1% sugar!", "Pixels!",
    "Music by C418!", "It's a game!", "Full of stars!", "Wow!", "Whoa, dude!", "Larger than Earth!", "Take frequent breaks!",
    "Try it!", "Survive!", "Create!", "Let's danec!",
];

/// The display's font is ASCII, so fold accents and curly quotes.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push('"'),
            '\u{2013}' | '\u{2014}' => out.push('-'),
            '\u{2026}' => out.push_str("..."),
            c if c.is_control() || c.is_whitespace() => out.push(' '),
            c => out.extend(c.nfkd().filter(char::is_ascii)),
        }
    }
    tidy(&out)
}
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn cut(text: String, most: usize) -> String {
    text.chars().take(most).collect::<String>().trim().to_string()
}

enum Rule {
    Switch,
    Number(i64, i64),
    OneOf(&'static [&'static str]),
    Mood,
    Color,
    Hours,
    Time,
    /// What Grodd wears, and the weather on the screen.
    Theme,
    Air,
    /// Text for the display, of at most this many letters.
    Text(usize),
    Lines,
    Programs,
    Apps,
    /// Names of apps, as they show them.
    Names,
    Town,
}

impl Rule {
    /// The value tidied up, or None when it is not allowed.
    fn check(&self, v: &Value) -> Option<Value> {
        let text = |key: &str, most| Some(cut(tidy(v.get(key)?.as_str()?), most));
        match self {
            Rule::Switch => v.is_boolean().then(|| v.clone()),
            Rule::Number(low, high) => v.as_i64().filter(|n| (low..=high).contains(&n)).map(Value::from),
            Rule::OneOf(options) => v.as_str().filter(|s| options.contains(s)).map(Value::from),
            Rule::Mood => v.as_str().filter(|s| *s == "mix" || MOODS.contains(s)).map(Value::from),
            Rule::Color => v.as_str().filter(|s| {
                COLORS.contains(s) || s.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            }).map(Value::from),
            Rule::Theme => v.as_str().filter(|s| *s == "none" || scene::themes::Theme::from_name(s).is_some()).map(Value::from),
            Rule::Air => v.as_str().filter(|s| ["theme", "none"].contains(s) || scene::themes::Air::names().any(|a| a == *s)).map(Value::from),
            Rule::Hours => v.as_i64().filter(|n| *n == 12 || *n == 24).map(Value::from),
            Rule::Time => {
                let (h, m) = v.as_str()?.split_once(':')?;
                let two = |s: &str, most| s.len() == 2 && s.parse::<u8>().is_ok_and(|n| n <= most);
                (two(h, 23) && two(m, 59)).then(|| v.clone())
            }
            Rule::Text(most) => Some(cut(plain(v.as_str()?), *most).into()),
            Rule::Lines => {
                let lines = v.as_array()?.iter().take(60).map(|l| Some(cut(plain(l.as_str()?), 48))).collect::<Option<Vec<_>>>()?;
                Some(lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().into())
            }
            Rule::Programs => v.as_array()?.iter().take(100).map(|p| {
                let get = |key: &str, most| Some(cut(tidy(p.get(key)?.as_str()?), most));
                let (name, exe, scene) = (get("name", 40)?, get("exe", 80)?, p.get("scene")?.as_str()?);
                let known = MOODS.contains(&scene) || OUTFITS.contains(&scene) || scene == "game";
                (known && !exe.is_empty()).then(|| json!({"name": if name.is_empty() { exe.clone() } else { name }, "exe": exe, "scene": scene}))
            }).collect::<Option<Vec<_>>>().map(Value::from),
            Rule::Apps => v.as_array()?.iter().take(100).map(|p| {
                let get = |key: &str, most| Some(cut(tidy(p.get(key)?.as_str()?), most));
                let (name, exe) = (get("name", 40)?, get("exe", 80)?);
                (!exe.is_empty()).then(|| json!({"name": if name.is_empty() { exe.clone() } else { name }, "exe": exe}))
            }).collect::<Option<Vec<_>>>().map(Value::from),
            Rule::Names => v.as_array()?.iter().take(100).map(|n| Some(cut(plain(n.as_str()?), 24))).collect::<Option<Vec<_>>>().map(|all| all.into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().into()),
            Rule::Town if v.is_null() => Some(Value::Null),
            Rule::Town => {
                let place = |key: &str, most: f64| v.get(key)?.as_f64().filter(|n| n.abs() <= most);
                Some(json!({"name": text("name", 60)?, "region": text("region", 80)?, "lat": place("lat", 90.0)?, "lon": place("lon", 180.0)?}))
            }
        }
    }
}

fn all() -> Vec<(String, Value, Rule)> {
    use Rule::*;
    let mut out = vec![
        ("welcomed", json!(false), Switch), // has seen the guide
        ("theme.style", json!(STYLE), OneOf(&["windows", "macos", "material"])),
        ("theme.mode", json!("auto"), OneOf(&["auto", "light", "dark"])),
        ("theme.color", json!("blue"), Color),
        ("theme.tint", json!(false), Switch),
        ("theme.match", json!(false), Switch),
        ("name", json!("Grodd"), Text(16)),
        ("wear.theme", json!("none"), Theme),
        ("wear.calendar", json!(false), Switch),
        ("wear.air", json!("theme"), Air),
        ("wear.outside", json!(false), Switch),
        ("view", json!("character"), OneOf(&VIEWS)),
        ("follow", json!(true), Switch),
        ("mood", json!("calm"), Mood),
        ("sleep_minutes", json!(5), Number(0, 240)),
        ("programs", EDITORS.map(|(name, exe)| json!({"name": name, "exe": exe, "scene": "focused"})).to_vec().into(), Programs),
        ("music.on", json!(true), Switch),
        ("music.remember", json!(true), Switch),
        ("music.browser", json!(true), Switch),
        ("music.apps", json!([]), Apps),
        ("games.other.on", json!(true), Switch),
        ("roam.size", json!("medium"), OneOf(&["small", "medium", "large"])),
        ("roam.climb", json!(true), Switch),
        ("roam.parkour", json!(true), Switch),
        ("roam.parts", json!(false), Switch), // looks at the picture around him
        ("screen.brightness", json!(60), Number(1, 100)),
        ("arduino.port", json!(""), Text(60)),
        ("screen.flip", json!(false), Switch),
        ("screen.invert", json!(false), Switch),
        ("screen.off_minutes", json!(30), Number(0, 240)),
        ("screen.night", json!(false), Switch),
        ("screen.night_from", json!("22:00"), Time),
        ("screen.night_to", json!("07:00"), Time),
        ("screen.night_brightness", json!(10), Number(0, 100)),
        ("talk_seconds", json!(30), Number(10, 600)),
        ("clock.hours", json!(24), Hours),
        ("clock.month_first", json!(false), Switch),
        ("weather.on", json!(true), Switch),
        ("weather.town", Value::Null, Town),
        ("weather.unit", json!("C"), OneOf(&["C", "F"])),
        ("focus.work", json!(25), Number(1, 90)),
        ("focus.rest", json!(5), Number(1, 60)),
        ("focus.rounds", json!(4), Number(1, 9)),
        ("notes.seconds", json!(12), Number(5, 120)),
        ("notes.remind", json!(false), Switch),
        ("notes.minutes", json!(60), Number(5, 480)),
        ("notes.text", json!("Time for a stretch?"), Text(48)),
        ("notes.in_games", json!(false), Switch),
        ("notices.on", json!(true), Switch),
        ("notices.in_games", json!(true), Switch),
        ("notices.in_focus", json!(false), Switch),
        ("notices.seconds", json!(5), Number(3, 30)),
        ("notices.hidden", json!([]), Names),
        ("discord.on", json!(true), Switch),
    ].into_iter().map(|(path, default, rule)| (path.to_string(), default, rule)).collect::<Vec<_>>();
    for (game, who, lines, extra) in [
        ("minecraft", "Minecraft", json!(SPLASHES), &["hearts", "react", "death"][..]),
        ("cyberpunk", "Johnny", json!(["Wake up, samurai.", "We have a city to burn."]), &["stars", "mission", "announce", "death"]),
        ("gta", "Jason", json!(["Okay", "Cool", "Yeah"]), &["stars", "mission", "announce", "death", "profile"]),
        ("batman", "Batman", json!(["I'm Batman.", "I am vengeance.", "I am the night."]), &[]),
        ("fortnite", "Fortnite", json!(["Where we dropping?", "Thank the bus driver!", "Storm's closing in!", "Victory Royale!"]), &[]),
    ] {
        let mut add = |key: &str, default, rule| out.push((format!("games.{game}.{key}"), default, rule));
        for key in ["on", "speak"].iter().chain(extra) { add(key, json!(true), Switch) }
        add("who", json!(who), Text(16));
        add("lines", lines, Lines);
    }
    out
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings(pub Value);

impl Default for Settings {
    fn default() -> Self {
        Settings(json!({})).with(&json!({}))
    }
}

impl Settings {
    fn find<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
        path.split('.').try_fold(value, |v, key| v.get(key))
    }
    pub fn get(&self, path: &str) -> &Value {
        Self::find(&self.0, path).unwrap_or(&Value::Null)
    }
    pub fn on(&self, path: &str) -> bool {
        self.get(path).as_bool().unwrap_or(false)
    }
    pub fn number(&self, path: &str) -> i64 {
        self.get(path).as_i64().unwrap_or(0)
    }
    pub fn text(&self, path: &str) -> &str {
        self.get(path).as_str().unwrap_or("")
    }
    pub fn list(&self, path: &str) -> &[Value] {
        self.get(path).as_array().map_or(&[], |a| a)
    }

    /// These settings with some changed, such as {"screen": {"flip": true}}.
    /// What is not allowed keeps its old value, or else the default.
    pub fn with(&self, patch: &Value) -> Settings {
        let mut out = json!({});
        for (path, default, rule) in all() {
            let new = Self::find(patch, &path).and_then(|v| rule.check(v));
            let value = new.or_else(|| Self::find(&self.0, &path).cloned()).unwrap_or(default);
            let mut spot = &mut out;
            for key in path.split('.') {
                if spot.is_null() { *spot = json!({}) }
                spot = &mut spot[key];
            }
            *spot = value;
        }
        Settings(out)
    }

    pub fn load(file: &Path) -> Settings {
        let saved = fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let out = Settings::default().with(&saved);
        // Whoever was here before there was a guide does not need it. The window has left
        // a folder, also for those who never changed a setting.
        let known = if file.exists() { saved.is_object() && saved.get("welcomed").is_none() } else { file.with_file_name("window").exists() };
        if !known { return out }
        // They keep the look they had, which was the default then.
        let style = Self::find(&saved, "theme.style").cloned().unwrap_or(json!("macos"));
        out.with(&json!({"welcomed": true, "theme": {"style": style}}))
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() { fs::create_dir_all(folder)? }
        // Written next to the old one first, so a crash cannot leave half a file.
        let part = file.with_extension("tmp");
        fs::write(&part, serde_json::to_string_pretty(&self.0)?)?;
        fs::rename(part, file)
    }
}

#[test]
fn who_gets_the_guide() {
    let folder = std::env::temp_dir().join(format!("grodd-guide-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let file = folder.join("settings.json");
    let seen = || Settings::load(&file).on("welcomed");
    assert!(!seen(), "the first time");
    assert_eq!(Settings::load(&file).text("theme.style"), STYLE);
    Settings::load(&file).save(&file).unwrap();
    fs::create_dir_all(folder.join("window")).unwrap();
    assert!(!seen(), "closed halfway, so again");
    Settings::load(&file).with(&json!({"welcomed": true})).save(&file).unwrap();
    assert!(seen());
    fs::write(&file, r#"{"name": "Bo"}"#).unwrap();
    assert!(seen(), "from before there was a guide");
    fs::remove_file(&file).unwrap();
    assert!(seen(), "the same, without ever changing a setting");
    assert_eq!(Settings::load(&file).text("theme.style"), "macos", "and it looks the same");
    assert!(!Settings::default().on("welcomed"), "after a reset");
    fs::remove_dir_all(&folder).unwrap();
}
