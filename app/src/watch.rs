//! Works out what you are doing, and reads what the game mods report.
use crate::settings::{plain, Settings, MOODS, OUTFITS};
use crate::windows::{Program, Seen};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}};

struct Game { scene: &'static str, name: &'static str, exe: &'static [&'static str], title: &'static str, report: &'static str }

/// The games it knows. `report` is the file its mod writes, next to the program.
const GAMES: [Game; 5] = [
    Game { scene: "minecraft", name: "Minecraft", exe: &["javaw.exe", "java.exe"], title: "minecraft", report: "" },
    Game { scene: "minecraft", name: "Minecraft", exe: &["Minecraft.Windows.exe"], title: "", report: "" },
    Game { scene: "cyberpunk", name: "Cyberpunk 2077", exe: &["Cyberpunk2077.exe"], title: "",
        report: "plugins/cyber_engine_tweaks/mods/companion_wanted/state.txt" },
    Game { scene: "gta", name: "GTA", exe: &["GTA5.exe", "GTA5_Enhanced.exe", "GTA5 Enhanced.exe", "GTAIV.exe"], title: "", report: "" },
    Game { scene: "gta", name: "GTA 6", exe: &["vodka.exe", "game_scarlett_master.exe"], title: "", report: "vise.log" },
];

#[derive(Debug, PartialEq)]
pub struct Doing { pub scene: String, pub reason: String, pub report: Option<PathBuf> }

/// Does a name fit a pattern with * and ? in it? Capitals do not matter.
fn fits(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => fits(&pattern[1..], name) || (!name.is_empty() && fits(pattern, &name[1..])),
        (Some(p), Some(n)) => (*p == b'?' || p.eq_ignore_ascii_case(n)) && fits(&pattern[1..], &name[1..]),
        _ => false,
    }
}

/// An open game wins even when it is not in front, so checking a wiki on another
/// monitor, or playing with a controller, does not take the outfit off.
pub fn pick(s: &Settings, seen: &Seen) -> Doing {
    let doing = |scene: &str, reason: String, report| Doing { scene: scene.into(), reason, report };
    let own = |w: &Program, among: &[&str]| s.list("programs").iter().find_map(|p| {
        let get = |key: &str| p[key].as_str().unwrap_or("");
        (among.contains(&get("scene")) && fits(get("exe").as_bytes(), w.exe.as_bytes())).then(|| (get("scene").to_string(), get("name").to_string()))
    });
    let on = |scene: &str| s.on(&format!("games.{scene}.on"));
    for w in seen.front.iter().chain(&seen.open) {
        for g in &GAMES {
            if on(g.scene) && g.exe.iter().any(|e| fits(e.as_bytes(), w.exe.as_bytes())) && w.title.to_lowercase().contains(g.title) {
                let report = (!g.report.is_empty()).then(|| Path::new(&w.folder).join(g.report));
                return doing(g.scene, format!("Playing {}", g.name), report);
            }
        }
        if let Some((scene, name)) = own(w, &OUTFITS).filter(|(scene, _)| on(scene)) {
            return doing(&scene, format!("Playing {name}"), None);
        }
    }
    let sleep = s.number("sleep_minutes");
    if sleep > 0 && seen.idle >= sleep as f64 * 60.0 { return doing("asleep", "You are away".into(), None) }
    if let Some((scene, name)) = seen.front.as_ref().and_then(|w| own(w, &MOODS)) {
        return doing(&scene, format!("Using {name}"), None);
    }
    doing("calm", "Nothing special open".into(), None)
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Found { pub wanted: Option<u8>, pub dead: bool, pub mission: Option<String>, pub profile: Option<u8> }

/// What a mod last reported. See the mods folder.
pub fn read(path: &Path) -> Found {
    let text = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        file.seek(SeekFrom::Start(size.saturating_sub(256 * 1024)))?; // a log can be long
        let mut out = Vec::new();
        file.read_to_end(&mut out)?;
        Ok(out)
    };
    let Ok(bytes) = text() else { return Found::default() };
    parse(&String::from_utf8_lossy(&bytes), path.extension().is_some_and(|e| e == "log"))
}

fn parse(text: &str, log: bool) -> Found {
    let mut f = Found::default();
    let mission = |v: &str| Some(plain(v)).filter(|m| !m.is_empty());
    let digit = |v: &str, most: u8| v.parse().ok().filter(|n| *n <= most);
    if log {
        // The last line that is ours: companion_wanted=2 dead=0 profile=1 mission=A name
        let Some(line) = text.lines().rev().find_map(|l| Some(l.split_once("companion_wanted=")?.1).filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))) else { return f };
        let (values, name) = line.split_once(" mission=").unwrap_or((line, ""));
        f.wanted = digit(values.split(' ').next().unwrap_or(""), 9);
        f.dead = values.contains(" dead=1");
        f.profile = values.split_once(" profile=").and_then(|(_, v)| digit(v, 4));
        f.mission = mission(name);
    } else {
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key {
                "wanted" => f.wanted = digit(value, 9),
                "dead" => f.dead = value == "1",
                "profile" => f.profile = digit(value, 4),
                "mission" => f.mission = mission(value),
                _ => {}
            }
        }
        if f.wanted.is_none() { return Found::default() }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(exe: &str, title: &str) -> Program {
        Program { exe: exe.into(), title: title.into(), folder: "C:\\game".into() }
    }

    #[test]
    fn picks_the_right_scene() {
        let (web, java) = (("chrome.exe", "Minecraft Wiki - Google Chrome"), ("javaw.exe", "Minecraft 1.21.4 - Singleplayer"));
        for (what, front, open, idle, want) in [
            ("Minecraft Java", Some(java), vec![], 0.0, "minecraft"),
            ("Minecraft Bedrock", Some(("Minecraft.Windows.exe", "Minecraft")), vec![], 0.0, "minecraft"),
            ("another Java program", Some(("javaw.exe", "Tax tool")), vec![], 0.0, "calm"),
            ("reading the wiki only", Some(web), vec![web], 0.0, "calm"),
            ("reading the wiki mid-game", Some(web), vec![web, java], 0.0, "minecraft"),
            ("controller play, no input", Some(("Cyberpunk2077.exe", "")), vec![], 9999.0, "cyberpunk"),
            ("GTA V Enhanced", Some(("gta5_enhanced.exe", "")), vec![], 0.0, "gta"),
            ("GTA 6 through VODKA", Some(("vodka.exe", "")), vec![], 0.0, "gta"),
            ("only the VODKA launcher", Some(("vodka-launcher.exe", "VODKA")), vec![], 0.0, "calm"),
            ("GTA 6 trailer in a browser", Some(("firefox.exe", "Grand Theft Auto VI Trailer")), vec![], 0.0, "calm"),
            ("two games, the front one wins", Some(("GTA5.exe", "")), vec![java], 0.0, "gta"),
            ("coding", Some(("code.exe", "main.py")), vec![], 0.0, "focused"),
            ("a pattern", Some(("Godot_v4.3.exe", "")), vec![], 0.0, "focused"),
            ("away from an editor", Some(("Code.exe", "")), vec![], 300.0, "asleep"),
            ("lock screen", None, vec![], 0.0, "calm"),
        ] {
            let seen = Seen { front: front.map(|(e, t)| program(e, t)), open: open.into_iter().map(|(e, t)| program(e, t)).collect(), idle };
            assert_eq!(pick(&Settings::default(), &seen).scene, want, "{what}");
        }
    }

    #[test]
    fn reads_what_the_mods_write() {
        let f = |wanted, dead, mission: &str, profile| Found { wanted, dead, mission: Some(mission.to_string()).filter(|m| !m.is_empty()), profile };
        for (text, want) in [
            ("wanted=4\ndead=0\nmission=The Rescue\n", f(Some(4), false, "The Rescue", None)),
            ("wanted=0\ndead=1\nmission=\n", f(Some(0), true, "", None)),
            ("wanted=0\ndead=0\nmission=Pok\u{e9} \u{2019}n\u{2019} = Roll\n", f(Some(0), false, "Poke 'n' = Roll", None)),
            ("", Found::default()),
        ] { assert_eq!(parse(text, false), want) }
        for (text, want) in [
            ("[INFO] companion_wanted=2 dead=0 mission=A\r\nradio\n[INFO] companion_wanted=5 dead=1 mission=B c\r\nphone\n", f(Some(5), true, "B c", None)),
            ("[INFO] companion_wanted=3\n", f(Some(3), false, "", None)),
            ("[INFO] companion_wanted=2 dead=0 profile=3 mission=A b\n", f(Some(2), false, "A b", Some(3))),
            ("[INFO] companion_wanted=2 dead=0 profile=- mission= dead=1\n", f(Some(2), false, "dead=1", None)),
            ("[INFO] radio\n", Found::default()),
        ] { assert_eq!(parse(text, true), want, "{text}") }
        assert_eq!(read(Path::new("nowhere/state.txt")), Found::default());
    }
}
