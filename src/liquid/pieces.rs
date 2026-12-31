//! What stands off the edge of the screen by itself: the bar in one piece or in three, a floating dock and its volume. Each is a
//! closed line of its own with the body inside it. It is walked the other way round than the opening of the frame, so that the
//! frame's fill and everything that asks what is inside treat it as body.
use super::{along, at, spot, At, Corner, Loop, Rim, Shape, Swell, END, LEAST, WAVES};
use crate::base::side::Side;

/// The three pieces of a bar, the dock and the volume.
pub const MOST: usize = 6;

/// A rounded box along a side of the screen: from and to along it, how far off the edge and how deep, and how round.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Piece {
    pub from: f32,
    pub to: f32,
    pub out: f32,
    pub deep: f32,
    pub round: f32,
    /// How round the two corners at the edge of the screen are, where that is another thing: what stands in the bar stands in them.
    /// Nothing means as the others.
    pub near: f32,
}

/// One piece of the shape, with what swells out of its inner face.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Floater {
    pub p: Piece,
    pub side: Side,
    /// Its swellings and waves; `thick` is where its inner face is.
    pub rim: Rim,
    /// The dock's, which can have a strength of its own.
    pub own: bool,
}

/// How the bar stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Bar {
    /// One with the frame, which it is a thick side of.
    #[default]
    Framed,
    /// A piece that floats, with what grows out of it.
    One(Piece),
    /// Three of them: the start, the pill and the far end. They only grow, and what hangs on them is them.
    Isles([Piece; 3]),
}
/// How the dock stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tray {
    /// A swell of its side.
    #[default]
    Swell,
    /// Its whole side this much thicker.
    Strip(f32),
    /// A piece that floats.
    Piece(Piece),
}

/// What is not one with the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Apart {
    pub bar: Bar,
    pub dock: Tray,
    /// The volume as a piece of its own, beside whatever is there.
    pub level: Option<Piece>,
    /// Half of what the waves of the music come out from, in the middle of three pieces.
    pub sea: f32,
}

/// The closed line of one piece, or nothing if there is none of it.
pub fn line(s: &Shape, f: &Floater) -> Option<Loop> {
    let p = f.p;
    if p.to - p.from < 1.0 || p.deep <= LEAST {
        return None;
    }
    let length = f.side.length((s.w, s.h));
    let line = f.rim.thick;
    // What hangs from the far end, or reaches it, takes that corner out with it.
    let hung = f.rim.swells.iter().filter(|w| w.to == END && w.deep > LEAST).map(|w| w.deep).fold(0.0, f32::max);
    let mid = (p.from + p.to) / 2.0;
    let waved = f.rim.sea.is_some_and(|(_, w): (f32, [f32; WAVES])| w.iter().any(|v| *v > LEAST));
    let swollen = f.rim.swells.iter().any(|w: &Swell| w.deep > LEAST);
    let inner = if waved || swollen {
        // The waves are measured from the middle of the side; a piece that stands elsewhere has none.
        along(&f.rim, length, (p.to - mid).min(mid - p.from) - p.round - 16.0, true, line, 1.0)
    } else {
        vec![]
    };
    // As `along` has it, out from the inner face.
    let outer = p.out - line;
    let near = if p.near > 0.0 { p.near } else { p.round };
    let mut q: Vec<At> = vec![spot(p.from, outer, near), spot(p.from, 0.0, p.round)];
    q.extend(inner);
    // The corner under a panel that is flush with the end is as round as the panel's own.
    let under = p.round + (30.0 - p.round).max(0.0) * (hung / 60.0).min(1.0);
    q.extend([spot(p.to, hung, under), spot(p.to, outer, near)]);
    let on = |c: At| {
        let (x, y) = f.side.point((s.w, s.h), c.a, line + c.d + c.up);
        at(x, y, c.r * if s.round > 0.0 { s.round } else { 1.0 })
    };
    let mut corners: Vec<Corner> = q.into_iter().map(on).collect();
    // Below and at the left the side is mirrored, and the line would run the frame's way round.
    if matches!(f.side, Side::Bottom | Side::Left) {
        corners.reverse();
    }
    Some(Loop { corners, island: true, own: f.own })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::super::{outline, soften, Around};
    use super::*;

    fn floating(bar: Side) -> Around {
        let (w, h) = (1920.0, 1080.0);
        let len = bar.length((w, h));
        let piece = Piece { from: 10.0, to: len - 10.0, out: 10.0, deep: 44.0, round: 18.0, ..Default::default() };
        let apart = Apart { bar: Bar::One(piece), ..Default::default() };
        Around { w, h, bar, dock: bar.across(), level: Side::Right, square: 1.0, apart, ..Default::default() }
    }
    /// The box around the piece's corners, as far out from its side and as far along it.
    fn reach(a: &Around) -> (f32, f32, f32, f32) {
        let all = outline(&a.shape());
        let piece = all.iter().find(|l| l.island).expect("a piece");
        piece.corners.iter().fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |r, c| {
            let (along, out) = a.bar.of((a.w, a.h), (c.x, c.y));
            (r.0.min(along), r.1.max(along), r.2.min(out), r.3.max(out))
        })
    }
    #[test]
    fn a_floating_piece_grows_what_hangs_on_it_from_its_inner_face() {
        for bar in Side::ALL {
            let a = floating(bar);
            let len = bar.length((a.w, a.h));
            assert_eq!(reach(&a), (10.0, len - 10.0, 10.0, 54.0), "{bar:?}");
            // A panel out of the middle and one at the far end, flush with the end of the piece.
            let b = Around { pill: (400.0, 200.0), end: (300.0, 120.0), ..a };
            assert_eq!(reach(&b), (10.0, len - 10.0, 10.0, 254.0), "{bar:?}");
            let curve = soften(&outline(&b.shape())[1].corners);
            assert!(curve.iter().all(|c| c.from.0.is_finite() && c.to.1.is_finite()), "{bar:?}");
        }
    }
    #[test]
    fn a_panel_on_the_last_island_leaves_it_as_long_as_it_is() {
        for bar in Side::ALL {
            let len = bar.length((1920.0, 1080.0));
            let piece = |from, to| Piece { from, to, out: 10.0, deep: 44.0, round: 18.0, ..Default::default() };
            let at = |long: f32, deep: f32| {
                let a = Around { end: (long, deep), ..floating(bar) };
                Around { apart: Apart { bar: Bar::Isles([piece(10.0, 80.0), piece(300.0, 400.0), piece(len - 490.0, len - 10.0)]), ..a.apart }, ..a }
            };
            let last = |a: &Around| outline(&a.shape()).into_iter().filter(|l| l.island).nth(2).expect("the last piece").corners;
            let out = |a: &Around| last(a).iter().map(|c| bar.of((a.w, a.h), (c.x, c.y))).collect::<Vec<_>>();
            // Its own inner corner stays where the bar ends, and what hangs there begins at its own.
            let all = out(&at(300.0, 200.0));
            assert!(all.iter().any(|c| (c.0 - (len - 490.0)).abs() < 0.1 && (c.1 - 54.0).abs() < 0.1), "{bar:?} {all:?}");
            assert!(all.iter().any(|c| (c.0 - (len - 310.0)).abs() < 0.1 && (c.1 - 254.0).abs() < 0.1), "{bar:?} {all:?}");
            // At every depth the step goes over into none, without a jump.
            for deep in [5.0, 20.0, 60.0, 200.0] {
                let all = out(&at(480.0 - 2.1, deep));
                assert!(all.iter().all(|c| !(len - 486.0..len - 11.0).contains(&c.0)), "{bar:?} {deep} {all:?}");
                assert!(soften(&last(&at(480.0 - 2.1, deep))).iter().all(|c| c.from.0.is_finite() && c.to.1.is_finite()));
            }
        }
    }
    #[test]
    fn a_floating_line_runs_the_other_way_round_than_the_opening() {
        // Or the fill of the frame would make a hole of it.
        for bar in Side::ALL {
            let turn = |p: &[Corner]| (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>();
            let all = outline(&floating(bar).shape());
            assert!(turn(&all[0].corners) > 0.0 && turn(&all[1].corners) < 0.0, "{bar:?}");
        }
    }
}
