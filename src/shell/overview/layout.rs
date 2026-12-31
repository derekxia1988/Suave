//! Where everything in the overview of all desktops goes, what is under a point, and what a move or a removed desktop does to the
//! windows. No Windows in it. Lengths are in units, seen from the upper left corner of the screen.
use crate::base::rect::{rect, Rect};
use crate::motion::lerp;

/// Beside the miniatures, above and below them.
pub const AIR: f32 = 40.0;
pub const TOP: f32 = 28.0;
/// Between two miniatures.
pub const GAP: f32 = 32.0;
/// Under each of them, for its name.
pub const LABEL: f32 = 40.0;
/// The button that makes a new desktop.
pub const PLUS: (f32, f32) = (168.0, 40.0);
/// However few there are, a desktop has to look like a small one.
const MOST: f32 = 0.6;
/// What a cross that closes can be hit by.
pub const CROSS: f32 = 30.0;

/// A window as the overview knows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub h: isize,
    /// `None` for what is shown on every desktop.
    pub desk: Option<usize>,
    /// Where it is on the screen.
    pub at: Rect,
    /// Where it rests while all desktops are seen, for one that is not seen where it is: it waits beside the screen on a ribbon, or
    /// stands before those that do.
    pub rest: Option<Rect>,
    /// Clicks go through it.
    pub through: bool,
    pub title: String,
    /// Whose it is, for its picture.
    pub app: String,
}
impl Win {
    pub fn on(&self, desk: usize) -> bool {
        self.desk.is_none_or(|d| d == desk)
    }
    pub fn rest(&self) -> Rect {
        self.rest.unwrap_or(self.at)
    }
    /// Where it is seen while all desktops come out, from 0 where one is the screen to 1 where all of them are.
    pub fn shown(&self, q: f32) -> Rect {
        let (a, b) = (self.at, self.rest());
        rect(lerp(a.x, b.x, q), lerp(a.y, b.y, q), lerp(a.w, b.w, q), lerp(a.h, b.h, q))
    }
}

/// Windows of a ribbon, in their order, side by side and shrunk until all of them are in `room`. Those that wait beside the screen stand
/// behind the ones that are seen, where nobody could see or click them.
pub fn side_by_side(all: &[Rect], gap: f32, room: Rect) -> Vec<Rect> {
    let wide = all.iter().map(|r| r.w).sum::<f32>() + gap * all.len().saturating_sub(1) as f32;
    let k = (room.w / wide.max(1.0)).min(1.0);
    let top = all.iter().map(|r| r.y).fold(f32::MAX, f32::min);
    let middle = (top + all.iter().map(|r| r.bottom()).fold(top, f32::max)) / 2.0;
    let mut x = room.x + (room.w - wide * k) / 2.0;
    all.iter()
        .map(|r| {
            let at = rect(x, middle + (r.y - middle) * k, r.w * k, r.h * k);
            x += (r.w + gap) * k;
            at
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub cells: Vec<Rect>,
    pub plus: Rect,
    pub cols: usize,
}

/// How much of each side of the screen is taken: top, right, bottom and left.
pub type Taken = [f32; 4];

/// `n` miniatures of the screen, as large as there is room for between the bar and the frame, in rows that are centred, and the
/// button for one more below them. Everything begins on a whole unit.
pub fn grid(screen: (f32, f32), [above, right, below, left]: Taken, n: usize) -> Grid {
    let n = n.max(1);
    let (w, h) = screen;
    let aspect = w / h;
    let room = (w - left - right - 2.0 * AIR, h - above - below - 2.0 * TOP - GAP - PLUS.1);
    let wide = |cols: usize| {
        let rows = n.div_ceil(cols) as f32;
        let across = (room.0 - (cols - 1) as f32 * GAP) / cols as f32;
        let down = ((room.1 - rows * LABEL - (rows - 1.0) * GAP) / rows) * aspect;
        across.min(down).min(w * MOST).floor().max(16.0)
    };
    // Of those that are as large, the one that leaves the fewest places empty, and then the one with more in a row.
    let empty = |cols: usize| n.div_ceil(cols) * cols - n;
    let better = |a: usize, b: usize| wide(a).total_cmp(&wide(b)).then(empty(b).cmp(&empty(a))).then(a.cmp(&b));
    let cols = (1..=n).max_by(|a, b| better(*a, *b)).unwrap_or(1);
    let cw = wide(cols);
    let ch = (cw / aspect).floor();
    let rows = n.div_ceil(cols);
    let tall = rows as f32 * (ch + LABEL) + (rows - 1) as f32 * GAP + GAP + PLUS.1;
    let top = (above + TOP + ((h - below - TOP) - (above + TOP) - tall) / 2.0).floor();
    let cells = (0..n)
        .map(|i| {
            let (row, col) = (i / cols, i % cols);
            let here = (n - row * cols).min(cols) as f32;
            let x = ((left - right + w - here * cw - (here - 1.0) * GAP) / 2.0).round();
            rect(x + col as f32 * (cw + GAP), top + row as f32 * (ch + LABEL + GAP), cw, ch)
        })
        .collect();
    let plus = rect(((left - right + w - PLUS.0) / 2.0).round(), top + tall - PLUS.1, PLUS.0, PLUS.1);
    Grid { cells, plus, cols }
}

/// Where a window of the screen is in the miniature `cell`.
pub fn small(cell: Rect, screen: f32, at: Rect) -> Rect {
    let k = cell.w / screen;
    rect(cell.x + at.x * k, cell.y + at.y * k, at.w * k, at.h * k)
}
/// The part of `a` that is within `b`.
pub fn within(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    rect(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    Desk(usize),
    /// A window, on the miniature of this desktop.
    Window(isize, usize),
    Close(isize, usize),
    Remove(usize),
    Add,
}
/// What the pointer is on: a desktop, and a window on it.
pub type Over = (Option<usize>, Option<isize>);
pub fn over(z: Option<Zone>) -> Over {
    match z {
        Some(Zone::Desk(i) | Zone::Remove(i)) => (Some(i), None),
        Some(Zone::Window(h, i) | Zone::Close(h, i)) => (Some(i), Some(h)),
        Some(Zone::Add) | None => (None, None),
    }
}

/// The cross of a desktop sits on its upper left corner, the one of a window inside its upper right one, so that the two never
/// meet. Their middles.
pub fn remove_at(cell: Rect) -> (f32, f32) {
    (cell.x + 6.0, cell.y + 6.0)
}
pub fn close_at(win: Rect, cell: Rect) -> (f32, f32) {
    let seen = within(win, cell);
    ((seen.right() - 18.0).max(seen.x + 4.0), (seen.y + 18.0).min(cell.bottom() - 4.0))
}
fn cross(c: (f32, f32)) -> Rect {
    rect(c.0 - CROSS / 2.0, c.1 - CROSS / 2.0, CROSS, CROSS)
}

/// Everything that can be pointed at, as it is painted: what comes later lies on top. The crosses are only there for what is
/// pointed at already (`on`). `cells` and `plus` as they are seen; `screen` is the width of the screen.
pub fn zones(cells: &[Rect], plus: Rect, screen: f32, wins: &[Win], on: Over) -> Vec<(Zone, Rect)> {
    // The name below a miniature is a part of it.
    let mut all: Vec<(Zone, Rect)> = cells.iter().enumerate().map(|(i, c)| (Zone::Desk(i), Rect { h: c.h + LABEL, ..*c })).collect();
    for (i, c) in cells.iter().enumerate() {
        // The list has the front one first.
        for w in wins.iter().rev().filter(|w| w.on(i) && !w.through) {
            let r = within(small(*c, screen, w.rest()), *c);
            if r.w > 0.0 && r.h > 0.0 {
                all.push((Zone::Window(w.h, i), r));
            }
        }
    }
    all.push((Zone::Add, plus));
    if let (Some(i), h) = on {
        if let Some(c) = cells.get(i) {
            if let Some(w) = wins.iter().find(|w| Some(w.h) == h && w.on(i)) {
                all.push((Zone::Close(w.h, i), cross(close_at(small(*c, screen, w.rest()), *c))));
            }
            if cells.len() > 1 {
                all.push((Zone::Remove(i), cross(remove_at(*c))));
            }
        }
    }
    all
}
pub fn hit(zones: &[(Zone, Rect)], x: f32, y: f32) -> Option<Zone> {
    zones.iter().rev().find(|z| z.1.has(x, y)).map(|z| z.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onto {
    To(usize),
    /// Onto the button: to a desktop that is made for it.
    New,
}
/// Where a window from the miniature `from` goes when it is let go here. A little beside a miniature still counts.
pub fn drop_at(cells: &[Rect], plus: Rect, x: f32, y: f32, from: usize) -> Option<Onto> {
    if plus.inset(-12.0, -12.0).has(x, y) {
        return Some(Onto::New);
    }
    let near = |c: &Rect| c.inset(-GAP / 2.0, -GAP / 2.0).has(x, y);
    cells.iter().position(near).filter(|i| *i != from).map(Onto::To)
}

/// The desktop an arrow leads to: across within the order, down and up a row, and never outside.
pub fn step(n: usize, cols: usize, from: usize, across: i32, down: i32) -> usize {
    if n == 0 {
        return 0;
    }
    let (from, cols) = (from.min(n - 1) as i32, cols.max(1) as i32);
    let to = from + across + down * cols;
    if down > 0 && to >= n as i32 {
        // The last row may be shorter than the others.
        return if from / cols < (n as i32 - 1) / cols { n - 1 } else { from as usize };
    }
    if to < 0 || to >= n as i32 {
        from as usize
    } else {
        to as usize
    }
}
/// The next window of a desktop after `at`, front to back and around.
pub fn cycle(wins: &[Win], desk: usize, at: Option<isize>, by: i32) -> Option<isize> {
    let all: Vec<isize> = wins.iter().filter(|w| w.on(desk) && !w.through).map(|w| w.h).collect();
    let n = all.len() as i32;
    let next = match all.iter().position(|h| Some(*h) == at) {
        Some(i) => (i as i32 + by).rem_euclid(n.max(1)),
        None if by < 0 => n - 1,
        None => 0,
    };
    all.get(next.max(0) as usize).copied()
}

/// Windows gives the windows of a removed desktop to the one before it, the first one's to the second.
pub fn heir(gone: usize) -> usize {
    gone.saturating_sub(1)
}
/// Take desktop `gone` out of `n`. Says how many there are and which one is shown.
pub fn removed(wins: &mut [Win], n: usize, now: usize, gone: usize) -> (usize, usize) {
    if n < 2 || gone >= n {
        return (n, now);
    }
    // Counted without the one that goes, the neighbour has the same place for every one but the first.
    for d in wins.iter_mut().filter_map(|w| w.desk.as_mut()) {
        if *d == gone {
            *d = heir(gone);
        } else if *d > gone {
            *d -= 1;
        }
    }
    let now = if now == gone {
        heir(gone)
    } else if now > gone {
        now - 1
    } else {
        now
    };
    (n - 1, now)
}
/// Move a window to another desktop. It lies in front of those that are there.
pub fn moved(wins: &mut Vec<Win>, h: isize, to: usize) {
    if let Some(i) = wins.iter().position(|w| w.h == h) {
        let mut w = wins.remove(i);
        w.desk = w.desk.map(|_| to);
        wins.insert(0, w);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const SCREEN: (f32, f32) = (1920.0, 1080.0);
    const TOP_BAR: Taken = [44.0, 10.0, 10.0, 10.0];
    fn win(h: isize, desk: Option<usize>, at: Rect) -> Win {
        Win { h, desk, at, ..Default::default() }
    }

    #[test]
    fn every_miniature_is_on_the_screen_and_none_on_another() {
        for screen in [SCREEN, (1280.0, 720.0), (3440.0, 1440.0), (1080.0, 1920.0)] {
            for n in 1..=20 {
                let g = grid(screen, TOP_BAR, n);
                assert_eq!(g.cells.len(), n);
                for (i, c) in g.cells.iter().enumerate() {
                    assert!(c.x >= 10.0 && c.right() <= screen.0 - 10.0 && c.y >= 44.0 && c.bottom() + LABEL <= g.plus.y, "{screen:?} {n}: {c:?}");
                    assert_eq!((c.x.fract(), c.y.fract(), c.w.fract(), c.h.fract()), (0.0, 0.0, 0.0, 0.0));
                    assert!((c.w / c.h - screen.0 / screen.1).abs() < 0.05, "{n}: {c:?}");
                    for d in &g.cells[i + 1..] {
                        let apart = within(*c, *d);
                        assert!(apart.w == 0.0 || apart.h == 0.0, "{n}: {c:?} {d:?}");
                    }
                }
                assert!(g.plus.bottom() <= screen.1 - 10.0, "{screen:?} {n}");
            }
        }
    }
    #[test]
    fn the_miniatures_keep_clear_of_the_bar_on_any_side() {
        for side in 0..4 {
            let mut taken = [10.0; 4];
            taken[side] = 56.0;
            for screen in [SCREEN, (1280.0, 720.0)] {
                for n in 1..=12 {
                    let g = grid(screen, taken, n);
                    let [above, right, below, left] = taken;
                    for c in g.cells.iter().chain([&g.plus]) {
                        assert!(c.x >= left && c.right() <= screen.0 - right && c.y >= above && c.bottom() <= screen.1 - below, "{side} {screen:?} {n}: {c:?}");
                    }
                    // In the middle of what is open.
                    let middle = (left + screen.0 - right) / 2.0;
                    assert!((g.plus.cx() - middle).abs() <= 0.5, "{side}: {:?}", g.plus);
                }
            }
        }
    }
    #[test]
    fn the_grid_is_as_large_as_it_can_be_and_even() {
        let one = grid(SCREEN, TOP_BAR, 1);
        assert_eq!((one.cols, one.cells[0].cx()), (1, 960.0));
        assert!(one.cells[0].w <= 0.6 * 1920.0);
        for (n, cols) in [(2, 2), (3, 2), (4, 2), (5, 3), (9, 3), (10, 4)] {
            assert_eq!(grid(SCREEN, TOP_BAR, n).cols, cols, "{n}");
        }
        let g = grid(SCREEN, TOP_BAR, 5);
        assert_eq!(g.cells[1].x - g.cells[0].right(), GAP);
        assert_eq!(g.cells[3].y - g.cells[0].bottom(), LABEL + GAP);
        // The shorter last row is in the middle.
        assert!((g.cells[3].x + g.cells[4].right() - 1920.0).abs() <= 1.0);
    }
    #[test]
    fn a_window_is_where_it_really_is_only_smaller() {
        let cell = rect(100.0, 200.0, 480.0, 270.0);
        assert_eq!(small(cell, 1920.0, rect(0.0, 0.0, 1920.0, 1080.0)), cell);
        assert_eq!(small(cell, 1920.0, rect(960.0, 44.0, 400.0, 200.0)), rect(340.0, 211.0, 100.0, 50.0));
    }
    #[test]
    fn a_ribbon_is_laid_out_side_by_side_where_all_of_it_is_seen() {
        let room = rect(22.0, 0.0, 1876.0, 1080.0);
        // Two that are seen and three that wait behind them, as they stand on the screen, in the order of the ribbon.
        let half = rect(0.0, 54.0, 929.0, 1016.0);
        let all = [half; 5];
        let laid = side_by_side(&all, 10.0, room);
        assert!(laid.iter().all(|r| r.x >= room.x - 0.5 && r.right() <= room.right() + 0.5 && r.w > 300.0), "{laid:?}");
        assert!(laid.windows(2).all(|p| p[1].x > p[0].right()), "none lies over another: {laid:?}");
        assert!((laid[0].w / laid[0].h - half.w / half.h).abs() < 0.001 && (laid[0].cy() - half.cy()).abs() < 0.5, "no picture is stretched");
        // What fits is not made smaller.
        let few = side_by_side(&all[..2], 10.0, room);
        assert_eq!((few[0].w, few[0].y, few[1].x - few[0].right()), (929.0, 54.0, 10.0));
        assert!(side_by_side(&[], 10.0, room).is_empty());
        // Half way there, it is half way between the two.
        let w = Win { at: half, rest: Some(laid[4]), ..Default::default() };
        let near = |a: Rect, b: Rect| (a.x - b.x).abs() + (a.y - b.y).abs() + (a.w - b.w).abs() + (a.h - b.h).abs() < 0.01;
        assert!(near(w.shown(0.0), half) && near(w.shown(1.0), laid[4]));
        assert!((w.shown(0.5).x - (half.x + laid[4].x) / 2.0).abs() < 0.01);
        // It is pointed at where it rests.
        let g = grid(SCREEN, TOP_BAR, 1);
        let at = small(g.cells[0], 1920.0, laid[4]);
        let wins = [Win { h: 7, desk: Some(0), at: half, rest: Some(laid[4]), ..Default::default() }];
        assert_eq!(hit(&zones(&g.cells, g.plus, 1920.0, &wins, (None, None)), at.cx(), at.cy()), Some(Zone::Window(7, 0)));
    }
    #[test]
    fn what_is_on_top_is_hit_and_the_crosses_only_where_the_pointer_is() {
        let g = grid(SCREEN, TOP_BAR, 2);
        let wins = [win(2, Some(0), rect(0.0, 44.0, 960.0, 1026.0)), win(1, Some(0), rect(0.0, 44.0, 1920.0, 1026.0)), win(3, None, rect(1500.0, 500.0, 300.0, 300.0))];
        let at = |on, x: f32, y: f32| hit(&zones(&g.cells, g.plus, 1920.0, &wins, on), x, y);
        let (a, b) = (g.cells[0], g.cells[1]);
        // The window in front covers the left half of the one behind it.
        assert_eq!(at((None, None), a.x + a.w * 0.25, a.cy()), Some(Zone::Window(2, 0)));
        assert_eq!(at((None, None), a.x + a.w * 0.6, a.cy()), Some(Zone::Window(1, 0)));
        // One that is shown on every desktop is on both.
        let small3 = small(b, 1920.0, wins[2].at);
        assert_eq!(at((None, None), small3.cx(), small3.cy()), Some(Zone::Window(3, 1)));
        assert_eq!(at((None, None), b.x + 20.0, b.cy()), Some(Zone::Desk(1)));
        assert_eq!(at((None, None), g.plus.cx(), g.plus.cy()), Some(Zone::Add));
        assert_eq!(at((None, None), 5.0, 500.0), None);
        let cross = close_at(small(a, 1920.0, wins[0].at), a);
        assert_eq!(at((None, None), cross.0, cross.1), Some(Zone::Window(2, 0)));
        assert_eq!(at((Some(0), Some(2)), cross.0, cross.1), Some(Zone::Close(2, 0)));
        let corner = remove_at(a);
        assert_eq!(at((Some(0), None), corner.0 - 8.0, corner.1 - 8.0), Some(Zone::Remove(0)));
        assert_eq!(at((None, None), corner.0 - 8.0, corner.1 - 8.0), None);
        // Of a full window, the two crosses are apart.
        let full = close_at(a, a);
        assert!(full.0 - corner.0 > CROSS);
        // With one desktop there is nothing to remove.
        let one = grid(SCREEN, TOP_BAR, 1);
        assert!(!zones(&one.cells, one.plus, 1920.0, &wins, (Some(0), None)).iter().any(|z| z.0 == Zone::Remove(0)));
        assert_eq!(over(Some(Zone::Close(2, 1))), (Some(1), Some(2)));
    }
    #[test]
    fn a_window_is_dropped_where_it_is_let_go() {
        let g = grid(SCREEN, TOP_BAR, 3);
        let at = |x, y| drop_at(&g.cells, g.plus, x, y, 0);
        assert_eq!(at(g.cells[1].cx(), g.cells[1].cy()), Some(Onto::To(1)));
        assert_eq!(at(g.cells[2].x - 10.0, g.cells[2].cy()), Some(Onto::To(2)));
        assert_eq!(at(g.cells[0].cx(), g.cells[0].cy()), None);
        assert_eq!(at(g.plus.cx(), g.plus.cy()), Some(Onto::New));
        assert_eq!(at(3.0, 3.0), None);
    }
    #[test]
    fn arrows_stay_among_the_desktops() {
        // 0 1 2
        // 3 4
        assert_eq!([step(5, 3, 0, 1, 0), step(5, 3, 2, 1, 0), step(5, 3, 4, 1, 0), step(5, 3, 0, -1, 0)], [1, 3, 4, 0]);
        assert_eq!([step(5, 3, 1, 0, 1), step(5, 3, 2, 0, 1), step(5, 3, 3, 0, 1), step(5, 3, 4, 0, -1), step(5, 3, 1, 0, -1)], [4, 4, 3, 1, 1]);
        assert_eq!(step(0, 0, 3, 1, 1), 0);
    }
    #[test]
    fn tab_goes_through_the_windows_of_a_desktop() {
        let wins = [win(1, Some(0), Rect::default()), win(2, Some(1), Rect::default()), win(3, None, Rect::default())];
        assert_eq!(cycle(&wins, 0, None, 1), Some(1));
        assert_eq!(cycle(&wins, 0, Some(1), 1), Some(3));
        assert_eq!(cycle(&wins, 0, Some(3), 1), Some(1));
        assert_eq!(cycle(&wins, 0, None, -1), Some(3));
        assert_eq!(cycle(&wins[..0], 0, None, 1), None);
    }
    #[test]
    fn a_removed_desktop_leaves_its_windows_to_a_neighbour() {
        let three = || vec![win(1, Some(0), Rect::default()), win(2, Some(1), Rect::default()), win(3, Some(2), Rect::default()), win(4, None, Rect::default())];
        let desks = |w: &[Win]| w.iter().map(|w| w.desk).collect::<Vec<_>>();
        let mut w = three();
        assert_eq!(removed(&mut w, 3, 1, 1), (2, 0));
        assert_eq!(desks(&w), [Some(0), Some(0), Some(1), None]);
        let mut w = three();
        assert_eq!(removed(&mut w, 3, 2, 0), (2, 1));
        assert_eq!(desks(&w), [Some(0), Some(0), Some(1), None]);
        let mut w = three();
        assert_eq!(removed(&mut w, 1, 0, 0), (1, 0));
        assert_eq!(desks(&w), desks(&three()));
    }
    #[test]
    fn a_moved_window_lies_in_front() {
        let mut w = vec![win(1, Some(0), Rect::default()), win(2, Some(1), Rect::default()), win(3, None, Rect::default())];
        moved(&mut w, 2, 0);
        assert_eq!((w[0].h, w[0].desk), (2, Some(0)));
        moved(&mut w, 3, 1);
        assert_eq!((w[0].h, w[0].desk), (3, None));
    }
}
