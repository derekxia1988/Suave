//! What is heard and what is said: the outputs, the programs that make sound, and the microphone.
use super::Post;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::{implement, interface, w, IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Threading::*;

/// The sound Windows has for a reminder, on a thread that ends with it. Silent where there is none.
pub fn ding() {
    super::spawn("ding", || {
        let asked = SND_ALIAS | SND_NODEFAULT;
        unsafe {
            if !PlaySoundW(w!("Notification.Reminder"), None, asked).as_bool() {
                let _ = PlaySoundW(w!("SystemNotification"), None, asked);
            }
        }
    });
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    /// "Speakers"
    pub name: String,
    /// What it belongs to: "Realtek(R) Audio"
    pub of: String,
    pub headphones: bool,
}
/// One program that has made a sound, however many streams it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    /// Path of the program; empty when Windows does not tell.
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    /// Is it making a sound right now?
    pub active: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// Id of the device in use; empty when there is none.
    pub device: String,
    pub devices: Vec<Device>,
    /// 0 to 1, as the slider of Windows shows it.
    pub volume: f32,
    pub muted: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub out: Line,
    pub mic: Line,
    /// Active ones first, then by name. Without the system sounds. Only kept up to date while watched.
    pub voices: Vec<Voice>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Volume(f32),
    /// Change by this much, for the keys of the keyboard. Unmutes when it goes up.
    Step(f32),
    Mute(bool),
    /// Use this device for everything (all three roles).
    Out(String),
    Mic(String),
    MicVolume(f32),
    MicMute(bool),
    Voice(String, f32),
    VoiceMute(String, bool),
    /// Is somebody looking at the list of programs and at the microphone? Only then they are asked for, about once a second.
    Watch(bool),
}
/// Runs until the sender is dropped. Posts the whole state at once, whenever something in it has changed, no matter who changed it
/// (callbacks for volume and default device; the callbacks themselves do nothing but wake the thread). At rest it uses no
/// processor time at all. Pulled sliders send a value for every frame: of several waiting ones for the same thing only the last
/// counts, and commands for different things keep their order. A volume above 0 also unmutes.
pub fn start(post: Post<Sound>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    super::spawn("sound", move || run(rx, post));
    tx
}

// ---- Waking a thread that waits for something else ----

/// Windows calls back on threads of its own, and those cannot reach a thread that waits on a channel. So they have a thread of
/// the pool do the looking: nothing of ours has to wait for them, and nothing ticks. However often it is nudged before it gets
/// to run, it runs once. The work locks what it touches, since it may run beside the thread that takes the commands.
#[derive(Clone)]
pub(super) struct Nudge(Arc<Work>);
struct Work {
    queued: AtomicBool,
    job: Box<dyn Fn() + Send + Sync>,
}
impl Work {
    fn run(&self) {
        // Cleared first: whatever happens while the job looks earns another run.
        self.queued.store(false, SeqCst);
        (self.job)()
    }
}
impl Nudge {
    pub fn new(job: impl Fn() + Send + Sync + 'static) -> Nudge {
        Nudge(Arc::new(Work { queued: AtomicBool::new(false), job: Box::new(job) }))
    }
    pub fn now(&self) {
        unsafe extern "system" fn call(_: PTP_CALLBACK_INSTANCE, context: *mut c_void) {
            // The reference that `now` gave away.
            unsafe { Arc::from_raw(context as *const Work) }.run()
        }
        if self.0.queued.swap(true, SeqCst) {
            return;
        }
        let context = Arc::into_raw(self.0.clone());
        if unsafe { TrySubmitThreadpoolCallback(Some(call), Some(context as *mut c_void), None) }.is_err() {
            drop(unsafe { Arc::from_raw(context) });
            self.0.queued.store(false, SeqCst);
        }
    }
    /// Once more after a while, for what cannot be told yet.
    pub fn after(&self, wait: Duration) {
        unsafe extern "system" fn call(_: PTP_CALLBACK_INSTANCE, context: *mut c_void, timer: PTP_TIMER) {
            unsafe {
                CloseThreadpoolTimer(timer);
                Arc::from_raw(context as *const Work).run()
            }
        }
        let context = Arc::into_raw(self.0.clone());
        match unsafe { CreateThreadpoolTimer(Some(call), Some(context as *mut c_void), None) } {
            Ok(timer) => {
                // A negative time counts from now, in steps of 100 ns.
                let due = -(wait.as_nanos() as i64 / 100);
                let due = FILETIME { dwLowDateTime: due as u32, dwHighDateTime: (due >> 32) as u32 };
                unsafe { SetThreadpoolTimer(timer, Some(&due), 0, None) };
            }
            Err(_) => drop(unsafe { Arc::from_raw(context) }),
        }
    }
}
/// A panic ends the program in the builds that ship, so a poisoned lock is not something to think about.
pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- What Windows tells ----

const LEVEL: u32 = 1;
const DEVICES: u32 = 2;

#[derive(Clone)]
struct Wake {
    flags: Arc<AtomicU32>,
    nudge: Nudge,
}
impl Wake {
    fn set(&self, what: u32) {
        self.flags.fetch_or(what, SeqCst);
        self.nudge.now();
    }
}
#[implement(IMMNotificationClient)]
struct Devices(Wake);
impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        self.0.set(DEVICES);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.0.set(DEVICES);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.0.set(DEVICES);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        self.0.set(DEVICES);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> windows::core::Result<()> {
        // Drivers change all sorts of properties, some of them all the time; only what is shown matters.
        if [DESCRIPTION, FULL_NAME, ADAPTER, PKEY_AudioEndpoint_FormFactor].contains(key) {
            self.0.set(DEVICES);
        }
        Ok(())
    }
}
#[implement(IAudioEndpointVolumeCallback)]
struct Level(Wake);
impl IAudioEndpointVolumeCallback_Impl for Level_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        self.0.set(LEVEL);
        Ok(())
    }
}

/// Undocumented, but what the control panel of Windows itself uses, and unchanged since Windows 7. Only the eleventh method is
/// wanted; the ten before it just hold their places.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

fn set_default(id: &str, role: ERole) -> windows::core::Result<()> {
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let policy: IPolicyConfig = unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }?;
    unsafe { policy.set_default_endpoint(PCWSTR(wide.as_ptr()), role) }.ok()
}

// ---- Devices ----

const DEVICE: GUID = GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0);
const DESCRIPTION: PROPERTYKEY = PROPERTYKEY { fmtid: DEVICE, pid: 2 };
const FULL_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: DEVICE, pid: 14 };
const ADAPTER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };

fn id_of(d: &IMMDevice) -> Option<String> {
    Some(super::owned(unsafe { d.GetId() }.ok()?))
}
fn describe(d: &IMMDevice) -> Option<Device> {
    let id = id_of(d)?;
    let store = unsafe { d.OpenPropertyStore(STGM_READ) }.ok()?;
    let value = |key: PROPERTYKEY| unsafe { store.GetValue(&key) }.ok();
    let text = |key| value(key).map(|v| v.to_string()).unwrap_or_default();
    let mut name = text(DESCRIPTION);
    if name.is_empty() {
        name = text(FULL_NAME);
    }
    let form = value(PKEY_AudioEndpoint_FormFactor).and_then(|v| unsafe { PropVariantToUInt32(&v) }.ok());
    let headphones = form.is_some_and(|f| f == Headphones.0 as u32 || f == Headset.0 as u32);
    Some(Device { id, name, of: text(ADAPTER), headphones })
}
fn active(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<IMMDevice> {
    let Ok(found) = (unsafe { all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }) else { return vec![] };
    let count = unsafe { found.GetCount() }.unwrap_or(0);
    (0..count).filter_map(|i| unsafe { found.Item(i) }.ok()).collect()
}
fn list(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<Device> {
    let mut l: Vec<Device> = active(all, flow).iter().filter_map(describe).collect();
    l.sort_by(|a, b| (&a.name, &a.of, &a.id).cmp(&(&b.name, &b.of, &b.id)));
    l
}
/// The device in use for one direction, with the handle on its volume.
struct End {
    id: String,
    volume: IAudioEndpointVolume,
}
impl End {
    fn open(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<End> {
        let d = unsafe { all.GetDefaultAudioEndpoint(flow, eConsole) }.ok()?;
        Some(End { id: id_of(&d)?, volume: unsafe { d.Activate(CLSCTX_ALL, None) }.ok()? })
    }
    fn level(&self) -> windows::core::Result<(f32, bool)> {
        unsafe { Ok((self.volume.GetMasterVolumeLevelScalar()?, self.volume.GetMute()?.as_bool())) }
    }
    fn set_volume(&self, v: f32) -> windows::core::Result<()> {
        unsafe {
            self.volume.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null())?;
            if v > 0.0 {
                self.volume.SetMute(false, std::ptr::null())?;
            }
        }
        Ok(())
    }
    fn set_mute(&self, m: bool) -> windows::core::Result<()> {
        unsafe { self.volume.SetMute(m, std::ptr::null()) }
    }
    fn step(&self, by: f32) -> windows::core::Result<()> {
        let v = unsafe { self.volume.GetMasterVolumeLevelScalar() }?;
        unsafe { self.volume.SetMasterVolumeLevelScalar((v + by).clamp(0.0, 1.0), std::ptr::null()) }?;
        if by > 0.0 {
            self.set_mute(false)?;
        }
        Ok(())
    }
}

// ---- Programs ----

/// One stream of one program.
struct Stream {
    exe: String,
    volume: f32,
    muted: bool,
    active: bool,
}
struct Handle {
    pid: u32,
    active: bool,
    volume: ISimpleAudioVolume,
}
/// Every stream on every output, those of the device in use first: a program may have been sent to another one.
fn sessions(all: &IMMDeviceEnumerator) -> Vec<Handle> {
    let main = unsafe { all.GetDefaultAudioEndpoint(eRender, eConsole) }.ok().and_then(|d| id_of(&d));
    let mut devices = active(all, eRender);
    devices.sort_by_key(|d| id_of(d) != main);
    let mut found = vec![];
    for d in devices {
        let Ok(manager) = (unsafe { d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else { continue };
        let Ok(list) = (unsafe { manager.GetSessionEnumerator() }) else { continue };
        for i in 0..unsafe { list.GetCount() }.unwrap_or(0) {
            let one = || -> windows::core::Result<Option<Handle>> {
                let session = unsafe { list.GetSession(i) }?;
                let more: IAudioSessionControl2 = session.cast()?;
                let state = unsafe { session.GetState() }?;
                if unsafe { more.IsSystemSoundsSession() } == S_OK || state == AudioSessionStateExpired {
                    return Ok(None);
                }
                let pid = unsafe { more.GetProcessId() }.unwrap_or(0);
                Ok(Some(Handle { pid, active: state == AudioSessionStateActive, volume: session.cast()? }))
            };
            // One that ends while we look is simply not there.
            found.extend(one().ok().flatten());
        }
    }
    found
}
fn program(pid: u32) -> String {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let told = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        if told.is_err() {
            return String::new();
        }
    }
    String::from_utf16_lossy(&path[..(len as usize).min(path.len())])
}
/// One entry for each program. What plays decides how loud it is said to be; it counts as muted only when nothing of it is heard.
fn gather(streams: Vec<Stream>) -> Vec<Voice> {
    let mut by: Vec<(String, Vec<Stream>)> = vec![];
    for s in streams {
        let key = s.exe.to_lowercase();
        match by.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(s),
            None => by.push((key, vec![s])),
        }
    }
    let mut voices: Vec<(String, Voice)> = by
        .into_iter()
        .map(|(key, list)| {
            let active = list.iter().any(|s| s.active);
            let heard = || list.iter().filter(move |s| s.active == active);
            let volume = heard().map(|s| s.volume).fold(0.0, f32::max);
            let muted = heard().all(|s| s.muted);
            (super::stem(&key), Voice { exe: list[0].exe.clone(), volume, muted, active })
        })
        .collect();
    voices.sort_by(|(a, x), (b, y)| (!x.active, a, &x.exe).cmp(&(!y.active, b, &y.exe)));
    voices.into_iter().map(|(_, v)| v).collect()
}

// ---- Commands ----

/// What a command is about: whose line or program, and which part of it.
fn about(c: &Cmd) -> (u8, &str, u8) {
    const PART_LEVEL: u8 = 0;
    const PART_MUTE: u8 = 1;
    const PART_DEVICE: u8 = 2;
    match c {
        Cmd::Volume(_) | Cmd::Step(_) => (0, "", PART_LEVEL),
        Cmd::Mute(_) => (0, "", PART_MUTE),
        Cmd::Out(_) => (0, "", PART_DEVICE),
        Cmd::MicVolume(_) => (1, "", PART_LEVEL),
        Cmd::MicMute(_) => (1, "", PART_MUTE),
        Cmd::Mic(_) => (1, "", PART_DEVICE),
        Cmd::Voice(exe, _) => (2, exe, PART_LEVEL),
        Cmd::VoiceMute(exe, _) => (2, exe, PART_MUTE),
        Cmd::Watch(_) => (3, "", PART_LEVEL),
    }
}
/// Put a command behind the waiting ones, dropping what it makes pointless. A change of device is a fence: what was meant for
/// the old one stays before it.
fn merge(waiting: &mut Vec<Cmd>, mut new: Cmd) {
    let (whose, name, part) = about(&new);
    let name = name.to_owned();
    let mut i = waiting.len();
    while i > 0 {
        i -= 1;
        let (w, n, p) = about(&waiting[i]);
        if w != whose || !n.eq_ignore_ascii_case(&name) {
            continue;
        }
        if (p == 2) != (part == 2) {
            break;
        }
        if p != part {
            continue;
        }
        match (&waiting[i], &mut new) {
            // Steps add up, but only in one direction: up unmutes and down does not.
            (Cmd::Step(a), Cmd::Step(b)) if (*a > 0.0) == (*b > 0.0) => *b += a,
            // A step changes what was there before it, so that has to happen.
            (_, Cmd::Step(_)) => break,
            _ => {}
        }
        waiting.remove(i);
    }
    waiting.push(new);
}

// ---- The thread ----

struct Desk {
    post: Post<Sound>,
    posted: Option<Sound>,
    now: Sound,
    all: IMMDeviceEnumerator,
    wake: Wake,
    client: IMMNotificationClient,
    level: IAudioEndpointVolumeCallback,
    out: Option<End>,
    mic: Option<End>,
    watched: bool,
}
// Everything in it lives in the multithreaded apartment and is only reached through the lock around the whole.
unsafe impl Send for Desk {}

fn enumerator(client: &IMMNotificationClient) -> Option<IMMDeviceEnumerator> {
    let all: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
    let _ = unsafe { all.RegisterEndpointNotificationCallback(client) };
    Some(all)
}
impl Desk {
    fn new(post: Post<Sound>, wake: Wake) -> Option<Desk> {
        let client: IMMNotificationClient = Devices(wake.clone()).into();
        let level: IAudioEndpointVolumeCallback = Level(wake.clone()).into();
        let all = enumerator(&client)?;
        Some(Desk { post, posted: None, now: Sound::default(), all, wake, client, level, out: None, mic: None, watched: false })
    }
    fn unbind(&mut self) {
        if let Some(e) = self.out.take() {
            let _ = unsafe { e.volume.UnregisterControlChangeNotify(&self.level) };
        }
        self.mic = None;
    }
    /// After the audio service has been restarted everything we hold is dead.
    fn rebuild(&mut self) {
        self.unbind();
        let _ = unsafe { self.all.UnregisterEndpointNotificationCallback(&self.client) };
        if let Some(all) = enumerator(&self.client) {
            self.all = all;
        }
        self.devices();
    }
    fn devices(&mut self) {
        // Always anew: a device that went and came back keeps its id, but not what we held of it.
        self.unbind();
        self.out = End::open(&self.all, eRender);
        if let Some(e) = &self.out {
            let _ = unsafe { e.volume.RegisterControlChangeNotify(&self.level) };
        }
        self.now.out.devices = list(&self.all, eRender);
        self.out_level();
        if self.watched {
            self.mic_devices();
        }
    }
    fn out_level(&mut self) -> bool {
        let line = &mut self.now.out;
        let read = self.out.as_ref().map(|e| (e.id.clone(), e.level()));
        match read {
            Some((id, Ok((volume, muted)))) => {
                (line.device, line.volume, line.muted) = (id, volume, muted);
                true
            }
            other => {
                (line.device, line.volume, line.muted) = (String::new(), 0.0, false);
                other.is_none()
            }
        }
    }
    /// The list of microphones, which changes only when Windows says so.
    fn mic_devices(&mut self) {
        self.now.mic.devices = list(&self.all, eCapture);
        self.mic_level();
    }
    fn mic_level(&mut self) {
        let mut read = self.mic.as_ref().map(End::level);
        // None held, or it has died.
        if !matches!(read, Some(Ok(_))) {
            self.mic = End::open(&self.all, eCapture);
            read = self.mic.as_ref().map(End::level);
        }
        let line = &mut self.now.mic;
        (line.device, line.volume, line.muted) = match (&self.mic, read) {
            (Some(e), Some(Ok((volume, muted)))) => (e.id.clone(), volume, muted),
            _ => (String::new(), 0.0, false),
        };
    }
    fn voices(&mut self) {
        let streams = sessions(&self.all).into_iter().filter_map(|s| {
            let volume = unsafe { s.volume.GetMasterVolume() }.ok()?;
            let muted = unsafe { s.volume.GetMute() }.ok()?.as_bool();
            Some(Stream { exe: program(s.pid), volume, muted, active: s.active })
        });
        self.now.voices = gather(streams.collect());
    }
    /// What is asked for only while somebody looks.
    fn look(&mut self) {
        // Also the moment to notice that the device we hold has died without a word.
        if !self.out_level() {
            self.rebuild();
        } else if self.out.is_none() {
            // There was none, or the service was away when we asked.
            self.devices();
        } else {
            self.mic_level();
        }
        self.voices();
    }
    fn refresh(&mut self) {
        let what = self.wake.flags.swap(0, SeqCst);
        if what & DEVICES != 0 {
            self.devices();
        } else if what & LEVEL != 0 && !self.out_level() {
            self.rebuild();
        }
    }
    /// Do something with a device's volume; if that fails, the handle may be stale, so once more with a new one.
    fn with(&mut self, mic: bool, act: impl Fn(&End) -> windows::core::Result<()>) {
        if mic && self.mic.is_none() {
            self.mic = End::open(&self.all, eCapture);
        } else if !mic && self.out.is_none() {
            self.devices();
        }
        let end = |d: &Desk| if mic { d.mic.as_ref().map(&act) } else { d.out.as_ref().map(&act) };
        if matches!(end(self), Some(Err(_))) {
            self.rebuild();
            if mic {
                self.mic = End::open(&self.all, eCapture);
            }
            let _ = end(self);
        }
    }
    fn voice(&self, exe: &str, act: impl Fn(&ISimpleAudioVolume)) {
        for s in sessions(&self.all) {
            if program(s.pid).eq_ignore_ascii_case(exe) {
                act(&s.volume);
            }
        }
    }
    fn apply(&mut self, c: Cmd) {
        match c {
            Cmd::Volume(v) if v.is_finite() => self.with(false, |e| e.set_volume(v)),
            Cmd::Step(by) if by.is_finite() => self.with(false, |e| e.step(by)),
            Cmd::Mute(m) => self.with(false, |e| e.set_mute(m)),
            Cmd::MicVolume(v) if v.is_finite() => self.with(true, |e| e.set_volume(v)),
            Cmd::MicMute(m) => self.with(true, |e| e.set_mute(m)),
            Cmd::Out(id) | Cmd::Mic(id) => {
                for role in ROLES {
                    let _ = set_default(&id, role);
                }
                // Told by a callback as well, but the next command may already be meant for the new device.
                self.devices();
            }
            Cmd::Voice(exe, v) if v.is_finite() => self.voice(&exe, |s| unsafe {
                let _ = s.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
                if v > 0.0 {
                    let _ = s.SetMute(false, std::ptr::null());
                }
            }),
            Cmd::VoiceMute(exe, m) => self.voice(&exe, |s| {
                let _ = unsafe { s.SetMute(m, std::ptr::null()) };
            }),
            Cmd::Watch(on) => {
                let began = on && !self.watched;
                self.watched = on;
                if on {
                    if began {
                        self.mic_devices();
                    }
                    self.look();
                } else {
                    self.mic = None;
                }
            }
            // Not a number.
            Cmd::Volume(_) | Cmd::Step(_) | Cmd::MicVolume(_) | Cmd::Voice(..) => {}
        }
    }
    /// Commands for programs and the microphone have no callback to report them.
    fn after(&mut self, mic: bool, voices: bool) {
        if mic {
            self.mic_devices();
        }
        if voices && self.watched {
            self.voices();
        }
        if !self.out_level() {
            self.rebuild();
        }
    }
    fn post(&mut self) {
        if self.posted.as_ref() != Some(&self.now) {
            self.posted = Some(self.now.clone());
            (self.post)(self.now.clone());
        }
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.unbind();
        let _ = unsafe { self.all.UnregisterEndpointNotificationCallback(&self.client) };
    }
}

const TICK: Duration = Duration::from_secs(1);

fn run(commands: Receiver<Cmd>, post: Post<Sound>) {
    let flags = Arc::new(AtomicU32::new(0));
    let desk: Arc<Mutex<Option<Desk>>> = Arc::default();
    let weak = Arc::downgrade(&desk);
    let nudge = Nudge::new(move || {
        let Some(desk) = weak.upgrade() else { return };
        if let Some(d) = lock(&desk).as_mut() {
            d.refresh();
            d.post();
        };
    });
    {
        let mut slot = lock(&desk);
        let Some(mut d) = Desk::new(post, Wake { flags, nudge }) else { return };
        d.devices();
        d.post();
        *slot = Some(d);
    }
    let mut due: Option<Instant> = None;
    loop {
        let got = match due {
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(t) => commands.recv_timeout(t.saturating_duration_since(Instant::now())),
        };
        let mut waiting = vec![];
        match got {
            Ok(c) => {
                merge(&mut waiting, c);
                // Not without end: whoever pulls a slider must still see it move.
                for c in commands.try_iter().take(512) {
                    merge(&mut waiting, c);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let mut slot = lock(&desk);
        let Some(d) = slot.as_mut() else { return };
        d.refresh();
        let mic = waiting.iter().any(|c| matches!(c, Cmd::Mic(_) | Cmd::MicMute(_) | Cmd::MicVolume(_)));
        let voices = waiting.iter().any(|c| matches!(c, Cmd::Voice(..) | Cmd::VoiceMute(..)));
        let commanded = !waiting.is_empty();
        for c in waiting {
            d.apply(c);
        }
        if commanded {
            d.after(mic, voices);
        }
        if d.watched && due.is_some_and(|t| Instant::now() >= t) {
            d.look();
            due = None;
        }
        due = d.watched.then(|| due.unwrap_or_else(|| Instant::now() + TICK));
        d.post();
    }
    // A nudge that is running just now holds on to the desk; taking it out ends the callbacks either way.
    let last = lock(&desk).take();
    drop(last);
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// Once for the whole run: test threads come and go, and Windows lets go of COM with the last of them.
    fn com() {
        static KEPT: std::sync::Once = std::sync::Once::new();
        KEPT.call_once(|| {
            unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }.expect("COM");
        });
    }

    fn merged(cmds: &[Cmd]) -> Vec<Cmd> {
        let mut w = vec![];
        for c in cmds {
            merge(&mut w, c.clone());
        }
        w
    }
    #[test]
    fn only_the_last_of_a_pulled_slider_counts() {
        use Cmd::*;
        assert_eq!(merged(&[Volume(0.1), MicVolume(0.2), Volume(0.3), Volume(0.4)]), [MicVolume(0.2), Volume(0.4)]);
        assert_eq!(merged(&[Voice("A".into(), 0.1), Voice("b".into(), 0.2), Voice("a".into(), 0.3)]), [Voice("b".into(), 0.2), Voice("a".into(), 0.3)]);
        assert_eq!(merged(&[Mute(true), Volume(0.5), Mute(false)]), [Volume(0.5), Mute(false)]);
        assert_eq!(merged(&[Watch(true), Watch(false)]), [Watch(false)]);
    }
    #[test]
    fn steps_add_up() {
        use Cmd::*;
        assert_eq!(merged(&[Step(0.25), Step(0.25), Step(0.25)]), [Step(0.75)]);
        assert_eq!(merged(&[Volume(0.5), Step(0.25)]), [Volume(0.5), Step(0.25)]);
        assert_eq!(merged(&[Step(0.25), Step(-0.25)]), [Step(0.25), Step(-0.25)]);
        assert_eq!(merged(&[Step(0.25), Volume(0.5)]), [Volume(0.5)]);
    }
    #[test]
    fn a_new_device_is_a_fence() {
        use Cmd::*;
        let (a, b) = (Out("a".into()), Out("b".into()));
        assert_eq!(merged(&[Volume(0.1), a.clone(), Volume(0.2)]), [Volume(0.1), a.clone(), Volume(0.2)]);
        assert_eq!(merged(&[a.clone(), Volume(0.1), b.clone()]), [a.clone(), Volume(0.1), b.clone()]);
        assert_eq!(merged(&[a, b.clone()]), [b]);
    }
    #[test]
    fn a_program_is_one_voice_however_many_streams_it_has() {
        let s = |exe: &str, volume, muted, active| Stream { exe: exe.to_owned(), volume, muted, active };
        let v = gather(vec![
            s(r"C:\z\Zed.exe", 1.0, false, false),
            s(r"C:\a\app.exe", 0.2, true, false),
            s(r"C:\b\Beta.exe", 0.5, false, true),
            s(r"C:\A\APP.exe", 0.9, false, false),
            s(r"C:\b\Beta.exe", 0.7, true, true),
            s(r"C:\b\Beta.exe", 0.9, false, false),
        ]);
        assert_eq!(v.iter().map(|v| super::super::stem(&v.exe)).collect::<Vec<_>>(), ["Beta", "app", "Zed"]);
        assert_eq!((v[0].volume, v[0].muted, v[0].active), (0.7, false, true));
        assert_eq!((v[1].volume, v[1].muted, v[1].active), (0.9, false, false));
        assert!(gather(vec![]).is_empty());
    }
    #[test]
    fn a_nudge_runs_the_work_once_however_often() {
        let ran = Arc::new(AtomicU32::new(0));
        let n = {
            let ran = ran.clone();
            Nudge::new(move || {
                ran.fetch_add(1, SeqCst);
            })
        };
        n.after(Duration::from_millis(30));
        for _ in 0..1000 {
            n.now();
        }
        // A busy computer may take its time. Then a moment more, for those that should not come.
        let begun = Instant::now();
        while ran.load(SeqCst) < 2 && begun.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        let ran = ran.load(SeqCst);
        assert!((2..1001).contains(&ran), "{ran}");
    }

    /// A volume of our own, in place of that of a device: what is set here is heard by nobody.
    #[implement(IAudioEndpointVolume)]
    struct Fake(Arc<Mutex<(f32, bool, bool)>>);
    impl Fake {
        fn state(&self) -> windows::core::Result<MutexGuard<'_, (f32, bool, bool)>> {
            let s = lock(&self.0);
            // The third says that the device has gone.
            if s.2 {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            Ok(s)
        }
    }
    impl IAudioEndpointVolume_Impl for Fake_Impl {
        fn SetMasterVolumeLevelScalar(&self, v: f32, _: *const GUID) -> windows::core::Result<()> {
            assert!((0.0..=1.0).contains(&v), "a device takes nothing else: {v}");
            self.state()?.0 = v;
            Ok(())
        }
        fn GetMasterVolumeLevelScalar(&self) -> windows::core::Result<f32> {
            Ok(self.state()?.0)
        }
        fn SetMute(&self, m: windows::core::BOOL, _: *const GUID) -> windows::core::Result<()> {
            self.state()?.1 = m.as_bool();
            Ok(())
        }
        fn GetMute(&self) -> windows::core::Result<windows::core::BOOL> {
            Ok(self.state()?.1.into())
        }
        fn RegisterControlChangeNotify(&self, _: windows::core::Ref<IAudioEndpointVolumeCallback>) -> windows::core::Result<()> {
            Ok(())
        }
        fn UnregisterControlChangeNotify(&self, _: windows::core::Ref<IAudioEndpointVolumeCallback>) -> windows::core::Result<()> {
            Ok(())
        }
        fn GetChannelCount(&self) -> windows::core::Result<u32> {
            unimplemented!()
        }
        fn SetMasterVolumeLevel(&self, _: f32, _: *const GUID) -> windows::core::Result<()> {
            unimplemented!()
        }
        fn GetMasterVolumeLevel(&self) -> windows::core::Result<f32> {
            unimplemented!()
        }
        fn SetChannelVolumeLevel(&self, _: u32, _: f32, _: *const GUID) -> windows::core::Result<()> {
            unimplemented!()
        }
        fn SetChannelVolumeLevelScalar(&self, _: u32, _: f32, _: *const GUID) -> windows::core::Result<()> {
            unimplemented!()
        }
        fn GetChannelVolumeLevel(&self, _: u32) -> windows::core::Result<f32> {
            unimplemented!()
        }
        fn GetChannelVolumeLevelScalar(&self, _: u32) -> windows::core::Result<f32> {
            unimplemented!()
        }
        fn GetVolumeStepInfo(&self, _: *mut u32, _: *mut u32) -> windows::core::Result<()> {
            unimplemented!()
        }
        fn VolumeStepUp(&self, _: *const GUID) -> windows::core::Result<()> {
            unimplemented!()
        }
        fn VolumeStepDown(&self, _: *const GUID) -> windows::core::Result<()> {
            unimplemented!()
        }
        fn QueryHardwareSupport(&self) -> windows::core::Result<u32> {
            unimplemented!()
        }
        fn GetVolumeRange(&self, _: *mut f32, _: *mut f32, _: *mut f32) -> windows::core::Result<()> {
            unimplemented!()
        }
    }
    type State = Arc<Mutex<(f32, bool, bool)>>;
    fn end(id: &str, volume: f32, muted: bool) -> (End, State) {
        let state: State = Arc::new(Mutex::new((volume, muted, false)));
        (End { id: id.into(), volume: Fake(state.clone()).into() }, state)
    }
    fn is(s: &State) -> (f32, bool) {
        let s = lock(s);
        (s.0, s.1)
    }
    #[test]
    fn a_volume_stays_within_bounds_and_going_up_unmutes() {
        let (e, s) = end("x", 0.5, true);
        e.set_volume(0.0).expect("set");
        assert_eq!(is(&s), (0.0, true), "all the way down says nothing about being muted");
        e.set_volume(7.0).expect("set");
        assert_eq!(is(&s), (1.0, false));
        e.set_mute(true).expect("set");
        e.step(-0.25).expect("step");
        assert_eq!(is(&s), (0.75, true));
        e.step(-9.0).expect("step");
        assert_eq!(is(&s), (0.0, true));
        e.step(0.25).expect("step");
        assert_eq!(is(&s), (0.25, false));
        e.step(9.0).expect("step");
        assert_eq!(e.level().expect("level"), (1.0, false));
        lock(&s).2 = true;
        assert!(e.level().is_err() && e.set_volume(0.5).is_err() && e.step(0.1).is_err());
    }
    /// None where there is no audio service.
    fn desk() -> Option<(Desk, Arc<Mutex<Vec<Sound>>>)> {
        com();
        let posts = Arc::new(Mutex::new(vec![]));
        let to = posts.clone();
        let post: Post<Sound> = Arc::new(move |s| lock(&to).push(s));
        let d = Desk::new(post, Wake { flags: Arc::default(), nudge: Nudge::new(|| {}) })?;
        Some((d, posts))
    }
    #[test]
    fn a_command_reaches_its_own_line_and_nonsense_reaches_none() {
        let Some((mut d, _)) = desk() else { return };
        let ((out, o), (mic, m)) = (end("out", 0.5, false), end("mic", 0.5, false));
        (d.out, d.mic) = (Some(out), Some(mic));
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for c in [Cmd::Volume(v), Cmd::Step(v), Cmd::MicVolume(v), Cmd::Voice("x".into(), v)] {
                d.apply(c);
            }
        }
        assert_eq!((is(&o), is(&m)), ((0.5, false), (0.5, false)));
        d.apply(Cmd::Volume(0.25));
        d.apply(Cmd::MicMute(true));
        assert_eq!((is(&o), is(&m)), ((0.25, false), (0.5, true)));
        d.apply(Cmd::Step(0.5));
        d.apply(Cmd::Mute(true));
        d.apply(Cmd::MicVolume(0.75));
        assert_eq!((is(&o), is(&m)), ((0.75, true), (0.75, false)));
    }
    #[test]
    fn a_line_says_what_its_device_says_and_nothing_when_that_is_gone() {
        let Some((mut d, posts)) = desk() else { return };
        let ((out, o), (mic, _)) = (end("out", 0.5, true), end("mic", 0.25, false));
        (d.out, d.mic) = (Some(out), Some(mic));
        assert!(d.out_level());
        d.mic_level();
        assert_eq!((d.now.out.device.as_str(), d.now.out.volume, d.now.out.muted), ("out", 0.5, true));
        assert_eq!((d.now.mic.device.as_str(), d.now.mic.volume, d.now.mic.muted), ("mic", 0.25, false));
        d.post();
        d.post();
        assert_eq!(lock(&posts).len(), 1, "the same is told once");
        lock(&o).2 = true;
        assert!(!d.out_level(), "a device that does not answer has to be asked for anew");
        assert_eq!((d.now.out.device.as_str(), d.now.out.volume, d.now.out.muted), ("", 0.0, false));
        d.post();
        assert_eq!(lock(&posts).len(), 2);
        // Where there is none, there is nothing to ask for anew.
        d.out = None;
        assert!(d.out_level());
    }
    #[test]
    fn only_what_is_shown_wakes_the_thread() {
        let flags = Arc::new(AtomicU32::new(0));
        let wake = Wake { flags: flags.clone(), nudge: Nudge::new(|| {}) };
        let devices: IMMNotificationClient = Devices(wake.clone()).into();
        let level: IAudioEndpointVolumeCallback = Level(wake).into();
        let took = || flags.swap(0, SeqCst);
        unsafe {
            devices.OnDeviceAdded(w!("x")).expect("told");
            assert_eq!(took(), DEVICES);
            devices.OnDeviceRemoved(w!("x")).expect("told");
            assert_eq!(took(), DEVICES);
            devices.OnDeviceStateChanged(w!("x"), DEVICE_STATE_ACTIVE).expect("told");
            assert_eq!(took(), DEVICES);
            devices.OnDefaultDeviceChanged(eRender, eConsole, w!("x")).expect("told");
            assert_eq!(took(), DEVICES);
            for key in [DESCRIPTION, FULL_NAME, ADAPTER, PKEY_AudioEndpoint_FormFactor] {
                devices.OnPropertyValueChanged(w!("x"), key).expect("told");
                assert_eq!(took(), DEVICES);
            }
            devices.OnPropertyValueChanged(w!("x"), PROPERTYKEY { fmtid: DEVICE, pid: 99 }).expect("told");
            assert_eq!(took(), 0);
            level.OnNotify(std::ptr::null_mut()).expect("told");
            assert_eq!(took(), LEVEL);
        }
    }
    #[test]
    fn a_program_is_told_by_its_path_or_not_at_all() {
        let me = std::env::current_exe().expect("me");
        assert_eq!(program(std::process::id()).to_lowercase(), me.to_string_lossy().to_lowercase());
        assert_eq!(program(0), "");
        assert_eq!(program(u32::MAX), "");
    }
    /// Nothing is changed: there is no program of that name, and the rest is no number.
    #[test]
    fn the_thread_tells_the_state_and_ends_with_its_sender() {
        let (told, heard) = channel();
        let kept = Arc::new(());
        let held = kept.clone();
        let tx = start(Arc::new(move |s: Sound| {
            let _ = &held;
            let _ = told.send(s);
        }));
        // Silent where there is no audio service.
        if let Ok(first) = heard.recv_timeout(Duration::from_secs(5)) {
            assert!(first.voices.is_empty(), "not asked for before somebody looks");
            let nobody = format!("Suave.Test.{}.exe", std::process::id());
            for c in [Cmd::Watch(true), Cmd::Voice(nobody.clone(), 0.5), Cmd::VoiceMute(nobody, true), Cmd::Volume(f32::NAN), Cmd::MicVolume(f32::NAN), Cmd::Watch(false)] {
                tx.send(c).expect("running");
            }
        }
        drop(tx);
        let begun = Instant::now();
        while Arc::strong_count(&kept) > 1 && begun.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(Arc::strong_count(&kept), 1);
    }
    #[test]
    fn the_microphone_and_the_programs_have_their_own_places_in_the_queue() {
        use Cmd::*;
        assert_eq!(merged(&[MicMute(true), Mute(true), MicMute(false)]), [Mute(true), MicMute(false)]);
        assert_eq!(merged(&[MicVolume(0.1), Mic("m".into()), MicVolume(0.2)]), [MicVolume(0.1), Mic("m".into()), MicVolume(0.2)]);
        // A new output does not hold back the microphone, nor the other way round.
        assert_eq!(merged(&[MicVolume(0.1), Out("o".into()), MicVolume(0.2)]), [Out("o".into()), MicVolume(0.2)]);
        assert_eq!(merged(&[VoiceMute("a".into(), true), Voice("a".into(), 0.5), VoiceMute("A".into(), false)]), [Voice("a".into(), 0.5), VoiceMute("A".into(), false)]);
        // Steps down add up as well; a step after a new volume keeps both.
        assert_eq!(merged(&[Step(-0.25), Step(-0.5)]), [Step(-0.75)]);
        assert_eq!(merged(&[Step(0.25), Mute(true), Step(0.25)]), [Mute(true), Step(0.5)]);
    }
    /// Reads, then sets everything to what it already is.
    #[test]
    fn the_sound_of_this_computer_can_be_read_and_set_to_what_it_is() {
        com();
        let flags = Arc::new(AtomicU32::new(0));
        let post: Post<Sound> = Arc::new(|_| {});
        let Some(mut d) = Desk::new(post, Wake { flags, nudge: Nudge::new(|| {}) }) else { return };
        d.devices();
        d.apply(Cmd::Watch(true));
        assert_eq!(d.now.out.device.is_empty(), d.now.out.devices.is_empty());
        for dev in d.now.out.devices.iter().chain(&d.now.mic.devices) {
            assert!(!dev.id.is_empty() && !dev.name.is_empty(), "{dev:?}");
        }
        let before = d.now.clone();
        if let Some(e) = &d.out {
            // The slider scale is coarser than what is stored, so the exact value goes back in the end.
            let exact = unsafe { e.volume.GetMasterVolumeLevel() }.expect("level");
            let muted = e.level().expect("level").1;
            unsafe { e.volume.SetMasterVolumeLevelScalar(before.out.volume, std::ptr::null()) }.expect("volume");
            e.set_mute(muted).expect("mute");
            unsafe { e.volume.SetMasterVolumeLevel(exact, std::ptr::null()) }.expect("level back");
        }
        for (flow, role) in [eRender, eCapture].into_iter().flat_map(|f| ROLES.map(|r| (f, r))) {
            // One role at a time: the three may well be on different devices.
            let Ok(dev) = (unsafe { d.all.GetDefaultAudioEndpoint(flow, role) }) else { continue };
            let id = id_of(&dev).expect("id");
            set_default(&id, role).expect("default");
            assert_eq!(unsafe { d.all.GetDefaultAudioEndpoint(flow, role) }.ok().and_then(|x| id_of(&x)), Some(id));
        }
        d.look();
        assert_eq!((&d.now.out.device, d.now.out.muted), (&before.out.device, before.out.muted));
        assert!((d.now.out.volume - before.out.volume).abs() < 0.01);
    }
}
