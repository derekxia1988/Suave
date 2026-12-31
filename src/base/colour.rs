//! Colours, red, green and blue from 0 to 1 as the screen takes them, not premultiplied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colour {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
#[allow(dead_code)]
impl Colour {
    pub const BLACK: Colour = Colour { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const WHITE: Colour = Colour { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    /// The same colour with this opacity.
    pub fn alpha(self, a: f32) -> Colour {
        Colour { a, ..self }
    }
    /// The same colour with this much of its opacity.
    pub fn faint(self, k: f32) -> Colour {
        self.alpha(self.a * k)
    }
    /// `t` of the way to `o`, opacity included.
    pub fn mix(self, o: Colour, t: f32) -> Colour {
        // An animation may run a hair past its end, and a colour must not; NaN counts as the start.
        let t = if t > 0.0 { t.min(1.0) } else { 0.0 };
        // In this form both ends come out exactly.
        let m = |a: f32, b: f32| a * (1.0 - t) + b * t;
        Colour { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    /// How bright it looks (relative luminance as WCAG defines it), 0 to 1.
    pub fn luminance(self) -> f32 {
        // What reaches the eye, from what is written into the picture.
        let light = |v: f32| match v.clamp(0.0, 1.0) {
            v if v > 0.04045 => ((v + 0.055) / 1.055).powf(2.4),
            v => v / 12.92,
        };
        [(self.r, 0.2126), (self.g, 0.7152), (self.b, 0.0722)].into_iter().map(|(v, share)| share * light(v)).sum()
    }
    /// How well one can be read on the other (contrast ratio as WCAG defines it), 1 to 21.
    pub fn contrast(self, o: Colour) -> f32 {
        let glare = |c: Colour| c.luminance() + 0.05;
        let ratio = glare(self) / glare(o);
        ratio.max(ratio.recip())
    }
}
/// The colour that stands for a picture (opaque BGRA, 8 bits each): the hue that covers most of it, weighted by how colourful
/// and how well visible each pixel is. None for a picture that is close to grey. Must not be fooled by a large nearly
/// black or white area with a slight cast. 160x90 pixels must take well under a millisecond.
pub fn dominant(bgra: &[u8]) -> Option<Colour> {
    // The colour circle in 24 slices of 15 degrees: weight, then red, green and blue times weight.
    let mut slices = [[0u64; 4]; 24];
    let (mut total, mut pixels) = (0u64, 0u64);
    for p in bgra.as_chunks::<4>().0 {
        pixels += 1;
        let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = most - least;
        // The difference itself and not the saturation: a nearly black pixel with a cast is "fully saturated". Then what
        // is nearly black counts less, and so does what is nearly white.
        let w = (chroma - 24).max(0) * (most - 32).clamp(0, 64) * (232 - least).clamp(0, 72);
        if w == 0 {
            continue;
        }
        // The hue, 256 steps to each sixth of the circle.
        let hue = if most == r {
            (g - b) * 256 / chroma
        } else if most == g {
            512 + (b - r) * 256 / chroma
        } else {
            1024 + (r - g) * 256 / chroma
        };
        let w = w as u64;
        let s = &mut slices[hue.rem_euclid(1536) as usize / 64];
        *s = [s[0] + w, s[1] + w * r as u64, s[2] + w * g as u64, s[3] + w * b as u64];
        total += w;
    }
    // Less than this on average is a grey picture: about one pixel in a hundred in full colour.
    if total == 0 || total < pixels * 11_520 {
        return None;
    }
    // A hue often lies on the border of two slices, so three neighbours are judged together.
    let three = |i: usize| [slices[(i + 23) % 24], slices[i], slices[(i + 1) % 24]];
    let best = (0..24).max_by_key(|&i| (three(i).iter().map(|s| s[0]).sum::<u64>(), slices[i][0]))?;
    let sum = three(best).iter().fold([0u64; 4], |a, s| [a[0] + s[0], a[1] + s[1], a[2] + s[2], a[3] + s[3]]);
    let part = |v: u64| (v as f64 / sum[0] as f64 / 255.0) as f32;
    Some(Colour { r: part(sum[1]), g: part(sum[2]), b: part(sum[3]), a: 1.0 })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Colour {
        Colour { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }
    /// A picture in bands: so many pixels of each colour.
    fn bands(of: &[((u8, u8, u8), usize)]) -> Vec<u8> {
        of.iter().flat_map(|&((r, g, b), n)| [b, g, r, 255].repeat(n)).collect()
    }
    fn near(c: Option<Colour>, r: u8, g: u8, b: u8) -> bool {
        let w = rgb(r, g, b);
        c.is_some_and(|c| (c.r - w.r).abs() < 0.03 && (c.g - w.g).abs() < 0.03 && (c.b - w.b).abs() < 0.03 && c.a == 1.0)
    }

    #[test]
    fn a_mix_starts_and_ends_exactly_and_never_leaves() {
        let (a, b) = (rgb(13, 200, 77).alpha(0.3), rgb(240, 1, 99));
        assert_eq!((a.mix(b, 0.0), a.mix(b, 1.0)), (a, b));
        assert_eq!((a.mix(b, -3.0), a.mix(b, 7.0), a.mix(b, f32::NAN)), (a, b, a));
        for k in 0..=1000 {
            let c = a.mix(b, k as f32 / 1000.0);
            let within = |x: f32, p: f32, q: f32| x >= p.min(q) - 1e-6 && x <= p.max(q) + 1e-6;
            assert!(within(c.r, a.r, b.r) && within(c.g, a.g, b.g) && within(c.b, a.b, b.b) && within(c.a, a.a, b.a));
        }
    }
    #[test]
    fn contrast_is_as_the_guidelines_say() {
        assert!((Colour::BLACK.contrast(Colour::WHITE) - 21.0).abs() < 0.001);
        assert!((Colour::WHITE.contrast(Colour::BLACK) - 21.0).abs() < 0.001);
        assert_eq!(Colour::WHITE.contrast(Colour::WHITE), 1.0);
        // #767676 is the well-known lightest grey that may carry small text on white.
        assert!((rgb(0x76, 0x76, 0x76).contrast(Colour::WHITE) - 4.54).abs() < 0.01);
        let mut last = -1.0;
        for v in 0..=255 {
            let l = rgb(v, v, v).luminance();
            assert!(l > last && (0.0..=1.000_001).contains(&l));
            last = l;
        }
    }
    #[test]
    fn a_grey_picture_has_no_colour() {
        for v in 0..=255 {
            assert_eq!(dominant(&bands(&[((v, v, v), 100)])), None, "{v}");
        }
        assert_eq!(dominant(&[]), None);
        assert_eq!(dominant(&[1, 2, 3]), None);
        let checks = bands(&[((0, 0, 0), 500), ((255, 255, 255), 500), ((128, 130, 127), 500)]);
        assert_eq!(dominant(&checks), None);
    }
    #[test]
    fn a_cast_over_black_or_white_is_no_colour() {
        for c in [(14, 8, 30), (30, 20, 46), (4, 0, 24), (250, 246, 236), (255, 240, 222), (232, 240, 255)] {
            assert_eq!(dominant(&bands(&[(c, 14_400)])), None, "{c:?}");
        }
        for dull in [(12, 8, 34), (252, 248, 238)] {
            let p = bands(&[(dull, 9000), ((230, 120, 20), 1500)]);
            assert!(near(dominant(&p), 230, 120, 20), "{dull:?} {:?}", dominant(&p));
        }
    }
    #[test]
    fn every_hue_is_found_as_it_is() {
        for hue in 0..360 {
            let f = |n: f32| {
                let k = (n + hue as f32 / 60.0) % 6.0;
                (220.0 - 180.0 * k.min(4.0 - k).clamp(0.0, 1.0)) as u8
            };
            let (r, g, b) = (f(5.0), f(3.0), f(1.0));
            let p = bands(&[((r, g, b), 300), ((90, 90, 90), 300)]);
            assert!(near(dominant(&p), r, g, b), "{hue}: {:?}", dominant(&p));
        }
    }
    #[test]
    fn the_larger_area_wins_and_a_vivid_one_counts_more() {
        let p = bands(&[((200, 30, 30), 600), ((30, 60, 200), 400)]);
        assert!(near(dominant(&p), 200, 30, 30));
        let p = bands(&[((140, 110, 100), 600), ((20, 200, 60), 300)]);
        assert!(near(dominant(&p), 20, 200, 60));
        // Red on both sides of the start of the circle is one hue.
        let p = bands(&[((210, 40, 60), 350), ((210, 60, 40), 350), ((40, 60, 210), 500)]);
        assert!(near(dominant(&p), 210, 50, 50), "{:?}", dominant(&p));
    }
    #[test]
    fn noise_never_panics_and_stays_in_range() {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for n in 0..400 {
            let p: Vec<u8> = (0..n * 7 % 997)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    x as u8
                })
                .collect();
            if let Some(c) = dominant(&p) {
                assert!([c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)) && c.a == 1.0);
            }
        }
    }
}
