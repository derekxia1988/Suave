//! Our windows, and what happens to them. A window procedure can be called at the most awkward moments, in the middle of
//! almost any call to Windows, so it decides nothing: it translates what it is told and puts it in line. The program reads the line
//! when it is ready.
use crate::base::drops::Thing;
use crate::os::keys::{bindings::Binding, Key};
use crate::os::{drag, earn_focus, hwnd, id, taskbar, toast};
use crate::setup::LEAVE;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;
use windows::core::{w, Error, Owned, Result, BOOL, GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, ScreenToClient, SetWindowRgn, RGN_OR};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Power::{RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY, POWERBROADCAST_SETTING};
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}
/// What has happened. Places are in pixels of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(i32, i32),
    /// The pointer is somewhere else now.
    Leave,
    Press(Button, i32, i32),
    Release(Button, i32, i32),
    /// Somebody took the pointer away from us in the middle of a pull.
    Lost,
    Wheel(i32, i32, i32),
    Key(u16),
    Char(char),
    /// We have the keyboard, or no longer.
    Active(bool),
    Hotkey(Key),
    /// Something was chosen in the settings of Windows.
    Settings,
    /// Screens have come, gone or changed.
    Display,
    /// Power has come, gone or run low, or the session has another screen.
    Power,
    /// The battery is fuller or emptier, or the cable came or went.
    Battery,
    /// What `also` waits for has happened: somebody began or stopped to listen or look.
    Listening,
    /// The display went off, or is on again.
    Asleep(bool),
    /// The session was locked, or is ours again.
    Locked(bool),
    /// Explorer has started anew.
    Explorer,
    /// Another copy was started and asks us to show ourselves.
    Show,
    Quit,
    /// Somebody wants us to begin anew.
    Restart,
    /// A newer version is about to take our place, and asks where everything is.
    HandOver,
    /// The session ends; there is no time for a farewell.
    End,
    /// These are dragged over us now; where they are; they have left; they were let go there. Outside of us nothing is heard of
    /// the pointer meanwhile.
    Carried(Vec<Thing>),
    Over(i32, i32),
    Out,
    Dropped(i32, i32),
    /// Another copy has left something to be pinned.
    Pin,
}

/// Messages of our own, from other threads and other copies of the program.
const WAKE: u32 = WM_APP + 0x51;
const SHOW: u32 = WAKE + 1;
const QUIT: u32 = WAKE + 2;
const PIN: u32 = WAKE + 3;
const RESTART: u32 = WAKE + 4;
/// Tells whether the display is on (GUID_CONSOLE_DISPLAY_STATE).
const DISPLAY: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
/// These tell of the battery: whether the cable is in, and how full it is.
const CABLE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
const FULL: GUID = GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);
/// The class of everything that can be seen, and of the one window that only listens.
const FACE: PCWSTR = w!("Suave.Face");
const EARS: PCWSTR = w!("Suave.Ears");
/// The same for the head of another screen. Another copy looks for the one above, and must find the one that leads.
const MORE: PCWSTR = w!("Suave.Ears.Beside");

#[derive(Default)]
struct Desk {
    line: VecDeque<Ev>,
    ears: isize,
    hotkeys: Vec<(i32, Key)>,
    /// The window the pointer was last seen in.
    over: isize,
    /// The first half of a letter that takes two.
    half: Option<u16>,
    /// What Explorer sends to everybody when it has started.
    reborn: u32,
    /// What the installer sends to have us go.
    leave: u32,
    hand_over: u32,
    /// Is this the thread that gives the taskbar back?
    leads: bool,
}
thread_local!(static DESK: RefCell<Desk> = RefCell::default());

impl Desk {
    fn say(&mut self, e: Ev) {
        // Only the last place of the pointer matters.
        let again = matches!((&e, self.line.back()), (Ev::Move(..), Some(Ev::Move(..))) | (Ev::Over(..), Some(Ev::Over(..))));
        if let (true, Some(last)) = (again, self.line.back_mut()) {
            *last = e;
        } else {
            self.line.push_back(e);
        }
    }
    /// Letters arrive in pieces of 16 bits.
    fn letter(&mut self, u: u16) {
        let whole = match self.half.take() {
            Some(first) => char::decode_utf16([first, u]).next(),
            None if (0xD800..0xDC00).contains(&u) => {
                self.half = Some(u);
                return;
            }
            None => char::decode_utf16([u]).next(),
        };
        if let Some(Ok(c)) = whole {
            self.say(Ev::Char(c));
        }
    }
    /// What a message means to us. None: it is for Windows to answer.
    fn hear(&mut self, h: isize, m: u32, w: usize, l: isize) -> Option<isize> {
        let half = |shift: u32| (l >> shift) as i16 as i32;
        let (x, y) = (half(0), half(16));
        let ears = h == self.ears;
        let e = match m {
            WM_MOUSEMOVE => Ev::Move(x, y),
            WM_LBUTTONDOWN => Ev::Press(Button::Left, x, y),
            WM_RBUTTONDOWN => Ev::Press(Button::Right, x, y),
            WM_MBUTTONDOWN => Ev::Press(Button::Middle, x, y),
            WM_LBUTTONUP => Ev::Release(Button::Left, x, y),
            WM_RBUTTONUP => Ev::Release(Button::Right, x, y),
            WM_MBUTTONUP => Ev::Release(Button::Middle, x, y),
            WM_CAPTURECHANGED => Ev::Lost,
            // A held Enter is one press: it must never count as the second one that a question waits for. Nor does a held space
            // start and stop a timer all the while; the letter it makes comes with WM_CHAR.
            WM_KEYDOWN if [VK_RETURN.0, VK_SPACE.0, VK_F4.0, VK_F5.0].contains(&(w as u16)) && l & (1 << 30) != 0 => return Some(0),
            WM_KEYDOWN => Ev::Key(w as u16),
            WM_CHAR => {
                self.letter(w as u16);
                return Some(0);
            }
            WM_HOTKEY if ears => Ev::Hotkey(self.hotkeys.iter().find(|h| h.0 == w as i32)?.1),
            // A click must not take the keyboard from the program that has it.
            WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as isize),
            // Alt+F4 and Alt+Space are not for us. All else is, or the screen could not go dark by itself.
            WM_SYSCOMMAND if [SC_CLOSE, SC_KEYMENU].contains(&(w as u32 & 0xFFF0)) => return Some(0),
            WM_CLOSE | WAKE => return Some(0),
            SHOW => Ev::Show,
            // An installed one can be closed from the bar, but not by another program's quit message.
            QUIT if crate::setup::installed() => return Some(0),
            QUIT => Ev::Quit,
            RESTART if ears => Ev::Restart,
            PIN if ears => Ev::Pin,
            WM_ENDSESSION if w != 0 => Ev::End,
            // These go to every window we have; one of them is enough.
            WM_SETTINGCHANGE if ears => Ev::Settings,
            WM_DISPLAYCHANGE | WM_DPICHANGED if ears => Ev::Display,
            WM_POWERBROADCAST if ears => {
                if w as u32 != PBT_POWERSETTINGCHANGE {
                    self.say(Ev::Power);
                    if w as u32 == PBT_APMPOWERSTATUSCHANGE {
                        self.say(Ev::Battery);
                    }
                } else if let Some(s) = unsafe { (l as *const POWERBROADCAST_SETTING).as_ref() } {
                    if s.PowerSetting == DISPLAY {
                        // 1 is on and 2 is dimmed.
                        self.say(Ev::Asleep(s.Data[0] == 0));
                    } else if s.PowerSetting == CABLE || s.PowerSetting == FULL {
                        self.say(Ev::Battery);
                    }
                }
                return Some(1);
            }
            WM_WTSSESSION_CHANGE if ears => match w as u32 {
                WTS_SESSION_LOCK => Ev::Locked(true),
                WTS_SESSION_UNLOCK => Ev::Locked(false),
                _ => Ev::Power,
            },
            _ if ears && m == self.reborn && m != 0 => Ev::Explorer,
            _ if ears && m == self.leave && m != 0 => Ev::Quit,
            _ if ears && m == self.hand_over && m != 0 => Ev::HandOver,
            _ => return None,
        };
        self.say(e);
        Some(0)
    }
}
/// Put into the same line what comes by another way than a message to a window.
pub fn say(e: Ev) {
    DESK.with_borrow_mut(|d| d.say(e));
}
/// The next thing that has happened.
pub fn next() -> Option<Ev> {
    DESK.with_borrow_mut(|d| d.line.pop_front())
}

unsafe extern "system" fn told(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let me = id(h);
    // Calls to Windows may lead straight back in here, so none is made while the desk is borrowed.
    match m {
        WM_MOUSEMOVE if DESK.with_borrow_mut(|d| std::mem::replace(&mut d.over, me)) != me => {
            let mut wish = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut wish) };
        }
        WM_MOUSEWHEEL => {
            // The only one that speaks of the screen and not of the window.
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            let _ = unsafe { ScreenToClient(h, &mut p) };
            DESK.with_borrow_mut(|d| d.say(Ev::Wheel((w.0 >> 16) as i16 as i32, p.x, p.y)));
            return LRESULT(0);
        }
        // Windows may end us as soon as we have answered this, so what would outlive us is given back here.
        WM_ENDSESSION if w.0 != 0 && DESK.with_borrow(|d| d.leads && d.ears == me) => {
            // Also with the taskbar in its place: being quiet puts the banners away as well.
            if crate::setup::installed() {
                // Nor is the guard told goodbye: whoever ends us may only want to put a newer file somewhere, and the end of the session may
                // still be called off.
                taskbar::session_ends();
            } else {
                // We do not come back with the next session.
                toast::banners(true);
                crate::os::snap::away(false);
                crate::os::tabs::back();
                if taskbar::hidden() {
                    taskbar::restore();
                    taskbar::goodbye();
                }
            }
        }
        WM_ACTIVATE => DESK.with_borrow_mut(|d| d.say(Ev::Active(w.0 as u16 != WA_INACTIVE as u16))),
        WM_MOUSELEAVE => {
            DESK.with_borrow_mut(|d| {
                d.over = 0;
                d.say(Ev::Leave);
            });
            return LRESULT(0);
        }
        _ => {}
    }
    match DESK.with_borrow_mut(|d| d.hear(me, m, w.0, l.0)) {
        Some(answer) => LRESULT(answer),
        None => unsafe { DefWindowProcW(h, m, w, l) },
    }
}
const WM_MOUSELEAVE: u32 = 0x02A3;

fn module() -> Result<HINSTANCE> {
    Ok(unsafe { GetModuleHandleW(None)? }.into())
}
fn window(class: PCWSTR, style: WINDOW_EX_STYLE, title: PCWSTR, (x, y, w, h): (i32, i32, i32, i32)) -> Result<HWND> {
    unsafe { CreateWindowExW(style, class, title, WS_POPUP, x, y, w, h, None, None, Some(module()?), None) }
}
/// Before anything else here, once.
pub fn begin() -> Result<isize> {
    // By this Windows knows that everything of ours belongs together, wherever the file lies.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(w!("VoxDroid.Suave")) };
    // For dropping things onto our windows. Without it they are only refused.
    let _ = unsafe { OleInitialize(None) };
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let icon = unsafe { LoadIconW(Some(module()?), PCWSTR(1 as _)) }.unwrap_or_default();
    for name in [FACE, EARS, MORE] {
        let class = WNDCLASSW { lpfnWndProc: Some(told), hInstance: module()?, hCursor: arrow, hIcon: icon, lpszClassName: name, ..Default::default() };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err(Error::from_thread());
        }
    }
    listen(true)
}
/// On the thread of another head, once: its own line, and its own window that listens.
pub fn begin_beside() -> Result<isize> {
    let _ = unsafe { OleInitialize(None) };
    listen(false)
}
/// The window that listens goes, and with it what it was told of.
pub fn deaf(ears: isize) {
    unsafe {
        ASKED.take().into_iter().for_each(|n| _ = UnregisterPowerSettingNotification(n));
        let _ = WTSUnRegisterSessionNotification(hwnd(ears));
        if let Some(t) = TIMER.take().flatten() {
            let _ = CloseHandle(t);
        }
    }
    destroy(ears);
}
/// At the end of such a thread, when all its windows are gone.
pub fn end() {
    unsafe {
        OleUninitialize();
        windows::Win32::System::WinRT::RoUninitialize();
    }
}
fn listen(leads: bool) -> Result<isize> {
    let ears = id(window(if leads { EARS } else { MORE }, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Suave"), (0, 0, 0, 0))?);
    DESK.with_borrow_mut(|d| {
        (d.ears, d.leads) = (ears, leads);
        d.reborn = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        if leads {
            // Only this one is asked to go or to make room; the others hear it from it.
            d.leave = unsafe { RegisterWindowMessageW(LEAVE) };
            d.hand_over = unsafe { RegisterWindowMessageW(crate::relay::HAND_OVER) };
        }
    });
    // Not essential: without them we draw for nobody at times.
    unsafe {
        for what in [DISPLAY, CABLE, FULL] {
            let n = RegisterPowerSettingNotification(HANDLE(ears as _), &what, DEVICE_NOTIFY_WINDOW_HANDLE);
            ASKED.with_borrow_mut(|a| a.extend(n));
        }
        let _ = WTSRegisterSessionNotification(hwnd(ears), NOTIFY_FOR_THIS_SESSION);
    }
    Ok(ears)
}
/// Keep the last set until Windows has agreed to every new key. The number belongs to the chord, so two actions can trade keys.
pub fn hotkeys(changes: &[Binding]) -> std::result::Result<(), String> {
    let (window, old) = DESK.with_borrow(|d| (Some(hwnd(d.ears)), d.hotkeys.clone()));
    let mut next = vec![];
    let mut add = |vk: u16, mods: HOT_KEY_MODIFIERS, key| {
        let id = (mods.0 << 8 | u32::from(vk)) as i32;
        let ok = old.iter().any(|h| h.0 == id) || unsafe { RegisterHotKey(window, id, mods | MOD_NOREPEAT, vk.into()) }.is_ok();
        if ok {
            next.push((id, key));
        }
        ok
    };
    let release = |from: &[(i32, Key)], keep: &[(i32, Key)]| {
        for (id, _) in from.iter().filter(|(id, _)| !keep.iter().any(|h| h.0 == *id)) {
            let _ = unsafe { UnregisterHotKey(window, *id) };
        }
    };
    for b in changes.iter().filter(|b| b.vk != 0 && !b.hooked()) {
        if !add(b.vk, b.mods, b.key) {
            release(&next, &old);
            return Err(format!("{} is already in use", b.caps));
        }
    }
    if !changes.iter().any(|b| b.key == Key::Search)
        && !add(VK_SPACE.0, MOD_ALT, Key::Search)
        && !add(VK_SPACE.0, MOD_CONTROL | MOD_ALT, Key::Search)
        && old.iter().any(|h| h.1 == Key::Search)
    {
        release(&next, &old);
        return Err("Alt Space and Ctrl Alt Space are both in use".into());
    }
    release(&old, &next);
    DESK.with_borrow_mut(|d| d.hotkeys = next);
    Ok(())
}

/// The two windows of the head on this screen, or zeros: the one that shows, and the one that feels.
pub fn on_screen(screen: isize) -> (isize, isize) {
    let (mut found, mut last) = ((0, 0), None);
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, FACE, None) {
            last = Some(h);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId() && crate::os::screen_of(id(h)) == screen {
                let shows = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
                *(if shows { &mut found.0 } else { &mut found.1 }) = id(h);
            }
        }
    }
    found
}
/// A window can either let every click through or none, but we want both: clicks belong to us only where something is drawn.
/// So there are two of the same size, the face that shows and never feels, and the skin that feels and never shows.
pub fn pair(at: (i32, i32, i32, i32)) -> Result<(isize, isize)> {
    let both = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
    let face = window(FACE, both | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!(""), at)?;
    let made = unsafe { SetLayeredWindowAttributes(face, COLORREF::default(), u8::MAX, LWA_ALPHA) }.and_then(|_| window(FACE, both, w!("Suave"), at));
    let skin = made.inspect_err(|_| destroy(id(face)))?;
    touch_only(id(skin), &[]);
    drag::accept(id(skin));
    for h in [face, skin] {
        // "Show desktop" and peeking leave the shell where it is.
        let yes = BOOL::from(true);
        let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &raw const yes as _, size_of::<BOOL>() as u32) };
    }
    Ok((id(face), id(skin)))
}
/// Feel the pointer within these boxes (left, top, right, bottom) and nowhere else.
pub fn touch_only(skin: isize, boxes: &[(i32, i32, i32, i32)]) {
    unsafe {
        let sum = CreateRectRgn(0, 0, 0, 0);
        for &(l, t, r, b) in boxes {
            let one = CreateRectRgn(l, t, r, b);
            CombineRgn(Some(sum), Some(sum), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        // From here on the region is the window's, unless it was refused.
        if SetWindowRgn(hwnd(skin), Some(sum), false) == 0 {
            let _ = DeleteObject(sum.into());
        }
    }
}
pub fn show(h: isize, on: bool) {
    let _ = unsafe { ShowWindow(hwnd(h), if on { SW_SHOWNA } else { SW_HIDE }) };
}
/// Above everything that is always on top as well. Whoever was there last wins, and a new taskbar or a video may have been.
pub fn raise(h: isize) {
    let _ = unsafe { SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOSENDCHANGING) };
}
pub fn destroy(h: isize) {
    // A window that is gone does not say that the pointer has left it.
    DESK.with_borrow_mut(|d| {
        if d.over == h {
            d.over = 0;
            d.say(Ev::Leave);
        }
    });
    drag::refuse(h);
    let _ = unsafe { DestroyWindow(hwnd(h)) };
}

/// Have the thread of this window look at what has come in. From any thread.
pub fn wake(h: isize) {
    let _ = unsafe { PostMessageW(Some(hwnd(h)), WAKE, WPARAM(0), LPARAM(0)) };
}
/// Follow the pointer outside of our windows too, while a button is held.
pub fn hold(h: isize) {
    unsafe { SetCapture(hwnd(h)) };
}
pub fn let_go() {
    let _ = unsafe { ReleaseCapture() };
}
pub fn holds(h: isize) -> bool {
    id(unsafe { GetCapture() }) == h
}
/// Is this key down, as far as the messages read so far tell?
pub fn held(k: VIRTUAL_KEY) -> bool {
    // The highest bit says so, and that is the sign.
    let state = unsafe { GetKeyState(i32::from(k.0)) };
    state.is_negative()
}
/// Is this key down this very moment? `held` goes by the messages that have been read, and a click on us brings none about keys.
pub fn down_now(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(k.0)) }.is_negative()
}
/// Where the pointer is, on all screens.
pub fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}
/// Take the keyboard.
pub fn focus(h: isize) {
    earn_focus();
    let me = hwnd(h);
    if !unsafe { SetForegroundWindow(me) }.as_bool() {
        // Now and then the key above arrives too late the first time.
        earn_focus();
        let _ = unsafe { SetForegroundWindow(me) };
    }
    let _ = unsafe { SetFocus(Some(me)) };
}

/// The thread that draws goes before others, as those that play sound do. It asks for very little and mostly sleeps, but what the hand
/// does must not wait for whoever keeps the processor busy.
pub fn go_first() {
    let mut task = 0;
    unsafe {
        if let Ok(h) = AvSetMmThreadCharacteristicsW(w!("Games"), &mut task) {
            let _ = AvSetMmThreadPriority(h, AVRT_PRIORITY_HIGH);
        }
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// The threads that move windows of others and what stands on them do little as well, and are watched just as closely.
pub fn go_early() {
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
}

/// Are we the only copy? True until we end, once it has been said.
pub fn only_one() -> bool {
    thread_local!(static MINE: Cell<bool> = const { Cell::new(false) });
    if !MINE.get() {
        unsafe {
            // Never closed: Windows does that when we end, however we end.
            if let Ok(h) = CreateMutexW(None, false, w!("Local\\Suave.Only")) {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(h);
                    return false;
                }
            }
        }
        MINE.set(true);
    }
    true
}
/// The copy that is running already, if there is one.
pub fn other() -> Option<isize> {
    unsafe { FindWindowW(EARS, None) }.ok().map(id)
}
/// Tell the running copy to look for what was left to be pinned. False if it takes no word from us.
pub fn tell_pin(ears: isize) -> bool {
    unsafe { PostMessageW(Some(hwnd(ears)), PIN, WPARAM(0), LPARAM(0)) }.is_ok()
}
/// Have the running copy begin anew: asked first, and ended if it does not answer. Its guard starts it, and if it has none just now, we do.
/// False if it cannot be reached.
pub fn restart_other(ears: isize) -> bool {
    let installed = crate::setup::is_installed_one(ears);
    let mut exe = None;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd(ears), Some(&mut pid));
        exe = exe.or(taskbar::program(pid));
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { return false };
        let p = Owned::new(p);
        let _ = PostMessageW(Some(hwnd(ears)), RESTART, WPARAM(0), LPARAM(0));
        if WaitForSingleObject(*p, 4000) != WAIT_OBJECT_0 && TerminateProcess(*p, taskbar::AGAIN as u32).is_err() {
            return false;
        }
    }
    let there = (0..80).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        other().is_some_and(|new| new != ears)
    });
    // One that was only tried out has no guard.
    there || if installed { crate::setup::start_installed() } else { exe.is_some_and(|e| taskbar::start(&e, "").is_some()) }
}
/// Windows ends those with a lower number later. So another program that holds up the end of the session has done so before we are gone.
pub fn end_late() {
    unsafe {
        let _ = SetProcessShutdownParameters(0x100, 0);
    }
}
pub fn ask_other(ears: isize, to_quit: bool) {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = PostMessageW(Some(hwnd(ears)), if to_quit { QUIT } else { SHOW }, WPARAM(0), LPARAM(0));
    }
}

/// Let everything that has arrived reach the window procedure.
pub fn pump() {
    let mut m = MSG::default();
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
thread_local! {
    static ALSO: Cell<isize> = const { Cell::new(0) };
    /// What this thread has asked to be told of, and the timer it naps by.
    static ASKED: RefCell<Vec<HPOWERNOTIFY>> = const { RefCell::new(vec![]) };
    static TIMER: Cell<Option<Option<HANDLE>>> = const { Cell::new(None) };
}
/// An event of Windows that `doze` and `nap` wait for besides the messages: when it happens they return, and `Ev::Listening`
/// is in line. None: nothing but messages.
pub fn also(event: Option<isize>) {
    ALSO.set(event.unwrap_or(0));
}
fn heard_also() {
    DESK.with_borrow_mut(|d| d.say(Ev::Listening));
}
/// Until something arrives, or so many milliseconds.
pub fn doze(most: u32) {
    let h = ALSO.get();
    let also = [HANDLE(h as _)];
    let done = unsafe { MsgWaitForMultipleObjectsEx((h != 0).then_some(&also[..]), most, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    if h != 0 && done == WAIT_OBJECT_0 {
        heard_also();
    }
}
/// The same for a short time that has to be kept: `doze` can be late by the whole time between two ticks of Windows.
pub fn nap(most: Duration) {
    let made = || unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).ok() };
    let Some(timer) = TIMER.get().unwrap_or_else(|| {
        let t = made();
        TIMER.set(Some(t));
        t
    }) else {
        return doze(most.as_millis() as u32);
    };
    // Negative means from now, in tenths of a microsecond.
    let due = -(most.as_nanos() as i64 / 100);
    let h = ALSO.get();
    let handles = [timer, HANDLE(h as _)];
    let done = unsafe {
        let _ = SetWaitableTimer(timer, &due, 0, None, None, false);
        MsgWaitForMultipleObjectsEx(Some(&handles[..1 + (h != 0) as usize]), 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
    };
    if h != 0 && done.0 == WAIT_OBJECT_0.0 + 1 {
        heard_also();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn only_a_registered_key_at_our_window_is_answered() {
        let mut d = Desk { ears: 1, hotkeys: vec![(77, Key::Quick)], ..Default::default() };
        d.hear(1, WM_HOTKEY, 77, 0);
        d.hear(2, WM_HOTKEY, 77, 0);
        d.hear(1, WM_HOTKEY, 78, 0);
        assert_eq!(d.line, [Ev::Hotkey(Key::Quick)]);
    }
    #[test]
    fn letters_of_two_halves_come_out_whole() {
        let mut d = Desk::default();
        "aé🙂".encode_utf16().for_each(|u| d.letter(u));
        assert_eq!(d.line, [Ev::Char('a'), Ev::Char('é'), Ev::Char('🙂')]);
    }
    #[test]
    fn a_pointer_that_races_leaves_one_event() {
        let mut d = Desk::default();
        (0..50).for_each(|x| d.say(Ev::Move(x, 0)));
        d.say(Ev::Press(Button::Left, 49, 0));
        d.say(Ev::Move(50, 0));
        assert_eq!(d.line, [Ev::Move(49, 0), Ev::Press(Button::Left, 49, 0), Ev::Move(50, 0)]);
    }
    #[test]
    fn a_held_enter_is_one_press() {
        let mut d = Desk::default();
        let enter = usize::from(VK_RETURN.0);
        d.hear(1, WM_KEYDOWN, enter, 1);
        d.hear(1, WM_KEYDOWN, enter, 1 | 1 << 30);
        d.hear(1, WM_KEYDOWN, usize::from(VK_LEFT.0), 1 | 1 << 30);
        d.hear(1, WM_KEYDOWN, usize::from(VK_SPACE.0), 1 | 1 << 30);
        d.hear(1, WM_KEYDOWN, usize::from(VK_F4.0), 1 | 1 << 30);
        d.hear(1, WM_KEYDOWN, usize::from(VK_F5.0), 1 | 1 << 30);
        // The letter is another matter: in a text a held space makes many.
        d.hear(1, WM_CHAR, 32, 1 | 1 << 30);
        assert_eq!(d.line, [Ev::Key(VK_RETURN.0), Ev::Key(VK_LEFT.0), Ev::Char(' ')]);
    }
    #[test]
    fn an_event_ends_the_wait_and_is_put_in_line() {
        use windows::Win32::System::Threading::{CreateEventW, SetEvent};
        let event = unsafe { CreateEventW(None, false, false, None) }.unwrap();
        also(Some(event.0 as isize));
        let heard = |wait: &dyn Fn()| {
            unsafe { SetEvent(event) }.unwrap();
            let t = std::time::Instant::now();
            wait();
            (next(), t.elapsed() < Duration::from_secs(2))
        };
        assert_eq!(heard(&|| doze(5000)), (Some(Ev::Listening), true));
        // The short wait has a timer of its own besides: the event may only be seen at the second go.
        let both = heard(&|| {
            nap(Duration::from_millis(1));
            nap(Duration::from_millis(1));
        });
        assert_eq!(both, (Some(Ev::Listening), true));
        // Seen once, it is over.
        doze(5);
        assert_eq!(next(), None);
        also(None);
        unsafe {
            let _ = CloseHandle(event);
        }
    }
    /// What a message gives to a window: what it is answered with, and what is put in line.
    fn told_of(d: &mut Desk, h: isize, m: u32, w: usize, l: isize) -> (Option<isize>, Vec<Ev>) {
        let answer = d.hear(h, m, w, l);
        (answer, d.line.drain(..).collect())
    }
    #[test]
    fn what_each_message_means_and_to_whom() {
        let mut d = Desk { ears: 7, hotkeys: vec![(1, Key::Search)], reborn: 0xC001, leave: 0xC002, hand_over: 0xC003, ..Default::default() };
        let at = (20 << 16 | 10) as isize;
        let button = [
            (WM_LBUTTONDOWN, Ev::Press(Button::Left, 10, 20)),
            (WM_RBUTTONDOWN, Ev::Press(Button::Right, 10, 20)),
            (WM_MBUTTONDOWN, Ev::Press(Button::Middle, 10, 20)),
            (WM_LBUTTONUP, Ev::Release(Button::Left, 10, 20)),
            (WM_RBUTTONUP, Ev::Release(Button::Right, 10, 20)),
            (WM_MBUTTONUP, Ev::Release(Button::Middle, 10, 20)),
            (WM_MOUSEMOVE, Ev::Move(10, 20)),
            (WM_CAPTURECHANGED, Ev::Lost),
        ];
        for (m, e) in button {
            assert_eq!(told_of(&mut d, 1, m, 0, at), (Some(0), vec![e]), "{m:#x}");
        }
        assert_eq!(told_of(&mut d, 7, WM_HOTKEY, 1, 0), (Some(0), vec![Ev::Hotkey(Key::Search)]));
        // A click takes the keyboard from nobody, and Alt+F4 and Alt+Space are not for us; the screen may still go dark.
        assert_eq!(told_of(&mut d, 7, WM_MOUSEACTIVATE, 0, 0), (Some(MA_NOACTIVATE as isize), vec![]));
        for w in [SC_CLOSE, SC_KEYMENU, SC_CLOSE | 3] {
            assert_eq!(told_of(&mut d, 7, WM_SYSCOMMAND, w as usize, 0), (Some(0), vec![]));
        }
        assert_eq!(told_of(&mut d, 7, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 0), (None, vec![]));
        assert_eq!(told_of(&mut d, 7, WM_CLOSE, 0, 0), (Some(0), vec![]));
        assert_eq!(told_of(&mut d, 7, WAKE, 0, 0), (Some(0), vec![]));
        assert_eq!(told_of(&mut d, 7, SHOW, 0, 0), (Some(0), vec![Ev::Show]));
        // A test is not the installed copy, so it goes when asked to.
        assert_eq!(told_of(&mut d, 7, QUIT, 0, 0), (Some(0), vec![Ev::Quit]));
        assert_eq!(told_of(&mut d, 7, WM_ENDSESSION, 1, 0), (Some(0), vec![Ev::End]));
        assert_eq!(told_of(&mut d, 7, WM_ENDSESSION, 0, 0), (None, vec![]));
        // These go to every window of ours, and only the one that listens takes them.
        for (m, e) in [
            (RESTART, Ev::Restart),
            (PIN, Ev::Pin),
            (WM_SETTINGCHANGE, Ev::Settings),
            (WM_DISPLAYCHANGE, Ev::Display),
            (WM_DPICHANGED, Ev::Display),
            (0xC001, Ev::Explorer),
            (0xC002, Ev::Quit),
            (0xC003, Ev::HandOver),
        ] {
            assert_eq!(told_of(&mut d, 7, m, 0, 0), (Some(0), vec![e]), "{m:#x}");
            assert_eq!(told_of(&mut d, 1, m, 0, 0), (None, vec![]), "{m:#x} to another window");
        }
        // Who has no number for them takes no message for one of them.
        let mut bare = Desk { ears: 7, ..Default::default() };
        assert_eq!(told_of(&mut bare, 7, 0, 0, 0), (None, vec![]));
        assert_eq!(told_of(&mut d, 7, WM_PAINT, 0, 0), (None, vec![]));
    }
    #[test]
    fn what_is_said_of_power_and_of_the_session() {
        let mut d = Desk { ears: 7, ..Default::default() };
        let power = |d: &mut Desk, w: u32, l: isize| told_of(d, 7, WM_POWERBROADCAST, w as usize, l);
        assert_eq!(power(&mut d, PBT_APMPOWERSTATUSCHANGE, 0), (Some(1), vec![Ev::Power, Ev::Battery]));
        assert_eq!(power(&mut d, PBT_APMSUSPEND, 0), (Some(1), vec![Ev::Power]));
        // A setting that does not say what it is.
        assert_eq!(power(&mut d, PBT_POWERSETTINGCHANGE, 0), (Some(1), vec![]));
        let setting = |guid: GUID, value: u8| POWERBROADCAST_SETTING { PowerSetting: guid, DataLength: 1, Data: [value] };
        for (guid, value, said) in [
            (DISPLAY, 0, vec![Ev::Asleep(true)]),
            // Dimmed is still seen.
            (DISPLAY, 2, vec![Ev::Asleep(false)]),
            (CABLE, 1, vec![Ev::Battery]),
            (FULL, 80, vec![Ev::Battery]),
            (GUID::from_u128(1), 0, vec![]),
        ] {
            let s = setting(guid, value);
            assert_eq!(power(&mut d, PBT_POWERSETTINGCHANGE, &s as *const _ as isize), (Some(1), said), "{value}");
        }
        for (w, e) in [(WTS_SESSION_LOCK, Ev::Locked(true)), (WTS_SESSION_UNLOCK, Ev::Locked(false)), (99, Ev::Power)] {
            assert_eq!(told_of(&mut d, 7, WM_WTSSESSION_CHANGE, w as usize, 0), (Some(0), vec![e]));
        }
        assert_eq!(told_of(&mut d, 1, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as usize, 0), (None, vec![]));
    }
    #[test]
    fn places_left_of_the_main_screen_are_negative() {
        let mut d = Desk::default();
        d.hear(1, WM_LBUTTONDOWN, 0, ((-7i16 as u16 as isize) << 16) | (-3i16 as u16 as isize));
        assert_eq!(d.line, [Ev::Press(Button::Left, -3, -7)]);
    }
}
