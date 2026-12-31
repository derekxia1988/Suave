//! Going from one desktop to another. Windows would slide the whole screen and take our own windows away
//! while it does, so it is told to switch at once, behind a stage on which only the windows glide.
//! The overview of all desktops has a stage of its own, in `desk/over.rs`, made of the same things.
pub mod fly;
pub mod over;
pub mod peek;
pub mod shift;
use crate::motion::Spring;
use crate::os::reg::{self, Root};
use crate::os::{earn_focus, hwnd, id, spawn};
use std::ffi::c_void;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::Matrix3x2;

type Raw = *mut c_void;

/// How Windows 11 24H2 and later call it. Another version has another id, so it is never mistaken for this one.
#[interface("53F5CA0B-158F-4124-900C-057158060B27")]
unsafe trait IManager: IUnknown {
    unsafe fn get_count(&self, n: *mut u32) -> HRESULT;
    unsafe fn move_view_to_desktop(&self, view: Raw, to: Raw) -> HRESULT;
    unsafe fn can_view_move_desktops(&self, view: Raw, can: *mut BOOL) -> HRESULT;
    unsafe fn get_current_desktop(&self, now: *mut Option<IDesktop>) -> HRESULT;
    unsafe fn get_desktops(&self, all: *mut Option<IObjectArray>) -> HRESULT;
    unsafe fn get_adjacent_desktop(&self, from: Raw, way: u32, to: *mut Option<IDesktop>) -> HRESULT;
    unsafe fn switch_desktop(&self, to: Raw) -> HRESULT;
    unsafe fn switch_desktop_and_move_foreground_view(&self, to: Raw) -> HRESULT;
    unsafe fn create_desktop(&self, new: *mut Option<IDesktop>) -> HRESULT;
    unsafe fn move_desktop(&self, which: Raw, to: i32) -> HRESULT;
    unsafe fn remove_desktop(&self, which: Raw, heir: Raw) -> HRESULT;
}
#[interface("3F07F4BE-B107-441A-AF0F-39D82529072C")]
unsafe trait IDesktop: IUnknown {
    unsafe fn is_view_visible(&self, view: Raw, yes: *mut BOOL) -> HRESULT;
    unsafe fn get_id(&self, id: *mut GUID) -> HRESULT;
}
#[interface("1841C6D7-4F9D-42C0-AF41-8747538F10E5")]
unsafe trait IViews: IUnknown {
    unsafe fn get_views(&self, all: *mut Option<IObjectArray>) -> HRESULT;
    unsafe fn get_views_by_z_order(&self, all: *mut Option<IObjectArray>) -> HRESULT;
    unsafe fn get_views_by_app_user_model_id(&self, app: PCWSTR, all: *mut Option<IObjectArray>) -> HRESULT;
    unsafe fn get_view_for_hwnd(&self, h: HWND, view: *mut Option<IUnknown>) -> HRESULT;
}
const SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
const MANAGER: GUID = GUID::from_u128(0xC5E0CDCA_7B6E_41B2_9FC4_D93975CC467B);

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
fn guid(b: &[u8; 16]) -> GUID {
    GUID::from_values(
        u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        u16::from_le_bytes([b[4], b[5]]),
        u16::from_le_bytes([b[6], b[7]]),
        [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
    )
}
/// What Windows wrote down: every desktop in order, and which one is shown.
fn noted() -> (Vec<GUID>, usize) {
    let read = |n| reg::bytes(Root::User, KEY, n).unwrap_or_default().as_chunks::<16>().0.iter().map(guid).collect::<Vec<_>>();
    let (all, now) = (read("VirtualDesktopIDs"), read("CurrentVirtualDesktop"));
    let i = all.iter().position(|d| now.first() == Some(d)).unwrap_or(0);
    (all, i)
}

/// The connection to the desktop's own process. Lives on one thread.
struct Shell {
    manager: IManager,
    views: Option<IViews>,
    public: IVirtualDesktopManager,
}
impl Shell {
    fn connect() -> Result<Shell> {
        unsafe {
            let shell: IServiceProvider = CoCreateInstance(&SHELL, None, CLSCTX_LOCAL_SERVER)?;
            let me = Shell {
                manager: shell.QueryService(&MANAGER)?,
                views: shell.QueryService(&IViews::IID).ok(),
                public: CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER)?,
            };
            // While desktops come and go the two may differ for a moment.
            for _ in 0..4 {
                if me.agrees()? {
                    return Ok(me);
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(E_NOINTERFACE.into())
        }
    }
    /// Do the harmless questions get the answers that are written in the registry?
    fn agrees(&self) -> Result<bool> {
        let (all, now) = noted();
        let mut n = 0;
        let mut shown = None;
        unsafe {
            self.manager.get_count(&mut n).ok()?;
            self.manager.get_current_desktop(&mut shown).ok()?;
        }
        let ids = self.all()?.iter().map(name).collect::<Result<Vec<_>>>()?;
        let shown = name(&shown.ok_or(E_POINTER)?)?;
        // Somebody who never had a second desktop has nothing in the registry.
        Ok(n as usize == ids.len() && ids.contains(&shown) && if all.is_empty() { n == 1 } else { ids == all && all[now] == shown })
    }
    fn all(&self) -> Result<Vec<IDesktop>> {
        let mut all = None;
        unsafe {
            self.manager.get_desktops(&mut all).ok()?;
            let all = all.ok_or(E_POINTER)?;
            (0..all.GetCount()?).map(|i| all.GetAt(i)).collect()
        }
    }
    fn at(&self, i: usize) -> Result<IDesktop> {
        self.all()?.into_iter().nth(i).ok_or(E_BOUNDS.into())
    }
}
fn name(d: &IDesktop) -> Result<GUID> {
    let mut id = GUID::zeroed();
    unsafe { d.get_id(&mut id).ok()? };
    Ok(id)
}

/// A window as it stands on its desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub h: isize,
    /// `None` for what is shown on every desktop.
    pub desk: Option<usize>,
    /// What is seen of it, without the invisible edges that are there to be grabbed.
    pub at: RECT,
    /// Clicks go through it: a layer another program has laid over everything. It is seen, and nobody means it.
    pub through: bool,
    /// The radius of its corners, and whether it throws a shadow.
    pub round: f32,
    pub shade: bool,
    pub active: bool,
    /// The beads that stand on it in the place of its buttons; 0 for none.
    pub beads: isize,
}
pub struct View {
    pub count: usize,
    pub now: usize,
    /// Front to back.
    pub windows: Vec<Seen>,
}

fn attribute<T: Default>(h: HWND, what: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut v = T::default();
    unsafe { DwmGetWindowAttribute(h, what, &mut v as *mut T as _, size_of::<T>() as u32) }.ok().map(|_| v)
}
fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}
fn all_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        let found = l.0 as *mut Vec<HWND>;
        unsafe { (*found).push(h) };
        TRUE
    }
    let mut found: Vec<HWND> = vec![];
    // It fails when a window goes away meanwhile, and what was found until then is good enough.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut found as isize)) };
    found
}
fn is_backdrop(h: HWND) -> bool {
    let mut b = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize;
    matches!(String::from_utf16_lossy(&b[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "SuaveStage")
}

impl Shell {
    /// Everything that can be seen on some desktop within `area`, as far as it lies below the window `below`.
    fn view(&self, area: RECT, below: isize) -> Result<View> {
        // Read where it is written down: the desktop's process may be busy, and every question costs a visit.
        let (ids, now) = noted();
        let front = unsafe { GetForegroundWindow() };
        let (mut windows, mut beads): (Vec<Seen>, Vec<(isize, RECT)>) = (vec![], vec![]);
        for h in all_windows().into_iter().skip_while(|h| below != 0 && id(*h) != below) {
            if let Some(b) = shift::beads_at(h) {
                beads.push(b);
            } else if let Some(mut w) = self.seen(h, area, &ids, now, front) {
                w.beads = worn(&w.at, &mut beads);
                windows.push(w);
            }
        }
        // The first one of another desktop is in front as soon as it is shown.
        for d in (0..ids.len()).filter(|d| *d != now) {
            if let Some(w) = windows.iter_mut().find(|w| w.desk == Some(d)) {
                w.active = true;
            }
        }
        Ok(View { count: ids.len().max(1), now, windows })
    }
    fn seen(&self, h: HWND, area: RECT, ids: &[GUID], now: usize, front: HWND) -> Option<Seen> {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                return None;
            }
            let at: RECT = attribute(h, DWMWA_EXTENDED_FRAME_BOUNDS)?;
            // Some programs keep a window of a few pixels to be spoken to. Asking for its picture takes longer than for all others.
            let speck = at.right - at.left < 20 || at.bottom - at.top < 20;
            let apart = at.left >= area.right || at.right <= area.left || at.top >= area.bottom || at.bottom <= area.top;
            let cloak = attribute::<u32>(h, DWMWA_CLOAKED).unwrap_or(0);
            if speck || apart || cloak & !DWM_CLOAKED_SHELL != 0 || is_backdrop(h) {
                return None;
            }
            let framed = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32).contains(WS_CAPTION | WS_THICKFRAME);
            if !framed && owner(h) == GetCurrentProcessId() {
                // The shell itself, which is above the stage.
                return None;
            }
            // A dialog is where its owner is.
            // Who has never had a second desktop has none that Windows has written down, and is on the first.
            let desk = if ids.is_empty() { Some(0) } else { self.public.GetWindowDesktopId(GetAncestor(h, GA_ROOTOWNER)).ok().and_then(|d| ids.iter().position(|i| *i == d)) };
            let both = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
            let through = GetWindowLongW(h, GWL_EXSTYLE) as u32 & both == both;
            let hidden = cloak != 0;
            // Hidden although its desktop is shown, or although it has none: an app that sleeps.
            if hidden && desk.is_none_or(|d| d == now) {
                return None;
            }
            let full = IsZoomed(h).as_bool();
            let round = if framed && !full && !IsWindowArranged(h).as_bool() { 8.0 * GetDpiForWindow(h) as f32 / 96.0 } else { 0.0 };
            Some(Seen { h: id(h), desk: desk.filter(|d| hidden || *d == now), at, through, round, shade: framed && !full, active: h == front, beads: 0 })
        }
    }
    fn switch(&self, to: usize, staged: bool) -> Result<()> {
        let to = self.at(to)?;
        unsafe { self.manager.switch_desktop(to.as_raw()).ok()? };
        self.focus(name(&to)?, staged);
        Ok(())
    }
    /// Windows leaves the keyboard with a window that is no longer seen. Give it to the first one that is.
    fn focus(&self, desk: GUID, staged: bool) {
        unsafe {
            let here = |h: HWND| self.public.GetWindowDesktopId(GetAncestor(h, GA_ROOTOWNER)).is_ok_and(|d| d == desk);
            let front = GetForegroundWindow();
            // Or somebody has just opened a panel of the shell.
            if here(front) || owner(front) == GetCurrentProcessId() {
                return;
            }
            let wants = |h: &HWND| IsWindowVisible(*h).as_bool() && !IsIconic(*h).as_bool() && !WINDOW_EX_STYLE(GetWindowLongW(*h, GWL_EXSTYLE) as u32).contains(WS_EX_NOACTIVATE);
            // With nothing there, the desktop itself.
            // One that can be seen comes first: an app that sleeps keeps a window that is there and yet hidden.
            let all: Vec<HWND> = all_windows().into_iter().filter(wants).collect();
            let seen = |h: &&HWND| attribute::<u32>(**h, DWMWA_CLOAKED).unwrap_or(0) == 0;
            let first = all.iter().filter(seen).chain(&all).copied().find(|h| here(*h)).unwrap_or(GetShellWindow());
            // One that is always on top would jump above the stage and be seen twice. It has to wait.
            if staged && WINDOW_EX_STYLE(GetWindowLongW(first, GWL_EXSTYLE) as u32).contains(WS_EX_TOPMOST) {
                return;
            }
            earn_focus();
            let _ = SetForegroundWindow(first);
        }
    }
    fn create(&self) -> Result<()> {
        unsafe { self.manager.create_desktop(&mut None).ok() }
    }
    /// Its windows go to the neighbour.
    fn remove(&self, i: usize) -> Result<()> {
        let all = self.all()?;
        let heir = if i > 0 { i - 1 } else { 1 };
        let (Some(which), Some(heir)) = (all.get(i), all.get(heir)) else { return Err(E_BOUNDS.into()) };
        unsafe { self.manager.remove_desktop(which.as_raw(), heir.as_raw()).ok() }
    }
    fn send(&self, h: isize, to: usize) -> Result<()> {
        let to = self.at(to)?;
        let mut view = None;
        unsafe {
            self.views.as_ref().ok_or(E_NOINTERFACE)?.get_view_for_hwnd(hwnd(h), &mut view).ok()?;
            self.manager.move_view_to_desktop(view.ok_or(E_POINTER)?.as_raw(), to.as_raw()).ok()
        }
    }
}

/// The beads that stand on the window at `at`, out of those that lie above it and are not yet on another: they are inside its upper right
/// corner, whatever else lies between the two.
fn worn(at: &RECT, above: &mut Vec<(isize, RECT)>) -> isize {
    let on = |b: &RECT| b.left >= at.left && b.right <= at.right + 2 && b.top >= at.top - 2 && b.top < at.top + (at.bottom - at.top).min(96);
    above.iter().rposition(|b| on(&b.1)).map_or(0, |n| above.remove(n).0)
}

/// How long a switch may take before it counts as refused.
const PATIENCE: Duration = Duration::from_secs(1);

/// Some of it waits for the overview of all desktops.
#[allow(dead_code)]
enum Ask {
    View(RECT, isize, Sender<View>),
    /// Where to, when it was asked, and whether the stage hides it.
    Switch(usize, Instant, bool, Sender<bool>),
    /// The stage is gone: whoever had to wait for the keyboard may have it.
    Landed,
    Create,
    Remove(usize),
    Send(isize, usize),
}

/// The desktops of Windows. All questions go to a thread of their own, so a desktop process that hangs or starts
/// again never stops the caller.
#[derive(Clone)]
pub struct Desks {
    ask: Sender<Ask>,
}
#[allow(dead_code)]
impl Desks {
    /// `None` if this Windows does not answer as expected; its own keys still work then.
    pub fn connect() -> Option<Desks> {
        let (ask, rx) = channel();
        let (tx, ready) = channel();
        spawn("desks", move || {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            }
            let mut shell = Shell::connect().ok();
            let _ = tx.send(shell.is_some());
            if shell.is_some() {
                while let Ok(a) = rx.recv() {
                    answer(&mut shell, a);
                }
            }
        });
        ready.recv_timeout(Duration::from_secs(2)).unwrap_or(false).then_some(Desks { ask })
    }
    pub fn count(&self) -> usize {
        noted().0.len().max(1)
    }
    pub fn current(&self) -> usize {
        noted().1
    }
    pub fn create(&self) {
        let _ = self.ask.send(Ask::Create);
    }
    /// What can be seen on every desktop within `area` and below the window `below`. The answer comes later.
    pub fn look(&self, area: RECT, below: isize) -> Receiver<View> {
        let (tx, rx) = channel();
        let _ = self.ask.send(Ask::View(area, below, tx));
        rx
    }
    /// Go there behind a stage, which is above everything. `landed` once it is gone.
    pub fn switch_behind(&self, to: usize) -> Receiver<bool> {
        self.change(to, true)
    }
    pub fn landed(&self) {
        let _ = self.ask.send(Ask::Landed);
    }
    pub fn remove(&self, i: usize) {
        let _ = self.ask.send(Ask::Remove(i));
    }
    /// Move a window to another desktop.
    pub fn send(&self, h: isize, to: usize) {
        let _ = self.ask.send(Ask::Send(h, to));
    }
    /// Go there at once, without any movement. Says later whether it worked.
    pub fn switch(&self, to: usize) -> Receiver<bool> {
        self.change(to, false)
    }
    fn change(&self, to: usize, staged: bool) -> Receiver<bool> {
        let (tx, rx) = channel();
        let _ = self.ask.send(Ask::Switch(to, Instant::now(), staged, tx));
        rx
    }
    /// What can be seen on which desktop, front to back; `None` for a window that is on all of them.
    pub fn windows(&self) -> Vec<(isize, Option<usize>)> {
        const EVERYWHERE: RECT = RECT { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX };
        self.view(EVERYWHERE, 0).map_or(vec![], |v| v.windows.iter().map(|w| (w.h, w.desk)).collect())
    }
    fn view(&self, area: RECT, below: isize) -> Option<View> {
        self.look(area, below).recv_timeout(Duration::from_millis(150)).ok()
    }
}
fn answer(shell: &mut Option<Shell>, a: Ask) {
    match a {
        Ask::View(area, below, tx) => {
            if let Some(v) = ask(shell, |s| s.view(area, below)) {
                let _ = tx.send(v);
            }
        }
        Ask::Switch(to, asked, staged, tx) => {
            // What was drawn just before has to be on the screen first.
            for _ in 0..2 {
                let _ = unsafe { DwmFlush() };
            }
            let before = signs();
            // After a long silence nobody expects it any more.
            let done = ask(shell, |s| if asked.elapsed() < PATIENCE { s.switch(to, staged).map(|_| true) } else { Ok(false) });
            let _ = tx.send(done == Some(true));
            hush(before);
        }
        Ask::Landed => drop(ask(shell, |s| {
            let (all, now) = noted();
            if let Some(d) = all.get(now) {
                s.focus(*d, false);
            }
            Ok(())
        })),
        Ask::Create => drop(ask(shell, |s| s.create())),
        Ask::Remove(i) => drop(ask(shell, |s| s.remove(i))),
        Ask::Send(h, to) => drop(ask(shell, |s| s.send(h, to))),
    }
}
/// Small windows without a name that Windows shows above everything, also above us.
fn signs() -> Vec<isize> {
    let (mut all, mut last) = (vec![], None);
    unsafe {
        // The usual list leaves out what is in the layers of the system.
        while let Ok(h) = FindWindowExW(None, last, w!("XamlExplorerHostIslandWindow"), None) {
            last = Some(h);
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) == 0 && r.bottom - r.top < 200 {
                all.push(id(h));
            }
        }
    }
    all
}
/// Windows writes the name of the desktop over the dock whenever it changes. The shell shows that itself.
fn hush(before: Vec<isize>) {
    spawn("desk name", move || {
        for _ in 0..60 {
            if let Some(h) = signs().into_iter().find(|h| !before.contains(h)) {
                let _ = unsafe { ShowWindowAsync(hwnd(h), SW_HIDE) };
                return;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    });
}
/// The desktop's process may have started again since the last time. Then the connection is dead and a new one is made.
fn ask<T>(shell: &mut Option<Shell>, f: impl Fn(&Shell) -> Result<T>) -> Option<T> {
    if let Some(Ok(v)) = shell.as_ref().map(&f) {
        return Some(v);
    }
    *shell = Shell::connect().ok();
    f(shell.as_ref()?).ok()
}

/// Gives a live picture of a window as part of our own tree, so that it can be cut and moved like everything else in it. Windows has
/// it for its own switcher and tells nobody: it has a number in dwmapi.dll, but no name.
type Shared = unsafe extern "system" fn(on: HWND, of: HWND, flags: u32, how: *const DWM_THUMBNAIL_PROPERTIES, tree: Raw, picture: *mut Raw, handle: *mut isize) -> HRESULT;
const SHARED: usize = 147;
fn shared() -> Option<Shared> {
    let found = unsafe { GetProcAddress(LoadLibraryExW(w!("dwmapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?, PCSTR(SHARED as *const u8)) };
    found.map(|f| unsafe { std::mem::transmute(f) })
}

/// A live picture of a window. Windows stops sending it when this goes.
struct Live(isize);
impl Drop for Live {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

/// How far a shadow reaches, out of its window and also into it, in units.
const REACH: f32 = 88.0;
/// The shadows Windows draws around a window in front and around the others, measured from pictures of the screen.
/// Each is two soft ones: how dark, how soft, how far down.
const SHADES: [[(f32, f32, f32); 2]; 2] = [[(0.137, 18.4, 36.0), (0.142, 7.0, 2.4)], [(0.252, 19.3, 31.4), (0.141, 11.6, -2.5)]];
/// One shadow as a picture of its four corners with one line of pixels between them that is stretched to size.
fn shade(gpu: &ID3D11Device, dev: &IDCompositionDesktopDevice, kind: &[(f32, f32, f32)], scale: f32) -> Result<IDCompositionSurface> {
    let reach = (REACH * scale).round() as i32;
    let side = 4 * reach + 1;
    // How much of a soft edge is reached this far inside of it.
    let soft = |d: f32| 1.0 / (1.0 + (-0.07056 * d.powi(3) - 1.5976 * d).exp());
    let mut px = vec![0u32; (side * side) as usize];
    for (i, p) in px.iter_mut().enumerate() {
        let (x, y) = (i as i32 % side, i as i32 / side);
        // From the nearest edges of the window, in units.
        let from = |v: i32| ((v.min(side - 1 - v) - reach) as f32 + 0.5) / scale;
        let (dx, dy) = (from(x), from(y));
        let corner = ((9.0 - dx).max(0.0).hypot((9.0 - dy).max(0.0)) < 8.0) && dx > 1.0 && dy > 1.0;
        if corner {
            // Some windows can be seen through, and there is no shadow below them.
            continue;
        }
        let light: f32 = kind.iter().map(|(dark, blur, down)| 1.0 - dark * soft(dx / blur) * soft((dy + if y * 2 > side { *down } else { -down }) / blur)).product();
        *p = (((1.0 - light) * 255.0).round() as u32) << 24;
    }
    unsafe {
        let s = dev.CreateSurface(side as u32, side as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
        let mut at = POINT::default();
        let page: ID3D11Texture2D = s.BeginDraw(None, &mut at)?;
        let to = D3D11_BOX { left: at.x as u32, top: at.y as u32, front: 0, right: (at.x + side) as u32, bottom: (at.y + side) as u32, back: 1 };
        gpu.GetImmediateContext()?.UpdateSubresource(&page, 0, Some(&to), px.as_ptr() as _, side as u32 * 4, 0);
        s.EndDraw()?;
        Ok(s)
    }
}

/// The clock by which Windows plays curves.
fn clock() -> i64 {
    windows_core::link!("kernel32.dll" "system" fn QueryPerformanceCounter(n: *mut i64) -> BOOL);
    let mut n = 0;
    unsafe { _ = QueryPerformanceCounter(&mut n) };
    n
}

/// How far apart two desktops are, in units.
const GAP: f32 = 48.0;
/// About a third of a second for the eye.
const SPEED: f32 = 18.0;
/// Seconds until a window that was just shown is on the screen. A curve that began before would be seen to jump.
const LEAD: f32 = 0.011;
/// Seconds for the stage to go when the windows below it are where their pictures are.
const FADE: f32 = 0.06;

/// What a stage is made of: a window over the screen that lets every click through, and what puts live pictures of other windows on
/// it. When it goes, the window goes; whoever holds pictures drops them first.
struct Kit {
    win: HWND,
    shared: Shared,
    dev: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual3,
    /// None for a stage that shows no window where it really is, which needs no shadows.
    shades: Option<[IDCompositionSurface; 2]>,
    reach: f32,
}
/// The main screen, whose corner is where Windows counts from.
fn main_screen() -> RECT {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut m) };
    m.rcMonitor
}
/// A picture on the graphics card, to be put behind windows that glide.
pub fn still(gpu: &ID3D11Device, p: &crate::os::picture::Picture) -> Option<ID3D11Texture2D> {
    if p.w == 0 || p.h == 0 || p.bgra.len() as u64 != p.w as u64 * p.h as u64 * 4 {
        return None;
    }
    let d = D3D11_TEXTURE2D_DESC {
        Width: p.w,
        Height: p.h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let what = D3D11_SUBRESOURCE_DATA { pSysMem: p.bgra.as_ptr() as _, SysMemPitch: p.w * 4, ..Default::default() };
    let mut made = None;
    unsafe { gpu.CreateTexture2D(&d, Some(&what), Some(&mut made)) }.ok()?;
    made
}
/// Which part of the backdrop a picture of this size shows: all of it, or the main screen.
fn pictured(all: RECT, main: RECT, size: (i32, i32)) -> Option<RECT> {
    [all, main].into_iter().find(|r| (r.right - r.left, r.bottom - r.top) == size)
}
fn covers(r: &RECT, it: &RECT) -> bool {
    r.left <= it.left && r.top <= it.top && r.right >= it.right && r.bottom >= it.bottom
}
impl Kit {
    /// `area` in pixels: left, top, width, height. The window is not shown yet.
    fn new(area: (i32, i32, i32, i32), scale: f32, gpu: &ID3D11Device, shadows: bool) -> Result<Kit> {
        let (x, y, w, h) = area;
        unsafe {
            let shared = shared().ok_or(E_NOINTERFACE)?;
            let hi = GetModuleHandleW(None)?;
            unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(h, m, w, l) }
            }
            // Fails when it is there already, which is as good.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SuaveStage"), ..Default::default() });
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let win = CreateWindowExW(ex, w!("SuaveStage"), w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
            let made = (|| -> Result<_> {
                SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA)?;
                let on = BOOL(1);
                for a in [DWMWA_EXCLUDED_FROM_PEEK, DWMWA_TRANSITIONS_FORCEDISABLED] {
                    let _ = DwmSetWindowAttribute(win, a, &on as *const _ as _, 4);
                }
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(&gpu.cast::<IDXGIDevice>()?)?;
                let target = dev.CreateTargetForHwnd(win, true)?;
                let root: IDCompositionVisual3 = dev.CreateVisual()?.cast()?;
                root.SetOpacityMode(DCOMPOSITION_OPACITY_MODE_LAYER)?;
                target.SetRoot(&root)?;
                let [a, b] = &SHADES;
                let shades = if shadows { Some([shade(gpu, &dev, a, scale)?, shade(gpu, &dev, b, scale)?]) } else { None };
                Ok((dev, target, root, shades))
            })();
            let (dev, _target, root, shades) = made.inspect_err(|_| drop(DestroyWindow(win)))?;
            Ok(Kit { win, shared, dev, _target, root, shades, reach: (REACH * scale).round() })
        }
    }
    /// The wallpaper and the icons on it, where there is a picture of them for all of `area`. The window they are in reaches over all screens,
    /// but with more than one of them its picture is only that of the main one.
    fn backdrop(&self, area: &RECT) -> Result<Seen> {
        unsafe {
            let paper = FindWindowW(w!("Progman"), None)?;
            let mut at = RECT::default();
            GetWindowRect(paper, &mut at)?;
            let size = DwmQueryThumbnailSourceSize(Live(DwmRegisterThumbnail(self.win, paper)?).0)?;
            let main = main_screen();
            let at = pictured(at, main, (size.cx, size.cy)).filter(|p| covers(p, area)).ok_or(E_BOUNDS)?;
            Ok(Seen { h: id(paper), desk: None, at, through: false, round: 0.0, shade: false, active: false, beads: 0 })
        }
    }
    /// What is behind everything on this screen: the live picture of it, or else `still`, one that was painted of it.
    fn behind(&self, area: &RECT, still: Option<&ID3D11Texture2D>, live: &mut Vec<Live>) -> Result<IDCompositionVisual2> {
        if let Ok(b) = self.backdrop(area) {
            return self.card(&b, (area.left, area.top), live);
        }
        let still = still.ok_or(E_BOUNDS)?;
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            still.GetDesc(&mut d);
            if (d.Width as i32, d.Height as i32) != (area.right - area.left, area.bottom - area.top) {
                return Err(E_BOUNDS.into());
            }
            let s = self.dev.CreateSurface(d.Width, d.Height, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_IGNORE)?;
            let mut at = POINT::default();
            let page: ID3D11Texture2D = s.BeginDraw(None, &mut at)?;
            still.GetDevice()?.GetImmediateContext()?.CopySubresourceRegion(&page, 0, at.x as u32, at.y as u32, 0, still, 0, None);
            s.EndDraw()?;
            let v = self.dev.CreateVisual()?;
            v.SetContent(&s)?;
            Ok(v)
        }
    }
    /// Right below this window.
    fn show(&self, below: isize) {
        unsafe {
            let _ = SetWindowPos(self.win, Some(hwnd(below)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER);
        }
    }
    /// A live picture of a window with its corners and its shadow, placed where it is on a screen whose corner is `from`. `live`
    /// keeps the pictures coming.
    fn card(&self, w: &Seen, from: (i32, i32), live: &mut Vec<Live>) -> Result<IDCompositionVisual2> {
        const ENABLE_3D: u32 = 0x400_0000;
        unsafe {
            let size = DwmQueryThumbnailSourceSize(Live(DwmRegisterThumbnail(self.win, hwnd(w.h))?).0)?;
            // For one it has no picture of, Windows offers a sign with an icon.
            if (size.cx, size.cy) != (w.at.right - w.at.left, w.at.bottom - w.at.top) {
                return Err(E_BOUNDS.into());
            }
            // The picture also has the invisible edges around it, and is cut to what is seen. Only the backdrop has none, and may be larger than
            // its picture.
            let mut all = w.at;
            if !is_backdrop(hwnd(w.h)) {
                GetWindowRect(hwnd(w.h), &mut all)?;
            }
            let seen = RECT { right: all.right - all.left, bottom: all.bottom - all.top, ..Default::default() };
            let mut p = DWM_THUMBNAIL_PROPERTIES { fVisible: TRUE, opacity: u8::MAX, rcSource: seen, rcDestination: seen, ..Default::default() };
            p.dwFlags = ENABLE_3D | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_RECTSOURCE | DWM_TNP_RECTDESTINATION;
            let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
            (self.shared)(self.win, hwnd(w.h), 2, &p, self.dev.as_raw(), &mut v, &mut id).ok()?;
            live.push(Live(id));
            if v.is_null() {
                return Err(E_POINTER.into());
            }
            let picture: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
            let card = self.dev.CreateVisual()?;
            card.SetOffsetX2((w.at.left - from.0) as f32)?;
            card.SetOffsetY2((w.at.top - from.1) as f32)?;
            if let (true, Some(shades)) = (w.shade, &self.shades) {
                self.surround(&card, &shades[w.active as usize], size.cx as f32, size.cy as f32)?;
            }
            let cut = self.dev.CreateVisual()?;
            cut.SetClip(&self.rounded(size.cx as f32, size.cy as f32, w.round)?)?;
            picture.SetOffsetX2((all.left - w.at.left) as f32)?;
            picture.SetOffsetY2((all.top - w.at.top) as f32)?;
            cut.AddVisual(&picture, false, None)?;
            card.AddVisual(&cut, false, None)?;
            // Its beads are a window of their own, and would be missing from the picture.
            let mut on = RECT::default();
            if w.beads != 0 && GetWindowRect(hwnd(w.beads), &mut on).is_ok() {
                if let Ok((beads, keep)) = self.pin(w.beads, &card) {
                    beads.SetOffsetX2((on.left - w.at.left) as f32)?;
                    beads.SetOffsetY2((on.top - w.at.top) as f32)?;
                    live.push(keep);
                }
            }
            Ok(card)
        }
    }
    /// The eight outer parts of a shadow around a window of that size.
    fn surround(&self, card: &IDCompositionVisual2, pic: &IDCompositionSurface, w: f32, h: f32) -> Result<()> {
        let r = self.reach;
        // Where each third begins and how long it is, in the picture and around the window.
        let thirds = |len: f32| {
            let inside = r.min((len / 2.0).floor());
            [(0.0, r + inside, -r, r + inside), (2.0 * r, 1.0, inside, len - 2.0 * inside), (3.0 * r + 1.0 - inside, r + inside, len - inside, r + inside)]
        };
        for (i, (x, w, to_x, to_w)) in thirds(w).into_iter().enumerate() {
            for (j, (y, h, to_y, to_h)) in thirds(h).into_iter().enumerate() {
                if (i, j) == (1, 1) || to_w <= 0.0 || to_h <= 0.0 {
                    continue;
                }
                let (kx, ky) = (to_w / w, to_h / h);
                unsafe {
                    let v = self.dev.CreateVisual()?;
                    v.SetContent(pic)?;
                    v.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
                    v.SetClip2(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h })?;
                    v.SetTransform2(&Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: to_x - x * kx, M32: to_y - y * ky })?;
                    card.AddVisual(&v, false, None)?;
                }
            }
        }
        Ok(())
    }
    /// A box with four equal round corners.
    fn rounded(&self, w: f32, h: f32, r: f32) -> Result<IDCompositionRectangleClip> {
        let c = unsafe { self.dev.CreateRectangleClip()? };
        round_off(&c, w, h, r)?;
        Ok(c)
    }
}
impl Drop for Kit {
    fn drop(&mut self) {
        unsafe {
            let _ = ShowWindow(self.win, SW_HIDE);
            let _ = self.root.RemoveAllVisuals();
            let _ = self.dev.Commit();
            let _ = DestroyWindow(self.win);
        }
    }
}
/// Make a box of this clip. Each corner wants to be told twice.
fn round_off(c: &IDCompositionRectangleClip, w: f32, h: f32, r: f32) -> Result<()> {
    type Clip = IDCompositionRectangleClip;
    unsafe {
        c.SetRight2(w).and_then(|_| c.SetBottom2(h))?;
        for corner in [
            |c: &Clip, r| c.SetTopLeftRadiusX2(r).and_then(|_| c.SetTopLeftRadiusY2(r)),
            |c: &Clip, r| c.SetTopRightRadiusX2(r).and_then(|_| c.SetTopRightRadiusY2(r)),
            |c: &Clip, r| c.SetBottomLeftRadiusX2(r).and_then(|_| c.SetBottomLeftRadiusY2(r)),
            |c: &Clip, r| c.SetBottomRightRadiusX2(r).and_then(|_| c.SetBottomRightRadiusY2(r)),
        ] {
            corner(c, r)?;
        }
    }
    Ok(())
}

/// A window over the work area, right below the one that shows the shell. While it is up, the picture of the desktop
/// stands still on it and the windows of every desktop hang on one long strip that is pulled past.
pub struct Slide {
    below: isize,
    /// The desktops have not been changed yet: it stays until they are.
    pub held: bool,
    /// What is behind the windows, where Windows has no live picture of it.
    behind: Option<ID3D11Texture2D>,
    area: RECT,
    pitch: f32,
    strip: Option<IDCompositionVisual2>,
    live: Vec<Live>,
    /// Where on the strip the look rests, as it was at `began`, and where it wants to be.
    camera: Spring,
    began: Instant,
    /// How much of the stage is visible.
    alpha: f32,
    up: bool,
    to: usize,
    reply: Option<(Receiver<bool>, Instant)>,
    desks: Option<Sender<Ask>>,
    /// Last, so that the pictures are gone before the window is.
    kit: Kit,
}

impl Slide {
    /// `area` in pixels: left, top, width, height. `below` is the window that has to stay in front.
    pub fn new(area: (i32, i32, i32, i32), scale: f32, below: isize, gpu: &ID3D11Device) -> Result<Slide> {
        let (x, y, w, h) = area;
        Ok(Slide {
            below,
            behind: None,
            held: false,
            area: RECT { left: x, top: y, right: x + w, bottom: y + h },
            pitch: w as f32 + GAP * scale,
            strip: None,
            live: vec![],
            camera: Spring::px(0.0, SPEED),
            began: Instant::now(),
            alpha: 1.0,
            up: false,
            to: 0,
            reply: None,
            desks: None,
            kit: Kit::new(area, scale, gpu, true)?,
        })
    }
    /// As fast as every other movement: 1 is as it was made.
    pub fn pace(&mut self, pace: f32) {
        self.camera.follow_at(SPEED * pace);
    }
    /// Glide to that desktop, also in the middle of another movement. `false` if it cannot be done; nothing has happened then.
    pub fn go(&mut self, to: usize, desks: &Desks) -> bool {
        let rests = !self.up;
        if rests && !self.raise(to, desks) {
            return false;
        }
        self.desks = Some(desks.ask.clone());
        if to != self.to {
            self.to = to;
            self.reply = Some((desks.change(to, true), Instant::now()));
        }
        self.glide(to, rests);
        true
    }
    /// The same on another screen, whose windows go along: the one above has the desktops changed, and nobody else. To be called before it.
    pub fn along(&mut self, to: usize, desks: &Desks, below: isize, behind: Option<&ID3D11Texture2D>) -> bool {
        let rests = !self.up;
        if rests {
            (self.below, self.behind) = (below, behind.cloned());
            if !self.raise(to, desks) {
                return false;
            }
        }
        if rests || to != self.to {
            self.to = to;
            self.glide(to, rests);
        }
        true
    }
    fn glide(&mut self, to: usize, rests: bool) {
        // Whoever comes back while it fades finds everything as it was.
        self.alpha = 1.0;
        // The switch is on its way by now. Without a curve the stage only lands sooner.
        let _ = self.pull(to, if rests { LEAD } else { 0.0 });
    }
    /// Where the camera is by now.
    fn look(&self) -> Spring {
        let mut s = self.camera;
        s.step(self.began.elapsed().as_secs_f32());
        s
    }
    /// Hand the whole movement over to Windows, which knows best when a picture is shown: it stays even when this
    /// program is busy. It starts with the place and the speed of the one before.
    /// `lead` seconds pass before it begins.
    fn pull(&mut self, to: usize, lead: f32) -> Result<()> {
        const STEP: f32 = 1.0 / 60.0;
        let Some(strip) = &self.strip else { return Ok(()) };
        let now = self.look();
        (self.camera, self.began) = (now, Instant::now() + Duration::from_secs_f32(lead));
        self.camera.go(to as f32 * self.pitch);
        let mut s = self.camera;
        let after = |s: &Spring, t: f32| {
            let mut s = *s;
            s.step(t);
            s
        };
        // How fast it is there, in one step of the curve.
        let speed = |s: &Spring| (after(s, 1e-3).x - s.x) / 1e-3 * STEP;
        unsafe {
            let curve = self.kit.dev.CreateAnimation()?;
            curve.SetAbsoluteBeginTime(clock())?;
            let at = |n: usize| (lead + n as f32 * STEP) as f64;
            curve.AddCubic(0.0, -s.x, 0.0, 0.0, 0.0)?;
            let mut n = 0;
            while s.moving() {
                let e = after(&s, STEP);
                // The one cubic with these ends and these speeds.
                let (a, b, u, v) = (-s.x, -e.x, -speed(&s), -speed(&e));
                curve.AddCubic(at(n), a, u / STEP, (3.0 * (b - a) - 2.0 * u - v) / STEP.powi(2), (2.0 * (a - b) + u + v) / STEP.powi(3))?;
                (s, n) = (e, n + 1);
            }
            curve.End(at(n), -s.x)?;
            strip.SetOffsetX(&curve)?;
            self.kit.dev.Commit()
        }
    }
    /// Is Windows still to say that it has changed them?
    pub fn waits(&self) -> bool {
        self.up && self.reply.is_some()
    }
    /// The desktop it goes to, while it does.
    pub fn heading(&self) -> Option<usize> {
        self.up.then_some(self.to)
    }
    /// To be called for every picture. `false` when it is over and the stage is gone.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.up {
            return false;
        }
        let look = self.look();
        match self.reply.as_ref().map(|(r, since)| (r.try_recv(), since.elapsed())) {
            Some((Ok(true), _)) => self.reply = None,
            Some((Err(TryRecvError::Empty), t)) if t < PATIENCE => {}
            // Windows did not go along, so the pictures go back to where it is.
            Some(_) => {
                self.reply = None;
                self.to = noted().1;
                let _ = self.pull(self.to, 0.0);
            }
            None if self.held => {}
            None if (look.goal - look.x).abs() < 0.3 => self.alpha -= dt / FADE,
            None => {}
        }
        if self.alpha <= 0.0 {
            self.lower();
            if let Some(d) = self.desks.take() {
                let _ = d.send(Ask::Landed);
            }
            return false;
        }
        let _ = self.put();
        true
    }
    fn put(&self) -> Result<()> {
        unsafe {
            self.kit.root.SetOpacity2(self.alpha)?;
            self.kit.dev.Commit()
        }
    }
    fn raise(&mut self, to: usize, desks: &Desks) -> bool {
        // A window that is always on top may have come above the shell. Below it, it glides with the others.
        let _ = unsafe { SetWindowPos(hwnd(self.below), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
        let Some(v) = desks.view(self.area, self.below) else { return false };
        if to >= v.count {
            return false;
        }
        (self.to, self.alpha, self.reply) = (v.now, 1.0, None);
        self.camera.set(v.now as f32 * self.pitch);
        if to == v.now {
            return true;
        }
        if self.build(&v).and_then(|_| self.put()).is_err() {
            self.lower();
            return false;
        }
        self.kit.show(self.below);
        self.up = true;
        true
    }
    fn lower(&mut self) {
        unsafe {
            let _ = ShowWindow(self.kit.win, SW_HIDE);
            let _ = self.kit.root.RemoveAllVisuals();
            self.live.clear();
            self.strip = None;
            let _ = self.kit.dev.Commit();
        }
        self.up = false;
    }
    fn build(&mut self, v: &View) -> Result<()> {
        unsafe {
            let from = (self.area.left, self.area.top);
            let back = self.kit.behind(&self.area, self.behind.as_ref(), &mut self.live)?;
            self.kit.root.AddVisual(&back, false, None)?;
            let strip = self.kit.dev.CreateVisual()?;
            strip.SetOffsetX2(-self.camera.x)?;
            self.kit.root.AddVisual(&strip, false, None)?;
            // Back to front, each on top of the last one.
            for w in v.windows.iter().rev() {
                // A window that has just been closed is no reason to give up.
                let Ok(card) = self.kit.card(w, from, &mut self.live) else { continue };
                match w.desk {
                    Some(d) => {
                        card.SetOffsetX2((w.at.left - self.area.left) as f32 + d as f32 * self.pitch)?;
                        strip.AddVisual(&card, false, None)?;
                    }
                    None => self.kit.root.AddVisual(&card, false, None)?,
                }
            }
            self.strip = Some(strip);
        }
        Ok(())
    }
}
impl Drop for Slide {
    fn drop(&mut self) {
        self.lower();
    }
}

/// The way Windows knows, for when the other one is not to be had: its own keys, with its own slide.
pub fn by_keys(from: usize, to: usize) {
    let arrow = if to > from { VK_RIGHT } else { VK_LEFT };
    (0..from.abs_diff(to)).for_each(|_| crate::os::keys::press(&[VK_LWIN, VK_LCONTROL, arrow]));
}
pub fn new_by_keys() {
    crate::os::keys::press(&[VK_LWIN, VK_LCONTROL, VK_D]);
}
/// What the desktops are called: the names somebody gave them, or their places.
pub fn names(n: usize) -> Vec<String> {
    let (all, _) = noted();
    let given = |g: &GUID| {
        let [a, b, c, d, e, f, h, i] = g.data4;
        let at = format!(r"{KEY}\Desktops\{{{:08X}-{:04X}-{:04X}-{a:02X}{b:02X}-{c:02X}{d:02X}{e:02X}{f:02X}{h:02X}{i:02X}}}", g.data1, g.data2, g.data3);
        reg::text(Root::User, &at, "Name").filter(|s| !s.is_empty())
    };
    (0..n).map(|i| all.get(i).and_then(given).unwrap_or_else(|| format!("Desktop {}", i + 1))).collect()
}
/// The numbers of all desktops, from the registry. Empty for somebody who never had a second one.
pub fn all() -> Vec<u128> {
    noted().0.iter().map(|g| g.to_u128()).collect()
}
/// Which desktop is shown, by its own number, from the registry. None for somebody who never had a second one.
pub fn shown() -> Option<u128> {
    let (all, now) = noted();
    all.get(now).map(|g| g.to_u128())
}
/// How many desktops there are and which one is shown, from the registry. Costs next to nothing.
pub fn noted_now() -> (usize, usize) {
    let (all, now) = noted();
    (all.len().max(1), now)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    /// Only looks. Needs a desktop, so not on a build server.
    #[test]
    #[ignore]
    fn this_windows_answers_about_its_desktops() {
        let d = Desks::connect().expect("Windows did not answer");
        println!("{} desktops, now on {}", d.count(), d.current());
    }
    /// Builds the stage of the main screen without ever showing it. Where that fails, Windows slides the whole screen, our bar and all.
    #[test]
    #[ignore]
    fn the_stage_can_be_built_on_these_screens() {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
        use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
        let _ = unsafe { windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut gpu = None;
        unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut gpu), None, None) }
            .unwrap();
        let d = Desks::connect().expect("Windows did not answer");
        let all = crate::os::screens();
        println!("{} screens", all.len());
        let gpu = gpu.unwrap();
        for (n, s) in all.iter().enumerate() {
            let mut slide = Slide::new((s.x, s.y, s.w, s.h), s.scale, 0, &gpu).unwrap();
            let v = d.look(slide.area, 0).recv_timeout(Duration::from_secs(5)).expect("no answer");
            if n > 0 {
                assert!(slide.build(&v).is_err(), "without its wallpaper the bare windows would be seen");
                slide.lower();
                let begun = Instant::now();
                let p = crate::os::paper::render_at((s.x, s.y), s.w as u32, s.h as u32);
                println!("its wallpaper is painted in {:.0} ms", begun.elapsed().as_secs_f32() * 1000.0);
                slide.behind = still(&gpu, &p);
            }
            let begun = Instant::now();
            slide.build(&v).expect("the stage");
            println!("screen {n}: {} windows, built in {:.1} ms", v.windows.len(), begun.elapsed().as_secs_f32() * 1000.0);
        }
    }
    /// Only asks. How long the glide waits for what is on the desktops: too long, and Windows slides the whole screen instead.
    #[test]
    #[ignore]
    fn the_windows_are_known_in_time_for_the_glide() {
        let d = Desks::connect().expect("Windows did not answer");
        for s in crate::os::screens() {
            let area = RECT { left: s.x, top: s.y, right: s.x + s.w, bottom: s.y + s.h };
            for _ in 0..8 {
                let begun = Instant::now();
                let v = d.look(area, 0).recv_timeout(Duration::from_secs(5)).expect("no answer");
                println!("{} windows on {} desktops in {:.1} ms", v.windows.len(), v.count, begun.elapsed().as_secs_f32() * 1000.0);
            }
        }
    }
    #[test]
    fn with_a_second_screen_the_backdrop_is_that_of_the_main_one() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let main = r(0, 0, 1920, 1080);
        assert_eq!(pictured(main, main, (1920, 1080)), Some(main));
        for all in [r(0, 0, 3840, 1080), r(-1920, 0, 1920, 1080), r(0, -1080, 1920, 1080)] {
            assert_eq!(pictured(all, main, (1920, 1080)), Some(main));
            let size = (all.right - all.left, all.bottom - all.top);
            assert_eq!(pictured(all, main, size), Some(all));
            // A sign with an icon, where there is no picture.
            assert_eq!(pictured(all, main, (300, 200)), None);
        }
        assert!(covers(&main, &main) && !covers(&main, &r(1920, 0, 3840, 1080)));
    }
    #[test]
    fn beads_go_with_the_window_they_stand_on() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let window = r(100, 100, 900, 700);
        // Of another window beside it, and of this one, with a hidden window between.
        let mut above = vec![(1, r(1700, 104, 1780, 124)), (2, r(808, 104, 888, 124))];
        assert_eq!(worn(&window, &mut above), 2);
        assert_eq!(above.len(), 1, "the other waits for its own");
        assert_eq!(worn(&window, &mut above), 0);
        assert_eq!(worn(&r(1000, 100, 1790, 700), &mut above), 1);
        // In a corner of the screen they reach to its very edge; far down a window there are none.
        assert_eq!(worn(&window, &mut vec![(3, r(820, 100, 901, 120))]), 3);
        assert_eq!(worn(&window, &mut vec![(4, r(808, 400, 888, 420))]), 0);
    }
    #[test]
    fn a_desktop_keeps_its_name() {
        let b = [0x12, 0x48, 0xB2, 0xA4, 0xF7, 0xE8, 0x7C, 0x44, 0x83, 0x89, 0xB4, 0xD0, 0x91, 0xE3, 0xB6, 0xEC];
        assert_eq!(guid(&b), GUID::from_u128(0xA4B24812_E8F7_447C_8389_B4D091E3B6EC));
    }
    #[test]
    fn what_the_desktops_are_asked_is_sent_in_order() {
        let (ask, rx) = channel();
        let d = Desks { ask };
        let area = RECT { left: 1, top: 2, right: 3, bottom: 4 };
        let _look = d.look(area, 7);
        d.create();
        d.remove(2);
        d.send(11, 1);
        d.landed();
        let _ = (d.switch(1), d.switch_behind(2));
        let got: Vec<Ask> = rx.try_iter().collect();
        assert!(matches!(&got[0], Ask::View(a, 7, _) if *a == area));
        assert!(matches!(got[1], Ask::Create) && matches!(got[2], Ask::Remove(2)) && matches!(got[3], Ask::Send(11, 1)) && matches!(got[4], Ask::Landed));
        assert!(matches!(got[5], Ask::Switch(1, _, false, _)) && matches!(got[6], Ask::Switch(2, _, true, _)));
        assert_eq!(got.len(), 7);
        // Where nobody answers any more, there is nothing to be seen.
        drop(rx);
        assert_eq!(d.windows(), []);
    }
    #[test]
    fn what_is_written_down_about_desktops_agrees_with_itself() {
        // Only reads. Somebody who never had a second desktop has nothing written down, and one desktop.
        let (count, now) = noted_now();
        assert!(count >= 1 && now < count);
        assert_eq!(all().len().max(1), count);
        assert!(shown().is_none_or(|s| all().contains(&s)));
        let names = names(count + 40);
        assert_eq!(names.len(), count + 40);
        assert_eq!(names[count + 39], format!("Desktop {}", count + 40));
        assert!(names.iter().all(|n| !n.is_empty()));
    }
    #[test]
    fn only_a_whole_picture_is_put_on_the_graphics_card() {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
        let mut gpu = None;
        // Painted by the processor, so that it works where there is no graphics card.
        unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut gpu), None, None) }
            .unwrap();
        let gpu = gpu.unwrap();
        let of = |w, h, n: usize| still(&gpu, &crate::os::picture::Picture { w, h, bgra: vec![0; n] });
        let t = of(3, 2, 24).unwrap();
        let mut d = D3D11_TEXTURE2D_DESC::default();
        unsafe { t.GetDesc(&mut d) };
        assert_eq!((d.Width, d.Height), (3, 2));
        for (w, h, n) in [(0, 2, 0), (3, 0, 0), (3, 2, 23), (3, 2, 25)] {
            assert!(of(w, h, n).is_none(), "{w}x{h} of {n}");
        }
    }

    /// A desktop's process that only there is in this test: two desktops with these windows, and a switch that goes as said.
    fn pretend(windows: Vec<Seen>, goes: std::sync::Arc<std::sync::atomic::AtomicBool>) -> (Desks, Receiver<&'static str>) {
        let (ask, rx) = channel();
        let (said, heard) = channel();
        std::thread::spawn(move || {
            while let Ok(a) = rx.recv() {
                match a {
                    Ask::View(_, _, tx) => _ = tx.send(View { count: 2, now: 0, windows: windows.clone() }),
                    Ask::Switch(_, _, _, tx) => _ = (tx.send(goes.load(std::sync::atomic::Ordering::SeqCst)), said.send("switch")),
                    Ask::Landed => _ = said.send("landed"),
                    _ => {}
                }
            }
        });
        (Desks { ask }, heard)
    }
    /// The whole glide from one desktop to another, on a desktop of its own that nobody sees; the other desktops are made up.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn a_glide_to_another_desktop_ends_and_says_so() {
        crate::desk::over::tests::unseen(w!("SuaveSlideTest"), slide);
    }
    fn slide(gpu: ID3D11Device) {
        use crate::desk::over::tests::pump;
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let hi = unsafe { GetModuleHandleW(None) }.unwrap();
        unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SuaveSlideTest"), ..Default::default() }) };
        let window =
            |x| unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("SuaveSlideTest"), w!(""), WS_POPUP | WS_VISIBLE, x, 40, 200, 100, None, None, Some(hi.into()), None) }.unwrap();
        let (one, two, all) = (window(20), window(260), window(500));
        pump(100);
        let seen = |h: HWND, desk, x| Seen {
            h: id(h),
            desk,
            at: RECT { left: x, top: 40, right: x + 200, bottom: 140 },
            through: false,
            round: 8.0,
            shade: true,
            active: false,
            beads: 0,
        };
        // The last one has been closed since it was seen.
        let gone = Seen { h: 12345, ..seen(one, Some(1), 20) };
        let goes = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (desks, heard) = pretend(vec![seen(one, Some(0), 20), seen(two, Some(1), 260), seen(all, None, 500), gone], goes.clone());
        let mut s = Slide::new((0, 0, 800, 600), 1.0, 0, &gpu).unwrap();
        assert!(!s.step(0.016) && !s.waits() && s.heading().is_none());
        assert!(!s.go(2, &desks), "there is no third");
        assert!(s.go(0, &desks) && !s.up, "it is there already");
        assert!(!s.go(1, &desks) && !s.up, "no wallpaper and no picture of one");
        s.behind = still(&gpu, &crate::os::picture::Picture { w: 800, h: 600, bgra: vec![0x40; 800 * 600 * 4] });
        let run = |s: &mut Slide| {
            let begun = Instant::now();
            while s.step(0.016) {
                assert!(begun.elapsed() < Duration::from_secs(10), "it never ends");
                pump(10);
            }
        };
        assert!(s.go(1, &desks) && s.up);
        assert_eq!((s.heading(), s.live.len()), (Some(1), 3), "a picture of each that is still there");
        assert!(s.waits());
        run(&mut s);
        // What was said to the desktop's process: waited for, for it is another thread.
        let said = || heard.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!([said(), said()], ["switch", "landed"]);
        assert_eq!((s.live.len(), s.up, s.heading()), (0, false, None));
        // Windows does not go along: it goes back to where Windows says it is, and ends.
        goes.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(s.go(1, &desks));
        pump(30);
        assert!(s.step(0.016) && !s.waits());
        assert_eq!(s.heading(), Some(noted().1));
        run(&mut s);
        assert_eq!([said(), said()], ["switch", "landed"]);
        // Held, it stays; and on another screen it goes along without asking for a switch.
        s.held = true;
        assert!(s.along(1, &desks, 0, s.behind.clone().as_ref()));
        assert!(s.along(1, &desks, 0, None) && !s.waits());
        (0..200).for_each(|_| assert!(s.step(0.016)));
        s.held = false;
        run(&mut s);
        assert!(heard.recv_timeout(Duration::from_millis(100)).is_err(), "nobody asked anything of the desktop's process");
        let win = s.kit.win;
        drop(s);
        pump(30);
        assert!(!unsafe { IsWindow(Some(win)) }.as_bool(), "the stage is still there");
        for h in [one, two, all] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}
