//! Springs that arrive without swinging past. The solution is exact, so a movement is the same at 60 and at
//! 240 Hz, and a new goal in the middle of one carries its speed along.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub goal: f32,
    v: f32,
    speed: f32,
    /// How close counts as there.
    grain: f32,
}

impl Spring {
    /// For lengths in pixels. A fifth of one is not seen; waiting for less would draw an eighth more pictures of every movement.
    pub fn px(x: f32, speed: f32) -> Self {
        Self { x, goal: x, v: 0.0, speed, grain: 0.2 }
    }
    /// For anything that goes from 0 to 1.
    pub fn unit(x: f32, speed: f32) -> Self {
        Self { x, goal: x, v: 0.0, speed, grain: 0.002 }
    }
    pub fn go(&mut self, goal: f32) {
        self.goal = goal;
    }
    /// Follow faster or slower from now on.
    pub fn follow_at(&mut self, speed: f32) {
        self.speed = speed;
    }
    pub fn set(&mut self, x: f32) {
        (self.x, self.goal, self.v) = (x, x, 0.0);
    }
    pub fn moving(&self) -> bool {
        self.x != self.goal || self.v != 0.0
    }
    pub fn step(&mut self, dt: f32) {
        if !self.moving() {
            return;
        }
        let w = self.speed;
        let d = self.x - self.goal;
        let a = self.v + w * d;
        let e = (-w * dt).exp();
        self.x = self.goal + (d + a * dt) * e;
        self.v = (self.v - w * a * dt) * e;
        if (self.x - self.goal).abs() < self.grain && self.v.abs() < self.grain * w {
            self.set(self.goal);
        }
    }
}

/// A text that turns into another one: what it was, what it is, and how far along.
#[derive(Clone, Debug)]
pub struct Swap {
    pub was: String,
    pub now: String,
    pub t: Spring,
}
impl Swap {
    pub fn new(s: &str) -> Self {
        Self { was: String::new(), now: s.into(), t: Spring::unit(1.0, 22.0) }
    }
    /// Says whether that was news.
    pub fn to(&mut self, s: &str) -> bool {
        if self.now == s {
            return false;
        }
        self.was = std::mem::replace(&mut self.now, s.into());
        self.t.set(0.0);
        self.t.go(1.0);
        true
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Soft at both ends.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn run(hz: f32, time: f32) -> f32 {
        let mut s = Spring::px(0.0, 24.0);
        s.go(100.0);
        for _ in 0..(hz * time) as usize {
            s.step(1.0 / hz);
        }
        s.x
    }
    #[test]
    fn same_at_every_refresh_rate() {
        assert!((run(60.0, 0.1) - run(240.0, 0.1)).abs() < 0.5);
    }
    #[test]
    fn never_swings_past_and_comes_to_rest() {
        let mut s = Spring::px(0.0, 24.0);
        s.go(100.0);
        for _ in 0..180 {
            s.step(1.0 / 180.0);
            assert!(s.x <= 100.0);
        }
        assert!(!s.moving());
    }
    #[test]
    fn rests_as_soon_as_nothing_more_can_be_seen() {
        // A panel of 400 pixels, at 180 pictures a second.
        let mut s = Spring::px(0.0, 23.0);
        s.go(400.0);
        let mut n = 0;
        let mut last = 0.0;
        while s.moving() {
            last = s.x;
            s.step(1.0 / 180.0);
            n += 1;
        }
        assert!((400.0 - last).abs() < 0.3, "the last step is not a jump: {last}");
        assert!((60..80).contains(&n), "{n}");
    }
    #[test]
    fn keeps_its_speed_when_it_turns() {
        let mut s = Spring::px(0.0, 24.0);
        s.go(100.0);
        (0..8).for_each(|_| s.step(1.0 / 180.0));
        let (x, v) = (s.x, s.v);
        s.go(0.0);
        s.step(1.0 / 1000.0);
        assert!(s.x > x && s.v > 0.0 && s.v < v);
    }
}
