//! Every colour comes from one hue, the one that covers most of the wallpaper.
use crate::base::colour::Colour;
use crate::glass::Pane;

/// Lightness, chroma and hue as the eye sees them, so that every hue gives equally readable colours.
pub fn oklch(l: f32, c: f32, h: f32) -> Colour {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let (l_, m_, s_) = (l + 0.396_337_78 * a + 0.215_803_76 * b, l - 0.105_561_346 * a - 0.063_854_17 * b, l - 0.089_484_18 * a - 1.291_485_5 * b);
    let (l, m, s) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let to = |v: f32| if v <= 0.003_130_8 { (12.92 * v).max(0.0) } else { (1.055 * v.powf(1.0 / 2.4) - 0.055).min(1.0) };
    Colour {
        r: to(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        g: to(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
        b: to(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
        a: 1.0,
    }
}
pub fn hue(c: Colour) -> f32 {
    let of = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (of(c.r), of(c.g), of(c.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let (x, y) = (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s);
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// What the frame is made of.
    pub body: Colour,
    /// The same for something small that floats by itself.
    pub lid: Colour,
    pub raised: Colour,
    pub higher: Colour,
    pub text: Colour,
    pub dim: Colour,
    pub accent: Colour,
    pub on_accent: Colour,
    pub held: Colour,
    pub on_held: Colour,
    /// What runs low: reddish whatever the colour of everything else is.
    pub warn: Colour,
}

impl Theme {
    /// `strength`: 0 for a grey wallpaper, 1 for a colourful one.
    pub fn new(dark: bool, h: f32, strength: f32) -> Self {
        let c = |l: f32, chroma: f32| oklch(l, chroma * strength, h);
        if dark {
            Self {
                body: c(0.195, 0.017),
                lid: c(0.195, 0.017),
                raised: c(0.265, 0.022),
                higher: c(0.33, 0.027),
                text: c(0.945, 0.011),
                dim: c(0.79, 0.022),
                accent: c(0.84, 0.10),
                on_accent: c(0.26, 0.065),
                held: c(0.41, 0.068),
                on_held: c(0.93, 0.038),
                warn: oklch(0.72, 0.16, 25.0),
            }
        } else {
            Self {
                body: c(0.965, 0.013),
                lid: c(0.965, 0.013),
                raised: c(0.915, 0.022),
                higher: c(0.865, 0.03),
                text: c(0.24, 0.024),
                dim: c(0.45, 0.033),
                accent: c(0.48, 0.115),
                on_accent: c(0.99, 0.005),
                held: c(0.86, 0.066),
                on_held: c(0.29, 0.066),
                warn: oklch(0.55, 0.19, 27.0),
            }
        }
    }
    /// The same on glass, `k` of the way there. What stood out by being lighter now does so by letting less through.
    pub fn on_glass(self, pane: &Pane, k: f32) -> Theme {
        let white = |a: f32| Colour::WHITE.alpha(a);
        let ink = if self.text.g < 0.5 { Colour::BLACK } else { Colour::WHITE };
        let contrast = if pane.is_liquid() { (1.0 - pane.body) * k } else { 0.0 };
        Theme {
            lid: self.lid.mix(self.lid.alpha(pane.body), k),
            raised: self.raised.mix(white(pane.raised), k),
            higher: self.higher.mix(white(pane.higher), k),
            text: self.text.mix(ink, 0.7 * contrast),
            dim: self.dim.mix(ink, 0.6 * contrast),
            ..self
        }
    }
    pub fn mix(&self, o: &Theme, t: f32) -> Theme {
        let m = |a: Colour, b: Colour| a.mix(b, t);
        Theme {
            body: m(self.body, o.body),
            lid: m(self.lid, o.lid),
            raised: m(self.raised, o.raised),
            higher: m(self.higher, o.higher),
            text: m(self.text, o.text),
            dim: m(self.dim, o.dim),
            accent: m(self.accent, o.accent),
            on_accent: m(self.on_accent, o.on_accent),
            held: m(self.held, o.held),
            on_held: m(self.on_held, o.on_held),
            warn: m(self.warn, o.warn),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn every_hue_can_be_read() {
        for dark in [true, false] {
            for h in (0..360).step_by(5) {
                for s in [0.0, 0.5, 1.0, crate::prefs::VIVID.1] {
                    let t = Theme::new(dark, h as f32, s);
                    for (a, b, least) in [
                        (t.text, t.body, 7.0),
                        (t.dim, t.body, 4.5),
                        (t.dim, t.raised, 4.5),
                        (t.on_accent, t.accent, 4.5),
                        (t.on_held, t.held, 4.5),
                        (t.accent, t.body, 3.0),
                        (t.warn, t.body, 3.0),
                    ] {
                        assert!(a.contrast(b) >= least, "{dark} {h} {s}: {:.2} < {least}", a.contrast(b));
                    }
                }
            }
        }
    }
    #[test]
    fn the_clearest_glass_can_be_read_over_anything() {
        use crate::glass::{backdrop, tones, Pane, CLEAR_FROM, DARK_CLEAR, LIGHT_CLEAR};
        // As it was made, and at the very end of the slider, where who wants it that clear gets it over a wallpaper that is not all white.
        let prefs = crate::prefs::Prefs { clear: 1.0, ..Default::default() };
        let usual = [5.5, 5.0, 3.0];
        let least = [4.0, 3.0, 2.2];
        for (dark, pane, [text, field, dim]) in [
            (true, Pane::of(1.0, CLEAR_FROM), usual),
            (false, Pane::of(0.0, CLEAR_FROM), usual),
            (true, DARK_CLEAR, least),
            (false, LIGHT_CLEAR, least),
            (true, Pane::liquid(1.0, &prefs), [4.5, 4.0, 3.0]),
            (false, Pane::liquid(0.0, &prefs), [4.5, 4.0, 3.0]),
        ] {
            for h in (0..360).step_by(15) {
                for s in [0.2, 1.0, crate::prefs::VIVID.1] {
                    let t = Theme::new(dark, h as f32, s).on_glass(&pane, 1.0);
                    let (range, floor) = tones(&pane, t.accent, dark as u8 as f32);
                    for behind in [[0.0; 3], [0.12; 3], [0.5; 3], [1.0; 3], [0.1, 0.2, 0.9], [0.9, 0.1, 0.3], [0.9, 0.0, 0.9], [0.0, 1.0, 0.0]] {
                        let rgb = backdrop(behind, pane.look);
                        let [r, g, b] = [0, 1, 2].map(|i| (range[i] * rgb[i].powf(pane.bend) + floor[i]).clamp(0.0, 1.0));
                        let ground = Colour { r, g, b, a: 1.0 }.mix(t.body, pane.body);
                        let raised = ground.mix(Colour::WHITE, pane.raised);
                        for (a, b, least) in [(t.text, ground, text), (t.text, raised, field), (t.dim, ground, dim)] {
                            assert!(a.contrast(b) >= least, "{dark} {h} {s} {behind:?}: {:.2} < {least}", a.contrast(b));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_hue_survives_the_way_there_and_back() {
        for h in [20.0, 140.0, 260.0] {
            assert!((hue(oklch(0.7, 0.1, h)) - h).abs() < 1.0);
        }
    }
}
