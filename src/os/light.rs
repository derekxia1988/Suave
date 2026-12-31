//! How bright the main screen is: the panel of a laptop (WMI or the backlight driver), or a monitor that listens to DDC/CI.
use super::Post;
use std::sync::mpsc::{channel, Receiver, Sender};
use windows::core::w;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Look again; screens may have come or gone.
    Look,
    /// 0 to 1.
    Set(f32),
}

/// The requests of the backlight interface of Windows (CTL_CODE of the video device, numbers 0x125 to 0x127).
const LEVELS: u32 = 0x23_0494;
const ASK: u32 = 0x23_0498;
const TELL: u32 = 0x23_049C;

/// The backlight of a built-in panel. It counts in percent.
struct Panel {
    device: HANDLE,
    levels: Vec<u8>,
}
/// Is the computer on mains power? The driver keeps one brightness for that and one for the battery.
fn mains() -> bool {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut p) }.is_err() || p.ACLineStatus != 0
}
impl Panel {
    fn open() -> Option<Panel> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let device = unsafe { CreateFileW(w!(r"\\.\LCD"), (GENERIC_READ | GENERIC_WRITE).0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok()?;
        let mut p = Panel { device, levels: Vec::new() };
        let mut levels = [0u8; 256];
        let n = p.ask(LEVELS, &[], &mut levels)?;
        p.levels = levels[..n].to_vec();
        (!p.levels.is_empty()).then_some(p)
    }
    fn ask(&self, what: u32, given: &[u8], back: &mut [u8]) -> Option<usize> {
        let mut n = 0;
        let given = (!given.is_empty()).then_some(given);
        let out = (!back.is_empty()).then_some(back.as_mut_ptr() as *mut _);
        unsafe { DeviceIoControl(self.device, what, given.map(|g| g.as_ptr() as *const _), given.map_or(0, <[u8]>::len) as u32, out, back.len() as u32, Some(&mut n), None) }
            .ok()?;
        Some((n as usize).min(back.len()))
    }
    fn read(&self) -> Option<f32> {
        // Which values count, then the one on mains and the one on battery.
        let mut b = [0u8; 3];
        (self.ask(ASK, &[], &mut b)? == 3).then_some(())?;
        let v = b[if mains() { 1 } else { 2 }];
        (v <= 100).then_some(v as f32 / 100.0)
    }
    fn write(&self, v: f32) -> Option<f32> {
        let level = nearest(&self.levels, v)?;
        // Only the value for the power that is in use; the other one stays as the user left it.
        self.ask(TELL, &[if mains() { 1 } else { 2 }, level, level], &mut [])?;
        Some(level as f32 / 100.0)
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.device) };
    }
}
/// The step the panel has that is closest to this.
fn nearest(levels: &[u8], v: f32) -> Option<u8> {
    let want = (v * 100.0).round() as i32;
    levels.iter().copied().filter(|l| *l <= 100).min_by_key(|l| (*l as i32 - want).abs())
}

/// A monitor that is spoken to over its cable.
struct Monitor {
    handle: HANDLE,
    min: u32,
    max: u32,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = unsafe { DestroyPhysicalMonitor(self.handle) };
    }
}
/// The brightness between 0 and 1 in the numbers of the monitor, and back.
fn raw(v: f32, min: u32, max: u32) -> u32 {
    min + (v.clamp(0.0, 1.0) * (max - min) as f32).round() as u32
}
fn level(raw: u32, min: u32, max: u32) -> f32 {
    (raw - min) as f32 / (max - min) as f32
}
impl Monitor {
    /// The first of the monitors behind the main screen that answers sensibly, and what it says.
    fn open() -> Option<(Monitor, f32)> {
        let screen = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        let mut n = 0;
        unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut n) }.ok()?;
        let mut all = vec![PHYSICAL_MONITOR::default(); n.min(8) as usize];
        unsafe { GetPhysicalMonitorsFromHMONITOR(screen, &mut all) }.ok()?;
        // Each handle is owned from here on, so that those not chosen are given back.
        let all: Vec<Monitor> = all.iter().map(|p| Monitor { handle: p.hPhysicalMonitor, min: 0, max: 0 }).collect();
        all.into_iter().find_map(|mut m| {
            // Twice, and then it is left alone.
            let (min, now, max) = m.ask().or_else(|| m.ask())?;
            (m.min, m.max) = (min, max);
            Some((m, level(now, min, max)))
        })
    }
    /// Least, present and most; None if it says nothing or nonsense.
    fn ask(&self) -> Option<(u32, u32, u32)> {
        let (mut min, mut now, mut max) = (0, 0, 0);
        let ok = unsafe { GetMonitorBrightness(self.handle, &mut min, &mut now, &mut max) } != 0;
        (ok && min < max && max <= 0xFFFF && (min..=max).contains(&now)).then_some((min, now, max))
    }
    fn write(&self, v: f32) -> Option<f32> {
        let to = raw(v, self.min, self.max);
        (unsafe { SetMonitorBrightness(self.handle, to) } != 0).then(|| level(to, self.min, self.max))
    }
}

/// Is the main screen the panel built into the computer?
fn built_in() -> bool {
    let (mut paths, mut modes) = (0, 0);
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) }.is_err() {
        return false;
    }
    let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    if unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), None) }.is_err() {
        return false;
    }
    path.iter().take(paths as usize).any(|p| {
        let kind = p.targetInfo.outputTechnology;
        let inside = [
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
        ]
        .contains(&kind);
        // The main screen is the one at the origin of the desktop.
        let index = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
        let main = mode.get(index).is_some_and(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE && unsafe { m.Anonymous.sourceMode.position } == Default::default());
        inside && main
    })
}

enum Kind {
    Panel(Panel),
    Monitor(Monitor),
}
struct Screen {
    kind: Kind,
    level: f32,
}
impl Screen {
    fn find() -> Option<Screen> {
        if built_in() {
            let p = Panel::open()?;
            let level = p.read()?;
            Some(Screen { kind: Kind::Panel(p), level })
        } else {
            Monitor::open().map(|(m, level)| Screen { kind: Kind::Monitor(m), level })
        }
    }
    fn set(&mut self, v: f32) -> bool {
        let done = match &self.kind {
            Kind::Panel(p) => p.write(v),
            Kind::Monitor(m) => m.write(v),
        };
        done.map(|level| self.level = level).is_some()
    }
}

fn run(commands: Receiver<Cmd>, post: &(dyn Fn(Option<f32>) + Send + Sync)) {
    // Outer None: not looked yet. Inner None: there is nothing to turn, or it failed, until the next look.
    let mut screen: Option<Option<Screen>> = None;
    let mut told = None;
    let mut waiting = None;
    while let Some(first) = waiting.take().or_else(|| commands.recv().ok()) {
        // Of all that has piled up while a slow monitor was busy, one look and the last value are enough.
        let (mut look, mut to) = (false, None);
        for c in std::iter::once(first).chain(commands.try_iter()) {
            match c {
                Cmd::Look => look = true,
                Cmd::Set(v) if v.is_finite() => to = Some(v.clamp(0.0, 1.0)),
                Cmd::Set(_) => {}
            }
        }
        if look || (to.is_some() && screen.is_none()) {
            // Let go of the old one before asking for it anew.
            drop(screen.take());
            screen = Some(Screen::find());
        }
        if let (Some(v), Some(slot)) = (to, screen.as_mut()) {
            if slot.as_mut().is_some_and(|s| !s.set(v)) {
                // Handles go stale over sleep and when screens change: open anew once before giving up.
                drop(slot.take());
                *slot = Screen::find().and_then(|mut s| s.set(v).then_some(s));
            }
        }
        // With more to do already, what we know now is old news.
        waiting = commands.try_recv().ok();
        if waiting.is_none() {
            let now = screen.as_ref().and_then(|s| s.as_ref()).map(|s| s.level);
            if screen.is_some() && told != Some(now) {
                told = Some(now);
                post(now);
            }
        }
    }
}
/// Runs until the sender is dropped. Posts the brightness, 0 to 1, or None if it cannot be changed, and only when that is news.
/// DDC/CI is slow (50 ms and more for each word) and some monitors answer nonsense or not at all: of many `Set` only the last
/// one counts, nothing is asked while nobody asks, and a monitor that fails twice is left alone until the next `Look`.
pub fn start(post: Post<Option<f32>>) -> Sender<Cmd> {
    let (send, commands) = channel();
    super::spawn("light", move || run(commands, &*post));
    send
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn what_was_read_is_written_back_unchanged() {
        for (min, max) in [(0, 100), (0, 1), (20, 255), (0, 65_535), (7, 8)] {
            for r in (min..=max).step_by(1 + (max - min) as usize / 4000).chain([max]) {
                assert_eq!(raw(level(r, min, max), min, max), r);
            }
        }
        assert_eq!((raw(-1.0, 10, 20), raw(2.0, 10, 20)), (10, 20));
        let levels: Vec<u8> = (0..=100).collect();
        for l in &levels {
            assert_eq!(nearest(&levels, *l as f32 / 100.0), Some(*l));
        }
        assert_eq!(nearest(&[0, 25, 50, 100], 0.6), Some(50));
        assert_eq!(nearest(&[], 0.5), None);
    }
    #[test]
    fn a_dropped_sender_ends_the_thread() {
        let kept = Arc::new(());
        let held = kept.clone();
        drop(start(Arc::new(move |_| drop(held.clone()))));
        let began = Instant::now();
        while Arc::strong_count(&kept) > 1 && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(Arc::strong_count(&kept), 1);
    }
    /// Never changes the brightness: it is set to what it is.
    #[test]
    #[ignore = "speaks to the monitor"]
    fn the_brightness_is_set_to_what_it_is() {
        let (tx, rx) = channel();
        let light = start(Arc::new(move |v| {
            let _ = tx.send(v);
        }));
        let began = Instant::now();
        light.send(Cmd::Look).unwrap();
        let now = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        println!("look: {now:?} in {:?}", began.elapsed());
        let Some(now) = now else { return };
        let began = Instant::now();
        light.send(Cmd::Set(now)).unwrap();
        light.send(Cmd::Set(now)).unwrap();
        // Nothing changed, so there is nothing to tell.
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_err());
        light.send(Cmd::Look).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_err());
        let mut screen = Screen::find().unwrap();
        assert_eq!(screen.level, now);
        let began_set = Instant::now();
        assert!(screen.set(now));
        println!("set: {:?}, all of it {:?}", began_set.elapsed(), began.elapsed());
        assert_eq!(Screen::find().unwrap().level, now);
    }
    #[test]
    fn a_value_that_is_no_number_reaches_no_screen() {
        let (tx, rx) = channel();
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            tx.send(Cmd::Set(v)).unwrap();
        }
        drop(tx);
        let posts = std::sync::Mutex::new(vec![]);
        run(rx, &|v| posts.lock().unwrap().push(v));
        // Nobody was asked, so there is nothing to tell.
        assert!(posts.into_inner().unwrap().is_empty());
    }
    /// A panel and a monitor that are not there: nothing is spoken to.
    #[test]
    fn a_screen_that_does_not_answer_keeps_what_it_had() {
        let panel = |levels: Vec<u8>| Panel { device: HANDLE::default(), levels };
        assert_eq!(panel(vec![0, 50, 100]).read(), None);
        assert_eq!(panel(vec![0, 50, 100]).write(0.5), None);
        assert_eq!(panel(vec![]).write(0.5), None);
        // A level above all there is is none.
        assert_eq!(nearest(&[101, 255], 1.0), None);
        assert_eq!(nearest(&[0, 100, 255], 2.55), Some(100));
        let mut screen = Screen { kind: Kind::Panel(panel(vec![0, 100])), level: 0.3 };
        assert!(!screen.set(1.0));
        assert_eq!(screen.level, 0.3);
    }
}
