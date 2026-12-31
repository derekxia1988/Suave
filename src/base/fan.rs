//! Where the files of the Downloads stack stand when they fan out of the dock, or lie in a grid, how they come out one after
//! another, and the sheets of its icon. Nothing here asks Windows.
use super::rect::{rect, Rect};
use super::side::{Screen, Side};
use crate::motion::{lerp, Spring};

/// The height of the capsule of a file, and of the round picture at one end of it.
pub const TALL: f32 = 46.0;
pub const PICTURE: f32 = 36.0;
/// The most there is in one: twelve files and the folder.
pub const MOST: usize = 13;
/// From one capsule to the next, as made and as close as they may come.
const PITCH: f32 = 53.0;
const CLOSEST: f32 = 50.0;
/// From the face of the dock to the first.
const LIFT: f32 = 14.0;
/// Clear of the ends of the screen.
const AIR: f32 = 8.0;
/// How far the last of a full fan has bent away from the first.
const BEND: f32 = 60.0;

/// Where a fan comes from, and what it has to keep clear of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub side: Side,
    pub screen: Screen,
    /// The middle of the icon, along the dock.
    pub icon: f32,
    /// The inner face of the dock, out from its side.
    pub face: f32,
    /// What is taken at each side of the screen, in the order of `Side`.
    pub taken: [f32; 4],
}

/// The middle of each capsule from the top of the screen, from the first to the last, or nothing if so many do not fit.
fn heights(g: &Ground, n: usize) -> Option<Vec<f32>> {
    let half = TALL / 2.0;
    let (top, bottom) = (g.taken[Side::Top as usize] + AIR + half, g.screen.1 - g.taken[Side::Bottom as usize] - AIR - half);
    let (first, up, room) = match g.side {
        Side::Bottom => (g.screen.1 - g.face - LIFT - half, true, g.screen.1 - g.face - LIFT - half - top),
        Side::Top => (g.face + LIFT + half, false, bottom - (g.face + LIFT + half)),
        Side::Left | Side::Right => {
            let at = g.icon.clamp(top, bottom.max(top));
            (at, at >= g.screen.1 / 2.0, bottom - top)
        }
    };
    if n == 0 || room < 0.0 {
        return None;
    }
    let steps = (n - 1) as f32;
    let pitch = if steps > 0.0 { PITCH.min(room / steps) } else { PITCH };
    if pitch < CLOSEST {
        return None;
    }
    // Beside an upright dock they begin level with the icon, and move along only as far as the screen makes them.
    let first = match g.side {
        Side::Left | Side::Right if up => first.max(top + steps * pitch),
        Side::Left | Side::Right => first.min(bottom - steps * pitch),
        _ => first,
    };
    let to = if up { -1.0 } else { 1.0 };
    Some((0..n).map(|k| (first + to * k as f32 * pitch).round()).collect())
}
/// Is there room for so many in a fan?
pub fn fits(g: &Ground, n: usize) -> bool {
    heights(g, n).is_some()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fan {
    /// The capsules, the one nearest the dock first.
    pub tiles: Vec<Rect>,
    /// The names stand at the left of the pictures.
    pub left: bool,
}
/// Capsules of these widths, one above the other in a soft curve out of the icon.
pub fn fan(g: &Ground, widths: &[f32]) -> Option<Fan> {
    let ys = heights(g, widths.len())?;
    let half = TALL / 2.0;
    let (low, high) = (g.taken[Side::Left as usize] + AIR, g.screen.0 - g.taken[Side::Right as usize] - AIR);
    let widest = widths.iter().copied().fold(TALL, f32::max);
    // Where the picture of the first stands, and on which side of the pictures the names are.
    let (x, left) = match g.side {
        Side::Left => (g.face + LIFT + half, false),
        Side::Right => (g.screen.0 - g.face - LIFT - half, true),
        Side::Top | Side::Bottom => {
            let x = g.icon.clamp(low + half, (high - half).max(low + half));
            (x, x + half - widest >= low || x - half + widest > high)
        }
    };
    // It bends away from an upright dock, and beside a lying one away from the names.
    let toward = match g.side {
        Side::Left => 1.0,
        Side::Right => -1.0,
        _ if left => 1.0,
        _ => -1.0,
    };
    let room = match g.side {
        Side::Left => high - (x - half + widest),
        Side::Right => x + half - widest - low,
        _ if left => high - (x + half),
        _ => x - half - low,
    };
    let bend = BEND.min(room).max(0.0);
    let tiles = widths.iter().zip(ys).enumerate().map(|(k, (w, y))| {
        let t = k as f32 / (MOST - 1) as f32;
        let c = x + toward * bend * t * t;
        let from = if left { c + half - w } else { c - half };
        rect(from.clamp(low, (high - w).max(low)).round(), y - half, *w, TALL)
    });
    Some(Fan { tiles: tiles.collect(), left })
}
/// The middle of the round picture of a capsule.
pub fn picture_at(r: Rect, left: bool) -> (f32, f32) {
    (if left { r.right() - r.h / 2.0 } else { r.x + r.h / 2.0 }, r.cy())
}
/// Where the drops come out of: just beyond the face of the dock, at the icon.
pub fn source(g: &Ground) -> (f32, f32) {
    g.side.point(g.screen, g.icon, g.face + TALL * 0.3 + 1.0)
}
/// A capsule on its way, `s` of it: a drop at first, which travels from `from` and draws out into its name.
pub fn grown(to: Rect, left: bool, from: (f32, f32), s: f32) -> Rect {
    let h = TALL * lerp(0.6, 1.0, s);
    let w = h + (to.w - h) * s;
    let end = picture_at(to, left);
    let (cx, cy) = (lerp(from.0, end.0, s), lerp(from.1, end.1, s));
    rect(if left { cx + h / 2.0 - w } else { cx - h / 2.0 }, cy - h / 2.0, w, h)
}

/// One place of the grid: a picture with its name under it.
pub const CELL: (f32, f32) = (116.0, 92.0);
/// Air around the grid, and below it only a little, as in the other things that swell out of the dock.
const EDGE: f32 = 12.0;
const FOOT: f32 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// From the upper left corner of the bud, row by row.
    pub cells: Vec<Rect>,
    pub wide: f32,
    pub deep: f32,
    pub across: usize,
}
/// `n` places within `wide` and `deep`: four in a row, or more where it would be too deep.
pub fn grid(n: usize, wide: f32, deep: f32) -> Grid {
    let n = n.clamp(1, MOST);
    let most = (((wide - 2.0 * EDGE) / CELL.0) as usize).max(1);
    let tall = |across: usize| EDGE + n.div_ceil(across) as f32 * CELL.1 + FOOT;
    let across = (4.min(most)..=most).find(|a| tall(*a) <= deep).unwrap_or(most).min(n);
    let cells = (0..n).map(|k| rect(EDGE + (k % across) as f32 * CELL.0, EDGE + (k / across) as f32 * CELL.1, CELL.0, CELL.1)).collect();
    Grid { cells, wide: 2.0 * EDGE + across as f32 * CELL.0, deep: tall(across), across }
}

/// So long after one capsule the next one comes.
pub const APART: f32 = 0.015;
const SPEED: f32 = 30.0;
/// The capsules on their springs. They come out one after another, and go back together.
#[derive(Clone, Default)]
pub struct Stagger {
    pub tiles: Vec<Spring>,
    since: f32,
    out: bool,
}
impl Stagger {
    /// So many of them are meant to be out; none sends them back.
    pub fn want(&mut self, n: usize) {
        if n > 0 {
            if !self.out {
                self.since = 0.0;
            }
            self.tiles.resize(n, Spring::unit(0.0, SPEED));
        }
        self.out = n > 0;
    }
    /// Are they meant to be out?
    pub fn out(&self) -> bool {
        self.out
    }
    /// Let `dt` seconds pass.
    pub fn step(&mut self, dt: f32) {
        for (k, s) in self.tiles.iter_mut().enumerate() {
            if !self.out {
                s.go(0.0);
            } else if self.since >= k as f32 * APART {
                s.go(1.0);
            }
            s.step(dt);
        }
        if self.out {
            self.since += dt;
        } else if !self.moving() {
            self.tiles.clear();
        }
    }
    /// Is one on its way, or still to set out?
    pub fn moving(&self) -> bool {
        self.tiles.iter().any(|s| s.moving() || self.out && s.goal == 0.0 || !self.out && s.x > 0.0)
    }
}

/// The corners of a sheet of this size about `c`, turned by so many degrees, in order around it.
pub fn turned(c: (f32, f32), w: f32, h: f32, degrees: f32) -> [(f32, f32); 4] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [(-w, -h), (-w, h), (w, h), (w, -h)].map(|(x, y)| (c.0 + (x * cos - y * sin) / 2.0, c.1 + (x * sin + y * cos) / 2.0))
}

/// A name of which `keep` letters are left, taken out of its middle, so that how it begins and what kind it is stay readable.
pub fn shortened(name: &str, keep: usize) -> String {
    let all: Vec<char> = name.chars().collect();
    if all.len() <= keep {
        return name.to_owned();
    }
    let ending = name.rsplit_once('.').map_or(0, |(_, e)| e.chars().count() + 1);
    let tail = (keep / 3).max(if ending <= 8 { ending + 2 } else { 0 }).min(keep.saturating_sub(1));
    let head: String = all[..keep - tail].iter().collect();
    let tail: String = all[all.len() - tail..].iter().collect();
    format!("{}\u{2026}{}", head.trim_end(), tail.trim_start())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// A dock along each side of a screen with a bar across from it, and the icon near its end or in its middle.
    fn grounds(screen: Screen) -> Vec<Ground> {
        let mut all = vec![];
        for side in Side::ALL {
            let long = side.length(screen);
            for icon in [40.0, long * 0.3, long * 0.5, long * 0.7, long - 40.0] {
                let mut taken = [10.0; 4];
                taken[side.across() as usize] = 44.0;
                taken[side as usize] = 70.0;
                all.push(Ground { side, screen, icon, face: 70.0, taken });
            }
        }
        all
    }
    fn widths(n: usize) -> Vec<f32> {
        (0..n).map(|k| 120.0 + (k * 37 % 160) as f32).collect()
    }
    fn within(g: &Ground, r: Rect) -> bool {
        let t = g.taken;
        r.x >= t[3] - 0.5 && r.y >= t[0] - 0.5 && r.right() <= g.screen.0 - t[1] + 0.5 && r.bottom() <= g.screen.1 - t[2] + 0.5
    }

    #[test]
    fn a_fan_stays_on_the_screen_and_off_the_dock_at_every_side() {
        for screen in [(1920.0, 1080.0), (1536.0, 864.0), (2560.0, 1440.0)] {
            for g in grounds(screen) {
                for n in [2, 7, MOST] {
                    let f = fan(&g, &widths(n)).unwrap_or_else(|| panic!("no room on {screen:?} for {n}: {g:?}"));
                    assert_eq!(f.tiles.len(), n);
                    for (r, w) in f.tiles.iter().zip(widths(n)) {
                        assert!(within(&g, *r) && r.w == w && r.h == TALL, "{g:?} {r:?}");
                    }
                    // One above the other from the dock on, without lying on each other.
                    let apart = f.tiles.windows(2).map(|w| (w[0].y - w[1].y).abs());
                    assert!(apart.clone().all(|d| d >= CLOSEST - 1.0 && d <= PITCH + 1.0), "{g:?} {:?}", apart.collect::<Vec<_>>());
                    let up = f.tiles[0].y > f.tiles[1].y;
                    assert!(f.tiles.windows(2).all(|w| (w[0].y > w[1].y) == up), "{g:?}");
                    match g.side {
                        Side::Bottom => assert!(up && f.tiles[0].bottom() <= screen.1 - g.face, "{g:?}"),
                        Side::Top => assert!(!up && f.tiles[0].y >= g.face, "{g:?}"),
                        Side::Left => assert!(!f.left && f.tiles.iter().all(|r| r.x >= g.face), "{g:?}"),
                        Side::Right => assert!(f.left && f.tiles.iter().all(|r| r.right() <= screen.0 - g.face), "{g:?}"),
                    }
                }
            }
        }
    }
    #[test]
    fn it_bends_softly_away_and_the_names_keep_their_side() {
        let g = Ground { side: Side::Bottom, screen: (1920.0, 1080.0), icon: 1200.0, face: 70.0, taken: [44.0, 0.0, 70.0, 0.0] };
        let f = fan(&g, &widths(MOST)).expect("room");
        let pictures: Vec<f32> = f.tiles.iter().map(|r| picture_at(*r, f.left).0).collect();
        assert!(f.left && pictures[0] == 1200.0 && pictures[MOST - 1] == 1260.0, "{pictures:?}");
        // Ever more, and never back.
        assert!(pictures.windows(3).all(|w| w[1] >= w[0] && w[2] - w[1] >= w[1] - w[0] - 1.0), "{pictures:?}");
        // At the left end of the screen the names go to the right, and it bends to the left while there is room.
        let f = fan(&Ground { icon: 60.0, ..g }, &widths(MOST)).expect("room");
        assert!(!f.left && f.tiles.iter().all(|r| r.x >= 8.0), "{f:?}");
        // At the right end there is no room to bend: it stands straight.
        let f = fan(&Ground { icon: 1890.0, ..g }, &widths(MOST)).expect("room");
        assert!(f.left && f.tiles.iter().all(|r| r.right() == f.tiles[0].right()), "{f:?}");
    }
    #[test]
    fn a_small_screen_has_no_room_for_a_full_fan() {
        // As on a screen of 1280 by 720: over a lying dock there is no room, beside an upright one there is just enough.
        for g in grounds((1280.0, 720.0)) {
            assert_eq!(fits(&g, MOST), g.side.upright(), "{g:?}");
            assert_eq!(fan(&g, &widths(MOST)).is_some(), g.side.upright(), "{g:?}");
            assert!(fits(&g, 6), "{g:?}");
        }
        assert!(grounds((1024.0, 600.0)).iter().all(|g| !fits(g, MOST)));
        assert!(!fits(&grounds((1920.0, 1080.0))[0], 0));
        assert!(!fits(&Ground { side: Side::Bottom, screen: (400.0, 100.0), icon: 50.0, face: 70.0, taken: [40.0; 4] }, 1));
    }
    #[test]
    fn a_drop_begins_clear_of_the_dock_and_ends_in_its_place() {
        for g in grounds((1920.0, 1080.0)) {
            let f = fan(&g, &widths(MOST)).expect("room");
            for to in f.tiles.iter().copied() {
                assert_eq!(grown(to, f.left, source(&g), 1.0), to);
                let drop = grown(to, f.left, source(&g), 0.0);
                assert!((drop.w - drop.h).abs() < 0.01, "a circle at first: {drop:?}");
                for k in 0..=20 {
                    let r = grown(to, f.left, source(&g), k as f32 / 20.0);
                    let (_, out) = g.side.of(g.screen, picture_at(r, f.left));
                    assert!(out - r.h / 2.0 > g.face, "{g:?} {k} {r:?}");
                }
            }
        }
    }
    #[test]
    fn the_grid_fits_the_room_it_has() {
        for n in 1..=MOST {
            for (wide, deep) in [(1860.0, 900.0), (1180.0, 560.0), (700.0, 300.0), (420.0, 500.0)] {
                let g = grid(n, wide, deep);
                assert_eq!(g.cells.len(), n);
                assert!(g.wide <= wide && g.deep <= deep, "{n} {wide} {deep}: {} {}", g.wide, g.deep);
                assert!(g.cells.iter().all(|c| c.x >= 0.0 && c.right() <= g.wide && c.bottom() <= g.deep));
                for (k, a) in g.cells.iter().enumerate() {
                    assert!(g.cells[k + 1..].iter().all(|b| b.x >= a.right() || b.y >= a.bottom()), "{n}: {a:?} lies on another");
                }
            }
        }
        assert_eq!((grid(13, 1860.0, 900.0).across, grid(13, 700.0, 300.0).across, grid(2, 1860.0, 900.0).across), (4, 5, 2));
        assert_eq!(grid(13, 1860.0, 900.0).wide, 488.0);
    }
    #[test]
    fn they_come_one_after_another_and_none_swings_past() {
        let mut s = Stagger::default();
        assert!(!s.moving() && !s.out());
        s.want(5);
        assert!(s.moving());
        s.step(0.001);
        assert!(s.tiles[0].x > 0.0 && s.tiles[1].goal == 0.0);
        let dt = 1.0 / 180.0;
        let mut began = [None; 5];
        for frame in 0..200 {
            for (k, t) in s.tiles.iter().enumerate() {
                assert!((0.0..=1.0).contains(&t.x), "{k} {}", t.x);
                if t.goal == 1.0 && began[k].is_none() {
                    began[k] = Some(frame);
                }
            }
            assert!(s.tiles.windows(2).all(|w| w[0].x >= w[1].x), "the ones nearer the dock are ahead");
            s.step(dt);
        }
        assert!(!s.moving() && s.tiles.iter().all(|t| t.x == 1.0));
        let began: Vec<i32> = began.into_iter().flatten().collect();
        assert!(began.len() == 5 && began.windows(2).all(|w| (1..=4).contains(&(w[1] - w[0]))), "{began:?}");
        // One more while they are out comes by itself.
        s.want(6);
        assert!(s.moving() && s.tiles[5].x == 0.0 && s.tiles[0].x == 1.0);
        // Back together, and then nothing is left.
        s.want(0);
        for _ in 0..200 {
            s.step(dt);
            assert!(s.tiles.iter().all(|t| (0.0..=1.0).contains(&t.x)));
        }
        assert!(s.tiles.is_empty() && !s.moving());
    }
    #[test]
    fn a_sheet_keeps_its_size_as_it_turns() {
        assert_eq!(turned((10.0, 10.0), 4.0, 6.0, 0.0), [(8.0, 7.0), (8.0, 13.0), (12.0, 13.0), (12.0, 7.0)]);
        let t = turned((0.0, 0.0), 30.0, 40.0, 11.0);
        let side = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        assert!((side(t[0], t[1]) - 40.0).abs() < 0.01 && (side(t[1], t[2]) - 30.0).abs() < 0.01);
    }
    #[test]
    fn a_long_name_loses_its_middle() {
        assert_eq!(shortened("notes.txt", 20), "notes.txt");
        assert_eq!(shortened("Tickets for the train to Lisbon, both ways.pdf", 20), "Tickets for th\u{2026}ys.pdf");
        assert_eq!(shortened("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}", 6).chars().count(), 7);
        for keep in 1..30 {
            assert!(shortened("a very long name indeed.tar.gz", keep).chars().count() <= keep + 1);
        }
    }
}
