//! The overview of all desktops: Win+Tab, or a middle or right click on the desktops in the bar. The screen shrinks into a miniature
//! of itself with the other desktops beside it, and one of them grows into the screen again. Windows and wallpaper are live pictures
//! on a stage below the shell (`desk/over.rs`), over which the shell lays names, crosses and marks. Where all of it goes is in
//! `layout`. It is there only while it is seen.
pub mod layout;

use super::{Id, Panel, Shell};
use crate::base::rect::{rect, Rect};
use crate::desk::over::{Look, Stage};
use crate::desk::{self, Seen, View};
use crate::motion::{smooth, Spring};
use crate::os::{self, keys, window};
use crate::theme::Theme;
use crate::win::{self, Button, Ev};
use layout::{Grid, Onto, Over, Win, Zone};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How fast the camera follows: between the panels and the glide from desktop to desktop.
const SPEED: f32 = 20.0;
/// Seconds until a window that was just shown is on the screen, so that the movement is not seen to jump.
const LEAD: f32 = 0.012;
/// Seconds for the stage to go when what is below it looks the same.
const FADE: f32 = 0.06;
/// The mark follows the hand more closely than the camera moves.
const MARK: f32 = 34.0;
/// So many pixels from the end, nobody sees the difference.
const THERE: f32 = 0.6;
/// How long Windows may take for an answer.
const PATIENCE: Duration = Duration::from_secs(1);
/// After a desktop came or went or a window moved, what Windows says is not true yet for so long.
const UNSURE: Duration = Duration::from_millis(450);
/// Further than this, a press on a window is a pull.
const PULL: f32 = 6.0;

/// A press on a window that may become a pull.
struct Drag {
    h: isize,
    from: usize,
    down: (f32, f32),
    /// Where on the window it was taken, as parts of its width and height.
    grab: (f32, f32),
    on: bool,
}
/// The way out.
struct Leave {
    to: usize,
    window: Option<isize>,
    /// Waiting to hear whether Windows went to that desktop.
    reply: Option<(Receiver<bool>, Instant)>,
    switched: bool,
    shown: bool,
}

pub struct Overview {
    /// Front to back.
    pub wins: Vec<Win>,
    pub desks: usize,
    pub now: usize,
    pub names: Vec<String>,
    /// Nothing of it is made up, and what is done here is done to Windows.
    real: bool,
    /// The live pictures. Without one the shell paints stand-ins itself.
    stage: Option<Stage>,
    /// What the pictures are made from.
    seen: Vec<Seen>,
    /// Windows there is no picture of.
    pub blind: Vec<isize>,
    asked: Option<(Receiver<View>, Instant)>,
    unsure: Instant,
    /// The desktop that was shown is gone, and may have taken the keyboard with it.
    regrab: bool,
    /// Windows has answered, and there is something to show.
    pub ready: bool,
    /// The camera: how wide the screen's own width is on the screen, and where its upper left corner went.
    wide: Spring,
    x: Spring,
    y: Spring,
    /// Each miniature glides to its place.
    places: Vec<[Spring; 4]>,
    /// The window in the hand, or on its way down, in the world the camera looks at.
    fly: Option<(isize, [Spring; 4])>,
    drag: Option<Drag>,
    /// What the pointer is on.
    pub on: Over,
    /// What Enter would choose.
    pub sel: usize,
    pub pick: Option<isize>,
    /// The mark around what is chosen glides from one miniature to the next.
    ring: [Spring; 4],
    /// How far the title, the cross and the mark of a window have come.
    pub hint: Spring,
    /// Where the window in the hand would go.
    pub onto: Option<Onto>,
    pressed: Option<Option<Zone>>,
    leaving: Option<Leave>,
    pub alpha: f32,
    lead: f32,
}

fn quick(r: Rect) -> [Spring; 4] {
    [r.x, r.y, r.w, r.h].map(|v| Spring::px(v, MARK))
}
fn springs(r: Rect) -> [Spring; 4] {
    [r.x, r.y, r.w, r.h].map(|v| Spring::px(v, SPEED))
}
fn at(s: &[Spring; 4]) -> Rect {
    rect(s[0].x, s[1].x, s[2].x, s[3].x)
}
fn aim(s: &mut [Spring; 4], r: Rect) {
    for (s, v) in s.iter_mut().zip([r.x, r.y, r.w, r.h]) {
        s.go(v);
    }
}
fn moving(s: &[Spring; 4]) -> bool {
    s.iter().any(Spring::moving)
}

impl Overview {
    fn new(real: bool) -> Overview {
        let px = || Spring::px(0.0, SPEED);
        Overview {
            wins: vec![],
            desks: 1,
            now: 0,
            names: vec![],
            real,
            stage: None,
            seen: vec![],
            blind: vec![],
            asked: None,
            unsure: Instant::now(),
            regrab: false,
            ready: false,
            wide: px(),
            x: px(),
            y: px(),
            places: vec![],
            fly: None,
            drag: None,
            on: (None, None),
            sel: 0,
            pick: None,
            ring: quick(Rect::default()),
            hint: Spring::unit(1.0, 26.0),
            onto: None,
            pressed: None,
            leaving: None,
            alpha: 1.0,
            lead: LEAD,
        }
    }
    /// Is it open, or on its way there?
    pub fn up(&self) -> bool {
        self.leaving.is_none()
    }
    /// The window in the hand and the desktop it would go to.
    pub fn held(&self) -> Option<isize> {
        self.drag.as_ref().filter(|d| d.on).map(|d| d.h)
    }
    pub fn flying(&self) -> Option<(isize, Rect)> {
        self.fly.as_ref().map(|f| (f.0, at(&f.1)))
    }
    pub fn live(&self) -> bool {
        self.stage.is_some()
    }
    pub fn made_up(&self) -> bool {
        !self.real
    }
    /// The mark around the chosen miniature, in the world.
    pub fn ring(&self) -> Rect {
        at(&self.ring)
    }
    /// How far this miniature is from where it belongs, in pixels.
    pub fn under_way(&self, i: usize) -> f32 {
        self.places.get(i).map_or(0.0, |p| p.iter().map(|s| (s.goal - s.x).abs()).fold(0.0, f32::max))
    }
    /// Another window is meant now; what says so comes anew.
    fn mean(&mut self, desk: usize, window: Option<isize>) {
        if window != self.pick {
            self.hint.set(0.0);
            self.hint.go(1.0);
        }
        (self.sel, self.pick) = (desk, window);
    }
    fn camera(&self, screen: f32) -> (f32, f32, f32) {
        (self.wide.x / screen, self.x.x, self.y.x)
    }
    /// Where something of the world is on the screen.
    pub fn seen_at(&self, screen: f32, r: Rect) -> Rect {
        let (s, x, y) = self.camera(screen);
        rect(r.x * s + x, r.y * s + y, r.w * s, r.h * s)
    }
    /// The miniatures as they are seen.
    pub fn cells(&self, screen: f32) -> Vec<Rect> {
        self.places.iter().map(|p| self.seen_at(screen, at(p))).collect()
    }
    /// From 0, where one desktop is the screen, to 1, where all of them are in their places.
    pub fn openness(&self, screen: f32) -> f32 {
        let Some(c) = self.places.first().filter(|_| self.ready) else { return 0.0 };
        let full = screen / c[2].x.max(1.0);
        ((full - self.wide.x / screen) / (full - 1.0).max(0.001)).clamp(0.0, 1.0)
    }
    /// Look at all of it, or have this miniature fill the screen.
    fn look_to(&mut self, screen: f32, cell: Option<Rect>) {
        let s = cell.map_or(1.0, |c| screen / c.w.max(1.0));
        let corner = cell.map_or((0.0, 0.0), |c| (-c.x * s, -c.y * s));
        self.wide.go(screen * s);
        self.x.go(corner.0);
        self.y.go(corner.1);
    }
    /// The windows as the stage wants them: what Windows told about each, on the desktop it is on by now.
    fn pictures(&self) -> Vec<Seen> {
        self.wins.iter().filter_map(|w| self.seen.iter().find(|s| s.h == w.h).map(|s| Seen { desk: w.desk, ..*s })).collect()
    }
    fn fill(&mut self) {
        let list = self.pictures();
        let held = self.fly.as_ref().map(|f| f.0);
        if let Some(stage) = &mut self.stage {
            // What has no picture gets a stand-in, also when the stage fails as a whole.
            self.blind = stage.fill(self.desks, &list, held).unwrap_or_else(|_| self.wins.iter().map(|w| w.h).collect());
        }
    }
}

impl Shell {
    fn area(&self) -> RECT {
        let (x, y, w, h) = self.stage;
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
    fn over_grid(&self, n: usize) -> Grid {
        layout::grid(self.screen(), crate::base::side::Side::ALL.map(|s| self.thick(s)), n)
    }
    /// Is this place on the strip of the bar?
    fn on_bar(&self, x: f32, y: f32) -> bool {
        self.bar_at.of(self.screen(), (x, y)).1 < self.bar()
    }
    /// Is the overview open? Not on its way out.
    pub fn over_up(&self) -> bool {
        self.over.as_ref().is_some_and(|o| o.up())
    }
    /// Where the button for a new desktop is seen.
    pub fn over_plus_of(&self, o: &Overview) -> Rect {
        o.seen_at(self.g.w, self.over_grid(o.desks).plus)
    }
    fn over_plus(&self) -> Rect {
        self.over.as_ref().map_or_else(Rect::default, |o| self.over_plus_of(o))
    }
    /// Everything that can be pointed at, as it is painted.
    pub fn over_zones_of(&self, o: &Overview) -> Vec<(Zone, Rect)> {
        layout::zones(&o.cells(self.g.w), self.over_plus_of(o), self.g.w, &o.wins, o.on)
    }
    fn over_zones(&self) -> Vec<(Zone, Rect)> {
        self.over.as_ref().filter(|o| o.ready).map_or_else(Vec::new, |o| self.over_zones_of(o))
    }

    /// Win+Tab, or a click on the desktops: open it, or go back.
    pub fn overview(&mut self) {
        if !self.leads() {
            // There is one, on the main screen.
            return self.sys.lead(crate::sys::Msg::Key(crate::os::keys::Key::Overview));
        }
        if self.leaving.is_some() {
            return;
        }
        self.drag_off();
        match &mut self.over {
            Some(o) if o.up() => self.over_leave(None, None),
            // Asked again on the way out: turn around.
            Some(o) => {
                if o.leaving.as_ref().is_some_and(|l| !l.switched && l.reply.is_none()) {
                    o.leaving = None;
                    o.alpha = 1.0;
                    let w = self.g.w;
                    o.look_to(w, None);
                    self.over_taken();
                }
            }
            None if self.discreet => {
                let n = self.desks.0.max(1);
                self.overview_made_up(n, 0, vec![]);
            }
            None => self.over_open(),
        }
        self.touch();
    }
    fn over_open(&mut self) {
        let Some(links) = &self.links else {
            // Windows has one of its own.
            return keys::press(&[VK_LWIN, VK_TAB]);
        };
        // A window that is always on top may have come above the shell. Below it, it is part of the picture.
        win::raise(self.show);
        win::raise(self.input);
        let asked = links.look(self.area(), self.show);
        let mut o = Overview::new(true);
        o.asked = Some((asked, Instant::now()));
        self.unhide();
        self.slide = None;
        self.shifts.clear();
        self.whole.switch = None;
        if self.open.is_some() {
            self.show(None);
        }
        self.bud_drop();
        self.over = Some(o);
        self.over_taken();
    }
    /// The keyboard is ours while the overview is there, and the rest of the shell makes room.
    fn over_taken(&mut self) {
        if !self.discreet {
            win::focus(self.input);
        }
        self.settle();
    }
    /// Something that could not be seen by Windows: an overview of so many desktops with these windows on them.
    pub fn overview_made_up(&mut self, n: usize, now: usize, wins: Vec<Win>) {
        let mut o = Overview::new(false);
        (o.desks, o.now, o.wins) = (n.max(1), now, wins);
        o.names = (1..=o.desks).map(|i| format!("Desktop {i}")).collect();
        for app in o.wins.iter().map(|w| w.app.clone()).collect::<Vec<_>>() {
            self.want(&app);
        }
        if self.open.is_some() {
            self.show(None);
        }
        self.over = Some(o);
        self.over_begin();
        self.settle();
    }
    /// Everything is known: put it where the screen is, and let it flow out from there.
    fn over_begin(&mut self) {
        let Some(mut o) = self.over.take() else { return };
        let (w, n) = (self.g.w, o.desks);
        o.places = self.over_grid(n).cells.into_iter().map(springs).collect();
        o.sel = o.now.min(n - 1);
        o.ring = quick(at(&o.places[o.sel]));
        o.look_to(w, Some(at(&o.places[o.sel])));
        for s in [&mut o.wide, &mut o.x, &mut o.y] {
            s.set(s.goal);
        }
        if o.real {
            let body = self.over_theme().body;
            match Stage::new(self.stage, self.monitor.scale, self.g.device(), body) {
                Ok(stage) => o.stage = Some(stage),
                Err(_) => {
                    keys::press(&[VK_LWIN, VK_TAB]);
                    self.settle();
                    return;
                }
            }
        }
        o.ready = true;
        o.fill();
        self.over = Some(o);
        self.over_put();
        if let Some(stage) = self.over.as_ref().and_then(|o| o.stage.as_ref()) {
            stage.show(self.show);
            // The stage goes below what is on top now, and so must stay what feels the pointer.
            win::raise(self.input);
        }
        if let Some(o) = &mut self.over {
            o.look_to(w, None);
        }
        let now = self.over.as_ref().map_or((1, 0), |o| (o.desks, o.now));
        self.on_desk(now);
        self.settle();
        self.touch();
    }
    /// What Windows has seen, as the overview wants it.
    fn over_learn(&mut self, v: View) {
        let Some(mut o) = self.over.take() else { return };
        let (x, y, k) = (self.stage.0, self.stage.1, self.monitor.scale);
        let mut wins = vec![];
        let mut pictures = v.windows.clone();
        for s in &mut pictures {
            // The keyboard is ours by now. The window it was taken from keeps the shadow of the one in front.
            s.active |= s.h == self.before && s.desk == Some(v.now);
            let about = self.windows.about(s.h);
            let app = self.apps.owner(&about.app, &about.exe);
            self.want(&app);
            let at = rect((s.at.left - x) as f32 / k, (s.at.top - y) as f32 / k, (s.at.right - s.at.left) as f32 / k, (s.at.bottom - s.at.top) as f32 / k);
            wins.push(Win { h: s.h, desk: s.desk, at, rest: None, through: s.through, title: about.title, app });
        }
        if self.prefs.tile {
            self.over_ribbons(&mut wins, o.real);
        }
        // A new title is no reason to put the pictures anew, and some programs have one ten times a second.
        let same = o.ready && (o.desks, o.now) == (v.count, v.now) && o.seen == pictures && o.wins.iter().map(|w| (w.h, w.desk)).eq(wins.iter().map(|w| (w.h, w.desk)));
        (o.wins, o.seen, o.desks, o.now) = (wins, pictures, v.count, v.now);
        o.names = desk::names(o.desks);
        if o.ready {
            let cells = self.over_grid(o.desks).cells;
            o.places.truncate(o.desks);
            while o.places.len() < o.desks {
                o.places.push(springs(cells[o.places.len()]));
            }
            o.sel = o.sel.min(o.desks - 1);
            o.pick = o.pick.filter(|h| o.wins.iter().any(|w| w.h == *h));
            o.on = (o.on.0.filter(|i| *i < o.desks), o.on.1.filter(|h| o.wins.iter().any(|w| w.h == *h)));
            if !same {
                o.fill();
            }
            let now = (o.desks, o.now);
            self.over = Some(o);
            self.on_desk(now);
            self.settle();
            // Where each is seen may be another place, also when no miniature moves.
            self.over_put();
        } else {
            self.over = Some(o);
            self.over_begin();
        }
        self.touch();
    }
    /// A ribbon that is longer than the screen has windows behind those that are seen. On its miniature they stand side by side.
    fn over_ribbons(&self, wins: &mut [Win], real: bool) {
        let along = if real { crate::tiles::ribbons(os::screen_number(self.monitor.id)) } else { vec![] };
        let [_, right, _, left] = crate::base::side::Side::ALL.map(|s| self.thick(s));
        let gap = self.prefs.tile_gap;
        let room = rect(left + gap, 0.0, self.g.w - left - right - 2.0 * gap, self.g.h);
        let mut desks: Vec<usize> = wins.iter().filter(|w| along.contains(&w.h)).filter_map(|w| w.desk).collect();
        desks.sort_unstable();
        desks.dedup();
        for desk in desks {
            let row: Vec<usize> = along.iter().filter_map(|h| wins.iter().position(|w| w.h == *h && w.desk == Some(desk))).collect();
            let at: Vec<Rect> = row.iter().map(|n| wins[*n].at).collect();
            for (n, rest) in row.into_iter().zip(layout::side_by_side(&at, gap, room)) {
                wins[n].rest = Some(rest);
            }
        }
    }
    /// Windows came or went: ask again.
    pub fn over_refresh(&mut self) {
        let (area, below) = (self.area(), self.show);
        let (Some(o), Some(links)) = (&mut self.over, &self.links) else { return };
        if o.real && o.ready && o.up() && o.drag.is_none() && o.fly.is_none() {
            if o.asked.is_some() {
                // The answer on its way may be older than what has happened now.
                return self.look_soon(80);
            }
            if Instant::now() < o.unsure {
                return self.look_soon(UNSURE.as_millis() as u64);
            }
            o.asked = Some((links.look(area, below), Instant::now()));
            if std::mem::take(&mut o.regrab) && window::front() != self.input && !self.discreet {
                win::focus(self.input);
            }
        }
    }
    /// The colours without the glass: names and crosses lie on pictures.
    pub fn over_theme(&self) -> Theme {
        self.from.mix(&self.to, smooth(self.tint.x))
    }

    pub fn over_moving(&self) -> bool {
        self.over.as_ref().is_some_and(|o| {
            o.asked.is_some()
                || o.ready
                    && (o.lead > 0.0
                        || o.leaving.is_some()
                        || [&o.wide, &o.x, &o.y, &o.hint].iter().any(|s| s.moving())
                        || o.places.iter().any(moving)
                        || moving(&o.ring)
                        || o.fly.as_ref().is_some_and(|f| moving(&f.1)))
        })
    }
    /// Let `dt` seconds pass.
    pub fn over_step(&mut self, dt: f32) {
        let Some(o) = &mut self.over else { return };
        if let Some((answer, since)) = &o.asked {
            match answer.try_recv() {
                Ok(v) => {
                    o.asked = None;
                    // One that was asked before a change of ours says what is no longer so.
                    if !o.ready || Instant::now() >= o.unsure {
                        self.over_learn(v);
                    }
                }
                Err(TryRecvError::Empty) if since.elapsed() < PATIENCE => {}
                Err(_) => {
                    o.asked = None;
                    if !o.ready {
                        self.over_drop();
                    }
                }
            }
        }
        let w = self.g.w;
        let cells = match &self.over {
            Some(o) if o.ready => self.over_grid(o.desks).cells,
            _ => return,
        };
        let mouse = self.mouse;
        let Some(o) = &mut self.over else { return };
        for (p, c) in o.places.iter_mut().zip(&cells) {
            aim(p, *c);
        }
        let chosen = match o.onto {
            Some(Onto::To(i)) => i,
            _ => o.sel,
        };
        if let Some(c) = cells.get(chosen) {
            aim(&mut o.ring, *c);
        }
        // The hand holds what it has taken.
        if let (Some(d), Some((h, fly)), Some(m)) = (o.drag.as_ref().filter(|d| d.on), &mut o.fly, mouse) {
            if let (Some(win), Some(cell)) = (o.wins.iter().find(|x| x.h == *h), o.places.get(d.from)) {
                let size = layout::small(at(cell), w, win.rest());
                let s = o.wide.x / w;
                let (px, py) = ((m.0 - o.x.x) / s, (m.1 - o.y.x) / s);
                aim(fly, rect(px - d.grab.0 * size.w, py - d.grab.1 * size.h, size.w, size.h));
            }
        }
        if o.lead > 0.0 {
            o.lead -= dt;
        } else {
            let all = [&mut o.wide, &mut o.x, &mut o.y, &mut o.hint].into_iter().chain(&mut o.ring).chain(o.places.iter_mut().flatten());
            for s in all.chain(o.fly.iter_mut().flat_map(|f| f.1.iter_mut())) {
                s.step(dt);
            }
        }
        // Down again: it goes back to where the others are.
        if o.drag.as_ref().is_none_or(|d| !d.on) && o.fly.as_ref().is_some_and(|f| !moving(&f.1)) {
            o.fly = None;
            o.fill();
        }
        let mut done = false;
        let mut show = None;
        if let Some(l) = &mut o.leaving {
            let failed = match l.reply.as_ref().map(|(r, since)| (r.try_recv(), since.elapsed())) {
                Some((Ok(true), _)) => {
                    (l.reply, l.switched) = (None, true);
                    false
                }
                Some((Err(TryRecvError::Empty), t)) if t < PATIENCE => false,
                Some(_) => true,
                None => false,
            };
            if failed {
                // Windows did not go along, so the way leads back.
                (l.reply, l.window, l.to) = (None, None, o.now);
                let back = o.places.get(o.now).map(|p| rect(p[0].goal, p[1].goal, p[2].goal, p[3].goal));
                o.look_to(w, back);
            } else if l.reply.is_none() && [&o.wide, &o.x, &o.y].iter().all(|s| (s.goal - s.x).abs() < THERE) {
                // The last fraction of a pixel is not worth a wait.
                for s in [&mut o.wide, &mut o.x, &mut o.y] {
                    s.set(s.goal);
                }
                if !l.shown {
                    l.shown = true;
                    show = l.window.filter(|_| o.real);
                } else {
                    o.alpha -= dt / FADE;
                    done = o.alpha <= 0.0;
                }
            }
        }
        if let Some(h) = show {
            // While the stage still covers it, so that nothing is seen to jump.
            window::show(h);
        }
        if done {
            return self.over_finish();
        }
        self.over_put();
    }
    /// Hand the places of this moment to the stage.
    fn over_put(&mut self) {
        let body = self.over_theme().body;
        let (w, k) = (self.g.w, self.monitor.scale);
        let Some(o) = &mut self.over else { return };
        let (s, x, y) = o.camera(w);
        let open = o.openness(w);
        let round = open * ROUND * self.prefs.round;
        let px = |r: Rect| rect(r.x * k, r.y * k, r.w * k, r.h * k);
        let cells: Vec<Rect> = o.places.iter().map(|p| px(at(p))).collect();
        let lift = o.fly.as_ref().map(|f| px(at(&f.1)));
        let alpha = o.alpha;
        // Those that are seen somewhere else than they are, on the way there and back.
        let moved: Vec<(isize, Rect)> = o.wins.iter().filter(|w| w.rest.is_some()).map(|w| (w.h, px(w.shown(open)))).collect();
        if let Some(stage) = &mut o.stage {
            let _ = stage.paint(body).and_then(|_| stage.put(&Look { camera: (s, x * k, y * k), cells: &cells, moved: &moved, round: round * k, lift, alpha }));
        }
    }
    /// Zoom into desktop `to`, or back into the one that is shown, and go there. `window` is to be in front then.
    pub fn over_leave(&mut self, to: Option<usize>, window: Option<isize>) {
        let w = self.g.w;
        let Some(o) = &mut self.over else { return };
        if !o.ready {
            return self.over_drop();
        }
        if o.leaving.is_some() {
            return;
        }
        let to = to.unwrap_or(o.now).min(o.desks - 1);
        (o.drag, o.fly, o.pressed, o.asked, o.onto) = (None, None, None, None, None);
        (o.sel, o.on) = (to, (None, None));
        if let Some(h) = window {
            // It is shown in front on the way, as it will be.
            if let Some(i) = o.wins.iter().position(|x| x.h == h) {
                let front = o.wins.remove(i);
                o.wins.insert(0, front);
            }
        }
        o.fill();
        let cell = o.places.get(to).map(|p| rect(p[0].goal, p[1].goal, p[2].goal, p[3].goal));
        o.look_to(w, cell);
        o.lead = 0.0;
        let reply = self.links.as_ref().filter(|_| o.real && to != o.now).map(|d| (d.switch_behind(to), Instant::now()));
        o.leaving = Some(Leave { to, window, reply, switched: false, shown: false });
        let now = (o.desks, to);
        self.hot = None;
        self.on_desk(now);
        self.settle();
        self.touch();
    }
    /// The stage goes, and whoever should have the keyboard gets it.
    fn over_finish(&mut self) {
        let Some(o) = self.over.take() else { return };
        let (switched, chosen, to) = o.leaving.as_ref().map_or((false, false, o.now), |l| (l.switched, l.window.is_some(), l.to));
        let real = o.real;
        // The one in front there, if that is another desktop.
        let there = o.wins.iter().find(|w| w.desk == Some(to) && !w.through).map(|w| w.h);
        drop(o);
        if real {
            let ours = !chosen && window::front() == self.input;
            if switched {
                // The keyboard cannot stay with us, and nobody else there has it.
                if ours {
                    window::focus(there.unwrap_or_else(window::desktop));
                }
                if let Some(d) = &self.links {
                    d.landed();
                }
            } else if ours && self.hand_back.is_none() && self.open.is_none() {
                self.over_hand_back();
            }
        }
        self.settle();
        self.touch();
        self.look_soon(120);
    }
    /// At once, without a movement: the screen goes dark, changes, or something else takes its place.
    pub fn over_drop(&mut self) {
        if let Some(o) = self.over.take() {
            if o.real && window::front() == self.input {
                self.over_hand_back();
            }
            self.settle();
            self.touch();
        }
    }
    /// The keyboard goes back to the window it was taken from.
    fn over_hand_back(&mut self) {
        if window::exists(self.before) {
            self.give_back();
        }
    }
    /// The desktop it is going to, so that the bar does not believe the registry before that.
    pub fn over_heading(&self) -> Option<usize> {
        self.over.as_ref().and_then(|o| o.leaving.as_ref()).map(|l| l.to)
    }

    fn close_window(&mut self, h: isize) {
        let Some(o) = &mut self.over else { return };
        if o.real {
            window::close(h);
            // It may ask first; what Windows says in a moment counts.
            self.look_soon(150);
            self.look_soon(700);
        } else {
            o.wins.retain(|w| w.h != h);
            o.pick = o.pick.filter(|p| *p != h);
            o.on.1 = o.on.1.filter(|p| *p != h);
            o.fill();
        }
    }
    fn unsure(&mut self) {
        if let Some(o) = &mut self.over {
            o.unsure = Instant::now() + UNSURE;
            o.asked = None;
        }
        self.look_soon(UNSURE.as_millis() as u64 + 50);
        self.look_soon(900);
    }
    fn remove_desk(&mut self, i: usize) {
        let Some(o) = &mut self.over else { return };
        if o.desks < 2 || i >= o.desks {
            return;
        }
        if let (true, Some(d)) = (o.real, &self.links) {
            d.remove(i);
            o.regrab = i == o.now;
        }
        (o.desks, o.now) = layout::removed(&mut o.wins, o.desks, o.now, i);
        o.places.remove(i);
        o.names = if o.real { desk::names(o.desks) } else { (1..=o.desks).map(|i| format!("Desktop {i}")).collect() };
        o.sel = (if o.sel > i { o.sel - 1 } else { o.sel }).min(o.desks - 1);
        o.on = (None, None);
        if let Some(stage) = &mut o.stage {
            stage.remove(i);
        }
        o.fill();
        let now = (o.desks, o.now);
        self.on_desk(now);
        self.unsure();
    }
    /// A new desktop at the end. It grows out of the button.
    pub fn over_add(&mut self) {
        let plus = self.over_grid(self.over.as_ref().map_or(1, |o| o.desks)).plus;
        let Some(o) = &mut self.over else { return };
        if !o.ready || !o.up() {
            return;
        }
        if let (true, Some(d)) = (o.real, &self.links) {
            d.create();
        }
        o.desks += 1;
        o.places.push(springs(plus.centred(0.0, 0.0)));
        o.names.push(format!("Desktop {}", o.desks));
        o.fill();
        let now = (o.desks, o.now);
        self.on_desk(now);
        self.unsure();
    }
    /// The window goes to another desktop, and falls into its place there.
    fn move_window(&mut self, h: isize, to: usize) {
        let Some(o) = &mut self.over else { return };
        if let (true, Some(d)) = (o.real, &self.links) {
            d.send(h, to);
        }
        layout::moved(&mut o.wins, h, to);
        self.unsure();
    }
    fn let_fall(&mut self, x: f32, y: f32) {
        let w = self.g.w;
        let plus = self.over_plus();
        let Some(o) = &mut self.over else { return };
        let Some(d) = o.drag.take().filter(|d| d.on) else { return };
        o.onto = None;
        let onto = layout::drop_at(&o.cells(w), plus, x, y, d.from);
        let to = match onto {
            Some(Onto::To(i)) => {
                self.move_window(d.h, i);
                i
            }
            Some(Onto::New) => {
                self.over_add();
                let new = self.over.as_ref().map_or(1, |o| o.desks) - 1;
                self.move_window(d.h, new);
                new
            }
            None => d.from,
        };
        let cell = self.over_grid(self.over.as_ref().map_or(1, |o| o.desks)).cells.get(to).copied();
        let Some(o) = &mut self.over else { return };
        if let (Some(cell), Some(win), Some((_, fly))) = (cell, o.wins.iter().find(|x| x.h == d.h), &mut o.fly) {
            aim(fly, layout::small(cell, w, win.rest()));
        }
        o.mean(to, None);
        o.fill();
    }

    fn over_point(&mut self, x: f32, y: f32) {
        let w = self.g.w;
        let zones = self.over_zones();
        let plus = self.over_plus();
        let Some(o) = &mut self.over else { return };
        if let Some(d) = &mut o.drag {
            if !d.on && (x - d.down.0).hypot(y - d.down.1) > PULL {
                d.on = true;
                if let (Some(win), Some(cell)) = (o.wins.iter().find(|w| w.h == d.h), o.places.get(d.from)) {
                    o.fly = Some((d.h, springs(layout::small(at(cell), w, win.rest()))));
                    o.on = (None, None);
                    o.fill();
                }
            }
            if let Some(d) = o.drag.as_ref().filter(|d| d.on) {
                o.onto = layout::drop_at(&o.cells(w), plus, x, y, d.from);
                return self.touch();
            }
        }
        let on = layout::over(layout::hit(&zones, x, y));
        if on != o.on {
            o.on = on;
            if let Some(i) = on.0 {
                o.mean(i, on.1);
            }
            self.touch();
        }
    }
    fn over_click(&mut self, b: Button, z: Option<Zone>) {
        match (b, z) {
            (Button::Left, Some(Zone::Desk(i))) => self.over_leave(Some(i), None),
            (Button::Left, Some(Zone::Window(h, i))) => self.over_leave(Some(i), Some(h)),
            (Button::Middle, Some(Zone::Window(h, _) | Zone::Close(h, _))) | (Button::Left, Some(Zone::Close(h, _))) => self.close_window(h),
            (Button::Left, Some(Zone::Remove(i))) => self.remove_desk(i),
            (Button::Left, Some(Zone::Add)) => self.over_add(),
            // Beside everything: back to where we were.
            (Button::Left | Button::Right, None) => self.over_leave(None, None),
            _ => {}
        }
    }
    fn over_key(&mut self, k: VIRTUAL_KEY) {
        if k == VK_ESCAPE {
            return self.over_leave(None, None);
        }
        let shift = win::held(VK_SHIFT);
        let cols = self.over_grid(self.over.as_ref().map_or(1, |o| o.desks)).cols;
        let Some(o) = self.over.as_mut().filter(|o| o.ready && o.up()) else { return };
        let arrow = match k {
            VK_LEFT => Some((-1, 0)),
            VK_RIGHT => Some((1, 0)),
            VK_UP => Some((0, -1)),
            VK_DOWN => Some((0, 1)),
            _ => None,
        };
        if let Some((across, down)) = arrow {
            o.mean(layout::step(o.desks, cols, o.sel, across, down), None);
            o.on = (None, None);
            return self.touch();
        }
        match k {
            VK_TAB => {
                o.mean(o.sel, layout::cycle(&o.wins, o.sel, o.pick, if shift { -1 } else { 1 }));
                o.on = (None, None);
            }
            VK_RETURN => {
                let (to, window) = (o.sel, o.pick);
                self.over_leave(Some(to), window);
            }
            VK_DELETE => {
                if let Some(h) = o.pick {
                    self.close_window(h);
                }
            }
            _ => {}
        }
        self.touch();
    }

    /// The pointer is somebody else's now. A window in the hand goes back to where it came from.
    pub fn over_let_go(&mut self) {
        let Some(o) = &mut self.over else { return };
        (o.pressed, o.onto) = (None, None);
        if let Some(d) = o.drag.take().filter(|d| d.on) {
            let home = o.places.get(d.from).zip(o.wins.iter().find(|w| w.h == d.h)).map(|(c, w)| layout::small(at(c), self.g.w, w.rest()));
            if let (Some(home), Some((_, fly))) = (home, &mut o.fly) {
                aim(fly, home);
            }
        }
    }

    /// What happens to the overview. `false`: not its business.
    pub fn over_event(&mut self, e: &Ev) -> bool {
        if self.over.is_none() {
            return false;
        }
        // Somebody else has the keyboard: a program was opened, or a window asks a question.
        if *e == Ev::Active(false) && !self.discreet && self.over.as_ref().is_some_and(|o| o.up() && Instant::now() >= o.unsure) && window::front() != self.input {
            self.over_leave(None, None);
            return false;
        }
        if self.open.is_some() {
            return false;
        }
        let k = self.monitor.scale;
        let units = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        let up = self.over_up();
        // The bar stays as it is, except while a window is in the hand or a press began below it.
        let busy = self.over.as_ref().is_some_and(|o| o.pressed.is_some());
        match *e {
            Ev::Move(x, y) => {
                let (x, y) = units(x, y);
                if !up || self.on_bar(x, y) && !busy {
                    if let Some(o) = self.over.as_mut().filter(|o| o.on != (None, None)) {
                        o.on = (None, None);
                        self.touch();
                    }
                    return false;
                }
                self.mouse = Some((x, y));
                self.over_point(x, y);
                let hot = self.under();
                if hot != self.hot {
                    self.hot = hot;
                    self.touch();
                }
                true
            }
            Ev::Press(b, x, y) => {
                let (x, y) = units(x, y);
                if !up || self.on_bar(x, y) {
                    return false;
                }
                self.mouse = Some((x, y));
                if matches!(self.under(), Some(Id::News | Id::Hush | Id::Later)) {
                    // A notification hangs over the miniatures.
                    return false;
                }
                self.over_point(x, y);
                let z = layout::hit(&self.over_zones(), x, y);
                self.down = self.under();
                win::hold(self.input);
                let w = self.g.w;
                let Some(o) = &mut self.over else { return true };
                o.pressed = Some(z);
                if let (Button::Left, Some(Zone::Window(h, i))) = (b, z) {
                    // One that is shown on every desktop has nowhere to go.
                    if let (Some(win), Some(cell)) = (o.wins.iter().find(|x| x.h == h && x.desk.is_some()), o.cells(w).get(i)) {
                        let r = layout::small(*cell, w, win.rest());
                        o.drag = Some(Drag { h, from: i, down: (x, y), grab: ((x - r.x) / r.w.max(1.0), (y - r.y) / r.h.max(1.0)), on: false });
                    }
                }
                self.touch();
                true
            }
            Ev::Release(b, x, y) => {
                let (x, y) = units(x, y);
                if !up || self.on_bar(x, y) && !busy || matches!(self.down, Some(Id::News | Id::Hush | Id::Later)) {
                    return false;
                }
                win::let_go();
                self.mouse = Some((x, y));
                self.down = None;
                let z = layout::hit(&self.over_zones(), x, y);
                let Some(o) = &mut self.over else { return true };
                let was = o.pressed.take();
                if o.drag.as_ref().is_some_and(|d| d.on) {
                    self.let_fall(x, y);
                } else {
                    o.drag = None;
                    if was == Some(z) {
                        self.over_click(b, z);
                    }
                }
                self.touch();
                true
            }
            Ev::Lost => {
                if !win::holds(self.input) {
                    self.over_let_go();
                }
                false
            }
            Ev::Wheel(d, x, y) => {
                if !up || self.on_bar(x as f32 / k, y as f32 / k) {
                    return false;
                }
                // A touchpad sends many small pieces of a click.
                let clicks = keys::wheel_clicks(&mut self.wheel, d);
                if let Some(o) = self.over.as_mut().filter(|o| o.ready && clicks != 0) {
                    o.mean((o.sel as i32 - clicks).clamp(0, o.desks.max(1) as i32 - 1) as usize, None);
                    o.on = (None, None);
                    self.touch();
                }
                true
            }
            Ev::Key(v) => {
                if up {
                    self.over_key(VIRTUAL_KEY(v));
                }
                true
            }
            // Typing is searching. The search comes out over the miniatures, and Escape leads back to them. A digit alone is rarely
            // meant for that: it is the desktop with this number.
            Ev::Char(c @ '1'..='9') => {
                let n = c as usize - '1' as usize;
                if up && self.over.as_ref().is_some_and(|o| o.ready && n < o.desks) {
                    self.over_leave(Some(n), None);
                }
                true
            }
            Ev::Char(c) => {
                if up && !c.is_control() && !c.is_whitespace() {
                    self.show(Some(Panel::Start));
                    if self.open == Some(Panel::Start) {
                        self.query.insert(&c.to_string());
                        self.find();
                    }
                }
                true
            }
            _ => false,
        }
    }
    /// For the tour: what a pointer would do, in units.
    #[cfg(feature = "tour")]
    pub fn over_hand(&mut self, e: fn(i32, i32) -> Ev, at: (f32, f32)) {
        let k = self.monitor.scale;
        self.event(e((at.0 * k) as i32, (at.1 * k) as i32));
    }
    /// For the tour: is a window in the hand, or on its way back?
    #[cfg(feature = "tour")]
    pub fn over_holds(&self) -> bool {
        self.over.as_ref().is_some_and(|o| o.fly.is_some() || o.drag.as_ref().is_some_and(|d| d.on))
    }
    /// For the tour: the middle of something.
    #[cfg(feature = "tour")]
    pub fn over_spot(&self, z: Zone) -> (f32, f32) {
        self.spots.iter().rev().find(|s| s.0 == Id::Over(z)).map_or((-1.0, -1.0), |s| s.1.middle())
    }
}

/// How round a miniature is.
pub const ROUND: f32 = 18.0;
