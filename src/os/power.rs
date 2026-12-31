//! More about power than how full the battery is: each battery with what it holds and how worn it is, how fast it empties or fills, and the
//! power modes of Windows. Asked only while somebody looks.
use super::Post;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;
use windows::core::{s, w, Owned, GUID, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS};
use windows::Win32::Foundation::{GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Power::*;
use windows::Win32::System::IO::DeviceIoControl;

/// What Windows calls the power mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Efficient,
    Balanced,
    Fast,
}
impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Efficient, Mode::Balanced, Mode::Fast];
    /// The names that Microsoft has written down for them.
    fn guid(self) -> GUID {
        GUID::from_u128(match self {
            Mode::Efficient => 0x961cc777_2547_4f9d_8174_7d86181b8a7a,
            Mode::Balanced => 0,
            Mode::Fast => 0xded574b5_45a0_4f42_8737_46345c09c238,
        })
    }
    fn of(g: GUID) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.guid() == g)
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    pub cells: Vec<Cell>,
    /// The mode on mains power and the one on battery. None: this Windows does not tell.
    pub mains: Option<Mode>,
    pub alone: Option<Mode>,
    /// The energy saver of Windows is on.
    pub saver: bool,
}
/// One battery.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    /// What is in it, what fits in now, and what did when it was new, in mWh. None or 0: not known.
    pub now: Option<u32>,
    pub full: u32,
    pub new: u32,
    /// mW that go in, or out where it is below 0.
    pub rate: Option<i32>,
    /// How often it has been filled, 0 if it does not count.
    pub cycles: u32,
    /// It counts in percent, not in mWh.
    pub relative: bool,
}
impl Cell {
    /// How much of what it held when it was new it still holds, in percent.
    pub fn health(&self) -> Option<u32> {
        (self.full > 0 && self.new > 0).then(|| (u64::from(self.full) * 100 / u64::from(self.new)).min(100) as u32)
    }
    /// "51.9 of 57.0 Wh", "91 % of new", "212 cycles", as far as it is known.
    pub fn words(&self) -> String {
        let mut said = vec![];
        let wh = |mwh: u32| f64::from(mwh) / 1000.0;
        match self.now {
            _ if self.full == 0 || self.relative => {}
            Some(now) => said.push(format!("{:.1} of {:.1} Wh", wh(now), wh(self.full))),
            None => said.push(format!("holds {:.1} Wh", wh(self.full))),
        }
        if let Some(h) = self.health() {
            said.push(format!("health {h} %"));
        }
        match self.cycles {
            0 => {}
            1 => said.push("1 cycle".into()),
            n => said.push(format!("{n} cycles")),
        }
        if said.is_empty() {
            "It does not say more".into()
        } else {
            said.join("  \u{b7}  ")
        }
    }
}
impl Power {
    /// mW in, or out where it is below 0, over all batteries.
    pub fn rate(&self) -> Option<i64> {
        let all: Vec<i64> = self.cells.iter().filter_map(|c| c.rate).map(i64::from).collect();
        (!all.is_empty()).then(|| all.iter().sum())
    }
    /// So many seconds until everything is full, if it goes on like this.
    pub fn until_full(&self) -> Option<u32> {
        let rate = self.rate().filter(|r| *r > 0)?;
        let missing: Option<u64> = self.cells.iter().filter(|c| !c.relative).map(|c| Some(u64::from(c.full.saturating_sub(c.now?)))).sum();
        let secs = missing? * 3600 / rate as u64;
        // A trickle at the end would take days, which says nothing.
        (60..24 * 3600).contains(&secs).then_some(secs as u32)
    }
    pub fn mode(&self, mains: bool) -> Option<Mode> {
        if mains {
            self.mains
        } else {
            self.alone
        }
    }
    /// It will be so in a moment. What Windows says after that counts.
    pub fn with(&self, mains: bool, m: Mode) -> Power {
        let mut p = self.clone();
        *(if mains { &mut p.mains } else { &mut p.alone }) = Some(m);
        p
    }
}
/// "8.4 W"
pub fn watts(mw: i64) -> String {
    format!("{:.1} W", mw.unsigned_abs() as f64 / 1000.0)
}

const EVERY: Duration = Duration::from_secs(2);
/// Tells how it stands until the sender is dropped. A word sent has it look again at once.
pub fn start(post: Post<Arc<Power>>) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    super::spawn("power", move || {
        let mut last = None;
        loop {
            {
                let _turn = turn();
                let now = Arc::new(read());
                if last.as_ref() != Some(&now) {
                    post(now.clone());
                    last = Some(now);
                }
            }
            if rx.recv_timeout(EVERY) == Err(RecvTimeoutError::Disconnected) {
                return;
            }
        }
    });
    tx
}
/// Whoever looks or changes something says what it has seen before the next one looks: an old answer never comes after a newer one.
static TURN: Mutex<()> = Mutex::new(());
fn turn() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Which choice was the last, on mains power and on battery.
static LAST: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
/// Choose the mode, on mains power or on battery, on a thread of its own. Of several in a row only the last counts. How it is then is posted.
pub fn choose(mains: bool, m: Mode, post: Post<Arc<Power>>) {
    let last = &LAST[usize::from(mains)];
    let n = last.fetch_add(1, SeqCst) + 1;
    super::spawn("mode", move || {
        let _turn = turn();
        if last.load(SeqCst) == n {
            set(mains, m);
            post(Arc::new(read()));
        }
    });
}
pub fn read() -> Power {
    let mut s = SYSTEM_POWER_STATUS::default();
    let saver = unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.SystemStatusFlag == 1;
    Power { cells: cells(), mains: mode(true), alone: mode(false), saver }
}

// -------------------------------------------------------------------- the power mode

type Ask = unsafe extern "system" fn(*mut GUID) -> u32;
type Say = unsafe extern "system" fn(*const GUID) -> u32;
type Call = Option<unsafe extern "system" fn() -> isize>;
/// How to ask for the mode on battery and on mains power, and how to say it. By name, because an older Windows does not have them. Looked
/// for once.
fn calls() -> &'static [Call; 4] {
    static ALL: OnceLock<[Call; 4]> = OnceLock::new();
    ALL.get_or_init(|| {
        let names =
            [s!("PowerGetUserConfiguredDCPowerMode"), s!("PowerGetUserConfiguredACPowerMode"), s!("PowerSetUserConfiguredDCPowerMode"), s!("PowerSetUserConfiguredACPowerMode")];
        let library = unsafe { LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        names.map(|n: PCSTR| library.as_ref().ok().and_then(|l| unsafe { GetProcAddress(*l, n) }))
    })
}
fn mode(mains: bool) -> Option<Mode> {
    let f = calls()[usize::from(mains)]?;
    let mut g = GUID::zeroed();
    let done = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(f)(&mut g) };
    (done == 0).then(|| Mode::of(g)).flatten()
}
/// As the settings of Windows do it.
fn set(mains: bool, m: Mode) -> bool {
    let Some(f) = calls()[2 + usize::from(mains)] else { return false };
    unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Say>(f)(&m.guid()) == 0 }
}

// -------------------------------------------------------------------- the batteries

const BATTERIES: GUID = GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a);
/// The questions a battery answers, as winioctl.h puts them together: which one it is, what it is like, and how it stands.
const TAG: u32 = 0x29_4040;
const LIKE: u32 = 0x29_4044;
const STANDS: u32 = 0x29_404c;

fn cells() -> Vec<Cell> {
    let mut n = 0;
    let there = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut n, &BATTERIES, PCWSTR::null(), there) } != CR_SUCCESS || n < 2 {
        return vec![];
    }
    // One more may be plugged in just now.
    let mut names = vec![0u16; n as usize + 512];
    if unsafe { CM_Get_Device_Interface_ListW(&BATTERIES, PCWSTR::null(), &mut names, there) } != CR_SUCCESS {
        return vec![];
    }
    names.split(|c| *c == 0).take_while(|n| !n.is_empty()).filter_map(|n| cell(&HSTRING::from_wide(n))).collect()
}
fn cell(at: &HSTRING) -> Option<Cell> {
    let h = unsafe { Owned::new(CreateFileW(at, GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?) };
    let mut tag = 0u32;
    ask(*h, TAG, &0u32, &mut tag)?;
    // An empty bay.
    if tag == BATTERY_TAG_INVALID {
        return None;
    }
    let mut like = BATTERY_INFORMATION::default();
    ask(*h, LIKE, &BATTERY_QUERY_INFORMATION { BatteryTag: tag, ..Default::default() }, &mut like)?;
    let mut stands = BATTERY_STATUS::default();
    // Not to wait for a change, only to say how it is.
    ask(*h, STANDS, &BATTERY_WAIT_STATUS { BatteryTag: tag, ..Default::default() }, &mut stands)?;
    of(&like, &stands)
}
fn ask<Q, A>(h: HANDLE, what: u32, q: &Q, a: &mut A) -> Option<()> {
    let mut n = 0;
    unsafe { DeviceIoControl(h, what, Some(q as *const Q as _), size_of::<Q>() as u32, Some(a as *mut A as _), size_of::<A>() as u32, Some(&mut n), None) }.ok()?;
    (n as usize == size_of::<A>()).then_some(())
}
/// None for one that is not there for the computer itself, as that of a device beside it.
fn of(like: &BATTERY_INFORMATION, stands: &BATTERY_STATUS) -> Option<Cell> {
    if like.Capabilities & BATTERY_SYSTEM_BATTERY == 0 {
        return None;
    }
    let known = |v: u32| if v == BATTERY_UNKNOWN_CAPACITY { 0 } else { v };
    let relative = like.Capabilities & BATTERY_CAPACITY_RELATIVE != 0;
    let rate = Some(stands.Rate).filter(|r| *r as u32 != BATTERY_UNKNOWN_RATE && !relative);
    // Some count what goes out without a sign.
    let rate = rate.map(|r| if stands.PowerState & BATTERY_DISCHARGING != 0 { -r.saturating_abs() } else { r });
    Some(Cell {
        now: Some(stands.Capacity).filter(|c| *c != BATTERY_UNKNOWN_CAPACITY),
        full: known(like.FullChargedCapacity),
        new: known(like.DesignedCapacity),
        rate,
        cycles: like.CycleCount,
        relative,
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn like(flags: u32, new: u32, full: u32, cycles: u32) -> BATTERY_INFORMATION {
        BATTERY_INFORMATION { Capabilities: BATTERY_SYSTEM_BATTERY | flags, DesignedCapacity: new, FullChargedCapacity: full, CycleCount: cycles, ..Default::default() }
    }
    fn stands(state: u32, now: u32, rate: i32) -> BATTERY_STATUS {
        BATTERY_STATUS { PowerState: state, Capacity: now, Voltage: 11_400, Rate: rate }
    }
    #[test]
    fn what_a_battery_answers_is_understood() {
        let c = of(&like(0, 57_000, 51_900, 212), &stands(BATTERY_DISCHARGING, 30_000, -8400)).unwrap();
        assert_eq!(c, Cell { now: Some(30_000), full: 51_900, new: 57_000, rate: Some(-8400), cycles: 212, relative: false });
        assert_eq!(c.words(), "30.0 of 51.9 Wh  \u{b7}  health 91 %  \u{b7}  212 cycles");
        // Without a sign, unknown, and the least number there is.
        assert_eq!(of(&like(0, 1, 1, 0), &stands(BATTERY_DISCHARGING, 1, 8400)).unwrap().rate, Some(-8400));
        assert_eq!(of(&like(0, 1, 1, 0), &stands(BATTERY_CHARGING, 1, 9000)).unwrap().rate, Some(9000));
        assert_eq!(of(&like(0, 1, 1, 0), &stands(BATTERY_DISCHARGING, 1, i32::MIN)).unwrap().rate, None);
        let none = of(&like(0, u32::MAX, u32::MAX, 0), &stands(0, u32::MAX, 0)).unwrap();
        assert_eq!((none.now, none.health(), none.words().as_str()), (None, None, "It does not say more"));
        // It knows what it holds and not what is in it: no word of nothing, and none of when it is full.
        let vague = of(&like(0, 0, 50_000, 0), &stands(BATTERY_CHARGING, u32::MAX, 9000)).unwrap();
        assert_eq!((vague.words().as_str(), Power { cells: vec![vague], ..Default::default() }.until_full()), ("holds 50.0 Wh", None));
        // One that counts in percent, and the battery of something else.
        let r = of(&like(BATTERY_CAPACITY_RELATIVE, 100, 80, 1), &stands(BATTERY_CHARGING, 40, 3)).unwrap();
        assert_eq!((r.rate, r.words().as_str()), (None, "health 80 %  \u{b7}  1 cycle"));
        assert_eq!(of(&BATTERY_INFORMATION::default(), &stands(0, 1, 1)), None);
    }
    #[test]
    fn one_that_is_better_than_new_is_as_good_as_new() {
        assert_eq!(Cell { full: 60, new: 50, ..Default::default() }.health(), Some(100));
        assert_eq!(Cell { full: u32::MAX - 1, new: 1, ..Default::default() }.health(), Some(100));
    }
    #[test]
    fn it_knows_when_it_will_be_full() {
        let of = |v: &[(u32, u32, Option<i32>)]| Power {
            cells: v.iter().map(|&(now, full, rate)| Cell { now: Some(now), full, rate, ..Default::default() }).collect(),
            ..Default::default()
        };
        assert_eq!(of(&[(30_000, 50_000, Some(40_000))]).until_full(), Some(1800));
        // Two of them, of which one waits.
        assert_eq!(of(&[(10_000, 20_000, Some(20_000)), (0, 10_000, Some(0))]).until_full(), Some(3600));
        assert_eq!(of(&[(10, 20_000, Some(-5000))]).until_full(), None);
        assert_eq!(of(&[(19_999, 20_000, Some(20_000))]).until_full(), None);
        assert_eq!(of(&[(0, 90_000, Some(1))]).until_full(), None);
        assert_eq!((of(&[(1, 2, None)]).rate(), of(&[]).rate()), (None, None));
        assert_eq!((watts(-8449).as_str(), watts(45_000).as_str()), ("8.4 W", "45.0 W"));
    }
    #[test]
    fn a_mode_goes_by_the_name_of_microsoft() {
        for m in Mode::ALL {
            assert_eq!(Mode::of(m.guid()), Some(m));
        }
        assert_eq!(Mode::of(GUID::from_u128(5)), None);
        let p = Power { mains: Some(Mode::Balanced), alone: None, ..Default::default() }.with(false, Mode::Fast);
        assert_eq!((p.mode(true), p.mode(false)), (Some(Mode::Balanced), Some(Mode::Fast)));
    }
    /// Whatever computer this is, with a battery or without.
    #[test]
    fn it_tells_once_and_again_only_what_is_new() {
        let (tx, rx) = channel();
        let hold = start(Arc::new(move |p: Arc<Power>| _ = tx.send(p)));
        let p = rx.recv_timeout(Duration::from_secs(20)).expect("something is told at once");
        assert!(p.cells.iter().all(|c| c.relative || c.full == 0 || c.now.is_none_or(|n| n / 2 <= c.full)));
        drop(hold);
        while rx.recv_timeout(Duration::from_secs(20)).is_ok() {}
    }
    #[test]
    #[ignore = "writes a setting of Windows, though only what it is already"]
    fn the_mode_is_set_to_what_it_is() {
        println!("{:#?}", read());
        for mains in [true, false] {
            if let Some(m) = mode(mains) {
                assert!(set(mains, m), "{mains}");
                assert_eq!(mode(mains), Some(m));
            }
        }
    }
}
