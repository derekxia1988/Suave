//! What keeps the computer busy, in full: the processor and each of its cores, the memory, the graphics cards, the drives, the network and
//! the programs that take the most. All of it is measured once a second, on a thread that lives only while somebody looks.
use super::Post;
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation, SystemProcessorPerformanceInformation};
use windows::Win32::Foundation::{NTSTATUS, STATUS_INFO_LENGTH_MISMATCH};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::{CallNtPowerInformation, ProcessorInformation, PROCESSOR_POWER_INFORMATION};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Threading::GetActiveProcessorGroupCount;
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vitals {
    /// 0 to 1, all of them together and each on its own.
    pub busy: f32,
    pub cores: Vec<f32>,
    /// How fast it runs just now, in MHz; 0 if that is not known.
    pub mhz: u32,
    /// How many processes there are.
    pub processes: u32,
    pub memory: Memory,
    pub cards: Vec<Card>,
    pub drives: Vec<Drive>,
    /// Bytes a second that come in and go out, over all adapters that are hardware.
    pub down: f64,
    pub up: f64,
    /// The programs that take the most, the first most of all.
    pub top: Vec<Program>,
}
/// In bytes. `promised`: what all programs have been promised, `most`: how much of that there can be.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    pub used: u64,
    pub total: u64,
    pub promised: u64,
    pub most: u64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub id: u64,
    pub name: String,
    pub busy: f32,
    pub used: u64,
    pub total: u64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub busy: f32,
    /// Bytes a second.
    pub read: f64,
    pub write: f64,
    pub free: u64,
    pub size: u64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// The file it was started from, or only its name where that is not told.
    pub exe: String,
    /// What it calls itself.
    pub name: String,
    /// 0 to 1 of all processors.
    pub busy: f32,
    pub memory: u64,
}
impl Memory {
    pub fn full(&self) -> f32 {
        share(self.used, self.total)
    }
}
impl Card {
    pub fn full(&self) -> f32 {
        share(self.used, self.total)
    }
}
fn share(part: u64, of: u64) -> f32 {
    if of == 0 {
        0.0
    } else {
        (part as f64 / of as f64).clamp(0.0, 1.0) as f32
    }
}

/// So many programs are told of, and no more drives and cards than these.
pub const TOP: usize = 6;
pub const DRIVES: usize = 6;
pub const CARDS: usize = 2;
const EVERY: Duration = Duration::from_millis(1000);
/// Most of it is a difference between two looks. The first two lie close together, so that there is something to see at once.
const FIRST: Duration = Duration::from_millis(300);

/// Measures until the sender is dropped.
pub fn start(post: Post<Arc<Vitals>>) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    super::spawn("vitals", move || {
        let mut gauge = Gauge::new();
        gauge.look();
        let (mut pause, mut looks) = (FIRST, 0);
        while rx.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
            let begun = Instant::now();
            post(Arc::new(gauge.look()));
            looks += 1;
            if looks == 1 {
                // This may take a second or two. What needs none of it is seen meanwhile.
                gauge.counters = Counters::open();
                gauge.counters.as_ref().map(Counters::collect);
            }
            pause = EVERY.saturating_sub(begun.elapsed()).max(if looks == 1 { FIRST } else { EVERY / 2 });
        }
    });
    tx
}

/// All that is kept from one look to the next.
struct Gauge {
    counters: Option<Counters>,
    adapters: Vec<Adapter>,
    /// The speed on the label, in MHz.
    base: u32,
    cores: Vec<(u64, u64)>,
    traffic: HashMap<u64, (u64, u64)>,
    programs: Load,
    /// The file and the name of each program that was told of the last time.
    paths: HashMap<String, (String, String)>,
    /// The cards that have had something to do.
    used: Vec<u64>,
    at: Instant,
}
impl Gauge {
    fn new() -> Gauge {
        Gauge {
            counters: None,
            adapters: adapters(),
            base: base_speed(),
            cores: vec![],
            traffic: HashMap::new(),
            programs: Load::default(),
            paths: HashMap::new(),
            used: vec![],
            at: Instant::now(),
        }
    }
    fn look(&mut self) -> Vitals {
        let mut v = Vitals::default();
        let secs = std::mem::replace(&mut self.at, Instant::now()).elapsed().as_secs_f64().max(0.001);
        let cores = core_times();
        (v.busy, v.cores) = per_core(&self.cores, &cores);
        self.cores = cores;
        (v.memory, v.processes) = memory();
        let traffic = traffic();
        (v.down, v.up) = flow(&self.traffic, &traffic, secs);
        self.traffic = traffic;
        let threads = v.cores.len().max(1) as f64;
        let top = self.programs.look(processes(), secs * threads, v.memory.total);
        // Asked once for each name: it does not change while it runs.
        self.paths.retain(|name, _| top.iter().any(|p| p.0.exe == *name));
        v.top = top
            .into_iter()
            .map(|(p, pid)| {
                let at = self.paths.entry(p.exe.clone()).or_insert_with(|| {
                    let file = super::taskbar::program(pid).map_or_else(|| p.exe.clone(), |f| f.to_string_lossy().into_owned());
                    let name = super::window::describe(&file);
                    (file, name)
                });
                Program { exe: at.0.clone(), name: at.1.clone(), ..p }
            })
            .collect();
        let c = self.counters.as_ref().filter(|c| c.collect());
        if let Some(c) = c {
            v.mhz = c.speed.and_then(|s| c.many(s).into_iter().find(|i| i.0 == "_Total")).map_or(0, |i| (f64::from(self.base) * i.1 / 100.0) as u32);
        }
        let get = |which: fn(&Counters) -> Option<PDH_HCOUNTER>| c.and_then(|c| which(c).map(|h| c.many(h))).unwrap_or_default();
        v.cards = in_use(cards(&self.adapters, &get(|c| c.engines), &get(|c| c.own), &get(|c| c.shared)), &mut self.used);
        v.drives = drives(&letters(), &get(|c| c.idle), &get(|c| c.read), &get(|c| c.write));
        v
    }
}

// -------------------------------------------------------------------- the processor

// The one that can be asked about a group. The library has no name for it.
windows_core::link!("ntdll.dll" "system" fn NtQuerySystemInformationEx(what: i32, which: *const u16, long: u32, to: *mut std::ffi::c_void, room: u32, told: *mut u32) -> NTSTATUS);

/// Idle and total time of each core since the start. Windows has them in groups of at most 64.
fn core_times() -> Vec<(u64, u64)> {
    (0..unsafe { GetActiveProcessorGroupCount() }.max(1)).flat_map(group_times).collect()
}
fn group_times(group: u16) -> Vec<(u64, u64)> {
    let mut all = vec![SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); 64];
    let mut n = 0;
    let done = unsafe { NtQuerySystemInformationEx(SystemProcessorPerformanceInformation.0, &group, 2, all.as_mut_ptr() as _, size_of_val(&all[..]) as u32, &mut n) };
    if done.is_err() {
        return vec![];
    }
    all.truncate(n as usize / size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>());
    // What Windows calls kernel time has the idle time in it.
    all.iter().map(|c| (c.IdleTime as u64, (c.KernelTime + c.UserTime) as u64)).collect()
}
/// How busy all of them were between two looks, and each on its own. Nothing is said where time has not passed.
fn per_core(before: &[(u64, u64)], now: &[(u64, u64)]) -> (f32, Vec<f32>) {
    if before.len() != now.len() {
        return (0.0, vec![0.0; now.len()]);
    }
    let passed = |a: &(u64, u64), b: &(u64, u64)| (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
    let busy = |(idle, all): (u64, u64)| 1.0 - share(idle.min(all), all.max(1));
    let each: Vec<(u64, u64)> = before.iter().zip(now).map(|(a, b)| passed(a, b)).collect();
    let sum = each.iter().fold((0, 0), |s, e| (s.0 + e.0, s.1 + e.1));
    let known = |e: (u64, u64)| if e.1 == 0 { 0.0 } else { busy(e) };
    (known(sum), each.into_iter().map(known).collect())
}
fn base_speed() -> u32 {
    let mut all = [PROCESSOR_POWER_INFORMATION::default(); 256];
    let told = unsafe { CallNtPowerInformation(ProcessorInformation, None, 0, Some(all.as_mut_ptr() as _), size_of_val(&all) as u32) };
    if told.is_ok() {
        all.iter().map(|p| p.MaxMhz).max().unwrap_or(0)
    } else {
        0
    }
}

// -------------------------------------------------------------------- the memory

/// And how many processes there are.
fn memory() -> (Memory, u32) {
    let mut p = PERFORMANCE_INFORMATION::default();
    if unsafe { GetPerformanceInfo(&mut p, size_of::<PERFORMANCE_INFORMATION>() as u32) }.is_err() {
        return Default::default();
    }
    let bytes = |pages: usize| (pages * p.PageSize) as u64;
    let used = p.PhysicalTotal.saturating_sub(p.PhysicalAvailable);
    (Memory { used: bytes(used), total: bytes(p.PhysicalTotal), promised: bytes(p.CommitTotal), most: bytes(p.CommitLimit) }, p.ProcessCount)
}

// -------------------------------------------------------------------- the counters of Windows

/// What only the performance counters know. Any of them may be missing.
struct Counters {
    query: PDH_HQUERY,
    speed: Option<PDH_HCOUNTER>,
    engines: Option<PDH_HCOUNTER>,
    own: Option<PDH_HCOUNTER>,
    shared: Option<PDH_HCOUNTER>,
    idle: Option<PDH_HCOUNTER>,
    read: Option<PDH_HCOUNTER>,
    write: Option<PDH_HCOUNTER>,
}
/// Not cut off at 100: a processor may run faster than its label says.
const UNCUT: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);
impl Counters {
    fn open() -> Option<Counters> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        // The English names count whatever the language of Windows.
        let add = |name: PCWSTR| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, name, 0, &mut c) } == 0).then_some(c)
        };
        Some(Counters {
            speed: add(w!(r"\Processor Information(*)\% Processor Performance")),
            engines: add(w!(r"\GPU Engine(*)\Utilization Percentage")),
            own: add(w!(r"\GPU Adapter Memory(*)\Dedicated Usage")),
            shared: add(w!(r"\GPU Adapter Memory(*)\Shared Usage")),
            idle: add(w!(r"\LogicalDisk(*)\% Idle Time")),
            read: add(w!(r"\LogicalDisk(*)\Disk Read Bytes/sec")),
            write: add(w!(r"\LogicalDisk(*)\Disk Write Bytes/sec")),
            query,
        })
    }
    fn collect(&self) -> bool {
        unsafe { PdhCollectQueryData(self.query) == 0 }
    }
    /// What a counter says of each thing it counts.
    fn many(&self, c: PDH_HCOUNTER) -> Vec<(String, f64)> {
        // More may have come between asking how many there are and asking for them.
        for _ in 0..3 {
            let (mut bytes, mut n) = (0, 0);
            if unsafe { PdhGetFormattedCounterArrayW(c, UNCUT, &mut bytes, &mut n, None) } != PDH_MORE_DATA {
                return vec![];
            }
            let mut room = vec![0u64; bytes as usize / 8 + 1];
            let first = room.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            match unsafe { PdhGetFormattedCounterArrayW(c, UNCUT, &mut bytes, &mut n, Some(first)) } {
                0 => {
                    let all = unsafe { std::slice::from_raw_parts(first, n as usize) };
                    // 0 and 1 mean that it is a value.
                    let of = |i: &PDH_FMT_COUNTERVALUE_ITEM_W| unsafe { Some((i.szName.to_string().ok()?, i.FmtValue.Anonymous.doubleValue)) };
                    return all.iter().filter(|i| i.FmtValue.CStatus <= 1).filter_map(of).filter(|i| i.1.is_finite()).collect();
                }
                PDH_MORE_DATA => continue,
                _ => return vec![],
            }
        }
        vec![]
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

// -------------------------------------------------------------------- the graphics cards

struct Adapter {
    id: u64,
    name: String,
    own: u64,
    shared: u64,
}
/// Those that are hardware, the one with the most memory of its own first.
fn adapters() -> Vec<Adapter> {
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return vec![] };
    let mut all: Vec<Adapter> = (0..16)
        .map_while(|k| unsafe { factory.EnumAdapters1(k) }.ok())
        .filter_map(|a| unsafe { a.GetDesc1() }.ok())
        .filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
        .map(|d| Adapter {
            id: (d.AdapterLuid.HighPart as u32 as u64) << 32 | u64::from(d.AdapterLuid.LowPart),
            name: super::text(&d.Description),
            own: d.DedicatedVideoMemory as u64,
            shared: d.SharedSystemMemory as u64,
        })
        .collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.own));
    all.truncate(CARDS);
    all
}
/// "pid_1234_luid_0x00000000_0x0000D2F1_phys_0_eng_3_engtype_3D": which card, and which of its engines.
fn engine(name: &str) -> Option<(u64, &str)> {
    let (_, rest) = name.split_once("luid_0x")?;
    let (high, rest) = rest.split_once("_0x")?;
    let (low, rest) = rest.split_once('_')?;
    let number = |s| u32::from_str_radix(s, 16).ok();
    Some((u64::from(number(high)?) << 32 | u64::from(number(low)?), rest))
}
/// A card is as busy as the busiest of its engines, and an engine as busy as all programs together make it: so says the Task Manager.
fn cards(there: &[Adapter], engines: &[(String, f64)], own: &[(String, f64)], shared: &[(String, f64)]) -> Vec<Card> {
    let mut by: HashMap<(u64, &str), f64> = HashMap::new();
    for (name, v) in engines {
        if let Some(e) = engine(name) {
            *by.entry(e).or_default() += v.max(0.0);
        }
    }
    let held = |of: &[(String, f64)], id: u64| of.iter().filter(|(n, _)| engine(n).is_some_and(|e| e.0 == id)).map(|v| v.1.max(0.0)).sum::<f64>() as u64;
    let card = |a: &Adapter| {
        // One that is part of the processor has next to nothing of its own and lives in the memory of the computer.
        let apart = a.own >= 512 << 20;
        Card {
            id: a.id,
            name: a.name.clone(),
            busy: (by.iter().filter(|e| e.0 .0 == a.id).map(|e| *e.1).fold(0.0, f64::max) / 100.0).clamp(0.0, 1.0) as f32,
            used: held(if apart { own } else { shared }, a.id),
            total: if apart { a.own } else { a.shared },
        }
    };
    there.iter().map(card).collect()
}

/// A second card that nobody uses, as the one inside many a processor, would only take room. One that has been used stays, or the page
/// would jump.
fn in_use(all: Vec<Card>, used: &mut Vec<u64>) -> Vec<Card> {
    let busy = |c: &Card| c.used >= 64 << 20 || c.busy >= 0.01;
    used.extend(all.iter().filter(|c| busy(c)).map(|c| c.id).filter(|id| !used.contains(id)).collect::<Vec<_>>());
    let first = all.first().map(|c| c.id).filter(|_| used.is_empty());
    all.into_iter().filter(|c| used.contains(&c.id) || first == Some(c.id)).collect()
}

// -------------------------------------------------------------------- the drives

/// The drives that are in the computer or plugged into it, with how much is free on them and how much they hold. One on the network is
/// not asked: it may take half a minute to say that it is not there.
fn letters() -> Vec<(char, u64, u64)> {
    let there = unsafe { GetLogicalDrives() };
    let one = |k: u32| {
        let letter = char::from(b'A' + k as u8);
        let root = HSTRING::from(format!(r"{letter}:\"));
        // 2: it can be pulled out, 3: it is built in.
        if !matches!(unsafe { GetDriveTypeW(&root) }, 2 | 3) {
            return None;
        }
        let (mut free, mut size) = (0, 0);
        unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut size), Some(&mut free)) }.ok()?;
        (size > 0).then_some((letter, free, size))
    };
    (0..26).filter(|k| there & 1 << k != 0).filter_map(one).take(DRIVES).collect()
}
fn drives(there: &[(char, u64, u64)], idle: &[(String, f64)], read: &[(String, f64)], write: &[(String, f64)]) -> Vec<Drive> {
    let of = |all: &[(String, f64)], letter: char| all.iter().find(|(n, _)| n.strip_suffix(':').is_some_and(|n| n.eq_ignore_ascii_case(&letter.to_string()))).map(|v| v.1);
    let drive = |&(letter, free, size): &(char, u64, u64)| Drive {
        letter,
        busy: of(idle, letter).map_or(0.0, |i| (1.0 - i / 100.0).clamp(0.0, 1.0) as f32),
        read: of(read, letter).unwrap_or(0.0).max(0.0),
        write: of(write, letter).unwrap_or(0.0).max(0.0),
        free,
        size,
    };
    there.iter().map(drive).collect()
}

// -------------------------------------------------------------------- the network

/// How many bytes each adapter has taken in and sent since it came up. Only hardware: what goes through a tunnel goes through that too,
/// and would count twice.
pub(super) fn traffic() -> HashMap<u64, (u64, u64)> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return HashMap::new();
    }
    let rows = unsafe { std::slice::from_raw_parts(std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(), (*table).NumEntries as usize) };
    // The first bit says that it is hardware, the second that it only filters what goes through another.
    let real = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 3 == 1 && r.OperStatus == IfOperStatusUp);
    let all = real.map(|r| (unsafe { r.InterfaceLuid.Value }, (r.InOctets, r.OutOctets))).collect();
    unsafe { FreeMibTable(table as _) };
    all
}
/// Bytes a second, in and out. An adapter that has just come, or has begun to count anew, says nothing yet.
pub(super) fn flow(before: &HashMap<u64, (u64, u64)>, now: &HashMap<u64, (u64, u64)>, secs: f64) -> (f64, f64) {
    let grown = now.iter().filter_map(|(id, n)| before.get(id).map(|b| (n.0.saturating_sub(b.0), n.1.saturating_sub(b.1))));
    let (a, b) = grown.fold((0, 0), |s, g| (s.0 + g.0, s.1 + g.1));
    (a as f64 / secs, b as f64 / secs)
}

// -------------------------------------------------------------------- the programs

#[derive(Clone, Debug, PartialEq)]
struct Process {
    id: u32,
    /// Together with the number this is one process and no later one.
    born: u64,
    /// In 100 ns, over all cores.
    spent: u64,
    /// What belongs to it alone, as the Task Manager counts.
    memory: u64,
    name: String,
}
/// Every process there is. One question for all of them, and none of them has to be opened.
fn processes() -> Vec<Process> {
    let mut room: Vec<u64> = vec![0; 64 << 10];
    for _ in 0..4 {
        let bytes = size_of_val(&room[..]) as u32;
        let mut n = 0;
        let done = unsafe { NtQuerySystemInformation(SystemProcessInformation, room.as_mut_ptr() as _, bytes, &mut n) };
        if done == STATUS_INFO_LENGTH_MISMATCH {
            // Some more may come until we ask again.
            room = vec![0; (n.max(bytes) as usize / 8) * 5 / 4];
            continue;
        }
        if done.is_err() {
            return vec![];
        }
        let b = unsafe { std::slice::from_raw_parts(room.as_ptr() as *const u8, n.min(bytes) as usize) };
        return read(b, b.as_ptr() as u64);
    }
    vec![]
}
/// The list as Windows writes it: each entry says how far it is to the next, and where its name lies. `base`: where the first byte is.
fn read(b: &[u8], base: u64) -> Vec<Process> {
    let word = |at: usize| b.get(at..at + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()));
    let long = |at: usize| b.get(at..at + 8).map(|v| u64::from_le_bytes(v.try_into().unwrap()));
    let mut all = vec![];
    let mut at = 0;
    loop {
        let one = || {
            let letters = (word(at + 56)? & 0xffff) as usize;
            let begin = long(at + 64)?.checked_sub(base).map_or(usize::MAX, |n| n as usize);
            let name = b.get(begin..begin.saturating_add(letters)).unwrap_or_default();
            let name: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Some(Process {
                id: long(at + 80)? as u32,
                born: long(at + 32)?,
                spent: long(at + 40)?.saturating_add(long(at + 48)?),
                memory: long(at + 8)?,
                name: String::from_utf16_lossy(&name),
            })
        };
        let Some(p) = one() else { break };
        // 0 is no program: it is what the processor does when it has nothing to do.
        if p.id != 0 {
            all.push(p);
        }
        match word(at) {
            Some(n) if n > 0 => at += n as usize,
            _ => break,
        }
    }
    all
}
/// What the programs have taken between two looks.
#[derive(Default)]
struct Load {
    spent: HashMap<(u32, u64), u64>,
    /// How busy each program has been lately, so that the list does not jump about every second.
    lately: HashMap<String, f32>,
}
impl Load {
    /// All processes of one name are one program. `room`: how many seconds all cores together had. The first that are told take the most of
    /// the processor or of the memory; with each comes the number of one process of it.
    fn look(&mut self, all: Vec<Process>, room: f64, total: u64) -> Vec<(Program, u32)> {
        let mut by: HashMap<String, (f64, u64, u32, u64)> = HashMap::new();
        let mut spent = HashMap::with_capacity(all.len());
        for p in all {
            let key = (p.id, p.born);
            // One that was not there the last time has taken all of it since then.
            let first = if self.spent.is_empty() { p.spent } else { 0 };
            let more = p.spent.saturating_sub(self.spent.get(&key).copied().unwrap_or(first));
            spent.insert(key, p.spent);
            let one = by.entry(p.name).or_insert((0.0, 0, p.id, 0));
            one.0 += more as f64 / 1e7;
            one.1 += p.memory;
            if p.memory >= one.3 {
                (one.2, one.3) = (p.id, p.memory);
            }
        }
        self.spent = spent;
        self.lately.retain(|name, _| by.contains_key(name));
        let mut top: Vec<(f32, Program, u32)> = by
            .into_iter()
            .map(|(exe, (secs, memory, id, _))| {
                let busy = (secs / room.max(0.001)).clamp(0.0, 1.0) as f32;
                let known = self.lately.entry(exe.clone()).or_insert(busy);
                *known += (busy - *known) * 0.3;
                (*known + share(memory, total), Program { exe, busy, memory, ..Default::default() }, id)
            })
            .collect();
        top.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.exe.cmp(&b.1.exe)));
        top.into_iter().take(TOP).map(|(_, p, id)| (p, id)).collect()
    }
}

// -------------------------------------------------------------------- in words

/// "11.2 GB", "820 MB", "0 KB"
pub fn bytes(n: f64) -> String {
    let (mut v, mut unit) = (n.max(0.0) / 1024.0, 0);
    while v >= 999.5 && unit < 4 {
        (v, unit) = (v / 1024.0, unit + 1);
    }
    let name = ["KB", "MB", "GB", "TB", "PB"][unit];
    if unit == 0 || v >= 99.95 {
        format!("{v:.0} {name}")
    } else {
        format!("{v:.1} {name}")
    }
}
/// The same for each second.
pub fn speed(n: f64) -> String {
    format!("{}/s", bytes(n))
}
/// "3.9 GHz"
pub fn hertz(mhz: u32) -> String {
    format!("{:.1} GHz", f64::from(mhz) / 1000.0)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn told(v: &[(&str, f64)]) -> Vec<(String, f64)> {
        v.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }
    #[test]
    fn each_core_is_as_busy_as_it_was_not_idle() {
        let (all, each) = per_core(&[(100, 200), (100, 200)], &[(150, 300), (200, 300)]);
        assert_eq!((all, each), (0.25, vec![0.5, 0.0]));
        // No time has passed; more idle than time; a core that has come; none at all.
        assert_eq!(per_core(&[(1, 2)], &[(1, 2)]), (0.0, vec![0.0]));
        assert_eq!(per_core(&[(0, 0)], &[(20, 10)]), (0.0, vec![0.0]));
        assert_eq!(per_core(&[], &[(5, 9)]), (0.0, vec![0.0]));
        assert_eq!(per_core(&[], &[]), (0.0, vec![]));
        // A clock that has gone backwards.
        assert_eq!(per_core(&[(50, 90)], &[(10, 20)]), (0.0, vec![0.0]));
    }
    #[test]
    fn a_card_is_as_busy_as_its_busiest_engine() {
        let there = |id, own| Adapter { id, name: "Card".into(), own, shared: 16 << 30 };
        let engines = told(&[
            ("pid_10_luid_0x00000000_0x0000D2F1_phys_0_eng_0_engtype_3D", 20.0),
            ("pid_11_luid_0x00000000_0x0000D2F1_phys_0_eng_0_engtype_3D", 15.0),
            ("pid_10_luid_0x00000000_0x0000D2F1_phys_0_eng_5_engtype_VideoDecode", 30.0),
            ("pid_10_luid_0x00000001_0x00000007_phys_0_eng_0_engtype_3D", 250.0),
            ("something else", 99.0),
        ]);
        let own = told(&[("luid_0x00000000_0x0000D2F1_phys_0", 3e9), ("luid_0x00000001_0x00000007_phys_0", 1e6)]);
        let shared = told(&[("luid_0x00000001_0x00000007_phys_0", 2e9)]);
        let all = cards(&[there(0xD2F1, 8 << 30), there(1 << 32 | 7, 128 << 20)], &engines, &own, &shared);
        assert_eq!((all[0].busy, all[0].used, all[0].total), (0.35, 3_000_000_000, 8 << 30));
        // One without much memory of its own lives in that of the computer, and nothing is busier than busy.
        assert_eq!((all[1].busy, all[1].used, all[1].total), (1.0, 2_000_000_000, 16 << 30));
        let nothing = cards(&[there(3, 1 << 30)], &[], &[], &[]);
        assert_eq!((nothing[0].busy, nothing[0].used, nothing[0].full()), (0.0, 0, 0.0));
        for odd in ["", "luid_", "luid_0x1", "luid_0xZZ_0x1_phys", "luid_0x1_0x_phys", "luid_0x100000000_0x1_phys"] {
            assert_eq!(engine(odd), None, "{odd}");
        }
    }
    #[test]
    fn a_card_that_does_nothing_takes_no_room() {
        let card = |id, used, busy| Card { id, used, busy, ..Default::default() };
        let ids = |v: Vec<Card>| v.iter().map(|c| c.id).collect::<Vec<_>>();
        let mut used = vec![];
        assert_eq!(ids(in_use(vec![card(1, 0, 0.0), card(2, 0, 0.0)], &mut used)), [1], "one is always there");
        assert_eq!(ids(in_use(vec![card(1, 0, 0.0), card(2, 1 << 30, 0.0)], &mut used)), [2]);
        assert_eq!(ids(in_use(vec![card(1, 0, 0.5), card(2, 0, 0.0)], &mut used)), [1, 2], "and one that was used stays");
        assert_eq!(ids(in_use(vec![], &mut used)), [0u64; 0]);
    }
    #[test]
    fn a_drive_is_found_by_its_letter() {
        let v = drives(
            &[('C', 10, 40), ('D', 0, 5), ('E', 1, 2)],
            &told(&[("_Total", 1.0), ("C:", 75.0), ("HarddiskVolume3", 2.0), ("d:", -3.0)]),
            &told(&[("C:", 1000.0)]),
            &told(&[("C:", -5.0), ("D:", 7.0)]),
        );
        assert_eq!(v[0], Drive { letter: 'C', busy: 0.25, read: 1000.0, write: 0.0, free: 10, size: 40 });
        assert_eq!((v[1].busy, v[1].write), (1.0, 7.0));
        assert_eq!(v[2], Drive { letter: 'E', free: 1, size: 2, ..Default::default() });
    }
    #[test]
    fn traffic_is_what_has_come_since() {
        let at = |v: &[(u64, u64, u64)]| v.iter().map(|&(id, a, b)| (id, (a, b))).collect::<HashMap<_, _>>();
        assert_eq!(flow(&at(&[(1, 100, 10), (2, 5, 5)]), &at(&[(1, 300, 20), (2, 5, 9)]), 2.0), (100.0, 7.0));
        // One that has just come, one that has gone, and one that counts anew.
        assert_eq!(flow(&at(&[(1, 100, 10), (3, 7, 7)]), &at(&[(1, 4, 12), (2, 900, 900)]), 1.0), (0.0, 2.0));
        assert_eq!(flow(&HashMap::new(), &HashMap::new(), 1.0), (0.0, 0.0));
    }
    /// The list as Windows would write it.
    fn list(all: &[(u32, &str, u64, u64)], base: u64) -> Vec<u8> {
        let mut b = vec![];
        for (k, (id, name, spent, memory)) in all.iter().enumerate() {
            let at = b.len();
            let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let long = (96 + name.len()).next_multiple_of(8);
            b.resize(at + long, 0);
            let mut put = |o: usize, v: &[u8]| b[at + o..at + o + v.len()].copy_from_slice(v);
            put(0, &(if k + 1 == all.len() { 0 } else { long as u32 }).to_le_bytes());
            put(8, &memory.to_le_bytes());
            put(32, &7u64.to_le_bytes());
            put(40, &(spent / 2).to_le_bytes());
            put(48, &(spent - spent / 2).to_le_bytes());
            put(56, &(name.len() as u16).to_le_bytes());
            put(64, &(base + at as u64 + 96).to_le_bytes());
            put(80, &u64::from(*id).to_le_bytes());
            put(96, &name);
        }
        b
    }
    #[test]
    fn the_list_of_processes_is_read() {
        let b = list(&[(0, "", 999, 1), (4, "System", 50, 2), (77, "b\u{fc}cher.exe", 31, 3)], 5000);
        let all = read(&b, 5000);
        assert_eq!(all.iter().map(|p| (p.id, p.name.as_str(), p.spent, p.memory, p.born)).collect::<Vec<_>>(), [(4, "System", 50, 2, 7), (77, "b\u{fc}cher.exe", 31, 3, 7)]);
        // Cut off anywhere, and with names that lie elsewhere, nothing beyond the end is read.
        for n in 0..b.len() {
            assert!(read(&b[..n], 5000).len() <= 2);
        }
        assert_eq!(read(&b, 1 << 40)[0].name, "");
        assert_eq!(read(&b, 0)[0].name, "");
        assert!(read(&[], 0).is_empty());
    }
    #[test]
    fn processes_of_one_name_are_one_program() {
        let p = |id, name: &str, secs: f64, memory| Process { id, born: 1, spent: (secs * 1e7) as u64, memory, name: name.into() };
        let mut l = Load::default();
        // What was spent before anybody looked is not counted.
        let first = l.look(vec![p(1, "a.exe", 500.0, 10), p(2, "b.exe", 1.0, 30), p(3, "a.exe", 9.0, 5)], 1.0, 100);
        assert_eq!(first.iter().map(|p| (p.0.exe.as_str(), p.0.busy, p.0.memory, p.1)).collect::<Vec<_>>(), [("b.exe", 0.0, 30, 2), ("a.exe", 0.0, 15, 1)]);
        // Four cores for a second. One has begun since, and one has another's number.
        let mut other = p(2, "c.exe", 0.4, 1);
        other.born = 2;
        let then = l.look(vec![p(1, "a.exe", 501.0, 10), p(3, "a.exe", 10.0, 12), other], 4.0, 100);
        assert_eq!(then.iter().map(|p| (p.0.exe.as_str(), p.0.busy, p.1)).collect::<Vec<_>>(), [("a.exe", 0.5, 3), ("c.exe", 0.1, 2)]);
        assert_eq!(l.lately.len(), 2, "what is gone is forgotten");
        let many = (0..50).map(|k| p(k, &format!("{k}.exe"), 0.0, u64::from(k))).collect();
        assert_eq!(l.look(many, 1.0, 0).len(), TOP);
        assert!(l.look(vec![], 0.0, 0).is_empty());
    }
    #[test]
    fn numbers_are_said_shortly() {
        let kb = 1024.0;
        let all = [0.0, -4.0, 900.0, 80.0 * kb, 999.4 * kb, 1000.0 * kb, 1.25 * kb * kb, 120.0 * kb * kb, 11.24 * kb * kb * kb, 1.5 * kb * kb * kb * kb, 9e18];
        let said: Vec<String> = all.into_iter().map(bytes).collect();
        assert_eq!(said, ["0 KB", "0 KB", "1 KB", "80 KB", "999 KB", "1.0 MB", "1.2 MB", "120 MB", "11.2 GB", "1.5 TB", "7994 PB"]);
        assert_eq!((speed(2048.0).as_str(), hertz(3912).as_str()), ("2 KB/s", "3.9 GHz"));
        assert_eq!((share(1, 0), share(3, 4), Memory { used: 9, total: 3, ..Default::default() }.full()), (0.0, 0.75, 1.0));
    }
    /// What this computer says of itself, whichever it is.
    #[test]
    fn this_computer_can_be_measured() {
        let mut g = Gauge::new();
        g.counters = Counters::open();
        g.look();
        std::thread::sleep(Duration::from_millis(60));
        let v = g.look();
        assert!(!v.cores.is_empty() && v.cores.iter().all(|c| (0.0..=1.0).contains(c)) && (0.0..=1.0).contains(&v.busy));
        assert!(v.memory.used > 0 && v.memory.used < v.memory.total && v.processes > 0);
        assert!(!v.top.is_empty() && v.top.len() <= TOP && v.top.iter().all(|p| !p.exe.is_empty()));
        assert!(v.down >= 0.0 && v.up >= 0.0 && v.cards.len() <= CARDS && v.drives.iter().all(|d| d.free <= d.size));
    }
    #[test]
    fn it_measures_until_nobody_looks() {
        let (tx, rx) = channel();
        let hold = start(Arc::new(move |v: Arc<Vitals>| _ = tx.send(v)));
        assert!(rx.recv_timeout(Duration::from_secs(20)).is_ok());
        drop(hold);
        while rx.recv_timeout(Duration::from_secs(20)).is_ok() {}
    }
    #[test]
    #[ignore = "a measurement"]
    fn how_long_a_look_takes() {
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        // The time this thread has worked, whatever else goes on.
        let spent = || unsafe {
            let mut t = [Default::default(); 4];
            let [a, b, c, d] = &mut t;
            GetThreadTimes(GetCurrentThread(), a, b, c, d).unwrap();
            (t[2].dwLowDateTime + t[3].dwLowDateTime) as f32 / 1e4
        };
        let took = |what: &str, work: &mut dyn FnMut()| {
            let (a, begun) = (spent(), Instant::now());
            (0..10).for_each(|_| work());
            println!("{what}: {:.2} ms of work, {:.2} ms in all", (spent() - a) / 10.0, begun.elapsed().as_secs_f32() * 100.0);
        };
        took("cards", &mut || _ = adapters());
        took("processes", &mut || _ = processes());
        took("traffic", &mut || _ = traffic());
        took("letters", &mut || _ = letters());
        let begun = Instant::now();
        let c = Counters::open().unwrap();
        println!("counters open in {:.0} ms", begun.elapsed().as_secs_f32() * 1000.0);
        took("collect", &mut || _ = c.collect());
        for (name, h) in [("speed", c.speed), ("engines", c.engines), ("own", c.own), ("shared", c.shared), ("idle", c.idle), ("read", c.read), ("write", c.write)] {
            println!("{name}: {}", h.map_or(0, |h| c.many(h).len()));
        }
        took("engines", &mut || _ = c.many(c.engines.unwrap()));
        let mut g = Gauge::new();
        g.counters = Some(c);
        g.look();
        took("a look", &mut || _ = g.look());
        std::thread::sleep(Duration::from_millis(700));
        println!("{:#?}", g.look());
    }
}
