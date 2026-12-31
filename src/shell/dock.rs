//! What the dock does besides starting apps. Resting on one lets live pictures of its windows swell out above it, and a right click
//! brings a menu there; both are one bulge of the outline, which goes on to the next icon when the pointer does. Icons can be pulled to
//! another place, the pins are Suave's own, and an app that asks for attention is marked. Where all of it goes is in `layout`.
pub mod carry;
pub mod layout;

use super::{stack, Id, Panel, Shell};
use crate::base::drops::{self, Thing};
use crate::base::pins;
use crate::base::rect::{rect, Rect};
use crate::desk::peek::Peek;
use crate::motion::Spring;
use crate::os::jump::{self, Jump};
use crate::os::{self, apps, window};
use crate::row::App;
use crate::win;
use layout::{Act, Hover, Offer, Previews, Row};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// As quick as the other panels.
const SPEED: f32 = 23.0;
/// Further than this along the dock, a press on an icon is a pull.
const PULL: f32 = 6.0;
/// So long the pointer rests at the face of the bar before a dock that stands on it comes.
pub const KNOCK: Duration = Duration::from_millis(180);
/// So long a dock that was away comes up for an app that asks for attention.
const CALLED: Duration = Duration::from_secs(4);
/// From the bud to the sides at the ends of the dock: enough for a gap that looks meant, with round corners on both of its sides.
const MARGIN: f32 = 48.0;

/// Which window the wheel leads to: up is back in their order, down is on. `here` is the one in front, `last` the one used last of an app
/// that is not in front.
fn turned(all: &[isize], here: Option<usize>, last: Option<isize>, clicks: i32) -> Option<isize> {
    let n = all.len() as i32;
    match here {
        Some(at) => all.get((at as i32 - clicks).rem_euclid(n.max(1)) as usize).copied().filter(|h| *h != all[at]),
        None => last.or_else(|| all.first().copied()),
    }
}

/// What the bud holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub app: String,
    /// The menu, or else the pictures of its windows.
    pub menu: bool,
}

/// An icon that was let go away from where it stood, on its way back or out.
pub struct Flight {
    pub app: String,
    /// The middle of the icon when it was let go.
    pub from: (f32, f32),
    /// It has no place in the dock any more.
    pub gone: bool,
}

/// An icon in the hand.
pub struct Drag {
    pub app: String,
    /// Where it was pressed, along the dock.
    down: f32,
    top: f32,
    /// From the middle of the icon to where it was taken.
    pub grab: f32,
    pub on: bool,
    /// How it all was: every move is worked out from there.
    was: (Vec<String>, Vec<App>),
}

pub struct Docking {
    pub hover: Hover,
    /// Also while it flows back.
    pub shown: Option<Shown>,
    /// What gives way to it, and how far.
    pub was: Option<Shown>,
    pub turn: Spring,
    /// How far the contents have come.
    pub come: Spring,
    /// The middle of the bud, how wide it is and how far it stands above the dock.
    pub x: Spring,
    pub w: Spring,
    pub h: Spring,
    /// Is it meant to be out?
    pub up: bool,
    /// The line of the menu the arrow keys are on: what it is and not where, for lines come and go.
    pub sel: Option<Row>,
    /// The recent files of one app.
    pub jumps: Option<(String, Vec<Jump>)>,
    /// Windows that ask for attention, and their apps.
    pub calls: Vec<(isize, String)>,
    pub call_until: Option<Instant>,
    pub drag: Option<Drag>,
    /// The pointer is at the face of the bar, and until when it has to stay for the dock behind it.
    pub knock: Option<Instant>,
    /// What is carried over the dock, and what was pressed on in the search and may become it.
    pub carry: Option<carry::Carry>,
    pub press: Option<(Thing, (f32, f32))>,
    /// The pin pulled well away, whose place has closed: let go there, it is unpinned.
    pub out: Option<String>,
    pub flight: Option<Flight>,
    pub flown: Spring,
    /// The app whose deeds stand where the search field is, and the one that did last, for the way out.
    pub deeds: Option<String>,
    pub deeds_of: String,
    pub deeds_in: Spring,
    /// Suave's own pins, once there are any; `Catalogue::pins` is what of them can be shown.
    pub pins: Option<Vec<String>>,
    /// The live pictures, while they are seen.
    pub stage: Option<Peek>,
    /// The Downloads stack and the Recycle Bin.
    pub ends: stack::Ends,
    /// The windows the stage has pictures of.
    filled: Vec<isize>,
    /// The stage could not be made or has been tried: not again for this rest.
    tried: bool,
}
impl Default for Docking {
    fn default() -> Self {
        let px = || Spring::px(0.0, SPEED);
        Docking {
            hover: Hover::Idle,
            shown: None,
            was: None,
            turn: Spring::unit(1.0, 20.0),
            come: Spring::unit(0.0, SPEED),
            x: px(),
            w: px(),
            h: px(),
            up: false,
            sel: None,
            jumps: None,
            calls: vec![],
            call_until: None,
            drag: None,
            knock: None,
            carry: None,
            press: None,
            out: None,
            flight: None,
            flown: Spring::unit(1.0, 18.0),
            deeds: None,
            deeds_of: String::new(),
            deeds_in: Spring::unit(0.0, 28.0),
            pins: None,
            ends: Default::default(),
            stage: None,
            filled: vec![],
            tried: false,
        }
    }
}
impl Docking {
    pub fn springs(&self) -> [&Spring; 7] {
        [&self.turn, &self.come, &self.x, &self.w, &self.h, &self.deeds_in, &self.flown]
    }
    pub fn springs_mut(&mut self) -> [&mut Spring; 7] {
        [&mut self.turn, &mut self.come, &mut self.x, &mut self.w, &mut self.h, &mut self.deeds_in, &mut self.flown]
    }
    pub fn calling(&self, app: &str) -> Option<isize> {
        self.calls.iter().find(|c| c.1 == app).map(|c| c.0)
    }
}

impl Shell {
    // ---------------------------------------------------------------- where things are

    /// The middle of every place in the dock, along it, and the size of its icon, as they are right now.
    pub fn dock_places(&self) -> Vec<(f32, f32)> {
        let (icon, space) = (self.icon(), self.dock_space());
        let mut x = self.dock_mid() - (self.dock_w - 32.0 - 2.0 * self.dock_air()) / 2.0;
        self.slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                x += self.dock_lead(i, |s| s.x);
                let size = s.size.x * icon * s.there.x;
                let c = x + size / 2.0 + s.shift.x;
                x += size + space * s.there.x;
                (c, size)
            })
            .collect()
    }
    /// The middle of every place in the dock when nothing grows and nothing moves.
    pub fn dock_rests(&self) -> Vec<f32> {
        let (icon, space) = (self.icon(), self.dock_space());
        let rest = self.slots.iter().map(|s| s.there.goal * (icon + space)).sum::<f32>() - space + self.dock_leads(|s| s.goal);
        let mut at = self.dock_mid() - rest / 2.0;
        self.slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                at += self.dock_lead(i, |s| s.goal);
                let c = at + icon / 2.0;
                at += s.there.goal * (icon + space);
                c
            })
            .collect()
    }
    /// How large the bud may be: as wide and as high as this.
    pub fn bud_room(&self) -> (f32, f32) {
        let dock = self.dock_at;
        let (first, last) = dock.ends();
        let screen = self.screen();
        // What is left of the screen, along the dock and away from it.
        let along = dock.length(screen) - self.thick(first) - self.thick(last) - 2.0 * MARGIN;
        let out = (if dock.upright() { screen.0 } else { screen.1 }) - self.thick(dock.across()) - self.dock_lift_goal() - self.dock_h() - 16.0;
        if dock.upright() {
            (out, along)
        } else {
            (along, out)
        }
    }
    /// The bud as it is.
    pub fn bud_box(&self) -> Rect {
        let d = &self.dock;
        self.dock_at.rect(self.screen(), d.x.x - d.w.x / 2.0, d.w.x, self.dock_face(), d.h.x)
    }
    /// The bud as it is going to be.
    pub fn bud_goal(&self) -> Rect {
        let d = &self.dock;
        self.dock_at.rect(self.screen(), d.x.goal - d.w.goal / 2.0, d.w.goal, self.dock_lift() + self.dock_h(), d.h.goal)
    }
    pub fn bud_windows(&self, app: &str) -> Vec<isize> {
        self.tasks.iter().find(|t| t.id == app).map_or_else(Vec::new, |t| t.windows.clone())
    }
    pub fn bud_previews(&self, app: &str) -> Previews {
        let (wide, deep) = self.bud_room();
        layout::previews(self.bud_windows(app).len(), wide, deep)
    }
    pub fn bud_rows(&self, app: &str) -> Vec<Row> {
        if stack::mine(app) {
            return stack::rows(app, self.dock.ends.bin);
        }
        let recent = self.dock.jumps.as_ref().filter(|j| j.0 == app).map_or(0, |j| j.1.len());
        let offer = Offer { recent, windows: self.bud_windows(app).len(), file: self.apps.program(app).is_some(), place: drops::is_path(app) };
        layout::menu(&offer, self.bud_room().1)
    }
    /// How wide and deep the bud is for this.
    pub fn bud_size(&self, s: &Shown) -> (f32, f32) {
        if s.menu {
            (layout::MENU, layout::tall(&self.bud_rows(&s.app)))
        } else if s.app == stack::STACK {
            self.stack_size()
        } else {
            let p = self.bud_previews(&s.app);
            (p.wide, p.deep)
        }
    }

    // ---------------------------------------------------------------- in and out

    /// Send the bud where it belongs now.
    pub fn bud_aim(&mut self) {
        let slim = self.icon() + 16.0;
        if self.dock.up {
            let Some(shown) = self.dock.shown.clone() else { return };
            let slot = self.slots.iter().position(|s| s.id == stack::place_of(&shown.app) && s.there.goal > 0.0);
            let gone = !shown.menu && !stack::mine(&shown.app) && self.bud_windows(&shown.app).is_empty();
            let Some(slot) = slot.filter(|_| !gone) else { return self.bud_close() };
            let (w, h) = self.bud_size(&shown);
            let (long, deep) = self.dock_at.turn(w, h);
            let at = self.dock_places().get(slot).map_or(self.dock_mid(), |p| p.0);
            let (first, last) = self.dock_at.ends();
            let low = self.thick(first) + MARGIN + long / 2.0;
            let high = self.dock_at.length(self.screen()) - self.thick(last) - MARGIN - long / 2.0;
            let mut x = if low < high { at.clamp(low, high) } else { self.dock_mid() };
            // A floating dock widens under what comes out of it: to both sides alike, or its icons would sit to one side.
            if self.style.dock == super::style::Form::Floating {
                let (mid, body) = self.dock_body();
                let room = (body - long) / 2.0 - 46.0;
                x = if room > 0.0 { x.clamp(mid - room, mid + room) } else { mid };
            }
            let d = &mut self.dock;
            d.x.go(x.round());
            d.w.go(long);
            d.h.go(deep);
            d.come.go(1.0);
        } else {
            let d = &mut self.dock;
            d.come.go(0.0);
            d.h.go(0.0);
            d.w.go(slim);
        }
    }
    /// Let this come out of the dock, or turn what is out into it.
    pub fn bud_open(&mut self, app: &str, menu: bool) {
        let next = Shown { app: app.into(), menu };
        if self.dock.up && self.dock.shown.as_ref() == Some(&next) {
            return;
        }
        let out = self.dock.h.x > 1.0;
        let at = self.slots.iter().position(|s| s.id == stack::place_of(app)).and_then(|i| self.dock_places().get(i).map(|p| p.0));
        let slim = self.icon() + 16.0;
        let mid = self.dock_mid();
        let d = &mut self.dock;
        if out && d.shown.as_ref() != Some(&next) {
            d.was = d.shown.take();
            d.turn.set(0.0);
            d.turn.go(1.0);
        } else if !out {
            // It begins as narrow as the icon it comes from.
            d.x.set(at.unwrap_or(mid));
            d.w.set(slim);
            d.h.set(0.0);
            d.turn.set(1.0);
            d.was = None;
        }
        d.shown = Some(next);
        d.sel = None;
        d.up = true;
        self.glance_close();
        // Only the title of the window in front is heard of as it changes; the others are asked for now.
        if !self.discreet {
            let windows = self.bud_windows(app);
            for w in self.wins.iter_mut().filter(|w| windows.contains(&w.id)) {
                w.title = window::caption(w.id);
            }
        }
        self.touch();
        self.bud_aim();
        self.settle();
    }
    pub fn bud_close(&mut self) {
        if !self.dock.up {
            return;
        }
        self.dock.up = false;
        self.dock.sel = None;
        self.glance_close();
        self.touch();
        self.bud_aim();
        self.settle();
        // A menu that has nothing to stand on is no panel.
        if self.open == Some(Panel::Menu) {
            self.turn(None, true);
        }
    }
    /// Gone for good: nothing of it stays in memory.
    pub fn bud_rest(&mut self) {
        let d = &mut self.dock;
        if d.turn.x >= 1.0 {
            d.was = None;
        }
        if d.deeds.is_none() && d.deeds_in.x == 0.0 {
            d.deeds_of.clear();
        }
        if d.flown.x >= 1.0 {
            d.flight = None;
        }
        if !d.up && d.shown.is_some() && d.h.x == 0.0 && d.come.x == 0.0 && !d.ends.tiles.moving() {
            (d.shown, d.was) = (None, None);
            self.forget_jumps();
            self.bud_dark();
        }
    }
    /// The recent files go, and the pictures of their kinds with them.
    pub fn forget_jumps(&mut self) {
        for j in self.dock.jumps.take().into_iter().flat_map(|j| j.1) {
            // Not the picture of an app that stands in the dock.
            if self.tasks.iter().any(|t| t.id == j.target) {
                continue;
            }
            self.icons.remove(&j.target);
            self.asked.remove(&j.target);
        }
    }
    /// The live pictures go at once.
    pub fn bud_dark(&mut self) {
        self.dock.stage = None;
        self.dock.filled.clear();
        self.dock.tried = false;
    }
    /// An empty stage is not seen. What a tour makes up has no windows behind it.
    fn bud_prepare(&mut self) {
        if self.discreet || self.dock.stage.is_some() || self.dock.tried {
            return;
        }
        self.dock.tried = true;
        if let Ok(stage) = Peek::new(self.stage, self.monitor.scale, self.g.device()) {
            stage.show(self.input);
            self.dock.stage = Some(stage);
            self.dock.filled.clear();
        }
    }
    /// When the clock has something to do for the dock.
    pub fn dock_due(&self) -> impl Iterator<Item = Instant> {
        let ahead = match self.dock.hover {
            Hover::Waiting(_, t) if !self.discreet && !self.dock.tried && self.dock.stage.is_none() => t.checked_sub(layout::AHEAD),
            _ => None,
        };
        self.dock.hover.due().into_iter().chain(ahead).chain(self.dock.call_until).chain(self.dock.knock).chain(self.carry_due())
    }
    /// Everything of the dock that comes out goes back in without a movement.
    pub fn bud_drop(&mut self) {
        self.dock.ends.tiles = Default::default();
        self.dock.ends.let_go();
        self.dock_let_go();
        self.pull_cancel();
        self.carry_out();
        self.dock.flight = None;
        if self.open == Some(Panel::Menu) {
            self.open = None;
        }
        self.forget_jumps();
        let d = &mut self.dock;
        (d.shown, d.was, d.up, d.hover) = (None, None, false, Hover::Idle);
        d.h.set(0.0);
        d.come.set(0.0);
        self.bud_dark();
    }

    /// Put the pictures where the cards were drawn. `shots`: window, box on the screen, and how visible.
    pub fn bud_pictures(&mut self, shots: &[(isize, Rect, f32)]) {
        if shots.is_empty() {
            // What is being made ready for the icon somebody rests on stays.
            if !matches!(self.dock.hover, Hover::Waiting(..)) {
                self.bud_dark();
            }
            return;
        }
        self.bud_prepare();
        let want: Vec<isize> = shots.iter().map(|s| s.0).collect();
        let k = self.monitor.scale;
        let px = |r: Rect| rect((r.x * k).round(), (r.y * k).round(), (r.w * k).round(), (r.h * k).round());
        let places: Vec<(isize, Rect, f32)> = shots.iter().map(|s| (s.0, px(s.1), s.2)).collect();
        let within = px(self.bud_box());
        let Some(stage) = &mut self.dock.stage else { return };
        if self.dock.filled != want {
            stage.fill(&want);
            self.dock.filled = want;
        }
        let _ = stage.put(&places, within);
    }

    // ---------------------------------------------------------------- the pointer and the clock

    /// Is the pointer on what has come out?
    pub fn on_bud(&self) -> bool {
        let Some(mouse) = self.mouse else { return false };
        let (screen, b) = (self.screen(), self.bud_goal());
        let (along, out) = self.dock_at.of(screen, mouse);
        let (middle, far) = self.dock_at.of(screen, b.middle());
        let (long, deep) = self.dock_at.turn(b.w, b.h);
        let in_bud = (along - middle).abs() < long / 2.0 + 8.0 && out <= far + deep / 2.0 + 8.0 && out > self.dock_lift() + self.dock_h() - 4.0;
        // A fan stands outside the bud, which is then nothing.
        self.dock.up && (in_bud && long > 0.0 || self.on_fan())
    }
    /// Resting on an icon, or gone from it.
    pub fn bud_hover(&mut self) {
        // A menu has the dock to itself, and so has every panel.
        if self.open.is_some() || self.over.is_some() || self.whole.switch.is_some() || self.dock.drag.as_ref().is_some_and(|d| d.on) {
            if self.dock.up && !self.dock.shown.as_ref().is_some_and(|s| s.menu || stack::mine(&s.app)) {
                self.bud_close();
            }
            self.dock.hover = Hover::Idle;
            if self.dock.shown.is_none() {
                self.bud_dark();
            }
            return;
        }
        let over = match &self.hot {
            Some(Id::Dock(app)) if self.mouse.is_some() => Some((app.clone(), !self.bud_windows(app).is_empty())),
            _ => None,
        };
        let inside = self.on_bud();
        let now = Instant::now();
        let next = self.dock.hover.next(over.as_ref().map(|o| (o.0.as_str(), o.1)), inside, now);
        self.dock.hover = next;
        match self.dock.hover.open().map(str::to_owned) {
            Some(app) => self.bud_open(&app, false),
            None => {
                if self.dock.shown.as_ref().is_some_and(|s| !s.menu) {
                    self.bud_close();
                }
                match &self.dock.hover {
                    // A list of titles needs no stage.
                    Hover::Waiting(a, t) if now + layout::AHEAD >= *t => match self.bud_previews(a).list {
                        true => self.dock.tried = true,
                        false => self.bud_prepare(),
                    },
                    Hover::Waiting(..) => {}
                    // Passed by: nothing is kept.
                    _ if self.dock.shown.is_none() => self.bud_dark(),
                    _ => {}
                }
            }
        }
    }
    /// What `tick` does for the dock.
    pub fn dock_tick(&mut self, now: Instant) {
        // A little early: the stage for the pictures is made ahead of time.
        if self.dock.hover.due().is_some_and(|t| t <= now + layout::AHEAD) {
            self.bud_hover();
        }
        if self.dock.knock.is_some_and(|t| t <= now) {
            self.dock.knock = None;
            self.near = true;
            self.swell();
            self.settle();
        }
        if self.dock.call_until.is_some_and(|t| t <= now) {
            self.dock.call_until = None;
            self.settle();
        }
        self.carry_tick(now);
    }

    // ---------------------------------------------------------------- pulling icons about

    pub fn dock_press(&mut self, app: &str) {
        // The two at the end stay where they are.
        if stack::is_end(app) {
            return;
        }
        let Some((x, y)) = self.mouse.map(|m| self.dock_at.of(self.screen(), m)) else { return };
        let Some(i) = self.slots.iter().position(|s| s.id == app) else { return };
        let at = self.dock_places().get(i).map_or(x, |p| p.0);
        let was = (self.own_pins(), self.tasks.clone());
        self.dock.drag = Some(Drag { app: app.into(), down: x, top: y, grab: x - at, on: false, was });
    }
    /// Is the icon in the hand well away from the dock?
    pub fn pulled_away(&self) -> bool {
        let (Some(d), Some((along, out))) = (&self.dock.drag, self.mouse.map(|m| self.dock_at.of(self.screen(), m))) else { return false };
        let (mid, long) = self.dock_body();
        d.on && drops::away(along - mid, out - self.dock_h() - self.dock_lift(), long / 2.0, self.icon())
    }
    /// Its place closes while it is pulled away for good, and opens again as it comes back.
    fn close_up(&mut self, app: &str, out: bool) {
        self.dock.out = out.then(|| app.to_owned());
        for s in self.slots.iter_mut().filter(|s| s.id == app) {
            s.there.go(if out { 0.0 } else { 1.0 });
        }
    }
    /// The button is still held and the pointer moves.
    pub fn dock_pull(&mut self) {
        let Some((x, y)) = self.mouse.map(|m| self.dock_at.of(self.screen(), m)) else { return };
        let Some(d) = &mut self.dock.drag else { return };
        if !d.on {
            // Straight up it takes a little more, so that a hand that slips is still a click.
            if (x - d.down).abs() <= PULL && (y - d.top).abs() <= 2.0 * PULL {
                return;
            }
            d.on = true;
            self.dock.hover = Hover::Shut(d.app.clone());
            // The keyboard goes back a moment later: given away at once it could take the pointer with it, in the middle of the pull.
            if self.open == Some(Panel::Menu) {
                self.turn(None, false);
            }
            self.bud_close();
            self.swell();
        }
        let Some(d) = &self.dock.drag else { return };
        let (app, grab, was) = (d.app.clone(), d.grab, d.was.clone());
        if self.pulled_away() {
            // The others stand as they did. Only a pin would be taken out, and only a pin gives up its place.
            let pinned = pins::has(&was.0, &app);
            self.arrange(as_they_stood(&was.1, &self.tasks), was.0);
            self.close_up(&app, pinned);
            self.touch();
            return self.settle();
        }
        self.close_up(&app, false);
        let rests = self.dock_rests();
        let others: Vec<f32> = self.slots.iter().zip(rests).filter(|(s, _)| s.there.goal > 0.0 && s.id != app && !stack::is_end(&s.id)).map(|(_, c)| c).collect();
        let to = layout::drop_place(&others, x - grab);
        let shown: Vec<String> = was.1.iter().map(|t| t.id.clone()).collect();
        let (order, new) = pins::moved(&was.0, &shown, &app, to);
        let order: Vec<App> = order.iter().filter_map(|id| self.tasks.iter().find(|t| t.id == *id).cloned()).collect();
        self.arrange(as_they_stood(&order, &self.tasks), new);
        self.touch();
    }
    /// Another order, and the icons glide to it.
    fn arrange(&mut self, tasks: Vec<App>, pins: Vec<String>) {
        if tasks == self.tasks && pins == self.own_pins() {
            return;
        }
        let before: Vec<(String, f32)> = self.slots.iter().map(|s| s.id.clone()).zip(self.dock_places().into_iter().map(|p| p.0)).collect();
        self.dock.pins = Some(pins);
        self.show_pins();
        self.make_room(&tasks);
        self.tasks = tasks;
        let after = self.dock_places();
        for (slot, now) in self.slots.iter_mut().zip(after) {
            if let Some(old) = before.iter().find(|b| b.0 == slot.id && !carry::ghost(&b.0)) {
                slot.shift.set(slot.shift.x + old.1 - now.0);
                slot.shift.go(0.0);
            }
        }
        self.touch();
    }
    /// The button came up. `true`: it was a pull, and no click.
    pub fn dock_drop(&mut self) -> bool {
        let away = self.pulled_away();
        let Some(d) = self.dock.drag.take() else { return false };
        if !d.on {
            return false;
        }
        self.dock.out = None;
        let screen = self.screen();
        if let (true, Some((along, out))) = (away, self.mouse.map(|m| self.dock_at.of(screen, m))) {
            let unpin = pins::has(&d.was.0, &d.app);
            if unpin {
                self.arrange_pins(pins::pinned(&d.was.0, &d.app, false));
                self.keep_pins();
            }
            // Back to its place, or out if it has none.
            let gone = !self.tasks.iter().any(|t| t.id == d.app);
            self.dock.flight = Some(Flight { app: d.app, from: self.dock_at.point(screen, along - d.grab, out), gone });
            self.dock.flown.set(0.0);
            self.dock.flown.go(1.0);
            self.swell();
            self.touch();
            self.settle();
            return true;
        }
        // It glides from the hand into its place.
        let along = self.mouse.map(|m| self.dock_at.of(self.screen(), m).0);
        if let (Some(x), Some(i)) = (along, self.slots.iter().position(|s| s.id == d.app)) {
            let rest = self.dock_rests().get(i).copied().unwrap_or(x);
            self.slots[i].shift.set((x - d.grab - rest).clamp(-self.dock_w / 2.0, self.dock_w / 2.0));
            self.slots[i].shift.go(0.0);
        }
        self.keep_pins();
        self.swell();
        self.touch();
        self.settle();
        true
    }
    /// Take back whatever is being dragged by our own pointer, as if it had never been taken up: for Escape and the other button,
    /// and before anything comes up that would take the dock from under it. Says whether there was such a thing.
    pub fn drag_off(&mut self) -> bool {
        if self.flick_back() {
            self.down = None;
            win::let_go();
            return true;
        }
        if !self.dock.drag.as_ref().is_some_and(|d| d.on) && !self.dock.carry.as_ref().is_some_and(|c| c.inside) {
            return false;
        }
        self.down = None;
        win::let_go();
        self.dock_let_go();
        self.pull_cancel();
        true
    }
    /// Somebody took the pointer away: all as it was.
    pub fn dock_let_go(&mut self) {
        let Some(d) = self.dock.drag.take() else { return };
        if d.on {
            let (pins, tasks) = d.was;
            self.close_up(&d.app, false);
            self.arrange(tasks, pins);
            // Windows may have come and gone since.
            self.relay();
            self.settle();
        }
    }

    // ---------------------------------------------------------------- pins

    pub fn own_pins(&self) -> Vec<String> {
        self.dock.pins.clone().unwrap_or_else(|| self.apps.pins.clone())
    }
    /// What of Suave's pins can be shown stands in for those of Windows everywhere.
    pub fn show_pins(&mut self) {
        if let Some(own) = &self.dock.pins {
            self.apps.pins = own.iter().filter(|p| !pins::has(&self.apps.gone, p)).cloned().collect();
        }
    }
    pub fn pinned(&self, app: &str) -> bool {
        pins::has(&self.apps.pins, app)
    }
    pub(super) fn keep_pins(&self) {
        self.sys.tell_others(crate::sys::Msg::Pins(self.own_pins()));
        // A tour writes nothing down about what is made up.
        // Nor is a list written over that is there and could not be read.
        if let (false, Some(own)) = (self.discreet || self.apps.unread, &self.dock.pins) {
            apps::save_pins(own);
        }
    }
    pub fn pin(&mut self, app: &str, on: bool) {
        self.dock.pins = Some(pins::pinned(&self.own_pins(), app, on));
        self.apps.gone.retain(|g| !pins::same(g, app));
        self.show_pins();
        self.keep_pins();
        self.relay();
        self.dock_w = self.dock_room();
        self.settle();
        self.touch();
    }

    // ---------------------------------------------------------------- the menu and the clicks

    /// A right click on an icon; on the same one again it closes.
    pub fn dock_menu(&mut self, app: &str) {
        if self.open == Some(Panel::Menu) && self.dock.shown.as_ref().is_some_and(|s| s.app == app && s.menu) {
            return self.show(None);
        }
        if self.hidden || self.leaving.is_some() {
            return;
        }
        if stack::is_end(app) {
            self.ends_look_again();
        } else if self.dock.jumps.as_ref().is_none_or(|j| j.0 != app) {
            // Those of the menu that gives way go when the answer comes, or its lines would jump on its way out.
            self.sys.jumps(app);
        }
        self.dock.hover = Hover::Idle;
        self.turn(Some(Panel::Menu), true);
        self.bud_open(app, true);
    }
    pub fn dock_key(&mut self, k: VIRTUAL_KEY) {
        if self.stack_out() {
            return self.stack_key(k);
        }
        let Some(app) = self.dock.shown.as_ref().filter(|s| s.menu).map(|s| s.app.clone()) else { return };
        let by = match k {
            VK_UP => -1,
            VK_TAB if win::held(VK_SHIFT) => -1,
            VK_DOWN | VK_TAB => 1,
            VK_RETURN => return self.dock.sel.into_iter().for_each(|row| self.bud_row(row)),
            _ => return,
        };
        self.dock.sel = layout::step(&self.bud_rows(&app), self.dock.sel, by);
        self.touch();
    }
    /// A line of the menu was chosen.
    pub fn bud_row(&mut self, row: Row) {
        let Some(app) = self.dock.shown.as_ref().filter(|s| s.menu).map(|s| s.app.clone()) else { return };
        if stack::mine(&app) {
            return self.end_row(&app, row);
        }
        let exe = self.apps.exe(&app).map(str::to_owned);
        // What stands for itself is shown where it lies.
        let exe = exe.or_else(|| drops::is_path(&app).then(|| app.clone()));
        match row {
            Row::Recent(n) => {
                let Some(j) = self.dock.jumps.as_ref().and_then(|j| j.1.get(n)).cloned() else { return };
                // Whatever is started may only come to the front while the keyboard is still ours to give.
                self.turn(None, false);
                if !self.discreet {
                    os::spawn("open", move || jump::start(&app, exe.as_deref(), &j));
                }
            }
            Row::Window(n) => {
                if let Some(h) = self.bud_windows(&app).get(n).copied() {
                    self.go_to_window(h);
                }
            }
            Row::Act(act) => self.dock_do(&app, act, exe),
            _ => {}
        }
    }
    fn dock_do(&mut self, app: &str, act: Act, exe: Option<String>) {
        match act {
            Act::New => {
                self.turn(None, false);
                if !self.discreet {
                    self.launch(app);
                }
            }
            Act::Admin => {
                self.turn(None, false);
                if !self.discreet {
                    self.as_admin(app);
                }
            }
            Act::Folder => {
                self.turn(None, false);
                if let (Some(exe), false) = (exe, self.discreet) {
                    window::allow();
                    os::spawn("open", move || apps::show_in_folder(&exe));
                }
            }
            Act::Pin => {
                let on = !self.pinned(app);
                self.turn(None, true);
                self.pin(app, on);
            }
            Act::Close => {
                let all = self.bud_windows(app);
                self.turn(None, true);
                all.into_iter().for_each(|h| self.close_one(h));
            }
        }
    }
    pub fn as_admin(&mut self, app: &str) {
        let app = app.to_owned();
        window::allow();
        os::spawn("launch", move || {
            apps::launch_as_admin(&app);
        });
    }
    /// The wheel over an app brings its windows forward one after the other, and their cards say which it is.
    pub fn dock_wheel(&mut self, app: &str, clicks: i32) {
        let Some(all) = self.tasks.iter().find(|t| t.id == app).map(|t| t.windows.clone()) else { return };
        if clicks == 0 || all.is_empty() || self.open.is_some() {
            return;
        }
        let here = all.iter().position(|w| *w == self.before && !self.wins.iter().any(|x| x.id == *w && x.minimised));
        // From another app it is the one that was used last.
        let last = here.is_none().then(|| self.stack().iter().map(|w| w.id).find(|w| all.contains(w))).flatten();
        let Some(h) = turned(&all, here, last, clicks) else { return };
        self.dock.hover = Hover::Open(app.into());
        self.bud_open(app, false);
        // The next notch goes on from here, also before Windows has said a word.
        self.before = h;
        if !self.discreet {
            // At once and without a flight: the next notch may come before a picture has landed.
            self.pointed = false;
            self.bring_up(h);
            self.look_soon(120);
        }
        self.touch();
    }
    /// The card or line of a window was clicked.
    pub fn go_to_window(&mut self, h: isize) {
        if let Some(app) = self.dock.shown.as_ref().map(|s| s.app.clone()) {
            self.dock.hover = Hover::Shut(app);
        }
        if self.open == Some(Panel::Menu) {
            self.turn(None, false);
        }
        self.bud_close();
        self.dock.calls.retain(|c| c.0 != h);
        if !self.discreet {
            self.bring_up(h);
            self.look_soon(120);
        }
    }
    /// An icon was clicked, so what stands above it has been acted on. Whatever is started next may only come to the front while the
    /// keyboard is still ours to give.
    pub fn dock_done(&mut self, app: &str) {
        if self.open == Some(Panel::Menu) {
            self.turn(None, false);
        }
        self.dock.hover = Hover::Shut(app.into());
        self.bud_close();
    }
    /// Its cross.
    pub fn close_one(&mut self, h: isize) {
        if self.discreet {
            self.wins.retain(|w| w.id != h);
            self.relay();
            self.settle();
        } else {
            window::close(h);
            // It may ask first; what Windows says in a moment counts.
            self.look_soon(150);
            self.look_soon(700);
        }
        self.touch();
    }

    // ---------------------------------------------------------------- the deeds in the search

    /// A right click on an app in the search: what can be done with it stands where the field is.
    pub fn deeds(&mut self, app: Option<String>) {
        if let Some(a) = &app {
            self.dock.deeds_of.clone_from(a);
        }
        self.dock.deeds = app;
        self.dock.deeds_in.go(self.dock.deeds.is_some() as u8 as f32);
        self.touch();
    }
    pub fn deed(&mut self, n: usize) {
        let Some(app) = self.dock.deeds.clone() else { return };
        let exe = self.apps.exe(&app).map(str::to_owned);
        self.deeds(None);
        match n {
            0 => self.pin(&app, !self.pinned(&app)),
            1 => self.dock_do(&app, Act::Admin, exe),
            2 => self.dock_do(&app, Act::Folder, exe),
            _ => {}
        }
    }

    // ---------------------------------------------------------------- attention

    /// A window flashes its button, which nobody sees any more.
    pub fn called(&mut self, h: isize) {
        let h = window::lead(h);
        if h == 0 || h == self.front || h == self.before || self.dock.calls.iter().any(|c| c.0 == h) {
            return;
        }
        let about = self.wins.iter().find(|w| w.id == h).cloned().unwrap_or_else(|| self.windows.about(h));
        let app = self.apps.owner(&about.app, &about.exe);
        let there = self.slots.iter().any(|s| s.id == app);
        self.dock.calls.push((h, app));
        if !there {
            // On another desktop. It is marked when that one is shown.
            return;
        }
        if self.dock_d.goal == 0.0 {
            self.dock.call_until = Some(Instant::now() + CALLED);
        }
        self.touch();
        self.settle();
    }
    /// Whoever was looked at, or has gone, asks no more.
    pub fn calm(&mut self) {
        let (front, before, made_up) = (self.front, self.before, self.discreet);
        let n = self.dock.calls.len();
        self.dock.calls.retain(|c| c.0 != front && c.0 != before && (made_up || window::exists(c.0)));
        if n != self.dock.calls.len() {
            self.touch();
        }
    }
}

/// The apps of `now` in the order of `order`, and at the end those that have come since it was made.
fn as_they_stood(order: &[App], now: &[App]) -> Vec<App> {
    let kept = order.iter().filter_map(|o| now.iter().find(|t| t.id == o.id));
    let new = now.iter().filter(|t| !order.iter().any(|o| o.id == t.id));
    kept.chain(new).cloned().collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_wheel_goes_through_the_windows_of_an_app_and_around() {
        let all = [10, 20, 30];
        assert_eq!([-1, -2, -3, 1].map(|c| turned(&all, Some(0), None, c)), [Some(20), Some(30), None, Some(30)]);
        // From elsewhere first to the one that was used last; an app with one window that is in front has nowhere to go.
        assert_eq!((turned(&all, None, Some(30), -1), turned(&all, None, None, 1)), (Some(30), Some(10)));
        assert_eq!((turned(&all[..1], Some(0), None, -1), turned(&all[..1], None, None, -1)), (None, Some(10)));
        assert_eq!(turned(&[], None, None, 1), None);
    }
    #[test]
    fn an_app_that_comes_during_a_pull_is_not_lost() {
        let app = |id: &str| App { id: id.into(), windows: vec![] };
        let now = [app("a"), app("b"), app("c"), app("new")];
        let ids = |v: Vec<App>| v.into_iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(ids(as_they_stood(&[app("c"), app("a"), app("b")], &now)), ["c", "a", "b", "new"]);
        // One that has gone in the meantime does not come back.
        assert_eq!(ids(as_they_stood(&[app("gone"), app("b")], &now)), ["b", "a", "c", "new"]);
    }
}
