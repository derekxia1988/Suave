//! Room for the bar at its edge of the screen, so that maximised windows leave it free.
//!
//! Explorer hands it out (SHAppBarMessage) to a window, and takes it back by itself within some 50 ms when that window is gone, also when
//! its process was killed. So no helper is needed. All questions are asked by one thread that is only there while room is taken,
//! because Explorer may take seconds to answer.
use super::Screen;
use crate::base::side::Side;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONULL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThreadId, INFINITE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Whom the room is for. Each has a strip of its own on a screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Of {
    Bar,
    Dock,
}
/// Keeps the room for as long as it lives.
#[derive(Debug)]
pub struct Edge {
    ticket: u64,
}
#[derive(Clone, Copy)]
struct Wish {
    ticket: u64,
    screen: isize,
    of: Of,
    side: Side,
    /// The strip that is wanted, at the very edge.
    place: RECT,
}
/// What is wanted, by whoever holds an `Edge`, and how far the thread has come with it.
struct Plan {
    wishes: Vec<Wish>,
    last: u64,
    running: bool,
    /// Its id, once it hears messages.
    thread: u32,
    /// Changes so far, and how many of them have been carried out.
    asked: u64,
    done: u64,
}
static PLAN: Mutex<Plan> = Mutex::new(Plan { wishes: vec![], last: 0, running: false, thread: 0, asked: 0, done: 0 });
static DONE: Condvar = Condvar::new();
fn plan() -> MutexGuard<'static, Plan> {
    PLAN.lock().unwrap_or_else(|e| e.into_inner())
}
impl Plan {
    fn changed(&mut self) {
        self.asked += 1;
        if !self.running {
            self.running = true;
            super::spawn("edge", work);
        } else if self.thread != 0 {
            let _ = unsafe { PostThreadMessageW(self.thread, CHANGED, WPARAM(0), LPARAM(0)) };
        }
    }
}
impl Edge {
    /// `px` pixels at this side of this screen, next to nothing else. Must never block the caller: Explorer answers these questions,
    /// and it may be busy or gone for seconds.
    /// While another one of the same for the same screen still lives the newer one counts, so that windows move once when they are exchanged.
    /// It is always asked for at the very edge, whatever place `screen` names: Explorer pushes a bar in past those of others, but
    /// never out again, and a place that was measured while an older strip was still there would keep a gap beside it.
    /// Another side for the same screen moves the strip there.
    pub fn take(screen: &Screen, px: i32, side: Side, of: Of) -> Edge {
        let edge = info(screen.id).map_or(RECT { left: screen.x, top: screen.y, right: screen.x + screen.w, bottom: screen.y + screen.h }, |i| i.rcMonitor);
        let mut p = plan();
        p.last += 1;
        let ticket = p.last;
        let place = strip(edge, side, px);
        p.wishes.push(Wish { ticket, screen: screen.id, of, side, place });
        p.changed();
        Edge { ticket }
    }
}
impl Drop for Edge {
    fn drop(&mut self) {
        let mut p = plan();
        p.wishes.retain(|w| w.ticket != self.ticket);
        p.changed();
    }
}
/// Whoever still holds some does not answer any more, and nobody is to be left without room for that.
pub fn give_all() {
    let mut p = plan();
    p.wishes.clear();
    p.changed();
}
/// Wait until all that was given back has really arrived. False if it has not by then, because Explorer is busy or gone: what `room`
/// says may still be without our strip, so better ask again a little later than build on it. That does not go on forever: some seconds
/// after Explorer has agreed, what there is counts.
pub fn settle(most: Duration) -> bool {
    let p = plan();
    let goal = p.asked;
    let (p, _) = DONE.wait_timeout_while(p, most, |p| p.done < goal).unwrap_or_else(|e| e.into_inner());
    p.done >= goal
}

fn info(screen: isize) -> Option<MONITORINFO> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(HMONITOR(screen as *mut _), &mut i) }.as_bool().then_some(i)
}

/// The `px` pixels of a screen along one of its sides.
fn strip(screen: RECT, side: Side, px: i32) -> RECT {
    match side {
        Side::Top => RECT { bottom: screen.top + px, ..screen },
        Side::Bottom => RECT { top: screen.bottom - px, ..screen },
        Side::Left => RECT { right: screen.left + px, ..screen },
        Side::Right => RECT { left: screen.right - px, ..screen },
    }
}
/// Where a strip begins that may be pushed in from its edge: the coordinate of its outer side.
fn outer(r: RECT, side: Side) -> i32 {
    match side {
        Side::Top => r.top,
        Side::Bottom => r.bottom,
        Side::Left => r.left,
        Side::Right => r.right,
    }
}
/// The strip `place`, as thick as it is, with its outer side at `at`.
fn pushed(place: RECT, side: Side, at: i32) -> RECT {
    let (w, h) = (place.right - place.left, place.bottom - place.top);
    match side {
        Side::Top => RECT { top: at, bottom: at + h, ..place },
        Side::Bottom => RECT { top: at - h, bottom: at, ..place },
        Side::Left => RECT { left: at, right: at + w, ..place },
        Side::Right => RECT { left: at - w, right: at, ..place },
    }
}
/// How much of a screen is taken on a side: what `screen` has and `work` has not.
fn missing(screen: RECT, work: RECT, side: Side) -> i32 {
    match side {
        Side::Top => work.top - screen.top,
        Side::Bottom => screen.bottom - work.bottom,
        Side::Left => work.left - screen.left,
        Side::Right => screen.right - work.right,
    }
}
fn abe(side: Side) -> u32 {
    match side {
        Side::Top => ABE_TOP,
        Side::Bottom => ABE_BOTTOM,
        Side::Left => ABE_LEFT,
        Side::Right => ABE_RIGHT,
    }
}

const CHANGED: u32 = WM_APP;
/// What Explorer tells the window that holds the room.
const NEWS: u32 = WM_APP + 1;
/// Room that Explorer has given to a window of ours.
struct Bar {
    wish: Wish,
    window: HWND,
    /// Where its outer side is.
    at: Cell<i32>,
}
/// Such a question is under way. When the tray is ours it arrives there, and points to our own memory; from anybody else at any other
/// time, that is not to be believed.
pub(super) static ASKING: AtomicBool = AtomicBool::new(false);
impl Bar {
    fn ask(&self, what: u32, rc: RECT) -> RECT {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.window, uCallbackMessage: NEWS, uEdge: abe(self.wish.side), rc, ..Default::default() };
        ASKING.store(true, SeqCst);
        unsafe { SHAppBarMessage(what, &mut d) };
        ASKING.store(false, SeqCst);
        d.rc
    }
    fn take(&self) {
        // One that is known already is left as it is; an Explorer that has just started knows nobody.
        super::trace("room asked for");
        self.ask(ABM_NEW, RECT::default());
        self.put(self.free());
        super::trace("room given");
    }
    /// Bars of other programs that were there first push ours in.
    fn free(&self) -> i32 {
        outer(self.ask(ABM_QUERYPOS, self.wish.place), self.wish.side)
    }
    fn put(&self, at: i32) {
        self.at.set(at);
        // They do not make it thinner.
        self.ask(ABM_SETPOS, pushed(self.wish.place, self.wish.side, at));
    }
    /// Something else has changed. Only a new place is worth asking for: every bar hears of it when one is put somewhere, and two
    /// of them would answer each other forever.
    fn follow(&self) {
        let at = self.free();
        if at != self.at.get() {
            self.put(at);
        }
    }
    fn leave(self) -> Gone {
        let (place, side) = (self.wish.place, self.wish.side);
        let screen = info(self.wish.screen).map_or(place, |i| i.rcMonitor);
        // As far in as the far side of our strip.
        let ours = missing(screen, pushed(place, side, self.at.get()).inner(screen, side), side);
        let taken = above(&self.wish).map_or(ours, |a| a.max(ours));
        self.ask(ABM_REMOVE, RECT::default());
        Gone { bar: self, taken, since: Instant::now() }
    }
}
/// What would be left of a screen beside a strip.
trait Beside {
    fn inner(self, screen: RECT, side: Side) -> RECT;
}
impl Beside for RECT {
    fn inner(self, screen: RECT, side: Side) -> RECT {
        match side {
            Side::Top => RECT { top: self.bottom, ..screen },
            Side::Bottom => RECT { bottom: self.top, ..screen },
            Side::Left => RECT { left: self.right, ..screen },
            Side::Right => RECT { right: self.left, ..screen },
        }
    }
}
/// How much of the screen all bars together have taken from that side.
fn above(w: &Wish) -> Option<i32> {
    // A screen that changes may be known by another name afterwards.
    let i = info(w.screen).or_else(|| info(unsafe { MonitorFromPoint(POINT { x: w.place.left, y: w.place.top }, MONITOR_DEFAULTTONULL) }.0 as isize))?;
    Some(missing(i.rcMonitor, i.rcWork, w.side))
}
/// Room that was given back. Explorer answers first and makes the room afterwards.
struct Gone {
    /// Its window stays until then, because it hears when the room changes.
    bar: Bar,
    /// As much was taken with our strip.
    taken: i32,
    since: Instant,
}
/// So long after Explorer has agreed nothing more will come: the bar of another program may have stayed where ours had pushed it.
const ENOUGH: Duration = Duration::from_secs(5);
impl Gone {
    /// Also true if the strip has never been there, or if its screen is gone.
    fn arrived(&self) -> bool {
        above(&self.bar.wish).is_none_or(|a| a < self.taken) || self.since.elapsed() > ENOUGH
    }
}
impl Drop for Bar {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
unsafe extern "system" fn hear(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Whoever closes all windows of a program means those that can be seen. Without this one the room would be lost.
    if m == WM_CLOSE {
        return LRESULT(0);
    }
    if m == NEWS {
        // Only a message that is posted comes out of the loop below, where the bars are known.
        if wp.0 as u32 == ABN_POSCHANGED {
            let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), NEWS, WPARAM(h.0 as usize), LPARAM(0)) };
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}
fn window() -> Option<HWND> {
    let name = w!("Suave.Edge");
    unsafe {
        let ours = GetModuleHandleW(None).ok()?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), hInstance: ours, lpszClassName: name, ..Default::default() });
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, name, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(ours), None).ok()
    }
}
fn work() {
    let mut m = MSG::default();
    // Asking once makes the queue; before that nobody can post anything to us.
    let _ = unsafe { PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE) };
    let mut bars: Vec<Bar> = vec![];
    let mut gone: Vec<Gone> = vec![];
    plan().thread = unsafe { GetCurrentThreadId() };
    loop {
        let (asked, wishes) = {
            let p = plan();
            (p.asked, p.wishes.clone())
        };
        carry_out(&wishes, &mut bars, &mut gone);
        loop {
            gone.retain(|g| !g.arrived());
            if gone.is_empty() {
                let mut p = plan();
                p.done = asked;
                DONE.notify_all();
                if p.asked == asked && p.wishes.is_empty() {
                    (p.running, p.thread) = (false, 0);
                    return;
                }
            }
            // Windows sends a message to every window when the room changes. The time is only there in case it does not.
            unsafe { MsgWaitForMultipleObjects(None, false, if gone.is_empty() { INFINITE } else { 50 }, QS_ALLINPUT) };
            if heard(&bars) {
                break;
            }
        }
    }
}
/// Deal with what has come in. True if something else is wanted now.
fn heard(bars: &[Bar]) -> bool {
    let (mut m, mut changed) = (MSG::default(), false);
    while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
        match (m.hwnd.is_invalid(), m.message) {
            (true, CHANGED) => changed = true,
            // Explorer tells that a bar above ours has come or gone.
            (true, NEWS) => bars.iter().filter(|b| b.window.0 as usize == m.wParam.0).for_each(Bar::follow),
            _ => _ = unsafe { DispatchMessageW(&m) },
        }
    }
    changed
}
fn carry_out(wishes: &[Wish], bars: &mut Vec<Bar>, gone: &mut Vec<Gone>) {
    // The newest wish of each for a screen is the one that counts.
    let same = |a: &Wish, b: &Wish| (a.screen, a.of) == (b.screen, b.of);
    let newest = |of: &Wish| wishes.iter().rev().find(|w| same(w, of));
    let mut k = 0;
    while k < bars.len() {
        match newest(&bars[k].wish) {
            None => gone.push(bars.swap_remove(k).leave()),
            Some(w) => {
                if w.ticket != bars[k].wish.ticket {
                    // Also when nothing about it is new: it is asked for again after Explorer has been started again.
                    bars[k].wish = *w;
                    bars[k].take();
                }
                k += 1;
            }
        }
    }
    for w in wishes {
        if !bars.iter().any(|b| same(&b.wish, w)) {
            let (Some(wish), Some(window)) = (newest(w), window()) else { continue };
            // What is taken again will not come back.
            gone.retain(|g| !same(&g.bar.wish, w));
            let bar = Bar { wish: *wish, window, at: Cell::new(0) };
            bar.take();
            bars.push(bar);
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::super::{room, screens};
    use super::*;
    /// Moves the windows of whoever sits in front of the screen, for about a second.
    #[test]
    #[ignore]
    fn room_comes_and_goes() {
        let Some(s) = screens().into_iter().next() else { return };
        let before = room(s.id);
        let old = Edge::take(&s, 40, Side::Top, Of::Bar);
        assert!(settle(Duration::from_secs(2)));
        std::thread::sleep(Duration::from_millis(300));
        let taken = room(s.id);
        // The new one is made before the old one goes, by somebody who has measured the screen with the old one still there.
        let new = Edge::take(&Screen { y: s.y + 40, h: s.h - 40, ..s.clone() }, 44, Side::Top, Of::Bar);
        drop(old);
        let mut arrived = settle(Duration::from_secs(2));
        std::thread::sleep(Duration::from_millis(300));
        let exchanged = room(s.id);
        drop(new);
        arrived &= settle(Duration::from_secs(2));
        let after = room(s.id);
        assert_eq!(before, after);
        assert!(arrived);
        let (_, top, _, h) = before.unwrap_or_default();
        assert_eq!(taken.map(|r| (r.1, r.3)), Some((top + 40, h - 40)));
        assert_eq!(exchanged.map(|r| (r.1, r.3)), Some((top + 44, h - 44)));
        assert!(!plan().running);
    }
    #[test]
    fn nothing_to_wait_for() {
        let begun = Instant::now();
        assert!(settle(Duration::from_secs(5)));
        assert!(begun.elapsed() < Duration::from_secs(5));
    }
    /// Nothing is asked of Explorer here: the strip is only as if it had been there.
    #[test]
    fn what_has_not_come_back_is_not_called_so() {
        let Some(s) = screens().into_iter().next() else { return };
        let Some(i) = info(s.id) else { return };
        let wish = Wish { ticket: 0, screen: s.id, of: Of::Bar, side: Side::Top, place: i.rcMonitor };
        let now = above(&wish).unwrap_or_default();
        let gone = |wish, taken, since| Gone { bar: Bar { wish, window: HWND::default(), at: Cell::new(0) }, taken, since };
        assert!(!gone(wish, now, Instant::now()).arrived());
        assert!(gone(wish, now + 40, Instant::now()).arrived());
        assert!(Instant::now().checked_sub(ENOUGH * 2).is_none_or(|t| gone(wish, now, t).arrived()));
        // The same screen under a new name, and one that was taken away.
        assert!(!gone(Wish { screen: 0, ..wish }, now, Instant::now()).arrived());
        let far = RECT { left: -30_000, top: -30_000, right: -29_000, bottom: -29_000 };
        assert!(gone(Wish { screen: 0, place: far, ..wish }, now, Instant::now()).arrived());
    }
    #[test]
    fn room_is_asked_for_on_the_chosen_side() {
        let screen = RECT { left: -100, top: 0, right: 1820, bottom: 1080 };
        let at = |side| strip(screen, side, 44);
        let all = |r: RECT| (r.left, r.top, r.right, r.bottom);
        assert_eq!(all(at(Side::Top)), (-100, 0, 1820, 44));
        assert_eq!(all(at(Side::Bottom)), (-100, 1036, 1820, 1080));
        assert_eq!(all(at(Side::Left)), (-100, 0, -56, 1080));
        assert_eq!(all(at(Side::Right)), (1776, 0, 1820, 1080));
        for side in Side::ALL {
            let r = at(side);
            // At the very edge it is where it was asked for, and pushed in it keeps its thickness.
            assert_eq!(all(pushed(r, side, outer(r, side))), all(r), "{side:?}");
            let further = outer(r, side) + if matches!(side, Side::Top | Side::Left) { 30 } else { -30 };
            let q = pushed(r, side, further);
            assert_eq!((q.right - q.left, q.bottom - q.top, outer(q, side)), (r.right - r.left, r.bottom - r.top, further), "{side:?}");
            // What it takes of the screen, at the edge and pushed in.
            assert_eq!(missing(screen, r.inner(screen, side), side), 44, "{side:?}");
            assert_eq!(missing(screen, q.inner(screen, side), side), 74, "{side:?}");
        }
        assert_eq!([Side::Top, Side::Right, Side::Bottom, Side::Left].map(abe), [ABE_TOP, ABE_RIGHT, ABE_BOTTOM, ABE_LEFT]);
    }
    #[test]
    fn it_cannot_be_closed_from_outside() {
        let Some(h) = window() else { return };
        unsafe {
            SendMessageW(h, WM_CLOSE, None, None);
            SendMessageW(h, WM_SYSCOMMAND, Some(WPARAM(SC_CLOSE as usize)), None);
            assert!(IsWindow(Some(h)).as_bool());
            assert!(DestroyWindow(h).is_ok());
        }
    }
    /// No room is asked for here: there is no wish, only the thread that would see to it.
    #[test]
    fn giving_back_what_nobody_holds_is_done_and_the_thread_goes() {
        let before = plan().asked;
        drop(Edge { ticket: u64::MAX });
        give_all();
        assert!(plan().asked >= before + 2);
        assert!(settle(Duration::from_secs(5)));
        let until = Instant::now() + Duration::from_secs(5);
        while plan().running && Instant::now() < until {
            std::thread::yield_now();
        }
        let p = plan();
        assert!(!p.running && p.thread == 0 && p.wishes.is_empty() && p.done == p.asked);
    }
    #[test]
    fn only_a_screen_that_is_there_is_known() {
        assert!(info(0).is_none());
        assert!(screens().first().is_none_or(|s| info(s.id).is_some_and(|i| i.rcMonitor.right - i.rcMonitor.left > 0)));
    }
    /// What the loop of the thread gets: a wish that has changed, or news for one of its windows.
    #[test]
    fn news_of_explorer_and_changed_wishes_are_told_apart() {
        let mut m = MSG::default();
        let _ = unsafe { PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE) };
        assert!(!heard(&[]));
        let Some(h) = window() else { return };
        let mut told = || {
            let mut all = vec![];
            while unsafe { PeekMessageW(&mut m, Some(HWND(-1isize as _)), NEWS, NEWS, PM_REMOVE) }.as_bool() {
                all.push(m.wParam.0);
            }
            all
        };
        unsafe {
            // Only that bars have moved is passed on, with the window it was said to.
            SendMessageW(h, NEWS, Some(WPARAM(ABN_FULLSCREENAPP as usize)), None);
            assert_eq!(told(), []);
            SendMessageW(h, NEWS, Some(WPARAM(ABN_POSCHANGED as usize)), None);
            assert_eq!(told(), [h.0 as usize]);
            let us = GetCurrentThreadId();
            // News for a window that holds nothing any more is nothing to do; a changed wish is.
            PostThreadMessageW(us, NEWS, WPARAM(h.0 as usize), LPARAM(0)).unwrap();
            assert!(!heard(&[]));
            PostThreadMessageW(us, CHANGED, WPARAM(0), LPARAM(0)).unwrap();
            PostThreadMessageW(us, WM_NULL, WPARAM(0), LPARAM(0)).unwrap();
            assert!(heard(&[]) && !heard(&[]));
            DestroyWindow(h).unwrap();
        }
    }
}
