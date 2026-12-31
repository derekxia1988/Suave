//! The night light: the screens with less blue in them. Windows has one of its own, but no call for it, and what it keeps in the registry it does
//! not follow everywhere. So this one is ours: the table by which each screen turns numbers into light, which the graphics card applies by itself
//! at no cost, and which can be read back to see that it was taken. How a screen was before is written down first, so that it gets that
//! back whatever happens to us, also a table that a calibration has put there.
use super::Post;
use crate::base::sun::Hours;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, HDC};
use windows::Win32::UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Night {
    pub on: bool,
    /// 0 to 1. Also at 0 there is something to see.
    pub warmth: f32,
}
impl Default for Night {
    fn default() -> Self {
        Night { on: false, warmth: 0.5 }
    }
}
impl Night {
    /// How much is taken away, from 0 to 1.
    fn level(self) -> f32 {
        if self.on {
            LEAST + (1.0 - LEAST) * self.warmth.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

const LEAST: f32 = 0.15;
/// What is left of green and blue at the warmest. The colours of a glowing body lie close to the line from white to here, and Windows takes no
/// table that keeps less than half of a colour.
const GREEN: f32 = 0.75;
const BLUE: f32 = 0.504;
/// Some drivers keep fewer bits than they are given.
const NEAR: u16 = 400;
/// How long it takes to come and go, so that it does not jump at whoever sits there.
const FADE: f32 = 0.7;

/// For red, green and blue one after the other: what the screen gets for each of the 256 numbers.
type Table = [u16; 768];

fn plain() -> Table {
    std::array::from_fn(|i| (i % 256 * 257) as u16)
}
fn warmed(base: &Table, level: f32) -> Table {
    let level = level.clamp(0.0, 1.0);
    let part = [1.0, 1.0 - (1.0 - GREEN) * level, 1.0 - (1.0 - BLUE) * level];
    std::array::from_fn(|i| (base[i] as f32 * part[i / 256]).round() as u16)
}
fn near(a: &Table, b: &Table) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= NEAR)
}
/// How warm `now` is if it is `base` made warmer by us. None: somebody else has put it there.
fn level(base: &Table, now: &Table) -> Option<f32> {
    let left = now[767] as f32 / (base[767] as f32).max(1.0);
    let l = ((1.0 - left) / (1.0 - BLUE)).clamp(0.0, 1.0);
    near(&warmed(base, l), now).then_some(l)
}

/// What is written down: how it is chosen, when that was, and how the screens were before.
#[derive(Clone, Debug, PartialEq, Default)]
struct Kept {
    night: Night,
    /// In seconds since 1970 by the clock on the wall. 0: nobody has ever chosen.
    since: i64,
    screens: BTreeMap<String, Box<Table>>,
}
fn place() -> PathBuf {
    super::home().join("night.txt")
}
impl Kept {
    fn text(&self) -> String {
        let mut t = format!("on {}\nwarmth {}\nsince {}\n", self.night.on, self.night.warmth, self.since);
        for (id, table) in &self.screens {
            t += &format!("screen {id}\t");
            if **table == plain() {
                t += "plain";
            } else {
                table.iter().for_each(|v| t += &format!("{v:04x}"));
            }
            t.push('\n');
        }
        t
    }
    fn read(text: &str) -> Kept {
        let mut k = Kept::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("on", v)) => k.night.on = v == "true",
                Some(("warmth", v)) => k.night.warmth = v.parse().ok().filter(|w: &f32| w.is_finite()).unwrap_or(0.5).clamp(0.0, 1.0),
                Some(("since", v)) => k.since = v.parse().unwrap_or(0),
                Some(("screen", v)) => {
                    if let Some((id, table)) = v.rsplit_once('\t').and_then(|(id, t)| Some((id, table(t)?))) {
                        k.screens.insert(id.into(), Box::new(table));
                    }
                }
                _ => {}
            }
        }
        k
    }
    fn load(from: &Path) -> Kept {
        std::fs::read_to_string(from).map(|t| Kept::read(&t)).unwrap_or_default()
    }
    fn save(&self, to: &Path) -> bool {
        super::write_whole(to, self.text().as_bytes()).is_ok()
    }
}
fn table(t: &str) -> Option<Table> {
    if t == "plain" {
        return Some(plain());
    }
    if t.len() != 768 * 4 || !t.is_ascii() {
        return None;
    }
    let mut all = plain();
    for (k, v) in all.iter_mut().enumerate() {
        *v = u16::from_str_radix(&t[k * 4..k * 4 + 4], 16).ok()?;
    }
    // One that would leave the screen dark is not what somebody had.
    (0..3).all(|c| all[c * 256 + 255] > 0x2000).then_some(all)
}

/// Something whose table can be read and set.
trait Lamp {
    fn get(&self) -> Option<Table>;
    /// Whether Windows says so counts little: what is read afterwards does.
    fn set(&self, t: &Table);
}
struct Screen(HDC);
impl Screen {
    fn new(name: &str) -> Option<Screen> {
        let dc = unsafe { CreateDCW(PCWSTR::null(), &HSTRING::from(name), PCWSTR::null(), None) };
        (!dc.is_invalid()).then_some(Screen(dc))
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}
impl Lamp for Screen {
    fn get(&self) -> Option<Table> {
        let mut t = plain();
        unsafe { GetDeviceGammaRamp(self.0, t.as_mut_ptr() as _) }.as_bool().then_some(t)
    }
    fn set(&self, t: &Table) {
        let _ = unsafe { SetDeviceGammaRamp(self.0, t.as_ptr() as _) };
    }
}
/// The screens in use, by the name of the monitor, which stays with it when the numbers of the screens change, and what they are drawn by.
fn screens() -> Vec<(String, Screen)> {
    let mut all = vec![];
    let bright = in_hdr();
    for n in 0..64 {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), n, &mut d, 0) }.as_bool() {
            break;
        }
        let name = super::text(&d.DeviceName);
        // Windows leaves open what a table does to one that shows HDR.
        if !d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) || bright.contains(&name) {
            continue;
        }
        let mut m = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let monitor = unsafe { EnumDisplayDevicesW(&HSTRING::from(name.as_str()), 0, &mut m, 1) }.as_bool().then(|| super::text(&m.DeviceID));
        let id = monitor.filter(|i| !i.is_empty()).unwrap_or_else(|| name.clone()).replace(char::is_control, " ");
        if let Some(s) = Screen::new(&name) {
            all.push((id, s));
        }
    }
    all
}
fn in_hdr() -> Vec<String> {
    let Ok(maker) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return vec![] };
    let cards = (0..16).map_while(|i| unsafe { maker.EnumAdapters1(i) }.ok());
    let outputs = cards.flat_map(|c| (0..16).map_while(move |i| unsafe { c.EnumOutputs(i) }.ok()));
    let one = outputs.filter_map(|o| unsafe { o.cast::<IDXGIOutput6>().ok()?.GetDesc1() }.ok());
    one.filter(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020).map(|d| super::text(&d.DeviceName)).collect()
}

/// One screen on its way: how it is without us, how warm it is, and how warm it is to be.
struct Way<'a, L: Lamp> {
    id: &'a str,
    lamp: &'a L,
    base: Table,
    from: f32,
    to: f32,
}
/// What there is to do so that all of them are as warm as `to`. Whoever is new, or has got another table from somebody, is written down.
fn ways<'a, L: Lamp>(all: &'a [(String, L)], kept: &mut Kept, to: f32) -> Vec<Way<'a, L>> {
    let mut out = vec![];
    for (id, lamp) in all {
        let Some(now) = lamp.get() else { continue };
        let known = kept.screens.get(id).and_then(|b| Some((**b, level(b, &now)?)));
        let (base, from) = known.unwrap_or((now, 0.0));
        if to > 0.0 {
            kept.screens.insert(id.clone(), Box::new(base));
        }
        // Without a word about it before, there is nothing of ours to take away.
        if known.is_some() || to > 0.0 {
            out.push(Way { id, lamp, base, from, to: to * most(id, None) });
        }
    }
    out
}
/// How much of what is asked for this screen takes, once it is known.
fn most(id: &str, new: Option<f32>) -> f32 {
    static MOST: Mutex<BTreeMap<String, f32>> = Mutex::new(BTreeMap::new());
    let mut all = MOST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(n) = new {
        all.insert(id.into(), n);
    }
    all.get(id).copied().unwrap_or(1.0)
}
impl<L: Lamp> Way<'_, L> {
    fn go(&self, part: f32) {
        self.lamp.set(&warmed(&self.base, self.from + (self.to - self.from) * part));
    }
    fn still(&self) -> bool {
        (self.from - self.to).abs() < 0.004
    }
    /// The end of the way, and whether it was taken. A table that was odd before may be too much for Windows with more taken from it, so
    /// then it gets less.
    fn arrive(&self) -> bool {
        [1.0, 0.75, 0.5].iter().any(|part| {
            let goal = if self.to > 0.0 { warmed(&self.base, self.to * part) } else { self.base };
            self.lamp.set(&goal);
            let taken = self.lamp.get().is_some_and(|now| near(&now, &goal));
            if taken && *part < 1.0 {
                // So that it is not asked for more again every minute.
                most(self.id, Some(most(self.id, None) * part));
            }
            taken
        })
    }
}

/// At this time it goes on by itself, and at this it goes off, in minutes from midnight, for who has chosen that and not the sun.
pub const EVENING: i64 = 20 * 60;
pub const MORNING: i64 = 7 * 60;
/// What the evening or the morning asks for that has come between `since` and `now`. What somebody has chosen after it stays until the next one.
fn turned(since: i64, now: i64, hours: Hours) -> Option<bool> {
    let (at, dark) = hours.last(now, super::ahead());
    // A clock that was set back has not seen any of this. By a little it is only set right, or the summer is over.
    (since > now + 7200 || at > since).then_some(dark)
}

/// What is still to be done, and whether somebody is at it. A hand on the slider asks faster than a driver can follow: only the last word
/// of each counts.
#[derive(Default)]
struct Asked {
    on: Option<bool>,
    warmth: Option<f32>,
    /// Look whether the screens are still as they should be, and whether the evening has come.
    look: Option<Option<Hours>>,
    busy: bool,
}
static ASKED: Mutex<Asked> = Mutex::new(Asked { on: None, warmth: None, look: None, busy: false });
/// Only one at a time touches the screens and the file.
static HAND: Mutex<()> = Mutex::new(());
fn asked() -> std::sync::MutexGuard<'static, Asked> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Turn it on or off, choose the warmth, or only see to it that all is as it was chosen; `itself`: in the evening it goes on by itself, at
/// these hours. How it is then is posted; None where no screen takes it, and then a click leads to the settings of Windows.
pub fn ask(on: Option<bool>, warmth: Option<f32>, itself: Option<Hours>, post: Post<Option<Night>>) {
    let mut a = asked();
    (a.on, a.warmth, a.look) = (on.or(a.on), warmth.or(a.warmth), Some(itself));
    if std::mem::replace(&mut a.busy, true) {
        return;
    }
    drop(a);
    super::spawn("night", move || loop {
        let mut a = asked();
        let (on, warmth) = (a.on.take(), a.warmth.take());
        let Some(itself) = a.look.take() else {
            a.busy = false;
            return;
        };
        drop(a);
        post(see_to(on, warmth, itself));
    });
}
fn see_to(on: Option<bool>, warmth: Option<f32>, itself: Option<Hours>) -> Option<Night> {
    let _one = HAND.lock().unwrap_or_else(PoisonError::into_inner);
    see_at(&place(), screens, super::now(), (on, warmth, itself))
}
/// `file`: where it is written down; `screens`: those there are, asked for only if one of them may have to change.
fn see_at<L: Lamp>(file: &Path, screens: impl FnOnce() -> Vec<(String, L)>, now: i64, asked: (Option<bool>, Option<f32>, Option<Hours>)) -> Option<Night> {
    let (on, warmth, itself) = asked;
    let mut kept = Kept::load(file);
    let was = kept.clone();
    if let Some(on) = on {
        (kept.night.on, kept.since) = (on, now);
    } else if let Some(on) = itself.and_then(|hours| turned(kept.since, now, hours)) {
        (kept.night.on, kept.since) = (on, now);
    }
    if let Some(w) = warmth {
        kept.night.warmth = w.clamp(0.0, 1.0);
    }
    if !kept.night.on && kept.screens.is_empty() {
        if kept != was {
            kept.save(file);
        }
        return Some(kept.night);
    }
    let all = screens();
    let level = kept.night.level();
    let ways = ways(&all, &mut kept, level);
    // First on paper: should we fall right after, somebody still knows how the screens were.
    if kept != was && !kept.save(file) {
        return None;
    }
    let taken = walk(&ways, on.is_some() || warmth.is_none());
    if !kept.night.on && !taken.is_empty() {
        // What is known of those that are not there right now is kept until they are.
        kept.screens.retain(|id, _| !taken.contains(id));
        kept.save(file);
    }
    // With no screen that answers, as just after waking up, nothing is known yet.
    (!taken.is_empty() || ways.is_empty() || !kept.night.on).then_some(kept.night)
}
/// Take them all there together. Says which have arrived.
fn walk<L: Lamp>(ways: &[Way<L>], slowly: bool) -> Vec<String> {
    let begun = Instant::now();
    while slowly && ways.iter().any(|w| !w.still()) {
        let t = begun.elapsed().as_secs_f32() / FADE;
        if t >= 1.0 {
            break;
        }
        ways.iter().filter(|w| !w.still()).for_each(|w| w.go(t * t * (3.0 - 2.0 * t)));
        std::thread::sleep(Duration::from_millis(16));
    }
    // One that is as it should be is not touched: this is asked every minute.
    ways.iter().filter(|w| w.still() && w.to > 0.0 || w.arrive()).map(|w| w.id.to_owned()).collect()
}
/// Give every screen back what it had. What was chosen stays written down for the next start.
pub fn put_back() {
    let _one = HAND.lock().unwrap_or_else(PoisonError::into_inner);
    give_back(&place(), screens);
}
fn give_back<L: Lamp>(file: &Path, screens: impl FnOnce() -> Vec<(String, L)>) {
    let mut kept = Kept::load(file);
    if kept.screens.is_empty() {
        return;
    }
    let all = screens();
    let ways = ways(&all, &mut kept, 0.0);
    let done = walk(&ways, false);
    if !done.is_empty() {
        kept.screens.retain(|id, _| !done.contains(id));
        kept.save(file);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    /// A screen that takes no table with less than half of a colour, as Windows has it, and keeps ten bits.
    struct Made {
        now: RefCell<Table>,
        sets: Cell<usize>,
        deaf: bool,
    }
    impl Made {
        fn new(t: Table) -> Made {
            Made { now: RefCell::new(t), sets: Cell::new(0), deaf: false }
        }
    }
    impl Lamp for Made {
        fn get(&self) -> Option<Table> {
            Some(*self.now.borrow())
        }
        fn set(&self, t: &Table) {
            self.sets.set(self.sets.get() + 1);
            if !self.deaf && (0..768).all(|i| t[i] as u32 * 2 + 4 >= plain()[i] as u32) {
                *self.now.borrow_mut() = t.map(|v| v & 0xffc0);
            }
        }
    }
    /// As a calibration makes it: a little less red, and bent.
    fn tuned() -> Table {
        std::array::from_fn(|i| ((i % 256) as f32 / 255.0).powf(0.95).mul_add([0.96, 1.0, 0.98][i / 256] * 65535.0, 0.0) as u16)
    }
    fn one(t: Table) -> Vec<(String, Made)> {
        vec![("one".into(), Made::new(t))]
    }
    #[test]
    fn it_takes_blue_and_some_green_and_can_be_seen_at_the_least() {
        let t = warmed(&plain(), 1.0);
        assert_eq!(t[255], 65535);
        assert!((t[511] as f32 / 65535.0 - GREEN).abs() < 0.001 && (t[767] as f32 / 65535.0 - BLUE).abs() < 0.001);
        assert_eq!(warmed(&plain(), 0.0), plain());
        assert_eq!(warmed(&plain(), 7.0), t);
        assert!(Night { on: true, warmth: 0.0 }.level() > 0.1 && Night { on: false, warmth: 1.0 }.level() == 0.0);
        assert_eq!(Night { on: true, warmth: 9.0 }.level(), 1.0);
    }
    #[test]
    fn what_we_made_is_known_again_and_nothing_else() {
        for base in [plain(), tuned()] {
            for l in [0.0, 0.2, 0.5, 1.0] {
                let found = level(&base, &warmed(&base, l)).unwrap();
                assert!((found - l).abs() < 0.01, "{l} came back as {found}");
            }
        }
        assert_eq!(level(&plain(), &tuned()), None);
        let mut dark = plain();
        dark.iter_mut().for_each(|v| *v /= 2);
        assert_eq!(level(&plain(), &dark), None);
        assert_eq!(level(&[0; 768], &plain()), None, "no division by nothing");
    }
    #[test]
    fn a_screen_gets_back_what_it_had() {
        for base in [plain(), tuned()] {
            let all = one(base.map(|v| v & 0xffc0));
            let had = all[0].1.get().unwrap();
            let mut kept = Kept::default();
            assert_eq!(walk(&ways(&all, &mut kept, 0.8), false).len(), 1);
            assert!(!near(&all[0].1.get().unwrap(), &had));
            // Warmer, from where it is and not on top of it.
            let mut kept = Kept::read(&kept.text());
            assert_eq!(walk(&ways(&all, &mut kept, 0.9), false).len(), 1);
            assert_eq!(*kept.screens["one"], had);
            assert_eq!(walk(&ways(&all, &mut kept, 0.0), false).len(), 1);
            assert_eq!(all[0].1.get().unwrap(), had);
        }
    }
    #[test]
    fn a_screen_that_is_right_is_not_touched() {
        let all = one(plain());
        let mut kept = Kept::default();
        walk(&ways(&all, &mut kept, 0.6), false);
        let sets = all[0].1.sets.get();
        assert_eq!(walk(&ways(&all, &mut kept, 0.6), true).len(), 1);
        assert_eq!(all[0].1.sets.get(), sets);
        // Windows has put the plain table back, as it does when a screen is plugged in.
        *all[0].1.now.borrow_mut() = plain();
        assert_eq!(walk(&ways(&all, &mut kept, 0.6), false).len(), 1);
        assert!(all[0].1.get().unwrap()[767] < 50_000);
    }
    #[test]
    fn one_that_was_never_warm_is_left_alone() {
        let all = one(tuned());
        let mut kept = Kept::default();
        assert!(ways(&all, &mut kept, 0.0).is_empty() && kept.screens.is_empty());
        // Somebody else has put another table there since: that one is theirs, and stays.
        kept.screens.insert("one".into(), Box::new(plain()));
        assert_eq!(walk(&ways(&all, &mut kept, 0.0), false).len(), 0);
        assert_eq!(all[0].1.sets.get(), 0);
    }
    #[test]
    fn a_table_that_is_refused_gets_less_and_one_that_never_takes_any_is_said() {
        let mut odd = plain();
        odd[512..].iter_mut().for_each(|v| *v = (*v as f32 * 0.8) as u16);
        let all = vec![("odd".to_owned(), Made::new(odd))];
        assert_eq!(walk(&ways(&all, &mut Kept::default(), 1.0), false).len(), 1);
        assert!(all[0].1.get().unwrap()[767] < odd[767]);
        // Asked again, it stays as it is and does not swell and shrink every minute.
        let mut kept = Kept::default();
        kept.screens.insert("odd".into(), Box::new(odd));
        let sets = all[0].1.sets.get();
        assert_eq!((walk(&ways(&all, &mut kept, 1.0), true).len(), all[0].1.sets.get()), (1, sets));
        let mut all = one(plain());
        all[0].1.deaf = true;
        assert_eq!(walk(&ways(&all, &mut Kept::default(), 1.0), false).len(), 0);
    }
    #[test]
    fn it_comes_slowly_when_it_is_asked_to() {
        let all = one(plain());
        let begun = Instant::now();
        assert_eq!(walk(&ways(&all, &mut Kept::default(), 1.0), true).len(), 1);
        assert!(begun.elapsed().as_secs_f32() >= FADE && all[0].1.sets.get() > 3);
    }
    /// A folder of its own for the file, gone afterwards.
    struct Desk(PathBuf);
    impl Desk {
        fn new(name: &str) -> Desk {
            let dir = std::env::temp_dir().join(format!("Suave.Test.night.{name}.{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Desk(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join("night.txt")
        }
        fn kept(&self) -> Kept {
            Kept::load(&self.file())
        }
    }
    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    /// The screens are made anew for each look, as Windows gives them: what they show stays.
    fn these(all: &[(&str, std::rc::Rc<Made>)]) -> impl FnOnce() -> Vec<(String, std::rc::Rc<Made>)> {
        let all: Vec<_> = all.iter().map(|(id, s)| (id.to_string(), s.clone())).collect();
        move || all
    }
    impl Lamp for std::rc::Rc<Made> {
        fn get(&self) -> Option<Table> {
            Made::get(self)
        }
        fn set(&self, t: &Table) {
            Made::set(self, t)
        }
    }
    #[test]
    fn what_the_screens_had_is_on_disk_before_they_change_and_comes_back() {
        let desk = Desk::new("back");
        let screen = std::rc::Rc::new(Made::new(tuned().map(|v| v & 0xffc0)));
        let had = screen.get().unwrap();
        let all = [("one", screen.clone())];
        // Off and never touched: the screens are not even asked for, and nothing is written.
        let off = see_at(&desk.file(), || -> Vec<(String, std::rc::Rc<Made>)> { panic!("not asked") }, 100, (None, None, None));
        assert_eq!(off.map(|n| n.on), Some(false));
        assert!(!desk.file().exists());
        // A warmth chosen while it is off is only written down.
        let chosen = see_at(&desk.file(), || -> Vec<(String, std::rc::Rc<Made>)> { panic!("not asked") }, 100, (None, Some(3.0), None));
        assert_eq!((chosen.map(|n| n.warmth), desk.kept().night.warmth), (Some(1.0), 1.0));
        // On: what it had is written down.
        let on = see_at(&desk.file(), these(&all), 200, (Some(true), None, None));
        assert_eq!(on.map(|n| n.on), Some(true));
        assert_eq!((*desk.kept().screens["one"], desk.kept().since), (had, 200));
        assert!(!near(&screen.get().unwrap(), &had));
        // The end of the program gives it back and forgets it.
        give_back(&desk.file(), these(&all));
        assert_eq!(screen.get().unwrap(), had);
        assert!(desk.kept().screens.is_empty() && desk.kept().night.on, "what was chosen stays for the next start");
        give_back(&desk.file(), || -> Vec<(String, std::rc::Rc<Made>)> { panic!("nothing to give back") });
    }
    #[test]
    fn a_screen_that_is_away_keeps_its_note_until_it_is_back() {
        let desk = Desk::new("away");
        let (a, b) = (std::rc::Rc::new(Made::new(plain())), std::rc::Rc::new(Made::new(plain())));
        let both = [("a", a.clone()), ("b", b.clone())];
        see_at(&desk.file(), these(&both), 100, (Some(true), None, None));
        // The second one is unplugged, and it is turned off.
        see_at(&desk.file(), these(&both[..1]), 200, (Some(false), None, None));
        assert_eq!(desk.kept().screens.keys().collect::<Vec<_>>(), ["b"]);
        assert!(near(&a.get().unwrap(), &plain()));
        assert!(!near(&b.get().unwrap(), &plain()));
        // Back again: it gets what it had, though the night light is off.
        see_at(&desk.file(), these(&both), 300, (None, None, None));
        assert!(near(&b.get().unwrap(), &plain()));
        assert!(desk.kept().screens.is_empty());
    }
    #[test]
    fn nothing_is_changed_that_could_not_be_written_down_first() {
        let desk = Desk::new("shut");
        // A folder where the file should be: it cannot be written.
        std::fs::create_dir_all(desk.file().join("in the way")).unwrap();
        let screen = std::rc::Rc::new(Made::new(plain()));
        let all = [("one", screen.clone())];
        assert_eq!(see_at(&desk.file(), these(&all), 100, (Some(true), None, None)), None);
        assert_eq!(screen.sets.get(), 0);
    }
    #[test]
    fn what_is_written_down_comes_back_and_nonsense_does_no_harm() {
        let mut k = Kept { night: Night { on: true, warmth: 0.25 }, since: 1_798_588_837, ..Default::default() };
        k.screens.insert(r"MONITOR\ABC1234\{4d36e96e}\0001 with spaces".into(), Box::new(tuned()));
        k.screens.insert(r"\\.\DISPLAY2".into(), Box::new(plain()));
        assert_eq!(Kept::read(&k.text()), k);
        assert_eq!(Kept::read(""), Kept::default());
        let black = format!("on yes\nwarmth NaN\nsince x\nscreen a\t{}\nscreen b\tzz\nscreen c\t{}\nscreen\n\n?", "0".repeat(3072), "\u{e9}".repeat(1536));
        assert_eq!(Kept::read(&black), Kept::default());
        assert_eq!(Kept::read("warmth 7\n").night.warmth, 1.0);
    }
    #[test]
    fn the_evening_turns_it_on_and_the_morning_off() {
        // A day begins here.
        let day = 86_400 * 20_000;
        let hours = Hours { morning: MORNING, evening: EVENING, place: None };
        let turned = |since, now| turned(since, now, hours);
        let at = |h: i64, m: i64| day + h * 3600 + m * 60;
        assert_eq!(turned(at(12, 0), at(19, 59)), None);
        assert_eq!(turned(at(12, 0), at(20, 0)), Some(true));
        assert_eq!(turned(at(20, 0), at(20, 1)), None);
        // Turned off by hand at nine, it stays off until the next evening.
        assert_eq!(turned(at(21, 0), at(30, 59)), None);
        assert_eq!(turned(at(21, 0), at(31, 0)), Some(false));
        // The computer was off for days, or it is the first time.
        assert_eq!(turned(at(12, 0), at(24 * 3 + 2, 0)), Some(true));
        assert_eq!(turned(0, at(12, 0)), Some(false));
        assert_eq!(turned(at(48, 0), at(22, 0)), Some(true), "the clock was set back");
        assert_eq!(turned(at(22, 0) + 3, at(22, 0)), None, "it was only set right");
    }
    #[test]
    #[ignore = "looks at the screens of this computer, and changes nothing"]
    fn the_screens_say_what_they_have() {
        let all = screens();
        assert!(!all.is_empty());
        for (id, s) in &all {
            println!("{id}: {}", s.get().map_or("nothing".into(), |t| if t == plain() { "plain".into() } else { format!("{:?}", [t[255], t[511], t[767]]) }));
        }
        println!("in HDR: {:?}", in_hdr());
    }
    #[test]
    #[ignore = "makes the screens warm for a second"]
    fn the_screens_become_warm_and_are_as_before() {
        let all = screens();
        let had: Vec<_> = all.iter().map(|(_, s)| s.get().unwrap()).collect();
        let mut kept = Kept::default();
        let there = walk(&ways(&all, &mut kept, 1.0), true).len();
        let back = walk(&ways(&all, &mut kept, 0.0), true).len();
        assert_eq!((there, back), (all.len(), all.len()));
        assert!(all.iter().zip(had).all(|((_, s), had)| near(&s.get().unwrap(), &had)));
    }
}
