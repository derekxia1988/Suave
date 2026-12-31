//! Something in the hand over the dock: what another program drags there, and an app pulled out of the search. The icons move
//! apart where it would be pinned, and a document or a folder over the middle of an icon is opened with that app. What another
//! program drags also brings up the windows of the app it rests on. Only what there is while something is carried.
use super::super::{stack, Id, Panel, Shell, Slot};
use crate::base::drops::{self, Allow, Along, Kind, Land, Thing};
use crate::base::pins;
use crate::motion::Spring;
use crate::os::{self, apps, asked, drag, window};
use crate::row::row;
use std::time::{Duration, Instant};

/// Places in the dock that hold no app: where something would land, and where it would have a moment ago, closing again. No app
/// id or path can begin like this.
pub const GAP_ID: &str = "\u{1}gap";
const OLD_ID: &str = "\u{1}old";
pub fn ghost(id: &str) -> bool {
    id.starts_with('\u{1}')
}
/// So long on an icon or a card before its window comes up.
const REST_ICON: Duration = Duration::from_millis(700);
const REST_CARD: Duration = Duration::from_millis(500);
/// Further than this, a press on an app in the search is a pull. Well more than a hand slips by while it clicks: a pull closes the
/// search.
const PULL: f32 = 20.0;

/// An app from the Store is told of files in a way of its own, and only of the kinds it has said it takes.
fn from_store(app: &str) -> bool {
    !drops::is_path(app) && app.contains('!')
}

#[derive(Clone, Debug, PartialEq)]
enum Rest {
    Icon(String),
    Card(isize),
}

pub struct Carry {
    pub things: Vec<Thing>,
    /// What each would be pinned as.
    pub ids: Vec<String>,
    /// Out of Suave's own search, by our own pointer.
    pub inside: bool,
    /// Where it is along the dock, while it is over it.
    pub land: Land,
    /// The app whose icon it is on, and whether that app can open it.
    pub onto: Option<(String, bool)>,
    /// What it rests on, and when that has been long enough.
    rest: Option<(Rest, Option<Instant>)>,
    /// The endings of the files, and the apps from the Store that have said they open them all, once that is known.
    endings: Vec<String>,
    openers: Vec<String>,
}
impl Carry {
    fn due(&self) -> Option<Instant> {
        self.rest.as_ref().and_then(|r| r.1)
    }
}

impl Shell {
    /// Is the pointer where the dock comes up, or is?
    pub fn dock_band(&self, x: f32, y: f32) -> bool {
        // Behind the bar it is asked for at the inner face of the bar, not through the bar.
        let (face, least) = if self.stacked() { (self.bar(), self.bar() - 6.0) } else { (0.0, f32::MIN) };
        let deep = if self.dock_d.goal > 0.0 { self.dock_h() + self.dock_lift() + 24.0 } else { face + 4.0 };
        let (along, out) = self.dock_at.of(self.screen(), (x, y));
        let (mid, long) = self.dock_body();
        out >= least && out < deep && (along - mid).abs() < long.max(200.0) / 2.0 + 45.0
    }
    /// The apps in the dock as they stand with no gap among them: their ids, the middle of each along the dock, and how many of the
    /// first are pinned.
    fn without_gap(&self) -> (Vec<String>, Vec<f32>, usize) {
        let ids: Vec<String> = self.slots.iter().filter(|s| s.there.goal > 0.0 && !ghost(&s.id) && !stack::is_end(&s.id)).map(|s| s.id.clone()).collect();
        let (icon, step) = (self.icon(), self.icon() + self.dock_space());
        // The stack and the Recycle Bin stand beyond the apps, and nothing lands after them.
        let ends = self.slots.iter().filter(|s| s.there.goal > 0.0 && stack::is_end(&s.id)).count() as f32 * step + self.dock_leads(|s| s.goal);
        let left = self.dock_mid() - (ids.len() as f32 * step - self.dock_space() + ends) / 2.0;
        let middles = (0..ids.len()).map(|k| left + k as f32 * step + icon / 2.0).collect();
        let pinned = ids.iter().take_while(|i| self.pinned(i)).count();
        (ids, middles, pinned)
    }
    /// Let the icons make way before the `at`th app, or close the gap again.
    fn open_gap(&mut self, at: Option<usize>) {
        let real = |s: &Slot| s.there.goal > 0.0 && !ghost(&s.id) && !stack::is_end(&s.id);
        let now = self.slots.iter().position(|s| s.id == GAP_ID);
        if let (Some(k), Some(i)) = (at, now) {
            if self.slots[..i].iter().filter(|s| real(s)).count() == k {
                return self.slots[i].there.go(1.0);
            }
        }
        if let Some(i) = now {
            self.slots[i].id = OLD_ID.into();
            self.slots[i].there.go(0.0);
        }
        let Some(k) = at else { return };
        let index = self.slots.iter().enumerate().filter(|(_, s)| real(s)).nth(k).map_or_else(|| self.slots.iter().rposition(|s| real(s)).map_or(0, |i| i + 1), |(i, _)| i);
        let mut there = Spring::unit(0.0, 18.0);
        there.go(1.0);
        let slot = Slot { id: GAP_ID.into(), there, size: Spring::unit(1.0, 46.0), shift: Spring::px(0.0, 23.0), at: index };
        self.slots.insert(index, slot);
    }
    /// Can this app open what is carried? A program takes any file or folder, as when it is dropped on its file. An app from the
    /// Store takes the kinds it has said it takes. File Explorer opens folders.
    fn opens(&self, app: &str) -> bool {
        let Some(c) = &self.dock.carry else { return false };
        let folders = c.things.iter().all(|t| t.kind == Kind::Folder);
        if app.eq_ignore_ascii_case("Microsoft.Windows.Explorer") {
            return folders;
        }
        if from_store(app) {
            return pins::has(&c.openers, app);
        }
        self.program_of(app).is_some_and(|p| !p.to_ascii_lowercase().ends_with(r"\explorer.exe") || folders)
    }
    /// The program to hand files to for this app, if it has one in a file and can be trusted with them.
    fn program_of(&self, app: &str) -> Option<String> {
        // An entry that gives a program words of its own, as "IDLE" does: handed to the bare program, a script would run.
        if from_store(app) || app.starts_with("Microsoft.AutoGenerated.") {
            return None;
        }
        // One that only runs is known by the program of its window.
        let windows = self.bud_windows(app);
        let running = || self.wins.iter().find(|w| windows.contains(&w.id) && !w.exe.is_empty()).map(|w| w.exe.clone());
        let program = self.apps.program(app).map(str::to_owned).or_else(running);
        program.filter(|p| !drops::runs_what_it_gets(p) && !p.to_ascii_lowercase().ends_with(r"\applicationframehost.exe"))
    }

    // ---------------------------------------------------------------- while it is carried

    /// Something is dragged over one of our windows.
    pub fn carry_begin(&mut self, things: Vec<Thing>) {
        self.carry_out();
        if things.is_empty() || self.hidden || self.leaving.is_some() {
            return;
        }
        self.begin_carry(things, false);
    }
    fn begin_carry(&mut self, things: Vec<Thing>, inside: bool) {
        let ids: Vec<String> = things.iter().map(|t| self.apps.pin_id(t)).collect();
        // Its picture is asked for now, to stand in the gap.
        if !matches!(things[0].kind, Kind::Link) {
            self.want(&ids[0]);
        }
        self.hot = None;
        // Which apps from the Store would take these is asked at once, so that it is known by the time the hand is on one.
        let ending = |t: &Thing| t.id.rsplit_once('.').filter(|(_, e)| t.kind == Kind::File && !e.contains('\\')).map(|(_, e)| format!(".{}", e.to_ascii_lowercase()));
        let mut endings: Vec<String> = things.iter().filter_map(ending).collect();
        if inside || endings.len() < things.len() {
            endings.clear();
        }
        endings.sort();
        endings.dedup();
        if !endings.is_empty() {
            self.sys.openers(endings.clone());
        }
        self.dock.carry = Some(Carry { things, ids, inside, land: Land::default(), onto: None, rest: None, endings, openers: vec![] });
    }
    /// That has come back. An answer about what was carried before says nothing.
    pub fn openers_found(&mut self, endings: &[String], found: Vec<String>) {
        let Some(c) = self.dock.carry.as_mut().filter(|c| c.endings == endings) else { return };
        c.openers = found;
        // The hand may be resting on one of them already.
        if let Some(at) = self.mouse {
            self.carry_over(at);
        }
    }
    /// It is over this place now.
    pub fn carry_over(&mut self, at: (f32, f32)) {
        let Some(c) = &self.dock.carry else { return };
        let (inside, was, onto) = (c.inside, c.land, !c.inside && drops::openable(&c.things));
        let fits = c.things.len() <= drops::PINS_AT_ONCE;
        self.mouse = Some(at);
        // What stands above the dock takes nothing, but the pointer may go there for the windows.
        let bud = !inside && self.dock.up && self.on_bud();
        // Where the search stands there is no dock, and nothing is pinned unseen.
        let band = !bud && self.open != Some(Panel::Start) && self.dock_band(at.0, at.1);
        self.near = band || bud;
        let (ids, middles, pinned) = self.without_gap();
        let (icon, step) = (self.icon(), self.icon() + self.dock_space());
        let along = self.dock_at.of(self.screen(), at).0;
        let mut land = if band { drops::land(&Along { middles: &middles, pinned, icon, step }, was, along, onto) } else { Land::default() };
        land.gap = land.gap.filter(|_| fits);
        let on = land.on.and_then(|i| ids.get(i).cloned()).map(|app| {
            let can = self.opens(&app);
            (app, can)
        });
        self.open_gap(land.gap);
        if !inside {
            drag::say(Some(match &on {
                Some((_, true)) => Allow::Open,
                None if land.gap.is_some() => Allow::Pin,
                _ => Allow::Nothing,
            }));
        }
        let card = bud.then(|| self.spots.iter().rev().find(|s| s.1.has(at.0, at.1))).flatten().and_then(|s| match s.0 {
            Id::Card(h) | Id::CardClose(h) => Some(h),
            _ => None,
        });
        let under = if inside || !band {
            None
        } else {
            let found =
                self.slots.iter().zip(self.dock_places()).find(|(s, (m, size))| s.there.goal > 0.0 && !ghost(&s.id) && !stack::is_end(&s.id) && (along - m).abs() < size / 2.0);
            found.map(|(s, _)| s.id.clone())
        };
        // What stands above an icon goes with the pointer.
        if self.dock.up && !bud && self.dock.shown.as_ref().is_some_and(|s| Some(&s.app) != under.as_ref()) {
            self.bud_close();
        }
        let target = card.map(Rest::Card).or_else(|| under.filter(|a| !self.bud_windows(a).is_empty()).map(Rest::Icon));
        if self.hot != card.map(Id::Card) {
            self.hot = card.map(Id::Card);
        }
        if let Some(c) = &mut self.dock.carry {
            (c.land, c.onto) = (land, on);
            if c.rest.as_ref().map(|r| &r.0) != target.as_ref() {
                let now = Instant::now();
                c.rest = target.map(|t| {
                    let wait = if matches!(t, Rest::Card(_)) { REST_CARD } else { REST_ICON };
                    (t, Some(now + wait))
                });
            }
        }
        self.swell();
        self.settle();
        self.touch();
    }
    /// When the clock has something to do for it.
    pub(super) fn carry_due(&self) -> Option<Instant> {
        self.dock.carry.as_ref().and_then(Carry::due)
    }
    /// It has rested long enough: its windows come up, so that it can be dropped there.
    pub(super) fn carry_tick(&mut self, now: Instant) {
        let Some(c) = &mut self.dock.carry else { return };
        let Some((target, due)) = c.rest.as_mut().filter(|r| r.1.is_some_and(|t| t <= now)) else { return };
        *due = None;
        match target.clone() {
            Rest::Card(h) => self.come_up(h),
            Rest::Icon(app) => match self.bud_windows(&app)[..] {
                [one] => self.come_up(one),
                [_, _, ..] => {
                    self.open_gap(None);
                    self.bud_open(&app, false);
                }
                [] => {}
            },
        }
        self.settle();
        self.touch();
    }
    fn come_up(&mut self, h: isize) {
        self.bud_close();
        if !self.discreet {
            self.bring_up(h);
            self.look_soon(120);
        }
    }
    /// It is gone, or was let go: all as it was.
    pub fn carry_out(&mut self) {
        let Some(c) = self.dock.carry.take() else { return };
        self.open_gap(None);
        // The pictures of what only passed over are not kept.
        for id in &c.ids {
            if !self.tasks.iter().any(|t| t.id == *id) && !self.apps.apps.iter().any(|a| a.id == *id) {
                self.icons.remove(id);
                self.asked.remove(id);
            }
        }
        if !c.inside {
            drag::say(None);
            (self.mouse, self.hot, self.near) = (None, None, false);
            if self.dock.up {
                self.bud_close();
            }
        }
        self.swell();
        self.settle();
        self.touch();
    }
    /// Let go here.
    pub fn carry_drop(&mut self, at: (f32, f32)) {
        self.carry_over(at);
        let Some(c) = &self.dock.carry else { return };
        match (c.land.gap, c.onto.clone()) {
            (Some(k), None) => {
                let (things, ids) = (c.things.clone(), c.ids.clone());
                self.pin_things(&things, ids, k);
            }
            (_, Some((app, true))) => {
                let files: Vec<String> = c.things.iter().map(|t| t.id.clone()).collect();
                let program = self.program_of(&app);
                if !self.discreet {
                    window::allow();
                    os::spawn("open", move || apps::open_with(&app, program.as_deref(), &files));
                }
            }
            _ => {}
        }
        self.carry_out();
    }
    /// Pin these before the `at`th of the pins in the dock. An address is kept as a shortcut of Suave's own.
    fn pin_things(&mut self, things: &[Thing], ids: Vec<String>, at: usize) {
        let own = self.own_pins();
        let mut all: Vec<String> = vec![];
        for (t, id) in things.iter().zip(ids) {
            let id = match t.kind {
                // A tour writes nothing.
                Kind::Link if !self.discreet => asked::keep_link(&t.name, &t.id),
                _ => Some(id),
            };
            // Windows does not tell upper from lower case: one that is pinned already keeps its spelling.
            let id = id.map(|id| own.iter().find(|p| pins::same(p, &id)).cloned().unwrap_or(id));
            all.extend(id.filter(|id| !pins::has(&all, id)));
        }
        let Some(first) = all.first().cloned() else { return };
        all.iter().for_each(|id| self.apps.adopt(id));
        let shown: Vec<String> = self.tasks.iter().map(|t| t.id.clone()).collect();
        let new = pins::inserted(&own, &shown, &all, at);
        // The gap is the place of the first of them from now on.
        if !self.slots.iter().any(|s| s.id == first && s.there.goal > 0.0) {
            self.slots.retain(|s| s.id != first);
            if let Some(s) = self.slots.iter_mut().find(|s| s.id == GAP_ID) {
                s.id.clone_from(&first);
            }
        }
        self.open_gap(None);
        self.arrange_pins(new);
        self.keep_pins();
        // They settle into their places from a little larger.
        for s in self.slots.iter_mut().filter(|s| pins::has(&all, &s.id)) {
            s.size.set(1.25);
        }
        all.iter().for_each(|id| self.want(id));
    }
    /// The dock as these pins make it, and the icons glide there.
    pub(super) fn arrange_pins(&mut self, new: Vec<String>) {
        let open: Vec<(String, isize)> = self.wins.iter().map(|w| (self.apps.owner(&w.app, &w.exe), w.id)).collect();
        let there: Vec<String> = new.iter().filter(|p| !pins::has(&self.apps.gone, p)).cloned().collect();
        let tasks = row(&there, &open, &self.tasks);
        self.arrange(tasks, new);
        self.dock_w = self.dock_room();
        self.settle();
        self.touch();
    }
    /// Pin what `suave --pin` has left, at the end. What is pinned already stays where it is.
    pub fn pin_asked(&mut self, paths: Vec<String>) {
        let things: Vec<Thing> = paths.iter().map(|p| asked::thing(p)).collect();
        let (things, ids): (Vec<Thing>, Vec<String>) = things
            .into_iter()
            .map(|t| {
                let id = self.apps.pin_id(&t);
                (t, id)
            })
            .filter(|(_, id)| !pins::has(&self.own_pins(), id))
            .unzip();
        self.pin_things(&things, ids, usize::MAX);
    }

    // ---------------------------------------------------------------- out of the search

    /// A press on an answer of the search: an app or a file can be pulled from there into the dock.
    pub fn pull_press(&mut self, k: usize) {
        use super::super::What;
        // With all desktops up there is no dock to pull into.
        let Some(h) = self.hits.get(k).filter(|_| self.over.is_none()) else { return };
        let (id, kind) = match &h.what {
            What::App(id) => (id.clone(), Kind::App),
            What::File(p) if drops::is_path(p) => (p.clone(), drops::kind_of(p, h.note == "Folder")),
            _ => return,
        };
        let name = h.title.clone();
        self.dock.press = self.mouse.map(|from| (Thing { id, kind, name }, from));
    }
    /// The pointer moves with the button held. `true`: it is a pull out of the search.
    pub fn pulling(&mut self) -> bool {
        let Some(at) = self.mouse else { return false };
        if self.dock.carry.as_ref().is_some_and(|c| c.inside) {
            self.carry_over(at);
            return true;
        }
        let Some((_, from)) = &self.dock.press else { return false };
        if (at.0 - from.0).hypot(at.1 - from.1) <= PULL || !matches!(self.down, Some(Id::Hit(_))) {
            return false;
        }
        let Some((thing, _)) = self.dock.press.take() else { return false };
        // The search makes way. The keyboard goes back when the hand is done: given away at once it could take the pointer with it.
        self.turn(None, false);
        self.hand_back = None;
        self.mark = None;
        self.begin_carry(vec![thing], true);
        self.carry_over(at);
        true
    }
    /// The button came up. `true`: it was a pull out of the search, and no click.
    pub fn pull_release(&mut self) -> bool {
        self.dock.press = None;
        if !self.dock.carry.as_ref().is_some_and(|c| c.inside) {
            return false;
        }
        if let Some(at) = self.mouse {
            self.carry_drop(at);
        }
        self.pull_done();
        true
    }
    /// Somebody took the pointer away.
    pub fn pull_cancel(&mut self) {
        self.dock.press = None;
        if self.dock.carry.as_ref().is_some_and(|c| c.inside) {
            self.carry_out();
            self.pull_done();
        }
    }
    fn pull_done(&mut self) {
        if !self.discreet && window::front() == self.input && window::exists(self.before) {
            self.give_back();
        }
        self.settle();
    }
}
