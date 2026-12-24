//! Finds every Minecraft with a mod loader, whatever launcher it belongs to, and puts the
//! mod in. The same file works on Fabric, Quilt, Forge and NeoForge.
use crate::os::{fetch, look, today, Today};
use serde_json::{json, Value};
#[cfg(any(windows, test))]
use std::env;
use std::{fs, path::{Path, PathBuf}};

pub const MOD: &[u8] = include_bytes!("../../mods/minecraft/grodd.jar");
const FILE: &str = "grodd.jar";
/// What some launchers call a mod that is switched off.
const RESTING: &str = "grodd.jar.disabled";
const LOADERS: [&str; 4] = ["fabric", "quilt", "forge", "neoforge"];

/// A folder that a modded Minecraft runs in.
#[derive(Clone, PartialEq, Debug)]
pub struct Place { pub launcher: &'static str, pub name: String, folder: PathBuf }

/// Where things are kept for this account. Windows has two places for programs.
pub struct Homes { pub roaming: PathBuf, pub local: PathBuf, pub user: PathBuf, /** Of Minecraft's own launcher. */ pub official: PathBuf }
impl Homes {
    pub fn here() -> Option<Homes> {
        #[cfg(windows)]
        {
            let get = |key| env::var_os(key).map(PathBuf::from);
            let roaming = get("APPDATA")?;
            Some(Homes { official: roaming.join(".minecraft"), roaming, local: get("LOCALAPPDATA")?, user: get("USERPROFILE")? })
        }
        #[cfg(unix)]
        {
            let (user, data) = (crate::os::home()?, crate::os::data()?);
            Some(Homes { official: if cfg!(target_os = "macos") { data.join("minecraft") } else { user.join(".minecraft") }, roaming: data.clone(), local: data, user })
        }
    }
    fn official(&self) -> PathBuf { self.official.clone() }
}

fn read(path: impl AsRef<Path>) -> Value {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}
fn folders(path: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    all.sort();
    all
}
fn named(path: &Path) -> String { path.file_name().unwrap_or_default().to_string_lossy().into_owned() }
fn setting(path: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty())
}

pub fn places(h: &Homes) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut add = |launcher, name: String, folder: PathBuf| {
        if !out.iter().any(|p| p.folder == folder) { out.push(Place { launcher, name, folder }) }
    };
    // Prism and the ones it comes from say which loader there is.
    for (launcher, home, file) in [("Prism Launcher", "PrismLauncher", "prismlauncher.cfg"), ("PolyMC", "PolyMC", "polymc.cfg"), ("MultiMC", "MultiMC", "multimc.cfg")] {
        for home in [h.roaming.join(home), h.local.join("Programs").join(home), h.user.join("Desktop").join(home), h.user.join("Downloads").join(home), PathBuf::from("C:\\").join(home), h.user.join(".var/app/org.prismlauncher.PrismLauncher/data").join(home)] {
            let own = setting(&home.join(file), "InstanceDir").unwrap_or("instances".into());
            for i in folders(&home.join(own)) {
                let parts = read(i.join("mmc-pack.json"));
                let loader = ["net.fabricmc.fabric-loader", "org.quiltmc.quilt-loader", "net.minecraftforge", "net.neoforged"];
                if !parts["components"].as_array().into_iter().flatten().any(|c| loader.iter().any(|l| c["uid"] == *l)) { continue }
                let inside = [".minecraft", "minecraft"].map(|f| i.join(f)).into_iter().find(|f| f.is_dir()).unwrap_or(i.join("minecraft"));
                add(launcher, setting(&i.join("instance.cfg"), "name").unwrap_or(named(&i)), inside);
            }
        }
    }
    // The others make a mods folder when there is a loader.
    for (launcher, home, inside) in [
        ("CurseForge", h.user.join("curseforge/minecraft/Instances"), ""), ("CurseForge", h.user.join("Documents/curseforge/minecraft/Instances"), ""),
        ("CurseForge", h.user.join("Documents/Curse/Minecraft/Instances"), ""),
        ("Modrinth App", h.roaming.join("ModrinthApp/profiles"), ""), ("Modrinth App", h.roaming.join("com.modrinth.theseus/profiles"), ""),
        ("ATLauncher", h.roaming.join("ATLauncher/instances"), ""), ("GDLauncher", h.roaming.join("gdlauncher_next/instances"), ""),
        ("GDLauncher", h.roaming.join("gdlauncher_carbon/data/instances"), "instance"), ("Technic Launcher", h.roaming.join(".technic/modpacks"), ""),
        ("FTB App", h.local.join(".ftba/instances"), ""), ("FTB App", h.user.join(".ftba/instances"), ""),
    ] {
        for i in folders(&home) {
            let folder = if inside.is_empty() { i.clone() } else { i.join(inside) };
            if folder.join("mods").is_dir() { add(launcher, named(&i), folder) }
        }
    }
    // Minecraft's own launcher keeps everything in one folder, unless a profile has another.
    let official = h.official();
    let versions: Vec<String> = folders(&official.join("versions")).iter().map(|v| named(v).to_lowercase()).collect();
    let modded = |v: &str| LOADERS.iter().any(|l| v.to_lowercase().contains(l));
    if versions.iter().any(|v| modded(v)) { add("Minecraft Launcher", "Minecraft".into(), official.clone()) }
    for file in PROFILES {
        for (_, p) in read(official.join(file))["profiles"].as_object().into_iter().flatten() {
            let text = |key: &str| p[key].as_str().unwrap_or("");
            let folder = PathBuf::from(text("gameDir"));
            if modded(text("lastVersionId")) && folder.is_dir() { add("Minecraft Launcher", text("name").into(), folder) }
        }
    }
    out
}

/// Whether Minecraft is here, but nothing that can load a mod.
pub fn bare(h: &Homes) -> bool {
    PROFILES.iter().any(|f| h.official().join(f).is_file()) && places(h).is_empty()
}

impl Place {
    fn file(&self) -> PathBuf { self.folder.join("mods").join(FILE) }
    pub fn installed(&self) -> bool { self.file().is_file() || self.folder.join("mods").join(RESTING).is_file() }
    /// Installed, and the newest. One that is switched off stays as it is.
    pub fn current(&self) -> bool { fs::read(self.file()).map_or(self.installed(), |f| f == MOD) }
    pub fn change(&self, install: bool) -> std::io::Result<()> {
        if install {
            if self.current() { return Ok(()) }
            fs::create_dir_all(self.folder.join("mods"))?;
            return fs::write(self.file(), MOD);
        }
        for f in [self.file(), self.folder.join("mods").join(RESTING)] { if f.is_file() { fs::remove_file(f)? } }
        Ok(())
    }
}

/// In every one of them. Goes on when one fails, and tells about it.
pub fn change(places: &[Place], install: bool) -> Result<(), String> {
    let failed: Vec<&str> = places.iter().filter(|p| p.change(install).is_err()).map(|p| &*p.name).collect();
    if failed.is_empty() { Ok(()) } else { Err(format!("Close Minecraft first, then try again. It is using the file in {}", failed.join(", "))) }
}

// ------------------------------------------------------------------- Fabric
/// The second one is for the launcher from the Microsoft Store.
const PROFILES: [&str; 2] = ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"];
const META: &str = "meta.fabricmc.net";

/// The Minecraft you played last, or else the newest.
fn version(home: &Path) -> Option<String> {
    let newest = |kind: &str| read(home.join("versions/version_manifest_v2.json"))["latest"][kind].as_str().map(String::from);
    let mut last: Vec<(String, String)> = PROFILES.iter().flat_map(|f| read(home.join(f))["profiles"].as_object().cloned().unwrap_or_default()).map(|(_, p)| {
        let text = |key: &str| p[key].as_str().unwrap_or("").to_string();
        (text("lastUsed"), text("lastVersionId"))
    }).collect();
    last.sort();
    match last.pop().map(|l| l.1).as_deref() { Some("latest-snapshot") => newest("snapshot"), None | Some("" | "latest-release") => newest("release"), Some(v) => Some(v.into()) }
}

/// Adds Fabric to Minecraft's own launcher, the way Fabric's installer does: a version,
/// and a profile that starts it. The launcher gets the rest itself.
pub fn add_fabric(h: &Homes) -> Result<(), String> {
    if look().open.iter().any(|p| ["minecraftlauncher.exe", "minecraft.exe", "minecraft-launcher", "launcher"].contains(&&*p.exe.to_lowercase())) { return Err("Close the Minecraft Launcher first, then try again".into()) }
    let home = h.official();
    let game = version(&home).filter(|v| v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))).ok_or("Start Minecraft once in its launcher first, then try again")?;
    let answer = |path: String| fetch(META, &path).ok_or("Can't reach Fabric right now").and_then(|t| serde_json::from_str::<Value>(&t).map_err(|_| "Fabric gave a strange answer"));
    let all = answer(format!("/v2/versions/loader/{game}"))?;
    let loader = all.as_array().into_iter().flatten().map(|l| &l["loader"]).find(|l| l["stable"] == true).or(all[0].get("loader"));
    let loader = loader.and_then(|l| l["version"].as_str()).ok_or(format!("Fabric does not work with Minecraft {game} yet"))?;
    let profile = answer(format!("/v2/versions/loader/{game}/{loader}/profile/json"))?;
    write_fabric(&home, &game, &profile, today()).map_err(|e| format!("Fabric could not be added: {e}"))
}

fn write_fabric(home: &Path, game: &str, profile: &Value, t: Today) -> std::io::Result<()> {
    let id = profile["id"].as_str().filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b)) && id.starts_with("fabric-loader-")).ok_or(std::io::Error::other("a strange answer"))?;
    let folder = home.join("versions").join(id);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join(format!("{id}.json")), profile.to_string())?;
    let now = format!("{}-{:02}-{:02}T{:02}:{:02}:00.000Z", t.year, t.month, t.day, t.hour, t.minute);
    for file in PROFILES.map(|f| home.join(f)) {
        let mut all = read(&file);
        if !all["profiles"].is_object() { continue }
        let own = &mut all["profiles"][format!("fabric-loader-{game}")];
        if own.is_null() { *own = json!({"name": format!("Fabric {game}"), "type": "custom", "created": now, "lastUsed": now, "icon": "Furnace"}) }
        own["lastVersionId"] = id.into();
        // First next to it, so that a full disk does not leave half a file.
        let new = file.with_extension("grodd");
        fs::write(&new, serde_json::to_string_pretty(&all)?)?;
        fs::rename(&new, &file)?;
    }
    fs::create_dir_all(home.join("mods"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> (PathBuf, Homes) {
        let at = env::temp_dir().join(format!("grodd-minecraft-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        (at.clone(), Homes { roaming: at.join("roaming"), local: at.join("local"), user: at.join("user"), official: at.join("roaming/.minecraft") })
    }
    fn put(path: PathBuf, text: &str) { fs::create_dir_all(path.parent().unwrap()).unwrap(); fs::write(path, text).unwrap() }

    #[test]
    fn finds_every_launcher() {
        let (at, h) = home("places");
        assert!(places(&h).is_empty() && !bare(&h));
        let prism = h.roaming.join("PrismLauncher");
        put(prism.join("prismlauncher.cfg"), "[General]\nInstanceDir=mine\n");
        for (i, uid) in [("a", "net.fabricmc.fabric-loader"), ("b", "net.minecraft"), ("c", "net.neoforged")] { put(prism.join("mine").join(i).join("mmc-pack.json"), &format!(r#"{{"components":[{{"uid":"net.minecraft"}},{{"uid":"{uid}"}}]}}"#)) }
        put(prism.join("mine/a/instance.cfg"), "[General]\nname=My pack\n");
        put(prism.join("mine/a/.minecraft/options.txt"), "");
        put(h.user.join("curseforge/minecraft/Instances/Big pack/mods/x.jar"), "");
        put(h.user.join("curseforge/minecraft/Instances/Plain/options.txt"), "");
        put(h.roaming.join("ModrinthApp/profiles/Fast/mods/x.jar"), "");
        put(h.roaming.join("gdlauncher_carbon/data/instances/One/instance/mods/x.jar"), "");
        put(h.roaming.join(".minecraft/versions/1.20.1-forge-47.2.0/x.json"), "");
        let own = at.join("own"); fs::create_dir_all(&own).unwrap();
        put(h.roaming.join(".minecraft/launcher_profiles.json"), &json!({"profiles": {"x": {"name": "Quilted", "lastVersionId": "quilt-loader-0.2-1.21", "gameDir": own}, "y": {"name": "Plain", "lastVersionId": "1.21", "gameDir": at}}}).to_string());
        let all = places(&h);
        assert_eq!(all.iter().map(|p| (p.launcher, &*p.name)).collect::<Vec<_>>(), [("Prism Launcher", "My pack"), ("Prism Launcher", "c"), ("CurseForge", "Big pack"), ("Modrinth App", "Fast"), ("GDLauncher", "One"), ("Minecraft Launcher", "Minecraft"), ("Minecraft Launcher", "Quilted")]);
        assert!(!all.iter().any(Place::installed));
        change(&all, true).unwrap();
        assert!(all.iter().all(|p| p.installed() && p.current()) && prism.join("mine/a/.minecraft/mods/grodd.jar").is_file() && own.join("mods/grodd.jar").is_file());
        fs::write(all[0].file(), "older").unwrap();
        assert!(all[0].installed() && !all[0].current());
        fs::rename(all[1].file(), all[1].file().with_file_name(RESTING)).unwrap();
        change(&all, true).unwrap();
        assert!(all[0].current() && all[1].current() && !all[1].file().exists(), "one that is switched off stays so");
        change(&all, false).unwrap();
        assert!(!all.iter().any(Place::installed) && h.user.join("curseforge/minecraft/Instances/Big pack/mods/x.jar").is_file());
        fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn adds_fabric() {
        let (at, h) = home("fabric");
        let mc = h.official();
        put(mc.join(PROFILES[0]), r#"{"profiles":{"a":{"lastUsed":"2026-01-01T00:00:00.000Z","lastVersionId":"1.20.1","name":"Old"},"b":{"lastUsed":"2026-05-01T00:00:00.000Z","lastVersionId":"latest-release"}},"settings":{"keep":true}}"#);
        put(mc.join("versions/version_manifest_v2.json"), r#"{"latest":{"release":"26.3","snapshot":"26w50a"}}"#);
        assert!(bare(&h));
        assert_eq!(version(&mc).as_deref(), Some("26.3"));
        let t = Today { hour: 1, minute: 2, weekday: 4, day: 24, month: 12, year: 2026 };
        assert!(write_fabric(&mc, "26.3", &json!({"id": "../../x"}), t).is_err());
        write_fabric(&mc, "26.3", &json!({"id": "fabric-loader-0.20.1-26.3", "inheritsFrom": "26.3"}), t).unwrap();
        let p = read(mc.join(PROFILES[0]));
        assert_eq!((p["profiles"]["fabric-loader-26.3"]["lastVersionId"].as_str(), p["profiles"]["a"]["name"].as_str(), p["settings"]["keep"].as_bool()), (Some("fabric-loader-0.20.1-26.3"), Some("Old"), Some(true)));
        assert!(!bare(&h) && !mc.join(PROFILES[1]).exists());
        assert_eq!(places(&h)[0].folder, mc);
        fs::remove_dir_all(at).unwrap();
    }
}
