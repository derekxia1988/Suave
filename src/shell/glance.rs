//! Quick Look: Space on a file that was chosen with the arrows, in the search or in the Downloads stack, lets a card grow out of
//! its line with its picture or its first lines, and Space or Esc lets it shrink back. The arrows go on to the next file, and the
//! card turns into its card. While something is typed, Space is a space.
use super::stack;
use super::{Id, Panel, Shell, What};
use crate::base::glance::{self, Kind};
use crate::base::rect::{rect, Rect};
use crate::base::side::Side;
use crate::gfx::Kept;
use crate::motion::Spring;
use crate::os::glance::{About, Content, Look};
use std::time::{Duration, Instant};

/// As quick as a panel.
const SPEED: f32 = 24.0;
/// Between the card and the ends of the screen.
const MARGIN: f32 = 12.0;
/// So long a file that was asked about is waited for.
const PATIENCE: Duration = Duration::from_secs(6);
/// So many are asked about at a time: one that is slow, such as a film, does not keep the next one waiting.
const AT_ONCE: usize = 4;

/// A file as the card shows it.
pub struct Shown {
    pub about: About,
    /// Its picture, and how large that is.
    pub picture: Option<(Kept, u32, u32)>,
    pub words: Vec<String>,
    /// Only what it says of itself is here yet.
    pub waiting: bool,
}
impl Shown {
    fn kind(&self) -> Kind {
        match &self.picture {
            Some((_, w, h)) => Kind::Picture(*w, *h),
            None if !self.words.is_empty() => Kind::Words(self.words.len()),
            None => Kind::Icon,
        }
    }
}

pub struct Glance {
    /// The file that is to be seen; none while the card is away or on its way back.
    pub path: String,
    /// The line it grew out of.
    from: Rect,
    /// The card as it is: left, top, wide and high.
    rect: [Spring; 4],
    pub come: Spring,
    /// How far what the card showed before has given way.
    pub cross: Spring,
    pub now: Option<Shown>,
    pub was: Option<Shown>,
    /// A line of the search was chosen with the arrows, so that Space is meant for it.
    pub aimed: bool,
    /// Where the card was painted last, to be painted over when it has moved.
    pub painted: Rect,
    /// The files that are being asked about, and since when.
    asking: Vec<(String, Instant)>,
}
impl Default for Glance {
    fn default() -> Self {
        let px = || Spring::px(0.0, SPEED);
        Glance {
            path: String::new(),
            from: Rect::default(),
            rect: [px(), px(), px(), px()],
            come: Spring::unit(0.0, SPEED),
            cross: Spring::unit(1.0, 18.0),
            now: None,
            was: None,
            aimed: false,
            painted: Rect::default(),
            asking: vec![],
        }
    }
}
impl Glance {
    pub fn springs(&self) -> [&Spring; 6] {
        let [a, b, c, d] = &self.rect;
        [a, b, c, d, &self.come, &self.cross]
    }
    pub fn springs_mut(&mut self) -> [&mut Spring; 6] {
        let [a, b, c, d] = &mut self.rect;
        [a, b, c, d, &mut self.come, &mut self.cross]
    }
    /// The card as it is now.
    pub fn card(&self) -> Rect {
        let [x, y, w, h] = &self.rect;
        rect(x.x, y.x, w.x, h.x)
    }
    /// Is there anything of it to be seen?
    pub fn seen(&self) -> bool {
        !self.path.is_empty() || self.come.x > 0.0
    }
    /// Back and gone, it keeps nothing.
    pub fn rest(&mut self) {
        if self.path.is_empty() && self.come.x == 0.0 && !self.come.moving() {
            (self.now, self.was) = (None, None);
        }
    }
    /// The card as it is going to be: what takes clicks.
    pub fn there(&self) -> Rect {
        let [x, y, w, h] = &self.rect;
        rect(x.goal, y.goal, w.goal, h.goal)
    }
    fn goal(&mut self, r: Rect) {
        for (s, v) in self.rect.iter_mut().zip([r.x, r.y, r.w, r.h]) {
            s.go(v.round());
        }
    }
}

impl Shell {
    /// What the card keeps clear of: the search, or the files of the stack.
    fn glance_avoid(&self) -> Rect {
        if self.open == Some(Panel::Start) {
            return self.panel_box(Panel::Start).unwrap_or_default();
        }
        let tiles = &self.dock.ends.laid.fan.tiles;
        if self.fan_fits() && !tiles.is_empty() {
            let all = tiles.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, r| (a.0.min(r.x), a.1.min(r.y), a.2.max(r.right()), a.3.max(r.bottom())));
            return rect(all.0, all.1, all.2 - all.0, all.3 - all.1);
        }
        self.bud_goal()
    }
    /// Where the card goes for what it shows now.
    fn glance_aim(&mut self) {
        let kind = self.glance.now.as_ref().map_or(Kind::Icon, Shown::kind);
        let t = Side::ALL.map(|s| self.thick(s));
        let (w, h) = self.screen();
        let free = rect(t[3] + MARGIN, t[0] + MARGIN, w - t[1] - t[3] - 2.0 * MARGIN, h - t[0] - t[2] - 2.0 * MARGIN);
        let to = glance::place(free, self.glance_avoid(), glance::size(kind));
        self.glance.goal(to);
        // It takes clicks where it is going to stand.
        self.reach();
    }
    fn glance_ask(&mut self) {
        let g = &mut self.glance;
        g.asking.retain(|a| a.1.elapsed() < PATIENCE);
        // Also when it is on its way already: somebody may have gone past it and come back.
        crate::os::glance::want(&g.path);
        // An arrow that is held goes through many files.
        if g.path.is_empty() || g.asking.len() >= AT_ONCE || g.asking.iter().any(|a| a.0 == g.path) {
            return;
        }
        g.asking.push((g.path.clone(), Instant::now()));
        // As large as the largest card.
        let px = (640.0 * self.monitor.scale) as u32;
        self.sys.glance(g.path.clone(), px);
    }
    /// Show this file, out of this line, or turn to it.
    pub fn glance_at(&mut self, path: &str, from: Rect) {
        if self.glance.path == path {
            return;
        }
        let out = !self.glance.path.is_empty();
        let g = &mut self.glance;
        g.path = path.to_owned();
        g.from = from;
        if out {
            if g.now.is_some() {
                g.was = g.now.take();
                g.cross.set(0.0);
                g.cross.go(1.0);
            }
        } else {
            for (s, v) in g.rect.iter_mut().zip([from.x, from.y, from.w, from.h]) {
                s.set(v);
            }
            g.come.go(1.0);
            g.cross.set(1.0);
            (g.now, g.was) = (None, None);
            self.glance_aim();
        }
        self.glance_ask();
        self.touch();
    }
    /// Back into its line. Says whether it was out.
    pub fn glance_close(&mut self) -> bool {
        if self.glance.path.is_empty() {
            return false;
        }
        self.glance.path.clear();
        let from = self.glance.from;
        self.glance.goal(from);
        self.glance.come.go(0.0);
        self.reach();
        self.touch();
        true
    }
    /// What was asked about has come, first what the file says of itself and then what is in it.
    pub(crate) fn glance_told(&mut self, look: Look) {
        let done = !matches!(look.content, Content::Waiting | Content::Slow);
        if done {
            self.glance.asking.retain(|a| a.0 != look.about.path);
        }
        if look.about.path != self.glance.path {
            // Somebody has gone on meanwhile.
            if done {
                self.glance_ask();
            }
            return;
        }
        let waiting = matches!(look.content, Content::Waiting);
        let (picture, words) = match look.content {
            Content::Picture(p) => {
                let (w, h) = (p.w, p.h);
                (Kept::new(p).map(|k| (k, w, h)), vec![])
            }
            Content::Words(w) => (None, w),
            Content::Nothing | Content::Waiting | Content::Slow => (None, vec![]),
        };
        // What it says of itself does not undo what is already seen of it.
        if !done && !matches!(self.glance.now.as_ref(), Some(n) if n.waiting) && self.glance.now.as_ref().is_some_and(|n| n.about.path == look.about.path) {
            return;
        }
        self.glance.now = Some(Shown { about: look.about, picture, words, waiting });
        // Until its content is there the card keeps its size.
        if done {
            self.glance_aim();
        }
        self.touch();
    }

    // ---------------------------------------------------------------- in the search

    /// For the tour: files that are made up, as if the index had found them.
    #[cfg(feature = "tour")]
    pub fn found(&mut self, files: Vec<crate::os::files::File>) {
        self.message(crate::sys::Msg::Files(self.search, files));
    }

    /// The file on the chosen line of the search, and that line.
    fn glance_hit(&self) -> Option<(String, Rect)> {
        let i = self.sel?;
        let What::File(path) = &self.hits.get(i)?.what else { return None };
        let line = self.spots.iter().rev().find(|s| s.0 == Id::Hit(i))?.1;
        Some((path.clone(), line))
    }
    /// Space in the search. Says whether it was meant for the card, and is then no letter.
    pub(super) fn glance_space(&mut self) -> bool {
        if self.glance_close() {
            return true;
        }
        if !self.glance.aimed {
            return false;
        }
        let Some((path, line)) = self.glance_hit() else { return false };
        self.glance_at(&path, line);
        true
    }
    /// Another line is chosen: the card goes with it, or back if that is no file.
    pub(super) fn glance_follow(&mut self) {
        if self.glance.path.is_empty() {
            return;
        }
        match self.glance_hit() {
            Some((path, line)) => self.glance_at(&path, line),
            None => _ = self.glance_close(),
        }
    }

    // ---------------------------------------------------------------- in the stack

    /// The same in the fan or the grid, for the file the arrows or the pointer are on. `toggle`: Space was pressed; otherwise the
    /// card only follows.
    pub(super) fn glance_piled(&mut self, toggle: bool) {
        if toggle && self.glance_close() || !toggle && self.glance.path.is_empty() {
            return;
        }
        let items = stack::items(self.dock.ends.listing.as_ref());
        let file = self.dock.ends.sel.and_then(|k| items.get(k)).and_then(|i| match i {
            stack::Item::File(f) => Some(f.path.clone()),
            _ => None,
        });
        let line = file.as_ref().and_then(|p| self.spots.iter().rev().find(|s| s.0 == Id::Piled(p.clone())).map(|s| s.1));
        match (file, line) {
            (Some(path), Some(line)) => self.glance_at(&path, line),
            _ => _ = self.glance_close(),
        }
    }
}
