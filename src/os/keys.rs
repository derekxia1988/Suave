//! The keys Suave answers instead of Windows, by a low level hook on a thread of its own: typing has to stay immediate whatever
//! the rest of the program does.
pub mod bindings;
use super::Post;
use crate::tile::Way;
use crate::tiles::Do;
use bindings::Binding;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// The Windows key, pressed and released alone.
    Win,
    /// Win+S and Win+Q
    Search,
    /// Win+A
    Quick,
    /// Win+N
    News,
    /// Win+/, whichever key types the "/": the sheet of all shortcuts.
    Sheet,
    /// Win+X: the menu of the bar.
    Menu,
    /// Win+Shift+1 to 9: one more window of that app.
    More(usize),
    /// No key of ours: what went by may have changed the keyboard layout.
    Tongue,
    /// Win+1 to 9, counted from 0.
    App(usize),
    /// Win+Ctrl+Left and Right: -1 or 1
    Desk(i32),
    /// Win+Tab: all desktops at once.
    Overview,
    /// Alt+Tab, pressed once or repeated while Alt is held; backwards with Shift.
    Next,
    Back,
    /// Arrows or wheel while Alt+Tab is going on: across and down.
    Step(i32, i32),
    /// Alt was released.
    Choose,
    /// Escape while Alt+Tab is going on. Also when we find that Alt was released where we could not see it: too late to choose.
    Cancel,
    /// Delete or W while Alt+Tab is going on: close that window.
    Close,
    /// Q while Alt+Tab is going on: close every window of that app.
    Quit,
    /// M while Alt+Tab is going on: that window goes down into the dock.
    Small,
    /// Alt and the key above Tab: the next window of the app in front, or with Shift the one before.
    Same(i32),
    /// Win+D: the windows go aside and the desktop is seen, or they come back.
    Desktop,
    Louder,
    Quieter,
    Mute,
    /// Only while windows tile.
    Tile(Do),
    /// Win+T: windows tile, or not.
    Tiling,
}
/// Which of them to take; the others go to Windows untouched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Take {
    pub changes: Vec<Binding>,
    /// Win alone, Win+S/Q/A/N, Win+/ and Win+digits.
    pub win: bool,
    pub desks: bool,
    pub tab: bool,
    pub volume: bool,
    /// Win+Tab.
    pub overview: bool,
    /// Say when the keyboard layout may have changed. Nothing is kept from Windows for it.
    pub tongue: bool,
    /// Win+arrows, alone, with Shift and with Alt, and Win+F, M and W: for windows that tile.
    pub tile: bool,
}

const LWIN: u16 = VK_LWIN.0;
const RWIN: u16 = VK_RWIN.0;
const SHIFT: u16 = VK_SHIFT.0;
const CTRL: u16 = VK_CONTROL.0;
const ALT: u16 = VK_MENU.0;
const LALT: u16 = VK_LMENU.0;
const RALT: u16 = VK_RMENU.0;
/// Assigned to nothing. Between the press and the release of Win or Alt it tells Windows that this was not Win or Alt alone.
const BLANK: u16 = 0xE8;
/// A held key repeats within a second at the slowest setting of Windows; after longer than this it was pressed anew.
const REPEAT: u32 = 1200;
/// Leave the chosen window in sight even when the wheel spins freely.
pub(crate) const WHEEL_MS: u32 = 30;

/// Touchpads send pieces of a click. Forget the remainder when the direction changes.
pub(crate) fn wheel_clicks(wheel: &mut i32, d: i32) -> i32 {
    if wheel.signum() != d.signum() {
        *wheel = 0;
    }
    *wheel += d;
    let clicks = *wheel / 120;
    *wheel %= 120;
    clicks
}

/// What to do about one stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Answer {
    /// Windows and the programs do not get to see it.
    keep: bool,
    /// They see `BLANK` pressed and released instead ...
    blank: bool,
    /// ... and then this stroke after all.
    after: bool,
    /// The first is about something that ended unseen, the second about this stroke.
    post: [Option<Key>; 2],
}

/// Decides about each stroke. Modifiers are never kept from Windows, so Windows always knows the truth about them, also about what
/// happened where the hook sees nothing. That is why they are asked for (`held`) and not counted here.
#[derive(Default)]
struct Machine {
    take: Take,
    /// Keys whose press Windows has not seen, a bit each.
    ours: [u64; 4],
    /// The key pressed last, the only one that can repeat, and when that was.
    last: Option<(u16, u32)>,
    /// Win is down and no key but modifiers has been pressed since; true if not even those.
    win: Option<bool>,
    /// Alt+Tab is going on.
    tabbing: bool,
    /// Remainder after scrolling. A held Tab must not repeat over the choice made by the wheel.
    wheel: Option<i32>,
    wheel_at: Option<u32>,
    /// Win+Space went by: Windows shows its list of layouts until Win is let go.
    spaced: bool,
    /// The key that types "/" on the keyboard in use, and whether it takes Shift there. Zero: not asked, as on an American one.
    slash: (u16, bool),
    /// The window in front is none of those that tile.
    loose: bool,
    /// The stroke is that of the key above Tab, on a keyboard where Alt with it means nothing else.
    above: bool,
    /// The app in front has another window on this desktop for that key to go to. Where it has none the key is the program's.
    peers: bool,
}
impl Machine {
    fn set(&mut self, take: Take) {
        self.tabbing &= take.tab;
        self.take = take;
    }
    fn is_ours(&self, vk: u16) -> bool {
        self.ours[vk as usize >> 6 & 3] >> (vk & 63) & 1 != 0
    }
    fn mark(&mut self, vk: u16, on: bool) {
        let (part, bit) = (&mut self.ours[vk as usize >> 6 & 3], 1 << (vk & 63));
        *part = if on { *part | bit } else { *part & !bit };
    }
    /// Has Alt been released behind our back?
    fn look(&mut self, held: &dyn Fn(u16) -> bool) -> Option<Key> {
        let lost = self.tabbing && !held(ALT);
        self.tabbing &= !lost;
        lost.then_some(Key::Cancel)
    }
    fn scroll(&mut self, d: i32, at: u32, held: &dyn Fn(u16) -> bool) -> Answer {
        let lost = self.look(held);
        let mut a = Answer { keep: self.tabbing, post: [lost, None], ..Default::default() };
        if self.tabbing {
            let clicks = wheel_clicks(self.wheel.get_or_insert(0), d);
            if clicks != 0 && self.wheel_at.is_none_or(|last| at.wrapping_sub(last) >= WHEEL_MS) {
                self.wheel_at = Some(at);
                a.post[1] = Some(Key::Step(-clicks.signum(), 0));
            }
        }
        a
    }
    /// `held`: does Windows think this key was down before this stroke? `game`: is a full-screen game in front?
    fn stroke(&mut self, vk: u16, up: bool, at: u32, held: &dyn Fn(u16) -> bool, game: &dyn Fn() -> bool) -> Answer {
        if up {
            self.release(vk, held)
        } else {
            self.press(vk, at, held, game)
        }
    }
    /// Is this the end of Alt+Shift or Ctrl+Shift, which change the layout, or of Win after Space?
    fn changes_tongue(&mut self, vk: u16, held: &dyn Fn(u16) -> bool) -> bool {
        self.take.tongue
            && match vk {
                SHIFT | 0xA0 | 0xA1 => held(ALT) || held(CTRL),
                ALT | CTRL | 0xA2..=0xA5 => held(SHIFT),
                LWIN | RWIN => std::mem::take(&mut self.spaced),
                _ => false,
            }
    }
    fn release(&mut self, vk: u16, held: &dyn Fn(u16) -> bool) -> Answer {
        let tongue = self.changes_tongue(vk, held);
        let mut a = Answer::default();
        if self.last.is_some_and(|(k, _)| k == vk) {
            self.last = None;
        }
        if self.is_ours(vk) {
            self.mark(vk, false);
            // If Windows did see it go down, elsewhere and after we took it, it has to see it come up too.
            a.keep = !held(vk);
        } else if let (LWIN | RWIN, Some(alone), true) = (vk, self.win, self.take.win) {
            self.win = None;
            a = Answer { keep: true, blank: true, after: true, post: [None, alone.then_some(Key::Win)] };
        } else if self.tabbing && matches!(vk, ALT | LALT | RALT) && !(vk == LALT && held(RALT) || vk == RALT && held(LALT)) {
            self.tabbing = false;
            a.post[1] = Some(Key::Choose);
        }
        if tongue {
            a.post[0] = Some(Key::Tongue);
        }
        a
    }
    fn press(&mut self, vk: u16, at: u32, held: &dyn Fn(u16) -> bool, game: &dyn Fn() -> bool) -> Answer {
        let lost = self.look(held);
        let again = self.last.is_some_and(|(k, t)| k == vk && at.wrapping_sub(t) < REPEAT);
        if vk != BLANK {
            // Our own way to earn the keyboard comes between a key that is held and its repeats, and is none of the person's.
            self.last = Some((vk, at));
        }
        let pass = Answer { post: [lost, None], ..Default::default() };
        if held(vk) {
            // Windows has it already: a repeat of something that was let through.
            return pass;
        }
        if matches!(vk, SHIFT | CTRL | ALT | LWIN | RWIN | 0xA0..=0xA5) {
            let win = matches!(vk, LWIN | RWIN);
            let others = [held(SHIFT), held(CTRL), held(ALT), held(LWIN) || held(RWIN)];
            let this = match vk {
                SHIFT | 0xA0 | 0xA1 => 0,
                CTRL | 0xA2 | 0xA3 => 1,
                ALT | 0xA4 | 0xA5 => 2,
                _ => 3,
            };
            // All four together are the Office key of some keyboards, and that has a meaning of its own.
            let office = (0..4).all(|k| k == this || others[k]);
            self.win = (!office && (win || self.win.is_some())).then_some(win && others == [false; 4]);
            return pass;
        }
        self.win = None;
        let again = again && self.is_ours(vk);
        let switching = |k: &Key| matches!(k, Key::Next | Key::Back | Key::Step(..) | Key::Choose | Key::Cancel | Key::Close | Key::Quit | Key::Small);
        let key = self.meaning(vk, held).filter(|k| switching(k) || again || !game());
        if again {
            // Kept until it is released, even if Win is up by now: otherwise the S of Win+S would be typed into the search field.
            let more = key.filter(|k| match k {
                Key::Next | Key::Back => self.wheel.is_none(),
                _ => matches!(k, Key::Step(..) | Key::Same(_) | Key::Louder | Key::Quieter | Key::Tile(Do::Grow(_))),
            });
            return Answer { keep: true, post: [lost, more], ..Default::default() };
        }
        self.mark(vk, key.is_some());
        let Some(key) = key else {
            if self.take.tongue && vk == VK_SPACE.0 && (held(LWIN) || held(RWIN)) {
                self.spaced = true;
                return Answer { post: [lost, Some(Key::Tongue)], ..Default::default() };
            }
            return pass;
        };
        match key {
            Key::Next | Key::Back => {
                if !self.tabbing {
                    self.wheel_at = None;
                }
                self.tabbing = true;
                self.wheel = None;
            }
            Key::Cancel => self.tabbing = false,
            _ => {}
        }
        // Every time and not just the first: there may have been a press of Win or Shift in between that we did not see.
        let blank = [LWIN, RWIN, ALT, CTRL, SHIFT].iter().any(|k| held(*k));
        Answer { keep: true, blank, after: false, post: [lost, Some(key)] }
    }
    /// What a key that is not a modifier stands for right now. Asks as little as possible: this runs for every letter that is typed.
    fn meaning(&self, vk: u16, held: &dyn Fn(u16) -> bool) -> Option<Key> {
        let take = &self.take;
        if take.changes.is_empty() || self.tabbing {
            return self.usual(vk, held);
        }
        for b in &take.changes {
            if b.vk != 0 && b.vk == vk && b.hooked() && b.pressed(held) {
                return match b.key {
                    Key::Tile(_) if !take.tile => None,
                    Key::Overview if !take.overview => None,
                    key => Some(key),
                };
            }
        }
        self.usual(vk, held).filter(|key| !take.changes.iter().any(|b| b.key == *key))
    }
    fn usual(&self, vk: u16, held: &dyn Fn(u16) -> bool) -> Option<Key> {
        let (take, win) = (&self.take, || held(LWIN) || held(RWIN));
        // By its place on the keyboard and not by what is written on it. With Ctrl it is AltGr, which types a letter there.
        if self.above && (self.tabbing || self.peers) && take.tab && held(ALT) && !held(CTRL) && !win() {
            let on = if held(SHIFT) { -1 } else { 1 };
            return Some(match self.tabbing {
                // In the switcher it goes the other way than Tab.
                true if on > 0 => Key::Back,
                true => Key::Next,
                false => Key::Same(on),
            });
        }
        if self.tabbing {
            match VIRTUAL_KEY(vk) {
                VK_TAB => {}
                VK_LEFT => return Some(Key::Step(-1, 0)),
                VK_RIGHT => return Some(Key::Step(1, 0)),
                VK_UP => return Some(Key::Step(0, -1)),
                VK_DOWN => return Some(Key::Step(0, 1)),
                VK_ESCAPE => return Some(Key::Cancel),
                VK_DELETE | VK_W => return Some(Key::Close),
                VK_Q => return Some(Key::Quit),
                VK_M => return Some(Key::Small),
                _ => {}
            }
        }
        // "/" has a key of its own on few keyboards: on German ones it is Shift+7, where Win+7 alone stays the seventh app. The one of
        // the number pad is the same everywhere.
        let (slash, shifted) = if self.slash.0 == 0 { (VK_OEM_2.0, false) } else { self.slash };
        let key = match VIRTUAL_KEY(vk) {
            _ if take.win && (vk == VK_DIVIDE.0 || vk == slash && (!shifted || held(SHIFT))) => {
                return (win() && !held(CTRL) && !held(ALT)).then_some(Key::Sheet);
            }
            VIRTUAL_KEY(n @ 0x31..=0x39) if take.win && held(SHIFT) => {
                return (win() && !held(CTRL) && !held(ALT)).then_some(Key::More(n as usize - 0x31));
            }
            VK_TAB if take.overview && !self.tabbing && win() && !held(SHIFT) && !held(CTRL) && !held(ALT) => return Some(Key::Overview),
            VK_TAB if take.tab => {
                // Ctrl+Alt+Tab and Win+Tab are something else, and AltGr is Ctrl+Alt.
                let ours = self.tabbing || held(ALT) && !held(CTRL) && !win();
                return ours.then(|| if held(SHIFT) { Key::Back } else { Key::Next });
            }
            VK_VOLUME_UP if take.volume => return Some(Key::Louder),
            VK_VOLUME_DOWN if take.volume => return Some(Key::Quieter),
            VK_VOLUME_MUTE if take.volume => return Some(Key::Mute),
            VK_LEFT | VK_RIGHT if take.desks && (held(CTRL) || !take.tile) => {
                let ours = win() && held(CTRL) && !held(SHIFT) && !held(ALT);
                return ours.then_some(Key::Desk(if vk == VK_LEFT.0 { -1 } else { 1 }));
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if take.tile && !self.loose && win() && !held(CTRL) => {
                let way = match VIRTUAL_KEY(vk) {
                    VK_LEFT => Way::Left,
                    VK_RIGHT => Way::Right,
                    VK_UP => Way::Up,
                    _ => Way::Down,
                };
                return match (held(SHIFT), held(ALT)) {
                    (false, false) => Some(Key::Tile(Do::Go(way))),
                    (true, false) => Some(Key::Tile(Do::Move(way))),
                    (false, true) => Some(Key::Tile(Do::Grow(way))),
                    _ => None,
                };
            }
            VK_F | VK_M | VK_W if take.tile && win() && !held(SHIFT) && !held(CTRL) && !held(ALT) => {
                return Some(Key::Tile(match VIRTUAL_KEY(vk) {
                    VK_F => Do::Float,
                    VK_M => Do::Fill,
                    _ => Do::Close,
                }));
            }
            VK_S | VK_Q => Key::Search,
            VK_D => Key::Desktop,
            VK_A => Key::Quick,
            VK_N => Key::News,
            VK_X => Key::Menu,
            VK_T => Key::Tiling,
            VIRTUAL_KEY(n @ 0x31..=0x39) => Key::App(n as usize - 0x31),
            _ => return None,
        };
        (take.win && win() && !held(SHIFT) && !held(CTRL) && !held(ALT)).then_some(key)
    }
}

/// Our own strokes, which come by the hook as well, are known by this.
const MARK: usize = 0x5375_6176;
/// Other people's keys are none of the business of a test.
#[cfg(test)]
const TEST: usize = 0x7465_7374;
/// To our thread: `WISH` has changed; the hook may be gone.
const CHANGED: u32 = WM_APP;
const RENEW: u32 = WM_APP + 1;

/// What is wanted, for the thread to pick up.
struct Wish {
    take: Take,
    post: Option<Post<Key>>,
    /// A thread is there or on its way ...
    alive: bool,
    /// ... and can be sent messages.
    thread: u32,
}
static WISH: Mutex<Wish> = Mutex::new(Wish {
    take: Take { changes: Vec::new(), win: false, desks: false, tab: false, volume: false, overview: false, tongue: false, tile: false },
    post: None,
    alive: false,
    thread: 0,
});

struct Live {
    machine: Machine,
    post: Post<Key>,
    hook: Option<HHOOK>,
    mouse: Option<HHOOK>,
}
impl Live {
    /// Put the hook in (again). The new one comes first, so that there is no moment without.
    fn renew(&mut self) {
        let new = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(None).ok().map(Into::into), 0) }.ok();
        if new.is_some() {
            unhook(&mut self.hook);
            self.hook = new;
        }
    }
    /// Only while choosing, also when the pointer is over another program.
    fn watch_wheel(&mut self) {
        if !self.machine.tabbing {
            unhook(&mut self.mouse);
        } else if self.mouse.is_none() && self.hook.is_some() {
            self.mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(None).ok().map(Into::into), 0) }.ok();
        }
    }
}
fn unhook(hook: &mut Option<HHOOK>) {
    if let Some(h) = hook.take() {
        // Fails if Windows has thrown it out, which is why we may be here.
        let _ = unsafe { UnhookWindowsHookEx(h) };
    }
}
thread_local! {
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
}
/// Windows calls back into this thread at odd moments; whoever comes while it is taken gets nothing instead of a panic.
fn live<T>(f: impl FnOnce(&mut Live) -> T) -> Option<T> {
    LIVE.with(|l| {
        let mut slot = l.try_borrow_mut().ok()?;
        let l = slot.as_mut()?;
        let result = f(l);
        l.watch_wheel();
        Some(result)
    })
}

fn held(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}
/// What `VkKeyScanExW` says about a sign: the key, and in the high byte what has to be held, 1 for Shift. A sign that is not there, or
/// only with Ctrl or AltGr, which go with other things here: as on an American keyboard. So too where it is a digit or a letter without
/// Shift, as on the Thai 2: Win with those keeps its own meaning.
fn key_of(found: i16) -> (u16, bool) {
    let (vk, shift) = (found as u16 & 0xFF, found >> 8);
    match shift {
        0 if !(0x30..=0x5A).contains(&vk) => (vk, false),
        1 => (vk, true),
        _ => (0, false),
    }
}
/// Where "/" is for the window in front. Cheap enough for a hook: nothing here waits for anybody.
fn layout_slash() -> (u16, bool) {
    unsafe { key_of(VkKeyScanExW(u16::from(b'/'), GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)))) }
}
/// Written by whoever looks at the windows, and read by the hook without waiting for anybody.
static PEERS: AtomicBool = AtomicBool::new(false);
/// Whether the app in front has two windows or more on this desktop.
pub fn peers(there: bool) {
    PEERS.store(there, Relaxed);
}
/// The key above Tab, by where it is on the keyboard.
const ABOVE_TAB: u32 = 0x29;
/// Japanese keyboards switch the way of writing with Alt and that key, so there it stays Windows' own.
fn japanese(layout: usize) -> bool {
    layout & 0x3FF == 0x11
}
fn layout_in_front() -> usize {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)).0 as usize }
}
/// Windows has an opinion about that for its own notifications. Asked only when there is something to take.
fn game() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}
fn stroke_of(vk: u16, scan: u32, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan as u16, dwFlags: flags, time: 0, dwExtraInfo: MARK } } }
}
/// `BLANK` pressed and released, and the release of the key that was struck.
fn in_its_place(k: &KBDLLHOOKSTRUCT) -> [INPUT; 3] {
    let far = if k.flags.contains(LLKHF_EXTENDED) { KEYEVENTF_EXTENDEDKEY } else { Default::default() };
    [stroke_of(BLANK, 0, Default::default()), stroke_of(BLANK, 0, KEYEVENTF_KEYUP), stroke_of(k.vkCode as u16, k.scanCode, KEYEVENTF_KEYUP | far)]
}
/// Is this stroke kept from Windows?
fn answer(k: &KBDLLHOOKSTRUCT) -> bool {
    // Past the time Windows allows a hook (300 ms), it may have been thrown out without a word.
    if !k.flags.contains(LLKHF_INJECTED) && unsafe { GetTickCount() }.wrapping_sub(k.time) as i32 > 250 {
        let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), RENEW, WPARAM(0), LPARAM(0)) };
    }
    // Asked when Win goes down, so that it is there for whatever follows.
    let slash = (matches!(k.vkCode as u16, LWIN | RWIN) && !k.flags.contains(LLKHF_UP)).then(layout_slash);
    let arrow = matches!(VIRTUAL_KEY(k.vkCode as u16), VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) && !k.flags.contains(LLKHF_UP);
    let loose = (arrow && (held(LWIN) || held(RWIN))).then(crate::tiles::loose);
    let above = k.scanCode == ABOVE_TAB && !k.flags.contains(LLKHF_EXTENDED) && !k.flags.contains(LLKHF_UP) && held(ALT) && !japanese(layout_in_front());
    let Some((a, post)) = live(|l| {
        (l.machine.above, l.machine.peers) = (above, PEERS.load(Relaxed));
        l.machine.slash = slash.unwrap_or(l.machine.slash);
        l.machine.loose = loose.unwrap_or(l.machine.loose);
        let a = l.machine.stroke(k.vkCode as u16 & 0xFF, k.flags.contains(LLKHF_UP), k.time, &held, &game);
        (a, a.post.iter().any(Option::is_some).then(|| l.post.clone()))
    }) else {
        return false;
    };
    let mut keep = a.keep;
    if a.blank {
        let all = in_its_place(k);
        let all = &all[..if a.after { 3 } else { 2 }];
        // These come by the hook before the call returns: nothing may be borrowed here.
        let sent = unsafe { SendInput(all, size_of::<INPUT>() as i32) } as usize;
        // Rather the Start menu than a Windows key that is stuck.
        keep &= !a.after || sent == all.len();
    }
    if let Some(post) = post {
        a.post.into_iter().flatten().for_each(|key| post(key));
    }
    keep
}
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        #[cfg(not(test))]
        let mine = k.dwExtraInfo != MARK;
        #[cfg(test)]
        let mine = k.dwExtraInfo == TEST;
        if mine && answer(k) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && w.0 == WM_MOUSEWHEEL as usize {
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        #[cfg(test)]
        if m.dwExtraInfo != TEST {
            return unsafe { CallNextHookEx(None, code, w, l) };
        }
        let d = (m.mouseData >> 16) as i16 as i32;
        if let Some((a, post)) = live(|l| (l.machine.scroll(d, m.time, &held), l.post.clone())) {
            a.post.into_iter().flatten().for_each(|key| post(key));
            if a.keep {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}
/// Another window is in front, or another desktop (the lock screen, a question of UAC): moments at which a release may have been lost.
unsafe extern "system" fn elsewhere(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    // The Start menu, the search or the switcher of Windows in front: a key got past us. Often that is right, in front of a
    // program with higher rights, but it is also the only sign that Windows has thrown the hook out. Doing it at every change
    // would put us before remote desktops and virtual machines, which take keys the same way and for good reason.
    let slipped = matches!(name.as_str(), "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow");
    let lost = live(|l| {
        if slipped {
            l.renew();
        }
        l.machine.look(&held).map(|key| (key, l.post.clone()))
    });
    if let Some((key, post)) = lost.flatten() {
        post(key);
    }
}
/// The thread. Ends when nothing is wanted any more.
fn run() {
    let watch = |event| unsafe { SetWinEventHook(event, event, None, Some(elsewhere), 0, 0, WINEVENT_OUTOFCONTEXT) };
    let mut msg = MSG::default();
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        // Only now can we be sent messages.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    let events = [watch(EVENT_SYSTEM_FOREGROUND), watch(EVENT_SYSTEM_DESKTOPSWITCH)];
    loop {
        if msg.message == CHANGED || msg.message == 0 {
            let mut wish = WISH.lock().unwrap_or_else(PoisonError::into_inner);
            wish.thread = unsafe { GetCurrentThreadId() };
            let Some(post) = wish.post.clone().filter(|_| wish.take != Take::default()) else {
                (wish.alive, wish.thread) = (false, 0);
                break;
            };
            let take = wish.take.clone();
            drop(wish);
            LIVE.with_borrow_mut(|l| {
                let l = l.get_or_insert_with(|| Live { machine: Machine::default(), post: post.clone(), hook: None, mouse: None });
                l.post = post;
                l.machine.set(take);
                l.watch_wheel();
                if l.hook.is_none() {
                    l.renew();
                }
            });
        } else if msg.message == RENEW {
            live(Live::renew);
        }
        if unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 <= 0 {
            break;
        }
        // A message without a number would look like the start.
        msg.message = msg.message.max(1);
    }
    if let Some(mut l) = LIVE.take() {
        unhook(&mut l.mouse);
        unhook(&mut l.hook);
    }
    for e in events.into_iter().filter(|e| !e.is_invalid()) {
        let _ = unsafe { UnhookWinEvent(e) };
    }
}
/// Begin or change; `Take::default()` removes the hook. All other shortcuts with Win (Win+E, Win+L, Win+V, Win+Shift+S, Win+arrows, ...)
/// must work exactly as before, Windows must never think a key is still held, the Start menu must not open when we took the Win key,
/// and the menu bar of the program in front must not light up when we took Alt. The decision for each key is made by a
/// pure state machine without calls to Windows, which is tested with sequences of keys, including lost key-ups (the hook sees
/// nothing on the lock screen and in windows with higher rights). If the hook is thrown out by Windows for being slow, it
/// comes back by itself. While a full-screen game is in front only the Win key and Alt+Tab are taken.
///
/// `post` is called on the thread every key waits for: it must only pass the key on.
pub fn take(what: Take, post: Post<Key>) {
    let mut wish = WISH.lock().unwrap_or_else(PoisonError::into_inner);
    wish.post = (what != Take::default()).then_some(post);
    wish.take = what;
    if wish.alive {
        // One that is still starting reads the wish anyway.
        if wish.thread != 0 {
            let _ = unsafe { PostThreadMessageW(wish.thread, CHANGED, WPARAM(0), LPARAM(0)) };
        }
    } else if wish.post.is_some() {
        wish.alive = true;
        super::spawn("keys", run);
    }
}
/// The strokes for `press`, true for up. A Win or Ctrl that a finger holds already is neither pressed nor released: Windows would take it
/// to be up from then on, and the next arrow of somebody who goes on holding Win+Ctrl would only be an arrow.
fn chord(keys: &[VIRTUAL_KEY], held: &dyn Fn(u16) -> bool) -> Vec<(u16, bool)> {
    let new: Vec<u16> = keys.iter().map(|k| k.0).filter(|k| !(matches!(*k, SHIFT | CTRL | ALT | LWIN | RWIN | 0xA0..=0xA5) && held(*k))).collect();
    new.iter().map(|k| (*k, false)).chain(new.iter().rev().map(|k| (*k, true))).collect()
}
/// Press these keys together and let them go again, for Windows to answer: our own hook lets them pass.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let all = strokes(&chord(keys, &held));
    let sent = unsafe { SendInput(&all, size_of::<INPUT>() as i32) } as usize;
    if let Some(from) = still_to_let_go(sent, all.len()) {
        unsafe { SendInput(&all[from..], size_of::<INPUT>() as i32) };
    }
}
fn strokes(chord: &[(u16, bool)]) -> Vec<INPUT> {
    chord
        .iter()
        .map(|&(vk, up)| {
            // The ones that a full keyboard has twice; without this it would be those of the number pad.
            let far = matches!(vk, LWIN | RWIN | 0xA3 | RALT | 0x21..=0x28 | 0x2D | 0x2E);
            stroke_of(vk, 0, if far { KEYEVENTF_EXTENDEDKEY } else { Default::default() } | if up { KEYEVENTF_KEYUP } else { Default::default() })
        })
        .collect()
}
/// Of so many strokes, downs first, Windows has taken `sent`: whatever went down has to come up again, from the one this says on.
/// Those that never went down are not hurt by it.
fn still_to_let_go(sent: usize, of: usize) -> Option<usize> {
    (sent > 0 && sent < of).then(|| sent.max(of / 2))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    pub const ALL: Take = Take { changes: Vec::new(), win: true, desks: true, tab: true, volume: true, overview: false, tongue: false, tile: false };
    const LSHIFT: u16 = VK_LSHIFT.0;
    const LCTRL: u16 = VK_LCONTROL.0;
    const TAB: u16 = VK_TAB.0;
    const UP: u16 = VK_VOLUME_UP.0;
    const S: u16 = VK_S.0;
    const E: u16 = VK_E.0;

    /// As much of Windows as matters here: which keys it takes to be down, and what it does when Win or Alt was pressed alone.
    #[derive(Default)]
    pub struct Desk {
        machine: Machine,
        down: BTreeSet<u16>,
        /// Pressed, and nothing after it.
        alone: Option<u16>,
        /// Start menus and menu bars that have opened.
        opened: Vec<u16>,
        got: Vec<Key>,
        game: bool,
        now: u32,
    }
    impl Desk {
        pub fn new(take: Take) -> Desk {
            Desk { machine: Machine { take, ..Default::default() }, ..Default::default() }
        }
        /// Say that the strokes to come are those of the key above Tab, as the hook knows from where it is, and that the app in front
        /// has more than one window.
        pub fn above_tab(&mut self, on: bool) {
            (self.machine.above, self.machine.peers) = (on, on);
        }
        fn held(down: &BTreeSet<u16>, vk: u16) -> bool {
            let any = |a: u16, b: u16| down.contains(&a) || down.contains(&b);
            down.contains(&vk) || vk == SHIFT && any(LSHIFT, VK_RSHIFT.0) || vk == CTRL && any(LCTRL, VK_RCONTROL.0) || vk == ALT && any(LALT, RALT)
        }
        /// What gets through to Windows.
        fn windows(&mut self, vk: u16, up: bool) {
            if !up {
                if self.down.insert(vk) {
                    self.alone = matches!(vk, LWIN | RWIN | LALT | RALT).then_some(vk);
                }
            } else if self.down.remove(&vk) && self.alone.take() == Some(vk) {
                self.opened.push(vk);
            }
        }
        fn key(&mut self, vk: u16, up: bool) -> Answer {
            self.now += 10;
            let (down, game) = (self.down.clone(), self.game);
            let a = self.machine.stroke(vk, up, self.now, &|k| Desk::held(&down, k), &|| game);
            if a.blank {
                self.windows(BLANK, false);
                self.windows(BLANK, true);
            }
            if !a.keep || a.after {
                self.windows(vk, up);
            }
            self.got.extend(a.post.into_iter().flatten());
            a
        }
        /// Positive: pressed, negative: released.
        pub fn keys(&mut self, keys: &[i32]) -> Vec<Key> {
            for k in keys {
                self.key(k.unsigned_abs() as u16, *k < 0);
            }
            std::mem::take(&mut self.got)
        }
    }
    const W: i32 = LWIN as i32;
    const A: i32 = LALT as i32;
    const T: i32 = TAB as i32;
    const SH: i32 = LSHIFT as i32;
    const C: i32 = LCTRL as i32;
    const LEFT: i32 = VK_LEFT.0 as i32;
    const RIGHT: i32 = VK_RIGHT.0 as i32;
    const ESC: i32 = VK_ESCAPE.0 as i32;

    #[test]
    fn changed_keys_replace_the_old_ones_until_reset() {
        let changes = bindings::read("quick = 'Win+Alt+K'\nsearch = 'Ctrl+Alt+Space'\nmenu = 'off'\nclose = 'Win+Alt+W'").unwrap();
        let mut d = Desk::new(Take { changes, ..ALL });
        assert_eq!(d.keys(&[W, 65, -65, 83, -83, 81, -81, 88, -88, -W]), []);
        assert_eq!(d.keys(&[W, -W]), [Key::Win]);
        let quick = &[W, A, 75, 75, -75, -A, -W];
        assert_eq!(d.keys(quick), [Key::Quick]);
        assert_eq!(d.keys(&[W, A, SH, 75, -75, -SH, -A, -W]), []);
        d.game = true;
        assert_eq!(d.keys(quick), []);
        d.game = false;
        let close = &[W, A, 87, -87, -A, -W];
        assert_eq!(d.keys(close), []);
        d.machine.take.tile = true;
        assert_eq!(d.keys(close), [Key::Tile(Do::Close)]);
        assert_eq!(d.keys(&[W, 87, -87, -W]), []);
        d.machine.set(ALL);
        assert_eq!(d.keys(quick), []);
        assert_eq!(d.keys(&[W, 65, -65, -W]), [Key::Quick]);
        assert!(d.down.is_empty());
    }

    #[test]
    fn changed_keys_leave_the_new_window_actions_and_the_wheel_working() {
        let changes = bindings::read("quick = 'Win+Alt+K'").unwrap();
        let mut d = Desk::new(Take { changes, ..ALL });
        assert_eq!(d.keys(&[W, 0x44, -0x44, -W]), [Key::Desktop]);
        d.above_tab(true);
        assert_eq!(d.keys(&[A, 0xC0, 0xC0, -0xC0, -A]), [Key::Same(1), Key::Same(1)]);
        d.above_tab(false);
        assert_eq!(d.keys(&[A, T, -T]), [Key::Next]);
        let a = d.machine.scroll(-120, d.now, &|k| Desk::held(&d.down, k));
        assert!(a.keep);
        assert_eq!(a.post, [None, Some(Key::Step(1, 0))]);
        assert_eq!(d.keys(&[0x51, -0x51, 0x4D, -0x4D, -A]), [Key::Quit, Key::Small, Key::Choose]);
        assert!(d.down.is_empty());
    }
    #[test]
    fn win_alone_is_ours_and_with_others_it_is_not() {
        let mut d = Desk::new(ALL);
        assert_eq!(d.keys(&[W, W, W, -W]), [Key::Win]);
        // Win+E, Win+Shift+S, Win+Left, Win+Ctrl+Q, Win+Alt+1
        for keys in [&[W, 69, -69, -W][..], &[W, SH, 83, -83, -SH, -W], &[W, LEFT, -LEFT, -W], &[W, C, 81, -81, -C, -W], &[W, A, 49, -49, -A, -W]] {
            assert_eq!(d.keys(keys), [], "{keys:?}");
        }
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        // Win with a modifier is not Win alone either.
        assert_eq!(d.keys(&[C, W, -W, -C, W, SH, -SH, -W]), []);
        assert_eq!(d.opened, []);
        // The Office key is Windows' own.
        assert_eq!(d.keys(&[C, SH, A, W, -W, -A, -SH, -C]), []);
        assert_eq!(d.opened, [LWIN]);
    }
    #[test]
    fn win_with_our_letters() {
        let mut d = Desk::new(ALL);
        for (vk, key) in [(83, Key::Search), (81, Key::Search), (65, Key::Quick), (78, Key::News), (49, Key::App(0)), (57, Key::App(8))] {
            assert_eq!(d.keys(&[W, vk, vk, vk, -vk, -W]), [key]);
            // Released in the other order, and still repeating after Win is up.
            assert_eq!(d.keys(&[W, vk, -W, vk, vk, -vk]), [key]);
            // On its own it is a letter.
            assert_eq!(d.keys(&[vk, -vk]), []);
        }
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        assert_eq!(d.keys(&[W, 83, -83, 78, -78, -W]), [Key::Search, Key::News]);
        assert_eq!(d.keys(&[W, C, LEFT, -LEFT, RIGHT, -RIGHT, -C, -W]), [Key::Desk(-1), Key::Desk(1)]);
        assert_eq!(d.opened, []);
    }
    /// A panel that opens earns the keyboard with a stroke of its own, and the S is still held.
    #[test]
    fn a_key_that_is_held_opens_a_panel_once() {
        const B: i32 = BLANK as i32;
        for (vk, key) in [(83, Key::Search), (65, Key::Quick), (78, Key::News)] {
            let mut d = Desk::new(ALL);
            assert_eq!(d.keys(&[W, vk, B, -B, vk, vk, vk, -vk, -W]), [key]);
        }
    }
    #[test]
    fn arrows_are_for_windows_that_tile_and_only_then() {
        const UP: i32 = VK_UP.0 as i32;
        let mut d = Desk::new(Take { tile: true, ..ALL });
        assert_eq!(d.keys(&[W, LEFT, -LEFT, UP, -UP, -W]), [Key::Tile(Do::Go(Way::Left)), Key::Tile(Do::Go(Way::Up))]);
        assert_eq!(d.keys(&[W, SH, RIGHT, -RIGHT, -SH, A, RIGHT, -RIGHT, -A, -W]), [Key::Tile(Do::Move(Way::Right)), Key::Tile(Do::Grow(Way::Right))]);
        assert_eq!(d.keys(&[W, 70, -70, 77, -77, 87, -87, -W]), [Key::Tile(Do::Float), Key::Tile(Do::Fill), Key::Tile(Do::Close)]);
        // The desktops keep theirs, and whoever types an arrow alone means an arrow.
        assert_eq!(d.keys(&[W, C, LEFT, -LEFT, -C, -W, LEFT, -LEFT, SH, LEFT, -LEFT, -SH]), [Key::Desk(-1)]);
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        // A game keeps all of them, and Windows does while nothing tiles.
        d.game = true;
        assert_eq!(d.keys(&[W, LEFT, -LEFT, 70, -70, -W]), []);
        assert_eq!(Desk::new(Take { tile: false, ..ALL }).keys(&[W, LEFT, -LEFT, SH, LEFT, -LEFT, -SH, 70, -70, -W]), []);
    }
    #[test]
    fn win_slash_wherever_the_slash_is() {
        const OEM_2: i32 = 0xBF;
        const SEVEN: i32 = 0x37;
        const DIVIDE: i32 = VK_DIVIDE.0 as i32;
        let mut d = Desk::new(ALL);
        // American: the key itself, with Shift as well, which makes it a question mark; held down it is once.
        assert_eq!(d.keys(&[W, OEM_2, OEM_2, OEM_2, -OEM_2, -W]), [Key::Sheet]);
        assert_eq!(d.keys(&[W, SH, OEM_2, -OEM_2, -SH, -W, W, DIVIDE, -DIVIDE, -W]), [Key::Sheet, Key::Sheet]);
        assert_eq!(d.keys(&[OEM_2, -OEM_2, C, W, OEM_2, -OEM_2, -W, -C, W, A, OEM_2, -OEM_2, -A, -W]), []);
        // German: Shift+7. Without Shift it stays the seventh app, and the American key is the "#" there.
        d.machine.slash = (SEVEN as u16, true);
        assert_eq!(d.keys(&[W, SH, SEVEN, -SEVEN, -SH, -W]), [Key::Sheet]);
        assert_eq!(d.keys(&[W, SEVEN, -SEVEN, -W]), [Key::App(6)]);
        assert_eq!(d.keys(&[W, OEM_2, -OEM_2, -W, SH, SEVEN, -SEVEN, -SH]), []);
        assert_eq!(d.keys(&[W, DIVIDE, -DIVIDE, -W]), [Key::Sheet]);
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        // A game keeps it, and so does Windows where the Windows key is not ours.
        d.game = true;
        assert_eq!(d.keys(&[W, DIVIDE, -DIVIDE, -W]), []);
        assert_eq!(Desk::new(Take { win: false, ..ALL }).keys(&[W, OEM_2, -OEM_2, -W]), []);
    }
    #[test]
    fn where_the_layout_has_the_slash() {
        // American, German, a layout without one, one that wants AltGr for it, and the Thai one, where it is the 2 by itself.
        assert_eq!([0x00BF, 0x0137, -1, 0x0638, 0x0032].map(key_of), [(0xBF, false), (0x37, true), (0, false), (0, false), (0, false)]);
    }
    #[test]
    fn the_switcher() {
        let mut d = Desk::new(ALL);
        assert_eq!(d.keys(&[A, T, -T, -A]), [Key::Next, Key::Choose]);
        assert_eq!(d.keys(&[A, T, T, -T, SH, T, -T, -SH, -A]), [Key::Next, Key::Next, Key::Back, Key::Choose]);
        assert_eq!(d.keys(&[A, T, -T, RIGHT, RIGHT, -RIGHT, 87, -87, ESC, -ESC, -A]), [Key::Next, Key::Step(1, 0), Key::Step(1, 0), Key::Close, Key::Cancel]);
        assert_eq!(d.opened, []);
        // Alt on its own still opens the menu bar, AltGr+Tab, Ctrl+Alt+Tab and Win+Tab belong to Windows, and so do the arrows afterwards.
        assert_eq!(d.keys(&[A, -A, C, RALT as i32, T, -T, -(RALT as i32), -C, W, T, -T, -W, A, RIGHT, -RIGHT, ESC, -ESC, -A]), []);
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[LALT][..], 0));
    }
    #[test]
    fn the_wheel_belongs_to_the_switcher_until_alt_is_up_or_escape_is_pressed() {
        let mut d = Desk::new(ALL);
        let scroll = |d: &mut Desk, delta| {
            d.now += WHEEL_MS;
            let a = d.machine.scroll(delta, d.now, &|k| Desk::held(&d.down, k));
            (a.keep, a.post.into_iter().flatten().next())
        };
        assert_eq!(d.keys(&[A]), []);
        assert_eq!(scroll(&mut d, -120), (false, None));
        assert_eq!(d.keys(&[T]), [Key::Next]);
        assert_eq!(scroll(&mut d, -240), (true, Some(Key::Step(1, 0))));
        assert_eq!(d.keys(&[T, T, -T]), []);
        assert_eq!(d.keys(&[T, -T]), [Key::Next]);
        assert_eq!(scroll(&mut d, 90), (true, None));
        assert_eq!(scroll(&mut d, 30), (true, Some(Key::Step(-1, 0))));
        assert_eq!(scroll(&mut d, 60), (true, None));
        assert_eq!(scroll(&mut d, -90), (true, None));
        assert_eq!(scroll(&mut d, -30), (true, Some(Key::Step(1, 0))));
        assert_eq!(scroll(&mut d, -60), (true, None));
        assert_eq!(d.keys(&[-A]), [Key::Choose]);
        assert_eq!(scroll(&mut d, -120), (false, None));
        assert_eq!(d.keys(&[A, T, -T]), [Key::Next]);
        assert_eq!(scroll(&mut d, -60), (true, None));
        assert_eq!(d.keys(&[ESC, -ESC]), [Key::Cancel]);
        assert_eq!(scroll(&mut d, 120), (false, None));
        assert_eq!(d.keys(&[T, -T]), [Key::Next]);
        d.down.clear();
        assert_eq!(scroll(&mut d, 120), (false, Some(Key::Cancel)));
        assert_eq!(scroll(&mut d, 120), (false, None));
    }
    #[test]
    fn a_spinning_wheel_steps_once_per_interval_without_a_backlog() {
        let mut d = Desk::new(ALL);
        assert_eq!(d.keys(&[A, T, -T]), [Key::Next]);
        let start = u32::MAX - 50;
        for ms in 0..=3 * WHEEL_MS {
            let a = d.machine.scroll(-1200, start.wrapping_add(ms), &|_| true);
            assert!(a.keep);
            assert_eq!(a.post, [None, (ms % WHEEL_MS == 0).then_some(Key::Step(1, 0))]);
        }
        let last = start.wrapping_add(3 * WHEEL_MS);
        assert_eq!(d.machine.scroll(120, last + 1, &|_| true).post, [None, None]);
        assert_eq!(d.machine.scroll(90, last + WHEEL_MS - 1, &|_| true).post, [None, None]);
        assert_eq!(d.machine.scroll(30, last + WHEEL_MS, &|_| true).post, [None, Some(Key::Step(-1, 0))]);
        assert_eq!(d.keys(&[-A, A, T, -T]), [Key::Choose, Key::Next]);
        assert_eq!(d.machine.scroll(-120, last + WHEEL_MS + 1, &|_| true).post, [None, Some(Key::Step(1, 0))]);
    }
    #[test]
    fn alt_and_the_key_above_tab_go_through_the_windows_of_an_app() {
        const GRAVE: i32 = 0xC0;
        let mut d = Desk::new(ALL);
        d.above_tab(true);
        // Held it goes on, and the menu bar stays where it is.
        assert_eq!(d.keys(&[A, GRAVE, GRAVE, -GRAVE, -A]), [Key::Same(1), Key::Same(1)]);
        assert_eq!(d.keys(&[A, SH, GRAVE, -GRAVE, -SH, -A]), [Key::Same(-1)]);
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        // Without Alt it is typed, with AltGr it types another sign, and with Win it is Windows' own.
        assert_eq!(d.keys(&[GRAVE, -GRAVE, C, RALT as i32, GRAVE, -GRAVE, -(RALT as i32), -C, W, A, GRAVE, -GRAVE, -A, -W]), []);
        // A game keeps it.
        d.game = true;
        assert_eq!(d.keys(&[A, GRAVE, -GRAVE, -A]), []);
        d.game = false;
        // In the switcher it goes the other way than Tab.
        d.above_tab(false);
        d.keys(&[A, T, -T]);
        d.above_tab(true);
        assert_eq!(d.keys(&[GRAVE, -GRAVE, SH, GRAVE, -GRAVE, -SH]), [Key::Back, Key::Next]);
        d.above_tab(false);
        assert_eq!(d.keys(&[-A]), [Key::Choose]);
        // Where the app in front has one window only, the key is the program's own: some have a use for it. In the switcher it is ours
        // all the same.
        d.above_tab(true);
        d.machine.peers = false;
        assert_eq!(d.keys(&[A, GRAVE, -GRAVE, -A]), []);
        d.above_tab(false);
        d.keys(&[A, T, -T]);
        d.machine.above = true;
        assert_eq!(d.keys(&[GRAVE, -GRAVE]), [Key::Back]);
        d.above_tab(false);
        d.keys(&[-A]);
        // Whatever sign is on it: it is the place on the keyboard, and Japanese keyboards keep it.
        assert!(japanese(0x0411_0411) && japanese(0x0409_0411) && !japanese(0x0407_0407) && !japanese(0x0411_0409));
        assert_eq!(Desk::new(Take { tab: false, ..ALL }).keys(&[A, GRAVE, -GRAVE, -A]), []);
    }
    #[test]
    fn q_and_m_are_for_the_switcher() {
        let mut d = Desk::new(ALL);
        let (q, m) = (i32::from(VK_Q.0), i32::from(VK_M.0));
        assert_eq!(d.keys(&[A, T, -T, q, -q, m, -m, -A]), [Key::Next, Key::Quit, Key::Small, Key::Choose]);
        // A game leaves the switcher all of its keys, and outside it they are letters.
        d.game = true;
        assert_eq!(d.keys(&[A, T, -T, q, -q, m, -m, -A, q, -q, A, m, -m, -A]), [Key::Next, Key::Quit, Key::Small, Key::Choose]);
        assert!(d.down.is_empty());
    }
    #[test]
    fn win_and_tab_show_all_desktops() {
        let mut d = Desk::new(Take { overview: true, ..ALL });
        // Held, it is still once; and the Start menu stays where it is.
        assert_eq!(d.keys(&[W, T, T, T, -T, -W]), [Key::Overview]);
        assert_eq!(d.keys(&[W, T, -W, -T]), [Key::Overview]);
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        // With more keys it is something else, and Alt+Tab is what it was.
        assert_eq!(d.keys(&[W, SH, T, -T, -SH, -W, W, C, T, -T, -C, -W, A, T, -T, -A]), [Key::Next, Key::Choose]);
    }
    #[test]
    fn the_menu_and_one_more_window() {
        let mut d = Desk::new(ALL);
        let (x, two) = (VK_X.0 as i32, 0x32);
        assert_eq!(d.keys(&[W, x, x, -x, -W]), [Key::Menu]);
        assert_eq!(d.keys(&[W, SH, two, -two, -SH, -W]), [Key::More(1)]);
        assert_eq!((d.opened.as_slice(), d.down.len()), (&[][..], 0));
        let d_key = VK_D.0 as i32;
        assert_eq!(d.keys(&[W, d_key, d_key, -d_key, -W]), [Key::Desktop]);
        // With Ctrl it makes a new desktop, which is Windows' own.
        assert_eq!(d.keys(&[d_key, -d_key, W, C, d_key, -d_key, -C, -W]), []);
        // With more keys they are Windows' own, and X by itself is a letter.
        assert_eq!(d.keys(&[x, -x, W, SH, x, -x, -SH, -W, W, C, x, -x, -C, -W, W, C, SH, two, -two, -SH, -C, -W]), []);
    }
    #[test]
    fn a_change_of_layout_is_noticed_and_nothing_is_kept() {
        let mut d = Desk::new(Take { tongue: true, ..ALL });
        let space = VK_SPACE.0 as i32;
        // Alt+Shift and Ctrl+Shift, in either order of letting go.
        assert_eq!(d.keys(&[A, SH, -SH, -A]), [Key::Tongue]);
        assert_eq!(d.keys(&[C, SH, -C, -SH]), [Key::Tongue]);
        assert_eq!(d.opened, []);
        // Win+Space: at once, and again when Win is let go. Windows gets every one of those keys.
        assert_eq!(d.keys(&[W, space, -space, -W]), [Key::Tongue, Key::Tongue]);
        assert!(d.down.is_empty() && d.opened.is_empty());
        // Typing capitals and AltGr are no change.
        assert_eq!(d.keys(&[SH, 65, -65, -SH, C, RALT as i32, -(RALT as i32), -C, space, -space]), []);
        // Not asked for, not told.
        assert_eq!(Desk::new(ALL).keys(&[A, SH, -SH, -A, W, space, -space, -W]), []);
    }
    #[test]
    fn only_what_was_asked_for() {
        let mut d = Desk::new(Take { volume: true, ..Default::default() });
        assert_eq!(d.keys(&[W, -W, W, 83, -83, -W, A, T, -T, -A, W, C, LEFT, -LEFT, -C, -W]), []);
        assert_eq!(d.opened, [LWIN]);
        assert_eq!(d.keys(&[UP as i32, UP as i32, -(UP as i32), 173, 173, -173]), [Key::Louder, Key::Louder, Key::Mute]);
        let mut d = Desk { game: true, ..Desk::new(ALL) };
        assert_eq!(d.keys(&[W, 83, -83, -W, UP as i32, -(UP as i32), W, C, LEFT, -LEFT, -C, -W]), []);
        assert_eq!(d.keys(&[W, -W, A, T, -T, -A]), [Key::Win, Key::Next, Key::Choose]);
        // Gone in the middle of it.
        d.keys(&[A, T]);
        d.machine.set(Take::default());
        assert_eq!(d.keys(&[-T, -A]), []);
        assert!(d.down.is_empty());
    }
    #[test]
    fn what_was_released_unseen() {
        let mut d = Desk::new(ALL);
        // Win+L, released on the lock screen; the S afterwards is a letter.
        d.keys(&[W, 76]);
        d.down.clear();
        assert_eq!(d.keys(&[83, -83]), []);
        // Alt released in a window with higher rights.
        assert_eq!(d.keys(&[A, T, -T]), [Key::Next]);
        d.down.clear();
        assert_eq!(d.machine.look(&|_| false), Some(Key::Cancel));
        assert_eq!(d.machine.look(&|_| false), None);
        // We took the S, and its release was lost. Pressed anew where we cannot see it, it has to come up in Windows as well.
        d.keys(&[W, 83, -W]);
        d.windows(S, false);
        assert!(!d.key(S, true).keep);
        // Lost again; much later it is a new press.
        d.keys(&[W, 83, -W]);
        d.now += 5000;
        assert_eq!(d.keys(&[W, 83, -83, -W]), [Key::Search]);
        assert!(d.down.is_empty());
    }

    /// Splitmix: good enough, and the same every time.
    struct Dice(u64);
    impl Dice {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ z >> 31) % n as u64) as usize
        }
    }
    #[test]
    fn whatever_is_pressed_everything_comes_up_again() {
        const KEYS: [u16; 23] = [LWIN, RWIN, LALT, RALT, LSHIFT, LCTRL, TAB, S, E, 0x41, 0x4E, 0x31, 0x39, 0x25, 0x27, 0x26, 0x1B, 0x2E, 0x57, UP, 0xAD, 0x4C, 0xBF];
        for seed in 0..3000 {
            let mut dice = Dice(seed);
            let mut d = Desk::new(ALL);
            // What the fingers hold, the last one repeating.
            let mut fingers: Vec<u16> = vec![];
            // Is a window in front that the hook sees nothing of? Only in every other round.
            let (mut blind, lossy) = (false, seed % 2 == 1);
            // Has the hook seen everything since Win and Alt went down, and did it take something since?
            let (mut whole, mut took) = (true, false);
            // Have all four modifiers been down together? What that opens is not ours.
            let mut four = false;
            let mut started = 0;
            for _ in 0..400 {
                let roll = dice.below(100);
                if lossy && roll < 4 {
                    blind = !blind;
                    whole = false;
                } else if lossy && roll < 6 {
                    let mut on = || dice.below(2) == 0;
                    d.machine.set(Take { win: on(), desks: on(), tab: on(), volume: true, overview: on(), tongue: on(), tile: on(), ..ALL });
                    whole = false;
                } else if roll < 8 {
                    d.now += 3000;
                } else {
                    let (vk, up) = match fingers.last().copied() {
                        Some(k) if roll < 30 => (k, false),
                        Some(_) if roll < 65 || fingers.len() > 4 => (fingers.remove(dice.below(fingers.len())), true),
                        _ => {
                            let k = KEYS[dice.below(KEYS.len())];
                            fingers.retain(|f| *f != k);
                            fingers.push(k);
                            (k, false)
                        }
                    };
                    if fingers.len() == 1 && !up && d.down.is_empty() && !blind {
                        (whole, took, four) = (true, false, false);
                    }
                    let opened = d.opened.len();
                    if blind {
                        d.windows(vk, up);
                    } else {
                        // What was taken before Win or Alt went down has nothing to do with them.
                        took &= up || !matches!(vk, LWIN | RWIN | LALT | RALT);
                        took |= d.key(vk, up).keep && !up;
                    }
                    four |= [SHIFT, CTRL, ALT].iter().all(|m| Desk::held(&d.down, *m)) && (d.down.contains(&LWIN) || d.down.contains(&RWIN));
                    if whole && !blind && d.opened.len() > opened {
                        let k = d.opened[opened];
                        assert!(!matches!(k, LWIN | RWIN) || four || !d.machine.take.win, "seed {seed}: Start opened");
                        assert!(!took, "seed {seed}: {k:x} seen alone after we took a key");
                    }
                    if up && fingers.is_empty() {
                        assert_eq!(d.down.len(), 0, "seed {seed}: stuck {:?}", d.down);
                    }
                }
                started += d.got.drain(..).filter(|k| *k == Key::Win).count();
            }
            while let Some(k) = fingers.pop() {
                d.key(k, true);
            }
            assert!(d.down.is_empty(), "seed {seed}: stuck {:?}", d.down);
            assert!(d.machine.look(&|_| false).is_none() || lossy, "seed {seed}: the switcher is still open");
            assert!(started < 400);
        }
    }
    #[test]
    fn keys_pressed_for_windows_leave_the_fingers_alone() {
        let desk = [VK_LWIN, VK_LCONTROL, VK_RIGHT];
        let (r, all) = (VK_RIGHT.0, chord(&desk, &|_| false));
        assert_eq!(all, [(LWIN, false), (LCTRL, false), (r, false), (r, true), (LCTRL, true), (LWIN, true)]);
        assert_eq!(chord(&desk, &|k| k == LWIN || k == LCTRL), [(r, false), (r, true)]);
        // An arrow that is held repeats, and has to be let go for that.
        assert_eq!(chord(&desk, &|k| k == r), all);
        assert_eq!(chord(&[], &|_| true), []);
    }
    #[test]
    fn a_letter_costs_nothing() {
        let mut m = Machine { take: ALL, ..Default::default() };
        let t = Instant::now();
        for n in 0..1_000_000u32 {
            std::hint::black_box(m.stroke(0x42, n & 1 != 0, n, &|_| false, &|| false));
        }
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    }

    #[test]
    fn a_key_of_ours_that_is_held_repeats_what_can_be_repeated() {
        const UP: i32 = VK_UP.0 as i32;
        const DOWN: i32 = VK_DOWN.0 as i32;
        let mut d = Desk::new(Take { tile: true, ..ALL });
        // Growing goes on for as long as it is held, going to another window does not.
        assert_eq!(d.keys(&[W, A, UP, UP, -UP, -A, -W]), [Key::Tile(Do::Grow(Way::Up)), Key::Tile(Do::Grow(Way::Up))]);
        assert_eq!(d.keys(&[W, DOWN, DOWN, -DOWN, -W]), [Key::Tile(Do::Go(Way::Down))]);
        // With Shift and Alt both it is nothing of ours.
        assert_eq!(d.keys(&[W, A, SH, DOWN, -DOWN, -SH, -A, -W]), []);
        let t = VK_T.0 as i32;
        assert_eq!(d.keys(&[RWIN as i32, t, t, -t, -(RWIN as i32)]), [Key::Tiling]);
        assert_eq!(d.keys(&[RWIN as i32, -(RWIN as i32)]), [Key::Win]);
        // In the switcher every arrow goes on, and Delete closes like W.
        let del = VK_DELETE.0 as i32;
        assert_eq!(
            d.keys(&[A, T, -T, UP, UP, -UP, DOWN, -DOWN, LEFT, -LEFT, del, -del, -A]),
            [Key::Next, Key::Step(0, -1), Key::Step(0, -1), Key::Step(0, 1), Key::Step(-1, 0), Key::Close, Key::Choose]
        );
        assert!(d.down.is_empty() && d.opened.is_empty());
    }
    #[test]
    fn with_two_alts_the_switcher_waits_for_the_last() {
        let mut d = Desk::new(ALL);
        let r = RALT as i32;
        assert_eq!(d.keys(&[A, T, -T, r, -r]), [Key::Next]);
        assert_eq!(d.keys(&[-A]), [Key::Choose]);
    }

    /// A stroke as the hook gets it.
    fn struck(vk: u16, flags: KBDLLHOOKSTRUCT_FLAGS, info: usize) -> KBDLLHOOKSTRUCT {
        KBDLLHOOKSTRUCT { vkCode: vk as u32, scanCode: 0x45, flags, time: unsafe { GetTickCount() }, dwExtraInfo: info }
    }
    /// This thread as the one of the hook, but with no hook in: what is asked for and posted.
    fn as_the_thread(machine: Machine) -> Arc<Mutex<Vec<Key>>> {
        let got = Arc::new(Mutex::new(vec![]));
        let into = got.clone();
        LIVE.set(Some(Live { machine, post: Arc::new(move |k| into.lock().unwrap().push(k)), hook: None, mouse: None }));
        got
    }
    fn hooked(code: i32, k: &KBDLLHOOKSTRUCT) -> isize {
        unsafe { hook(code, WPARAM(0), LPARAM(k as *const _ as isize)) }.0
    }
    /// F24: no finger holds it.
    const FAR: u16 = 0x87;
    #[test]
    fn the_hook_keeps_what_is_ours_and_lets_the_rest_go_by() {
        // Nobody is here: nothing is kept.
        LIVE.set(None);
        assert!(!answer(&struck(FAR, LLKHF_UP, TEST)));
        let mut m = Machine { take: ALL, ..Default::default() };
        m.mark(FAR, true);
        let got = as_the_thread(m);
        let up = struck(FAR, LLKHF_UP | LLKHF_INJECTED, TEST);
        // Not one that is meant for it, and not one that Windows asks it to pass on.
        assert_eq!(hooked(HC_ACTION as i32, &struck(FAR, LLKHF_UP, 0)), 0);
        assert_eq!(hooked(-1, &up), 0);
        // The release of a key whose press Windows never saw.
        assert_eq!(hooked(HC_ACTION as i32, &up), 1);
        assert_eq!(hooked(HC_ACTION as i32, &up), 0);
        assert_eq!(*got.lock().unwrap(), []);
        // Alt has gone where the hook could not see it: said, and the key goes through.
        super::live(|l| l.machine.tabbing = true);
        assert!(!answer(&struck(FAR, LLKHF_INJECTED, TEST)));
        assert_eq!(*got.lock().unwrap(), [Key::Cancel]);
        // When Win goes down the layout in front is asked for, and what was not asked stays.
        super::live(|l| l.machine.slash = (1, true));
        assert!(!answer(&struck(LWIN, LLKHF_UP | LLKHF_INJECTED, TEST)));
        assert_eq!(super::live(|l| l.machine.slash), Some((1, true)));
        LIVE.set(None);
    }
    #[test]
    fn a_hook_that_was_too_slow_asks_to_be_put_in_again() {
        LIVE.set(None);
        let mut m = MSG::default();
        let mut asked = |late: u32, flags| {
            let mut k = struck(FAR, flags, TEST);
            k.time = k.time.wrapping_sub(late);
            answer(&k);
            unsafe { PeekMessageW(&mut m, Some(HWND(-1isize as _)), RENEW, RENEW, PM_REMOVE) }.as_bool()
        };
        assert!(asked(400, LLKHF_UP));
        // In time, or a stroke of a program, which may say any time it likes.
        assert!(!asked(0, LLKHF_UP));
        assert!(!asked(400, LLKHF_UP | LLKHF_INJECTED));
        // A time ahead of the clock is no delay.
        assert!(!asked(u32::MAX - 5000, LLKHF_UP));
    }
    #[test]
    fn another_window_in_front_ends_a_switcher_whose_alt_was_lost() {
        let elsewhere = || unsafe { super::elsewhere(Default::default(), 0, HWND::default(), 0, 0, 0, 0) };
        LIVE.set(None);
        elsewhere();
        let got = as_the_thread(Machine { take: ALL, tabbing: true, ..Default::default() });
        elsewhere();
        elsewhere();
        assert_eq!(*got.lock().unwrap(), [Key::Cancel]);
        // While somebody is at work with it, nothing is done and nothing falls over.
        super::live(|_| assert_eq!(super::live(|_| ()), None)).unwrap();
        LIVE.set(None);
    }
    fn of(i: &INPUT) -> (u16, u32, u32, usize) {
        let k = unsafe { i.Anonymous.ki };
        (k.wVk.0, k.wScan as u32, k.dwFlags.0, k.dwExtraInfo)
    }
    #[test]
    fn a_modifier_alone_is_broken_up_by_a_key_nobody_knows() {
        let (up, far) = (KEYEVENTF_KEYUP.0, KEYEVENTF_EXTENDEDKEY.0);
        let all = in_its_place(&struck(LWIN, LLKHF_EXTENDED, 0)).map(|i| of(&i));
        assert_eq!(all, [(BLANK, 0, 0, MARK), (BLANK, 0, up, MARK), (LWIN, 0x45, up | far, MARK)]);
        assert_eq!(of(&in_its_place(&struck(LALT, Default::default(), 0))[2]), (LALT, 0x45, up, MARK));
    }
    #[test]
    fn the_keys_a_keyboard_has_twice_are_not_taken_for_those_of_the_number_pad() {
        let far = KEYEVENTF_EXTENDEDKEY.0;
        let all: Vec<_> = strokes(&chord(&[VK_LWIN, VK_LSHIFT, VK_LEFT, VK_S], &|_| false)).iter().map(of).collect();
        assert_eq!(all[..4], [(LWIN, 0, far, MARK), (LSHIFT, 0, 0, MARK), (LEFT as u16, 0, far, MARK), (S, 0, 0, MARK)]);
        assert_eq!(all[4..], [(S, 0, 2, MARK), (LEFT as u16, 0, far | 2, MARK), (LSHIFT, 0, 2, MARK), (LWIN, 0, far | 2, MARK)]);
    }
    #[test]
    fn what_windows_took_only_half_of_is_let_go() {
        // Three down and three up.
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|sent| still_to_let_go(sent, 6)), [None, Some(3), Some(3), Some(3), Some(4), Some(5), None]);
        assert_eq!(still_to_let_go(0, 0), None);
    }
    #[test]
    fn nothing_wanted_starts_no_thread() {
        take(Take::default(), Arc::new(|_| {}));
        let wish = WISH.lock().unwrap();
        assert!(!wish.alive && wish.post.is_none());
    }

    /// With the real Windows, for a second or two, only with keys of our own.
    #[test]
    #[ignore]
    fn live() {
        static SEEN: Mutex<Vec<(u16, bool)>> = Mutex::new(vec![]);
        /// Behind ours: what is left for Windows.
        unsafe extern "system" fn behind(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
            let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
            if code == HC_ACTION as i32 && [MARK, TEST].contains(&k.dwExtraInfo) {
                SEEN.lock().unwrap().push((k.vkCode as u16, k.flags.contains(LLKHF_UP)));
            }
            unsafe { CallNextHookEx(None, code, w, l) }
        }
        let got = Arc::new(Mutex::new(vec![]));
        let thread = std::thread::spawn(|| unsafe {
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(behind), GetModuleHandleW(None).ok().map(Into::into), 0).unwrap();
            let end = SetTimer(None, 0, 2500, None);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 && m.message != WM_TIMER {}
            let _ = KillTimer(None, end);
            UnhookWindowsHookEx(h).unwrap();
        });
        std::thread::sleep(Duration::from_millis(100));
        // What a stroke costs that nobody takes, without us and with us. No program knows this key.
        let idle = || {
            let mut i = stroke_of(BLANK, 0, KEYEVENTF_KEYUP);
            i.Anonymous.ki.dwExtraInfo = TEST;
            let t = Instant::now();
            for _ in 0..50 {
                unsafe { SendInput(&[i], size_of::<INPUT>() as i32) };
            }
            t.elapsed() / 50
        };
        let without = idle();
        let into = got.clone();
        let t = Instant::now();
        take(ALL, Arc::new(move |k| into.lock().unwrap().push(k)));
        println!("take: {:?}", t.elapsed());
        std::thread::sleep(Duration::from_millis(100));
        println!("a stroke: {without:?} without us, {:?} with us", idle());
        SEEN.lock().unwrap().clear();
        // All at once, so that nothing the owner of this computer types can get in between.
        let send = |keys: &[i32]| {
            let all: Vec<INPUT> = keys
                .iter()
                .map(|k| {
                    let vk = k.unsigned_abs() as u16;
                    let far = if matches!(vk, LWIN | 0x25 | 0x27 | 0xAD..=0xAF) { KEYEVENTF_EXTENDEDKEY } else { Default::default() };
                    let mut i = stroke_of(vk, 0, far | if *k < 0 { KEYEVENTF_KEYUP } else { Default::default() });
                    i.Anonymous.ki.dwExtraInfo = TEST;
                    i
                })
                .collect();
            let t = Instant::now();
            unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
            let took = t.elapsed();
            std::thread::sleep(Duration::from_millis(60));
            (took, std::mem::take(&mut *got.lock().unwrap()), std::mem::take(&mut *SEEN.lock().unwrap()))
        };
        let blank = [(BLANK, false), (BLANK, true)];
        let win = send(&[W, -W]);
        let search = send(&[W, 83, -83, -W]);
        let tab = send(&[A, T, -T, -A]);
        let loud = send(&[UP as i32, -(UP as i32)]);
        // Win with a key that no program knows: goes through to Windows as it is, and we do not take it for Win alone.
        press(&[VK_LWIN, VIRTUAL_KEY(BLANK)]);
        let own = send(&[]);
        let t = Instant::now();
        let state = game();
        println!("win {win:?}\nsearch {search:?}\ntab {tab:?}\nvolume {loud:?}\ngame: {state} in {:?}", t.elapsed());
        let stuck: Vec<u16> = [LWIN, LALT, TAB, S, BLANK].into_iter().filter(|k| held(*k)).collect();
        take(Take::default(), Arc::new(|_| {}));
        thread.join().unwrap();
        assert!(!WISH.lock().unwrap().alive);
        assert_eq!(stuck, []);
        assert_eq!((win.1, win.2), (vec![Key::Win], [&[(LWIN, false)][..], &blank, &[(LWIN, true)]].concat()));
        assert_eq!((search.1, search.2), (vec![Key::Search], [&[(LWIN, false)][..], &blank, &[(LWIN, true)]].concat()));
        assert_eq!((tab.1, tab.2), (vec![Key::Next, Key::Choose], [&[(LALT, false)][..], &blank, &[(LALT, true)]].concat()));
        assert_eq!((loud.1, loud.2), (vec![Key::Louder], vec![]));
        assert_eq!((own.1, own.2), (vec![], [&[(LWIN, false)][..], &blank, &[(LWIN, true)]].concat()));
    }
}
