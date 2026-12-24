//! What the app asks macOS for directly.
pub mod cable;
pub mod health;
mod iokit;
pub mod notices;
pub mod sound;
pub mod update;
pub mod window;

pub use crate::{unix::{covered, download, fetch, games, home, ready, sha256, today, Bell}, Program, Seen, Today};
use crate::unix::launch;
use objc2::{class, msg_send, rc::{autoreleasepool, Retained}, runtime::AnyObject};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSArray, NSString};
use std::{env, ffi::{c_int, c_void, OsStr}, fs, path::{Path, PathBuf}, ptr::{null, null_mut}};

/// Which system this is, for the window.
pub const SYSTEM: &str = "mac";

// ---------------------------------------------------------------- programs
/// The folder and name of a running program. An app goes by the name it has in Finder,
/// also for the helpers inside it.
pub fn program_of(id: u32) -> Option<(String, String)> {
    let mut path = [0u8; 4096];
    let n = unsafe { libc::proc_pidpath(id as c_int, path.as_mut_ptr().cast(), path.len() as u32) };
    (n > 0).then(|| named(&String::from_utf8_lossy(&path[..n as usize])))?
}
fn named(path: &str) -> Option<(String, String)> {
    let (folder, file) = path.rsplit_once('/')?;
    let app = folder.split('/').find_map(|part| part.strip_suffix(".app"));
    Some((folder.into(), app.unwrap_or(file).into()))
}

/// How a program was started, with everything that follows its name.
fn started_with(id: u32) -> String {
    let (mut what, mut data, mut size) = ([libc::CTL_KERN, libc::KERN_PROCARGS2, id as c_int], vec![0u8; 1 << 20], 1usize << 20);
    let done = unsafe { libc::sysctl(what.as_mut_ptr(), 3, data.as_mut_ptr().cast(), &mut size, null_mut(), 0) };
    if done != 0 { return String::new() }
    String::from_utf8_lossy(&data[..size]).into_owned()
}

fn describe(app: &NSRunningApplication) -> Option<Program> {
    let process = u32::try_from(app.processIdentifier()).ok()?;
    let (folder, exe) = program_of(process)?;
    // The titles of windows take a permission, so this is the name of the app.
    let mut title = app.localizedName().map(|n| n.to_string()).unwrap_or_default();
    if exe == "java" && started_with(process).to_lowercase().contains("minecraft") { title = "Minecraft".into() }
    Some(Program { exe, title, folder, process })
}

pub fn look() -> Seen {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" { fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64; }
    autoreleasepool(|_| {
        let all = NSWorkspace::sharedWorkspace();
        Seen {
            front: all.frontmostApplication().and_then(|a| describe(&a)),
            open: all.runningApplications().iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular).filter_map(|a| describe(&a)).collect(),
            idle: unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX /* anything */) }.max(0.0),
            ..Seen::default()
        }
    })
}

/// Notices when a controller is used, by comparing it with the last look.
#[derive(Default)]
pub struct Pads { before: Vec<[f32; 4]>, used: Option<f64> }
#[link(name = "GameController", kind = "framework")]
extern "C" {}
impl Pads {
    /// How long ago that was, in seconds.
    pub fn look(&mut self, now: f64) -> Option<f64> {
        let (mut sticks, mut used) = (Vec::new(), false);
        autoreleasepool(|_| unsafe {
            let _: () = msg_send![class!(GCController), setShouldMonitorBackgroundEvents: true];
            let all: Retained<NSArray<AnyObject>> = msg_send![class!(GCController), controllers];
            for c in all.iter() {
                let pad: Option<Retained<AnyObject>> = msg_send![&*c, extendedGamepad];
                let Some(pad) = pad else { continue };
                let buttons: Retained<AnyObject> = msg_send![&*pad, allButtons];
                let buttons: Retained<NSArray<AnyObject>> = msg_send![&*buttons, allObjects];
                used |= buttons.iter().any(|b| msg_send![&*b, isPressed]);
                let (l, r): (Retained<AnyObject>, Retained<AnyObject>) = (msg_send![&*pad, leftThumbstick], msg_send![&*pad, rightThumbstick]);
                let far = |stick: &AnyObject| -> [f32; 2] {
                    let (x, y): (Retained<AnyObject>, Retained<AnyObject>) = (msg_send![stick, xAxis], msg_send![stick, yAxis]);
                    [msg_send![&*x, value], msg_send![&*y, value]]
                };
                let ([a, b], [c, d]) = (far(&l), far(&r));
                sticks.push([a, b, c, d]);
            }
        });
        // Sticks are never quite still, so small moves do not count.
        used |= sticks.len() == self.before.len() && sticks.iter().flatten().zip(self.before.iter().flatten()).any(|(a, b)| (a - b).abs() > 0.18);
        self.before = sticks;
        if used { self.used = Some(now) }
        self.used.map(|at| now - at)
    }
}

// ----------------------------------------------------------------- desktop
/// Where programs keep what is theirs.
pub fn data() -> Option<PathBuf> { Some(home()?.join("Library/Application Support")) }

fn agent() -> Option<PathBuf> { Some(home()?.join("Library/LaunchAgents/com.groadydev.grodd.plist")) }
fn starter() -> Option<String> {
    let own = env::current_exe().ok()?.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    Some(format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.groadydev.grodd</string>
<key>ProgramArguments</key><array><string>{own}</string><string>--background</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
</dict></plist>
"#))
}
pub fn at_login() -> bool { agent().and_then(|f| fs::read_to_string(f).ok()).is_some_and(|t| Some(t) == starter()) }
pub fn set_login(on: bool) -> Result<(), String> {
    let (file, text) = agent().zip(starter()).ok_or("macOS did not say where your home folder is")?;
    let done = if on { fs::create_dir_all(file.parent().unwrap()).and_then(|_| fs::write(&file, text)) } else if file.exists() { fs::remove_file(&file) } else { Ok(()) };
    done.map_err(|e| format!("That could not be saved: {e}"))
}

/// Steam's own folder.
pub fn steam() -> Vec<PathBuf> { data().map(|d| d.join("Steam")).into_iter().collect() }

/// Unpacks a zip file. False when it is damaged.
pub fn unpack(file: &Path, to: &Path) -> std::io::Result<bool> {
    Ok(std::process::Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(file).arg(to).status()?.success())
}

/// Opens a page in the user's own browser.
pub fn browse(url: &str) { launch("/usr/bin/open", &[OsStr::new(url)]) }

/// Shows a file in its folder.
pub fn reveal(file: &Path) { launch("/usr/bin/open", &[OsStr::new("-R"), file.as_os_str()]) }

pub fn alert(text: &str) {
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFUserNotificationDisplayAlert(seconds: f64, flags: usize, icon: *const c_void, sound: *const c_void, words: *const c_void, title: *const NSString, text: *const NSString,
            yes: *const c_void, no: *const c_void, other: *const c_void, answer: *mut usize) -> i32;
    }
    let (title, text, mut answer) = (NSString::from_str(crate::NAME), NSString::from_str(text), 0);
    unsafe { CFUserNotificationDisplayAlert(0.0, 0, null(), null(), null(), &*title, &*text, null(), null(), null(), &mut answer); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_an_app_by_its_name() {
        let is = |path: &str| named(path).unwrap().1;
        assert_eq!(is("/Applications/Visual Studio Code.app/Contents/MacOS/Electron"), "Visual Studio Code");
        assert_eq!(is("/Applications/Google Chrome.app/Contents/Frameworks/X.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper"), "Google Chrome");
        assert_eq!(is("/Users/me/Library/Application Support/minecraft/runtime/jre.bundle/Contents/Home/bin/java"), "java");
    }

    #[test]
    fn looks_at_this_mac() {
        let own = std::process::id();
        assert_eq!(Path::new(&program_of(own).unwrap().0), env::current_exe().unwrap().parent().unwrap());
        assert!(started_with(own).contains("grodd") || started_with(own).contains("Grodd"));
        let s = look();
        println!("idle {} front {:?} and {} open", s.idle, s.front, s.open.len());
        assert_eq!(Pads::default().look(1.0), None);
    }
}
