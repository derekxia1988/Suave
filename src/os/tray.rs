//! The icons of the notification area. Programs hand them to the taskbar by a message (WM_COPYDATA to the window class
//! "Shell_TrayWnd"); whoever has that window first sees them. Explorer keeps running and keeps getting everything too.
//!
//! So there is a window of that name here, never shown, lying above the one of Explorer. All that arrives goes on to Explorer at once,
//! and what Explorer answers is the answer; only then is it written down here. When this process ends, however it ends, its window
//! is gone and programs find the one of Explorer again, which knows everything but the few messages that it was too busy to take.
//!
//! Balloons are not shown from here. Explorer makes a notification of each, or does not if the user has turned those of the program
//! off, and from there they come by way of `toast`.
use super::picture::Picture;
use super::reg::{bytes, number, text, Root};
use super::{hwnd, id, Post};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use windows::core::{w, BOOL, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Which icon: the window and number it was made with, or its GUID.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Which {
    Window(isize, u32),
    Guid(u128),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub which: Which,
    pub tip: String,
    pub picture: Option<Picture>,
    /// Path of the program it belongs to.
    pub exe: String,
    /// The program itself hides it for now (NIS_HIDDEN).
    pub hidden: bool,
    /// Has it been chosen to be always visible in Windows (IsPromoted under HKCU\\Control Panel\\NotifyIconSettings), or is it one of
    /// those behind the little arrow? Both kinds have to be reported.
    pub chosen: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    /// The second click of a pair; the first one is a `Left`.
    Double,
    Right,
    Middle,
}
/// Icons that Windows itself makes for what a bar shows anyway: volume, network, battery, notifications, safely remove hardware.
pub const WINDOWS: [Which; 5] = [
    Which::Guid(0x7820AE73_23E3_4229_82C1_E41CB67D5B9C),
    Which::Guid(0x7820AE74_23E3_4229_82C1_E41CB67D5B9C),
    Which::Guid(0x7820AE75_23E3_4229_82C1_E41CB67D5B9C),
    Which::Guid(0x7820AE76_23E3_4229_82C1_E41CB67D5B9C),
    Which::Guid(0x7820AE78_23E3_4229_82C1_E41CB67D5B9C),
];

const CLASS: PCWSTR = w!("Shell_TrayWnd");
const CORNER: PCWSTR = w!("TrayNotifyWnd");
/// The property by which ITaskbarList finds the window for progress bars and badges on taskbar buttons.
const BAND: PCWSTR = w!("TaskbandHWND");
/// By this property one of us knows the window of another, when a new version takes over from an old one.
const MARK: PCWSTR = w!("Suave");
const CHOICES: &str = r"Control Panel\NotifyIconSettings";
/// Programs give up on a taskbar that hangs after 35 s. A little longer, so that it is they who do, exactly as without us.
const PATIENCE: u32 = 40_000;
/// Programs that wait for Explorer at the same time wait here on top of each other, on one stack. Windows allows that 31 times.
const DEEPEST: u32 = 16;
/// No more messages than this are kept for later.
const MOST: usize = 500;
/// The same when we are leaving and somebody waits for that.
const HURRY: u32 = 200;
/// Several changes within this many ms are told as one.
const GATHER: u32 = 20;
/// Our timers.
const TELL: usize = 1;
const CHOSEN: usize = 2;
const NOTE: usize = 3;
const RECALL: usize = 4;

/// A message about an icon, as it travels (NOTIFYICONDATAW with handles of 32 bits, whoever sends it).
#[derive(Debug, Default, PartialEq)]
struct Notice {
    what: u32,
    window: isize,
    number: u32,
    flags: u32,
    call: u32,
    icon: isize,
    tip: String,
    state: u32,
    mask: u32,
    version: u32,
    guid: Option<u128>,
}
/// In front of every message: this, and then what is wanted.
const SIGNATURE: u32 = 0x3475_3423;

fn word(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).and_then(|v| v.try_into().ok()).map_or(0, u32::from_le_bytes)
}
fn wide(b: &[u8], at: usize, most: usize) -> String {
    let b = b.get(at..b.len().min(at + 2 * most)).unwrap_or_default();
    let v: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&v)
}
fn guid(b: &[u8], at: usize) -> Option<u128> {
    let b = b.get(at..at + 16)?;
    let last = b[8..16].iter().fold(0, |n, x| n << 8 | *x as u128);
    let n = (word(b, 0) as u128) << 96 | (word(b, 4) as u128 & 0xffff) << 80 | (word(b, 4) as u128 >> 16) << 64 | last;
    (n != 0).then_some(n)
}
/// Whoever sends this may be old, wrong or hostile: nothing beyond what has arrived is looked at.
fn read(b: &[u8]) -> Option<Notice> {
    if word(b, 0) != SIGNATURE || b.len() < 32 {
        return None;
    }
    let d = &b[8..];
    let d = &d[..d.len().min(word(d, 0) as usize)];
    if d.len() < 24 {
        return None;
    }
    let flags = NOTIFY_ICON_DATA_FLAGS(word(d, 12));
    let told = |f| flags.contains(f);
    // Windows 95 had room for 64 letters.
    let room = if d.len() < 280 { 64 } else { 128 };
    Some(Notice {
        what: word(b, 4),
        window: word(d, 4) as i32 as isize,
        number: word(d, 8),
        flags: flags.0,
        call: word(d, 16),
        icon: word(d, 20) as i32 as isize,
        tip: if told(NIF_TIP) { wide(d, 24, room) } else { String::new() },
        state: word(d, 280),
        mask: if told(NIF_STATE) { word(d, 284) } else { 0 },
        version: word(d, 800),
        guid: if told(NIF_GUID) { guid(d, 936) } else { None },
    })
}

struct Entry {
    icon: Icon,
    window: isize,
    number: u32,
    call: u32,
    version: u32,
    thread: u32,
    /// The icon the program showed last, by its own handle. While it lives a handle always means the same icon, and is not used
    /// again for a long time after.
    handle: isize,
    /// Our copy of it, while its picture has not been taken yet.
    fresh: Option<isize>,
    /// Its program has never told us what it looks like. Windows has a picture from an earlier time.
    bare: bool,
    /// How often its program was asked to show it again and has not done so yet.
    asked: u8,
}
impl Entry {
    fn drop_fresh(&mut self) {
        if let Some(i) = self.fresh.take() {
            let _ = unsafe { DestroyIcon(HICON(i as *mut _)) };
        }
    }
}
impl Drop for Entry {
    fn drop(&mut self) {
        self.drop_fresh();
    }
}
fn copy(icon: isize) -> Option<isize> {
    if icon == 0 {
        return None;
    }
    unsafe { CopyIcon(HICON(icon as *mut _)) }.ok().map(|i| i.0 as isize)
}
/// A message that is kept for a while, with icons of its own, because the program may destroy its ones meanwhile.
struct Later {
    from: usize,
    window: isize,
    b: Vec<u8>,
    icons: [Option<isize>; 2],
}
impl Later {
    fn new(from: WPARAM, n: &Notice, b: &[u8]) -> Later {
        let mut b = b.to_vec();
        let flags = NOTIFY_ICON_DATA_FLAGS(n.flags);
        // The icon itself, and the one of a balloon.
        let icons = [(NIF_ICON, 8 + 20), (NIF_INFO, 8 + 952)].map(|(f, at)| {
            let i = flags.contains(f).then(|| copy(word(&b, at) as i32 as isize)).flatten()?;
            b[at..at + 4].copy_from_slice(&(i as u32).to_le_bytes());
            Some(i)
        });
        Later { from: from.0, window: n.window, b, icons }
    }
}
impl Drop for Later {
    fn drop(&mut self) {
        for i in self.icons.into_iter().flatten() {
            let _ = unsafe { DestroyIcon(HICON(i as *mut _)) };
        }
    }
}
/// A line in the settings of Windows: the program, and the number or GUID of its icon.
struct Choice {
    exe: String,
    number: Option<u32>,
    guid: Option<u128>,
}
impl Choice {
    /// `exe` in small letters.
    fn is(&self, which: &Which, exe: &str) -> bool {
        match (which, self.guid) {
            (Which::Guid(g), Some(o)) => *g == o,
            (Which::Window(_, n), None) => self.number == Some(*n) && self.exe == exe,
            _ => false,
        }
    }
}
/// What has to be known to speak with the program of an icon. A program says it once. One that does not listen when it is asked to
/// show its icon again, or cannot hear us because it runs with higher rights, would be mute after a restart of ours, so it is
/// written down.
#[derive(Debug, PartialEq)]
struct Note {
    window: isize,
    number: u32,
    guid: Option<u128>,
    pid: u32,
    call: u32,
    version: u32,
}
impl Note {
    fn place() -> PathBuf {
        super::home().join("icons")
    }
    fn line(&self) -> String {
        format!("{:x} {:x} {:x} {:x} {:x} {:x}\n", self.window as u32, self.number, self.guid.unwrap_or(0), self.pid, self.call, self.version)
    }
    fn read(line: &str) -> Option<Note> {
        let mut words = line.split(' ').map(|w| u128::from_str_radix(w.trim(), 16));
        let mut word = || words.next()?.ok();
        let (window, number, guid) = (word()? as u32 as i32 as isize, word()? as u32, word().filter(|g| *g != 0));
        Some(Note { window, number, guid, pid: word()? as u32, call: word()? as u32, version: word()? as u32 })
    }
    /// The same window of the same program, and Explorer still has the icon: it may have been taken away while we were not there.
    fn holds(&self) -> bool {
        let mut i = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, ..Default::default() };
        match self.guid {
            Some(g) => i.guidItem = GUID::from_u128(g),
            None => (i.hWnd, i.uID) = (hwnd(self.window), self.number),
        }
        self.pid != 0 && pid(hwnd(self.window)) == self.pid && unsafe { Shell_NotifyIconGetRect(&i) }.is_ok()
    }
}
struct Hook(HWINEVENTHOOK);
// A number that any thread may hold; only the thread of the tray makes and drops them.
unsafe impl Send for Hook {}
impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}
/// Hear about these events of a process or one of its threads (0: of all).
fn hear(first: u32, last: u32, pid: u32, tid: u32) -> Option<Hook> {
    let h = unsafe { SetWinEventHook(first, last, None, Some(event), pid, tid, WINEVENT_OUTOFCONTEXT) };
    (!h.is_invalid()).then_some(Hook(h))
}

struct Tray {
    thread: u32,
    own: isize,
    corner: isize,
    /// The window of Explorer, 0 while there is none.
    real: isize,
    /// How we notice that Explorer moves its window, puts it in front of ours, or ends; or that it comes back.
    ears: Vec<Hook>,
    /// How we notice that windows with an icon die, one for each thread.
    deaths: Vec<(u32, Option<Hook>)>,
    /// How many programs wait for Explorer just now.
    depth: u32,
    /// What Explorer has still to be told.
    later: VecDeque<Later>,
    icons: Vec<Entry>,
    /// Where they are on the screen. Kept apart from them: a program may take its icon away and show it again at once, and the shell,
    /// for which nothing has moved, does not say it again.
    places: HashMap<Which, (i32, i32, i32, i32)>,
    choices: Vec<Choice>,
    changed: bool,
    /// The timer for telling runs.
    due: bool,
    /// The notes are not up to date, and the timer for writing them runs.
    stale: bool,
    noting: bool,
    /// How long Explorer may take.
    patience: u32,
    post: Post<Vec<Icon>>,
}
/// Never call anything that waits for another program, or sends a message, while this is locked.
static TRAY: Mutex<Option<Tray>> = Mutex::new(None);
fn with<R>(f: impl FnOnce(&mut Tray) -> R) -> Option<R> {
    TRAY.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(f)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reply {
    Is(isize),
    /// It did not answer in time, or has not taken messages for seconds.
    Late,
    /// There is no Explorer.
    Nobody,
}
impl Tray {
    fn find(&self, window: isize, number: u32, guid: Option<u128>) -> Option<usize> {
        let by_guid = guid.and_then(|g| self.icons.iter().position(|e| e.icon.which == Which::Guid(g)));
        by_guid.or_else(|| self.icons.iter().position(|e| guid.is_none() && e.window == window && e.number == number))
    }
    fn which(&self, w: &Which) -> Option<&Entry> {
        self.icons.iter().find(|e| e.icon.which == *w)
    }
    fn chosen(&self, e: &Entry) -> bool {
        let exe = e.icon.exe.to_lowercase();
        self.choices.iter().any(|c| c.is(&e.icon.which, &exe))
    }
    fn choose(&mut self) {
        for k in 0..self.icons.len() {
            let c = self.chosen(&self.icons[k]);
            self.changed |= std::mem::replace(&mut self.icons[k].icon.chosen, c) != c;
        }
    }
    /// Write down what Explorer has been told. Returns whether there is something to tell.
    fn take(&mut self, n: &Notice, r: Reply) -> bool {
        let known = self.find(n.window, n.number, n.guid);
        let what = NOTIFY_ICON_MESSAGE(n.what);
        match (what, known) {
            (NIM_DELETE, Some(k)) => {
                self.icons.remove(k);
                self.changed = true;
                self.forget();
            }
            (NIM_SETVERSION, Some(k)) => self.stale |= std::mem::replace(&mut self.icons[k].version, n.version) != n.version,
            (NIM_ADD | NIM_MODIFY, known) => {
                // One that we did not know is real if Explorer says so. After it was asked too late nobody can tell.
                let real = matches!(r, Reply::Is(x) if x != 0) || what == NIM_ADD && r == Reply::Late;
                let Some(k) = known.or_else(|| if real { self.add(n.window, n.number, n.guid) } else { None }) else { return false };
                // One that is only changed was there before us, and its program has not listened to us or is just about to.
                (self.icons[k].bare, self.icons[k].asked) = match known {
                    None if what == NIM_MODIFY => (true, 1),
                    None => (false, 0),
                    Some(k) => (self.icons[k].bare && what == NIM_MODIFY, self.icons[k].asked),
                };
                self.update(k, n);
            }
            _ => return false,
        }
        self.changed || self.icons.iter().any(|e| e.fresh.is_some())
    }
    /// Thread and program of a window. From now on we hear when it dies.
    fn owner(&mut self, window: isize) -> Option<(u32, String)> {
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(hwnd(window), Some(&mut pid)) };
        if thread == 0 {
            return None;
        }
        if !self.deaths.iter().any(|d| d.0 == thread) {
            self.deaths.push((thread, hear(EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY, pid, thread)));
        }
        Some((thread, program(pid)))
    }
    fn add(&mut self, window: isize, number: u32, guid: Option<u128>) -> Option<usize> {
        let (thread, exe) = self.owner(window)?;
        let which = guid.map_or(Which::Window(window, number), Which::Guid);
        let icon = Icon { which, tip: String::new(), picture: None, exe, hidden: false, chosen: false };
        let mut e = Entry { icon, window, number, call: 0, version: 0, thread, handle: 0, fresh: None, bare: false, asked: 0 };
        e.icon.chosen = self.chosen(&e);
        self.icons.push(e);
        (self.changed, self.stale) = (true, true);
        Some(self.icons.len() - 1)
    }
    fn update(&mut self, k: usize, n: &Notice) {
        // One with a GUID may come back with another window, after its program has started anew.
        let moved = if self.icons[k].window != n.window { self.owner(n.window) } else { None };
        let e = &mut self.icons[k];
        if let Some((thread, exe)) = moved {
            (e.window, e.number, e.thread, e.icon.exe) = (n.window, n.number, thread, exe);
            (self.changed, self.stale) = (true, true);
        }
        let told = |f| NOTIFY_ICON_DATA_FLAGS(n.flags).contains(f);
        if told(NIF_MESSAGE) {
            self.stale |= std::mem::replace(&mut e.call, n.call) != n.call;
        }
        if told(NIF_TIP) && e.icon.tip != n.tip {
            e.icon.tip.clone_from(&n.tip);
            self.changed = true;
        }
        if n.mask & NIS_HIDDEN.0 != 0 {
            let hidden = n.state & NIS_HIDDEN.0 != 0;
            self.changed |= std::mem::replace(&mut e.icon.hidden, hidden) != hidden;
        }
        if told(NIF_ICON) && e.handle != n.icon {
            // The program may destroy its icon as soon as it has its answer. Copying is quick; the picture is taken later, once for
            // several changes.
            e.drop_fresh();
            (e.handle, e.bare) = (n.icon, false);
            e.fresh = copy(n.icon);
            if n.icon == 0 {
                self.changed |= e.icon.picture.take().is_some();
            }
        }
    }
    /// Take out what belongs to windows that are gone.
    fn sweep(&mut self) {
        let before = self.icons.len();
        self.icons.retain(|e| unsafe { IsWindow(Some(hwnd(e.window))) }.as_bool());
        if before != self.icons.len() {
            self.changed = true;
            self.forget();
        }
    }
    /// Has the program of this icon been asked to show it, and this is the answer?
    fn expected(&mut self, n: &Notice) -> bool {
        let Some(k) = self.find(n.window, n.number, n.guid) else { return true };
        let asked = &mut self.icons[k].asked;
        let yes = *asked > 0;
        *asked = asked.saturating_sub(1);
        yes
    }
    fn missing(&self, n: &Note) -> bool {
        self.find(n.window, n.number, n.guid).is_none_or(|k| {
            let e = &self.icons[k];
            e.call == 0 && e.window == n.window && e.number == n.number
        })
    }
    fn restore(&mut self, n: &Note) {
        if !self.missing(n) {
            return;
        }
        if let Some(k) = self.find(n.window, n.number, n.guid).or_else(|| self.add(n.window, n.number, n.guid)) {
            let e = &mut self.icons[k];
            e.call = n.call;
            if e.version == 0 {
                e.version = n.version;
            }
            e.bare = e.icon.picture.is_none();
            self.stale = true;
        }
    }
    /// An icon has gone: stop listening to threads that have none any more.
    fn forget(&mut self) {
        self.stale = true;
        let icons = &self.icons;
        self.deaths.retain(|d| icons.iter().any(|e| e.thread == d.0));
    }
}
fn thread(window: isize) -> u32 {
    unsafe { GetWindowThreadProcessId(hwnd(window), None) }
}
fn pid(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}
/// The path of a program that runs.
fn program(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let known = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if known {
            String::from_utf16_lossy(&b[..n as usize])
        } else {
            String::new()
        }
    }
}

/// Post all icons, in the order they came, whenever one of them has changed (several changes within a few ms at once). Icons whose
/// window has died vanish within some seconds without a clock that ticks forever at rest. After the start, all programs are asked to
/// show their icons again ("TaskbarCreated"), also the ones that were there before us; our own windows do not hear that.
pub fn start(post: Post<Vec<Icon>>) {
    super::spawn("tray", move || run(post));
}
fn run(post: Post<Vec<Icon>>) {
    {
        let mut t = TRAY.lock().unwrap_or_else(PoisonError::into_inner);
        if t.is_some() {
            return;
        }
        *t = Some(Tray {
            thread: unsafe { GetCurrentThreadId() },
            own: 0,
            corner: 0,
            real: 0,
            ears: vec![],
            deaths: vec![],
            depth: 0,
            later: VecDeque::new(),
            icons: vec![],
            places: HashMap::new(),
            choices: choices(),
            changed: false,
            due: false,
            stale: false,
            noting: false,
            patience: PATIENCE,
            post,
        });
    }
    let mut notes = std::fs::read_to_string(Note::place()).unwrap_or_default().lines().take(MOST).filter_map(Note::read).collect::<Vec<_>>();
    remember(&notes);
    with(|t| notes.retain(|n| t.missing(n)));
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return end() };
        for (name, f) in [(CLASS, proc as unsafe extern "system" fn(_, _, _, _) -> _), (CORNER, plain)] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: module.into(), lpszClassName: name, ..Default::default() });
        }
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(own) = CreateWindowExW(ex, CLASS, None, WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, None, None, Some(module.into()), None) else { return end() };
        let corner = CreateWindowExW(Default::default(), CORNER, None, WS_CHILD, 0, 0, 0, 0, Some(own), None, Some(module.into()), None);
        with(|t| (t.own, t.corner) = (id(own), corner.map_or(0, id)));
        let _ = SetPropW(own, MARK, Some(HANDLE(1 as _)));
        // Explorer listens to programs of a lower rank as well.
        let _ = ChangeWindowMessageFilterEx(own, WM_COPYDATA, MSGFLT_ALLOW, None);
        link();
        super::trace("tray in place");
        if with(|t| t.real != 0) == Some(true) {
            announce();
        }
        super::trace("programs asked for their icons");
        // Explorer can be busy during the handover. Try missing notes once more before the first write.
        if !notes.is_empty() {
            SetTimer(Some(own), RECALL, 1000, None);
        }
        // What we remember can be shown at once.
        soon();
        let watch = Watch::new();
        let hands = watch.as_ref().map_or(vec![], |w| vec![w.told]);
        let mut m = MSG::default();
        'on: loop {
            let first = MsgWaitForMultipleObjectsEx(Some(&hands), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if first == WAIT_OBJECT_0 && !hands.is_empty() {
                // Explorer writes there several values at a time, so look a moment later. Nothing more is told until then.
                SetTimer(Some(own), CHOSEN, 300, None);
            }
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    break 'on;
                }
                if m.message == WM_TIMER && m.wParam.0 == RECALL && m.hwnd == own {
                    let _ = KillTimer(Some(own), RECALL);
                    recall(std::mem::take(&mut notes));
                    continue;
                }
                if m.message == WM_TIMER && m.wParam.0 == NOTE && m.hwnd == own {
                    let _ = KillTimer(Some(own), NOTE);
                    write_down();
                    continue;
                }
                if m.message == WM_TIMER && m.wParam.0 == CHOSEN && m.hwnd == own {
                    let _ = KillTimer(Some(own), CHOSEN);
                    if let Some(w) = &watch {
                        w.arm();
                    }
                    let c = choices();
                    with(|t| {
                        t.choices = c;
                        t.choose();
                    });
                    tell();
                    continue;
                }
                DispatchMessageW(&m);
            }
        }
        // From here on programs find Explorer again.
        let _ = DestroyWindow(own);
    }
    // Some of them were told "done" while Explorer had no time. It has this one chance to hear of it.
    with(|t| t.patience = HURRY);
    catch_up();
    write_down();
    end();
}
/// Ask all programs to show their icons again, as Explorer does when it has begun anew. Not by a broadcast, because the shell would
/// take it for a new Explorer and begin anew itself.
fn announce() {
    unsafe extern "system" fn one(h: HWND, created: LPARAM) -> BOOL {
        if pid(h) != std::process::id() {
            let _ = unsafe { SendNotifyMessageW(h, created.0 as u32, WPARAM(0), LPARAM(0)) };
        }
        TRUE
    }
    with(|t| t.icons.iter_mut().for_each(|e| e.asked += 1));
    let _ = unsafe { EnumWindows(Some(one), LPARAM(RegisterWindowMessageW(w!("TaskbarCreated")) as isize)) };
}
/// Ask only windows whose icons are still missing. One window can have several icons.
fn recall(mut notes: Vec<Note>) {
    with(|t| notes.retain(|n| t.missing(n)));
    if notes.is_empty() {
        return;
    }
    remember(&notes);
    notes.retain(|n| n.pid != 0 && pid(hwnd(n.window)) == n.pid);
    notes.sort_unstable_by_key(|n| n.window);
    notes.dedup_by_key(|n| n.window);
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    for n in notes {
        with(|t| t.icons.iter_mut().filter(|e| e.window == n.window).for_each(|e| e.asked += 1));
        let _ = unsafe { SendNotifyMessageW(hwnd(n.window), created, WPARAM(0), LPARAM(0)) };
    }
    soon();
}
/// Ask Explorer before our window exists. Later, queries for missing icons go through our window to Explorer.
fn remember(notes: &[Note]) {
    if notes.is_empty() {
        return;
    }
    // Never wait for one that hangs. There are few that are still true, and each takes a fraction of a ms.
    let awake = |h: HWND| unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, HURRY, None) }.0 != 0;
    if explorer().is_some_and(awake) {
        let begun = std::time::Instant::now();
        let known = notes.iter().take_while(|_| begun.elapsed().as_millis() < 500).filter(|n| n.holds());
        for n in known {
            with(|t| t.restore(n));
        }
    }
}
/// The notes a few seconds after the last change that matters to them. Pictures and names, which some programs change all the time,
/// do not.
fn note_soon() {
    if let Some(own) = with(|t| (t.stale && !std::mem::replace(&mut t.noting, true)).then_some(t.own)).flatten() {
        unsafe { SetTimer(Some(hwnd(own)), NOTE, 3000, None) };
    }
}
fn write_down() {
    let notes = with(|t| {
        t.noting = false;
        std::mem::take(&mut t.stale).then(|| {
            let note = |e: &Entry| Note { window: e.window, number: e.number, guid: guid_of(&e.icon.which), pid: pid(hwnd(e.window)), call: e.call, version: e.version };
            t.icons.iter().filter(|e| e.call != 0).map(|e| note(e).line()).collect::<String>()
        })
    });
    if let Some(notes) = notes.flatten() {
        let (place, half) = (Note::place(), Note::place().with_extension("new"));
        // Without them we only know less the next time.
        let _ = std::fs::create_dir_all(super::home()).and_then(|_| std::fs::write(&half, notes)).and_then(|_| std::fs::rename(&half, place));
    }
}
fn guid_of(w: &Which) -> Option<u128> {
    match w {
        Which::Guid(g) => Some(*g),
        Which::Window(..) => None,
    }
}
fn end() {
    // Dropped after the lock is open again.
    let _old = TRAY.lock().unwrap_or_else(PoisonError::into_inner).take();
}
unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// The taskbar of Explorer. Other programs may play the taskbar too; the real one is of the process that also has the desktop.
fn explorer() -> Option<HWND> {
    let shell = pid(unsafe { GetShellWindow() });
    let next = |h: &HWND| unsafe { FindWindowExW(None, Some(*h), CLASS, None) }.ok();
    let all = || std::iter::successors(next(&HWND::default()), next).filter(|h| unsafe { GetPropW(*h, MARK) }.is_invalid());
    all().find(|h| pid(*h) == shell).or_else(|| all().next())
}
/// Find it and lie above it, or wait for it.
fn link() {
    let mut real = explorer();
    let mut ears = vec![];
    if real.is_none() {
        // Without a taskbar every new window could be it. That is only so for the seconds until Explorer is back.
        ears.push(hear(EVENT_OBJECT_CREATE, EVENT_OBJECT_CREATE, 0, 0));
        real = explorer();
    }
    if let Some(real) = real {
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(real, Some(&mut pid)) };
        ears = vec![
            hear(EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER, pid, 0),
            hear(EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY, pid, thread),
            hear(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, pid, thread),
        ];
    }
    let old = with(|t| {
        t.real = real.map_or(0, id);
        std::mem::replace(&mut t.ears, ears.into_iter().flatten().collect())
    });
    drop(old);
    fit();
    front();
}
/// Programs ask the first window of this name where the taskbar is, and where the buttons are. Give the answers of Explorer.
fn fit() {
    let Some((own, corner, real)) = with(|t| (hwnd(t.own), hwnd(t.corner), hwnd(t.real))) else { return };
    unsafe {
        let same = |a: HWND, b: HWND, origin: POINT| {
            let (mut from, mut to) = (RECT::default(), RECT::default());
            if GetWindowRect(a, &mut from).is_ok() && GetWindowRect(b, &mut to).is_ok() && from != to {
                let _ = SetWindowPos(b, None, from.left - origin.x, from.top - origin.y, from.right - from.left, from.bottom - from.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            POINT { x: from.left, y: from.top }
        };
        if real.is_invalid() {
            return;
        }
        let origin = same(real, own, POINT::default());
        if let Ok(c) = FindWindowExW(Some(real), None, CORNER, None) {
            same(c, corner, origin);
        }
        let band = GetPropW(real, BAND);
        if band.is_invalid() {
            let _ = RemovePropW(own, BAND);
        } else if GetPropW(own, BAND) != band {
            let _ = SetPropW(own, BAND, Some(band));
        }
    }
}
/// Be the first of this name.
fn front() {
    let Some(own) = with(|t| hwnd(t.own)) else { return };
    unsafe {
        if FindWindowW(CLASS, None).is_ok_and(|h| h != own) {
            let _ = SetWindowPos(own, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, what: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    let Some(real) = with(|t| t.real) else { return };
    match what {
        EVENT_OBJECT_REORDER => front(),
        EVENT_OBJECT_LOCATIONCHANGE if id(h) == real && object == OBJID_WINDOW.0 => fit(),
        EVENT_OBJECT_CREATE if real == 0 && object == OBJID_WINDOW.0 => {
            let mut b = [0u16; 32];
            let n = unsafe { GetClassNameW(h, &mut b) } as usize;
            if b[..n] == *unsafe { CLASS.as_wide() } {
                link();
            }
        }
        EVENT_OBJECT_DESTROY if object == OBJID_WINDOW.0 => {
            if id(h) == real {
                link();
            }
            if with(|t| {
                let ours = t.icons.iter().any(|e| e.window == id(h));
                if ours {
                    t.icons.retain(|e| e.window != id(h));
                    t.changed = true;
                    t.forget();
                }
                ours
            }) == Some(true)
            {
                soon();
            }
        }
        _ => (),
    }
}

/// Tell the shell in a moment. Later changes do not push that back, or an icon that never rests would never be told.
fn soon() {
    if let Some(own) = with(|t| (!std::mem::replace(&mut t.due, true)).then_some(t.own)).flatten() {
        unsafe { SetTimer(Some(hwnd(own)), TELL, GATHER, None) };
    }
}
fn tell() {
    // Pictures are taken without the lock: that may take a while, and somebody may click meanwhile. Only this thread changes the list.
    let fresh = with(|t| {
        t.due = false;
        t.sweep();
        t.icons.iter_mut().enumerate().filter_map(|(k, e)| Some((k, HICON(e.fresh.take()? as *mut _)))).collect::<Vec<_>>()
    });
    for (k, i) in fresh.unwrap_or_default() {
        let p = super::picture::from_icon(i);
        let _ = unsafe { DestroyIcon(i) };
        with(|t| {
            if let Some(e) = t.icons.get_mut(k) {
                if p.is_some() && e.icon.picture != p {
                    e.icon.picture = p;
                    t.changed = true;
                }
            }
        });
    }
    // Those we know only from hearsay: a picture and a name from the settings, and once more the question to the program, this time to
    // it alone. Perhaps Explorer was in front of us for a moment when it answered.
    let bare = with(|t| {
        let some = t.icons.iter_mut().filter_map(|e| std::mem::take(&mut e.bare).then(|| (e.icon.which.clone(), e.icon.exe.to_lowercase(), e.window, e.call)));
        some.collect::<Vec<_>>()
    });
    for (which, exe, window, call) in bare.unwrap_or_default() {
        let (picture, tip) = snapshot(&which, &exe);
        with(|t| {
            if let Some(e) = t.icons.iter_mut().find(|e| e.icon.which == which) {
                e.asked += (call == 0) as u8;
                if e.icon.picture.is_none() {
                    e.icon.picture = picture;
                }
                if e.icon.tip.is_empty() {
                    e.icon.tip = tip;
                }
                t.changed = true;
            }
        });
        if call == 0 {
            let _ = unsafe { SendNotifyMessageW(hwnd(window), RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0)) };
        }
    }
    note_soon();
    let news = with(|t| std::mem::take(&mut t.changed).then(|| (t.post.clone(), t.icons.iter().map(|e| e.icon.clone()).collect::<Vec<_>>())));
    if let Some((post, all)) = news.flatten() {
        post(all);
    }
}

/// Hand it to Explorer. Whoever sent it to us waits for us meanwhile, and gives up on us when it would have given up on Explorer.
fn deliver(w: WPARAM, c: &COPYDATASTRUCT) -> Reply {
    let Some((real, patience)) = with(|t| {
        t.depth += 1;
        (hwnd(t.real), t.patience)
    }) else {
        return Reply::Nobody;
    };
    let r = if unsafe { IsWindow(Some(real)) }.as_bool() {
        let mut r = 0;
        // Without SMTO_BLOCK: Explorer may have to ask us something before it can answer, and so may others. Without SMTO_ABORTIFHUNG:
        // programs wait for an Explorer that hangs for some seconds, and then it does get their message.
        match unsafe { SendMessageTimeoutW(real, WM_COPYDATA, w, LPARAM(c as *const _ as isize), SMTO_ERRORONEXIT, patience, Some(&mut r)) }.0 {
            0 => Reply::Late,
            _ => Reply::Is(r as isize),
        }
    } else {
        Reply::Nobody
    };
    with(|t| t.depth -= 1);
    r
}
/// Tell Explorer about an icon, and write it down here.
fn hand(w: WPARAM, n: Notice, b: &[u8]) -> Reply {
    let send = |b: &[u8]| deliver(w, &COPYDATASTRUCT { dwData: 1, cbData: b.len() as u32, lpData: b.as_ptr() as _ });
    let mut r = send(b);
    if n.what == NIM_ADD.0 && with(|t| t.expected(&n)) == Some(true) && r == Reply::Is(0) {
        // A program that shows its icon again because we asked it to. Explorer has it already and says no, which could make the
        // program give up or try forever. As a change it is welcome, but a balloon that was shown long ago is not to come again.
        let mut again = b.to_vec();
        again[4..8].copy_from_slice(&NIM_MODIFY.0.to_le_bytes());
        again[20..24].copy_from_slice(&(n.flags & !NIF_INFO.0).to_le_bytes());
        r = send(&again);
    }
    if with(|t| t.take(&n, r)) == Some(true) {
        soon();
    }
    note_soon();
    r
}
/// The answer to a message that Explorer gets only after we have answered it, or None if it can go on at once.
fn postpone(w: WPARAM, n: &Notice, b: &[u8]) -> Option<bool> {
    let (sender, real) = (pid(hwnd(n.window)), pid(hwnd(with(|t| t.real)?)));
    with(|t| {
        let before = t.later.iter().any(|l| l.window == n.window);
        // Some parts of Windows have icons on the very thread of the taskbar, and it would wait for us while we wait for it. When many
        // wait already, somebody has to be let go; to tell them that it failed would be worse, because most do not try again. And
        // nobody overtakes itself.
        let wait = before || t.depth >= DEEPEST || real != 0 && sender == real;
        if !wait || t.later.len() >= MOST {
            return None;
        }
        t.later.push_back(Later::new(w, n, b));
        // Not posted from within the wait of another: this comes when all of them are through.
        let _ = unsafe { PostMessageW(Some(hwnd(t.own)), WM_NULL, WPARAM(0), LPARAM(0)) };
        Some(before || n.what != NIM_ADD.0 || t.find(n.window, n.number, n.guid).is_none())
    })
    .flatten()
}
/// Tell Explorer what it has not been told yet. What is under way stays in the line, so that later ones of the same window join it.
/// On our way out only for as long as it answers.
fn catch_up() {
    while let Some((from, b)) = with(|t| t.later.front_mut().map(|l| (l.from, std::mem::take(&mut l.b)))).flatten() {
        let r = read(&b).map(|n| hand(WPARAM(from), n, &b));
        let done = with(|t| t.later.pop_front());
        drop(done);
        if r == Some(Reply::Late) && with(|t| t.patience) == Some(HURRY) {
            break;
        }
    }
}
fn copied(w: WPARAM, c: &COPYDATASTRUCT) -> isize {
    let b = if c.lpData.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize) } };
    match c.dwData {
        // Shell_NotifyIcon
        1 => match read(b) {
            Some(n) => match postpone(w, &n, b) {
                Some(guess) => guess as isize,
                None => answer(hand(w, n, b)),
            },
            None => answer(deliver(w, c)),
        },
        // Shell_NotifyIconGetRect, which asks for the place and for the size in two messages.
        3 => {
            fit();
            let window = word(b, 16) as i32 as isize;
            let icon = with(|t| t.find(window, word(b, 20), guid(b, 24)).map(|k| (t.places.get(&t.icons[k].icon.which).copied(), t.icons[k].window))).flatten();
            let (at, window) = icon.unwrap_or((None, window));
            match (at, word(b, 4)) {
                (Some(a), 2) => pair(a.2 - a.0, a.3 - a.1),
                // Zero would mean that there is no such icon.
                (Some(a), 1) => pair(a.0, a.1).max(1),
                // The thread of the taskbar asks for its own icon, and cannot answer itself while it waits.
                _ if with(|t| thread(t.real) != 0 && thread(t.real) == thread(window)) == Some(true) => 0,
                _ => answer(deliver(w, c)),
            }
        }
        // SHAppBarMessage
        0 => bar(w, b).unwrap_or_else(|| answer(deliver(w, c))),
        _ => answer(deliver(w, c)),
    }
}
/// Room for our own bar is asked for from within this very process. Windows then hands the box over as a bare pointer, because the
/// window it found is one of ours, and Explorer cannot follow that. So the box goes into memory that Explorer can read, and the
/// answer is brought back. None: it is not such a message, and can go on as it is.
fn bar(w: WPARAM, b: &[u8]) -> Option<isize> {
    const BOX: usize = 40;
    let us = std::process::id();
    let memory = b.get(48..56).map(|p| usize::from_le_bytes(p.try_into().unwrap()))?;
    // A handle has 32 bits, a place in memory more.
    if b.len() < 64 || word(b, 56) != us || memory >> 32 == 0 {
        return None;
    }
    if !super::edge::ASKING.load(std::sync::atomic::Ordering::SeqCst) {
        return Some(0);
    }
    let explorer = pid(hwnd(with(|t| t.real)?));
    if explorer == 0 {
        return Some(0);
    }
    unsafe {
        let mine = SHLockShared(HANDLE(memory as _), us);
        if mine.is_null() {
            return Some(0);
        }
        let theirs = SHAllocShared(Some(mine), BOX as u32, explorer);
        let mut r = 0;
        if !theirs.is_invalid() {
            let mut again = b.to_vec();
            again[48..56].copy_from_slice(&(theirs.0 as usize).to_le_bytes());
            again[56..60].copy_from_slice(&explorer.to_le_bytes());
            r = answer(deliver(w, &COPYDATASTRUCT { dwData: 0, cbData: again.len() as u32, lpData: again.as_ptr() as _ }));
            let back = SHLockShared(theirs, explorer);
            if !back.is_null() {
                std::ptr::copy_nonoverlapping(back as *const u8, mine as *mut u8, BOX);
                let _ = SHUnlockShared(back);
            }
            let _ = SHFreeShared(theirs, explorer);
        }
        let _ = SHUnlockShared(mine);
        Some(r)
    }
}
fn answer(r: Reply) -> isize {
    match r {
        Reply::Is(r) => r,
        _ => 0,
    }
}
/// Two numbers in one, as mouse messages carry a point.
fn pair(x: i32, y: i32) -> isize {
    (x as u16 as u32 | (y as u16 as u32) << 16) as isize
}
/// Everything that is meant for a taskbar goes on in the way it came.
fn pass(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(real) = with(|t| t.real).filter(|r| *r != 0).map(hwnd) else { return LRESULT(0) };
    let mut r = 0;
    unsafe {
        let how = InSendMessageEx(None);
        if how == ISMEX_NOSEND {
            let _ = PostMessageW(Some(real), m, w, l);
        } else if how & ISMEX_SEND == 0 {
            let _ = SendNotifyMessageW(real, m, w, l);
        } else {
            SendMessageTimeoutW(real, m, w, l, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, PATIENCE, Some(&mut r));
        }
    }
    LRESULT(r as isize)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COPYDATA if l.0 != 0 => LRESULT(copied(w, unsafe { &*(l.0 as *const COPYDATASTRUCT) })),
        // Others send this one to see whether we are alive; ours is posted, and so comes when nobody waits.
        WM_NULL if unsafe { InSendMessageEx(None) } == ISMEX_NOSEND => {
            catch_up();
            LRESULT(0)
        }
        WM_NULL => LRESULT(0),
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(h), w.0) };
            if w.0 == TELL {
                tell();
            }
            LRESULT(0)
        }
        // The question about shutting down, to Explorer. But whoever wants to end us sends the same, and that is more likely.
        WM_CLOSE => LRESULT(0),
        WM_COMMAND | WM_SYSCOMMAND | WM_HOTKEY | WM_USER..=0xBFFF => pass(m, w, l),
        // Sent to all windows by Explorer when it has begun anew, and also when the scale of the screen has changed.
        _ if m >= 0xC000 && m == unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) } => {
            link();
            LRESULT(0)
        }
        // Mostly sent to all windows, by Explorer too, so nobody waits for an answer here. Explorer does not mind hearing it twice.
        0xC000..=0xFFFF => {
            if let Some(real) = with(|t| t.real).filter(|r| *r != 0) {
                let _ = unsafe { SendNotifyMessageW(hwnd(real), m, w, l) };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

/// Tells when somebody has chosen in Windows which icons are to be always visible.
struct Watch {
    key: HKEY,
    told: HANDLE,
}
impl Watch {
    fn new() -> Option<Watch> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(CHOICES), None, KEY_NOTIFY, &mut key) }.ok().ok()?;
        let Ok(told) = (unsafe { CreateEventW(None, false, false, None) }) else {
            let _ = unsafe { RegCloseKey(key) };
            return None;
        };
        let w = Watch { key, told };
        w.arm();
        Some(w)
    }
    fn arm(&self) {
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        let _ = unsafe { RegNotifyChangeKeyValue(self.key, true, what, Some(self.told), true) };
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.told);
        }
    }
}
/// The keys of all icons that Windows has ever seen.
fn lines() -> Vec<String> {
    let mut key = HKEY::default();
    let mut all = vec![];
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(CHOICES), None, KEY_ENUMERATE_SUB_KEYS, &mut key).is_err() {
            return all;
        }
        for k in 0.. {
            let mut b = [0u16; 256];
            let mut n = b.len() as u32;
            if RegEnumKeyExW(key, k, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            all.push(format!(r"{CHOICES}\{}", super::text(&b)));
        }
        let _ = RegCloseKey(key);
    }
    all
}
fn choice(line: &str) -> Choice {
    let guid = text(Root::User, line, "IconGuid").and_then(|g| GUID::try_from(g.trim_matches(['{', '}'])).ok()).map(|g| g.to_u128());
    let exe = path(&text(Root::User, line, "ExecutablePath").unwrap_or_default()).to_lowercase();
    Choice { exe, number: number(Root::User, line, "UID"), guid }
}
/// The icons that are to be always visible. Usually few of many, so the rest of a line is only read for those.
fn choices() -> Vec<Choice> {
    lines().iter().filter(|l| number(Root::User, l, "IsPromoted") == Some(1)).map(|l| choice(l)).collect()
}
/// The picture and the name Windows has kept of an icon, from when it first saw it. `exe` in small letters.
fn snapshot(which: &Which, exe: &str) -> (Option<Picture>, String) {
    let Some(line) = lines().into_iter().find(|l| choice(l).is(which, exe)) else { return Default::default() };
    let picture = bytes(Root::User, &line, "IconSnapshot").and_then(|b| super::picture::decode(&b, 256));
    (picture, text(Root::User, &line, "InitialTooltip").unwrap_or_default())
}
/// Windows writes well-known folders as their GUID: `{6D809377-...}\Some\some.exe`.
pub(super) fn path(p: &str) -> String {
    let known = p.strip_prefix('{').and_then(|r| r.split_once('}')).and_then(|(g, rest)| {
        let g = GUID::try_from(g).ok()?;
        let folder = super::owned(unsafe { SHGetKnownFolderPath(&g, KF_FLAG_DEFAULT, None) }.ok()?);
        Some(folder + rest)
    });
    known.unwrap_or_else(|| p.to_owned())
}

/// What Explorer sends for a click, in this order.
fn messages(c: Click, version: u32) -> Vec<u32> {
    let (mut all, last) = match c {
        Click::Left => (vec![WM_LBUTTONDOWN, WM_LBUTTONUP], Some(NIN_SELECT)),
        Click::Double => (vec![WM_LBUTTONDBLCLK, WM_LBUTTONUP], None),
        Click::Right => (vec![WM_RBUTTONDOWN, WM_RBUTTONUP], Some(WM_CONTEXTMENU)),
        Click::Middle => (vec![WM_MBUTTONDOWN, WM_MBUTTONUP], None),
    };
    all.extend(last.filter(|_| version >= NOTIFYICON_VERSION));
    all
}
/// How the message says what happened, to which icon and where.
fn packed(version: u32, number: u32, m: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
    if version >= NOTIFYICON_VERSION_4 {
        (WPARAM(pair(x, y) as usize), LPARAM(pair(m as i32, number as i32)))
    } else {
        (WPARAM(number as usize), LPARAM(m as isize))
    }
}
/// Pass a click on to the program, at this point of the screen in pixels, in the way its version of the protocol
/// (NIM_SETVERSION 0, 3, 4) expects, and let it take the front so that its menu closes again when clicked beside.
///
/// Returns false when nobody can be told: the program was there before us, does not listen, and so never said how it wants to hear
/// of clicks. It has to be started anew.
pub fn click(which: &Which, c: Click, x: i32, y: i32) -> bool {
    let Some((window, number, call, version)) = with(|t| t.which(which).map(|e| (hwnd(e.window), e.number, e.call, e.version))).flatten() else { return false };
    if call == 0 {
        return false;
    }
    unsafe {
        let pid = pid(window);
        if AllowSetForegroundWindow(pid).is_err() {
            super::earn_focus();
            let _ = AllowSetForegroundWindow(pid);
        }
        for m in [WM_MOUSEMOVE].into_iter().chain(messages(c, version)) {
            let (w, l) = packed(version, number, m, x, y);
            let _ = SendNotifyMessageW(window, call, w, l);
        }
    }
    true
}
/// Where an icon is on the screen, for programs that ask (Shell_NotifyIconGetRect), left, top, right, bottom. For icons that have not
/// been placed, or in an empty box, Explorer is asked.
pub fn placed(which: &Which, at: (i32, i32, i32, i32)) {
    with(|t| {
        if at.2 <= at.0 || at.3 <= at.1 {
            t.places.remove(which);
            return;
        }
        // Those of icons that are gone for good are swept out now and then.
        if t.places.len() > 2 * t.icons.len() + 32 {
            let icons = &t.icons;
            t.places.retain(|w, _| icons.iter().any(|e| e.icon.which == *w));
        }
        t.places.insert(which.clone(), at);
    });
}
/// `--tray <seconds>`: be the notification area and say what is in it; `click <n> <how> <x> <y>` comes in on lines. Only for a desktop on which there
/// is no Explorer: tried out there, nobody's icons are touched.
#[cfg(feature = "tour")]
pub fn trial(args: &[String]) {
    let long = args.first().and_then(|a| a.parse().ok()).unwrap_or(5.0);
    static NOW: Mutex<Vec<Icon>> = Mutex::new(vec![]);
    start(std::sync::Arc::new(|all: Vec<Icon>| {
        let of = |i: &Icon| format!("{}|{}|{}", i.tip.replace('\n', " / "), i.picture.as_ref().map_or(0, |p| p.w), i.hidden);
        println!("icons {} {}", all.len(), all.iter().map(of).collect::<Vec<_>>().join(" ; "));
        *NOW.lock().unwrap() = all;
    }));
    std::thread::spawn(|| {
        for l in std::io::stdin().lines().map_while(|l| l.ok()) {
            let w: Vec<&str> = l.split_whitespace().collect();
            let [what, n, how, x, y] = w[..] else { continue };
            let Some(which) = n.parse::<usize>().ok().and_then(|n| NOW.lock().unwrap().get(n).map(|i| i.which.clone())) else {
                println!("no such icon");
                continue;
            };
            let (x, y) = (x.parse().unwrap_or(0), y.parse().unwrap_or(0));
            if what == "place" {
                placed(&which, (x, y, x + 24, y + 24));
                continue;
            }
            let c = match how {
                "right" => Click::Right,
                "middle" => Click::Middle,
                "double" => Click::Double,
                _ => Click::Left,
            };
            println!("clicked {}", click(&which, c, x, y));
        }
    });
    println!("ready");
    std::thread::sleep(std::time::Duration::from_secs_f32(long));
    println!("running {}", running());
    stop();
    println!("stopped {}", !running());
}
pub fn running() -> bool {
    with(|t| t.own != 0) == Some(true)
}
/// Get out of the way. Comes back when programs find Explorer again, or after half a second if Explorer keeps us waiting just then.
pub fn stop() {
    let Some(thread) = with(|t| t.thread) else { return };
    let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    for _ in 0..50 {
        if with(|t| t.thread) != Some(thread) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn message(what: u32, flags: u32) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, SIGNATURE);
        put(4, what);
        put(8, 956);
        put(12, 0x1234);
        put(16, 7);
        put(20, flags);
        put(24, 0x8001);
        put(8 + 280, 1);
        put(8 + 284, 1);
        put(8 + 800, 4);
        // The GUID of the volume, as it lies in memory.
        put(8 + 936, 0x7820AE73);
        put(8 + 940, 0x4229_23E3);
        put(8 + 944, 0x1CE4_C182);
        put(8 + 948, 0x9C5B_7DB6);
        for (at, s) in [(24, "Tip"), (288, "Text"), (804, "Title")] {
            for (k, c) in s.encode_utf16().enumerate() {
                b[8 + at + 2 * k..][..2].copy_from_slice(&c.to_le_bytes());
            }
        }
        b
    }
    #[test]
    fn a_message_is_read_as_far_as_its_flags_go() {
        let n = read(&message(0, 0x3f)).unwrap();
        assert_eq!((n.window, n.number, n.call, n.version, n.state, n.mask), (0x1234, 7, 0x8001, 4, 1, 1));
        assert_eq!(n.tip, "Tip");
        assert_eq!(n.guid.map(Which::Guid), Some(WINDOWS[0].clone()));
        let n = read(&message(0, 0)).unwrap();
        assert_eq!((n.tip.as_str(), n.guid, n.mask), ("", None, 0));
    }
    #[test]
    fn a_message_of_any_length_does_no_harm() {
        let b = message(0, 0xff);
        for n in 0..=b.len() {
            read(&b[..n]);
        }
        let mut wild = b.clone();
        for size in [0, 23, 24, 25, 152, 281, 955, u32::MAX] {
            wild[8..12].copy_from_slice(&size.to_le_bytes());
            read(&wild);
        }
        assert_eq!(read(&vec![0xff; 2000]), None);
    }
    #[test]
    fn a_click_is_told_in_the_words_of_each_version() {
        assert_eq!(messages(Click::Right, 0), [WM_RBUTTONDOWN, WM_RBUTTONUP]);
        assert_eq!(messages(Click::Right, 4), [WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU]);
        assert_eq!(messages(Click::Left, 3), [WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT]);
        assert_eq!(packed(3, 9, WM_LBUTTONUP, 5, 6), (WPARAM(9), LPARAM(WM_LBUTTONUP as isize)));
        assert_eq!(packed(4, 9, WM_LBUTTONUP, -5, 6), (WPARAM(0x0006_FFFB), LPARAM(0x0009_0202)));
    }
    #[test]
    fn a_note_can_be_read_again() {
        for guid in [None, Some(0x7820AE73_23E3_4229_82C1_E41CB67D5B9C)] {
            let n = Note { window: 0x1_0a2c, number: 7, guid, pid: 4711, call: 0x8001, version: 4 };
            assert_eq!(Note::read(n.line().trim()), Some(n));
        }
        for bad in ["", "1 2", "1 2 0 3 4", "x 1 0 1 1 1", "\0\0\0"] {
            assert_eq!(Note::read(bad), None, "{bad:?}");
        }
        // A window of nobody.
        assert!(!Note { window: 0x7fff_fff0, number: 1, guid: None, pid: 4, call: 1, version: 0 }.holds());
    }
    fn empty_tray() -> Tray {
        let post: Post<Vec<Icon>> = std::sync::Arc::new(|_| ());
        let (ears, deaths, later) = (vec![], vec![], VecDeque::new());
        Tray {
            thread: 0,
            own: 0,
            corner: 0,
            real: 0,
            ears,
            deaths,
            depth: 0,
            later,
            icons: vec![],
            places: HashMap::new(),
            choices: vec![],
            changed: false,
            due: false,
            stale: false,
            noting: false,
            patience: 0,
            post,
        }
    }
    #[test]
    fn only_missing_icons_are_tried_again_after_the_handover() {
        let mut t = empty_tray();
        let window = id(unsafe { GetDesktopWindow() });
        let note = |number| Note { window, number, guid: None, pid: pid(hwnd(window)), call: 0x8001, version: 4 };
        let mut notes = vec![note(1), note(2), note(3)];
        // Explorer knew the first icon at startup. The second program answered the announcement itself.
        t.restore(&notes[0]);
        notes.retain(|n| t.missing(n));
        assert_eq!(notes, [note(2), note(3)]);
        t.take(&Notice { what: NIM_ADD.0, window, number: 2, flags: NIF_MESSAGE.0, call: 0x8002, ..Default::default() }, Reply::Is(1));
        notes.retain(|n| t.missing(n));
        assert_eq!(notes, [note(3)]);
        t.restore(&notes[0]);
        assert_eq!(t.icons.iter().map(|e| e.call).collect::<Vec<_>>(), [0x8001, 0x8002, 0x8001]);
    }
    #[test]
    fn a_late_note_fills_in_a_missing_callback_but_never_replaces_a_live_one() {
        let mut t = empty_tray();
        let window = id(unsafe { GetDesktopWindow() });
        let note = Note { window, number: 3, guid: None, pid: pid(hwnd(window)), call: 0x8001, version: 4 };
        let mut change = Notice { what: NIM_MODIFY.0, window, number: 3, flags: NIF_TIP.0, tip: "Live".into(), ..Default::default() };
        t.take(&change, Reply::Is(1));
        t.restore(&note);
        assert_eq!(t.icons.len(), 1);
        assert_eq!((t.icons[0].call, t.icons[0].version, t.icons[0].icon.tip.as_str()), (0x8001, 4, "Live"));
        (change.flags, change.call) = (NIF_MESSAGE.0, 0x8002);
        t.take(&change, Reply::Is(1));
        t.restore(&note);
        assert_eq!(t.icons[0].call, 0x8002);
    }
    #[test]
    fn an_answer_to_our_question_is_welcome_as_often_as_we_asked() {
        let mut t = empty_tray();
        let window = id(unsafe { GetDesktopWindow() });
        let n = |what: NOTIFY_ICON_MESSAGE| Notice { what: what.0, window, number: 1, flags: NIF_MESSAGE.0, call: 9, ..Default::default() };
        // Unknown: it answers the announcement.
        assert!(t.expected(&n(NIM_ADD)));
        t.take(&n(NIM_ADD), Reply::Is(1));
        assert!(!t.expected(&n(NIM_ADD)), "nobody asked");
        t.take(&n(NIM_DELETE), Reply::Is(1));
        assert!(t.icons.is_empty() && t.stale);
        // Known from hearsay, or from a note.
        t.take(&n(NIM_MODIFY), Reply::Is(1));
        assert!(t.icons[0].bare && t.expected(&n(NIM_ADD)) && !t.expected(&n(NIM_ADD)));
        t.take(&n(NIM_ADD), Reply::Is(1));
        assert!(!t.icons[0].bare);
        t.icons.clear();
        t.restore(&Note { window, number: 1, guid: None, pid: 0, call: 5, version: 4 });
        assert_eq!((t.icons[0].call, t.icons[0].version, t.icons[0].bare), (5, 4, true));
    }
    #[test]
    fn a_known_folder_becomes_a_path() {
        let p = path(r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\explorer.exe").to_lowercase();
        assert!(p.ends_with(r":\windows\explorer.exe"), "{p}");
        assert_eq!(path(r"C:\{x}\a.exe"), r"C:\{x}\a.exe");
    }
    /// Any program may send anything here.
    #[test]
    fn a_message_about_an_icon_that_is_spoilt_is_read_within_what_arrived() {
        use crate::base::chaos::Dice;
        let good = message(1, 0xff);
        let mut d = Dice::new(19);
        let mut read_some = 0;
        for round in 0..20_000 {
            let b = if round % 8 == 0 { (0..d.under(1200)).map(|_| d.next() as u8).collect() } else { d.spoilt(&good) };
            if let Some(n) = read(&b) {
                read_some += 1;
                assert!(n.tip.encode_utf16().count() <= 128, "{n:?}");
            }
        }
        assert!(read_some > 1000, "{read_some}");
        // Cut at every length, also in the middle of a number or a letter.
        (0..=good.len()).for_each(|k| _ = read(&good[..k]));
        // The notes about icons that are written to a file are read back or passed over.
        for _ in 0..5000 {
            let line = d.words(&["0", "1", "ffffffff", "deadbeef", "g", "-1", "100000000000000000000000000000000", ""], 9);
            let _ = Note::read(&line);
        }
    }
}
