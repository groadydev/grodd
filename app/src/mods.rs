//! The small game mods, and what they need to work. Of what is in a game's folder already,
//! nothing is ever replaced or deleted, except this project's own files.
use crate::{minecraft, windows::{download, sha256, Key}, App};
use serde_json::{json, Value};
use std::{env, fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, sync::Arc, thread};

struct Mod { name: &'static str, file: &'static [u8], place: &'static str, needs: Need }
/// What loads a mod: a project on GitHub, the file to get there, the folder in it that
/// matters, and which files of that. `heart` is how to tell that it is installed.
struct Need { name: &'static str, repo: &'static str, starts: &'static str, ends: &'static str, inside: &'static str, only: &'static [&'static str], heart: &'static [&'static str], /** What starts it. Another mod loader may have one with the same name. */ rival: &'static str }

const MODS: [Mod; 2] = [
    Mod { name: "Cyberpunk 2077", file: include_bytes!("../../mods/cyberpunk/companion_wanted/init.lua"), place: "bin/x64/plugins/cyber_engine_tweaks/mods/companion_wanted/init.lua",
        needs: Need { name: "Cyber Engine Tweaks", repo: "maximegmd/CyberEngineTweaks", starts: "cet_", ends: ".zip", inside: "", only: &["bin/x64/"], heart: &["bin/x64/plugins/cyber_engine_tweaks.asi"], rival: "bin/x64/version.dll" } },
    // Without the rest of VISE, such as its cheat menu and its own mouse control.
    Mod { name: "GTA 6", file: include_bytes!("../../mods/gta6/companion_wanted.luau"), place: "scripts/companion_wanted.luau",
        needs: Need { name: "VISE", repo: "letilav0/VISE", starts: "VISE-Runner-Bundle-", ends: "-windows-x64.zip", inside: "*", only: &["xinput1_4.dll", "vise_core.dll", "ViceHook.dll", "vise.ini", "profiles/", "plugins/vise-luau.asi", "licenses/VISE.txt", "licenses/Luau.txt", "licenses/vicehook.txt"],
            heart: &["vise_core.dll", "plugins/vise-luau.asi"], rival: "xinput1_4.dll" } },
];
const CRAFT: &str = "Minecraft";
const MOST: usize = 150_000_000; // bytes

/// What is being installed, by the mod's name: how far it is, and what went wrong.
#[derive(Default)]
pub struct Job { step: &'static str, error: Option<String> }
pub type Jobs = std::collections::BTreeMap<&'static str, Job>;
pub fn jobs(all: &Jobs) -> Value {
    all.iter().map(|(name, j)| (name.to_string(), json!({"step": j.step, "error": j.error}))).collect::<serde_json::Map<_, _>>().into()
}

/// Every folder Steam keeps games in.
fn libraries() -> Vec<PathBuf> {
    let Some(steam) = Key::user(r"Software\Valve\Steam").and_then(|k| k.text("SteamPath")) else { return vec![] };
    let list = fs::read_to_string(Path::new(&steam).join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let more = list.lines().filter_map(|l| l.trim().strip_prefix("\"path\"")).map(|p| p.trim().trim_matches('"').replace("\\\\", "\\").into());
    [PathBuf::from(&steam)].into_iter().chain(more).collect()
}

/// The folder of the game, or of what runs it.
fn home(m: &Mod) -> Option<PathBuf> {
    if m.name == "GTA 6" {
        let own = env::var_os("VODKA_DIR").map(PathBuf::from).or_else(|| Some(Path::new(&env::var_os("LOCALAPPDATA")?).join("VODKA")))?;
        return Some(own).filter(|f| f.join("vodka.exe").is_file());
    }
    env::var_os("CYBERPUNK_DIR").map(PathBuf::from).into_iter().chain(libraries().into_iter().map(|l| l.join("steamapps/common/Cyberpunk 2077")))
        .find(|f| f.join("bin/x64/Cyberpunk2077.exe").is_file())
}

impl Need {
    fn there(&self, home: &Path) -> bool { self.heart.iter().all(|f| home.join(f).is_file()) }
    /// Half of it, or something else in its place. Adding files to that would only break it.
    fn blocked(&self, home: &Path) -> bool {
        !self.there(home) && self.heart.iter().chain([&self.rival]).any(|f| home.join(f).exists())
    }
}

/// `found` says whether there is a game to install it in, `ready` whether what it needs is there.
pub fn status() -> Value {
    let mut out: Vec<Value> = MODS.iter().map(|m| {
        let home = home(m);
        let there = home.as_ref().and_then(|h| fs::read(h.join(m.place)).ok());
        let ready = home.as_ref().is_some_and(|h| m.needs.there(h));
        json!({"name": m.name, "needs": m.needs.name, "from": format!("https://github.com/{}", m.needs.repo), "found": home.is_some(), "ready": ready,
            "blocked": home.as_ref().is_some_and(|h| m.needs.blocked(h)), "installed": there.is_some(), "current": there.as_deref() == Some(m.file)})
    }).collect();
    if let Some(h) = minecraft::Homes::here() {
        let places = minecraft::places(&h);
        out.push(json!({"name": CRAFT, "needs": "Fabric", "from": "https://fabricmc.net", "found": !places.is_empty() || minecraft::bare(&h), "ready": !places.is_empty(), "blocked": false,
            "installed": places.iter().any(|p| p.installed()), "current": places.iter().all(|p| p.installed() && p.current()),
            "places": places.iter().map(|p| json!({"name": p.name, "launcher": p.launcher, "installed": p.installed()})).collect::<Vec<_>>()}));
    }
    out.into()
}

/// Installs or removes a mod. When what it needs has to be fetched first, that goes on by itself.
pub fn change(app: &Arc<App>, name: &str, install: bool) -> Result<(), String> {
    let name = MODS.iter().map(|m| m.name).chain([CRAFT]).find(|n| *n == name).ok_or("There is no such mod")?;
    let ready = status().as_array().into_iter().flatten().any(|m| m["name"] == name && m["ready"] == true);
    {
        let mut jobs = app.jobs.lock().unwrap();
        if jobs.get(name).is_some_and(|j| !j.step.is_empty()) { return Ok(()) }
        jobs.insert(name, Job { step: if install && !ready { "fetching" } else { "" }, error: None });
    }
    if ready || !install { return put_in(name, install) }
    let app = app.clone();
    thread::spawn(move || {
        let done = get(&app, name).and_then(|_| put_in(name, true));
        app.jobs.lock().unwrap().insert(name, Job { step: "", error: done.err() });
    });
    Ok(())
}

fn put_in(name: &str, install: bool) -> Result<(), String> {
    let Some(m) = MODS.iter().find(|m| m.name == name) else {
        return minecraft::change(&minecraft::places(&minecraft::Homes::here().ok_or("Windows did not say where Minecraft is")?), install);
    };
    let target = home(m).ok_or(format!("{} was not found", m.name))?.join(m.place);
    put(&target, install.then_some(m.file)).map_err(|e| e.to_string())
}

// ------------------------------------------------------------ what a mod needs
fn get(app: &App, name: &str) -> Result<(), String> {
    let Some(m) = MODS.iter().find(|m| m.name == name) else {
        return minecraft::add_fabric(&minecraft::Homes::here().ok_or("Windows did not say where Minecraft is")?);
    };
    let home = home(m).ok_or(format!("{} was not found", m.name))?;
    if m.needs.blocked(&home) { return Err(format!("Another version of {} or another mod loader is in the way", m.needs.name)) }
    // In a folder of its own, that is gone afterwards.
    let work = app.folder().join("download").join(m.needs.starts.trim_end_matches(['-', '_']));
    let _ = fs::remove_dir_all(&work);
    let done = fetch(&m.needs, &work).and_then(|from| {
        app.jobs.lock().unwrap().insert(m.name, Job { step: "installing", error: None });
        add(&from, &home, m.needs.only).map_err(|e| format!("It could not be put in the game's folder: {e}"))
    });
    let _ = fs::remove_dir_all(&work);
    done.and_then(|_| if m.needs.there(&home) { Ok(()) } else { Err(format!("{} looks different than expected, so it may not work", m.needs.name)) })
}

/// The newest one from its makers: where it is, and its checksum.
fn newest(n: &Need, answer: &str) -> Option<(String, String)> {
    let r: Value = serde_json::from_str(answer).ok()?;
    let asset = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|f| f.starts_with(n.starts) && f.ends_with(n.ends)))?;
    let path = asset["browser_download_url"].as_str()?.strip_prefix("https://github.com")?.to_string();
    let sum = asset["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    (path.starts_with(&format!("/{}/releases/download/", n.repo)) && sum.len() == 64).then_some((path, sum))
}

/// Downloads it, checks it and unpacks it. Returns the folder with what matters.
fn fetch(n: &Need, work: &Path) -> Result<PathBuf, String> {
    let answer = download("api.github.com", &format!("/repos/{}/releases/latest", n.repo), 2_000_000).ok_or("Can't reach GitHub right now")?;
    let (path, sum) = newest(n, &String::from_utf8_lossy(&answer)).ok_or(format!("{} was not on GitHub as expected", n.name))?;
    let file = download("github.com", &path, MOST).ok_or("The download did not finish. Try again")?;
    if sha256(&file).as_deref() != Some(&sum) { return Err("The download was damaged. Try again".into()) }
    let out = work.join("out");
    let failed = |e: std::io::Error| format!("It could not be unpacked: {e}");
    fs::create_dir_all(&out).map_err(failed)?;
    fs::write(work.join("file.zip"), &file).map_err(failed)?;
    let tar = env::var("SystemRoot").unwrap_or(r"C:\Windows".into()) + r"\System32\tar.exe"; // comes with Windows
    let done = Command::new(tar).arg("-xf").arg(work.join("file.zip")).arg("-C").arg(&out).creation_flags(0x0800_0000 /* no window */).status().map_err(failed)?;
    if !done.success() { return Err("It could not be unpacked".into()) }
    if n.inside.is_empty() { return Ok(out) }
    fs::read_dir(&out).map_err(failed)?.flatten().map(|e| e.path()).find(|p| p.is_dir()).ok_or("The download was empty".into())
}

/// Copies the files that match and are not there yet. When one fails, those before it go again.
fn add(from: &Path, to: &Path, only: &[&str]) -> std::io::Result<()> {
    fn walk(at: &Path, base: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
        for e in fs::read_dir(at)?.flatten() {
            let kind = e.file_type()?;
            if kind.is_dir() { walk(&e.path(), base, out)? } else if kind.is_file() { out.push(e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/")) }
        }
        Ok(())
    }
    let (mut files, mut made) = (Vec::new(), Vec::new());
    walk(from, from, &mut files)?;
    for f in files.iter().filter(|f| only.iter().any(|o| if o.ends_with('/') { f.starts_with(o) } else { f == o })) {
        let target = to.join(f);
        if target.exists() { continue }
        if let Err(e) = fs::create_dir_all(target.parent().unwrap()).and_then(|_| { made.push(target.clone()); fs::copy(from.join(f), &target) }) {
            for m in made { let _ = fs::remove_file(m); }
            return Err(e);
        }
    }
    Ok(())
}

fn put(target: &Path, file: Option<&[u8]>) -> std::io::Result<()> {
    let folder = target.parent().unwrap();
    if let Some(file) = file {
        fs::create_dir_all(folder)?;
        return fs::write(target, file);
    }
    if target.exists() { fs::remove_file(target)? }
    if folder.file_name().is_some_and(|n| n == "companion_wanted") && folder.is_dir() {
        for made in ["state.txt", "wanted.txt"] { let _ = fs::remove_file(folder.join(made)); }
        // Take the folder too, if all that is left is what Cyber Engine Tweaks made for this mod.
        let own = |p: PathBuf| p.file_name().is_some_and(|n| n == "db.sqlite3") || p.extension().is_some_and(|e| e == "log");
        if fs::read_dir(folder)?.flatten().all(|f| own(f.path())) { fs::remove_dir_all(folder)? }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_its_own_files() {
        let folder = env::temp_dir().join(format!("companion-mods-{}", std::process::id())).join("companion_wanted");
        let target = folder.join("init.lua");
        put(&target, Some(b"x")).unwrap();
        for f in ["state.txt", "db.sqlite3", "a.log", "mine.txt"] { fs::write(folder.join(f), "").unwrap() }
        put(&target, None).unwrap();
        assert!(!target.exists() && !folder.join("state.txt").exists() && folder.join("mine.txt").exists());
        fs::remove_file(folder.join("mine.txt")).unwrap();
        put(&target, None).unwrap();
        assert!(!folder.exists());
        fs::remove_dir(folder.parent().unwrap()).unwrap();
    }

    #[test]
    fn only_adds_what_is_missing() {
        let at = env::temp_dir().join(format!("grodd-needs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        let (from, to, n) = (at.join("from"), at.join("to"), &MODS[1].needs);
        let write = |f: PathBuf, text: &str| { fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, text).unwrap() };
        for f in ["xinput1_4.dll", "vise_core.dll", "vise.ini", "profiles/a/b.json", "plugins/vise-luau.asi", "plugins/vise-menu.asi", "Install.cmd"] { write(from.join(f), "new") }
        write(to.join("vise.ini"), "mine");
        assert!(!n.there(&to) && !n.blocked(&to));
        add(&from, &to, n.only).unwrap();
        assert!(n.there(&to) && to.join("profiles/a/b.json").is_file() && !to.join("plugins/vise-menu.asi").exists() && !to.join("Install.cmd").exists());
        assert_eq!(fs::read_to_string(to.join("vise.ini")).unwrap(), "mine");
        fs::remove_file(to.join("vise_core.dll")).unwrap();
        assert!(n.blocked(&to), "half of it, or another loader");
        fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn only_from_its_makers() {
        let sum = "ab".repeat(32);
        let answer = |name: &str, url: &str| json!({"assets": [{"name": "SHA256SUMS.txt"}, {"name": name, "digest": format!("sha256:{sum}"), "browser_download_url": url}]}).to_string();
        let n = &MODS[1].needs;
        let good = "https://github.com/letilav0/VISE/releases/download/v1/VISE-Runner-Bundle-1-windows-x64.zip";
        assert_eq!(newest(n, &answer("VISE-Runner-Bundle-1-windows-x64.zip", good)), Some(("/letilav0/VISE/releases/download/v1/VISE-Runner-Bundle-1-windows-x64.zip".into(), sum.clone())));
        assert_eq!(newest(n, &answer("VISE-Runner-Bundle-1-windows-x64.zip", "https://github.com/someone/VISE/releases/download/v1/x.zip")), None);
        assert_eq!(newest(n, &answer("VISE-Developer-SDK-1-windows-x64.zip", good)), None);
    }

    /// Gets the real ones from GitHub. Run with: cargo test really_fetches -- --ignored
    #[test]
    #[ignore]
    fn really_fetches() {
        for m in &MODS {
            let at = env::temp_dir().join(format!("grodd-real-{}-{}", m.needs.starts.len(), std::process::id()));
            let from = fetch(&m.needs, &at.join("work")).unwrap();
            add(&from, &at.join("game"), m.needs.only).unwrap();
            assert!(m.needs.there(&at.join("game")), "{}", m.name);
            let mut n = 0;
            fn count(p: &Path, n: &mut usize) { for e in fs::read_dir(p).unwrap().flatten() { if e.path().is_dir() { count(&e.path(), n) } else { *n += 1; if *n < 12 { println!("  {}", e.path().display()) } } } }
            count(&at.join("game"), &mut n);
            println!("{}: {n} files", m.needs.name);
            fs::remove_dir_all(at).unwrap();
        }
    }
}
