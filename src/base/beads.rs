//! Three beads in the place of the buttons of a window: minimise, maximise and close. They are closed while nobody is near, open when the
//! pointer comes, and the lit one closes the window. Painted by the processor: they are so small that a graphics card would only cost
//! memory, and at rest nothing is painted at all.
use super::colour::Colour;
use crate::motion::{lerp, smooth, Spring};

/// From one bead to the next, and from the edge of the window to the last one.
pub const STEP: f32 = 28.0;
pub const EDGE: f32 = 23.0;

/// The colours of a window with beads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    /// The title bar of the window in front, and of all the others.
    pub lit: Colour,
    pub low: Colour,
    /// A bead at rest.
    pub chip: Colour,
    pub ink: Colour,
    pub soft: Colour,
    pub accent: Colour,
    pub on_accent: Colour,
    pub shut: Colour,
}
/// How the three stand at the moment.
#[derive(Debug)]
pub struct Beads {
    /// Is their window in front, is somebody near, and is it maximised?
    pub front: Spring,
    pub near: Spring,
    pub full: Spring,
    pub hot: [Spring; 3],
    pub push: [Spring; 3],
    pub seen: Spring,
    /// Which of them there are: a small window can only be closed.
    pub has: [bool; 3],
}
impl Beads {
    pub fn new(front: f32) -> Beads {
        let u = Spring::unit;
        Beads { front: u(front, 18.0), near: u(0.0, 20.0), full: u(0.0, 22.0), hot: [u(0.0, 24.0); 3], push: [u(0.0, 34.0); 3], seen: u(0.0, 20.0), has: [true; 3] }
    }
    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.front, &mut self.near, &mut self.full, &mut self.seen].into_iter().chain(self.hot.iter_mut()).chain(self.push.iter_mut())
    }
    pub fn step(&mut self, dt: f32) {
        self.springs().for_each(|s| s.step(dt));
    }
    pub fn moving(&mut self) -> bool {
        self.springs().any(|s| s.moving())
    }
    /// What the pointer is on, and whether it is pressed there. Nothing: it is elsewhere, `near` or not.
    pub fn aim(&mut self, near: bool, on: Option<usize>, down: Option<usize>) {
        self.near.go(near as u8 as f32);
        for i in 0..3 {
            let hot = on == Some(i);
            self.hot[i].go(hot as u8 as f32);
            self.push[i].go((hot && down == on) as u8 as f32);
        }
    }
    /// Without animations everything is there at once.
    pub fn arrive(&mut self) {
        self.springs().for_each(|s| s.set(s.goal));
    }
    /// `at`: the middle of each. `room`: how high the strip is they stand on; one that is low has smaller ones.
    pub fn paint(&self, s: &mut Sheet, t: &Skin, at: &[(f32, f32); 3], room: f32) {
        let (whole, all, n) = (smooth(self.full.x), smooth(self.seen.x), smooth(self.near.x));
        for (i, (x, y)) in at.iter().copied().enumerate().filter(|(i, _)| self.has[*i]) {
            let (g, p) = (smooth(self.hot[i].x), self.push[i].x);
            let size = (lerp(14.0, 24.0, n) + 2.0 * g).min(room) - 3.0 * p;
            let calm = t.chip.mix(if i == 2 { t.accent } else { t.chip.mix(t.accent, 0.42) }, self.front.x.max(n));
            s.disc((x, y), size / 2.0, calm.mix(if i == 2 { t.shut } else { t.accent }, g).faint(all));
            let seen = smooth((n - 0.3) / 0.5);
            if seen <= 0.01 {
                continue;
            }
            let ink = if i == 2 { t.on_accent.mix(Colour::WHITE, g) } else { t.ink.mix(t.on_accent, g) }.faint(seen * all);
            let k = lerp(0.4, 0.92, seen) * (1.0 + 0.08 * g) * (1.0 - 0.1 * p);
            match i {
                0 => s.line((x - 4.25 * k, y), (x + 4.25 * k, y), 1.5, ink),
                1 => {
                    // Maximised, it says that there is a way back: two boxes, one behind the other.
                    let (a, o) = ((4.0 - whole) * k, whole * k);
                    s.ring((x - o, y + o), a, 2.2 * k, 1.5, ink);
                    if whole > 0.02 {
                        let c = ink.faint(whole);
                        s.line((x - a + 1.6 * k, y - a - o), (x + a + o - 1.4 * k, y - a - o), 1.5, c);
                        s.line((x + a + o, y - a - o + 1.4 * k), (x + a + o, y + a - 1.6 * k), 1.5, c);
                    }
                }
                _ => {
                    let a = 3.75 * k;
                    s.line((x - a, y - a), (x + a, y + a), 1.5, ink);
                    s.line((x + a, y - a), (x - a, y + a), 1.5, ink);
                }
            }
        }
    }
}

/// A small picture, painted by the processor. Its places are in points, `k` pixels each.
#[derive(Default)]
pub struct Sheet {
    pub w: usize,
    pub h: usize,
    k: f32,
    /// Premultiplied red, green, blue, and how opaque.
    px: Vec<[f32; 4]>,
}
impl Sheet {
    /// Empty, and this large in pixels.
    pub fn fresh(&mut self, w: usize, h: usize, k: f32) {
        (self.w, self.h, self.k) = (w, h, k);
        self.px.clear();
        self.px.resize(w * h, [0.0; 4]);
    }
    /// Paint `c` in the box around `at`, as much of each pixel as lies inside of what `far` measures the distance to: less than nothing is
    /// inside.
    fn paint(&mut self, from: (f32, f32), to: (f32, f32), c: Colour, far: impl Fn(f32, f32) -> f32) {
        let k = self.k;
        let edge = |v: f32, most: usize| (v.max(0.0) as usize).min(most);
        let (x0, x1) = (edge(from.0 * k - 1.0, self.w), edge(to.0 * k + 2.0, self.w));
        let (y0, y1) = (edge(from.1 * k - 1.0, self.h), edge(to.1 * k + 2.0, self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let d = far((x as f32 + 0.5) / k, (y as f32 + 0.5) / k) * k;
                let a = c.a * (0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    let p = &mut self.px[y * self.w + x];
                    for (o, v) in p.iter_mut().zip([c.r * a, c.g * a, c.b * a, a]) {
                        *o = v + *o * (1.0 - a);
                    }
                }
            }
        }
    }
    pub fn disc(&mut self, (x, y): (f32, f32), r: f32, c: Colour) {
        self.paint((x - r, y - r), (x + r, y + r), c, |a, b| (a - x).hypot(b - y) - r);
    }
    /// With round ends.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), wide: f32, c: Colour) {
        let (r, d) = (wide / 2.0, (b.0 - a.0, b.1 - a.1));
        let long = (d.0 * d.0 + d.1 * d.1).max(1e-6);
        self.paint((a.0.min(b.0) - r, a.1.min(b.1) - r), (a.0.max(b.0) + r, a.1.max(b.1) + r), c, |x, y| {
            let t = (((x - a.0) * d.0 + (y - a.1) * d.1) / long).clamp(0.0, 1.0);
            (x - a.0 - t * d.0).hypot(y - a.1 - t * d.1) - r
        });
    }
    /// A square of `half` its side around a place, with round corners, drawn with a line.
    pub fn ring(&mut self, (x, y): (f32, f32), half: f32, round: f32, wide: f32, c: Colour) {
        let r = half + wide / 2.0;
        self.paint((x - r, y - r), (x + r, y + r), c, |a, b| boxed((a - x, b - y), (half, half), round).abs() - wide / 2.0);
    }
    /// A box from one corner to the other, with round corners.
    pub fn fill(&mut self, from: (f32, f32), to: (f32, f32), round: f32, c: Colour) {
        let (mid, half) = (((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0), ((to.0 - from.0) / 2.0, (to.1 - from.1) / 2.0));
        self.paint(from, to, c, |a, b| boxed((a - mid.0, b - mid.1), half, round));
    }
    /// As Windows takes it: blue, green, red and how opaque, premultiplied. Within `touch`, in pixels, nothing is fully clear, for what is
    /// clear cannot be pointed at; everywhere else the pointer reaches what lies behind.
    pub fn write(&self, out: &mut [u32], touch: Option<(usize, usize, usize, usize)>) {
        for (n, (o, p)) in out.iter_mut().zip(&self.px).enumerate() {
            let [r, g, b, a] = p.map(|v| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u32);
            let (x, y) = (n % self.w.max(1), n / self.w.max(1));
            let felt = touch.is_some_and(|(l, t, r, b)| (l..r).contains(&x) && (t..b).contains(&y));
            *o = b.min(a) | g.min(a) << 8 | r.min(a) << 16 | a.max(felt as u32) << 24;
        }
    }
}
/// How far a place is from the edge of a box around the middle, less than nothing inside.
fn boxed(at: (f32, f32), half: (f32, f32), round: f32) -> f32 {
    let r = round.min(half.0).min(half.1).max(0.0);
    let q = (at.0.abs() - half.0 + r, at.1.abs() - half.1 + r);
    q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - r
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const RED: Colour = Colour { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
    fn skin() -> Skin {
        let c = |v: f32| Colour { r: v, g: v, b: v, a: 1.0 };
        Skin { lit: c(0.2), low: c(0.1), chip: c(0.3), ink: c(0.9), soft: c(0.7), accent: RED, on_accent: c(0.0), shut: RED }
    }
    fn alpha(s: &Sheet) -> Vec<u32> {
        let mut out = vec![0; s.w * s.h];
        s.write(&mut out, None);
        out.iter().map(|p| p >> 24).collect()
    }
    #[test]
    fn a_disc_covers_as_much_as_it_is_large() {
        for k in [1.0, 1.07, 1.25, 1.5, 2.0] {
            let mut s = Sheet::default();
            s.fresh((40.0 * k) as usize, (40.0 * k) as usize, k);
            s.disc((20.3, 19.6), 7.0, RED);
            let covered: f32 = s.px.iter().map(|p| p[3]).sum();
            let wanted = std::f32::consts::PI * (7.0 * k) * (7.0 * k);
            assert!((covered - wanted).abs() < wanted * 0.02, "{k}: {covered} {wanted}");
            // Colours are never brighter than what they are premultiplied with.
            assert!(s.px.iter().all(|p| p[0] <= p[3] + 1e-5));
        }
    }
    #[test]
    fn only_where_one_can_point_nothing_is_clear() {
        let mut s = Sheet::default();
        s.fresh(20, 10, 1.0);
        let mut out = vec![0; 200];
        s.write(&mut out, Some((5, 2, 15, 8)));
        assert_eq!(out.iter().filter(|p| **p >> 24 == 1).count(), 60);
        assert_eq!((out[0], out[2 * 20 + 5] >> 24, out[2 * 20 + 15]), (0, 1, 0));
    }
    #[test]
    fn they_open_when_somebody_comes_and_say_what_they_do() {
        let at = [(20.0, 15.0), (48.0, 15.0), (76.0, 15.0)];
        let ink = |b: &Beads| {
            let mut s = Sheet::default();
            s.fresh(96, 30, 1.0);
            b.paint(&mut s, &skin(), &at, 30.0);
            alpha(&s).iter().sum::<u32>()
        };
        let mut b = Beads::new(1.0);
        assert_eq!(ink(&b), 0, "nothing before it is there");
        b.seen.set(1.0);
        let calm = ink(&b);
        b.aim(true, Some(2), None);
        assert!(b.moving());
        b.arrive();
        assert!(!b.moving() && ink(&b) > calm * 2, "{} {calm}", ink(&b));
        b.aim(true, Some(2), Some(2));
        assert_eq!([b.push[1].goal, b.push[2].goal], [0.0, 1.0]);
        b.aim(false, None, None);
        b.arrive();
        assert_eq!(ink(&b), calm);
    }
    #[test]
    fn a_box_is_filled_between_its_corners_and_no_further() {
        let mut s = Sheet::default();
        s.fresh(30, 20, 1.0);
        s.fill((5.0, 5.0), (25.0, 15.0), 0.0, RED);
        let a = alpha(&s);
        let covered: u32 = a.iter().map(|a| u32::from(*a > 127)).sum();
        assert_eq!((covered, a[10 * 30 + 15], a[10 * 30 + 2], a[0]), (200, 255, 0, 0));
        // Round corners take from the corner and leave the middle.
        let mut round = Sheet::default();
        round.fresh(30, 20, 1.0);
        round.fill((5.0, 5.0), (25.0, 15.0), 5.0, RED);
        assert!(alpha(&round)[5 * 30 + 5] < a[5 * 30 + 5]);
        assert_eq!(alpha(&round)[10 * 30 + 15], 255);
    }
    #[test]
    fn a_maximised_window_has_two_boxes_and_a_small_one_only_what_it_has() {
        let at = [(20.0, 15.0), (48.0, 15.0), (76.0, 15.0)];
        let picture = |full: f32, has: [bool; 3]| {
            let mut s = Sheet::default();
            s.fresh(96, 30, 1.0);
            let mut b = Beads::new(1.0);
            (b.has, b.seen.x, b.near.x, b.full.x) = (has, 1.0, 1.0, full);
            b.paint(&mut s, &skin(), &at, 30.0);
            let mut out = vec![0; s.w * s.h];
            s.write(&mut out, None);
            out
        };
        assert_ne!(picture(0.0, [true; 3]), picture(1.0, [true; 3]));
        let only = picture(0.0, [false, false, true]);
        assert!(only.iter().enumerate().all(|(i, a)| *a >> 24 == 0 || i % 96 > 60), "only the last bead is there");
        assert!(only.iter().any(|a| *a > 0));
    }
}
