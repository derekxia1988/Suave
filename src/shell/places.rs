//! Where everything stands: at which side the bar and the dock are, the boxes of what grows out of them, and the way from one side to
//! another. Views draw in these boxes and clicks are taken there. What is in a panel is upright wherever it is; only its place moves.
use super::style::{self, Form};
use super::*;
use crate::base::side::{Screen as Size, Side};

/// The box, stretched to the far end of the side it hangs on: what is flush in that corner takes clicks right into it.
fn to_far_end(side: Side, (w, h): Size, r: Rect) -> Rect {
    if side.upright() {
        Rect { h: h - r.y, ..r }
    } else {
        Rect { w: w - r.x, ..r }
    }
}
fn meet(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

impl Shell {
    pub fn screen(&self) -> Size {
        (self.g.w, self.g.h)
    }
    /// How far the bar takes the screen from its edge: its height, or its width where it stands upright, with the air under
    /// it where it floats.
    pub fn bar(&self) -> f32 {
        self.lift() + self.prefs.bar_height
    }
    /// Does the dock stand at the bar's side? Then it floats on the bar, further in than what it would stand on elsewhere.
    pub fn stacked(&self) -> bool {
        self.dock_at == self.bar_at
    }
    /// Where the bar and the dock are meant to be.
    pub fn wanted_sides(&self) -> (Side, Side) {
        let bar = self.prefs.bar_side.side();
        (bar, self.prefs.dock_side.side(bar))
    }
    /// What a side keeps clear once everything is where it belongs: the bar's room, or the frame or the air around the pieces.
    pub fn thick(&self, side: Side) -> f32 {
        if side == self.bar_at {
            self.bar()
        } else {
            self.frame_goal()
        }
    }
    /// The middle of what is left of a side between the two at its ends, and how long that is.
    pub fn opening_of(&self, side: Side) -> (f32, f32) {
        let (first, last) = side.ends();
        let (from, to) = (self.thick(first), side.length(self.screen()) - self.thick(last));
        ((from + to) / 2.0, to - from)
    }
    /// The volume comes in at the right, unless the bar or the dock has that side.
    pub fn level_side(&self) -> Side {
        let side = if self.bar_at == Side::Right || self.dock_at == Side::Right { Side::Left } else { Side::Right };
        // A floating dock is not part of the frame and cannot carry it; then it stands on the bar.
        if side == self.dock_at && self.style.dock == Form::Floating && !self.style.bar.floats() {
            self.bar_at
        } else {
            side
        }
    }

    // ---------------------------------------------------------------- the boxes

    /// A box of this size out of the middle of the bar, where what hangs from the pill comes to stand.
    pub fn pill_box_of(&self, w: f32, h: f32) -> Rect {
        let (bar, screen) = (self.bar_at, self.screen());
        let (long, deep) = bar.turn(w, h);
        let mut start = bar.length(screen) / 2.0 - long / 2.0;
        if bar.upright() {
            // Whole units, and all of it on the screen.
            let frame = self.prefs.frame;
            start = start.clamp(frame, (screen.1 - frame - long).max(frame)).round();
        }
        bar.rect(screen, start, long, self.bar(), deep)
    }
    /// The song and the switcher come down over the bar itself. An upright bar is too narrow for that, so they stand beside it.
    pub fn over_bar_box(&self, w: f32, h: f32) -> Rect {
        if self.bar_at.upright() {
            self.pill_box_of(w, h)
        } else {
            self.bar_at.rect(self.screen(), self.g.w / 2.0 - w / 2.0, w, self.lift(), h)
        }
    }
    /// How long the bar swells for such a box, and how deep.
    pub fn over_bar_size(&self, w: f32, h: f32) -> (f32, f32) {
        if self.bar_at.upright() {
            (h, w)
        } else {
            (w, h - self.prefs.bar_height)
        }
    }
    /// A box of this size at the far end of the bar: quick settings and notifications, at the right or at the lower end.
    pub fn end_box(&self, w: f32, h: f32) -> Rect {
        let (bar, screen) = (self.bar_at, self.screen());
        let (long, deep) = bar.turn(w, h);
        bar.rect(screen, bar.length(screen) - self.side.x - long, long, self.bar(), deep)
    }
    /// A box of this size out of the dock, where the search stands.
    pub fn dock_box_of(&self, w: f32, h: f32) -> Rect {
        let (dock, screen) = (self.dock_at, self.screen());
        let (long, deep) = dock.turn(w, h);
        let mut start = self.dock_mid() - long / 2.0;
        // All of it on the screen, also where the dock stands near one end of its side.
        let (first, last) = dock.ends();
        let air = if self.style.dock == Form::Floating { self.prefs.dock_gap } else { 0.0 };
        let (low, high) = (self.thick(first) + air, dock.length(screen) - self.thick(last) - air - long);
        start = start.clamp(low, high.max(low));
        if dock.upright() {
            start = start.round();
        }
        dock.rect(screen, start, long, self.dock_lift(), deep)
    }
    /// Where a panel comes to stand.
    pub fn panel_box(&self, p: Panel) -> Option<Rect> {
        Some(match p {
            Panel::Home => {
                let (w, h) = self.home_size();
                self.pill_box_of(w, h)
            }
            Panel::Quick => self.end_box(self.hung(self.page.wide()), self.quick_h()),
            Panel::Start => self.dock_box_of(self.start_wide(), self.start_h()),
            Panel::Sheet => self.pill_box_of(self.sheet_w(), self.sheet_h()),
            Panel::Session => self.pill_box_of(self.session_w(), self.session_h()),
            Panel::Menu => return None,
            Panel::Bar => self.barmenu_goal(),
        })
    }
    /// What hangs from the middle of the bar as it is now, `long` along it, with `into` of the bar.
    pub fn hanging(&self, long: f32, into: f32) -> Rect {
        let (bar, screen) = (self.bar_at, self.screen());
        let gone = self.gone_with(1);
        bar.rect(screen, bar.length(screen) / 2.0 - long / 2.0, long, self.bar() - into, into + self.pill_d.x).moved(gone.0, gone.1)
    }
    /// The pill as it is now, from the edge of the screen.
    pub fn pill_box(&self) -> Rect {
        self.hanging(self.pill_w.x, self.bar())
    }
    /// Where the dock takes its room, from its side of the screen; from its own outer face where the bar is between the two.
    fn dock_span(&self) -> Rect {
        let (mid, long) = self.dock_body();
        let long = long.max(200.0);
        let from = if self.stacked() { self.dock_lift_goal() } else { 0.0 };
        self.dock_at.rect(self.screen(), mid - long / 2.0, long, from, self.dock_lift_goal() + self.dock_h() - from)
    }
    /// Is a panel where the dock stands? Then the dock makes way. The sheet wants some air besides.
    pub(super) fn dock_crowded(&self) -> bool {
        let dock = self.dock_span();
        let choosing = self.whole.seen().map(|s| self.over_bar_box(self.switch_w(s.all.len()).0, self.switch_h()));
        // On the bar's side, whatever comes out of the bar comes out towards the dock.
        if self.stacked() {
            let quiet = self.open.is_none() && choosing.is_none();
            let out = [
                self.open.filter(|p| *p != Panel::Start).and_then(|p| self.panel_box(p)),
                choosing,
                (quiet && self.song_in.goal > 0.0).then(|| self.over_bar_box(SONG.0, SONG.1)),
                (self.news_in.goal > 0.0).then(|| self.end_box(self.hung(NEWS.0), NEWS.1)),
            ];
            return out.into_iter().flatten().any(|b| meet(b, dock.inset(-8.0, -8.0)));
        }
        match self.open {
            Some(Panel::Sheet) => self.panel_box(Panel::Sheet).is_some_and(|b| meet(b, dock.inset(-8.0, -8.0))),
            Some(p @ (Panel::Home | Panel::Quick | Panel::Session)) => self.panel_box(p).is_some_and(|b| meet(b, dock)),
            _ => choosing.is_some_and(|b| meet(b, dock)),
        }
    }
    /// Would a window lie over the dock?
    pub(super) fn covered(&self) -> bool {
        let (k, r) = (self.monitor.scale, self.dock_span());
        let (x, y) = (self.stage.0 as f32, self.stage.1 as f32);
        let r = ((x + r.x * k) as i32, (y + r.y * k) as i32, (x + r.right() * k) as i32, (y + r.bottom() * k) as i32);
        self.wins.iter().any(|w| !w.minimised && w.screen == self.monitor.id && window::covers(w.id, &self.monitor, r))
    }
    /// Where clicks are taken: the bar, and whatever has come out.
    pub(super) fn clickable(&self) -> Vec<Rect> {
        let (bar, dock, screen) = (self.bar_at, self.dock_at, self.screen());
        // The bar, from the edge to its inner face; beside a floating piece clicks go to what is behind.
        let mut v: Vec<Rect> = match self.style.bar {
            BarShape::Floating => vec![bar.rect(screen, self.side.x, bar.length(screen) - 2.0 * self.side.x, 0.0, self.bar())],
            BarShape::Islands => {
                let all = self.pieces_goal().into_iter().zip(&self.style.there);
                all.filter(|((a, b), s)| b > a && s.goal > 0.0).map(|((a, b), _)| bar.rect(screen, a, b - a, 0.0, self.bar())).collect()
            }
            _ => vec![bar.rect(screen, 0.0, bar.length(screen), 0.0, self.bar())],
        };
        match self.open {
            Some(p @ (Panel::Home | Panel::Sheet | Panel::Session | Panel::Bar)) => v.extend(self.panel_box(p).map(|b| bar.to_edge(screen, b))),
            Some(Panel::Start) => v.extend(self.panel_box(Panel::Start).map(|b| self.search_reach(b))),
            _ => {}
        }
        if self.song_in.goal > 0.0 {
            v.push(bar.to_edge(screen, self.over_bar_box(SONG.0, SONG.1)));
        }
        if self.open != Some(Panel::Start) {
            // Icons grow out of the dock; a thin line along the edge calls it back, or along the inner face of the bar.
            let face = if self.stacked() { self.bar() } else { 0.0 };
            let from = (face - 2.0).max(0.0);
            let deep = if self.dock_d.goal > 0.0 { self.dock_h() + self.dock_lift() + if self.near { 24.0 } else { 0.0 } } else { face + 2.0 };
            let (mid, long) = self.dock_body();
            let long = long.max(200.0) + if self.near { 90.0 } else { 0.0 };
            v.push(dock.rect(screen, mid - long / 2.0, long, from, deep - from));
        }
        let end = |w, h| to_far_end(bar, screen, bar.to_edge(screen, self.end_box(w, h)));
        if self.news_in.goal > 0.0 {
            v.push(end(self.hung(NEWS.0), NEWS.1));
        }
        if let Some(s) = self.whole.seen() {
            v.push(bar.to_edge(screen, self.over_bar_box(self.switch_w(s.all.len()).0, self.switch_h())));
        }
        if self.open == Some(Panel::Quick) {
            v.push(end(self.hung(self.page.wide()), self.quick_h()));
        }
        if self.dock.up {
            // From the face of the dock to a little beyond what has come out.
            let b = self.bud_goal();
            let (along, out) = dock.of(screen, b.middle());
            let (long, deep) = dock.turn(b.w, b.h);
            let from = self.dock_lift() + self.dock_h() - 8.0;
            if long > 0.0 {
                v.push(dock.rect(screen, along - long / 2.0, long, from, out + deep / 2.0 + 4.0 - from));
            }
            v.extend(self.fan_hits());
        }
        if !self.glance.path.is_empty() {
            v.push(self.glance.there());
        }
        if self.over_up() {
            // Every click is for it, also beside the miniatures.
            v.push(Rect { x: 0.0, y: 0.0, w: screen.0, h: screen.1 });
        }
        v
    }
    /// The search, stretched to the edge it comes from. Not across the bar, where that is between the two.
    fn search_reach(&self, b: Rect) -> Rect {
        if self.stacked() {
            self.dock_at.toward(b, self.prefs.dock_gap)
        } else {
            self.dock_at.to_edge(self.screen(), b)
        }
    }
    /// Is the pointer on one of our panels, even if on nothing in particular?
    pub(super) fn inside(&self) -> bool {
        let Some((x, y)) = self.mouse else { return false };
        let (bar, screen) = (self.bar_at, self.screen());
        let Some(p) = self.open else { return false };
        let Some(b) = self.panel_box(p) else { return self.on_bud() };
        let b = match p {
            Panel::Start => self.search_reach(b),
            Panel::Quick => to_far_end(bar, screen, b),
            _ => bar.to_edge(screen, b),
        };
        b.has(x, y)
    }

    // ---------------------------------------------------------------- from one side to another

    /// Room for the bar at its side, asked for anew: the newest wish counts, so windows move once.
    pub(super) fn take_edge(&mut self) {
        self.kept = style::kept(&self.prefs);
        if self.room {
            let (x, y, w, h) = self.stage;
            let part = Screen { x, y, w, h, ..self.monitor.clone() };
            // As it is going to be: a gap that is still on its way would move windows twice.
            let px = (self.room_goal() * self.monitor.scale) as i32;
            self.strips = [(self.bar_at, px), self.strips[0]];
            self.edge = Some(edge::Edge::take(&part, px, self.bar_at, edge::Of::Bar));
            let px = (self.kept.1 * self.monitor.scale) as i32;
            self.strips_dock = [(self.dock_at, px), self.strips_dock[0]];
            self.edge_dock = (px > 0).then(|| edge::Edge::take(&part, px, self.dock_at, edge::Of::Dock));
        }
    }
    /// Is that what is left of the screen beside strips of ours, those there are now or those before them?
    pub(crate) fn ours(&self, area: (i32, i32, i32, i32)) -> bool {
        let one = |s: &[(Side, i32); 2]| [None, Some(s[0]), Some(s[1])];
        one(&self.strips).into_iter().any(|bar| one(&self.strips_dock).into_iter().any(|dock| [bar, dock].into_iter().flatten().fold(self.stage, super::without) == area))
    }
    /// The sides, the shape or the height were chosen anew.
    pub(crate) fn moved_bar(&mut self, was: &Prefs) {
        let moved = (self.prefs.bar_side, self.prefs.dock_side) != (was.bar_side, was.dock_side) && self.wanted_sides().0 != self.bar_at;
        if moved || self.prefs.bar_shape != was.bar_shape && self.has_to_leave() {
            // What hangs from the bar goes back into it, and comes out again where the bar comes out.
            if self.open == Some(Panel::Quick) {
                self.reopen = Some(self.page);
            }
            self.turn(None, false);
            self.bud_close();
            self.barmenu_drop();
            self.level_until = None;
            self.level_d.go(0.0);
        }
        let floated = self.prefs.bar_shape.floats() && self.prefs.frame != was.frame;
        if self.prefs.bar_height != was.bar_height || floated {
            // Windows are moved once the hand has let go.
            self.retake = true;
        }
    }
    /// Every picture until the bar and the dock are where they belong, in the shape that was chosen: what cannot flow there
    /// goes in at one place, and only then comes out at the other.
    pub(super) fn move_over(&mut self) {
        let (bar, dock) = self.wanted_sides();
        let (shape, form) = self.wanted_forms();
        // A frame and a straight bar are one and the same at the moment they are exchanged.
        if shape != self.style.bar && !self.has_to_leave() {
            self.style.bar = shape;
            self.settle();
        }
        if bar == self.bar_at && dock == self.dock_at && shape == self.style.bar && form == self.style.dock {
            if self.rise.x > 0.9 {
                if let Some(page) = self.reopen.take().filter(|_| self.open.is_none()) {
                    self.quick(page);
                }
            }
            return;
        }
        let mut arrived = false;
        // What is one with the frame leaves only once the frame has gone with it, if it is to float.
        let gone = self.rise.x < 0.01 && (self.style.bar.floats() || !shape.floats() || self.style.framed.x < 0.01 && self.side.x < 0.5);
        // A dock that stands on the bar, or whose side the bar is coming to, is away first: it would jump with it.
        let clear = self.dock_d.x < 1.0 || !(self.stacked() || bar == self.dock_at);
        if (bar != self.bar_at || shape != self.style.bar) && gone && clear {
            self.bar_at = bar;
            if shape != self.style.bar {
                self.style.bar = shape;
                // Nothing of a frame is seen here: it is where it was, or comes in from nothing.
                self.side.set(if shape.floats() { self.prefs.frame } else { 0.0 });
                self.style.framed.set(0.0);
                self.style.first.set(0.0);
                self.style.there.iter_mut().for_each(|s| s.set(1.0));
            }
            arrived = true;
        }
        if (dock != self.dock_at || form != self.style.dock) && bar == self.bar_at && self.dock_d.x < 1.0 {
            self.dock_at = dock;
            self.style.dock = form;
            self.style.shift.set(0.0);
            self.dock_d.set(0.0);
            self.bud_drop();
            arrived = true;
        }
        if !arrived {
            return;
        }
        // Nothing of it is at the old place any more.
        for d in [&mut self.pill_d, &mut self.quick_d, &mut self.start_d, &mut self.level_d] {
            d.set(0.0);
        }
        self.mark = None;
        self.whole.room = None;
        self.choose_glass();
        self.tune = Default::default();
        self.settle();
        for w in [&mut self.pill_w, &mut self.quick_w, &mut self.start_w] {
            w.set(w.goal);
        }
        self.dock_w = self.dock_room();
        self.take_edge();
        self.touch();
    }
}
