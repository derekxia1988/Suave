//! The one shape everything lives in: the opening of the screen, with whatever grows out of its edges.
//! It is a plain polygon whose corners are softened, inward and outward alike, by no more than their
//! sides allow. That is why a bulge can start from nothing without a seam.
//!
//! Each of the four sides has a thickness and what swells out of it, said as how far along the side and how far out from it, so that
//! the same swelling stands at any side of the screen.
use crate::base::side::Side;

mod pieces;
pub use pieces::{Apart, Bar, Floater, Piece, Tray};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}
pub fn at(x: f32, y: f32, r: f32) -> Corner {
    Corner { x, y, r }
}

/// A straight line to `from`, then a curve by way of `c1` and `c2` to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub from: (f32, f32),
    pub c1: (f32, f32),
    pub c2: (f32, f32),
    pub to: (f32, f32),
    /// The first of a further closed line: the straight line to `from` begins at its own end, not at the one before.
    pub new: bool,
}
/// The closed lines of a list of bends, one after the other.
pub fn figures(line: &[Bend]) -> impl Iterator<Item = &[Bend]> {
    line.chunk_by(|_, b| !b.new)
}

/// The curve starts earlier than a circle would and bends more gently at its ends.
const REACH: f32 = 1.28;
const PULL: f32 = 0.32;

pub fn soften(p: &[Corner]) -> Vec<Bend> {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, c, b) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (la, lb) = ((a.x - c.x).hypot(a.y - c.y), (b.x - c.x).hypot(b.y - c.y));
            let r = (c.r * REACH).min(la / 2.0).min(lb / 2.0);
            let toward = |o: Corner, l: f32, m: f32| if l < 0.01 { (c.x, c.y) } else { (c.x + (o.x - c.x) / l * m, c.y + (o.y - c.y) / l * m) };
            Bend { from: toward(a, la, r), c1: toward(a, la, r * PULL), c2: toward(b, lb, r * PULL), to: toward(b, lb, r), new: false }
        })
        .collect()
}

/// What stands out from one side of the screen into the opening.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swell {
    /// From and to, along the side. `to` may be `END`: it reaches into the far corner and is one with the next side.
    pub from: f32,
    pub to: f32,
    /// How far out from the line of the side. Not there at all when it is nothing.
    pub deep: f32,
    /// How round it is where it leaves the side, and at its far corners.
    pub foot: f32,
    pub top: f32,
    /// What swells out of it in turn: from and to, and how far it stands above.
    pub bud: (f32, f32, f32),
    /// The room before it, if there is little: its side leans no farther.
    pub room: Option<f32>,
}
pub const END: f32 = f32::INFINITY;
impl Swell {
    fn there(&self) -> bool {
        self.deep > LEAST
    }
}

/// One side of the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rim {
    pub thick: f32,
    /// The pill, what hangs at the far end, the dock, and the menu of the bar; the volume takes the second or the third.
    pub swells: [Swell; 4],
    /// The waves of the music: half the width of what they come out from, in the middle, and how deep each swings.
    pub sea: Option<(f32, [f32; WAVES])>,
}

/// The whole frame: how large the screen is, and its four sides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    /// In the order of `Side`.
    pub rims: [Rim; 4],
    /// How round the corners are; 1 as it was made, which is also what nothing means.
    pub round: f32,
    /// How square the corners of the opening are, where there is no frame around it: 0 as the frame has them.
    pub square: f32,
    /// What stands off the edge: pieces of the bar, the dock and the volume.
    pub pieces: [Floater; pieces::MOST],
}

/// One closed line of the shape. Around the opening there is one; a piece that floats on its own would be another, with the body
/// inside it instead of around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub corners: Vec<Corner>,
    pub island: bool,
    /// The piece of the dock, which can have a strength of its own.
    pub own: bool,
}

/// What the shell grows out of its sides, in its own words. All lengths may be zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Around {
    pub w: f32,
    pub h: f32,
    /// Where the bar and the dock stand, and where the volume comes in.
    pub bar: Side,
    pub dock: Side,
    pub level: Side,
    /// The thickness of the bar and of the other three sides.
    pub thick: f32,
    pub frame: f32,
    /// What hangs from the middle of the bar, and from its far end: how long along the bar, and how deep.
    pub pill: (f32, f32),
    pub end: (f32, f32),
    /// The dock: how long, how deep, and where its middle is.
    pub tray: (f32, f32),
    pub mid: f32,
    /// What swells out of the dock: from and to along it, and how far above.
    pub bud: (f32, f32, f32),
    /// How deep the volume is out.
    pub out: f32,
    /// The menu of the bar: from and to along it, and how deep.
    pub menu: (f32, f32, f32),
    /// How deep the free edge of the bar swings, from the pill outwards to both ends.
    pub waves: [f32; WAVES],
    pub round: f32,
    pub square: f32,
    /// How much rounder than it was made the dock's swell is: 0 as it was, below it squarer.
    pub dock_soft: f32,
    /// What is not one with the frame, and how.
    pub apart: Apart,
}
/// Does what hangs from the far end leave some of its island beside it? Then it swells out of that, and else it is all of it.
pub fn hangs_from(island: f32, (long, deep): (f32, f32)) -> bool {
    deep > LEAST && island - long > 2.0
}
/// How long the volume is, along its side.
pub const LEVEL_LONG: f32 = 250.0;
/// Deeper than this and a side has no room left for the volume on top of it.
const COVERED: f32 = 100.0;

impl Around {
    fn thick_of(&self, side: Side) -> f32 {
        if side == self.bar {
            self.thick
        } else {
            self.frame
        }
    }
    /// What the volume stands on top of: the dock, where it has that side. On the bar it stands out of the bar itself, and only a
    /// whole panel is in its way.
    pub fn under_level(&self) -> f32 {
        if self.level == self.dock && !matches!(self.apart.dock, Tray::Piece(_)) {
            self.tray.1
        } else if self.level == self.bar && self.apart.bar == Bar::Framed && self.pill.1 >= COVERED {
            self.pill.1
        } else {
            0.0
        }
    }
    pub fn shape(&self) -> Shape {
        let screen = (self.w, self.h);
        let mut rims = Side::ALL.map(|s| Rim { thick: self.thick_of(s), ..Default::default() });
        let mut pieces = [Floater::default(); pieces::MOST];
        let length = self.bar.length(screen);
        let c = length / 2.0;
        let w = self.pill.0 / 2.0;
        // The far end of the bar is where the next side begins, or where its piece stops.
        let far = match self.apart.bar {
            Bar::One(p) => p.to,
            _ => length - self.thick_of(self.bar.ends().1),
        };
        let pill = Swell { from: c - w, to: c + w, deep: self.pill.1, foot: 30.0, top: 32.0, ..Default::default() };
        let hung = Swell { from: far - self.end.0, to: END, deep: self.end.1, foot: 26.0, top: 34.0, ..Default::default() };
        // The menu of the bar swells out of its face; between islands, where there may be none, it is a piece of its own.
        let (from, to, deep) = self.menu;
        let menu = Swell { from, to, deep, foot: 22.0, top: 28.0, ..Default::default() };
        match self.apart.bar {
            Bar::Framed => {
                let bar = &mut rims[self.bar as usize];
                (bar.swells[0], bar.swells[1], bar.swells[3]) = (pill, hung, menu);
                bar.sea = Some((w, self.waves));
            }
            Bar::One(p) => {
                let mut rim = Rim { thick: p.out + p.deep, sea: Some((w, self.waves)), ..Default::default() };
                (rim.swells[0], rim.swells[1], rim.swells[3]) = (pill, hung, menu);
                pieces[0] = Floater { p, side: self.bar, rim, own: false };
            }
            Bar::Isles(all) => {
                for (k, p) in all.into_iter().enumerate() {
                    let sea = (k == 1).then_some((self.apart.sea, self.waves));
                    let mut rim = Rim { thick: p.out + p.deep, sea, ..Default::default() };
                    if k == 2 && hangs_from(p.to - p.from, self.end) {
                        rim.swells[1] = Swell { from: p.to - self.end.0, room: Some(p.to - p.from - self.end.0), ..hung };
                    }
                    pieces[k] = Floater { p, side: self.bar, rim, own: false };
                }
                if deep > MENU_AIR + 1.0 && to - from > LEAST {
                    let out = all.iter().map(|p| p.out + p.deep.min(ISLE_MOST)).fold(0.0, f32::max) + MENU_AIR;
                    let p = pieces::Piece { from, to, out, deep: deep - MENU_AIR, round: 20.0_f32.min((deep - MENU_AIR) / 2.0), ..Default::default() };
                    pieces[4] = Floater { p, side: self.bar, rim: Rim { thick: p.out + p.deep, ..Default::default() }, own: false };
                }
            }
        }
        let w = self.tray.0 / 2.0;
        let deep = self.tray.1;
        let soft = 1.0 + self.dock_soft;
        let dock = Swell { from: self.mid - w, to: self.mid + w, deep, foot: 24.0 * soft, top: 32.0 * soft, bud: self.bud, ..Default::default() };
        // What swells out of a flat face: the pictures and menus of the dock, where it is a strip or a piece.
        let bud = |(from, to, up): (f32, f32, f32)| Swell { from, to, deep: if to - from > LEAST { up } else { 0.0 }, foot: 24.0, top: 32.0, ..Default::default() };
        match self.apart.dock {
            Tray::Swell => rims[self.dock as usize].swells[2] = dock,
            Tray::Strip(strip) => {
                let rim = &mut rims[self.dock as usize];
                rim.thick += strip;
                // The search swells out of the strip; with none of it out, what is left of the slot is the bud.
                rim.swells[2] = if deep - strip > LEAST { Swell { deep: deep - strip, bud: (0.0, 0.0, 0.0), ..dock } } else { bud(self.bud) };
            }
            Tray::Piece(p) => {
                let mut rim = Rim { thick: p.out + p.deep, ..Default::default() };
                rim.swells[2] = bud(self.bud);
                // Last of all, for it can be drawn with a strength of its own.
                pieces[5] = Floater { p, side: self.dock, rim, own: true };
            }
        }
        if let Some(p) = self.apart.level {
            pieces[3] = Floater { p, side: self.level, rim: Rim { thick: p.out + p.deep, ..Default::default() }, own: false };
        }
        let under = self.under_level();
        if self.out > LEAST && under < COVERED {
            // On the screen's middle, whatever else is on that side.
            let c = self.level.length(screen) / 2.0;
            let (from, to) = (c - LEVEL_LONG / 2.0, c + LEVEL_LONG / 2.0);
            // Where the side is thicker by a strip of the dock, the volume is measured from its face.
            let strip = match self.apart.dock {
                Tray::Strip(s) if self.level == self.dock => s,
                _ => 0.0,
            };
            let rim = &mut rims[self.level as usize];
            // Out of the dock it swells as its bud does, which takes care of steps of a few pixels.
            let holds = &mut rim.swells[2];
            if self.level == self.dock && self.apart.dock == Tray::Swell && holds.there() && holds.bud.2 <= LEAST {
                holds.bud = (from, to, self.out);
            } else {
                let slot = if self.level == self.bar && self.apart.bar == Bar::Framed { 2 } else { 1 };
                rim.swells[slot] = Swell { from, to, deep: (under - strip).max(0.0) + self.out, foot: 24.0, top: 24.0, ..Default::default() };
            }
        }
        Shape { w: self.w, h: self.h, rims, round: self.round, square: self.square, pieces }
    }
}

pub const WAVES: usize = 7;
/// From one crest to the next, and from the pill to the first.
const STEP: f32 = 52.0;
const CLEAR: f32 = 22.0;
/// On an upright side the crests move together where there is less room, down to this.
const CLOSEST: f32 = 30.0;
/// Fewer at each side would be a bump and no music.
const FEWEST: usize = 2;

const LEAST: f32 = 0.05;
/// Between an island and a menu below it, and how high an island is at most with nothing hanging on it.
const MENU_AIR: f32 = 6.0;
const ISLE_MOST: f32 = 56.0;

/// How far the two ends of a side lean apart. A side that is only a few pixels long has no room for round corners; it
/// starts as a long gentle slope and stands up as it grows.
fn lean(d: f32) -> f32 {
    let k = (1.0 - d / 84.0).max(0.0);
    30.0 * k * k
}

/// A corner in the words of a side: how far along, how far out from its line (and above that, for what swells out of a
/// swelling), and how round.
#[derive(Clone, Copy, Debug)]
struct At {
    a: f32,
    d: f32,
    up: f32,
    r: f32,
}
fn spot(a: f32, d: f32, r: f32) -> At {
    At { a, d, up: 0.0, r }
}

/// The closed line, clockwise: each corner of the screen, then what stands out from the side that follows it.
pub fn outline(s: &Shape) -> Vec<Loop> {
    let [top, right, bottom, left] = &s.rims;
    let (l, t, r, b) = (left.thick, top.thick, s.w - right.thick, s.h - bottom.thick);
    // What reaches into the far corner of a side takes that corner out with it.
    let flush = |rim: &Rim| rim.swells.iter().filter(|w| w.to == END && w.there()).map(|w| w.deep).fold(0.0, f32::max);
    // Without a frame the corners are square, and only what has grown into one is soft.
    let soft = |hung: f32| 26.0 * (1.0 - s.square * (1.0 - (hung / 40.0).min(1.0)));
    let (hl, ht, hr, hb) = (flush(left), flush(top), flush(right), flush(bottom));
    let corners = [at(l, t, soft(0.0)), at(r, t + ht, soft(ht)), at(r - hr, b - hb, soft(hr.max(hb))), at(l + hl, b, soft(hl))];
    let mut p: Vec<Corner> = vec![];
    for (side, corner) in Side::ALL.into_iter().zip(corners) {
        p.push(corner);
        let (line, way) = match side {
            Side::Top => (t, 1.0),
            Side::Right => (r, -1.0),
            Side::Bottom => (b, -1.0),
            Side::Left => (l, 1.0),
        };
        let on = |q: At| {
            let out = line + way * q.d + way * q.up;
            if side.upright() {
                at(out, q.a, q.r)
            } else {
                at(q.a, out, q.r)
            }
        };
        let rim = &s.rims[side as usize];
        let length = side.length((s.w, s.h));
        let points = along(rim, length, length / 2.0 - s.rims[side.ends().0 as usize].thick - 40.0, side.upright(), line, way);
        // Clockwise, the lower side and the left one are walked from their far ends.
        match side {
            Side::Top | Side::Right => p.extend(points.into_iter().map(on)),
            Side::Bottom | Side::Left => p.extend(points.into_iter().rev().map(on)),
        }
    }
    if s.round > 0.0 {
        p.iter_mut().for_each(|c| c.r *= s.round);
    }
    let mut all = vec![Loop { corners: p, island: false, own: false }];
    all.extend(s.pieces.iter().filter_map(|f| pieces::line(s, f)));
    all
}

/// The corners of one side between its two ends, from its start to its far end.
/// `length` of the side, `room` from its middle to where the waves have to end, and `fit`: they may move together to fit.
fn along(rim: &Rim, length: f32, room: f32, fit: bool, line: f32, way: f32) -> Vec<At> {
    // Each swelling on its own, then those that run into each other become one, as drops do.
    let mut all: Vec<(bool, Vec<At>)> = rim.swells.iter().filter(|w| w.there()).map(|w| (w.to == END, alone(w))).collect();
    all.sort_by(|a, b| a.1[0].a.total_cmp(&b.1[0].a));
    let mut one: Vec<(bool, Vec<Vec<At>>)> = vec![];
    let mut reach = f32::MIN;
    for (flush, line) in all {
        let (begin, end) = (line[0].a, if flush { END } else { line[line.len() - 1].a });
        match one.last_mut() {
            Some(group) if begin < reach => {
                group.0 |= flush;
                group.1.push(line);
            }
            _ => one.push((flush, vec![line])),
        }
        reach = reach.max(end);
    }
    let taken: Vec<(f32, f32)> = one.iter().filter(|g| g.1.len() > 1).map(|g| g.1.iter().flatten().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.a), a.1.max(p.a)))).collect();
    let (mut before, after) = waves(rim, length, room, fit, line, way);
    // The volume stands on the bar where the waves would be.
    let out = rim.swells[2].there();
    let middle = length / 2.0;
    let level = (rim.sea.is_some() && out).then(|| (middle - LEVEL_LONG / 2.0 - 40.0, middle + LEVEL_LONG / 2.0 + 40.0));
    // The menu of the bar stands among the crests as well.
    let menu = (rim.sea.is_some() && rim.swells[3].there()).then(|| (rim.swells[3].from - 40.0, rim.swells[3].to + 40.0));
    let free = |q: &At| !taken.iter().chain(level.iter()).chain(menu.iter()).any(|t| q.a >= t.0 && q.a <= t.1);
    before.retain(free);
    let mut rest = after.into_iter().filter(free).collect::<Vec<_>>();
    let mut p = before;
    for (flush, mut lines) in one {
        let group = if lines.len() == 1 { lines.pop().unwrap_or_default() } else { merged(&lines) };
        // The waves beyond the pill come before what hangs from the far end.
        if flush {
            p.append(&mut rest);
        }
        // The menu may come before crests that are written down already, or after some that are still to come.
        if let (Some((from, to)), Some(first), Some(last)) = (menu, group.first().map(|q| q.a), group.last().map(|q| q.a)) {
            if first <= to && last >= from {
                let at = p.iter().position(|q| q.a > from).unwrap_or(p.len());
                let beyond: Vec<At> = p.split_off(at);
                let cut = rest.partition_point(|q| q.a < from);
                p.extend(rest.drain(..cut));
                p.extend(group);
                p.extend(beyond);
                continue;
            }
        }
        p.extend(group);
    }
    p.append(&mut rest);
    p
}

/// One swelling, from its start to its far end.
fn alone(w: &Swell) -> Vec<At> {
    let (from, to, up) = w.bud;
    if w.to != END && up > LEAST && to - from > LEAST {
        return budding(w.from, w.to, w.deep, w.bud, (w.foot, w.top));
    }
    let q = lean(w.deep).min(w.room.map_or(f32::MAX, |r| r / 2.0));
    let mut p = vec![spot(w.from - q, 0.0, w.foot), spot(w.from + q, w.deep, w.top)];
    if w.to != END {
        p.extend([spot(w.to - q, w.deep, w.top), spot(w.to + q, 0.0, w.foot)]);
    }
    p
}

/// The crests before the pill and those after it, with a valley after each; the softening makes one long curve of them. They stay
/// clear of the corners.
fn waves(rim: &Rim, length: f32, room: f32, fit: bool, line: f32, way: f32) -> (Vec<At>, Vec<At>) {
    let Some((half, waves)) = rim.sea else { return Default::default() };
    let c = length / 2.0;
    let calm = waves.iter().all(|v| *v < LEAST);
    // Where even the closest have no room there are fewer of them, but never none for want of a little.
    let air = room - half - CLEAR;
    let many = if fit { ((air / CLOSEST) as usize).min(WAVES) } else { WAVES };
    let step = if fit { STEP.min(air / many.max(1) as f32) } else { STEP };
    // A step that was made to fit may be over by the last bit of a number.
    let slack = if fit { 0.01 } else { 0.0 };
    if calm || many < FEWEST || half + CLEAR + many as f32 * step > room + slack {
        return Default::default();
    }
    let sea: Vec<(f32, f32)> = (0..=2 * many)
        .map(|i| {
            // All of the music is in them, however few there are.
            let wave = |k: usize| waves[k.min(many - 1) * WAVES / many];
            let deep = if i % 2 == 1 { wave(i / 2) } else { 0.12 * wave(i / 2) * (i > 0) as u8 as f32 };
            (half + CLEAR + i as f32 * step / 2.0, if i == 2 * many { 0.0 } else { deep })
        })
        .collect();
    let before = sea.iter().rev().map(|q| spot(c - q.0, q.1, 60.0)).collect();
    // Where a panel hangs from the far end there is no edge that could swing, and next to it the crests sink as it grows.
    let hung = rim.swells.iter().find(|w| w.to == END && w.there());
    let end = hung.map_or(f32::MAX, |w| w.from - 40.0);
    let sunk = hung.map_or(0.0, |w| (w.deep / 40.0).min(1.0));
    let after = sea
        .iter()
        .filter(|q| c + q.0 < end)
        .map(|q| {
            let near = ((end - c - q.0) / step).clamp(0.0, 1.0);
            let crest = ((line + way * q.1) - line) * way;
            spot(c + q.0, crest * (1.0 - sunk * (1.0 - near)), 60.0)
        })
        .collect();
    (before, after)
}

/// How far out a swelling stands this far along, seen from just before it or from just after: where a side of it stands upright,
/// the two differ.
fn height(p: &[At], a: f32, after: bool) -> f32 {
    let out = |q: &At| q.d + q.up;
    let mut high: f32 = 0.0;
    for w in p.windows(2) {
        let (from, to) = (w[0].a.min(w[1].a), w[0].a.max(w[1].a));
        let there = if after { a >= from && a < to } else { a > from && a <= to };
        if there {
            high = high.max(out(&w[0]) + (out(&w[1]) - out(&w[0])) * (a - w[0].a) / (w[1].a - w[0].a));
        }
    }
    // One that reaches into the corner goes on from where it stopped.
    match p.last() {
        Some(last) if a > last.a || after && a >= last.a => high.max(out(last)),
        _ => high,
    }
}

/// Swellings that run into each other, as one line: at every place as far out as the farthest of them.
fn merged(lines: &[Vec<At>]) -> Vec<At> {
    let mut a: Vec<f32> = lines.iter().flatten().map(|p| p.a).collect();
    a.sort_by(f32::total_cmp);
    // And where two of them cross.
    let mut crossings = vec![];
    for w in a.windows(2).filter(|w| w[1] - w[0] > 0.01) {
        for (i, one) in lines.iter().enumerate() {
            for other in &lines[i + 1..] {
                let (d0, d1) = (height(one, w[0], true) - height(other, w[0], true), height(one, w[1], false) - height(other, w[1], false));
                if d0 * d1 < 0.0 {
                    crossings.push(w[0] + (w[1] - w[0]) * d0 / (d0 - d1));
                }
            }
        }
    }
    a.extend(crossings);
    a.sort_by(f32::total_cmp);
    a.dedup_by(|x, y| (*x - *y).abs() < 0.01);
    let mut p: Vec<At> = vec![];
    for a in a {
        let at = |after: bool| lines.iter().map(|l| height(l, a, after)).fold(0.0, f32::max);
        let (before, after) = (at(false), at(true));
        for high in [before].into_iter().chain((after - before).abs().gt(&0.01).then_some(after)) {
            // As round as the one that is farthest out there.
            let r = lines.iter().flatten().filter(|q| (q.a - a).abs() < 0.01 && (q.d + q.up - high).abs() < 0.01).map(|q| q.r).fold(0.0, f32::max);
            p.push(spot(a, high, if r > 0.0 { r } else { 26.0 }));
        }
    }
    // What lies on a straight line is no corner.
    let mut i = 1;
    while i + 1 < p.len() {
        let (u, v) = ((p[i].a - p[i - 1].a, p[i].d - p[i - 1].d), (p[i + 1].a - p[i].a, p[i + 1].d - p[i].d));
        if (u.0 * v.1 - u.1 * v.0).abs() <= 0.001 * (u.0.abs() + u.1.abs()) * (v.0.abs() + v.1.abs()) && u.0 * v.0 + u.1 * v.1 >= 0.0 {
            p.remove(i);
        } else {
            i += 1;
        }
    }
    p
}

/// A step of the dock and its bud that is narrower than this turns into a slope, or the line would have a nick in it.
const STEPS: f32 = 48.0;

/// A swelling and what swells out of it, as one: both stand on the line of the side, so where the bud is longer than the dock it
/// reaches down to that line. From the start of the side to its end.
fn budding(left: f32, right: f32, d: f32, (from, to, up): (f32, f32, f32), (foot, round): (f32, f32)) -> Vec<At> {
    let (tall, low, q) = (lean(d + up), lean(up), lean(d));
    let top = |a: f32| At { a, d, up, r: round };
    // One side, seen as the right one: `edge` of the dock and of the bud, `way` 1.0 to the right and -1.0 to the left. From the
    // line of the side outwards.
    let side = |edge: f32, mine: f32, way: f32| -> Vec<At> {
        let inside = (edge - mine) * way;
        if inside <= 0.0 {
            return vec![spot(mine + tall * way, 0.0, foot), top(mine - tall * way)];
        }
        let mut p = vec![spot(edge + q * way, 0.0, foot), spot(edge - q * way, d, round)];
        let lift = (STEPS - inside).clamp(0.0, up);
        // The corner inside the step. Where it would come to stand right above the end of the dock, one slope does it all.
        let wide = (inside - q - low).max(0.0);
        if lift < up || wide >= up.min(STEPS) / 2.0 {
            p.push(At { a: mine + low.min(inside - q) * way, d, up: lift, r: foot });
        }
        p.push(top(mine - low * way));
        p
    };
    let mut all = side(left, from, -1.0);
    all.extend(side(right, to, 1.0).into_iter().rev());
    all
}

/// Half of the S; the other half is the same, turned around. The same shape is in `res/icon.svg`.
const MARK: [[f32; 8]; 6] = [
    [0.0, 0.305, 0.0, 0.110, 0.119, 0.0, 0.330, 0.0],
    [0.890, 0.0, 0.951, 0.0, 1.0, 0.049, 1.0, 0.110],
    [1.0, 0.110, 1.0, 0.171, 0.951, 0.220, 0.890, 0.220],
    [0.385, 0.220, 0.338, 0.220, 0.300, 0.258, 0.300, 0.305],
    [0.300, 0.305, 0.300, 0.352, 0.338, 0.390, 0.385, 0.390],
    [0.670, 0.390, 0.881, 0.390, 1.0, 0.500, 1.0, 0.695],
];
pub fn mark(r: crate::base::rect::Rect) -> Vec<Bend> {
    let half = |turned: bool| {
        MARK.iter().map(move |b| {
            let at = |i: usize| {
                let (x, y) = if turned { (1.0 - b[i], 1.0 - b[i + 1]) } else { (b[i], b[i + 1]) };
                (r.x + x * r.w, r.y + y * r.h)
            };
            Bend { from: at(0), c1: at(2), c2: at(4), to: at(6), new: false }
        })
    };
    half(false).chain(half(true)).collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn shape() -> Around {
        Around { w: 1920.0, h: 1080.0, bar: Side::Top, dock: Side::Bottom, level: Side::Right, thick: 44.0, frame: 10.0, mid: 960.0, ..Default::default() }
    }
    fn line(a: &Around) -> Vec<Corner> {
        let mut all = outline(&a.shape());
        assert!(all.len() == 1 && !all[0].island);
        all.remove(0).corners
    }
    fn area(p: &[Bend]) -> f32 {
        let v: Vec<_> = p.iter().flat_map(|b| [b.from, b.to]).collect();
        (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f32>().abs() / 2.0
    }
    /// The same frame with the bar and the dock at these sides, everything lengthwise as it was.
    fn turned(a: Around, bar: Side, dock: Side) -> Around {
        let level = if bar == Side::Right || dock == Side::Right { Side::Left } else { Side::Right };
        let a = Around { bar, dock, level, ..a };
        let (lo, hi) = dock.ends();
        let mid = (a.thick_of(lo) + dock.length((a.w, a.h)) - a.thick_of(hi)) / 2.0;
        Around { mid, ..a }
    }
    const PLACES: [(Side, Side); 8] = [
        (Side::Top, Side::Bottom),
        (Side::Bottom, Side::Top),
        (Side::Left, Side::Right),
        (Side::Right, Side::Left),
        (Side::Top, Side::Left),
        (Side::Left, Side::Bottom),
        (Side::Bottom, Side::Right),
        (Side::Right, Side::Top),
    ];
    #[test]
    fn grows_from_nothing_without_a_jump() {
        for (bar, dock) in PLACES {
            let base = turned(shape(), bar, dock);
            let flat = area(&soften(&line(&base)));
            for d in [0.0, 0.04, 0.06, 0.2, 1.0] {
                let s = Around { pill: (300.0, d), end: (200.0, d), tray: (500.0, d), out: d, ..base };
                let now = area(&soften(&line(&s)));
                assert!((flat - now).abs() <= 1300.0 * d + 1.0, "{bar:?} {d}: {flat} {now}");
            }
        }
    }
    #[test]
    fn a_short_island_has_fewer_waves_and_not_none() {
        let rim = Rim { thick: 54.0, sea: Some((111.0, [14.0; WAVES])), ..Default::default() };
        let many = |room: f32| waves(&rim, 1920.0, room, true, 0.0, 1.0).0.len() / 2;
        // As long as it likes to be, a little shorter, with room for two, and with none at all.
        assert_eq!([560.0, 321.0, 111.0 + CLEAR + 65.0, 150.0].map(many), [7, 6, 2, 0]);
        // Never beyond its room.
        for room in (190..600).step_by(7).map(|r| r as f32) {
            assert!(many(room) as f32 * CLOSEST + 111.0 + CLEAR <= room + 0.01, "{room}");
        }
    }
    #[test]
    fn waves_start_from_a_flat_edge() {
        for bar in Side::ALL {
            let base = turned(shape(), bar, bar.across());
            let flat = area(&soften(&line(&base)));
            for d in [0.04, 0.06, 1.0, 14.0] {
                let s = Around { pill: (150.0, 0.0), waves: [d; WAVES], ..base };
                let now = area(&soften(&line(&s)));
                assert!((flat - now).abs() <= 2.0 * WAVES as f32 * STEP * d, "{bar:?} {d}: {flat} {now}");
            }
            // Where there is room they are there, on an upright side too.
            assert!(line(&Around { pill: (150.0, 0.0), waves: [14.0; WAVES], ..base }).len() > line(&base).len(), "{bar:?}");
        }
    }
    #[test]
    fn a_bud_grows_out_of_the_dock_without_a_jump() {
        let base = Around { tray: (500.0, 66.0), ..shape() };
        let flat = area(&soften(&line(&base)));
        for up in [0.0, 0.04, 0.06, 1.0] {
            let s = Around { bud: (900.0, 1100.0, up), ..base };
            let now = area(&soften(&line(&s)));
            assert!((flat - now).abs() <= 500.0 * up + 1.0, "{up}: {flat} {now}");
        }
        // Past the end of the dock it reaches down to the edge of the screen, from nothing: no step appears at once.
        let near = |to: f32| area(&soften(&line(&Around { bud: (900.0, to, 180.0), ..base })));
        for edge in [1209.0, 1210.0, 1211.0] {
            assert!((near(edge) - near(edge + 0.5)).abs() < 400.0, "{edge}: {} {}", near(edge), near(edge + 0.5));
        }
    }
    #[test]
    fn a_bud_is_never_sharp() {
        let (c, w) = (960.0, 500.0);
        for up in [2.0, 6.0, 20.0, 60.0, 190.0, 500.0] {
            // Well inside the dock, about to reach its end, at its end, beyond it, and wider than all of it.
            for (from, to) in
                [(860.0, 1060.0), (800.0, c + w / 2.0 - 40.0), (800.0, c + w / 2.0 - 20.0), (800.0, c + w / 2.0 - 3.0), (800.0, c + w / 2.0), (700.0, 1500.0), (300.0, 1620.0)]
            {
                let s = Around { tray: (w, 66.0), bud: (from, to, up), ..shape() };
                smooth_everywhere(&s, &format!("{from} {to} {up}"));
            }
        }
    }

    /// How sharply the line turns, at worst, over any six pixels of it.
    #[test]
    fn nothing_is_ever_sharp() {
        use crate::prefs::ROUND;
        let calm = [0.0; WAVES];
        let loud = [20.0; WAVES];
        let kinds = [(1920.0, calm, 0.0), (1920.0, loud, 0.0), (1536.0, loud, 0.0), (1280.0, loud, 0.0), (1920.0, calm, ROUND.0), (1280.0, loud, ROUND.0), (1920.0, calm, ROUND.1)];
        for (k, w, waves, round) in (1..=130).flat_map(|k| kinds.map(|(w, waves, round)| (k, w, waves, round))) {
            let d = k as f32 * 2.0;
            // While the sea is up the pill rests.
            let pill = if waves == calm { (300.0 + d, d) } else { (300.0, 0.0) };
            let s = Around { w, waves, round, pill, end: (210.0 + d, d), tray: (500.0, d), out: d.min(62.0), mid: w / 2.0, ..shape() };
            smooth_everywhere(&s, &format!("{d} deep"));
        }
        // The same at the other sides.
        for (k, (bar, dock)) in (1..=40).flat_map(|k| PLACES.map(|p| (k, p))) {
            let d = k as f32 * 6.0;
            let a = turned(Around { pill: (200.0 + d, d), end: (200.0, d), tray: (400.0, 66.0), out: d.min(62.0), ..shape() }, bar, dock);
            smooth_everywhere(&a, &format!("{bar:?} {dock:?} {d} deep"));
        }
    }
    fn smooth_everywhere(s: &Around, what: &str) {
        let mut points = vec![];
        for b in soften(&line(s)) {
            for i in 0..=40 {
                let (t, u) = (i as f32 / 40.0, 1.0 - i as f32 / 40.0);
                let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                points.push((f(b.from.0, b.c1.0, b.c2.0, b.to.0), f(b.from.1, b.c1.1, b.c2.1, b.to.1)));
            }
        }
        for i in 0..points.len() {
            let back = (0..points.len()).map(|j| points[(i + points.len() - j) % points.len()]).find(|q| (q.0 - points[i].0).hypot(q.1 - points[i].1) > 3.0).unwrap();
            let on = (0..points.len()).map(|j| points[(i + j) % points.len()]).find(|q| (q.0 - points[i].0).hypot(q.1 - points[i].1) > 3.0).unwrap();
            let (a, b) = ((points[i].0 - back.0, points[i].1 - back.1), (on.0 - points[i].0, on.1 - points[i].1));
            let turn = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1).abs().to_degrees();
            assert!(turn < 40.0, "{what}: {turn:.0} degrees at {:?}", points[i]);
        }
    }
    #[test]
    fn curves_stay_on_their_sides() {
        for (d, (bar, dock)) in [0.0, 0.3, 7.0, 60.0, 400.0].into_iter().flat_map(|d| PLACES.map(|p| (d, p))) {
            let s = turned(Around { pill: (500.0, d), end: (300.0, d), tray: (660.0, d), out: 60.0, frame: 0.0, ..shape() }, bar, dock);
            let p = line(&s);
            for (i, b) in soften(&p).iter().enumerate() {
                for q in [b.from, b.c1, b.c2, b.to] {
                    assert!(q.0.is_finite() && q.1.is_finite());
                    let near = [p[(i + p.len() - 1) % p.len()], p[i], p[(i + 1) % p.len()]];
                    let (x0, x1) = near.iter().fold((f32::MAX, f32::MIN), |a, c| (a.0.min(c.x), a.1.max(c.x)));
                    let (y0, y1) = near.iter().fold((f32::MAX, f32::MIN), |a, c| (a.0.min(c.y), a.1.max(c.y)));
                    assert!(q.0 >= x0 - 0.01 && q.0 <= x1 + 0.01 && q.1 >= y0 - 0.01 && q.1 <= y1 + 0.01);
                }
            }
        }
    }
    /// Is this place in the opening? By how often a line from it to the right goes down or up across the outline.
    fn open(p: &[Corner], x: f32, y: f32) -> bool {
        let mut n = 0;
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if (a.y > y) != (b.y > y) && x < a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) {
                n += if b.y > a.y { 1 } else { -1 };
            }
        }
        n > 0
    }
    #[test]
    fn the_bar_and_the_dock_stand_at_any_side() {
        for (bar, dock) in PLACES {
            let a = turned(Around { pill: (300.0, 120.0), end: (300.0, 200.0), tray: (400.0, 66.0), ..shape() }, bar, dock);
            let p = line(&a);
            let screen = (a.w, a.h);
            let at = |side: Side, along: f32, out: f32| {
                let (x, y) = side.point(screen, along, out);
                open(&p, x, y)
            };
            let half = bar.length(screen) / 2.0;
            // The bar is there all along it, and the frame across is thin.
            assert!(!at(bar, 100.0, 40.0) && at(bar, 100.0, 50.0), "{bar:?}");
            // The panel hangs from its middle and another from its far end.
            assert!(!at(bar, half, 44.0 + 100.0) && at(bar, half, 44.0 + 130.0), "{bar:?}");
            let far = bar.length(screen) - 10.0 - 40.0;
            assert!(!at(bar, far, 44.0 + 180.0) && at(bar, far, 44.0 + 220.0), "{bar:?}");
            // The dock stands where its middle was said to be.
            assert!(!at(dock, a.mid, 40.0) && at(dock, a.mid, 90.0) && at(dock, a.mid + 260.0, 20.0), "{bar:?} {dock:?}");
        }
    }
    #[test]
    fn what_runs_into_each_other_becomes_one() {
        // A panel out of the middle of an upright bar while another comes out of its far end.
        let a = turned(Around { pill: (600.0, 200.0), end: (400.0, 100.0), ..shape() }, Side::Left, Side::Right);
        let p = line(&a);
        // In between, where both are, the line runs once, as far out as the farther one.
        assert!(!open(&p, 44.0 + 190.0, 750.0) && open(&p, 44.0 + 210.0, 750.0));
        assert!(!open(&p, 44.0 + 90.0, 1000.0) && open(&p, 44.0 + 110.0, 1000.0));
        smooth_everywhere(&a, "two on one side");
        // Where their feet meet they become one, as drops do: no more than the roundings between them goes at once.
        let base = Around { end: (400.0, 300.0), ..a };
        let at = |long: f32| area(&soften(&line(&Around { pill: (long, 200.0), ..base })));
        for k in 0..600 {
            let long = 100.0 + k as f32;
            assert!((at(long + 1.0) - at(long)).abs() < 3000.0, "{long}: {} {}", at(long), at(long + 1.0));
        }
    }

    /// The outline as it was when the bar could only be at the top, kept to hold the general one to it.
    #[derive(Clone, Copy, Default)]
    struct Old {
        w: f32,
        h: f32,
        bar: f32,
        side: f32,
        pill: (f32, f32),
        quick: (f32, f32),
        dock: (f32, f32),
        bud: (f32, f32, f32),
        level: (f32, f32),
        waves: [f32; WAVES],
        round: f32,
    }
    fn old(s: &Old) -> Vec<Corner> {
        let (l, t, r, b, c) = (s.side, s.bar, s.w - s.side, s.h - s.side, s.w / 2.0);
        let mut p = vec![at(l, t, 26.0)];
        let (w, d) = (s.pill.0 / 2.0, s.pill.1);
        let calm = s.waves.iter().all(|v| *v < LEAST);
        let sea = |i: usize| {
            let x = w + CLEAR + i as f32 * STEP / 2.0;
            let deep = if i % 2 == 1 { s.waves[i / 2] } else { 0.12 * s.waves[(i / 2).min(WAVES - 1)] * (i > 0) as u8 as f32 };
            (x, t + if i == 2 * WAVES { 0.0 } else { deep })
        };
        let reach = w + CLEAR + WAVES as f32 * STEP;
        let sea: Vec<(f32, f32)> = if calm || reach > c - l - 40.0 { vec![] } else { (0..=2 * WAVES).map(sea).collect() };
        p.extend(sea.iter().rev().map(|q| at(c - q.0, q.1, 60.0)));
        if d > LEAST {
            let q = lean(d);
            p.extend([at(c - w - q, t, 30.0), at(c - w + q, t + d, 32.0), at(c + w - q, t + d, 32.0), at(c + w + q, t, 30.0)]);
        }
        let end = if s.quick.1 > LEAST { r - s.quick.0 - 40.0 } else { f32::MAX };
        let sunk = (s.quick.1 / 40.0).min(1.0);
        p.extend(sea.iter().filter(|q| c + q.0 < end).map(|q| {
            let near = ((end - c - q.0) / STEP).clamp(0.0, 1.0);
            at(c + q.0, t + (q.1 - t) * (1.0 - sunk * (1.0 - near)), 60.0)
        }));
        let (w, d) = s.quick;
        if d > LEAST {
            let q = lean(d);
            p.extend([at(r - w - q, t, 26.0), at(r - w + q, t + d, 34.0), at(r, t + d, 26.0)]);
        } else {
            p.push(at(r, t, 26.0));
        }
        let (d, h) = s.level;
        if d > LEAST {
            let y = s.h / 2.0;
            let q = lean(d);
            p.extend([at(r, y - h / 2.0 - q, 24.0), at(r - d, y - h / 2.0 + q, 24.0), at(r - d, y + h / 2.0 - q, 24.0), at(r, y + h / 2.0 + q, 24.0)]);
        }
        p.push(at(r, b, 26.0));
        let (w, d) = (s.dock.0 / 2.0, s.dock.1);
        let (from, to, up) = s.bud;
        if d > LEAST && up > LEAST && to - from > LEAST {
            p.extend(old_budding(c - w, c + w, d, (from, to, up), b));
        } else if d > LEAST {
            let q = lean(d);
            p.extend([at(c + w + q, b, 24.0), at(c + w - q, b - d, 32.0), at(c - w + q, b - d, 32.0), at(c - w - q, b, 24.0)]);
        }
        p.push(at(l, b, 26.0));
        if s.round > 0.0 {
            p.iter_mut().for_each(|c| c.r *= s.round);
        }
        p
    }
    fn old_budding(left: f32, right: f32, d: f32, (from, to, up): (f32, f32, f32), b: f32) -> Vec<Corner> {
        let top = b - d - up;
        let (tall, low, q) = (lean(d + up), lean(up), lean(d));
        let side = |edge: f32, mine: f32, way: f32| -> Vec<Corner> {
            let inside = (edge - mine) * way;
            if inside <= 0.0 {
                return vec![at(mine + tall * way, b, 24.0), at(mine - tall * way, top, 32.0)];
            }
            let mut p = vec![at(edge + q * way, b, 24.0), at(edge - q * way, b - d, 32.0)];
            let lift = (STEPS - inside).clamp(0.0, up);
            let wide = (inside - q - low).max(0.0);
            if lift < up || wide >= up.min(STEPS) / 2.0 {
                p.push(at(mine + low.min(inside - q) * way, b - d - lift, 24.0));
            }
            p.push(at(mine - low * way, top, 32.0));
            p
        };
        let mut all = side(right, to, 1.0);
        all.extend(side(left, from, -1.0).into_iter().rev());
        all
    }
    #[test]
    fn at_the_top_it_is_the_shape_it_was() {
        let mut loud = [0.0; WAVES];
        loud.iter_mut().enumerate().for_each(|(k, w)| *w = 3.0 + k as f32 * 2.7);
        let mut compared = 0;
        for (w, h) in [(1920.0, 1080.0), (1280.0, 720.0), (2560.0, 1440.0), (1536.0, 864.0)] {
            for pill in [(150.0, 0.0), (210.0, 7.0), (440.0, 34.0), (836.0, 264.0), (300.5, 0.06), (612.3, 140.7)] {
                for quick in [(250.0, 0.0), (400.0, 500.0), (384.0, 92.0), (660.0, 596.0), (210.7, 0.3)] {
                    for (dock, bud) in [
                        ((0.0, 0.0), (0.0, 0.0, 0.0)),
                        ((420.0, 66.0), (0.0, 0.0, 0.0)),
                        ((420.0, 66.0), (500.0, 800.0, 180.0)),
                        ((420.0, 43.3), (700.0, 1100.0, 3.0)),
                        ((420.0, 66.0), (w / 2.0 - 205.0, w / 2.0 + 190.0, 260.0)),
                        ((660.0, 500.0), (0.0, 0.0, 0.0)),
                    ] {
                        for (level, waves, side, round, bar) in
                            [(0.0, [0.0; WAVES], 10.0, 1.0, 44.0), (62.0, loud, 10.0, 1.45, 44.0), (13.7, loud, 0.0, 0.55, 56.0), (62.0, [0.0; WAVES], 4.3, 0.0, 36.0)]
                        {
                            // Where the two panels run into each other they are one now; before, their lines crossed.
                            let c = w / 2.0;
                            if pill.1 > LEAST && quick.1 > LEAST && c + pill.0 / 2.0 + 31.0 >= w - side - quick.0 - 31.0 {
                                continue;
                            }
                            let was = old(&Old { w, h, bar, side, pill, quick, dock, bud, level: (level, LEVEL_LONG), waves, round });
                            let a = Around { w, h, thick: bar, frame: side, pill, end: quick, tray: dock, mid: c, bud, out: level, waves, round, ..shape() };
                            assert_eq!(line(&a), was, "{w} {pill:?} {quick:?} {dock:?} {bud:?} {level} {side} {round}");
                            compared += 1;
                        }
                    }
                }
            }
        }
        assert!(compared > 2000, "{compared}");
    }
}
