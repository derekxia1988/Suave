//! The weather: in the bar a sky and a number, and a page with the next hours and days.
use super::vitals::flowing;
use super::*;
use crate::agenda::Typing;
use crate::base::weather::{self, Forecast, Sky};
use crate::liquid::Bend;
use crate::settings::Opt;
use crate::shell::sky::{greenwich, CHIPS, DAY, FIELD, GAP, HOURS, NOTE, NOW, UNITS};

const FROM: (f32, f32) = (0.0, -6.0);
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
/// So many hours are shown.
const SHOWN: usize = 24;

/// 0 is a Monday.
fn weekday(at: i64) -> usize {
    // The first of January 1970 was a Thursday.
    (at.div_euclid(86_400) + 3).rem_euclid(7) as usize
}
/// "15", or "3 PM".
fn hour(at: i64, clock24: bool) -> String {
    let h = at.rem_euclid(86_400) / 3600;
    match (clock24, h) {
        (true, h) => format!("{h:02}"),
        (false, 0) => "12 AM".into(),
        (false, 12) => "12 PM".into(),
        (false, h) if h < 12 => format!("{h} AM"),
        (false, h) => format!("{} PM", h - 12),
    }
}

impl Shell {
    pub(super) fn sky_long(&mut self) -> f32 {
        if self.bar_at.upright() {
            return 46.0;
        }
        // Room for two figures and a sign, so that nothing moves for a degree.
        34.0 + self.g.width("-88\u{b0}", 12.5, 600).ceil().max(self.g.width(&self.weather.degrees(), 12.5, 600).ceil())
    }
    /// In the bar, from `a` along it.
    pub(super) fn draw_weather(&mut self, a: f32, long: f32) {
        let t = self.theme;
        let (hot, down) = self.feel(&Id::Weather);
        self.g.fill(self.seat(a + 1.0 + down * 1.5, long - 2.0 - down * 3.0, self.button() - down * 3.0), 17.0, t.raised.faint(hot));
        let (code, day, known) = self.weather.known().map_or((3, true, false), |f| (f.now.code, f.now.day, true));
        let ink = if known { t.text } else { t.dim };
        let words = self.weather.degrees();
        if self.bar_at.upright() {
            let (x, y) = self.centre(a + long / 2.0);
            self.sky(code, day, (x, y - 8.0), 1.0, ink);
            self.g.text(&words, rect(x - 20.0, y + 6.0, 40.0, 15.0), 11.5, 600, ink, Centre);
        } else {
            let (x, y) = self.centre(a + 17.0);
            self.sky(code, day, (x, y), 1.0, ink);
            self.g.text(&words, rect(x + 13.0, y - 10.0, long - 30.0, 20.0), 12.5, 600, ink, Left);
        }
    }
    /// The sun or the moon, a cloud, and what falls from it, `k` times as large as in the bar.
    pub(super) fn sky(&mut self, code: u8, day: bool, c: (f32, f32), k: f32, ink: Colour) {
        let t = self.theme;
        let orb = if day { i::SUN } else { i::MOON };
        let at = |x: f32, y: f32| (c.0 + x * k, c.1 + y * k);
        let drop = |s: &mut Shell, x: f32| s.g.line(&[at(x, 4.5), at(x - 1.2, 7.5)], 1.4 * k, t.accent);
        match weather::sky(code).0 {
            Sky::Clear => self.g.icon(orb, c, 15.0 * k, ink),
            Sky::Partly => {
                self.g.icon(orb, at(4.0, -4.0), 10.0 * k, t.accent);
                self.g.icon(i::CLOUD, at(-1.0, 2.0), 13.0 * k, ink);
            }
            Sky::Cloudy => self.g.icon(i::CLOUD, c, 16.0 * k, ink),
            Sky::Fog => {
                self.g.icon(i::CLOUD, at(0.0, -3.0), 13.0 * k, ink);
                self.g.line(&[at(-6.0, 4.0), at(5.0, 4.0)], 1.4 * k, t.dim);
                self.g.line(&[at(-4.0, 7.5), at(6.0, 7.5)], 1.4 * k, t.dim);
            }
            falls => {
                self.g.icon(i::CLOUD, at(0.0, -3.0), 14.0 * k, ink);
                match falls {
                    Sky::Drizzle => [-2.0, 3.0].into_iter().for_each(|x| drop(self, x)),
                    Sky::Rain => [-4.0, 0.5, 5.0].into_iter().for_each(|x| drop(self, x)),
                    Sky::Snow => [(-4.0, 5.0), (0.0, 7.0), (4.0, 5.0)].into_iter().for_each(|(x, y)| {
                        let (x, y) = at(x, y);
                        self.g.fill(rect(x - 1.2 * k, y - 1.2 * k, 2.4 * k, 2.4 * k), 1.2 * k, t.accent);
                    }),
                    _ => self.g.line(&[at(1.0, 2.5), at(-2.0, 6.0), at(1.0, 6.0), at(-1.0, 9.5)], 1.4 * k, t.accent),
                }
            }
        }
    }
    pub(super) fn leaf_weather(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let place = self.weather.spot.as_ref().map(|s| s.name.clone());
        let mut y = self.head(p, place.as_deref().unwrap_or("Weather"), x, y, w);
        self.part(p, 1, FROM);
        match self.weather.known().cloned() {
            Some(f) => y = self.told_weather(p, &f, x, y, w),
            None => {
                let words = match (&place, self.weather.failed) {
                    (None, _) => "Only the town goes out, to open-meteo.com",
                    (_, Some(why)) => why,
                    _ => "Asking",
                };
                self.g.text(words, rect(x + 4.0, y, w - 8.0, NOTE), 13.0, 500, t.dim, Left);
                y += NOTE;
            }
        }
        self.part(p, 4, FROM);
        y += UNITS / 2.0;
        let below = self.group(if place.is_some() { "Another town" } else { "Town" }, "", x, y, w);
        self.segment(Opt::Degrees, x + w, y + 1.0, &["\u{b0}C", "\u{b0}F"], usize::from(self.weather.fahrenheit));
        y = below + UNITS / 2.0;
        let (field, typing) = (self.weather.town.clone(), self.diary.typing == Some(Typing::Town));
        self.entry_field(Id::TownField, rect(x, y, w, FIELD), &field, typing, "Type a town, or two numbers as 38.7, -9.1");
        y += FIELD;
        let answers: Vec<String> = self.weather.answers().into_iter().map(|s| s.name).collect();
        let many = self.weather.abreast();
        let wide = (w - 6.0 * (many - 1) as f32) / many as f32;
        for (n, name) in answers.iter().enumerate() {
            let r = rect(x + (n % many) as f32 * (wide + 6.0), y + (n / many) as f32 * CHIPS + 6.0, wide, 38.0);
            let id = Id::TownPick(n);
            let (hot, down) = self.feel(&id);
            // Enter takes the first.
            let first = if n == 0 && typing && !self.weather.seeks_first() { 1.0 } else { 0.0 };
            self.g.fill(r.inset(down * 1.5, down * 1.5), 19.0, t.raised.mix(t.higher, hot).mix(t.held, first));
            self.g.text(name, r.inset(8.0, 0.0), 12.5, 600, t.text.mix(t.on_held, first), Centre);
            self.spot(&id, r);
        }
        y += answers.len().div_ceil(many) as f32 * CHIPS;
        if let Some((words, live)) = self.weather.seek_line() {
            let r = rect(x, y + 6.0, w, 38.0);
            if live {
                let (hot, down) = self.feel(&Id::TownSeek);
                let first = if typing && self.weather.seeks_first() { 1.0 } else { 0.0 };
                self.g.fill(r.inset(down * 1.5, down * 1.5), 19.0, t.raised.mix(t.higher, hot).mix(t.held, first));
                self.g.text(&words, r.inset(14.0, 0.0), 13.0, 600, t.text.mix(t.on_held, first), Centre);
                self.spot(&Id::TownSeek, r);
            } else {
                self.g.text(&words, r.inset(4.0, 0.0), 13.0, 500, t.dim, Left);
            }
            y += CHIPS;
        }
        self.foot(p, 5, "Weather data by Open-Meteo.com", x, y, w)
    }
    fn told_weather(&mut self, p: f32, f: &Forecast, x: f32, mut y: f32, w: f32) -> f32 {
        let t = self.theme;
        let (now, fahrenheit) = (greenwich(), self.weather.fahrenheit);
        let warm = |v: f32| weather::degrees(v, fahrenheit);
        let r = rect(x, y, w, NOW);
        self.g.fill(r, 22.0, t.raised);
        self.g.text(&warm(f.now.warmth), rect(r.x + 20.0, r.y + 14.0, 160.0, 48.0), 40.0, 700, t.text, Left);
        self.sky(f.now.code, f.now.day, (r.right() - 48.0, r.y + 40.0), 2.6, t.text);
        self.g.text(weather::sky(f.now.code).1, rect(r.x + 20.0, r.y + 63.0, r.w - 40.0, 20.0), 14.0, 600, t.text, Left);
        let more = format!("Feels like {}  \u{b7}  {}  \u{b7}  humidity {} %", warm(f.now.feels), weather::wind(f.now.wind, fahrenheit), f.now.damp.round());
        self.g.text(&more, rect(r.x + 20.0, r.y + 83.0, r.w - 40.0, 18.0), 12.5, 500, t.dim, Left);
        y += NOW + GAP;

        let hours: Vec<_> = f.coming(now).take(SHOWN).copied().collect();
        if hours.len() > 1 {
            self.part(p, 2, FROM);
            self.hours(&hours, rect(x, y, w, HOURS));
            y += HOURS + GAP;
        }
        self.part(p, 3, FROM);
        let days: Vec<_> = f.ahead_of(now).copied().collect();
        let (low, high) = days.iter().fold((f32::MAX, f32::MIN), |a, d| (a.0.min(d.low), a.1.max(d.high)));
        for d in &days {
            let cy = y + DAY / 2.0;
            let today = d.at.div_euclid(86_400) == (now + f.ahead).div_euclid(86_400);
            let name = if today { "Today" } else { DAYS[weekday(d.at)] };
            self.g.text(name, rect(x + 4.0, y, 96.0, DAY), 13.5, 600, t.text, Left);
            self.sky(d.code, true, (x + 122.0, cy), 1.0, t.text);
            self.g.text(&warm(d.low), rect(x + 140.0, y, 44.0, DAY), 13.0, 500, t.dim, Right);
            // How this day lies among the others.
            let line = rect(x + 196.0, cy - 3.0, w - 196.0 - 52.0, 6.0);
            self.g.fill(line, 3.0, t.higher);
            let part = |v: f32| ((v - low) / (high - low).max(1.0)).clamp(0.0, 1.0);
            let (a, b) = (line.x + line.w * part(d.low), line.x + line.w * part(d.high));
            let long = (b - a).max(6.0);
            self.g.fill(rect(a.min(line.right() - long), line.y, long, 6.0), 3.0, t.accent);
            self.g.text(&warm(d.high), rect(x + w - 48.0, y, 44.0, DAY), 13.0, 600, t.text, Right);
            y += DAY;
        }
        y
    }
    /// The next hours: how warm as a line, how likely rain is as columns below it, and every fourth hour in words.
    fn hours(&mut self, all: &[weather::Hour], r: Rect) {
        let (t, clock24, fahrenheit) = (self.theme, self.clock24, self.weather.fahrenheit);
        let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |a, h| (a.0.min(h.warmth), a.1.max(h.warmth)));
        let line: Vec<f32> = all.iter().map(|h| if high - low < 0.5 { 0.5 } else { (h.warmth - low) / (high - low) }).collect();
        self.g.fill(r, 20.0, t.raised);
        self.g.clip(r, 20.0);
        let (left, right) = (r.x + 22.0, r.right() - 22.0);
        let step = (right - left) / (all.len() - 1) as f32;
        let floor = r.bottom() - 26.0;
        for (k, h) in all.iter().enumerate().filter(|h| h.1.wet >= 0.05) {
            let high = 40.0 * h.wet;
            self.g.fill(rect(left + k as f32 * step - step * 0.35, floor - high, step * 0.7, high), 2.0, t.accent.faint(0.22));
        }
        let p = flowing(&line, all.len(), left, right, floor - 12.0, r.y + 34.0, 1.0);
        let edge = |from: (f32, f32), to: (f32, f32), new| Bend { from, c1: from, c2: to, to, new };
        let mut under: Vec<Bend> = p.windows(2).enumerate().map(|(k, s)| edge(s[0], s[1], k == 0)).collect();
        let (a, b) = (p[0], p[p.len() - 1]);
        under.extend([edge(b, (b.0, floor), false), edge((b.0, floor), (a.0, floor), false), edge((a.0, floor), a, false)]);
        self.g.shape(under, t.accent.faint(0.12), None);
        self.g.line(&p, 2.0, t.accent);
        self.g.unclip();
        for (k, h) in all.iter().enumerate().step_by(4) {
            let (cx, y) = (left + k as f32 * step, floor - 12.0 + (r.y + 34.0 - floor + 12.0) * line[k]);
            self.g.text(&weather::degrees(h.warmth, fahrenheit), rect(cx - 20.0, y - 21.0, 40.0, 16.0), 12.0, 600, t.text, Centre);
            self.g.text(&hour(h.at, clock24), rect(cx - 22.0, r.bottom() - 21.0, 44.0, 14.0), 11.0, 500, t.dim, Centre);
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn hours_and_days_have_their_names() {
        // The 29th of December 2026 was a Tuesday.
        let at = 1_798_502_400;
        assert_eq!(DAYS[weekday(at)], "Tuesday");
        assert_eq!([0, 9, 12, 15].map(|h| hour(at + h * 3600, false)), ["12 AM", "9 AM", "12 PM", "3 PM"]);
        assert_eq!([0, 9, 15].map(|h| hour(at + h * 3600, true)), ["00", "09", "15"]);
        assert_eq!(DAYS[weekday(0)], "Thursday");
    }
}
