//! Where windows stand while they tile. Only sums, in pixels: nothing here knows of Windows, so all of it can be tried out by itself.
//!
//! *Spiral*: a new window takes half of the one in front, beside it where that is wide and below it where it is not. So the whole is a tree
//! whose every fork is a gap between two parts, and a window that goes gives its place to its neighbour.

mod plan;
pub use plan::{Kind, Laid, Plan};

/// A window, as Windows names it.
pub type Id = isize;

/// A place on the screen, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Place {
    pub fn has(self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
    fn middle(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}
impl Way {
    /// Along the screen, and not down it.
    fn level(self) -> bool {
        matches!(self, Way::Left | Way::Right)
    }
    fn first(self) -> bool {
        matches!(self, Way::Left | Way::Up)
    }
}
/// The least a window can be, width and height.
pub type Least<'a> = &'a dyn Fn(Id) -> (i32, i32);

/// This much wider than high, and a new one goes beside it, else below: of one that is nearly square, two columns would be too narrow for words.
const WIDE: f32 = 1.15;
/// No part gets less than this of what is shared, however far a gap is pulled.
const PART: f32 = 0.1;

#[derive(Clone, PartialEq, Debug)]
enum Node {
    One(Id),
    /// Beside each other, or one below the other. `part` of the room is for the first.
    Two {
        level: bool,
        part: f32,
        a: Box<Node>,
        b: Box<Node>,
    },
}
/// What is on both sides of a gap.
#[derive(Clone, PartialEq, Debug)]
enum Gap {
    /// The way to its fork from the root of a spiral.
    Fork(Vec<bool>),
    /// The large one, and all the others.
    Main,
    /// Two that stand side by side in a row.
    Between(Id, Id),
    /// It stays where it is.
    Fixed,
}
impl Gap {
    fn depth(&self) -> usize {
        match self {
            Gap::Fork(path) => path.len(),
            _ => 0,
        }
    }
}
/// A gap that can be pulled: where it is, and between whom.
#[derive(Clone, PartialEq, Debug)]
pub struct Seam {
    pub at: Place,
    pub level: bool,
    how: Gap,
    /// What the two parts share.
    of: Place,
}

/// The windows of one desktop.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Spiral {
    root: Option<Node>,
}
/// What they stand in: the room of the screen that is free, and the air between two.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Room {
    pub at: Place,
    pub gap: i32,
}

impl Node {
    fn ids(&self, out: &mut Vec<Id>) {
        match self {
            Node::One(id) => out.push(*id),
            Node::Two { a, b, .. } => {
                a.ids(out);
                b.ids(out);
            }
        }
    }
    fn find(&mut self, id: Id) -> Option<&mut Node> {
        match self {
            Node::One(i) => (*i == id).then_some(self),
            Node::Two { a, b, .. } => a.find(id).or_else(|| b.find(id)),
        }
    }
    /// The least all of it can be.
    fn need(&self, gap: i32, least: Least) -> (i32, i32) {
        match self {
            Node::One(id) => least(*id),
            Node::Two { level, a, b, .. } => {
                let (a, b) = (a.need(gap, least), b.need(gap, least));
                if *level {
                    (a.0 + gap + b.0, a.1.max(b.1))
                } else {
                    (a.0.max(b.0), a.1 + gap + b.1)
                }
            }
        }
    }
    fn lay(&self, at: Place, gap: i32, least: Least, path: &mut Vec<bool>, out: &mut Vec<(Id, Place)>, seams: &mut Vec<Seam>) {
        let (level, part, a, b) = match self {
            Node::One(id) => return out.push((*id, at)),
            Node::Two { level, part, a, b } => (*level, *part, a, b),
        };
        let long = |s: (i32, i32)| if level { s.0 } else { s.1 };
        let share = (long((at.w, at.h)) - gap).max(0);
        let (na, nb) = (long(a.need(gap, least)), long(b.need(gap, least)));
        let first = if na + nb <= share {
            ((share as f32 * part).round() as i32).clamp(na, share - nb)
        } else {
            // Not enough for both: each gets as much of it as it needs.
            (share as i64 * na as i64 / (na + nb).max(1) as i64) as i32
        };
        let (pa, pb, seam) = if level {
            (Place { w: first, ..at }, Place { x: at.x + first + gap, w: share - first, ..at }, Place { x: at.x + first, w: gap, ..at })
        } else {
            (Place { h: first, ..at }, Place { y: at.y + first + gap, h: share - first, ..at }, Place { y: at.y + first, h: gap, ..at })
        };
        seams.push(Seam { at: seam, level, how: Gap::Fork(path.clone()), of: at });
        for (node, place, second) in [(a, pa, false), (b, pb, true)] {
            path.push(second);
            node.lay(place, gap, least, path, out, seams);
            path.pop();
        }
    }
    /// Without this one; its neighbour gets the place. None: there was nothing else.
    fn without(self, id: Id) -> Option<Node> {
        match self {
            Node::One(i) => (i != id).then_some(self),
            Node::Two { level, part, a, b } => match (a.without(id), b.without(id)) {
                (Some(a), Some(b)) => Some(Node::Two { level, part, a: a.into(), b: b.into() }),
                (one, other) => one.or(other),
            },
        }
    }
    fn swap(&mut self, one: Id, other: Id) {
        match self {
            Node::One(i) if *i == one => *i = other,
            Node::One(i) if *i == other => *i = one,
            Node::One(_) => {}
            Node::Two { a, b, .. } => {
                a.swap(one, other);
                b.swap(one, other);
            }
        }
    }
    fn fork(&mut self, path: &[bool]) -> Option<&mut f32> {
        match (self, path) {
            (Node::Two { part, .. }, []) => Some(part),
            (Node::Two { a, b, .. }, [second, rest @ ..]) => if *second { b } else { a }.fork(rest),
            _ => None,
        }
    }
}

impl Spiral {
    pub fn ids(&self) -> Vec<Id> {
        let mut out = vec![];
        self.root.iter().for_each(|r| r.ids(&mut out));
        out
    }
    pub fn has(&self, id: Id) -> bool {
        self.ids().contains(&id)
    }
    /// Where each of them stands, and the gaps between them.
    pub fn lay(&self, room: Room, least: Least) -> (Vec<(Id, Place)>, Vec<Seam>) {
        let (mut out, mut seams) = (vec![], vec![]);
        if let Some(r) = &self.root {
            r.lay(room.at, room.gap, least, &mut vec![], &mut out, &mut seams);
        }
        (out, seams)
    }
    /// Is there room for all of them?
    pub fn fits(&self, room: Room, least: Least) -> bool {
        self.root.as_ref().is_none_or(|r| {
            let (w, h) = r.need(room.gap, least);
            w <= room.at.w && h <= room.at.h
        })
    }
    /// One more. It takes half of `front`; where that is too small for both, half of the largest one that is not. False: there is no
    /// room for it anywhere, nothing has changed, and it had better float.
    pub fn open(&mut self, new: Id, front: Option<Id>, room: Room, least: Least) -> bool {
        if self.has(new) {
            return true;
        }
        if self.root.is_none() {
            self.root = Some(Node::One(new));
            // One that is alone gets all there is, even if it would like more.
            return true;
        }
        let mut places = self.lay(room, least).0;
        // The one in front first, then by size.
        places.sort_by_key(|(id, p)| (Some(*id) != front, -(p.w as i64 * p.h as i64)));
        // Even halves, if there are any to be had; then uneven ones that nobody else has to give anything for; then whatever there is.
        for alone in [Some(true), Some(false), None] {
            for (id, p) in &places {
                let level = p.w as f32 > p.h as f32 * WIDE;
                for level in [level, !level] {
                    let mut tried = self.clone();
                    tried.split(*id, new, if level { Way::Right } else { Way::Down });
                    let holds = alone.is_none_or(|even| {
                        let (a, b) = (least(*id), least(new));
                        let (one, both) = if level { (a.0.max(b.0), a.0 + b.0) } else { (a.1.max(b.1), a.1 + b.1) };
                        let (long, across) = if level { (p.w, a.1.max(b.1) <= p.h) } else { (p.h, a.0.max(b.0) <= p.w) };
                        across && if even { 2 * one } else { both } + room.gap <= long
                    });
                    if holds && tried.fits(room, least) {
                        *self = tried;
                        return true;
                    }
                }
            }
        }
        false
    }
    fn split(&mut self, id: Id, new: Id, way: Way) {
        if let Some(n) = self.root.as_mut().and_then(|r| r.find(id)) {
            let (a, b) = if way.first() { (new, id) } else { (id, new) };
            *n = Node::Two { level: way.level(), part: 0.5, a: Node::One(a).into(), b: Node::One(b).into() };
        }
    }
    /// As this one is, but only with those that are there.
    #[cfg(test)]
    #[cfg_attr(coverage_nightly, coverage(off))]
    pub fn only(&self, there: impl Fn(Id) -> bool) -> Spiral {
        let mut s = self.clone();
        self.ids().into_iter().filter(|i| !there(*i)).for_each(|i| s.close(i));
        s
    }
    pub fn close(&mut self, id: Id) {
        self.root = self.root.take().and_then(|r| r.without(id));
    }
    /// Each in the place of the other. False: one of them is too large for that, and nothing has changed.
    pub fn swap(&mut self, one: Id, other: Id, room: Room, least: Least) -> bool {
        if one == other || !self.has(one) || !self.has(other) {
            return false;
        }
        let mut tried = self.clone();
        tried.root.iter_mut().for_each(|r| r.swap(one, other));
        let fits = tried.fits(room, least);
        if fits {
            *self = tried;
        }
        fits
    }
    /// Put one that is there beside another. False: there is no room for the two, and nothing has changed.
    pub fn put(&mut self, id: Id, beside: Id, way: Way, room: Room, least: Least) -> bool {
        if id == beside || !self.has(id) || !self.has(beside) {
            return false;
        }
        let mut tried = self.clone();
        tried.close(id);
        tried.split(beside, id, way);
        let fits = tried.fits(room, least);
        if fits {
            *self = tried;
        }
        fits
    }
    /// The gap has been pulled so that the first part ends here.
    pub fn pull(&mut self, seam: &Seam, to: i32) {
        let (from, long) = if seam.level { (seam.of.x, seam.of.w - seam.at.w) } else { (seam.of.y, seam.of.h - seam.at.h) };
        let Gap::Fork(path) = &seam.how else { return };
        if let Some(part) = self.root.as_mut().and_then(|r| r.fork(path)) {
            *part = ((to - from) as f32 / long.max(1) as f32).clamp(PART, 1.0 - PART);
        }
    }
    /// The gap nearest to this window that lies across that way is moved by so many pixels.
    pub fn grow(&mut self, id: Id, way: Way, by: i32, room: Room, least: Least) {
        let (places, seams) = self.lay(room, least);
        let Some((_, p)) = places.into_iter().find(|p| p.0 == id) else { return };
        let (x, y) = p.middle();
        // Those around it, the innermost last.
        let around = |s: &&Seam| s.level == way.level() && s.of.has(x, y);
        if let Some(s) = seams.iter().filter(around).max_by_key(|s| s.how.depth()) {
            let now = if s.level { s.at.x } else { s.at.y };
            self.pull(s, now + if way.first() { -by } else { by });
        }
    }
}

/// The window that is reached from this one by going that way: the nearest that lies there, and of several the one most in line.
pub fn beside(all: &[(Id, Place)], id: Id, way: Way) -> Option<Id> {
    let me = all.iter().find(|p| p.0 == id)?.1;
    let (x, y) = me.middle();
    let score = |p: Place| {
        // How far it is that way, from edge to edge, and how far off the line.
        let (on, off) = match way {
            Way::Left => (me.x - (p.x + p.w), overlap((me.y, me.h), (p.y, p.h), y)),
            Way::Right => (p.x - (me.x + me.w), overlap((me.y, me.h), (p.y, p.h), y)),
            Way::Up => (me.y - (p.y + p.h), overlap((me.x, me.w), (p.x, p.w), x)),
            Way::Down => (p.y - (me.y + me.h), overlap((me.x, me.w), (p.x, p.w), x)),
        };
        (on >= 0).then_some((off.0, on, off.1))
    };
    all.iter().filter(|p| p.0 != id).filter_map(|p| Some((score(p.1)?, p.0))).min().map(|b| b.1)
}
/// Whether two do not lie side by side at all, and how far the middle of the first is from the second.
fn overlap(me: (i32, i32), it: (i32, i32), middle: i32) -> (bool, i32) {
    let apart = it.0 >= me.0 + me.1 || it.0 + it.1 <= me.0;
    (apart, (it.0 - middle).max(middle - (it.0 + it.1)).max(0))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const ROOM: Room = Room { at: Place { x: 10, y: 64, w: 1900, h: 940 }, gap: 10 };
    fn small(_: Id) -> (i32, i32) {
        (100, 80)
    }
    fn of(s: &Spiral, id: Id) -> Place {
        s.lay(ROOM, &small).0.into_iter().find(|p| p.0 == id).unwrap().1
    }
    fn filled(n: isize) -> Spiral {
        let mut s = Spiral::default();
        for id in 1..=n {
            assert!(s.open(id, Some(id - 1), ROOM, &small));
        }
        s
    }
    /// Together with their gaps they are the whole room, and none lies over another.
    fn whole(s: &Spiral, room: Room, least: Least) {
        let (all, seams) = s.lay(room, least);
        let area = |p: &Place| p.w as i64 * p.h as i64;
        assert_eq!(all.iter().map(|p| area(&p.1)).sum::<i64>() + seams.iter().map(|s| area(&s.at)).sum::<i64>(), area(&room.at), "{all:?}");
        let inside = |p: &Place| p.x >= room.at.x && p.y >= room.at.y && p.x + p.w <= room.at.x + room.at.w && p.y + p.h <= room.at.y + room.at.h;
        assert!(all.iter().all(|p| inside(&p.1) && p.1.w >= 0 && p.1.h >= 0), "{all:?}");
        for (n, a) in all.iter().enumerate() {
            for b in &all[n + 1..] {
                let (a, b) = (a.1, b.1);
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "{a:?} {b:?}");
            }
        }
    }
    #[test]
    fn they_wind_inwards() {
        let s = filled(4);
        assert_eq!(of(&s, 1), Place { x: 10, y: 64, w: 945, h: 940 });
        assert_eq!(of(&s, 2), Place { x: 965, y: 64, w: 945, h: 465 });
        // The lower half is wider than high, so the next goes beside again.
        assert_eq!(of(&s, 3), Place { x: 965, y: 539, w: 468, h: 465 });
        assert_eq!(of(&s, 4), Place { x: 1443, y: 539, w: 467, h: 465 });
        whole(&s, ROOM, &small);
    }
    #[test]
    fn who_goes_leaves_the_place_to_the_neighbour() {
        let mut s = filled(3);
        s.close(2);
        assert_eq!(of(&s, 3), Place { x: 965, y: 64, w: 945, h: 940 });
        s.close(1);
        assert_eq!(of(&s, 3), ROOM.at);
        s.close(3);
        assert!(s.ids().is_empty() && s == Spiral::default());
        s.close(3);
        // The first of all, too.
        let mut s = filled(2);
        s.close(1);
        assert_eq!(of(&s, 2), ROOM.at);
    }
    #[test]
    fn nobody_gets_less_than_it_needs() {
        // Brave, twice, and Calculator.
        let least = |id: Id| [(502, 137), (502, 137), (322, 502)][id as usize - 1];
        let mut s = Spiral::default();
        for id in 1..=3 {
            assert!(s.open(id, Some(id - 1), ROOM, &least));
        }
        let all = s.lay(ROOM, &least).0;
        assert!(all.iter().all(|(id, p)| p.w >= least(*id).0 && p.h >= least(*id).1), "{all:?}");
        whole(&s, ROOM, &least);
        // However far somebody pulls.
        for to in [-5000, 0, 700, 1500, 9000] {
            for n in 0..2 {
                let seam = s.lay(ROOM, &least).1[n].clone();
                s.pull(&seam, to);
                assert!(s.lay(ROOM, &least).0.iter().all(|(id, p)| p.w >= least(*id).0 && p.h >= least(*id).1));
                whole(&s, ROOM, &least);
            }
        }
    }
    #[test]
    fn one_without_room_is_refused_and_nothing_moves() {
        let big = |_: Id| (900, 400);
        let mut s = Spiral::default();
        for id in 1..=4 {
            assert!(s.open(id, Some(id - 1), ROOM, &big), "{id}");
        }
        let before = s.clone();
        assert!(!s.open(5, Some(4), ROOM, &big));
        assert_eq!(s, before);
        // On a screen that has become too small for them they share what there is.
        whole(&s, Room { at: Place { x: 0, y: 0, w: 801, h: 603 }, gap: 7 }, &big);
    }
    #[test]
    fn where_the_one_in_front_is_too_small_another_is_halved() {
        let least = |_: Id| (440, 300);
        let mut s = Spiral::default();
        for id in 1..=4 {
            assert!(s.open(id, Some(id - 1), ROOM, &least));
        }
        // 4 cannot be halved any more, 1 can.
        let was = s.lay(ROOM, &least).0;
        assert!(s.open(5, Some(4), ROOM, &least));
        let now = s.lay(ROOM, &least).0;
        for id in 2..=4 {
            assert_eq!(was.iter().find(|p| p.0 == id), now.iter().find(|p| p.0 == id));
        }
        whole(&s, ROOM, &least);
    }
    #[test]
    fn halves_are_even_as_long_as_they_can_be() {
        // Spotify needs 800 by 600: beside another in the left half it would not fit, but in one of its own it does.
        let least = |id: Id| if id == 9 { (800, 600) } else { (300, 200) };
        let mut s = Spiral::default();
        for id in [1, 2, 3] {
            assert!(s.open(id, Some(id - 1), ROOM, &least));
        }
        assert!(s.open(9, Some(1), ROOM, &least));
        let all = s.lay(ROOM, &least).0;
        let of = |id: Id| all.iter().find(|p| p.0 == id).unwrap().1;
        // There is no even half for it any more; it gets what it needs, and the others stay as they were.
        assert_eq!((of(9).w, of(9).h, of(1).h), (945, 600, 330));
        assert_eq!((of(2), of(3)), (Place { x: 965, y: 64, w: 945, h: 465 }, Place { x: 965, y: 539, w: 945, h: 465 }));
        // Where another can give an even half, it goes there and not into the one in front.
        let mut s = Spiral::default();
        for id in [1, 2] {
            assert!(s.open(id, Some(id - 1), ROOM, &least));
        }
        let tall = |id: Id| if id == 1 { (300, 520) } else { (300, 200) };
        assert!(s.open(3, Some(1), ROOM, &tall));
        let all = s.lay(ROOM, &tall).0;
        let of = |id: Id| all.iter().find(|p| p.0 == id).unwrap().1;
        assert_eq!((of(1).w - of(3).w).abs() <= 1 && of(1).h == of(3).h, true, "{all:?}");
        whole(&s, ROOM, &tall);
    }
    #[test]
    fn who_comes_back_finds_the_place_kept() {
        let s = filled(5);
        // All went away, and come back one by one, in any order.
        let mut there = vec![];
        for id in [3, 1, 5, 2, 4] {
            there.push(id);
            let now = s.only(|i| there.contains(&i));
            let mut ids = now.ids();
            ids.sort();
            let mut want = there.clone();
            want.sort();
            assert_eq!(ids, want);
            whole(&now, ROOM, &small);
        }
        assert_eq!(s.only(|_| true), s);
        assert_eq!(s.only(|_| false), Spiral::default());
    }
    #[test]
    fn going_from_one_to_the_next() {
        let s = filled(4);
        let all = s.lay(ROOM, &small).0;
        let go = |id, way| beside(&all, id, way);
        assert_eq!([go(1, Way::Right), go(1, Way::Left), go(1, Way::Up), go(1, Way::Down)], [Some(2), None, None, None]);
        assert_eq!([go(2, Way::Left), go(2, Way::Down), go(2, Way::Right)], [Some(1), Some(3), None]);
        assert_eq!([go(4, Way::Left), go(4, Way::Up), go(3, Way::Right), go(3, Way::Left)], [Some(3), Some(2), Some(4), Some(1)]);
        assert_eq!(go(9, Way::Left), None);
    }
    #[test]
    fn taken_up_and_put_down() {
        let mut s = filled(3);
        assert!(s.swap(1, 3, ROOM, &small));
        assert_eq!((of(&s, 3), of(&s, 1).y), (Place { x: 10, y: 64, w: 945, h: 940 }, 539));
        assert!(!s.swap(1, 1, ROOM, &small) && !s.swap(1, 77, ROOM, &small));
        assert_eq!(s.ids(), [3, 2, 1]);
        assert!(s.put(2, 3, Way::Up, ROOM, &small));
        assert_eq!((of(&s, 2), of(&s, 3)), (Place { x: 10, y: 64, w: 945, h: 465 }, Place { x: 10, y: 539, w: 945, h: 465 }));
        assert_eq!(of(&s, 1), Place { x: 965, y: 64, w: 945, h: 940 });
        assert!(!s.put(2, 2, Way::Up, ROOM, &small) && !s.put(9, 2, Way::Up, ROOM, &small));
        whole(&s, ROOM, &small);
    }
    #[test]
    fn only_one_that_is_clearly_wide_is_halved_side_by_side() {
        for (w, beside) in [(1100, false), (1200, true)] {
            let room = Room { at: Place { x: 0, y: 0, w, h: 1000 }, gap: 10 };
            let mut s = Spiral::default();
            assert!(s.open(1, None, room, &small) && s.open(2, Some(1), room, &small));
            let second = s.lay(room, &small).0[1].1;
            assert_eq!((second.x > 0, second.y > 0), (beside, !beside), "{w}");
        }
    }
    #[test]
    fn however_far_a_gap_is_pulled_each_part_keeps_a_tenth() {
        let tiny = |_: Id| (1, 1);
        let mut s = filled(2);
        for (to, first, second) in [(-5000, 189, 1701), (9000, 1701, 189)] {
            let seam = s.lay(ROOM, &tiny).1[0].clone();
            s.pull(&seam, to);
            let all = s.lay(ROOM, &tiny).0;
            assert_eq!((all[0].1.w, all[1].1.w), (first, second));
        }
    }
    #[test]
    fn a_gap_follows_the_hand_and_the_keys() {
        let mut s = filled(3);
        let seam = s.lay(ROOM, &small).1[0].clone();
        assert!(seam.level && seam.at == Place { x: 955, y: 64, w: 10, h: 940 });
        s.pull(&seam, 700);
        assert_eq!((of(&s, 1).w, of(&s, 2).x), (690, 710));
        // The lower one of the two at the right: its own gap lies above it, and the one at its left around both.
        s.grow(3, Way::Up, 50, ROOM, &small);
        assert_eq!(of(&s, 3).h, 515);
        s.grow(3, Way::Right, 20, ROOM, &small);
        assert_eq!(of(&s, 1).w, 710);
        whole(&s, ROOM, &small);
    }
    /// Whatever is done in whatever order.
    #[test]
    fn nothing_breaks_it() {
        let mut seed = 0x2545F491u32;
        let mut dice = move |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        let least = |id: Id| (90 + (id as i32 * 37) % 260, 60 + (id as i32 * 53) % 200);
        let (mut s, mut there) = (Spiral::default(), vec![]);
        for new in 1..4000isize {
            let one = |d: u32| there.get(d as usize % there.len().max(1)).copied();
            let (a, b) = (one(dice(97)), one(dice(89)));
            let way = [Way::Left, Way::Right, Way::Up, Way::Down][dice(4) as usize];
            match (dice(7), a, b) {
                (0 | 1, ..) => {
                    if s.open(new, a, ROOM, &least) {
                        there.push(new);
                    }
                }
                (2, Some(a), _) => {
                    s.close(a);
                    there.retain(|i| *i != a);
                }
                (3, Some(a), Some(b)) => _ = s.swap(a, b, ROOM, &least),
                (4, Some(a), Some(b)) => _ = s.put(a, b, way, ROOM, &least),
                (5, Some(a), _) => s.grow(a, way, dice(300) as i32, ROOM, &least),
                _ => {
                    let seams = s.lay(ROOM, &least).1;
                    if let Some(seam) = seams.get(dice(23) as usize) {
                        s.pull(seam, dice(2000) as i32);
                    }
                }
            }
            let (mut ids, mut all) = (s.ids(), there.clone());
            ids.sort();
            all.sort();
            assert_eq!(ids, all);
            whole(&s, ROOM, &least);
            if there.len() > 1 {
                assert!(s.fits(ROOM, &least));
                // Drawn smaller than it can be, it would lie over its neighbour.
                for (id, p) in s.lay(ROOM, &least).0 {
                    assert!(p.w >= least(id).0 && p.h >= least(id).1, "{id} {p:?}");
                }
            }
        }
    }
}
