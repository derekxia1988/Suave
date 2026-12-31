//! Beads in the place of the buttons of other programs' windows, on a thread of its own: it has to wait for those programs now and then,
//! and the one that draws the shell never may. It sleeps in between, and is not there at all while nobody has asked for it.
//!
//! A program that leaves its buttons to Windows is asked, from outside, to go without them, and a small window of ours with the beads
//! stands where they were. It is clear everywhere but on the beads, and what is clear lets the pointer through: so the title bar
//! around them is still that of the program, to be pulled, or pressed twice.
//!
//! A program that paints its own buttons, as browsers do, is left as it is: nothing takes those away from outside, and beads laid over them
//! would show them again whenever Windows moves the picture of the window. Many can be told to use the title bar of Windows, and get beads.
use crate::base::beads::{Beads, Sheet, Skin, EDGE, STEP};
use crate::base::colour::Colour;
use crate::os::dress::{self, Round, BUTTONS, COLOURS, CORNERS, GLASS, LINE, NIGHT};
use crate::os::window::{class, cloaked, every, speaker, whose};
use crate::theme::oklch;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The strip of Explorer, with its tabs, is 40 high.
const TABS: f32 = 20.0;
/// How far one can be from a bead and still press it.
const TALL: f32 = 15.0;

/// What windows are to look like.
#[derive(Clone, PartialEq, Debug)]
pub struct Wish {
    /// Beads where Windows paints the buttons.
    pub beads: bool,
    /// How round the corners are; nothing leaves them to Windows.
    pub corners: Option<Round>,
    /// The line around a window in our colours, also where there are no beads.
    pub line: bool,
    /// Title bars as Suave is: of glass, or else in its colour where Windows paints them.
    pub titles: Titles,
    /// Suave is of glass.
    pub glass: bool,
    pub skin: Skin,
    /// The same for a strip that is light while ours is dark, or the other way round.
    pub other: Skin,
    pub dark: bool,
    /// Without animations.
    pub still: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Titles {
    Windows,
    Colour,
    Glass,
}
impl Wish {
    /// The line around a window. While Suave is of glass it is the light that runs along the edge of that, between how bright it is above and
    /// below, for Windows has one colour for all of it. Else it is our colour.
    fn rim(&self, front: bool) -> Colour {
        let t = &self.skin;
        match (self.glass, self.dark, front) {
            (true, true, true) => t.ink.mix(t.lit, 0.28),
            (true, true, false) => t.ink.mix(t.lit, 0.76),
            (true, false, true) => Colour::WHITE.mix(t.lit, 0.15),
            (true, false, false) => t.lit.mix(t.chip, 0.6),
            (false, _, true) => t.lit.mix(t.accent, 0.62),
            (false, _, false) => t.chip,
        }
    }
    fn anything(&self) -> bool {
        self.beads || self.corners.is_some() || self.line || self.titles != Titles::Windows
    }
}
/// The colours of a window in Suave's hue. `strength` as for the theme.
pub fn skin(dark: bool, hue: f32, strength: f32) -> Skin {
    let o = |l: f32, c: f32| oklch(l, c * strength, hue);
    if dark {
        Skin {
            lit: o(0.255, 0.016),
            low: o(0.215, 0.013),
            chip: o(0.325, 0.022),
            ink: o(0.95, 0.008),
            soft: o(0.74, 0.014),
            accent: o(0.84, 0.10),
            on_accent: o(0.26, 0.065),
            shut: oklch(0.66, 0.175, 27.0),
        }
    } else {
        Skin {
            lit: o(0.915, 0.012),
            low: o(0.945, 0.007),
            chip: o(0.86, 0.02),
            ink: o(0.22, 0.014),
            soft: o(0.44, 0.018),
            accent: o(0.52, 0.125),
            on_accent: o(0.99, 0.005),
            shut: oklch(0.60, 0.19, 27.0),
        }
    }
}

// ---------------------------------------------------------------- from outside

static ORDER: Mutex<Option<Wish>> = Mutex::new(None);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
/// The window of the thread that takes our messages; 0 while there is none.
static HOME: AtomicIsize = AtomicIsize::new(0);
/// It has made up its mind to end, and hears nothing any more.
static ENDS: AtomicBool = AtomicBool::new(false);
const NEWS: u32 = WM_APP + 1;
const LATER: u32 = WM_APP + 2;

/// Windows are to look like this from now on.
pub fn wear(w: Wish) {
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if ENDS.load(SeqCst) {
        worker.take().map(JoinHandle::join);
    }
    if worker.is_none() && !w.anything() {
        // What an earlier run could not give back, though nobody wants anything any more. Once will do.
        static TIDY: std::sync::Once = std::sync::Once::new();
        TIDY.call_once(|| crate::os::spawn("tidy", || _ = dress::sweep(false, Duration::from_secs(5))));
        return;
    }
    *ORDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
    if worker.is_none() {
        ENDS.store(false, SeqCst);
        *worker = std::thread::Builder::new().name("beads".into()).stack_size(512 << 10).spawn(live).ok();
    } else {
        post(NEWS);
    }
}
/// Everything as it was, and the thread gone. Waits for that, but not for ever: it may be the last thing we do. What a window that hangs
/// keeps is given back by the guard, or the next time.
pub fn off() {
    let worker = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(worker) = worker else { return };
    *ORDER.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let begun = Instant::now();
    while !worker.is_finished() && begun.elapsed() < Duration::from_millis(1500) {
        // Asked again, for it may only just have been born.
        post(NEWS);
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn post(what: u32) {
    let h = HOME.load(SeqCst);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(h as _)), what, WPARAM(0), LPARAM(0)) };
    }
}

// ---------------------------------------------------------------- whose windows

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Explorer paints its strip and keeps a place in it for the buttons of Windows.
    Explorer,
    /// Any other program that leaves its buttons to Windows.
    Windows,
    /// Only its corners, its line and its title bar.
    Bare,
}

fn owned(h: HWND) -> bool {
    unsafe { GetWindow(h, GW_OWNER) }.is_ok_and(|o| !o.is_invalid())
}
/// What a window is to us, if anything.
fn kind(h: HWND, w: &Wish) -> Option<Kind> {
    if !dress::framed(h) {
        return None;
    }
    let what = kind_of(w, owned(h), &class(h), || by_windows(h));
    // Where the writing goes from right to left the buttons are on the left, and beads on the right would lie on the first tab.
    if what == Some(Kind::Explorer) && unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32 & WS_EX_LAYOUTRTL.0 != 0 {
        return kind_of(&Wish { beads: false, ..w.clone() }, false, "CabinetWClass", || false);
    }
    what
}
/// What one with a title bar is to us. `by_windows` is only asked where it matters.
fn kind_of(w: &Wish, owned: bool, class: &str, by_windows: impl FnOnce() -> bool) -> Option<Kind> {
    let bare = (w.corners.is_some() || w.line || w.titles != Titles::Windows).then_some(Kind::Bare);
    // A dialog belongs to a window, and is left as it is.
    if owned {
        return bare;
    }
    let what = match class {
        "CabinetWClass" => w.beads.then_some(Kind::Explorer),
        _ if by_windows() => w.beads.then_some(Kind::Windows),
        _ => None,
    };
    what.or(bare)
}
/// Has this window its buttons from Windows? Either Windows paints its whole title bar, which lies above what is the program's own, or
/// the program paints the bar and keeps a place in it for them, as Explorer does; then it has a small window for that.
fn by_windows(h: HWND) -> bool {
    let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
    if ex & WS_EX_LAYOUTRTL.0 != 0 {
        return false;
    }
    // What has no buttons of its own accord gets none from us, unless it is us who took them.
    if dress::style(h) & WS_SYSMENU.0 == 0 && dress::marked(h).1 & BUTTONS == 0 {
        return false;
    }
    // One that cannot be closed just now says so with a dead button, and a bead would not.
    if dress::marked(h).1 & BUTTONS == 0 && !closes(h) {
        return false;
    }
    // Of one that is minimised nobody can say how high its bar is; whoever has gone without its buttons before had some.
    dress::marked(h).1 & BUTTONS != 0
        || caption(h).is_some()
        || unsafe { FindWindowExW(Some(h), None, w!("TITLE_BAR_SCAFFOLDING_WINDOW_CLASS"), None) }.is_ok_and(|c| !c.is_invalid())
}
/// Is this window still what it was when it was dressed? One that fills the screen for a film has no frame for a while: it keeps the mark
/// and gets its beads back when it is over, for its program writes back the style it had, and that is one without buttons.
fn stays(c: &Cover, w: &Wish) -> bool {
    c.kind != Kind::Bare && w.beads && !dress::framed(c.of) || kind(c.of, w) == Some(c.kind)
}
/// How large things are on the screen a window is on. The window itself may not know: it can be from before there were such screens.
fn scale(h: HWND) -> f32 {
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x.max(96) as f32 / 96.0
}
/// Where a window is seen: without the wide edge by which it is sized.
fn bounds(h: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) };
    r
}
/// How high the title bar is that Windows paints, in pixels, if it paints one.
fn caption(h: HWND) -> Option<i32> {
    unsafe {
        let (r, mut p, dpi) = (bounds(h), POINT::default(), (scale(h) * 96.0) as i32);
        let _ = ClientToScreen(h, &mut p);
        // A menu below it is not part of it.
        let most = GetSystemMetricsForDpi(SM_CYCAPTION, dpi as u32) + 8 * dpi / 96;
        (!IsIconic(h).as_bool() && p.y - r.top >= 20 * dpi / 96).then_some((p.y - r.top).min(most))
    }
}
/// Does the menu of a window have a close in it that works? A question that only knows yes and no has none, and a program that is busy can
/// put it out of use for a while.
fn closes(h: HWND) -> bool {
    let menu = unsafe { GetSystemMenu(h, false) };
    if unsafe { GetMenuItemCount(Some(menu)) } < 0 {
        // Without its buttons a window has no menu either, and it gets a new one only when somebody opens it.
        return true;
    }
    let how = unsafe { GetMenuState(menu, SC_CLOSE, MF_BYCOMMAND) };
    how != u32::MAX && how & (MF_GRAYED | MF_DISABLED).0 == 0
}
/// Which buttons a window has. Where one of minimise and maximise is missing Windows shows it all the same, but dead.
fn has(h: HWND) -> [bool; 3] {
    [dress::style(h) & WS_MINIMIZEBOX.0 != 0, dress::style(h) & WS_MAXIMIZEBOX.0 != 0, true]
}
/// The window has a dialog open and takes nothing until that is answered. As Windows does, the dialog is brought forward.
fn waits(h: HWND) -> bool {
    unsafe {
        let waits = !IsWindowEnabled(h).as_bool();
        if waits {
            let _ = SetForegroundWindow(GetLastActivePopup(h));
        }
        waits
    }
}
fn word(c: Colour) -> u32 {
    let of = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    of(c.r) | of(c.g) << 8 | of(c.b) << 16
}

// ---------------------------------------------------------------- one window

/// One window of somebody, and the small one of ours that stands on it.
struct Cover {
    of: HWND,
    kind: Kind,
    /// Nothing for a window that only has other corners and another line.
    window: Option<HWND>,
    b: Beads,
    shown: bool,
    fresh: bool,
    size: (i32, i32),
    scale: f32,
    /// Where the beads stand in ours, and how far ours is from the upper right corner of its window.
    at: [(f32, f32); 3],
    inset: (f32, f32),
    down: Option<usize>,
    last: Option<Instant>,
    /// So often it is still told how it is to look. Some programs, as Windows Terminal and those made with Electron, have a line of their own
    /// and say so after us whenever they come to the front.
    told: u8,
    zoomed: bool,
    /// Whether what the beads stand on is dark, and whether it is glass.
    dark: bool,
    glass: bool,
}
impl Cover {
    fn new(of: HWND, kind: Kind) -> Result<Cover> {
        let window = if kind == Kind::Bare { None } else { Some(small()?) };
        let mut b = Beads::new(0.0);
        b.has = has(of);
        Ok(Cover {
            of,
            kind,
            window,
            b,
            shown: false,
            fresh: false,
            size: (0, 0),
            scale: 1.0,
            at: [(0.0, 0.0); 3],
            inset: (0.0, 0.0),
            down: None,
            last: None,
            told: OPENS,
            zoomed: false,
            dark: true,
            glass: false,
        })
    }
    fn front(&self) -> bool {
        self.b.front.goal > 0.5
    }
    /// What is asked of Windows for this window: the line around it, its corners, and the colours of a title bar that Windows paints.
    fn dye(&mut self, w: &Wish) {
        let (t, front) = (&w.skin, self.front());
        if w.line {
            dress::line(self.of, word(w.rim(front)));
        }
        if let Some(r) = w.corners {
            dress::corners(self.of, r);
        }
        let words = word(if front { t.ink.mix(t.soft, 0.3) } else { t.soft.mix(t.low, 0.4) });
        let clear = word(if front { t.ink } else { t.ink.mix(t.soft, 0.75) });
        let painted = caption(self.of).is_some();
        (self.dark, self.glass) = (if painted && w.titles != Titles::Windows { w.dark } else { dress::dark(self.of) }, false);
        match (w.titles, painted) {
            (Titles::Glass, true) => {
                dress::glass(self.of, Some(w.dark));
                dress::words(self.of, clear);
                self.glass = true;
            }
            (Titles::Glass, false) if class(self.of) == "CabinetWClass" => {
                dress::glass(self.of, None);
                self.glass = true;
            }
            (Titles::Colour, true) => dress::paint(self.of, word(if front { t.lit } else { t.low }), words),
            _ => {}
        }
    }
    fn hide(&mut self) {
        if let (true, Some(h)) = (self.shown, self.window) {
            self.shown = false;
            self.b.seen.set(0.0);
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
        }
    }
    /// Stand where the buttons of its window would be, just above it and below everything that is above it.
    fn follow(&mut self) {
        // One that fills the screen has no line and no corners, and some set their own when they are back.
        let zoomed = unsafe { IsZoomed(self.of) }.as_bool();
        if std::mem::replace(&mut self.zoomed, zoomed) != zoomed {
            self.once_more();
        }
        let Some(window) = self.window else { return };
        unsafe {
            let (of, r) = (self.of, bounds(self.of));
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(of, MONITOR_DEFAULTTONEAREST), &mut m);
            let (full, k) = (IsZoomed(of).as_bool(), scale(of));
            // A film or a game over the whole screen has no title bar. A maximised window stops at the bar, if there is one.
            let film = r == m.rcMonitor && m.rcMonitor != m.rcWork || dress::style(of) & WS_CAPTION.0 != WS_CAPTION.0;
            let gone = !IsWindowVisible(of).as_bool() || IsIconic(of).as_bool() || cloaked(of) || film;
            if gone {
                return self.hide();
            }
            dress::bare(of);
            let has = has(of);
            if has != self.b.has {
                (self.b.has, self.fresh) = (has, true);
            }
            let px = |v: f32| (v * k).round() as i32;
            // The edge by which it is sized stays free; in a corner of the screen the beads reach into it.
            let middle = if self.kind == Kind::Explorer { TABS } else { self.middle(k) };
            let (right, top) = if full { (0, 0) } else { (px(8.0), px((middle - TALL).clamp(1.0, 6.0))) };
            let (w, h) = (px(EDGE + 2.5 * STEP) - right, px(middle + TALL) - top);
            self.inset = (right as f32 / k, top as f32 / k);
            if (w, h) != self.size || k != self.scale {
                (self.size, self.scale, self.fresh) = ((w, h), k, true);
            }
            self.at = stand((w + right) as f32 / k, middle - top as f32 / k, self.b.has);
            if !self.shown || (self.b.full.goal > 0.5) != full {
                // Windows lets the window grow for a moment; the beads come when it is where it goes.
                self.b.seen.set(0.0);
                self.b.seen.go(1.0);
                self.b.full.set(full as u8 as f32);
                self.fresh = true;
            }
            let above = GetWindow(of, GW_HWNDPREV).ok();
            let keep = if above == Some(window) { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
            // One that is pinned above all others wants beads that are pinned as well.
            let first = if GetWindowLongPtrW(of, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 { HWND_TOPMOST } else { HWND_TOP };
            let how = SWP_NOACTIVATE | SWP_NOREDRAW | SWP_SHOWWINDOW | SWP_NOOWNERZORDER | keep;
            let _ = SetWindowPos(window, above.or(Some(first)), r.right - right - w, r.top + top, w, h, how);
            self.shown = true;
        }
    }
    /// The middle of the title bar, as Windows says where its buttons were.
    fn middle(&self, k: f32) -> f32 {
        let mut b = RECT::default();
        let said = unsafe { DwmGetWindowAttribute(self.of, DWMWA_CAPTION_BUTTON_BOUNDS, &mut b as *mut _ as _, size_of::<RECT>() as u32) }.is_ok();
        let high = caption(self.of).unwrap_or(if said && b.bottom > b.top { b.bottom } else { 0 });
        (high as f32 / k / 2.0).clamp(11.5, 28.0)
    }
    /// The place of ours in which a bead can be pressed, in points. In a corner of the screen it reaches into it.
    fn touch(&self) -> (f32, f32, f32, f32) {
        let (w, h) = (self.size.0 as f32 / self.scale, self.size.1 as f32 / self.scale);
        touch_of((w, h), &self.at, self.b.has)
    }
    fn under(&self, x: f32, y: f32) -> Option<usize> {
        under(self.touch(), &self.at, self.b.has, x, y)
    }
    /// The pointer is here, or gone.
    fn aim(&mut self, at: Option<(f32, f32)>) -> Option<usize> {
        let on = at.and_then(|(x, y)| self.under(x, y));
        self.b.aim(on.is_some(), on, self.down);
        on
    }
    /// Tell its window again in a while how it is to look.
    fn once_more(&mut self) {
        self.told = self.told.max(AGAIN);
        tick(SAID, Some(APART));
    }
    /// Paint what has changed. Says whether there is more to come.
    fn frame(&mut self, w: &Wish, paper: &mut Paper) -> bool {
        let Some(h) = self.window.filter(|_| self.shown) else { return false };
        if !self.fresh && !self.b.moving() {
            self.last = None;
            return false;
        }
        let now = Instant::now();
        let dt = self.last.map_or(1.0 / 180.0, |l| (now - l).as_secs_f32().min(0.034));
        self.fresh = false;
        if w.still {
            self.b.arrive();
        } else {
            self.b.step(dt);
        }
        let (size, k) = (self.size, self.scale);
        paper.sheet.fresh(size.0.max(0) as usize, size.1.max(0) as usize, k);
        let mut t = if self.dark == w.dark { w.skin } else { w.other };
        if self.glass {
            // Whatever is behind it, a bead at rest lets it through as well.
            t.chip = t.ink.alpha(0.30);
        }
        // Also open they stay whole: as far as there is room above and below.
        self.b.paint(&mut paper.sheet, &t, &self.at, 2.0 * self.at[2].1.min(size.1 as f32 / k - self.at[2].1) - 0.5);
        let (l, top, r, b) = self.touch();
        let px = |v: f32| (v * k).round() as usize;
        paper.show(h, (px(l), px(top), px(r), px(b)));
        let more = self.b.moving();
        self.last = more.then_some(now);
        more
    }
}
/// Where the beads stand, `edge` being the right side that they are counted from: from the right, without a gap where one is missing.
fn stand(edge: f32, y: f32, has: [bool; 3]) -> [(f32, f32); 3] {
    let (mut at, mut from) = ([(0.0, 0.0); 3], EDGE);
    for i in [2, 1, 0] {
        at[i] = (edge - from, y);
        from += STEP * has[i] as u8 as f32;
    }
    at
}
/// The part of a window of beads of this size in which one can be pressed: from the first bead that is there.
fn touch_of(size: (f32, f32), at: &[(f32, f32); 3], has: [bool; 3]) -> (f32, f32, f32, f32) {
    let first = has.iter().position(|h| *h).unwrap_or(2);
    ((at[first].0 - STEP / 2.0).max(0.0), 0.0, size.0, size.1)
}
/// Which bead a point means: 0 minimise, 1 maximise, 2 close.
fn under((l, t, r, b): (f32, f32, f32, f32), at: &[(f32, f32); 3], has: [bool; 3], x: f32, y: f32) -> Option<usize> {
    ((l..r).contains(&x) && (t..b).contains(&y)).then(|| (0..2).find(|i| has[*i] && x < at[*i].0 + STEP / 2.0).unwrap_or(2))
}
/// What bead `n` tells its window.
fn command(n: usize, zoomed: bool) -> u32 {
    match n {
        0 => SC_MINIMIZE,
        1 if zoomed => SC_RESTORE,
        1 => SC_MAXIMIZE,
        _ => SC_CLOSE,
    }
}
fn small() -> Result<HWND> {
    let how = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    unsafe { CreateWindowExW(how, w!("Suave.Beads"), PCWSTR::null(), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None) }
}

/// What the beads are painted on before Windows takes it: one for all of them.
struct Paper {
    dc: HDC,
    bits: HBITMAP,
    old: HGDIOBJ,
    at: *mut u32,
    size: (i32, i32),
    sheet: Sheet,
}
impl Paper {
    fn new() -> Paper {
        Paper { dc: unsafe { CreateCompatibleDC(None) }, bits: HBITMAP::default(), old: HGDIOBJ::default(), at: std::ptr::null_mut(), size: (0, 0), sheet: Sheet::default() }
    }
    fn clear(&mut self) {
        unsafe {
            if !self.bits.is_invalid() {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bits.into());
            }
        }
        (self.bits, self.at, self.size) = (HBITMAP::default(), std::ptr::null_mut(), (0, 0));
    }
    /// Give what was painted to the window `h`.
    fn show(&mut self, h: HWND, touch: (usize, usize, usize, usize)) {
        let size = (self.sheet.w as i32, self.sheet.h as i32);
        if size.0 <= 0 || size.1 <= 0 {
            return;
        }
        unsafe {
            if size != self.size {
                self.clear();
                let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0, biHeight: -size.1, biPlanes: 1, biBitCount: 32, ..Default::default() };
                let mut at = std::ptr::null_mut();
                let Ok(bits) = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut at, None, 0) else { return };
                (self.old, self.bits, self.at, self.size) = (SelectObject(self.dc, bits.into()), bits, at as *mut u32, size);
            }
            self.sheet.write(std::slice::from_raw_parts_mut(self.at, (size.0 * size.1) as usize), Some(touch));
            let _ = GdiFlush();
            let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let (all, from) = (SIZE { cx: size.0, cy: size.1 }, POINT::default());
            let _ = UpdateLayeredWindow(h, None, None, Some(&all), Some(self.dc), Some(&from), COLORREF(0), Some(&how), ULW_ALPHA);
        }
    }
}
impl Drop for Paper {
    fn drop(&mut self) {
        self.clear();
        let _ = unsafe { DeleteDC(self.dc) };
    }
}

// ---------------------------------------------------------------- all of them

struct Room {
    wish: Wish,
    covers: Vec<Cover>,
    /// What we hear of each process; 0 is for all of them.
    ears: Vec<(u32, Vec<HWINEVENTHOOK>)>,
    paper: Paper,
    /// One that has come to the front and cannot be seen yet, and how often it is still looked at.
    soon: Option<(HWND, u32)>,
    /// Windows that were too busy to take back what is theirs.
    owed: Vec<HWND>,
}
thread_local! {
    static ROOM: RefCell<Option<Room>> = const { RefCell::new(None) };
}
/// Windows may call again while we are in the middle of something. What that was about is looked at when it is over.
fn with<T>(f: impl FnOnce(&mut Room) -> T) -> Option<T> {
    ROOM.with(|r| r.try_borrow_mut().ok().and_then(|mut r| r.as_mut().map(f)))
}
static MISSED: AtomicBool = AtomicBool::new(false);
fn later() {
    if !MISSED.swap(true, SeqCst) {
        post(LATER);
    }
}

/// The life of the thread.
fn live() {
    crate::win::go_early();
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(me) = GetModuleHandleW(None) else { return };
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        for (name, to) in [(w!("Suave.Beads"), heard as unsafe extern "system" fn(_, _, _, _) -> _), (w!("Suave.Beads.Home"), home as _)] {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(to),
                hInstance: me.into(),
                hCursor: arrow,
                lpszClassName: name,
                ..Default::default()
            });
        }
        let none = WINDOW_STYLE(0);
        let Ok(ours) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Suave.Beads.Home"), PCWSTR::null(), none, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(me.into()), None) else {
            return;
        };
        HOME.store(ours.0 as isize, SeqCst);
        // What an earlier run could not give back.
        dress::sweep(false, Duration::ZERO);
        MISSED.store(false, SeqCst);
        obey();
        let mut m = MSG::default();
        'on: loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    break 'on;
                }
                DispatchMessageW(&m);
            }
            let more = with(|r| {
                let Room { covers, wish, paper, .. } = r;
                covers.iter_mut().fold(false, |more, c| c.frame(wish, paper) | more)
            });
            if more == Some(true) {
                // Until the next picture of the screen. Where there is none, at a pace of our own.
                let begun = Instant::now();
                if DwmFlush().is_err() || begun.elapsed() < Duration::from_millis(1) {
                    std::thread::sleep(Duration::from_millis(4));
                }
            } else {
                let _ = WaitMessage();
            }
        }
        HOME.store(0, SeqCst);
        ROOM.with(|r| r.borrow_mut().take());
        let _ = DestroyWindow(ours);
    }
}
/// Look at what is wanted now. Without a wish everything is given back and the thread ends.
fn obey() {
    let w = { ORDER.lock().unwrap_or_else(|e| e.into_inner()).clone() };
    let there = ROOM.with(|r| r.borrow().is_some());
    match w {
        Some(w) if w.anything() => {
            if !there {
                ROOM.with(|r| *r.borrow_mut() = Some(Room { wish: w.clone(), covers: vec![], ears: vec![], paper: Paper::new(), soon: None, owed: vec![] }));
            }
            with(|r| r.obey(w, there));
        }
        _ => {
            if with(|r| r.leave()) == Some(false) {
                // Somebody is too busy to take back what is theirs. As long as that is so we stay, and ask again.
                return;
            }
            let order = ORDER.lock().unwrap_or_else(|e| e.into_inner());
            if order.as_ref().is_some_and(Wish::anything) {
                // Wanted again in the meantime.
                return post(NEWS);
            }
            ENDS.store(true, SeqCst);
            unsafe { PostQuitMessage(0) };
        }
    }
}
impl Room {
    fn obey(&mut self, w: Wish, again: bool) {
        let was = std::mem::replace(&mut self.wish, w);
        // They may have been let go, though some of what was changed could not be given back yet.
        if !again || !self.ears.iter().any(|e| e.0 == 0) {
            self.listen(0, &[(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER)]);
        }
        let w = self.wish.clone();
        // Those that are something else by now, or nothing any more.
        let (stay, go) = std::mem::take(&mut self.covers).into_iter().partition(|c: &Cover| stays(c, &w));
        self.covers = stay;
        go.into_iter().for_each(|c| self.take_off(c));
        for c in &mut self.covers {
            if was.corners.is_some() && w.corners.is_none() {
                dress::back(c.of, CORNERS);
            }
            if was.titles != w.titles {
                dress::back(c.of, COLOURS | GLASS | NIGHT);
            }
            if was.line && !w.line {
                dress::back(c.of, LINE);
            }
            c.fresh = true;
            c.dye(&w);
        }
        self.scan(None);
    }
    /// Says whether everybody has taken back what is theirs.
    fn leave(&mut self) -> bool {
        for e in self.ears.drain(..).flat_map(|e| e.1) {
            let _ = unsafe { UnhookWinEvent(e) };
        }
        for c in std::mem::take(&mut self.covers) {
            self.take_off(c);
        }
        // A window that is hidden just now is none of the covers, but may still have something of ours.
        let done = dress::sweep(true, Duration::from_millis(400));
        self.owed.clear();
        again(!done);
        done
    }
    fn take_off(&mut self, c: Cover) {
        if let Some(w) = c.window {
            let _ = unsafe { DestroyWindow(w) };
        }
        if !dress::back(c.of, u32::MAX) {
            self.owed.push(c.of);
            again(true);
        }
    }
    /// Those that were too busy before.
    fn repay(&mut self) {
        let covers = &self.covers;
        self.owed.retain(|h| {
            let what = match covers.iter().find(|c| c.of == *h) {
                None => u32::MAX,
                Some(c) if c.kind == Kind::Bare => BUTTONS,
                // Dressed again in the meantime.
                Some(_) => 0,
            };
            unsafe { IsWindow(Some(*h)) }.as_bool() && what != 0 && !dress::back(*h, what)
        });
        again(!self.owed.is_empty());
    }
    fn listen(&mut self, process: u32, what: &[(u32, u32)]) {
        let how = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let all = what.iter().map(|(a, b)| unsafe { SetWinEventHook(*a, *b, None, Some(told), process, 0, how) }).collect();
        self.ears.push((process, all));
    }
    fn ours(&self, h: HWND) -> Option<Kind> {
        kind(h, &self.wish).filter(|_| tested(h))
    }
    /// Look for windows that are not dressed yet. `new`: one that comes to the front is told of just before it can be seen, and the beads
    /// are there when it opens.
    fn scan(&mut self, new: Option<HWND>) {
        let all: Vec<_> = every().into_iter().filter(|h| Some(*h) == new || unsafe { IsWindowVisible(*h) }.as_bool()).collect();
        // Explorer is there before it has a window.
        let mut hear = vec![whose(unsafe { GetShellWindow() }).1];
        for h in all {
            if self.covers.iter().any(|c| c.of == h) {
                continue;
            }
            if !unsafe { IsWindowVisible(h) }.as_bool() {
                // About to be opened, and before it is there nothing may be done to it. That is in a moment, and nobody tells of it who is
                // listened to already.
                if dress::framed(h) && tested(h) {
                    self.soon = Some((h, 60));
                    tick(SOON, Some(10));
                }
                continue;
            }
            if unsafe { IsIconic(h) }.as_bool() && dress::marked(h).0 == 0 {
                // What it is can only be seen when it comes back, and that will be heard.
                if dress::framed(h) && tested(h) {
                    hear.push(speaker(h));
                }
                continue;
            }
            let Some(kind) = self.ours(h).filter(|_| !dress::taken(h)) else { continue };
            hear.push(speaker(h));
            let Ok(mut c) = Cover::new(h, kind) else { continue };
            // One that runs with more rights than we have cannot be changed, and keeps its own.
            if matches!(kind, Kind::Explorer | Kind::Windows) && !dress::bare(h) {
                self.take_off(c);
                continue;
            }
            c.b.front.set((h == unsafe { GetForegroundWindow() }) as u8 as f32);
            c.follow();
            c.dye(&self.wish);
            self.covers.push(c);
            tick(SAID, Some(APART));
        }
        hear.dedup();
        for p in hear {
            if p != 0 && self.ears.iter().all(|e| e.0 != p) {
                let what = [
                    (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
                    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                    (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
                    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
                ];
                self.listen(p, &what);
            }
        }
        self.forget(&minimised());
    }
    /// Programs that are gone say nothing any more.
    fn forget(&mut self, down: &[u32]) {
        let shell = whose(unsafe { GetShellWindow() }).1;
        let there: Vec<u32> = self.covers.iter().map(|c| speaker(c.of)).chain([0, shell]).chain(down.iter().copied()).collect();
        let (stay, go) = std::mem::take(&mut self.ears).into_iter().partition(|e| there.contains(&e.0));
        self.ears = stay;
        for e in go.into_iter().flat_map(|e: (u32, Vec<HWINEVENTHOOK>)| e.1) {
            let _ = unsafe { UnhookWinEvent(e) };
        }
    }
    fn say_again(&mut self) {
        // Windows says of some that they are in front, and goes back to the one before without a word.
        let front = unsafe { GetForegroundWindow() };
        if self.covers.iter().any(|c| c.front() != (c.of == front)) {
            self.front(front);
        }
        let mut more = false;
        for c in self.covers.iter_mut().filter(|c| c.told > 0) {
            c.told -= 1;
            c.dye(&self.wish);
            more |= c.told > 0;
        }
        if !more {
            tick(SAID, None);
        }
    }
    /// Is it there by now?
    fn look_again(&mut self) {
        let Some((h, left)) = self.soon.take() else { return tick(SOON, None) };
        if unsafe { IsWindowVisible(h) }.as_bool() {
            tick(SOON, None);
            self.scan(Some(h));
            self.front(unsafe { GetForegroundWindow() });
        } else if left == 0 || !unsafe { IsWindow(Some(h)) }.as_bool() {
            tick(SOON, None);
        } else {
            self.soon = Some((h, left - 1));
        }
    }
    fn front(&mut self, h: HWND) {
        for c in &mut self.covers {
            let on = c.of == h;
            if c.front() != on {
                c.b.front.go(on as u8 as f32);
                c.dye(&self.wish);
                c.told = c.told.max(AGAIN);
                tick(SAID, Some(APART));
            }
            // Whatever has come to the front may have changed the order.
            c.follow();
        }
    }
    fn gone(&mut self, n: usize) {
        let c = self.covers.remove(n);
        c.window.map(|w| unsafe { DestroyWindow(w) });
    }
    fn catch_up(&mut self) {
        while let Some(n) = self.covers.iter().position(|c| !unsafe { IsWindow(Some(c.of)) }.as_bool()) {
            self.gone(n);
        }
        self.scan(None);
        self.front(unsafe { GetForegroundWindow() });
    }
}
/// Look at what is owed once a second, or no longer.
fn again(on: bool) {
    tick(OWED, on.then_some(1000));
}
const OWED: usize = 1;
const SAID: usize = 3;
/// So many times, and so many milliseconds apart.
const AGAIN: u8 = 6;
/// One that has just opened takes seconds until it is done with itself.
const OPENS: u8 = 50;
const APART: u32 = 120;
const SOON: usize = 2;
/// Be told every so many milliseconds, or no more.
fn tick(what: usize, every: Option<u32>) {
    let h = HWND(HOME.load(SeqCst) as _);
    unsafe {
        match every {
            Some(ms) => _ = SetTimer(Some(h), what, ms, None),
            None => _ = KillTimer(Some(h), what),
        }
    }
}
/// Windows that came while something is tried out.
#[cfg(feature = "tour")]
static CAME: Mutex<Vec<isize>> = Mutex::new(vec![]);
/// Tests touch only the windows they have opened themselves.
#[cfg(feature = "tour")]
fn tested(h: HWND) -> bool {
    CAME.lock().unwrap().contains(&(h.0 as isize)) || std::env::var("SUAVE_BEADS_ONLY").map_or(true, |v| v.split(',').any(|o| o.parse() == Ok(h.0 as isize)))
}
#[cfg(not(feature = "tour"))]
fn tested(_: HWND) -> bool {
    true
}
fn by_hand() -> bool {
    !cfg!(feature = "tour") || std::env::var_os("SUAVE_BEADS_ONLY").is_none()
}

unsafe extern "system" fn home(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        NEWS => obey(),
        LATER => {
            MISSED.store(false, SeqCst);
            with(|r| r.catch_up());
        }
        WM_TIMER if wp.0 == SAID => _ = with(|r| r.say_again()),
        WM_TIMER if wp.0 == SOON => _ = with(|r| r.look_again()),
        // Somebody still has something of ours.
        WM_TIMER => {
            if with(|r| r.covers.is_empty() && !r.wish_stands()) == Some(true) {
                obey();
            } else {
                with(|r| r.repay());
            }
        }
        _ => return unsafe { DefWindowProcW(h, m, wp, lp) },
    }
    LRESULT(0)
}
unsafe extern "system" fn told(_: HWINEVENTHOOK, what: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    let order = what == EVENT_OBJECT_REORDER;
    if if order { h != unsafe { GetDesktopWindow() } } else { object != OBJID_WINDOW.0 || child != 0 } {
        return;
    }
    let known = with(|r| {
        if order {
            // A window has been put above others without coming to the front.
            for c in r.covers.iter_mut().filter(|c| c.shown) {
                if unsafe { GetWindow(c.of, GW_HWNDPREV) }.ok() != c.window {
                    c.follow();
                }
            }
        } else if what == EVENT_SYSTEM_FOREGROUND {
            if r.ours(h).is_some() {
                r.scan(Some(h));
            }
            r.front(h);
        } else if let Some(n) = r.covers.iter().position(|c| c.of == h) {
            match what {
                _ if !unsafe { IsWindow(Some(h)) }.as_bool() => r.gone(n),
                EVENT_OBJECT_DESTROY => r.gone(n),
                // Only now it can be seen how high its bar is.
                EVENT_SYSTEM_MINIMIZEEND if r.ours(h).is_some_and(|k| k != r.covers[n].kind) => {
                    let c = r.covers.remove(n);
                    r.take_off(c);
                    r.scan(Some(h));
                }
                EVENT_SYSTEM_MINIMIZEEND => {
                    r.covers[n].dye(&r.wish);
                    r.covers[n].follow();
                    r.covers[n].once_more();
                }
                _ => r.covers[n].follow(),
            }
        } else if matches!(what, EVENT_OBJECT_SHOW | EVENT_SYSTEM_MINIMIZEEND) && r.ours(h).is_some() {
            r.scan(Some(h));
        }
    });
    if known.is_none() {
        later();
    }
}
fn spot(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32, (lp.0 >> 16 & 0xFFFF) as i16 as f32)
}
unsafe extern "system" fn heard(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mine = |f: &mut dyn FnMut(&mut Cover)| {
        with(|r| {
            if let Some(c) = r.covers.iter_mut().find(|c| c.window == Some(h)) {
                f(c)
            }
        });
    };
    let (x, y) = spot(lp);
    unsafe {
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                mine(&mut |c| _ = c.aim(Some((x / c.scale, y / c.scale))));
            }
            // Tried out without a hand, there is no pointer here that could leave.
            WM_MOUSELEAVE if by_hand() || wp.0 == 7 => mine(&mut |c| {
                if c.down.is_none() {
                    c.aim(None);
                }
            }),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetCapture(h);
                mine(&mut |c| {
                    let at = (x / c.scale, y / c.scale);
                    c.down = c.under(at.0, at.1);
                    c.aim(Some(at));
                });
            }
            WM_LBUTTONUP => {
                let mut act = None;
                mine(&mut |c| {
                    let was = c.down.take();
                    let on = c.aim(Some((x / c.scale, y / c.scale)));
                    act = on.filter(|_| on == was).map(|n| (c.of, n));
                });
                let _ = ReleaseCapture();
                if let Some((of, n)) = act.filter(|a| !waits(a.0)) {
                    press(of, n);
                    mine(&mut |c| _ = c.aim(None));
                }
            }
            // Whoever wants to end all windows of ours does not mean this one: the other window would be left without any buttons.
            WM_CLOSE => {}
            // The press was taken from us: nothing comes of it.
            WM_CAPTURECHANGED => mine(&mut |c| {
                if lp.0 != h.0 as isize && c.down.take().is_some() {
                    c.aim(None);
                }
            }),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}
/// What a button of Windows says to its window. Many programs listen to that, to stay beside the clock when they are closed for example.
fn press(of: HWND, n: usize) {
    if n == 2 && !closes(of) {
        return;
    }
    if n == 0 && crate::desk::fly::send(of.0 as isize) {
        return;
    }
    if n == 1 {
        // A button of Windows brings its window to the front first. Behind another one it would be sent back to its tile at once.
        let _ = unsafe { SetForegroundWindow(of) };
    }
    let what = command(n, unsafe { IsZoomed(of) }.as_bool());
    let _ = unsafe { PostMessageW(Some(of), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0)) };
}
/// The programs that have a window with a frame that is minimised.
fn minimised() -> Vec<u32> {
    every().into_iter().filter(|h| unsafe { IsIconic(*h) }.as_bool() && dress::framed(*h) && tested(*h)).map(speaker).collect()
}
impl Room {
    /// Is anything still wanted of us, as was last said?
    fn wish_stands(&self) -> bool {
        ORDER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(Wish::anything)
    }
}
/// `--beads <seconds> <window>...`: dress these windows for a while, and nothing else. For trying it out.
#[cfg(feature = "tour")]
pub fn trial(args: &[String]) {
    if args.first().is_some_and(|a| a == "sweep") {
        // As the guard does it when we have fallen.
        return println!("all given back: {}", dress::sweep(false, Duration::from_secs(4)));
    }
    let long = args.first().and_then(|a| a.parse().ok()).unwrap_or(5.0);
    std::env::set_var("SUAVE_BEADS_ONLY", args[1..].join(","));
    args[1..].iter().filter_map(|a| a.parse::<isize>().ok()).for_each(|h| _ = dress::claim(HWND(h as _)));
    let on = |k: &str| std::env::var(k).is_ok();
    let (dark, hue) = (!on("BEADS_LIGHT"), 42.0);
    let corners = on("BEADS_SQUARE").then_some(Round::Square).or(on("BEADS_SMALL").then_some(Round::Small));
    let wish = Wish {
        beads: !on("BEADS_BARE"),
        corners,
        line: true,
        titles: match (on("BEADS_GLASS"), on("BEADS_PLAIN")) {
            (true, _) => Titles::Glass,
            (_, true) => Titles::Windows,
            _ => Titles::Colour,
        },
        glass: on("BEADS_GLASS"),
        skin: skin(dark, hue, 1.0),
        other: skin(!dark, hue, 1.0),
        dark,
        still: on("BEADS_STILL"),
    };
    let until = Instant::now() + Duration::from_secs_f32(long);
    if args.get(1).is_some_and(|a| a == "new") {
        let was: Vec<isize> = every().into_iter().map(|h| h.0 as isize).collect();
        std::thread::spawn(move || loop {
            for h in every().into_iter().filter(|h| !was.contains(&(h.0 as isize))) {
                let mut all = CAME.lock().unwrap();
                if !all.contains(&(h.0 as isize)) && !class(h).starts_with("Suave") && (dress::claim(h)) {
                    println!("{:x} {}", h.0 as usize, class(h));
                    all.push(h.0 as isize);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        });
        println!("ready");
    }
    wear(wish.clone());
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(250).min(until.saturating_duration_since(Instant::now())));
        if on("BEADS_AGAIN") || !on("BEADS_ONCE") && args.get(1).is_some_and(|a| a == "new") {
            wear(wish.clone());
        }
    }
    off();
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_click_means_the_bead_under_it() {
        for bits in 0..4 {
            let has = [bits & 1 != 0, bits & 2 != 0, true];
            let at = stand(100.0, 16.0, has);
            let touch = touch_of((100.0, 32.0), &at, has);
            // Those that are there stand side by side from the right.
            let there: Vec<usize> = (0..3).filter(|i| has[*i]).collect();
            for (k, i) in there.iter().rev().enumerate() {
                assert_eq!(at[*i].0, 100.0 - EDGE - k as f32 * STEP, "{has:?}");
                for x in [at[*i].0 - STEP / 2.0, at[*i].0, at[*i].0 + STEP / 2.0 - 0.1] {
                    assert_eq!(under(touch, &at, has, x, 16.0), Some(*i), "{has:?} {x}");
                }
            }
            // Beside them there is nothing, and beyond the last one it is still close.
            let left = at[there[0]].0 - STEP / 2.0;
            assert_eq!(under(touch, &at, has, left - 0.1, 16.0), None, "{has:?}");
            assert_eq!(under(touch, &at, has, 99.9, 0.0), Some(2));
            assert_eq!((under(touch, &at, has, 100.0, 16.0), under(touch, &at, has, 99.0, 32.0)), (None, None));
        }
    }
    #[test]
    fn a_bead_says_what_its_button_would() {
        let table = [(0, false, SC_MINIMIZE), (0, true, SC_MINIMIZE), (1, false, SC_MAXIMIZE), (1, true, SC_RESTORE), (2, false, SC_CLOSE), (2, true, SC_CLOSE)];
        for (n, zoomed, want) in table {
            assert_eq!(command(n, zoomed), want, "{n} {zoomed}");
        }
    }
    #[test]
    fn which_windows_get_beads() {
        let skin = skin(true, 42.0, 1.0);
        let wish = |beads, line| Wish { beads, corners: None, line, titles: Titles::Windows, glass: false, skin, other: skin, dark: true, still: false };
        // beads wanted, a line wanted, owned, class, buttons from Windows
        let table = [
            (true, false, false, "CabinetWClass", false, Some(Kind::Explorer)),
            (true, false, false, "Notepad", true, Some(Kind::Windows)),
            (true, false, false, "Chrome", false, None),
            (true, true, false, "Chrome", false, Some(Kind::Bare)),
            (true, false, true, "Notepad", true, None),
            (true, true, true, "#32770", true, Some(Kind::Bare)),
            (true, true, true, "CabinetWClass", true, Some(Kind::Bare)),
            (false, true, false, "Notepad", true, Some(Kind::Bare)),
            (false, true, false, "CabinetWClass", true, Some(Kind::Bare)),
            (false, false, false, "Notepad", true, None),
        ];
        for (beads, line, owned, class, by_windows, want) in table {
            assert_eq!(kind_of(&wish(beads, line), owned, class, || by_windows), want, "{beads} {line} {owned} {class} {by_windows}");
        }
    }
}
