//! A box on the screen.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    /// The upper left corner.
    pub x: f32,
    pub y: f32,
    /// How far it reaches to the right and down from there.
    pub w: f32,
    pub h: f32,
}
pub const fn rect(left: f32, top: f32, wide: f32, high: f32) -> Rect {
    Rect { x: left, y: top, w: wide, h: high }
}
impl Rect {
    /// The far edges are not part of the box, so that a point between two neighbours belongs to one of them only.
    pub fn has(self, x: f32, y: f32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
    pub fn middle(self) -> (f32, f32) {
        (self.x + 0.5 * self.w, self.y + 0.5 * self.h)
    }
    pub fn cx(self) -> f32 {
        self.middle().0
    }
    pub fn cy(self) -> f32 {
        self.middle().1
    }
    pub fn right(self) -> f32 {
        self.moved(self.w, 0.0).x
    }
    pub fn bottom(self) -> f32 {
        self.moved(0.0, self.h).y
    }
    pub fn moved(self, by_x: f32, by_y: f32) -> Rect {
        Rect { x: self.x + by_x, y: self.y + by_y, ..self }
    }
    /// A box of this size with the same middle.
    pub fn centred(self, w: f32, h: f32) -> Rect {
        let (x, y) = self.middle();
        rect(x - 0.5 * w, y - 0.5 * h, w, h)
    }
    /// Smaller by this much on every side, or larger if it is negative. It never turns inside out.
    pub fn inset(self, x: f32, y: f32) -> Rect {
        Rect { w: f32::max(self.w - x - x, 0.0), h: f32::max(self.h - y - y, 0.0), ..self.moved(x, y) }
    }
    /// Cut into `n` equal ones side by side.
    pub fn split(self, n: usize, gap: f32) -> Vec<Rect> {
        let step = (self.w + gap) / n as f32;
        (0..n).map(|k| Rect { w: step - gap, ..self.moved(step * k as f32, 0.0) }).collect()
    }
}
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_split_fills_the_box() {
        let v = rect(10.0, 0.0, 100.0, 8.0).split(4, 4.0);
        assert_eq!((v[0].x, v[3].right()), (10.0, 110.0));
        assert_eq!(v[1].x - v[0].right(), 4.0);
    }
    #[test]
    fn the_far_edges_belong_to_the_neighbour() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        assert!(r.has(0.0, 0.0) && r.has(9.9, 9.9) && !r.has(10.0, 5.0));
    }
}
