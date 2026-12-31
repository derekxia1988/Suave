//! The four sides of the screen, and the one place where "along a side" and "out from it" become places on the screen. The bar, the
//! dock and whatever grows out of them are laid out in those two words, so that they stand at any side.
use super::rect::{rect, Rect};

/// In the order the outline runs around the screen, clockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Top,
    Right,
    Bottom,
    Left,
}
/// Of the screen: how wide and how high.
pub type Screen = (f32, f32);

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];
    /// Left or right: what stands along it stands upright.
    pub fn upright(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
    pub fn across(self) -> Side {
        Side::ALL[(self as usize + 2) % 4]
    }
    /// One step from this side into the screen.
    pub fn inward(self) -> (f32, f32) {
        match self {
            Side::Top => (0.0, 1.0),
            Side::Right => (-1.0, 0.0),
            Side::Bottom => (0.0, -1.0),
            Side::Left => (1.0, 0.0),
        }
    }
    /// The side at the start of this one, where "along" begins, and the one at its end. Along runs to the right and downwards.
    pub fn ends(self) -> (Side, Side) {
        if self.upright() {
            (Side::Top, Side::Bottom)
        } else {
            (Side::Left, Side::Right)
        }
    }
    /// How long this side is.
    pub fn length(self, (w, h): Screen) -> f32 {
        if self.upright() {
            h
        } else {
            w
        }
    }
    /// The place this far along this side and this far out from it.
    pub fn point(self, (w, h): Screen, along: f32, out: f32) -> (f32, f32) {
        match self {
            Side::Top => (along, out),
            Side::Right => (w - out, along),
            Side::Bottom => (along, h - out),
            Side::Left => (out, along),
        }
    }
    /// The other way round: how far along, and how far out.
    pub fn of(self, (w, h): Screen, (x, y): (f32, f32)) -> (f32, f32) {
        match self {
            Side::Top => (x, y),
            Side::Right => (y, w - x),
            Side::Bottom => (x, h - y),
            Side::Left => (y, x),
        }
    }
    /// From `a` on, `long` along this side, and from `o` on, `deep` out from it.
    pub fn rect(self, (w, h): Screen, a: f32, long: f32, o: f32, deep: f32) -> Rect {
        match self {
            Side::Top => rect(a, o, long, deep),
            Side::Right => rect(w - o - deep, a, deep, long),
            Side::Bottom => rect(a, h - o - deep, long, deep),
            Side::Left => rect(o, a, deep, long),
        }
    }
    /// A box this wide and high, as it lies here: how long along the side and how deep.
    pub fn turn(self, w: f32, h: f32) -> (f32, f32) {
        if self.upright() {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// The box, stretched back to this side of the screen.
    pub fn to_edge(self, (w, h): Screen, r: Rect) -> Rect {
        match self {
            Side::Top => rect(r.x, 0.0, r.w, r.bottom()),
            Side::Right => rect(r.x, r.y, w - r.x, r.h),
            Side::Bottom => rect(r.x, r.y, r.w, h - r.y),
            Side::Left => rect(0.0, r.y, r.right(), r.h),
        }
    }
    /// The box, grown by `by` towards this side.
    pub fn toward(self, r: Rect, by: f32) -> Rect {
        match self {
            Side::Top => rect(r.x, r.y - by, r.w, r.h + by),
            Side::Right => rect(r.x, r.y, r.w + by, r.h),
            Side::Bottom => rect(r.x, r.y, r.w, r.h + by),
            Side::Left => rect(r.x - by, r.y, r.w + by, r.h),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const SCREEN: Screen = (1920.0, 1080.0);
    #[test]
    fn there_and_back_again() {
        for s in Side::ALL {
            let (x, y) = s.point(SCREEN, 300.0, 20.0);
            assert_eq!(s.of(SCREEN, (x, y)), (300.0, 20.0), "{s:?}");
            let r = s.rect(SCREEN, 300.0, 100.0, 20.0, 40.0);
            assert_eq!(s.turn(r.w, r.h), (100.0, 40.0), "{s:?}");
            assert_eq!(s.of(SCREEN, r.middle()), (350.0, 40.0), "{s:?}");
            // Stretched to the side, it begins there and ends where it ended.
            let all = s.to_edge(SCREEN, r);
            assert_eq!(all, s.rect(SCREEN, 300.0, 100.0, 0.0, 60.0), "{s:?}");
            assert_eq!(s.toward(r, 20.0), all, "{s:?}");
            assert!(s.across().across() == s && s.across() != s && s.ends().0.upright() != s.upright());
            // One step inward is one step out from the side.
            let (dx, dy) = s.inward();
            assert_eq!(s.of(SCREEN, (x + dx, y + dy)), (300.0, 21.0), "{s:?}");
        }
        assert_eq!(Side::Bottom.rect(SCREEN, 0.0, 1920.0, 0.0, 44.0), rect(0.0, 1036.0, 1920.0, 44.0));
        assert_eq!(Side::Right.rect(SCREEN, 0.0, 1080.0, 0.0, 44.0), rect(1876.0, 0.0, 44.0, 1080.0));
    }
}
