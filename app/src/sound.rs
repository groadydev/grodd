//! Hears music, so the companion can nod along. It only listens to what the music
//! app itself plays, only while it plays, and keeps nothing but the beat. It never
//! uses the microphone.
use crate::{beat::{Tracker, RATE}, settings::Settings, watch, windows::program_of, App};
use std::{mem::{size_of, ManuallyDrop}, sync::{mpsc, Arc}, thread::sleep, time::{Duration, Instant}};
use windows_core::{implement, Interface, Ref, Result};
use windows::Win32::Media::Audio::{Endpoints::IAudioMeterInformation, *};
use windows::Win32::System::Com::{StructuredStorage::PROPVARIANT, *};
use windows::Win32::System::Variant::VT_BLOB;

/// Quieter than this is silence.
const SILENT: f32 = 1e-5;
/// Gaps between songs shorter than this do not count as stopping.
const GAP: Duration = Duration::from_secs(4);

/// What is playing, and when there is a beat, in seconds like App::now.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Music { pub name: String, pub beat: Option<(f64, f64)> }

struct Player { exe: String, process: u32, loud: bool, device: IMMDevice }

/// Every program that has sound open, on any speaker or headphones.
fn players() -> Result<Vec<Player>> {
    let mut out = Vec::new();
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for d in 0..devices.GetCount()? {
            let device = devices.Item(d)?;
            let Ok(sessions) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) else { continue };
            for i in 0..sessions.GetCount()? {
                let Ok(control) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let Ok(process) = control.GetProcessId() else { continue };
                let Some((_, exe)) = program_of(process) else { continue };
                let loud = control.GetState() == Ok(AudioSessionStateActive)
                    && control.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).is_ok_and(|p| p > SILENT);
                out.push(Player { exe, process, loud, device: device.clone() });
            }
        }
    }
    Ok(out)
}

/// The other programs that have sound open, for the window. Those making sound come first.
pub fn programs() -> Vec<(String, bool)> {
    std::thread::spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut out: Vec<(String, bool)> = players().unwrap_or_default().into_iter().filter(|p| p.process != std::process::id()).map(|p| (p.exe, p.loud)).collect();
        out.sort_by_key(|(exe, loud)| (exe.to_lowercase(), !loud));
        out.dedup_by_key(|(exe, _)| exe.to_lowercase());
        out.sort_by_key(|(_, loud)| !loud);
        out
    }).join().unwrap_or_default()
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// A recording of what one program plays. Before Windows 11 that does not exist, so
/// there it is what the speakers play.
struct Ear { client: IAudioClient, capture: IAudioCaptureClient }

impl Ear {
    fn open(player: &Player) -> Result<Ear> {
        Self::one_program(player.process).and_then(Self::start)
            .or_else(|_| Self::start(unsafe { player.device.Activate(CLSCTX_ALL, None)? }))
    }

    fn one_program(process: u32) -> Result<IAudioClient> {
        let mut what = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: process, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
            },
        };
        // It points at `what`, which is not Windows's to free, so it is never dropped.
        let mut wrapped = ManuallyDrop::new(PROPVARIANT::default());
        let (tell, done) = mpsc::channel();
        unsafe {
            let inside = &mut *wrapped.Anonymous.Anonymous;
            inside.vt = VT_BLOB;
            inside.Anonymous.blob = BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: &mut what as *mut _ as *mut u8 };
            let ready: IActivateAudioInterfaceCompletionHandler = Ready(tell).into();
            let asked = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*wrapped), &ready)?;
            let _ = done.recv_timeout(Duration::from_secs(5));
            let (mut result, mut client) = (Default::default(), None);
            asked.GetActivateResult(&mut result, &mut client)?;
            result.ok()?;
            client.ok_or(windows_core::Error::empty())?.cast()
        }
    }

    fn start(client: IAudioClient) -> Result<Ear> {
        let format = WAVEFORMATEX { wFormatTag: 3 /* numbers from -1 to 1 */, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        unsafe {
            let how = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 2_000_000, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Ear { client, capture })
        }
    }

    /// Hands over what was played since the last time.
    fn hear(&self, to: &mut Tracker) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    to.feed(std::iter::repeat_n(0.0, frames as usize));
                } else {
                    to.feed(std::slice::from_raw_parts(data as *const [f32; 2], frames as usize).iter().map(|[l, r]| (l + r) / 2.0));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}
impl Drop for Ear {
    fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } }
}

fn find(s: &Settings) -> Option<(Player, String)> {
    players().ok()?.into_iter().filter(|p| p.loud).find_map(|p| watch::music_app(s, &p.exe).map(|name| (p, name)))
}

/// Follows the music for as long as the app runs.
pub fn run(app: Arc<App>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    // Not needed during a game, which goes before music.
    let wanted = || { let s = app.settings(); (s.on("follow") && s.on("music.on") && !app.state.lock().unwrap().playing).then_some(s) };
    loop {
        if let Some((player, name)) = wanted().and_then(|s| find(&s)) {
            let _ = follow(&app, &player, name, &wanted);
            app.hear(None);
        }
        sleep(Duration::from_millis(1500));
    }
}

fn follow(app: &App, player: &Player, name: String, wanted: &dyn Fn() -> Option<Settings>) -> Result<()> {
    app.hear(Some(Music { name: name.clone(), beat: None }));
    let (mut ear, mut tracker) = (Ear::open(player)?, Tracker::default());
    let (mut last_loud, mut looked, mut thought) = (Instant::now(), Instant::now(), Instant::now());
    // When step 0 was, by our clock. Sound comes in lumps, so the earliest is the truest.
    let mut start = f64::MAX;
    loop {
        sleep(Duration::from_millis(10));
        ear.hear(&mut tracker)?;
        let began = app.now() - tracker.steps as f64 / 100.0;
        if tracker.steps > 0 {
            if began - start > 0.15 { // some sound went missing, so what came before no longer fits
                (tracker, start) = (Tracker::default(), f64::MAX);
                ear = Ear::open(player)?;
                continue;
            }
            // Creeps along slowly, since two clocks never run exactly alike.
            start = began.min(start + 1e-6);
        }
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            let Some(s) = wanted() else { return Ok(()) };
            let still = players()?.into_iter().any(|p| p.loud && p.process == player.process) && watch::music_app(&s, &player.exe).as_ref() == Some(&name);
            if still { last_loud = Instant::now() } else if last_loud.elapsed() > GAP { return Ok(()) }
        }
        if thought.elapsed() > Duration::from_millis(500) {
            thought = Instant::now();
            let beat = tracker.beat().map(|b| (start + b.at / 100.0, b.period / 100.0));
            app.hear(Some(Music { name: name.clone(), beat }));
        }
    }
}
