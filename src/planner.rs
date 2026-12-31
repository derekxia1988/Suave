//! What the home panel holds beside the music: the month, the list, the timer and the stopwatch, and which of them is up. What
//! they are is in `base`, how they look in `view/planner`. Nothing here runs on its own: the program is woken when what is shown
//! changes, and when a timer ends.
use crate::base::clockwork::{spoken, tenths, written, Stopwatch, Timer, LONGEST};
use crate::base::field::{Field, Take};
use crate::base::rect::Rect;
use crate::base::todo::{List, Task};
use crate::motion::Spring;
use crate::os::clip;
use crate::os::toast::Toast;
use crate::shell::{Id, Panel, Shell};
use crate::sys::{Ask, Msg, Word};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The three pages beside the music.
pub const MONTH: usize = 0;
pub const TODO: usize = 1;
pub const TIMER: usize = 2;
/// One line of the list, and how many are seen.
pub const ROW: f32 = 30.0;
pub const ROWS: usize = 5;
/// What the list takes in the box of the usual size; a larger calendar has room for more of it.
pub const VIEW: f32 = ROW * ROWS as f32;
/// The minutes to be had with one click.
pub const PRESETS: [u32; 4] = [1, 5, 10, 25];
/// The source of the notification at the end of a timer, so that a click on it comes back here.
pub const RANG: &str = "suave:timer";
pub const LISTED: &str = "suave:todo";
pub const PICKED: &str = "suave:picked";
/// The end rings at most this often, so far apart.
const RINGS: u8 = 3;
const AGAIN: Duration = Duration::from_secs(8);
/// Further than this, a press on a line of the list pulls it.
const PULL: f32 = 6.0;
/// Past the edge of the list, a line passes by this often.
const PASSING: Duration = Duration::from_millis(90);
const WRITE_AFTER: Duration = Duration::from_millis(600);

/// A line of the list in the hand.
pub struct Grab {
    pub key: u32,
    /// Where the pointer was pressed, and where it took hold of the line, counted from its upper edge.
    from: f32,
    hold: f32,
    pub pulled: bool,
    /// When the list may go on by another line, while the hand is past its edge.
    next: Instant,
}

/// What the pill says about a timer or the stopwatch.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub text: String,
    /// How much of the ring is drawn.
    pub part: f32,
    pub paused: bool,
    pub done: bool,
}

/// Two heads change the same thing, and tell each other. A word may be on its way while the answer to the one before arrives.
#[derive(Default)]
pub struct Words {
    /// So many have been said here,
    said: u32,
    /// and this was the last one heard from each of the others.
    heard: HashMap<u32, u32>,
}
impl Words {
    pub fn next(&mut self, me: u32) -> Word {
        self.said += 1;
        Word(me, self.said)
    }
    pub fn said(&self) -> u32 {
        self.said
    }
    pub fn hear(&mut self, w: Word) {
        self.heard.insert(w.0, w.1);
    }
    pub fn heard(&self, from: u32) -> u32 {
        self.heard.get(&from).copied().unwrap_or(0)
    }
    /// This one has begun anew, and with it its words.
    pub fn anew(&mut self, head: u32) {
        self.heard.remove(&head);
    }
}

pub struct Planner {
    pub page: usize,
    pub was: usize,
    pub turn: Spring,
    pub list: List,
    pub field: Field,
    /// Where each line is drawn, by its key.
    pub rows: HashMap<u32, Spring>,
    pub scroll: Spring,
    pub grab: Option<Grab>,
    /// The line ticked last, which passes over the others on its way.
    pub ticked: Option<u32>,
    /// What was taken out last, with where it was: it can be brought back while the panel is open.
    pub removed: Vec<(usize, Task)>,
    pub timer: Option<Timer>,
    pub watch: Stopwatch,
    /// The stopwatch is up on the third page, not the timer.
    pub stop: bool,
    /// What the timer would be started with, in seconds.
    pub set: u32,
    /// Minutes being typed.
    typed: String,
    /// The length before the first of them, in seconds: what is left when the last is taken back.
    untyped: u32,
    /// How often the end has rung, and when it rings next.
    pub rung: u8,
    ring_at: Option<Instant>,
    /// What the pill and the third page showed last, to know when they have to be drawn again.
    pub drawn: (Option<Tick>, String),
    /// The last thing the pill said about it, for the way out.
    pub faded: Option<Tick>,
    /// For so many more pictures the pill's time is new.
    pub ticking: u32,
    /// Where the pill shows it, and where the list begins on the screen.
    pub seat: Rect,
    pub top: f32,
    /// How much of the list is seen.
    pub view: f32,
    save_at: Option<Instant>,
    /// The list is kept in its file. Not on a tour, which brings its own.
    pub kept: bool,
    /// The file is being read; it has been read, and only then is it written; it could not be read.
    asking: bool,
    pub loaded: bool,
    pub unread: bool,
    /// What the file said when it was read or written last. If it says something else, somebody has edited it.
    known: String,
    /// So often it could not be written since the last change.
    tries: u32,
    /// What was said between the heads about the list.
    pub words: Words,
    /// What the other heads have been told of the timer and the stopwatch.
    shared: (Option<Timer>, Stopwatch),
}
impl Default for Planner {
    fn default() -> Self {
        Self {
            page: MONTH,
            was: MONTH,
            turn: Spring::unit(1.0, 20.0),
            list: List::default(),
            field: Field::default(),
            rows: HashMap::new(),
            scroll: Spring::px(0.0, 24.0),
            grab: None,
            ticked: None,
            removed: vec![],
            timer: None,
            watch: Stopwatch::default(),
            stop: false,
            set: 600,
            typed: String::new(),
            untyped: 0,
            rung: 0,
            ring_at: None,
            drawn: (None, String::new()),
            faded: None,
            ticking: 0,
            seat: Rect::default(),
            top: 0.0,
            view: VIEW,
            save_at: None,
            kept: false,
            asking: false,
            loaded: false,
            unread: false,
            known: String::new(),
            tries: 0,
            words: Words::default(),
            shared: (None, Stopwatch::default()),
        }
    }
}
// ---------------------------------------------------------------- when the file is read and written
// These decide whether todo.txt is written over, so they are apart from the doing and tried one by one.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Want {
    Nothing,
    /// Written first, and read another time.
    Later,
    Read,
}
/// Somebody is about to look at the list, or to add to it. `waiting`: something is to be written. `settled`: the file says what was
/// written last.
fn wanted(kept: bool, asking: bool, loaded: bool, waiting: bool, settled: impl FnOnce() -> bool) -> Want {
    // What waits to be written is newer than the file.
    if !kept || asking || loaded && waiting {
        Want::Nothing
    } else if loaded && !settled() {
        // The last writing did not work, or is just under way.
        Want::Later
    } else {
        Want::Read
    }
}
/// Only a file that has been read is written over.
fn may_write(kept: bool, loaded: bool) -> bool {
    kept && loaded
}
/// Before the end: is the file to be written at once?
fn write_at_close(kept: bool, loaded: bool, unread: bool, waiting: bool, settled: impl FnOnce() -> bool) -> bool {
    may_write(kept, loaded) && !unread && (waiting || !settled())
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Read {
    /// It could not be read. `say`: something here is not written down, which the person should hear.
    Failed { say: bool },
    /// It says what it did. `write_back`: here there is more by now.
    Known { write_back: bool },
    /// It says something else, or it is the first time: what it says is taken over.
    New,
}
/// `text`: what the file says, if it could be read. `here`: the list as it would be written.
fn what_was_read(text: Option<&str>, loaded: bool, known: &str, here: impl Fn() -> String) -> Read {
    match text {
        None => Read::Failed { say: here() != known },
        Some(t) if loaded && t == known => Read::Known { write_back: here() != t },
        Some(_) => Read::New,
    }
}

impl Planner {
    pub fn new(kept: bool) -> Planner {
        Planner { kept, ..Default::default() }
    }
    pub fn most_scroll(&self) -> f32 {
        (self.list.tasks.len() as f32 * ROW - self.view).max(0.0)
    }
    /// Send every line to its place; a new one is there at once.
    pub fn reflow(&mut self) {
        let held = self.grab.as_ref().filter(|g| g.pulled).map(|g| g.key);
        for (i, t) in self.list.tasks.iter().enumerate() {
            let at = i as f32 * ROW;
            let s = self.rows.entry(t.key).or_insert_with(|| Spring::px(at, 22.0));
            if held != Some(t.key) && s.goal != at {
                s.go(at);
            }
        }
        let list = &self.list;
        self.rows.retain(|k, _| list.at(*k).is_some());
    }
    /// With the hand at `y`: is it past the edge of the list, on a side where there is more?
    fn past(&self, y: f32) -> f32 {
        if y < self.top && self.scroll.goal > 0.0 {
            -1.0
        } else if y > self.top + self.view && self.scroll.goal < self.most_scroll() {
            1.0
        } else {
            0.0
        }
    }
}

impl Shell {
    fn home_seen(&self) -> bool {
        self.open == Some(Panel::Home) && !self.hidden_or_unseen()
    }
    /// What the pill says, if there is something to say. The stopwatch waits for the timer.
    pub fn tick_now(&self, now: Instant) -> Option<Tick> {
        let p = &self.planner;
        if let Some(t) = &p.timer {
            let (done, secs) = (t.done(now), t.shown(now));
            // The ring moves in steps of a second with the time, or it would be drawn anew all the while.
            let part = if done { 1.0 } else { (secs as f32 / t.total.as_secs_f32()).min(1.0) };
            return Some(Tick { text: written(secs.into()), part, paused: !done && !t.running(), done });
        }
        p.watch.used().then(|| {
            let t = p.watch.passed(now);
            Tick { text: written(t.as_secs()), part: (t.as_secs() % 60) as f32 / 60.0, paused: !p.watch.running(), done: false }
        })
    }
    /// What the third page shows that changes by itself.
    pub fn face_now(&self, now: Instant) -> String {
        let p = &self.planner;
        match (&p.timer, p.stop) {
            (_, true) => tenths(p.watch.passed(now)),
            (Some(t), false) => written(t.shown(now).into()),
            (None, false) => written(p.set.into()),
        }
    }
    /// Time has passed: ring if a timer has run out, write down what waits, and draw again if what is shown is old.
    pub fn planner_tick(&mut self, now: Instant) {
        if self.planner.timer.is_some_and(|t| t.running() && t.done(now)) {
            if let Some(t) = &mut self.planner.timer {
                t.pause(now);
            }
            (self.planner.rung, self.planner.ring_at) = (0, Some(now));
            self.touch();
        }
        if self.planner.ring_at.is_some_and(|t| t <= now) {
            self.ring(now);
        }
        if self.planner.save_at.is_some_and(|t| t <= now) {
            // Not between a question and its answer, or what somebody wrote into the file would be lost.
            self.planner.save_at = self.planner.asking.then(|| now + WRITE_AFTER);
            if !self.planner.asking {
                self.write_list();
            }
        }
        if self.hidden_or_unseen() {
            return;
        }
        let tick = self.tick_now(now);
        if tick != self.planner.drawn.0 {
            // A longer or shorter time needs another width of the pill, and so all of the picture.
            if tick.as_ref().map(|t| t.text.len()) != self.planner.drawn.0.as_ref().map(|t| t.text.len()) {
                self.touch();
            } else {
                self.planner.ticking = crate::gfx::TURNS + 1;
                self.unpaint();
            }
            // Only here and not while it is drawn: a second that began in between would be taken for shown.
            self.planner.drawn.0 = tick;
        }
        if !self.home_seen() {
            return;
        }
        if self.planner.page == TIMER {
            let face = self.face_now(now);
            if face != self.planner.drawn.1 {
                self.planner.drawn.1 = face;
                self.touch();
            }
        } else if self.planner.page == TODO {
            self.list_tick(now);
        }
    }
    /// While the lines move under a pointer that stands.
    fn list_tick(&mut self, now: Instant) {
        let p = &self.planner;
        let (Some((_, y)), true) = (self.mouse, p.scroll.moving() || p.grab.is_some() || p.rows.values().any(|s| s.moving())) else { return };
        match &p.grab {
            Some(g) if g.pulled => {
                if p.scroll.moving() || g.next <= now && p.past(y) != 0.0 {
                    self.planner_drag(y);
                }
            }
            Some(_) => {}
            None => self.point_again(),
        }
    }
    /// The moments at which something here is due.
    pub fn planner_due(&self, now: Instant) -> impl Iterator<Item = Instant> {
        let p = &self.planner;
        let seen = !self.hidden_or_unseen();
        let timer = p.timer.filter(|t| t.running());
        let page = self.home_seen() && p.page == TIMER;
        let pull = p.grab.as_ref().filter(|g| self.home_seen() && p.page == TODO && g.pulled && self.mouse.is_some_and(|m| p.past(m.1) != 0.0)).map(|g| g.next);
        let stopwatch = p.watch.next(now, if page && p.stop { 100 } else { 1000 }).filter(|_| seen && (p.timer.is_none() || page && p.stop));
        [timer.and_then(|t| t.end()), timer.and_then(|t| t.next(now)).filter(|_| seen).map(|d| now + d), stopwatch.map(|d| now + d), p.ring_at, p.save_at, pull]
            .into_iter()
            .flatten()
    }
    /// The end of a timer: a sound of Windows, and a notification of our own.
    fn ring(&mut self, now: Instant) {
        let Some(t) = self.planner.timer else {
            self.planner.ring_at = None;
            return;
        };
        self.planner.rung += 1;
        let more = self.planner.rung < RINGS;
        self.planner.ring_at = more.then(|| now + AGAIN);
        if !self.leads() {
            // It is heard and said once.
            self.settle();
            return self.touch();
        }
        if !self.discreet {
            crate::os::sound::ding();
        }
        if !(self.home_seen() && self.planner.page == TIMER) {
            let body = format!("The timer of {} has ended", spoken(t.total.as_secs() as u32));
            let toast = Toast { id: 0, app: "Timer".into(), source: RANG.into(), title: "Time is up".into(), body, icon: None, at: crate::os::now() };
            // The last one stays longer, for somebody who was away from the desk.
            self.whole.now = Some((toast, now + if more { AGAIN - Duration::from_millis(600) } else { AGAIN * 3 }));
        }
        self.settle();
        self.touch();
    }
    /// The end of the timer has been heard: no more ringing.
    pub fn hush_timer(&mut self) {
        // Also where it has not rung here: it may do so elsewhere.
        if self.planner.ring_at.is_some() || self.planner.timer.is_some_and(|t| t.done(Instant::now())) {
            self.sys.tell_others(Msg::Hush);
        }
        self.hushed();
    }
    /// The timer and the stopwatch are the same on every screen.
    pub fn share_clocks(&mut self) {
        let p = &mut self.planner;
        if (&p.timer, &p.watch) != (&p.shared.0, &p.shared.1) {
            p.shared = (p.timer, p.watch.clone());
            self.sys.tell_others(Msg::Clocks(p.timer, p.watch.clone()));
        }
    }
    pub fn clocks_told(&mut self, timer: Option<Timer>, watch: Stopwatch) {
        let (p, now) = (&mut self.planner, Instant::now());
        p.shared = (timer, watch.clone());
        // Another head may be the first to see that it has run out. It has to ring here all the same.
        let ended = p.timer.is_some_and(|t| t.running()) && timer.is_some_and(|t| !t.running() && t.done(now));
        let new = timer.is_some_and(|t| t.running());
        (p.timer, p.watch) = (timer, watch);
        if ended {
            (p.rung, p.ring_at) = (0, Some(now));
        } else if timer.is_none() || new {
            self.hushed();
        }
        self.settle();
        self.touch();
    }
    pub fn hushed(&mut self) {
        self.planner.ring_at = None;
        if self.whole.now.as_ref().is_some_and(|n| n.0.source == RANG) {
            self.whole.now = None;
        }
        self.settle();
        self.touch();
    }
    /// A short word of our own, where notifications hang.
    pub fn say(&mut self, app: &str, source: &str, title: &str, body: &str, secs: u64) {
        let toast = Toast { id: 0, app: app.into(), source: source.into(), title: title.into(), body: body.into(), icon: None, at: crate::os::now() };
        self.whole.now = Some((toast, Instant::now() + Duration::from_secs(secs)));
        self.settle();
        self.touch();
    }

    pub fn start_timer(&mut self, secs: u32) {
        self.hush_timer();
        self.planner.timer = Some(Timer::start(secs, Instant::now()));
        (self.planner.set, self.planner.stop) = (secs.clamp(1, LONGEST), false);
        self.planner.typed.clear();
        self.settle();
    }
    pub fn start_stopwatch(&mut self) {
        self.planner.stop = true;
        if !self.planner.watch.running() {
            self.planner.watch.toggle(Instant::now());
        }
        self.settle();
    }
    /// Turn to a page beside the music.
    pub fn turn_page(&mut self, to: usize) {
        let to = to.min(TIMER);
        if to == self.planner.page {
            return;
        }
        (self.planner.was, self.planner.page) = (self.planner.page, to);
        self.planner.turn.set(0.0);
        self.planner.turn.go(1.0);
        self.planner.field = Field::default();
        self.planner.typed.clear();
        if to == TIMER && self.planner.timer.is_some_and(|t| t.done(Instant::now())) {
            self.planner.stop = false;
            self.hush_timer();
        }
        // The chosen day of the calendar stands beside the month only.
        self.settle();
        self.touch();
    }
    /// The home panel is opening or closing.
    pub fn planner_turn(&mut self, open: bool) {
        self.planner.field = Field::default();
        self.planner.typed.clear();
        self.planner.grab = None;
        self.planner.removed.clear();
        self.planner.turn.set(1.0);
        let done = self.planner.timer.is_some_and(|t| t.done(Instant::now()));
        if open {
            if done {
                (self.planner.page, self.planner.stop) = (TIMER, false);
                self.hush_timer();
            }
        } else if done && (self.planner.page == TIMER && !self.planner.stop || self.planner.ring_at.is_none()) {
            // Seen, and now put away.
            (self.planner.timer, self.planner.ring_at) = (None, None);
        }
    }

    /// The list is read when it is looked at or added to, and not before. Each time, because it can be edited by hand as well.
    pub fn want_list(&mut self) {
        if !self.leads() {
            // The file is read and written by one only.
            if self.planner.kept {
                self.sys.lead(Msg::Ask(Ask::List));
            }
            return;
        }
        let p = &mut self.planner;
        match wanted(p.kept, p.asking, p.loaded, p.save_at.is_some(), crate::sys::list_settled) {
            Want::Nothing => {}
            Want::Later => self.save_list_soon(),
            Want::Read => {
                p.asking = true;
                self.sys.read_list();
            }
        }
    }
    pub fn add_task(&mut self, text: &str) -> bool {
        self.want_list();
        let Some(key) = self.planner.list.add(text) else { return false };
        self.planner.reflow();
        let at = self.planner.list.at(key).unwrap_or(0) as f32 * ROW;
        // So that what was just added is seen.
        let s = &mut self.planner.scroll;
        let top = s.goal;
        s.go(if at < top { at } else { top.max(at + ROW - self.planner.view) });
        self.list_changed();
        true
    }
    pub(crate) fn list_changed(&mut self) {
        self.planner.tries = 0;
        self.diary.stale();
        self.planner.reflow();
        let most = self.planner.most_scroll();
        if self.planner.scroll.goal > most {
            self.planner.scroll.go(most);
        }
        self.save_list_soon();
        self.list_share();
        self.touch();
    }
    /// Tell the others what is on it now.
    fn list_share(&self) {
        let p = &self.planner;
        if self.leads() && (p.loaded || p.unread) && self.sys.heads().many() {
            let text = (!p.unread).then(|| p.list.written());
            self.sys.heads().each(|n| Msg::Listed(p.words.heard(n), text.clone()));
        }
    }
    /// Another head wants to know.
    pub fn list_asked(&mut self) {
        self.list_share();
        self.want_list();
    }
    /// Another head has changed it, starting from `base`.
    pub fn list_given(&mut self, word: Word, base: &str, text: &str) {
        self.planner.words.hear(word);
        self.planner.list.take_over(base, text);
        (self.planner.grab, self.planner.ticked) = (None, None);
        self.list_changed();
    }
    fn save_list_soon(&mut self) {
        // The one that leads is told at once, before anything else can change there.
        let after = if self.leads() { WRITE_AFTER } else { Duration::ZERO };
        self.planner.save_at = Some(Instant::now() + after);
    }
    /// Written by a thread.
    fn write_list(&mut self) {
        if self.planner.unread {
            // It could not be read a moment ago, and what stands in it is not lost for that. Once more, and then what is new here
            // goes after it.
            return self.want_list();
        }
        if may_write(self.planner.kept, self.planner.loaded) {
            let text = self.planner.list.written();
            let base = std::mem::replace(&mut self.planner.known, text.clone());
            if !self.leads() {
                let word = self.planner.words.next(self.sys.number());
                return self.sys.lead(Msg::List(word, base, text));
            }
            self.sys.write_list(text);
        }
    }
    /// Before the end, at once, if something waits to be written: a thread that is still writing would be ended half way.
    pub fn planner_close(&mut self) {
        if !self.leads() {
            if self.planner.save_at.take().is_some() {
                self.write_list();
            }
            return;
        }
        let p = &self.planner;
        // One that could not be read before may be free by now.
        let unread = p.unread && crate::sys::read_list_now().0.is_none();
        if write_at_close(p.kept, p.loaded, unread, p.unread || p.save_at.is_some(), crate::sys::list_settled) {
            // What somebody else has put into it meanwhile is not lost for that.
            if let (Some(text), base) = crate::sys::read_list_now() {
                if text != base {
                    self.planner.list.take_over(&base, &text);
                    crate::sys::list_is(&text);
                }
            }
            crate::sys::write_list_now(&self.planner.list.written());
        }
    }
    /// The file is held by another program, or says something else than it did. It is read, what is new in it is taken over, and it is written
    /// again; after a few times that is said, and it waits for the next change.
    pub fn list_unwritten(&mut self) {
        const TRIES: u32 = 6;
        self.planner.tries += 1;
        if self.planner.tries >= TRIES {
            self.planner.tries = 0;
            return self.say("To do", LISTED, "Not written down", "Another program holds the file todo.txt", 6);
        }
        // What stands here was never written: the file goes back to what it said last.
        self.planner.known = crate::sys::list_disk();
        if !std::mem::replace(&mut self.planner.asking, true) {
            self.sys.read_list();
        }
    }
    pub fn list_read(&mut self, text: Option<String>) {
        self.planner.asking = false;
        let now = what_was_read(text.as_deref(), self.planner.loaded, &self.planner.known, || self.planner.list.written());
        let Some(text) = text else {
            // Asked again the next time somebody looks or changes something. Until it has been read, nothing is written over it.
            self.planner.unread = true;
            self.list_share();
            if now == (Read::Failed { say: true }) && self.open.is_none() {
                self.say("To do", LISTED, "Not written down", "The file todo.txt cannot be read", 6);
            }
            return;
        };
        let was = std::mem::replace(&mut self.planner.unread, false);
        self.planner.loaded = true;
        if let Read::Known { write_back } = now {
            if was {
                // The others think that it cannot be read.
                self.list_share();
            }
            if write_back {
                // Kept back while the file could not be read.
                self.save_list_soon();
            }
            return;
        }
        let more = self.planner.list.take_over(&self.planner.known, &text);
        self.diary.stale();
        self.planner.known = text;
        self.list_share();
        // The lines are other ones now, also the one in the hand.
        (self.planner.grab, self.planner.ticked) = (None, None);
        self.planner.reflow();
        let most = self.planner.most_scroll();
        if self.planner.scroll.goal > most {
            self.planner.scroll.go(most);
        }
        if more {
            self.save_list_soon();
        }
    }

    pub fn planner_act(&mut self, id: &Id) {
        let now = Instant::now();
        match id {
            Id::Rail(p) => self.turn_page(*p),
            Id::Tick => {
                let stop = self.planner.timer.is_none();
                if self.open != Some(Panel::Home) {
                    self.planner.page = TIMER;
                    self.show(Some(Panel::Home));
                }
                self.turn_page(TIMER);
                self.planner.stop = stop;
                self.hush_timer();
            }
            Id::Task(k) => {
                if self.planner.list.toggle(*k) {
                    self.planner.ticked = Some(*k);
                    self.list_changed();
                }
            }
            Id::TaskOff(k) => {
                let taken = self.planner.list.take(|t| t.key == *k);
                if !taken.is_empty() {
                    self.planner.removed = taken;
                    self.list_changed();
                }
            }
            Id::ClearDone => {
                self.planner.removed = self.planner.list.take(|t| t.done);
                self.list_changed();
            }
            Id::BringTask => {
                self.planner.list.put_back(std::mem::take(&mut self.planner.removed));
                self.list_changed();
            }
            Id::NewTask => {
                let text = self.planner.field.text.clone();
                // What finds no room stays where it was typed.
                if text.trim().is_empty() || self.add_task(&text) {
                    self.planner.field = Field::default();
                }
            }
            Id::Counting(stop) => {
                self.planner.stop = *stop;
                self.planner.typed.clear();
                if !*stop && self.planner.timer.is_some_and(|t| t.done(now)) {
                    self.hush_timer();
                }
                self.settle();
            }
            Id::Length(secs) => {
                self.planner.set = *secs;
                self.planner.typed.clear();
            }
            Id::Minus => self.nudge(-1),
            Id::Plus => self.nudge(1),
            Id::Longer(secs) => {
                if let Some(t) = &mut self.planner.timer {
                    t.add(*secs, now);
                    self.hush_timer();
                }
            }
            Id::Primary => self.primary(),
            Id::Zero => {
                if self.planner.stop {
                    self.planner.watch.reset();
                } else {
                    self.planner.timer = None;
                    self.hush_timer();
                }
                self.settle();
            }
            Id::Lap => self.planner.watch.lap(now),
            _ => {}
        }
        self.touch();
    }
    /// Start, pause, go on, or that the end has been seen.
    fn primary(&mut self) {
        let now = Instant::now();
        if self.planner.stop {
            self.planner.watch.toggle(now);
        } else {
            match &mut self.planner.timer {
                Some(t) if t.done(now) => {
                    self.planner.timer = None;
                    self.hush_timer();
                }
                Some(t) if t.running() => t.pause(now),
                Some(t) => t.resume(now),
                None => return self.start_timer(self.planner.set),
            }
        }
        self.settle();
    }
    /// A minute more or less to start with.
    pub fn nudge(&mut self, by: i32) {
        if self.planner.timer.is_none() && !self.planner.stop {
            self.planner.typed.clear();
            let m = (self.planner.set / 60) as i32 + by;
            self.planner.set = m.clamp(1, (LONGEST / 60) as i32) as u32 * 60;
            self.touch();
        }
    }
    /// What the wheel does over the pages.
    pub fn planner_wheel(&mut self, part: f32, clicks: i32) {
        if self.planner.page == TODO {
            let to = (self.planner.scroll.goal - part * ROW * 2.0).clamp(0.0, self.planner.most_scroll());
            self.planner.scroll.go(to);
            self.touch();
        } else if self.planner.page == TIMER && clicks != 0 {
            self.nudge(clicks);
        }
    }

    pub fn planner_type(&mut self, c: char) {
        if self.open != Some(Panel::Home) || c.is_control() {
            return;
        }
        if self.planner.page == MONTH {
            self.diary_type(c);
        } else if self.planner.page == TODO {
            self.planner.field.insert(&c.to_string());
            self.touch();
        } else if self.planner.page == TIMER && c.is_ascii_digit() && !self.planner.stop && self.planner.timer.is_none() && self.planner.typed.len() < 3 {
            if self.planner.typed.is_empty() {
                self.planner.untyped = self.planner.set;
            }
            self.planner.typed.push(c);
            let m: u32 = self.planner.typed.parse().unwrap_or(0);
            if m == 0 {
                self.planner.typed.clear();
            } else {
                self.planner.set = m * 60;
            }
            self.touch();
        }
    }
    pub fn planner_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        if k == VK_TAB {
            return self.turn_page((self.planner.page + if shift { 2 } else { 1 }) % 3);
        }
        match self.planner.page {
            MONTH => self.diary_key(k, ctrl, shift),
            TODO => {
                match k {
                    VK_RETURN => return self.planner_act(&Id::NewTask),
                    VK_UP => return self.planner_wheel(0.5, 0),
                    VK_DOWN => return self.planner_wheel(-0.5, 0),
                    _ => _ = self.planner.field.key(k.0, ctrl, shift, Take::Line, &mut clip::Shared),
                }
                self.touch();
            }
            _ => match k {
                VK_RETURN | VK_SPACE => self.primary(),
                VK_UP => self.nudge(1),
                VK_DOWN => self.nudge(-1),
                VK_LEFT => self.planner_act(&Id::Counting(false)),
                VK_RIGHT => self.planner_act(&Id::Counting(true)),
                VK_BACK => {
                    if self.planner.typed.pop().is_some() {
                        self.planner.set = self.planner.typed.parse::<u32>().map_or(self.planner.untyped, |m| m.max(1) * 60);
                        self.touch();
                    }
                }
                _ => {}
            },
        }
    }

    /// The button went down on a line of the list.
    pub fn planner_press(&mut self, key: u32, y: f32, row: Rect) {
        self.planner.grab = Some(Grab { key, from: y, hold: y - row.y, pulled: false, next: Instant::now() });
    }
    /// The button is held on a line: once it has gone far enough it comes along, and the others make room.
    pub fn planner_drag(&mut self, y: f32) {
        let (now, top, past) = (Instant::now(), self.planner.top, self.planner.past(y));
        let Some(g) = &mut self.planner.grab else { return };
        g.pulled |= (y - g.from).abs() > PULL;
        if !g.pulled {
            return;
        }
        let (key, hold) = (g.key, g.hold);
        // Past the edge of the list it goes on, as fast for a hand that stands as for one that moves.
        if past != 0.0 && g.next <= now {
            g.next = now + PASSING;
            let to = (self.planner.scroll.goal + past * ROW).clamp(0.0, self.planner.most_scroll());
            self.planner.scroll.go(to);
        }
        // It stays in sight, however far the hand goes.
        let at = (y - hold - top).clamp(0.0, (self.planner.view - ROW).max(0.0)) + self.planner.scroll.x;
        let at = at.min((self.planner.list.tasks.len() as f32 - 1.0) * ROW).max(0.0);
        if self.planner.list.move_to(key, (at / ROW).round() as usize) {
            self.save_list_soon();
        }
        self.planner.reflow();
        if let Some(s) = self.planner.rows.get_mut(&key) {
            s.set(at);
        }
        self.touch();
    }
    /// The button came up. Says whether that was the end of a pull, and so no click.
    pub fn planner_drop(&mut self) -> bool {
        let pulled = self.planner.grab.take().is_some_and(|g| g.pulled);
        if pulled {
            self.planner.reflow();
            self.touch();
        }
        pulled
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn when_the_file_is_asked_for() {
        // kept, asking, loaded, waiting, settled
        let table = [
            (false, false, false, false, true, Want::Nothing),
            (true, false, false, false, true, Want::Read),
            // Added before it was first read: read first all the same.
            (true, false, false, true, true, Want::Read),
            (true, false, false, true, false, Want::Read),
            (true, true, false, false, true, Want::Nothing),
            (true, false, true, false, true, Want::Read),
            (true, false, true, true, true, Want::Nothing),
            (true, false, true, false, false, Want::Later),
        ];
        for (kept, asking, loaded, waiting, settled, want) in table {
            assert_eq!(wanted(kept, asking, loaded, waiting, || settled), want, "{kept} {asking} {loaded} {waiting} {settled}");
        }
    }
    #[test]
    fn a_file_that_has_not_been_read_is_never_written_over() {
        // kept, loaded, unread, waiting, settled
        let table = [
            (true, false, false, true, true, false),
            (true, false, true, true, false, false),
            (true, true, true, true, false, false),
            (false, true, false, true, false, false),
            (true, true, false, false, true, false),
            (true, true, false, true, true, true),
            (true, true, false, false, false, true),
        ];
        for (kept, loaded, unread, waiting, settled, want) in table {
            assert_eq!(write_at_close(kept, loaded, unread, waiting, || settled), want, "{kept} {loaded} {unread} {waiting} {settled}");
        }
        assert!(may_write(true, true) && !may_write(true, false) && !may_write(false, true));
    }
    #[test]
    fn after_a_reading_that_failed_what_is_new_here_goes_to_the_file() {
        let here = |s: &'static str| move || s.to_string();
        // Nothing read yet and nothing here: nothing to say. With a new task there is.
        assert_eq!(what_was_read(None, false, "", here("")), Read::Failed { say: false });
        assert_eq!(what_was_read(None, false, "", here("new")), Read::Failed { say: true });
        assert_eq!(what_was_read(None, true, "a", here("a new")), Read::Failed { say: true });
        // Then it can be read again: unchanged, edited, or for the first time.
        assert_eq!(what_was_read(Some("a"), true, "a", here("a new")), Read::Known { write_back: true });
        assert_eq!(what_was_read(Some("a"), true, "a", here("a")), Read::Known { write_back: false });
        assert_eq!(what_was_read(Some("by hand"), true, "a", here("a new")), Read::New);
        assert_eq!(what_was_read(Some(""), false, "", here("new")), Read::New);
    }
    #[test]
    fn each_head_counts_its_own_words_and_one_that_begins_anew_is_heard_from_nothing() {
        let (mut mine, mut theirs) = (Words::default(), Words::default());
        assert_eq!((mine.said(), theirs.heard(2)), (0, 0));
        let (one, two) = (mine.next(2), mine.next(2));
        assert_eq!((one, two, mine.said()), (Word(2, 1), Word(2, 2), 2));
        theirs.hear(one);
        theirs.hear(two);
        theirs.hear(Word(3, 7));
        assert_eq!((theirs.heard(2), theirs.heard(3), theirs.heard(4)), (2, 7, 0));
        // The screen is gone and comes back: its words begin at one again, and those of others stay.
        theirs.anew(2);
        assert_eq!((theirs.heard(2), theirs.heard(3)), (0, 7));
    }
}
