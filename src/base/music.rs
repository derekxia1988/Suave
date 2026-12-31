//! The looks of the music. Each one is a small still picture, the sheet, and pieces cut out of it that are moved, stretched and shown to
//! the music. Windows does that by itself with words of a few numbers, and nothing is painted while it plays; for pictures of the shell
//! `compose` does the same here, so that both show one and the same.
//!
//! Everything lies in a strip: along it, from the pill outwards; across it, from the edge of the screen into it. The same strip serves
//! both sides of the pill and every side of the screen, mirrored and turned by whoever shows it.
use super::colour::Colour;

/// What the music looks like. `Edge` is the liquid, which is the outline itself: there is only a little picture of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Bars,
    /// Three veils that flow out from the pill, each moved by its own part of the music.
    Silk,
    /// Light that lies along the inner edge of the bar, drifts and swells.
    Aurora,
    /// Round beads that swell, each with a halo that sinks back after it.
    Beads,
    /// The music as something liquid that stands in the bar.
    Tide,
    /// Rows of small dots that light up from the middle.
    Dots,
    /// Small blocks on top of each other, and the highest of them falls after the music.
    Blocks,
    Edge,
}

/// From one piece to the next, and how wide each is: thin, normal and wide, in units.
const PITCH: [f32; 3] = [4.0, 6.0, 9.0];
const WIDE: [f32; 3] = [2.0, 3.0, 5.0];
/// The length of the 28 pieces of the normal size, which stand beside the clock.
pub const BESIDE: f32 = 28.0 * PITCH[1];
/// With less room than this beside the clock there is none: a line or two of it look like something that was forgotten there.
pub const LEAST: f32 = 4.0 * PITCH[1];

/// Premultiplied, a pixel as Windows takes it: blue in the lowest byte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strip {
    pub long: usize,
    pub deep: usize,
    pub px: Vec<u32>,
}
impl Strip {
    /// Empty, and of this size.
    pub fn sized(&mut self, long: usize, deep: usize) {
        (self.long, self.deep) = (long, deep);
        self.px.clear();
        self.px.resize(long * deep, 0);
    }
    /// The colour, this visible, over what is there.
    fn put(&mut self, u: usize, v: usize, c: Colour, a: f32) {
        if a <= 0.0 || u >= self.long || v >= self.deep {
            return;
        }
        let a = a.min(1.0) * c.a;
        self.over(u, v, [c.b * a, c.g * a, c.r * a, a].map(|x| x * 255.0));
    }
    /// What is premultiplied already, 0 to 255, over what is there.
    fn over(&mut self, u: usize, v: usize, new: [f32; 4]) {
        let p = &mut self.px[v * self.long + u];
        let keep = 1.0 - new[3] / 255.0;
        let old = p.to_le_bytes();
        *p = u32::from_le_bytes(std::array::from_fn(|i| (new[i] + old[i] as f32 * keep + 0.5).min(255.0) as u8));
    }
    /// The colour at a point between pixels, the pixels around it taken as they lie.
    fn at(&self, x: f32, y: f32) -> [f32; 4] {
        if self.px.is_empty() {
            return [0.0; 4];
        }
        let (x, y) = ((x - 0.5).clamp(0.0, (self.long - 1) as f32), (y - 0.5).clamp(0.0, (self.deep - 1) as f32));
        let (i, j) = (x as usize, y as usize);
        let (tx, ty) = (x - i as f32, y - j as f32);
        let p = |i: usize, j: usize| self.px[j.min(self.deep - 1) * self.long + i.min(self.long - 1)].to_le_bytes();
        let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
        std::array::from_fn(|n| {
            let top = a[n] as f32 + (b[n] as f32 - a[n] as f32) * tx;
            let low = c[n] as f32 + (d[n] as f32 - c[n] as f32) * tx;
            top + (low - top) * ty
        })
    }
}

/// Where a point of the sheet comes to lie in the strip: `[x y 1]` times this gives the place and what to divide it by. Most are
/// plain moves and stretches; a trapezoid needs the division.
pub type Map = [[f32; 3]; 3];
pub const STILL: Map = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
fn moved(x: f32, y: f32) -> Map {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [x, y, 1.0]]
}

/// One piece of the sheet as it is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// What is cut out of the sheet: left, top, right and bottom, and how round the corners of the cut are.
    pub cut: [f32; 4],
    pub round: f32,
    pub map: Map,
    pub seen: f32,
}

/// What the sheet and the pieces are made for. Whatever of this changes, the sheet is painted anew. All lengths are pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Made {
    pub form: Form,
    /// Thin, normal or wide.
    pub size: usize,
    /// Pixels to a unit.
    pub scale: f32,
    /// How long the strip is, and how thick.
    pub long: usize,
    pub deep: usize,
    /// The colour next to the pill and the one at the far end.
    pub tones: (Colour, Colour),
    /// Tide and light: they lie on the far side of the strip, towards the screen, as that is the lower one.
    pub down: bool,
    /// All of it as visible, the far end too: where it does not reach out into a bar.
    pub even: bool,
    /// Aurora: half the length and half the thickness of the pill, whose middle is where the strip begins.
    pub pill: (f32, f32),
}

/// What is heard now, and what moves on its own.
pub struct Heard<'a> {
    /// How loud each band is, 0 to 1, the bass first.
    pub levels: &'a [f32],
    /// Beads and blocks: how large the halo of each still is, or how high its peak.
    pub peaks: &'a [f32],
    /// Silk and tide: how far they have run. And the light, which only drifts.
    pub phase: f32,
    pub drift: f32,
    /// How much of the music is there: it comes and goes from the pill outwards.
    pub shown: f32,
}

/// How many pieces of this size fit into so many pixels.
pub fn count(long: f32, size: usize, scale: f32) -> usize {
    let (p, w) = (PITCH[size.min(2)] * scale, WIDE[size.min(2)] * scale);
    (((long - w) / p + 0.01).floor() + 1.0).max(0.0) as usize
}
/// The length that `n` pieces of this size take, with the air after the last.
pub fn length(n: usize, size: usize, scale: f32) -> f32 {
    n as f32 * PITCH[size.min(2)] * scale
}

/// How loud piece `k` of `n` is: the loudest of the bands it stands for, or what lies between two of them.
pub fn level(levels: &[f32], k: usize, n: usize) -> f32 {
    let all = levels.len();
    if all == 0 || n == 0 {
        return 0.0;
    }
    if n <= all {
        let (a, b) = (k * all / n, ((k + 1) * all / n).max(k * all / n + 1));
        return levels[a.min(all - 1)..b.min(all)].iter().copied().fold(0.0, f32::max);
    }
    let at = k as f32 * (all - 1) as f32 / (n - 1) as f32;
    let i = (at as usize).min(all - 2);
    levels[i] + (levels[i + 1] - levels[i]) * (at - i as f32)
}
/// The loudness at this part of the way, as one smooth line through all of them.
fn flowing(levels: &[f32], at: f32) -> f32 {
    let n = levels.len();
    if n < 2 {
        return levels.first().copied().unwrap_or(0.0);
    }
    let x = at.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (x as usize).min(n - 2);
    let t = x - i as f32;
    // Each is evened with those around it first, or the line would have a tooth at every band.
    let p = |k: isize| {
        let v = |d: isize| levels[(k + d).clamp(0, n as isize - 1) as usize];
        0.1 * (v(-2) + v(2)) + 0.25 * (v(-1) + v(1)) + 0.3 * v(0)
    };
    let i = i as isize;
    let (a, b, c, d) = (p(i - 1), p(i), p(i + 1), p(i + 2));
    let (t2, t3) = (t * t, t * t * t);
    (0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3)).clamp(0.0, 1.0)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// How visible it is this part of the way out: it comes in from the pill, and fades towards the far end.
pub fn fade(shown: f32, far: f32) -> f32 {
    smooth(shown * 2.0 - far) * (1.0 - far * far * 0.8)
}

/// From one bead to the next: thin, normal and wide, in units.
const BEAD: [f32; 3] = [11.0, 14.0, 19.0];
/// How many beads fit into so many pixels, and how long that is.
pub fn beads(long: f32, size: usize, scale: f32) -> (usize, f32) {
    let p = BEAD[size.min(2)] * scale;
    let n = (long / p + 0.01).floor().max(0.0);
    (n as usize, n * p)
}
/// How loud a part of the bands is together, a little more than their mean: there is always one of them silent.
fn together(levels: &[f32], from: f32, to: f32) -> f32 {
    let n = levels.len() as f32;
    let part = levels.get((from * n) as usize..((to * n) as usize).min(levels.len())).unwrap_or_default();
    if part.is_empty() {
        return 0.0;
    }
    let most = part.iter().copied().fold(0.0, f32::max);
    (0.6 * part.iter().sum::<f32>() / part.len() as f32 + 0.5 * most).min(1.0)
}
/// A stretch of the sheet from `cut.0` to `cut.1` laid from `to.0` to `to.1` of the strip. The line `rest.0` of the sheet comes to lie
/// on `rest.1`, and `high` of the sheet is as high as `ends` say at the near and at the far end: a rectangle seen at a slant. So
/// stretches side by side make one smooth line, however steep it is.
fn slant(cut: (f32, f32), to: (f32, f32), rest: (f32, f32), high: f32, ends: (f32, f32)) -> Map {
    let wide = (cut.1 - cut.0).max(1.0);
    let g = (ends.0 / ends.1 - 1.0) / wide;
    let m = (to.1 * (1.0 + g * wide) - to.0) / wide;
    let one = 1.0 - g * cut.0;
    let up = ends.0 / high;
    [[m, rest.1 * g, g], [0.0, up, 0.0], [to.0 - cut.0 * m, rest.1 * one - up * rest.0, one]]
}

/// Both ends of a veil. It fades there, and what fades is cut so narrow that nobody sees where one part ends: the first two stretches
/// in three each, or where they are long, only the tip of the first in four. It is the same number either way.
#[derive(Clone, Copy)]
struct Tips {
    step: f32,
    short: f32,
}
impl Tips {
    fn wide(self) -> bool {
        self.step > self.short
    }
    /// Over how much it fades.
    fn long(self) -> f32 {
        if self.wide() {
            self.short
        } else {
            self.step * 2.0
        }
    }
    fn parts(self, i: usize, many: usize) -> usize {
        match i.min(many - 1 - i) {
            0 if self.wide() => 5,
            0 | 1 if !self.wide() => 3,
            _ => 1,
        }
    }
    /// From where to where the part `p` of the stretch `i` goes, which reaches from `of.0` to `of.1`.
    fn part(self, of: (f32, f32), i: usize, many: usize, p: usize) -> (f32, f32) {
        let (parts, long) = (self.parts(i, many), of.1 - of.0);
        let tip = self.short.min(long * 0.8) / 4.0;
        let edge = |p: usize| {
            if p == 0 {
                of.0
            } else if p >= parts {
                of.1
            } else if !self.wide() {
                of.0 + (long * p as f32 / parts as f32).round()
            } else if i == 0 {
                of.0 + (tip * p as f32).round()
            } else {
                of.1 - (tip * (parts - p) as f32).round()
            }
        };
        (edge(p), edge(p + 1))
    }
}

/// How much of the pixel around this point lies inside a box with round corners: its middle, half its sides, and its radius.
fn inside(at: (f32, f32), mid: (f32, f32), half: (f32, f32), r: f32) -> f32 {
    let r = r.min(half.0).min(half.1);
    let q = ((at.0 - mid.0).abs() - half.0 + r, (at.1 - mid.1).abs() - half.1 + r);
    let out = (q.0.max(0.0).powi(2) + q.1.max(0.0).powi(2)).sqrt() + q.0.max(q.1).min(0.0) - r;
    (0.5 - out).clamp(0.0, 1.0)
}

/// The sizes of a look in whole pixels.
struct Sizes {
    /// From one piece to the next, and the width of each.
    p: f32,
    w: f32,
    /// How many there are.
    n: usize,
    k: f32,
    long: f32,
    deep: f32,
}
impl Made {
    fn sizes(&self) -> Sizes {
        let (k, size) = (self.scale, self.size.min(2));
        Sizes { p: PITCH[size] * k, w: (WIDE[size] * k).round().max(1.0), n: count(self.long as f32, size, k), k, long: self.long as f32, deep: self.deep as f32 }
    }
    fn tone(&self, far: f32) -> Colour {
        self.tones.0.mix(self.tones.1, far)
    }
    fn fade(&self, shown: f32, far: f32) -> f32 {
        fade(shown, if self.even { 0.0 } else { far })
    }
    /// The columns of the sheet run from the colour at the pill to that at the far end.
    fn column(&self, u: usize) -> Colour {
        self.tone((u as f32 + 0.5) / (self.long as f32).max(1.0))
    }

    /// From one stretch of a flowing line to the next: as many however long it is.
    fn stretch(&self) -> f32 {
        // A veil swells slowly, so its own can be a little longer: each costs something at every step of the music.
        let (least, many) = if self.form == Form::Silk { (8.0, 21.0) } else { (7.0, 24.0) };
        (least * self.scale).round().max((self.long as f32 / many).ceil()).max(2.0)
    }
    /// How much of its room a look takes.
    fn much(&self) -> f32 {
        [0.68, 0.86, 1.0][self.size.min(2)]
    }
    /// The veils: how long their waves are, for each in whole pixels.
    fn waves(&self) -> [f32; VEILS] {
        [0.95, 0.68, 0.52].map(|w| (self.long as f32 * w).round().max(8.0))
    }
    /// Tide: how much air there is above it in its picture, and how high that is with it.
    fn tide(&self) -> (f32, f32) {
        let air = (4.0 * self.scale).ceil();
        (air, air + self.deep as f32)
    }
    /// Where in the sheet the picture of a veil has its middle, and half its height. From one height to the next they get lower by a
    /// quarter. Asked for one more than there is of the last, the first number is where all of them end.
    fn veil(&self, veil: usize, height: usize) -> (f32, f32) {
        let full = (self.deep as f32 / 2.0 - 1.0).max(1.0);
        let half = |h: usize| (full * 0.76_f32.powi(h as i32)).max(1.0);
        let row = |h: usize| (half(h) * 2.0 + VEIL_AIR).ceil();
        let before: f32 = (0..height).map(row).sum();
        let all: f32 = (0..HEIGHTS).map(row).sum();
        let top = all * veil as f32 + before;
        if height >= HEIGHTS {
            return (top, 0.0);
        }
        ((top + row(height) / 2.0).floor(), half(height))
    }
    /// Beads: how large the picture of one is, with its halo.
    fn bead(&self) -> f32 {
        (BEAD[self.size.min(2)] * self.scale * 2.0).ceil()
    }

    /// The still picture the pieces are cut from.
    pub fn sheet(&self) -> Strip {
        let Sizes { p, n, k, deep, .. } = self.sizes();
        let mut s = Strip::default();
        let wide = self.long;
        match self.form {
            // The cut gives these their shape.
            Form::Bars | Form::Edge => {
                s.sized(wide, self.deep);
                for u in 0..s.long {
                    (0..s.deep).for_each(|v| s.put(u, v, self.column(u), 1.0));
                }
            }
            Form::Dots => {
                s.sized(wide, self.deep);
                let (d, down, rows) = self.dot();
                let rows = rows as isize;
                for i in 0..n {
                    let mid = (i as f32 * p).round() + d / 2.0;
                    for row in -rows..=rows {
                        // The outer ones are a little smaller.
                        let r = d / 2.0 * (1.0 - 0.08 * row.unsigned_abs() as f32);
                        let at = (deep / 2.0).floor() + 0.5 + row as f32 * down;
                        for v in (at - r - 1.0).max(0.0) as usize..(at + r + 1.0) as usize {
                            for u in (mid - r - 1.0).max(0.0) as usize..(mid + r + 1.0) as usize {
                                s.put(u, v, self.column(u), inside((u as f32 + 0.5, v as f32 + 0.5), (mid, at), (r, r), r));
                            }
                        }
                    }
                }
            }
            Form::Blocks => {
                let (tall, step, peak) = self.block();
                let w = self.block_wide();
                s.sized(wide, self.deep + peak as usize);
                for i in 0..n {
                    let mid = (i as f32 * p).round() + w / 2.0;
                    let one = |s: &mut Strip, top: f32, high: f32| {
                        for v in top.max(0.0) as usize..(top + high).ceil() as usize {
                            for u in (mid - w / 2.0) as usize..(mid + w / 2.0).ceil() as usize {
                                let a = inside((u as f32 + 0.5, v as f32 + 0.5), (mid, top + high / 2.0), (w / 2.0, high / 2.0), k);
                                s.put(u, v, self.column(u), a);
                            }
                        }
                    };
                    let mut top = deep - tall;
                    while top >= 0.0 {
                        one(&mut s, top, tall);
                        top -= step;
                    }
                    // Below them, the small one of the peak.
                    one(&mut s, deep, peak);
                }
            }
            Form::Silk => {
                // Each veil in several heights, for a line that is pressed flat falls into steps: what is seen is always taken from the
                // one that is hardly larger, and in all of them the lines are as soft and as wide.
                let waves = self.waves();
                let more = self.stretch() + 2.0;
                s.sized((waves[0] + more) as usize, self.veil(VEILS - 1, HEIGHTS).0 as usize);
                for (j, wave) in waves.into_iter().enumerate() {
                    let ink = self.tone(j as f32 / (VEILS - 1) as f32);
                    for h in 0..HEIGHTS {
                        let (mid, half) = self.veil(j, h);
                        for u in 0..((wave + more) as usize).min(s.long) {
                            let turn = std::f32::consts::TAU / wave;
                            let x = (u as f32 + 0.5) * turn;
                            // It hangs between two threads that cross, and so it seems to turn.
                            let one = (0.80 * x.sin() + 0.20 * (2.0 * x + 0.9).sin()) * half;
                            let two = (0.52 * (x + 2.2).sin() - 0.16 * (2.0 * x).sin()) * half;
                            // Where a thread is steep it is wider up and down, or it would grow thin there.
                            let steep = |slope: f32| (1.0 + (slope * turn * half).powi(2)).sqrt();
                            let steep_one = steep(0.80 * x.cos() + 0.40 * (2.0 * x + 0.9).cos());
                            let steep_two = steep(0.52 * (x + 2.2).cos() - 0.32 * (2.0 * x).cos());
                            let (top, low) = (one.min(two), one.max(two));
                            let reach = half + VEIL_AIR / 2.0;
                            for v in (mid - reach).max(0.0) as usize..((mid + reach) as usize).min(s.deep) {
                                let y = v as f32 + 0.5 - mid;
                                let edge = 2.0 * k;
                                let body = smooth((y - top) / edge + 0.5) * smooth((low - y) / edge + 0.5);
                                // Full at the first thread, and thinner towards the other.
                                let far = ((y - one).abs() / (two - one).abs().max(1.0)).min(1.0);
                                let thread = |at: f32, wide: f32| smooth(1.0 - (y - at).abs() / wide);
                                let line = (thread(one, 2.1 * k * steep_one) * 0.95).max(thread(two, 1.9 * k * steep_two) * 0.34);
                                let a = body * (0.66 - 0.54 * far);
                                // The one lies on the other as light does, so that there is no seam between them.
                                s.put(u, v, ink, a + line * (1.0 - a));
                            }
                        }
                    }
                }
            }
            Form::Aurora => {
                // Three soft lights, one for each colour. They are only ever drawn out, so they can be small.
                s.sized(LIGHT * VEILS, LIGHT);
                let half = LIGHT as f32 / 2.0;
                for j in 0..VEILS {
                    let ink = self.tone(j as f32 / (VEILS - 1) as f32);
                    for v in 0..LIGHT {
                        for u in 0..LIGHT {
                            let out = ((u as f32 + 0.5 - half) / half).hypot((v as f32 + 0.5 - half) / half);
                            // Gone at the rim without a trace of it.
                            s.put(j * LIGHT + u, v, ink, (-out * out * 3.6).exp() * smooth((1.0 - out) * 2.2));
                        }
                    }
                }
            }
            Form::Beads => {
                let d = self.bead();
                let n = beads(self.long as f32, self.size, k).0;
                s.sized(((d + 2.0) * n as f32) as usize, d as usize * 3 + 3);
                for i in 0..n {
                    let ink = self.tone(i as f32 / (n.max(2) - 1) as f32);
                    let mid = (i as f32 + 0.5) * (d + 2.0);
                    for v in 0..d as usize {
                        for u in (mid - d / 2.0) as usize..((mid + d / 2.0).ceil() as usize).min(s.long) {
                            let out = (u as f32 + 0.5 - mid).hypot(v as f32 + 0.5 - d / 2.0);
                            let r = d / 2.0 - 1.0;
                            s.put(u, v, ink, (r - out + 0.5).clamp(0.0, 1.0));
                            // Smaller ones below, a half and a quarter as large: a small bead is not made by leaving out most of a large one.
                            for (part, left) in [(2.0, -d / 4.0), (4.0, d / 4.0)] {
                                let out = (u as f32 + 0.5 - mid - left).hypot(v as f32 + 0.5 - d / 4.0);
                                s.put(u, v + d as usize * 2 + 2, ink, (r / part - out + 0.5).clamp(0.0, 1.0));
                            }
                            // The halo under it: hardly anything in the middle, a little more at its rim, and soft.
                            let far = (out / r).min(1.0);
                            s.put(u, v + d as usize + 1, ink, (0.10 + 0.24 * far * far) * smooth((1.0 - out / r) * 5.0));
                        }
                    }
                }
            }
            Form::Tide => {
                // Two of them: the one behind is only a shade, the one in front has a crest.
                // Above the crest there is air, or its edge would be cut in steps.
                let (air, row) = self.tide();
                s.sized(wide, row as usize * 2);
                for v in 0..row as usize {
                    let y = v as f32 + 0.5 - air;
                    let sink = (y / deep).clamp(0.0, 1.0);
                    let soft = smooth((y + 2.0 * k) / (3.4 * k));
                    let crest = (1.0 - ((y - 2.0 * k) / (3.0 * k)).abs()).max(0.0);
                    let front = soft * (0.62 * (1.0 - sink).powf(1.3) + 0.12).max(crest * 0.95);
                    let behind = soft * (0.36 * (1.0 - sink) + 0.06);
                    for u in 0..s.long {
                        s.put(u, v, self.column(u), front);
                        s.put(u, row as usize + v, self.column(u), behind);
                    }
                }
            }
        }
        s
    }
    /// How large a dot is, from one row to the next, and how many rows there are above the middle one.
    fn dot(&self) -> (f32, f32, f32) {
        let k = self.scale;
        let size = self.size.min(2);
        let (d, down) = (WIDE[size] * k + 0.3 * k, ([4.0, 4.0, 6.0][size] * k).round().max(2.0));
        (d, down, ((self.deep as f32 - d) / 2.0 / down).floor().max(0.0))
    }
    /// How wide a block is: wider than a bar, so that they are seen as blocks and not as dots.
    fn block_wide(&self) -> f32 {
        ((PITCH[self.size.min(2)] - 2.0) * self.scale).round().max(1.0)
    }
    /// How high a block is, from one to the next, and how high the mark of the peak is.
    fn block(&self) -> (f32, f32, f32) {
        let k = self.scale;
        ((3.0 * k).round().max(2.0), (4.0 * k).round().max(3.0), (1.5 * k).round().max(1.0))
    }

    /// The pieces as what is heard wants them. Their number depends on nothing but what the sheet is made for.
    pub fn pieces(&self, heard: &Heard, out: &mut Vec<Sprite>) {
        out.clear();
        let Sizes { p, w, n, k, long, deep } = self.sizes();
        let shown = heard.shown;
        let piece = |cut: [f32; 4], round: f32, map: Map, seen: f32| Sprite { cut, round, map, seen };
        let columns = |i: usize| {
            let x = (i as f32 * p).round();
            (x, x + w)
        };
        match self.form {
            Form::Bars => out.extend((0..n).map(|i| {
                let far = i as f32 / n as f32;
                let (l, r) = columns(i);
                // In whole pixels: at this pace nobody sees less than that.
                let h = (3.0 * k + level(heard.levels, i, n) * (deep - 3.0 * k)).round();
                piece([l, (deep - h) / 2.0, r, (deep + h) / 2.0], w / 2.0, STILL, self.fade(shown, far))
            })),
            Form::Dots => {
                let (d, down, rows) = self.dot();
                out.extend((0..n).map(|i| {
                    let far = i as f32 / n as f32;
                    let (l, _) = columns(i);
                    // The middle dot is always there; the others light up above and below it, one pair after the other.
                    let lit = (level(heard.levels, i, n) * (rows + 0.6)).floor().min(rows);
                    let reach = lit * down + d / 2.0;
                    let mid = (deep / 2.0).floor() + 0.5;
                    piece([l, (mid - reach).floor(), l + d.ceil(), (mid + reach).ceil()], 0.0, STILL, self.fade(shown, far))
                }))
            }
            Form::Blocks => {
                let (tall, step, peak) = self.block();
                let many = ((deep - tall) / step).floor() + 1.0;
                let columns = |i: usize| {
                    let x = (i as f32 * p).round();
                    (x, x + self.block_wide())
                };
                // The sheet stands on its lower side; turned over where they stand on the upper one.
                let turn = |up: f32| if self.down { moved(0.0, -up) } else { [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, deep + up, 1.0]] };
                for i in 0..n {
                    let far = i as f32 / n as f32;
                    let (l, r) = columns(i);
                    let high = (level(heard.levels, i, n) * many * step - (step - tall)).max(tall).round();
                    out.push(piece([l, deep - high, r, deep], k, turn(0.0), self.fade(shown, far)));
                }
                for i in 0..n {
                    let far = i as f32 / n as f32;
                    let (l, r) = columns(i);
                    // The peak stays a moment where the loudest was, and comes down on its own.
                    let top = heard.peaks.get(i).copied().unwrap_or(0.0);
                    let at = (top * many * step).round().max(tall);
                    let above = top > level(heard.levels, i, n) + 0.04;
                    let seen = if above { 0.9 * self.fade(shown, far) } else { 0.0 };
                    out.push(piece([l, deep, r, deep + peak], k, turn(at), seen));
                }
            }
            Form::Silk => {
                // All of one length, or a sliver that is left over would end it.
                let many = (long / self.stretch()).ceil().max(1.0) as usize;
                let step = long / many as f32;
                let mid = deep / 2.0;
                let tips = Tips { step, short: TIP * self.scale };
                let run = heard.phase / std::f32::consts::TAU;
                let whole = together(heard.levels, 0.0, 1.0);
                for (j, wave) in self.waves().into_iter().enumerate() {
                    let part = j as f32 / VEILS as f32;
                    // Its own part of the music, and some of all of it: one that hears nothing would lie there as a stripe.
                    let loud = 0.65 * together(heard.levels, part, part + 1.0 / VEILS as f32) + 0.35 * whole;
                    // Thin where it leaves the pill, full on its way, and drawn out to a point: its shape alone ends it. Were it to
                    // fade, each stretch would be seen as a block a little paler than the last.
                    let half = |u: f32| {
                        let u = u / long;
                        let body = smooth(u / 0.36) * smooth((1.0 - u) / 0.80);
                        let near = 0.80 + 0.6 * flowing(heard.levels, u);
                        ((0.26 + 1.05 * loud * near) * body * self.much()).min(1.0) * mid + 0.02
                    };
                    // Outwards, by whole waves for each turn, or it would jump when the turn begins again.
                    let from = (1.0 - (run * [1.0, 2.0, 1.0][j]).fract()) * wave;
                    out.extend((0..many).flat_map(|i| (0..tips.parts(i, many)).map(move |p| (i, p))).map(|(i, p)| {
                        let (start, end) = ((i as f32 * step).round(), ((i + 1) as f32 * step).round());
                        let (a, b) = tips.part((start, end), i, many, p);
                        let l = (from + a) % wave;
                        let ends = (half(a), half(b));
                        // The lowest picture that is still as high as this has to be.
                        let h = (0..HEIGHTS).rev().find(|h| self.veil(j, *h).1 >= ends.0.max(ends.1)).unwrap_or(0);
                        let (centre, high) = self.veil(j, h);
                        let reach = high + VEIL_AIR / 2.0 - 0.5;
                        let map = slant((l, l + b - a), (a, b), (centre, mid), high, ends);
                        let far = (a + b) / 2.0 / long;
                        let near = |u: f32| smooth(u * long / tips.long());
                        let seen = near(far) * near(1.0 - far);
                        piece([l, centre - reach, l + b - a, centre + reach], 0.0, map, smooth(shown * 2.0 - far) * seen * [0.95, 0.88, 0.84][j])
                    }));
                }
            }
            Form::Aurora => {
                let (from, side) = (self.pill.0.min(long), (long - self.pill.0).max(1.0));
                let floor = if self.down { deep } else { 0.0 };
                let size = LIGHT as f32;
                let one = |j: usize, at: f32, wide: f32, high: f32, seen: f32| {
                    // Never beyond the strip, where it would end in a line.
                    let wide = wide.min((long - at).max(1.0));
                    let (x, y) = (wide * 2.0 / size, high * 2.0 / size);
                    let l = size * j as f32;
                    let map = [[x, 0.0, 0.0], [0.0, y, 0.0], [at - (l + size / 2.0) * x, floor - high, 1.0]];
                    piece([l, 0.0, l + size, size], 0.0, map, (seen * smooth(shown) * self.much()).min(1.0))
                };
                let (bass, mids, high) = (together(heard.levels, 0.0, 0.2), together(heard.levels, 0.2, 0.55), together(heard.levels, 0.55, 1.0));
                let sway = |turn: f32| (heard.drift + turn).sin();
                // Below the words of the pill, a line of light that holds both sides together.
                out.push(one(0, 0.0, from + side * (0.30 + 0.25 * bass), (deep - self.pill.1 * 2.0) / 2.0 + 5.0 * k + 3.0 * k * bass, 0.30 + 0.65 * bass));
                out.push(one(0, from + side * (0.30 + 0.05 * sway(0.0)), side * (0.30 + 0.12 * bass), deep * (0.72 + 0.42 * bass), 0.14 + 0.80 * bass));
                out.push(one(1, from + side * (0.50 + 0.08 * sway(2.1)), side * (0.30 + 0.10 * mids), deep * (0.66 + 0.48 * mids), 0.12 + 0.78 * mids));
                out.push(one(2, from + side * (0.70 + 0.06 * sway(4.2)), side * (0.26 + 0.06 * high), deep * (0.55 + 0.50 * high), 0.08 + 0.72 * high));
            }
            Form::Beads => {
                let d = self.bead();
                let step = BEAD[self.size.min(2)] * k;
                let n = beads(long, self.size, k).0;
                let mid = (deep / 2.0).floor() + if deep as usize % 2 == 1 { 0.5 } else { 0.0 };
                let one = |i: usize, below: bool, wide: f32, seen: f32| {
                    let large = d - 2.0;
                    let x = (i as f32 + 0.5) * (d + 2.0);
                    // The picture that is just large enough.
                    let (x, y, wide_of, half) = if below {
                        (x, d * 1.5 + 1.0, large, d / 2.0)
                    } else if wide > large / 2.0 {
                        (x, d / 2.0, large, d / 2.0)
                    } else if wide > large / 4.0 {
                        (x - d / 4.0, d * 2.25 + 2.0, large / 2.0, d / 4.0)
                    } else {
                        (x + d / 4.0, d * 2.25 + 2.0, large / 4.0, d / 8.0 + 1.0)
                    };
                    let q = wide / wide_of;
                    piece([x - half, y - half, x + half, y + half], 0.0, [[q, 0.0, 0.0], [0.0, q, 0.0], [(i as f32 + 0.5) * step - x * q, mid - y * q, 1.0]], seen)
                };
                // The ones further out never grow as large.
                let most = |far: f32| (step * (1.0 - 0.32 * far) - 1.5 * k).min(deep);
                let least = [2.6, 3.4, 4.4][self.size.min(2)] * k;
                // Half of it is its own and half that of all around it, so that they swell one after the other, as a string of them does.
                let loud = |i: usize| (0.5 * level(heard.levels, i, n) + 0.62 * flowing(heard.levels, i as f32 / (n.max(2) - 1) as f32)).min(1.0);
                for i in 0..n {
                    let far = i as f32 / n as f32;
                    let top = heard.peaks.get(i).copied().unwrap_or(0.0).max(loud(i));
                    // The first one has the pill beside it.
                    let wide = (least + (most(far) * 1.8 - least) * top).min(deep).min((i as f32 + 0.5) * step * 2.0);
                    out.push(one(i, true, wide, smooth(top * 3.0) * self.fade(shown, far)));
                }
                for i in 0..n {
                    let far = i as f32 / n as f32;
                    out.push(one(i, false, least + (most(far) - least) * smooth(loud(i) * 1.05), self.fade(shown, far * 0.8)));
                }
            }
            Form::Tide => {
                let step = self.stretch();
                let many = (long / step).ceil() as usize;
                let (floor, up) = if self.down { (deep, 1.0) } else { (0.0, -1.0) };
                let turn = std::f32::consts::TAU / (long * 0.42).max(1.0);
                let shore = |u: f32| smooth(u / (long * 0.22)) * smooth((long - u) / (long * 0.34));
                let behind = |u: f32| {
                    let at = u / long;
                    let even = (flowing(heard.levels, at - 0.09) + flowing(heard.levels, at) + flowing(heard.levels, at + 0.09)) / 3.0;
                    (0.08 + 0.92 * even.powf(0.8) + 0.05 * (u * turn * 0.7 - heard.phase + 1.9).sin()).clamp(0.02, 0.92)
                };
                let front = |u: f32| {
                    let at = u / long;
                    // Rounder than the bands are: a swell and no teeth.
                    let even = 0.5 * flowing(heard.levels, at) + 0.25 * (flowing(heard.levels, at - 0.05) + flowing(heard.levels, at + 0.05));
                    (0.06 + 0.84 * even.powf(0.85) + 0.045 * (u * turn - heard.phase).sin()).clamp(0.02, 0.86)
                };
                for (j, high) in [&behind as &dyn Fn(f32) -> f32, &front].into_iter().enumerate() {
                    let low = self.tide().1 * if j == 0 { 2.0 } else { 1.0 };
                    let top = low - self.tide().1;
                    out.extend((0..many).map(|i| {
                        let (a, b) = (i as f32 * step, ((i + 1) as f32 * step).min(long));
                        let h = |u: f32| (high(u) * shore(u) * self.much() * deep).max(0.4);
                        let (from, to) = (h(a), h(b));
                        let far = (a + b) / 2.0 / long;
                        let map = slant((a, b), (a, b), (low, floor), deep, (from, to));
                        // Turned over where it stands on the upper side.
                        let map = if up < 0.0 { [map[0], [map[1][0], -map[1][1], map[1][2]], [map[2][0], map[2][1] + 2.0 * map[1][1] * low, map[2][2]]] } else { map };
                        piece([a, top, b, low], 0.0, map, smooth(shown * 2.0 - far) * smooth((from + to) / (11.0 * k)))
                    }));
                }
            }
            Form::Edge => out.extend((0..self.long).map(|u| {
                let x = u as f32 + 0.5;
                // The outline with its crests, as the liquid swings it.
                let crest = flowing(heard.levels, x / long) * (0.55 - 0.45 * (x / (26.0 * k) * std::f32::consts::TAU).cos());
                let high = deep * 0.24 + crest * deep * 0.7 * smooth(x / (8.0 * k)) * smooth((long - x) / (8.0 * k));
                piece([u as f32, 0.0, u as f32 + 1.0, high], 0.0, STILL, smooth(shown))
            })),
        }
    }
}

/// The corner of the cut of a piece, moved as it is moved.
fn carried(m: &Map, x: f32, y: f32) -> (f32, f32) {
    let w = x * m[0][2] + y * m[1][2] + m[2][2];
    ((x * m[0][0] + y * m[1][0] + m[2][0]) / w, (x * m[0][1] + y * m[1][1] + m[2][1]) / w)
}
/// The way back, or none where the piece has no size.
fn back(m: &Map) -> Option<Map> {
    let c = |a: usize, b: usize, c: usize, d: usize| m[a][b] * m[c][d] - m[a][d] * m[c][b];
    let of = [[c(1, 1, 2, 2), c(0, 2, 2, 1), c(0, 1, 1, 2)], [c(1, 2, 2, 0), c(0, 0, 2, 2), c(0, 2, 1, 0)], [c(1, 0, 2, 1), c(0, 1, 2, 0), c(0, 0, 1, 1)]];
    let whole = m[0][0] * of[0][0] + m[0][1] * of[1][0] + m[0][2] * of[2][0];
    (whole.abs() > 1e-6).then(|| of.map(|row| row.map(|v| v / whole)))
}

/// The pieces as they would be seen, painted into a strip of this size.
pub fn compose(sheet: &Strip, pieces: &[Sprite], long: usize, deep: usize, out: &mut Strip) {
    out.sized(long, deep);
    for s in pieces.iter().filter(|s| s.seen > 0.004) {
        let [l, t, r, b] = s.cut;
        if r <= l || b <= t {
            continue;
        }
        let Some(way) = back(&s.map) else { continue };
        let at = [(l, t), (r, t), (l, b), (r, b)].map(|c| carried(&s.map, c.0, c.1));
        let (x0, x1) = at.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = at.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        for u in x0.floor().max(0.0) as usize..(x1.ceil().max(0.0) as usize).min(long) {
            // Upright lines stay upright in every map, so a column of the strip comes from one column of the sheet. Its edges are
            // softened as they are seen, however much the piece is stretched.
            let x = carried(&way, u as f32 + 0.5, 0.0).0;
            let (top, low) = (carried(&s.map, x, t).1, carried(&s.map, x, b).1);
            let (mid, half) = (((x0 + x1) / 2.0, (top + low) / 2.0), ((x1 - x0) / 2.0, (low - top).abs() / 2.0));
            for v in y0.floor().max(0.0) as usize..(y1.ceil().max(0.0) as usize).min(deep) {
                let cover = inside((u as f32 + 0.5, v as f32 + 0.5), mid, half, s.round) * s.seen.min(1.0);
                if cover > 0.0 {
                    let from = carried(&way, u as f32 + 0.5, v as f32 + 0.5);
                    let c = sheet.at(from.0, from.1);
                    out.over(u, v, c.map(|x| x * cover));
                }
            }
        }
    }
}

/// How many veils there are, and lights.
const VEILS: usize = 3;
/// Above and below each picture of a veil together, for its lines are wider than where they are.
const VEIL_AIR: f32 = 8.0;
/// Over how much of its way a veil comes out of nothing at each end.
const TIP: f32 = 16.0;
/// In how many heights each is there.
const HEIGHTS: usize = 8;
/// How large the picture of a light is.
const LIGHT: usize = 64;

/// What is heard, for the looks that flow. A beat comes at once, and what flows cannot: it swells quickly and sinks slowly, and it
/// neither sets off nor stops with a jerk, for it follows something that follows the music.
#[derive(Clone, Copy, Debug)]
pub struct Calm {
    pub now: [f32; crate::ear::BANDS],
    before: [f32; crate::ear::BANDS],
}
impl Default for Calm {
    fn default() -> Calm {
        Calm { now: [0.0; crate::ear::BANDS], before: [0.0; crate::ear::BANDS] }
    }
}
impl Calm {
    pub fn step(&mut self, heard: &[f32; crate::ear::BANDS], dt: f32) {
        let follow = |at: &mut f32, to: f32| {
            let pace = if to > *at { 17.0 } else { 7.0 };
            *at += (to - *at) * (1.0 - (-dt * pace).exp());
        };
        for ((now, before), l) in self.now.iter_mut().zip(&mut self.before).zip(heard) {
            follow(before, *l);
            follow(now, *before);
        }
    }
}

/// How long the halo of a bead is held, and how fast it comes down then, in heights a second.
const HELD: f32 = 0.08;
const FALL: f32 = 1.5;
/// The peak of a block stays longer and comes down slower.
pub const BLOCK: (f32, f32) = (0.35, 0.9);
pub const HALO: (f32, f32) = (HELD, FALL);

/// How many there are of them for a look, if it has any, and how they sink.
pub fn sinking(form: Form, long: f32, size: usize, scale: f32) -> Option<(usize, (f32, f32))> {
    match form {
        Form::Beads => Some((beads(long, size, scale).0, HALO)),
        Form::Blocks => Some((count(long, size, scale), BLOCK)),
        _ => None,
    }
}
/// The halos of the beads and the peaks of the blocks, which go on sinking after the sound has stopped.
#[derive(Clone, Debug, Default)]
pub struct Peaks {
    pub high: Vec<f32>,
    /// For so long each still stays where it is.
    held: Vec<f32>,
}
impl Peaks {
    /// `dt` seconds on. Says whether any of them is still above what is heard.
    pub fn step(&mut self, levels: &[f32], n: usize, dt: f32, (held, fall): (f32, f32)) -> bool {
        self.high.resize(n, 0.0);
        self.held.resize(n, 0.0);
        let mut up = false;
        for i in 0..n {
            let now = level(levels, i, n);
            if now >= self.high[i] {
                (self.high[i], self.held[i]) = (now, held);
            } else if self.held[i] > 0.0 {
                self.held[i] -= dt;
            } else {
                self.high[i] = (self.high[i] - fall * dt).max(now);
            }
            up |= self.high[i] > now + 0.001;
        }
        up
    }
}

/// How a strip lies on the screen: from where it begins, so far in pixels for one step along it, and so far for one across.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lie {
    pub at: (f32, f32),
    pub along: (f32, f32),
    pub across: (f32, f32),
}
impl Lie {
    pub fn point(&self, u: f32, v: f32) -> (f32, f32) {
        (self.at.0 + u * self.along.0 + v * self.across.0, self.at.1 + u * self.along.1 + v * self.across.1)
    }
}

/// The strip as it stands on the screen: where its upper left corner is, its size, and the pixels in rows.
pub fn turned(s: &Strip, lie: &Lie) -> ((f32, f32), usize, usize, Vec<u32>) {
    let (a, b) = (lie.point(0.0, 0.0), lie.point(s.long as f32, s.deep as f32));
    let at = (a.0.min(b.0), a.1.min(b.1));
    let (w, h) = ((a.0 - b.0).abs() as usize, (a.1 - b.1).abs() as usize);
    let mut out = vec![0; w * h];
    for v in 0..s.deep {
        for u in 0..s.long {
            let (x, y) = lie.point(u as f32 + 0.5, v as f32 + 0.5);
            let (x, y) = ((x - at.0) as usize, (y - at.1) as usize);
            if x < w && y < h {
                out[y * w + x] = s.px[v * s.long + u];
            }
        }
    }
    (at, w, h, out)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const RED: Colour = Colour { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
    const ALL: [Form; 8] = [Form::Bars, Form::Silk, Form::Aurora, Form::Beads, Form::Tide, Form::Dots, Form::Blocks, Form::Edge];

    fn made(form: Form, size: usize) -> Made {
        let deep = if matches!(form, Form::Aurora | Form::Tide) { 44 } else { 28 };
        Made { form, size, scale: 1.0, long: 168, deep, tones: (RED, RED), down: true, even: false, pill: (80.0, 16.0) }
    }
    fn drawn(m: &Made, level: f32, shown: f32) -> Strip {
        let levels = [level; 28];
        let mut pieces = vec![];
        m.pieces(&Heard { levels: &levels, peaks: &[], phase: 0.3, drift: 0.3, shown }, &mut pieces);
        let mut out = Strip::default();
        compose(&m.sheet(), &pieces, m.long, m.deep, &mut out);
        out
    }
    fn lit(s: &Strip) -> u32 {
        s.px.iter().map(|p| p >> 24).sum()
    }

    #[test]
    fn as_many_as_there_were_stand_beside_the_clock() {
        assert_eq!(count(BESIDE, 1, 1.0), 28);
        assert_eq!(count(BESIDE, 0, 1.0), 42);
        assert_eq!(count(BESIDE, 2, 1.0), 19);
        assert_eq!(count(BESIDE * 1.5, 1, 1.5), 28);
        assert_eq!(count(1.0, 1, 1.0), 0);
    }
    #[test]
    fn every_band_is_heard_however_many_stand() {
        let mut levels = [0.0; 28];
        for hot in 0..28 {
            levels = [0.0; 28];
            levels[hot] = 1.0;
            for n in [19, 28] {
                assert!((0..n).any(|k| level(&levels, k, n) == 1.0), "{hot} of {n}");
            }
            for n in [42, 100] {
                assert!((0..n).map(|k| level(&levels, k, n)).fold(0.0, f32::max) > 0.5, "{hot} of {n}");
            }
        }
        assert_eq!(level(&levels, 27, 28), 1.0);
        assert_eq!(level(&[], 0, 3), 0.0);
    }
    #[test]
    fn a_louder_song_shows_more_of_every_look() {
        for form in ALL {
            for size in 0..3 {
                let m = made(form, size);
                let (quiet, loud) = (drawn(&m, 0.0, 1.0), drawn(&m, 1.0, 1.0));
                assert!(lit(&loud) > lit(&quiet), "{form:?} {size} {} {}", lit(&loud), lit(&quiet));
                // Premultiplied: no colour is brighter than its pixel is solid.
                assert!(loud.px.iter().all(|p| (p >> 16 & 255) <= p >> 24), "{form:?}");
                assert_eq!(lit(&drawn(&m, 1.0, 0.0)), 0, "{form:?}");
                // Too small to hold anything is no reason to fail.
                drawn(&Made { long: 3, deep: 1, ..m }, 1.0, 1.0);
                drawn(&Made { long: 0, deep: 0, ..m }, 1.0, 1.0);
            }
        }
    }
    #[test]
    fn the_tips_of_a_veil_fade_in_steps_too_small_to_see() {
        for long in [90, 115, 168, 300, 700, 2500] {
            let mut pieces = vec![];
            Made { long, ..made(Form::Silk, 1) }.pieces(&Heard { levels: &[0.8; 28], peaks: &[], phase: 0.7, drift: 0.0, shown: 1.0 }, &mut pieces);
            let one = &pieces[..pieces.len() / VEILS];
            // Faint at both ends, and never much paler or stronger than the part before.
            assert!(one[0].seen < 0.06 && one.last().unwrap().seen < 0.06, "{long}: {} {}", one[0].seen, one.last().unwrap().seen);
            for w in one.windows(2) {
                assert!((w[0].seen - w[1].seen).abs() < 0.36, "{long}: {} {}", w[0].seen, w[1].seen);
            }
            // What fades is narrow, however long the bar is.
            assert!(one.iter().filter(|s| s.seen < 0.9).all(|s| s.cut[2] - s.cut[0] <= 6.0), "{long}");
        }
    }
    #[test]
    fn a_line_across_the_whole_bar_takes_no_more_pieces() {
        for form in [Form::Silk, Form::Aurora, Form::Tide] {
            let n = |long: usize| {
                let mut out = vec![];
                Made { long, ..made(form, 1) }.pieces(&Heard { levels: &[1.0; 28], peaks: &[], phase: 1.0, drift: 1.0, shown: 1.0 }, &mut out);
                out.len()
            };
            for long in [200, 700, 1500, 2500] {
                assert!(n(long) <= n(168), "{form:?} {long}");
            }
        }
    }
    #[test]
    fn how_many_pieces_there_are_does_not_hang_on_the_music() {
        for form in ALL {
            let m = made(form, 1);
            let n = |level: f32| {
                let mut out = vec![];
                m.pieces(&Heard { levels: &[level; 28], peaks: &[1.0; 28], phase: 1.0, drift: 1.0, shown: 0.5 }, &mut out);
                out.len()
            };
            assert!(n(0.0) == n(1.0) && n(0.0) > 0, "{form:?}");
        }
    }
    #[test]
    fn stretches_side_by_side_make_one_line() {
        let mut levels = [0.0; 28];
        levels[10..18].fill(1.0);
        for (form, down) in [(Form::Silk, true), (Form::Tide, true), (Form::Tide, false)] {
            let m = Made { down, ..made(form, 1) };
            let mut pieces = vec![];
            m.pieces(&Heard { levels: &levels, peaks: &[], phase: 0.7, drift: 0.0, shown: 1.0 }, &mut pieces);
            for (i, s) in pieces.iter().enumerate() {
                let [l, t, r, b] = s.cut;
                let (near, far) = (carried(&s.map, l, t), carried(&s.map, r, t));
                let (low, lower) = (carried(&s.map, l, b), carried(&s.map, r, b));
                assert!((near.0 - low.0).abs() < 0.01 && (far.0 - lower.0).abs() < 0.01 && far.0 > near.0, "{form:?} {i}");
                if form == Form::Tide {
                    // It stands on the floor, which is the lower side of the screen.
                    let floor = if down { m.deep as f32 } else { 0.0 };
                    assert!((low.1 - floor).abs() < 0.01 && (lower.1 - floor).abs() < 0.01, "{i} {low:?}");
                } else {
                    assert!((near.1 + low.1 - m.deep as f32).abs() < 0.01, "{i}");
                }
                // And the next of the same line begins where this one ends.
                if let Some(n) = pieces.get(i + 1).filter(|n| n.cut[1] == t) {
                    let next = carried(&n.map, n.cut[0], n.cut[1]);
                    assert!((next.0 - far.0).abs() < 0.01 && (next.1 - far.1).abs() < 0.01, "{form:?} {i}");
                }
                let w = back(&s.map).unwrap();
                let there = carried(&s.map, l + 1.0, t + 5.0);
                let again = carried(&w, there.0, there.1);
                assert!((again.0 - l - 1.0).abs() < 0.01 && (again.1 - t - 5.0).abs() < 0.2, "{i} {again:?}");
            }
        }
    }
    #[test]
    fn a_turn_ends_where_it_began() {
        let levels: [f32; 28] = std::array::from_fn(|i| 0.4 + 0.3 * (i as f32).sin());
        for form in [Form::Silk, Form::Aurora, Form::Tide] {
            let m = made(form, 1);
            let at = |turn: f32| {
                let (mut pieces, mut out) = (vec![], Strip::default());
                m.pieces(&Heard { levels: &levels, peaks: &[], phase: turn, drift: turn, shown: 1.0 }, &mut pieces);
                compose(&m.sheet(), &pieces, m.long, m.deep, &mut out);
                out
            };
            let (a, b) = (at(0.0005), at(std::f32::consts::TAU - 0.0005));
            let most = a.px.iter().zip(&b.px).map(|(a, b)| (a >> 24).abs_diff(b >> 24)).max().unwrap();
            assert!(most < 40, "{form:?} {most}");
        }
    }
    #[test]
    fn nothing_ends_in_a_line() {
        for form in [Form::Silk, Form::Aurora, Form::Tide] {
            let m = made(form, 2);
            let s = drawn(&m, 1.0, 1.0);
            let most = |u: usize| (0..s.deep).map(|v| s.px[v * s.long + u] >> 24).max().unwrap();
            assert!(most(s.long - 1) < 40, "{form:?} {}", most(s.long - 1));
            if form != Form::Aurora {
                assert!(most(0) < 140, "{form:?} {}", most(0));
            }
        }
    }
    #[test]
    fn the_light_leaves_the_words_of_the_pill_alone() {
        let s = drawn(&Made { long: 230, ..made(Form::Aurora, 1) }, 1.0, 1.0);
        let at = |u: usize, v: usize| s.px[v * s.long + u] >> 24;
        assert!(at(0, 22) < 30 && at(30, 22) < 30, "{} {}", at(0, 22), at(30, 22));
        assert!(at(0, 42) > 90 && at(130, 30) > 60, "{} {}", at(0, 42), at(130, 30));
    }
    #[test]
    fn a_hard_beat_moves_what_flows_without_a_jerk() {
        // Two beats a second, each there at once and gone a tenth of a second later.
        let (mut calm, mut last, mut speed) = (Calm::default(), 0.0_f32, 0.0_f32);
        let (mut jerk, mut step, mut most) = (0.0_f32, 0.0_f32, 0.0_f32);
        for frame in 0..240 {
            let loud = if frame % 30 < 6 { 1.0 } else { 0.1 };
            calm.step(&[loud; crate::ear::BANDS], 1.0 / 60.0);
            let new = calm.now[0] - last;
            (jerk, step, most) = (jerk.max((new - speed).abs()), step.max(new.abs()), most.max(calm.now[0]));
            (last, speed) = (calm.now[0], new);
        }
        // The bars would go nine tenths of the way in one picture.
        assert!(step < 0.14 && jerk < 0.075, "{step} {jerk}");
        // And the beat is still to be seen.
        assert!(most > 0.5, "{most}");
        // It comes to rest.
        (0..180).for_each(|_| calm.step(&[0.0; crate::ear::BANDS], 1.0 / 60.0));
        assert!(calm.now[0] < 0.004, "{}", calm.now[0]);
    }
    #[test]
    fn peaks_stay_a_moment_and_come_down() {
        let mut p = Peaks::default();
        assert!(!p.step(&[1.0; 28], 28, 0.016, HALO));
        let mut up = p.step(&[0.0; 28], 28, 0.05, HALO);
        assert!(up && p.high[0] == 1.0, "held");
        let mut after = 0.0;
        while up {
            up = p.step(&[0.0; 28], 28, 0.016, HALO);
            after += 0.016;
            assert!(after < 3.0);
        }
        assert!(after > 0.4 && p.high.iter().all(|h| *h < 0.02), "{after}");
    }
    #[test]
    fn a_strip_turns_to_every_side() {
        let mut s = Strip::default();
        s.sized(3, 2);
        s.px.copy_from_slice(&[1, 2, 3, 4, 5, 6]);
        let lie = |at, along, across| Lie { at, along, across };
        // As it is.
        assert_eq!(turned(&s, &lie((10.0, 20.0), (1.0, 0.0), (0.0, 1.0))), ((10.0, 20.0), 3, 2, vec![1, 2, 3, 4, 5, 6]));
        // Before the pill it runs to the left.
        assert_eq!(turned(&s, &lie((10.0, 20.0), (-1.0, 0.0), (0.0, 1.0))), ((7.0, 20.0), 3, 2, vec![3, 2, 1, 6, 5, 4]));
        // At the right side of the screen, below the pill: down, and leftwards into the screen.
        assert_eq!(turned(&s, &lie((10.0, 20.0), (0.0, 1.0), (-1.0, 0.0))), ((8.0, 20.0), 2, 3, vec![4, 1, 5, 2, 6, 3]));
    }
    #[test]
    fn loudness_of_any_number_of_pieces_from_any_number_of_bands() {
        let l = [0.2, 0.8, 0.4, 0.6];
        assert_eq!((level(&[], 0, 4), level(&l, 0, 0)), (0.0, 0.0));
        // Fewer pieces than bands: the loudest of those each stands for. More: between two.
        assert_eq!([level(&l, 0, 2), level(&l, 1, 2)], [0.8, 0.6]);
        assert_eq!([level(&l, 0, 7), level(&l, 2, 7), level(&l, 6, 7)], [0.2, 0.8, 0.6]);
        assert!((level(&l, 1, 7) - 0.5).abs() < 1e-6);
        for n in 1..40 {
            assert!((0..n).all(|k| (0.2..=0.8).contains(&level(&l, k, n))), "{n}");
        }
        assert_eq!((flowing(&[], 0.5), flowing(&[0.7], 0.5), together(&[], 0.0, 1.0), together(&l, 0.5, 0.5)), (0.0, 0.7, 0.0, 0.0));
        for i in -10..30 {
            assert!((0.0..=1.0).contains(&flowing(&l, i as f32 * 0.1)));
        }
    }
    #[test]
    fn a_strip_of_nothing_is_clear() {
        assert_eq!(Strip::default().at(3.0, 3.0), [0.0; 4]);
    }
}
