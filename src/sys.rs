//! Everything that is asked on other threads, and the one line on which the answers come back.
use crate::base::colour::{dominant, Colour};
use crate::base::towns::Spot;
use crate::base::weather::{self, Forecast};
use crate::desk::shift::Move;
use crate::desk::Desks;
use crate::newer::Step;
use crate::os::picture::{self, Picture};
use crate::os::{
    apps, asked, bin, downloads, explorer, feeds, files, gauges, glance, jump, keys, light, media, net, night, paper, pick, power, session, sound, spawn, toast, tongue, tray,
    vitals, window, Post,
};
use crate::{ear, win};
use std::cell::Cell;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What is asked of the clipboard history of Windows.
pub enum Clipping {
    List,
    /// The one of this name back onto the clipboard.
    Put(String),
    Remove(String),
    Clear,
}
pub enum Msg {
    /// The clipboard history, as Windows has it.
    Clips(crate::os::history::History),
    /// Whether one of it is on the clipboard now.
    ClipPut(bool),
    Windows(window::Change),
    Apps(apps::Catalogue),
    Icon(String, Option<Picture>),
    /// The newest downloads, the small picture of one of them, and what is in the Recycle Bin.
    Downloads(downloads::Listing),
    Thumb(String, u64, Option<Picture>),
    Bin(bin::State),
    /// What Quick Look shows of a file.
    Glance(Box<glance::Look>),
    Sound(sound::Sound),
    Track(Option<media::Track>),
    Net(net::Net),
    Light(Option<f32>),
    /// What keeps the computer busy, while somebody looks at it.
    Vitals(Arc<vitals::Vitals>),
    /// The batteries and the power modes, while somebody looks.
    Power(Arc<power::Power>),
    Night(Option<night::Night>),
    /// This Explorer has nearly nothing left to paint with.
    Crowded(u32),
    /// What came of asking for a new one.
    Anew(explorer::Done),
    /// How busy the graphics card is and what goes over the network, for the bar.
    Gauges(gauges::Gauges),
    /// The weather there, when it was asked for, or why it is not known.
    Weather(Spot, i64, Result<Arc<Forecast>, &'static str>),
    /// Towns that were looked up for these words.
    Towns(String, Result<Vec<Spot>, &'static str>),
    /// The wallpaper: its file, and the colour that stands for it.
    Paper(String, Option<Colour>),
    /// One of the wallpapers to choose from.
    Choice(String, Picture),
    /// Found files, and the number of the search they belong to.
    Files(u64, Vec<files::File>),
    Bands([f32; ear::BANDS]),
    /// The connection to the desktops, once it is there.
    Desks(Desks),
    Tray(Vec<tray::Icon>),
    Toast(toast::Event),
    /// The recent files of an app, for the menu of the dock.
    Jumps(String, Vec<jump::Jump>),
    Key(keys::Key),
    ReloadKeys,
    KeysOpened(bool),
    Shortcuts(Result<Vec<keys::bindings::Binding>, String>),
    /// Windows go to their tiles, and whoever moves them waits to hear that their pictures are up.
    Shift(isize, Vec<Move>, std::sync::mpsc::Sender<bool>),
    /// A window is to be minimised.
    Small(isize),
    /// A window somebody on another screen wants, which may be one that is down to show the desktop.
    Wanted(isize),
    /// Windows tile now, or no longer: said where somebody is.
    Tiled(bool),
    /// How the look for a newer version goes, and whether nobody had asked for it just now.
    Update(Step, bool),
    /// After a start of the installed copy: what there is to say about the last time Suave was put in its place.
    Setup(Box<crate::newer::Since>),
    /// The to-do list as it stands in its file; nothing if it could not be read just now.
    Notes(Option<String>),
    /// What the loupe found.
    Picked(pick::Picked),
    /// The events, the calendars of others and how far reminders have been seen to, as they are on the disk.
    Diary(Box<crate::agenda::Found>),
    /// A calendar file from another computer.
    Far(Box<crate::agenda::Copied>),
    /// agenda.txt could not be written, or somebody else has changed it.
    Unwritten,
    /// The same of the to-do list.
    NotesUnwritten,
    /// What an address gave for its calendar.
    Fetched(Box<crate::agenda::Fetched>),
    /// The time zones to choose from.
    Zones(Vec<crate::os::zones::Choice>),
    /// The file that was chosen for a calendar, or none.
    Chosen(Option<String>),
    /// Whether this computer can hibernate.
    Hibernate(bool),
    /// What `suave --pin` has left to be pinned.
    Asked(Vec<String>),
    /// The endings of files that are carried, and the apps from the Store that open all of them.
    Openers(Vec<String>, Vec<String>),
    /// The keyboard layouts, with their names.
    Tongues(Vec<tongue::Tongue>),
    /// Another head has changed settings: from these to those.
    Prefs(Box<(crate::prefs::Prefs, crate::prefs::Prefs)>),
    /// Another head has pinned something, or put the pins in another order.
    Pins(Vec<String>),
    /// This screen is gone, or everybody goes.
    Leave,
    /// The head of this screen is there, and knows nothing yet.
    Joined(u32),
    /// The head of this screen has ended; false: it could not begin.
    Parted(u32, bool),
    /// Whatever is not written down yet is to be said now. Whoever has done so lets go of this.
    Write(Sender<()>),
    /// The volume is shown where it was changed, and not here.
    Loud,
    /// Another stage has come up on this screen: what flies there is to be above it.
    Above,
    /// How many desktops there are, and which one is seen.
    Desk(usize, usize),
    /// The apps in the dock, in their order.
    Row(Vec<crate::row::App>),
    /// The colour of the wallpaper, and how much of one it is.
    Tone(f32, f32),
    /// The wallpaper of another screen, as large as that.
    Still(isize, Picture),
    /// Go to this desktop. Only the one that leads can do it nicely.
    Go(usize),
    /// To the one that leads, from this head: how does it stand?
    Ask(Ask),
    /// From a head to the one that leads: it has changed something, which began from the first text and is the second now. The to-do list,
    /// one's own events, and the list of calendars.
    List(Word, String, String),
    Book(Word, String, String),
    Feeds(Word, String),
    /// From the one that leads: how the list and the calendar stand, and which word of the head that hears this was the last that is in it.
    /// If that has said something since, it hears of it once more, and this is old. No text: it could not be read.
    Listed(u32, Option<String>),
    Agenda(u32, Box<crate::agenda::Told>),
    /// The timer and the stopwatch, changed; and the timer has been heard.
    Clocks(Option<crate::base::clockwork::Timer>, crate::base::clockwork::Stopwatch),
    Hush,
    /// A notification is put away, or all of them; and those there are have been seen.
    Away(Option<Box<toast::Toast>>),
    Seen,
    /// Somebody has watched one come in: nothing is unread, and what hangs there stays.
    Counted,
    /// The computer is to stay awake, or no longer.
    Awake(bool),
    /// For the tour: look at another head, or have it do something.
    #[cfg(feature = "tour")]
    Do(Box<dyn FnOnce(&mut crate::shell::Shell) + Send>),
}
/// Which head has said it, and its how many-th word that was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word(pub u32, pub u32);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    List,
    Diary,
    /// The button of the About page. The one that leads looks and fetches, so that it is done once.
    Newer,
}
impl Msg {
    /// The same for another head. None for what is only for the one that asked, or that leads.
    fn twin(&self) -> Option<Msg> {
        Some(match self {
            Msg::Windows(c) => Msg::Windows(*c),
            Msg::Apps(c) => Msg::Apps(c.clone()),
            Msg::Sound(s) => Msg::Sound(s.clone()),
            Msg::Track(t) => Msg::Track(t.clone()),
            Msg::Net(n) => Msg::Net(n.clone()),
            Msg::Light(l) => Msg::Light(*l),
            Msg::Vitals(v) => Msg::Vitals(v.clone()),
            Msg::Power(p) => Msg::Power(p.clone()),
            Msg::Night(n) => Msg::Night(*n),
            Msg::Gauges(g) => Msg::Gauges(*g),
            Msg::Weather(s, at, f) => Msg::Weather(s.clone(), *at, f.clone()),
            Msg::Paper(f, c) => Msg::Paper(f.clone(), *c),
            Msg::Bands(b) => Msg::Bands(*b),
            Msg::Desks(d) => Msg::Desks(d.clone()),
            Msg::Tray(v) => Msg::Tray(v.clone()),
            Msg::Toast(e) => Msg::Toast(e.clone()),
            Msg::Prefs(p) => Msg::Prefs(p.clone()),
            Msg::Shortcuts(keys) => Msg::Shortcuts(keys.clone()),
            Msg::Pins(p) => Msg::Pins(p.clone()),
            Msg::Leave => Msg::Leave,
            Msg::Write(done) => Msg::Write(done.clone()),
            Msg::Loud => Msg::Loud,
            Msg::Desk(n, now) => Msg::Desk(*n, *now),
            Msg::Clocks(t, w) => Msg::Clocks(*t, w.clone()),
            Msg::Hush => Msg::Hush,
            Msg::Seen => Msg::Seen,
            Msg::Counted => Msg::Counted,
            Msg::Update(s, quiet) => Msg::Update(s.clone(), *quiet),
            Msg::Awake(on) => Msg::Awake(*on),
            _ => return None,
        })
    }
}

/// One who draws, on a thread of its own: its screen, by the number Windows has for it, and the way to it. The first is the one of the main
/// screen. It leads: whatever there may be only one of is done by it.
#[derive(Clone)]
struct Head {
    screen: u32,
    to: Sender<Msg>,
    ears: isize,
}
/// All of them.
#[derive(Clone)]
pub struct Heads(Arc<Mutex<Vec<Head>>>);
impl Heads {
    fn all(&self) -> std::sync::MutexGuard<'_, Vec<Head>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// One more. Its number is that of its screen; the one that leads has 0, for the main screen may become another one.
    pub fn join(&self, screen: u32, ears: isize) -> (Link, Receiver<Msg>) {
        let (to, from) = channel();
        let mut all = self.all();
        all.retain(|h| h.screen != screen);
        all.push(Head { screen, to, ears });
        (Link { heads: self.clone(), to: Some(screen) }, from)
    }
    pub fn leave(&self, screen: u32) {
        self.all().retain(|h| h.screen != screen);
    }
    pub fn there(&self) -> Vec<u32> {
        self.all().iter().map(|h| h.screen).collect()
    }
    /// Those there are now. Whoever listens to the keys comes by here too, and must never wait for somebody who copies pictures: so nothing is
    /// said while the list is held.
    fn now(&self) -> Vec<Head> {
        self.all().clone()
    }
    /// To all but this one.
    pub fn others(&self, but: u32, m: &Msg) {
        for h in self.now().iter().filter(|h| h.screen != but) {
            if let Some(m) = m.twin() {
                h.hear(m);
            }
        }
    }
    pub fn many(&self) -> bool {
        self.all().len() > 1
    }
    /// To each of those that do not lead, what is for it.
    pub fn each(&self, what: impl Fn(u32) -> Msg) {
        self.now().iter().filter(|h| h.screen != LEADS).for_each(|h| h.hear(what(h.screen)));
    }
    /// To this one. False if it is not there.
    pub fn one(&self, screen: u32, m: Msg) -> bool {
        let to = self.all().iter().find(|h| h.screen == screen).cloned();
        to.map(|h| h.hear(m)).is_some()
    }
    /// To everybody, and the thing itself to the one that leads.
    fn everybody(&self, m: Msg) {
        let all = self.now();
        for h in all.iter().skip(1) {
            if let Some(m) = m.twin() {
                h.hear(m);
            }
        }
        if let Some(h) = all.first() {
            h.hear(m);
        }
    }
}
impl Head {
    fn hear(&self, m: Msg) {
        if self.to.send(m).is_ok() {
            win::wake(self.ears);
        }
    }
}
/// The way back to a thread that draws, or to all of them.
#[derive(Clone)]
pub struct Link {
    heads: Heads,
    to: Option<u32>,
}
impl Link {
    /// To the one that leads, and who listens there.
    pub fn new(ears: isize) -> (Link, Receiver<Msg>) {
        Heads(Default::default()).join(LEADS, ears)
    }
    /// The same, but whoever hears of it, everybody does.
    fn all(&self) -> Link {
        Link { heads: self.heads.clone(), to: None }
    }
    pub fn tell(&self, m: Msg) {
        match self.to {
            Some(n) => _ = self.heads.one(n, m),
            None => self.heads.everybody(m),
        }
    }
    /// For those who only know what they found, not what it is for.
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = self.clone();
        Arc::new(move |found| me.tell(wrap(found)))
    }
    /// Do something slow elsewhere and hear about it.
    fn later(&self, name: &str, work: impl FnOnce(&Link) + Send + 'static) {
        let me = self.clone();
        spawn(name, move || work(&me));
    }
}

/// The to-do list: a small file that can be read and written by hand.
fn list_file() -> std::path::PathBuf {
    crate::os::home().join("todo.txt")
}
/// Far more than the list is meant to hold; a file that is larger is left alone.
const LIST_MOST: u64 = 64 << 10;
/// The list in a file.
fn read_list_from(file: &std::path::Path) -> Option<String> {
    read_text(file, LIST_MOST)
}
/// Far more than the events one has of one's own; a file that is larger is left alone.
pub const AGENDA_MOST: u64 = 256 << 10;
/// Such a file: empty where there is none yet, and nothing if it cannot be read whole.
pub fn read_text(file: &std::path::Path, most: u64) -> Option<String> {
    let f = match std::fs::File::open(file) {
        Ok(f) => f,
        Err(e) => return (e.kind() == std::io::ErrorKind::NotFound).then(String::new),
    };
    let mut text = String::new();
    f.take(most + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= most).then_some(text)
}
/// The writings of the list. Which one was begun last, so that a slow one never puts back what was before, and which one has
/// arrived.
struct Writings {
    asked: AtomicU32,
    begun: Mutex<u32>,
    done: AtomicU32,
    /// What the file said when it was read or written last, where that matters.
    disk: Mutex<String>,
}
impl Writings {
    const fn new() -> Writings {
        Writings { asked: AtomicU32::new(0), begun: Mutex::new(0), done: AtomicU32::new(0), disk: Mutex::new(String::new()) }
    }
}
static WRITING: Writings = Writings::new();
/// The events and the list of calendars are written the same way.
static AGENDA: Writings = Writings::new();
static CALENDARS: Writings = Writings::new();
fn agenda_file() -> std::path::PathBuf {
    crate::os::home().join("agenda.txt")
}
pub fn write_agenda_now(text: &str) {
    AGENDA.put_over(&agenda_file(), AGENDA.next(), text);
}
/// What agenda.txt says, nothing if it cannot be read, and what it said the last time it was read or written.
pub fn read_agenda() -> (Option<String>, String) {
    AGENDA.look(&agenda_file(), AGENDA_MOST)
}
pub fn agenda_disk() -> String {
    AGENDA.disk.lock().map(|d| d.clone()).unwrap_or_default()
}
/// What was read is taken over: from here on the file is known to say this.
pub fn agenda_is(text: &str) {
    AGENDA.says(text);
}
pub fn write_calendars_now(text: &str) {
    CALENDARS.put_lines(&calendars_file(), CALENDARS.next(), text);
}
fn calendars_file() -> std::path::PathBuf {
    crate::os::home().join("calendars.txt")
}
/// What was read is taken over: from here on the file is known to say this.
pub fn calendars_are(text: &str) {
    CALENDARS.says(text);
}
/// Settings are written by a thread, for the one that draws never waits for a disk. The newest wins.
static SETTINGS: Writings = Writings::new();
pub fn write_settings_now(text: &str) {
    crate::prefs::Prefs::keep_unread();
    SETTINGS.put(&crate::prefs::Prefs::file(), SETTINGS.next(), text);
}
pub fn settings_settled() -> bool {
    SETTINGS.settled()
}
pub fn calendars_settled() -> bool {
    CALENDARS.settled()
}
pub fn agenda_settled() -> bool {
    AGENDA.settled()
}
/// How often the list of calendars has been written, if the last writing has arrived. A reading that began at another count
/// is older than what is in memory.
pub fn calendars_stamp() -> Option<u32> {
    CALENDARS.settled().then(|| CALENDARS.asked.load(SeqCst))
}
impl Writings {
    fn next(&self) -> u32 {
        self.asked.fetch_add(1, SeqCst) + 1
    }
    /// The old file stays until the new one is complete.
    fn put(&self, file: &std::path::Path, n: u32, text: &str) {
        let Ok(mut last) = self.begun.lock() else { return };
        if n < *last {
            return;
        }
        *last = n;
        let new = file.with_extension("new");
        // On the disk before it takes the name, or a power cut could leave an empty list.
        let written = || {
            std::fs::create_dir_all(file.parent().unwrap_or(file))?;
            let mut f = std::fs::File::create(&new)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&new, file)
        };
        if written().is_ok() {
            self.done.store(n, SeqCst);
        }
    }
    /// The same, unless somebody else has changed the file since it was read or written here last: then it is left as it is, for it has
    /// to be read first. Says whether the file says `text` now.
    fn put_over(&self, file: &std::path::Path, n: u32, text: &str) -> bool {
        {
            let Ok(_no_other) = self.begun.lock() else { return false };
            let ours = match std::fs::read_to_string(file) {
                Ok(now) => now == text || self.disk.lock().is_ok_and(|d| *d == now),
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
            if !ours {
                return false;
            }
        }
        self.put(file, n, text);
        let there = self.done.load(SeqCst) >= n;
        if self.done.load(SeqCst) == n {
            if let Ok(mut d) = self.disk.lock() {
                text.clone_into(&mut d);
            }
        }
        there
    }
    fn says(&self, text: &str) {
        if let Ok(mut d) = self.disk.lock() {
            text.clone_into(&mut d);
        }
    }
    /// For a list of which each line stands for itself: what somebody else has put into the file since then stays in it.
    fn put_lines(&self, file: &std::path::Path, n: u32, text: &str) {
        let ours = text;
        let (mut text, before) = (text.to_owned(), self.disk.lock().map(|d| d.clone()).unwrap_or_default());
        for _ in 0..3 {
            if self.put_over(file, n, &text) {
                // Whoever has asked does not know the lines that were added: until they have been read they count as somebody else's.
                return self.says(ours);
            }
            let (Some(now), base) = self.look(file, AGENDA_MOST) else { break };
            for l in now.lines().filter(|l| !l.trim().is_empty() && !base.lines().any(|b| b == *l)) {
                if !text.lines().any(|t| t == l) {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text += l;
                    text.push('\n');
                }
            }
            self.says(&now);
        }
        self.says(&before);
    }
    /// Read it while nothing is being written.
    fn look(&self, file: &std::path::Path, most: u64) -> (Option<String>, String) {
        let _no_other = self.begun.lock();
        (read_text(file, most), self.disk.lock().map(|d| d.clone()).unwrap_or_default())
    }
    fn settled(&self) -> bool {
        self.done.load(SeqCst) == self.asked.load(SeqCst)
    }
}
pub fn write_list_now(text: &str) {
    WRITING.put_over(&list_file(), WRITING.next(), text);
}
/// As with the events: what todo.txt says now and what it said last, and that this is known.
pub fn read_list_now() -> (Option<String>, String) {
    WRITING.look(&list_file(), LIST_MOST)
}
pub fn list_is(text: &str) {
    WRITING.says(text);
}
pub fn list_disk() -> String {
    WRITING.disk.lock().map(|d| d.clone()).unwrap_or_default()
}
/// Does the file say what was written last? Not while a writing is under way, nor after one that failed.
pub fn list_settled() -> bool {
    WRITING.settled()
}

/// How many icons are fetched at the same time. The first start needs a few dozen, and most of the time is spent waiting for the disk.
const HANDS: usize = 3;
/// Two letters typed faster than this are one question.
const PAUSE: Duration = Duration::from_millis(60);

/// The number of the head that leads.
pub const LEADS: u32 = 0;

/// Which heads want something that costs while it goes on: the sound that is heard, how loud each program is, the networks, what keeps the
/// computer busy, the batteries.
#[derive(Default)]
struct Wanted([Mutex<Vec<u32>>; 6], [Mutex<Option<Sender<()>>>; 3]);
const EAR: usize = 0;
const VOICES: usize = 1;
const NETS: usize = 2;
const VITALS: usize = 3;
const POWER: usize = 4;
const GAUGES: usize = 5;
impl Wanted {
    /// This head wants it, or no longer. It goes on as long as one of them does, and `act` hears when that begins or ends. Nobody comes in
    /// between, or the last word could be the wrong one.
    fn say(&self, what: usize, head: u32, on: bool, act: impl FnOnce(bool)) {
        let mut who = self.0[what].lock().unwrap_or_else(|e| e.into_inner());
        let was = who.is_empty();
        who.retain(|h| *h != head);
        if on {
            who.push(head);
        }
        if was != who.is_empty() {
            act(was);
        }
    }
}

/// All that is needed to ask from another head as well.
#[derive(Clone)]
pub struct Shared {
    pub heads: Heads,
    sound: Sender<sound::Cmd>,
    media: Sender<media::Cmd>,
    net: Sender<net::Cmd>,
    light: Sender<light::Cmd>,
    toast: Sender<toast::Cmd>,
    icons: Sender<(String, i32, Link)>,
    questions: Sender<(u64, String, Link)>,
    wanted: Arc<Wanted>,
}
pub struct Services {
    pub sound: Sender<sound::Cmd>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    pub light: Sender<light::Cmd>,
    pub toast: Sender<toast::Cmd>,
    icons: Sender<(String, i32, Link)>,
    questions: Sender<(u64, String, Link)>,
    wanted: Arc<Wanted>,
    /// Are the rings in the bar? Then the shell asks about the load itself, while they can be seen.
    pulse: Cell<bool>,
    link: Link,
    discreet: bool,
}
/// How many seconds to wait after each time Windows did not say anything about its desktops: two minutes in all, and then never again.
const PATIENCE: [u64; 9] = [1, 2, 3, 5, 9, 15, 25, 30, 30];
impl Services {
    /// `whole`: the notification area is ours as well.
    pub fn start(link: Link, whole: bool, discreet: bool) -> Services {
        let all = link.all();
        window::watch(all.post(Msg::Windows));
        all.later("apps", |l| {
            l.tell(Msg::Apps(apps::load()));
            let me = l.clone();
            apps::watch(Arc::new(move |()| me.tell(Msg::Apps(apps::load()))));
        });
        all.later("desks", |l| {
            // Right after a sign-in Explorer may not answer yet. Asked only once, Win+Tab would be that of Windows until the next start.
            for pause in PATIENCE {
                if let Some(d) = Desks::connect() {
                    return l.tell(Msg::Desks(d));
                }
                std::thread::sleep(Duration::from_secs(pause));
            }
        });
        let (icons, wanted) = channel::<(String, i32, Link)>();
        let wanted = Arc::new(Mutex::new(wanted));
        for _ in 0..HANDS {
            let wanted = wanted.clone();
            spawn("icons", move || {
                while let Some((id, px, l)) = wanted.lock().ok().and_then(|w| w.recv().ok()) {
                    let p = apps::icon(&id, px);
                    l.tell(Msg::Icon(id, p));
                }
            });
        }
        let (questions, asked) = channel::<(u64, String, Link)>();
        spawn("files", move || {
            while let Ok(mut q) = asked.recv() {
                while let Ok(newer) = asked.recv_timeout(PAUSE) {
                    q = newer;
                }
                q.2.tell(Msg::Files(q.0, files::search(&q.1, 4)));
            }
        });
        let me = Services {
            sound: sound::start(all.post(Msg::Sound)),
            // A tour brings its own music, and nobody's notifications are shown on it.
            media: if discreet { channel().0 } else { media::start(all.post(Msg::Track)) },
            net: net::start(all.post(Msg::Net)),
            light: light::start(all.post(Msg::Light)),
            toast: if discreet { channel().0 } else { toast::start(link.post(Msg::Toast)) },
            icons,
            questions,
            wanted: Default::default(),
            pulse: Cell::new(false),
            link,
            discreet,
        };
        if whole {
            tray::start(all.post(Msg::Tray));
            toast::banners(false);
        }
        let _ = me.light.send(light::Cmd::Look);
        me.look_at_paper();
        me
    }
    /// For another head: the same threads, and answers that go to it.
    pub fn beside(s: &Shared, link: Link, discreet: bool) -> Services {
        let s = s.clone();
        let (sound, media, net, light, toast) = (s.sound, s.media, s.net, s.light, s.toast);
        Services { sound, media, net, light, toast, icons: s.icons, questions: s.questions, wanted: s.wanted, pulse: Cell::new(false), link, discreet }
    }
    pub fn shared(&self) -> Shared {
        Shared {
            heads: self.link.heads.clone(),
            sound: self.sound.clone(),
            media: self.media.clone(),
            net: self.net.clone(),
            light: self.light.clone(),
            toast: self.toast.clone(),
            icons: self.icons.clone(),
            questions: self.questions.clone(),
            wanted: self.wanted.clone(),
        }
    }
    pub fn heads(&self) -> &Heads {
        &self.link.heads
    }
    pub fn number(&self) -> u32 {
        self.link.to.unwrap_or(LEADS)
    }
    pub fn lead(&self, m: Msg) {
        self.link.heads.one(LEADS, m);
    }
    /// Something all the others are to know.
    pub fn tell_others(&self, m: Msg) {
        self.link.heads.others(self.number(), &m);
    }
    /// How loud each program is, and which networks there are, is only looked at while somebody sees it.
    pub fn watch_sound(&self, on: bool) {
        self.wanted.say(VOICES, self.number(), on, |on| _ = self.sound.send(sound::Cmd::Watch(on)));
    }
    pub fn watch_net(&self, on: bool) {
        self.wanted.say(NETS, self.number(), on, |on| _ = self.net.send(net::Cmd::Watch(on)));
    }
    #[cfg(feature = "tour")]
    pub fn gauging(&self) -> bool {
        self.wanted.1[2].lock().is_ok_and(|v| v.is_some())
    }
    #[cfg(feature = "tour")]
    pub fn looks_closely(&self) -> bool {
        self.wanted.1[0].lock().is_ok_and(|v| v.is_some())
    }
    /// For the tour: look at the real computer for a while, or no longer.
    #[cfg(feature = "tour")]
    pub fn closely(&mut self, on: bool) {
        self.discreet = !on;
    }
    pub fn watch_vitals(&self, on: bool) {
        // What a computer does is nobody's business on a tour, which brings its own.
        self.wanted.say(VITALS, self.number(), on && !self.discreet, |on| {
            // Whoever measures does so as long as this is held.
            *self.wanted.1[0].lock().unwrap_or_else(|e| e.into_inner()) = on.then(|| vitals::start(self.link.all().post(Msg::Vitals)));
        });
    }
    pub fn watch_power(&self, on: bool) {
        self.wanted.say(POWER, self.number(), on && !self.discreet, |on| {
            *self.wanted.1[1].lock().unwrap_or_else(|e| e.into_inner()) = on.then(|| power::start(self.link.all().post(Msg::Power)));
        });
    }
    /// Of the graphics card and of the network, for as long as the bar can be seen.
    pub fn watch_gauges(&self, graphics: bool, network: bool, seen: bool) {
        if !self.discreet {
            gauges::want(graphics, network);
        }
        self.wanted.say(GAUGES, self.number(), (graphics || network) && seen && !self.discreet, |on| {
            *self.wanted.1[2].lock().unwrap_or_else(|e| e.into_inner()) = on.then(|| gauges::start(self.link.all().post(Msg::Gauges)));
        });
    }
    /// What goes out are the two numbers of the place.
    pub fn weather(&self, at: Spot) {
        self.link.later("weather", move |l| {
            let read = |b: Vec<u8>| weather::read(&String::from_utf8_lossy(&b)).map(Arc::new).ok_or("The answer cannot be read");
            let got = feeds::weather(&weather::question(at.north, at.east)).and_then(read);
            l.tell(Msg::Weather(at, crate::shell::sky::greenwich(), got));
        });
    }
    /// Somebody wants a town looked up that is not in our list.
    pub fn towns(&self, text: String) {
        if !self.discreet {
            self.link.later("towns", move |l| {
                let got = feeds::towns(&text);
                l.tell(Msg::Towns(text, got));
            });
        }
    }
    pub fn choose_mode(&self, mains: bool, m: power::Mode) {
        if !self.discreet {
            power::choose(mains, m, self.link.all().post(Msg::Power));
        }
    }
    /// Turn the night light on or off, choose its warmth, or only see that it is as it was chosen; `itself`: it goes on in the evening,
    /// at these hours.
    pub fn night(&self, on: Option<bool>, warmth: Option<f32>, itself: Option<crate::base::sun::Hours>) {
        if !self.discreet {
            night::ask(on, warmth, itself, self.link.all().post(Msg::Night));
        }
    }
    /// See to it that Explorer has room left for painting. Heard of only if somebody has to be asked.
    pub fn explorer_full(&self, dark: bool) {
        if !self.discreet {
            self.link.later("room", move |l| {
                if let Some(p) = explorer::see_to(dark) {
                    l.tell(Msg::Crowded(p));
                }
            });
        }
    }
    /// A new Explorer, because somebody asked for it.
    pub fn explorer_anew(&self) {
        if !self.discreet {
            self.link.later("anew", |l| l.tell(Msg::Anew(explorer::anew())));
        }
    }
    /// This head goes: nothing is wanted by it any more.
    pub fn rest(&self) {
        self.watch_power(false);
        self.wanted.say(GAUGES, self.number(), false, |_| *self.wanted.1[2].lock().unwrap_or_else(|e| e.into_inner()) = None);
        self.watch_vitals(false);
        self.watch_sound(false);
        self.watch_net(false);
        self.listen(false);
    }
    pub fn read_list(&self) {
        // One that cannot be read is left alone: nothing is written over it until a read has worked.
        self.link.later("notes", |l| l.tell(Msg::Notes(read_list_from(&list_file()))));
    }
    pub fn write_list(&self, text: String) {
        let n = WRITING.next();
        self.link.later("notes", move |l| {
            if !WRITING.put_over(&list_file(), n, &text) {
                l.tell(Msg::NotesUnwritten);
            }
        });
    }
    pub fn write_settings(&self, text: String) {
        let n = SETTINGS.next();
        self.link.later("settings", move |_| {
            crate::prefs::Prefs::keep_unread();
            SETTINGS.put(&crate::prefs::Prefs::file(), n, &text);
        });
    }
    /// Look for what was left to be pinned. Never on a tour: nothing of it is written down.
    pub fn asked(&self) {
        if !self.discreet {
            self.link.later("asked", |l| l.tell(Msg::Asked(asked::waiting())));
        }
    }
    /// Which apps from the Store open files with these endings.
    pub fn openers(&self, endings: Vec<String>) {
        self.link.later("openers", move |l| {
            let found = apps::openers(&endings);
            l.tell(Msg::Openers(endings, found));
        });
    }
    pub fn write_agenda(&self, text: String) {
        let n = AGENDA.next();
        self.link.later("calendar", move |l| {
            if !AGENDA.put_over(&agenda_file(), n, &text) {
                l.tell(Msg::Unwritten);
            }
        });
    }
    pub fn write_calendars(&self, text: String) {
        let n = CALENDARS.next();
        self.link.later("calendar", move |_| CALENDARS.put_lines(&calendars_file(), n, &text));
    }
    /// Something slow of the calendar's, that answers with a message.
    pub fn later_message(&self, name: &str, work: impl FnOnce() -> Msg + Send + 'static) {
        self.link.later(name, move |l| l.tell(work()));
    }
    /// The window of Windows to choose a calendar file with.
    pub fn choose_calendar(&self) {
        let link = self.link.clone();
        crate::os::feeds::choose(move |found| link.tell(Msg::Chosen(found)));
    }
    /// Read the folder of the downloads and say what is newest in it, and after that the small pictures, but for those in `have`
    /// with their times. A tour reads only a folder that it has made up.
    pub fn downloads(&self, folder: Option<std::path::PathBuf>, have: Vec<(String, u64)>, px: u32) {
        if self.discreet && folder.is_none() {
            return;
        }
        self.link.later("downloads", move |l| {
            let Some(folder) = folder.or_else(downloads::folder) else { return };
            let listing = downloads::list(&folder);
            let files = listing.files.clone();
            l.tell(Msg::Downloads(listing));
            for f in files.iter().filter(|f| downloads::has_thumb(f) && !have.iter().any(|h| h.0 == f.path && h.1 == f.at)) {
                l.tell(Msg::Thumb(f.path.clone(), f.at, downloads::thumb(f, px)));
            }
        });
    }
    /// What Quick Look shows of this file: first what it says of itself, then its picture or its first lines.
    pub fn glance(&self, path: String, px: u32) {
        glance::want(&path);
        self.link.later("glance", move |l| {
            let about = glance::about(&path);
            let tell = |content| l.tell(Msg::Glance(Box::new(glance::Look { about: about.clone(), content })));
            tell(glance::Content::Waiting);
            tell(glance::content(&about, px, || tell(glance::Content::Slow)));
        });
    }
    /// What is in the Recycle Bin. A tour does not look: what somebody has thrown away is nobody's business.
    pub fn bin(&self) {
        if !self.discreet {
            self.link.later("bin", |l| _ = bin::query().map(|s| l.tell(Msg::Bin(s))));
        }
    }
    /// Empty it, and say what is in it then. Never on a tour.
    pub fn empty_bin(&self) {
        if !self.discreet {
            self.link.later("bin", |l| {
                files::empty_bin_here();
                _ = bin::query().map(|s| l.tell(Msg::Bin(s)));
            });
        }
    }
    pub fn ask_hibernate(&self) {
        self.link.later("power", |l| l.tell(Msg::Hibernate(session::can_hibernate())));
    }
    /// Their names are in the registry, under many others.
    pub fn name_tongues(&self, ids: Vec<u32>) {
        self.link.later("tongues", move |l| l.tell(Msg::Tongues(ids.into_iter().map(tongue::describe).collect())));
    }
    /// Let the loupe loose; it says what it found.
    pub fn pick(&self, colours: pick::Colours) {
        if !self.discreet {
            pick::start(colours, self.link.post(Msg::Picked));
        }
    }
    /// Ask or fetch from GitHub, on a thread that ends with it. Never on a tour.
    pub fn update(&self, work: impl FnOnce(&Link) + Send + 'static) {
        if !self.discreet {
            self.link.later("update", work);
        }
    }
    /// The clipboard history. Never on a tour, and nowhere but to the one who asked.
    pub fn clips(&self, what: Clipping) {
        use crate::os::history;
        if !self.discreet {
            self.link.later("clips", move |l| {
                match what {
                    Clipping::List => {}
                    Clipping::Put(id) => return l.tell(Msg::ClipPut(history::put_back(&id))),
                    Clipping::Remove(id) => history::remove(&id),
                    Clipping::Clear => history::clear(),
                }
                l.tell(Msg::Clips(history::list()));
            });
        }
    }
    /// Never on a tour: what somebody had open lately is nobody's business.
    pub fn jumps(&self, app: &str) {
        if !self.discreet {
            let app = app.to_owned();
            self.link.later("jumps", move |l| {
                let found = jump::recent(&app, 6);
                l.tell(Msg::Jumps(app, found));
            });
        }
    }
    pub fn icon(&self, id: &str, px: i32) {
        let _ = self.icons.send((id.to_owned(), px, self.link.clone()));
    }
    pub fn find(&self, n: u64, q: &str) {
        let _ = self.questions.send((n, q.to_owned(), self.link.clone()));
    }
    /// How those who tile say that windows go somewhere, and hear that it can be seen.
    pub fn shift(&self) -> crate::os::Post<(isize, Vec<Move>, std::sync::mpsc::Sender<bool>)> {
        self.link.post(|(on, moves, up)| Msg::Shift(on, moves, up))
    }
    pub fn small(&self) -> crate::os::Post<isize> {
        self.link.post(Msg::Small)
    }
    pub fn take_keys(&self, what: keys::Take) {
        keys::take(what, self.link.post(Msg::Key));
    }
    pub fn measure(&self, on: bool) {
        self.pulse.set(on);
    }
    pub fn measuring(&self) -> bool {
        self.pulse.get()
    }
    pub fn listen(&self, on: bool) {
        self.wanted.say(EAR, self.number(), on && !self.discreet, |on| match on {
            true => ear::listen(self.link.all().post(Msg::Bands)),
            false => ear::stop(),
        });
    }
    pub fn look_at_paper(&self) {
        self.link.all().later("paper", |l| {
            // Small is enough for a colour.
            let p = paper::render(160, 90);
            l.tell(Msg::Paper(paper::file().unwrap_or_default(), dominant(&p.bgra)));
        });
    }
    /// Paint the wallpaper of this screen.
    pub fn still(&self, s: &crate::os::Screen) {
        let (id, at, w, h) = (s.id, (s.x, s.y), s.w as u32, s.h as u32);
        self.link.later("paper", move |l| l.tell(Msg::Still(id, paper::render_at(at, w, h))));
    }
    pub fn set_paper(&self, file: &str) {
        let file = file.to_owned();
        self.link.all().later("paper", move |l| {
            // Windows takes its time to fade from one to the other. The colours do not have to wait for it.
            let c = picture::load(&file, 160).and_then(|p| dominant(&p.bgra));
            l.tell(Msg::Paper(file.clone(), c));
            paper::set(&file);
        });
    }
    /// Small pictures of the wallpapers there are.
    pub fn choices(&self, most: usize) {
        self.link.later("papers", move |l| {
            for f in paper::choices(most) {
                if let Some(p) = picture::load(&f, 420) {
                    l.tell(Msg::Choice(f, p));
                }
            }
        });
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn it_goes_on_while_one_head_wants_it() {
        let (w, said) = (Wanted::default(), std::cell::RefCell::new(vec![]));
        for (head, on) in [(0, true), (2, true), (2, true), (0, false), (0, false), (2, false), (2, false), (0, true)] {
            w.say(EAR, head, on, |on| said.borrow_mut().push((head, on)));
        }
        assert_eq!(said.into_inner(), [(0, true), (2, false), (0, true)]);
    }
    #[test]
    fn what_all_heads_are_to_know_is_told_to_each_and_nothing_else() {
        use crate::os::keys::Key;
        let spot = || crate::base::towns::Spot { name: "Lisbon".into(), north: 38.7, east: -9.1 };
        let (done, _) = channel();
        let all = [
            Msg::Windows(window::Change::Front),
            Msg::Apps(Default::default()),
            Msg::Sound(Default::default()),
            Msg::Track(None),
            Msg::Net(Default::default()),
            Msg::Light(Some(0.5)),
            Msg::Vitals(Default::default()),
            Msg::Power(Default::default()),
            Msg::Night(None),
            Msg::Gauges(gauges::Gauges { graphics: 0.0, down: 0.0, up: 0.0 }),
            Msg::Weather(spot(), 0, Err("not to be had")),
            Msg::Paper(String::new(), None),
            Msg::Bands([0.0; ear::BANDS]),
            Msg::Tray(vec![]),
            Msg::Toast(toast::Event::Refused),
            Msg::Prefs(Default::default()),
            Msg::Pins(vec![]),
            Msg::Leave,
            Msg::Write(done),
            Msg::Loud,
            Msg::Desk(2, 1),
            Msg::Clocks(None, Default::default()),
            Msg::Hush,
            Msg::Seen,
            Msg::Counted,
            Msg::Update(crate::newer::Step::Rest, false),
            Msg::Awake(true),
        ];
        for (n, m) in all.iter().enumerate() {
            let twin = m.twin().unwrap_or_else(|| panic!("the other screens do not hear of number {n}"));
            assert_eq!(std::mem::discriminant(&twin), std::mem::discriminant(m), "{n}");
        }
        // For the one that asked, or for the one that leads: told twice, a key would count twice and a window be moved twice.
        let own = [
            Msg::Key(Key::Win),
            Msg::Small(7),
            Msg::Tiled(true),
            Msg::Go(1),
            Msg::Ask(Ask::List),
            Msg::List(Word(1, 1), String::new(), String::new()),
            Msg::Book(Word(1, 1), String::new(), String::new()),
            Msg::Feeds(Word(1, 1), String::new()),
            Msg::Listed(1, None),
            Msg::Away(None),
            Msg::Icon(String::new(), None),
            Msg::Files(1, vec![]),
            Msg::ClipPut(true),
            Msg::Joined(1),
            Msg::Parted(1, true),
            Msg::Above,
            Msg::Unwritten,
            Msg::NotesUnwritten,
            Msg::Hibernate(true),
            Msg::Chosen(None),
            Msg::Crowded(1),
            Msg::Row(vec![]),
            Msg::Tone(0.0, 0.0),
            Msg::Picked(None),
        ];
        for (n, m) in own.iter().enumerate() {
            assert!(m.twin().is_none(), "{n}");
        }
    }
    #[test]
    fn a_word_goes_to_whom_it_is_for() {
        let heads = Heads(Default::default());
        let ((lead, a), (two, b)) = (heads.join(LEADS, 0), heads.join(2, 0));
        lead.all().tell(Msg::Light(Some(0.5)));
        assert!(matches!((a.try_recv(), b.try_recv()), (Ok(Msg::Light(_)), Ok(Msg::Light(_)))));
        // An answer is only for the one that has asked, and what cannot be told twice for the one that leads.
        two.tell(Msg::Hibernate(true));
        lead.all().tell(Msg::Small(7));
        assert!(matches!((a.try_recv(), a.try_recv()), (Ok(Msg::Small(7)), Err(_))));
        assert!(matches!((b.try_recv(), b.try_recv()), (Ok(Msg::Hibernate(true)), Err(_))));
        heads.others(2, &Msg::Pins(vec![]));
        assert!(matches!((a.try_recv(), b.try_recv()), (Ok(Msg::Pins(_)), Err(_))));
        heads.leave(2);
        assert!(!heads.one(2, Msg::Leave) && heads.there() == [LEADS]);
        // Its line stays open for what is still on the way to it, and says nothing.
        two.tell(Msg::Leave);
        assert!(a.try_recv().is_err());
    }
    /// Services of which every thread is a line that the test holds: nothing is asked of Windows.
    struct Lines {
        heard: Receiver<Msg>,
        sound: Receiver<sound::Cmd>,
        net: Receiver<net::Cmd>,
        icons: Receiver<(String, i32, Link)>,
        questions: Receiver<(u64, String, Link)>,
        services: Services,
    }
    fn lines(discreet: bool) -> Lines {
        let (link, heard) = Link::new(0);
        let ((sound, sounds), (net, nets), (icons, iconed), (questions, asked)) = (channel(), channel(), channel(), channel());
        let shared = Shared { heads: link.heads.clone(), sound, media: channel().0, net, light: channel().0, toast: channel().0, icons, questions, wanted: Default::default() };
        Lines { heard, sound: sounds, net: nets, icons: iconed, questions: asked, services: Services::beside(&shared, link, discreet) }
    }
    #[test]
    fn what_costs_is_watched_from_the_first_who_looks_to_the_last() {
        let one = lines(true);
        let (link, _other) = one.services.heads().join(3, 0);
        let two = Services::beside(&one.services.shared(), link, true);
        assert_eq!((one.services.number(), two.number()), (LEADS, 3));
        let said = || (one.sound.try_iter().map(|c| matches!(c, sound::Cmd::Watch(true))).collect::<Vec<_>>(), one.net.try_iter().count());
        one.services.watch_sound(true);
        two.watch_sound(true);
        one.services.watch_net(true);
        assert_eq!(said(), (vec![true], 1));
        one.services.rest();
        assert_eq!(said(), (vec![], 1));
        two.rest();
        assert_eq!(said(), (vec![false], 0));
    }
    #[test]
    fn what_is_asked_goes_to_those_who_answer_with_the_way_back() {
        let t = lines(true);
        let s = &t.services;
        s.icon("an app", 32);
        s.find(7, "word");
        let (id, px, back) = t.icons.try_recv().unwrap();
        assert_eq!((id.as_str(), px, back.to), ("an app", 32, Some(LEADS)));
        let (n, q, back) = t.questions.try_recv().unwrap();
        assert_eq!((n, q.as_str(), back.to), (7, "word", Some(LEADS)));
        s.small()(9);
        s.shift()((4, vec![], channel().0));
        s.lead(Msg::Loud);
        assert!(matches!(t.heard.try_recv(), Ok(Msg::Small(9))));
        assert!(matches!(t.heard.try_recv(), Ok(Msg::Shift(4, _, _))));
        assert!(matches!(t.heard.try_recv(), Ok(Msg::Loud)));
        assert!(!s.measuring());
        s.measure(true);
        assert!(s.measuring());
        s.later_message("test", || Msg::Above);
        assert!(matches!(t.heard.recv_timeout(Duration::from_secs(5)), Ok(Msg::Above)));
    }
    #[test]
    fn on_a_tour_nothing_is_listened_to_nor_asked_of_anybody() {
        let t = lines(true);
        let s = &t.services;
        s.listen(true);
        assert!(s.wanted.0[EAR].lock().unwrap().is_empty());
        // Screens whose numbers are 32 apart are two all the same.
        let (w, told) = (Wanted::default(), std::cell::RefCell::new(vec![]));
        let say = |head, on| w.say(VITALS, head, on, |on| told.borrow_mut().push(on));
        [(1, true), (33, true), (1, true), (1, false), (1, false)].into_iter().for_each(|(h, on)| say(h, on));
        assert_eq!(*told.borrow(), [true]);
        say(33, false);
        assert_eq!(*told.borrow(), [true, false]);
        s.asked();
        s.jumps("an app");
        s.update(|link| link.tell(Msg::Above));
        assert!(t.heard.recv_timeout(Duration::from_millis(30)).is_err());
    }
    #[test]
    fn what_others_are_to_know_reaches_them_and_not_us() {
        let t = lines(true);
        let (_, two) = t.services.heads().join(2, 0);
        let (_, three) = t.services.heads().join(3, 0);
        assert!(t.services.heads().many());
        t.services.tell_others(Msg::Hush);
        t.services.heads().each(Msg::Joined);
        for (screen, line) in [(2, two), (3, three)] {
            assert!(matches!(line.try_recv(), Ok(Msg::Hush)));
            assert!(matches!(line.try_recv(), Ok(Msg::Joined(n)) if n == screen));
        }
        assert!(t.heard.try_recv().is_err());
        t.services.heads().leave(2);
        t.services.heads().leave(3);
        assert!(!t.services.heads().many());
        // A head that has come anew takes the place of the old one.
        let (_, old) = t.services.heads().join(2, 0);
        let (_, new) = t.services.heads().join(2, 0);
        assert!(t.services.heads().one(2, Msg::Seen));
        assert!(old.try_recv().is_err() && matches!(new.try_recv(), Ok(Msg::Seen)));
        assert_eq!(t.services.heads().there(), [LEADS, 2]);
    }
    #[test]
    fn what_only_one_has_asked_for_is_not_told_twice() {
        for m in [
            Msg::Windows(window::Change::Front),
            Msg::Light(None),
            Msg::Paper("a".into(), None),
            Msg::Tray(vec![]),
            Msg::Pins(vec![]),
            Msg::Desk(2, 1),
            Msg::Awake(true),
            Msg::Loud,
            Msg::Counted,
            Msg::Update(Step::Looking, false),
            Msg::Write(channel().0),
            Msg::Leave,
        ] {
            assert!(m.twin().is_some_and(|t| std::mem::discriminant(&t) == std::mem::discriminant(&m)));
        }
        for m in [Msg::Files(1, vec![]), Msg::Small(1), Msg::Go(1), Msg::Ask(Ask::List), Msg::Above, Msg::Tiled(true), Msg::Unwritten, Msg::Listed(1, None)] {
            assert!(m.twin().is_none());
        }
    }
    #[test]
    fn only_a_file_that_can_be_read_as_a_whole_is_read() {
        let dir = std::env::temp_dir().join(format!("suave-test-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f");
        std::fs::write(&file, "1234").unwrap();
        assert_eq!((read_text(&file, 4).as_deref(), read_text(&file, 3)), (Some("1234"), None));
        std::fs::write(&file, [0xFF, 0xFE, 0]).unwrap();
        assert_eq!(read_text(&file, 100), None);
        // A folder is there, and is no file.
        assert_eq!(read_text(&dir, 100), None);
        // Nor is such a file written over.
        let w = Writings::new();
        assert!(!w.put_over(&file, w.next(), "text"));
        w.put_lines(&file, w.next(), "line");
        assert_eq!(std::fs::read(&file).unwrap(), [0xFF, 0xFE, 0]);
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// As with calendars.txt, where every line is a calendar.
    #[test]
    fn lines_somebody_else_has_added_stay() {
        let dir = std::env::temp_dir().join(format!("suave-test-lines-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, w) = (dir.join("calendars.txt"), Writings::new());
        let says = || std::fs::read_to_string(&file).unwrap();
        w.put_lines(&file, w.next(), "a\nb\n");
        assert!(w.settled() && says() == "a\nb\n");
        // By hand: one more. Here: one taken away and another one added.
        std::fs::write(&file, "a\nb\nby hand\n").unwrap();
        w.put_lines(&file, w.next(), "a\nc");
        assert!(w.settled());
        assert_eq!(says(), "a\nc\nby hand\n");
        // It stays there also with the next change, for nobody here has read it.
        w.put_lines(&file, w.next(), "a\n");
        w.put_lines(&file, w.next(), "a\nc\n");
        assert_eq!(says(), "a\nc\nby hand\n");
        // While somebody holds it nothing is lost, and nothing is said to be written that is not.
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 1).open(&file).unwrap();
        w.put_lines(&file, w.next(), "d\n");
        assert!(!w.settled() && says() == "a\nc\nby hand\n");
        drop(held);
        w.put_lines(&file, w.next(), "d\n");
        assert!(w.settled());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_file_somebody_else_has_changed_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("suave-test-over-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, w) = (dir.join("agenda.txt"), Writings::new());
        let says = || std::fs::read_to_string(&file).unwrap();
        // There is none yet, and then one of ours.
        assert!(w.put_over(&file, w.next(), "one"));
        assert!(w.put_over(&file, w.next(), "one two"));
        assert!(w.settled() && says() == "one two");
        // Changed by hand: it stays, and what was to be written waits.
        std::fs::write(&file, "one two by hand").unwrap();
        assert!(!w.put_over(&file, w.next(), "one two three"));
        assert!(!w.settled() && says() == "one two by hand");
        // Read, and what it says is known: now it can be.
        let (text, base) = w.look(&file, 1000);
        assert_eq!((text.as_deref(), base.as_str()), (Some("one two by hand"), "one two"));
        *w.disk.lock().unwrap() = text.unwrap();
        assert!(w.put_over(&file, w.next(), "one two by hand three"));
        assert!(w.settled() && says() == "one two by hand three");
        // A slow one that was begun before does no harm any more.
        assert!(w.put_over(&file, 1, "old") || says() == "one two by hand three");
        assert_eq!(says(), "one two by hand three");
        // Held by another program it cannot be replaced, and that is said.
        #[allow(clippy::suspicious_open_options)]
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 1).open(&file).unwrap();
        assert!(!w.put_over(&file, w.next(), "not now"));
        drop(held);
        assert!(!w.settled() && w.put_over(&file, w.next(), "now") && says() == "now");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_late_writing_never_puts_back_what_was_before() {
        let dir = std::env::temp_dir().join(format!("suave-test-list-{}", std::process::id()));
        let file = dir.join("todo.txt");
        let w = Writings { asked: AtomicU32::new(0), begun: Mutex::new(0), done: AtomicU32::new(0), disk: Mutex::new(String::new()) };
        let (one, two, three) = (w.next(), w.next(), w.next());
        w.put(&file, one, "first");
        assert!(!w.settled());
        w.put(&file, three, "third");
        w.put(&file, two, "second");
        assert!(w.settled());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "third");
        assert!(!file.with_extension("new").exists());
        assert_eq!(read_list_from(&file).as_deref(), Some("third"));
        assert_eq!(read_list_from(&dir.join("none.txt")).as_deref(), Some(""));
        std::fs::write(&file, "x".repeat(LIST_MOST as usize + 1)).unwrap();
        assert_eq!(read_list_from(&file), None);
        // One that cannot be written is not taken for written.
        let n = w.next();
        w.put(&file.join("no folder").join("todo.txt"), n, "lost");
        assert!(!w.settled());
        let n = w.next();
        w.put(&file, n, "again");
        assert!(w.settled());
        let _ = std::fs::remove_dir_all(dir);
    }
}
