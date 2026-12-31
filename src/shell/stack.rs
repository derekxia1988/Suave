//! The two places at the end of the dock, beyond a thin line: the Downloads folder as a stack, and the Recycle Bin. A click on the
//! stack lets its newest files fan out of the icon, or swell out as a grid where there is no room for that. What is in the folder
//! and in the bin is asked when the dock comes out and when the stack is clicked, and at no other time.
use super::dock::layout::{End, Hover, Row};
use super::{sure, Id, Panel, Shell, Slot, Sure, ASKED};
use crate::base::fan::{self, Ground};
use crate::base::rect::{rect, Rect};
use crate::base::side::Side;
use crate::gfx::Kept;
use crate::motion::Spring;
use crate::os::bin;
use crate::os::downloads::{self, File, Listing};
use crate::os::picture::Picture;
use crate::os::{self, apps, clip, window};
use crate::prefs::StackView;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The places. No app id or path can begin like this, or like a gap that is kept for something that is carried.
pub const STACK: &str = "\u{2}downloads";
pub const BIN: &str = "\u{2}bin";
/// What a menu about one file of the stack is called begins so; its path follows.
const FILE: &str = "\u{2}file:";

/// The room between the apps and the two places, beyond that between two icons, in which the line is drawn.
pub const DIVIDE: f32 = 9.0;
/// The names in the fan are no wider than this.
pub const NAME: f32 = 210.0;
/// Before the name of a capsule, and between it and the picture.
pub const BEFORE: f32 = 18.0;
pub const BETWEEN: f32 = 8.0;
/// Asked not long ago, the folder is not read again.
const FRESH: Duration = Duration::from_secs(1);
/// So long an answer is waited for before the folder is asked again: it may be on a server.
const PATIENCE: Duration = Duration::from_secs(30);

pub fn is_end(id: &str) -> bool {
    id == STACK || id == BIN
}
/// One of the two places, or a file of the stack.
pub fn mine(id: &str) -> bool {
    is_end(id) || id.starts_with(FILE)
}
pub fn file_id(path: &str) -> String {
    format!("{FILE}{path}")
}
pub fn file_of(id: &str) -> Option<&str> {
    id.strip_prefix(FILE)
}
/// The place in the dock that what has come out stands above.
pub fn place_of(id: &str) -> &str {
    if id.starts_with(FILE) {
        STACK
    } else {
        id
    }
}
/// What one of them is called.
pub fn title(id: &str) -> Option<String> {
    match id {
        STACK => Some("Downloads".into()),
        BIN => Some("Recycle Bin".into()),
        _ => file_of(id).map(|p| p.rsplit(['\\', '/']).next().unwrap_or(p).to_owned()),
    }
}

/// One place of the fan or the grid.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    File(File),
    /// Opens the folder itself.
    Folder,
    /// There is nothing to show, and why.
    Note(&'static str),
}
impl Item {
    /// Can it be clicked? Says what a click on it opens: a file, or with an empty path the folder.
    pub fn path(&self) -> Option<&str> {
        match self {
            Item::File(f) => Some(&f.path),
            Item::Folder => Some(""),
            Item::Note(_) => None,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Item::File(f) => &f.name,
            Item::Folder => "Open folder",
            Item::Note(n) => n,
        }
    }
}
/// What the stack holds, the newest file first and the folder last. `listing`: none while the folder is still being read.
pub fn items(listing: Option<&Listing>) -> Vec<Item> {
    let mut all: Vec<Item> = match listing {
        None => vec![Item::Note("Looking\u{2026}")],
        Some(l) if l.missing => vec![Item::Note("Cannot be read")],
        Some(l) if l.files.is_empty() => vec![Item::Note("Nothing here")],
        Some(l) => l.files.iter().cloned().map(Item::File).collect(),
    };
    all.push(Item::Folder);
    all
}
/// The arrow keys: by so many places among those that can be clicked, around at the ends.
pub fn step(items: &[Item], at: Option<usize>, by: i32) -> Option<usize> {
    let can: Vec<usize> = (0..items.len()).filter(|k| items[*k].path().is_some()).collect();
    let n = can.len() as i32;
    let to = match at.and_then(|a| can.iter().position(|c| *c == a)) {
        Some(k) => (k as i32 + by).rem_euclid(n.max(1)),
        None if by > 0 => 0,
        None => n - 1,
    };
    can.get(to.max(0) as usize).copied()
}
/// The lines of the menu of one of the two places, or of a file of the stack.
pub fn rows(id: &str, bin: Option<bin::State>) -> Vec<Row> {
    let mut all = vec![Row::Head];
    if id == BIN {
        all.push(Row::Note);
    }
    all.push(Row::Gap);
    all.push(Row::Place(End::Open));
    if file_of(id).is_some() {
        all.extend([Row::Place(End::Show), Row::Place(End::Copy)]);
    } else {
        // Nothing to empty, nothing to offer.
        if id == BIN && bin.is_some_and(|b| b.items > 0) {
            all.push(Row::Place(End::Empty));
        }
        all.push(Row::Place(End::Remove));
    }
    all
}

/// The fan as it was laid out last: what stands where, the names cut to their width.
#[derive(Clone, Default)]
pub struct Laid {
    pub fan: fan::Fan,
    pub items: Vec<Item>,
    pub names: Vec<String>,
    /// Where the drops come out of.
    pub from: (f32, f32),
}

/// What the dock knows of its two places.
#[derive(Default)]
pub struct Ends {
    /// The folder as it was read last.
    pub listing: Option<Listing>,
    pub bin: Option<bin::State>,
    /// The small pictures of the files that are pictures, and when each file was from.
    pub thumbs: HashMap<String, (u64, Option<Kept>)>,
    /// Another folder than that of the downloads, for the tour.
    pub folder: Option<PathBuf>,
    pub laid: Laid,
    /// The capsules of the fan on their springs.
    pub tiles: fan::Stagger,
    /// The place the arrow keys are on.
    pub sel: Option<usize>,
    asked: Option<Instant>,
    waiting: Option<Instant>,
    /// Was the dock out, and the pointer near it, when it was looked at last?
    was: (bool, bool),
}
impl Ends {
    /// The pictures go from the graphics card.
    pub fn let_go(&mut self) {
        self.thumbs.values_mut().filter_map(|t| t.1.as_mut()).for_each(Kept::let_go);
    }
    /// The newest file, which the icon of the stack shows.
    pub fn newest(&self) -> Option<&File> {
        self.listing.as_ref().and_then(|l| l.files.first())
    }
}

impl Shell {
    // ---------------------------------------------------------------- their places in the dock

    /// Out of the places there are, those of the two, as they are chosen now: for `make_room`, which puts them last.
    pub(super) fn take_ends(&mut self, old: &mut Vec<Slot>, first: bool) -> Vec<Slot> {
        let chosen = [(STACK, self.prefs.downloads), (BIN, self.prefs.bin)];
        chosen
            .into_iter()
            .filter_map(|(id, on)| {
                let mut s = match old.iter().position(|s| s.id == id) {
                    Some(i) => old.remove(i),
                    None if on => {
                        let (there, size) = (Spring::unit(first as u8 as f32, 18.0), Spring::unit(1.0, super::speed::TOUCH));
                        Slot { id: id.into(), there, size, shift: Spring::px(0.0, super::speed::SHAPE), at: 0 }
                    }
                    None => return None,
                };
                s.there.go(on as u8 as f32);
                Some(s)
            })
            .collect()
    }
    /// The room for the line before the `i`th place of the dock. `of`: how much of a place is there, now or in the end.
    pub(crate) fn dock_lead(&self, i: usize, of: fn(&Spring) -> f32) -> f32 {
        let end = |k: usize| self.slots.get(k).is_some_and(|s| is_end(&s.id));
        if !end(i) || i > 0 && end(i - 1) {
            return 0.0;
        }
        let most = |slots: &[Slot]| slots.iter().map(|s| of(&s.there)).fold(0.0, f32::max).clamp(0.0, 1.0);
        DIVIDE * most(&self.slots[..i]) * most(&self.slots[i..])
    }
    /// The same for the whole dock.
    pub(crate) fn dock_leads(&self, of: fn(&Spring) -> f32) -> f32 {
        (0..self.slots.len()).map(|i| self.dock_lead(i, of)).sum()
    }
    /// One of them has been turned on or off.
    pub(crate) fn ends_chosen(&mut self) {
        let tasks = self.tasks.clone();
        self.make_room(&tasks);
        self.dock_w = self.dock_room();
        self.ends_ask(true);
        self.settle();
        self.touch();
    }

    // ---------------------------------------------------------------- what is in them

    /// Ask anew when the dock has come out or the pointer has come to it.
    pub(crate) fn ends_look(&mut self) {
        let on = self.prefs.downloads || self.prefs.bin;
        let now = (on && !self.hidden && self.dock_d.goal > 0.0, on && !self.hidden && self.near);
        let was = std::mem::replace(&mut self.dock.ends.was, now);
        // Not while the files are out: none of them is to move away from under the pointer.
        if (now.0 && !was.0 || now.1 && !was.1) && !(self.dock.up && self.stack_out()) {
            self.ends_ask(false);
        }
    }
    /// For their menus, which say what is in them now.
    pub(crate) fn ends_look_again(&mut self) {
        self.ends_ask(true);
    }
    /// `anyway`: also if it has just been asked.
    fn ends_ask(&mut self, anyway: bool) {
        let e = &mut self.dock.ends;
        if !anyway && e.asked.is_some_and(|t| t.elapsed() < FRESH) {
            return;
        }
        e.asked = Some(Instant::now());
        if self.prefs.downloads && e.waiting.is_none_or(|t| t.elapsed() > PATIENCE) {
            e.waiting = Some(Instant::now());
            let have = e.thumbs.iter().map(|(p, t)| (p.clone(), t.0)).collect();
            // Twice the largest that the pictures are shown at, for the shorter side of a wide one has to fill them too.
            let px = (128.0 * self.monitor.scale) as u32;
            self.sys.downloads(e.folder.clone(), have, px);
        }
        if self.prefs.bin {
            self.sys.bin();
        }
    }
    /// The folder has been read.
    pub(crate) fn downloads_told(&mut self, l: Listing) {
        let e = &mut self.dock.ends;
        e.waiting = None;
        e.thumbs.retain(|path, t| l.files.iter().any(|f| f.path == *path && f.at == t.0));
        if e.listing.as_ref() != Some(&l) {
            // What was chosen stays chosen, wherever it stands now.
            let was = e.sel.and_then(|k| items(e.listing.as_ref()).get(k).and_then(Item::path).map(str::to_owned));
            e.sel = was.and_then(|p| items(Some(&l)).iter().position(|i| i.path() == Some(p.as_str())));
        }
        e.listing = Some(l);
        self.ends_changed();
    }
    /// The small picture of one file.
    pub(crate) fn thumb_told(&mut self, path: String, at: u64, p: Option<Picture>) {
        self.dock.ends.thumbs.insert(path, (at, p.and_then(Kept::new)));
        self.touch();
    }
    pub(crate) fn bin_told(&mut self, b: bin::State) {
        self.dock.ends.bin = Some(b);
        self.ends_changed();
    }
    fn ends_changed(&mut self) {
        if self.dock.up && self.dock.shown.as_ref().is_some_and(|s| mine(&s.app)) {
            self.bud_aim();
            self.settle();
        }
        self.touch();
    }

    // ---------------------------------------------------------------- clicks

    /// A click on one of the two places.
    pub(crate) fn end_click(&mut self, id: &str) {
        if id == BIN {
            self.dock_done(id);
            return self.open_place(bin::PLACE.into());
        }
        // The same again puts it away.
        if self.dock.up && self.stack_out() {
            self.dock.hover = Hover::Shut(id.into());
            return self.show(None);
        }
        if self.hidden || self.leaving.is_some() {
            return;
        }
        self.ends_ask(true);
        self.dock.ends.sel = None;
        self.dock.hover = Hover::Shut(id.into());
        self.turn(Some(Panel::Menu), true);
        self.bud_open(id, false);
    }
    /// The middle button on one of them: straight to the folder.
    pub(crate) fn end_middle(&mut self, id: &str) {
        self.dock_done(id);
        let place = if id == BIN { bin::PLACE.into() } else { self.folder_shown() };
        self.open_place(place);
    }
    /// Are the files of the stack out, as a fan or a grid?
    pub(crate) fn stack_out(&self) -> bool {
        self.dock.shown.as_ref().is_some_and(|s| s.app == STACK && !s.menu)
    }
    fn folder_shown(&self) -> String {
        self.dock.ends.listing.as_ref().map(|l| l.folder.clone()).unwrap_or_else(|| "shell:Downloads".into())
    }
    fn open_place(&mut self, what: String) {
        if what.is_empty() || self.discreet {
            return;
        }
        window::allow();
        os::spawn("open", move || {
            // The bin, and the folder before it has been read, are known to Windows by a name of their own.
            if what.starts_with("shell:") {
                os::open(&what);
            } else {
                downloads::open(&what);
            }
        });
    }
    /// A file of the stack was chosen; an empty path is the folder.
    pub(crate) fn piled(&mut self, path: &str) {
        let what = if path.is_empty() { self.folder_shown() } else { path.to_owned() };
        // Whatever is started may only come to the front while the keyboard is still ours to give.
        self.turn(None, false);
        self.bud_close();
        self.open_place(what);
    }
    /// The other button on a file: what can be done with it swells out in place of the stack.
    pub(crate) fn file_menu(&mut self, path: &str) {
        if path.is_empty() {
            return self.dock_menu(STACK);
        }
        self.turn(Some(Panel::Menu), true);
        self.bud_open(&file_id(path), true);
    }
    /// A line of one of these menus was chosen.
    pub(super) fn end_row(&mut self, id: &str, row: Row) {
        let Row::Place(what) = row else { return };
        let file = file_of(id).map(str::to_owned);
        match what {
            End::Empty => {
                let row = Id::Row(row);
                match sure(self.armed.as_ref().filter(|a| a.0 == row).map(|a| a.1), Instant::now()) {
                    Sure::Ask => {
                        self.armed = Some((row, Instant::now() + ASKED));
                        // The number in the question is that of now.
                        self.sys.bin();
                        return self.touch();
                    }
                    Sure::Wait => return self.armed = Some((row, Instant::now() + ASKED)),
                    Sure::Yes => {}
                }
                self.armed = None;
                self.turn(None, true);
                // A tour empties nothing.
                self.sys.empty_bin();
            }
            End::Open => match file {
                Some(path) => self.piled(&path),
                None => {
                    let place = if id == BIN { bin::PLACE.into() } else { self.folder_shown() };
                    self.turn(None, false);
                    self.open_place(place);
                }
            },
            End::Show => {
                self.turn(None, false);
                if let (Some(path), false) = (file, self.discreet) {
                    window::allow();
                    os::spawn("open", move || apps::show_in_folder(&path));
                }
            }
            End::Copy => {
                self.turn(None, true);
                // Nor does it touch the clipboard.
                if let (Some(path), false) = (file, self.discreet) {
                    os::spawn("copy", move || {
                        clip::write_files(&[path]);
                    });
                }
            }
            End::Remove => {
                self.turn(None, true);
                let was = self.prefs.clone();
                if id == BIN {
                    self.prefs.bin = false;
                } else {
                    self.prefs.downloads = false;
                }
                self.apply(&was);
            }
        }
    }
    /// Has it been asked whether the bin is to be emptied?
    pub(crate) fn emptying(&self) -> bool {
        let row = Id::Row(Row::Place(End::Empty));
        self.armed.as_ref().is_some_and(|a| a.0 == row)
    }
    /// The line about what is in the bin, and the question before it is emptied.
    pub(crate) fn end_note(&self) -> String {
        match self.dock.ends.bin {
            None => "Looking\u{2026}".into(),
            Some(b) if self.emptying() => bin::question(b),
            Some(b) => bin::words(b),
        }
    }

    // ---------------------------------------------------------------- the fan

    /// What the fan has to go by.
    pub(crate) fn fan_ground(&self) -> Ground {
        let places = self.dock_places();
        let at = self.slots.iter().position(|s| s.id == STACK).and_then(|i| places.get(i)).map_or_else(|| self.dock_mid(), |p| p.0);
        Ground { side: self.dock_at, screen: self.screen(), icon: at, face: self.dock_lift_goal() + self.dock_h(), taken: Side::ALL.map(|s| self.thick(s)) }
    }
    /// Is it chosen, and is there room for it?
    pub(crate) fn fan_fits(&self) -> bool {
        self.prefs.stack == StackView::Fan && fan::fits(&self.fan_ground(), items(self.dock.ends.listing.as_ref()).len())
    }
    /// How large the bud is for the stack: nothing for a fan, which is not in the bud.
    pub(crate) fn stack_size(&self) -> (f32, f32) {
        if self.fan_fits() {
            return (0.0, 0.0);
        }
        let g = self.stack_grid();
        (g.wide, g.deep)
    }
    pub(crate) fn stack_grid(&self) -> fan::Grid {
        let (wide, deep) = self.bud_room();
        fan::grid(items(self.dock.ends.listing.as_ref()).len(), wide, deep)
    }
    /// The widest a name can be and keep within `room`, its middle left out.
    pub(crate) fn fit_name(&mut self, name: &str, size: f32, weight: u32, room: f32) -> String {
        if self.g.width(name, size, weight) <= room {
            return name.to_owned();
        }
        let (mut low, mut high) = (4, name.chars().count().min(80));
        while low < high {
            let mid = (low + high).div_ceil(2);
            if self.g.width(&fan::shortened(name, mid), size, weight) <= room {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        fan::shortened(name, low)
    }
    fn lay_fan(&mut self) {
        let items = items(self.dock.ends.listing.as_ref());
        let names: Vec<String> = items.iter().map(|i| self.fit_name(i.name(), 13.0, 600, NAME)).collect();
        let widths: Vec<f32> = names.iter().map(|n| (BEFORE + self.g.width(n, 13.0, 600).ceil() + BETWEEN + fan::TALL).round()).collect();
        let ground = self.fan_ground();
        let Some(fan) = fan::fan(&ground, &widths) else { return };
        self.dock.ends.laid = Laid { fan, items, names, from: fan::source(&ground) };
    }
    /// Let `dt` seconds pass for the capsules.
    pub(crate) fn ends_step(&mut self, dt: f32) {
        let wanted = self.dock.up && self.stack_out() && self.fan_fits();
        if wanted {
            self.lay_fan();
        }
        let n = if wanted { self.dock.ends.laid.items.len() } else { 0 };
        let e = &mut self.dock.ends;
        if n > 0 || e.tiles.out() || e.tiles.moving() {
            e.tiles.want(n);
            e.tiles.step(dt);
        }
    }
    /// The pointer has come to one of them: the arrow keys go on from there.
    pub(super) fn piled_point(&mut self, path: &str) {
        self.dock.ends.sel = items(self.dock.ends.listing.as_ref()).iter().position(|i| i.path() == Some(path));
    }
    /// Where the capsules take clicks: each with a little around it, so that there is no way through between them, and the way up
    /// from the dock.
    pub(crate) fn fan_hits(&self) -> Vec<Rect> {
        let e = &self.dock.ends;
        if !e.tiles.out() || e.laid.fan.tiles.is_empty() {
            return vec![];
        }
        let mut all: Vec<Rect> = e.laid.fan.tiles.iter().map(|r| r.inset(-4.0, -4.0)).collect();
        // From the face of the dock to the first.
        let (from, first) = (e.laid.from, e.laid.fan.tiles[0]);
        let (x0, y0) = (first.cx().min(from.0), first.cy().min(from.1));
        let (x1, y1) = (first.cx().max(from.0), first.cy().max(from.1));
        all.push(rect(x0, y0, x1 - x0, y1 - y0).inset(-fan::TALL / 2.0, -fan::TALL / 2.0));
        all
    }
    pub(crate) fn on_fan(&self) -> bool {
        self.mouse.is_some_and(|(x, y)| self.fan_hits().iter().any(|r| r.has(x, y)))
    }
    /// The keys while the files are out.
    pub(super) fn stack_key(&mut self, k: VIRTUAL_KEY) {
        let items = items(self.dock.ends.listing.as_ref());
        let fanned = self.fan_fits();
        let across = if fanned { 1 } else { self.stack_grid().across as i32 };
        // In a fan "up" is the next one only where it goes up.
        let up = self.dock.ends.laid.fan.tiles.windows(2).next().is_none_or(|w| w[1].y < w[0].y);
        let tall = if !fanned {
            -across
        } else if up {
            1
        } else {
            -1
        };
        let by = match k {
            VK_UP => tall,
            VK_DOWN => -tall,
            VK_LEFT if !fanned => -1,
            VK_RIGHT if !fanned => 1,
            VK_TAB if crate::win::held(VK_SHIFT) => -1,
            VK_TAB => 1,
            VK_SPACE => return self.glance_piled(true),
            // The one on the card is meant, if there is one, wherever the pointer lies.
            VK_RETURN if !self.glance.path.is_empty() => {
                let path = self.glance.path.clone();
                return self.piled(&path);
            }
            VK_RETURN => {
                let at = self.dock.ends.sel.or_else(|| step(&items, None, 1));
                if let Some(path) = at.and_then(|k| items.get(k)).and_then(Item::path).map(str::to_owned) {
                    self.piled(&path);
                }
                return;
            }
            _ => return,
        };
        // The first key lands on the newest, whichever it is.
        let at = self.dock.ends.sel;
        self.dock.ends.sel = step(&items, at, if at.is_none() { 1 } else { by });
        self.glance_piled(false);
        self.touch();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn file(name: &str) -> File {
        File { name: name.into(), path: format!(r"C:\Nobody\{name}"), at: 1, size: 1, cloud: false }
    }
    #[test]
    fn the_stack_holds_the_files_and_the_folder_last() {
        let l = Listing { folder: "x".into(), files: vec![file("b"), file("a")], missing: false };
        let all = items(Some(&l));
        assert_eq!(all.iter().map(Item::name).collect::<Vec<_>>(), ["b", "a", "Open folder"]);
        assert_eq!(all.iter().map(Item::path).collect::<Vec<_>>(), [Some(r"C:\Nobody\b"), Some(r"C:\Nobody\a"), Some("")]);
        for (listing, note) in [(None, "Looking\u{2026}"), (Some(Listing::default()), "Nothing here"), (Some(Listing { missing: true, ..Default::default() }), "Cannot be read")] {
            let all = items(listing.as_ref());
            assert_eq!(all, [Item::Note(note), Item::Folder]);
        }
    }
    #[test]
    fn the_keys_go_round_what_can_be_clicked() {
        let l = Listing { files: vec![file("a"), file("b")], ..Default::default() };
        let all = items(Some(&l));
        assert_eq!((step(&all, None, 1), step(&all, None, -1)), (Some(0), Some(2)));
        assert_eq!((step(&all, Some(2), 1), step(&all, Some(0), -1), step(&all, Some(0), 4)), (Some(0), Some(2), Some(1)));
        // An empty one has only the folder.
        let none = items(Some(&Listing::default()));
        assert_eq!((step(&none, None, 1), step(&none, Some(1), 1), step(&none, Some(0), -1)), (Some(1), Some(1), Some(1)));
    }
    #[test]
    fn what_each_menu_offers() {
        use End::*;
        let acts = |all: Vec<Row>| all.into_iter().filter_map(|r| if let Row::Place(e) = r { Some(e) } else { None }).collect::<Vec<_>>();
        let full = Some(bin::State { items: 3, bytes: 10 });
        assert_eq!(acts(rows(BIN, full)), [Open, Empty, Remove]);
        assert_eq!(acts(rows(BIN, Some(bin::State::default()))), [Open, Remove]);
        assert_eq!(acts(rows(BIN, None)), [Open, Remove]);
        assert_eq!(acts(rows(STACK, full)), [Open, Remove]);
        assert_eq!(acts(rows(&file_id(r"C:\Nobody\a.txt"), full)), [Open, Show, Copy]);
        assert!(rows(BIN, full).contains(&Row::Note) && !rows(STACK, full).contains(&Row::Note));
    }
    #[test]
    fn their_names_are_their_own() {
        let f = file_id(r"C:\Nobody\Report.pdf");
        assert_eq!(title(STACK).as_deref(), Some("Downloads"));
        assert_eq!(title(BIN).as_deref(), Some("Recycle Bin"));
        assert_eq!(title(&f).as_deref(), Some("Report.pdf"));
        assert_eq!(title("Microsoft.Windows.Explorer"), None);
        assert_eq!((place_of(&f), place_of(BIN), place_of("a")), (STACK, BIN, "a"));
        assert!(mine(&f) && mine(STACK) && !is_end(&f) && !mine(crate::shell::dock::carry::GAP_ID) && !mine(r"C:\a"));
        assert_eq!(file_of(&f), Some(r"C:\Nobody\Report.pdf"));
    }
}
