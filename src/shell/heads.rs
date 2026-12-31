//! A bar and a dock on every screen. Each screen has a head: a whole shell on a thread of its own, with its own windows, its own pictures and
//! its own beat, so that a fast screen never waits for a slow one. The first one is that of the main screen, and it leads: the keys, the
//! notification area, the tiles, the windows of other programs and whatever is written down are its business alone. The others are told what
//! it hears, and may ask the same services.
use super::*;
use crate::prefs::Screens;
use crate::sys::{Shared, LEADS};

/// Who another head is: its screen, by the number Windows has for it, whom it can ask, and the settings as they are now.
pub struct Beside {
    pub screen: u32,
    pub shared: Shared,
    pub prefs: Prefs,
}
/// How long the one that leads waits for the others, which have begun to go at the same time. The installer gives all of us two seconds.
const PARTING: Duration = Duration::from_millis(400);

/// Written down while other heads are there, with how often we have fallen since: whoever comes after a fall knows then that it may have been one of
/// them. None: they have gone, all in order.
pub(super) fn note(falls: Option<u32>) {
    let file = os::home().join("screens");
    let _ = match falls {
        Some(n) => std::fs::create_dir_all(os::home()).and_then(|_| std::fs::write(file, n.to_string())),
        None => std::fs::remove_file(file),
    };
}
/// Beside the number: they wait after a fall, and are not there yet.
const WAITING: u32 = 1 << 16;
fn noted() -> Option<u32> {
    std::fs::read_to_string(os::home().join("screens")).ok()?.trim().parse().ok()
}
/// How long the other heads wait at the start: a moment, for the main screen is to be seen first. After a fall while they were there it is much
/// longer, and after a second one they do not come by themselves any more: the main screen keeps its bar. None: not at all.
fn patience(fell: bool, falls: Option<u32>) -> Option<Duration> {
    match falls.filter(|_| fell) {
        None => Some(Duration::from_millis(60)),
        // The first, or somebody else has fallen while they waited.
        Some(n) if n & !WAITING == 0 => Some(Duration::from_secs(120)),
        Some(_) => None,
    }
}

/// The screen of a head: the main one for the first, and for the others the one with this number, unless that is the main one by now.
pub(super) fn own_screen(beside: Option<u32>) -> Option<Screen> {
    let mut all = os::screens().into_iter();
    match beside {
        None => all.next(),
        Some(n) => all.skip(1).find(|s| os::screen_number(s.id) == n),
    }
}
/// A tour has one head, unless it is there to try several. Then it also keeps lists of its own, in the folder it was given.
pub(super) fn tried() -> bool {
    cfg!(feature = "tour") && ["SUAVE_HEADS", "SUAVE_HOME"].iter().all(|v| std::env::var_os(v).is_some())
}
/// Which of these are to come and which to go.
fn changes(there: &[u32], wanted: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let not_in = |a: &[u32], b: &[u32]| a.iter().filter(|n| !b.contains(n)).copied().collect();
    (not_in(wanted, there), not_in(there, wanted))
}
/// The life of another head. False: it could not begin.
fn live(b: Beside, whole: bool, room: bool, discreet: bool) -> bool {
    let (screen, heads) = (b.screen, b.shared.heads.clone());
    win::go_first();
    crate::gfx::wake();
    if unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.is_err() {
        return false;
    }
    let mut well = false;
    if let Ok(ears) = win::begin_beside() {
        let (link, post) = heads.join(screen, ears);
        if let Ok(mut s) = Shell::new(link, whole, room, discreet, Some(b)) {
            well = true;
            // Now there is somebody to hear how everything stands.
            heads.one(LEADS, Msg::Joined(screen));
            crate::draw(&mut s, &post, &mut None);
            s.go_apart();
        }
        heads.leave(screen);
        win::deaf(ears);
    }
    // In this order, and before the thread ends: what Windows would take apart then, it does while nobody else can begin or end a thread.
    crate::glass::end();
    win::end();
    well
}

impl Shell {
    /// Is this the one of the main screen? What there may be only one of is up to it.
    pub fn leads(&self) -> bool {
        self.beside.is_none()
    }
    /// How the other heads begin. A tour writes nothing down.
    pub(super) fn heads_begin(&mut self) {
        if !self.leads() {
            return;
        }
        let fell = !self.discreet && std::env::args().any(|a| a == crate::os::taskbar::FELL);
        let falls = noted();
        let after = patience(fell, falls);
        if let (true, Some(n)) = (fell, falls) {
            // While they wait it is not one of them that falls, so that is not counted: see `heads_now`.
            note(Some(n | WAITING));
        }
        self.heads_at = after.map(|a| Instant::now() + a);
        // Whatever happens to the screens in the meantime does not bring them sooner. That a year is long enough is all that matters here.
        self.heads_hold = self.heads_at.or(Some(Instant::now() + Duration::from_secs(365 * 86_400))).filter(|_| fell);
    }
    /// The setting was changed by hand: whatever has happened before is forgotten.
    pub(crate) fn heads_wanted(&mut self) {
        (self.heads_hold, self.failed) = (None, 0);
    }
    /// A head for every screen that is to have one, and none where there is no screen any more.
    pub(crate) fn heads_now(&mut self) {
        if !self.leads() || self.leaving.is_some() || self.quit {
            return;
        }
        // One whose screen is gone has ended by itself.
        self.heads.retain(|h| !h.1.is_finished());
        let wanted: Vec<u32> = match self.prefs.screens {
            Screens::Every if self.many && (!self.discreet || tried()) => os::screens().iter().skip(1).map(|s| os::screen_number(s.id)).collect(),
            _ => vec![],
        };
        // One that is on its way out says when it has gone, and then this is asked again.
        let there: Vec<u32> = self.heads.iter().map(|h| h.0).collect();
        let (come, go) = changes(&there, &wanted);
        if wanted.is_empty() && self.heads.is_empty() && !self.discreet && self.heads_hold.is_none() {
            // Nobody else is there: whatever falls now, it is none of them.
            self.heads_since = None;
            note(None);
        }
        for n in go {
            self.sys.heads().one(n, Msg::Leave);
        }
        if !come.is_empty() && !self.discreet {
            // From here on a fall may be one of theirs. After one they have waited, and that was one more.
            note(Some(match noted() {
                Some(n) if n & WAITING != 0 => (n & !WAITING) + 1,
                Some(n) => n,
                None => 0,
            }));
            self.heads_since = Some(Instant::now());
        }
        for screen in come {
            let b = Beside { screen, shared: self.sys.shared(), prefs: self.prefs.clone() };
            let (whole, room, discreet) = (self.whole.on, self.room, self.discreet);
            let made = std::thread::Builder::new().name(format!("screen {screen}")).spawn(move || {
                let heads = b.shared.heads.clone();
                let well = live(b, whole, room, discreet);
                heads.one(LEADS, Msg::Parted(screen, well));
            });
            self.heads.extend(made.ok().map(|t| (screen, t)));
        }
    }
    /// What another one that has just come would have heard if it had been here.
    pub(super) fn greet(&self, screen: u32) {
        let to = |m| _ = self.sys.heads().one(screen, m);
        if self.told.0 {
            to(Msg::Pins(self.own_pins()));
            to(Msg::Apps(self.apps.clone()));
            to(Msg::Row(self.tasks.clone()));
        }
        to(Msg::Paper(self.paper.clone(), None));
        to(Msg::Tone(self.hue, self.strength));
        to(Msg::Shortcuts(Ok(self.sheet.changes.to_vec())));
        to(Msg::Sound(self.sound.clone()));
        to(Msg::Net(self.net.clone()));
        to(Msg::Track(self.track.clone()));
        to(Msg::Tray(self.whole.tray.clone()));
        to(Msg::Toast(crate::os::toast::Event::All(self.whole.news.clone())));
        to(Msg::Clocks(self.planner.timer, self.planner.watch.clone()));
        to(Msg::Awake(self.awake));
        if self.newer.step != crate::newer::Step::Rest {
            to(Msg::Update(self.newer.step.clone(), false));
        }
        self.weather_said().into_iter().for_each(to);
        if let Some(d) = &self.links {
            to(Msg::Desks(d.clone()));
        }
    }
    /// Everybody else goes as well, and is waited for: with them goes the room they keep. Before anything is given back.
    pub fn heads_gone(&mut self) {
        if self.handed && crate::relay::under_way() {
            // Somebody else is there in a moment. Until then everything stays as it is, and we all go at once. Only what is not written
            // down yet has to be. The stand-in keeps the room of the main screen; on the others windows move for a moment.
            let (tx, done) = std::sync::mpsc::channel();
            self.sys.tell_others(Msg::Write(tx));
            let _ = done.recv_timeout(PARTING);
            return;
        }
        self.sys.tell_others(Msg::Leave);
        let begun = Instant::now();
        while self.heads.iter().any(|h| !h.1.is_finished()) && begun.elapsed() < PARTING {
            // They may need an answer of ours, and Windows does while room is given back.
            win::pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        if self.heads.iter().any(|h| !h.1.is_finished()) {
            os::edge::give_all();
        }
        self.heads.clear();
        if !self.discreet {
            note(None);
        }
    }
    /// The end of another head: only what is its own is given back.
    fn go_apart(&mut self) {
        self.over = None;
        self.bud_dark();
        self.planner_close();
        self.diary_close();
        self.sys.rest();
        win::also(None);
        (self.edge, self.edge_dock) = (None, None);
        win::destroy(self.show);
        win::destroy(self.input);
    }
    /// The head of the screen somebody is at: that of the window in front, or of the pointer while that is nobody's. None if it is the one
    /// that leads.
    pub(crate) fn elsewhere(&self) -> Option<u32> {
        let front = window::front();
        let on = if window::own(front) || window::worked_in(front) { os::screen_of(front) } else { os::screen_below(win::pointer()) };
        self.head_of(on)
    }
    /// The other head that has this screen.
    pub(super) fn head_of(&self, screen: isize) -> Option<u32> {
        let n = os::screen_number(screen);
        self.sys.heads().there().into_iter().find(|h| *h != LEADS && *h == n)
    }
    /// Is somebody at this screen just now?
    pub(super) fn attended(&self) -> bool {
        self.elsewhere() == self.beside
    }
    /// Where a key belongs that opens or shows something: at the screen somebody is at. None: here.
    pub(crate) fn routed(&mut self, k: &Key) -> Option<u32> {
        if !self.leads() || self.heads.is_empty() {
            return None;
        }
        match k {
            Key::Win | Key::Search | Key::Quick | Key::News | Key::Sheet | Key::Menu | Key::Louder | Key::Quieter | Key::Mute | Key::App(_) | Key::More(_) => self.elsewhere(),
            // From the first Tab to the last it is the same one.
            Key::Next | Key::Back if self.switching.is_none() && self.whole.switch.is_none() => {
                self.switching = self.elsewhere();
                self.switching
            }
            Key::Next | Key::Back | Key::Step(..) | Key::Close | Key::Quit | Key::Small => self.switching,
            Key::Choose | Key::Cancel => self.switching.take(),
            _ => None,
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn after_a_fall_the_main_screen_comes_first() {
        let (soon, long) = (Some(Duration::from_millis(60)), Some(Duration::from_secs(120)));
        // Begun by somebody, whatever is written down; or by the guard, when no other head was there.
        assert_eq!((patience(false, Some(3)), patience(false, None), patience(true, None)), (soon, soon, soon));
        assert_eq!((patience(true, Some(0)), patience(true, Some(WAITING)), patience(true, Some(1)), patience(true, Some(1 | WAITING))), (long, long, None, None));
    }
    #[test]
    fn heads_come_and_go_with_their_screens() {
        assert_eq!(changes(&[], &[2, 3]), (vec![2, 3], vec![]));
        assert_eq!(changes(&[2, 3], &[3]), (vec![], vec![2]));
        assert_eq!(changes(&[2], &[3]), (vec![3], vec![2]));
        assert_eq!(changes(&[2], &[2]), (vec![], vec![]));
    }
}
