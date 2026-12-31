//! The tiling of real windows, on a thread of its own: it waits for other programs now and then, and the one that draws the shell never may.
//! Which place belongs to whom is decided in `tile.rs`, and what is done to a window in `os/place.rs`; here is when.
//!
//! Windows tells of every window that comes, goes or is moved. After each of these all of them are looked at once, so nothing depends on
//! having heard everything, or in the right order.
#[cfg(feature = "tour")]
use crate::desk::shift::Shift;
use crate::desk::{self, shift::Move};
mod hint;
use crate::os::dress;
use crate::os::place::{self, answers, least, over, put, seen, there, under};
use crate::os::window::{self, every};
use crate::os::{self, hwnd, id};
use crate::tile::{beside, Id, Kind, Laid, Least, Place, Plan, Room, Seam, Way};
use hint::Hint;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
#[cfg(feature = "tour")]
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::{CoCreateInstance, CoIncrementMTAUsage, CLSCTX_ALL};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How it is wanted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish {
    /// The air between two windows and around them, in units.
    pub gap: f32,
    pub kind: Kind,
    /// For the place where a window will land: its colour, as Windows has them, and how fast it goes, as a spring; 0 is at once.
    pub ink: u32,
    pub speed: f32,
}

/// What the keys ask for, of the window in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Do {
    Go(Way),
    Move(Way),
    Grow(Way),
    Float,
    Fill,
    Close,
}
/// Says that windows of this screen are about to go somewhere, and wants to hear when their pictures stand in their place. False: they jump.
type Show = Arc<dyn Fn(isize, Vec<Move>, Sender<bool>) + Send + Sync>;

/// A thread that tiles, and the word that ends it. Each has its own: one that is called off may still be busy when the next one begins.
type Worker = (JoinHandle<()>, Arc<AtomicBool>);
static ORDER: Mutex<(Option<Wish>, Vec<Do>)> = Mutex::new((None, vec![]));
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
/// The window of the thread that takes our messages; 0 while there is none.
static HOME: AtomicIsize = AtomicIsize::new(0);
/// The windows that have a place, for the one who listens to the keys.
static PLACED: Mutex<BTreeSet<Id>> = Mutex::new(BTreeSet::new());
/// Those of ribbons of which some wait beside their screen: the number of the screen, and where along the ribbon each stands. For all
/// desktops, where none of them may lie behind another.
static RIBBONS: Mutex<Vec<(Id, u32, i32)>> = Mutex::new(vec![]);
/// The windows of the ribbons of a screen that has more of them than it can show, from the start of the ribbon to its end.
pub fn ribbons(screen: u32) -> Vec<isize> {
    let mut all: Vec<(Id, u32, i32)> = RIBBONS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| r.1 == screen).copied().collect();
    all.sort_by_key(|r| r.2);
    all.into_iter().map(|r| r.0).collect()
}
const NEWS: u32 = WM_APP + 1;
const AGAIN: u32 = WM_APP + 2;
const TOLD: u32 = WM_APP + 3;

/// Windows tile like this from now on, or stand as they like again.
pub fn wear(wish: Option<Wish>, show: impl Fn(isize, Vec<Move>, Sender<bool>) + Send + Sync + 'static) {
    let Some(wish) = wish else {
        // What an earlier run has left, though nobody wants it any more. Once will do.
        static TIDY: std::sync::Once = std::sync::Once::new();
        TIDY.call_once(|| crate::os::spawn("tidy", || place::sweep(false)));
        // Whoever draws has no time to wait for it.
        return end();
    };
    ORDER.lock().unwrap_or_else(|e| e.into_inner()).0 = Some(wish);
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if worker.as_ref().is_some_and(|w| !w.0.is_finished() && !w.1.load(SeqCst)) {
        return news();
    }
    let (show, over): (Show, _) = (Arc::new(show), Arc::new(AtomicBool::new(false)));
    let (before, mine) = (worker.take(), over.clone());
    let work = move || {
        // The one before still puts windows back, and would do so with those that have just been tiled again.
        if let Some((w, _)) = before {
            let _ = w.join();
        }
        live(wish, Some(show), || mine.load(SeqCst))
    };
    *worker = std::thread::Builder::new().name("tiles".into()).stack_size(512 << 10).spawn(work).ok().map(|w| (w, over));
}
/// Nobody tiles any more: said, and not waited for.
fn end() {
    ORDER.lock().unwrap_or_else(|e| e.into_inner()).0 = None;
    if let Some(w) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        w.1.store(true, SeqCst);
    }
    news();
}
/// Everybody back to where they were. Waits for that, but not for ever.
pub fn off() {
    end();
    let begun = Instant::now();
    let done = || WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|w| w.0.is_finished());
    while !done() && begun.elapsed() < Duration::from_millis(1500) {
        news();
        std::thread::sleep(Duration::from_millis(5));
    }
}
pub fn tell(what: Do) {
    ORDER.lock().unwrap_or_else(|e| e.into_inner()).1.push(what);
    news();
}
/// The room has changed, or may have: a bar, the dock, the screen.
pub fn again() {
    post(AGAIN, 0, 0);
}
fn news() {
    post(NEWS, 0, 0);
}
fn post(what: u32, a: usize, b: isize) {
    let h = HOME.load(SeqCst);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(h as _)), what, WPARAM(a), LPARAM(b)) };
    }
}
/// Is there a window in front that has no place among the tiles? Then the arrows are for Windows, which may still put it somewhere.
pub fn loose() -> bool {
    let h = unsafe { GetForegroundWindow() };
    dress::framed(h) && PLACED.try_lock().is_ok_and(|p| !p.contains(&id(h)))
}

/// So many milliseconds after the last word of Windows everything is looked at: a program that opens says a lot at once.
const LULL: u32 = 12;
/// When windows go down or come up it is often all of them, one after the other.
const CROWD: u32 = 90;
/// And this much later once more, whether everybody stands where it was put.
const AFTER: u32 = 160;
const LOOK: usize = 1;
const CHECK: usize = 2;
/// Where the window would land that somebody pulls.
const LAND: usize = 3;
/// So often a window is asked before it is believed that it cannot; one that does not answer is asked for longer.
const ASKED: u32 = 3;
const PATIENT: u32 = 20;
/// So often those beside a window follow while its edge is pulled.
const FOLLOW: Duration = Duration::from_millis(30);
/// One that goes from its place by itself more often than this in so long a time is let be.
const STUBBORN: (u32, Duration) = (4, Duration::from_secs(10));

/// The desktop of somebody who has only one, and whose Windows has no number for it.
const ONLY: u128 = 1;
/// What Windows says of a window that is shown on every desktop, or whose program is.
const EVERYWHERE: [u128; 2] = [0xBB64_D5B7_4DE3_4AB2_A87C_DB76_01AE_A7DC, 0xC2DD_EA68_66F2_4CF9_8264_1BFD_00FB_BBAC];
/// A desktop, on one of the screens. Each has a spiral of its own.
type Hearth = (u128, u32);

/// A screen, and what bars leave of it.
#[derive(Clone, Copy)]
struct Floor {
    id: isize,
    /// It keeps this number when it is switched off and on again.
    number: u32,
    scale: f32,
    all: Place,
    room: Room,
}
/// The room for tiles in what bars leave of a screen: the air at its edge is the air between two windows.
fn room_in((x, y, w, h): (i32, i32, i32, i32), gap: f32, scale: f32) -> Room {
    let gap = (gap * scale).round() as i32;
    Room { at: Place { x: x + gap, y: y + gap, w: w - 2 * gap, h: h - 2 * gap }, gap }
}
/// An edge of a window was pulled: `was` is its place among the others, `from` where it stood when that began, and `is` where it stands. Each
/// edge that has moved takes its gap along.
/// Has it been pulled by an edge? Then the edges across from that stay. By its title all of it moves, also if it changes its size on the way, for
/// on a screen of another scale it does.
fn by_edge(from: Place, is: Place) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= 2;
    let level = near(from.x, is.x) || near(from.x + from.w, is.x + is.w);
    let upright = near(from.y, is.y) || near(from.y + from.h, is.y + is.h);
    (from.w, from.h) != (is.w, is.h) && level && upright
}
fn pulled(s: &mut Plan, (was, from, is): (Place, Place, Place), seams: &[Seam], room: Room, need: Least) {
    let gap = room.gap;
    let edges = [
        (true, was.x, from.x, is.x, -gap),
        (true, was.x + was.w, from.x + from.w, is.x + is.w, 0),
        (false, was.y, from.y, is.y, -gap),
        (false, was.y + was.h, from.y + from.h, is.y + is.h, 0),
    ];
    for (level, old, _, new, off) in edges.into_iter().filter(|e| e.2 != e.3) {
        let along = |p: &Place| if level { p.y < was.y + was.h && was.y < p.y + p.h } else { p.x < was.x + was.w && was.x < p.x + p.w };
        let seam = seams.iter().find(|s| s.level == level && (if level { s.at.x } else { s.at.y }) == old + off && along(&s.at));
        if let Some(seam) = seam {
            s.pull(seam, new + off, room, need);
        }
    }
}
/// Where one stands that is let float: in the middle and of a size that shows it.
fn afloat(r: Place, least: (i32, i32)) -> Place {
    let (w, h) = ((r.w * 11 / 20).max(least.0).min(r.w), (r.h * 13 / 20).max(least.1).min(r.h));
    Place { x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w, h }
}
/// The least that one can be which was sent to `p` and is `is`: where it is larger, that much, and no more than there is.
fn larger_than(p: Place, is: Place, room: Place, had: (i32, i32)) -> (i32, i32) {
    (if is.w > p.w { is.w.min(room.w) } else { had.0 }, if is.h > p.h { is.h.min(room.h) } else { had.1 })
}
/// Where a window was told to go.
#[derive(Clone, Copy)]
struct Asked {
    to: Place,
    on: Hearth,
    times: u32,
    last: Instant,
}

/// A window somebody has taken hold of, where it was then, and what there was around it: looked at once, for this goes on many times a second.
struct Held {
    who: Id,
    from: Place,
    now: Option<u128>,
    floors: Vec<Floor>,
    hint: Option<Hint>,
    /// When those beside it have followed the last time, and whether they ever have.
    last: Instant,
    followed: bool,
}
struct Hall {
    wish: Wish,
    desks: HashMap<Hearth, Plan>,
    manager: Option<IVirtualDesktopManager>,
    /// When that was asked for the last time.
    anew: Instant,
    /// How the others stood around those that are away for a while, minimised for example: so they come back to their place.
    away: HashMap<(Id, Hearth), Plan>,
    /// The least each can be: as it says, and as it has shown. In pixels, at this scale.
    least: HashMap<Id, (f32, (i32, i32))>,
    /// What each made of the last place it was given, where that is not what it is: it is not asked for the same again.
    took: HashMap<Id, (Place, Place)>,
    asked: HashMap<Id, Asked>,
    /// Those that somebody wants to float.
    float: HashSet<Id>,
    /// Until then more may go down or come up.
    crowd: Instant,
    /// Somebody is pulling this one just now, and there it was when that began.
    held: Option<Held>,
    /// Where those of a ribbon are seen to go that wait beside the screen.
    beyond: HashMap<Hearth, HashMap<Id, Place>>,
    /// The one that was last in front, for each of them.
    fronts: HashMap<Hearth, Id>,
    /// Those that are maximised over their tile. Windows says nothing when they come back, unless it is asked.
    /// So are those that fill a ribbon: it may be their own button that makes them larger, and smaller. With whether they are maximised.
    large: HashMap<Id, bool>,
    /// What tells of windows that move, for each thread that has some of those that have a place.
    ears: HashMap<(u32, u32), HWINEVENTHOOK>,
    /// Where each was sent, and how often it has gone from there by itself since then.
    stands: HashMap<Id, Place>,
    /// With whether it has been sent back since it was counted.
    strays: HashMap<Id, (u32, Instant, bool)>,
    /// What is seen while they go from one place to another. None: they just jump.
    show: Option<Show>,
    /// The next check is on its way.
    checking: bool,
    window: HWND,
}
thread_local! {
    static HALL: RefCell<Option<Hall>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Hall) -> T) -> Option<T> {
    HALL.with(|h| h.try_borrow_mut().ok()?.as_mut().map(f))
}
fn alive(i: Id) -> bool {
    unsafe { IsWindow(Some(hwnd(i))) }.as_bool()
}
fn zoomed(i: Id) -> bool {
    unsafe { IsZoomed(hwnd(i)) }.as_bool()
}
fn screen_of(h: HWND) -> isize {
    os::screen_of(id(h))
}
/// Tried out, the pointer of whoever sits there is left alone.
#[cfg(feature = "tour")]
static POINTER: Mutex<Option<(i32, i32)>> = Mutex::new(None);
fn pointer() -> POINT {
    #[cfg(feature = "tour")]
    if let Some((x, y)) = *POINTER.lock().unwrap() {
        return POINT { x, y };
    }
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}

/// What is seen of it when windows go to their places: `moves` are those that are told to go. On a ribbon the others stand where they would be if
/// the screen went on, and `was` says where that has been until now. One that waited already stands where it is to be seen, and yet it has to come
/// from there. Nothing, if nobody would see any of it.
fn glides(laid: &Laid, was: &HashMap<Id, Place>, moves: &[(Id, Place)], stands: impl Fn(Id, Place) -> Option<Place>) -> Vec<Move> {
    let rect = |p: Place| RECT { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h };
    let from = |i: Id| was.get(&i).copied().map(rect);
    let told = |i: Id| moves.iter().any(|m| m.0 == i);
    let turns = laid.hidden.len() != was.len() || laid.hidden.iter().any(|h| !was.contains_key(&h.0));
    if !turns && !laid.places.iter().any(|p| told(p.0)) {
        return vec![];
    }
    // All of a ribbon that turns: some may still be on their way to where they were to go before.
    let seen = laid.places.iter().filter(|p| turns || told(p.0));
    let seen = seen.filter_map(|(i, p)| Some(Move { h: *i, to: rect(if told(*i) { *p } else { stands(*i, *p)? }), from: from(*i), leaves: false }));
    seen.chain(laid.hidden.iter().filter_map(|h| stands(h.0, h.1).map(|_| Move { h: h.0, to: rect(h.2), from: from(h.0), leaves: true }))).collect()
}
/// The window to which this one belongs, a question for example that a program asks.
fn whose(h: HWND) -> Id {
    // `GetAncestor` leaves out owners of windows that are no popups, as those of many programs are not. Nobody owns so many in a row.
    let mut last = h;
    for _ in 0..16 {
        match unsafe { GetWindow(last, GW_OWNER) } {
            Ok(o) if !o.is_invalid() => last = o,
            _ => break,
        }
    }
    id(last)
}

impl Hall {
    fn desk(&self, h: HWND) -> Option<u128> {
        unsafe { self.manager.as_ref()?.GetWindowDesktopId(h) }.ok().map(|g| g.to_u128()).filter(|g| *g != 0)
    }
    /// All screens, with the room there is on each, less the air at its edge.
    fn floors(&self) -> Vec<Floor> {
        let floor = |s: os::Screen| {
            let (x, y, w, h) = os::room(s.id)?;
            let room = room_in((x, y, w, h), self.wish.gap, s.scale);
            Some(Floor { id: s.id, number: os::screen_number(s.id), scale: s.scale, all: Place { x: s.x, y: s.y, w: s.w, h: s.h }, room })
        };
        os::screens().into_iter().filter_map(floor).filter(|f| f.room.at.w > 0 && f.room.at.h > 0).collect()
    }
    /// The windows that take part, from top to bottom, each with the desktop it is on and the screen, and the desktop that is seen.
    fn here(&mut self, floors: &[Floor]) -> (Vec<(HWND, Hearth)>, Option<u128>) {
        let all: Vec<HWND> = every().into_iter().filter(|h| tested(*h) && there(*h) && place::tiles(*h)).collect();
        let mut on: Vec<Option<u128>> = all.iter().map(|h| self.desk(*h)).collect();
        if !all.is_empty() && on.iter().all(|d| d.is_none()) && self.anew.elapsed() > Duration::from_secs(1) && desk::shown().is_some() {
            // Nobody has an answer: Explorer may have begun anew, and the one we ask is still of the old one. Another one takes a while to be had.
            self.anew = Instant::now();
            self.manager = unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.ok();
            on = all.iter().map(|h| self.desk(*h)).collect();
        }
        // One that is shown on every desktop has a number that is none of theirs. It is on the one that is seen, and does not say which that is.
        let known = desk::all();
        on.iter_mut().for_each(|d| *d = d.filter(|d| !EVERYWHERE.contains(d) && (known.is_empty() || known.contains(d))));
        // One that has only just opened belongs to no desktop yet: it is seen, so it is on the one that is.
        let now = on.iter().flatten().next().copied().or_else(desk::shown).or((!all.is_empty()).then_some(ONLY));
        let number = |h: HWND| floors.iter().find(|f| f.id == screen_of(h)).map(|f| f.number);
        let at = |(h, d): (HWND, Option<u128>)| {
            // One that has just been sent to another screen may not have got there yet.
            let sent = self
                .asked
                .get(&id(h))
                .filter(|a| a.last.elapsed() < Duration::from_millis(400) && d.or(now).is_none_or(|d| d == a.on.0) && self.desks.get(&a.on).is_some_and(|s| s.has(id(h))));
            // And one that waits on a ribbon is where that is, however far it may reach.
            let waits = || {
                self.beyond
                    .iter()
                    .find(|(k, b)| floors.iter().any(|f| f.number == k.1) && b.contains_key(&id(h)) && d.or(now) == Some(k.0) && self.desks.get(k).is_some_and(|s| s.has(id(h))))
                    .map(|b| *b.0)
            };
            Some((h, sent.map(|a| a.on).or_else(waits).or(Some((d.or(now)?, number(h)?)))?))
        };
        (all.into_iter().zip(on).filter_map(at).collect(), now)
    }
    fn need(&self) -> impl Fn(Id) -> (i32, i32) + use<> {
        let all = self.least.clone();
        move |i| all.get(&i).map_or((120, 120), |l| l.1)
    }
    /// Who is there, who is new, who has gone: and everybody to their place.
    fn look(&mut self) {
        if self.pulling() {
            // Those beside it follow the hand, and are not where their plan says. All of that is seen to when it lets go.
            unsafe { SetTimer(Some(self.window), LOOK, AFTER, None) };
            return;
        }
        let floors = self.floors();
        if floors.is_empty() {
            return;
        }
        let (here, now) = self.here(&floors);
        let on: HashMap<Id, Hearth> = here.iter().map(|(h, k)| (id(*h), *k)).collect();
        // Gone, minimised, or on another desktop or screen by now.
        let mut left = vec![];
        for (k, s) in &mut self.desks {
            let was = s.clone();
            for i in s.ids() {
                let there = match on.get(&i) {
                    Some(o) => o == k,
                    // Of a desktop that is not seen nothing can be said, as long as the window lives.
                    // One with a film over the whole screen comes back to its place.
                    // One that is down to show the desktop keeps its place as well.
                    None => alive(i) && (Some(k.0) != now || window::fullscreen(i).is_some() || os::away::is(i)),
                };
                if !there {
                    s.close(i);
                    left.push((i, *k, was.clone()));
                }
            }
        }
        for (i, k, was) in left {
            // They often go one by one: whoever went before them is still known from then, and the rest is as it was just now.
            let full = self.away.iter().find(|((_, on), w)| *on == k && w.has(i) && w.only(|o| was.has(o)).alike(&was)).map(|(_, w)| w.clone().sized(&was));
            self.away.insert((i, k), full.unwrap_or(was));
        }
        self.float.retain(|i| alive(*i));
        self.away.retain(|(i, _), _| alive(*i));
        self.least.retain(|i, _| alive(*i));
        self.took.retain(|i, _| alive(*i));
        self.strays.retain(|i, _| alive(*i));
        let kept: HashSet<Id> = self.desks.values().flat_map(|s| s.ids()).collect();
        self.stands.retain(|i, _| kept.contains(i));
        self.asked.retain(|i, _| alive(*i));
        self.fronts.retain(|_, i| alive(*i));
        self.desks.retain(|_, s| !s.ids().is_empty());
        let (kind, need) = (self.wish.kind, self.need());
        for (k, s) in self.desks.iter_mut().filter(|(_, s)| s.kind() != kind) {
            // Another way is wanted. On a screen that is not there it waits until that comes back.
            if let Some(f) = floors.iter().find(|f| f.number == k.1) {
                let before = s.ids();
                *s = s.turned(kind, self.fronts.get(k).copied(), f.room, &need);
                self.beyond.remove(k);
                self.away.retain(|(_, on), _| on != k);
                // Whoever has no room any more must not lie forgotten behind the others.
                for i in before.into_iter().filter(|i| !s.has(*i)) {
                    self.asked.remove(&i);
                    self.took.remove(&i);
                    place::aside(hwnd(i));
                    over(hwnd(i));
                }
            }
        }
        let Some(now) = now else { return self.publish() };
        let (mut grown, mut last) = (vec![], HashMap::new());
        // New ones, the lowest first: the one in front is the last to come, as if they had been opened one after the other.
        for (h, k) in here.iter().rev().filter(|(_, k)| k.0 == now) {
            let i = id(*h);
            let Some(f) = floors.iter().find(|f| f.number == k.1) else { continue };
            if self.float.contains(&i) {
                continue;
            }
            // On a screen where everything is drawn larger it needs more.
            if self.least.get(&i).is_none_or(|l| l.0 != f.scale) {
                self.least.insert(i, (f.scale, least(*h)));
                self.took.remove(&i);
            }
            if self.desks.get(k).is_some_and(|s| s.has(i)) {
                continue;
            }
            // Several that come at once stand one after the other.
            let front = last.get(k).or(self.fronts.get(k)).copied().filter(|f| *f != i);
            let need = self.need();
            let s = self.desks.entry(*k).or_insert_with(|| Plan::new(kind));
            // Back to its place, if the others still stand as they did around it.
            let kept = self.away.remove(&(i, *k)).map(|was| {
                let ids = s.ids();
                (was.only(|o| ids.contains(&o)), was.only(|o| o == i || ids.contains(&o)))
            });
            match kept {
                Some((before, with)) if before.alike(s) && with.has(i) && with.fits(f.room, &need) => {
                    *s = with.sized(s);
                }
                _ if s.open(i, front, f.room, &need) => {}
                // There is no room for it now. It stays where it is, and is asked again when something has changed.
                _ => continue,
            }
            // One that opens as large as the screen would lie over all the others.
            if zoomed(i) && place::fresh(*h) {
                grown.push((i, *k, f.room));
            }
            last.insert(*k, i);
            // One that opens behind the one that is used takes nothing away from it.
            let used = self.fronts.get(k).is_some_and(|f| self.desks.get(k).is_some_and(|s| s.has(*f)));
            if !used || whose(in_front()) == i {
                self.fronts.insert(*k, i);
            }
        }
        for (i, k, room) in grown {
            if let Some(p) = self.places(k, room).into_iter().find(|p| p.0 == i) {
                put(hwnd(i), p.1);
            }
        }
        for f in &floors {
            self.settle((now, f.number), f);
        }
        self.listen();
        self.publish();
    }
    fn publish(&self) {
        *PLACED.lock().unwrap_or_else(|e| e.into_inner()) = self.desks.values().flat_map(|s| s.ids()).collect();
        let along = |(k, s): (&Hearth, &Plan)| {
            let beyond = self.beyond.get(k).filter(|b| !b.is_empty())?;
            let place = |i: Id| beyond.get(&i).or_else(|| self.stands.get(&i)).map(|p| (i, k.1, p.x));
            Some(s.ids().into_iter().filter_map(place).collect::<Vec<_>>())
        };
        *RIBBONS.lock().unwrap_or_else(|e| e.into_inner()) = self.desks.iter().filter_map(along).flatten().collect();
    }
    /// Hear when one that is maximised comes back: the others may have moved on below it.
    fn listen(&mut self) {
        let now: Vec<Id> = self.desks.values().flat_map(|s| s.ids().into_iter().filter(|i| zoomed(*i) || s.filled(*i))).collect();
        self.large.retain(|i, _| now.contains(i));
        for i in now {
            self.large.entry(i).or_insert_with(|| zoomed(i));
        }
        // Many programs put their window where it stood the last time, some moments after it has opened. All windows of a thread share an ear.
        let of = |i: Id| {
            let mut pid = 0;
            let thread = unsafe { GetWindowThreadProcessId(hwnd(i), Some(&mut pid)) };
            (thread != 0).then_some((pid, thread))
        };
        let threads: HashSet<(u32, u32)> = self.desks.values().flat_map(|s| s.ids()).filter_map(of).collect();
        self.ears.retain(|t, ear| {
            let still = threads.contains(t);
            if !still {
                let _ = unsafe { UnhookWinEvent(*ear) };
            }
            still
        });
        for t in threads {
            let hear = || unsafe { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(told), t.0, t.1, WINEVENT_OUTOFCONTEXT) };
            self.ears.entry(t).or_insert_with(hear);
        }
    }
    /// Is somebody pulling at the edge of a window just now?
    fn pulling(&self) -> bool {
        self.held.as_ref().is_some_and(|h| {
            let is = seen(hwnd(h.who));
            h.from.w > 0 && alive(h.who) && (h.followed || by_edge(h.from, is))
        })
    }
    /// One that has a place has moved. If nobody has asked it to, it goes back; but not for ever, for some insist.
    fn strayed(&mut self, i: Id) {
        // While one is held, those beside it may be following.
        let held = self.held.is_some();
        let Some(p) = self.stands.get(&i).copied().filter(|_| !held && there(hwnd(i)) && !zoomed(i)) else { return };
        let is = seen(hwnd(i));
        // It is on its way there, or that is all it can.
        let sent = self.asked.get(&i).is_some_and(|a| a.to == p && a.last.elapsed() < Duration::from_millis(AFTER as u64));
        if is == p || sent || self.took.get(&i) == Some(&(p, is)) || window::fullscreen(i).is_some() {
            return;
        }
        let (times, since, sent) = self.strays.get(&i).copied().filter(|s| s.1.elapsed() < STUBBORN.1).unwrap_or((0, Instant::now(), true));
        if !sent {
            // Still the same time: a program may take many steps to get there.
            unsafe { SetTimer(Some(self.window), LOOK, LULL, None) };
            return;
        }
        self.strays.insert(i, (times + 1, since, false));
        if times >= STUBBORN.0 {
            self.took.insert(i, (p, is));
            return;
        }
        self.asked.remove(&i);
        unsafe { SetTimer(Some(self.window), LOOK, LULL, None) };
    }
    fn laid(&self, k: Hearth, room: Room) -> Laid {
        self.desks.get(&k).map(|s| s.lay(room, &self.need())).unwrap_or_default()
    }
    /// Where each is to be put, also those that nobody sees.
    fn places(&self, k: Hearth, room: Room) -> Vec<(Id, Place)> {
        self.laid(k, room).all().collect()
    }
    /// Is it maximised, and may stay so? Only the one that was last in front: behind another it would show at all sides of that.
    fn towers(&self, i: Id, k: Hearth) -> bool {
        zoomed(i) && self.fronts.get(&k).is_none_or(|f| *f == i)
    }
    /// Those that do not stand where they belong: their place, and where they are.
    fn astray(&self, k: Hearth, room: Room) -> Vec<(Id, Place, Place)> {
        let free = |i: Id| self.held.as_ref().is_none_or(|h| h.who != i) && there(hwnd(i)) && !self.towers(i, k) && window::fullscreen(i).is_none();
        let all = self.places(k, room).into_iter().map(|(i, p)| (i, p, seen(hwnd(i))));
        // One that fills the screen does so because somebody wants it, and one that has refused this place already does so again.
        all.filter(|(i, p, is)| p != is && self.took.get(i) != Some(&(*p, *is)) && free(*i)).collect()
    }
    /// Send it there, and remember that. False: it cannot be sent.
    fn send(&mut self, i: Id, to: Place, on: Hearth) -> bool {
        // It is we who make it smaller, and not somebody who wants it so.
        self.large.remove(&i);
        self.strays.entry(i).and_modify(|s| s.2 = true);
        let times = self.asked.get(&i).filter(|a| a.to == to).map_or(0, |a| a.times);
        self.asked.insert(i, Asked { to, on, times: times + 1, last: Instant::now() });
        put(hwnd(i), to)
    }
    /// Those that stand where they were sent, or are to go elsewhere by now, begin anew the next time.
    fn arrived(&mut self, k: Hearth, room: Room) {
        for (i, p) in self.places(k, room) {
            if self.asked.get(&i).is_some_and(|a| a.to != p || seen(hwnd(i)) == p) {
                self.asked.remove(&i);
            }
        }
    }
    /// Is it still on its way to this place, or has it been asked often enough?
    fn told_already(&self, i: Id, to: Place) -> bool {
        self.asked.get(&i).is_some_and(|a| a.to == to && (a.times >= ASKED || a.last.elapsed() < Duration::from_millis(AFTER as u64 - 20)))
    }
    fn settle(&mut self, k: Hearth, f: &Floor) {
        let need = self.need();
        if let (Some(i), Some(s)) = (self.fronts.get(&k), self.desks.get_mut(&k)) {
            // One that filled the screen and is no longer in front goes back to its share of a ribbon, as one that is maximised goes back to
            // its place in every layout.
            for o in s.ids().into_iter().filter(|o| o != i) {
                s.fill(o, false);
            }
            // Whatever has changed, the one in front is seen.
            s.show(*i, f.room, &need);
        }
        self.arrived(k, f.room);
        let astray = self.astray(k, f.room);
        if !astray.is_empty() {
            self.check_soon();
        }
        let moves: Vec<(Id, Place)> = astray.into_iter().filter(|(i, p, _)| !self.told_already(*i, *p)).map(|(i, p, _)| (i, p)).collect();
        let laid = self.laid(k, f.room);
        let beyond: HashMap<Id, Place> = laid.hidden.iter().map(|h| (h.0, h.2)).collect();
        let was = self.beyond.insert(k, beyond).unwrap_or_default();
        let held = self.held.as_ref().map(|h| h.who);
        // One that somebody holds is where the hand is, and one that has refused its place is where it is.
        let stands = |i: Id, p: Place| {
            let is = seen(hwnd(i));
            (Some(i) != held && there(hwnd(i)) && !self.towers(i, k)).then(|| if self.took.get(&i) == Some(&(p, is)) { is } else { p })
        };
        let glides = glides(&laid, &was, &moves, stands);
        if let Some(show) = self.show.as_ref().filter(|_| !glides.is_empty()) {
            let (tx, rx) = channel();
            show(f.id, glides, tx);
            // It has to be on the screen before what is behind it changes. Whoever is too busy for it lets them jump.
            let _ = rx.recv_timeout(Duration::from_millis(90));
        }
        for (i, p) in moves {
            self.send(i, p, k);
        }
        self.stands.extend(laid.all());
        self.tuck(&laid);
        self.listen();
        self.publish();
    }
    /// Those that wait stand behind those that are seen.
    fn tuck(&self, laid: &Laid) {
        if laid.hidden.is_empty() {
            return;
        }
        let order: HashMap<Id, usize> = every().into_iter().enumerate().map(|(n, h)| (id(h), n)).collect();
        let Some((lowest, low)) = laid.places.iter().filter(|p| there(hwnd(p.0))).filter_map(|p| Some((*order.get(&p.0)?, p.0))).max() else { return };
        let held = self.held.as_ref().map(|h| h.who);
        for (i, ..) in laid.hidden.iter().filter(|h| Some(h.0) != held && there(hwnd(h.0)) && order.get(&h.0).is_some_and(|n| *n < lowest)) {
            under(hwnd(*i), hwnd(low));
        }
    }
    /// Look once more in a while. What Windows says in between does not put that off.
    fn check_soon(&mut self) {
        if !std::mem::replace(&mut self.checking, true) {
            unsafe { SetTimer(Some(self.window), CHECK, AFTER, None) };
        }
    }
    /// `goes`: the windows are to follow at once.
    fn obey(&mut self, what: Do, goes: bool) {
        let h = in_front();
        let front = id(h);
        match what {
            Do::Fill => {
                let floors = self.floors();
                let k = self.desks.iter().find(|(_, s)| s.has(front)).map(|(k, _)| *k);
                let on = k.and_then(|k| Some((k, floors.iter().find(|f| f.number == k.1)?)));
                if let Some((k, f)) = on.filter(|(k, _)| self.desks[k].kind() == Kind::Ribbon && !zoomed(front)) {
                    // There it is one of them like the others, only as wide as the screen.
                    self.desks.get_mut(&k).into_iter().for_each(|s| _ = s.fill(front, !s.filled(front)));
                    self.settle(k, f);
                } else if place::tiles(h) {
                    let _ = unsafe { ShowWindowAsync(h, if zoomed(front) { SW_RESTORE } else { SW_MAXIMIZE }) };
                    unsafe { SetTimer(Some(self.window), LOOK, AFTER, None) };
                }
                return;
            }
            // Not the desktop, or a panel of ours.
            Do::Close => {
                return if dress::framed(h) {
                    window::close(front)
                }
            }
            _ => {}
        }
        let floors = self.floors();
        let Some(now) = self.here(&floors).1.or_else(desk::shown).or(Some(ONLY)) else { return };
        // With nothing of anybody in front it is about the screen on which the pointer is.
        let on = if dress::framed(h) { screen_of(h) } else { unsafe { MonitorFromPoint(pointer(), MONITOR_DEFAULTTONEAREST) }.0 as isize };
        let Some(f) = floors.iter().find(|f| f.id == on).or(floors.first()) else { return };
        let k = (now, f.number);
        let (need, step) = (self.need(), f.room.gap.max(8) * 4);
        let places = self.laid(k, f.room).places;
        let all: Vec<(Id, Place)> = floors.iter().flat_map(|f| self.laid((now, f.number), f.room).places).collect();
        let placed = self.desks.get(&k).is_some_and(|s| s.has(front));
        let next = |a: &Hall, way| a.desks.get(&k).and_then(|s| s.next(front, way, f.room, &need));
        match what {
            Do::Go(way) => {
                let to = if placed {
                    next(self, way).or_else(|| beside(&all, front, way))
                } else {
                    // An arrow goes to the one that was there last.
                    self.fronts.get(&k).copied().filter(|l| places.iter().any(|p| p.0 == *l)).or(places.first().or(all.first()).map(|p| p.0))
                };
                let Some(to) = to else { return };
                // On its way before it comes to the front, or it would be seen where it has waited.
                let its = self.desks.iter().find(|(k, s)| k.0 == now && s.has(to)).map(|(k, _)| *k);
                if let Some((k, f)) = its.and_then(|k| Some((k, floors.iter().find(|f| f.number == k.1)?))) {
                    self.fronts.insert(k, to);
                    self.settle(k, f);
                }
                window::focus(to);
            }
            Do::Move(way) if placed => {
                if let Some(to) = next(self, way) {
                    if self.desks.get_mut(&k).is_some_and(|s| s.swap(front, to, f.room, &need)) {
                        self.settle(k, f);
                    }
                    return;
                }
                if window::fullscreen(front).is_some() {
                    return;
                }
                // Past the last one there may be another screen.
                let screens: Vec<(Id, Place)> = floors.iter().map(|f| (f.id, f.all)).collect();
                let Some(t) = beside(&screens, f.id, way).and_then(|s| floors.iter().find(|f| f.id == s)) else { return };
                let to = (now, t.number);
                let near = beside(&all, front, way);
                if self.desks.entry(to).or_insert_with(|| Plan::new(self.wish.kind)).open(front, near, t.room, &need) {
                    self.desks.get_mut(&k).into_iter().for_each(|s| s.close(front));
                    self.fronts.insert(to, front);
                    if zoomed(front) {
                        // One that fills its screen cannot be moved as it is: it goes there as a tile, and fills that screen then.
                        if let Some(p) = self.places(to, t.room).into_iter().find(|p| p.0 == front) {
                            self.send(front, p.1, to);
                            let _ = unsafe { ShowWindowAsync(h, SW_MAXIMIZE) };
                        }
                    }
                    self.settle(to, t);
                    self.settle(k, f);
                }
            }
            Do::Grow(way) if placed => {
                self.desks.get_mut(&k).into_iter().for_each(|s| s.grow(front, way, step, f.room, &need));
                if goes {
                    self.settle(k, f);
                }
            }
            Do::Float if placed => {
                self.desks.get_mut(&k).into_iter().for_each(|s| s.close(front));
                self.float.insert(front);
                put(h, afloat(f.room.at, need(front)));
                self.settle(k, f);
            }
            Do::Float => {
                self.float.remove(&front);
                // It may have changed its mind about how small it can be.
                self.least.remove(&front);
                self.took.remove(&front);
                self.asked.remove(&front);
                return self.look();
            }
            _ => {}
        }
        self.publish();
    }
    /// Somebody has let go of a window: it was pulled by its title onto another, or by its edge.
    fn dropped(&mut self, h: HWND, from: Option<Place>) {
        let i = id(h);
        if zoomed(i) || unsafe { IsWindowArranged(h) }.as_bool() {
            // Dropped at an edge of the screen, where Windows gave it a place. It goes back to its own.
            return;
        }
        let floors = self.floors();
        let now = self.here(&floors).1;
        let (Some(f), Some(now)) = (floors.iter().find(|f| f.id == screen_of(h)), now) else { return };
        self.put_down((now, f.number), i, from, || seen(h), pointer(), f.room);
    }
    /// What it means that somebody has let go of this one at `p`: `is` says where it stands now.
    fn put_down(&mut self, k: Hearth, i: Id, from: Option<Place>, is: impl FnOnce() -> Place, p: POINT, room: Room) {
        let need = self.need();
        let Some(s) = self.desks.get_mut(&k) else { return };
        let Laid { places, seams, .. } = s.lay(room, &need);
        let Some(was) = places.iter().find(|p| p.0 == i).map(|p| p.1) else {
            if !self.desks.values().any(|s| s.has(i)) {
                // It floats, or is a question of a program: it has no place, and takes none.
                return;
            }
            // It comes from another screen, and gets its place beside the one it was dropped on.
            if let Some((on, _)) = places.iter().find(|t| t.0 != i && t.1.has(p.x, p.y)) {
                self.fronts.insert(k, *on);
            }
            // Not where it stood when it was here the last time.
            self.away.remove(&(i, k));
            return;
        };
        let (is, from) = (is(), from.unwrap_or(was));
        if from.w == 0 || !by_edge(from, is) {
            if let Some(to) = s.dropped(i, (p.x, p.y), room, &need) {
                *s = to;
            }
        } else {
            pulled(s, (was, from, is), &seams, room, &need);
        }
    }
    /// While somebody pulls at the edge of one, those beside it follow the hand. Their plan changes only when it lets go.
    fn follow(&mut self) {
        let need = self.need();
        let Some(h) = self.held.as_mut().filter(|h| h.from.w > 0 && h.last.elapsed() >= FOLLOW) else { return };
        let (who, from, is) = (h.who, h.from, seen(hwnd(h.who)));
        if !by_edge(from, is) && !h.followed || zoomed(who) || self.float.contains(&who) {
            return;
        }
        let (Some(now), Some(f)) = (h.now, h.floors.iter().find(|f| f.id == screen_of(hwnd(who))).copied()) else { return };
        h.last = Instant::now();
        let Some(mut s) = self.desks.get(&(now, f.number)).cloned().filter(|s| s.has(who)) else { return };
        h.followed = true;
        let Laid { places, seams, .. } = s.lay(f.room, &need);
        let Some(was) = places.iter().find(|p| p.0 == who).map(|p| p.1) else { return };
        pulled(&mut s, (was, from, is), &seams, f.room, &need);
        for (i, p) in s.lay(f.room, &need).places.into_iter().filter(|p| p.0 != who) {
            let (h, is) = (hwnd(i), seen(hwnd(i)));
            // One that is slower than the hand gets the next place only when it has come to the last.
            let arrived = self.stands.get(&i).is_none_or(|s| *s == is) || self.took.contains_key(&i);
            if p != is && arrived && there(h) && !zoomed(i) && window::fullscreen(i).is_none() {
                self.stands.insert(i, p);
                put(h, p);
            }
        }
    }
    /// Show where the window would stand that somebody is pulling, if it were let go now.
    fn land(&mut self) {
        // One that has fallen while it was held is never let go.
        self.held = self.held.take().filter(|h| alive(h.who));
        let Some(held) = &self.held else { return };
        let (h, is) = (hwnd(held.who), seen(hwnd(held.who)));
        // By its edge, it changes its size and not its place.
        let pulled = held.from.w == 0 || !by_edge(held.from, is) && (is.x, is.y) != (held.from.x, held.from.y);
        let place = Some(()).filter(|_| pulled && !zoomed(held.who) && !self.float.contains(&held.who)).and_then(|_| self.landing(held, screen_of(h), pointer()));
        let (wish, who) = (self.wish, held.who);
        if let Some(held) = &mut self.held {
            if held.hint.is_none() && place.is_some() {
                held.hint = Hint::new(who, wish.ink, wish.speed);
            }
            held.hint.iter().for_each(|h| h.show(place));
        }
        self.follow();
        unsafe { SetTimer(Some(self.window), LAND, 16, None) };
    }
    fn landing(&self, held: &Held, screen: isize, p: POINT) -> Option<Place> {
        let f = held.floors.iter().find(|f| f.id == screen)?;
        let (k, need) = ((held.now?, f.number), self.need());
        let empty = Plan::new(self.wish.kind);
        let s = self.desks.get(&k).unwrap_or(&empty);
        let after = if s.has(held.who) {
            s.dropped(held.who, (p.x, p.y), f.room, &need).unwrap_or_else(|| s.clone())
        } else if self.desks.values().any(|s| s.has(held.who)) {
            // It comes from another screen.
            let on = s.lay(f.room, &need).places.into_iter().find(|t| t.1.has(p.x, p.y)).map(|t| t.0);
            let mut after = s.clone();
            after.open(held.who, on.or(self.fronts.get(&k).copied()), f.room, &need).then_some(after)?
        } else {
            return None;
        };
        after.lay(f.room, &need).places.into_iter().find(|p| p.0 == held.who).map(|p| p.1)
    }
    /// Does everybody stand where it was put? One that is larger could not be smaller, whatever it has said, and that is known from now on.
    fn check(&mut self) {
        self.checking = false;
        if self.pulling() {
            return self.check_soon();
        }
        let floors = self.floors();
        let Some(now) = self.here(&floors).1 else { return };
        for f in &floors {
            self.check_on((now, f.number), f);
        }
        self.publish();
    }
    fn check_on(&mut self, k: Hearth, f: &Floor) {
        self.arrived(k, f.room);
        let (mut larger, mut refused) = (vec![], vec![]);
        for (i, p, is) in self.astray(k, f.room) {
            let times = self.asked.get(&i).filter(|a| a.to == p).map_or(0, |a| a.times);
            // Once more, quietly: a program that has just begun has other things to do, or puts itself where it stood the last time.
            if times < ASKED || times < PATIENT && !answers(hwnd(i)) {
                if times == 0 || self.asked.get(&i).is_some_and(|a| a.last.elapsed() >= Duration::from_millis(AFTER as u64 - 20)) {
                    self.send(i, p, k);
                }
                self.check_soon();
                continue;
            }
            self.took.insert(i, (p, is));
            // One that stayed smaller lies over nobody.
            if is.w > p.w || is.h > p.h {
                refused.push(i);
            }
            let l = self.least.entry(i).or_insert((f.scale, (120, 120)));
            let more = larger_than(p, is, f.room.at, l.1);
            if more != l.1 && answers(hwnd(i)) {
                l.1 = more;
                larger.push(i);
            }
        }
        // The room may also have become smaller than they said from the beginning that they need. Then they lie over each other as well.
        let crowded = |a: &Hall| a.desks.get(&k).is_some_and(|s| !s.fits(f.room, &a.need()));
        if larger.is_empty() {
            if refused.is_empty() || !crowded(self) {
                return;
            }
            larger = refused;
        }
        // With what is known now there may be no room for all of them. Then one of those that turned out larger goes back to where it was.
        let need = self.need();
        while let Some(s) = self.desks.get_mut(&k).filter(|s| !s.fits(f.room, &need) && s.ids().len() > 1) {
            let front = self.fronts.get(&k).copied();
            let Some(out) = larger.pop().or(front).filter(|i| s.has(*i)).or_else(|| s.ids().last().copied()) else { break };
            s.close(out);
            self.asked.remove(&out);
            place::aside(hwnd(out));
        }
        self.settle(k, f);
    }
    /// Is this one of those that something is known about?
    fn knows(&self, i: Id) -> bool {
        self.least.contains_key(&i) || self.float.contains(&i) || self.desks.values().any(|s| s.has(i))
    }
    /// A word of Windows about a window.
    fn hear(&mut self, what: u32, h: HWND) {
        let i = id(h);
        match what {
            EVENT_SYSTEM_FOREGROUND => {
                // A question that a program asks brings that one along.
                let i = whose(h);
                if let Some(k) = self.desks.iter().find(|(_, s)| s.has(i)).map(|(k, _)| *k) {
                    self.fronts.insert(k, i);
                }
            }
            // One that is maximised becomes smaller as soon as it is pulled: that is no change of its size, so there is none to compare with.
            EVENT_SYSTEM_MOVESIZESTART => {
                let floors = self.floors();
                let now = self.here(&floors).1;
                self.held = Some(Held { who: i, from: if zoomed(i) { Place::default() } else { seen(h) }, now, floors, hint: None, last: Instant::now(), followed: false });
                unsafe { SetTimer(Some(self.window), LAND, 16, None) };
            }
            EVENT_SYSTEM_MOVESIZEEND => {
                let from = self.held.take().filter(|f| f.who == i).map(|f| f.from);
                // Whatever it has refused before, this was somebody's hand.
                self.asked.remove(&i);
                self.took.remove(&i);
                self.dropped(h, from);
            }
            EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => self.crowd = Instant::now() + Duration::from_millis(CROWD as u64),
            // Only of those that were maximised, and only when they no longer are.
            EVENT_OBJECT_LOCATIONCHANGE => {
                let is = zoomed(i);
                let was = self.large.get_mut(&i).map(|l| std::mem::replace(l, is));
                if is || was != Some(true) {
                    return self.strayed(i);
                }
                // Somebody has made it smaller again by its own button.
                self.desks.values_mut().for_each(|s| _ = s.fill(i, false));
            }
            // Menus, tips and the like come and go all the time.
            EVENT_OBJECT_DESTROY..=EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED..=EVENT_OBJECT_UNCLOAKED if !self.knows(i) && !dress::framed(h) => return,
            _ => {}
        }
        let left = self.crowd.saturating_duration_since(Instant::now()).as_millis() as u32;
        unsafe { SetTimer(Some(self.window), LOOK, LULL.max(left), None) };
    }
}

unsafe extern "system" fn home(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            AGAIN => {
                SetTimer(Some(h), LOOK, AFTER, None);
            }
            TOLD => _ = with(|a| a.hear(wp.0 as u32, HWND(lp.0 as _))),
            NEWS => {
                let (wish, orders) = {
                    let mut o = ORDER.lock().unwrap_or_else(|e| e.into_inner());
                    (o.0, std::mem::take(&mut o.1))
                };
                with(|a| {
                    if let Some(w) = wish.filter(|w| *w != a.wish) {
                        let same = (w.gap, w.kind) == (a.wish.gap, a.wish.kind);
                        a.wish = w;
                        if !same {
                            a.look();
                        }
                    }
                    // Held keys come faster than windows can follow: of several steps of one kind they only go to the last.
                    for (n, d) in orders.iter().enumerate() {
                        let more = matches!(d, Do::Grow(_)) && matches!(orders.get(n + 1), Some(Do::Grow(_)));
                        a.obey(*d, !more);
                    }
                });
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), wp.0);
                with(|a| match wp.0 {
                    LOOK => a.look(),
                    CHECK => a.check(),
                    LAND => a.land(),
                    _ => {}
                });
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        LRESULT(0)
    }
}
/// Windows may say something while we wait for another program, in the middle of a look at all of them. So it only goes to the end of the
/// queue, where nothing is lost and the order is kept.
unsafe extern "system" fn told(_: HWINEVENTHOOK, what: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    // The parts of windows are windows as well.
    if object == OBJID_WINDOW.0 && child == 0 && dress::style(h) & WS_CHILD.0 == 0 {
        post(TOLD, what as usize, id(h));
    }
}

/// Tried out, only those are touched that were named.
#[cfg(feature = "tour")]
static NAMED: Mutex<Vec<isize>> = Mutex::new(vec![]);
#[cfg(feature = "tour")]
fn tested(h: HWND) -> bool {
    NAMED.lock().unwrap().contains(&id(h))
}
#[cfg(not(feature = "tour"))]
fn tested(_: HWND) -> bool {
    true
}
/// Tried out, another one can be taken for the one in front, so that nobody loses the keyboard.
#[cfg(feature = "tour")]
static FRONT: AtomicIsize = AtomicIsize::new(0);
fn in_front() -> HWND {
    #[cfg(feature = "tour")]
    if FRONT.load(SeqCst) != 0 {
        return hwnd(FRONT.load(SeqCst));
    }
    unsafe { GetForegroundWindow() }
}

/// The life of the thread, until `over` says so.
fn live(wish: Wish, show: Option<Show>, over: impl Fn() -> bool) {
    crate::win::go_early();
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(me) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(home), hInstance: me.into(), lpszClassName: w!("Suave.Tiles"), ..Default::default() });
        let Ok(window) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Suave.Tiles"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(me.into()), None) else { return };
        // What one before us has moved goes on from where it is; it is ours to give back now.
        place::adopt();
        HOME.store(window.0 as isize, SeqCst);
        let _ = CoIncrementMTAUsage();
        let manager = CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok();
        let hall = Hall {
            wish,
            desks: HashMap::new(),
            manager,
            anew: Instant::now(),
            away: HashMap::new(),
            least: HashMap::new(),
            took: HashMap::new(),
            asked: HashMap::new(),
            float: HashSet::new(),
            crowd: Instant::now(),
            held: None,
            beyond: HashMap::new(),
            fronts: HashMap::new(),
            large: HashMap::new(),
            ears: HashMap::new(),
            stands: HashMap::new(),
            strays: HashMap::new(),
            show,
            checking: false,
            window,
        };
        HALL.with(|h| *h.borrow_mut() = Some(hall));
        let how = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let ears = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ]
        .map(|(a, b)| SetWinEventHook(a, b, None, Some(told), 0, 0, how));
        with(|a| a.look());
        let mut m = MSG::default();
        while !over() && GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        HOME.store(0, SeqCst);
        let hall = HALL.with(|h| h.borrow_mut().take());
        ears.into_iter().chain(hall.into_iter().flat_map(|h| h.ears.into_values())).for_each(|e| _ = UnhookWinEvent(e));
        PLACED.lock().unwrap_or_else(|e| e.into_inner()).clear();
        RIBBONS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        place::sweep(true);
        let _ = DestroyWindow(window);
    }
}

/// `--tile <seconds>`: tile the windows whose numbers come in, one on a line, and no others. For trying it out.
#[cfg(feature = "tour")]
pub fn trial(args: &[String]) {
    if args.first().is_some_and(|a| a == "sweep") {
        return place::sweep(false);
    }
    let long = args.first().and_then(|a| a.parse().ok()).unwrap_or(5.0);
    std::thread::spawn(|| {
        for l in std::io::stdin().lines().map_while(|l| l.ok()) {
            let way = |w: &str| [("left", Way::Left), ("right", Way::Right), ("up", Way::Up), ("down", Way::Down)].into_iter().find(|n| n.0 == w).map(|n| n.1);
            let order = match l.trim().split_once(' ') {
                Some(("go", w)) => way(w).map(Do::Go),
                Some(("move", w)) => way(w).map(Do::Move),
                Some(("grow", w)) => way(w).map(Do::Grow),
                Some(("do", "float")) => Some(Do::Float),
                Some(("do", "fill")) => Some(Do::Fill),
                Some(("do", "close")) => Some(Do::Close),
                Some(("point", w)) => {
                    *POINTER.lock().unwrap() = w.split_once(' ').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
                    None
                }
                Some(("layout", w)) => {
                    let kind = [("main", Kind::Main), ("ribbon", Kind::Ribbon)].into_iter().find(|n| n.0 == w).map_or(Kind::Spiral, |n| n.1);
                    ORDER.lock().unwrap().0 = Some(Wish { gap: 10.0, kind, ink: 0, speed: 0.0 });
                    news();
                    None
                }
                Some(("front", w)) => {
                    FRONT.store(w.parse().unwrap_or(0), SeqCst);
                    None
                }
                _ => None,
            };
            if let Some(o) = order {
                tell(o);
            }
            let Ok(i) = l.trim().parse() else { continue };
            NAMED.lock().unwrap().push(i);
            post(WM_TIMER, LOOK, 0);
        }
    });
    let until = Instant::now() + Duration::from_secs_f32(long);
    println!("ready");
    let show: Option<Show> = (std::env::var_os("TILE_JUMP").is_none()).then(|| {
        let (tx, rx) = channel::<(isize, Vec<Move>, Sender<bool>)>();
        std::thread::spawn(move || {
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            let mut stages: HashMap<isize, (Shift, Still)> = HashMap::new();
            let mut last = Instant::now();
            loop {
                let new = if stages.values().any(|s| s.0.up()) { rx.try_recv().ok() } else { rx.recv().ok() };
                if let Some((on, moves, up)) = new {
                    if let (false, Some(s)) = (stages.contains_key(&on), stage(on)) {
                        stages.insert(on, s);
                    }
                    let done = stages.get_mut(&on).is_some_and(|(s, still)| s.go(&moves, 0, still.as_ref()));
                    for _ in 0..2 {
                        let _ = unsafe { DwmFlush() };
                    }
                    let _ = up.send(done);
                    last = Instant::now();
                }
                let dt = last.elapsed().as_secs_f32().min(0.034);
                last = Instant::now();
                stages.values_mut().for_each(|s| _ = s.0.step(dt));
                let _ = unsafe { DwmFlush() };
            }
        });
        let tx = Mutex::new(tx);
        Arc::new(move |on, moves, up| _ = tx.lock().unwrap().send((on, moves, up))) as Show
    });
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(50));
        if Instant::now() >= until {
            news();
        }
    });
    let kind = match args.get(1).map(String::as_str) {
        Some("main") => Kind::Main,
        Some("ribbon") => Kind::Ribbon,
        _ => Kind::Spiral,
    };
    live(Wish { gap: 10.0, kind, ink: 0xD8_A0_60, speed: 19.0 }, show, move || Instant::now() >= until);
}
#[cfg(feature = "tour")]
fn gpu() -> Option<windows::Win32::Graphics::Direct3D11::ID3D11Device> {
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
    let mut gpu = None;
    unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut gpu), None, None) }.ok()?;
    gpu
}
#[cfg(feature = "tour")]
type Still = Option<windows::Win32::Graphics::Direct3D11::ID3D11Texture2D>;
#[cfg(feature = "tour")]
fn stage(on: isize) -> Option<(Shift, Still)> {
    let s = os::screens().into_iter().find(|s| s.id == on)?;
    let gpu = gpu()?;
    let still = desk::still(&gpu, &crate::os::paper::render_at((s.x, s.y), s.w as u32, s.h as u32));
    Shift::new((s.x, s.y, s.w, s.h), s.scale, 19.0, &gpu).inspect_err(|e| println!("no stage: {e}")).ok().map(|s| (s, still))
}

/// `--fly <window> <x> <y>`: minimise this window and let it fly there, as a click in the dock does. For trying it out.
#[cfg(feature = "tour")]
pub fn fly(args: &[String]) {
    use crate::desk::fly::{plain, sizes, Fly};
    let n: Vec<isize> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let [h, x, y] = n[..] else { return };
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let s = os::screens().into_iter().find(|s| s.id == os::screen_of(h)).unwrap();
    let mut f = Fly::new((s.x, s.y, s.w, s.h), s.scale, &gpu().unwrap()).unwrap();
    let (at, all) = sizes(h).unwrap();
    let (x, y) = (x as i32, y as i32);
    println!("ready");
    std::thread::sleep(Duration::from_millis(400));
    f.go(h, at, all, RECT { left: x, top: y, right: x + 44, bottom: y + 44 }, false, 8.0, 0).unwrap();
    plain(h, true);
    let (begun, mut last, mut pictures) = (Instant::now(), Instant::now(), 0);
    while f.up() {
        let dt = last.elapsed().as_secs_f32().min(0.034);
        last = Instant::now();
        if f.step(dt).iter().any(|b| b.1 == crate::desk::fly::Landed::Gone) {
            plain(h, false);
        }
        if pictures == 2 {
            window::minimise(h);
        }
        pictures += 1;
        let _ = unsafe { DwmFlush() };
    }
    println!("{pictures} pictures in {} ms, minimised: {}", begun.elapsed().as_millis(), unsafe { IsIconic(hwnd(h)) }.as_bool());
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const ROOM: Room = Room { at: Place { x: 0, y: 0, w: 1010, h: 500 }, gap: 10 };
    const LEAST: Least = &|_| (100, 100);
    fn said(p: &Plan, was: &mut HashMap<Id, Place>, moves: &[Id]) -> Vec<(Id, i32, Option<i32>, bool)> {
        let laid = p.lay(ROOM, LEAST);
        let moves: Vec<(Id, Place)> = laid.all().filter(|q| moves.contains(&q.0)).collect();
        let all = glides(&laid, was, &moves, |_, p| Some(p));
        *was = laid.hidden.iter().map(|h| (h.0, h.2)).collect();
        all.into_iter().map(|m| (m.h, m.to.left, m.from.map(|f| f.left), m.leaves)).collect()
    }
    #[test]
    fn a_ribbon_glides_also_where_no_window_has_to_move() {
        let (mut p, mut was) = (Plan::new(Kind::Ribbon), HashMap::new());
        (1..=3).for_each(|i| assert!(p.open(i, Some(i - 1), ROOM, LEAST)));
        // 2 and 3 are seen; 1 leaves to the left.
        assert_eq!(said(&p, &mut was, &[2, 3]), [(2, 0, None, false), (3, 510, None, false), (1, -515, None, true)]);
        assert_eq!(said(&p, &mut was, &[]), []);
        // 1 comes from there, though its window stands in its place already, and 3 goes, whose window stays behind 2.
        p.show(1, ROOM, LEAST);
        assert_eq!(said(&p, &mut was, &[2]), [(1, 0, Some(-515), false), (2, 510, None, false), (3, 1020, None, true)]);
        // And back, before that is over: 3 is told again.
        p.show(3, ROOM, LEAST);
        assert_eq!(said(&p, &mut was, &[2]), [(2, 0, None, false), (3, 510, Some(1020), false), (1, -515, None, true)]);
        // Where only what waits is to change its size, nobody sees anything.
        assert_eq!(said(&p, &mut was, &[1]), []);
    }
    #[test]
    fn elsewhere_only_those_glide_that_go() {
        let (mut p, mut was) = (Plan::new(Kind::Spiral), HashMap::new());
        (1..=3).for_each(|i| assert!(p.open(i, Some(i - 1), ROOM, LEAST)));
        assert_eq!(said(&p, &mut was, &[3]).len(), 1);
        assert_eq!(said(&p, &mut was, &[]), []);
    }

    /// A hall of windows that are not there: their numbers are too small to be any window's, so nothing of anybody is touched.
    fn hall(kind: Kind) -> Hall {
        Hall {
            wish: Wish { gap: 10.0, kind, ink: 0, speed: 0.0 },
            desks: HashMap::new(),
            manager: None,
            anew: Instant::now(),
            away: HashMap::new(),
            least: HashMap::new(),
            took: HashMap::new(),
            asked: HashMap::new(),
            float: HashSet::new(),
            crowd: Instant::now(),
            held: None,
            beyond: HashMap::new(),
            fronts: HashMap::new(),
            large: HashMap::new(),
            ears: HashMap::new(),
            stands: HashMap::new(),
            strays: HashMap::new(),
            show: None,
            checking: false,
            window: HWND::default(),
        }
    }
    const K: Hearth = (ONLY, 1);
    const FLOOR: Floor = Floor { id: 7, number: 1, scale: 1.0, all: ROOM.at, room: ROOM };
    fn tiled(kind: Kind, ids: &[Id]) -> Hall {
        let mut a = hall(kind);
        let mut s = Plan::new(kind);
        let mut front = None;
        for i in ids {
            assert!(s.open(*i, front, ROOM, LEAST));
            front = Some(*i);
        }
        a.desks.insert(K, s);
        a
    }
    fn places(a: &Hall) -> Vec<(Id, Place)> {
        a.places(K, ROOM)
    }
    fn middle(p: Place) -> POINT {
        POINT { x: p.x + p.w / 2, y: p.y + p.h / 2 }
    }

    #[test]
    fn the_room_keeps_air_at_its_edge_at_every_scale() {
        assert_eq!(room_in((0, 40, 1000, 600), 10.0, 1.0), Room { at: Place { x: 10, y: 50, w: 980, h: 580 }, gap: 10 });
        assert_eq!(room_in((-1920, 0, 1920, 1040), 10.0, 1.25), Room { at: Place { x: -1907, y: 13, w: 1894, h: 1014 }, gap: 13 });
        assert_eq!(room_in((0, 0, 100, 100), 0.0, 2.0).at, Place { x: 0, y: 0, w: 100, h: 100 });
        assert!(room_in((0, 0, 10, 10), 10.0, 1.0).at.w < 0, "a screen with no room is left out by who asks");
    }
    #[test]
    fn one_that_floats_stands_in_the_middle_and_never_past_the_room() {
        let r = Place { x: 100, y: 0, w: 1000, h: 800 };
        assert_eq!(afloat(r, (0, 0)), Place { x: 325, y: 140, w: 550, h: 520 });
        assert_eq!(afloat(r, (700, 600)), Place { x: 250, y: 100, w: 700, h: 600 });
        assert_eq!(afloat(r, (5000, 5000)), r);
    }
    #[test]
    fn one_that_stayed_larger_is_known_to_need_that_much() {
        let (p, room) = (Place { x: 0, y: 0, w: 300, h: 200 }, ROOM.at);
        let of = |w, h| larger_than(p, Place { x: 5, y: 5, w, h }, room, (120, 130));
        assert_eq!([of(300, 200), of(400, 200), of(300, 250), of(200, 100), of(9000, 9000)], [(120, 130), (400, 130), (120, 250), (120, 130), (room.w, room.h)]);
    }
    #[test]
    fn what_is_known_of_a_window_is_told() {
        let mut a = tiled(Kind::Spiral, &[1, 2]);
        assert_eq!((a.need()(1), a.need()(9)), ((120, 120), (120, 120)));
        a.least.insert(9, (1.0, (300, 400)));
        a.float.insert(8);
        assert_eq!(a.need()(9), (300, 400));
        assert!(a.knows(1) && a.knows(9) && a.knows(8) && !a.knows(5));
        assert_eq!(a.laid((ONLY, 2), ROOM).places, [], "nothing on a screen nothing is on");
        assert_eq!(places(&a).len(), 2);
    }
    #[test]
    fn a_window_that_is_asked_often_enough_or_only_just_is_left_in_peace() {
        let mut a = tiled(Kind::Spiral, &[1]);
        let to = Place { x: 1, y: 2, w: 3, h: 4 };
        assert!(!a.told_already(1, to));
        // There is no such window, so it cannot be sent, but that it was asked is kept.
        assert!(!a.send(1, to, K));
        assert_eq!((a.asked[&1].times, a.told_already(1, to)), (1, true), "only just");
        assert!(!a.told_already(1, ROOM.at), "another place is another question");
        a.asked.get_mut(&1).unwrap().last -= Duration::from_secs(1);
        assert!(!a.told_already(1, to));
        a.send(1, to, K);
        a.send(1, to, K);
        a.asked.get_mut(&1).unwrap().last -= Duration::from_secs(1);
        assert_eq!((a.asked[&1].times, a.told_already(1, to)), (ASKED, true));
        a.send(1, ROOM.at, K);
        assert_eq!(a.asked[&1].times, 1);
    }
    #[test]
    fn what_was_asked_of_one_that_is_to_go_elsewhere_is_forgotten() {
        let mut a = tiled(Kind::Spiral, &[1, 2]);
        let [one, two] = places(&a)[..] else { panic!() };
        a.send(one.0, one.1, K);
        a.send(two.0, Place::default(), K);
        a.arrived(K, ROOM);
        assert_eq!(a.asked.keys().copied().collect::<Vec<_>>(), [one.0], "it is still on its way");
    }
    #[test]
    fn windows_that_are_not_to_be_seen_are_not_sent_anywhere() {
        for kind in [Kind::Spiral, Kind::Main, Kind::Ribbon] {
            let mut a = tiled(kind, &[1, 2, 3, 4]);
            a.fronts.insert(K, 1);
            assert!(a.astray(K, ROOM).is_empty());
            a.settle(K, &FLOOR);
            a.check_on(K, &FLOOR);
            assert!(a.asked.is_empty() && !a.checking && a.took.is_empty(), "{kind:?}");
            // Where those of a ribbon wait is remembered for the next time.
            assert_eq!(a.beyond[&K].len(), a.laid(K, ROOM).hidden.len());
            if kind == Kind::Ribbon {
                assert!(a.laid(K, ROOM).places.iter().any(|p| p.0 == 1), "the one in front is seen");
            }
        }
    }
    #[test]
    fn a_ribbon_that_is_longer_than_its_screen_is_told_in_its_order() {
        let mut a = tiled(Kind::Ribbon, &[11, 12, 13, 14]);
        a.fronts.insert((ONLY, 1), 13);
        a.settle(K, &FLOOR);
        assert_eq!(ribbons(1), [11, 12, 13, 14]);
        assert_eq!(ribbons(2), Vec::<isize>::new(), "another screen has its own");
        // One that fits on its screen has nothing that waits, and neither has another layout.
        let mut b = tiled(Kind::Ribbon, &[11, 12]);
        b.settle(K, &FLOOR);
        assert!(ribbons(1).is_empty());
        let mut c = tiled(Kind::Main, &[11, 12, 13, 14]);
        c.settle(K, &FLOOR);
        assert!(ribbons(1).is_empty());
    }
    #[test]
    fn a_window_dropped_onto_another_changes_places_with_it() {
        let mut a = tiled(Kind::Spiral, &[1, 2]);
        let [one, two] = places(&a)[..] else { panic!() };
        a.put_down(K, one.0, Some(one.1), || one.1, middle(two.1), ROOM);
        assert_eq!(places(&a), [(two.0, one.1), (one.0, two.1)]);
        // Nothing is known of where it was before: then it was where it belongs.
        a.put_down(K, one.0, None, || two.1, middle(one.1), ROOM);
        assert_eq!(places(&a), [one, two]);
        a.put_down(K, one.0, Some(Place::default()), || Place { w: 99, ..two.1 }, middle(two.1), ROOM);
        assert_eq!(places(&a), [(two.0, one.1), (one.0, two.1)], "one that was maximised has no size to compare with");
    }
    #[test]
    fn an_edge_that_is_pulled_takes_the_gap_along() {
        for (left_of_the_seam, to) in [(true, 300), (false, 710)] {
            let mut a = tiled(Kind::Spiral, &[1, 2]);
            let [one, two] = places(&a)[..] else { panic!() };
            let (i, was, is) =
                if left_of_the_seam { (one.0, one.1, Place { w: to - one.1.x, ..one.1 }) } else { (two.0, two.1, Place { x: to, w: two.1.x + two.1.w - to, ..two.1 }) };
            a.put_down(K, i, Some(was), || is, POINT::default(), ROOM);
            let [now_one, now_two] = places(&a)[..] else { panic!() };
            assert_eq!(if left_of_the_seam { now_one.1 } else { now_two.1 }, is, "{left_of_the_seam}");
            assert_eq!(now_two.1.x - now_one.1.x - now_one.1.w, ROOM.gap);
        }
        // An edge with no window beyond it stays where the screen ends.
        let mut a = tiled(Kind::Spiral, &[1]);
        let one = places(&a)[0];
        a.put_down(K, 1, Some(one.1), || Place { w: 500, h: 200, ..one.1 }, POINT::default(), ROOM);
        assert_eq!(places(&a), [one]);
    }
    #[test]
    fn a_title_that_is_pulled_to_another_scale_is_no_edge() {
        let from = Place { x: 100, y: 50, w: 900, h: 600 };
        for is in
            [Place { w: 950, ..from }, Place { x: 60, w: 940, ..from }, Place { y: 20, h: 630, ..from }, Place { x: 60, y: 20, w: 940, h: 630 }, Place { x: 101, w: 700, ..from }]
        {
            assert!(by_edge(from, is), "{is:?}");
        }
        // Pulled along, and there it is smaller; or only pulled along.
        for is in [Place { x: 1500, y: 50, w: 600, h: 400 }, Place { x: 1500, y: 300, w: 600, h: 400 }, Place { x: 300, ..from }, from] {
            assert!(!by_edge(from, is), "{is:?}");
        }
        // Let go where it began, a little smaller than it was, it changes nothing of the others.
        let mut a = tiled(Kind::Spiral, &[1, 2]);
        let was = places(&a);
        let one = was[0].1;
        a.put_down(K, 1, Some(one), || Place { x: one.x + 9, y: one.y + 9, w: one.w - 4, h: one.h - 4 }, middle(one), ROOM);
        assert_eq!(places(&a), was);
    }
    #[test]
    fn one_from_another_screen_is_let_in_beside_the_one_under_the_pointer() {
        let mut a = tiled(Kind::Spiral, &[1, 2]);
        let [one, two] = places(&a)[..] else { panic!() };
        let mut other = Plan::new(Kind::Spiral);
        assert!(other.open(3, None, ROOM, LEAST));
        a.desks.insert((ONLY, 2), other.clone());
        a.away.insert((3, K), other);
        a.put_down(K, 3, None, || panic!("it has no place here to compare with"), middle(one.1), ROOM);
        assert_eq!((a.fronts[&K], a.away.len()), (one.0, 0));
        // One that has no place anywhere is left alone, and so is all else.
        a.fronts.insert(K, two.0);
        a.put_down(K, 99, None, || panic!("it floats"), middle(one.1), ROOM);
        a.put_down((ONLY, 3), 1, None, || panic!("nothing is tiled there"), middle(one.1), ROOM);
        assert_eq!((a.fronts[&K], places(&a)), (two.0, vec![one, two]));
    }
    #[test]
    fn where_a_window_would_land_is_where_it_does() {
        let held = |who, now| Held { who, from: Place::default(), now, floors: vec![FLOOR], hint: None, last: Instant::now(), followed: false };
        let mut a = tiled(Kind::Spiral, &[1, 2]);
        let [one, two] = places(&a)[..] else { panic!() };
        // Onto the other one: there. Onto nothing: where it was.
        assert_eq!(a.landing(&held(1, Some(ONLY)), 7, middle(two.1)), Some(two.1));
        assert_eq!(a.landing(&held(1, Some(ONLY)), 7, POINT { x: -50, y: -50 }), Some(one.1));
        // No such screen, or nobody knows which desktop this is.
        assert_eq!(a.landing(&held(1, Some(ONLY)), 8, middle(two.1)), None);
        assert_eq!(a.landing(&held(1, None), 7, middle(two.1)), None);
        // One without a place gets none; one from another screen gets one, and nothing changes before it is let go.
        assert_eq!(a.landing(&held(9, Some(ONLY)), 7, middle(two.1)), None);
        let mut other = Plan::new(Kind::Spiral);
        assert!(other.open(3, None, ROOM, LEAST));
        a.desks.insert((ONLY, 2), other);
        let would = a.landing(&held(3, Some(ONLY)), 7, middle(two.1)).unwrap();
        assert!(would.w > 0 && would.w < ROOM.at.w);
        assert_eq!(places(&a), [one, two]);
        // And where there is no room at all for it, nowhere.
        a.least.insert(3, (1.0, (5000, 5000)));
        assert_eq!(a.landing(&held(3, Some(ONLY)), 7, middle(two.1)), None);
    }
    #[test]
    fn one_that_fell_while_it_was_held_is_let_go_of() {
        let mut a = tiled(Kind::Spiral, &[1]);
        a.held = Some(Held { who: 1, from: Place::default(), now: Some(ONLY), floors: vec![], hint: None, last: Instant::now(), followed: false });
        a.land();
        assert!(a.held.is_none());
        a.land();
    }
    #[test]
    fn what_windows_says_is_noted() {
        let mut a = tiled(Kind::Ribbon, &[1, 2]);
        a.hear(EVENT_SYSTEM_FOREGROUND, hwnd(2));
        assert_eq!(a.fronts[&K], 2);
        a.hear(EVENT_SYSTEM_FOREGROUND, hwnd(9));
        assert_eq!(a.fronts[&K], 2, "one without a place changes nothing");
        a.hear(EVENT_SYSTEM_MINIMIZESTART, hwnd(1));
        assert!(a.crowd > Instant::now(), "more may be about to go down");
        // One that was maximised and no longer is has its share again. One that was not, or still is, changes nothing.
        assert!(a.desks.get_mut(&K).unwrap().fill(1, true));
        a.hear(EVENT_OBJECT_LOCATIONCHANGE, hwnd(1));
        assert!(a.desks[&K].filled(1), "nobody listens to this one");
        a.large.insert(1, false);
        a.hear(EVENT_OBJECT_LOCATIONCHANGE, hwnd(1));
        assert!(a.desks[&K].filled(1));
        a.large.insert(1, true);
        a.hear(EVENT_OBJECT_LOCATIONCHANGE, hwnd(1));
        assert!(!a.desks[&K].filled(1));
        // A menu that goes is nothing to us.
        a.hear(EVENT_OBJECT_HIDE, hwnd(9));
    }
    #[test]
    fn who_has_a_place_is_told_to_who_listens_to_the_keys_and_so_is_who_fills_the_screen() {
        let mut a = tiled(Kind::Ribbon, &[1, 2]);
        a.publish();
        assert_eq!(*PLACED.lock().unwrap(), BTreeSet::from([1, 2]));
        assert!(a.desks.get_mut(&K).unwrap().fill(2, true));
        a.listen();
        assert_eq!(a.large.keys().copied().collect::<Vec<_>>(), [2]);
        a.desks.get_mut(&K).unwrap().fill(2, false);
        a.listen();
        assert!(a.large.is_empty());
        a.desks.clear();
        a.publish();
        assert!(PLACED.lock().unwrap().is_empty());
    }
    #[test]
    fn keys_wait_in_line_until_the_thread_takes_them() {
        // Without a thread that tiles nothing is posted and nothing is done.
        tell(Do::Float);
        tell(Do::Go(Way::Left));
        again();
        assert_eq!(ORDER.lock().unwrap().1, [Do::Float, Do::Go(Way::Left)]);
        let begun = Instant::now();
        off();
        assert!(begun.elapsed() < Duration::from_millis(500), "there is nobody to wait for");
        assert_eq!(ORDER.lock().unwrap().0, None);
        ORDER.lock().unwrap().1.clear();
    }
}
