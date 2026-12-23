//! Finds new versions on GitHub and installs them. It looks by itself, but only
//! installs when asked to.
use crate::windows::{download, sha256};
use crate::App;
use serde_json::{json, Value};
use std::{env, fs, path::{Path, PathBuf}, process::Command, sync::Arc, thread::sleep, time::{Duration, Instant}};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SETUP: &str = "Grodd.Setup.exe";
/// The project by its number, which stays the same when the project gets another name.
const LATEST: &str = "/repositories/1507105180/releases/latest";
const DOWNLOADS: [&str; 2] = ["https://github.com/groadydev/grodd/releases/download/", "https://github.com/groadydev/desktop-companion/releases/download/"];
/// An answer from GitHub is good for this long when you open the page about updates.
const RECENT: Duration = Duration::from_secs(120);
const MOST: usize = 50_000_000; // bytes, far more than an installer needs

/// A version on GitHub.
#[derive(Clone, PartialEq, Debug)]
struct Release { version: String, notes: String, url: String, sha256: String }

/// The last answer from GitHub, and what is going on right now.
#[derive(Default)]
pub struct Update { latest: Option<Release>, answered: Option<Instant>, step: &'static str, error: Option<String> }

fn number(version: &str) -> Option<[u32; 3]> {
    let parts = version.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u32>>>()?;
    parts.try_into().ok()
}

fn ours(url: &str) -> bool { DOWNLOADS.iter().any(|d| url.starts_with(d)) }

/// Reads GitHub's answer. Only our own installer, with a checksum, will do.
fn read(answer: &str) -> Option<Release> {
    let r: Value = serde_json::from_str(answer).ok()?;
    let version = r["tag_name"].as_str()?.trim_start_matches('v').to_string();
    number(&version)?;
    let setup = r["assets"].as_array()?.iter().find(|a| a["name"] == SETUP)?;
    let sha256 = setup["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    let url = setup["browser_download_url"].as_str()?;
    let good = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()) && ours(url);
    let notes = r["body"].as_str().unwrap_or("").chars().take(6000).collect();
    good.then(|| Release { version, notes, url: url.into(), sha256 })
}

/// The program's folder, if the installer put it there.
fn installed() -> Option<PathBuf> {
    let folder = env::current_exe().ok()?.parent()?.to_path_buf();
    folder.join("unins000.exe").is_file().then_some(folder)
}

impl Update {
    fn newer(&self) -> Option<&Release> {
        self.latest.as_ref().filter(|r| number(&r.version) > number(VERSION))
    }
    fn recent(&self) -> bool { self.answered.is_some_and(|at| at.elapsed() < RECENT) }
    pub fn status(&self) -> Value {
        let new = self.newer();
        json!({
            "version": VERSION, "new": new.map(|r| &r.version), "notes": new.map(|r| &r.notes), "asked": self.latest.is_some(),
            "step": self.step, "error": self.error, "installed": installed().is_some(),
        })
    }
}

/// Looks when the app starts and a few times a day after that, so the button says Update
/// before you get there. Wi-Fi is often late when the PC has just started, so without an
/// answer it soon tries again.
pub fn run(app: &App) {
    let _ = fs::remove_file(app.folder().join("update").join(SETUP)); // from the last update
    let mut soon = [60, 300, 1800].into_iter();
    loop {
        let wait = if look(app) { 6 * 3600 } else { soon.next().unwrap_or(3600) };
        sleep(Duration::from_secs(wait));
    }
}

/// Makes sure that the newest version is known, without a word when GitHub does not answer.
pub fn look(app: &App) -> bool {
    let recent = app.update.lock().unwrap().recent();
    recent || check(app, true)
}

/// Only one thing at a time.
fn begin(app: &App, step: &'static str) -> bool {
    let mut u = app.update.lock().unwrap();
    if !u.step.is_empty() { return false }
    (u.step, u.error) = (step, None);
    true
}
fn end(app: &App, error: Option<&str>) {
    let mut u = app.update.lock().unwrap();
    (u.step, u.error) = ("", error.map(String::from));
}

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs()) }

/// GitHub only answers so often in an hour, for everybody on the same connection
/// together. This says when it will again, if that is the problem.
fn busy(answer: &str, now: u64) -> Option<String> {
    let r: Value = serde_json::from_str(answer).ok()?;
    let core = &r["resources"]["core"];
    if core["remaining"].as_u64()? > 0 { return None }
    let minutes = core["reset"].as_u64()?.saturating_sub(now).div_ceil(60).clamp(1, 60);
    Some(format!("GitHub is busy. Try again in {minutes} minute{}", if minutes == 1 { "" } else { "s" }))
}

/// GitHub keeps its answers for a while, and gives the first one who asks after that
/// the old one. It has none for a question that nobody asked before.
fn question() -> String {
    let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis());
    format!("{LATEST}?now={now}")
}

fn ask(app: &App) -> bool {
    let answer = download("api.github.com", &question(), 1_000_000);
    let Some(latest) = answer.and_then(|a| read(&String::from_utf8_lossy(&a))) else { return false };
    let mut u = app.update.lock().unwrap();
    (u.latest, u.answered) = (Some(latest), Some(Instant::now()));
    true
}

/// Asks GitHub what the newest version is. Tells whether it answered. A quiet check
/// does not mention it when it did not.
pub fn check(app: &App, quiet: bool) -> bool {
    if !begin(app, "checking") { return false }
    let answered = ask(app);
    let error = (!answered && !quiet).then(|| {
        let limit = download("api.github.com", "/rate_limit", 100_000); // asking this is always allowed
        busy(&String::from_utf8_lossy(&limit.unwrap_or_default()), now()).unwrap_or_else(|| "Can't reach GitHub right now".into())
    });
    end(app, error.as_deref());
    answered
}

/// Downloads the new version, checks it, and lets its installer take over.
pub fn install(app: Arc<App>) {
    let Some(home) = installed() else { return };
    if app.update.lock().unwrap().newer().is_none() || !begin(&app, "downloading") { return }
    // An even newer one may have come out since. Then that is the one to get.
    ask(&app);
    let Some(new) = app.update.lock().unwrap().newer().cloned() else { return end(&app, None) };
    let error = match fetch(&new, &app.folder().join("update")) {
        Err(error) => error,
        Ok(setup) => {
            app.update.lock().unwrap().step = "installing";
            #[cfg(debug_assertions)] // the test edition must not install the real one
            let setup = env::var_os("COMPANION_SETUP").map_or(setup, PathBuf::from);
            let started = Command::new(&setup)
                .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/REOPEN=1"]).arg(format!("/DIR={}", home.display())).spawn();
            match started.map(|mut s| s.wait()) {
                Err(_) => "Windows did not let the installer start",
                Ok(_) => "The update was not installed", // it closes this program when all is well
            }
        }
    };
    end(&app, Some(error));
}

fn fetch(new: &Release, folder: &Path) -> Result<PathBuf, &'static str> {
    let (host, path) = new.url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("The download failed")?;
    if !ours(&new.url) { return Err("The download failed") }
    let file = download(host, &format!("/{path}"), MOST).ok_or("The download failed")?;
    if sha256(&file).as_deref() != Some(&*new.sha256) { return Err("The download was damaged, so it was not installed") }
    let setup = folder.join(SETUP);
    fs::create_dir_all(folder).and_then(|_| fs::write(&setup, file)).map_err(|_| "The download could not be saved")?;
    Ok(setup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, name: &str, digest: &str, url: &str) -> String {
        json!({"tag_name": tag, "body": "Notes", "assets": [{"name": "other.zip"}, {"name": name, "digest": digest, "browser_download_url": url}]}).to_string()
    }

    #[test]
    fn reads_only_our_own_installer() {
        let (sum, url) = (format!("sha256:{}", "ab".repeat(32)), format!("{}v9.0.0/{SETUP}", DOWNLOADS[0]));
        let good = read(&answer("v9.0.0", SETUP, &sum, &url)).unwrap();
        assert_eq!((&*good.version, &*good.notes), ("9.0.0", "Notes"));
        assert!(read(&answer("v9.0.0", SETUP, &sum, &format!("{}v9.0.0/{SETUP}", DOWNLOADS[1]))).is_some(), "before the project was renamed");
        for bad in [
            answer("nightly", SETUP, &sum, &url), answer("v9.0.0", "Setup.exe", &sum, &url), answer("v9.0.0", SETUP, "", &url),
            answer("v9.0.0", SETUP, "sha256:12", &url), answer("v9.0.0", SETUP, &sum, "https://example.com/Grodd.Setup.exe"),
            r#"{"message": "Not Found"}"#.into(), "".into(),
        ] { assert_eq!(read(&bad), None, "{bad}") }
    }

    #[test]
    fn knows_what_is_newer() {
        let has = |version: &str| {
            let latest = Some(Release { version: version.into(), notes: String::new(), url: String::new(), sha256: String::new() });
            Update { latest, ..Update::default() }.newer().is_some()
        };
        let [a, b, c] = number(VERSION).unwrap();
        assert!(!has(VERSION) && !has("0.9.99"));
        assert!(has(&format!("{a}.{b}.{}", c + 1)) && has(&format!("{a}.{}.0", b + 10)) && has(&format!("{}.0.0", a + 1)));
        assert!(!has("next"));
        assert!(number("1.10.0") > number("1.9.9"));
    }

    #[test]
    fn never_asks_the_same_twice() {
        let first = question();
        sleep(Duration::from_millis(5));
        assert!(first.starts_with(LATEST) && first != question());
    }

    #[test]
    fn asks_again_after_a_while() {
        let u = |ago: u64| Update { answered: Instant::now().checked_sub(Duration::from_secs(ago)), ..Update::default() };
        assert!(!Update::default().recent() && u(5).recent() && !u(130).recent());
    }

    #[test]
    fn says_when_github_is_busy() {
        let answer = |left: u32| format!(r#"{{"resources": {{"core": {{"remaining": {left}, "reset": 1000}}}}}}"#);
        assert_eq!(busy(&answer(0), 850).unwrap(), "GitHub is busy. Try again in 3 minutes");
        assert_eq!(busy(&answer(0), 1005).unwrap(), "GitHub is busy. Try again in 1 minute");
        assert_eq!((busy(&answer(5), 850), busy("", 0)), (None, None));
    }

    #[test]
    fn checksum() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Uses the internet: cargo test -- --ignored
    #[test]
    #[ignore]
    fn downloads_the_real_one() {
        let folder = env::temp_dir().join(format!("companion-update-{}", std::process::id()));
        let page = download("api.github.com", &question(), 1_000_000).unwrap();
        let mut new = read(&String::from_utf8(page).unwrap()).unwrap();
        let setup = fetch(&new, &folder).unwrap();
        assert!(fs::read(&setup).unwrap().starts_with(b"MZ"));
        fs::remove_file(&setup).unwrap();
        new.sha256 = "00".repeat(32);
        assert_eq!(fetch(&new, &folder).unwrap_err(), "The download was damaged, so it was not installed");
        assert!(!setup.exists());
        fs::remove_dir(folder).unwrap();
    }
}
