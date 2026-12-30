//! The battery, the keyboard layout and the dot for who listens: how they stand in the bar, what is said of them while the pointer is
//! on them, and the battery's line in quick settings.
use super::*;
use crate::os::battery::{self, Battery};

/// How long the battery is along its bar, and how thick.
const LONG: f32 = 22.0;
const THICK: f32 = 12.0;
/// The nub at its end.
const NUB: f32 = 2.5;
/// Percent in figures beside it.
const FIGURES: f32 = 12.5;
/// The place of the dot.
pub(super) const DOT: f32 = 22.0;

impl Shell {
    /// How much of the bar the battery takes.
    pub(super) fn battery_long(&mut self, b: Battery) -> f32 {
        if self.bar_at.upright() {
            if self.prefs.percent {
                48.0
            } else {
                34.0
            }
        } else if self.prefs.percent {
            LONG + NUB + 18.0 + self.g.width(&format!("{} %", b.percent), FIGURES, 600).ceil()
        } else {
            LONG + NUB + 12.0
        }
    }
    /// The colour of what it says: reddish when it is nearly empty and nothing fills it.
    fn battery_ink(&self, b: Battery) -> Colour {
        if b.percent <= battery::LOW && !b.plugged {
            self.theme.warn
        } else {
            self.theme.text
        }
    }
    /// A little cell that fills, lying or standing, with its nub at the end where it is full, and a bolt while it fills.
    pub(super) fn cell(&mut self, b: Battery, c: (f32, f32), upright: bool) {
        let t = self.theme;
        let ink = self.battery_ink(b);
        let turn = |w: f32, h: f32| if upright { (h, w) } else { (w, h) };
        let (w, h) = turn(LONG, THICK);
        // The body and the nub together stand in the middle.
        let back = NUB / 2.0;
        let body = if upright { rect(c.0 - w / 2.0, c.1 - h / 2.0 + back, w, h) } else { rect(c.0 - w / 2.0 - back, c.1 - h / 2.0, w, h) };
        self.g.ring(body.inset(0.75, 0.75), 4.0, 1.5, ink.faint(0.55));
        let nub = if upright { rect(c.0 - 2.5, body.y - NUB, 5.0, NUB - 0.5) } else { rect(body.right() + 0.5, c.1 - 2.5, NUB - 0.5, 5.0) };
        self.g.fill(nub, 1.0, ink.faint(0.55));
        let inside = body.inset(2.75, 2.75);
        let full = (f32::from(b.percent) / 100.0).clamp(0.0, 1.0);
        let colour = if b.charging { t.accent } else { ink };
        // Never so little that nothing is seen.
        let level = if upright {
            let high = (inside.h * full).max(2.0);
            rect(inside.x, inside.bottom() - high, inside.w, high)
        } else {
            Rect { w: (inside.w * full).max(2.0), ..inside }
        };
        self.g.fill(level, 1.8, colour);
        if b.charging {
            // One stroke, with room cut around it, so that it is seen on the fill and beside it alike.
            let bolt = [(1.6, -7.0), (-2.4, 0.7), (2.4, -0.7), (-1.6, 7.0)].map(|(x, y)| (body.cx() + x, body.cy() + y));
            self.g.line(&bolt, 4.8, t.body);
            self.g.line(&bolt, 1.8, t.text);
        }
    }
    /// The battery in the bar, in the room that begins at `a` along it.
    pub(super) fn draw_battery(&mut self, b: Battery, a: f32, long: f32) {
        let ink = self.battery_ink(b);
        if self.bar_at.upright() {
            let (x, y) = self.centre(a + long / 2.0);
            if !self.prefs.percent {
                return self.cell(b, (x, y), true);
            }
            self.cell(b, (x, y - 8.0), true);
            let words = format!("{}", b.percent);
            self.g.text(&words, rect(x - 18.0, y + 6.0, 36.0, 15.0), 11.5, 600, ink, Centre);
            return;
        }
        let r = self.seat(a, long, self.bar());
        if !self.prefs.percent {
            return self.cell(b, r.middle(), false);
        }
        self.cell(b, (r.x + 6.0 + (LONG + NUB) / 2.0, r.cy()), false);
        let words = format!("{} %", b.percent);
        self.g.text(&words, rect(r.x + LONG + NUB + 12.0, r.y, long - LONG - NUB - 12.0, r.h), FIGURES, 600, ink, Left);
    }
    /// The two letters of the layout in use, and the country below them where another has the same two.
    pub(super) fn draw_tongue(&mut self, c: (f32, f32)) {
        let t = self.theme;
        let Some(now) = self.tongue_now().cloned() else { return };
        let twins = self.items.tongues.iter().filter(|o| o.short == now.short).count() > 1;
        let line = |y: f32, h: f32| rect(c.0 - 20.0, y, 40.0, h);
        if twins {
            self.g.text(&now.short, line(c.1 - 12.0, 14.0), 12.0, 700, t.text, Centre);
            self.g.text(&now.land, line(c.1 + 1.0, 11.0), 9.0, 600, t.dim, Centre);
        } else {
            self.g.text(&now.short, line(c.1 - 10.0, 20.0), 12.5, 700, t.text, Centre);
        }
    }
    /// What is said of a picture in the bar while the pointer rests on it.
    fn said_of(&self, id: &Id) -> String {
        match id {
            Id::Quit => "Quit Suave".into(),
            Id::Battery => self.items.battery.map(battery::words).unwrap_or_default(),
            Id::Tongue => self.tongue_now().map_or_else(String::new, |t| format!("{} \u{b7} {}", t.name, t.keys)),
            Id::Listening => {
                let of = |what: &str, who: &[String]| (!who.is_empty()).then(|| format!("{what}: {}", who.join(", ")));
                [of("Microphone", &self.items.mic), of("Camera", &self.items.camera)].into_iter().flatten().collect::<Vec<_>>().join("  \u{b7}  ")
            }
            Id::Status(Page::News) if self.prefs.quiet && self.whole.refused => "Windows still shows its banners: Suave may not read notifications".into(),
            Id::Status(Page::News) if self.prefs.quiet => "Do not disturb".into(),
            _ => String::new(),
        }
    }
    /// Like the name under an icon of the dock: a small plate beyond the bar, beside its picture.
    pub(super) fn draw_tip(&mut self) {
        let t = self.theme;
        for id in [Id::Battery, Id::Tongue, Id::Listening, Id::Status(Page::News), Id::Quit] {
            let Some(at) = self.spots.iter().find(|s| s.0 == id).map(|s| s.1) else { continue };
            let on = self.open.is_none() && self.down.is_none() && self.mouse.is_some() && self.hot.as_ref() == Some(&id);
            let seen = self.anim(&id, 8, on as u8 as f32, false);
            if seen < 0.01 {
                continue;
            }
            let words = self.said_of(&id);
            if words.is_empty() {
                continue;
            }
            let (bar, screen) = (self.bar_at, self.screen());
            let w = (self.g.width(&words, 13.0, 600).ceil() + 26.0).min(screen.0 - 40.0);
            let (long, deep) = bar.turn(w, 31.0);
            let along = bar.of(screen, at.middle()).0 - long / 2.0;
            let edge = self.prefs.frame + 4.0;
            let along = along.clamp(edge, (bar.length(screen) - edge - long).max(edge)).round();
            let r = bar.rect(screen, along, long, self.bar() + 6.0 - (1.0 - seen) * 5.0, deep);
            self.g.alpha = smooth(seen) * self.veil.0;
            self.g.fill(r, 13.0, t.lid);
            self.g.text(&words, r, 13.0, 600, t.text, Centre);
            self.g.alpha = 1.0;
        }
    }
    /// The line of quick settings about the battery.
    pub(super) fn power_line(&mut self, x: f32, y: f32, w: f32) {
        let t = self.theme;
        let Some(b) = self.items.battery else { return };
        let words = battery::words(b);
        let long = self.g.width(&words, 13.0, 500).ceil();
        let left = (x + (w - long - 36.0) / 2.0).round();
        let cy = y + crate::shell::quick::POWER / 2.0;
        self.cell(b, (left + 14.0, cy), false);
        let ink = if b.percent <= battery::LOW && !b.plugged { t.warn } else { t.dim };
        self.g.text(&words, rect(left + 36.0, y, long + 2.0, crate::shell::quick::POWER), 13.0, 500, ink, Left);
        self.spot(&Id::Battery, rect(left - 6.0, y, long + 48.0, crate::shell::quick::POWER));
    }
}
