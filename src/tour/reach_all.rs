//! Rounds for what the others do not reach: every word the shell can be sent, what the others never click, every key of every panel, the
//! mouse with all its buttons and the wheel over everything, the pages with much, nothing and nothing that works, and long runs of anything
//! at all. Nothing of it reaches the computer: the lines to the services are cut and held here, and what would start a program, write to
//! the clipboard or change a setting of Windows is not touched.
//!
//! The rounds, asked for by name: all-told, all-clicked, all-keys, all-hands, all-pages, all-storm.
use super::Do::*;
use super::*;
use crate::os::window::Change;
use crate::os::{light, media, net, sound, toast};
use crate::planner::{MONTH, TIMER, TODO};
use crate::sys::{Ask, Word};
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The other ends of the lines to the services, which nobody else holds.
struct Cut {
    sound: Receiver<sound::Cmd>,
    net: Receiver<net::Cmd>,
    light: Receiver<light::Cmd>,
    media: Receiver<media::Cmd>,
    toast: Receiver<toast::Cmd>,
}
/// A head that is only there to hear what is said to it.
struct Ears(Receiver<Msg>);
thread_local! {
    static CUT: RefCell<Option<Cut>> = const { RefCell::new(None) };
    static EARS: RefCell<Option<Ears>> = const { RefCell::new(None) };
    static SENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// From here on what is said to the sound, the net, the lights, the player and the notifications is heard only here.
fn cut(s: &mut Shell) {
    let ((a, sound), (b, net), (c, light), (d, media), (e, toast)) = (channel(), channel(), channel(), channel(), channel());
    (s.sys.sound, s.sys.net, s.sys.light, s.sys.media, s.sys.toast) = (a, b, c, d, e);
    CUT.set(Some(Cut { sound, net, light, media, toast }));
}
fn heard<T>(of: impl Fn(&Cut) -> &Receiver<T>) -> Vec<T> {
    CUT.with_borrow(|c| c.as_ref().map(|c| of(c).try_iter().collect()).unwrap_or_default())
}
fn sounds() -> Vec<sound::Cmd> {
    heard(|c| &c.sound)
}
fn nets() -> Vec<net::Cmd> {
    heard(|c| &c.net)
}
fn lights() -> Vec<light::Cmd> {
    heard(|c| &c.light)
}
fn medias() -> Vec<media::Cmd> {
    heard(|c| &c.media)
}
fn toasts() -> Vec<toast::Cmd> {
    heard(|c| &c.toast)
}

/// A clean start: the settings as they are made, nothing open, the lines cut.
fn begin(name: &'static str) -> Vec<Do> {
    vec![
        Round(name),
        Until(|s| !s.apps.apps.is_empty()),
        Wait(1200),
        Part(name),
        Now(|s| {
            cut(s);
            as_made(s);
            lit(s, true);
            // The desktops of this computer are none of a tour's business: with one there is nowhere to go.
            s.desks = (1, 0);
            s.show(None);
        }),
        Dress("dusk"),
        Wait(900),
    ]
}

// ---------------------------------------------------------------- made up

fn device(id: &str, name: &str, headphones: bool) -> sound::Device {
    sound::Device { id: id.into(), name: name.into(), of: "Maker Audio".into(), headphones }
}
fn voice(name: &str, volume: f32, muted: bool) -> sound::Voice {
    sound::Voice { exe: format!(r"C:\Nobody\{name}.exe"), volume, muted, active: true }
}
fn made_sound() -> sound::Sound {
    let out = sound::Line { device: "a".into(), devices: vec![device("a", "Speakers", false), device("b", "Headphones", true)], volume: 0.4, muted: false };
    let mic = sound::Line { device: "m".into(), devices: vec![device("m", "Microphone", false)], volume: 0.5, muted: false };
    sound::Sound { out, mic, voices: vec![voice("player", 0.7, false), voice("game", 0.3, false)] }
}
fn network(name: &str, secure: bool, known: bool, connected: bool) -> net::Network {
    net::Network { name: name.into(), signal: 0.7, secure, known, connected }
}
fn made_net() -> net::Net {
    let networks = vec![network("Home", true, true, true), network("Cafe", false, false, false), network("Library", true, true, false), network("Stranger", true, false, false)];
    let gadgets = vec![net::Gadget { name: "Headphones".into(), connected: true, battery: Some(70) }, net::Gadget { name: "Mouse".into(), connected: false, battery: None }];
    net::Net { online: true, name: "Home".into(), wireless: true, bars: 3, wifi: Some(true), bluetooth: Some(true), networks, gadgets, ..Default::default() }
}
/// Give the shell made-up sound and net, as if Windows had said it.
fn made(s: &mut Shell) {
    s.down = None;
    s.message(Msg::Sound(made_sound()));
    s.message(Msg::Net(made_net()));
    s.message(Msg::Light(Some(0.6)));
    s.settle();
}
fn there(s: &Shell, id: &Id) -> bool {
    s.spots.iter().any(|p| p.0 == *id)
}
/// The middle of this, in pixels.
fn pixel(s: &Shell, id: &Id) -> Option<(i32, i32)> {
    let r = s.spots.iter().rev().find(|p| p.0 == *id)?.1;
    Some(((r.cx() * s.monitor.scale) as i32, (r.cy() * s.monitor.scale) as i32))
}
fn press(s: &mut Shell, b: Button, id: &Id) -> bool {
    let Some((x, y)) = pixel(s, id) else { return false };
    s.event(Ev::Move(x, y));
    s.event(Ev::Press(b, x, y));
    s.event(Ev::Release(b, x, y));
    true
}
/// The wheel over this, one click of it; false if it is not there.
fn roll(s: &mut Shell, id: &Id, by: i32) -> bool {
    let Some((x, y)) = pixel(s, id) else { return false };
    s.event(Ev::Move(x, y));
    s.event(Ev::Wheel(by, x, y));
    true
}
fn ears(s: &Shell) {
    let (_, heard) = s.sys.heads().join(7, 0);
    EARS.set(Some(Ears(heard)));
}
fn said_to_them() -> Vec<Msg> {
    EARS.with_borrow(|e| e.as_ref().map(|e| e.0.try_iter().collect()).unwrap_or_default())
}
fn gone(s: &Shell) {
    s.sys.heads().leave(7);
    EARS.set(None);
}
/// The last list, or calendar, that the other head was sent: the word of it that was heard, and the text.
fn listed_to_them() -> Option<(u32, Option<String>)> {
    said_to_them().into_iter().rev().find_map(|m| if let Msg::Listed(n, t) = m { Some((n, t)) } else { None })
}
fn agenda_to_them() -> Option<u32> {
    said_to_them().into_iter().rev().find_map(|m| if let Msg::Agenda(n, _) = m { Some(n) } else { None })
}
fn said_now(s: &Shell) -> Option<&str> {
    s.whole.now.as_ref().map(|n| n.0.title.as_str())
}
fn tidy_news(s: &mut Shell) {
    s.whole.now = None;
    s.whole.news.clear();
    s.whole.unseen = 0;
    s.settle();
}

// ---------------------------------------------------------------- every word

fn told() -> Vec<Do> {
    let mut all = begin("all-told");
    all.extend([
        Now(|s| {
            docked(s);
            diary(s);
            made(s);
        }),
        Wait(1200),
        // -------- the windows
        Check("a title that changes is asked for again", |s| {
            docked(s);
            let w = s.wins[0].id;
            (s.before, s.prefs.title) = (w, true);
            s.message(Msg::Windows(Change::Title));
            s.wins.iter().find(|x| x.id == w).is_some_and(|x| x.title.is_empty())
        }),
        Check("without titles in the bar nothing is asked", |s| {
            docked(s);
            s.prefs.title = false;
            s.before = s.wins[0].id;
            let was = s.wins[0].title.clone();
            s.message(Msg::Windows(Change::Title));
            let same = s.wins[0].title == was;
            s.prefs.title = true;
            same
        }),
        Check("a window that asks for attention is known by its app", |s| {
            (s.front, s.before) = (0, 0);
            s.message(Msg::Windows(Change::Flash(NOBODY + 4)));
            s.dock.calling(&usual(s, "Notepad")) == Some(NOBODY + 4)
        }),
        Check("the one in front asks for nothing", |s| {
            s.front = NOBODY + 3;
            s.message(Msg::Windows(Change::Flash(NOBODY + 3)));
            let none = s.dock.calling(&usual(s, "Terminal")).is_none();
            s.front = 0;
            none
        }),
        Now(|s| {
            docked(s);
            s.message(Msg::Windows(Change::Went(NOBODY + 999)));
        }),
        Wait(600),
        Check("one that was never listed goes without a look", |s| s.wins.iter().any(|w| w.id >= NOBODY)),
        Now(|s| s.message(Msg::Windows(Change::List))),
        Wait(700),
        Check("a change of the windows is looked at a moment later", |s| !s.wins.iter().any(|w| w.id >= NOBODY)),
        Check("another window in front is looked at at once", |s| {
            docked(s);
            s.message(Msg::Windows(Change::Front));
            !s.wins.iter().any(|w| w.id >= NOBODY)
        }),
        // -------- apps, icons, pins
        Check("a new list of apps is taken over, with the pins that are its own", |s| {
            let old = s.apps.clone();
            let mut new = old.clone();
            new.apps.push(crate::os::apps::App { id: "tour.new".into(), name: "Aaa new".into(), exe: String::new() });
            new.own = Some(vec!["tour.new".into()]);
            s.dock.pins = None;
            s.message(Msg::Apps(new));
            let taken = s.apps.apps.iter().any(|a| a.id == "tour.new") && s.apps.pins == ["tour.new"];
            s.dock.pins = None;
            s.message(Msg::Apps(old));
            taken && !s.apps.apps.iter().any(|a| a.id == "tour.new")
        }),
        Check("an icon that is not to be had is remembered as none, one that is found is kept", |s| {
            s.message(Msg::Icon("tour.none".into(), None));
            s.message(Msg::Icon("tour.dot".into(), Some(Picture { w: 4, h: 4, bgra: vec![255; 64] })));
            matches!(s.icons.get("tour.none"), Some(None)) && matches!(s.icons.get("tour.dot"), Some(Some(_)))
        }),
        Check("pins from another screen are the pins here", |s| {
            let was = s.own_pins();
            let new = vec![usual(s, "Paint"), usual(s, "Terminal")];
            s.message(Msg::Pins(new.clone()));
            let taken = s.own_pins() == new && s.apps.pins == new;
            s.message(Msg::Pins(was));
            taken
        }),
        Check("the row that is told keeps its order here", |s| {
            docked(s);
            let mut row = s.tasks.clone();
            let n = row.len();
            row.swap(n - 1, n - 2);
            let told: Vec<String> = row.iter().map(|t| t.id.clone()).collect();
            s.message(Msg::Row(row));
            let here: Vec<String> = s.tasks.iter().map(|t| t.id.clone()).collect();
            docked(s);
            here == told
        }),
        // -------- the sound
        Check("what the sound is said to be is what is shown", |s| {
            s.down = None;
            s.message(Msg::Sound(made_sound()));
            s.sound == made_sound() && s.shown_volume.goal == 0.4
        }),
        Check("under the hand the volume stays where the hand has it", |s| {
            s.down = Some(Id::Volume);
            let mut other = made_sound();
            other.out.volume = 0.9;
            s.message(Msg::Sound(other));
            s.down = None;
            s.sound.out.volume == 0.4
        }),
        Check("so does the microphone, loud or off", |s| {
            s.down = Some(Id::Mic);
            let mut other = made_sound();
            (other.mic.volume, other.mic.muted) = (0.9, true);
            s.message(Msg::Sound(other));
            s.down = None;
            (s.sound.mic.volume, s.sound.mic.muted) == (0.5, false)
        }),
        Check("a program under the hand keeps its place and its loudness", |s| {
            s.down = Some(Id::App(0));
            let mut other = made_sound();
            other.voices.reverse();
            other.voices[1].volume = 0.1;
            s.message(Msg::Sound(other));
            s.down = None;
            s.sound.voices[0].exe.ends_with("player.exe") && s.sound.voices[0].volume == 0.7
        }),
        Check("and if it has ended, the hand holds nothing", |s| {
            s.down = Some(Id::App(0));
            let mut other = made_sound();
            other.voices.remove(0);
            s.message(Msg::Sound(other));
            s.down.is_none() && s.sound.voices.len() == 1
        }),
        Check("a louder sound from elsewhere shows the level in the bar", |s| {
            made(s);
            s.level_d.set(0.0);
            s.level_d.go(0.0);
            let mut louder = made_sound();
            louder.out.volume = 0.8;
            s.message(Msg::Sound(louder));
            s.level_d.goal > 0.0
        }),
        Check("one that another screen has changed itself does not", |s| {
            made(s);
            s.level_d.set(0.0);
            s.level_d.go(0.0);
            s.message(Msg::Loud);
            let mut louder = made_sound();
            louder.out.volume = 0.9;
            s.message(Msg::Sound(louder));
            s.level_d.goal == 0.0 && s.sound.out.volume == 0.9
        }),
        // -------- the other heads
        Check("a head that joins is told how things stand", |s| {
            ears(s);
            s.message(Msg::Joined(7));
            let said = said_to_them();
            said.iter().any(|m| matches!(m, Msg::Row(r) if *r == s.tasks))
                && said.iter().any(|m| matches!(m, Msg::Pins(p) if *p == s.own_pins()))
                && said.iter().any(|m| matches!(m, Msg::Tone(h, _) if *h == s.hue))
                && said.iter().any(|m| matches!(m, Msg::Sound(x) if *x == s.sound))
        }),
        Check("what it says about the list is heard, and answered with the number of its word", |s| {
            let base = s.planner.list.written();
            let text = format!("{base}- [ ] from the other screen\n");
            s.message(Msg::List(Word(7, 3), base, text));
            listed(s).iter().any(|t| t == "from the other screen")
        }),
        Wait(1500),
        Now(|s| {
            said_to_them();
            s.message(Msg::Ask(Ask::List));
        }),
        Wait(900),
        Check("and it is told the list with that number", |_| listed_to_them().is_some_and(|(n, t)| n == 3 && t.is_some_and(|t| t.contains("from the other screen")))),
        Check("a head that has gone and come again counts from nothing", |s| {
            s.message(Msg::Parted(7, true));
            said_to_them();
            s.message(Msg::Ask(Ask::List));
            listed_to_them().is_some_and(|(n, _)| n == 0)
        }),
        Check("an answer to an older word is passed over", |s| {
            let was = listed(s);
            s.message(Msg::Listed(u32::MAX, Some("- [ ] stale\n".into())));
            listed(s) == was
        }),
        Check("one to the last word is taken", |s| {
            s.message(Msg::Listed(0, Some("- [ ] fresh\n".into())));
            listed(s).iter().any(|t| t == "fresh")
        }),
        Check("events from the other head are taken over", |s| {
            s.message(Msg::Book(Word(7, 5), String::new(), "2030-05-04 09:00 said elsewhere\n".into()));
            titles(s).iter().any(|t| t == "said elsewhere")
        }),
        Wait(1500),
        Now(|s| {
            said_to_them();
            s.message(Msg::Ask(Ask::Diary));
        }),
        Wait(1200),
        Check("and it is told the calendar with that number", |_| agenda_to_them() == Some(5)),
        Check("a list of calendars from the other head is taken", |s| {
            let file = crate::os::home().join("holidays.ics").display().to_string();
            s.message(Msg::Feeds(Word(7, 6), format!("4\thidden\tElsewhere\t{file}\n")));
            s.diary.feeds.len() == 1 && s.diary.feeds[0].hidden && s.diary.feeds[0].colour == 4 && s.diary.feeds[0].called() == "Elsewhere"
        }),
        Check("what is not written yet is written when asked", |s| {
            s.planner.list = List::default();
            s.add_task("written at once");
            let (tx, rx) = channel::<()>();
            s.message(Msg::Write(tx));
            let done = matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
            done && (!s.planner.kept || on_disk().contains("written at once"))
        }),
        Now(|s| gone(s)),
        // -------- clocks
        Check("a timer that was started elsewhere runs here", |s| {
            let now = Instant::now();
            let t = crate::base::clockwork::Timer::start(600, now);
            s.message(Msg::Clocks(Some(t), Default::default()));
            s.planner.timer == Some(t) && s.planner.timer.is_some_and(|t| t.running())
        }),
        Check("and one that has run out there rings here", |s| {
            let now = Instant::now();
            let mut t = crate::base::clockwork::Timer::start(1, now - Duration::from_secs(5));
            t.pause(now);
            s.message(Msg::Clocks(Some(t), Default::default()));
            true
        }),
        Wait(400),
        Check("with a note that says so", |s| said_now(s) == Some("Time is up")),
        Check("hushed elsewhere it is quiet here as well", |s| {
            s.message(Msg::Hush);
            s.whole.now.is_none()
        }),
        Check("a timer that was put away elsewhere is gone", |s| {
            s.message(Msg::Clocks(None, Default::default()));
            s.planner.timer.is_none()
        }),
        // -------- notifications
        Check("notifications put away elsewhere are put away here", |s| {
            tidy_news(s);
            s.message(Msg::Toast(Event::All(vec![note(1, "Ana", "one"), note(2, "Ana", "two")])));
            let two = s.whole.news.len() == 2;
            s.message(Msg::Away(Some(Box::new(note(1, "Ana", "one")))));
            let one = s.whole.news.len() == 1 && toasts().iter().any(|c| matches!(c, toast::Cmd::Dismiss(1)));
            s.message(Msg::Away(None));
            two && one && s.whole.news.is_empty() && toasts().iter().any(|c| matches!(c, toast::Cmd::Clear))
        }),
        Check("seen elsewhere, nothing is unread and nothing hangs here", |s| {
            s.message(Msg::Toast(Event::New(note(3, "Ana", "three"))));
            let had = s.whole.unseen > 0;
            s.message(Msg::Seen);
            had && s.whole.unseen == 0 && s.whole.now.is_none()
        }),
        Check("watched coming in elsewhere, it is read but stays", |s| {
            s.message(Msg::Toast(Event::New(note(4, "Ana", "four"))));
            s.message(Msg::Counted);
            s.whole.unseen == 0 && s.whole.now.is_some()
        }),
        Check("without the permission the page knows it was refused", |s| {
            tidy_news(s);
            s.message(Msg::Toast(Event::Refused));
            let refused = s.whole.refused;
            s.whole.refused = false;
            refused
        }),
        Check("that windows tile is said", |s| {
            s.message(Msg::Tiled(true));
            let on = said_now(s).map(str::to_owned);
            s.message(Msg::Tiled(false));
            let off = said_now(s).map(str::to_owned);
            tidy_news(s);
            on.is_some() && off.is_some() && on != off
        }),
        Check("Explorer running out of room is said once", |s| {
            s.message(Msg::Crowded(4321));
            let first = said_now(s) == Some("The wallpaper may turn black");
            s.whole.now = None;
            s.message(Msg::Crowded(4321));
            first && s.whole.now.is_none()
        }),
        Check("a new Explorer is told of", |s| {
            s.message(Msg::Anew(crate::os::explorer::Done::Anew));
            let new = said_now(s) == Some("Explorer is new");
            s.message(Msg::Anew(crate::os::explorer::Done::Failed));
            new && said_now(s) == Some("Explorer could not be started anew")
        }),
        Check("one that was too busy can be asked for again", |s| {
            s.message(Msg::Anew(crate::os::explorer::Done::AtWork));
            let busy = said_now(s) == Some("Explorer is copying files");
            s.message(Msg::Crowded(4321));
            let again = said_now(s) == Some("The wallpaper may turn black");
            tidy_news(s);
            busy && again
        }),
        Check("an update that did not work is said, with why", |s| {
            s.message(Msg::Setup(Box::new(crate::newer::Since { failed: Some("The file is in use".into()), new: None })));
            let ok = said_now(s) == Some("The update did not work") && matches!(s.newer.step, Step::Failed(None, "The file is in use"));
            tidy_news(s);
            ok
        }),
        Check("and a new version, with what it brought", |s| {
            s.message(Msg::Setup(Box::new(crate::newer::Since { failed: None, new: Some(vec!["Tiles".into(), "Weather".into()]) })));
            let ok = s.whole.now.as_ref().is_some_and(|n| n.0.title.ends_with("is here") && n.0.body == "Tiles\nWeather");
            tidy_news(s);
            s.newer.step = Step::Rest;
            ok
        }),
        Check("the file of the list not being writable is said after some tries", |s| {
            for _ in 0..5 {
                s.message(Msg::NotesUnwritten);
                if s.whole.now.is_some() {
                    return false;
                }
            }
            s.message(Msg::NotesUnwritten);
            said_now(s) == Some("Not written down")
        }),
        Check("and that of the calendar", |s| {
            tidy_news(s);
            for _ in 0..6 {
                s.message(Msg::Unwritten);
            }
            s.whole.now.is_some()
        }),
        Now(tidy_news),
        // -------- the rest of it
        Check("how many desktops there are is taken over", |s| {
            s.message(Msg::Desk(3, 1));
            let taken = s.desks == (3, 1);
            s.message(Msg::Desk(1, 0));
            taken && s.desks == (1, 0)
        }),
        Check("the colour of the wallpaper of another screen is taken", |s| {
            let was = (s.hue, s.strength);
            s.message(Msg::Tone(123.0, 0.5));
            let taken = (s.hue, s.strength) == (123.0, 0.5);
            s.message(Msg::Tone(was.0, was.1));
            taken
        }),
        Check("with nothing flying, a new stage above changes nothing", |s| {
            s.rest();
            s.message(Msg::Above);
            true
        }),
        Check("awake no longer is taken over", |s| {
            s.awake = true;
            s.message(Msg::Awake(false));
            !s.awake
        }),
        Check("whether it can hibernate is remembered", |s| {
            s.message(Msg::Hibernate(true));
            let can = s.ending.hibernate == Some(true);
            s.message(Msg::Hibernate(false));
            can && s.ending.hibernate == Some(false)
        }),
        Check("the keyboard layouts are taken over", |s| {
            let of = |id: u32, short: &str| Tongue { id, short: short.into(), land: "XX".into(), name: short.into(), keys: String::new() };
            s.message(Msg::Tongues(vec![of(1, "EN"), of(2, "DE")]));
            let two = s.items.tongues.len() == 2 && s.tongue_now().is_some_and(|t| t.short == "EN");
            s.message(Msg::Tongues(vec![]));
            two && s.items.tongues.is_empty()
        }),
        Check("the night light is taken over, and that there is none", |s| {
            s.message(Msg::Night(Some(crate::os::night::Night { on: true, warmth: 0.3 })));
            let on = s.current.night.is_some_and(|n| n.on && n.warmth == 0.3);
            s.message(Msg::Night(None));
            on && s.current.night.is_none()
        }),
        Check("found files of an older question are passed over", |s| {
            s.show(Some(Panel::Start));
            ask(s, "zzqx");
            let found = vec![crate::os::files::File { name: "zzqx old.txt".into(), path: r"C:\Nobody\zzqx old.txt".into(), folder: false }];
            s.message(Msg::Files(u64::MAX, found));
            !s.hits.iter().any(|h| matches!(h.what, What::File(_)))
        }),
        Check("what was chosen for a calendar is added, none leaves all as it was", |s| {
            s.show(None);
            let was = s.diary.feeds.len();
            s.message(Msg::Chosen(None));
            let same = s.diary.feeds.len() == was;
            // A file is only written where the tour has a home of its own.
            if !s.diary.kept {
                return false;
            }
            let file = crate::os::home().join("chosen.ics");
            let _ = std::fs::create_dir_all(crate::os::home());
            let _ = std::fs::write(&file, "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n");
            s.message(Msg::Chosen(Some(file.display().to_string())));
            same && s.diary.feeds.len() == was + 1
        }),
        Now(|s| s.show(None)),
        Check("another computer's calendar file that has been read is taken in", |s| {
            let Some(source) = s.diary.feeds.first().map(|f| f.source.clone()) else { return false };
            let cal = crate::base::ical::parse(b"BEGIN:VCALENDAR\r\nX-WR-CALNAME:Far away\r\nEND:VCALENDAR\r\n").map(std::sync::Arc::new);
            s.message(Msg::Far(Box::new((source, cal, 42, None))));
            s.diary.feeds[0].cal.is_some() && s.diary.feeds[0].fetched == 42 && s.diary.feeds[0].failed.is_none()
        }),
        Check("and one of a calendar that is not in the list is passed over", |s| {
            let n = s.diary.feeds.len();
            let Ok(other) = crate::os::feeds::Source::read(r"C:\Nobody\other.ics") else { return false };
            s.message(Msg::Far(Box::new((other, None, 1, Some("Cannot be read")))));
            s.diary.feeds.len() == n && s.diary.feeds[0].failed.is_none()
        }),
        Check("an address that does not answer keeps its last copy, and says why", |s| {
            let Some(source) = s.diary.feeds.first().map(|f| f.source.clone()) else { return false };
            s.message(Msg::Fetched(Box::new(crate::agenda::Fetched { source, got: Err("It does not answer") })));
            s.diary.feeds[0].failed == Some("It does not answer")
        }),
        Check("and when it answers again, all is well", |s| {
            let Some(source) = s.diary.feeds.first().map(|f| f.source.clone()) else { return false };
            let Some(cal) = crate::base::ical::parse(b"BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n") else { return false };
            s.message(Msg::Fetched(Box::new(crate::agenda::Fetched { source, got: Ok(std::sync::Arc::new(cal)) })));
            s.diary.feeds[0].failed.is_none() && s.diary.feeds[0].fetched > 42
        }),
        Check("the time zones that came are kept for the field", |s| {
            s.message(Msg::Zones(vec![crate::os::zones::Choice { key: "Tokyo Standard Time".into(), shown: "Osaka, Sapporo, Tokyo".into() }]));
            s.diary.choices.len() == 1
        }),
        Check("what was left to be pinned is pinned, once", |s| {
            let was = s.own_pins();
            let asked = vec![r"C:\Windows\System32\cmd.exe".to_string()];
            s.message(Msg::Asked(asked.clone()));
            let more = s.own_pins().len() == was.len() + 1;
            s.message(Msg::Asked(asked));
            let once = s.own_pins().len() == was.len() + 1;
            s.message(Msg::Pins(was));
            more && once
        }),
        Wait(900),
        Check("and it all comes to rest", |s| !s.busy()),
    ]);
    all
}

// ---------------------------------------------------------------- what the others never click

fn at_page(s: &mut Shell, p: Page) {
    s.turn(None, false);
    s.quick(p);
    made(s);
}
fn clicked() -> Vec<Do> {
    let mut all = begin("all-clicked");
    all.extend([
        Now(made),
        Now(|s| at_page(s, Page::Sound)),
        Wait(900),
        Check("the other output can be chosen", |s| {
            sounds();
            s.poke(&Id::Output(1)) && s.sound.out.device == "b" && sounds().iter().any(|c| matches!(c, sound::Cmd::Out(d) if d == "b"))
        }),
        Check("the loudspeaker is switched off and on", |s| {
            let off = s.poke(&Id::Mute) && s.sound.out.muted && sounds().contains(&sound::Cmd::Mute(true));
            off && s.poke(&Id::Mute) && !s.sound.out.muted && sounds().contains(&sound::Cmd::Mute(false))
        }),
        Check("and the microphone", |s| {
            let off = s.poke(&Id::MicMute) && s.sound.mic.muted && sounds().contains(&sound::Cmd::MicMute(true));
            off && s.poke(&Id::MicMute) && !s.sound.mic.muted
        }),
        Check("one program can be silenced", |s| {
            s.poke(&Id::AppMute(1)) && s.sound.voices[1].muted && sounds().iter().any(|c| matches!(c, sound::Cmd::VoiceMute(e, true) if e.ends_with("game.exe")))
        }),
        Check("and pulled quieter", |s| {
            pull(s, Id::App(0), 0.25) && sounds().iter().any(|c| matches!(c, sound::Cmd::Voice(e, v) if e.ends_with("player.exe") && (*v - 0.25).abs() < 0.03))
        }),
        Check("the microphone can be pulled", |s| pull(s, Id::Mic, 0.8) && sounds().iter().any(|c| matches!(c, sound::Cmd::MicVolume(v) if (*v - 0.8).abs() < 0.03))),
        Check("and the volume", |s| {
            pull(s, Id::Volume, 0.65) && (s.sound.out.volume - 0.65).abs() < 0.02 && sounds().iter().any(|c| matches!(c, sound::Cmd::Volume(v) if (*v - 0.65).abs() < 0.03))
        }),
        Now(|s| at_page(s, Page::Main)),
        Wait(900),
        Check("the brightness can be pulled", |s| {
            lights();
            pull(s, Id::Light, 0.3) && lights().iter().any(|c| matches!(c, light::Cmd::Set(v) if (*v - 0.3).abs() < 0.03))
        }),
        Check("the wifi tile switches the radio off and on", |s| {
            nets();
            if s.net.wifi != Some(true) {
                return false;
            }
            let off = s.poke(&Id::Wifi) && s.net.wifi == Some(false) && nets().iter().any(|c| matches!(c, net::Cmd::Wifi(false)));
            off && s.poke(&Id::Wifi) && s.net.wifi == Some(true) && nets().iter().any(|c| matches!(c, net::Cmd::Wifi(true)))
        }),
        Check("and the bluetooth tile", |s| {
            if s.net.bluetooth != Some(true) {
                return false;
            }
            let off = s.poke(&Id::Bluetooth) && s.net.bluetooth == Some(false) && nets().iter().any(|c| matches!(c, net::Cmd::Bluetooth(false)));
            off && s.poke(&Id::Bluetooth) && s.net.bluetooth == Some(true)
        }),
        Now(|s| at_page(s, Page::Net)),
        Wait(900),
        Check("the network in use is left", |s| {
            nets();
            s.poke(&Id::Join(0)) && nets().iter().any(|c| matches!(c, net::Cmd::Leave))
        }),
        Check("an open one is joined", |s| s.poke(&Id::Join(1)) && nets().iter().any(|c| matches!(c, net::Cmd::Join(n) if n == "Cafe"))),
        Check("so is a known one", |s| s.poke(&Id::Join(2)) && nets().iter().any(|c| matches!(c, net::Cmd::Join(n) if n == "Library"))),
        Check("a password is not asked for here: that one is Windows' business", |s| {
            s.poke(&Id::Join(3)) && !nets().iter().any(|c| matches!(c, net::Cmd::Join(_))) && s.open.is_none()
        }),
        Check("a row that is no longer there does nothing", |s| {
            nets();
            sounds();
            s.act(Id::Join(40));
            s.act(Id::Output(40));
            s.act(Id::AppMute(40));
            nets().is_empty() && sounds().is_empty()
        }),
        // -------- a song
        Music(true),
        Wait(400),
        Now(|s| {
            s.show(Some(Panel::Home));
            medias();
        }),
        Wait(900),
        Check("the song is stopped and started", |s| {
            let stopped = s.poke(&Id::Play) && s.track.as_ref().is_some_and(|t| !t.playing);
            stopped && s.poke(&Id::Play) && s.track.as_ref().is_some_and(|t| t.playing) && medias().len() == 2
        }),
        Check("the one before and the next are asked for", |s| {
            s.poke(&Id::Previous) && s.poke(&Id::Next) && {
                let asked = medias();
                matches!(asked[..], [media::Cmd::Previous, media::Cmd::Next])
            }
        }),
        Check("the line of the song is pulled to where it should go on", |s| {
            medias();
            pull(s, Id::Seek, 0.5) && medias().iter().any(|c| matches!(c, media::Cmd::Seek(t) if (*t - 107.0).abs() < 6.0))
        }),
        Music(false),
        Now(|s| s.show(None)),
        Wait(600),
        // -------- pages and notes
        Now(|s| {
            s.newer.step = Step::Rest;
            at_page(s, Page::About);
        }),
        Wait(900),
        Check("the button of the about page looks for a new one", |s| s.poke(&Id::Update) && s.newer.step == Step::Looking),
        Now(|s| {
            s.newer.step = Step::Rest;
            at_page(s, Page::Blue);
        }),
        Wait(900),
        Check("the way to more of Windows' own closes the panel", |s| s.poke(&Id::More) && s.open.is_none()),
        Check("who listens is shown with the sound", |s| {
            s.act(Id::Listening);
            s.open == Some(Panel::Quick) && s.page == Page::Sound
        }),
        Check("a note that was said by Suave is only put away when clicked", |s| {
            s.turn(None, false);
            tidy_news(s);
            s.message(Msg::Toast(Event::New(Toast { source: "suave:tour".into(), ..note(9, "Ana", "nine") })));
            s.settle();
            true
        }),
        Wait(900),
        Check("it can be clicked", |s| s.poke(&Id::News) && s.open.is_none()),
        Check("the session screen opens from its button, and leaves again with Escape", |s| {
            s.show(Some(Panel::Quick));
            true
        }),
        Wait(900),
        Check("the power button", |s| s.poke(&Id::Power) && s.open == Some(Panel::Session)),
        Wait(700),
        Check("what ends the day asks first, and on a tour does nothing after", |s| {
            let ids = [Id::Sleep, Id::Restart, Id::Off, Id::SignOut];
            ids.into_iter().all(|id| {
                s.act(id.clone());
                let asked = s.armed.as_ref().is_some_and(|a| a.0 == id);
                // A second click at once is taken for a slip.
                s.act(id.clone());
                let waits = s.armed.as_ref().is_some_and(|a| a.0 == id);
                s.armed = Some((id.clone(), Instant::now() + Duration::from_secs(1)));
                s.act(id);
                asked && waits && s.armed.is_none() && s.open == Some(Panel::Session)
            })
        }),
        Check("Escape", |s| {
            key(s, ESCAPE);
            s.open.is_none()
        }),
        Wait(900),
        // -------- the menus: each line, and nothing of this computer is started by any
        Check("every line of the menu of the bar leads where it says, and on a tour starts nothing", |s| {
            use Deed::*;
            [BarSettings, Power, Quiet, ShowDesktop, Run, TaskManager, Settings, Explorer, Devices, Disks, Apps, Terminal].into_iter().all(|deed| {
                s.turn(None, false);
                s.bar_menu(Menu::Mark, 40.0);
                let quiet = s.prefs.quiet;
                s.barmenu_row(Row::Bar(deed));
                let went = match deed {
                    BarSettings => s.open == Some(Panel::Quick) && s.page == Page::Bar,
                    Power => s.open == Some(Panel::Session),
                    Quiet => s.open.is_none() && s.prefs.quiet != quiet,
                    _ => s.open.is_none() && s.starting.is_none(),
                };
                if deed == Quiet {
                    s.set(Opt::Quiet, 0);
                }
                if !went {
                    println!("{deed:?} left {:?}", s.open);
                }
                went && s.menu.done == Some(deed)
            })
        }),
        Now(|s| {
            s.turn(None, false);
            docked(s);
            recent(s);
            s.near = true;
            s.settle();
        }),
        Wait(1500),
        Check("the right button on an icon of the dock is its menu", |s| {
            menu_of(s, "File Explorer");
            s.open == Some(Panel::Menu)
        }),
        Now(recent),
        Wait(700),
        Check("in it the arrows walk the lines and Enter takes one: the first window", |s| {
            let app = usual(s, "File Explorer");
            let rows = s.bud_rows(&app);
            let Some(at) = rows.iter().position(|r| matches!(r, Row::Window(0))) else { return false };
            for _ in 0..rows.len() {
                if s.dock.sel == Some(rows[at]) {
                    break;
                }
                key(s, VK_DOWN.0);
            }
            key(s, ENTER);
            s.open.is_none()
        }),
        Wait(700),
        Check("each of the other lines is taken and closes it, and starts nothing on a tour", |s| {
            let app = usual(s, "File Explorer");
            let acts = [Row::Recent(0), Row::Act(Act::New), Row::Act(Act::Admin), Row::Act(Act::Folder)];
            acts.into_iter().all(|row| {
                s.bud_open(&app, true);
                recent(s);
                s.open = Some(Panel::Menu);
                s.bud_row(row);
                let went = s.open.is_none() && s.starting.is_none();
                if !went {
                    println!(
                        "{row:?}: open {:?}, shown {:?}, up {}, jumps {}",
                        s.open,
                        s.dock.shown.as_ref().map(|x| x.menu),
                        s.dock.up,
                        s.dock.jumps.as_ref().map_or(0, |j| j.1.len())
                    );
                }
                went
            })
        }),
        Check("pinned or not is turned round by its line", |s| {
            let app = usual(s, "Notepad");
            let was = s.pinned(&app);
            s.bud_open(&app, true);
            s.bud_row(Row::Act(Act::Pin));
            let turned = s.pinned(&app) != was;
            s.bud_open(&app, true);
            s.bud_row(Row::Act(Act::Pin));
            turned && s.pinned(&app) == was
        }),
        Check("closing all of an app's windows closes all of them", |s| {
            let app = usual(s, "File Explorer");
            let has = s.wins.iter().filter(|w| s.apps.owner(&w.app, &w.exe) == app).count();
            s.bud_open(&app, true);
            s.bud_row(Row::Act(Act::Close));
            has == 2 && !s.wins.iter().any(|w| s.apps.owner(&w.app, &w.exe) == app)
        }),
        Now(|s| {
            s.near = false;
            s.turn(None, false);
        }),
        Wait(900),
        // -------- what Enter does in the search: only what stays within Suave is picked
        Now(|s| {
            s.planner.list = List::default();
            s.planner.timer = None;
            s.show(Some(Panel::Start));
        }),
        Wait(900),
        Check("a timer is started from the search", |s| {
            pick_typed(s, "timer 7", |w| matches!(w, What::Timer(420))) && s.planner.timer.is_some_and(|t| t.running()) && s.open.is_none()
        }),
        Now(|s| {
            s.planner.timer = None;
            s.show(Some(Panel::Start));
        }),
        Wait(600),
        Check("the stopwatch too", |s| pick_typed(s, "stopwatch", |w| matches!(w, What::Stopwatch)) && s.planner.watch.running()),
        Now(|s| s.show(Some(Panel::Start))),
        Wait(600),
        Check("a line for the list", |s| pick_typed(s, "todo water the plants", |w| matches!(w, What::Todo(_))) && listed(s) == ["water the plants"]),
        Check("that it was added is said", |s| said_now(s) == Some("Added to your list")),
        Now(|s| {
            tidy_news(s);
            s.show(Some(Panel::Start));
        }),
        Wait(600),
        Check("an event for the calendar", |s| pick_typed(s, "event picked here tomorrow 10:00", |w| matches!(w, What::Event(_))) && titles(s).iter().any(|t| t == "picked here")),
        Now(|s| {
            tidy_news(s);
            s.show(Some(Panel::Start));
        }),
        Wait(600),
        Check("a day opens the calendar at it", |s| pick_typed(s, "next friday", |w| matches!(w, What::Day(_))) && s.open == Some(Panel::Home) && s.diary.chosen.is_some()),
        Now(|s| s.show(None)),
        Wait(900),
        Check("and it all comes to rest", |s| !s.busy()),
    ]);
    all
}
/// Type this into the search, and take the answer of this kind with Enter. Nothing else is ever taken: an app or a file would be
/// started by it, and a sum would go to the clipboard.
fn pick_typed(s: &mut Shell, typed: &str, kind: fn(&What) -> bool) -> bool {
    ask(s, typed);
    let Some(k) = s.hits.iter().position(|h| kind(&h.what)) else {
        println!("{typed:?} gives {:?}", s.hits);
        return false;
    };
    s.sel = Some(k);
    key(s, ENTER);
    true
}

// ---------------------------------------------------------------- every key

fn keyed(s: &mut Shell, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
    match s.open {
        Some(Panel::Home) => s.planner_key(k, ctrl, shift),
        Some(Panel::Sheet) => s.sheet_key(k, ctrl, shift),
        Some(Panel::Start) => s.start_key(k, ctrl, shift),
        _ => key(s, k.0),
    }
}
fn caret(f: &Field) -> usize {
    f.caret
}
fn global(s: &mut Shell, k: Key) {
    s.message(Msg::Key(k));
}
fn keys() -> Vec<Do> {
    let mut all = begin("all-keys");
    all.extend([
        Now(|s| {
            docked(s);
            diary(s);
            made(s);
        }),
        Wait(900),
        // -------- the keys that are ours wherever one is
        Check("the Windows key opens the search, and again closes it", |s| {
            global(s, Key::Win);
            let open = s.open == Some(Panel::Start);
            global(s, Key::Win);
            open && s.open.is_none()
        }),
        Check("Win+S as well", |s| {
            global(s, Key::Search);
            let open = s.open == Some(Panel::Start);
            global(s, Key::Search);
            open && s.open.is_none()
        }),
        Check("Win+A shows quick settings", |s| {
            global(s, Key::Quick);
            s.open == Some(Panel::Quick) && s.page == Page::Main
        }),
        Check("Win+N the notifications", |s| {
            global(s, Key::News);
            s.open == Some(Panel::Quick) && s.page == Page::News
        }),
        Check("Win+/ the sheet of keys", |s| {
            global(s, Key::Sheet);
            s.open == Some(Panel::Sheet)
        }),
        Now(|s| s.show(None)),
        Wait(600),
        Check("Win+X the menu of the bar, with a line chosen", |s| {
            global(s, Key::Menu);
            s.open == Some(Panel::Bar) && s.menu.sel.is_some()
        }),
        Wait(600),
        Check("in it the arrows and Tab go through the lines, and round", |s| {
            let first = s.menu.sel;
            key(s, VK_DOWN.0);
            let second = s.menu.sel;
            key(s, VK_UP.0);
            let back = s.menu.sel == first;
            let n = s.barmenu_rows().len();
            (0..n * 2).for_each(|_| key(s, VK_TAB.0));
            back && second != first && s.menu.sel.is_some()
        }),
        Check("Win+X once more closes it", |s| {
            global(s, Key::Menu);
            s.open.is_none()
        }),
        Check("a key for an app that is not there does nothing", |s| {
            global(s, Key::More(40));
            global(s, Key::App(40));
            s.open.is_none() && s.starting.is_none()
        }),
        Check("the keys of the loudspeaker", |s| {
            sounds();
            let was = s.sound.out.volume;
            global(s, Key::Louder);
            let louder = s.sound.out.volume > was;
            global(s, Key::Quieter);
            global(s, Key::Quieter);
            let quieter = s.sound.out.volume < was;
            global(s, Key::Mute);
            let muted = s.sound.out.muted;
            global(s, Key::Mute);
            louder && quieter && muted && !s.sound.out.muted && sounds().len() == 5
        }),
        Now(|s| global(s, Key::Tile(crate::tiles::Do::Fill))),
        Check("Win+T says that windows tile, and then that they no longer do", |s| {
            tidy_news(s);
            global(s, Key::Tiling);
            let on = s.prefs.tile && s.whole.now.is_some();
            global(s, Key::Tiling);
            let off = !s.prefs.tile;
            tidy_news(s);
            on && off
        }),
        // -------- Alt+Tab
        Now(|s| {
            docked(s);
            s.near = false;
        }),
        Wait(600),
        Check("Alt+Tab, and on", |s| {
            global(s, Key::Next);
            let at = |s: &Shell| s.whole.switch.as_ref().map(|w| w.at);
            let first = at(s);
            global(s, Key::Next);
            let second = at(s);
            global(s, Key::Back);
            first.is_some() && second != first && at(s) == first
        }),
        Wait(500),
        Check("the arrows go on as well", |s| {
            let at = |s: &Shell| s.whole.switch.as_ref().map(|w| w.at);
            let was = at(s);
            global(s, Key::Step(1, 0));
            let right = at(s) != was;
            global(s, Key::Step(-1, 0));
            let back = at(s) == was;
            global(s, Key::Step(0, 1));
            right && back && s.whole.switch.is_some()
        }),
        Check("W closes the one that is chosen", |s| {
            let n = s.whole.switch.as_ref().map_or(0, |w| w.all.len());
            global(s, Key::Close);
            n > 1 && s.whole.switch.as_ref().is_some_and(|w| w.all.len() == n - 1)
        }),
        Check("until none is left and it goes", |s| {
            (0..12).for_each(|_| global(s, Key::Close));
            s.whole.switch.is_none()
        }),
        Check("an arrow without the switcher is nothing", |s| {
            global(s, Key::Step(1, 0));
            global(s, Key::Choose);
            global(s, Key::Close);
            s.whole.switch.is_none()
        }),
        Check("letting Alt go chooses", |s| {
            docked(s);
            s.near = false;
            global(s, Key::Next);
            global(s, Key::Choose);
            s.whole.switch.is_none()
        }),
        Check("and Win+Tab shows the desktops and takes them back", |s| {
            global(s, Key::Overview);
            let up = s.over_up();
            global(s, Key::Overview);
            up && !s.over.as_ref().is_some_and(|o| o.up())
        }),
        Wait(1200),
        // -------- the sheet of keys
        Now(|s| s.show(Some(Panel::Sheet))),
        Wait(900),
        Check("typing on the sheet finds", |s| {
            typed(s, "tile");
            let some = found(s);
            typed(s, "zzzz");
            some > 0 && found(s) == 0
        }),
        Check("Backspace, Home, Delete and the arrows edit what was typed", |s| {
            typed(s, "abc");
            keyed(s, VK_LEFT, false, false);
            keyed(s, VK_BACK, false, false);
            let one = s.sheet.query.text == "ac";
            keyed(s, VK_HOME, false, false);
            keyed(s, VK_DELETE, false, false);
            let two = s.sheet.query.text == "c";
            keyed(s, VK_END, false, false);
            keyed(s, VK_LEFT, false, true);
            keyed(s, VK_BACK, false, false);
            one && two && s.sheet.query.is_empty()
        }),
        Check("Tab turns to the other half and back", |s| {
            let was = s.sheet.part;
            keyed(s, VK_TAB, false, false);
            let other = s.sheet.part != was;
            keyed(s, VK_TAB, false, false);
            other && s.sheet.part == was
        }),
        Wait(600),
        Check("the arrows and the page keys scroll, and stop at the ends", |s| {
            typed(s, "");
            s.sheet.query = Field::default();
            keyed(s, VK_NEXT, false, false);
            let down = s.sheet.scroll.goal;
            keyed(s, VK_DOWN, false, false);
            let further = s.sheet.scroll.goal >= down;
            (0..20).for_each(|_| keyed(s, VK_NEXT, false, false));
            let end = s.sheet.scroll.goal;
            let whole = end == s.sheet_most() && down <= end && (s.sheet_most() == 0.0 || down > 0.0);
            (0..40).for_each(|_| keyed(s, VK_UP, false, false));
            keyed(s, VK_PRIOR, false, false);
            keyed(s, VK_RETURN, false, false);
            further && whole && s.sheet.scroll.goal == 0.0 && s.open == Some(Panel::Sheet)
        }),
        Check("Escape empties the field, and then closes", |s| {
            typed(s, "ti");
            key(s, ESCAPE);
            let emptied = s.open == Some(Panel::Sheet) && s.sheet.query.is_empty();
            key(s, ESCAPE);
            emptied && s.open.is_none()
        }),
        Wait(600),
        // -------- the month
        Now(|s| s.show(Some(Panel::Home))),
        Wait(900),
        Check("the arrows choose a day and walk from it", |s| {
            s.turn_page(MONTH);
            keyed(s, VK_RETURN, false, false);
            let today = s.diary.chosen == Some(s.today());
            keyed(s, VK_RIGHT, false, false);
            let next = s.diary.chosen == Some(day(s, 1));
            keyed(s, VK_DOWN, false, false);
            let week = s.diary.chosen == Some(day(s, 8));
            keyed(s, VK_UP, false, false);
            keyed(s, VK_LEFT, false, false);
            today && next && week && s.diary.chosen == Some(s.today())
        }),
        Check("with Shift a span of days is chosen", |s| {
            keyed(s, VK_RIGHT, false, true);
            keyed(s, VK_RIGHT, false, true);
            s.diary.other == Some(day(s, 2)) && s.diary.chosen == Some(s.today())
        }),
        Check("Page down and up are a month on and back", |s| {
            keyed(s, VK_LEFT, false, false);
            let was = s.diary.chosen;
            keyed(s, VK_NEXT, false, false);
            let on = s.diary.chosen.map(|d| d.m) != was.map(|d| d.m) && s.month == 1;
            keyed(s, VK_PRIOR, false, false);
            on && s.month == 0
        }),
        Check("Home leads to today", |s| {
            keyed(s, VK_NEXT, false, false);
            keyed(s, VK_HOME, false, false);
            s.month == 0
        }),
        Check("without a chosen day the page keys turn the month", |s| {
            s.diary.chosen = None;
            s.diary.other = None;
            keyed(s, VK_NEXT, false, false);
            let on = s.month == 1 && s.diary.chosen.is_none();
            keyed(s, VK_PRIOR, false, false);
            on && s.month == 0
        }),
        Check("among the months the arrows walk them", |s| {
            s.poke(&Id::MonthName);
            let zoomed = s.diary.level == 1;
            let was = s.month;
            keyed(s, VK_RIGHT, false, false);
            keyed(s, VK_DOWN, false, false);
            let moved = s.month == was + 4;
            keyed(s, VK_LEFT, false, false);
            keyed(s, VK_UP, false, false);
            let back = s.month == was;
            keyed(s, VK_NEXT, false, false);
            let year = s.month == was + 12;
            keyed(s, VK_PRIOR, false, false);
            keyed(s, VK_RETURN, false, false);
            zoomed && moved && back && year && s.diary.level == 0
        }),
        Check("among the years too", |s| {
            s.poke(&Id::MonthName);
            s.poke(&Id::MonthName);
            let zoomed = s.diary.level == 2;
            let was = s.month;
            keyed(s, VK_RIGHT, false, false);
            let on = s.month == was + 12;
            keyed(s, VK_NEXT, false, false);
            let far = s.month == was + 156;
            keyed(s, VK_HOME, false, false);
            zoomed && on && far && s.diary.level == 0 && s.month == 0
        }),
        Check("typed words go to the chosen day, and Escape takes them back one thing at a time", |s| {
            keyed(s, VK_RETURN, false, false);
            write(s, "tea 17:00");
            let typed = s.diary.field.text == "tea 17:00" && s.diary.chosen.is_some();
            key(s, ESCAPE);
            let empty = s.diary.field.is_empty() && s.diary.chosen.is_some();
            key(s, ESCAPE);
            typed && empty && s.diary.chosen.is_none() && s.open == Some(Panel::Home)
        }),
        Check("Enter adds what was typed", |s| {
            write(s, "keyed in 17:00");
            keyed(s, VK_RETURN, false, false);
            titles(s).iter().any(|t| t == "keyed in")
        }),
        // -------- the list
        Check("Tab goes to the list", |s| {
            key(s, ESCAPE);
            if s.open != Some(Panel::Home) {
                s.show(Some(Panel::Home));
            }
            s.turn_page(MONTH);
            keyed(s, VK_TAB, false, false);
            s.planner.page == TODO
        }),
        Wait(900),
        Check("there the keys edit the line, and Enter adds it", |s| {
            s.planner.list = List::default();
            write(s, "abd");
            keyed(s, VK_LEFT, false, false);
            write(s, "c");
            keyed(s, VK_HOME, false, false);
            keyed(s, VK_DELETE, false, false);
            let edited = s.planner.field.text == "bcd" && caret(&s.planner.field) == 0;
            keyed(s, VK_END, false, false);
            keyed(s, VK_BACK, false, false);
            keyed(s, VK_RETURN, false, false);
            edited && listed(s) == ["bc"] && s.planner.field.is_empty()
        }),
        Check("the arrows roll a long list, and not past its ends", |s| {
            (0..24).for_each(|k| _ = s.add_task(&format!("line {k}")));
            s.turn_page(TIMER);
            s.turn_page(TODO);
            true
        }),
        Wait(1200),
        Check("down and up", |s| {
            (0..30).for_each(|_| keyed(s, VK_DOWN, false, false));
            let end = s.planner.scroll.goal;
            (0..30).for_each(|_| keyed(s, VK_UP, false, false));
            end > 0.0 && s.planner.scroll.goal == 0.0
        }),
        Check("Escape first empties the line", |s| {
            write(s, "half");
            key(s, ESCAPE);
            s.planner.field.is_empty() && s.open == Some(Panel::Home)
        }),
        // -------- the timer
        Check("Tab to the timer, Shift+Tab back", |s| {
            keyed(s, VK_TAB, false, false);
            let timer = s.planner.page == TIMER;
            keyed(s, VK_TAB, false, true);
            let list = s.planner.page == TODO;
            keyed(s, VK_TAB, false, false);
            timer && list && s.planner.page == TIMER
        }),
        Wait(900),
        Check("digits set the minutes, Backspace takes them back", |s| {
            s.planner.timer = None;
            s.planner.stop = false;
            write(s, "25");
            let typed = s.planner.set == 25 * 60;
            keyed(s, VK_BACK, false, false);
            let two = s.planner.set == 2 * 60;
            keyed(s, VK_BACK, false, false);
            typed && two && s.planner.set != 2 * 60
        }),
        Check("up and down are a step", |s| {
            let was = s.planner.set;
            keyed(s, VK_UP, false, false);
            let more = s.planner.set > was;
            keyed(s, VK_DOWN, false, false);
            more && s.planner.set == was
        }),
        Check("left and right go between the timer and the stopwatch", |s| {
            keyed(s, VK_RIGHT, false, false);
            let watch = s.planner.stop;
            keyed(s, VK_LEFT, false, false);
            watch && !s.planner.stop
        }),
        Check("Enter starts and stops", |s| {
            keyed(s, VK_RETURN, false, false);
            let runs = s.planner.timer.is_some_and(|t| t.running());
            keyed(s, VK_SPACE, false, false);
            let rests = s.planner.timer.is_some_and(|t| !t.running());
            s.planner.timer = None;
            runs && rests
        }),
        Now(|s| s.show(None)),
        Wait(600),
        // -------- the session
        Now(|s| s.show(Some(Panel::Session))),
        Wait(900),
        Check("the arrows and Tab go round the choices, Home and End to the ends", |s| {
            let sel = |s: &Shell| s.ending.sel;
            let first = sel(s);
            key(s, VK_LEFT.0);
            let last = sel(s);
            key(s, VK_RIGHT.0);
            let round = sel(s) == first && first == 0 && last > 0;
            key(s, VK_DOWN.0);
            key(s, VK_UP.0);
            key(s, VK_TAB.0);
            let one = sel(s) == 1;
            key(s, VK_END.0);
            let end = sel(s) == last;
            key(s, VK_HOME.0);
            round && one && end && sel(s) == 0
        }),
        Check("Escape leaves", |s| {
            key(s, ESCAPE);
            s.open.is_none()
        }),
        Wait(600),
        // -------- quick settings and the settings, by the keys alone
        Now(|s| {
            made(s);
            s.show(Some(Panel::Quick));
        }),
        Wait(900),
        Check("Tab puts a ring on the first thing, and goes on", |s| {
            key(s, VK_TAB.0);
            let first = s.reach.clone();
            key(s, VK_TAB.0);
            let second = s.reach.clone();
            key(s, VK_HOME.0);
            let home = s.reach == s.stops.first().map(|p| p.id.clone());
            key(s, VK_END.0);
            first.is_some() && second != first && home && s.reach == s.stops.last().map(|p| p.id.clone())
        }),
        Check("left and right move a slider under the ring", |s| {
            sounds();
            let on = until_on(s, |id| *id == Id::Volume);
            let was = s.sound.out.volume;
            key(s, VK_LEFT.0);
            let less = s.sound.out.volume < was;
            key(s, VK_RIGHT.0);
            on && less && (s.sound.out.volume - was).abs() < 1e-3 && !sounds().is_empty()
        }),
        Check("and the light", |s| {
            lights();
            let on = until_on(s, |id| *id == Id::Light);
            key(s, VK_LEFT.0);
            on && lights().iter().any(|c| matches!(c, light::Cmd::Set(_)))
        }),
        Check("Enter on a tile switches it", |s| {
            nets();
            // Without a radio Enter would open the settings of Windows: only with the made-up one there.
            if s.net.wifi != Some(true) {
                return false;
            }
            let on = until_on(s, |id| *id == Id::Wifi);
            key(s, VK_RETURN.0);
            let off = s.net.wifi == Some(false);
            key(s, VK_SPACE.0);
            s.event(Ev::Char(' '));
            on && off && s.net.wifi == Some(true) && nets().len() == 2
        }),
        Check("Backspace leads back from a page", |s| {
            s.quick(Page::Sound);
            true
        }),
        Wait(900),
        Check("to where one was", |s| {
            key(s, VK_BACK.0);
            s.page == Page::Main
        }),
        Wait(600),
        Check("in the settings every page is reached by the keys", |s| {
            s.quick(Page::Look);
            true
        }),
        Wait(900),
        Check("the ring goes across between the names and the page", |s| {
            key(s, VK_TAB.0);
            let on = until_on(s, |id| *id == Id::Go(Page::Look));
            key(s, VK_RIGHT.0);
            let beside = s.reach != Some(Id::Go(Page::Look)) && s.reach.is_some();
            key(s, VK_LEFT.0);
            on && beside && matches!(s.reach, Some(Id::Go(p)) if p.setting().is_some())
        }),
        Check("the page keys roll it", |s| {
            key(s, VK_NEXT.0);
            let down = s.page_up.goal;
            key(s, VK_PRIOR.0);
            s.page_up.goal <= down
        }),
        Check("Escape closes it all", |s| {
            key(s, ESCAPE);
            s.open.is_none()
        }),
        Wait(600),
        // -------- the address of one's own search, typed
        Now(|s| {
            at_page(s, Page::Search);
        }),
        Wait(900),
        Check("an address of one's own is typed, edited and kept", |s| {
            s.poke(&Id::Set(Opt::Engine, crate::prefs::Engine::Own as usize));
            s.settings.address = Field::default();
            s.settings.typing = true;
            write(s, "https://example.org/find?q=");
            let typed = s.prefs.own == "https://example.org/find?q=";
            key(s, VK_BACK.0);
            key(s, VK_BACK.0);
            key(s, VK_HOME.0);
            key(s, VK_DELETE.0);
            let edited = s.prefs.own == "ttps://example.org/find?";
            write(s, "h");
            key(s, ENTER);
            typed && edited && !s.settings.typing && s.prefs.own == "https://example.org/find?"
        }),
        Check("no longer than there is room for", |s| {
            s.settings.typing = true;
            (0..600).for_each(|_| s.event(Ev::Char('a')));
            let long = s.prefs.own.len();
            key(s, ENTER);
            long < 620 && long > 100
        }),
        // -------- the fields of the calendar settings
        Now(|s| at_page(s, Page::Calendar)),
        Wait(1500),
        Check("a zone is typed and the first that fits is chosen with Enter", |s| {
            s.diary.typing = Some(crate::agenda::Typing::Zone);
            write(s, "tokyo");
            let typed = s.diary.zone.text == "tokyo";
            key(s, VK_BACK.0);
            let less = s.diary.zone.text == "toky";
            key(s, ENTER);
            typed && less && !s.prefs.zone.is_empty()
        }),
        Check("an address that is none is refused, with words", |s| {
            s.diary.typing = Some(crate::agenda::Typing::Address);
            s.diary.address = Field::default();
            write(s, "nonsense");
            let was = s.diary.feeds.len();
            key(s, ENTER);
            was == s.diary.feeds.len() && s.diary.said.is_some()
        }),
        Check("Escape leaves the field and stays on the page", |s| {
            s.diary.typing = Some(crate::agenda::Typing::Address);
            key(s, ESCAPE);
            s.diary.typing.is_none() && s.open == Some(Panel::Quick)
        }),
        Now(|s| s.show(None)),
        Wait(900),
        Check("and it all comes to rest", |s| !s.busy()),
    ]);
    all
}

// ---------------------------------------------------------------- hands: all buttons, and the wheel over everything

/// What a random or a sweeping click must never fall on: it would start a program, or change something of this computer. The same for what
/// is under the pointer when the wheel is turned: a desktop dot goes to that desktop.
fn harmless(id: &Id) -> bool {
    !matches!(
        id,
        Id::Dock(_)
            | Id::Hit(_)
            | Id::Wifi
            | Id::Bluetooth
            | Id::Dark
            | Id::Paper(_)
            | Id::Awake
            | Id::More
            | Id::NewDesk
            | Id::Desk(_)
            | Id::Windows
            | Id::Link(_)
            | Id::FeedFile
            | Id::Lock
    )
}
fn wheeled(s: &mut Shell) -> bool {
    let all: Vec<Id> = s.spots.iter().map(|p| p.0.clone()).filter(|id| !matches!(id, Id::Desk(_) | Id::NewDesk)).collect();
    for id in &all {
        for by in [120, -120, 40, -40] {
            roll(s, id, by);
        }
    }
    s.settle();
    s.open.is_some() || all.is_empty() || all.iter().any(|i| there(s, i))
}
fn hands() -> Vec<Do> {
    let mut all = begin("all-hands");
    all.extend([
        Now(|s| {
            docked(s);
            diary(s);
            made(s);
            s.near = false;
        }),
        Wait(1200),
        Check("the wheel over the speaker in the bar is louder and quieter", |s| {
            sounds();
            let was = s.sound.out.volume;
            let up = roll(s, &Id::Status(Page::Sound), 120) && s.sound.out.volume > was;
            up && roll(s, &Id::Status(Page::Sound), -240) && s.sound.out.volume < was && !sounds().is_empty()
        }),
        Check("the middle button on it does nothing on a tour", |s| {
            sounds();
            press(s, Button::Middle, &Id::Status(Page::Sound)) && sounds().is_empty()
        }),
        Check("the right button on the pill is an event for today", |s| {
            let did = press(s, Button::Right, &Id::Island);
            did && s.open == Some(Panel::Home) && s.diary.chosen == Some(s.today())
        }),
        Wait(900),
        Check("the wheel over the month turns it", |s| {
            s.diary.chosen = None;
            s.touch();
            true
        }),
        Wait(400),
        Check("one month on and back", |s| {
            let on = roll(s, &Id::MonthOn, -120) && s.month == 1;
            on && roll(s, &Id::MonthOn, 120) && s.month == 0
        }),
        Check("half a click waits for the other half", |s| {
            let at = |s: &mut Shell| roll(s, &Id::MonthOn, -60) && s.month == 0;
            at(s) && roll(s, &Id::MonthOn, -60) && s.month == 1 && roll(s, &Id::MonthOn, 120) && s.month == 0
        }),
        Check("a click outside the panel closes it", |s| {
            let (x, y) = ((s.g.w * 0.05 * s.monitor.scale) as i32, (s.g.h * 0.5 * s.monitor.scale) as i32);
            s.event(Ev::Move(x, y));
            s.event(Ev::Press(Button::Left, x, y));
            s.event(Ev::Release(Button::Left, x, y));
            s.open.is_none()
        }),
        Wait(600),
        Check("the right button on the mark is the menu", |s| press(s, Button::Right, &Id::Logo) && s.open == Some(Panel::Bar) && s.menu.kind == Menu::Mark),
        Wait(600),
        Check("again it only closes", |s| press(s, Button::Right, &Id::Logo) && s.open.is_none()),
        Wait(600),
        Check("the right button on the empty bar is the menu of the bar", |s| {
            let (x, y) = bare(s);
            let k = s.monitor.scale;
            let (x, y) = ((x * k) as i32, (y * k) as i32);
            s.event(Ev::Move(x, y));
            s.event(Ev::Press(Button::Right, x, y));
            s.event(Ev::Release(Button::Right, x, y));
            s.open == Some(Panel::Bar) && s.menu.kind == Menu::Empty
        }),
        Wait(600),
        Check("a click elsewhere takes it away", |s| {
            let (x, y) = ((s.g.w * 0.5 * s.monitor.scale) as i32, (s.g.h * 0.6 * s.monitor.scale) as i32);
            s.event(Ev::Move(x, y));
            s.event(Ev::Press(Button::Left, x, y));
            s.event(Ev::Release(Button::Left, x, y));
            s.open.is_none()
        }),
        Wait(600),
        Check("a press that is let go elsewhere does nothing", |s| {
            let Some((x, y)) = pixel(s, &Id::Island) else { return false };
            s.event(Ev::Move(x, y));
            s.event(Ev::Press(Button::Left, x, y));
            s.event(Ev::Move(x, y + 400));
            s.event(Ev::Release(Button::Left, x, y + 400));
            s.open.is_none() && s.down.is_none()
        }),
        Check("a press that Windows takes away is let go", |s| {
            let Some((x, y)) = pixel(s, &Id::Island) else { return false };
            s.event(Ev::Move(x, y));
            s.event(Ev::Press(Button::Left, x, y));
            let held = s.down == Some(Id::Island);
            unsafe {
                let _ = ReleaseCapture();
            }
            s.event(Ev::Lost);
            let free = s.down.is_none();
            s.event(Ev::Release(Button::Left, x, y));
            held && free && s.open.is_none()
        }),
        Check("leaving, nothing stays lit", |s| {
            let Some((x, y)) = pixel(s, &Id::Island) else { return false };
            s.event(Ev::Move(x, y));
            let lit = s.hot == Some(Id::Island);
            s.event(Ev::Leave);
            lit && s.hot.is_none()
        }),
        // -------- quick settings under the wheel
        Now(|s| {
            made(s);
            s.show(Some(Panel::Quick));
        }),
        Wait(900),
        Check("the wheel over the light turns it up and down", |s| {
            lights();
            let was = s.light;
            let up = roll(s, &Id::Light, 120) && s.light > was;
            up && roll(s, &Id::Light, -120) && !lights().is_empty()
        }),
        Check("over the warmth, where there is night light", |s| {
            s.message(Msg::Night(Some(crate::os::night::Night { on: true, warmth: 0.4 })));
            true
        }),
        Wait(900),
        Check("it gets warmer", |s| roll(s, &Id::Warmth, 120) && s.current.night.is_some_and(|n| n.warmth > 0.4)),
        Check("over the volume", |s| {
            let was = s.sound.out.volume;
            roll(s, &Id::Volume, -120) && s.sound.out.volume < was
        }),
        Check("the wheel over everything here leaves the panel open", wheeled),
        Now(|s| s.show(None)),
        Wait(600),
        // -------- the search: the grid rolls, the right button shows what can be done
        Now(|s| s.show(Some(Panel::Start))),
        Wait(900),
        Check("the wheel rolls the grid of apps, and not past its ends", |s| {
            let Some((x, y)) = pixel(s, &Id::Hit(s.first_seen())) else { return false };
            s.event(Ev::Move(x, y));
            s.event(Ev::Wheel(-120, x, y));
            let down = s.scroll.goal > 0.0;
            (0..400).for_each(|_| s.event(Ev::Wheel(-120, x, y)));
            let end = s.scroll.goal;
            (0..500).for_each(|_| s.event(Ev::Wheel(120, x, y)));
            down && end > 0.0 && s.scroll.goal == 0.0
        }),
        Wait(900),
        Check("the right button on an app shows its deeds, and elsewhere takes them away", |s| {
            let shown = press(s, Button::Right, &Id::Hit(s.first_seen())) && s.dock.deeds.is_some();
            shown && {
                let (x, y) = ((s.g.w / 2.0 * s.monitor.scale) as i32, (20.0 * s.monitor.scale) as i32);
                s.event(Ev::Move(x, y));
                s.event(Ev::Press(Button::Left, x, y));
                s.event(Ev::Release(Button::Left, x, y));
                s.dock.deeds.is_none()
            }
        }),
        Now(|s| s.show(None)),
        Wait(900),
        Now(|s| s.show(Some(Panel::Start))),
        Wait(900),
        Check("a pointer that moves before the new answers are drawn chooses no row that is not there", |s| {
            // The last of those that are seen of the grid.
            let Some(k) = s.spots.iter().filter_map(|p| if let (Id::Hit(k), true) = (&p.0, p.1.h > 20.0) { Some(*k) } else { None }).max().filter(|k| *k > 6) else { return false };
            let Some((x, y)) = pixel(s, &Id::Hit(k)) else { return false };
            // A letter and the pointer come in the same moment: what is under it is still the grid of all apps.
            write(s, "notepad");
            s.event(Ev::Move(x, y));
            let ok = s.hits.len() <= k && s.sel.is_none_or(|i| i < s.hits.len());
            if !ok {
                println!("{:?} of {} rows", s.sel, s.hits.len());
            }
            ok
        }),
        Now(|s| s.show(None)),
        Wait(900),
        // -------- the sheet and the list under the wheel
        Now(|s| s.show(Some(Panel::Sheet))),
        Wait(900),
        Check("the wheel rolls the sheet", |s| {
            let (x, y) = ((s.g.w / 2.0 * s.monitor.scale) as i32, (s.g.h / 2.0 * s.monitor.scale) as i32);
            s.event(Ev::Move(x, y));
            s.event(Ev::Wheel(-360, x, y));
            let down = s.sheet.scroll.goal;
            s.event(Ev::Wheel(3600, x, y));
            down == (3.0 * 90.0f32).min(s.sheet_most()) && s.sheet.scroll.goal == 0.0
        }),
        Check("the wheel over everything on it", wheeled),
        Now(|s| s.show(None)),
        Wait(900),
        Now(|s| {
            s.planner.list = List::default();
            (0..30).for_each(|k| _ = s.add_task(&format!("line {k}")));
            s.show(Some(Panel::Home));
            s.turn_page(TODO);
        }),
        Wait(1200),
        Check("the wheel rolls a long list", |s| {
            let Some(Id::Task(k)) = s.spots.iter().find_map(|p| matches!(p.0, Id::Task(_)).then(|| p.0.clone())) else { return false };
            let down = roll(s, &Id::Task(k), -240) && s.planner.scroll.goal > 0.0;
            down && roll(s, &Id::NewTask, 2400) && s.planner.scroll.goal == 0.0
        }),
        Check("the wheel over everything there", wheeled),
        Check("over the timer it changes the minutes", |s| {
            s.planner.timer = None;
            s.planner.stop = false;
            s.turn_page(TIMER);
            true
        }),
        Wait(900),
        Check("up and down", |s| {
            let was = s.planner.set;
            let up = roll(s, &Id::Primary, 120) && s.planner.set > was;
            up && roll(s, &Id::Primary, -120) && s.planner.set == was
        }),
        Now(|s| s.show(None)),
        Wait(900),
        Now(|s| {
            diary(s);
            s.diary_look(false);
            s.show(Some(Panel::Home));
            s.turn_page(MONTH);
        }),
        Wait(1500),
        Now(|s| {
            let n = s.today().number();
            s.poke(&Id::Day(n));
        }),
        Wait(900),
        Check("the wheel over everything on a day", wheeled),
        Now(|s| s.show(None)),
        Wait(600),
        // -------- the menus and the switcher with the other buttons
        Now(|s| {
            docked(s);
            s.near = false;
            global(s, Key::Next);
        }),
        Wait(700),
        Check("the wheel pressed on a window in the switcher closes it", |s| {
            let n = s.whole.switch.as_ref().map_or(0, |w| w.all.len());
            press(s, Button::Middle, &Id::Switch(1)) && s.whole.switch.as_ref().is_some_and(|w| w.all.len() == n - 1)
        }),
        Check("a click on one chooses it", |s| press(s, Button::Left, &Id::Switch(0)) && s.whole.switch.is_none()),
        Wait(900),
        // -------- over all desktops, made up
        Now(|s| {
            s.turn(None, false);
            many(s, 4);
        }),
        Wait(1500),
        Check("the wheel goes from desktop to desktop, and stops at the ends", |s| {
            let (x, y) = ((s.g.w / 2.0 * s.monitor.scale) as i32, (s.g.h * 0.7 * s.monitor.scale) as i32);
            let at = |s: &Shell| s.over.as_ref().map(|o| o.sel);
            s.event(Ev::Wheel(-360, x, y));
            let on = at(s) == Some(3);
            s.event(Ev::Wheel(-360, x, y));
            let held = at(s) == Some(3);
            s.event(Ev::Wheel(720, x, y));
            on && held && at(s) == Some(0)
        }),
        Check("Delete closes the window that Tab has chosen", |s| {
            let n = s.over.as_ref().map_or(0, |o| o.wins.len());
            key(s, VK_TAB.0);
            key(s, VK_DELETE.0);
            s.over.as_ref().is_some_and(|o| o.wins.len() == n - 1)
        }),
        Wait(600),
        Check("a press that Windows takes away is no click", |s| {
            let Some(h) = s.over.as_ref().and_then(|o| o.wins.iter().find(|w| w.desk == Some(0)).map(|w| w.h)) else { return false };
            let at = s.over_spot(Zone::Window(h, 0));
            press_at(s, at);
            let held = s.down.is_some();
            unsafe {
                let _ = ReleaseCapture();
            }
            s.event(Ev::Lost);
            release_at(s, at);
            held && s.over_up() && !s.over_holds()
        }),
        Check("a notification over the miniatures takes its own click", |s| {
            tidy_news(s);
            s.message(Msg::Toast(Event::New(Toast { source: "suave:over".into(), ..note(11, "Ana", "over it all") })));
            s.settle();
            true
        }),
        Wait(900),
        Check("its cross puts it away and the desktops stay", |s| press(s, Button::Left, &Id::Hush) && s.whole.now.is_none() && s.over_up()),
        Check("typing searches, over the desktops", |s| {
            s.event(Ev::Char('n'));
            s.event(Ev::Char('o'));
            s.open == Some(Panel::Start) && s.query.text == "no" && s.over_up()
        }),
        Wait(900),
        Check("Escape leads back to them", |s| {
            key(s, ESCAPE);
            s.open.is_none() && s.over_up()
        }),
        Wait(900),
        Check("the arrows and Enter go to a desktop", |s| {
            key(s, VK_RIGHT.0);
            let sel = s.over.as_ref().map(|o| o.sel);
            key(s, ENTER);
            sel == Some(1) && !s.over_up()
        }),
        Wait(1500),
        Check("and it all comes to rest", |s| !s.busy()),
    ]);
    all
}

// ---------------------------------------------------------------- the pages: much, nothing, and nothing that works

/// Is everything the page offers to click within it and on the screen, and is it as deep as it says?
fn sound_page(s: &mut Shell) -> bool {
    // What a page that can be scrolled holds below its end is not seen, and may lie below the screen.
    let rolls = s.page_h(s.page) > s.quick_h() + 0.5;
    let inside = s.spots.iter().all(|(_, r)| r.x >= -0.5 && r.right() <= s.g.w + 0.5 && (rolls || r.y >= -0.5 && r.bottom() <= s.g.h + 0.5));
    roomy(s) && inside && s.open == Some(Panel::Quick)
}
fn pages() -> Vec<Do> {
    let mut all = begin("all-pages");
    all.extend([
        // -------- sound: none at all, then more than there is room for
        Now(|s| {
            s.message(Msg::Sound(sound::Sound::default()));
            s.quick(Page::Sound);
        }),
        Wait(1200),
        Check("without any sound device the page holds", sound_page),
        Shot("all-sound-none"),
        Check("and nothing there can be switched or chosen", |s| !there(s, &Id::Output(0)) && !there(s, &Id::AppMute(0))),
        Now(|s| {
            let mut many = made_sound();
            many.out.devices = (0..12).map(|k| device(&format!("d{k}"), &format!("Speakers number {k} with a name that goes on and on, far past the edge"), k % 3 == 0)).collect();
            many.voices = (0..16).map(|k| voice(&format!("program number {k} with a long name of its own"), k as f32 / 16.0, k % 4 == 0)).collect();
            (many.out.device, many.out.muted, many.mic.muted) = ("d3".into(), true, true);
            s.message(Msg::Sound(many));
        }),
        Wait(1500),
        Check("with twelve devices and sixteen programs it holds as well", sound_page),
        Shot("all-sound-full"),
        Check("the wheel rolls to the last of them", |s| {
            let at = |s: &mut Shell, by| {
                let (x, y) = ((s.g.w - 200.0) * s.monitor.scale, 400.0 * s.monitor.scale);
                s.event(Ev::Move(x as i32, y as i32));
                (0..40).for_each(|_| s.event(Ev::Wheel(by, x as i32, y as i32)));
                s.page_up.goal
            };
            at(s, -120) > 0.0
        }),
        Wait(900),
        Check("rolled down it holds", sound_page),
        Shot("all-sound-end"),
        // -------- the networks
        Now(|s| {
            s.turn(None, false);
            s.message(Msg::Net(net::Net::default()));
            s.quick(Page::Net);
        }),
        Wait(1200),
        Check("without any adapter the page holds", sound_page),
        Shot("all-net-none"),
        Now(|s| {
            let mut n = made_net();
            (n.blocked, n.wifi) = (true, Some(true));
            n.networks.clear();
            s.message(Msg::Net(n));
        }),
        Wait(1200),
        Check("when Windows will not tell the networks it holds", sound_page),
        Shot("all-net-locked"),
        Now(|s| {
            let mut n = made_net();
            n.wifi = Some(false);
            n.online = false;
            n.networks.clear();
            s.message(Msg::Net(n));
        }),
        Wait(900),
        Check("with the radio off it holds", sound_page),
        Now(|s| {
            let mut n = made_net();
            n.networks = (0..30).map(|k| network(&format!("Network number {k} of a neighbour with a very long name indeed"), k % 2 == 0, k % 3 == 0, k == 0)).collect();
            s.message(Msg::Net(n));
        }),
        Wait(1500),
        Check("with thirty networks it holds", sound_page),
        Shot("all-net-full"),
        // -------- bluetooth
        Now(|s| {
            s.turn(None, false);
            let mut n = made_net();
            (n.bluetooth, n.gadgets) = (None, vec![]);
            s.message(Msg::Net(n));
            s.quick(Page::Blue);
        }),
        Wait(1200),
        Check("without bluetooth the page holds", sound_page),
        Shot("all-blue-none"),
        Now(|s| {
            let mut n = made_net();
            n.gadgets = (0..14)
                .map(|k| net::Gadget { name: format!("A thing number {k} with a long name that does not end"), connected: k < 5, battery: (k % 2 == 0).then_some(k * 7) })
                .collect();
            s.message(Msg::Net(n));
        }),
        Wait(1500),
        Check("with fourteen devices it holds", sound_page),
        Shot("all-blue-full"),
        // -------- the notification area
        Now(|s| {
            s.turn(None, false);
            s.message(Msg::Tray(vec![]));
            s.quick(Page::Tray);
        }),
        Wait(1200),
        Check("without icons the page of the tray holds", sound_page),
        Now(|s| {
            let icons = (0..40)
                .map(|n| Icon {
                    which: Which::Window(n, 0),
                    tip: "A program with a long name of its own, and a second\nline".into(),
                    picture: None,
                    exe: String::new(),
                    hidden: false,
                    chosen: false,
                })
                .collect();
            s.message(Msg::Tray(icons));
        }),
        Wait(1500),
        Check("with forty icons without pictures it holds", sound_page),
        Shot("all-tray-full"),
        Check("a click on one that does not listen says so", |s| {
            let did = press(s, Button::Left, &Id::Tray(Which::Window(0, 0))) || press(s, Button::Left, &Id::Tray(Which::Window(5, 0)));
            did && s.whole.deaf.is_some()
        }),
        Wait(900),
        Check("and the page still holds", sound_page),
        Now(|s| {
            s.message(Msg::Tray(vec![]));
            s.whole.deaf = None;
        }),
        // -------- notifications
        Now(|s| {
            s.turn(None, false);
            tidy_news(s);
            s.quick(Page::News);
        }),
        Wait(1200),
        Check("without notifications the page holds", sound_page),
        Now(|s| {
            let long = "word ".repeat(400);
            let all = (1..60)
                .map(|n| note(n, if n % 3 == 0 { "" } else { "A sender with a name that is far too long for any line there is" }, if n % 5 == 0 { "" } else { &long }))
                .collect();
            s.message(Msg::Toast(Event::All(all)));
        }),
        Wait(1500),
        Check("with sixty long ones, and empty ones, it holds", sound_page),
        Shot("all-news-full"),
        Now(|s| {
            s.whole.refused = true;
            tidy_news(s);
            s.touch();
        }),
        Wait(1200),
        Check("without the permission it holds", sound_page),
        Shot("all-news-refused"),
        Now(|s| s.whole.refused = false),
        // -------- the look for a newer version, in every state
        Now(|s| {
            s.turn(None, false);
            s.newer.step = Step::Rest;
            s.quick(Page::About);
        }),
        Wait(1200),
        Check("about holds before anything was asked", sound_page),
        Now(|s| told_step(s, Step::Looking)),
        Wait(700),
        Check("while looking", sound_page),
        Now(|s| told_step(s, Step::Newest)),
        Wait(700),
        Check("when there is nothing newer", sound_page),
        Now(|s| told_step(s, Step::Out(release(0)))),
        Wait(900),
        Check("with a new one that says nothing", sound_page),
        Now(|s| told_step(s, Step::Fetching(release(40), 0))),
        Wait(900),
        Check("while it is fetched, with more notes than there is room for", sound_page),
        Now(|s| told_step(s, Step::Fetching(release(40), 100))),
        Wait(700),
        Check("when it has all come", sound_page),
        Now(|s| told_step(s, Step::Starting(release(3)))),
        Wait(700),
        Check("when it starts", sound_page),
        Now(|s| told_step(s, Step::Failed(None, "A reason that is long enough to need more than the one line there is for it, and then some more"))),
        Wait(700),
        Check("when it could not be asked", sound_page),
        Shot("all-about-failed"),
        Now(|s| told_step(s, Step::Failed(Some(release(2)), "The file is not the one that was published"))),
        Wait(700),
        Check("when it could not be had", sound_page),
        Now(|s| s.newer.step = Step::Rest),
        // -------- what keeps the computer busy, with nothing known
        Now(|s| {
            s.turn(None, false);
            s.quick(Page::Load);
        }),
        Wait(1200),
        Check("the page of the load holds before anything is measured", sound_page),
        Now(|s| s.message(Msg::Vitals(Default::default()))),
        Wait(1200),
        Check("and with a computer that tells nothing", sound_page),
        Shot("all-load-none"),
        // -------- quick settings with nothing there is
        Now(|s| {
            s.turn(None, false);
            s.message(Msg::Net(net::Net::default()));
            s.message(Msg::Sound(sound::Sound::default()));
            s.message(Msg::Light(None));
            s.message(Msg::Night(None));
            s.on_battery(None);
            s.quick(Page::Main);
        }),
        Wait(1500),
        Check("with no sound, net, light, battery or night light the panel holds", sound_page),
        Shot("all-quick-none"),
        Check("and what cannot be is not offered", |s| !there(s, &Id::Light) && !there(s, &Id::Warmth) && !there(s, &Id::Battery)),
        Now(|s| s.show(None)),
        Wait(900),
        Check("and it all comes to rest", |s| !s.busy()),
    ]);
    all
}
fn told_step(s: &mut Shell, step: Step) {
    s.message(Msg::Update(step, false));
    s.touch();
}

// ---------------------------------------------------------------- anything at all, again and again

/// The same numbers on every run, so that what was found is found again.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        // The constants of the generator of Knuth.
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn under(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}
/// Where to point: mostly at something that can be clicked, sometimes anywhere, also off the screen.
fn somewhere(s: &Shell, d: &mut Dice) -> (i32, i32) {
    let k = s.monitor.scale;
    if d.under(4) > 0 && !s.spots.is_empty() {
        let r = s.spots[d.under(s.spots.len())].1;
        let (fx, fy) = (d.under(100) as f32 / 100.0, d.under(100) as f32 / 100.0);
        return (((r.x + r.w * fx) * k) as i32, ((r.y + r.h * fy) * k) as i32);
    }
    let (w, h) = ((s.g.w * k) as usize, (s.g.h * k) as usize);
    (d.under(w + 100) as i32 - 50, d.under(h + 100) as i32 - 50)
}
fn under_point(s: &Shell, x: i32, y: i32) -> Option<Id> {
    let (x, y) = (x as f32 / s.monitor.scale, y as f32 / s.monitor.scale);
    s.spots.iter().rev().find(|p| p.1.has(x, y)).map(|p| p.0.clone())
}
/// One thing that happens, and what it was.
fn anything(s: &mut Shell, d: &mut Dice) -> String {
    let button = [Button::Left, Button::Left, Button::Left, Button::Right, Button::Middle][d.under(5)];
    match d.under(12) {
        0 | 1 => {
            let (x, y) = somewhere(s, d);
            s.event(Ev::Move(x, y));
            format!("move {x} {y}")
        }
        2 | 3 => {
            let (x, y) = somewhere(s, d);
            s.event(Ev::Move(x, y));
            let id = under_point(s, x, y);
            // Held sometimes, so that drags happen; an app of the search is only pressed with the other button.
            if !id.as_ref().is_none_or(|i| harmless(i) || button == Button::Right && matches!(i, Id::Hit(_))) {
                return format!("left alone {id:?}");
            }
            s.event(Ev::Press(button, x, y));
            if d.under(3) == 0 {
                let (to_x, to_y) = somewhere(s, d);
                s.event(Ev::Move(to_x, to_y));
                if !under_point(s, to_x, to_y).as_ref().is_none_or(harmless) {
                    s.event(Ev::Move(x, y));
                    s.event(Ev::Release(button, x, y));
                } else {
                    s.event(Ev::Release(button, to_x, to_y));
                }
                return format!("drag {button:?} {id:?} from {x} {y} to {to_x} {to_y}");
            }
            s.event(Ev::Release(button, x, y));
            format!("click {button:?} {id:?} at {x} {y}")
        }
        4 => {
            let (x, y) = somewhere(s, d);
            let by = [120, -120, 30, -30, 960, -960][d.under(6)];
            s.event(Ev::Move(x, y));
            let id = under_point(s, x, y);
            if matches!(id, Some(Id::Desk(_) | Id::NewDesk)) {
                return "left alone a desktop".into();
            }
            s.event(Ev::Wheel(by, x, y));
            format!("wheel {by} over {id:?}")
        }
        5 => {
            // Enter and Space do what a click does, which would not be checked for what it falls on.
            let safe = [VK_ESCAPE, VK_TAB, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_BACK, VK_DELETE];
            let enter = !matches!(s.open, Some(Panel::Start | Panel::Quick | Panel::Menu)) && !s.over_up();
            let k = if enter && d.under(5) == 0 { VK_RETURN } else { safe[d.under(safe.len())] };
            s.event(Ev::Key(k.0));
            format!("key {}", k.0)
        }
        6 => {
            let c = [' ', 'a', 'e', 'z', '1', '9', '+', '.', '/', ':', '\u{e9}', '\u{1f600}', '\u{3}'][d.under(13)];
            s.event(Ev::Char(c));
            format!("char {c:?}")
        }
        7 => {
            let k = [
                Key::Win,
                Key::Quick,
                Key::News,
                Key::Sheet,
                Key::Menu,
                Key::Louder,
                Key::Quieter,
                Key::Mute,
                Key::Next,
                Key::Back,
                Key::Choose,
                Key::Cancel,
                Key::Close,
                Key::Overview,
                Key::Step(1, 0),
                Key::Tongue,
            ];
            let k = k[d.under(k.len())];
            s.message(Msg::Key(k));
            format!("global {k:?}")
        }
        8 => {
            let e = [Ev::Leave, Ev::Lost, Ev::Settings, Ev::Hotkey(Key::Search), Ev::Power, Ev::Out][d.under(6)].clone();
            let said = format!("{e:?}");
            s.event(e);
            said
        }
        9 => {
            // Something arrives from outside.
            let what = d.under(8);
            match what {
                0 => s.message(Msg::Toast(Event::New(Toast { source: "suave:storm".into(), ..note(d.under(50) as u32, "Ana", "anything") }))),
                1 => made(s),
                2 => s.message(Msg::Sound(sound::Sound::default())),
                3 => s.message(Msg::Net(net::Net::default())),
                4 => s.message(Msg::Light(None)),
                5 => s.message(Msg::Toast(Event::All(vec![]))),
                6 => s.message(Msg::Night((d.under(2) == 0).then_some(crate::os::night::Night { on: true, warmth: 0.5 }))),
                _ => s.message(Msg::Tiled(d.under(2) == 0)),
            }
            format!("told {what}")
        }
        10 => {
            let p = [Panel::Home, Panel::Quick, Panel::Start, Panel::Sheet, Panel::Session][d.under(5)];
            s.show(Some(p));
            if p == Panel::Quick && d.under(2) == 0 {
                let page = Page::SETTINGS.into_iter().chain([Page::Main, Page::Net, Page::Sound, Page::News, Page::Load, Page::Power, Page::Weather]).nth(d.under(16));
                if let Some(page) = page {
                    s.quick(page);
                    return format!("open page {page:?}");
                }
            }
            format!("open {p:?}")
        }
        _ => {
            s.show(None);
            "close".into()
        }
    }
}
/// Whatever has happened: every spring is a number, what can be clicked has a place, and not two panels are meant to be out.
fn holds(s: &Shell) -> Result<(), String> {
    let springs = [
        ("pill", &s.pill_d),
        ("pill width", &s.pill_w),
        ("quick", &s.quick_d),
        ("quick width", &s.quick_w),
        ("search", &s.start_d),
        ("search width", &s.start_w),
        ("dock", &s.dock_d),
        ("level", &s.level_d),
        ("page", &s.page_up),
        ("scroll", &s.scroll),
        ("volume", &s.shown_volume),
        ("light", &s.shown_light),
        ("switcher", &s.switch_in),
        ("list", &s.planner.scroll),
        ("sheet", &s.sheet.scroll),
    ];
    if let Some((name, p)) = springs.iter().find(|(_, p)| !p.x.is_finite() || !p.goal.is_finite()) {
        return Err(format!("the spring of the {name} is at {} going to {}", p.x, p.goal));
    }
    if let Some(p) = s.spots.iter().find(|(_, r)| ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) || r.w < -0.5 || r.h < -0.5) {
        return Err(format!("{p:?} has no place"));
    }
    if s.sel.is_some_and(|i| i >= s.hits.len()) {
        return Err(format!("row {:?} of {} is chosen", s.sel, s.hits.len()));
    }
    Ok(())
}
/// So many things one after the other, with time between them. What breaks is told with what led to it.
fn storm(s: &mut Shell, seed: u64, n: usize) {
    let mut d = Dice(seed);
    let mut last: std::collections::VecDeque<String> = Default::default();
    for k in 0..n {
        let what = anything(s, &mut d);
        if last.len() == 12 {
            last.pop_front();
        }
        last.push_back(what);
        // Now and then only a moment passes, now and then long enough for things to get there.
        let steps = [1, 1, 3, 10, 40][d.under(5)];
        s.restless();
        (0..steps).for_each(|_| _ = s.advance(1.0 / 60.0));
        if k % 7 == 0 {
            let _ = s.draw();
            let _ = s.g.end();
        }
        if let Err(why) = holds(s) {
            println!("STORM seed {seed} step {k}: {why}; the last were {last:#?}");
            SENT.set(SENT.get() + 1);
            break;
        }
        // Nothing of what was said to the services is kept for ever.
        if k % 100 == 0 {
            (sounds(), nets(), lights(), medias(), toasts());
        }
    }
    s.touch();
}
/// After a storm: left alone and everything closed, it comes to stand.
fn calm(s: &mut Shell) {
    s.event(Ev::Lost);
    s.event(Ev::Leave);
    for _ in 0..3 {
        if s.over_up() {
            s.overview();
        }
        s.message(Msg::Key(Key::Cancel));
        s.turn(None, false);
    }
    s.deeds(None);
    s.bud_close();
    s.near = false;
    s.down = None;
    s.planner.timer = None;
    s.hushed();
    s.message(Msg::Track(None));
    tidy_news(s);
    s.settle();
}
fn stood(s: &mut Shell) -> bool {
    let ok = !s.busy() && s.open.is_none() && s.down.is_none() && !s.quit;
    if !ok {
        println!("still moving: {}; open {:?}, held {:?}", s.stirs(), s.open, s.down);
    }
    let whole = holds(s);
    if let Err(e) = &whole {
        println!("{e}");
    }
    ok && whole.is_ok()
}
fn after_storm() -> [Do; 7] {
    [
        Check("every number stayed a number, and every place a place", |_| SENT.take() == 0),
        Now(|s| {
            // The storm may have left it open, and then this would shut it.
            if s.open != Some(Panel::Home) {
                s.show(Some(Panel::Home));
            }
        }),
        Wait(1200),
        Check("after it the home panel opens, and all of it can be clicked", |s| s.open == Some(Panel::Home) && all_reachable(s)),
        Now(calm),
        Wait(2600),
        Check("and left alone it comes to rest, with nothing open", stood),
    ]
}
fn storms() -> Vec<Do> {
    let mut all = begin("all-storm");
    all.extend([Now(|s| {
        docked(s);
        diary(s);
        made(s);
        s.near = false;
    })]);
    let runs: [fn(&mut Shell); 6] = [|s| storm(s, 1, 700), |s| storm(s, 2, 700), |s| storm(s, 3, 700), |s| storm(s, 4, 700), |s| storm(s, 5, 700), |s| storm(s, 6, 700)];
    for (n, run) in runs.into_iter().enumerate() {
        all.push(Now(run));
        all.extend(after_storm());
        // With the bar on another side each time, and once with another shape.
        let turns: [fn(&mut Shell); 6] = [
            |s| s.set(Opt::Side, 1),
            |s| s.set(Opt::Side, 2),
            |s| s.set(Opt::Side, 3),
            |s| s.set(Opt::Side, 0),
            |s| {
                s.set(Opt::Side, 1);
                s.set(Opt::Shape, 2);
            },
            as_made,
        ];
        all.push(Now(turns[n]));
        all.push(Wait(1500));
    }
    all
}

pub(super) fn steps() -> Vec<Do> {
    [told(), clicked(), keys(), hands(), pages(), storms()].into_iter().flatten().collect()
}
