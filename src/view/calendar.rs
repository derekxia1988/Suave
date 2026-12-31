//! The page of the settings for the calendar: the month, reminders, the clock of another zone and the calendars of others.
use super::*;
use crate::agenda::{Typing, MOST_FEEDS};
use crate::base::date::clock;
use crate::base::field::Field;
use crate::os::feeds::Source;
use crate::os::zones;
use crate::prefs::{FirstDay, MonthSize, Reminding};
use crate::settings::Opt;
use crate::shell::quick::*;

const FROM: (f32, f32) = (0.0, -6.0);
const FIELD_H: f32 = 36.0;
const CHIPS: f32 = 44.0;
/// One calendar of somebody else.
const FEED: f32 = 48.0;
const SAID: f32 = 24.0;
const BUTTON: f32 = 40.0;

impl Shell {
    /// The cities that answer to what is typed for the other zone.
    fn zone_answers(&self) -> Vec<(String, String)> {
        zones::matching(&self.diary.choices, &self.diary.zone.text, 6)
    }
    pub(super) fn calendar_h(&self) -> f32 {
        let zone = if self.prefs.zone.is_empty() { FIELD_H + 4.0 + self.zone_answers().len().div_ceil(3) as f32 * CHIPS } else { SET };
        let field = if self.diary.feeds.len() < MOST_FEEDS { FIELD_H + 4.0 } else { 0.0 };
        NAME + 5.0 * SET + NAME + 2.0 * CHIPS + 2.0 * SET + NAME + zone + NAME + self.diary.feeds.len() as f32 * FEED + field + BUTTON + 8.0 + SAID
    }
    pub(super) fn set_calendar(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let q = self.prefs.clone();
        self.part(p, 1, FROM);
        y = self.group("Month", "", x, y, w);
        y = self.choose(Opt::FirstDay, "Week starts", FirstDay::WORDS, x, y, w);
        y = self.choose(Opt::MonthSize, "Size", MonthSize::WORDS, x, y, w);
        y = self.switch_line(Opt::WeekNumbers, "Week numbers", q.week_numbers, x, y, w);
        y = self.switch_line(Opt::Weekend, "Weekend set apart", q.weekend, x, y, w);
        y = self.switch_line(Opt::Around, "Days of the months beside", q.around, x, y, w);

        self.part(p, 2, FROM);
        y = self.group("Reminders", "Quiet in Do not disturb", x, y, w);
        let lead: Vec<(Id, &str, bool)> = Reminding::WORDS.iter().enumerate().map(|(n, s)| (Id::Set(Opt::Reminders, n), *s, q.reminders.at() == n)).collect();
        y = self.chips(&lead, 4, x, y, w);
        y = self.switch_line(Opt::Chime, "With a sound", q.chime, x, y, w);
        y = self.switch_line(Opt::NextEvent, "Next event in the bar", q.next_event, x, y, w);

        self.part(p, 3, FROM);
        y = self.group("Second time zone", "Under the clock", x, y, w);
        y = self.zone_lines(x, y, w);

        y = self.group("Other calendars", "Only read", x, y, w);
        for k in 0..self.diary.feeds.len() {
            y = self.feed_line(k, x, y, w);
        }
        if self.diary.feeds.len() < MOST_FEEDS {
            let field = self.diary.address.clone();
            let typing = self.diary.typing == Some(Typing::Address);
            self.entry_field(Id::FeedField, rect(x, y, w, FIELD_H), &field, typing, "Paste an address (https, webcal) or a file path");
            y += FIELD_H + 4.0;
        }
        self.action(Id::FeedFile, rect(x, y, w, BUTTON), i::FOLDER, "Choose a file", 0.0);
        y += BUTTON;
        let words = self.diary.said.unwrap_or("An address is a secret. It stays in calendars.txt");
        self.said(words, x, y + 8.0, w)
    }
    fn zone_lines(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        if !self.prefs.zone.is_empty() {
            let words = match self.there() {
                Some((name, time, ahead)) => format!(
                    "{name}, {time}{}",
                    match ahead {
                        1.. => " tomorrow",
                        0 => "",
                        _ => " yesterday",
                    }
                ),
                None => format!("{}: not known to Windows", self.prefs.zone_name),
            };
            self.word(&words, x, y, w - 48.0);
            self.round_button(Id::ZoneOff, rect(x + w - 32.0, y + (SET - 30.0) / 2.0, 30.0, 30.0), i::CROSS, 10.0, false, true);
            return y + SET;
        }
        let field = self.diary.zone.clone();
        let typing = self.diary.typing == Some(Typing::Zone);
        self.entry_field(Id::ZoneField, rect(x, y, w, FIELD_H), &field, typing, "Type a city");
        let mut y = y + FIELD_H + 4.0;
        let answers = self.zone_answers();
        if !answers.is_empty() {
            let here = self.now.div_euclid(60);
            let words: Vec<String> = answers
                .iter()
                .map(|a| zones::there(&mut self.diary.zones, &a.0, here).map_or_else(|| a.1.clone(), |m| format!("{} {}", a.1, clock(m * 60, self.clock24))))
                .collect();
            let wide = (w - 12.0) / 3.0;
            for (n, word) in words.iter().enumerate() {
                let r = rect(x + (n % 3) as f32 * (wide + 6.0), y + (n / 3) as f32 * CHIPS, wide, 38.0);
                let id = Id::ZonePick(n);
                let (hot, down) = self.feel(&id);
                // Enter takes the first.
                let first = if n == 0 && typing { 1.0 } else { 0.0 };
                self.g.fill(r.inset(down * 1.5, down * 1.5), 19.0, t.raised.mix(t.higher, hot).mix(t.held, first));
                self.g.text(word, r.inset(8.0, 0.0), 12.5, 600, t.text.mix(t.on_held, first), Centre);
                self.spot(&id, r);
            }
            y += answers.len().div_ceil(3) as f32 * CHIPS;
        }
        y
    }
    /// One calendar: its colour, its name and how it stands, whether it is shown, and the cross.
    fn feed_line(&mut self, k: usize, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let f = &self.diary.feeds[k];
        let (name, colour, hidden) = (f.called(), f.colour + 1, f.hidden);
        let state = if f.fetching {
            "asking".to_string()
        } else if let Some(why) = f.failed {
            match f.fetched {
                0 => why.to_string(),
                _ => format!("{why}; the last copy is shown"),
            }
        } else if f.fetched == 0 {
            "not yet read".to_string()
        } else if matches!(f.source, Source::Web(_)) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            format!("updated {}", clock(self.now - (now - f.fetched), self.clock24))
        } else {
            "a file".to_string()
        };
        let under = format!("{} \u{b7} {state}", f.source.shown());
        let r = rect(x, y, w, FEED - 4.0);
        self.g.fill(r, 22.0, t.raised.faint(0.7));
        let id = Id::FeedColour(k);
        let (hot, down) = self.feel(&id);
        let dot = 14.0 + hot * 2.0 - down * 2.0;
        let c = (r.x + 24.0, r.cy());
        let ink = self.calendar_colour(colour);
        self.g.fill(rect(c.0 - dot / 2.0, c.1 - dot / 2.0, dot, dot), dot / 2.0, ink);
        self.spot(&id, rect(r.x + 8.0, r.y, 32.0, r.h));
        let words = rect(r.x + 44.0, r.y + 5.0, w - 44.0 - 116.0, 18.0);
        self.g.text(&name, words, 13.5, 600, if hidden { t.dim } else { t.text }, Left);
        self.g.text(&under, words.moved(0.0, 17.0), 12.0, 500, t.dim, Left);
        self.toggle_at(Id::FeedShow(k), r.right() - 52.0, r.cy(), !hidden);
        self.round_button(Id::FeedOff(k), rect(r.right() - 40.0, r.cy() - 15.0, 30.0, 30.0), i::CROSS, 10.0, false, true);
        y + FEED
    }
    /// A switch that ends at `right`.
    fn toggle_at(&mut self, id: Id, right: f32, cy: f32, on: bool) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let o = self.anim(&id, 2, on as u8 as f32, false);
        let r = rect(right - 46.0, cy - 13.0, 46.0, 26.0);
        self.g.fill(r, 13.0, t.higher.mix(t.accent, o).mix(t.held, hot * (1.0 - o)));
        let s = lerp(12.0, 18.0, o);
        let c = lerp(r.x + 13.0, r.right() - 13.0, o) + down * lerp(2.0, -2.0, o);
        self.g.fill(rect(c - s / 2.0, r.cy() - s / 2.0, s, s), s / 2.0, t.dim.mix(t.on_accent, o));
        self.spot(&id, r.inset(-2.0, -6.0));
    }
    pub(super) fn entry_field(&mut self, id: Id, r: Rect, q: &Field, typing: bool, hint: &str) {
        let t = self.theme;
        let (hot, _) = self.feel(&id);
        self.g.fill(r, r.h / 2.0, t.raised.mix(t.higher, if typing { 0.0 } else { hot }));
        if typing {
            self.g.ring(r.inset(1.0, 1.0), r.h / 2.0 - 1.0, 2.0, t.accent);
        }
        let text = rect(r.x + 16.0, r.y, r.w - 32.0, r.h);
        let caret = self.g.width(q.before(q.caret), 13.5, 500);
        let off = if typing { (caret - text.w + 4.0).max(0.0) } else { 0.0 };
        if q.is_empty() {
            self.g.text(hint, text.moved(if typing { 5.0 } else { 0.0 }, 0.0), 13.5, 500, t.dim, Left);
        } else {
            self.g.clip(Rect { x: text.x - 2.0, w: text.w + 4.0, ..text }, 0.0);
            let (a, b) = q.range();
            if typing && a != b {
                let (from, to) = (self.g.width(q.before(a), 13.5, 500), self.g.width(q.before(b), 13.5, 500));
                self.g.fill(rect(text.x + from - off, r.y + 8.0, to - from, 20.0), 5.0, t.held);
            }
            let all = if typing { self.g.width(&q.text, 13.5, 500) + 4.0 } else { text.w };
            self.g.text(&q.text, Rect { x: text.x - off, w: all.max(text.w), ..text }, 13.5, 500, t.text, Left);
            self.g.unclip();
        }
        if typing {
            self.g.fill(rect(text.x + (caret - off).round(), r.y + 10.0, 2.0, 16.0), 1.0, t.accent);
        }
        self.spot(&id, r);
    }
}
