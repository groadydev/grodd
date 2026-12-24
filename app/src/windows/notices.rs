//! Notifications and calls, as Windows tells them.
use super::program_of;
use crate::notices::is_discord;
use std::collections::HashSet;
use windows::{Win32::{Media::Audio::{Endpoints::IAudioEndpointVolume, *}, System::Com::*}, UI::Notifications::{Management::*, NotificationKinds}};
use windows_core::{Interface, Result};

#[derive(Default)]
pub struct Listener { listener: Option<UserNotificationListener>, known: Option<HashSet<u32>> }
impl Listener {
    /// The apps with a notification that was not there the last time, oldest first.
    pub fn new(&mut self) -> std::result::Result<Vec<String>, &'static str> {
        let done = new(&mut self.listener, &mut self.known);
        if done.is_err() { self.known = None }
        done
    }
}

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
    Ok(fresh.into_iter().map(|f| f.1).collect())
}

/// 1 during a call, or 2 when Windows keeps the microphone quiet. What the button in
/// Discord itself does, it tells nobody.
pub fn calls() -> Result<u8> {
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
                if !is_discord(&exe) { continue }
                let own = session.cast::<ISimpleAudioVolume>().and_then(|v| v.GetMute()).is_ok_and(|m| m.as_bool());
                let whole = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).and_then(|v| v.GetMute()).is_ok_and(|m| m.as_bool());
                if !own && !whole { return Ok(1) }
                out = 2;
            }
        }
        Ok(out)
    }
}

