//! The calendar of the home panel: what is chosen in it, one's own events and their file, calendars of others, reminders, and
//! what the pill says of the next event. What an event is and how it is typed are in `base`, how it looks in `view`.
//!
//! Nothing here runs on its own. The files are read when the calendar is looked at, once after the start and before a
//! reminder is said; the program is woken for the next reminder, at one time, and not to see whether there is one. What was
//! read from calendars of others is let go when things come to rest.
use crate::base::agenda::{self, Book, Happening};
use crate::base::date::{clock, Date};
use crate::base::field::{Did, Field, Take};
use crate::base::ical::{self, Calendar};
use crate::base::phrase::{self, Phrase, When};
use crate::motion::Spring;
use crate::os::feeds::{self, Source};
use crate::os::toast::{self, Toast};
use crate::os::zones::{self, Choice, Zones};
use crate::os::{self, clip};
use crate::planner::MONTH;
use crate::prefs::{Dated, FirstDay, MonthSize};
use crate::shell::{Id, Page, Panel, Shell, HOME_H, HOME_W};
use crate::sys::{self, Ask, Msg, Word};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The source of a reminder's notification; the day it is about follows.
pub const REMIND: &str = "suave:remind:";
pub const ADDED: &str = "suave:calendar";
/// A line of what a day holds.
pub const ROW: f32 = 30.0;
/// The box of the calendar and of the pages beside it: compact and large, width and height.
const SIZES: [(f32, f32); 2] = [(224.0, 228.0), (280.0, 300.0)];
/// Room under the clock for the one of another zone.
const ZONE: f32 = 20.0;
/// Further than this, a press on an event pulls it.
const PULL: f32 = 6.0;
const WRITE_AFTER: Duration = Duration::from_millis(600);
/// How long a reminder hangs, how much later "Later" is, and how far back one that was missed still counts.
const HANGS: Duration = Duration::from_secs(30);
const LATER: i64 = 600;
const MISSED: i64 = 7 * 86_400;
/// A calendar at an address is asked for at most this often, in seconds.
pub const FETCH_EVERY: i64 = 3600;
/// When it was fetched, or that was tried, if it is not long ago. A time that lies ahead is from a clock that was wrong, and says nothing.
fn lately(now: i64, f: &Feed) -> Option<i64> {
    [f.fetched, f.tried].into_iter().filter(|t| (0..FETCH_EVERY).contains(&(now - t))).max()
}
pub const MOST_FEEDS: usize = 8;
/// How many colours there are for calendars of others.
pub const COLOURS: u8 = 5;
/// Ids of our own notifications in the list, from here down.
const OWN_IDS: u32 = u32::MAX;

/// Where calendars are listed.
fn list_file() -> PathBuf {
    os::home().join("calendars.txt")
}
fn marker_file() -> PathBuf {
    os::home().join("reminded")
}
/// Named by a number made of the address, so that no name says anything.
fn cache_file(source: &Source) -> PathBuf {
    let n = source.kept().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    os::home().join(format!("calendar-{n:016x}.ics"))
}
fn epoch() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// A calendar of somebody else.
#[derive(Clone, Debug)]
pub struct Feed {
    pub source: Source,
    /// What the calendar calls itself, once it has been read.
    pub name: String,
    pub colour: u8,
    pub hidden: bool,
    pub cal: Option<Arc<Calendar>>,
    /// Why the last asking for it failed. The last copy stays.
    pub failed: Option<&'static str>,
    /// When the copy at hand was fetched, in seconds since 1970; 0: there is none.
    pub fetched: i64,
    /// When it was last asked for.
    tried: i64,
    pub fetching: bool,
}
impl Feed {
    fn new(source: Source, colour: u8, hidden: bool, name: String) -> Feed {
        Feed { source, name, colour, hidden, cal: None, failed: None, fetched: 0, tried: 0, fetching: false }
    }
    pub fn called(&self) -> String {
        if self.name.is_empty() {
            self.source.shown()
        } else {
            self.name.clone()
        }
    }
}
/// The list of calendars and its file: "colour, shown or hidden, name, where from", with tabs between. The other lines, which
/// somebody may have written there, are handed back to be written again as they were.
fn read_feeds(text: &str) -> (Vec<Feed>, Vec<String>) {
    let (mut all, mut others): (Vec<Feed>, Vec<String>) = (vec![], vec![]);
    for line in text.trim_start_matches('\u{feff}').lines() {
        let mut part = line.splitn(4, '\t');
        let feed = match (part.next(), part.next(), part.next(), part.next()) {
            (Some(colour), Some(seen), Some(name), Some(source)) => {
                Source::read(source).ok().map(|s| Feed::new(s, colour.parse().unwrap_or(1).clamp(1, COLOURS), seen == "hidden", name.to_string()))
            }
            _ => None,
        };
        match feed {
            Some(f) if all.len() < MOST_FEEDS && !all.iter().any(|a| a.source == f.source) => all.push(f),
            _ => others.push(line.to_string()),
        }
    }
    (all, others)
}
fn written_feeds(feeds: &[Feed], others: &[String]) -> String {
    let feeds = feeds.iter().map(|f| format!("{}\t{}\t{}\t{}", f.colour, if f.hidden { "hidden" } else { "shown" }, f.name.replace(['\t', '\n', '\r'], " "), f.source.kept()));
    // A line that was not taken because its calendar is there already, or because there are too many, goes behind those that
    // were: written before them it would be taken in their place the next time, with its own name, colour and whether it is seen.
    let (spare, first): (Vec<&String>, Vec<&String>) = others.iter().partition(|l| !read_feeds(l).0.is_empty());
    first.into_iter().cloned().chain(feeds).chain(spare.into_iter().cloned()).map(|line| line + "\n").collect()
}

/// What was found on the disk.
pub struct Found {
    /// The text of agenda.txt; nothing if it cannot be read.
    book: Option<String>,
    /// And what it said the last time before.
    base: String,
    feeds: Option<String>,
    /// `sys::calendars_stamp` when the list was read.
    stamp: Option<u32>,
    /// For each calendar of the list, in its order: what it says, when it was fetched, and what was wrong.
    copies: Vec<Copied>,
    told: Option<i64>,
    /// Is Windows to be quiet just now?
    quiet: bool,
    /// Asked so that a reminder can be said.
    due: bool,
}
/// On a thread of its own. `ask`: whether Windows wants quiet, too.
fn gather(due: bool, ask: bool) -> Found {
    let stamp = sys::calendars_stamp();
    let (book, base) = sys::read_agenda();
    let feeds = sys::read_text(&list_file(), sys::AGENDA_MOST);
    let copies: Vec<_> = read_feeds(feeds.as_deref().unwrap_or_default())
        .0
        .into_iter()
        .filter(|f| !far(&f.source))
        .map(|f| {
            let file = match &f.source {
                Source::Web(_) => cache_file(&f.source),
                Source::File(p) => PathBuf::from(p),
            };
            let (cal, when, wrong) = read_copy(&file);
            // A copy of an address that is not there yet is nothing to say anything about.
            let wrong = wrong.filter(|_| matches!(f.source, Source::File(_)) || when > 0);
            (f.source, cal, when, wrong)
        })
        .collect();
    let told = std::fs::read_to_string(marker_file()).ok().and_then(|t| t.trim().parse().ok());
    // Asking Windows takes a while and loads some of it: not where nothing could be due.
    let some = book.as_ref().is_none_or(|t| !t.is_empty()) || !copies.is_empty();
    Found { book, base, feeds, stamp, copies, told, quiet: ask && some && toast::quiet(), due }
}
/// Is it a file on another computer? One that is not there lets whoever asks wait for some twenty seconds, and nobody's own calendar is
/// to wait for that.
fn far(s: &Source) -> bool {
    matches!(s, Source::File(p) if os::apps::remote(p))
}
pub type Copied = (Source, Option<Arc<Calendar>>, i64, Option<&'static str>);
/// Does this one begin on that day?
fn begins(e: &agenda::Entry, day: Date) -> bool {
    e.occurrences(day, day).iter().any(|o| o.0 == day)
}
/// The calendar in a file, and when the file was written.
fn read_copy(file: &std::path::Path) -> (Option<Arc<Calendar>>, i64, Option<&'static str>) {
    let Ok(meta) = std::fs::metadata(file) else { return (None, 0, Some("Cannot be read")) };
    let when = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    if meta.len() > feeds::MOST {
        return (None, when, Some("Too large"));
    }
    match std::fs::read(file) {
        Ok(bytes) => match ical::parse(&bytes) {
            Some(c) => (Some(Arc::new(c)), when, None),
            None => (None, when, Some(feeds::NOT_ONE)),
        },
        Err(_) => (None, when, Some("Cannot be read")),
    }
}
/// What came of asking an address for its calendar.
pub struct Fetched {
    pub(crate) source: Source,
    pub(crate) got: Result<Arc<Calendar>, &'static str>,
}
/// On the disk before it takes the place of the copy there was.
fn write_whole(file: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(file)?;
    f.write_all(bytes)?;
    f.sync_all()
}
fn fetch(source: Source) -> Fetched {
    let got = feeds::fetch(source.kept()).and_then(|bytes| {
        let cal = ical::parse(&bytes).ok_or(feeds::NOT_ONE)?;
        let file = cache_file(&source);
        let new = file.with_extension("new");
        let _ = std::fs::create_dir_all(os::home()).and_then(|_| write_whole(&new, &bytes)).and_then(|_| std::fs::rename(&new, &file));
        Ok(Arc::new(cal))
    });
    Fetched { source, got }
}

/// A line of what a day holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Event(Happening),
    Task { key: u32, text: String, done: bool },
}

/// An event in the hand.
pub struct Grab {
    pub key: u32,
    /// The day it was taken from, and the one it begins on: from the night before it may be on both.
    day: Date,
    start: Date,
    pub title: String,
    from: (f32, f32),
    pub pulled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typing {
    Address,
    Zone,
    /// A town, on the page of the weather.
    Town,
}

/// How everything stands, for the heads of other screens.
#[derive(Clone)]
pub struct Told {
    book: String,
    feeds: String,
    copies: Vec<Copied>,
    until: i64,
    /// agenda.txt, and the list of calendars, could not be read.
    unread: (bool, bool),
}
pub struct Diary {
    /// Its files are read and written. Not on a tour, which brings its own.
    pub kept: bool,
    pub book: Book,
    /// How often in a row it could not be written.
    tries: u32,
    pub loaded: bool,
    /// What was said between the heads about all of this.
    pub words: crate::planner::Words,
    /// What the one that leads has said last, for another head: it is to that one what the file is to the other.
    known: String,
    /// agenda.txt, or the list of calendars, could not be read just now: then it is not written over.
    pub unread: bool,
    list_unread: bool,
    /// It has been read, and only then is it written.
    list_loaded: bool,
    asking: bool,
    save_at: Option<Instant>,
    pub feeds: Vec<Feed>,
    /// The lines of their list that are none.
    others_listed: Vec<String>,
    /// Counts up with whatever changes what the days hold.
    version: u32,
    pub zones: Zones,

    /// The day that was chosen, and the other end of a span that was pulled.
    pub chosen: Option<Date>,
    pub other: Option<Date>,
    /// 0 days, 1 the months of a year, 2 the years.
    pub level: u8,
    pub zoom: Spring,
    /// The month the days were last seen of, for the way out to the months.
    pub side: Spring,
    /// Where the light on the chosen day is: column and row.
    pub mark: [Spring; 2],
    pub marked: bool,
    pub field: Field,
    pub editing: Option<u32>,
    /// Somebody wants to take away a repeated event and has to say how much of it.
    pub asked: Option<(u32, i64)>,
    /// What it was like before the last thing that can be undone, and what the button for that says.
    pub undo: Option<(Book, &'static str)>,
    pub scroll: Spring,
    /// How far what a day holds can be turned, as it was drawn last.
    pub most: f32,
    pub grab: Option<Grab>,
    /// A span is being pulled.
    pub pulling: bool,
    /// The field asks for the name of what is to be added for those days.
    pub naming: bool,
    dots: HashMap<i64, Rc<Vec<[u8; 3]>>>,
    lines: Option<(Date, Rc<Vec<Line>>)>,

    /// Reminders up to this moment have been seen to.
    pub told: i64,
    /// What the clock said the last time.
    clock: i64,
    /// When to see about the next one, in seconds as `os::now` counts.
    pub next_due: Option<i64>,
    pub later: Vec<(i64, Happening)>,
    /// The one whose banner can be put off.
    offered: Option<(String, Vec<Happening>)>,
    /// Our own notifications that wait in the list.
    pub unheard: Vec<Toast>,
    next_id: u32,
    /// What calendars of others hold around today.
    coming: Vec<Happening>,
    /// What the pill says, and about which day.
    pub near: Option<(String, Date)>,
    near_at: i64,

    pub typing: Option<Typing>,
    pub address: Field,
    pub zone: Field,
    pub choices: Vec<Choice>,
    /// What the settings say about the last thing that was done.
    pub said: Option<&'static str>,
}
impl Diary {
    pub fn new(kept: bool) -> Diary {
        Diary {
            kept,
            known: String::new(),
            words: Default::default(),
            book: Book::default(),
            tries: 0,
            loaded: false,
            unread: false,
            list_unread: false,
            list_loaded: false,
            asking: false,
            save_at: None,
            feeds: vec![],
            others_listed: vec![],
            version: 0,
            zones: Zones::default(),
            chosen: None,
            other: None,
            level: 0,
            zoom: Spring::unit(0.0, 16.0),
            side: Spring::unit(0.0, 20.0),
            mark: [Spring::unit(0.0, 30.0), Spring::unit(0.0, 30.0)],
            marked: false,
            field: Field::default(),
            editing: None,
            asked: None,
            undo: None,
            scroll: Spring::px(0.0, 24.0),
            most: 0.0,
            grab: None,
            pulling: false,
            naming: false,
            dots: HashMap::new(),
            lines: None,
            told: 0,
            clock: 0,
            next_due: None,
            later: vec![],
            offered: None,
            unheard: vec![],
            next_id: OWN_IDS,
            coming: vec![],
            near: None,
            near_at: -1,
            typing: None,
            address: Field::default(),
            zone: Field::default(),
            choices: vec![],
            said: None,
        }
    }
    pub fn springs(&self) -> [&Spring; 5] {
        [&self.zoom, &self.side, &self.mark[0], &self.mark[1], &self.scroll]
    }
    pub fn springs_mut(&mut self) -> [&mut Spring; 5] {
        let [a, b] = &mut self.mark;
        [&mut self.zoom, &mut self.side, a, b, &mut self.scroll]
    }
    /// What the days hold is no longer what it was.
    pub fn stale(&mut self) {
        self.version = self.version.wrapping_add(1);
        self.dots.clear();
        self.lines = None;
    }
    /// The span that is marked, the earlier day first.
    pub fn span(&self) -> Option<(Date, Date)> {
        let (a, b) = (self.chosen?, self.other?);
        (a != b).then(|| (a.min(b), a.max(b)))
    }
    /// One's own events from `from` to `to`.
    pub(crate) fn own(&self, from: Date, to: Date) -> Vec<Happening> {
        self.book.entries().flat_map(|e| e.occurrences(from, to).into_iter().map(move |(a, b)| Happening::of(e, a, b))).collect()
    }
    fn others(&mut self, from: Date, to: Date) -> Vec<Happening> {
        let mut out = vec![];
        for (n, f) in self.feeds.iter().enumerate() {
            if let Some(cal) = f.cal.as_ref().filter(|_| !f.hidden) {
                ical::happenings(cal, n + 1, from, to, &mut self.zones, &mut out);
            }
        }
        out
    }
    /// What reminders are about: one's own, and what was last seen of the others.
    fn reminding(&self, today: Date) -> Vec<Happening> {
        let mut all = self.own(today.plus(-7), today.plus(16));
        all.extend(self.coming.iter().cloned());
        all
    }
    pub fn colour_of(&self, h: &Happening) -> u8 {
        if h.calendar == 0 {
            0
        } else {
            self.feeds.get(h.calendar - 1).map_or(1, |f| f.colour)
        }
    }
}

impl Shell {
    // ---------------------------------------------------------------- sizes and habits

    /// The box of the calendar and of the pages beside it.
    pub fn page_box(&self) -> (f32, f32) {
        let of = |s: MonthSize| SIZES[s.at()];
        let (size, small) = (of(self.prefs.month_size), of(MonthSize::Compact));
        // Beside an upright bar there is less room for it. Where the large one does not fit it is the usual one.
        let wide = HOME_W + (size.0 - small.0) + (size.1 - small.1) + if self.bar_at.upright() { self.bar_goal() } else { 0.0 };
        if wide <= self.g.w {
            size
        } else {
            small
        }
    }
    /// How far the home panel is moved down for the clock of another zone.
    pub fn zone_room(&self) -> f32 {
        if self.prefs.zone.is_empty() {
            0.0
        } else {
            ZONE
        }
    }
    pub fn home_size(&self) -> (f32, f32) {
        let ((w, h), (small_w, small_h)) = (self.page_box(), SIZES[MonthSize::Compact.at()]);
        // The picture of the song is as wide as it is high.
        (HOME_W + (w - small_w) + (h - small_h), HOME_H + (h - small_h) + self.zone_room())
    }
    /// The day a week begins with, 0 for Monday.
    pub fn first_day(&self) -> usize {
        match self.prefs.first_day {
            FirstDay::Windows => {
                if self.monday {
                    0
                } else {
                    6
                }
            }
            FirstDay::Monday => 0,
            FirstDay::Sunday => 6,
            FirstDay::Saturday => 5,
        }
    }
    /// The time of the other zone, with the name it was chosen by, and how many days it is ahead.
    pub fn there(&mut self) -> Option<(String, String, i64)> {
        if self.prefs.zone.is_empty() {
            return None;
        }
        let here = self.now.div_euclid(60);
        let there = zones::there(&mut self.diary.zones, &self.prefs.zone, here)?;
        let ahead = there.div_euclid(1440) - here.div_euclid(1440);
        Some((self.prefs.zone_name.clone(), clock(there * 60, self.clock24), ahead))
    }

    // ---------------------------------------------------------------- reading and writing

    /// Read what is on the disk; `due`: so that a reminder can be said.
    pub fn diary_look(&mut self, due: bool) {
        if !self.leads() {
            // The files are read and written by one only.
            if self.diary.kept {
                self.sys.lead(Msg::Ask(Ask::Diary));
            }
            return;
        }
        if !self.diary.kept {
            if due {
                self.remind(false);
            }
            return;
        }
        // What waits to be written is newer than the file.
        if self.diary.asking || self.diary.loaded && self.diary.save_at.is_some() && !due {
            return;
        }
        // A list that could not be written is newer than its file, too.
        if self.diary.list_loaded && !sys::calendars_settled() {
            self.write_feeds();
        }
        self.diary.asking = true;
        // A tour rings for nobody, so it does not matter whether it should be quiet.
        let ask = due && !self.discreet;
        self.sys.later_message("calendar", move || Msg::Diary(Box::new(gather(due, ask))));
    }
    pub fn diary_read(&mut self, found: Found) {
        self.diary.asking = false;
        // Written since it was read: what was read is old.
        if found.book.is_some() && found.base != sys::agenda_disk() {
            return self.diary_look(found.due);
        }
        let d = &mut self.diary;
        match found.book {
            None => {
                d.unread = true;
                if d.book.written() != found.base && self.open.is_none() {
                    self.say("Calendar", ADDED, "Not written down", "The file agenda.txt cannot be read", 6);
                }
            }
            Some(text) => {
                d.unread = false;
                // Each try after one that did not work comes later than the one before.
                let soon = Instant::now() + WRITE_AFTER * (1 + d.tries * d.tries);
                if std::mem::replace(&mut d.loaded, true) && text == found.base {
                    if d.book.written() != text {
                        d.save_at = Some(soon);
                    }
                } else {
                    // What is on its way to the file does not know of this yet, so it is written once more in any case.
                    let more = d.book.take_over(&found.base, &text) || !sys::agenda_settled();
                    sys::agenda_is(&text);
                    // The keys are other ones now.
                    (d.grab, d.editing, d.asked, d.undo) = (None, None, None, None);
                    if more {
                        d.save_at = Some(soon);
                    }
                }
            }
        }
        let d = &mut self.diary;
        d.list_unread = found.feeds.is_none();
        // One that was read before the last change was written would undo it.
        let current = found.stamp.is_some() && found.stamp == sys::calendars_stamp();
        if let Some(text) = found.feeds.as_ref().filter(|_| current) {
            d.list_loaded = true;
            sys::calendars_are(text);
            let (mut feeds, others) = read_feeds(text);
            d.others_listed = others;
            for f in &mut feeds {
                if let Some(old) = d.feeds.iter().find(|o| o.source == f.source) {
                    (f.fetching, f.tried, f.failed, f.cal, f.fetched) = (old.fetching, old.tried, old.failed, old.cal.clone(), old.fetched);
                }
                if let Some((_, cal, when, wrong)) = found.copies.iter().find(|c| c.0 == f.source) {
                    if cal.is_some() {
                        (f.cal, f.fetched) = (cal.clone(), *when);
                    }
                    if matches!(f.source, Source::File(_)) || f.failed.is_none() {
                        f.failed = *wrong;
                    }
                    if f.name.is_empty() {
                        f.name = cal.as_ref().and_then(|c| c.name.clone()).unwrap_or_default();
                    }
                }
            }
            d.feeds = feeds;
            self.read_far();
        }
        let d = &mut self.diary;
        if d.told == 0 {
            // The first time there is nothing that was missed.
            d.told = found.told.unwrap_or(self.now);
        }
        d.stale();
        self.gather_coming();
        self.diary_fetch();
        if found.due {
            self.remind(found.quiet);
        } else {
            self.plan();
        }
        self.near_now(true);
        self.diary_share();
        // Read for a reminder or the pill, with nobody looking: what was read goes again at once.
        if self.open.is_none() {
            self.diary_rest();
        }
        self.settle();
        self.touch();
    }
    /// Those on other computers, each on a thread of its own.
    fn read_far(&mut self) {
        for f in self.diary.feeds.iter_mut().filter(|f| far(&f.source) && !f.fetching) {
            f.fetching = true;
            let source = f.source.clone();
            self.sys.later_message("calendar", move || {
                let Source::File(path) = &source else { unreachable!("only files are far") };
                let (cal, when, wrong) = read_copy(std::path::Path::new(path));
                Msg::Far(Box::new((source, cal, when, wrong)))
            });
        }
    }
    pub fn far_read(&mut self, (source, cal, when, wrong): Copied) {
        let Some(f) = self.diary.feeds.iter_mut().find(|f| f.source == source) else { return };
        (f.fetching, f.failed) = (false, wrong);
        if cal.is_some() {
            if f.name.is_empty() {
                f.name = cal.as_ref().and_then(|c| c.name.clone()).unwrap_or_default();
            }
            (f.cal, f.fetched) = (cal, when);
        }
        self.diary.stale();
        self.gather_coming();
        self.plan();
        self.near_now(true);
        self.diary_share();
        self.settle();
        self.touch();
    }
    /// What the others hold around today, kept for reminders and the pill also when the rest of them is let go.
    fn gather_coming(&mut self) {
        // Not while some of them have been let go: they would fall out of it.
        let gone = |f: &Feed| !f.hidden && f.cal.is_none() && f.fetched > 0;
        if self.diary.feeds.iter().any(|f| gone(f) && f.failed.is_none()) {
            return;
        }
        let today = self.today();
        let d = &mut self.diary;
        // One that could not be fetched just now has not changed: what was known of it stays.
        let keep: Vec<_> = d.coming.iter().filter(|h| h.calendar.checked_sub(1).and_then(|n| d.feeds.get(n)).is_some_and(gone)).cloned().collect();
        d.coming = d.others(today.plus(-7), today.plus(16));
        d.coming.extend(keep);
    }
    fn diary_save_soon(&mut self) {
        // The one that leads is told at once, before anything else can change there.
        let after = if self.leads() { WRITE_AFTER } else { Duration::ZERO };
        self.diary.save_at = Some(Instant::now() + after);
    }
    fn diary_write(&mut self) {
        if self.diary.unread {
            return self.diary_look(false);
        }
        if !self.leads() {
            let text = self.diary.book.written();
            let base = std::mem::replace(&mut self.diary.known, text.clone());
            let word = self.diary.words.next(self.sys.number());
            return self.sys.lead(Msg::Book(word, base, text));
        }
        if self.diary.kept && self.diary.loaded {
            if sys::agenda_settled() {
                self.diary.tries = 0;
            }
            self.sys.write_agenda(self.diary.book.written());
        }
    }
    /// The file is held by another program, or says something else than it did. It is read, what is new in it is taken over, and it is
    /// written again; after a few times that is said, and it waits for the next change or until somebody looks.
    pub fn diary_unwritten(&mut self) {
        const TRIES: u32 = 6;
        self.diary.tries += 1;
        if self.diary.tries < TRIES {
            return self.diary_look(false);
        }
        self.diary.tries = 0;
        self.say("Calendar", ADDED, "Not written down", "Another program holds the file agenda.txt", 6);
    }
    /// Before the end, at once, if something waits to be written.
    pub fn diary_close(&mut self) {
        if !self.leads() {
            if self.diary.loaded && self.diary.save_at.take().is_some() {
                self.diary_write();
            }
            return;
        }
        let d = &mut self.diary;
        if d.kept && d.loaded && (d.unread || d.save_at.is_some() || !sys::agenda_settled()) {
            // What somebody else has put into it meanwhile is not lost for that.
            let (text, base) = sys::read_agenda();
            // One that could not be read before may be free by now. If it is not, nothing is written over it.
            let free = text.is_some() || !d.unread;
            if let Some(text) = text.filter(|t| *t != base) {
                d.book.take_over(&base, &text);
                sys::agenda_is(&text);
            }
            if free {
                sys::write_agenda_now(&d.book.written());
            }
        }
        if d.kept && d.list_loaded && !d.list_unread && !sys::calendars_settled() {
            sys::write_calendars_now(&written_feeds(&d.feeds, &d.others_listed));
        }
    }
    fn write_feeds(&mut self) {
        if self.diary.kept && self.diary.list_loaded && !self.diary.list_unread {
            let text = written_feeds(&self.diary.feeds, &self.diary.others_listed);
            if !self.leads() {
                let word = self.diary.words.next(self.sys.number());
                return self.sys.lead(Msg::Feeds(word, text));
            }
            self.sys.write_calendars(text);
        }
    }
    /// How far reminders have been seen to is written down, so that after a sleep or a restart only the missed ones are said.
    fn keep_told(&mut self) {
        if self.diary.kept && self.leads() {
            let told = self.diary.told;
            os::spawn("reminded", move || {
                let _ = std::fs::create_dir_all(os::home()).and_then(|_| std::fs::write(marker_file(), told.to_string()));
            });
        }
    }
    /// One's own events have changed.
    fn diary_changed(&mut self) {
        self.diary.stale();
        // What is added after its time is not rung about.
        self.diary.told = self.diary.told.max(self.now);
        self.keep_told();
        self.diary_save_soon();
        self.plan();
        self.near_now(true);
        self.diary_share();
        self.touch();
    }

    // ---------------------------------------------------------------- the heads of other screens

    /// Tell the others how everything stands now.
    fn diary_share(&self) {
        let d = &self.diary;
        if self.leads() && d.kept && (d.loaded || d.unread) && self.sys.heads().many() {
            let copies = d.feeds.iter().map(|f| (f.source.clone(), f.cal.clone(), f.fetched, f.failed)).collect();
            let told =
                Told { book: d.book.written(), feeds: written_feeds(&d.feeds, &d.others_listed), copies, until: d.told, unread: (d.unread, d.list_unread || !d.list_loaded) };
            self.sys.heads().each(|n| Msg::Agenda(d.words.heard(n), Box::new(told.clone())));
        }
    }
    /// Another head wants to know.
    pub fn diary_asked(&mut self) {
        if self.diary.asking || self.diary.save_at.is_some() {
            // What there is, and the calendars of others with the next look, which is soon.
            self.diary_share();
            self.diary.next_due = Some(self.now + 1);
        } else {
            self.diary_look(false);
        }
    }
    /// The one that leads says how everything stands. What is new here, and has not been heard there yet, stays and is said again.
    pub fn diary_told(&mut self, t: Told) {
        let d = &mut self.diary;
        (d.unread, d.list_unread, d.list_loaded) = (t.unread.0, t.unread.1, !t.unread.1);
        if t.unread.0 {
            // What there is here is not to be taken for what stands in the file.
        } else if !std::mem::replace(&mut d.loaded, true) || t.book != d.known {
            let more = d.book.take_over(&d.known, &t.book);
            d.known = t.book;
            // The keys are other ones now.
            (d.grab, d.editing, d.asked, d.undo) = (None, None, None, None);
            if more {
                d.save_at = Some(Instant::now());
            }
        } else if d.book.written() != d.known {
            // Kept back while the file could not be read.
            d.save_at = Some(Instant::now());
        }
        let (mut feeds, others) = read_feeds(&t.feeds);
        d.others_listed = others;
        for f in &mut feeds {
            let old = d.feeds.iter().find(|o| o.source == f.source);
            if let Some((_, cal, when, wrong)) = t.copies.iter().find(|c| c.0 == f.source) {
                (f.cal, f.fetched, f.failed) = (cal.clone().or_else(|| old.and_then(|o| o.cal.clone())), *when, *wrong);
            }
        }
        d.feeds = feeds;
        d.told = d.told.max(t.until);
        d.stale();
        self.gather_coming();
        self.near_now(true);
        if self.open.is_none() {
            self.diary_rest();
        }
        self.settle();
        self.touch();
    }
    /// Another head has changed one's own events, starting from `base`.
    pub fn diary_given(&mut self, word: Word, base: &str, text: &str) {
        self.diary.words.hear(word);
        self.diary.book.take_over(base, text);
        self.diary_changed();
    }
    /// Another head has changed the list of calendars.
    pub fn feeds_given(&mut self, word: Word, text: &str) {
        self.diary.words.hear(word);
        let (mut feeds, others) = read_feeds(text);
        let d = &mut self.diary;
        let mut file = false;
        for f in &mut feeds {
            match d.feeds.iter().find(|o| o.source == f.source) {
                Some(old) => (f.fetching, f.tried, f.failed, f.cal, f.fetched) = (old.fetching, old.tried, old.failed, old.cal.clone(), old.fetched),
                None => file |= matches!(f.source, Source::File(_)),
            }
        }
        let shows = |all: &[Feed], s: &Source| all.iter().any(|f| f.source == *s && !f.hidden);
        if feeds.iter().any(|f| !f.hidden && !shows(&d.feeds, &f.source)) {
            // What it held before it was added is not told as missed.
            d.told = d.told.max(self.now);
            self.keep_told();
        }
        (self.diary.feeds, self.diary.others_listed) = (feeds, others);
        self.feeds_changed();
        if file || self.diary.feeds.iter().any(|f| !f.hidden && f.cal.is_none()) {
            // Once the list is on the disk. What the others hold may have been let go, and is needed for the reminders.
            self.diary.next_due = Some(self.now + 1);
        }
        self.diary_fetch();
    }

    // ---------------------------------------------------------------- calendars of others

    /// Ask the addresses whose copies are old. Only while the computer is awake and somebody is there.
    pub(crate) fn diary_fetch(&mut self) {
        if self.discreet || self.unseen() || !self.leads() {
            return;
        }
        let now = epoch();
        for k in 0..self.diary.feeds.len() {
            let f = &mut self.diary.feeds[k];
            if f.hidden || f.fetching || !matches!(f.source, Source::Web(_)) || lately(now, f).is_some() {
                continue;
            }
            (f.fetching, f.tried) = (true, now);
            let source = f.source.clone();
            self.sys.later_message("fetch", move || Msg::Fetched(Box::new(fetch(source))));
        }
    }
    pub fn diary_fetched(&mut self, got: Fetched) {
        let Some(f) = self.diary.feeds.iter_mut().find(|f| f.source == got.source) else {
            // Taken away in the meantime.
            let file = cache_file(&got.source);
            os::spawn("calendar", move || drop(std::fs::remove_file(file)));
            return;
        };
        f.fetching = false;
        match got.got {
            Ok(cal) => {
                (f.failed, f.fetched) = (None, epoch());
                let named = cal.name.clone().filter(|_| f.name.is_empty());
                f.cal = Some(cal);
                if let Some(n) = named {
                    f.name = n;
                    self.write_feeds();
                }
            }
            Err(why) => f.failed = Some(why),
        }
        self.diary.stale();
        if self.diary.feeds.iter().any(|f| !f.hidden && f.cal.is_none() && f.fetched > 0 && f.failed.is_none()) {
            // The others had been let go: all of them are read again.
            self.diary_look(false);
        }
        self.gather_coming();
        self.plan();
        self.near_now(true);
        self.diary_share();
        if self.open.is_none() {
            self.diary_rest();
        }
        self.settle();
        self.touch();
    }
    /// One more calendar, from what was typed or chosen.
    pub fn add_feed(&mut self, typed: &str) {
        let source = match Source::read(typed) {
            Ok(s) => s,
            Err(why) => return self.diary.said = Some(why),
        };
        if self.diary.feeds.iter().any(|f| f.source == source) {
            return self.diary.said = Some("That calendar is there already");
        }
        if self.diary.list_unread {
            return self.diary.said = Some("calendars.txt cannot be read");
        }
        // Added before the list was read, it would be written down alone.
        if self.diary.kept && !self.diary.list_loaded {
            self.diary_look(false);
            return self.diary.said = Some("Still reading the list: once more, please");
        }
        if self.diary.feeds.len() >= MOST_FEEDS {
            return self.diary.said = Some("No room for more calendars");
        }
        let colour = (1..=COLOURS).find(|c| !self.diary.feeds.iter().any(|f| f.colour == *c)).unwrap_or(1);
        let file = matches!(source, Source::File(_));
        self.diary.feeds.push(Feed::new(source, colour, false, String::new()));
        self.diary.address = Field::default();
        self.diary.typing = None;
        self.diary.said = Some("Added");
        // What it held before it was added is not told as missed.
        self.diary.told = self.diary.told.max(self.now);
        self.keep_told();
        self.write_feeds();
        self.diary_share();
        self.diary.stale();
        if file {
            // Once the list is on the disk.
            self.diary.next_due = Some(self.now + 1);
        } else {
            self.diary_fetch();
        }
        self.settle();
        self.touch();
    }
    fn remove_feed(&mut self, k: usize) {
        if k >= self.diary.feeds.len() {
            return;
        }
        let f = self.diary.feeds.remove(k);
        if self.diary.kept && matches!(f.source, Source::Web(_)) {
            let file = cache_file(&f.source);
            os::spawn("calendar", move || drop(std::fs::remove_file(file)));
        }
        self.diary.said = None;
        self.feeds_changed();
    }
    fn feeds_changed(&mut self) {
        self.write_feeds();
        self.diary_share();
        self.diary.stale();
        // The numbers of those behind it have moved.
        self.diary.coming.clear();
        self.gather_coming();
        self.plan();
        self.near_now(true);
        self.settle();
        self.touch();
    }

    // ---------------------------------------------------------------- reminders

    /// When to be woken for this next.
    pub fn plan(&mut self) {
        if !self.leads() {
            // One reminds, and that is enough.
            self.diary.next_due = None;
            return;
        }
        let (today, usual) = (self.today(), self.prefs.reminders.minutes());
        let d = &mut self.diary;
        if d.book.len() == 0 && d.feeds.is_empty() && d.later.is_empty() {
            d.next_due = None;
            return;
        }
        let all = d.reminding(today);
        // The day turns, and what lies ahead is looked at anew.
        let mut next = today.plus(1).number() * 86_400;
        // Not one that is too old to be said: it would be asked about for ever.
        if let Some(at) = agenda::next_due(&all, usual, d.told.max(self.now - MISSED)) {
            next = next.min(at);
        }
        if let Some(at) = d.later.iter().map(|l| l.0).min() {
            next = next.min(at);
        }
        // Calendars at addresses are asked again only for as long as something needs them.
        if (usual.is_some() || self.prefs.next_event) && !self.discreet {
            let now = epoch();
            for f in d.feeds.iter().filter(|f| !f.hidden && !f.fetching && matches!(f.source, Source::Web(_))) {
                next = next.min(self.now + lately(now, f).map_or(60, |t| (FETCH_EVERY - (now - t)).max(60)));
            }
        }
        d.next_due = Some(next);
    }
    /// For the tour: as if something had become due, with Windows quiet or not.
    #[cfg(feature = "tour")]
    pub fn remind_now(&mut self, quiet: bool) {
        self.remind(quiet);
    }
    /// Say what has become due since the last time.
    fn remind(&mut self, quiet: bool) {
        if !self.leads() {
            return;
        }
        let (today, usual, now) = (self.today(), self.prefs.reminders.minutes(), self.now);
        if self.unseen() {
            // Said when somebody is there again.
            return self.plan();
        }
        // A clock that was set back by hours must not make it wait for hours.
        if self.diary.told > now + 7200 {
            self.diary.told = now;
        }
        let all = self.diary.reminding(today);
        let mut due: Vec<(i64, Happening)> = agenda::due(&all, usual, self.diary.told.max(now - MISSED), now).into_iter().map(|(at, h)| (at, h.clone())).collect();
        // Put off and then taken away is not said again.
        let book = &self.diary.book;
        self.diary.later.retain(|l| l.1.calendar != 0 || book.entries().any(|e| e.title == l.1.title));
        due.extend(self.diary.later.iter().filter(|l| l.0 <= now).cloned());
        self.diary.later.retain(|l| l.0 > now);
        // Everything up to now has been seen to; that is written down when something was said.
        self.diary.told = now.max(self.diary.told);
        if !due.is_empty() {
            self.keep_told();
            // Suave's own switches count as well: nothing hangs from the bar while they are off.
            let quiet = quiet || self.prefs.quiet || !self.prefs.banners || self.hidden_or_unseen();
            self.say_reminders(due, quiet);
        }
        self.plan();
    }
    /// What is said under an event's name when it is reminded of.
    fn about(&self, h: &Happening) -> String {
        let today = self.today();
        let day = match h.date.number() - today.number() {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            _ => agenda::long_day(h.date, today),
        };
        let Some((from, _)) = h.time else { return format!("{day}, all day") };
        let at = clock(i64::from(from) * 60, self.clock24);
        let left = (h.begins() - self.now + 59).div_euclid(60);
        match left {
            1..60 => format!("In {left} min, at {at}"),
            _ if h.date == today => format!("At {at}"),
            _ => format!("{day} at {at}"),
        }
    }
    fn own_toast(&mut self, title: String, body: String, day: Date) -> Toast {
        self.diary.next_id = self.diary.next_id.wrapping_sub(1).max(OWN_IDS / 2);
        Toast { id: self.diary.next_id, app: "Calendar".into(), source: format!("{REMIND}{}", day.number()), title, body, icon: None, at: self.now }
    }
    fn say_reminders(&mut self, due: Vec<(i64, Happening)>, quiet: bool) {
        // What is on time can be put off; what was missed is told once. More than one are told together either way.
        let fresh = agenda::on_time(&due, self.now);
        let first = due[0].1.clone();
        if quiet {
            // Do not disturb: it waits in the list, without a banner and without a sound.
            for (_, h) in &due {
                let body = self.about(h);
                let t = self.own_toast(h.title.clone(), body, h.date);
                self.unheard(t);
            }
            return;
        }
        // It is in the list as well, for who was not looking just then.
        let toast = if fresh && due.len() == 1 {
            let body = self.about(&first);
            let t = self.own_toast(first.title.clone(), body, first.date);
            self.unheard(t.clone());
            t
        } else {
            let today = self.today();
            let one = |h: &Happening| {
                let day = if h.date == today { String::new() } else { format!("{} ", agenda::short_day(h.date, today)) };
                let at = h.time.map_or(String::new(), |t| format!(" {}", clock(i64::from(t.0) * 60, self.clock24)));
                format!("{}, {day}{}", h.title, at.trim_start()).trim_end_matches([',', ' ']).to_string()
            };
            let mut said: Vec<String> = due.iter().take(3).map(|d| one(&d.1)).collect();
            if due.len() > 3 {
                said.push(format!("and {} more", due.len() - 3));
            }
            let title = agenda::reminders_title(due.len(), fresh);
            let t = self.own_toast(title, said.join(" \u{b7} "), first.date);
            self.unheard(t.clone());
            t
        };
        if self.prefs.chime && !self.discreet {
            os::sound::ding();
        }
        self.diary.offered = fresh.then(|| (toast.title.clone(), due.into_iter().map(|d| d.1).collect()));
        self.whole.now = Some((toast, Instant::now() + HANGS));
        self.settle();
        self.touch();
    }
    fn unheard(&mut self, t: Toast) {
        self.diary.unheard.insert(0, t.clone());
        self.diary.unheard.truncate(12);
        self.whole.news.insert(0, t);
        self.whole.unseen += 1;
        self.share_news();
        self.settle();
        self.touch();
    }
    /// "Later" on a reminder: once more in ten minutes.
    pub fn remind_later(&mut self) {
        if let Some((_, all)) = self.diary.offered.take() {
            let at = self.now + LATER;
            self.diary.later.extend(all.into_iter().map(|h| (at, h)));
        }
        if let Some((t, _)) = self.whole.now.take() {
            self.put_away(&t);
        }
        self.plan();
        self.settle();
        self.touch();
    }
    /// Can the banner that hangs be put off?
    pub fn can_put_off(&self, t: &Toast) -> bool {
        t.source.starts_with(REMIND) && self.diary.offered.as_ref().is_some_and(|o| o.0 == t.title)
    }
    /// Time has passed.
    pub fn diary_tick(&mut self, now: Instant) {
        // The clock was put back, by more than the hour of every autumn: what is ahead again is to be said again.
        if self.diary.clock - self.now > 2 * 3600 && self.diary.told > self.now {
            self.diary.told = self.now;
            self.keep_told();
            self.plan();
        }
        self.diary.clock = self.now;
        if self.diary.save_at.is_some_and(|t| t <= now) {
            self.diary.save_at = self.diary.asking.then(|| now + WRITE_AFTER);
            if !self.diary.asking {
                self.diary_write();
            }
        }
        if self.diary.next_due.is_some_and(|t| t <= self.now) && !self.unseen() && !self.diary.asking {
            self.diary.next_due = None;
            self.diary_look(true);
        }
        if self.now.div_euclid(60) != self.diary.near_at {
            self.near_now(false);
        }
    }
    /// The moments at which something here is due.
    pub fn diary_due(&self, now: Instant) -> impl Iterator<Item = Instant> {
        let at = self.diary.next_due.filter(|_| !self.unseen() && !self.diary.asking).map(|t| now + Duration::from_secs(t.saturating_sub(self.now).clamp(0, 3600) as u64));
        [at, self.diary.save_at].into_iter().flatten()
    }
    /// What the pill says about something that begins soon. Looked at once a minute.
    pub fn near_now(&mut self, again: bool) {
        let minute = self.now.div_euclid(60);
        if !again && minute == self.diary.near_at {
            return;
        }
        self.diary.near_at = minute;
        let today = self.today();
        let near = if self.prefs.next_event {
            let mut all = self.diary.own(today, today.plus(1));
            all.extend(self.diary.coming.iter().cloned());
            agenda::soon(&all, self.now).map(|(i, text)| (text, all[i].date))
        } else {
            None
        };
        if near != self.diary.near {
            // Only the pill, while it keeps its width; if it does not, it says so itself when it is drawn.
            let same = near.is_some() && self.diary.near.is_some();
            self.diary.near = near;
            if same {
                self.repaint_pill();
            } else {
                self.touch();
            }
        }
    }
    /// Things have come to rest: what was read from calendars of others goes, and the zones.
    pub fn diary_rest(&mut self) {
        // The search has its own use for the zones while a city is asked about.
        let asked = self.open == Some(Panel::Start) && crate::base::verbs::city(&self.query.text).is_some();
        if self.open == Some(Panel::Home) || self.open == Some(Panel::Quick) && self.page == Page::Calendar || asked {
            return;
        }
        let d = &mut self.diary;
        // Without files there is nothing to read them from again.
        if d.kept {
            d.feeds.iter_mut().for_each(|f| f.cal = None);
        }
        // The one of the second clock stays known: looking it up again would be felt.
        d.zones.forget(&self.prefs.zone);
        d.choices = vec![];
        d.stale();
    }

    // ---------------------------------------------------------------- what the calendar shows

    fn tasks_on(&self, day: Date) -> impl Iterator<Item = (u32, &str, bool)> {
        self.planner.list.tasks.iter().filter_map(move |t| {
            let (y, m, d) = phrase::named_day(&t.text)?;
            (y.is_none_or(|y| y == day.y) && m == day.m && d == day.d).then_some((t.key, t.text.as_str(), t.done))
        })
    }
    /// The colours under each of the 42 days from `first`: at most three, one's own first. 0 for none, 1 one's own, then one
    /// more than the colour of a calendar, and 7 for a task.
    pub fn day_dots(&mut self, first: Date) -> Rc<Vec<[u8; 3]>> {
        if let Some(d) = self.diary.dots.get(&first.number()) {
            return d.clone();
        }
        let last = first.plus(41);
        let mut all = vec![[0u8; 3]; 42];
        let mut mark = |day: i64, colour: u8| {
            if let Some(dots) = usize::try_from(day).ok().and_then(|k| all.get_mut(k)) {
                if !dots.contains(&colour) {
                    if let Some(free) = dots.iter_mut().find(|d| **d == 0) {
                        *free = colour;
                    }
                }
            }
        };
        let mut found = self.diary.own(first, last);
        found.extend(self.diary.others(first, last));
        found.sort_by_key(|h| h.calendar);
        for h in &found {
            let colour = self.diary.colour_of(h) + 1;
            for n in h.date.number().max(first.number())..=h.last.number().min(last.number()) {
                mark(n - first.number(), colour);
            }
        }
        for k in 0..42 {
            if self.tasks_on(first.plus(k)).any(|t| !t.2) {
                mark(k, 7);
            }
        }
        let all = Rc::new(all);
        if self.diary.dots.len() > 8 {
            self.diary.dots.clear();
        }
        self.diary.dots.insert(first.number(), all.clone());
        all
    }
    /// What a day holds: whole days first, then by the time, then the tasks.
    pub fn lines(&mut self, day: Date) -> Rc<Vec<Line>> {
        if let Some((d, l)) = &self.diary.lines {
            if *d == day {
                return l.clone();
            }
        }
        let mut found = self.diary.own(day, day);
        found.extend(self.diary.others(day, day));
        found.sort_by_key(|h| (h.time.map(|t| if h.date < day { 0 } else { t.0 + 1 }).unwrap_or(0), h.calendar));
        let mut lines: Vec<Line> = found.into_iter().map(Line::Event).collect();
        lines.extend(self.tasks_on(day).map(|(key, text, done)| Line::Task { key, text: text.into(), done }));
        let lines = Rc::new(lines);
        self.diary.lines = Some((day, lines.clone()));
        lines
    }
    /// The day that what is typed counts from, and what it is read against.
    fn when(&self) -> When {
        let edited = self.diary.editing.and_then(|k| self.diary.book.get(k)).map(|e| e.date);
        let today = self.today();
        let base = edited.or(self.diary.chosen).unwrap_or(today);
        When { base, today, now: (self.now.rem_euclid(86_400) / 60) as u16, month_first: self.month_first }
    }
    /// The same from today, for what is typed outside the calendar.
    pub fn when_today(&self) -> When {
        let today = self.today();
        When { base: today, today, now: (self.now.rem_euclid(86_400) / 60) as u16, month_first: self.month_first }
    }
    /// What has been understood of what is typed. A marked span stands for the days of a line that names none.
    pub fn understood(&self) -> Phrase {
        let mut p = phrase::read(&self.diary.field.text, &self.when());
        if let Some((a, b)) = self.diary.span().filter(|_| self.diary.editing.is_none()) {
            let when = self.when();
            if p.date == when.base && p.last == p.date {
                (p.date, p.last) = (a, b);
            }
        }
        p
    }
    /// The same in words.
    pub fn understood_words(&self) -> String {
        let p = self.understood();
        if p.title.is_empty() {
            return "Give it a name".into();
        }
        phrase::said(&p, self.today(), self.clock24, self.prefs.reminders.minutes())
    }
    /// The month the calendar shows, as its first day.
    pub fn shown_month(&self) -> Date {
        self.today().first_of(self.month)
    }
    fn months_to(&self, day: Date) -> i32 {
        let t = self.today();
        (day.y - t.y) * 12 + i32::from(day.m) - i32::from(t.m)
    }

    // ---------------------------------------------------------------- what is done in it

    /// The panel has opened or closed.
    pub fn diary_turn(&mut self, open: bool) {
        let d = &mut self.diary;
        (d.chosen, d.other, d.editing, d.asked, d.undo, d.grab, d.pulling, d.marked, d.naming) = (None, None, None, None, None, None, false, false, false);
        d.field = Field::default();
        d.scroll.set(0.0);
        if open {
            (d.level, d.marked) = (0, false);
            d.zoom.set(0.0);
            d.side.set(0.0);
            d.stale();
            self.diary_look(false);
            self.diary_fetch();
        }
    }
    /// Is the calendar the page that is up?
    pub fn on_calendar(&self) -> bool {
        self.open == Some(Panel::Home) && self.planner.page == MONTH
    }
    /// Choose a day, and turn to its month if it is in another one.
    pub fn choose_day(&mut self, day: Date) {
        let by = self.months_to(day) - self.month;
        if by != 0 {
            self.turn_month(by);
            self.diary.marked = false;
        }
        if self.diary.chosen != Some(day) || self.diary.other.is_some() {
            (self.diary.asked, self.diary.editing) = (None, None);
            self.diary.scroll.set(0.0);
        }
        (self.diary.chosen, self.diary.other, self.diary.level, self.diary.naming) = (Some(day), None, 0, false);
        self.diary.zoom.go(0.0);
        self.settle();
        self.touch();
    }
    pub fn unchoose(&mut self) {
        (self.diary.chosen, self.diary.other, self.diary.editing, self.diary.asked, self.diary.marked, self.diary.naming) = (None, None, None, None, false, false);
        self.diary.field = Field::default();
        self.settle();
        self.touch();
    }
    /// Out to the months and years, or back in.
    pub fn zoom_to(&mut self, level: u8) {
        self.diary.level = level.min(2);
        self.diary.zoom.go(f32::from(self.diary.level));
        self.settle();
        self.touch();
    }
    /// The months that the grid of months and years stands for: how many a cell of it is.
    pub fn cell_month(&self, level: u8, k: usize) -> i32 {
        let shown = self.shown_month();
        let t = self.today();
        let (y, m) = match level {
            1 => (shown.y, k as i32 + 1),
            _ => (shown.y - shown.y.rem_euclid(12) + k as i32, i32::from(shown.m)),
        };
        (y - t.y) * 12 + m - i32::from(t.m)
    }
    fn pick_cell(&mut self, k: usize) {
        let level = self.diary.level;
        if level == 0 {
            return;
        }
        let to = self.cell_month(level, k);
        // There at once: the zoom shows where it comes from.
        (self.month, self.month_was) = (to, to);
        self.month_in.set(1.0);
        self.diary.marked = false;
        self.zoom_to(level - 1);
    }
    /// A click or the like on something of the calendar.
    pub fn diary_act(&mut self, id: &Id) {
        match id {
            Id::Day(n) => self.choose_day(Date::numbered(*n)),
            Id::MonthName => self.zoom_to((self.diary.level + 1) % 3),
            Id::Cell(k) => self.pick_cell(*k),
            Id::ToToday => {
                self.zoom_to(0);
                let by = -self.month;
                if by != 0 {
                    self.turn_month(by);
                    self.diary.marked = false;
                }
                if self.diary.chosen.is_some() {
                    self.choose_day(self.today());
                }
            }
            Id::DayClose => self.unchoose(),
            Id::Entry(k, _) => self.edit_entry(*k),
            Id::EntryOff(k, start) => self.remove_entry(*k, *start),
            Id::ThisDay(k, start) => self.leave_out(*k, Date::numbered(*start)),
            Id::AllDays(k) => {
                self.diary.asked = None;
                self.take_away(*k);
            }
            Id::KeepIt => self.diary.asked = None,
            Id::DayTask(k) => {
                if self.planner.list.toggle(*k) {
                    self.planner.ticked = Some(*k);
                    self.list_changed();
                    self.diary.stale();
                }
            }
            Id::EventField => self.add_typed(),
            Id::BringBack => {
                if let Some((book, _)) = self.diary.undo.take() {
                    self.diary.book = book;
                    self.diary_changed();
                }
            }
            Id::SpanAdd => {
                // The field takes it from here.
                self.diary.field = Field::default();
                (self.diary.editing, self.diary.naming) = (None, true);
            }
            Id::Link(n) => {
                let day = self.diary.chosen.unwrap_or_else(|| self.today());
                // Only ever a web address, and only on a click.
                if let Some(Line::Event(h)) = self.lines(day).get(*n) {
                    if let Some(link) = h.link.as_deref().and_then(ical::web).filter(|_| !self.discreet) {
                        crate::os::window::allow();
                        os::spawn("open", move || {
                            os::open(&link);
                        });
                    }
                }
            }
            Id::Later => self.remind_later(),
            Id::NearEvent => {
                if let Some((_, day)) = self.diary.near.clone() {
                    self.open_calendar(Some(day));
                }
            }
            Id::FeedShow(k) => {
                if let Some(f) = self.diary.feeds.get_mut(*k) {
                    f.hidden = !f.hidden;
                    self.diary.told = self.diary.told.max(self.now);
                    self.keep_told();
                    self.feeds_changed();
                    self.diary_fetch();
                }
            }
            Id::FeedColour(k) => {
                if let Some(f) = self.diary.feeds.get_mut(*k) {
                    f.colour = f.colour % COLOURS + 1;
                    self.feeds_changed();
                }
            }
            Id::FeedOff(k) => self.remove_feed(*k),
            Id::FeedField => {
                if self.diary.typing == Some(Typing::Address) && !self.diary.address.is_empty() {
                    let typed = self.diary.address.text.clone();
                    self.add_feed(&typed);
                } else {
                    self.diary.typing = Some(Typing::Address);
                }
            }
            Id::FeedFile => self.choose_file(),
            Id::ZoneField => self.diary.typing = Some(Typing::Zone),
            Id::ZonePick(n) => {
                if let Some((key, name)) = zones::matching(&self.diary.choices, &self.diary.zone.text, 6).into_iter().nth(*n) {
                    (self.prefs.zone, self.prefs.zone_name) = (key, name);
                    self.diary.zone = Field::default();
                    self.diary.typing = None;
                    self.kept_chosen();
                }
            }
            Id::ZoneOff => {
                self.prefs.zone.clear();
                self.prefs.zone_name.clear();
                self.kept_chosen();
            }
            _ => {}
        }
        self.settle();
        self.touch();
    }
    /// Open the calendar, on a day if one is meant.
    pub fn open_calendar(&mut self, day: Option<Date>) {
        if self.open != Some(Panel::Home) {
            self.planner.page = MONTH;
            self.show(Some(Panel::Home));
        }
        self.turn_page(MONTH);
        if let Some(d) = day {
            self.choose_day(d);
        }
    }
    /// What the search offers to add.
    pub fn event_words(&self, text: &str) -> String {
        let today = self.today();
        let p = phrase::read(text, &self.when_today());
        if p.title.is_empty() {
            return "Add an event: give it a name".into();
        }
        let day = match p.date.number() - today.number() {
            0 => "today".into(),
            1 => "tomorrow".into(),
            _ => agenda::short_day(p.date, today),
        };
        let at = p.time.map_or(String::new(), |t| format!(" at {}", clock(i64::from(t.0) * 60, self.clock24)));
        format!("Add an event: {}, {day}{at}", p.title)
    }
    /// From the search: added as it was typed there. Says what was understood, or nothing if it could not be added.
    pub fn add_event(&mut self, text: &str) -> Option<String> {
        self.diary_look(false);
        let p = phrase::read(text, &self.when());
        // Into a file that cannot be read nothing can be written: better said now than lost later.
        if self.diary.unread || p.title.is_empty() || self.diary.book.add(p.entry(None)).is_none() {
            return None;
        }
        let said = format!("{}, {}", p.title, phrase::said(&p, self.today(), self.clock24, self.prefs.reminders.minutes()));
        self.diary.undo = None;
        self.diary_changed();
        Some(said)
    }
    /// Add what was typed, or put it in the place of the one that is being changed.
    pub fn add_typed(&mut self) {
        if self.diary.field.is_empty() {
            return;
        }
        self.diary_look(false);
        let p = self.understood();
        // While the file cannot be read, what was typed stays where it is.
        if self.diary.unread || p.title.is_empty() {
            return;
        }
        let done = match self.diary.editing {
            Some(k) => {
                let old = self.diary.book.get(k).cloned();
                self.diary.undo = Some((self.diary.book.clone(), "Undo"));
                self.diary.book.replace(k, p.entry(old.as_ref()))
            }
            None => {
                self.diary.undo = None;
                self.diary.book.add(p.entry(None)).is_some()
            }
        };
        // What finds no room stays where it was typed.
        if done {
            self.diary.field = Field::default();
            (self.diary.editing, self.diary.asked, self.diary.naming) = (None, None, false);
            // So that it is seen, unless it is a day of those that are marked.
            if self.diary.span().is_none() && self.diary.chosen.is_some_and(|c| p.entry(None).occurrences(c, c).is_empty()) {
                self.choose_day(p.date);
            }
            self.diary_changed();
        }
    }
    /// Its line goes back into the field, as it would be typed.
    fn edit_entry(&mut self, key: u32) {
        if let Some(e) = self.diary.book.get(key) {
            self.diary.field = Field::new(&phrase::typed(e));
            (self.diary.editing, self.diary.asked) = (Some(key), None);
        }
    }
    /// The cross. One that comes again asks first how much of it.
    fn remove_entry(&mut self, key: u32, start: i64) {
        match self.diary.book.get(key) {
            Some(e) if e.repeat != agenda::Repeat::Never => self.diary.asked = Some((key, start)),
            Some(_) => self.take_away(key),
            None => {}
        }
    }
    fn take_away(&mut self, key: u32) {
        let was = self.diary.book.clone();
        if self.diary.book.remove(key) {
            self.diary.undo = Some((was, "Bring back"));
            self.forget(key);
            self.diary_changed();
        }
    }
    fn forget(&mut self, key: u32) {
        if self.diary.editing == Some(key) {
            self.diary.editing = None;
            self.diary.field = Field::default();
        }
    }
    /// Only this time of a repeated one.
    fn leave_out(&mut self, key: u32, start: Date) {
        self.diary.asked = None;
        let Some(e) = self.diary.book.get(key).cloned().filter(|e| begins(e, start)) else { return };
        self.diary.undo = Some((self.diary.book.clone(), "Bring back"));
        let mut new = e;
        new.not.push(start);
        self.diary.book.replace(key, new);
        self.forget(key);
        self.diary_changed();
    }
    /// An event has been pulled to another day. Of a repeated one only this time moves.
    fn move_entry(&mut self, key: u32, start: Date, from: Date, to: Date) {
        let by = to.number() - from.number();
        let Some(e) = self.diary.book.get(key).cloned().filter(|_| by != 0) else { return };
        let was = self.diary.book.clone();
        let moved = if e.repeat == agenda::Repeat::Never {
            let mut new = e;
            (new.date, new.last) = (new.date.plus(by), new.last.plus(by));
            self.diary.book.replace(key, new)
        } else {
            if !begins(&e, start) {
                return;
            }
            let mut one = e.clone();
            (one.repeat, one.until, one.date, one.last) = (agenda::Repeat::Never, None, start.plus(by), start.plus(by + e.long()));
            one.not.clear();
            let mut rest = e;
            rest.not.push(start);
            self.diary.book.add(one).is_some() && self.diary.book.replace(key, rest)
        };
        if moved {
            self.diary.undo = Some((was, "Undo"));
            self.forget(key);
            self.choose_day(to);
            self.diary_changed();
        }
    }

    // ---------------------------------------------------------------- the hand

    /// Somebody took the pointer away in the middle of a pull.
    pub fn diary_let_go(&mut self) {
        (self.diary.grab, self.diary.pulling) = (None, false);
    }
    pub fn day_press(&mut self) {
        self.diary.pulling = true;
        // With Shift the span reaches from the chosen day to this one.
        if !(crate::win::held(VK_SHIFT) && self.diary.chosen.is_some()) {
            self.diary.other = None;
        }
    }
    pub fn entry_press(&mut self, key: u32, start: i64) {
        let (Some(at), Some(day)) = (self.mouse, self.diary.chosen) else { return };
        let Some(title) = self.diary.book.get(key).map(|e| e.title.clone()) else { return };
        self.diary.grab = Some(Grab { key, day, start: Date::numbered(start), title, from: at, pulled: false });
    }
    /// The button is held. Says whether it is the calendar's.
    pub fn diary_drag(&mut self) -> bool {
        let under = self.spots.iter().rev().find(|s| self.mouse.is_some_and(|m| s.1.has(m.0, m.1))).map(|s| s.0.clone());
        if let (Some(g), Some((x, y))) = (&mut self.diary.grab, self.mouse) {
            g.pulled |= (x - g.from.0).hypot(y - g.from.1) > PULL;
            if g.pulled {
                self.hot = under;
                self.touch();
            }
            return true;
        }
        if !self.diary.pulling {
            return false;
        }
        if let (Some(Id::Day(n)), Some(Id::Day(from))) = (&under, &self.down) {
            let (from, to) = (Date::numbered(*from), Date::numbered(*n));
            let shift = crate::win::held(VK_SHIFT);
            let anchor = self.diary.chosen.filter(|_| shift || self.diary.other.is_some()).unwrap_or(from);
            if from != to || self.diary.other.is_some() {
                (self.diary.chosen, self.diary.other) = (Some(anchor), Some(to));
                (self.diary.editing, self.diary.asked) = (None, None);
                self.hot = under.clone();
                self.settle();
                self.touch();
            }
        }
        true
    }
    /// The button came up. Says whether that was the end of a pull, and so no click.
    pub fn diary_drop(&mut self) -> bool {
        let pulling = std::mem::take(&mut self.diary.pulling);
        if let Some(g) = self.diary.grab.take() {
            if g.pulled {
                let under = self.mouse.and_then(|m| self.spots.iter().rev().find(|s| s.1.has(m.0, m.1)).map(|s| s.0.clone()));
                if let Some(Id::Day(n)) = under {
                    self.move_entry(g.key, g.start, g.day, Date::numbered(n));
                }
                self.touch();
                return true;
            }
        }
        // A click with Shift marks the days in between.
        if pulling && crate::win::held(VK_SHIFT) && self.diary.chosen.is_some() {
            if let Some(Id::Day(n)) = self.hot {
                self.diary.other = Some(Date::numbered(n));
                self.settle();
                self.touch();
                return true;
            }
        }
        if pulling && self.diary.span().is_some() {
            self.touch();
            return true;
        }
        false
    }
    /// The wheel over the calendar: months, years, or twelve years.
    pub fn diary_wheel(&mut self, clicks: i32) {
        if clicks != 0 {
            let by = [1, 12, 144][usize::from(self.diary.level)];
            self.turn_month(-clicks * by);
            self.diary.marked = false;
        }
    }
    /// And over what the day holds.
    pub fn lines_wheel(&mut self, part: f32, most: f32) {
        let to = (self.diary.scroll.goal - part * ROW * 2.0).clamp(0.0, most);
        self.diary.scroll.go(to);
        self.touch();
    }

    // ---------------------------------------------------------------- the keyboard

    pub fn diary_type(&mut self, c: char) {
        // A space begins nothing; it also comes after the key that picked a month.
        if c == ' ' && self.diary.field.is_empty() {
            return;
        }
        if self.diary.level > 0 {
            self.zoom_to(0);
        }
        if self.diary.chosen.is_none() {
            let today = self.today();
            let day = if self.month == 0 { today } else { self.shown_month() };
            self.choose_day(day);
        }
        self.diary.field.insert(&c.to_string());
        self.touch();
    }
    /// Escape takes back one thing at a time. Says whether there was one.
    pub fn diary_escape(&mut self) -> bool {
        if !self.on_calendar() {
            return false;
        }
        if self.diary.asked.take().is_some() {
        } else if !self.diary.field.is_empty() || self.diary.editing.is_some() {
            self.diary.field = Field::default();
            self.diary.editing = None;
        } else if self.diary.level > 0 {
            self.zoom_to(0);
        } else if self.diary.chosen.is_some() {
            self.unchoose();
        } else {
            return false;
        }
        self.touch();
        true
    }
    /// From the chosen day so many days on; without one, to today or the first of the month that is shown.
    fn step_day(&mut self, by: i64, span: bool) {
        let today = self.today();
        let Some(from) = self.diary.other.or(self.diary.chosen) else {
            let day = if self.month == 0 { today } else { self.shown_month() };
            return self.choose_day(day);
        };
        let to = from.plus(by);
        if span && self.diary.chosen.is_some() {
            let month = self.months_to(to) - self.month;
            if month != 0 {
                self.turn_month(month);
            }
            self.diary.other = Some(to);
            self.settle();
            self.touch();
        } else {
            self.choose_day(to);
        }
    }
    pub fn diary_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        if self.diary.level > 0 {
            return self.zoomed_key(k);
        }
        // While something is typed the arrows are for the caret. What copies and pastes is the field's at any time.
        let typing = !self.diary.field.is_empty();
        if typing || ctrl && [VK_A, VK_C, VK_V, VK_X, VK_INSERT].contains(&k) || shift && k == VK_INSERT {
            if let Some(did) = self.diary.field.key(k.0, ctrl, shift, Take::Line, &mut clip::Shared) {
                if did == Did::Changed && !self.diary.field.is_empty() && self.diary.chosen.is_none() {
                    let today = self.today();
                    self.choose_day(today);
                }
                return self.touch();
            }
        }
        match k {
            VK_RETURN if typing => return self.add_typed(),
            VK_RETURN if self.diary.asked.is_some() => {
                let (key, start) = self.diary.asked.unwrap_or_default();
                return self.diary_act(&Id::ThisDay(key, start));
            }
            VK_RETURN if self.diary.chosen.is_none() => return self.step_day(0, false),
            VK_LEFT => return self.step_day(-1, shift),
            VK_RIGHT => return self.step_day(1, shift),
            VK_UP => return self.step_day(-7, shift),
            VK_DOWN => return self.step_day(7, shift),
            VK_PRIOR | VK_NEXT => {
                let by = if k == VK_PRIOR { -1 } else { 1 };
                match self.diary.chosen {
                    // The same day of the month, or its last one.
                    Some(c) => {
                        let f = c.first_of(by);
                        self.choose_day(Date { d: c.d.min(crate::base::date::month_length(f.y, f.m)), ..f });
                    }
                    None => self.turn_month(by),
                }
                return;
            }
            VK_HOME => return self.diary_act(&Id::ToToday),
            _ => {}
        }
        self.touch();
    }
    /// Among the months or the years.
    fn zoomed_key(&mut self, k: VIRTUAL_KEY) {
        let level = self.diary.level;
        let shown = self.shown_month();
        let step: i32 = if level == 1 { 1 } else { 12 };
        match k {
            VK_LEFT => self.turn_month(-step),
            VK_RIGHT => self.turn_month(step),
            VK_UP => self.turn_month(-step * 3),
            VK_DOWN => self.turn_month(step * 3),
            VK_PRIOR => self.turn_month(-step * 12),
            VK_NEXT => self.turn_month(step * 12),
            VK_HOME => return self.diary_act(&Id::ToToday),
            VK_RETURN | VK_SPACE => {
                let at = if level == 1 { usize::from(shown.m) - 1 } else { shown.y.rem_euclid(12) as usize };
                self.pick_cell(at);
            }
            _ => {}
        }
        // The grid stands still while the light moves over it.
        self.month_in.set(1.0);
        self.diary.marked = false;
        self.touch();
    }

    // ---------------------------------------------------------------- settings and the clock

    pub fn calendar_settings_open(&mut self) {
        self.diary.typing = None;
        self.diary.said = None;
        self.diary.address = Field::default();
        self.diary.zone = Field::default();
        self.diary_look(false);
        if self.diary.choices.is_empty() {
            self.sys.later_message("zones", || Msg::Zones(zones::choices()));
        }
    }
    /// A letter or a key for one of the fields of that page.
    pub fn calendar_field(&mut self, c: Option<char>, key: Option<(VIRTUAL_KEY, bool, bool)>) {
        let Some(typing) = self.diary.typing else { return };
        if let Some((VK_RETURN, ..)) = key {
            return match typing {
                Typing::Town => self.town_enter(),
                Typing::Address => self.diary_act(&Id::FeedField),
                Typing::Zone => self.diary_act(&Id::ZonePick(0)),
            };
        }
        let q = match typing {
            Typing::Address => &mut self.diary.address,
            Typing::Zone => &mut self.diary.zone,
            Typing::Town => &mut self.weather.town,
        };
        if let Some(c) = c.filter(|c| !c.is_control()) {
            q.insert(&c.to_string());
        }
        if let Some((k, ctrl, shift)) = key {
            q.key(k.0, ctrl, shift, Take::Trimmed, &mut clip::Shared);
        }
        self.diary.said = None;
        self.settle();
        self.touch();
    }
    /// The window of Windows to choose a file with, on a thread of its own.
    fn choose_file(&mut self) {
        self.diary.typing = None;
        // The keyboard is left for the window that comes.
        self.turn(None, false);
        if !self.discreet {
            self.sys.choose_calendar();
        }
    }
    pub fn file_chosen(&mut self, path: Option<String>) {
        if let Some(p) = path {
            self.add_feed(&p);
        }
        self.quick(Page::Calendar);
    }
}

/// Is "3/4" the fourth of March? By the date style of the bar where it says so, else by the order Windows writes dates in
/// (its `iDate`: 0 month first, 1 day first, 2 year first, which has the month before the day as well).
pub fn month_before_day(dated: Dated, order: Option<&str>) -> bool {
    match dated {
        Dated::Us => true,
        Dated::Slash => false,
        _ => order.is_some_and(|o| o != "1"),
    }
}

/// What a right click on the clock offers. A menu shows these; until there is one, a right click adds an event.
#[allow(dead_code)]
pub const CLOCK_DEEDS: [&str; 5] = ["Copy the date", "Copy the time", "Add an event", "Calendar settings", "Date and time of Windows"];
impl Shell {
    pub fn clock_deed(&mut self, n: usize) {
        let today = self.today();
        match n {
            0 => drop(clip::write(&format!("{} {}", agenda::long_day(today, today), today.y))),
            1 => drop(clip::write(&clock(self.now, self.clock24))),
            2 => {
                let today = self.today();
                self.open_calendar(Some(today));
            }
            3 => self.quick(Page::Calendar),
            // Not on a tour: that would open a window before whoever watches.
            _ if self.discreet => {}
            _ => self.settings("ms-settings:dateandtime"),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn which_of_day_and_month_is_written_first() {
        // The style of the bar, the order of Windows; the month is first.
        for (dated, order, month) in [
            (Dated::Us, Some("1"), true),
            (Dated::Slash, Some("0"), false),
            (Dated::DayMonth, Some("0"), true),
            (Dated::DayMonth, Some("1"), false),
            (Dated::Month, Some("2"), true),
            (Dated::Iso, Some("0"), true),
            (Dated::Day, None, false),
        ] {
            assert_eq!(month_before_day(dated, order), month, "{dated:?} {order:?}");
        }
    }
    #[test]
    fn the_list_of_calendars_comes_back() {
        let text = "# mine\n3\thidden\tHolidays\thttps://calendar.example.org/private-SECRET/basic.ics\n1\tshown\t\tC:\\x\\team.ics\n";
        let (feeds, others) = read_feeds(text);
        assert_eq!(feeds.len(), 2);
        assert_eq!((feeds[0].colour, feeds[0].hidden, feeds[0].called()), (3, true, "Holidays".to_string()));
        assert_eq!((feeds[1].colour, feeds[1].hidden, feeds[1].called()), (1, false, "team.ics".to_string()));
        assert_eq!(written_feeds(&feeds, &others), text);
        // What makes no sense is kept and not used, a calendar is there once, and there is an end.
        assert!(read_feeds("nonsense\n9\tshown\t\thttp://example.org/x.ics\n").0.is_empty());
        assert_eq!(read_feeds("9\tshown\t\thttps://a.example/x\nx\tshown\tb\thttps://a.example/x\n").0.iter().map(|f| f.colour).collect::<Vec<_>>(), [COLOURS]);
        let many: String = (0..20).map(|n| format!("1\tshown\t\thttps://a.example/{n}\n")).collect();
        let (feeds_of_many, rest) = read_feeds(&many);
        assert_eq!((feeds_of_many.len(), rest.len()), (MOST_FEEDS, 20 - MOST_FEEDS));
        // Neither the name of the copy nor what is printed of a calendar gives its address away.
        let file = cache_file(&feeds[0].source);
        assert!(!file.to_string_lossy().contains("SECRET") && !format!("{:?}", feeds[0]).contains("SECRET"));
        assert_ne!(cache_file(&feeds[0].source), cache_file(&feeds[1].source));
    }
    #[test]
    fn a_line_that_is_not_taken_never_takes_the_place_of_one_that_was() {
        let again = |text: &str| {
            let (feeds, others) = read_feeds(text);
            read_feeds(&written_feeds(&feeds, &others))
        };
        // The same calendar twice, as after a hand in the file: the first one counts, also after it has been written.
        let twice = "# mine\n3\tshown\tTeam\thttps://a.example/x\n5\thidden\tOld\thttps://a.example/x\n";
        let (feeds, others) = again(twice);
        assert_eq!(feeds.iter().map(|f| (f.colour, f.hidden, f.called())).collect::<Vec<_>>(), [(3, false, "Team".to_string())]);
        assert_eq!(others, ["# mine", "5\thidden\tOld\thttps://a.example/x"]);
        // More than there is room for: the same ones are shown every time.
        let many: String = (0..20).map(|n| format!("1\tshown\t\thttps://a.example/{n}\n")).collect();
        let (feeds, rest) = again(&many);
        assert_eq!(feeds.iter().map(|f| f.called()).collect::<Vec<_>>(), read_feeds(&many).0.iter().map(|f| f.called()).collect::<Vec<_>>());
        assert_eq!(rest.len(), 20 - MOST_FEEDS);
    }
    #[test]
    fn a_list_of_calendars_that_is_spoilt_loses_no_line() {
        use crate::base::chaos::Dice;
        let good = "1\tshown\tTeam\thttps://example.org/team.ics\n2\thidden\t\tC:\\Calendars\\holidays.ics\n# kept as it is\n";
        let mut d = Dice::new(22);
        for _ in 0..3000 {
            let text = String::from_utf8_lossy(&d.spoilt(good.as_bytes())).into_owned();
            let (feeds, others) = read_feeds(&text);
            assert!(feeds.len() <= MOST_FEEDS && feeds.iter().all(|f| (1..=COLOURS).contains(&f.colour)));
            // Every line is either a calendar or kept beside them, and stays so when it is written and read once more.
            assert_eq!(feeds.len() + others.len(), text.trim_start_matches('\u{feff}').lines().count(), "{text:?}");
            let written = written_feeds(&feeds, &others);
            let (again, rest) = read_feeds(&written);
            assert_eq!((again.len(), rest.len()), (feeds.len(), others.len()), "{text:?} was written as {written:?}");
            assert_eq!(written_feeds(&again, &rest), written);
        }
    }
}
