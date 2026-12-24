//! Works out what you are doing, and reads what the game mods report.
use crate::settings::{plain, Settings, MOODS, OUTFITS, PLAYS};
use crate::{Program, Seen};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}};

struct Game { scene: &'static str, name: &'static str, exe: &'static [&'static str], title: &'static str, report: &'static str }

/// The games it knows. `report` is the file its mod writes, next to the program.
const GAMES: [Game; 6] = [
    Game { scene: "minecraft", name: "Minecraft", exe: &["javaw.exe", "java.exe"], title: "minecraft", report: "" },
    Game { scene: "minecraft", name: "Minecraft", exe: &["Minecraft.Windows.exe"], title: "", report: "" },
    Game { scene: "cyberpunk", name: "Cyberpunk 2077", exe: &["Cyberpunk2077.exe", "Cyberpunk 2077.exe"], title: "",
        report: "plugins/cyber_engine_tweaks/mods/companion_wanted/state.txt" },
    Game { scene: "gta", name: "GTA", exe: &["GTA5.exe", "GTA5_Enhanced.exe", "GTA5 Enhanced.exe", "GTAIV.exe"], title: "", report: "" },
    Game { scene: "gta", name: "GTA 6", exe: &["vodka.exe", "game_scarlett_master.exe"], title: "", report: "vise.log" },
    Game { scene: "fortnite", name: "Fortnite", exe: &["FortniteClient*.exe"], title: "", report: "" },
];

/// Where the shops put their games, and what is in there without being one.
const SHOPS: [&str; 8] = [r"\steamapps\common\", r"\epic games\", r"\xboxgames\", r"\gog galaxy\games\", r"\riot games\", r"\ubisoft game launcher\games\", r"\ea games\", r"\games\heroic\"];
const NOT_GAMES: [&str; 17] = ["*launcher*", "*crash*", "*setup*", "*install*", "*helper*", "*server*", "*editor*", "*studio*", "*webhelper*", "*overlay*",
    "riot client*", "wallpaper*", "ui32.exe", "*anticheat*", "steamvr*", "vr*.exe", "sound*pad*.exe"];
const GAME_FILES: [&str; 1] = ["RobloxPlayerBeta.exe"]; // moves to a new folder with every update

/// The music apps it knows.
const MUSIC: [(&str, &str); 21] = [
    ("Spotify", "Spotify.exe"), ("Apple Music", "AppleMusic.exe"), ("iTunes", "iTunes.exe"), ("TIDAL", "TIDAL*.exe"), ("Deezer", "Deezer.exe"),
    ("YouTube Music", "YouTube Music*.exe"), ("Amazon Music", "Amazon Music*.exe"), ("Qobuz", "Qobuz.exe"), ("foobar2000", "foobar2000.exe"),
    ("MusicBee", "MusicBee.exe"), ("AIMP", "AIMP.exe"), ("Winamp", "winamp.exe"), ("Plexamp", "Plexamp.exe"), ("Cider", "Cider*.exe"), ("Sonora", "sonora.exe"),
    // On a Mac, and on Linux.
    ("Apple Music", "Music"), ("Rhythmbox", "rhythmbox"), ("Strawberry", "strawberry"), ("Elisa", "elisa"), ("Amberol", "amberol"), ("Lollypop", "lollypop"),
];

/// Does this program go by that file name? It may have * and ? in it. Outside of Windows
/// the names are the same, but without .exe.
pub fn is_program(pattern: &str, exe: &str) -> bool {
    let bare = |n: &str| n.len().checked_sub(4).filter(|&at| n.is_char_boundary(at) && n[at..].eq_ignore_ascii_case(".exe")).map(|at| n[..at].to_string());
    fits(pattern.as_bytes(), exe.as_bytes()) || cfg!(unix) && bare(pattern).is_some_and(|p| fits(p.as_bytes(), exe.as_bytes()))
}

/// The name of this music app, if it is one: yours first, then those it knows.
pub fn music_app(s: &Settings, exe: &str) -> Option<String> {
    let known = |pattern: &str| is_program(pattern, exe);
    s.list("music.apps").iter().find(|a| known(a["exe"].as_str().unwrap_or(""))).map(|a| a["name"].as_str().unwrap_or("").to_string())
        .or_else(|| MUSIC.iter().find(|m| known(m.1)).map(|m| m.0.to_string()))
}

/// The Batman games: Asylum, City, Origins, Knight, Telltale's, and the LEGO ones.
const BATMAN: [&str; 3] = ["ShippingPC-BmGame.exe", "Batman*.exe", "LEGOBatman*.exe"];

/// Does this program look like a game?
fn is_game(seen: &Seen, w: &Program) -> bool {
    let known = |pattern: &&str| is_program(pattern, &w.exe);
    let folder = format!("{}\\", w.folder.to_lowercase().replace('/', "\\"));
    !NOT_GAMES.iter().any(known) && (GAME_FILES.iter().any(known) || SHOPS.iter().any(|shop| folder.contains(shop))
        || seen.games.iter().any(|g| g.eq_ignore_ascii_case(&format!("{}\\{}", w.folder, w.exe))))
}

/// Any game with Batman in its name, also one that came out after this was written.
fn batman(s: &Settings, seen: &Seen, w: &Program) -> bool {
    let known = |pattern: &str| is_program(pattern, &w.exe);
    let named = |text: &str| text.to_lowercase().contains("batman");
    let name = named(&w.exe) || named(&w.title) || named(&w.folder);
    // What you say about a program goes before what it looks like.
    match s.list("programs").iter().find(|p| known(p["exe"].as_str().unwrap_or(""))) {
        Some(p) => p["scene"] == "game" && name,
        None => !NOT_GAMES.iter().any(|e| known(e)) && BATMAN.iter().any(|e| known(e)) || name && is_game(seen, w),
    }
}

/// What to call a game: its title, unless that is empty or very long.
fn name_of(w: &Program) -> String {
    let title = w.title.trim();
    if title.is_empty() || title.chars().count() > 40 { w.exe.rsplit_once('.').map_or(&*w.exe, |e| e.0) } else { title }.to_string()
}

/// The name of an open game that has no outfit of its own.
pub fn other_game(s: &Settings, seen: &Seen) -> Option<(String, u32)> {
    if !s.on("games.other.on") { return None }
    seen.front.iter().chain(&seen.open).find_map(|w| {
        let known = |pattern: &str| is_program(pattern, &w.exe);
        // What you say about a program goes before what it looks like.
        if let Some(p) = s.list("programs").iter().find(|p| known(p["exe"].as_str().unwrap_or(""))) {
            return (p["scene"] == "game").then(|| (p["name"].as_str().unwrap_or("").to_string(), w.process));
        }
        if GAMES.iter().any(|g| g.exe.iter().any(|e| known(e))) { return None }
        is_game(seen, w).then(|| (name_of(w), w.process))
    })
}

#[derive(Debug, PartialEq)]
pub struct Doing { pub scene: String, pub reason: String, pub report: Option<PathBuf>, /** The game that is open. */ pub process: Option<u32> }

/// Does a name fit a pattern with * and ? in it? Capitals do not matter.
pub fn fits(pattern: &[u8], name: &[u8]) -> bool {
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
    let doing = |scene: &str, reason: String, report| Doing { scene: scene.into(), reason, report, process: None };
    let game = |doing: Doing, process| Doing { process: Some(process), ..doing };
    let own = |w: &Program, among: &[&str]| s.list("programs").iter().find_map(|p| {
        let get = |key: &str| p[key].as_str().unwrap_or("");
        (among.contains(&get("scene")) && is_program(get("exe"), &w.exe)).then(|| (get("scene").to_string(), get("name").to_string()))
    });
    let on = |scene: &str| s.on(&format!("games.{scene}.on"));
    for w in seen.front.iter().chain(&seen.open) {
        for g in &GAMES {
            if on(g.scene) && g.exe.iter().any(|e| is_program(e, &w.exe)) && w.title.to_lowercase().contains(g.title) {
                let report = (!g.report.is_empty()).then(|| Path::new(&w.folder).join(g.report));
                return game(doing(g.scene, format!("Playing {}", g.name), report), w.process);
            }
        }
        if let Some((scene, name)) = own(w, &OUTFITS).filter(|(scene, _)| on(scene)) {
            return game(doing(&scene, format!("Playing {name}"), None), w.process);
        }
        if on("batman") && batman(s, seen, w) { return game(doing("batman", format!("Playing {}", name_of(w)), None), w.process) }
    }
    if let Some((name, process)) = other_game(s, seen) {
        // A controller counts until the keyboard or mouse has had a few seconds to itself.
        let pad = seen.pad.is_some_and(|ago| ago <= seen.idle + 5.0);
        return game(doing(PLAYS[!pad as usize], format!("Playing {name}"), None), process);
    }
    if seen.call > 0 && s.on("discord.on") { return doing("call", if seen.call == 2 { "In a call, muted" } else { "In a call" }.into(), None) }
    if let Some(m) = seen.music.as_ref().filter(|_| s.on("music.on")) { return doing("music", format!("Listening to {}", m.name), None) }
    let sleep = s.number("sleep_minutes");
    if sleep > 0 && seen.idle >= sleep as f64 * 60.0 { return doing("asleep", "You are away".into(), None) }
    if let Some((scene, name)) = seen.front.as_ref().and_then(|w| own(w, &MOODS)) {
        return doing(&scene, format!("Using {name}"), None);
    }
    doing("calm", "Nothing special open".into(), None)
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Found { pub wanted: Option<u8>, pub dead: bool, pub mission: Option<String>, pub profile: Option<u8>, pub health: Option<u8>, pub night: bool, pub creeper: bool }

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
    use crate::sound::Music;
    use std::sync::Arc;

    fn program(exe: &str, title: &str) -> Program {
        Program { exe: exe.into(), title: title.into(), folder: "C:\\game".into(), process: 7 }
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
            ("Fortnite", Some(("FortniteClient-Win64-Shipping.exe", "Fortnite  ")), vec![], 0.0, "fortnite"),
            ("only its launcher", Some(("FortniteLauncher.exe", "")), vec![], 0.0, "calm"),
            ("coding", Some((if cfg!(target_os = "macos") { "Visual Studio Code" } else if cfg!(unix) { "code" } else { "code.exe" }, "main.py")), vec![], 0.0, "focused"),
            ("a pattern", Some(("Godot_v4.3.exe", "")), vec![], 0.0, "focused"),
            ("away from an editor", Some(("Code.exe", "")), vec![], 300.0, "asleep"),
            ("lock screen", None, vec![], 0.0, "calm"),
        ] {
            let seen = Seen { front: front.map(|(e, t)| program(e, t)), open: open.into_iter().map(|(e, t)| program(e, t)).collect(), idle, ..Seen::default() };
            assert_eq!(pick(&Settings::default(), &seen).scene, want, "{what}");
        }
    }

    #[test]
    fn batman_games() {
        let steam = |folder: &str, exe: &str, title: &str| Program { exe: exe.into(), title: title.into(), folder: format!(r"D:\Steam\steamapps\common\{folder}"), process: 7 };
        let own = Settings::default().with(&serde_json::json!({"programs": [{"name": "Snes9x", "exe": "snes9x.exe", "scene": "game"}, {"name": "Batman notes", "exe": "batman-notes.exe", "scene": "focused"}]}));
        for (w, want) in [
            (steam(r"Batman Arkham Asylum GOTY\Binaries", "ShippingPC-BmGame.exe", "Batman: Arkham Asylum"), "batman"),
            (steam(r"Batman Arkham City GOTY\Binaries\Win32", "BatmanAC.exe", ""), "batman"),
            (steam(r"Batman Arkham Origins\SinglePlayer\Binaries\Win32", "BatmanOrigins.exe", ""), "batman"),
            (steam(r"Batman Arkham Knight\Binaries\Win64", "BatmanAK.exe", "Batman: Arkham Knight"), "batman"),
            (steam(r"Batman Arkham VR\Binaries", "Game-Win64-Shipping.exe", ""), "batman"),
            (steam("LEGO Batman 3", "LEGOBatman3_DX11.exe", ""), "batman"),
            (steam("A new one", "Dark-Win64-Shipping.exe", "LEGO Batman: Something New"), "batman"),
            (steam(r"Batman Arkham City GOTY\Binaries\Win32", "BmLauncher.exe", "Batman: Arkham City"), "calm"),
            (Program { folder: r"C:\old".into(), ..steam("", "BatmanAK.exe", "") }, "batman"),
            (program("snes9x.exe", "Batman Returns - Snes9x"), "batman"),
            (program("snes9x.exe", "Super Metroid - Snes9x"), "keyboard"),
            (program("chrome.exe", "Batman: Arkham Knight - Wikipedia"), "calm"),
            (program("batman-notes.exe", "Plot"), "focused"),
            (steam("Hearts of Iron IV", "hoi4.exe", "Hearts of Iron IV"), "keyboard"),
        ] {
            let seen = Seen { front: Some(w), ..Seen::default() };
            assert_eq!(pick(&own, &seen).scene, want, "{:?}", seen.front.as_ref().map(|w| (&w.exe, &w.title)));
        }
        let knight = Seen { front: Some(steam("Batman Arkham Knight", "BatmanAK.exe", "Batman: Arkham Knight")), ..Seen::default() };
        assert_eq!(pick(&own, &knight).reason, "Playing Batman: Arkham Knight");
        let behind = Seen { front: Some(program("chrome.exe", "A guide")), open: vec![knight.front.clone().unwrap()], ..Seen::default() };
        assert_eq!(pick(&own, &behind).scene, "batman", "it keeps the mask on behind a browser");
        assert_eq!(pick(&own.with(&serde_json::json!({"games": {"batman": {"on": false}}})), &knight).scene, "keyboard", "without the mask it is a game like any other");
    }

    #[test]
    fn other_games() {
        let at = |folder: &str, exe: &str, title: &str| Program { exe: exe.into(), title: title.into(), folder: folder.into(), process: 7 };
        let steam = r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV";
        let own = Settings::default().with(&serde_json::json!({"programs": [{"name": "Chess", "exe": "chess.exe", "scene": "game"}, {"name": "Krita", "exe": "krita.exe", "scene": "happy"}]}));
        let games = Arc::new(vec![r"D:\old\Tetris.exe".to_string(), r"C:\java\javaw.exe".to_string()]);
        for (what, w, idle, pad, want) in [
            ("from Steam", at(steam, "hoi4.exe", "Hearts of Iron IV"), 0.0, None, ("keyboard", "Playing Hearts of Iron IV")),
            ("with a controller", at(steam, "hoi4.exe", ""), 0.0, Some(0.4), ("controller", "Playing hoi4")),
            ("a nudge of the mouse", at(steam, "hoi4.exe", ""), 0.0, Some(4.0), ("controller", "Playing hoi4")),
            ("back to the mouse", at(steam, "hoi4.exe", ""), 0.0, Some(6.0), ("keyboard", "Playing hoi4")),
            ("a long film in the game", at(steam, "hoi4.exe", ""), 900.0, Some(400.0), ("controller", "Playing hoi4")),
            ("one Windows knows", at(r"d:\Old", "tetris.exe", "Tetris"), 0.0, None, ("keyboard", "Playing Tetris")),
            ("one of your own", at(r"C:\x", "Chess.exe", "Move 12"), 0.0, None, ("keyboard", "Playing Chess")),
            ("Roblox", at(r"C:\Roblox\Versions\v9", "RobloxPlayerBeta.exe", "Roblox"), 0.0, None, ("keyboard", "Playing Roblox")),
            ("Roblox Studio", at(r"C:\Roblox\Versions\v9", "RobloxStudioBeta.exe", "Studio"), 0.0, None, ("calm", "Nothing special open")),
            ("other Java programs", at(r"C:\java", "javaw.exe", "Tax tool"), 0.0, None, ("calm", "Nothing special open")),
            ("a wallpaper", at(r"C:\steamapps\common\wallpaper_engine", "wallpaper64.exe", ""), 0.0, None, ("calm", "Nothing special open")),
            ("the shop itself", at(r"C:\Program Files\Epic Games\Launcher\Portal", "EpicGamesLauncher.exe", "Epic"), 0.0, None, ("calm", "Nothing special open")),
            ("a program with a mood", at(r"C:\steamapps\common\Krita", "krita.exe", ""), 0.0, None, ("happy", "Using Krita")),
        ] {
            let mut seen = Seen { front: Some(w), idle, pad, games: games.clone(), ..Seen::default() };
            let got = pick(&own, &seen);
            assert_eq!((&*got.scene, &*got.reason), want, "{what}");
            seen.open = vec![program("Cyberpunk2077.exe", "")];
            assert_eq!(pick(&own, &seen).scene, "cyberpunk", "{what}: a game with an outfit goes first");
        }
        let seen = Seen { front: Some(at(steam, "hoi4.exe", "")), ..Seen::default() };
        assert_eq!(pick(&own.with(&serde_json::json!({"games": {"other": {"on": false}}})), &seen).scene, "calm");
        let off = own.with(&serde_json::json!({"games": {"cyberpunk": {"on": false}}}));
        assert_eq!(pick(&off, &Seen { front: Some(at(r"C:\steamapps\common\Cyberpunk 2077", "Cyberpunk2077.exe", "")), ..Seen::default() }).scene, "calm");
    }

    #[test]
    fn music() {
        let s = Settings::default().with(&serde_json::json!({"music": {"apps": [{"name": "Browser", "exe": "chrome.exe"}]}}));
        let name = |exe: &str| music_app(&s, exe);
        assert_eq!([name("spotify.exe"), name("Chrome.exe"), name("vlc.exe"), name("SpotifyLauncher.exe")], [Some("Spotify".into()), Some("Browser".into()), None, None]);
        let mut seen = Seen { front: Some(program("Code.exe", "")), idle: 900.0, music: Some(Music { name: "Spotify".into(), ..Default::default() }), ..Seen::default() };
        assert_eq!(pick(&s, &seen), Doing { scene: "music".into(), reason: "Listening to Spotify".into(), report: None, process: None });
        assert_eq!(pick(&s.with(&serde_json::json!({"music": {"on": false}})), &seen).scene, "asleep");
        seen.call = 1; // goes before the music, and nobody sleeps in a call
        assert_eq!((pick(&s, &seen).scene, pick(&s.with(&serde_json::json!({"discord": {"on": false}})), &seen).scene), ("call".into(), "music".into()));
        seen.open = vec![program("GTA5.exe", "")];
        assert_eq!((&*pick(&s, &seen).scene, pick(&s, &seen).process), ("gta", Some(7)));
    }

    #[test]
    fn reads_what_the_mods_write() {
        let f = |wanted, dead, mission: &str, profile| Found { wanted, dead, mission: Some(mission.to_string()).filter(|m| !m.is_empty()), profile, ..Found::default() };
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
