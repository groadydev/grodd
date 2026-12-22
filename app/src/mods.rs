//! The two small game mods. Only this project's own files are written or deleted.
use crate::windows::Key;
use serde_json::{json, Value};
use std::{env, fs, path::{Path, PathBuf}};

struct Mod { name: &'static str, needs: &'static str, file: &'static [u8], place: &'static str }

const MODS: [Mod; 2] = [
    Mod { name: "Cyberpunk 2077", needs: "Cyber Engine Tweaks", file: include_bytes!("../../mods/cyberpunk/companion_wanted/init.lua"), place: "mods/companion_wanted/init.lua" },
    Mod { name: "GTA 6", needs: "VODKA with VISE", file: include_bytes!("../../mods/gta6/companion_wanted.luau"), place: "companion_wanted.luau" },
];

/// Every folder Steam keeps games in.
fn libraries() -> Vec<PathBuf> {
    let Some(steam) = Key::user(r"Software\Valve\Steam").and_then(|k| k.text("SteamPath")) else { return vec![] };
    let list = fs::read_to_string(Path::new(&steam).join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let more = list.lines().filter_map(|l| l.trim().strip_prefix("\"path\"")).map(|p| p.trim().trim_matches('"').replace("\\\\", "\\").into());
    [PathBuf::from(&steam)].into_iter().chain(more).collect()
}

/// The folder the mod goes in, if what it needs is installed.
fn home(m: &Mod) -> Option<PathBuf> {
    let found = if m.name == "GTA 6" {
        vec![env::var_os("VODKA_DIR").map(PathBuf::from).or_else(|| Some(Path::new(&env::var_os("LOCALAPPDATA")?).join("VODKA")))?.join("scripts")]
    } else {
        env::var_os("CYBERPUNK_DIR").map(PathBuf::from).into_iter()
            .chain(libraries().into_iter().map(|l| l.join("steamapps/common/Cyberpunk 2077")))
            .map(|g| g.join("bin/x64/plugins/cyber_engine_tweaks")).collect()
    };
    found.into_iter().find(|f| f.is_dir())
}

pub fn status() -> Value {
    MODS.iter().map(|m| {
        let home = home(m);
        let there = home.as_ref().and_then(|h| fs::read(h.join(m.place)).ok());
        json!({"name": m.name, "needs": m.needs, "found": home.is_some(), "installed": there.is_some(), "current": there.as_deref() == Some(m.file)})
    }).collect()
}

pub fn change(name: &str, install: bool) -> Result<(), String> {
    let m = MODS.iter().find(|m| m.name == name).ok_or("There is no such mod")?;
    let target = home(m).ok_or(format!("{} was not found", m.needs))?.join(m.place);
    put(&target, install.then_some(m.file)).map_err(|e| e.to_string())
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
}
