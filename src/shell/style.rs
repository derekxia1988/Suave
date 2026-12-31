//! The shapes the bar and the dock can have, and the way from one to another. The bar is one with a frame around the screen, a
//! plain strip, a piece by itself or three pieces; the dock swells out of its side, is a strip along it, or floats. Where all of
//! that stands is here, and what of it goes into the outline.
use super::*;
use crate::base::side::Side;
use crate::liquid::{Around, Bar, Piece, Shape, Tray, WAVES};
use crate::motion::{lerp, smooth};
use crate::prefs::{DockShape, DockSpot, DOCK_AIR, DOCK_ROUND};

/// How the dock is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Attached,
    Straight,
    Floating,
}
/// What the settings make of the two, together: "as the bar" floats where the bar does.
pub fn form_of(dock: DockShape, bar: BarShape) -> Form {
    match dock {
        DockShape::Bar if bar.floats() => Form::Floating,
        DockShape::Bar | DockShape::Attached => Form::Attached,
        DockShape::Straight => Form::Straight,
        DockShape::Floating => Form::Floating,
    }
}
/// The same with the sides counted in: on the bar's side the dock has no edge of its own to grow out of or to lie along, so it
/// floats on the bar, whatever its shape.
pub fn dock_form(prefs: &Prefs) -> Form {
    let bar = prefs.bar_side.side();
    if prefs.dock_side.side(bar) == bar {
        Form::Floating
    } else {
        form_of(prefs.dock_shape, prefs.bar_shape)
    }
}
/// How deep a dock with icons of this size is.
pub(super) fn deep_with(prefs: &Prefs, icon: f32) -> f32 {
    icon + 22.0 + 2.0 * (prefs.dock_air - DOCK_AIR.1)
}
/// What a dock that is always there on the bar's side takes beyond the bar: itself, its gap to the bar, and as much between
/// it and a window. It is counted with the icons as they were chosen, not as they are: they shrink in a full dock, and
/// windows are not to move as apps come and go.
pub fn keeps(prefs: &Prefs) -> f32 {
    let bar = prefs.bar_side.side();
    if prefs.dock == Dock::Always && prefs.dock_room && prefs.dock_side.side(bar) == bar {
        deep_with(prefs, prefs.icons) + 2.0 * prefs.dock_gap
    } else {
        0.0
    }
}
/// What a dock that is always there takes of a side of its own: itself, and the air that is around it.
pub fn aside(prefs: &Prefs) -> f32 {
    let bar = prefs.bar_side.side();
    if prefs.dock != Dock::Always || !prefs.dock_room || prefs.dock_side.side(bar) == bar {
        return 0.0;
    }
    let air = match dock_form(prefs) {
        // While there is a frame it floats that much further in.
        Form::Floating => prefs.dock_gap + prefs.dock_gap.max(if prefs.bar_shape == BarShape::Frame { prefs.frame } else { 0.0 }),
        // Out of the frame, which goes where a window fills the screen: then as much air is left as it was thick.
        _ if prefs.bar_shape == BarShape::Straight => 0.0,
        _ => prefs.frame,
    };
    deep_with(prefs, prefs.icons) + air
}
/// Both: on the bar's side, and on its own.
pub fn kept(prefs: &Prefs) -> (f32, f32) {
    (keeps(prefs), aside(prefs))
}
/// What windows leave the bar's side: the bar's height, the air under it where it floats, and as much above, so that a window
/// that fills the screen does not touch what floats. A dock that is kept clear there takes the place of that air.
pub fn room(prefs: &Prefs, bar: BarShape) -> f32 {
    let air = if bar.floats() { prefs.frame } else { 0.0 };
    air + prefs.bar_height + air.max(keeps(prefs))
}

/// The least that is left of the last piece beside a panel.
const STEP: f32 = 70.0;
/// From the middle piece's words to its ends, the air between pieces, and how far one goes past the edge to be gone.
const PAD: f32 = 10.0;
/// What the middle needs beside its words: its own ends, and the air to the next piece.
pub const MIDDLE_AIR: f32 = PAD + APART + 6.0;
const APART: f32 = 8.0;
const PAST: f32 = 8.0;
/// From the end of a swelling dock to the corner: room for its foot.
const FOOT: f32 = 30.0;
/// What the music needs at each side of the pill: its bars, or all the crests of its waves.
const BARS: f32 = ear::BANDS as f32 * 6.0 + 18.0;
const WAVE: f32 = 402.0;

/// What is drawn now, and what glides while one turns into another. The chosen shapes are in the settings.
pub struct Style {
    pub bar: BarShape,
    pub dock: Form,
    /// How much the opening has the round corners of a frame.
    pub framed: Spring,
    /// The three pieces: whether each is there or has made way, how long the first and the last are, and how long what stands in the last is to
    /// be. What hangs from the last one may be longer than that, and then all of it is as long.
    pub there: [Spring; 3],
    pub first: Spring,
    pub last: Spring,
    pub status: f32,
    /// The icons of the dock on their way to another place, and its piece on the way to the whole side.
    pub shift: Spring,
    pub long: Spring,
}
/// How round the corners of a floating bar are at the edge of the screen, before `round` is counted in. Never rounder than half the bar is
/// high, however round all else is: a circle at its end has the same air all around it then.
pub fn near_round(high: f32, round: f32) -> f32 {
    18.0_f32.min(high / 2.0 / round.max(0.01))
}
impl Style {
    pub fn new(prefs: &Prefs) -> Style {
        let bar = prefs.bar_shape;
        let unit = |x| Spring::unit(x, speed::SHAPE);
        Style {
            bar,
            dock: dock_form(prefs),
            framed: unit((bar == BarShape::Frame) as u8 as f32),
            there: [unit(1.0); 3],
            first: Spring::px(0.0, speed::SHAPE),
            last: Spring::px(0.0, speed::SHAPE),
            status: 0.0,
            shift: Spring::px(0.0, speed::SHAPE),
            long: unit(prefs.dock_long as u8 as f32),
        }
    }
    pub fn springs(&self) -> [&Spring; 8] {
        let [a, b, c] = &self.there;
        [&self.framed, a, b, c, &self.first, &self.last, &self.shift, &self.long]
    }
    pub fn springs_mut(&mut self) -> [&mut Spring; 8] {
        let [a, b, c] = &mut self.there;
        [&mut self.framed, a, b, c, &mut self.first, &mut self.last, &mut self.shift, &mut self.long]
    }
}

impl Shell {
    // ---------------------------------------------------------------- the bar

    /// The shapes that are meant to be drawn.
    pub fn wanted_forms(&self) -> (BarShape, Form) {
        (self.prefs.bar_shape, dock_form(&self.prefs))
    }
    /// The air between the edge of the screen and a floating bar.
    pub fn lift(&self) -> f32 {
        if self.style.bar.floats() {
            self.side.x
        } else {
            0.0
        }
    }
    /// The room windows leave the bar: its height, with the air under it where it floats.
    pub fn bar_goal(&self) -> f32 {
        let air = if self.style.bar.floats() { self.prefs.frame } else { 0.0 };
        air + self.prefs.bar_height
    }
    /// And all of that is asked of Windows.
    pub fn room_goal(&self) -> f32 {
        room(&self.prefs, self.style.bar)
    }
    /// How thick the frame is at this side of the screen, as far as there is one.
    pub fn edge_of(&self, side: Side) -> f32 {
        if self.style.bar.floats() {
            0.0
        } else if side == self.bar_at {
            self.bar()
        } else {
            self.side.x
        }
    }
    /// The frame's width once everything has come to stand; with floating pieces, the air around them.
    pub fn frame_goal(&self) -> f32 {
        if self.style.bar == BarShape::Straight {
            0.0
        } else {
            self.prefs.frame
        }
    }
    /// How far the side spring is meant to go.
    pub(super) fn side_goal(&self, maximised: bool) -> f32 {
        let leaving = !self.style.bar.floats() && self.prefs.bar_shape.floats();
        match self.style.bar {
            _ if leaving => 0.0,
            BarShape::Frame if self.over_up() || maximised => 0.0,
            _ => self.frame_goal(),
        }
    }
    /// Does the bar have to go out to become what is wanted? A frame and a straight bar flow into each other.
    pub(crate) fn has_to_leave(&self) -> bool {
        let to = self.prefs.bar_shape;
        to != self.style.bar && (to.floats() || self.style.bar.floats())
    }

    // ---------------------------------------------------------------- three pieces

    /// How long the middle piece is with nothing on it: the pill, and the music while it plays.
    pub(super) fn middle_long(&self) -> f32 {
        let own = self.island_w + 2.0 * PAD;
        let want = match self.prefs.music {
            _ if self.music_in.goal == 0.0 => 0.0,
            Music::Liquid => WAVE,
            Music::Off => 0.0,
            // All that is drawn beside the pill is as long as the bars were; the light around it needs as much.
            _ => BARS,
        };
        // Never so long that it reaches the others.
        let c = self.bar_at.length(self.screen()) / 2.0;
        let gap = self.side.goal;
        let room = (c - gap - self.style.first.goal).min(c - gap - self.style.status) - own / 2.0 - APART;
        let there = want.min(room);
        own + if there < crate::base::music::LEAST + 8.0 { 0.0 } else { 2.0 * there }
    }
    /// Would what is so large and hangs over the middle of the bar reach a notification at its end?
    pub(super) fn meets_news(&self, w: f32, h: f32) -> bool {
        let (bar, len) = (self.bar_at, self.bar_at.length(self.screen()));
        let mut far = bar.turn(self.hung(NEWS.0), NEWS.1).0;
        if self.style.bar == BarShape::Islands {
            far = far.max(self.style.status);
        }
        len / 2.0 + self.over_bar_size(w, h).0 / 2.0 > len - self.side.goal - far - APART
    }
    /// Which of the three have to make way for what hangs on another one. Said when a panel is sent somewhere.
    pub(super) fn make_way(&mut self) {
        let (len, gap) = (self.bar_at.length(self.screen()), self.side.goal);
        let c = len / 2.0;
        let middle = (c - self.pill_w.goal / 2.0, c + self.pill_w.goal / 2.0);
        let far = len - gap - self.quick_w.goal.max(self.last_goal());
        let first = gap + self.style.first.goal;
        let (from_middle, from_far) = (self.pill_d.goal > 1.0, self.quick_d.goal > 1.0);
        let there =
            [!(from_middle && middle.0 < first + APART || from_far && far < first + APART), !(from_far && far < middle.1 + APART), !(from_middle && middle.1 > far - APART)];
        let apart = self.style.bar == BarShape::Islands;
        for (s, there) in self.style.there.iter_mut().zip(there) {
            s.go((there || !apart) as u8 as f32);
        }
    }
    /// How far a piece is from its place, towards its edge: nothing or less. `flow`: how far the whole bar has come.
    pub fn piece_up(&self, piece: usize, flow: f32) -> f32 {
        let there = if self.style.bar == BarShape::Islands { smooth(self.style.there[piece].x) } else { 1.0 };
        (flow * there - 1.0) * (self.bar() + if self.style.bar.floats() { PAST } else { 0.0 })
    }
    /// The same as a way on the screen, for what hangs from the piece.
    pub(crate) fn gone_with(&self, piece: usize) -> (f32, f32) {
        let up = self.piece_up(piece, 1.0);
        match self.bar_at {
            Side::Top => (0.0, up),
            Side::Bottom => (0.0, -up),
            Side::Left => (up, 0.0),
            Side::Right => (-up, 0.0),
        }
    }
    /// The same for the music, which rides on the middle one also while nothing else moves: that one may have made way for a panel.
    pub fn music_up(&self) -> f32 {
        self.piece_up(1, smooth(self.bar_in.x))
    }
    /// Is this piece where it belongs? One that has made way for a panel has no body to paint a part of it on.
    pub fn stands(&self, piece: usize) -> bool {
        self.style.there[piece].x == 1.0
    }
    /// How much of the middle piece is there.
    pub fn middle_there(&self) -> f32 {
        if self.style.bar == BarShape::Islands {
            smooth(self.style.there[1].x)
        } else {
            1.0
        }
    }
    /// What stands in the last piece keeps its body, whatever hangs from it.
    pub(crate) fn last_now(&self) -> f32 {
        if self.style.bar == BarShape::Islands {
            self.style.last.x
        } else {
            0.0
        }
    }
    fn last_goal(&self) -> f32 {
        if self.style.bar == BarShape::Islands {
            self.style.last.goal
        } else {
            0.0
        }
    }
    /// How far along the bar something reaches that hangs from the far end. Where the bar stands upright its height is what it is, and only
    /// the liquid behind it goes a little further.
    pub(super) fn hung_along(&self, long: f32) -> f32 {
        let more = self.style.status - long;
        if self.style.bar == BarShape::Islands && (0.0..=STEP).contains(&more) {
            self.style.status
        } else {
            long
        }
    }
    /// How wide something is that hangs from the far end. A little narrower than the piece, it would leave a step there, so then it is as wide.
    pub fn hung(&self, w: f32) -> f32 {
        let more = self.style.status - w;
        if self.style.bar == BarShape::Islands && !self.bar_at.upright() && (0.0..=STEP).contains(&more) {
            self.style.status
        } else {
            w
        }
    }
    /// From where to where along the bar the three pieces reach, as they are now.
    pub fn pieces_along(&self) -> [(f32, f32); 3] {
        self.pieces_of(self.style.first.x, self.pill_w.x, self.quick_w.x.max(self.last_now()))
    }
    /// And where they are going.
    pub(crate) fn pieces_goal(&self) -> [(f32, f32); 3] {
        self.pieces_of(self.style.first.goal, self.pill_w.goal, self.quick_w.goal.max(self.last_goal()))
    }
    fn pieces_of(&self, first: f32, middle: f32, far: f32) -> [(f32, f32); 3] {
        let (len, gap) = (self.bar_at.length(self.screen()), self.side.goal);
        let c = len / 2.0;
        [(gap, gap + first), (c - middle / 2.0, c + middle / 2.0), (len - gap - far, len - gap)]
    }

    // ---------------------------------------------------------------- the dock

    /// Between two icons of the dock.
    pub fn dock_space(&self) -> f32 {
        // Where it is so full that the icons get small, they also move closer together.
        self.prefs.dock_space.min((self.dock_share() / 4.0).max(1.0))
    }
    /// The air around the icons beyond what the dock was made with.
    pub fn dock_air(&self) -> f32 {
        self.prefs.dock_air - DOCK_AIR.1
    }
    /// How deep the dock itself is: also while the search is out of it, so that it does not sink away underneath.
    fn dock_depth(&self) -> f32 {
        let (sd, dd) = (self.start_d.x, self.dock_d.x);
        match self.style.dock {
            Form::Attached => dd,
            _ => dd.max(self.dock_h() * (sd / 20.0).min(1.0)),
        }
    }
    /// How far in the bar reaches as it is now: less than its height while it comes in or goes out, and while it sinks to go to
    /// another side or to change its shape.
    fn bar_now(&self) -> f32 {
        let (flow, rise) = (smooth(self.bar_in.x), smooth(self.rise.x));
        if self.style.bar.floats() {
            (self.bar() - (1.0 - flow * rise) * (self.bar() + PAST)).max(0.0)
        } else {
            lerp(self.side.x, self.bar(), rise) * flow
        }
    }
    /// What the dock stands on: the frame at its side, or the bar where that is its side too. It rides on the bar while that
    /// moves, so that it is never left in the air.
    fn under_dock(&self) -> f32 {
        if self.stacked() {
            self.bar_now()
        } else {
            self.edge_of(self.dock_at)
        }
    }
    /// The air between the edge of the screen and a dock that has come out, or the frame it comes out of. A floating one
    /// floats its gap above that, or above the bar.
    pub fn dock_lift(&self) -> f32 {
        match self.style.dock {
            Form::Floating => self.under_dock() + self.prefs.dock_gap,
            _ => self.under_dock(),
        }
    }
    /// The same once everything has come to stand.
    pub fn dock_lift_goal(&self) -> f32 {
        let edge = if self.stacked() {
            self.bar_goal()
        } else if self.style.bar.floats() {
            0.0
        } else {
            self.thick(self.dock_at)
        };
        match self.style.dock {
            Form::Floating => edge + self.prefs.dock_gap,
            _ => edge,
        }
    }
    /// How much of a floating dock has come out.
    fn dock_grown(&self) -> f32 {
        (self.dock_depth() / self.dock_h()).min(1.0)
    }
    /// The outer face of a dock on the bar's side. There is no edge to slide in from: it leaves the face of the bar as it grows.
    fn dock_off_bar(&self) -> f32 {
        self.under_dock() + self.prefs.dock_gap * self.dock_grown()
    }
    /// How far out from its side the outer face of the dock is now. It slides in from behind the edge. On the bar's side this is
    /// where its icons are measured from: they keep to the middle of the piece while that is still thin.
    pub fn dock_off(&self) -> f32 {
        let (h, lift) = (self.dock_h(), self.dock_lift());
        match self.style.dock {
            Form::Floating if self.stacked() => self.dock_off_bar() - h * (1.0 - self.dock_grown()) / 2.0,
            Form::Floating => lift - (1.0 - self.dock_grown()) * (lift + h),
            _ => lift - (h - self.dock_d.x),
        }
    }
    /// The inner face of the dock, out from its side.
    pub fn dock_face(&self) -> f32 {
        match self.style.dock {
            Form::Floating if self.stacked() => self.dock_off_bar() + self.dock_h() * self.dock_grown(),
            Form::Floating => self.dock_off() + self.dock_h(),
            _ => self.dock_lift() + self.dock_d.x,
        }
    }
    /// What of its side the dock can use.
    fn dock_range(&self) -> (f32, f32) {
        let (first, last) = self.dock_at.ends();
        (self.thick(first), self.dock_at.length(self.screen()) - self.thick(last))
    }
    /// The middle of the icons once they have come to stand.
    pub fn dock_mid_goal(&self) -> f32 {
        let (lo, hi) = self.dock_range();
        let margin = match self.style.dock {
            Form::Floating => self.prefs.dock_gap.max(4.0),
            Form::Attached => FOOT,
            Form::Straight => 6.0,
        };
        let half = margin + self.dock_w / 2.0;
        match self.prefs.dock_spot {
            DockSpot::Start => (lo + half).round(),
            DockSpot::Middle => (lo + hi) / 2.0,
            DockSpot::End => (hi - half).round(),
        }
    }
    /// The middle of the icons of the dock, along its side.
    pub fn dock_mid(&self) -> f32 {
        self.dock_mid_goal() + self.style.shift.x
    }
    /// The middle of what is seen of the dock, and how long that is, along its side.
    pub fn dock_body(&self) -> (f32, f32) {
        let (mid, long) = (self.dock_mid(), self.dock_w);
        match self.style.dock {
            Form::Attached => (mid, long),
            Form::Straight => {
                let len = self.dock_at.length(self.screen());
                (len / 2.0, len)
            }
            Form::Floating => {
                let (lo, hi) = self.dock_range();
                let k = self.style.long.x;
                (lerp(mid, (lo + hi) / 2.0, k), lerp(long, hi - lo - 2.0 * self.prefs.dock_gap, k))
            }
        }
    }
    /// The floating dock's corners, from nearly square to a full pill.
    pub fn dock_round(&self) -> f32 {
        lerp(3.0, self.dock_h() / 2.0 / 1.28, self.prefs.dock_round)
    }
    /// A dock that is clear is seen through, and then it lies on glass.
    pub fn clear_dock(&self) -> bool {
        self.style.dock == Form::Floating && self.prefs.dock_body < 1.0
    }

    // ---------------------------------------------------------------- the outline

    /// What the shell is made of as it is now.
    pub fn around(&self) -> Around {
        let sd = self.start_d.x;
        // The dock turns into the search panel and back, so the two share one shape.
        let share = (sd / 80.0).clamp(0.0, 1.0);
        let body = match self.style.dock {
            Form::Straight => (self.dock_mid(), self.dock_w),
            _ => self.dock_body(),
        };
        let long = lerp(body.1, self.start_w.x, share);
        // Where the search stands beside the middle of the dock, the shape goes there with it.
        let search = self.dock_box_of(self.start_wide(), self.start_h());
        let over = self.dock_at.of(self.screen(), search.middle()).0;
        let mid = if (over - body.0).abs() < 1.0 { body.0 } else { lerp(body.0, over, share) };
        let mut waves = [0.0; WAVES];
        if self.prefs.music == Music::Liquid {
            // They sink as the pill grows.
            let mut calm = (1.0 - self.home_in.x.max(self.sheet.coming.x).max(self.ending.coming.x) * 2.5).max(0.0);
            // And stay short of a dock that stands on the bar.
            if self.stacked() {
                calm *= lerp(1.0, ((self.prefs.dock_gap - 2.0) / (1.2 * 26.0)).clamp(0.0, 1.0), self.dock_grown());
            }
            for (i, w) in waves.iter_mut().enumerate() {
                let far = i as f32 / WAVES as f32;
                let loud = self.levels[i * 4..i * 4 + 4].iter().map(|l| l.x).fold(0.0, f32::max);
                *w = (loud * self.prefs.lively).min(1.2) * 26.0 * (1.0 - far * far) * self.music_in.x * calm;
            }
        }
        let flow = smooth(self.bar_in.x);
        // While it goes to another side the bar sinks into the frame, and comes out of it over there.
        let rise = smooth(self.rise.x);
        let floats = self.style.bar.floats();
        let frame = if floats { 0.0 } else { self.side.x };
        let bar = if rise >= 1.0 { self.bar() } else { lerp(frame, self.bar(), rise) };
        let depth = self.dock_depth();
        let tray = (long, sd.max(depth));
        let mut a = Around {
            w: self.g.w,
            h: self.g.h,
            bar: self.bar_at,
            dock: self.dock_at,
            level: self.level_side(),
            thick: if floats { 0.0 } else { bar * flow },
            frame: frame * flow,
            pill: (self.pill_wide(), self.pill_d.x),
            end: (self.quick_w.x, self.quick_d.x),
            tray,
            mid,
            bud: (self.dock.x.x - self.dock.w.x / 2.0, self.dock.x.x + self.dock.w.x / 2.0, self.dock.h.x),
            out: if floats { 0.0 } else { self.level_d.x },
            menu: (self.menu.x.x - self.menu.w.x / 2.0, self.menu.x.x + self.menu.w.x / 2.0, self.menu.h.x),
            waves,
            round: self.prefs.round,
            square: 1.0 - self.style.framed.x.clamp(0.0, 1.0),
            dock_soft: 0.85 * (self.prefs.dock_round / DOCK_ROUND - 1.0),
            ..Default::default()
        };
        if floats {
            self.float_bar(&mut a, flow * rise);
        }
        match self.style.dock {
            Form::Attached => {}
            Form::Straight => a.apart.dock = Tray::Strip(depth * flow),
            Form::Floating => a.apart.dock = Tray::Piece(self.dock_piece(&a, depth)),
        }
        a
    }
    /// The bar off its edge, and the volume beside it. `flow`: how far in it has come.
    fn float_bar(&self, a: &mut Around, flow: f32) {
        let (bar, screen) = (self.bar_at, self.screen());
        let (len, gap, high) = (bar.length(screen), self.side.x, self.prefs.bar_height);
        let out = gap + self.piece_up(1, flow);
        let round = |deep: f32| lerp(18.0, 30.0, smooth((deep - high) / 60.0));
        let near = near_round(high, self.prefs.round);
        a.apart.sea = self.island_w / 2.0 + 6.0;
        a.apart.bar = if self.style.bar == BarShape::Floating {
            Bar::One(Piece { from: gap, to: len - gap, out, deep: high, round: 18.0, near })
        } else {
            let all = self.pieces_along();
            let deeper = [0.0, self.pill_d.x, self.quick_d.x];
            Bar::Isles(std::array::from_fn(|k| {
                let hangs = k == 2 && crate::liquid::hangs_from(all[k].1 - all[k].0, (self.quick_w.x, self.quick_d.x));
                let deep = high + if hangs { 0.0 } else { deeper[k] };
                Piece { from: all[k].0, to: all[k].1, out: gap + self.piece_up(k, flow), deep, round: round(deep), near }
            }))
        };
        let d = self.level_d.x;
        if d > 0.5 {
            // Beyond whatever else is at that side.
            let side = self.level_side();
            let under = if side == bar {
                self.bar()
            } else if side == self.dock_at && self.dock_d.x > 0.5 {
                self.dock_face()
            } else {
                0.0
            };
            let c = side.length(screen) / 2.0;
            let out = lerp(-LEVEL.0, under + gap, (d / LEVEL.0).min(1.0));
            a.apart.level = Some(Piece { from: c - LEVEL.1 / 2.0, to: c + LEVEL.1 / 2.0, out, deep: LEVEL.0, round: 24.0, ..Default::default() });
        }
    }
    /// The floating dock: a piece that slides in from its edge, becomes the search, and reaches under what comes out of it.
    fn dock_piece(&self, a: &Around, depth: f32) -> Piece {
        let h = self.dock_h();
        if depth <= 0.05 && self.start_d.x <= 0.05 {
            return Piece::default();
        }
        // On the bar's side it is only as thick as has come out, so that nothing of it lies over the bar.
        let (out, thick) = if self.stacked() { (self.dock_off_bar(), a.tray.1) } else { (self.dock_off(), a.tray.1.max(h)) };
        let (long, deep) = (a.tray.0, thick);
        let (mut from, mut to) = (a.mid - long / 2.0, a.mid + long / 2.0);
        // Under what is wider than itself it grows wider, with shoulders that leave room for round corners.
        let reach = smooth(a.bud.2 / 12.0);
        if a.bud.1 - a.bud.0 > 1.0 && reach > 0.0 {
            from = lerp(from, from.min(a.bud.0 - 46.0), reach);
            to = lerp(to, to.max(a.bud.1 + 46.0), reach);
        }
        let round = lerp(self.dock_round(), 26.0, smooth((deep - h) / 80.0));
        Piece { from, to, out, deep, round, ..Default::default() }
    }
    pub fn shape(&self) -> Shape {
        self.around().shape()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::prefs::{DockPlace, Place};
    #[test]
    fn on_the_bars_side_the_dock_floats_whatever_its_shape() {
        for (bar_side, dock_side) in [(Place::Top, DockPlace::Top), (Place::Bottom, DockPlace::Bottom), (Place::Left, DockPlace::Left), (Place::Right, DockPlace::Right)] {
            for bar_shape in BarShape::ALL {
                for dock_shape in DockShape::ALL {
                    let p = Prefs { bar_side, dock_side, bar_shape: *bar_shape, dock_shape: *dock_shape, ..Default::default() };
                    assert_eq!(dock_form(&p), Form::Floating, "{bar_side:?} {bar_shape:?} {dock_shape:?}");
                    // Across from the bar it has its shape.
                    let apart = Prefs { dock_side: DockPlace::Across, ..p };
                    assert_eq!(dock_form(&apart), form_of(*dock_shape, *bar_shape), "{bar_side:?} {bar_shape:?} {dock_shape:?}");
                }
            }
        }
    }
}
