//! The looks of the app icons: as they are, dark, tinted in the one hue of everything, or clear like the glass. Only pixels are
//! worked on here.
use crate::motion::{lerp, smooth};
use crate::prefs::IconLook;
use crate::theme::oklch;
use std::sync::OnceLock;

/// What the icons are dressed in: the look, and what of the theme it goes by. What does not matter to a look is left at nothing, so
/// that a change which does not show makes nothing anew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dress {
    look: IconLook,
    dark: bool,
    hue: u16,
    /// In twentieths.
    strength: u8,
}
impl Dress {
    pub fn new(look: IconLook, dark: bool, hue: f32, strength: f32) -> Dress {
        match look {
            IconLook::Plain => Dress::default(),
            IconLook::Dark => Dress { look, dark, hue: 0, strength: 0 },
            IconLook::Tinted | IconLook::Clear => {
                let strength = (strength.clamp(0.0, 4.0) * 20.0).round() as u8;
                // With no colour there is no hue either.
                let hue = if strength == 0 { 0 } else { hue.rem_euclid(360.0).round() as u16 % 360 };
                Dress { look, dark, hue, strength }
            }
        }
    }
    pub fn plain(self) -> bool {
        self.look == IconLook::Plain
    }
}

/// Alpha up to this says nothing about what an icon looks like.
const FAINT: u8 = 32;

/// From what is written in a picture to the light it gives.
fn light(v: u8) -> f32 {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|k| {
            let v = k as f32 / 255.0;
            if v > 0.04045 {
                ((v + 0.055) / 1.055).powf(2.4)
            } else {
                v / 12.92
            }
        })
    })[v as usize]
}
/// How light a colour looks to the eye, from 0 to 1.
fn lightness([r, g, b]: [u8; 3]) -> f32 {
    static ROOT: OnceLock<[f32; 1025]> = OnceLock::new();
    let y = 0.2126 * light(r) + 0.7152 * light(g) + 0.0722 * light(b);
    ROOT.get_or_init(|| std::array::from_fn(|k| (k as f32 / 1024.0).cbrt()))[(y * 1024.0).round().clamp(0.0, 1024.0) as usize]
}
/// The grey that looks this light.
fn grey(l: f32) -> f32 {
    let y = l.clamp(0.0, 1.0).powi(3);
    if y <= 0.003_130_8 {
        12.92 * y
    } else {
        1.055 * y.powf(1.0 / 2.4) - 0.055
    }
}
/// How far from grey, 0 to 1.
fn colourful([r, g, b]: [u8; 3]) -> f32 {
    f32::from(r.max(g).max(b) - r.min(g).min(b)) / 255.0
}
/// Red, green and blue of a pixel as they were before they were multiplied by its alpha.
fn straight(p: &[u8]) -> [u8; 3] {
    let a = u32::from(p[3].max(1));
    let back = |v: u8| ((u32::from(v) * 255 + a / 2) / a).min(255) as u8;
    [back(p[2]), back(p[1]), back(p[0])]
}

/// What an icon is like as a whole.
#[derive(Debug, Default)]
struct Seen {
    /// Its darkest and lightest parts, the odd pixel left aside.
    low: f32,
    high: f32,
    mean: f32,
    /// How colourful it is on the whole.
    colour: f32,
    /// How much of the smallest box around it it fills. A tile fills most of it, a sign on nothing does not.
    fills: f32,
    /// How much of its edge is white or close to it.
    pale_edge: f32,
}
fn look_over(bgra: &[u8], w: usize, h: usize) -> Seen {
    const SLOTS: usize = 64;
    let mut slots = [0u32; SLOTS];
    let (mut all, mut mean, mut colour, mut solid) = (0u32, 0.0f32, 0.0f32, 0u32);
    let (mut edge, mut pale) = (0u32, 0u32);
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    let solid_at = |x: usize, y: usize| bgra[(y * w + x) * 4 + 3] > 128;
    for y in 0..h {
        for x in 0..w {
            let p = &bgra[(y * w + x) * 4..][..4];
            if p[3] <= FAINT {
                continue;
            }
            let c = straight(p);
            let l = lightness(c);
            slots[((l * SLOTS as f32) as usize).min(SLOTS - 1)] += 1;
            all += 1;
            mean += l;
            colour += colourful(c);
            if p[3] > 128 {
                solid += 1;
                (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
                let out = x == 0 || y == 0 || x + 1 == w || y + 1 == h || !solid_at(x - 1, y) || !solid_at(x + 1, y) || !solid_at(x, y - 1) || !solid_at(x, y + 1);
                if out {
                    edge += 1;
                    pale += (l > 0.82 && colourful(c) < 0.14) as u32;
                }
            }
        }
    }
    if all == 0 {
        return Seen::default();
    }
    // The first slot with more than this much of the picture below it, or at it.
    let at = |share: f32| {
        let mut left = (all as f32 * share).ceil() as u32;
        let found = slots.iter().position(|n| {
            let here = *n >= left.max(1);
            left = left.saturating_sub(*n);
            here
        });
        (found.unwrap_or(SLOTS - 1) as f32 + 0.5) / SLOTS as f32
    };
    let boxed = right.saturating_sub(left) * bottom.saturating_sub(top);
    Seen {
        low: at(0.015),
        high: at(0.985),
        mean: mean / all as f32,
        colour: colour / all as f32,
        fills: solid as f32 / boxed.max(1) as f32,
        pale_edge: pale as f32 / edge.max(1) as f32,
    }
}

/// Where a pixel of lightness `l` stands on the way from the darkest (0) to the lightest (1) of its icon. An icon of one tone only
/// stands at `flat`, where it can be read, whatever its tone was.
fn place(seen: &Seen, l: f32, flat: f32) -> f32 {
    let spread = seen.high - seen.low;
    let wide = smooth((spread - 0.05) / 0.15);
    let stretched = ((l - seen.low) / spread.max(1e-3)).clamp(0.0, 1.0);
    lerp((flat + (l - seen.mean)).clamp(0.0, 1.0), stretched, wide)
}

/// Dresses the pixels of one icon: rows from top to bottom, blue, green, red and alpha, the colours multiplied by alpha. A buffer
/// that does not have this size stays as it is.
pub fn dress(bgra: &mut [u8], w: usize, h: usize, d: Dress) {
    if d.plain() || w == 0 || h == 0 || w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(bgra.len()) {
        return;
    }
    let seen = look_over(bgra, w, h);
    match d.look {
        IconLook::Plain => {}
        IconLook::Dark => darken(bgra, &seen, d.dark),
        IconLook::Tinted | IconLook::Clear => shade(bgra, &seen, d),
    }
}

/// Shades of one hue, or pale and see-through ones: the shapes stay, and so does what is lighter than what.
fn shade(bgra: &mut [u8], seen: &Seen, d: Dress) {
    let clear = d.look == IconLook::Clear;
    let (strength, hue) = (f32::from(d.strength) / 20.0, f32::from(d.hue));
    // Red, green, blue and how much of the alpha is left, from the darkest to the lightest.
    let ramp: [([f32; 3], f32); 256] = std::array::from_fn(|k| {
        let t = k as f32 / 255.0;
        let (l, chroma, a) = match (clear, d.dark) {
            (false, true) => (lerp(0.47, 0.95, t), 0.045 + 0.34 * t * (1.0 - t), 1.0),
            (false, false) => (lerp(0.37, 0.83, t), 0.06 + 0.30 * t * (1.0 - t), 1.0),
            (true, true) => (lerp(0.74, 0.99, t), 0.03, lerp(0.36, 0.95, t * t)),
            (true, false) => (lerp(0.34, 0.76, t), 0.05, lerp(0.94, 0.82, t)),
        };
        let c = oklch(l, chroma * strength, hue);
        ([c.r, c.g, c.b], a)
    });
    let flat = match (clear, d.dark) {
        (false, true) => 0.78,
        (false, false) => 0.24,
        (true, true) => 0.9,
        (true, false) => 0.16,
    };
    for p in bgra.as_chunks_mut::<4>().0 {
        if p[3] == 0 {
            continue;
        }
        let t = place(seen, lightness(straight(p)), flat);
        let ([r, g, b], left) = ramp[(t * 255.0).round() as usize];
        let a = f32::from(p[3]) * left;
        *p = [b * a, g * a, r * a, a].map(|v| v.round() as u8);
    }
}

/// Bright tiles darkened and colours kept. A white tile turns dark and what is grey on it turns light; a bright tile of one colour is
/// only dimmed; a sign that is all dark is made light where everything around it is dark. What is dark already stays.
fn darken(bgra: &mut [u8], seen: &Seen, dark: bool) {
    let tile = seen.fills > 0.66;
    let something_on_it = seen.high - seen.low > 0.2 || seen.colour > 0.02;
    let white_tile = tile && seen.pale_edge > 0.6 && something_on_it;
    let black_sign = dark && !white_tile && seen.colour < 0.07 && seen.mean < 0.45 && (!tile || seen.high - seen.low < 0.2);
    let bright_tile = tile && seen.mean > 0.55;
    for p in bgra.as_chunks_mut::<4>().0 {
        if p[3] == 0 {
            continue;
        }
        let c = straight(p);
        let l = lightness(c);
        // How much of a grey it is: white, black and what is between them, but not what has a colour.
        let plain = 1.0 - smooth((colourful(c) - 0.08) / 0.22);
        let new = if white_tile || black_sign {
            let to = grey(if white_tile { 0.27 + (1.0 - l) * 0.68 } else { 0.93 - l * 0.55 });
            c.map(|v| lerp(f32::from(v) / 255.0, to, plain))
        } else if bright_tile {
            // A white letter on a blue tile stays white.
            let keep = 1.0 - 0.14 * smooth((l - 0.45) / 0.35) * (1.0 - plain);
            c.map(|v| f32::from(v) / 255.0 * keep)
        } else {
            continue;
        };
        let a = f32::from(p[3]);
        *p = [(new[2] * a).round() as u8, (new[1] * a).round() as u8, (new[0] * a).round() as u8, p[3]];
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const SIZE: usize = 48;

    /// A picture of `SIZE` by `SIZE`: what `at` says for each place, as straight red, green, blue and alpha.
    fn drawn(at: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        (0..SIZE * SIZE)
            .flat_map(|i| {
                let [r, g, b, a] = at(i % SIZE, i / SIZE);
                let part = |v: u8| (u32::from(v) * u32::from(a) / 255) as u8;
                [part(b), part(g), part(r), a]
            })
            .collect()
    }
    fn far(x: usize, y: usize) -> f32 {
        (x as f32 - 23.5).hypot(y as f32 - 23.5)
    }
    /// A ring on nothing, in one colour.
    fn sign(c: [u8; 3]) -> Vec<u8> {
        drawn(|x, y| if (12.0..20.0).contains(&far(x, y)) { [c[0], c[1], c[2], 255] } else { [0; 4] })
    }
    /// A square tile with a smaller square on it.
    fn tile(back: [u8; 3], front: [u8; 3]) -> Vec<u8> {
        drawn(|x, y| {
            let inner = (16..32).contains(&x) && (16..32).contains(&y);
            let c = if inner { front } else { back };
            if (2..46).contains(&x) && (2..46).contains(&y) {
                [c[0], c[1], c[2], 255]
            } else {
                [0; 4]
            }
        })
    }
    fn worn(mut p: Vec<u8>, look: IconLook, dark: bool) -> Vec<u8> {
        dress(&mut p, SIZE, SIZE, Dress::new(look, dark, 255.0, 1.0));
        p
    }
    fn at(p: &[u8], x: usize, y: usize) -> ([u8; 3], u8) {
        let p = &p[(y * SIZE + x) * 4..][..4];
        (straight(p), p[3])
    }
    /// On the ring of a sign, and in the middle and the corner of a tile.
    const ON_SIGN: (usize, usize) = (40, 24);
    const MIDDLE: (usize, usize) = (24, 24);
    const CORNER: (usize, usize) = (6, 6);
    fn how_light(p: &[u8], (x, y): (usize, usize)) -> f32 {
        lightness(at(p, x, y).0)
    }

    #[test]
    fn as_they_are_nothing_is_touched() {
        let p = tile([40, 90, 200], [255, 255, 255]);
        assert_eq!(worn(p.clone(), IconLook::Plain, true), p);
        assert_eq!(Dress::new(IconLook::Plain, true, 90.0, 1.0), Dress::new(IconLook::Plain, false, 200.0, 0.2));
        // Dark does not ask for the hue, and a grey wallpaper has none to go by.
        assert_eq!(Dress::new(IconLook::Dark, true, 90.0, 1.0), Dress::new(IconLook::Dark, true, 200.0, 0.5));
        assert_eq!(Dress::new(IconLook::Tinted, true, 90.0, 0.0), Dress::new(IconLook::Tinted, true, 200.0, 0.0));
        assert_ne!(Dress::new(IconLook::Tinted, true, 90.0, 1.0), Dress::new(IconLook::Tinted, true, 200.0, 1.0));
        assert_eq!(Dress::new(IconLook::Clear, false, 359.9, 1.0), Dress::new(IconLook::Clear, false, -0.1, 1.0));
    }
    #[test]
    fn a_black_sign_and_a_white_one_can_be_read_in_every_look() {
        for look in [IconLook::Dark, IconLook::Tinted, IconLook::Clear] {
            for c in [[0, 0, 0], [20, 20, 24]] {
                let l = how_light(&worn(sign(c), look, true), ON_SIGN);
                assert!(l > 0.68, "{look:?}: a black sign in the dark is {l}");
            }
            let l = how_light(&worn(sign([255; 3]), look, true), ON_SIGN);
            assert!(l > 0.75, "{look:?}: a white sign in the dark is {l}");
        }
        for look in [IconLook::Tinted, IconLook::Clear] {
            for c in [[0; 3], [255; 3]] {
                let p = worn(sign(c), look, false);
                let l = how_light(&p, ON_SIGN);
                assert!(l < 0.62 && at(&p, ON_SIGN.0, ON_SIGN.1).1 > 200, "{look:?} {c:?}: in the light it is {l}");
            }
        }
        // In the light a black sign is as readable as it was.
        assert_eq!(worn(sign([0; 3]), IconLook::Dark, false), sign([0; 3]));
    }
    #[test]
    fn shapes_stay_apart() {
        for dark in [true, false] {
            for (back, front) in [([40, 90, 200], [255, 255, 255]), ([255, 255, 255], [220, 60, 40]), ([30, 30, 30], [90, 200, 120]), ([250, 210, 40], [40, 40, 40])] {
                let p = worn(tile(back, front), IconLook::Tinted, dark);
                let apart = (how_light(&p, MIDDLE) - how_light(&p, CORNER)).abs();
                assert!(apart > 0.25, "{dark} {back:?} {front:?}: {apart}");
                // Shades of one hue keep the outline exactly.
                assert!(p.chunks(4).zip(tile(back, front).chunks(4)).all(|(a, b)| a[3] == b[3]));
                let p = worn(tile(back, front), IconLook::Clear, dark);
                let apart = (how_light(&p, MIDDLE) - how_light(&p, CORNER)).abs() + (f32::from(at(&p, 24, 24).1) - f32::from(at(&p, 6, 6).1)).abs() / 255.0;
                assert!(apart > 0.2, "clear {dark} {back:?} {front:?}: {apart}");
            }
        }
    }
    #[test]
    fn tinted_is_all_one_hue_and_clear_lets_through() {
        let p = worn(tile([40, 90, 200], [230, 60, 40]), IconLook::Tinted, true);
        let hues: Vec<f32> = [MIDDLE, CORNER]
            .iter()
            .map(|(x, y)| {
                let [r, g, b] = at(&p, *x, *y).0;
                crate::theme::hue(crate::base::colour::Colour { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a: 1.0 })
            })
            .collect();
        assert!(hues.iter().all(|h| (h - 255.0).abs() < 12.0), "{hues:?}");
        let p = worn(tile([40, 90, 200], [255, 255, 255]), IconLook::Clear, true);
        assert!(at(&p, CORNER.0, CORNER.1).1 < 160 && at(&p, MIDDLE.0, MIDDLE.1).1 > 220);
    }
    #[test]
    fn a_white_tile_turns_dark_and_colours_stay() {
        let p = worn(tile([255, 255, 255], [20, 20, 20]), IconLook::Dark, true);
        assert!(how_light(&p, CORNER) < 0.35 && how_light(&p, MIDDLE) > 0.8, "{} {}", how_light(&p, CORNER), how_light(&p, MIDDLE));
        let p = worn(tile([255, 255, 255], [220, 60, 40]), IconLook::Dark, false);
        assert!(how_light(&p, CORNER) < 0.35);
        assert_eq!(at(&p, MIDDLE.0, MIDDLE.1).0, [220, 60, 40]);
        // A white letter on a coloured tile stays white, and the tile is only dimmed.
        let p = worn(tile([250, 190, 40], [255, 255, 255]), IconLook::Dark, true);
        assert_eq!(at(&p, MIDDLE.0, MIDDLE.1).0, [255; 3]);
        let [r, g, b] = at(&p, CORNER.0, CORNER.1).0;
        assert!((190..240).contains(&r) && g < 175 && r > g && g > b, "{r} {g} {b}");
        // What is dark already is left as it is, and so is a coloured sign.
        for made in [tile([30, 32, 40], [90, 200, 120]), sign([230, 120, 20])] {
            assert_eq!(worn(made.clone(), IconLook::Dark, true), made);
        }
    }
    #[test]
    fn whatever_is_in_it_nothing_runs_over_its_alpha() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for n in 0..24 {
            // Also alpha that is all there or nearly gone, and colours above it, which no honest picture has.
            let p: Vec<u8> = (0..SIZE * SIZE * 4).map(|_| if n % 3 == 0 { [0, 1, 254, 255][next() as usize % 4] } else { next() as u8 }).collect();
            for look in IconLook::ALL {
                for dark in [true, false] {
                    let mut q = p.clone();
                    dress(&mut q, SIZE, SIZE, Dress::new(*look, dark, n as f32 * 31.0, n as f32 / 12.0));
                    // What was made anew is a picture again.
                    let sound = |(q, p): (&[u8], &[u8])| q == p || q[..3].iter().all(|c| *c <= q[3]);
                    assert!(q.chunks(4).zip(p.chunks(4)).all(sound), "{look:?}");
                }
            }
        }
    }
    #[test]
    fn a_picture_of_an_odd_size_is_left_alone() {
        let worn = Dress::new(IconLook::Tinted, true, 10.0, 1.0);
        for (w, h, len) in [(0, 0, 0), (4, 4, 63), (4, 4, 65), (usize::MAX, 2, 8), (1, 0, 0)] {
            let mut p = vec![200; len];
            dress(&mut p, w, h, worn);
            assert!(p.iter().all(|v| *v == 200), "{w} {h} {len}");
        }
        // Nothing to be seen is nothing to go by.
        let mut p = vec![0; SIZE * SIZE * 4];
        dress(&mut p, SIZE, SIZE, worn);
        assert!(p.iter().all(|v| *v == 0));
    }
}
