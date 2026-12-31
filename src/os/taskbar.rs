//! Taking the place of the taskbar of Windows, and giving it back. The program behind it, Explorer, keeps running: it draws the desktop
//! and opens folders. Only its bars are put away. Nothing of Windows is deleted or changed that cannot be put back.
//!
//! Three things are done to them. They are told to hide by themselves, as anybody can choose in the settings, because that is the only
//! way to make Explorer give their room to other windows. The windows are hidden, so that nothing is left at the edge. And they are made
//! fully transparent, because Explorer slides them out for half a second first, and shows them again whenever it sees a reason.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Mutex, PoisonError};
use std::thread::{sleep, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::{w, Owned, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The first argument of the process that watches over ours.
pub const GUARD: &str = "--guard";
/// The first argument of ours when the guard has started it: there is no need for a second guard.
pub const WATCHED: &str = "--watched";

const MAIN: PCWSTR = w!("Shell_TrayWnd");
const OTHER: PCWSTR = w!("Shell_SecondaryTrayWnd");
/// How long Explorer may take for an answer.
const PATIENCE: u32 = 1000;

// ---- What was there before -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Note {
    /// ABS_AUTOHIDE and the like, as Explorer had it before us.
    state: u32,
    /// It is being given back right now: whoever keeps the bars away has to stop.
    back: bool,
}
impl Note {
    fn place() -> PathBuf {
        super::home().join("taskbar")
    }
    fn read() -> Option<Note> {
        Note::find().ok().flatten()
    }
    /// An error is not the same as no note: whoever takes it for that would write down our own state as the one before us.
    fn find() -> std::io::Result<Option<Note>> {
        Note::find_at(&Note::place())
    }
    fn find_at(place: &Path) -> std::io::Result<Option<Note>> {
        let mut tries = 0;
        let s = loop {
            match std::fs::read(place) {
                Ok(b) => break String::from_utf8_lossy(&b).into_owned(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                // Somebody looks for viruses in it, or it is just being replaced.
                Err(_) if tries < 10 => sleep(Duration::from_millis(20)),
                Err(e) => return Err(e),
            }
            tries += 1;
        };
        let mut words = s.split_whitespace();
        // Should it be unreadable after a power cut, the bars were most likely as nearly everybody has them.
        let state = words.next().and_then(|w| w.parse().ok()).unwrap_or(ABS_ALWAYSONTOP);
        Ok(Some(Note { state, back: words.next() == Some("back") }))
    }
    /// In one step, so that there is never half a note.
    fn write(self) -> std::io::Result<()> {
        self.write_at(&Note::place())
    }
    fn write_at(self, place: &Path) -> std::io::Result<()> {
        let new = place.with_extension("new");
        place.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(&new, format!("{}{}\n", self.state, if self.back { " back" } else { "" }))?;
        std::fs::rename(new, place)
    }
}

// ---- The bars of Explorer --------------------------------------------------------------------------------------------------

/// Other programs have windows of these classes too, ours among them: only Explorer's count.
fn explorers(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    program(pid).is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe")))
}
/// The file a process was started from.
pub(crate) fn program(pid: u32) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut n = path.len() as u32;
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).ok()?;
    }
    Some(super::text(&path[..n as usize]).into())
}
fn of_class(class: PCWSTR) -> Vec<HWND> {
    let (mut all, mut last) = (vec![], None);
    // They may change places while we count; nobody has this many screens.
    while let (Ok(h), true) = (unsafe { FindWindowExW(None, last, class, None) }, all.len() < 32) {
        all.push(h);
        last = Some(h);
    }
    all.retain(|h| explorers(*h));
    all
}
fn main_bar() -> Option<HWND> {
    of_class(MAIN).first().copied()
}
/// The main one first, which speaks for all of them. Without it there are none yet, or no longer.
fn bars() -> Vec<HWND> {
    let mut all = of_class(MAIN);
    if !all.is_empty() {
        all.extend(of_class(OTHER));
    }
    all
}

/// What SHAppBarMessage sends to the taskbar. We send it ourselves, because that function waits forever for an Explorer that hangs,
/// and because it asks the first window of the class, which is not Explorer's once we collect the icons of other programs.
#[repr(C)]
#[derive(Default)]
struct Ask {
    size: u32,
    window: u32,
    callback: u32,
    edge: u32,
    rect: [i32; 4],
    state: i64,
    message: u32,
    memory: u32,
    process: u32,
    pad: u32,
}
fn ask(bar: HWND, message: u32, state: u32) -> Option<usize> {
    // `size` is that of the part up to `state`.
    let data = Ask { size: 40, state: state as i64, message, process: std::process::id(), ..Default::default() };
    let copy = COPYDATASTRUCT { dwData: 0, cbData: size_of::<Ask>() as u32, lpData: &data as *const _ as _ };
    let mut answer = 0;
    let done = unsafe { SendMessageTimeoutW(bar, WM_COPYDATA, WPARAM(0), LPARAM(&copy as *const _ as isize), SMTO_ABORTIFHUNG, PATIENCE, Some(&mut answer)) };
    (done.0 != 0).then_some(answer)
}
/// The state Explorer begins with the next time, for when there is no Explorer to tell.
fn leave_word(state: u32) {
    use super::reg::{bytes, set_bytes, Root};
    const PLACE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3";
    if let Some(mut b) = bytes(Root::User, PLACE, "Settings") {
        if tell_hiding(&mut b, state) {
            let _ = set_bytes(PLACE, "Settings", &b);
        }
    }
}
/// Into what Explorer keeps of its bars. False if that is too short to hold it.
fn tell_hiding(kept: &mut [u8], state: u32) -> bool {
    kept.get_mut(8).map(|flags| *flags = *flags & !1 | (state & ABS_AUTOHIDE) as u8).is_some()
}
/// By which we know a bar that we have made transparent ourselves. Goes with the window.
const GLASS: PCWSTR = w!("Suave.Glass");

/// Changing the style of a window waits for it, without end if it hangs.
fn awake(bar: HWND) -> bool {
    unsafe { SendMessageTimeoutW(bar, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, PATIENCE, None) }.0 != 0
}
fn vanish(bar: HWND) {
    unsafe {
        let looks = GetWindowLongPtrW(bar, GWL_EXSTYLE);
        // Another program may have done something of the kind; that is not ours to undo.
        if looks & WS_EX_LAYERED.0 as isize == 0 && awake(bar) && SetPropW(bar, GLASS, Some(HANDLE(1 as _))).is_ok() {
            SetWindowLongPtrW(bar, GWL_EXSTYLE, looks | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(bar, COLORREF(0), 0, LWA_ALPHA);
        }
    }
}
/// False if it still is as we made it.
fn appear(bar: HWND) -> bool {
    unsafe {
        if GetPropW(bar, GLASS).is_invalid() {
            return true;
        }
        if !awake(bar) {
            return false;
        }
        // Said once more before the style goes: without it, it might stay invisible until it is drawn again.
        let _ = SetLayeredWindowAttributes(bar, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongPtrW(bar, GWL_EXSTYLE, GetWindowLongPtrW(bar, GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as isize));
        // The mark goes last: while it is there, somebody can still find what is left to do.
        GetWindowLongPtrW(bar, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize == 0 && RemovePropW(bar, GLASS).is_ok()
    }
}
/// What is to be written down before the bars are put away, if anything. Err: they are not to be put away, as another process of ours
/// is giving them back.
fn to_write(note: Option<Note>, begun: bool, now: u32) -> Result<Option<Note>, ()> {
    match note {
        Some(n) if !n.back => Ok(None),
        _ if begun => Err(()),
        _ => Ok(Some(Note { state: note.map_or(now, |n| n.state), back: false })),
    }
}
/// None when Explorer does not answer or has no bar yet. `begun`: has it been written down that they are away?
fn put_away(begun: &mut bool) -> Option<()> {
    let bar = main_bar()?;
    let now = ask(bar, ABM_GETSTATE, 0)? as u32;
    let note = Note::find().ok()?;
    // What cannot be written down cannot be put back. And if it was us who wrote it, another process gives them back right now.
    let Ok(new) = to_write(note, *begun, now) else { return Some(()) };
    if new.is_some_and(|n| n.write().is_err()) {
        return Some(());
    }
    *begun = true;
    let all = bars();
    all.iter().for_each(|b| vanish(*b));
    if now & ABS_AUTOHIDE == 0 {
        ask(bar, ABM_SETSTATE, now | ABS_AUTOHIDE)?;
    }
    for b in all {
        let _ = unsafe { ShowWindowAsync(b, SW_HIDE) };
    }
    Some(())
}

// ---- Keeping them away -----------------------------------------------------------------------------------------------------

struct Watch {
    id: u32,
    thread: JoinHandle<()>,
}
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
/// The one timer there is: look again soon.
const SOON: usize = 1;
/// The number of "TaskbarCreated", which Explorer sends to every window when it has made its bars.
static REBORN: AtomicU32 = AtomicU32::new(0);

fn soon(h: HWND, ms: u32) {
    unsafe { SetTimer(Some(h), SOON, ms, None) };
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // A new work area is what is left of somebody turning the hiding off again in the settings. This is sent to every
        // window while Explorer waits, so nothing is done about it right here.
        WM_SETTINGCHANGE if w.0 as u32 == SPI_SETWORKAREA.0 => soon(h, 100),
        WM_DISPLAYCHANGE => soon(h, 300),
        // Whoever closes all windows of a program means those that can be seen. Without this one the taskbar would come back with the next Explorer.
        WM_CLOSE => {}
        _ if m != 0 && m == REBORN.load(Relaxed) => soon(h, 0),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
/// Explorer has shown something on the thread of its bars.
unsafe extern "system" fn shown(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || h.is_invalid() {
        return;
    }
    let mut name = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
    let is = |class: PCWSTR| unsafe { class.as_wide() } == &name[..n];
    if (is(MAIN) || is(OTHER)) && Note::read().is_some_and(|n| !n.back) {
        let _ = unsafe { ShowWindowAsync(h, SW_HIDE) };
        // It may be the new one of a screen that was just plugged in.
        vanish(h);
    }
}
/// Listens to the thread the bars live on, and to nothing else of Explorer, which shows a lot of things all day.
#[derive(Default)]
struct Ear {
    hook: HWINEVENTHOOK,
    bar: HWND,
}
impl Ear {
    /// To the bar there is now. A new Explorer has a new one.
    fn turn(&mut self) {
        let bar = main_bar().unwrap_or_default();
        if bar != self.bar {
            *self = Ear { bar, ..Default::default() };
            if !bar.is_invalid() {
                let mut pid = 0;
                let thread = unsafe { GetWindowThreadProcessId(bar, Some(&mut pid)) };
                // With a zero for either it would listen to everybody.
                if pid != 0 && thread != 0 {
                    self.hook = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(shown), pid, thread, WINEVENT_OUTOFCONTEXT) };
                }
            }
        }
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            let _ = unsafe { UnhookWinEvent(self.hook) };
        }
    }
}
fn keep_away(ready: mpsc::Sender<u32>) {
    let mut m = MSG::default();
    unsafe {
        // Only now can we be sent messages.
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
    }
    // A window of its own and not one that only takes messages: Explorer's "TaskbarCreated" goes to all others only.
    let class = w!("Suave.Taskbar");
    REBORN.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Relaxed);
    let made = unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, ..Default::default() };
        RegisterClassW(&c);
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None)
    };
    let Ok(h) = made else { return };
    let mut ear = Ear::default();
    let (mut look, mut begun) = (true, false);
    loop {
        if std::mem::take(&mut look) {
            // The ear first, so that nothing is missed in between.
            ear.turn();
            if put_away(&mut begun).is_none() {
                // Explorer tells us when it has made its bars, but not when it has found its breath again.
                soon(h, 2000);
            }
        }
        if unsafe { GetMessageW(&mut m, None, 0, 0) }.0 <= 0 {
            break;
        }
        if m.message == WM_TIMER && m.hwnd == h {
            let _ = unsafe { KillTimer(Some(h), SOON) };
            look = true;
        } else {
            unsafe { DispatchMessageW(&m) };
        }
    }
    drop(ear);
    let _ = unsafe { DestroyWindow(h) };
}

/// Put away every taskbar of Explorer on all screens, so that they neither show, nor react to the pointer at the edge, nor keep room
/// for themselves, and make sure they stay away: Explorer brings them back when it restarts, when a program flashes, when a
/// screen is plugged in. Whatever state is changed is first written down under `os::home()`; if there is something written down
/// already, that is the original state and stays.
///
/// Returns at once; Explorer is told by a thread that also stays to watch.
pub fn hide() {
    let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    if watch.is_some() {
        return;
    }
    let (ready, id) = mpsc::channel();
    let Ok(thread) = std::thread::Builder::new().name("taskbar".into()).stack_size(128 << 10).spawn(move || keep_away(ready)) else { return };
    // Comes within microseconds.
    *watch = id.recv().ok().map(|id| Watch { id, thread });
}
/// How long to wait for a new Explorer to make its bars, and for one that is busy to listen.
const REBIRTH: Duration = Duration::from_secs(3);
const BUSY: Duration = Duration::from_secs(12);

/// Exactly as it was before `hide`, from what was written down, whoever wrote it. Safe to call twice, without Explorer running, or
/// when nothing was hidden. False if Explorer did not answer for so long that something is left to be done: what was written down
/// stays then, and calling this again goes on with it.
pub fn restore() -> bool {
    let watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(w) = watch {
        let _ = unsafe { PostThreadMessageW(w.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        let _ = w.thread.join();
    }
    restore_from(&Note::place(), bars, leave_word, REBIRTH, BUSY)
}
/// `restore` from what is written down at `place`.
fn restore_from(place: &Path, bars: impl Fn() -> Vec<HWND>, leave_word: impl FnOnce(u32), rebirth: Duration, busy: Duration) -> bool {
    let Ok(note) = Note::find_at(place) else { return false };
    if let Some(n) = note {
        // Stays until all is done, but tells another process of ours not to hide them again.
        let _ = Note { back: true, ..n }.write_at(place);
    }
    let done = insist(bars, note.map(|n| n.state), rebirth, busy);
    if let Some(n) = note {
        if done != Some(true) {
            leave_word(n.state);
        }
        if done != Some(false) {
            let _ = std::fs::remove_file(place);
        }
    }
    done != Some(false)
}
/// Give the bars back until they have taken it. None if there are none: those of the next Explorer know nothing of us.
fn insist(bars: impl Fn() -> Vec<HWND>, state: Option<u32>, rebirth: Duration, busy: Duration) -> Option<bool> {
    let begun = Instant::now();
    loop {
        let all = bars();
        if !all.is_empty() && give_back(&all, state) {
            return Some(true);
        }
        let most = if !all.is_empty() {
            busy
        } else if state.is_some() {
            // It may just be starting anew, and would come up with the state it had.
            rebirth
        } else {
            Duration::ZERO
        };
        if begun.elapsed() >= most {
            return (!all.is_empty()).then_some(false);
        }
        sleep(Duration::from_millis(100));
    }
}
/// `state`: how they hid by themselves before us, if we know that we changed it.
fn give_back(bars: &[HWND], state: Option<u32>) -> bool {
    let hides = |s: usize| s as u32 & ABS_AUTOHIDE;
    // The state first: they come back in their place and do not slide there. The answer to setting it means nothing.
    let mut done = state.is_none_or(|s| ask(bars[0], ABM_SETSTATE, s).and_then(|_| ask(bars[0], ABM_GETSTATE, 0)).is_some_and(|now| hides(now) == hides(s as usize)));
    for b in bars {
        if state.is_some() || unsafe { !GetPropW(*b, GLASS).is_invalid() } {
            let _ = unsafe { ShowWindowAsync(*b, SW_SHOWNA) };
        }
        done &= appear(*b);
    }
    done
}
/// Are they put away, by whichever process?
pub fn hidden() -> bool {
    // Ours may not have written it down yet.
    WATCH.lock().unwrap_or_else(PoisonError::into_inner).is_some() || Note::read().is_some_and(|n| !n.back)
}
/// Does a bar of Explorer still hold room for itself on this screen? Seen from where it lies, without asking Explorer, who may be busy.
pub fn in_the_way(room: (i32, i32, i32, i32)) -> bool {
    main_bar().is_some_and(|bar| beside(place_of(bar).0, room))
}
/// Does it lie outside the room, so that the room ends before it? One that hides by itself reaches into the room, if only by two pixels.
fn beside(at: RECT, room: (i32, i32, i32, i32)) -> bool {
    let (l, t, r, b) = (room.0, room.1, room.0 + room.2, room.1 + room.3);
    at.left >= r || at.right <= l || at.top >= b || at.bottom <= t
}
/// Wait until Explorer has done what it was told, at most this long.
pub fn settle(most: Duration) {
    let (until, away) = (Instant::now() + most, hidden());
    let mut before = vec![];
    while Instant::now() < until {
        let bars = bars();
        let Some(bar) = bars.first() else { return };
        // Of somebody who had them hide by themselves already, they may be anywhere once they are back.
        let anywhere = !away && ask(*bar, ABM_GETSTATE, 0).is_some_and(|s| s as u32 & ABS_AUTOHIDE != 0);
        // It moves the bars and gives their room away a little later, and says so nowhere: wait until nothing moves any more.
        let mut now: Vec<_> = super::screens().iter().filter_map(|s| super::room(s.id)).collect();
        let there = bars.iter().all(|b| {
            let (at, screen) = place_of(*b);
            now.push((at.left, at.top, at.right, at.bottom));
            (anywhere || tucked(at, screen) == away) && unsafe { IsWindowVisible(*b) }.as_bool() != away
        });
        if std::mem::replace(&mut before, now) == before && there {
            return;
        }
        sleep(Duration::from_millis(30));
    }
}
/// No more of it on the screen than one that hides by itself leaves at the edge: two pixels, or a few more on a fine screen.
fn tucked(at: RECT, screen: RECT) -> bool {
    let (w, h) = (at.right.min(screen.right) - at.left.max(screen.left), at.bottom.min(screen.bottom) - at.top.max(screen.top));
    w.min(h) <= 4
}
/// Where a bar is, and its screen.
fn place_of(bar: HWND) -> (RECT, RECT) {
    let mut at = RECT::default();
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetWindowRect(bar, &mut at);
        let _ = GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), &mut screen);
    }
    (at, screen.rcMonitor)
}

// ---- The guard -------------------------------------------------------------------------------------------------------------

/// Start a program without handing any of our handles on: a console that waits for the end of our output would otherwise wait for
/// the end of that program. It does not die with whatever job we are in either, if we are allowed to say so.
pub(crate) fn start(exe: &Path, args: &str) -> Option<Owned<HANDLE>> {
    start_or(exe, args).ok()
}
/// The same, with the number by which Windows says why it could not be made.
pub(crate) fn start_or(exe: &Path, args: &str) -> Result<Owned<HANDLE>, i32> {
    let line = format!("\"{}\" {args}", exe.display());
    // Not our folder, which would be in use for as long as it runs.
    let folder = std::env::var_os("USERPROFILE").map(|p| HSTRING::from(p.as_os_str()));
    let folder = folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    let mut why = 0;
    for how in [CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW] {
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let looks = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut new = PROCESS_INFORMATION::default();
        unsafe {
            match CreateProcessW(&HSTRING::from(exe), Some(PWSTR(line.as_mut_ptr())), None, None, false, how, None, folder, &looks, &mut new) {
                Ok(()) => {
                    let _ = CloseHandle(new.hThread);
                    return Ok(Owned::new(new.hProcess));
                }
                // As Windows counts its errors, without what makes a result of them.
                Err(e) => why = e.code().0 & 0xFFFF,
            }
        }
    }
    Err(why)
}
/// By which the guard of this program knows that it is meant to end. The same for every process that was started from that file,
/// so that the installer can say it too.
fn farewell(exe: &Path) -> HSTRING {
    // FNV-1a: has to be the same in every version of ours.
    let hash = exe.to_string_lossy().to_lowercase().bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    HSTRING::from(format!("Local\\Suave.goodbye.{hash:016x}"))
}
/// Tell the guard of the program in this file to go.
pub(crate) fn dismiss(exe: &Path) {
    unsafe {
        // Never closed, and made if there is none: a guard that is only just being started would find a new one otherwise, which says nothing.
        if let Ok(e) = CreateEventW(None, true, true, &farewell(exe)) {
            let _ = SetEvent(e);
        }
    }
}
/// Kept open so that the guard and the installer find it.
static BYE: AtomicIsize = AtomicIsize::new(0);

/// With this a copy ends that was started by the guard and found another one running.
pub const SURPLUS: i32 = 77;
/// With this one that is to be started once more, because somebody has asked for it.
pub const AGAIN: i32 = 78;
/// With this one that the end of the session has ended, or an installer that wants its file. It comes back, if there is still somebody to
/// come back to: another program may have called the end of the session off.
pub const OVER: i32 = 79;
/// What Windows itself says for those it ends then.
const ENDED_BY_WINDOWS: u32 = 0x4001_0004;
/// And with this one that could not start.
pub const FAILED: i32 = 3;
/// The first word of a copy that only starts another one and ends, with the number of that one. So neither of the two belongs to the other, and
/// whoever ends one "with everything it has started" ends only that one.
pub const APART: &str = "--apart";
/// Start with as little as possible: something of what was chosen may be why it has fallen.
pub const CAREFUL: &str = "--careful";
/// It has fallen by itself, and was not ended by somebody.
pub const FELL: &str = "--fell";

/// Start this program, belonging to nobody. The one in between gives us its own hold on the new one: found by its number, it could have
/// ended already, and nobody could say with what.
fn start_apart(exe: &Path, args: &str) -> Option<Owned<HANDLE>> {
    let between = start(exe, &format!("{APART} {} {args}", std::process::id()))?;
    let mut new = 0;
    unsafe {
        let done = WaitForSingleObject(*between, 10_000) == WAIT_OBJECT_0 && GetExitCodeProcess(*between, &mut new).is_ok();
        // One that has fallen itself ends with a number as well, which is no hold on anything.
        let hold = HANDLE(new as usize as _);
        (done && new != 0 && GetProcessId(hold) != 0).then(|| Owned::new(hold))
    }
}
/// The arguments as one line again: all but switches in quotes, for the spaces in them.
fn quoted(args: &[String]) -> String {
    args.iter().map(|a| if a.starts_with("--") { a.clone() } else { format!("\"{a}\"") }).collect::<Vec<_>>().join(" ")
}
/// What the copy in between does. Says with what to end: the hold on the new one, as whoever asked for it has it. These numbers are small.
pub fn apart(args: &[String]) -> i32 {
    let (Ok(exe), Some((who, args))) = (std::env::current_exe(), args.split_first()) else { return 0 };
    let line = quoted(args);
    let mut theirs = HANDLE::default();
    unsafe {
        let Some(who) = who.parse().ok().and_then(|p| OpenProcess(PROCESS_DUP_HANDLE, false, p).ok()) else { return 0 };
        let who = Owned::new(who);
        let Some(new) = start(&exe, &line) else { return 0 };
        let _ = DuplicateHandle(GetCurrentProcess(), *new, *who, &mut theirs, 0, false, DUPLICATE_SAME_ACCESS);
    }
    theirs.0 as usize as i32
}
/// Held by the guard for as long as it lives. When that is let go, by whatever end it has come to, somebody else gets it, and knows.
fn guarded(exe: &Path) -> Option<Owned<HANDLE>> {
    let name = HSTRING::from(farewell(exe).to_string().replace("goodbye", "guard"));
    unsafe { CreateMutexW(None, false, &name).ok().map(|h| Owned::new(h)) }
}
fn got(w: WAIT_EVENT, n: u32) -> bool {
    w.0 == WAIT_OBJECT_0.0 + n || w.0 == WAIT_ABANDONED_0.0 + n
}

/// See to it that there is a guard for our process, for as long as we live: a copy of this program that only sleeps and waits for us (below
/// 1 MB of private memory). If we end without having said goodbye, it starts us again at once; and if it ends, we start it again.
pub fn watch_over() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(bye) = (unsafe { CreateEventW(None, true, false, &farewell(&exe)) }) else { return };
    // One before us may just be on its way out.
    let _ = unsafe { ResetEvent(bye) };
    if BYE.swap(bye.0 as isize, Relaxed) != 0 {
        return;
    }
    let bye = bye.0 as isize;
    let _ = std::thread::Builder::new().name("guard".into()).stack_size(128 << 10).spawn(move || keep_guard(&exe, HANDLE(bye as _)));
}
/// Held while a guard is being started, until it has what tells it of our goodbye.
static STARTING: Mutex<()> = Mutex::new(());
static GUARDED: AtomicBool = AtomicBool::new(false);
/// We could not start and are about to end. Not before there is somebody who tries again.
pub fn wait_for_guard() {
    let watched = std::env::args().any(|a| a == WATCHED);
    let _ = watched
        || (0..100).any(|_| {
            GUARDED.load(Relaxed) || {
                sleep(Duration::from_millis(50));
                false
            }
        });
}
fn keep_guard(exe: &Path, bye: HANDLE) {
    let Some(post) = guarded(exe) else { return };
    let ours = |a: &String| ![WATCHED, CAREFUL, FELL, "--restart"].contains(&a.as_str());
    let args: String = std::env::args().skip(1).filter(ours).map(|a| format!(" \"{a}\"")).collect();
    let mut missed = 0;
    loop {
        // Asleep until one of the two happens.
        if !got(unsafe { WaitForMultipleObjects(&[bye, *post], false, INFINITE) }, 1) {
            return;
        }
        // It is ours now, so there is no guard. Let go of again for the next one.
        let _ = unsafe { ReleaseMutex(*post) };
        if unsafe { WaitForSingleObject(bye, 0) } == WAIT_OBJECT_0 {
            return;
        }
        let turn = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
        if unsafe { WaitForSingleObject(bye, 0) } == WAIT_OBJECT_0 {
            return;
        }
        if let Some(guard) = start_apart(exe, &format!("{GUARD} {}{args}", std::process::id())) {
            // Should we end before it has opened its eyes, these two are still there to be found.
            for handle in [bye, unsafe { GetCurrentProcess() }] {
                let mut theirs = HANDLE::default();
                let _ = unsafe { DuplicateHandle(GetCurrentProcess(), handle, *guard, &mut theirs, 0, false, DUPLICATE_SAME_ACCESS) };
            }
        }
        drop(turn);
        // Until it has it, or had it and was ended again already. One that cannot be started is tried again, and not all the time.
        let there = (0..100).any(|_| {
            sleep(Duration::from_millis(30));
            let post = (*post, unsafe { WaitForSingleObject(*post, 0) });
            if got(post.1, 0) {
                let _ = unsafe { ReleaseMutex(post.0) };
            }
            post.1 != WAIT_OBJECT_0
        });
        GUARDED.fetch_or(there, Relaxed);
        missed = if there { 0 } else { missed + 1 };
        if missed > 0 {
            // Woken by a goodbye, which is seen above.
            unsafe { WaitForSingleObject(bye, 10_000 * missed.min(30)) };
        }
    }
}
/// We mean to end; the guard goes too, and does nothing. Without a guard of ours nothing happens: another copy may have one.
pub fn goodbye() {
    let _turn = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    let bye = HANDLE(BYE.load(Relaxed) as _);
    if !bye.is_invalid() {
        let _ = unsafe { SetEvent(bye) };
    }
}
/// Is this the copy that is the shell here, and stays whatever happens? One that is only tried out can be ended, and gives everything back.
fn stands() -> bool {
    #[cfg(feature = "tour")]
    if std::env::args().any(|a| a == "--stand-in") {
        return std::env::var_os("SUAVE_LOOSE").is_none();
    }
    crate::setup::installed()
}
/// One that is only tried out and does not come back: Windows gets back what is its own.
fn give_up() {
    #[cfg(feature = "tour")]
    if let Some(file) = std::env::args().skip_while(|a| a != "--stand-in").nth(1) {
        let _ = std::fs::OpenOptions::new().append(true).open(file).and_then(|mut f| std::io::Write::write_all(&mut f, b"gave back\n"));
        return;
    }
    let _ = (0..5).any(|_| crate::setup::give_back().is_ok());
    super::night::put_back();
}
/// The copy that runs, if it is another program than ours: a newer build, or one somebody has downloaded to look at.
fn stranger(exe: &Path) -> Option<Owned<HANDLE>> {
    let ears = (0..40).find_map(|_| {
        crate::win::other().or_else(|| {
            sleep(Duration::from_millis(50));
            None
        })
    })?;
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(ears as _), Some(&mut pid)) };
    if program(pid).is_none_or(|p| p.to_string_lossy().eq_ignore_ascii_case(&exe.to_string_lossy())) {
        return None;
    }
    unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(|h| Owned::new(h)) }
}
/// How it is started again.
#[derive(PartialEq, Debug)]
struct Next {
    after: Duration,
    careful: bool,
    fell: bool,
    /// Not even that helps: the person is asked.
    ask: bool,
}
/// It has ended with this. `falls`: when it fell before, in milliseconds.
fn next(code: u32, falls: &mut Vec<u64>, ends: &mut Vec<u64>, now: u64) -> Next {
    // By the Task Manager, by "taskkill" and by PowerShell: that says nothing about how it is. Nor does being asked to begin anew.
    const ENDED: [u32; 6] = [1, u32::MAX, 0xC000_013A, AGAIN as u32, OVER as u32, ENDED_BY_WINDOWS];
    // Asked to begin anew, it gets every chance again.
    falls.retain(|t| now.saturating_sub(*t) < 600_000 && code != AGAIN as u32);
    ends.retain(|t| now.saturating_sub(*t) < 10_000);
    ends.push(now);
    if !ENDED.contains(&code) {
        falls.push(now);
    }
    let n = if ENDED.contains(&code) { 0 } else { falls.len() };
    // Nobody ends it by hand this often: something does, and whoever uses the computer still wants it to do something else.
    let after = Duration::from_secs([0, 0, 0, 1, 2, 5, 10, 30][n.min(7)].max(if ends.len() > 20 { 2 } else { 0 }));
    Next { after, careful: falls.len() >= 3, fell: n > 0, ask: n == 6 }
}
/// Whom to watch, and with what to start it again. `GUARD` itself may be there or not.
fn orders(args: &[String]) -> Option<(u32, String)> {
    let at = args.iter().position(|a| a == GUARD).map_or(0, |i| i + 1);
    let pid = args.get(at)?.parse().ok()?;
    // As it was started before, or it might take itself for one that is only looked at and leave us without any taskbar.
    Some((pid, args[at + 1..].iter().fold(WATCHED.to_owned(), |all, a| format!("{all} \"{a}\""))))
}
/// The main function of the guard. The taskbar of Windows does not come back by it: that is for whoever removes Suave.
pub fn guard(args: &[String]) {
    let Some((pid, again)) = orders(args) else { return };
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(bye) = (unsafe { CreateEventW(None, true, false, &farewell(&exe)) }) else { return };
    let bye = unsafe { Owned::new(bye) };
    // One is enough. Whoever has started us looks for a moment whether it is still free.
    let Some(post) = guarded(&exe).filter(|p| got(unsafe { WaitForSingleObject(**p, 2000) }, 0)) else { return };
    let mut ours = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(|h| Owned::new(h)) };
    // What it took to start is not needed for sleeping.
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    let (mut falls, mut ends, mut asked) = (vec![], vec![], false);
    loop {
        // One that is gone before we could look has fallen.
        let mut code = u32::MAX - 1;
        if let Some(p) = &ours {
            let who = unsafe { WaitForMultipleObjects(&[*bye, **p], false, INFINITE) };
            if who != WAIT_OBJECT_0 && who != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                // Nobody can be watched like this. It has fallen, as far as we know.
                ours = None;
                continue;
            }
            if who == WAIT_OBJECT_0 {
                // Said goodbye. Should a window have been too busy to take its buttons back, there is still somebody to give them.
                unsafe { WaitForSingleObject(**p, 10_000) };
                if !crate::relay::under_way() {
                    super::place::sweep(false);
                    super::dress::sweep(false, Duration::from_secs(60));
                }
                break;
            }
            let _ = unsafe { GetExitCodeProcess(**p, &mut code) };
            if code == SURPLUS as u32 {
                // The same program has a guard of its own. Any other goes one day, and then it is our turn again.
                let Some(other) = Some(()).filter(|_| stands()).and_then(|_| stranger(&exe)) else { break };
                ours = Some(other);
                continue;
            }
        }
        if unsafe { WaitForSingleObject(*bye, 0) } == WAIT_OBJECT_0 {
            break;
        }
        // Windows ends everybody when the person signs out, us as well. Still here after a while, it has been called off.
        let leaves = || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
        if leaves() || [OVER as u32, ENDED_BY_WINDOWS].contains(&code) {
            // It may not have got to it itself.
            session_ends();
            if !stands() {
                break;
            }
            let begun = Instant::now();
            while begun.elapsed() < Duration::from_secs(5) || leaves() && begun.elapsed() < Duration::from_secs(60) {
                if unsafe { WaitForSingleObject(*bye, 500) } == WAIT_OBJECT_0 {
                    return;
                }
            }
            code = OVER as u32;
        }
        if ![AGAIN as u32, OVER as u32, ENDED_BY_WINDOWS].contains(&code) {
            super::falls::note(&super::falls::named(code));
        }
        let next = next(code, &mut falls, &mut ends, unsafe { GetTickCount64() });
        if next.careful && !stands() {
            give_up();
            break;
        }
        if next.ask && !std::mem::replace(&mut asked, true) {
            let exe = exe.clone();
            let _ = std::thread::Builder::new().spawn(move || offer(&exe));
        }
        // Somebody may remove it in the meantime.
        if unsafe { WaitForSingleObject(*bye, next.after.as_millis() as u32) } == WAIT_OBJECT_0 {
            if !stands() {
                give_up();
            }
            break;
        }
        ours = start_apart(&exe, &[again.as_str(), if next.careful { CAREFUL } else { "" }, if next.fell { FELL } else { "" }].join(" "));
    }
    drop(post);
}
/// It falls whatever is done. It goes on trying, and the person can have done with it.
fn offer(exe: &Path) {
    let text = "Suave keeps falling, also with everything left out that it can do without. It goes on trying to start.\n\n\
                Remove Suave now, and have the taskbar and the Start menu of Windows back? Your settings are kept.";
    let how = MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
    if unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Suave"), how) } == IDYES {
        let _ = start_apart(exe, "--uninstall --keep");
    }
}
/// `--stand-in <file>`: something that has a guard as Suave has one, and nothing to be seen. It writes its number and how it was started into the
/// file, and ends as a second one beside it says. For trying out who comes back from what.
#[cfg(feature = "tour")]
pub fn stand_in(file: &str) -> ! {
    watch_over();
    let line = format!("{} {}\n", std::process::id(), std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    let order = format!("{file}.do");
    loop {
        sleep(Duration::from_millis(20));
        if let Ok(o) = std::fs::read_to_string(&order) {
            let _ = std::fs::remove_file(&order);
            if o.trim() == "bye" {
                goodbye();
                std::process::exit(0);
            }
            std::process::exit(o.trim().parse().unwrap_or(0));
        }
    }
}
/// Nothing is given back any more: we are there again in a moment, or with the next session.
/// Holds with what we end then, by which the guard knows.
static STAYS: AtomicI32 = AtomicI32::new(0);
pub fn stays() -> Option<i32> {
    Some(STAYS.load(Relaxed)).filter(|c| *c != 0)
}
pub fn stay(code: i32) {
    STAYS.store(code, Relaxed);
}
/// The person signs out. Suave is there again with the next session, so the taskbar and the snap bar stay as they are, and Explorer does not
/// show them for a moment then. Where it is not installed they are given back.
pub fn session_ends() {
    super::toast::banners(true);
    let back = stands();
    super::snap::session_ends(back);
    super::tabs::session_ends(back);
    if back {
        return stay(OVER);
    }
    // The note stays: should Explorer write its state once more, we still know the one before.
    if let Some(n) = Note::read() {
        leave_word(n.state);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn whoever_ends_it_gets_it_back_at_once_and_one_that_falls_comes_back_with_care() {
        const FELL: u32 = 0xC000_0409;
        let next = |code, f: &mut Vec<u64>, now| next(code, f, &mut vec![], now);
        let soon = |careful, fell| Next { after: Duration::ZERO, careful, fell, ask: false };
        // The Task Manager, as often as somebody likes.
        let mut f = vec![];
        (0..50).for_each(|k| assert_eq!(next(1, &mut f, k * 100), soon(false, false)));
        assert!(f.is_empty());
        let all: Vec<Next> = (0..8).map(|k| next(FELL, &mut f, 10_000 + k * 1000)).collect();
        assert_eq!(all.iter().map(|n| n.after.as_secs()).collect::<Vec<_>>(), [0, 0, 1, 2, 5, 10, 30, 30]);
        assert_eq!(all.iter().map(|n| n.careful).collect::<Vec<_>>(), [false, false, true, true, true, true, true, true]);
        // Asked once, and it goes on all the same.
        assert_eq!(all.iter().filter(|n| n.ask).count(), 1);
        // Ended by hand while it was careful, it stays so. Asked to begin anew, it does so with everything.
        assert_eq!((next(1, &mut f, 20_000), next(AGAIN as u32, &mut f, 20_000)), (soon(true, false), soon(false, false)));
        // Nor is the end of a session a fall.
        assert_eq!((next(OVER as u32, &mut vec![], 0), next(ENDED_BY_WINDOWS, &mut vec![], 0)), (soon(false, false), soon(false, false)));
        // Ten minutes later it is forgotten.
        assert_eq!(next(FELL, &mut f, 700_000), soon(false, true));
        // One that could not start at all is one that fell.
        assert_eq!(next(FAILED as u32, &mut vec![699_000, 699_500], 700_000).after, Duration::from_secs(1));
        // Something that ends it all the time does not keep the processor busy with it.
        let (mut f, mut e) = (vec![], vec![]);
        let all: Vec<u64> = (0..40).map(|k| super::next(1, &mut f, &mut e, k * 100).after.as_secs()).collect();
        assert_eq!((all[19], all[20], all[39]), (0, 2, 2));
        assert_eq!(super::next(1, &mut f, &mut e, 20_000).after, Duration::ZERO);
    }
    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }
    #[test]
    fn the_guard_understands_its_orders() {
        // main.rs has taken "--guard" away already.
        assert_eq!(orders(&words("1234")), Some((1234, "--watched".into())));
        assert_eq!(orders(&words("1234 --whole --over")), Some((1234, r#"--watched "--whole" "--over""#.into())));
        assert_eq!(orders(&words("suave.exe --guard 1234 --whole")), Some((1234, r#"--watched "--whole""#.into())));
        assert_eq!((orders(&[]), orders(&words("--guard")), orders(&words("--whole 12"))), (None, None, None));
    }

    /// A window that answers like the taskbar of Explorer, on a thread that is busy at first.
    struct Fake {
        bar: isize,
        thread: JoinHandle<()>,
    }
    unsafe extern "system" fn plays(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m != WM_COPYDATA {
                return DefWindowProcW(h, m, w, l);
            }
            let q = &*((*(l.0 as *const COPYDATASTRUCT)).lpData as *const Ask);
            if q.message == ABM_SETSTATE {
                SetWindowLongPtrW(h, GWLP_USERDATA, q.state as isize);
            }
            LRESULT(GetWindowLongPtrW(h, GWLP_USERDATA))
        }
    }
    impl Fake {
        fn new(busy: Duration) -> Fake {
            let (tx, rx) = mpsc::channel();
            let thread = std::thread::spawn(move || unsafe {
                let class = w!("Suave.Test.Bar");
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plays), lpszClassName: class, ..Default::default() });
                let h = CreateWindowExW(WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
                SetWindowLongPtrW(h, GWLP_USERDATA, ABS_AUTOHIDE as isize);
                vanish(h);
                tx.send(h.0 as isize).unwrap();
                sleep(busy);
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).0 > 0 && m.message != WM_APP {
                    DispatchMessageW(&m);
                }
                DestroyWindow(h).unwrap();
            });
            Fake { bar: rx.recv().unwrap(), thread }
        }
        fn hwnd(&self) -> HWND {
            super::super::hwnd(self.bar)
        }
        fn glassy(&self) -> bool {
            let looks = unsafe { GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE) } & WS_EX_LAYERED.0 as isize != 0;
            assert_eq!(looks, unsafe { !GetPropW(self.hwnd(), GLASS).is_invalid() });
            looks
        }
        fn end(self) {
            unsafe { PostMessageW(Some(self.hwnd()), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
            self.thread.join().unwrap();
        }
    }
    #[test]
    fn a_busy_explorer_is_asked_until_it_has_listened() {
        // Well over the two questions of a second each that go unanswered, for slow computers, and below the five seconds after
        // which Windows takes a window for hung.
        let f = Fake::new(Duration::from_millis(4000));
        let bars = || vec![f.hwnd()];
        assert!(f.glassy());
        // Too little patience, and it says so.
        assert_eq!(insist(bars, Some(0), REBIRTH, Duration::ZERO), Some(false));
        assert!(f.glassy());
        assert_eq!(insist(bars, Some(0), REBIRTH, BUSY), Some(true));
        assert!(!f.glassy() && unsafe { IsWindowVisible(f.hwnd()) }.as_bool());
        assert_eq!(ask(f.hwnd(), ABM_GETSTATE, 0), Some(0));
        f.end();
    }
    #[test]
    fn glass_goes_also_when_nothing_is_written_down() {
        let f = Fake::new(Duration::ZERO);
        assert_eq!(insist(|| vec![f.hwnd()], None, REBIRTH, BUSY), Some(true));
        // Nobody knows whether it hid by itself before, so that stays.
        assert_eq!((f.glassy(), ask(f.hwnd(), ABM_GETSTATE, 0)), (false, Some(ABS_AUTOHIDE as usize)));
        f.end();
        // Nothing to do and nobody there: no waiting. With something to do, for a while.
        let t = Instant::now();
        assert_eq!(insist(Vec::new, None, REBIRTH, BUSY), None);
        assert!(t.elapsed() < Duration::from_millis(50));
        assert_eq!(insist(Vec::new, Some(0), Duration::from_millis(150), BUSY), None);
        assert!(t.elapsed() >= Duration::from_millis(150));
    }
    #[test]
    fn a_new_explorer_is_noticed() {
        unsafe {
            let made = RegisterWindowMessageW(w!("TaskbarCreated"));
            REBORN.store(made, Relaxed);
            let class = w!("Suave.Test.Ears");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, ..Default::default() });
            let h = CreateWindowExW(WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            let id = h.0 as isize;
            // Sent from elsewhere and not posted, just as Explorer does it, only not to everybody.
            std::thread::spawn(move || SendNotifyMessageW(super::super::hwnd(id), made, WPARAM(0), LPARAM(0)).unwrap()).join().unwrap();
            // So that a failure does not hang.
            let late = SetTimer(None, 0, 2000, None);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 && m.message != WM_TIMER {}
            assert_eq!((m.hwnd, m.wParam.0), (h, SOON));
            let _ = KillTimer(None, late);
            DestroyWindow(h).unwrap();
        }
    }
    #[test]
    fn the_question_has_the_size_explorer_expects() {
        assert_eq!((size_of::<Ask>(), std::mem::offset_of!(Ask, message)), (56, 40));
    }
    #[test]
    fn explorer_answers() {
        // Without a desktop, as on a build server, there is nobody to ask.
        if let Some(bar) = main_bar() {
            let state = ask(bar, ABM_GETSTATE, 0);
            let mut same = windows::Win32::UI::Shell::APPBARDATA { cbSize: size_of::<windows::Win32::UI::Shell::APPBARDATA>() as u32, ..Default::default() };
            if first_of_its_class(bar) {
                assert_eq!(state, Some(unsafe { windows::Win32::UI::Shell::SHAppBarMessage(ABM_GETSTATE, &mut same) }));
            }
        }
    }
    fn first_of_its_class(bar: HWND) -> bool {
        (unsafe { FindWindowW(MAIN, None) }) == Ok(bar)
    }
    #[test]
    fn everybody_finds_the_same_farewell() {
        assert_eq!(farewell(Path::new(r"C:\A\Suave.exe")), farewell(Path::new(r"c:\a\suave.EXE")));
        assert_ne!(farewell(Path::new(r"C:\A\suave.exe")), farewell(Path::new(r"C:\B\suave.exe")));
    }
    /// A folder of its own, gone with it.
    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let at = std::env::temp_dir().join(format!("suave-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            Folder(at)
        }
        fn note(&self) -> PathBuf {
            self.0.join("taskbar")
        }
        fn says(&self, what: &[u8]) -> Option<Note> {
            std::fs::create_dir_all(&self.0).unwrap();
            std::fs::write(self.note(), what).unwrap();
            Note::find_at(&self.note()).unwrap()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn what_was_there_before_is_read_as_it_was_written() {
        let f = Folder::new("note");
        // No folder yet, so no note.
        assert_eq!(Note::find_at(&f.note()).unwrap(), None);
        for note in [Note { state: 2, back: false }, Note { state: 3, back: true }, Note { state: 0, back: false }] {
            note.write_at(&f.note()).unwrap();
            assert_eq!(Note::find_at(&f.note()).unwrap(), Some(note));
        }
        // In one step: nothing is left beside it.
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 1);
        // Spoilt by a power cut: as nearly everybody has them, and never taken for no note.
        for spoilt in [&b""[..], b"\0\0\0\0", b"x back", b"-1", b"99999999999999999999", &[0xFF, 0xFE, 0x80]] {
            assert_eq!(f.says(spoilt).map(|n| n.state), Some(ABS_ALWAYSONTOP), "{spoilt:?}");
        }
        assert_eq!(f.says(b"1 bac"), Some(Note { state: 1, back: false }));
        // What cannot be read is an error: a folder where the file should be.
        std::fs::remove_file(f.note()).unwrap();
        std::fs::create_dir(f.note()).unwrap();
        assert!(Note::find_at(&f.note()).is_err());
        assert!(Note { state: 1, back: false }.write_at(&f.note()).is_err());
    }
    #[test]
    fn what_was_before_us_is_written_down_once() {
        let (away, back) = (Note { state: 2, back: false }, Note { state: 2, back: true });
        assert_eq!(to_write(None, false, 1), Ok(Some(Note { state: 1, back: false })));
        assert_eq!(to_write(Some(away), false, 1), Ok(None));
        assert_eq!(to_write(Some(away), true, 1), Ok(None));
        // Given back before and hidden anew: the state from before the first time stays.
        assert_eq!(to_write(Some(back), false, 1), Ok(Some(away)));
        // Somebody else gives them back while we watch.
        assert_eq!((to_write(Some(back), true, 1), to_write(None, true, 1)), (Err(()), Err(())));
    }
    #[test]
    fn only_the_hiding_is_changed_in_what_explorer_keeps() {
        let kept: Vec<u8> = (0..48).map(|k| if k == 8 { 0b0111_1010 } else { k }).collect();
        let mut now = kept.clone();
        assert!(tell_hiding(&mut now, ABS_AUTOHIDE | ABS_ALWAYSONTOP));
        assert_eq!(now[8], 0b0111_1011);
        assert!(tell_hiding(&mut now, ABS_ALWAYSONTOP));
        assert_eq!(now, kept);
        let mut short = vec![0xFF; 8];
        assert!(!tell_hiding(&mut short, ABS_AUTOHIDE) && short == vec![0xFF; 8]);
    }
    #[test]
    fn the_note_goes_only_when_the_bars_are_back() {
        let f = Folder::new("restore");
        let kept = Note { state: 0, back: false };
        let mut word = None;
        // Nothing written down and nobody there: done.
        assert!(restore_from(&f.note(), Vec::new, |s| word = Some(s), Duration::ZERO, BUSY));
        assert_eq!((word, f.note().exists()), (None, false));
        // No Explorer: the next one is told, and the note has done its work.
        kept.write_at(&f.note()).unwrap();
        assert!(restore_from(&f.note(), Vec::new, |s| word = Some(s), Duration::ZERO, BUSY));
        assert_eq!((word, f.note().exists()), (Some(0), false));
        // A window that takes it all.
        let bar = Fake::new(Duration::ZERO);
        word = None;
        kept.write_at(&f.note()).unwrap();
        assert!(restore_from(&f.note(), || vec![bar.hwnd()], |s| word = Some(s), REBIRTH, BUSY));
        assert_eq!((word, f.note().exists(), bar.glassy()), (None, false, false));
        // A folder in its place cannot be read, and nothing is done.
        std::fs::create_dir_all(f.note()).unwrap();
        assert!(!restore_from(&f.note(), || vec![bar.hwnd()], |s| word = Some(s), REBIRTH, BUSY));
        assert_eq!(word, None);
        bar.end();
        // One that does not listen in time: it is all still to be done, and says so.
        std::fs::remove_dir(f.note()).unwrap();
        kept.write_at(&f.note()).unwrap();
        let slow = Fake::new(Duration::from_millis(1500));
        assert!(!restore_from(&f.note(), || vec![slow.hwnd()], |s| word = Some(s), REBIRTH, Duration::ZERO));
        assert_eq!((word, Note::find_at(&f.note()).unwrap()), (Some(0), Some(Note { back: true, ..kept })));
        slow.end();
    }
    #[test]
    fn only_a_bar_outside_the_room_is_out_of_the_way() {
        let at = |left, top, right, bottom| RECT { left, top, right, bottom };
        let room = (100, 0, 1920, 1032);
        for out in [at(100, 1032, 2020, 1080), at(52, 0, 100, 1032), at(2020, 0, 2068, 1032), at(100, -48, 2020, 0)] {
            assert!(beside(out, room), "{out:?}");
        }
        for inside in [at(100, 1030, 2020, 1078), at(52, 0, 102, 1032), at(2018, 0, 2066, 1032), at(100, -46, 2020, 2)] {
            assert!(!beside(inside, room), "{inside:?}");
        }
    }
    #[test]
    fn a_bar_is_tucked_away_when_only_its_edge_is_seen() {
        let at = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = at(0, 0, 1920, 1080);
        for hidden in [at(0, 1078, 1920, 1126), at(-46, 0, 2, 1080), at(1916, 0, 1964, 1080), at(0, -48, 1920, 0), at(0, 1200, 1920, 1248)] {
            assert!(tucked(hidden, screen), "{hidden:?}");
        }
        for shown in [at(0, 1032, 1920, 1080), at(0, 1075, 1920, 1123), at(0, 0, 48, 1080)] {
            assert!(!tucked(shown, screen), "{shown:?}");
        }
    }
    /// A window of our own that is never shown.
    fn quiet(class: PCWSTR, proc: WNDPROC, style: WINDOW_EX_STYLE) -> HWND {
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: proc, lpszClassName: class, ..Default::default() });
            CreateWindowExW(WS_EX_NOACTIVATE | style, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap()
        }
    }
    unsafe extern "system" fn dull(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    #[test]
    fn a_window_that_another_has_made_of_glass_is_left_alone() {
        let h = quiet(w!("Suave.Test.Layered"), Some(dull), WS_EX_LAYERED);
        vanish(h);
        assert!(unsafe { GetPropW(h, GLASS).is_invalid() });
        // Not ours to undo, and nothing left to do.
        assert!(appear(h));
        assert_ne!(unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } & WS_EX_LAYERED.0 as isize, 0);
        unsafe { DestroyWindow(h) }.unwrap();
    }
    #[test]
    fn what_is_not_a_bar_is_left_as_it_is_when_it_shows() {
        let h = quiet(w!("Suave.Test.NoBar"), Some(dull), WINDOW_EX_STYLE(0));
        unsafe {
            shown(Default::default(), EVENT_OBJECT_SHOW, h, OBJID_WINDOW.0, 0, 0, 0);
            shown(Default::default(), EVENT_OBJECT_SHOW, h, OBJID_CLIENT.0, 0, 0, 0);
            shown(Default::default(), EVENT_OBJECT_SHOW, HWND::default(), OBJID_WINDOW.0, 0, 0, 0);
            assert!(GetPropW(h, GLASS).is_invalid());
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize, 0);
            DestroyWindow(h).unwrap();
        }
        // Nor is it taken for one of Explorer's.
        assert!(!explorers(h) && of_class(w!("Suave.Test.NoBar")).is_empty());
    }
    #[test]
    fn a_new_work_area_or_screen_is_looked_at_soon_and_nothing_else_is() {
        let h = quiet(w!("Suave.Test.Soon"), Some(proc), WINDOW_EX_STYLE(0));
        let set = |m: u32, w: usize| unsafe {
            let _ = KillTimer(Some(h), SOON);
            SendMessageW(h, m, Some(WPARAM(w)), None);
            KillTimer(Some(h), SOON).is_ok()
        };
        assert!(set(WM_SETTINGCHANGE, SPI_SETWORKAREA.0 as usize));
        assert!(set(WM_DISPLAYCHANGE, 32));
        assert!(!set(WM_SETTINGCHANGE, 0) && !set(WM_NULL, 0));
        unsafe { DestroyWindow(h) }.unwrap();
    }
    #[test]
    fn a_process_is_known_by_its_file() {
        assert_eq!(program(std::process::id()), std::env::current_exe().ok());
        // Nobody has this number.
        assert_eq!((program(0), program(u32::MAX)), (None, None));
    }
    fn ends_with(p: HANDLE) -> u32 {
        let mut code = 0;
        unsafe {
            // A new program is looked at for viruses first, and the computer may be busy.
            assert_eq!(WaitForSingleObject(p, 180_000), WAIT_OBJECT_0);
            GetExitCodeProcess(p, &mut code).unwrap();
        }
        code
    }
    #[test]
    fn a_program_is_started_with_its_arguments() {
        let cmd = PathBuf::from(super::super::tool("cmd.exe"));
        assert_eq!(ends_with(*start(&cmd, "/d /c exit 7").unwrap()), 7);
        assert!(start(Path::new(r"C:\nowhere at all\suave.exe"), "").is_none());
    }
    #[test]
    fn the_copy_in_between_hands_over_its_hold_on_the_new_one() {
        // The new one is this test program, which only lists its tests and ends.
        let us = std::process::id().to_string();
        let hold = apart(&[us.clone(), "--list".into()]);
        assert!(hold > 0);
        let hold = unsafe { Owned::new(HANDLE(hold as usize as _)) };
        assert_ne!(unsafe { GetProcessId(*hold) }, 0);
        assert_eq!(ends_with(*hold), 0);
        // Without somebody to hand it to, nothing is started.
        for nobody in [vec![], words("x --list"), words("0 --list"), words("4294967295 --list")] {
            assert_eq!(apart(&nobody), 0, "{nobody:?}");
        }
    }
    #[test]
    fn switches_stay_bare_and_all_else_is_quoted() {
        assert_eq!(quoted(&words("--guard 12 --watched --whole -x")), r#"--guard "12" --watched --whole "-x""#);
        assert_eq!(quoted(&["a b".into()]), r#""a b""#);
        assert_eq!(quoted(&[]), "");
    }
    #[test]
    fn the_guard_of_one_file_is_told_to_go_and_no_other() {
        let (ours, other) = (std::env::temp_dir().join("suave-test-a.exe"), std::env::temp_dir().join("suave-test-b.exe"));
        let said = |exe: &Path| unsafe {
            let e = Owned::new(CreateEventW(None, true, false, &farewell(exe)).unwrap());
            WaitForSingleObject(*e, 0) == WAIT_OBJECT_0
        };
        let held = unsafe { Owned::new(CreateEventW(None, true, false, &farewell(&ours)).unwrap()) };
        assert!(!said(&ours));
        dismiss(&ours);
        assert!(said(&ours) && !said(&other));
        // A guard that was told before it looked for work ends at once.
        keep_guard(&ours, *held);
    }
    #[test]
    fn there_is_one_guard_at_a_time() {
        let exe = std::env::temp_dir().join(format!("suave-test-one-{}.exe", std::process::id()));
        let post = guarded(&exe).unwrap();
        assert!(got(unsafe { WaitForSingleObject(*post, 0) }, 0));
        let free = |exe: PathBuf| std::thread::spawn(move || got(unsafe { WaitForSingleObject(*guarded(&exe).unwrap(), 0) }, 0)).join().unwrap();
        assert!(!free(exe.clone()));
        unsafe { ReleaseMutex(*post) }.unwrap();
        assert!(free(exe.clone()));
        // That one has ended without letting go, which counts as free as well.
        assert!(got(unsafe { WaitForSingleObject(*post, 0) }, 0));
        unsafe { ReleaseMutex(*post) }.unwrap();
        assert!(got(WAIT_EVENT(WAIT_OBJECT_0.0 + 1), 1) && got(WAIT_EVENT(WAIT_ABANDONED_0.0 + 1), 1));
        assert!(!got(WAIT_TIMEOUT, 0) && !got(WAIT_OBJECT_0, 1) && !got(WAIT_FAILED, 0));
    }
    #[test]
    fn what_stays_is_said_with_its_number() {
        assert_eq!(stays(), None);
        stay(OVER);
        let said = stays();
        stay(0);
        assert_eq!((said, stays()), (Some(OVER), None));
    }
}
