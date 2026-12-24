//! What plays, and its sound, as Windows tells it.
use super::program_of;
use crate::{beat::{Tracker, RATE}, browser, cover::simplify, sound::nameless, Button};
use std::{mem::{size_of, ManuallyDrop}, sync::mpsc, time::Duration};
pub use windows_core::Result;
use windows_core::{implement, Interface, Ref};
use windows::Graphics::Imaging::*;
use windows::Win32::Media::Audio::{Endpoints::IAudioMeterInformation, *};
use windows::Win32::System::Com::{StructuredStorage::PROPVARIANT, *};
use windows::Win32::System::{SystemInformation::GetSystemTimePreciseAsFileTime, Variant::VT_BLOB};
use windows::Media::Control::{*, GlobalSystemMediaTransportControlsSessionMediaProperties as About};

/// Quieter than this is silence.
const SILENT: f32 = 1e-5;

pub struct Player { pub exe: String, pub process: u32, pub loud: bool, device: IMMDevice }

/// Every program that has sound open, on any speaker or headphones.
pub fn players() -> Result<Vec<Player>> {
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
pub struct Ear { client: IAudioClient, capture: IAudioCaptureClient }

impl Ear {
    pub fn open(player: &Player) -> Result<Ear> {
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
    pub fn hear(&self, to: &mut Tracker) -> Result<()> {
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

/// What a program says that it plays.
pub struct Playing { about: About, line: GlobalSystemMediaTransportControlsSessionTimelineProperties, pub title: String, pub artist: String, pub album: String, pub length: f64 }
impl Playing {
    /// Whose album it is.
    pub fn by(&self) -> String { self.about.AlbumArtist().map(|a| a.to_string()).unwrap_or_default() }
    pub fn cover(&self) -> Option<scene::Cover> { of(&self.about).ok() }
    /// How far into the song it is: the place it told, plus the time since then.
    pub fn passed(&self) -> Option<f64> {
        let told = self.line.LastUpdatedTime().ok()?.UniversalTime;
        if told <= 0 { return None }
        let at = self.line.Position().ok()?.Duration;
        let clock = unsafe { GetSystemTimePreciseAsFileTime() };
        let since = ((clock.dwHighDateTime as i64) << 32 | clock.dwLowDateTime as i64) - told;
        Some((at + since) as f64 / 1e7)
    }
}

/// What this program plays now. With `songs`, only when that is a song.
pub fn playing(exe: &str, songs: bool) -> Result<Option<Playing>> {
    let name = exe.rsplit_once('.').map_or(exe, |e| e.0).to_lowercase();
    let mut all = Vec::new();
    for s in GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetSessions()? {
        all.push((s.SourceAppUserModelId()?.to_string().to_lowercase(), s));
    }
    // One that gives its name goes before those that do not.
    all.sort_by_key(|(id, _)| !id.contains(&name));
    for (id, s) in all {
        let ours = id.contains(&name) || nameless(&id);
        if !ours || s.GetPlaybackInfo()?.PlaybackStatus()? != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing { continue }
        let (about, line) = (s.TryGetMediaPropertiesAsync()?.join()?, s.GetTimelineProperties()?);
        let (length, album) = (line.EndTime()?.Duration as f64 / 1e7, about.AlbumTitle()?.to_string());
        let (mut title, mut artist) = (about.Title()?.to_string(), about.Artist()?.to_string());
        if songs {
            let Some(song) = browser::song(&title, &artist, &album, length) else { continue };
            (title, artist) = song;
        }
        return Ok(Some(Playing { about, line, title, artist, album, length }));
    }
    Ok(None)
}

/// The cover a music app gives Windows, if it does.
fn of(about: &About) -> Result<scene::Cover> {
    let picture = BitmapDecoder::CreateAsync(&about.Thumbnail()?.OpenReadAsync()?.join()?)?.join()?;
    let (w, h) = (picture.PixelWidth()?.max(1), picture.PixelHeight()?.max(1));
    let less = (640.0 / w.max(h) as f64).min(1.0);
    let small = |n: u32| ((n as f64 * less) as u32).max(1);
    let size = BitmapTransform::new()?;
    size.SetScaledWidth(small(w))?;
    size.SetScaledHeight(small(h))?;
    size.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let pixels = picture.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &size,
        ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?.DetachPixelData()?;
    let grey = pixels.as_chunks::<4>().0.iter().map(|[b, g, r, _]| 0.114 * *b as f32 + 0.587 * *g as f32 + 0.299 * *r as f32).collect::<Vec<_>>();
    simplify(&grey, small(w) as usize, small(h) as usize).ok_or(windows_core::Error::empty())
}

/// Previous, pause and next. `choose` picks who it is for, from what they call themselves
/// and if they are playing.
pub fn press(button: Button, choose: &dyn Fn(&[(String, bool)]) -> Option<usize>) -> Result<()> {
    let all = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
    let mut sessions = all.GetSessions()?.into_iter().collect::<Vec<_>>();
    let only = if cfg!(debug_assertions) { std::env::var("COMPANION_ONLY").ok().map(|o| o.trim_end_matches(".exe").to_lowercase()) } else { None };
    if let Some(only) = &only { sessions.retain(|s| s.SourceAppUserModelId().is_ok_and(|id| id.to_string().to_lowercase().contains(only))) }
    let about = |s: &GlobalSystemMediaTransportControlsSession| -> Result<_> {
        Ok((s.SourceAppUserModelId()?.to_string().to_lowercase(), s.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing))
    };
    let told = sessions.iter().map(|s| about(s).unwrap_or_default()).collect::<Vec<_>>();
    let session = match choose(&told) {
        Some(i) => sessions[i].clone(),
        None if only.is_some() => return Ok(()),
        None => all.GetCurrentSession()?, // what Windows would pick
    };
    match button {
        Button::Previous => session.TrySkipPreviousAsync()?,
        Button::Pause => session.TryTogglePlayPauseAsync()?,
        Button::Next => session.TrySkipNextAsync()?,
        Button::View => return Ok(()),
    }.join()?;
    Ok(())
}
