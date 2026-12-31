//! Putting the windows of other programs somewhere, and back. Before the first move a window gets two properties: whose doing it is, and
//! where it stood. They go with the window, and stay when we fall; so whoever cleans up can put all of them back.
use super::window::{class, cloaked, every};
use crate::os::dress;
use crate::tile::Place;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
use windows::Win32::UI::WindowsAndMessaging::*;

const MARK: PCWSTR = w!("Suave.Place");
const WAS: PCWSTR = w!("Suave.Place.Was");
/// It was maximised.
const LARGE: u32 = 1;

/// Which process has moved it, and how it was.
fn marked(h: HWND) -> (u32, u32) {
    let v = unsafe { GetPropW(h, MARK) }.0 as usize as u64;
    (v as u32, (v >> 32) as u32)
}
/// Four numbers of 16 bits each: a screen is not larger than that.
fn pack(p: Place) -> u64 {
    [p.x, p.y, p.w, p.h].iter().fold(0, |all, v| all << 16 | (*v).clamp(i16::MIN as i32, i16::MAX as i32) as i16 as u16 as u64)
}
fn unpack(v: u64) -> Place {
    let n = |at: u32| (v >> at) as u16 as i16 as i32;
    Place { x: n(48), y: n(32), w: n(16), h: n(0) }
}

fn corners(p: Place) -> RECT {
    RECT { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h }
}
fn place(r: RECT) -> Place {
    Place { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
}
/// All of a window, with the wide edge by which it is sized and which nobody sees.
fn outer(h: HWND) -> Place {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    place(r)
}
/// What is seen of it.
pub fn seen(h: HWND) -> Place {
    let mut r = RECT::default();
    match unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) } {
        Ok(()) => place(r),
        Err(_) => outer(h),
    }
}
/// Where it would be if it were neither maximised nor minimised.
fn usual(h: HWND) -> Place {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        if GetWindowPlacement(h, &mut p).is_err() || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return outer(h);
        }
    }
    // Counted from the corner of the room that bars leave, and that may be another one when it goes back.
    let n = place(p.rcNormalPosition);
    Place { x: n.x + m.rcWork.left - m.rcMonitor.left, y: n.y + m.rcWork.top - m.rcMonitor.top, ..n }
}
/// So far is the room on the screen of this place from the corner of that screen.
fn corner(p: Place) -> (i32, i32) {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let at = POINT { x: p.x + p.w / 2, y: p.y + p.h / 2 };
    let known = unsafe { GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut m) }.as_bool();
    if known {
        (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top)
    } else {
        (0, 0)
    }
}

/// Is it one that stands in the room with others: a window of a program, that can have any size, and that we may move?
pub fn tiles(h: HWND) -> bool {
    let style = dress::style(h);
    let sized = WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0;
    let owned = unsafe { GetWindow(h, GW_OWNER) }.is_ok_and(|o| !o.is_invalid());
    dress::framed(h) && style & sized == sized && !owned && !pinned(h) && class(h) != "ApplicationManager_DesktopShellWindow" && reach(h)
}
/// Kept above all others by somebody who wants it there.
fn pinned(h: HWND) -> bool {
    let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
    ex & WS_EX_TOPMOST.0 != 0 && marked(h).0 == 0 && std::env::var_os("TILE_PINNED").is_none()
}
/// Does it take in what it is told? One that is busy has not refused anything yet.
pub fn answers(h: HWND) -> bool {
    unsafe { !IsHungAppWindow(h).as_bool() && SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None).0 != 0 }
}
/// Of a program with more rights than we have nothing can be moved.
pub fn reach(h: HWND) -> bool {
    const TRY: PCWSTR = w!("Suave.Reach");
    marked(h).0 != 0 || unsafe { SetPropW(h, TRY, Some(HANDLE(1 as _))).map(|_| _ = RemovePropW(h, TRY)) }.is_ok()
}
/// Can it be seen on this desktop just now?
pub fn there(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !cloaked(h) }
}
/// The least that can be seen of it, as it says when somebody pulls its edge.
pub fn least(h: HWND) -> (i32, i32) {
    let (all, seen) = (outer(h), seen(h));
    let edge = (all.w - seen.w, all.h - seen.h);
    let mut m = MINMAXINFO { ptMinTrackSize: POINT { x: unsafe { GetSystemMetrics(SM_CXMINTRACK) }, y: unsafe { GetSystemMetrics(SM_CYMINTRACK) } }, ..Default::default() };
    unsafe {
        SendMessageTimeoutW(h, WM_GETMINMAXINFO, WPARAM(0), LPARAM(&mut m as *mut _ as isize), SMTO_ABORTIFHUNG, 80, None);
    }
    // One that says nonsense is not believed.
    let sane = |v: i32, edge: i32| (v - if (0..60).contains(&edge) { edge } else { 0 }).clamp(120, 1400);
    (sane(m.ptMinTrackSize.x, edge.0), sane(m.ptMinTrackSize.y, edge.1))
}
/// Has it never been moved by us?
pub fn fresh(h: HWND) -> bool {
    marked(h).0 == 0
}
/// Put it there, so that this is what is seen of it. Its order among the others stays, and so does the keyboard.
pub fn put(h: HWND, to: Place) -> bool {
    unsafe {
        if marked(h).0 == 0 {
            // Minimised in the meantime: what it takes up now is nothing to come back to. It is placed once it is there again.
            if IsIconic(h).as_bool() {
                return false;
            }
            let large = IsZoomed(h).as_bool();
            let was = if large { usual(h) } else { outer(h) };
            let mine = std::process::id() as u64 | ((large as u32 * LARGE) as u64) << 32;
            if SetPropW(h, WAS, Some(HANDLE(pack(was) as usize as _))).is_err() || SetPropW(h, MARK, Some(HANDLE(mine as usize as _))).is_err() {
                return false;
            }
        }
        if IsZoomed(h).as_bool() {
            // Without coming to the front. One that hangs would keep us as well, so it is not waited for.
            let _ = if answers(h) { ShowWindow(h, SW_SHOWNOACTIVATE) } else { ShowWindowAsync(h, SW_SHOWNOACTIVATE) };
        }
        let (all, seen) = (outer(h), seen(h));
        let at = Place { x: to.x - (seen.x - all.x), y: to.y - (seen.y - all.y), w: to.w + all.w - seen.w, h: to.h + all.h - seen.h };
        let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        SetWindowPos(h, None, at.x, at.y, at.w, at.h, how).is_ok()
    }
}
/// Behind that one, where nobody sees it. Neither moves, and neither gets the keyboard.
pub fn under(h: HWND, that: HWND) {
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(h, Some(that), 0, 0, 0, 0, how) };
}
/// Before all others, without the keyboard.
pub fn over(h: HWND) {
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, how) };
}
/// So that it can be seen on some screen: that one may be gone on which it stood.
fn on_a_screen(p: Place) -> Place {
    let r = corners(p);
    unsafe {
        if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
            return p;
        }
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return p;
        }
        let room = place(m.rcWork);
        let (w, h) = (p.w.min(room.w), p.h.min(room.h));
        Place { x: p.x.clamp(room.x, room.x + room.w - w), y: p.y.clamp(room.y, room.y + room.h - h), w, h }
    }
}
/// What has to be done to put a window back. Apart from the doing, so that all of it can be tried.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Return {
    /// It stays as it is now, and goes there when it is neither small nor large: how it is shown meanwhile, and whether it comes up large.
    Later { show: SHOW_WINDOW_CMD, large: bool },
    /// Moved there now, and maximised again.
    Now { large: bool },
}
/// `large`: it was maximised when we came. `small`, `zoomed` and `visible`: how it is now. `restores`: it was to come up large.
fn put_back(large: bool, small: bool, zoomed: bool, visible: bool, restores: bool) -> Return {
    if !(small || zoomed || !visible) {
        return Return::Now { large };
    }
    let show = match (visible, small) {
        (false, _) => SW_HIDE,
        (_, true) => SW_SHOWMINNOACTIVE,
        _ => SW_SHOWMAXIMIZED,
    };
    Return::Later { show, large: small && (large || restores) }
}
/// Back to where it was before we came.
pub fn back(h: HWND) {
    lay_back(h, true);
}
/// The same for one that has no room among the others: maximised it would lie over all of them.
pub fn aside(h: HWND) {
    lay_back(h, false);
}
fn lay_back(h: HWND, may_fill: bool) {
    let (who, how) = marked(h);
    // A film that fills the screen is left in peace. Its note stays, for the next one who cleans up.
    if who == 0 || super::window::fullscreen(super::id(h)).is_some() {
        return;
    }
    unsafe {
        let was = on_a_screen(unpack(GetPropW(h, WAS).0 as usize as u64));
        let large = may_fill && how & LARGE != 0;
        if MonitorFromRect(&corners(was), MONITOR_DEFAULTTONEAREST) != MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) {
            // Somebody has taken it to another screen, and there it stays.
            if large && !IsIconic(h).as_bool() && IsWindowVisible(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_SHOWMAXIMIZED);
            }
            let _ = RemovePropW(h, WAS);
            let _ = RemovePropW(h, MARK);
            return;
        }
        let (iconic, zoomed, visible) = (IsIconic(h).as_bool(), IsZoomed(h).as_bool(), IsWindowVisible(h).as_bool());
        // One that has been asked up after showing the desktop is not minimised any more, whatever it still looks like: said to it that it
        // is, it would go down again with nobody to bring it back.
        let coming = iconic && super::away::coming(super::id(h));
        let small = iconic && !coming;
        if was.w > 0 && was.h > 0 {
            if coming {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                if GetWindowPlacement(h, &mut p).is_ok() {
                    let (x, y) = corner(was);
                    p.rcNormalPosition = RECT { left: was.x - x, top: was.y - y, right: was.x - x + was.w, bottom: was.y - y + was.h };
                    let large = large || p.flags.contains(WPF_RESTORETOMAXIMIZED);
                    p.showCmd = if large { SW_SHOWMAXIMIZED } else { SW_SHOWNOACTIVATE }.0 as u32;
                    p.flags = WPF_ASYNCWINDOWPLACEMENT;
                    let _ = SetWindowPlacement(h, &p);
                }
                let _ = RemovePropW(h, WAS);
                let _ = RemovePropW(h, MARK);
                return;
            }
            match put_back(large, small, zoomed, visible, false) {
                Return::Later { .. } => {
                    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                    if GetWindowPlacement(h, &mut p).is_ok() {
                        let (x, y) = corner(was);
                        p.rcNormalPosition = RECT { left: was.x - x, top: was.y - y, right: was.x - x + was.w, bottom: was.y - y + was.h };
                        if let Return::Later { show, large } = put_back(large, small, zoomed, visible, p.flags.contains(WPF_RESTORETOMAXIMIZED)) {
                            p.flags = WPF_ASYNCWINDOWPLACEMENT | if large { WPF_RESTORETOMAXIMIZED } else { Default::default() };
                            p.showCmd = show.0 as u32;
                            let _ = SetWindowPlacement(h, &p);
                        }
                    }
                }
                Return::Now { large } => {
                    let go = || SetWindowPos(h, None, was.x, was.y, was.w, was.h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS);
                    let _ = go();
                    let to = MonitorFromPoint(POINT { x: was.x + was.w / 2, y: was.y + was.h / 2 }, MONITOR_DEFAULTTONEAREST);
                    if to != MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) {
                        // On a screen of another scale it changes its size on arrival.
                        let _ = go();
                    }
                    if large {
                        let _ = ShowWindowAsync(h, SW_SHOWMAXIMIZED);
                    }
                }
            }
        }
        let _ = RemovePropW(h, WAS);
        let _ = RemovePropW(h, MARK);
    }
}
/// What a Suave that is gone has moved is ours from now on, with the note of where it was.
pub fn adopt() {
    adopt_among(every());
}
fn adopt_among(all: Vec<HWND>) {
    for h in all {
        let (who, how) = marked(h);
        if dress::mine(who, std::process::id(), dress::lives, false) {
            let v = std::process::id() as u64 | (how as u64) << 32;
            let _ = unsafe { SetPropW(h, MARK, Some(HANDLE(v as usize as _))) };
        }
    }
}
/// Put back whatever a Suave that is gone has moved, and with `ours` what this one has.
pub fn sweep(ours: bool) {
    sweep_among(every(), ours);
    // And what it has put down to show the desktop comes up.
    super::away::sweep(false);
}
fn sweep_among(all: Vec<HWND>, ours: bool) {
    // From the lowest up, so that the one in front stays there.
    all.into_iter().rev().filter(|h| dress::mine(marked(*h).0, std::process::id(), dress::lives, ours)).for_each(back);
}
/// Is one of them still where a Suave that is gone had put it? After a sweep: one that fills the screen was left in peace.
pub fn left() -> bool {
    left_among(every())
}
fn left_among(all: Vec<HWND>) -> bool {
    all.into_iter().any(|h| dress::mine(marked(h).0, std::process::id(), dress::lives, false))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_place_fits_into_a_property() {
        for p in [Place { x: -1920, y: -8, w: 1936, h: 1056 }, Place { x: 0, y: 64, w: 1, h: 1 }, Place { x: 3840, y: 2160, w: 7680, h: 4320 }] {
            assert_eq!(unpack(pack(p)), p);
        }
    }
    /// On a window of our own that is never shown.
    #[test]
    fn it_goes_back_to_where_it_was() {
        let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_OVERLAPPEDWINDOW, 120, 130, 640, 480, None, None, None, None) }.unwrap();
        let first = outer(h);
        assert!(put(h, Place { x: 300, y: 310, w: 500, h: 400 }) && put(h, Place { x: 20, y: 30, w: 900, h: 700 }));
        assert_eq!(seen(h).w, 900);
        assert_ne!(outer(h), first);
        back(h);
        assert_eq!((outer(h), marked(h)), (first, (0, 0)));
        back(h);
        assert_eq!(outer(h), first);
        let _ = unsafe { DestroyWindow(h) };
    }

    #[test]
    fn how_a_window_goes_back_follows_how_it_is_now() {
        let later = |show, large| Return::Later { show, large };
        // large when we came, then now: small, zoomed, visible, to come up large
        let table = [
            ((false, false, false, true, false), Return::Now { large: false }),
            ((true, false, false, true, false), Return::Now { large: true }),
            ((false, false, true, true, false), later(SW_SHOWMAXIMIZED, false)),
            ((true, false, true, true, false), later(SW_SHOWMAXIMIZED, false)),
            ((false, true, false, true, false), later(SW_SHOWMINNOACTIVE, false)),
            ((true, true, false, true, false), later(SW_SHOWMINNOACTIVE, true)),
            ((false, true, false, true, true), later(SW_SHOWMINNOACTIVE, true)),
            ((false, false, false, false, false), later(SW_HIDE, false)),
            ((true, false, false, false, false), later(SW_HIDE, false)),
            ((true, true, false, false, false), later(SW_HIDE, true)),
        ];
        for ((large, small, zoomed, visible, restores), want) in table {
            assert_eq!(put_back(large, small, zoomed, visible, restores), want, "{large} {small} {zoomed} {visible} {restores}");
        }
    }

    /// A tiny window of our own, shown without the keyboard, behind all others, on the second screen if there is one. A tool window, so
    /// that no Suave that runs takes it for one to tile or to dress.
    fn shown(x: i32) -> HWND {
        unsafe {
            let second = !MonitorFromPoint(POINT { x: 1960, y: 200 }, MONITOR_DEFAULTTONULL).is_invalid();
            let x = x + if second { 1960 } else { 40 };
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, x, 200, 120, 90, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap();
            h
        }
    }
    fn above(a: HWND, b: HWND) -> bool {
        let all = every();
        all.iter().position(|h| *h == a) < all.iter().position(|h| *h == b)
    }

    /// To be run on purpose: it shows a window for a moment, which is not for somebody who plays.
    #[test]
    #[ignore]
    fn a_window_that_is_seen_goes_back_and_keeps_its_place_among_the_others() {
        use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        // As Suave itself is: else what is seen and where a window is are counted differently on a scaled screen.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let (other, h) = (shown(0), shown(20));
        let (first, over) = (outer(h), above(other, h));
        assert!(unsafe { IsWindowVisible(h) }.as_bool());
        assert!(put(h, Place { x: first.x + 40, y: first.y + 30, w: 140, h: 100 }));
        assert_ne!(outer(h), first);
        back(h);
        assert_eq!((outer(h), marked(h), above(other, h)), (first, (0, 0), over));
        assert!(unsafe { IsWindowVisible(h).as_bool() && GetForegroundWindow() != h });
        let _ = unsafe { (DestroyWindow(h), DestroyWindow(other)) };
    }

    /// Only over windows of our own, that are never shown: a sweep over all windows would move real ones.
    #[test]
    fn what_one_that_is_gone_has_moved_is_taken_over_or_put_back() {
        use std::os::windows::process::CommandExt;
        const NO_CONSOLE: u32 = 0x0800_0000;
        let new = || unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_OVERLAPPEDWINDOW, 120, 130, 640, 480, None, None, None, None) }.unwrap();
        let owned_by = |h: HWND, who: u32| {
            let v = who as u64 | (marked(h).1 as u64) << 32;
            unsafe { SetPropW(h, MARK, Some(HANDLE(v as usize as _))) }.unwrap();
        };
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let mut alive =
            std::process::Command::new(system.join("PING.EXE")).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(NO_CONSOLE).spawn().unwrap();
        let (gone, me) = (u32::MAX - 3, std::process::id());
        let (orphan, theirs, ours) = (new(), new(), new());
        let first = outer(orphan);
        let moved = Place { x: 300, y: 310, w: 500, h: 400 };
        for (h, who) in [(orphan, gone), (theirs, alive.id()), (ours, me)] {
            assert!(put(h, moved));
            owned_by(h, who);
        }
        let there = outer(theirs);
        let all = vec![orphan, theirs, ours];
        assert!(left_among(all.clone()) && !left_among(vec![theirs, ours]));
        sweep_among(all.clone(), false);
        assert_eq!((outer(orphan), marked(orphan).0), (first, 0));
        assert_eq!((outer(theirs), marked(theirs).0, outer(ours), marked(ours).0), (there, alive.id(), there, me));
        assert!(!left_among(all.clone()));
        // Taking over keeps the note of where it was, so that it can go back from here.
        assert!(put(orphan, moved));
        owned_by(orphan, gone);
        adopt_among(all.clone());
        assert_eq!((marked(orphan).0, marked(theirs).0, marked(ours).0), (me, alive.id(), me));
        sweep_among(all, true);
        assert_eq!((outer(orphan), outer(ours), marked(orphan).0, marked(ours).0), (first, first, 0, 0));
        assert_eq!((outer(theirs), marked(theirs).0), (there, alive.id()));
        let _ = alive.kill();
        let _ = alive.wait();
        let _ = unsafe { (DestroyWindow(orphan), DestroyWindow(theirs), DestroyWindow(ours)) };
    }
    /// Says what it was told to as the least it can be.
    unsafe extern "system" fn small_at_least(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> windows::Win32::Foundation::LRESULT {
        unsafe {
            if m != WM_GETMINMAXINFO {
                return DefWindowProcW(h, m, w, l);
            }
            let told = GetWindowLongPtrW(h, GWLP_USERDATA);
            if told != 0 {
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: told as i32, y: told as i32 };
            }
            windows::Win32::Foundation::LRESULT(0)
        }
    }
    fn quiet() -> HWND {
        unsafe {
            let class = w!("Suave.Test.Least");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(small_at_least), lpszClassName: class, ..Default::default() });
            CreateWindowExW(WS_EX_NOACTIVATE, class, None, WS_POPUP, 100, 100, 300, 200, None, None, None, None).unwrap()
        }
    }
    #[test]
    fn what_a_window_says_is_the_least_of_it_is_believed_within_reason() {
        let h = quiet();
        assert!(answers(h));
        let says = |v: isize| {
            unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, v) };
            least(h)
        };
        // Its unseen edge, if it has one, is not counted.
        let (w, t) = says(700);
        assert!((640..=700).contains(&w) && (640..=700).contains(&t), "{w} {t}");
        assert_eq!((says(1), says(-5000), says(100_000)), ((120, 120), (120, 120), (1400, 1400)));
        // One that says nothing gets the least Windows lets any window be.
        let (w, t) = says(0);
        assert!((120..=1400).contains(&w) && (120..=1400).contains(&t), "{w} {t}");
        unsafe { DestroyWindow(h) }.unwrap();
        assert!(!answers(h));
    }
    #[test]
    fn a_window_of_our_own_never_stands_among_the_others() {
        let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, None, None, None, None) }.unwrap();
        assert!(!tiles(h) && !there(h) && fresh(h));
        assert!(put(h, Place { x: 40, y: 50, w: 400, h: 300 }));
        assert!(!fresh(h));
        back(h);
        assert!(fresh(h));
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn a_window_is_put_behind_another_without_being_shown() {
        let (a, b) = (quiet(), quiet());
        let lies_above = |one: HWND, other: HWND| {
            let mut h = one;
            while let Ok(next) = unsafe { GetWindow(h, GW_HWNDNEXT) } {
                if next == other {
                    return true;
                }
                h = next;
            }
            false
        };
        under(a, b);
        assert!(lies_above(b, a) && !lies_above(a, b));
        under(b, a);
        assert!(lies_above(a, b) && !lies_above(b, a));
        // Before all others where Windows lets one that is not in front do that. Never shown by it.
        over(b);
        assert!(!there(a) && !there(b));
        let _ = unsafe { (DestroyWindow(a), DestroyWindow(b)) };
    }
    #[test]
    fn what_stood_on_a_screen_that_is_gone_comes_to_one_that_is_there() {
        let Some(s) = crate::os::screens().into_iter().next() else { return };
        let here = Place { x: s.x + 10, y: s.y + 10, w: 200, h: 100 };
        assert_eq!(on_a_screen(here), here);
        for gone in [Place { x: -30_000, y: -30_000, w: 400, h: 300 }, Place { x: 30_000, y: 30_000, w: 30_000, h: 30_000 }] {
            let p = on_a_screen(gone);
            assert!(unsafe { !MonitorFromRect(&corners(p), MONITOR_DEFAULTTONULL).is_invalid() }, "{p:?}");
            assert!(p.w <= gone.w && p.h <= gone.h && p.w > 0 && p.h > 0, "{p:?}");
        }
        let (x, y) = corner(here);
        assert!(x >= 0 && y >= 0);
    }
    #[test]
    fn a_number_too_large_for_a_property_stays_at_the_edge() {
        let p = unpack(pack(Place { x: i32::MIN, y: -40_000, w: 40_000, h: i32::MAX }));
        assert_eq!(p, Place { x: -32768, y: -32768, w: 32767, h: 32767 });
        assert_eq!(place(corners(Place { x: -5, y: 6, w: 7, h: 8 })), Place { x: -5, y: 6, w: 7, h: 8 });
    }
}
