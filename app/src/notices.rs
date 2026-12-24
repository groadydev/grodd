//! Notifications and calls. Of a notification it only takes which app it came from, never
//! what it says. Of a call it only sees that an app has the microphone open. It never
//! opens the microphone itself.
use crate::{settings::plain, watch::fits, windows::program_of, App};
use std::{collections::HashSet, thread::sleep, time::Duration};
use windows::{Win32::{Media::Audio::{Endpoints::IAudioEndpointVolume, *}, System::Com::*}, UI::Notifications::{Management::*, NotificationKinds}};
use windows_core::{Interface, Result};

/// Discord, and other programs for it.
const DISCORD: [&str; 8] = ["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe", "Vesktop.exe", "Equibop.exe", "Legcord.exe", "ArmCord.exe", "WebCord.exe"];

/// What Windows says about reading notifications: "", "asking", "no" or "broken".
#[derive(Default)]
pub struct Notices { pub trouble: &'static str }

pub fn run(app: &App) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let (mut known, mut listener, mut before) = (None::<HashSet<u32>>, None, 0);
    loop {
        let s = app.settings();
        if s.on("notices.on") {
            match new(&mut listener, &mut known) {
                Ok(names) => {
                    app.notices.lock().unwrap().trouble = "";
                    if let Some(name) = names.into_iter().next_back() { app.notify(&name) }
                }
                Err(trouble) => { app.notices.lock().unwrap().trouble = trouble; known = None; }
            }
        } else {
            (known, listener) = (None, None); // the ones from now until it is on again are old news
        }
        let call = if s.on("discord.on") { calls().unwrap_or(0) } else { 0 };
        if call != before { before = call; *app.call.lock().unwrap() = call; app.wake() }
        sleep(Duration::from_secs(2));
    }
}

/// The apps with a notification that was not there the last time, oldest first.
fn new(listener: &mut Option<UserNotificationListener>, known: &mut Option<HashSet<u32>>) -> std::result::Result<Vec<String>, &'static str> {
    if listener.is_none() {
        let l = UserNotificationListener::Current().map_err(|_| "broken")?;
        if l.GetAccessStatus() == Ok(UserNotificationListenerAccessStatus::Unspecified) { let _ = l.RequestAccessAsync().and_then(|a| a.join()); }
        *listener = Some(l);
    }
    let l = listener.as_ref().unwrap();
    if l.GetAccessStatus().map_err(|_| "broken")? != UserNotificationListenerAccessStatus::Allowed { return Err("no") }
    let all = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()).map_err(|_| "broken")?;
    let (mut ids, mut fresh) = (HashSet::new(), Vec::new());
    for n in &all {
        let Ok(id) = n.Id() else { continue };
        ids.insert(id);
        if known.as_ref().is_some_and(|k| !k.contains(&id)) {
            let name = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|n| n.to_string()).unwrap_or_default();
            fresh.push((n.CreationTime().map_or(0, |t| t.UniversalTime), name));
        }
    }
    *known = Some(ids);
    fresh.sort();
    Ok(fresh.into_iter().map(|f| tidy(&f.1)).filter(|n| !n.is_empty()).collect())
}

/// A name in letters the display has. Some apps have none of those.
fn tidy(name: &str) -> String {
    let name: String = plain(name).chars().take(24).collect();
    if name.trim().is_empty() { "Notification".into() } else { name.trim().into() }
}

/// 1 during a call, or 2 when Windows keeps the microphone quiet. What the button in
/// Discord itself does, it tells nobody.
fn calls() -> Result<u8> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut out = 0;
        for d in 0..devices.GetCount()? {
            let device = devices.Item(d)?;
            let Ok(sessions) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) else { continue };
            for i in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if session.GetState() != Ok(AudioSessionStateActive) { continue }
                let Some((_, exe)) = session.GetProcessId().ok().and_then(program_of) else { continue };
                if !DISCORD.iter().any(|d| fits(d.as_bytes(), exe.as_bytes())) { continue }
                let own = session.cast::<ISimpleAudioVolume>().and_then(|v| v.GetMute()).is_ok_and(|m| m.as_bool());
                let whole = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).and_then(|v| v.GetMute()).is_ok_and(|m| m.as_bool());
                if !own && !whole { return Ok(1) }
                out = 2;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
#[test]
fn names_fit_the_sign() {
    for (name, want) in [("Vesktop", "Vesktop"), ("Kalender\u{a0}", "Kalender"), ("Caf\u{e9}", "Cafe"), ("\u{8a0a}\u{606f}", "Notification"), ("A name that is a good deal too long", "A name that is a good de")] {
        assert_eq!(tidy(name), want);
    }
}
