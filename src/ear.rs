//! Ears for the bars at the top: what is being played, as the height of `BANDS` bars, sixty times a second.
//!
//! `Stream` asks Windows for the sound, `Meter` turns it into heights and knows nothing about Windows.
//! Only the heights leave this module; the sound itself is overwritten a moment later.
use crate::os::{owned, spawn, Post};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::*;

pub const BANDS: usize = 28;
/// How often there is a new picture of the bars while anything plays: as often as the eye can use. The ear is their clock, so that a
/// beat does not wait for a second one.
pub const PICTURE: Duration = Duration::from_micros(16_667);

/// A handle to wait on, closed with its owner.
struct Handle(HANDLE);
// Windows lets any thread signal and wait on these.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Handle {
    /// An event that stays set once set, or one that the first wait takes back.
    fn event(stays: bool) -> Result<Self> {
        unsafe { CreateEventW(None, stays, false, PCWSTR::null()).map(Self) }
    }
    /// A timer exact to a millisecond, without making the whole system tick faster.
    fn timer() -> Result<Self> {
        unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).map(Self) }
    }
    fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
    fn is_set(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Ends the listener there is.
static CURRENT: Mutex<Option<Arc<Handle>>> = Mutex::new(None);
fn replace(with: Option<Arc<Handle>>) {
    let old = std::mem::replace(&mut *CURRENT.lock().unwrap_or_else(|e| e.into_inner()), with);
    if let Some(old) = old {
        old.set();
    }
}

/// Listen to what is being played until `stop`; a second call takes the place of the first.
/// Nothing is posted while there is silence, after one last picture with every bar down.
pub fn listen(post: Post<[f32; BANDS]>) {
    let Ok(stop) = Handle::event(true) else { return };
    let stop = Arc::new(stop);
    replace(Some(stop.clone()));
    spawn("ear", move || {
        // Without the audio service there is nothing to hear and nothing to be done about it.
        let _ = run(&stop, &post);
    });
}
/// Returns at once; the thread lets go of the sound device and ends a moment later.
pub fn stop() {
    replace(None);
}

/// The output that somebody has chosen to be listened to; empty: whatever is in use.
static CHOSEN: Mutex<String> = Mutex::new(String::new());
/// From the next look on, listen to this one.
pub fn from(id: &str) {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = id.to_owned();
}
fn chosen(devices: &IMMDeviceEnumerator) -> Option<(String, IMMDevice)> {
    let id = CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // One that has been pulled out is not there, and then it goes on without it.
    (!id.is_empty()).then(|| outputs(devices).into_iter().find(|o| o.0 == id)).flatten()
}

/// How often to look whether the output is still the one in use.
const LOOK: Duration = Duration::from_millis(500);
/// Windows delivers every 10 ms while anything plays. A longer pause than this is silence.
const GAP: Duration = Duration::from_millis(25);
/// How long to doze while silence is all that is delivered.
const DOZE: Duration = Duration::from_millis(30);

fn run(stop: &Handle, post: &Post<[f32; BANDS]>) -> Result<()> {
    let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let (ready, timer) = (Handle::event(false)?, Handle::timer()?);
    let mut meter = Meter::new(48_000);
    let mut stream: Option<Stream> = None;
    let mut looked: Option<Instant> = None;
    // The output in use, and how many looks long it has said that it plays while nothing was heard.
    let (mut first, mut deaf) = (None, 0);
    // It is another one that is listened to, for the one in use gives nothing.
    let mut aside = false;
    // When Windows last delivered, up to when the meter has been given something, and when it last made a picture.
    let (mut heard, mut fed, mut made) = (Instant::now(), Instant::now(), Instant::now());
    loop {
        if looked.is_none_or(|t| t.elapsed() >= LOOK) {
            looked = Some(Instant::now());
            // The output may have changed, vanished, or been taken by one program for itself.
            let wish = chosen(&devices);
            let told = wish.is_some();
            let now = wish.or_else(|| default_output(&devices));
            let id = now.as_ref().map(|n| n.0.clone());
            if id != first || stream.is_none() {
                // The old device is let go of before the next one is asked for.
                drop(stream.take());
                (first, deaf, aside) = (id, 0, false);
                stream = now.and_then(|(_, d)| Stream::open(&d, &ready).ok());
                if let Some(s) = &stream {
                    meter.tune(s.format.rate);
                }
            } else if meter.still < LONG || told {
                deaf = 0;
            } else if let Some((_, d)) = now {
                deaf = if loudness(&d) > PLAYS { deaf + 1 } else { 0 };
                if deaf >= PATIENT && aside {
                    // Nothing comes out there either, and the one in use may give something by now: from the beginning.
                    stream = None;
                } else if deaf >= PATIENT {
                    deaf = 0;
                    let others: Vec<_> = outputs(&devices).into_iter().filter(|o| Some(&o.0) != first.as_ref()).collect();
                    let loud: Vec<f32> = others.iter().map(|o| loudness(&o.1)).collect();
                    if let Some((_, d)) = plays_most(&loud).and_then(|n| others.into_iter().nth(n)) {
                        // Only given up for one that can be heard.
                        if let Ok(s) = Stream::open(&d, &ready) {
                            meter.tune(s.format.rate);
                            stream = Some(s);
                            aside = true;
                        }
                    }
                }
            }
        }
        let now = Instant::now();
        match stream.as_ref().map(|s| s.drain(&mut meter)) {
            Some(Ok(true)) => (heard, fed) = (now, now),
            // Opened afresh at the next look.
            Some(Err(_)) => stream = None,
            _ => {}
        }
        if meter.lit && now - heard > GAP {
            meter.hush(now - fed);
            fed = now;
        }
        if meter.due() {
            let passed = now - std::mem::replace(&mut made, now);
            if let Some(bars) = meter.frame(passed.as_secs_f32()) {
                if !stop.is_set() {
                    post(bars);
                }
            }
        }
        // A program may hold a stream open and play nothing through it. Waking for every packet of that
        // is waste; a few can be looked at together.
        let doze = !meter.lit && meter.still == LONG && now - heard < GAP;
        // While there is something to show, a timer asks: Windows delivers far more often than the bars are shown, and they have to
        // fall even when it goes quiet. In silence it is Windows that says when there is something again.
        let timed = doze || meter.lit || meter.still < LONG && now - heard < GAP;
        if timed {
            wake_in(&timer, if doze { DOZE } else { PICTURE });
        }
        let handles = [stop.0, if timed { timer.0 } else { ready.0 }];
        let woke = unsafe { WaitForMultipleObjects(&handles, false, LOOK.as_millis() as u32) };
        if woke == WAIT_OBJECT_0 || woke == WAIT_FAILED {
            return Ok(());
        }
    }
}
fn wake_in(timer: &Handle, t: Duration) {
    // Negative means from now, in tenths of a microsecond.
    let due = -(t.as_nanos() as i64 / 100);
    unsafe {
        let _ = SetWaitableTimer(timer.0, &due, 0, None, None, false);
    }
}
fn default_output(devices: &IMMDeviceEnumerator) -> Option<(String, IMMDevice)> {
    unsafe {
        let d = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let id = owned(d.GetId().ok()?);
        Some((id, d))
    }
}

/// A device that is only made of software, as some headsets bring one for their surround sound, may play and still give whoever listens
/// nothing but silence: what it plays comes out of another one. An output that says that it is louder than this plays something.
const PLAYS: f32 = 0.005;
/// So many looks it may say so while nothing is heard, before the one is looked for that can be heard.
const PATIENT: u32 = 2;
/// The one that plays the loudest, if any does.
fn plays_most(all: &[f32]) -> Option<usize> {
    (0..all.len()).filter(|n| all[*n] > PLAYS).max_by(|a, b| all[*a].total_cmp(&all[*b]))
}
/// All outputs that are there.
fn outputs(devices: &IMMDeviceEnumerator) -> Vec<(String, IMMDevice)> {
    let one = |all: &IMMDeviceCollection, n| unsafe {
        let d = all.Item(n).ok()?;
        Some((owned(d.GetId().ok()?), d))
    };
    let all = unsafe { devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }.ok();
    all.map_or(vec![], |all| (0..unsafe { all.GetCount() }.unwrap_or(0)).filter_map(|n| one(&all, n)).collect())
}
/// How loud an output is just now, by its own word.
fn loudness(d: &IMMDevice) -> f32 {
    unsafe { d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).and_then(|m| m.GetPeakValue()) }.unwrap_or(0.0)
}

/// How the samples of the mix are laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Format {
    rate: u32,
    channels: usize,
    /// Bytes of one sample of one channel.
    width: usize,
    float: bool,
}
impl Format {
    /// `p` points at a format as Windows hands it out, with whatever follows it.
    unsafe fn read(p: *const WAVEFORMATEX) -> Option<Self> {
        let f = unsafe { p.read_unaligned() };
        let float = match f.wFormatTag as u32 {
            WAVE_FORMAT_PCM => false,
            WAVE_FORMAT_IEEE_FLOAT => true,
            WAVE_FORMAT_EXTENSIBLE if f.cbSize >= 22 => {
                let kind = unsafe { p.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() }.SubFormat;
                if kind != KSDATAFORMAT_SUBTYPE_PCM && kind != KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                    return None;
                }
                kind == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
            }
            _ => return None,
        };
        let (channels, block) = (f.nChannels as usize, f.nBlockAlign as usize);
        if channels == 0 || block % channels != 0 {
            return None;
        }
        let (width, rate) = (block / channels, f.nSamplesPerSec);
        let known = if float { width == 4 } else { matches!(width, 2..=4) };
        (known && (8_000..=768_000).contains(&rate)).then_some(Self { rate, channels, width, float })
    }
    fn sample(&self, b: &[u8]) -> f32 {
        // Whole numbers are aligned to the top, so 24 bits in four bytes read like 32.
        let int = |b: [u8; 4]| i32::from_le_bytes(b) as f32 / 2_147_483_648.0;
        match (self.float, b) {
            (true, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
            (false, &[a, b]) => int([0, 0, a, b]),
            (false, &[a, b, c]) => int([0, a, b, c]),
            (false, &[a, b, c, d]) => int([a, b, c, d]),
            _ => 0.0,
        }
    }
    /// One channel out of all. Divided by two at most: surround sound often plays in only two of its speakers.
    fn mono<'a>(&'a self, bytes: &'a [u8]) -> impl Iterator<Item = f32> + 'a {
        let share = 1.0 / self.channels.min(2) as f32;
        bytes.chunks_exact(self.width * self.channels).map(move |frame| frame.chunks_exact(self.width).map(|s| self.sample(s)).sum::<f32>() * share)
    }
}

/// A copy of everything the output plays.
struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    format: Format,
}
impl Stream {
    fn open(d: &IMMDevice, ready: &Handle) -> Result<Self> {
        unsafe {
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            let mix = client.GetMixFormat()?;
            let format = Format::read(mix);
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
            // A fifth of a second of room, so that a busy moment loses nothing.
            let done = client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, mix, None);
            CoTaskMemFree(Some(mix as _));
            done?;
            let format = format.ok_or(AUDCLNT_E_UNSUPPORTED_FORMAT)?;
            client.SetEventHandle(ready.0)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, format })
        }
    }
    /// Hand all that has arrived to the meter; says whether anything had.
    fn drain(&self, meter: &mut Meter) -> Result<bool> {
        let mut any = false;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                self.capture.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                    (0..n).for_each(|_| meter.push(0.0));
                } else {
                    let bytes = std::slice::from_raw_parts(p, n as usize * self.format.width * self.format.channels);
                    self.format.mono(bytes).for_each(|s| meter.push(s));
                }
                self.capture.ReleaseBuffer(n)?;
                any |= n > 0;
            }
        }
        Ok(any)
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// The lowest and the highest pitch shown.
const FROM: f32 = 40.0;
const TO: f32 = 15_000.0;
/// Samples kept: as long as the longest look.
const LONG: usize = 4096;
/// Bass and middle look at every so manyth sample of a smoothed copy: the same stretch of time for a fraction of the work.
const COARSE: usize = 4;
/// Nothing quieter than -80 dB is a sound.
const GATE: f32 = 1e-4;
/// Loudness from an empty bar to a full one, in dB.
const RANGE: f32 = 34.0;
/// Room above the usual peak, so that a louder one still shows.
const HEAD: f32 = 3.0;
/// The gain goes no higher than what brings this level to the top, or hiss would dance.
const QUIETEST: f32 = -52.0;
/// Seconds a peak is remembered, then how fast the gain forgets it, in dB a second.
const HOLD: f32 = 1.0;
const FORGET: f32 = 8.0;
/// How much of a bar its neighbour has at least: the outline is a wave, not a comb.
const SPREAD: f32 = 0.65;

/// The edge below band `b`; all bands are the same musical interval wide.
fn edge(b: usize) -> f32 {
    FROM * (TO / FROM).powf(b as f32 / BANDS as f32)
}

/// The strength of every pitch in the last few samples: a transform of real numbers, ready to run without asking for memory.
struct Spectrum {
    window: Vec<f32>,
    /// `e^(-2πik/n)` for the first half turn.
    turn: Vec<(f32, f32)>,
    /// The same, in the order the passes of the transform need them.
    passes: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// Mean square of the sound in each bin, as many bins as are wanted.
    power: Vec<f32>,
    scale: f32,
}
impl Spectrum {
    /// `n` samples, a power of two. `fall` of them fade out at the new end: the shorter, the sooner a beat is seen.
    fn new(n: usize, fall: usize) -> Self {
        let rise = n - fall;
        let window: Vec<f32> =
            (0..n).map(|i| if i < rise { 0.5 - 0.5 * (PI * i as f32 / rise as f32).cos() } else { 0.5 + 0.5 * (PI * (i - rise) as f32 / fall as f32).cos() }).collect();
        // One side of the spectrum counts for both.
        let scale = 2.0 / (n as f32 * window.iter().map(|w| w * w).sum::<f32>());
        let point = |k: usize, n: usize| {
            let (s, c) = (-TAU * k as f32 / n as f32).sin_cos();
            (c, s)
        };
        let turn = (0..n / 2).map(|k| point(k, n)).collect();
        let passes = std::iter::successors(Some(8), |len| Some(len * 2)).take_while(|len| *len <= n / 2).flat_map(|len| (0..len / 2).map(move |k| point(k, len))).collect();
        Self { window, turn, passes, re: vec![0.0; n / 2], im: vec![0.0; n / 2], power: vec![0.0; n / 2 + 1], scale }
    }
    /// Look at the samples that end just before `end` of a ring, whose length is a power of two.
    fn measure(&mut self, ring: &[f32], end: usize) {
        let n = self.window.len();
        let half = n / 2;
        let wrap = ring.len() - 1;
        let start = end + ring.len() - n;
        let shift = usize::BITS - half.trailing_zeros();
        // Two real samples make one complex number, which halves the work.
        for (i, w) in self.window.as_chunks::<2>().0.iter().enumerate() {
            let j = i.reverse_bits() >> shift;
            self.re[j] = ring[(start + 2 * i) & wrap] * w[0];
            self.im[j] = ring[(start + 2 * i + 1) & wrap] * w[1];
        }
        // The first two passes turn by quarters only, so they need no multiplying and are done as one.
        for (r, i) in self.re.as_chunks_mut::<4>().0.iter_mut().zip(self.im.as_chunks_mut::<4>().0) {
            let (a, b, c, d) = (r[0] + r[1], r[0] - r[1], r[2] + r[3], r[2] - r[3]);
            let (e, f, g, h) = (i[0] + i[1], i[0] - i[1], i[2] + i[3], i[2] - i[3]);
            *r = [a + c, b + h, a - c, b - h];
            *i = [e + g, f - d, e - g, f + d];
        }
        let (mut len, mut turns) = (8, &self.passes[..]);
        while len <= half {
            let (now, later) = turns.split_at(len / 2);
            for (re, im) in self.re.chunks_exact_mut(len).zip(self.im.chunks_exact_mut(len)) {
                let (ar, br) = re.split_at_mut(len / 2);
                let (ai, bi) = im.split_at_mut(len / 2);
                for ((((ar, ai), br), bi), &(c, s)) in ar.iter_mut().zip(ai).zip(br).zip(bi).zip(now) {
                    let (tr, ti) = (*br * c - *bi * s, *br * s + *bi * c);
                    (*br, *bi) = (*ar - tr, *ai - ti);
                    *ar += tr;
                    *ai += ti;
                }
            }
            turns = later;
            len *= 2;
        }
        // Take apart what the even and the odd samples each contributed.
        for (k, p) in self.power.iter_mut().enumerate() {
            let (a, b) = (k & (half - 1), (half - k) & (half - 1));
            let (er, ei) = (0.5 * (self.re[a] + self.re[b]), 0.5 * (self.im[a] - self.im[b]));
            let (or, oi) = (0.5 * (self.im[a] + self.im[b]), 0.5 * (self.re[b] - self.re[a]));
            let (c, s) = self.turn.get(k).copied().unwrap_or((-1.0, 0.0));
            let (xr, xi) = (er + or * c - oi * s, ei + or * s + oi * c);
            *p = (xr * xr + xi * xi) * self.scale;
        }
    }
}

/// Which bins of which spectrum make up one bar, and how much of each.
#[derive(Clone, Copy, Default)]
struct Band {
    spectrum: usize,
    bin: usize,
    weights: (usize, usize),
    /// Added in dB: music gets weaker towards the treble, and all bars should dance.
    lift: f32,
}

/// Turns samples into bar heights.
struct Meter {
    /// Samples a second that are looked at, and how many of the device's make one of them.
    rate: f32,
    thin: u32,
    sum: f32,
    got: u32,
    ring: Box<[f32; LONG]>,
    at: usize,
    /// The same stretch of time, every `COARSE`th sample.
    coarse: Box<[f32; LONG / COARSE]>,
    /// Samples since the last one above the noise, and since the last picture.
    still: usize,
    fresh: usize,
    /// Long for the bass, which needs it to be told apart, short for the treble, which has to be immediate.
    spectra: [Spectrum; 3],
    bands: [Band; BANDS],
    weights: Vec<f32>,
    /// The level in dB that counts as a usual peak, and how long ago one was last reached.
    top: f32,
    since: f32,
    bars: [f32; BANDS],
    /// Whether any bar is up.
    lit: bool,
}
impl Meter {
    fn new(device_rate: u32) -> Self {
        let thin = ((device_rate as f32 / 48_000.0).round() as u32).max(1);
        let rate = device_rate as f32 / thin as f32;
        // The first two are of the coarse samples: 85 and 43 ms of sound. The last is 21 ms of all of them.
        let mut spectra = [Spectrum::new(LONG / COARSE, LONG / COARSE / 4), Spectrum::new(512, 192), Spectrum::new(1024, 512)];
        let mut weights = Vec::new();
        let bands = std::array::from_fn(|b| {
            let (lo, hi) = (edge(b), edge(b + 1));
            let mid = (lo * hi).sqrt();
            let spectrum = if mid < 200.0 {
                0
            } else if mid < 1200.0 {
                1
            } else {
                2
            };
            let n = spectra[spectrum].window.len();
            let per_bin = if spectrum < 2 { rate / COARSE as f32 } else { rate } / n as f32;
            // In bins, and not past the highest pitch the samples can carry.
            let last = (n / 2 - 1) as f32;
            let (lo, hi) = ((lo / per_bin).min(last), (hi / per_bin).min(last));
            // Between two bins the spectrum is taken as a straight line; this is the area of one bin's share left of `x`.
            let left = |x: f32| {
                let x = x.clamp(-1.0, 1.0);
                if x < 0.0 {
                    (x + 1.0) * (x + 1.0) / 2.0
                } else {
                    1.0 - (1.0 - x) * (1.0 - x) / 2.0
                }
            };
            let bin = lo as usize;
            let from = weights.len();
            weights.extend((bin..=hi.ceil() as usize).map(|k| left(hi - k as f32) - left(lo - k as f32)));
            Band { spectrum, bin, weights: (from, weights.len()), lift: 1.2 * (mid / 160.0).log2().max(0.0) }
        });
        // No bar reads past its own end, so the rest of each spectrum is left unworked.
        for (i, s) in spectra.iter_mut().enumerate() {
            let used = bands.iter().filter(|b| b.spectrum == i).map(|b| b.bin + b.weights.1 - b.weights.0).max();
            s.power.truncate(used.unwrap_or(0));
        }
        Self {
            rate,
            thin,
            sum: 0.0,
            got: 0,
            ring: Box::new([0.0; LONG]),
            at: 0,
            coarse: Box::new([0.0; LONG / COARSE]),
            still: LONG,
            fresh: 0,
            spectra,
            bands,
            weights,
            top: QUIETEST,
            since: 0.0,
            bars: [0.0; BANDS],
            lit: false,
        }
    }
    /// Another device; what is shown and the gain carry over.
    fn tune(&mut self, device_rate: u32) {
        let (top, bars, lit) = (self.top, self.bars, self.lit);
        *self = Self { top, bars, lit, ..Self::new(device_rate) };
    }
    fn push(&mut self, s: f32) {
        // Whatever a program or a driver puts in the mix, only numbers go further.
        self.sum += if s.is_finite() { s.clamp(-16.0, 16.0) } else { 0.0 };
        self.got += 1;
        if self.got < self.thin {
            return;
        }
        let s = self.sum / self.thin as f32;
        (self.sum, self.got) = (0.0, 0);
        self.ring[self.at] = s;
        self.at = (self.at + 1) % LONG;
        if self.at.is_multiple_of(COARSE) {
            // Smoothed over the last seven, or the treble would pose as bass.
            let back = |k: usize| self.ring[(self.at + LONG - 1 - k) % LONG];
            self.coarse[self.at / COARSE % (LONG / COARSE)] = (back(0) + back(6) + 2.0 * (back(1) + back(5)) + 3.0 * (back(2) + back(4)) + 4.0 * back(3)) / 16.0;
        }
        self.still = if s.abs() > GATE { 0 } else { (self.still + 1).min(LONG) };
        self.fresh += 1;
    }
    /// So long without sound.
    fn hush(&mut self, t: Duration) {
        let n = (t.as_secs_f32() * self.rate) as usize;
        (0..n.min(LONG) * self.thin as usize).for_each(|_| self.push(0.0));
    }
    /// Enough is new for another picture.
    fn due(&self) -> bool {
        self.fresh as f32 >= self.rate / 110.0
    }
    /// The next picture, `passed` seconds after the one before; nothing when it would be another one with every bar down.
    fn frame(&mut self, passed: f32) -> Option<[f32; BANDS]> {
        // By the clock and not by what has come in: Windows brings one piece or two between two pictures, and what falls would go down
        // in uneven steps. But after a silence, not much more than what has been heard.
        let dt = passed.min(self.fresh as f32 / self.rate + 0.01).min(0.1);
        self.fresh = 0;
        let mut aim = [0.0; BANDS];
        // In silence there is nothing to work out, and the gain waits.
        if self.still < LONG {
            let [bass, middle, treble] = &mut self.spectra;
            // The slot after the newest coarse sample.
            let end = self.at / COARSE + 1;
            bass.measure(&self.coarse[..], end);
            middle.measure(&self.coarse[..], end);
            treble.measure(&self.ring[..], self.at);
            let level = self.bands.map(|b| {
                let power = self.weights[b.weights.0..b.weights.1].iter().zip(&self.spectra[b.spectrum].power[b.bin..]).map(|(w, p)| w * p).sum::<f32>();
                10.0 * power.max(1e-12).log10() + b.lift
            });
            self.follow(level.iter().copied().fold(f32::MIN, f32::max), dt);
            aim = level.map(|db| height(db - self.top));
            for i in 1..BANDS {
                aim[i] = aim[i].max(aim[i - 1] * SPREAD);
            }
            for i in (0..BANDS - 1).rev() {
                aim[i] = aim[i].max(aim[i + 1] * SPREAD);
            }
        }
        // Up almost at once, down like something that was thrown.
        let (up, down) = (1.0 - (-dt / 0.006).exp(), 1.0 - (-dt / 0.13).exp());
        for (bar, aim) in self.bars.iter_mut().zip(aim) {
            *bar += (aim - *bar) * if aim > *bar { up } else { down };
            if aim == 0.0 && *bar < 0.01 {
                *bar = 0.0;
            }
        }
        let was = std::mem::replace(&mut self.lit, self.bars.iter().any(|b| *b > 0.0));
        (self.lit || was).then_some(self.bars)
    }
    /// The gain: quickly down for something louder, slowly up after something quieter.
    fn follow(&mut self, loudest: f32, dt: f32) {
        if loudest > self.top {
            self.top += (loudest - self.top) * (1.0 - (-dt / 0.05).exp());
        }
        self.since = if loudest > self.top - 3.0 { 0.0 } else { self.since + dt };
        if self.since > HOLD {
            self.top = (self.top - FORGET * dt).max(loudest).max(QUIETEST);
        }
    }
}
/// The height of a bar for a level so many dB above the usual peak. The top is approached, never stuck to.
fn height(over: f32) -> f32 {
    let x = ((over - HEAD) / RANGE + 1.0).max(0.0);
    const KNEE: f32 = 0.75;
    if x <= KNEE {
        x
    } else {
        KNEE + (1.0 - KNEE) * (1.0 - (-(x - KNEE) / (1.0 - KNEE)).exp())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    struct Noise(u32);
    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }
    /// Feed `seconds` of a sound the way Windows does, 10 ms at a time, and collect the pictures.
    fn play(m: &mut Meter, rate: u32, seconds: f32, mut s: impl FnMut(f32) -> f32) -> Vec<[f32; BANDS]> {
        let (mut out, step) = (vec![], rate as usize / 100);
        for block in 0..(seconds * 100.0) as usize {
            for i in 0..step {
                m.push(s((block * step + i) as f32 / rate as f32));
            }
            if m.due() {
                out.extend(m.frame(0.01));
            }
        }
        out
    }
    fn mean(frames: &[[f32; BANDS]]) -> [f32; BANDS] {
        std::array::from_fn(|b| frames.iter().map(|f| f[b]).sum::<f32>() / frames.len().max(1) as f32)
    }
    fn loudest(f: &[f32; BANDS]) -> f32 {
        f.iter().copied().fold(0.0, f32::max)
    }
    /// Kick, bass, a chord and hi-hats at 120 beats a minute, never past full scale.
    fn music() -> impl FnMut(f32) -> f32 {
        let mut n = Noise(9);
        move |t| {
            let beat = t % 0.5;
            let kick = (TAU * (55.0 * beat + 2.0 * (1.0 - (-beat * 30.0).exp()))).sin() * (-beat / 0.07).exp();
            let chord: f32 = [220.0, 277.2, 329.6, 1318.5].iter().map(|f| (TAU * f * t).sin()).sum::<f32>() / 4.0;
            let hat = n.next() * (-((t + 0.25) % 0.5) / 0.03).exp();
            0.5 * kick + 0.2 * (TAU * 110.0 * t).sin() + 0.2 * chord + 0.1 * hat
        }
    }

    #[test]
    fn the_transform_matches_a_plain_one() {
        let mut ring = [0.0; LONG];
        let mut n = Noise(1);
        ring.iter_mut().for_each(|s| *s = n.next());
        let mut s = Spectrum::new(64, 32);
        let end = 100;
        s.measure(&ring, end);
        for k in 0..=32 {
            let (mut re, mut im) = (0.0, 0.0);
            for i in 0..64 {
                let x = ring[(end + LONG - 64 + i) % LONG] * s.window[i];
                let a = -TAU * (k * i) as f32 / 64.0;
                re += x * a.cos();
                im += x * a.sin();
            }
            let plain = (re * re + im * im) * s.scale;
            assert!((plain - s.power[k]).abs() < 1e-5, "bin {k}: {plain} {}", s.power[k]);
        }
    }

    #[test]
    fn every_bar_has_a_bin_of_its_own() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let m = Meter::new(rate);
            let main = m.bands.map(|b| {
                let w = &m.weights[b.weights.0..b.weights.1];
                (b.spectrum, b.bin + (0..w.len()).max_by(|x, y| w[*x].total_cmp(&w[*y])).unwrap())
            });
            for (i, p) in main.windows(2).enumerate() {
                assert_ne!(p[0], p[1], "bars {i} and {} at {rate}", i + 1);
            }
        }
    }

    #[test]
    fn a_tone_lights_its_own_bar() {
        for rate in [44_100, 48_000, 96_000, 192_000] {
            for band in 0..BANDS {
                let hz = (edge(band) * edge(band + 1)).sqrt();
                let mut m = Meter::new(rate);
                let all = play(&mut m, rate, 1.0, |t| 0.3 * (TAU * hz * t).sin());
                let f = mean(&all[all.len() / 2..]);
                let top = (0..BANDS).max_by(|x, y| f[*x].total_cmp(&f[*y])).unwrap();
                assert_eq!(top, band, "{hz} Hz at {rate}: {f:?}");
                assert!(f[band] > 0.6, "{hz} Hz at {rate}: {}", f[band]);
            }
        }
    }

    #[test]
    fn treble_leaves_the_bass_alone() {
        for rate in [44_100, 48_000] {
            // Around a quarter of the rate and its double is where the coarse copy could mistake them.
            for hz in [3_000.0, 6_000.0, rate as f32 / 4.0 - 100.0, rate as f32 / 4.0 + 100.0, rate as f32 / 2.0 - 100.0] {
                let mut m = Meter::new(rate);
                // Counted in samples and in double precision: a rounded clock is hiss of its own at these pitches.
                let mut i = 0u32;
                let all = play(&mut m, rate, 1.0, |_| {
                    i += 1;
                    0.3 * (std::f64::consts::TAU * f64::from(hz) * f64::from(i) / f64::from(rate)).sin() as f32
                });
                let f = mean(&all[all.len() / 2..]);
                // Nothing but the slope that the spreading gives the tone's own bar.
                let top = (0..BANDS).max_by(|x, y| f[*x].total_cmp(&f[*y])).unwrap();
                for (b, v) in f.iter().enumerate().take(15) {
                    let slope = f[top] * SPREAD.powi(top.abs_diff(b) as i32);
                    assert!(*v < slope + 0.02, "{hz} Hz at {rate}, bar {b}: {f:.2?}");
                }
            }
        }
    }

    #[test]
    fn silence_is_zero_and_said_once() {
        let mut m = Meter::new(48_000);
        assert!(play(&mut m, 48_000, 2.0, |_| 0.0).is_empty());
        // Hiss far below anything audible is silence too.
        let mut n = Noise(3);
        assert!(play(&mut m, 48_000, 1.0, |_| n.next() * 5e-5).is_empty());
        assert!(!play(&mut m, 48_000, 1.0, |t| 0.3 * (TAU * 440.0 * t).sin()).is_empty());
        let after = play(&mut m, 48_000, 3.0, |_| 0.0);
        let fall = after.len() as f32 / 100.0;
        assert_eq!(after.last(), Some(&[0.0; BANDS]));
        assert_eq!(after.iter().filter(|f| **f == [0.0; BANDS]).count(), 1);
        assert!(fall > 0.25 && fall < 1.2, "{fall} s to fall");
        println!("bars are down {fall} s after the sound stops");
        assert!(play(&mut m, 48_000, 1.0, |_| 0.0).is_empty());
    }

    #[test]
    fn pink_noise_is_level_and_white_noise_does_not_clip() {
        for rate in [44_100, 48_000, 96_000] {
            let (mut n, mut b) = (Noise(7), [0.0f32; 7]);
            // Paul Kellet's filter; above 48 kHz it is run at half the rate.
            let step = if rate > 50_000 { 2 } else { 1 };
            let (mut i, mut held) = (0, 0.0);
            let mut m = Meter::new(rate);
            let all = play(&mut m, rate, 20.0, |_| {
                if i % step == 0 {
                    let w = n.next();
                    b[0] = 0.99886 * b[0] + w * 0.0555179;
                    b[1] = 0.99332 * b[1] + w * 0.0750759;
                    b[2] = 0.96900 * b[2] + w * 0.153852;
                    b[3] = 0.86650 * b[3] + w * 0.3104856;
                    b[4] = 0.55000 * b[4] + w * 0.5329522;
                    b[5] = -0.7616 * b[5] - w * 0.016898;
                    held = 0.05 * (b.iter().sum::<f32>() + w * 0.5362);
                    b[6] = w * 0.115926;
                }
                i += 1;
                held
            });
            let f = mean(&all[200..]);
            let (lo, hi) = (f.iter().copied().fold(1.0, f32::min), loudest(&f));
            println!("pink at {rate}: {lo:.3} to {hi:.3}, ratio {:.2}", hi / lo);
            println!("{f:.2?}");
            assert!(hi / lo < 2.2, "{f:?}");

            let mut m = Meter::new(rate);
            let all = play(&mut m, rate, 10.0, |_| n.next());
            let full = all[100..].iter().flatten().filter(|v| **v > 0.97).count();
            let most = all.iter().map(loudest).fold(0.0, f32::max);
            println!("white at {rate}: highest {most:.3}, {full} bars above 0.97");
            assert!(most < 1.0 && full == 0);
        }
    }

    #[test]
    fn kicks_stand_apart() {
        let mut m = Meter::new(48_000);
        let all = play(&mut m, 48_000, 8.0, |t| {
            let beat = t % 0.5;
            0.6 * (TAU * (55.0 * beat + 2.0 * (1.0 - (-beat * 30.0).exp()))).sin() * (-beat / 0.07).exp()
        });
        // 100 pictures a second, a kick every 50.
        assert!(all.len() > 750, "{}", all.len());
        for band in 0..5 {
            for beat in all[200..700].as_chunks::<50>().0 {
                let (lo, hi) = beat.iter().fold((1.0f32, 0.0f32), |(l, h), f| (l.min(f[band]), h.max(f[band])));
                assert!(hi > 0.4 && hi - lo > 0.35, "bar {band}: {lo} to {hi}");
            }
        }
        let beat: Vec<f32> = all[400..450].iter().map(|f| f[1]).collect();
        println!("one kick in bar 1, every 20 ms: {:.2?}", beat.iter().step_by(2).collect::<Vec<_>>());
    }

    #[test]
    fn quiet_and_loud_both_dance() {
        let mut m = Meter::new(48_000);
        let mut s = music();
        for (db, say) in [(0.0, "0 dB"), (-30.0, "-30 dB after 0 dB"), (-45.0, "-45 dB"), (0.0, "0 dB after -45 dB")] {
            let gain = 10f32.powf(db / 20.0);
            let all = play(&mut m, 48_000, 14.0, |t| gain * s(t));
            let late = &all[800..];
            let mut peaks: Vec<f32> = late.iter().map(loudest).collect();
            peaks.sort_by(f32::total_cmp);
            let full = late.iter().filter(|f| loudest(f) > 0.99).count() as f32 / late.len() as f32;
            let avg = mean(late).iter().sum::<f32>() / BANDS as f32;
            let (median, high) = (peaks[peaks.len() / 2], peaks[peaks.len() * 95 / 100]);
            println!("{say}: highest bar median {median:.2}, 95th {high:.2}, average bar {avg:.2}, full {:.1}%, gain at {:.1} dB", full * 100.0, m.top);
            assert!(median >= 0.5 && full < 0.05, "{say}");
        }
    }

    #[test]
    fn garbage_in_numbers_out() {
        for rate in [8_000, 16_000, 48_000, 192_000, 384_000] {
            let mut m = Meter::new(rate);
            let mut n = Noise(5);
            let all = play(&mut m, rate, 2.0, |_| match (n.next() * 4.0).abs() as u32 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => -f32::MAX,
                _ => n.next() * 1e30,
            });
            assert!(all.iter().flatten().all(|v| (0.0..1.0).contains(v)));
            assert!(m.top.is_finite() && m.ring.iter().all(|s| s.is_finite()));
            assert!(play(&mut m, rate, 3.0, |_| f32::NAN).last().is_none_or(|f| *f == [0.0; BANDS]));
        }
    }

    #[test]
    fn every_way_of_writing_a_sample_is_read() {
        let f = |channels, width, float| Format { rate: 48_000, channels, width, float };
        let one = |f: Format, b: &[u8]| f.mono(b).collect::<Vec<_>>();
        assert_eq!(one(f(1, 2, false), &(-16384i16).to_le_bytes()), [-0.5]);
        assert_eq!(one(f(1, 3, false), &[0, 0, 0xc0]), [-0.5]);
        assert_eq!(one(f(1, 4, false), &0x4000_0000i32.to_le_bytes()), [0.5]);
        assert_eq!(one(f(1, 4, true), &0.25f32.to_le_bytes()), [0.25]);
        // Two channels are averaged; of eight, two that play are still heard as loud.
        let eight: Vec<u8> = [0.5f32, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(one(f(8, 4, true), &eight), [0.5]);
        assert_eq!(one(f(2, 4, true), &eight[..8]), [0.5]);
        // Half a frame at the end is no frame.
        assert_eq!(one(f(2, 2, false), &[0; 6]).len(), 1);
    }

    #[test]
    fn the_formats_of_windows_are_understood() {
        let plain = |tag: u32, channels: u16, bits: u16| WAVEFORMATEX {
            wFormatTag: tag as u16,
            nChannels: channels,
            nSamplesPerSec: 96_000,
            nAvgBytesPerSec: 0,
            nBlockAlign: channels * bits / 8,
            wBitsPerSample: bits,
            cbSize: 0,
        };
        let read = |f: &WAVEFORMATEX| unsafe { Format::read(f) };
        assert_eq!(read(&plain(WAVE_FORMAT_PCM, 2, 16)), Some(Format { rate: 96_000, channels: 2, width: 2, float: false }));
        assert_eq!(read(&plain(WAVE_FORMAT_IEEE_FLOAT, 6, 32)), Some(Format { rate: 96_000, channels: 6, width: 4, float: true }));
        for (kind, float) in [(KSDATAFORMAT_SUBTYPE_PCM, false), (KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, true)] {
            let mut x = WAVEFORMATEXTENSIBLE { Format: plain(WAVE_FORMAT_EXTENSIBLE, 8, 32), SubFormat: kind, ..Default::default() };
            x.Format.cbSize = 22;
            let p = std::ptr::from_ref(&x).cast();
            assert_eq!(unsafe { Format::read(p) }, Some(Format { rate: 96_000, channels: 8, width: 4, float }));
        }
        assert_eq!(read(&plain(WAVE_FORMAT_PCM, 0, 16)), None);
        assert_eq!(read(&plain(WAVE_FORMAT_PCM, 2, 8)), None);
        assert_eq!(read(&plain(0x55, 2, 16)), None);
    }

    #[test]
    fn bars_fall_evenly_between_the_pieces_of_windows() {
        let mut m = Meter::new(48_000);
        play(&mut m, 48_000, 1.0, |t| 0.3 * (TAU * 1000.0 * t).sin());
        // Silence from here: a piece every 10 ms, a picture every 16.7, so there are one or two new pieces in each.
        let (mut fed, mut before, mut falls) = (0, 0.0, vec![]);
        for k in 1..40 {
            let upto = k * 5 / 3 * 480;
            (fed..upto).for_each(|_| m.push(0.0));
            fed = upto;
            let now = loudest(&m.frame(PICTURE.as_secs_f32()).unwrap_or_default());
            // Once the longest look holds nothing of the tone any more.
            if k > 9 && now > 0.02 {
                falls.push(now / before);
            }
            before = now;
        }
        let even = (-PICTURE.as_secs_f32() / 0.13).exp();
        assert!(falls.len() > 8 && falls.iter().all(|f| (f - even).abs() < 0.01), "{even}: {falls:?}");
    }

    /// Not a check but a measurement: `cargo test --release -- --ignored --nocapture`.
    #[test]
    fn where_the_sound_comes_out_is_the_loudest_that_plays() {
        assert_eq!(plays_most(&[0.0, 0.2, 0.95, 0.0]), Some(2));
        assert_eq!((plays_most(&[0.0, 0.001]), plays_most(&[]), plays_most(&[f32::NAN, 0.3])), (None, None, Some(1)));
    }
    /// The whole way, with what plays on this computer just now.
    #[test]
    #[ignore = "listens to what is played"]
    fn the_bars_move_while_something_plays() {
        let (tx, rx) = std::sync::mpsc::channel();
        listen(std::sync::Arc::new(move |b| _ = tx.send(b)));
        let begun = Instant::now();
        let mut top = 0.0f32;
        while begun.elapsed() < Duration::from_secs(4) {
            top = rx.recv_timeout(Duration::from_millis(100)).map_or(top, |b: [f32; BANDS]| b.into_iter().fold(top, f32::max));
        }
        stop();
        println!("the highest bar: {top:.2}");
        assert!(top > 0.3);
    }
    /// Says how loud each output is to a new listener just now, and nothing of what is played.
    #[test]
    #[ignore = "listens to what is played"]
    fn what_a_new_listener_hears() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.unwrap();
        let first = default_output(&devices).unwrap().0;
        for (id, d) in outputs(&devices) {
            let ready = Handle::event(false).unwrap();
            let is_first = id == first;
            let Ok(s) = Stream::open(&d, &ready) else { continue };
            let (mut meter, mut said, mut heard, begun) = (Meter::new(s.format.rate), 0.0f32, 0.0f32, Instant::now());
            while begun.elapsed() < Duration::from_millis(700) {
                s.drain(&mut meter).unwrap();
                heard = meter.ring.iter().fold(heard, |a, v| a.max(v.abs()));
                said = said.max(loudness(&d));
                std::thread::sleep(Duration::from_millis(10));
            }
            println!("{}: the device says {said:.3}, a listener hears {heard:.3}, {:?}", if is_first { "the default" } else { "another" }, s.format);
        }
    }
    #[test]
    #[ignore]
    fn how_soon_a_tone_shows() {
        for hz in [60.0, 110.0, 250.0, 1000.0, 4000.0, 8000.0] {
            let band = (0..BANDS).find(|b| edge(b + 1) > hz).unwrap();
            let mut m = Meter::new(48_000);
            // Some other sound first, so that the gain is where it would be.
            play(&mut m, 48_000, 1.0, |t| 0.01 * (TAU * if hz < 500.0 { 2000.0 } else { 100.0 } * t).sin());
            play(&mut m, 48_000, 1.0, |_| 0.0);
            let (mut first, mut half) = (None, None);
            for block in 0..50 {
                (0..480).for_each(|i| m.push(0.01 * (TAU * hz * (block * 480 + i) as f32 / 48_000.0).sin()));
                let v = m.frame(0.01).map_or(0.0, |f| f[band]);
                let ms = (block + 1) * 10;
                first = first.or((v > 0.05).then_some(ms));
                half = half.or((v > 0.5).then_some(ms));
            }
            println!("{hz:>5} Hz (bar {band:>2}): shows after {first:?} ms of sound, half height after {half:?} ms");
        }
    }

    /// What the thread costs with its sleeps, which the next one does not count: asked as often as before, and as now.
    #[test]
    #[ignore]
    fn what_a_second_of_listening_costs() {
        let timer = Handle::timer().unwrap();
        let mut s = music();
        let sound: Vec<f32> = (0..48_000 * 4).map(|i| s(i as f32 / 48_000.0)).collect();
        let cycles = || {
            let mut c = 0;
            unsafe { windows::Win32::System::WindowsProgramming::QueryThreadCycleTime(GetCurrentThread(), &mut c).unwrap() };
            c
        };
        for pace in [Duration::from_millis(10), PICTURE] {
            let mut m = Meter::new(48_000);
            let (mut fed, mut pictures) = (0, 0);
            let (start, from) = (Instant::now(), cycles());
            while start.elapsed() < Duration::from_secs(3) {
                wake_in(&timer, pace);
                unsafe { WaitForSingleObject(timer.0, 100) };
                let now = ((start.elapsed().as_secs_f64() * 48_000.0) as usize).min(sound.len());
                sound[fed..now].iter().for_each(|s| m.push(*s));
                fed = now;
                if m.due() {
                    pictures += m.frame(pace.as_secs_f32()).is_some() as u32;
                }
            }
            println!("every {pace:?}: {:.2} M cycles a second, {} pictures a second", (cycles() - from) as f64 / 3e6, pictures / 3);
        }
    }

    #[test]
    #[ignore]
    fn how_long_a_picture_takes() {
        for rate in [48_000, 192_000] {
            let mut m = Meter::new(rate);
            let mut s = music();
            let sound: Vec<f32> = (0..rate * 20).map(|i| s(i as f32 / rate as f32)).collect();
            let start = Instant::now();
            let mut n = 0;
            for block in sound.chunks(rate as usize / 100) {
                block.iter().for_each(|s| m.push(*s));
                n += m.frame(0.01).is_some() as u32;
            }
            let each = start.elapsed().as_secs_f64() / n as f64;
            println!("{rate}: {:.1} µs a picture, {:.3}% of a core at 100 a second", each * 1e6, each * 100.0 * 100.0);
        }
    }
    #[test]
    fn what_is_no_sample_of_a_known_kind_is_silence() {
        let f = Format { rate: 48_000, channels: 1, width: 5, float: false };
        assert_eq!(f.mono(&[1; 10]).collect::<Vec<_>>(), [0.0, 0.0]);
        let format =
            WAVEFORMATEX { wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16, nChannels: 2, nSamplesPerSec: 48_000, nAvgBytesPerSec: 0, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 22 };
        let mut x = WAVEFORMATEXTENSIBLE { Format: format, ..Default::default() };
        let read = |x: &WAVEFORMATEXTENSIBLE| unsafe { Format::read(std::ptr::from_ref(x).cast()) };
        // Another kind of sound, such as what goes to a receiver undecoded.
        x.SubFormat = windows::core::GUID::from_u128(0x92);
        assert_eq!(read(&x), None);
        x.SubFormat = KSDATAFORMAT_SUBTYPE_PCM;
        assert!(read(&x).is_some());
        // Too short to say which kind it is, uneven frames, and rates nothing plays at.
        x.Format.cbSize = 2;
        assert_eq!(read(&x), None);
        x.Format.cbSize = 22;
        x.Format.nBlockAlign = 7;
        assert_eq!(read(&x), None);
        x.Format.nBlockAlign = 8;
        for rate in [0, 7_999, 768_001, u32::MAX] {
            x.Format.nSamplesPerSec = rate;
            assert_eq!(read(&x), None, "{}", rate);
        }
    }

    #[test]
    fn a_silence_is_made_up_for_and_never_more_than_is_looked_at() {
        for (rate, thin) in [(48_000, 1), (192_000, 4)] {
            let mut m = Meter::new(rate);
            m.hush(Duration::from_millis(10));
            assert_eq!((m.fresh, m.thin), (480, thin));
            m.fresh = 0;
            m.hush(Duration::from_secs(3600));
            assert_eq!(m.fresh, LONG);
        }
    }

    #[test]
    fn another_device_keeps_what_is_shown_and_the_gain() {
        let mut m = Meter::new(48_000);
        play(&mut m, 48_000, 1.0, |t| 0.3 * (TAU * 440.0 * t).sin());
        let (top, bars) = (m.top, m.bars);
        m.tune(96_000);
        assert_eq!((m.top, m.bars, m.lit, m.thin, m.still), (top, bars, true, 2, LONG));
    }

    #[test]
    fn the_gain_holds_a_peak_and_then_forgets_it_slowly() {
        let mut m = Meter::new(48_000);
        (0..100).for_each(|_| m.follow(-10.0, 0.01));
        assert!((m.top + 10.0).abs() < 0.01, "{}", m.top);
        // Within the hold nothing moves, after it so many dB a second, and never below what is too quiet.
        (0..90).for_each(|_| m.follow(-40.0, 0.01));
        assert!((m.top + 10.0).abs() < 0.01, "{}", m.top);
        (0..110).for_each(|_| m.follow(-40.0, 0.01));
        assert!((m.top + 10.0 + FORGET).abs() < 0.2, "{}", m.top);
        (0..1000).for_each(|_| m.follow(-200.0, 0.01));
        assert_eq!(m.top, QUIETEST);
    }

    #[test]
    fn the_one_who_listens_is_ended_by_the_next_and_by_stop() {
        // Reads what the output plays, if there is an output; it makes no sound and changes nothing.
        let post: Post<[f32; BANDS]> = Arc::new(|_| {});
        let released = |post: &Post<[f32; BANDS]>| {
            let until = Instant::now() + Duration::from_secs(10);
            while Arc::strong_count(post) > 1 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            Arc::strong_count(post) == 1
        };
        listen(post.clone());
        let first = CURRENT.lock().unwrap().clone().unwrap();
        assert!(!first.is_set());
        listen(post.clone());
        assert!(first.is_set(), "a second call takes the place of the first");
        std::thread::sleep(Duration::from_millis(40));
        stop();
        assert!(CURRENT.lock().unwrap().is_none());
        assert!(released(&post), "a thread did not end");
    }
}
