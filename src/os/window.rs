//! The windows of other programs.
use super::apps::remote;
use super::{earn_focus, hwnd, id, stem, text, Post, Screen};
use std::cell::{Cell, OnceCell};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{s, w, BOOL, HSTRING, PWSTR};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation, ProcessWow64Information, PROCESSINFOCLASS};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: isize,
    pub title: String,
    /// Path of the program. For apps from the Store that live in a frame (ApplicationFrameHost) the program inside it.
    pub exe: String,
    /// The app id the window or its process claims (AppUserModelID); empty if none.
    pub app: String,
    pub screen: isize,
    pub minimised: bool,
    pub maximised: bool,
}
/// Remembers what does not change about a window, because this is asked often.
#[derive(Default)]
pub struct Windows {
    /// In the order they appeared, also those on other desktops, so that they are back in their places after a visit there.
    known: Vec<Known>,
}
struct Known {
    id: isize,
    /// Handles are used again for other windows; the thread tells them apart.
    thread: u32,
    pid: u32,
    /// Start of its process.
    born: u64,
    exe: String,
    /// What the process claims; a window that claims something else has the last word.
    app: String,
    /// Only the frame around an app from the Store: `exe` is not the right one yet.
    frame: bool,
    seen: Instant,
}
/// Programs may say who they are a moment after their first window is there.
const YOUNG: Duration = Duration::from_secs(5);

impl Known {
    fn new(h: HWND, thread: u32, pid: u32) -> Known {
        let mut k = Known { id: id(h), thread, pid, born: 0, exe: String::new(), app: String::new(), frame: class(h) == "ApplicationFrameWindow", seen: Instant::now() };
        if let Some(p) = Process::open(pid) {
            (k.born, k.exe, k.app) = (p.born(), p.path(), p.app());
        }
        k
    }
    fn refresh(&mut self) {
        if self.frame {
            // The app is a child of its frame, unless it is still starting.
            let inner = unsafe { FindWindowExW(Some(hwnd(self.id)), None, w!("Windows.UI.Core.CoreWindow"), None) };
            let pid = inner.map_or(0, |h| whose(h).1);
            if pid != 0 && pid != self.pid {
                if let Some(p) = Process::open(pid) {
                    (self.exe, self.app, self.frame) = (p.path(), p.app(), false);
                }
            }
        } else if self.app.is_empty() && self.seen.elapsed() < YOUNG {
            self.app = Process::open(self.pid).map(|p| p.app()).unwrap_or_default();
        }
    }
    fn window(&self) -> Window {
        let h = hwnd(self.id);
        let own = claimed(h);
        Window {
            id: self.id,
            title: title(h),
            exe: self.exe.clone(),
            app: if own.is_empty() { self.app.clone() } else { own },
            screen: unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }.0 as isize,
            minimised: unsafe { IsIconic(h) }.as_bool(),
            maximised: unsafe { IsZoomed(h) }.as_bool(),
        }
    }
}
impl Windows {
    /// Those that belong on a taskbar, on the desktop that is shown, in the order they appeared: visible, not owned by another one
    /// unless they insist (WS_EX_APPWINDOW), no tool windows, not cloaked, not ours, with ITaskbarList exclusions as far as they can be
    /// known. Typically below 1 ms after the first call. Must never hang on a program that hangs: no SendMessage to others, titles by
    /// InternalGetWindowText or the like.
    pub fn list(&mut self) -> Vec<Window> {
        let shown = self.look();
        self.known.iter().filter(|k| shown.contains(&k.id)).map(Known::window).collect()
    }
    /// The same ones, the one in front first, then as they lie on each other. For Alt+Tab.
    pub fn stack(&mut self) -> Vec<Window> {
        let mut shown = self.look();
        // One that is always on top lies above the one that is used, and a dialog stands for its window.
        let front = lead(front());
        if let Some(at) = shown.iter().position(|s| *s == front) {
            shown[..=at].rotate_right(1);
        }
        shown.iter().filter_map(|s| self.known.iter().find(|k| k.id == *s)).map(Known::window).collect()
    }
    /// The shell says that `id` was hidden or is gone, also of many that never were among these: is it worth a new look? One
    /// that hangs may go under the name of the picture Windows shows in its place, so it is asked after the others too.
    pub fn went(&self, id: isize) -> bool {
        self.known.iter().any(|k| k.id == id || !exists(k.id))
    }
    /// What is known about one window, also one on another desktop.
    pub fn about(&self, id: isize) -> Window {
        // The picture Windows shows of one that hangs belongs to Windows; what is asked is who hangs.
        let id = if class_is_ghost(hwnd(id)) { super::id(twin(hwnd(id), false)) } else { id };
        if let Some(k) = self.known.iter().find(|k| k.id == id) {
            return k.window();
        }
        let (thread, pid) = whose(hwnd(id));
        let mut k = Known::new(hwnd(id), thread, pid);
        k.refresh();
        k.window()
    }
    /// Bring `known` up to date; gives the ones that can be seen on this desktop, from top to bottom.
    fn look(&mut self) -> Vec<isize> {
        let us = unsafe { GetCurrentProcessId() };
        let mut all: Vec<isize> = vec![];
        for h in every() {
            // A program that hangs is covered by a picture of its window, which belongs to Windows. It stays the same window for us.
            if !unsafe { IsWindowVisible(h) }.as_bool() {
                continue;
            }
            let h = if class_is_ghost(h) { twin(h, false) } else { h };
            // It may have gone since; then it belongs to nobody.
            let (thread, pid) = whose(h);
            if thread != 0 && pid != us && belongs(h) && !all.contains(&id(h)) {
                all.push(id(h));
            }
        }
        self.known.retain(|k| all.contains(&k.id) && whose(hwnd(k.id)) == (k.thread, k.pid));
        let mut new: Vec<Known> = vec![];
        for one in &all {
            if !self.known.iter().any(|k| k.id == *one) {
                let (thread, pid) = whose(hwnd(*one));
                if thread != 0 {
                    new.push(Known::new(hwnd(*one), thread, pid));
                }
            }
        }
        // For those that were there before us this comes closest, and it is the same after every start.
        new.sort_by_key(|k| (k.born, k.id));
        self.known.extend(new);
        all.retain(|one| !cloaked(hwnd(*one)));
        self.known.iter_mut().filter(|k| all.contains(&k.id)).for_each(Known::refresh);
        all
    }
}

/// Thread and process; zeros if it is gone.
pub(crate) fn whose(h: HWND) -> (u32, u32) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    (thread, pid)
}
/// The process that speaks for a window. Of an old console window Windows says that it belongs to the program that runs in it, but another
/// one shows it and tells what becomes of it.
pub(crate) fn speaker(h: HWND) -> u32 {
    let named = whose(h).1;
    if class(h) != "ConsoleWindowClass" {
        return named;
    }
    const HOST: PROCESSINFOCLASS = PROCESSINFOCLASS(49);
    let mut host = 0usize;
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, named) else { return named };
        let _ = NtQueryInformationProcess(p, HOST, &mut host as *mut _ as _, size_of::<usize>() as u32, std::ptr::null_mut());
        let _ = CloseHandle(p);
    }
    // The lowest two bits say something else.
    match host as u32 & !3 {
        0 => named,
        host => host,
    }
}
/// All windows, from top to bottom.
pub(crate) fn every() -> Vec<HWND> {
    unsafe extern "system" fn one(h: HWND, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
        TRUE
    }
    let mut all: Vec<HWND> = Vec::with_capacity(512);
    let _ = unsafe { EnumWindows(Some(one), LPARAM(&mut all as *mut _ as isize)) };
    all
}
pub(crate) fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    text(&b[..n.max(0) as usize])
}
fn title(h: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { InternalGetWindowText(h, &mut b) };
    text(&b[..n.max(0) as usize])
}
/// Would it have a button on the taskbar if it could be seen? This is how the one of Windows 11 decides, tried out one by one.
fn belongs(h: HWND) -> bool {
    let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32);
    let insists = ex.contains(WS_EX_APPWINDOW);
    if ex.contains(WS_EX_TOOLWINDOW) || (ex.contains(WS_EX_NOACTIVATE) && !insists) {
        return false;
    }
    // The taskbar marks a window whose program has asked it to leave it out (ITaskbarList::DeleteTab).
    unsafe { (insists || GetWindow(h, GW_OWNER).is_err()) && GetPropW(h, w!("ITaskList_Deleted")).is_invalid() }
}
/// On another desktop, or an app that sleeps.
pub(crate) fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    let known = unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as _, 4) };
    known.is_ok() && v != 0
}
/// The app id somebody has pinned to this very window.
fn claimed(h: HWND) -> String {
    let store: windows::core::Result<IPropertyStore> = unsafe { SHGetPropertyStoreForWindow(h) };
    store.and_then(|s| unsafe { s.GetValue(&PKEY_AppUserModel_ID) }).map(|v| if v.is_empty() { String::new() } else { v.to_string() }).unwrap_or_default()
}
fn class_is_ghost(h: HWND) -> bool {
    let mut b = [0u16; 8];
    unsafe { GetClassNameW(h, &mut b) == 5 && text(&b) == "Ghost" }
}
/// The window a ghost stands for, or the ghost of a window that hangs; the same one if there is none. User32 has always known this but
/// does not say so in its documentation, so it may be missing one day.
fn twin(h: HWND, ghost: bool) -> HWND {
    type Ask = unsafe extern "system" fn(HWND) -> HWND;
    static ASK: OnceLock<[Option<Ask>; 2]> = OnceLock::new();
    let ask = ASK.get_or_init(|| unsafe {
        let Ok(user) = GetModuleHandleW(w!("user32.dll")) else { return [None; 2] };
        [s!("HungWindowFromGhostWindow"), s!("GhostWindowFromHungWindow")].map(|n| GetProcAddress(user, n).map(|f| std::mem::transmute::<_, Ask>(f)))
    });
    let other = ask[ghost as usize].map(|f| unsafe { f(h) }).unwrap_or_default();
    if other.is_invalid() {
        h
    } else {
        other
    }
}

/// A process we may ask a few questions, closed again at the end.
struct Process(HANDLE);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
impl Process {
    fn open(pid: u32) -> Option<Process> {
        // Those of an administrator let nobody look inside, but still tell their name.
        let open = |how| unsafe { OpenProcess(how, false, pid) };
        open(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ).or_else(|_| open(PROCESS_QUERY_LIMITED_INFORMATION)).ok().map(Process)
    }
    fn path(&self) -> String {
        let mut b = vec![0u16; 1024];
        let mut n = b.len() as u32;
        let done = unsafe { QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) };
        done.map(|_| text(&b[..n as usize])).unwrap_or_default()
    }
    fn born(&self) -> u64 {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        let _ = unsafe { GetProcessTimes(self.0, a, b, c, d) };
        (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64
    }
    /// That of its package, or the one it has given itself.
    fn app(&self) -> String {
        let mut b = [0u16; 256];
        let mut n = b.len() as u32;
        if unsafe { GetApplicationUserModelId(self.0, &mut n, Some(PWSTR(b.as_mut_ptr()))) } == ERROR_SUCCESS {
            return text(&b);
        }
        self.explicit().unwrap_or_default()
    }
    /// SetCurrentProcessExplicitAppUserModelID puts the id where the title for the console is kept otherwise, and sets the flag that
    /// STARTUPINFO documents for it. Nobody passes it on, so we read it there, in programs of 64 and of 32 bits.
    fn explicit(&self) -> Option<String> {
        const TITLE_IS_ID: u32 = 0x1000;
        let ask = |what, to: *mut c_void, n| unsafe { NtQueryInformationProcess(self.0, what, to, n, std::ptr::null_mut()) }.is_ok();
        let mut small = 0usize;
        let small = if ask(ProcessWow64Information, &mut small as *mut _ as _, 8) { small } else { 0 };
        let (flags, len, at) = if small != 0 {
            let start = self.number::<4>(small + 0x10)?;
            (self.number::<4>(start + 0x68)?, self.number::<2>(start + 0x70)?, self.number::<4>(start + 0x74)?)
        } else {
            // PROCESS_BASIC_INFORMATION, of which the second is the address of the PEB.
            let mut basic = [0usize; 6];
            ask(ProcessBasicInformation, basic.as_mut_ptr() as _, 48).then_some(())?;
            let start = self.number::<8>(basic[1] + 0x20)?;
            (self.number::<4>(start + 0xa4)?, self.number::<2>(start + 0xb0)?, self.number::<8>(start + 0xb8)?)
        };
        // An app id has at most 128 letters.
        if flags as u32 & TITLE_IS_ID == 0 || len > 512 {
            return None;
        }
        let mut b = [0u16; 256];
        self.read(at, b.as_mut_ptr() as _, len & !1).then(|| text(&b[..len / 2]))
    }
    fn number<const N: usize>(&self, at: usize) -> Option<usize> {
        let mut b = [0u8; 8];
        self.read(at, b.as_mut_ptr(), N).then(|| usize::from_le_bytes(b))
    }
    fn read(&self, at: usize, to: *mut u8, n: usize) -> bool {
        unsafe { ReadProcessMemory(self.0, at as _, to as _, n, None) }.is_ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Another window has the keyboard.
    Front,
    /// Windows came, went, were minimised, cloaked or shown.
    List,
    /// This one was hidden or is gone, if it was ever one of those in the list: Windows says so of many that never were.
    Went(isize),
    Moved,
    /// Of the window in front.
    Title,
    /// This window asks for attention, as one does that flashes its button on the taskbar. Told every time it does.
    Flash(isize),
    /// The window in front types with another keyboard layout.
    Tongue,
    /// This minimised window is coming up again, whoever brought it. Told every time.
    Up(isize),
    /// A window has been moved or sized by hand and is let go. Nothing of the pointer is heard while that goes on.
    Dragged,
}
/// What the thread that watches knows. Its callbacks may come while another one is at work, so nothing here is ever borrowed.
struct Watch {
    post: Post<Change>,
    /// Ours, invisible, for the timers and the messages of the shell.
    own: HWND,
    last: [Cell<Option<Instant>>; 4],
    due: [Cell<bool>; 4],
    /// Where the front window was, and whether it was maximised.
    place: Cell<(isize, RECT, bool)>,
    /// The hook for the moves of the window in front, and its thread and process.
    moves: Cell<(HWINEVENTHOOK, (u32, u32))>,
    /// The last window in front that is not ours: its title stays in the bar while one of our panels has the keyboard.
    theirs: Cell<isize>,
}
thread_local!(static WATCH: OnceCell<Watch> = const { OnceCell::new() });
fn watching(then: impl FnOnce(&Watch)) {
    WATCH.with(|w| w.get().map(then));
}
/// How often each of them is worth reporting, in milliseconds: the first at once, those that follow within this time together.
const PACE: [u64; 4] = [0, 40, 100, 100];
/// Another timer than those of the four changes.
const SETTLED: usize = 9;
impl Watch {
    fn tell(&self, c: Change) {
        let k = match c {
            Change::Front => 0,
            Change::List => 1,
            Change::Moved => 2,
            Change::Title => 3,
            // Which window it is would be lost by waiting. Flashes do not come often, and the others cost next to nothing.
            Change::Flash(_) | Change::Went(_) | Change::Tongue | Change::Up(_) | Change::Dragged => return (self.post)(c),
        };
        let pace = Duration::from_millis(PACE[k]);
        let since = self.last[k].get().map_or(pace, |t| t.elapsed());
        if since >= pace {
            self.last[k].set(Some(Instant::now()));
            (self.post)(c);
        } else if !self.due[k].get() {
            let later = unsafe { SetTimer(Some(self.own), k + 1, (pace - since).as_millis() as u32 + 1, None) } != 0;
            self.due[k].set(later);
            // Too often is better than never.
            if !later {
                (self.post)(c);
            }
        }
    }
    fn timer(&self, which: usize) {
        let _ = unsafe { KillTimer(Some(self.own), which) };
        let c = match which {
            1 => Change::Front,
            3 => Change::Moved,
            4 => Change::Title,
            _ => Change::List,
        };
        if which != SETTLED {
            self.due[which - 1].set(false);
        }
        self.tell(c);
    }
    /// Hear about the moves of this window's thread only. Asking for those of all programs would wake us for every step of the mouse,
    /// because the pointer counts as something that moves.
    fn follow(&self, h: HWND) {
        let (thread, pid) = whose(h);
        let (old, before) = self.moves.get();
        // Zero would mean everybody.
        if thread == 0 || pid == 0 || (thread, pid) == before {
            return;
        }
        unsafe {
            let _ = UnhookWinEvent(old);
            let hook = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(event), pid, thread, QUIET);
            // One that could not be made is tried again next time.
            self.moves.set((hook, if hook.is_invalid() { (0, 0) } else { (thread, pid) }));
        }
    }
    fn moved(&self, h: HWND) {
        let mut r = RECT::default();
        let now = unsafe {
            if GetWindowRect(h, &mut r).is_err() {
                return;
            }
            (id(h), r, IsZoomed(h).as_bool())
        };
        if self.place.replace(now) != now {
            self.tell(Change::Moved);
        }
    }
    fn event(&self, what: u32, h: HWND) {
        match what {
            EVENT_SYSTEM_FOREGROUND => {
                self.theirs.set(id(h));
                self.follow(h);
                self.tell(Change::Front);
            }
            EVENT_SYSTEM_MOVESIZEEND => {
                self.tell(Change::Dragged);
                self.tell(Change::Moved);
            }
            EVENT_SYSTEM_MINIMIZESTART => self.tell(Change::List),
            EVENT_SYSTEM_MINIMIZEEND => {
                self.tell(Change::Up(id(h)));
                self.tell(Change::List);
            }
            _ if !top(h) => {}
            // Not its menus and tooltips. A film may play in a window that belongs to that of the player.
            EVENT_OBJECT_LOCATIONCHANGE if belongs(h) || h == unsafe { GetForegroundWindow() } => self.moved(h),
            EVENT_OBJECT_LOCATIONCHANGE => {}
            // One that is gone already cannot be asked what it was.
            _ if whose(h).0 != 0 && !belongs(h) => {}
            _ => {
                self.tell(Change::List);
                if matches!(what, EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED) {
                    self.came();
                }
            }
        }
    }
    fn came(&self) {
        // By then it has found its name, its app id and the program in its frame, of which nobody tells.
        unsafe { SetTimer(Some(self.own), SETTLED, 400, None) };
    }
}
const QUIET: u32 = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
/// Not a part of another window. True for one that is gone.
fn top(h: HWND) -> bool {
    let above = unsafe { GetAncestor(h, GA_PARENT) };
    above.is_invalid() || above == unsafe { GetDesktopWindow() }
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, what: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && !h.is_invalid() {
        watching(|w| w.event(what, h));
    }
}
unsafe extern "system" fn hear(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    /// HSHELL_WINDOWCREATED and HSHELL_WINDOWDESTROYED: one that belongs on a taskbar is shown, or is hidden or gone.
    const CAME: usize = 1;
    const WENT: usize = 2;
    /// HSHELL_REDRAW, HSHELL_WINDOWREPLACED and HSHELL_WINDOWREPLACING: a new title; a program hangs, or does so no more.
    const RETITLED: usize = 6;
    const REPLACED: [usize; 2] = [13, 14];
    /// HSHELL_FLASH: HSHELL_REDRAW with the high bit.
    const FLASHED: usize = 0x8006;
    /// HSHELL_LANGUAGE: another keyboard layout.
    const TONGUE: usize = 8;
    static SHELL: OnceLock<u32> = OnceLock::new();
    // Whoever closes all windows of a program means those that can be seen; without this one we would be deaf.
    if m == WM_CLOSE {
        return LRESULT(0);
    }
    if m == WM_TIMER {
        watching(|w| w.timer(wp.0));
        return LRESULT(0);
    }
    if m == *SHELL.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) }) {
        watching(|w| match wp.0 {
            CAME => {
                w.tell(Change::List);
                w.came();
            }
            WENT => w.tell(Change::Went(lp.0)),
            // Some programs write their progress into their title many times a second. Only the one in front is seen.
            RETITLED if [front(), w.theirs.get()].iter().any(|f| lp.0 == *f || lp.0 == lead(*f)) => w.tell(Change::Title),
            n if REPLACED.contains(&n) => w.tell(Change::List),
            FLASHED => w.tell(Change::Flash(lp.0)),
            TONGUE => w.tell(Change::Tongue),
            _ => {}
        });
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}
/// Report changes, from a thread with a message loop of its own (SetWinEventHook, out of context). A window that is dragged moves
/// hundreds of times a second: `Moved` is only worth reporting when a move ends, when the size changes by maximising or restoring, and
/// at most every 100 ms in between. Titles only for top-level windows. Events of our own process are skipped.
/// Of windows that are not in front only the end of a move by hand is heard, and that they come and go.
pub fn watch(post: Post<Change>) {
    super::spawn("windows", move || unsafe {
        let name = w!("Suave.Windows");
        let ours = GetModuleHandleW(None).unwrap_or_default().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), hInstance: ours, lpszClassName: name, ..Default::default() });
        // Not a message-only window: those do not hear the shell.
        let Ok(own) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, name, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(ours), None) else { return };
        let watch = Watch { post, own, last: Default::default(), due: Default::default(), place: Default::default(), moves: Default::default(), theirs: Cell::new(front()) };
        WATCH.with(|w| _ = w.set(watch));
        // Titles come from here: the event for them is sent for every control of every program. So do the windows that come and
        // go, for the same reason: the event for that is also sent for every caret that blinks and every tooltip.
        let told = RegisterShellHookWindow(own).as_bool();
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(from, to, None, Some(event), 0, 0, QUIET);
        }
        if !told {
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, None, Some(event), 0, 0, QUIET);
        }
        watching(|w| w.follow(GetForegroundWindow()));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    });
}

/// What stands in the title of a window right now.
pub fn caption(id: isize) -> String {
    title(hwnd(id))
}
/// The one with the keyboard, or 0.
pub fn front() -> isize {
    let h = unsafe { GetForegroundWindow() };
    id(if class_is_ghost(h) { twin(h, false) } else { h })
}
/// The desktop itself, which reaches over all screens.
pub fn desktop() -> isize {
    id(unsafe { GetShellWindow() })
}
/// Nothing at all, or the desktop: Windows may give that to any screen, whichever somebody is at.
pub fn nowhere(id: isize) -> bool {
    id == 0 || id == desktop() || matches!(class(hwnd(id)).as_str(), "Progman" | "WorkerW") && whose(hwnd(id)).1 == whose(unsafe { GetShellWindow() }).1
}
/// Can the keyboard go back to it without taking anybody to another desktop? `same`: the desktop is the one it was used on.
pub fn kept_here(id: isize, same: bool) -> bool {
    same && exists(id) && !cloaked(hwnd(id))
}
/// Does a window take what it is told, such as to be minimised? Those of an administrator take nothing from us.
pub fn takes_orders(id: isize) -> bool {
    super::place::reach(twin(hwnd(id), true))
}
/// Is it a window of a program with a frame, or one that fills a screen: something somebody works in, and not the desktop?
pub fn worked_in(id: isize) -> bool {
    crate::os::dress::framed(hwnd(id)) || fullscreen(id).is_some()
}
pub fn own(id: isize) -> bool {
    id != 0 && whose(hwnd(id)).1 == std::process::id()
}
/// The window a dialog belongs to, in the way the list knows it: the nearest one above it that has a place there, or itself.
pub fn lead(one: isize) -> isize {
    let mut h = hwnd(one);
    // Nobody has that many dialogs on top of each other.
    for _ in 0..32 {
        if belongs(h) {
            return id(h);
        }
        match unsafe { GetWindow(h, GW_OWNER) } {
            Ok(owner) => h = owner,
            Err(_) => break,
        }
    }
    one
}
/// Snapped to a side or a corner of its screen.
pub fn arranged(id: isize) -> bool {
    unsafe { IsWindowArranged(hwnd(id)) }.as_bool()
}
pub fn minimised(id: isize) -> bool {
    unsafe { IsIconic(twin(hwnd(id), true)) }.as_bool()
}
/// Where a minimised window will stand when it is back: what is seen of it, and all of it with the edge that nobody sees.
pub fn will_stand(id: isize) -> Option<(RECT, RECT)> {
    let h = hwnd(id);
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        if GetWindowPlacement(h, &mut p).is_err() || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return None;
        }
        let dpi = GetDpiForWindow(h);
        let sized = GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        let edge = if sized { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) - 1 } else { 0 };
        Some(stands(p.rcNormalPosition, p.flags.contains(WPF_RESTORETOMAXIMIZED), m.rcWork, m.rcMonitor, edge.max(0)))
    }
}
/// `normal`: where it stands when it is not maximised, counted from the corner of the room bars leave. `large`: it comes back maximised.
fn stands(normal: RECT, large: bool, work: RECT, monitor: RECT, edge: i32) -> (RECT, RECT) {
    let grown = |r: RECT, by: i32| RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by };
    if large {
        // Maximised, its frame is all out of sight, also the line that is seen of it otherwise.
        return (work, grown(work, if edge > 0 { edge + 1 } else { 0 }));
    }
    let (x, y) = (work.left - monitor.left, work.top - monitor.top);
    let all = RECT { left: normal.left + x, top: normal.top + y, right: normal.right + x, bottom: normal.bottom + y };
    (RECT { left: all.left + edge, right: all.right - edge, bottom: all.bottom - edge, ..all }, all)
}
pub fn exists(id: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(id))) }.as_bool()
}
/// Bring it to the front with the keyboard, out of the taskbar if it is minimised, together with its dialogs. Works although we do not
/// have the keyboard ourselves; without attaching to the input of another thread, which can hang both.
pub fn show(id: isize) {
    let h = twin(hwnd(id), true);
    unsafe {
        if IsIconic(h).as_bool() {
            // It does so itself; waiting for that could take as long as it likes.
            if !ShowWindowAsync(h, SW_RESTORE).as_bool() {
                // Programs of an administrator take no orders from us, but Windows itself may bring them back.
                SwitchToThisWindow(h, true);
            }
        }
    }
    focus(id);
}
/// Give it the keyboard, but leave it minimised if it is.
pub fn focus(id: isize) {
    if !exists(id) {
        return;
    }
    let h = twin(hwnd(id), true);
    unsafe {
        // A window with an open question cannot be used before that is answered.
        let last = GetLastActivePopup(h);
        let h = if !last.is_invalid() && IsWindowVisible(last).as_bool() { last } else { h };
        if !SetForegroundWindow(h).as_bool() || GetForegroundWindow() != h {
            earn_focus();
            let _ = SetForegroundWindow(h);
        }
    }
}
/// Whatever we start next may come to the front.
pub fn allow() {
    unsafe {
        if AllowSetForegroundWindow(ASFW_ANY).is_err() {
            earn_focus();
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
    }
}
/// What a click on one of its own buttons would send. False if it could not be clicked now.
fn press(h: HWND, what: u32) -> bool {
    unsafe { IsWindowEnabled(h).as_bool() && PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0)).is_ok() }
}
pub fn minimise(id: isize) {
    let h = twin(hwnd(id), true);
    // Asked this way a program can do what it does for its own button, such as leaving the taskbar for the tray.
    let button = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_MINIMIZEBOX.0 != 0;
    if !button || !press(h, SC_MINIMIZE) {
        let _ = unsafe { ShowWindowAsync(h, SW_MINIMIZE) };
    }
}
/// Ask it to close, as its own button would.
pub fn close(id: isize) {
    // The picture of a window that hangs offers to end the program.
    if !press(twin(hwnd(id), true), SC_CLOSE) && exists(id) {
        show(id);
    }
}

fn contains(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}
fn seen(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !cloaked(h) }
}
/// The screen it covers completely, if it does and is not just maximised or the desktop itself: games, films, presentations.
pub fn fullscreen(id: isize) -> Option<isize> {
    let h = hwnd(id);
    let (_, pid) = whose(h);
    if pid == 0 || !seen(h) {
        return None;
    }
    unsafe {
        let (_, shell) = whose(GetShellWindow());
        if pid == GetCurrentProcessId() || of_desktop(pid, shell, || class(h)) {
            return None;
        }
        let style = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let screen = MonitorFromWindow(h, MONITOR_DEFAULTTONULL);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !GetMonitorInfoW(screen, &mut i).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return None;
        }
        if style.contains(WS_CAPTION) {
            // The part below its title has to do it alone.
            let mut at = POINT::default();
            if GetClientRect(h, &mut r).is_err() || !ClientToScreen(h, &mut at).as_bool() {
                return None;
            }
            r = RECT { left: at.x, top: at.y, right: at.x + r.right, bottom: at.y + r.bottom };
        }
        is_film(style, ex, IsZoomed(h).as_bool(), &i.rcWork, &i.rcMonitor, &r).then_some(screen.0 as isize)
    }
}
/// Does this cover its screen as a film does? `seen`: the part below its title of one that has a title, else all of the window.
fn is_film(style: WINDOW_STYLE, ex: WINDOW_EX_STYLE, zoomed: bool, work: &RECT, monitor: &RECT, seen: &RECT) -> bool {
    // Clicks go through it: something that a program lays over the screen, such as the frame rate of a game.
    let over = ex.contains(WS_EX_TRANSPARENT);
    // Where nothing keeps room for itself, one that is maximised covers everything too, but keeps its frame.
    let framed = style.contains(WS_CAPTION) || style.contains(WS_THICKFRAME);
    !over && !(framed && zoomed && work == monitor) && contains(seen, monitor)
}
/// The desktop, the overview of all windows and the like come from Explorer; only its folders are windows like others.
fn of_desktop(pid: u32, shell: u32, class: impl FnOnce() -> String) -> bool {
    pid == shell && class() != "CabinetWClass"
}
/// Is any part of it within this box (left, top, right, bottom in pixels) of this screen? With the invisible border of Windows
/// 10 and 11 taken off. The box is counted like the places of windows, across all screens.
pub fn covers(id: isize, screen: &Screen, area: (i32, i32, i32, i32)) -> bool {
    let h = hwnd(id);
    let mut r = RECT::default();
    unsafe {
        // One that is maximised hangs over the edges of its screen by a few pixels, but nobody sees them on the next one.
        if !seen(h) || (IsZoomed(h).as_bool() && MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize != screen.id) {
            return false;
        }
        let known = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32);
        if known.is_err() && GetWindowRect(h, &mut r).is_err() {
            return false;
        }
    }
    let (left, top, right, bottom) = area;
    r.left.max(left) < r.right.min(right) && r.top.max(top) < r.bottom.min(bottom)
}
/// The name a program gives itself in its version information, or else its file name.
pub fn describe(exe: &str) -> String {
    // Whoever draws asks this, and a server that has gone since would hold them up.
    let known = if remote(exe) { None } else { version(exe) };
    known.unwrap_or_else(|| stem(exe))
}
fn version(exe: &str) -> Option<String> {
    let path = HSTRING::from(exe);
    // In the language of the user, where the program keeps its texts in files beside it.
    let how = FILE_VER_GET_LOCALISED;
    unsafe {
        let n = GetFileVersionInfoSizeExW(how, &path, &mut 0);
        // Rows of four bytes, because the texts inside begin at such places.
        let mut b = vec![0u32; (n as usize).div_ceil(4)];
        if n == 0 || GetFileVersionInfoExW(how, &path, None, n, b.as_mut_ptr() as _).is_err() {
            return None;
        }
        let ask = |what: &str| {
            let (mut at, mut n) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(b.as_ptr() as _, &HSTRING::from(what), &mut at, &mut n).as_bool();
            // A broken file may promise more than there is.
            let left = (b.as_ptr_range().end as usize).saturating_sub(at as usize);
            (found && !at.is_null() && n > 0).then_some((at, n as usize, left))
        };
        let mut tongues = vec![];
        if let Some((at, n, left)) = ask(r"\VarFileInfo\Translation") {
            tongues.extend(std::slice::from_raw_parts(at as *const [u16; 2], n.min(left) / 4));
        }
        // Many say one thing and do another; these are the usual ones.
        tongues.extend([[0x409, 1200], [0x409, 1252], [0x409, 0], [0, 1200]]);
        tongues.iter().find_map(|[a, b]| {
            let (at, n, left) = ask(&format!(r"\StringFileInfo\{a:04x}{b:04x}\FileDescription"))?;
            let name = text(std::slice::from_raw_parts(at as *const u16, n.min(left / 2)));
            let name = name.trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    #[test]
    fn a_list_is_quick_and_keeps_its_order() {
        let mut w = Windows::default();
        let first: Vec<isize> = w.list().iter().map(|w| w.id).collect();
        let mut second: Vec<isize> = vec![];
        // The best of a few: on a busy computer any one of them may have to wait for the processor.
        let quickest = (0..5).map(|_| {
            let begun = Instant::now();
            second = w.list().iter().map(|w| w.id).collect();
            begun.elapsed()
        });
        let quickest = quickest.min().unwrap_or(Duration::MAX);
        assert!(quickest < Duration::from_millis(50), "{quickest:?}");
        // Other programs may open and close windows in between, but those that stay keep their places.
        let a: Vec<_> = first.iter().filter(|i| second.contains(i)).collect();
        let b: Vec<_> = second.iter().filter(|i| first.contains(i)).collect();
        assert_eq!(a, b);
        assert!(w.stack().iter().all(|w| exists(w.id) && !w.exe.is_empty()));
    }
    #[test]
    fn nothing_is_said_about_a_window_that_is_not_there() {
        let screen = super::super::screens().into_iter().next();
        assert!(!exists(0) && fullscreen(0).is_none() && lead(0) == 0);
        assert!(screen.is_none_or(|s| !covers(0, &s, (0, 0, s.w, s.h))));
        (show(0), minimise(0), close(0));
    }
    #[test]
    fn the_ear_cannot_be_closed_from_outside() {
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap_or_default();
            hear(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            assert!(exists(id(h)));
            assert!(DestroyWindow(h).is_ok());
        }
    }
    #[test]
    fn what_covers_a_screen_as_a_film_does() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = r(1920, 0, 3840, 1080);
        let (barred, bare) = (r(1920, 40, 3840, 1080), screen);
        let game = WS_POPUP | WS_VISIBLE;
        let browser = WS_CAPTION | WS_THICKFRAME;
        let sized = WS_POPUP | WS_THICKFRAME;
        let plain = WINDOW_EX_STYLE(0);
        let (over, wider) = (r(1920, 0, 3840, 1080), r(1912, -8, 3848, 1088));
        let table = [
            ("a game without a border", game, plain, false, barred, over, true),
            ("also while it says it is maximised", game, plain, true, bare, over, true),
            ("a browser after F11, without its title", WS_VISIBLE, plain, false, barred, over, true),
            ("maximised below a bar, its part below the title", browser, plain, true, barred, r(1920, 63, 3840, 1080), false),
            ("maximised with no room kept, over the edges", browser, plain, true, bare, wider, false),
            ("maximised without a title but with a frame", sized, plain, true, bare, over, false),
            ("with a title, whose own part covers all", browser, plain, false, barred, over, true),
            ("laid over the screen, clicks go through", game, WS_EX_TRANSPARENT | WS_EX_LAYERED, false, barred, over, false),
            ("short of one side", game, plain, false, barred, r(1920, 0, 3839, 1080), false),
        ];
        for (what, style, ex, zoomed, work, seen, want) in table {
            assert_eq!(is_film(style, ex, zoomed, &work, &screen, &seen), want, "{what}");
        }
        assert!(of_desktop(4, 4, || "Progman".into()) && !of_desktop(4, 4, || "CabinetWClass".into()) && !of_desktop(5, 4, || panic!("not asked")));
    }
    #[test]
    fn the_desktop_is_not_a_film() {
        assert_eq!(fullscreen(id(unsafe { GetShellWindow() })), None);
    }
    #[test]
    fn programs_have_names() {
        assert_eq!(describe(r"C:\nowhere\some thing.exe"), "some thing");
        let begun = Instant::now();
        assert_eq!(describe(r"\\192.0.2.1\tools\far.exe"), "far");
        assert!(begun.elapsed() < Duration::from_secs(1));
        let windows = std::env::var("WINDIR").unwrap_or_default();
        assert!(!describe(&format!(r"{windows}\explorer.exe")).is_empty());
    }
    #[test]
    fn a_process_knows_its_app() {
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let us = Process::open(unsafe { GetCurrentProcessId() });
        let path = us.as_ref().map(|p| p.path()).unwrap_or_default();
        assert!(path.ends_with(".exe"), "{path}");
        assert!(unsafe { SetCurrentProcessExplicitAppUserModelID(w!("Suave.Test")) }.is_ok());
        assert_eq!(us.map(|p| p.app()).as_deref(), Some("Suave.Test"));
    }

    /// A window of our own that is never shown.
    fn quiet(style: WINDOW_STYLE) -> HWND {
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("A title"), style, 10, 20, 300, 200, None, None, None, None) }.unwrap()
    }
    /// What this thread knows while it watches, with what it has posted.
    fn watcher(own: HWND) -> (Watch, Arc<Mutex<Vec<Change>>>) {
        let said = Arc::new(Mutex::new(vec![]));
        let into = said.clone();
        let post: Post<Change> = Arc::new(move |c| into.lock().unwrap().push(c));
        (Watch { post, own, last: Default::default(), due: Default::default(), place: Default::default(), moves: Default::default(), theirs: Cell::new(0) }, said)
    }
    fn heard(said: &Mutex<Vec<Change>>) -> Vec<Change> {
        std::mem::take(&mut *said.lock().unwrap())
    }
    #[test]
    fn changes_that_come_fast_are_told_once_now_and_once_later() {
        let own = quiet(WS_POPUP);
        let (w, said) = watcher(own);
        let timer = |k: usize| unsafe { KillTimer(Some(own), k) }.is_ok();
        for (k, c) in [(1, Change::List), (2, Change::Moved), (3, Change::Title)] {
            // Far apart, so that what follows is within the pace whatever the computer is busy with.
            w.tell(c);
            w.last[k].set(Some(Instant::now() + Duration::from_secs(60)));
            w.tell(c);
            w.tell(c);
            assert_eq!(heard(&said), [c]);
            assert!(w.due[k].get() && timer(k + 1), "{c:?}");
            // When the time has come it is told.
            w.last[k].set(None);
            w.timer(k + 1);
            assert_eq!(heard(&said), [c]);
            assert!(!w.due[k].get());
        }
        // The front window is never held back, and nor is what names a window.
        for c in [Change::Front, Change::Front, Change::Flash(1), Change::Flash(1), Change::Went(2), Change::Tongue] {
            w.tell(c);
        }
        assert_eq!(heard(&said), [Change::Front, Change::Front, Change::Flash(1), Change::Flash(1), Change::Went(2), Change::Tongue]);
        // After a window has come there is another look.
        w.last[1].set(None);
        w.timer(SETTLED);
        assert_eq!(heard(&said), [Change::List]);
        let _ = unsafe { DestroyWindow(own) };
    }
    #[test]
    fn a_window_that_has_not_moved_is_not_said_to_have() {
        let (own, h) = (quiet(WS_POPUP), quiet(WS_POPUP));
        let (w, said) = watcher(own);
        let moved = || {
            w.last[2].set(None);
            w.moved(h);
            heard(&said)
        };
        assert_eq!((moved(), moved()), (vec![Change::Moved], vec![]));
        unsafe { SetWindowPos(h, None, 40, 50, 300, 200, SWP_NOZORDER | SWP_NOACTIVATE) }.unwrap();
        assert_eq!(moved(), [Change::Moved]);
        let _ = unsafe { DestroyWindow(h) };
        assert_eq!(moved(), []);
        let _ = unsafe { DestroyWindow(own) };
    }
    #[test]
    fn each_event_of_windows_is_the_change_it_stands_for() {
        let (own, h) = (quiet(WS_POPUP), quiet(WS_POPUP));
        let part = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_CHILD, 0, 0, 10, 10, Some(h), None, None, None) }.unwrap();
        let tool = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }.unwrap();
        let (w, said) = watcher(own);
        let event = |what, h| {
            w.last.iter().for_each(|l| l.set(None));
            w.event(what, h);
            (heard(&said), unsafe { KillTimer(Some(own), SETTLED) }.is_ok())
        };
        let told = |c| (vec![c], false);
        let nothing = (vec![], false);
        assert_eq!(event(EVENT_SYSTEM_MOVESIZEEND, h), (vec![Change::Dragged, Change::Moved], false));
        assert_eq!(event(EVENT_SYSTEM_MINIMIZESTART, h), told(Change::List));
        // Which one is coming up is said as well, and never held back.
        assert_eq!(event(EVENT_SYSTEM_MINIMIZEEND, h), (vec![Change::Up(id(h)), Change::List], false));
        assert_eq!(event(EVENT_OBJECT_LOCATIONCHANGE, h), told(Change::Moved));
        // One that has come is looked at again a moment later; one that goes is not.
        assert_eq!(event(EVENT_OBJECT_SHOW, h), (vec![Change::List], true));
        assert_eq!(event(EVENT_OBJECT_UNCLOAKED, h), (vec![Change::List], true));
        assert_eq!(event(EVENT_OBJECT_HIDE, h), told(Change::List));
        // Parts of a window and what has no place on a taskbar are nobody's business.
        for what in [EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE] {
            assert_eq!((event(what, part), event(what, tool)), (nothing.clone(), nothing.clone()), "{what}");
        }
        // One that is gone already may have been one.
        let _ = unsafe { DestroyWindow(tool) };
        assert_eq!(event(EVENT_OBJECT_HIDE, tool), told(Change::List));
        assert_eq!(event(EVENT_SYSTEM_FOREGROUND, h), told(Change::Front));
        assert_eq!(w.theirs.get(), id(h));
        // Its moves are listened for, those of nobody are not.
        let ears = w.moves.get();
        assert_eq!(ears.1, whose(h));
        w.follow(h);
        w.follow(HWND::default());
        assert_eq!((w.moves.get().0, w.moves.get().1), (ears.0, ears.1));
        let _ = unsafe { UnhookWinEvent(ears.0) };
        let _ = unsafe { (DestroyWindow(h), DestroyWindow(own)) };
    }
    #[test]
    fn what_the_shell_says_is_told_on() {
        // On a thread of its own, which is told only once what it is to watch with.
        std::thread::spawn(|| {
            let (own, h) = (quiet(WS_POPUP), quiet(WS_OVERLAPPEDWINDOW));
            let (w, said) = watcher(own);
            w.theirs.set(id(h));
            WATCH.with(|c| _ = c.set(w));
            let shell = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
            let send = |m: u32, what: usize, about: isize| {
                watching(|w| w.last.iter().for_each(|l| l.set(None)));
                unsafe { hear(own, m, WPARAM(what), LPARAM(about)) };
                heard(&said)
            };
            assert_eq!(send(shell, 1, id(h)), [Change::List]);
            assert_eq!(send(shell, 2, 77), [Change::Went(77)]);
            // Only the title of the one in front, or of the last one that was and is not ours.
            assert_eq!(send(shell, 6, id(h)), [Change::Title]);
            assert_eq!(send(shell, 6, 77), []);
            assert_eq!((send(shell, 13, 0), send(shell, 14, 0)), (vec![Change::List], vec![Change::List]));
            assert_eq!(send(shell, 0x8006, 77), [Change::Flash(77)]);
            assert_eq!(send(shell, 8, 0), [Change::Tongue]);
            assert_eq!(send(shell, 999, 0), []);
            assert_eq!(send(WM_TIMER, 4, 0), [Change::Title]);
            let _ = unsafe { (DestroyWindow(h), DestroyWindow(own)) };
        })
        .join()
        .unwrap();
    }
    #[test]
    fn a_window_of_our_own_is_known_by_what_it_says() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let h = quiet(WS_OVERLAPPEDWINDOW);
        let dialog = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, Some(h), None, None, None) }.unwrap();
        assert!(exists(id(h)) && own(id(h)) && !own(0));
        assert_eq!((caption(id(h)).as_str(), class(h).to_ascii_lowercase().as_str()), ("A title", "static"));
        // A dialog stands for its window.
        assert_eq!((lead(id(dialog)), lead(id(h))), (id(h), id(h)));
        let about = Windows::default().about(id(h));
        assert_eq!((about.id, about.title.as_str(), about.minimised, about.maximised), (id(h), "A title", false, false));
        assert!(about.exe.ends_with(".exe") && !Windows::default().went(0));
        assert_eq!(speaker(h), std::process::id());
        // Never shown, it is not a film and covers nothing.
        assert_eq!(fullscreen(id(h)), None);
        assert!(!worked_in(id(h)));
        let screen = super::super::screens().into_iter().next();
        assert!(screen.is_none_or(|s| !covers(id(h), &s, (-30_000, -30_000, 30_000, 30_000))));
        let _ = unsafe { (DestroyWindow(dialog), DestroyWindow(h)) };
        assert!(!exists(id(h)) && whose(h) == (0, 0));
    }
    #[test]
    fn the_desktop_is_no_place_on_a_screen_and_the_keyboard_stays_where_somebody_is() {
        let h = quiet(WS_OVERLAPPEDWINDOW);
        // A film stays behind on its screen when the click was on the desktop, whichever screen Windows says that is on.
        assert!(nowhere(0) && nowhere(desktop()) && !nowhere(id(h)));
        assert!(kept_here(id(h), true) && !kept_here(id(h), false) && !kept_here(0, true));
        assert!(takes_orders(id(h)));
        let _ = unsafe { DestroyWindow(h) };
        assert!(!kept_here(id(h), true) && !takes_orders(id(h)));
    }
    #[test]
    fn a_window_is_known_to_come_back_where_it_was_or_filling_the_room() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (monitor, work) = (r(1920, 0, 3840, 1080), r(1920, 48, 3840, 1080));
        let (seen, all) = stands(r(2013, 100, 2413, 400), false, work, monitor, 7);
        assert_eq!((all, seen), (r(2013, 148, 2413, 448), r(2020, 148, 2406, 441)));
        assert_eq!(stands(r(0, 0, 1, 1), true, work, monitor, 7), (work, r(1912, 40, 3848, 1088)));
        // One without a frame is all there is of it.
        assert_eq!(stands(r(2013, 100, 2413, 400), false, monitor, monitor, 0).0, r(2013, 100, 2413, 400));
        assert_eq!(will_stand(0), None);
    }
    #[test]
    fn a_window_is_asked_to_minimise_and_close_as_its_buttons_would() {
        let h = quiet(WS_OVERLAPPEDWINDOW);
        let asked = || {
            let mut m = MSG::default();
            let mut all = vec![];
            while unsafe { PeekMessageW(&mut m, Some(h), WM_SYSCOMMAND, WM_SYSCOMMAND, PM_REMOVE) }.as_bool() {
                all.push(m.wParam.0 as u32);
            }
            all
        };
        minimise(id(h));
        assert_eq!(asked(), [SC_MINIMIZE]);
        close(id(h));
        assert_eq!(asked(), [SC_CLOSE]);
        // One that takes no input now is not clicked.
        unsafe {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(h, false);
        }
        assert!(!press(h, SC_CLOSE));
        assert_eq!(asked(), []);
        let _ = unsafe { DestroyWindow(h) };
    }
}
