//! Looking for a newer version and updating to it, from the About page. Only on a click, or once a day for who has chosen that.
//! How it is asked, fetched and checked is in os/update.rs.
use crate::base::release::{self, Version, RELEASES};
use crate::os;
use crate::os::update::{self, Release, Source};
use crate::setup;
use crate::shell::Shell;
use crate::sys::{Ask, Msg};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// Not in the first moments, when the network may not be there yet and the start should be light.
const AFTER_START: Duration = Duration::from_secs(90);
/// How often to see whether the look of the day is due. It asks GitHub at most once in 24 hours.
const AGAIN: Duration = Duration::from_secs(3600);

/// Where the words of ours about an update come from: a click on them leads on.
pub const NEW: &str = "suave:new";
pub const FAILED: &str = "suave:update";
/// How long after the start the installed copy looks what there is to say, and how much longer at most for the installer.
const SETTLED: Duration = Duration::from_secs(8);
const INSTALLER: u32 = 60;
/// A reason that is older than this is about something somebody has seen, or has long forgotten.
const FRESH: Duration = Duration::from_secs(300);
/// What has changed in each version, as it was when this one was built.
const CHANGES: &str = include_str!("../CHANGELOG.md");
/// So many of the lines are shown after an update, and so much of each.
const FIRST_LINES: usize = 2;
const HEADLINE: usize = 52;

/// What a line of the changes is about: its name, where it has one before a colon, and else as much of it as fits in one line.
fn headline(line: &str) -> String {
    if let Some((name, _)) = line.split_once(": ").filter(|(name, _)| name.chars().count() <= HEADLINE) {
        return name.into();
    }
    if line.chars().count() <= HEADLINE {
        return line.into();
    }
    let cut: String = line.chars().take(HEADLINE).collect();
    format!("{}\u{2026}", cut.rsplit_once(' ').map_or(cut.as_str(), |c| c.0).trim_end_matches([',', ';']))
}

/// What the installed copy has to say after a start.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Since {
    /// An update has not worked, and the old version runs again: why.
    pub failed: Option<String>,
    /// This version is new here: the first lines of what it brought.
    pub new: Option<Vec<String>>,
}
/// `seen`: the version that ran here last. `replaced`: the installer has just put this one over another. `said`: why the installer
/// did not do it, and how long ago it said so.
fn since(seen: Option<Version>, replaced: bool, own: Version, said: Option<(String, Duration)>) -> Since {
    if let Some((why, _)) = said.filter(|s| s.1 < FRESH) {
        return Since { failed: Some(why), new: None };
    }
    // Before 0.9.0 nobody has written down which version it was: then the installer's word counts.
    let from = match seen {
        Some(v) => Some(v).filter(|v| *v < own),
        None => replaced.then(|| before(own)),
    };
    let new = from.map(|from| release::notes(CHANGES, from, own).iter().take(FIRST_LINES).map(|l| headline(l)).collect());
    Since { failed: None, new }
}
/// A version that lies just before this one.
fn before(Version([a, b, c]): Version) -> Version {
    match (c, b) {
        (0, 0) => Version([a.saturating_sub(1), u32::MAX, u32::MAX]),
        (0, _) => Version([a, b - 1, u32::MAX]),
        _ => Version([a, b, c - 1]),
    }
}
/// Read what has been written down in `home`, and write down that this version has run.
fn look_back(home: &Path, own: Version) -> Since {
    let (file, marker, said) = (home.join("version"), home.join(setup::REPLACED), home.join(setup::SAID));
    let seen = std::fs::read_to_string(&file).ok().and_then(|t| Version::read(t.trim()));
    let replaced = std::fs::remove_file(marker).is_ok();
    let age = std::fs::metadata(&said).and_then(|m| m.modified()).ok().map(|t| SystemTime::now().duration_since(t).unwrap_or_default());
    let why = age.and_then(|age| Some((setup::first_line(&said)?, age)));
    // Said once. What is old is of no use either.
    let _ = std::fs::remove_file(&said);
    if seen != Some(own) {
        let _ = std::fs::create_dir_all(home).and_then(|_| std::fs::write(file, own.to_string()));
    }
    since(seen, replaced, own, why)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Nothing has been asked.
    Rest,
    Looking,
    Newest,
    /// A newer one is out.
    Out(Release),
    /// Being fetched, with how many of 100 have come.
    Fetching(Release, u8),
    /// Checked and started; it ends this copy in a moment.
    Starting(Release),
    /// What did not work, and what was wanted, if something was.
    Failed(Option<Release>, &'static str),
}
impl Step {
    /// Something is under way, and another click would start it twice.
    pub fn busy(&self) -> bool {
        matches!(self, Step::Looking | Step::Fetching(..) | Step::Starting(_))
    }
    /// The newer version that is known of.
    pub fn release(&self) -> Option<&Release> {
        match self {
            Step::Out(r) | Step::Fetching(r, _) | Step::Starting(r) => Some(r),
            Step::Failed(r, _) => r.as_ref(),
            Step::Rest | Step::Looking | Step::Newest => None,
        }
    }
}

/// Is it time to draw again how far the download is? Often enough to be seen to move, and no oftener.
fn moved(last: &mut u8, p: u8) -> bool {
    let tell = p >= *last + 4 || p == 100 && *last != 100;
    if tell {
        *last = p;
    }
    tell
}
/// Does the look of the day, which found `new`, have anything to say over `now`?
fn news(now: &Step, new: &Step) -> bool {
    let version = |s: &Step| s.release().map(|r| r.version);
    !now.busy() && version(now) != version(new)
}

pub struct Newer {
    pub step: Step,
    /// Only the installed copy updates itself. One that is only looked at says where the new one is.
    pub installed: bool,
    next: Instant,
}
impl Default for Newer {
    fn default() -> Self {
        Self { step: Step::Rest, installed: setup::installed(), next: Instant::now() + AFTER_START }
    }
}

/// What the button of the About page does.
#[derive(Debug, PartialEq)]
enum Click {
    Nothing,
    /// To the page of the releases, where it is had by hand.
    Page,
    /// The one that leads does it, so that it is done once.
    Lead,
    Fetch(Release),
    Look,
}
fn click(step: &Step, installed: bool, leads: bool) -> Click {
    match step {
        s if s.busy() => Click::Nothing,
        // Installing is more than somebody asks for who only has a look.
        Step::Out(_) | Step::Failed(Some(_), _) if !installed => Click::Page,
        _ if !leads => Click::Lead,
        Step::Out(r) | Step::Failed(Some(r), _) => Click::Fetch(r.clone()),
        _ => Click::Look,
    }
}

impl Shell {
    /// The button on the About page. The one that leads does the asking and the fetching, so that there is one of each however many
    /// screens there are.
    pub fn newer_click(&mut self) {
        match click(&self.newer.step, self.newer.installed, self.leads()) {
            Click::Nothing => return,
            Click::Page => return self.page_of_releases(RELEASES.into()),
            Click::Lead => return self.sys.lead(Msg::Ask(Ask::Newer)),
            Click::Fetch(r) => {
                self.newer.step = Step::Fetching(r.clone(), 0);
                self.fetch_newer(r);
            }
            Click::Look => {
                self.newer.step = Step::Looking;
                self.sys.update(|link| {
                    let step = match update::look(&Source::github(), update::own()) {
                        Ok(Some(r)) => Step::Out(r),
                        Ok(None) => Step::Newest,
                        Err(why) => Step::Failed(None, why),
                    };
                    link.tell(Msg::Update(step, false));
                });
            }
        }
        self.newer_share();
        self.settle();
        self.touch();
    }
    /// The About page of every screen shows the same.
    fn newer_share(&self) {
        if self.leads() {
            self.sys.tell_others(Msg::Update(self.newer.step.clone(), false));
        }
    }
    fn fetch_newer(&mut self, release: Release) {
        self.sys.update(move |link| {
            let tell = |step| link.tell(Msg::Update(step, false));
            let mut last = 0;
            let fetched = update::fetch(&Source::github(), release.version, update::own(), &mut |p| {
                if moved(&mut last, p) {
                    tell(Step::Fetching(release.clone(), p));
                }
            });
            let done = fetched.and_then(|checked| {
                tell(Step::Starting(release.clone()));
                // It ends us on the way, so whatever comes after this line is about something that did not work.
                setup::forget_why();
                update::ended(update::install(checked, false)?)
            });
            match done {
                Ok(code) if code.success() => {}
                // Said once for each time somebody tries, so what is kept of it is little.
                Ok(_) => {
                    let why = setup::why_not().map_or("It could not be installed. Nothing has changed.", |w| w.leak());
                    // Heard here, it is not to be told once more after the next start.
                    setup::forget_why();
                    tell(Step::Failed(Some(release.clone()), why))
                }
                Err(why) => tell(Step::Failed(Some(release.clone()), why)),
            }
        });
    }
    fn page_of_releases(&mut self, page: String) {
        if !self.discreet {
            self.show(None);
            crate::os::window::allow();
            os::open_apart(page);
        }
    }
    /// The page that says all about the version that runs.
    pub fn page_of_this_release(&mut self) {
        self.page_of_releases(format!("{RELEASES}/tag/v{}", update::own()));
    }
    /// The installed copy that leads looks back once, a while after its start, and after the installer has had its last word.
    pub fn newer_started(&mut self) {
        if !self.leads() || !self.newer.installed {
            return;
        }
        self.sys.update(|link| {
            std::thread::sleep(SETTLED);
            for _ in 0..INSTALLER {
                if !setup::at_work() {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            let found = look_back(&os::home(), update::own());
            if found != Since::default() {
                link.tell(Msg::Setup(Box::new(found)));
            }
        });
    }
    pub fn on_setup(&mut self, since: Since) {
        if let Some(why) = since.failed {
            let why: &'static str = why.leak();
            self.newer.step = Step::Failed(None, why);
            self.newer_share();
            self.say("Suave", FAILED, "The update did not work", why, 15);
        } else if let Some(lines) = since.new {
            let body = if lines.is_empty() { "Click to read what is new".into() } else { lines.join("\n") };
            self.say("Suave", NEW, &format!("Suave {} is here", update::own()), &body, 12);
        }
    }
    /// The toggle was turned. On: look soon.
    pub fn newer_daily(&mut self) {
        self.newer.next = Instant::now();
    }
    /// The look of the day, if it was chosen. The shell wakes every minute for its clock, which is often enough for this.
    pub fn newer_tick(&mut self, now: Instant) {
        if !self.leads() || !self.prefs.update_daily || now < self.newer.next || self.newer.step.busy() {
            return;
        }
        self.newer.next = now + AGAIN;
        let today = os::now();
        self.sys.update(move |link| {
            if let Some(r) = update::daily(&Source::github(), &os::home().join("looked"), today, update::own()) {
                link.tell(Msg::Update(Step::Out(r), true));
            }
        });
    }
    /// `quiet`: from the look of the day, which does not cut into what somebody is doing, and does not take away the notes of
    /// the same version, which it may not have.
    pub fn on_newer(&mut self, step: Step, quiet: bool) {
        if quiet && !news(&self.newer.step, &step) {
            return;
        }
        self.newer.step = step;
        self.newer_share();
        self.settle();
        self.touch();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::base::release::Version;
    fn release(patch: u32) -> Release {
        Release { version: Version([1, 0, patch]), notes: vec![] }
    }
    fn every() -> [Step; 9] {
        let r = release(1);
        [
            Step::Rest,
            Step::Looking,
            Step::Newest,
            Step::Out(r.clone()),
            Step::Fetching(r.clone(), 3),
            Step::Starting(r.clone()),
            Step::Failed(Some(r), "no"),
            Step::Failed(None, "no"),
            Step::Out(release(2)),
        ]
    }
    #[test]
    fn only_what_is_under_way_is_busy_and_the_newer_one_is_known_from_then_on() {
        assert_eq!(every().map(|s| s.busy()), [false, true, false, false, true, true, false, false, false]);
        assert_eq!(every().map(|s| s.release().map(|r| r.version.0[2])), [None, None, None, Some(1), Some(1), Some(1), Some(1), None, Some(2)]);
    }
    #[test]
    fn the_look_of_the_day_does_not_cut_in_nor_say_the_same_again() {
        let found = Step::Out(release(1));
        // Not while something is under way, and not over the same version, whose notes are there.
        assert_eq!(every().map(|now| news(&now, &found)), [true, false, true, false, false, false, false, true, true]);
    }
    #[test]
    fn a_click_fetches_only_for_an_installed_copy_and_only_the_one_that_leads_asks() {
        let r = release(1);
        // In the order of `every`: rest, looking, newest, out, fetching, starting, failed to fetch, failed to look, out.
        let of = |installed, leads| every().map(|s| click(&s, installed, leads));
        let (look, busy) = (|| Click::Look, || Click::Nothing);
        let fetch = |p| Click::Fetch(release(p));
        assert_eq!(of(true, true), [look(), busy(), look(), Click::Fetch(r.clone()), busy(), busy(), fetch(1), look(), fetch(2)]);
        // A copy that is only looked at is never replaced: it is shown where the newer one is.
        assert_eq!(of(false, true), [look(), busy(), look(), Click::Page, busy(), busy(), Click::Page, look(), Click::Page]);
        let lead = || Click::Lead;
        assert_eq!(of(true, false), [lead(), busy(), lead(), lead(), busy(), busy(), lead(), lead(), lead()]);
        assert_eq!(of(false, false), [lead(), busy(), lead(), Click::Page, busy(), busy(), Click::Page, lead(), Click::Page]);
    }
    #[test]
    fn a_download_is_drawn_in_steps_and_its_end_always() {
        let mut last = 0;
        let told: Vec<u8> = (0..=100).filter(|p| moved(&mut last, *p)).collect();
        assert_eq!(told, (1..=25).map(|k| k * 4).collect::<Vec<u8>>());
        // The same again says nothing, and a jump to the end is told once.
        assert!(!moved(&mut last, 100));
        let mut last = 98;
        assert!(!moved(&mut last, 99) && moved(&mut last, 100) && !moved(&mut last, 100));
    }
    #[test]
    fn what_is_new_is_said_once_after_an_update_and_a_failure_before_it() {
        fn v(s: &str) -> Version {
            Version::read(s).unwrap()
        }
        let own = v("0.8.1");
        fn new(seen: Option<&str>, replaced: bool) -> Option<Vec<String>> {
            since(seen.map(v), replaced, v("0.8.1"), None).new
        }
        // After an update from a version that wrote itself down, or from one that did not.
        for (seen, replaced) in [(Some("0.8.0"), false), (Some("0.7.0"), true), (None, true)] {
            let lines = new(seen, replaced).unwrap_or_else(|| panic!("{seen:?}"));
            assert!(!lines.is_empty() && lines.len() <= FIRST_LINES, "{lines:?}");
        }
        // Not after a start like any other, a first installation, the same one installed once more, or going back.
        for (seen, replaced) in [(Some("0.8.1"), false), (Some("0.8.1"), true), (Some("0.9.0"), true), (None, false)] {
            assert_eq!(new(seen, replaced), None, "{seen:?} {replaced}");
        }
        let said = |secs| Some(("It does not start.".to_string(), Duration::from_secs(secs)));
        assert_eq!(since(Some(v("0.8.0")), false, own, said(2)), Since { failed: Some("It does not start.".into()), new: None });
        assert_eq!(since(Some(own), false, own, said(3600)), Since::default(), "old news");
        assert_eq!([before(v("1.0.0")), before(v("0.9.0")), before(v("0.8.1"))].map(|b| b < v("1.0.0")), [true; 3]);
        assert!(before(v("0.9.0")) >= v("0.8.1") && before(v("0.9.0")) < v("0.9.0") && before(v("0.8.1")) == v("0.8.0"));
    }
    #[test]
    fn of_a_change_its_name_is_said_or_its_beginning() {
        assert_eq!(headline("Night light: a tile in quick settings"), "Night light");
        assert_eq!(headline("The bar no longer jumps"), "The bar no longer jumps");
        let long = headline("A maximised window goes back to its tile when you go on to another one, on the ribbon too");
        assert_eq!(long, "A maximised window goes back to its tile when you\u{2026}");
        assert!(headline(&"x".repeat(90)).chars().count() == HEADLINE + 1);
    }
    #[test]
    fn what_was_written_down_is_read_once() {
        let home = std::env::temp_dir().join(format!("suave-test-since-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let own = Version::read("0.8.1").unwrap();
        // The first start of all says nothing and writes itself down.
        assert_eq!(look_back(&home, own), Since::default());
        assert_eq!(std::fs::read_to_string(home.join("version")).unwrap(), "0.8.1");
        std::fs::write(home.join("version"), "0.8.0\n").unwrap();
        std::fs::write(home.join(setup::REPLACED), "").unwrap();
        assert!(look_back(&home, own).new.is_some());
        assert_eq!(look_back(&home, own), Since::default());
        std::fs::write(home.join(setup::SAID), "Suave does not start on this computer.\n  Everything is as it was before.").unwrap();
        assert_eq!(look_back(&home, own).failed.as_deref(), Some("Suave does not start on this computer."));
        assert!(!home.join(setup::SAID).exists() && !home.join(setup::REPLACED).exists());
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn only_the_installed_copy_updates_itself_and_it_does_not_look_at_once() {
        let n = Newer::default();
        assert!(n.step == Step::Rest && !n.installed);
        assert!(n.next > Instant::now() + AFTER_START / 2);
    }
}
