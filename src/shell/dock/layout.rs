//! Where everything in the bud of the dock stands, and what resting on an icon does when. Nothing here asks Windows.
use crate::base::rect::{rect, Rect};
use crate::shell::barmenu::Deed;
use std::time::{Duration, Instant};

/// Air around what is in the bud; below it only a little, for the dock has air of its own.
pub const EDGE: f32 = 12.0;
pub const FOOT: f32 = 8.0;
/// Between two cards, and inside one around what is on it.
const GAP: f32 = 8.0;
pub const PAD: f32 = 8.0;
/// The line with the title of a window, and from it to the picture.
pub const TITLE: f32 = 28.0;
const BELOW: f32 = 4.0;
/// The picture of a window: as large as this, and smaller when there are many, but never so small that nothing is seen.
const PICTURE: f32 = 200.0;
const SMALLEST: f32 = 112.0;
const SHAPE: f32 = 0.58;
/// Too many for pictures are a list of this width, of no more lines than this.
const LIST: f32 = 320.0;
const LINES: usize = 12;
const ENTRY: f32 = 40.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Previews {
    /// From the upper left corner of the bud.
    pub cards: Vec<Rect>,
    pub wide: f32,
    pub deep: f32,
    /// Only the titles: there are too many for pictures.
    pub list: bool,
    /// How many have no room even there.
    pub more: usize,
}
impl Previews {
    /// The line with the title, and the room for the picture.
    pub fn parts(card: Rect) -> (Rect, Rect) {
        let title = rect(card.x + PAD, card.y + PAD / 2.0 + 2.0, card.w - 2.0 * PAD, TITLE);
        let y = title.bottom() + BELOW;
        (title, rect(card.x + PAD, y, card.w - 2.0 * PAD, card.bottom() - PAD - y))
    }
}
/// `n` windows side by side within `wide`, or as a list within `deep`.
pub fn previews(n: usize, wide: f32, deep: f32) -> Previews {
    let n = n.max(1);
    let room = ((wide - 2.0 * EDGE - (n - 1) as f32 * GAP) / n as f32 - 2.0 * PAD).floor();
    if room >= SMALLEST {
        let w = room.min(PICTURE);
        let (cw, ch) = (w + 2.0 * PAD, PAD / 2.0 + 2.0 + TITLE + BELOW + (w * SHAPE).round() + PAD);
        let cards = (0..n).map(|k| rect(EDGE + k as f32 * (cw + GAP), EDGE, cw, ch)).collect();
        return Previews { cards, wide: 2.0 * EDGE + n as f32 * cw + (n - 1) as f32 * GAP, deep: EDGE + ch + FOOT, list: false, more: 0 };
    }
    let fit = (((deep - EDGE - FOOT) / ENTRY).floor() as usize).clamp(1, LINES);
    // The last line says how many are left out.
    let (shown, more) = if n > fit { (fit - 1, n - fit + 1) } else { (n, 0) };
    let cards = (0..shown).map(|k| rect(EDGE, EDGE + k as f32 * ENTRY, LIST - 2.0 * EDGE, ENTRY - 4.0)).collect();
    Previews { cards, wide: LIST, deep: EDGE + (shown + (more > 0) as usize) as f32 * ENTRY + FOOT, list: true, more }
}

/// What can be done with an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    New,
    Admin,
    Folder,
    Pin,
    Close,
}
/// What can be done with one of the two places at the end of the dock, or with a file of the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum End {
    Open,
    /// The folder a file is in, with the file marked.
    Show,
    Copy,
    /// The Recycle Bin, which asks first.
    Empty,
    Remove,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// The picture and the name of the app.
    Head,
    Name(&'static str),
    /// A file it had open lately, and one of its windows.
    Recent(usize),
    Window(usize),
    Gap,
    Act(Act),
    /// A line of the menu of the bar, and one keyboard layout in its list.
    Bar(Deed),
    Tongue(usize),
    /// How much is in the Recycle Bin, and what can be done with it or with the stack.
    Note,
    Place(End),
}
impl Row {
    pub fn chooses(self) -> bool {
        matches!(self, Row::Recent(_) | Row::Window(_) | Row::Act(_) | Row::Bar(_) | Row::Tongue(_) | Row::Place(_))
    }
    fn height(self) -> f32 {
        match self {
            Row::Head => 40.0,
            Row::Name(_) => 28.0,
            Row::Recent(_) | Row::Window(_) | Row::Act(_) | Row::Bar(_) | Row::Place(_) => 34.0,
            Row::Note => 24.0,
            // The language, and the keyboard below it.
            Row::Tongue(_) => 44.0,
            Row::Gap => 10.0,
        }
    }
}
/// What there is to put into the menu.
#[derive(Clone, Copy, Debug, Default)]
pub struct Offer {
    pub recent: usize,
    pub windows: usize,
    /// It is a program in a file: it can be run as an administrator and its folder opened.
    pub file: bool,
    /// It is a folder, a file or a shortcut: its place can be opened.
    pub place: bool,
}
pub const MENU: f32 = 310.0;
const MOST_RECENT: usize = 6;
const MOST_WINDOWS: usize = 8;
const FEW: usize = 3;

fn rows(recent: usize, windows: usize, o: &Offer) -> Vec<Row> {
    let mut all = vec![Row::Head];
    if recent > 0 {
        all.push(Row::Name("Recent"));
        all.extend((0..recent).map(Row::Recent));
    }
    if windows > 0 {
        all.push(Row::Name(if windows == 1 { "Window" } else { "Windows" }));
        all.extend((0..windows).map(Row::Window));
    }
    all.push(Row::Gap);
    all.push(Row::Act(Act::New));
    if o.file {
        all.push(Row::Act(Act::Admin));
    }
    if o.file || o.place {
        all.push(Row::Act(Act::Folder));
    }
    all.push(Row::Act(Act::Pin));
    if o.windows > 0 {
        all.push(Row::Act(Act::Close));
    }
    all
}
/// The lines of the menu, as many as fit within `deep`: the windows give way first, for they can also be seen by resting on the icon,
/// down to a few, then the recent files, then the rest of the windows. What is done with the app always stays.
pub fn menu(o: &Offer, deep: f32) -> Vec<Row> {
    let (mut recent, mut windows) = (o.recent.min(MOST_RECENT), o.windows.min(MOST_WINDOWS));
    loop {
        let all = rows(recent, windows, o);
        if tall(&all) <= deep || recent + windows == 0 {
            return all;
        }
        if windows > FEW || recent == 0 {
            windows -= 1;
        } else {
            recent -= 1;
        }
    }
}
pub fn tall(rows: &[Row]) -> f32 {
    EDGE + AIR + rows.iter().map(|r| r.height()).sum::<f32>() + FOOT + AIR / 2.0
}
/// Between the lines of a menu and its sides, and above the first: its corners are round, and nothing may come close to them.
const AIR: f32 = 6.0;
/// From the upper left corner of the bud.
pub fn places(rows: &[Row]) -> Vec<Rect> {
    places_in(rows, MENU)
}
/// The same in a menu of another width.
pub fn places_in(rows: &[Row], wide: f32) -> Vec<Rect> {
    let mut y = EDGE + AIR;
    rows.iter()
        .map(|r| {
            let at = rect(EDGE - 2.0 + AIR, y, wide - 2.0 * (EDGE - 2.0 + AIR), r.height());
            y += r.height();
            at
        })
        .collect()
}
/// The arrow keys: to the next line that can be chosen, around at the ends.
pub fn step(rows: &[Row], at: Option<Row>, by: i32) -> Option<Row> {
    let can: Vec<Row> = rows.iter().copied().filter(|r| r.chooses()).collect();
    let n = can.len() as i32;
    let to = match at.and_then(|a| can.iter().position(|c| *c == a)) {
        Some(k) => (k as i32 + by).rem_euclid(n.max(1)),
        None if by > 0 => 0,
        None => n - 1,
    };
    can.get(to.max(0) as usize).copied()
}

/// How long the pointer rests on an icon before its windows come out, and how long they stay when it has gone, so that it can get
/// to them.
pub const DWELL: Duration = Duration::from_millis(320);
/// So long before the windows come out, what will hold their pictures is made: the icons are at rest by then, and nothing waits for it
/// when the movement begins.
pub const AHEAD: Duration = Duration::from_millis(100);
pub const GRACE: Duration = Duration::from_millis(260);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hover {
    #[default]
    Idle,
    Waiting(String, Instant),
    Open(String),
    Leaving(String, Instant),
    /// Clicked: nothing comes out of this icon until the pointer has been elsewhere.
    Shut(String),
}
impl Hover {
    /// The app whose windows are to be seen.
    pub fn open(&self) -> Option<&str> {
        match self {
            Hover::Open(a) | Hover::Leaving(a, _) => Some(a),
            _ => None,
        }
    }
    /// When it changes if nothing else happens.
    pub fn due(&self) -> Option<Instant> {
        match self {
            Hover::Waiting(_, t) | Hover::Leaving(_, t) => Some(*t),
            _ => None,
        }
    }
    /// `over`: the app in the dock under the pointer, and whether it has windows. `inside`: the pointer is on what has come out.
    pub fn next(&self, over: Option<(&str, bool)>, inside: bool, now: Instant) -> Hover {
        let windows = over.filter(|o| o.1).map(|o| o.0);
        let idle = || windows.map_or(Hover::Idle, |a| Hover::Waiting(a.into(), now + DWELL));
        match self {
            Hover::Idle => idle(),
            Hover::Waiting(a, t) if windows == Some(a.as_str()) => {
                if now >= *t {
                    Hover::Open(a.clone())
                } else {
                    self.clone()
                }
            }
            Hover::Waiting(..) => idle(),
            Hover::Open(a) | Hover::Leaving(a, _) if inside => Hover::Open(a.clone()),
            // Out already, it goes on to the next one at once.
            Hover::Open(_) | Hover::Leaving(..) if windows.is_some() => Hover::Open(windows.unwrap_or_default().into()),
            Hover::Open(a) => Hover::Leaving(a.clone(), now + GRACE),
            Hover::Leaving(_, t) if now >= *t => Hover::Idle,
            Hover::Leaving(..) => self.clone(),
            Hover::Shut(a) if over.is_some_and(|o| o.0 == a) => self.clone(),
            Hover::Shut(_) => idle(),
        }
    }
}

/// Where an icon that is pulled to `x` belongs among the others, whose middles are given from left to right.
pub fn drop_place(others: &[f32], x: f32) -> usize {
    others.iter().filter(|c| **c < x).count()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn previews_fit_the_screen() {
        for n in 1..60 {
            for (wide, deep) in [(1860.0, 900.0), (1180.0, 560.0), (700.0, 300.0)] {
                let p = previews(n, wide, deep);
                assert!(p.wide <= wide && p.deep <= deep + 0.5, "{n} {wide}: {} {}", p.wide, p.deep);
                assert_eq!(p.cards.len() + p.more, n);
                for c in &p.cards {
                    assert!(c.x >= 0.0 && c.right() <= p.wide && c.bottom() <= p.deep);
                    assert_eq!((c.x, c.y, c.w), (c.x.round(), c.y.round(), c.w.round()));
                }
                assert!(p.cards.windows(2).all(|w| if p.list { w[0].bottom() < w[1].y } else { w[0].right() + GAP == w[1].x }));
            }
        }
        let one = previews(1, 1860.0, 900.0);
        let (title, picture) = Previews::parts(one.cards[0]);
        assert_eq!((picture.w, picture.h), (200.0, 116.0));
        assert!(title.bottom() < picture.y && picture.bottom() + PAD == one.cards[0].bottom());
        assert!(!previews(7, 1860.0, 900.0).list && previews(30, 1860.0, 900.0).list);
    }
    #[test]
    fn a_menu_gives_up_windows_before_files_and_keeps_what_can_be_done() {
        let o = Offer { recent: 20, windows: 3, file: true, place: false };
        let all = menu(&o, 2000.0);
        assert_eq!(all.iter().filter(|r| matches!(r, Row::Recent(_))).count(), 6);
        assert_eq!(all.iter().filter(|r| matches!(r, Row::Window(_))).count(), 3);
        for act in [Act::New, Act::Admin, Act::Folder, Act::Pin, Act::Close] {
            assert!(all.contains(&Row::Act(act)));
        }
        let count = |all: &[Row]| (all.iter().filter(|r| matches!(r, Row::Recent(_))).count(), all.iter().filter(|r| matches!(r, Row::Window(_))).count());
        let many = Offer { windows: 8, ..o };
        let fits = tall(&menu(&many, 2000.0)) - 100.0;
        assert_eq!(count(&menu(&many, fits)), (6, 5));
        let short = menu(&o, 420.0);
        assert!(tall(&short) <= 420.0 && count(&short).1 == 3 && count(&short).0 < 6, "{:?}", count(&short));
        let none = menu(&o, 100.0);
        assert!(!none.iter().any(|r| matches!(r, Row::Name(_) | Row::Recent(_) | Row::Window(_))) && none.contains(&Row::Act(Act::Close)));
        // A folder or a document can be opened where it lies, and nothing more.
        let place = menu(&Offer { place: true, ..Default::default() }, 2000.0);
        assert_eq!(place, [Row::Head, Row::Gap, Row::Act(Act::New), Row::Act(Act::Folder), Row::Act(Act::Pin)]);
        // An app from the Store that does not run.
        let bare = menu(&Offer::default(), 2000.0);
        assert_eq!(bare, [Row::Head, Row::Gap, Row::Act(Act::New), Row::Act(Act::Pin)]);
        let at = places(&all);
        assert!(at.windows(2).all(|w| w[0].bottom() == w[1].y) && at.last().map(|r| r.bottom() + FOOT + AIR / 2.0) == Some(tall(&all)));
    }
    #[test]
    fn the_arrows_go_round_the_lines_that_can_be_chosen() {
        let rows = menu(&Offer { windows: 1, ..Default::default() }, 900.0);
        let (first, last) = (Row::Window(0), Row::Act(Act::Close));
        assert_eq!((step(&rows, None, 1), step(&rows, None, -1)), (Some(first), Some(last)));
        assert_eq!((step(&rows, Some(last), 1), step(&rows, Some(first), -1)), (Some(first), Some(last)));
        // The recent files come a moment after the menu, and what was chosen stays chosen. A line that has gone is begun anew.
        let more = menu(&Offer { recent: 3, windows: 1, ..Default::default() }, 900.0);
        assert_eq!(step(&more, Some(Row::Act(Act::New)), -1), Some(first));
        assert_eq!(step(&rows, Some(Row::Recent(1)), 1), Some(first));
        assert_eq!(step(&[Row::Head], None, 1), None);
    }
    #[test]
    fn resting_opens_and_leaving_takes_a_moment() {
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        let a = Hover::Idle.next(Some(("a", true)), false, at(0));
        assert_eq!(a, Hover::Waiting("a".into(), at(0) + DWELL));
        assert_eq!((a.open(), a.due()), (None, Some(at(0) + DWELL)));
        // Passing by is not resting.
        assert!(matches!(a.next(Some(("b", true)), false, at(100)), Hover::Waiting(b, t) if b == "b" && t == at(100) + DWELL));
        assert_eq!(a.next(None, false, at(100)), Hover::Idle);
        assert_eq!(a.next(Some(("a", true)), false, at(100)), a);
        let open = a.next(Some(("a", true)), false, at(400));
        assert_eq!(open, Hover::Open("a".into()));
        // Out already, the next icon has it at once.
        assert_eq!(open.next(Some(("b", true)), false, at(410)), Hover::Open("b".into()));
        let gone = open.next(None, false, at(500));
        assert_eq!((gone.open(), gone.due()), (Some("a"), Some(at(500) + GRACE)));
        assert_eq!(gone.next(None, true, at(600)), open);
        assert_eq!(gone.next(None, false, at(600)), gone);
        assert_eq!(gone.next(None, false, at(800)), Hover::Idle);
        // An icon without windows has nothing to show.
        assert_eq!(Hover::Idle.next(Some(("p", false)), false, at(0)), Hover::Idle);
        assert!(matches!(open.next(Some(("p", false)), false, at(0)), Hover::Leaving(..)));
        // After a click the same icon keeps quiet.
        let shut = Hover::Shut("a".into());
        assert_eq!(shut.next(Some(("a", true)), false, at(900)), shut);
        assert!(matches!(shut.next(Some(("b", true)), false, at(900)), Hover::Waiting(..)));
        assert_eq!(shut.next(None, false, at(900)), Hover::Idle);
    }
    #[test]
    fn a_pulled_icon_finds_its_place() {
        let others = [100.0, 160.0, 220.0];
        assert_eq!([50.0, 130.0, 190.0, 400.0].map(|x| drop_place(&others, x)), [0, 1, 2, 3]);
    }
}
