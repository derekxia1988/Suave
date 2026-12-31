//! The page about power: how full the battery is and how long that lasts, each battery on its own, the power modes, and the devices that
//! have a battery too.
use super::*;
use crate::os::battery::{self, lasting, Battery};
use crate::os::power::{watts, Mode, Power};
use crate::shell::power::{FULL, GAP, MODES};
use crate::shell::quick::LINE;

const FROM: (f32, f32) = (0.0, -6.0);

/// What the battery does, and what goes in or out of it.
fn doing(b: Battery, p: &Power) -> (String, String) {
    let first = match () {
        _ if b.plugged && b.percent >= 100 => "Full".to_owned(),
        _ if b.charging => p.until_full().map_or_else(|| "Charging".into(), |s| format!("Full in about {}", lasting(s))),
        _ if b.plugged => "Plugged in, not charging".into(),
        _ => b.left.map_or_else(|| "On battery".into(), |s| format!("About {} left", lasting(s))),
    };
    let mut more = vec![];
    // Less than this is noise.
    if let Some(r) = p.rate().filter(|r| r.abs() >= 100) {
        more.push(format!("{} {}", watts(r), if r > 0 { "coming in" } else { "in use" }));
    }
    if p.saver {
        more.push("Energy saver is on".into());
    }
    (first, more.join("  \u{b7}  "))
}

impl Shell {
    pub(super) fn leaf_power(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let power = self.current.power.clone();
        let mut y = self.head(p, "Power", x, y, w);
        self.part(p, 1, FROM);
        if let Some(b) = self.items.battery {
            self.fullness(b, &power, rect(x, y, w, FULL));
            y += FULL + GAP;
            let many = power.cells.len() > 1;
            for (k, c) in power.cells.iter().enumerate() {
                let name = if many { format!("Battery {}", k + 1) } else { "Battery".into() };
                self.item(None, rect(x, y, w, LINE), i::BATTERY, (&name, &c.words()), false);
                y += LINE;
            }
        }
        let sources = self.sources();
        if self.items.battery.is_none() && sources.is_empty() {
            self.item(None, rect(x, y, w, LINE), i::SPEED, ("Nothing to choose here", "Windows does not offer its power modes"), false);
            y += LINE;
        }
        for mains in sources {
            self.part(p, 2, FROM);
            let when = match (self.items.battery.is_some(), mains) {
                (false, _) => "",
                (true, true) => "Plugged in",
                (true, false) => "On battery",
            };
            y = self.group("Power mode", when, x, y, w);
            let c = rect(x, y, w, MODES).split(3, GAP);
            for (m, r) in Mode::ALL.into_iter().zip(c) {
                let (glyph, word) = match m {
                    Mode::Efficient => (i::LEAF, "Efficient"),
                    Mode::Balanced => (i::BALANCED, "Balanced"),
                    Mode::Fast => (i::SPEED, "Fast"),
                };
                self.word_tile(Id::PowerMode(mains, m), r, power.mode(mains) == Some(m), glyph, word);
            }
            y += MODES;
        }
        let others: Vec<(String, u8)> = self.charged().map(|g| (g.name.clone(), g.battery.unwrap_or(0))).collect();
        if !others.is_empty() {
            self.part(p, 3, FROM);
            y = self.group("Devices", "", x, y, w);
            for (name, full) in &others {
                self.item(None, rect(x, y, w, LINE), i::BLUETOOTH, (if self.discreet { "A device" } else { name }, &format!("{full} % left")), false);
                y += LINE;
            }
        }
        self.foot(p, 4, "Power settings", x, y, w)
    }
    /// A box that is as full as the battery, with a soft end.
    fn fullness(&mut self, b: Battery, p: &Power, r: Rect) {
        let t = self.theme;
        let low = b.percent <= battery::LOW && !b.plugged;
        let ink = if low { t.warn } else { t.accent };
        self.g.fill(r, 22.0, t.raised);
        let full = self.anim(&Id::Battery, 9, (f32::from(b.percent) / 100.0).clamp(0.0, 1.0), false);
        self.g.clip(r, 22.0);
        self.g.fill(rect(r.x, r.y, (r.w * full).max(10.0), r.h), 14.0, ink.faint(0.24));
        self.g.unclip();
        self.g.text(&format!("{} %", b.percent), rect(r.x + 20.0, r.y + 14.0, 200.0, 44.0), 36.0, 700, if low { t.warn } else { t.text }, Left);
        self.g.icon(if b.plugged { i::PLUG } else { i::BATTERY }, (r.right() - 34.0, r.y + 36.0), 24.0, ink);
        let (first, more) = doing(b, p);
        self.g.text(&first, rect(r.x + 20.0, r.y + 62.0, r.w - 40.0, 20.0), 14.0, 600, t.text, Left);
        self.g.text(&more, rect(r.x + 20.0, r.y + 82.0, r.w - 40.0, 18.0), 12.5, 500, t.dim, Left);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::os::power::Cell;
    #[test]
    fn it_says_what_the_battery_does() {
        let b = |percent, charging, plugged, left| Battery { percent, charging, plugged, left };
        let p = |now, rate, saver| Power { cells: vec![Cell { now: Some(now), full: 50_000, rate, ..Default::default() }], saver, ..Default::default() };
        let say = |b, p: Power| {
            let (a, b) = doing(b, &p);
            format!("{a}|{b}")
        };
        assert_eq!(say(b(100, false, true, None), p(50_000, Some(0), false)), "Full|");
        assert_eq!(say(b(50, true, true, None), p(25_000, Some(25_000), false)), "Full in about 1 h|25.0 W coming in");
        assert_eq!(say(b(50, true, true, None), p(25_000, None, false)), "Charging|");
        assert_eq!(say(b(80, false, true, None), p(1, Some(-20), true)), "Plugged in, not charging|Energy saver is on");
        assert_eq!(say(b(64, false, false, Some(11_520)), p(1, Some(-8400), true)), "About 3 h 12 min left|8.4 W in use  \u{b7}  Energy saver is on");
        assert_eq!(say(b(64, false, false, None), Power::default()), "On battery|");
    }
}
