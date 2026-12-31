//! What the chosen day holds, in the place of the song: its events and tasks, the line to type a new one into with what has
//! been understood of it, and the song made small below while there is one.
use super::*;
use crate::agenda::{Line, ROW};
use crate::base::agenda::{self, Happening};
use crate::base::date::{clock, Date};

impl Shell {
    pub(super) fn day_side(&mut self, r: Rect, p: f32) {
        let Some(day) = self.diary.chosen else { return };
        let t = self.theme;
        let today = self.today();
        let span = self.diary.span();
        self.part(p, 1, (0.0, -6.0));
        // The day, how far it is, and the cross that lets it go.
        let head = rect(r.x, r.y, r.w, 28.0);
        let close = rect(head.right() - 28.0, head.y, 28.0, 28.0);
        self.round_button(Id::DayClose, close, i::CROSS, 10.0, false, true);
        let (title, note) = match span {
            Some((a, b)) => (format!("{} \u{2013} {}", agenda::short_day(a, today), agenda::short_day(b, today)), String::new()),
            None => (agenda::long_day(day, today), format!("{} \u{b7} week {}", agenda::far(day, today), day.week())),
        };
        let wide = self.g.width(&note, 12.5, 500).ceil() + 2.0;
        self.g.text(&note, rect(close.x - 8.0 - wide, head.y, wide, head.h), 12.5, 500, t.dim, Right);
        self.turning("day", &title, true, rect(head.x + 8.0, head.y, close.x - 20.0 - wide - head.x, head.h), 16.0, 700, t.text, Left);

        let song = self.track.clone();
        let player = rect(r.x, r.bottom() - 40.0, r.w, 40.0);
        let field = rect(r.x, if song.is_some() { player.y - 38.0 } else { r.bottom() - 32.0 }, r.w, 32.0);
        let line = rect(r.x, field.y - 22.0, r.w, 20.0);
        let list = rect(r.x, r.y + 33.0, r.w, line.y - r.y - 34.0);
        self.part(p, 2, (0.0, -6.0));
        match span {
            Some((a, b)) => self.span_of(list, a, b),
            None => self.lines_of(list, day),
        }
        self.part(p, 3, (0.0, -6.0));
        self.under_the_list(line);
        self.event_field(field);
        if let Some(track) = song {
            self.part(p, 4, (0.0, -6.0));
            self.small_song(player, &track);
        }
    }
    /// How long a marked span is, and the way to an event for it.
    fn span_of(&mut self, r: Rect, a: Date, b: Date) {
        let t = self.theme;
        let (days, working, weeks) = agenda::span(a, b);
        self.g.text(&format!("{days} days"), rect(r.x + 8.0, r.y, r.w - 16.0, 32.0), 24.0, 700, t.text, Left);
        let mut words = format!("{working} working day{}", if working == 1 { "" } else { "s" });
        if !weeks.is_empty() {
            words += &format!(" \u{b7} {weeks}");
        }
        self.g.text(&words, rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, 20.0), 13.0, 500, t.dim, Left);
        let words = "Add an event for these days";
        let b = rect(r.x, r.y + 62.0, self.g.width(words, 13.0, 600).ceil() + 46.0, 30.0_f32.min(r.h - 62.0).max(24.0));
        let id = Id::SpanAdd;
        let (hot, down) = self.feel(&id);
        self.g.fill(b.inset(down * 1.5, down * 1.5), lerp(b.h / 2.0, 11.0, down), t.raised.mix(t.higher, hot));
        self.g.icon(i::PLUS, (b.x + 18.0, b.cy()), 11.0, t.text);
        self.g.text(words, rect(b.x + 30.0, b.y, b.w - 36.0, b.h), 13.0, 600, t.text, Left);
        self.spot(&id, b);
    }
    fn lines_of(&mut self, r: Rect, day: Date) {
        let t = self.theme;
        let lines = self.lines(day);
        if lines.is_empty() {
            self.diary.most = 0.0;
            self.g.icon(i::CALENDAR, (r.cx(), r.cy() - 14.0), 20.0, t.dim);
            self.g.text("Nothing on this day", rect(r.x, r.cy() + 2.0, r.w, 22.0), 13.5, 500, t.dim, Centre);
            return;
        }
        let shown = (r.h / ROW).floor().max(1.0);
        let most = (lines.len() as f32 - shown).max(0.0) * ROW;
        self.diary.most = most;
        if self.diary.scroll.goal > most {
            self.diary.scroll.go(most);
        }
        let up = self.diary.scroll.x.clamp(0.0, most.max(0.0));
        let view = rect(r.x, r.y, r.w, shown * ROW);
        // What can be turned has its mark inside the box, beside the lines.
        let narrow = if most > 0.0 { 8.0 } else { 0.0 };
        // Times of all lines are as wide as the widest, so that the names stand under each other.
        let h24 = self.clock24;
        let when = |h: &Happening| match h.time {
            None => "All day".to_string(),
            Some((a, _)) if h.date < day => format!("Until {}", clock(i64::from(h.time.map_or(a, |x| x.1)) * 60, h24)),
            Some((a, b)) if a == b || !h24 => clock(i64::from(a) * 60, h24),
            Some((a, b)) => format!("{} \u{2013} {}", clock(i64::from(a) * 60, h24), clock(i64::from(b) * 60, h24)),
        };
        let mut column = 40.0f32;
        for l in lines.iter() {
            if let Line::Event(h) = l {
                column = column.max(self.g.width(&when(h), 12.5, 600).ceil());
            }
        }
        if most > 0.0 {
            self.g.clip(rect(view.x - 2.0, view.y, view.w + 4.0, view.h), 10.0);
        }
        for (n, l) in lines.iter().enumerate() {
            let row = rect(r.x, r.y + n as f32 * ROW - up, r.w - narrow, ROW - 2.0);
            if row.bottom() < view.y || row.y > view.bottom() {
                continue;
            }
            let seen = |b: Rect| rect(b.x, b.y.max(view.y), b.w, (b.bottom().min(view.bottom()) - b.y.max(view.y)).max(0.0));
            match l {
                Line::Task { key, text, done } => {
                    let id = Id::DayTask(*key);
                    let (hot, down) = self.feel(&id);
                    self.g.fill(row, 12.0, t.raised.faint(hot));
                    let o = self.anim(&id, 2, *done as u8 as f32, false);
                    let c = (row.x + 8.0, row.cy());
                    let s = 15.0 - down * 2.0;
                    let dot = rect(c.0 - s / 2.0, c.1 - s / 2.0, s, s);
                    self.g.ring(dot.inset(0.75, 0.75), s / 2.0 - 0.75, 1.5, t.dim.mix(t.accent, o));
                    self.g.fill(dot, s / 2.0, t.accent.faint(o));
                    let a = self.g.alpha;
                    self.g.alpha = a * o;
                    self.g.icon(i::CHECK, c, 9.0, t.on_accent);
                    self.g.alpha = a;
                    self.g.text(text, rect(row.x + 22.0, row.y, row.w - 30.0, row.h), 13.5, 500, t.text.mix(t.dim, o), Left);
                    self.spot(&id, seen(row));
                }
                Line::Event(h) => {
                    let own = h.calendar == 0;
                    let start = h.date.number();
                    let id = if own { Id::Entry(h.key, start) } else { Id::Line(n) };
                    let (hot, down) = self.feel(&id);
                    let (on_cross, _) = if own { self.feel(&Id::EntryOff(h.key, start)) } else { (0.0, 0.0) };
                    let (on_link, _) = if h.link.is_some() { self.feel(&Id::Link(n)) } else { (0.0, 0.0) };
                    let hot = hot.max(on_cross).max(on_link);
                    let edited = own && self.diary.editing == Some(h.key);
                    let held = self.diary.grab.as_ref().is_some_and(|g| g.pulled && g.key == h.key) && own;
                    let back = if edited { t.held } else { t.raised };
                    self.g.fill(row.inset(down, down * 0.5), 12.0, back.faint(if edited || held { 1.0 } else { hot }));
                    let colour = self.calendar_colour(self.diary.colour_of(h) + 1);
                    self.g.fill(rect(row.x + 5.0, row.cy() - 8.0, 3.0, 16.0), 1.5, colour);
                    let ink = if edited { t.on_held } else { t.text };
                    let faded = if edited { t.on_held } else { t.dim };
                    self.g.text(&when(h), rect(row.x + 16.0, row.y, column + 2.0, row.h), 12.5, 600, faded, Left);
                    let x = row.x + 16.0 + column + 12.0;
                    let mut end = row.right() - 8.0;
                    if own && self.diary.asked == Some((h.key, start)) {
                        for (id, word) in [(Id::KeepIt, "Keep"), (Id::AllDays(h.key), "Delete all"), (Id::ThisDay(h.key, start), "Delete one")] {
                            let wide = self.g.width(word, 12.0, 600).ceil() + 20.0;
                            let b = rect(end + 4.0 - wide, row.y + 2.0, wide, row.h - 4.0);
                            let (hot, down) = self.feel(&id);
                            self.g.fill(b.inset(down, down), b.h / 2.0, t.higher.mix(t.accent, hot));
                            self.g.text(word, b, 12.0, 600, t.text.mix(t.on_accent, hot), Centre);
                            self.spot(&id, seen(b));
                            end = b.x - 8.0;
                        }
                        self.g.text(&h.title, rect(x, row.y, (end - x).max(1.0), row.h), 13.5, 500, t.dim, Left);
                        continue;
                    }
                    self.spot(&id, seen(row));
                    if own && hot > 0.01 {
                        let a = self.g.alpha;
                        self.g.alpha = a * hot;
                        self.g.icon(i::CROSS, (row.right() - 14.0, row.cy()), 10.0, faded.mix(ink, on_cross));
                        self.g.alpha = a;
                        self.spot(&Id::EntryOff(h.key, start), seen(rect(row.right() - 28.0, row.y, 28.0, row.h)));
                    }
                    if own {
                        end -= 20.0;
                    }
                    if h.link.is_some() {
                        let b = rect(end - 20.0, row.y + 2.0, 24.0, row.h - 4.0);
                        self.g.fill(b, b.h / 2.0, t.higher.faint(on_link.max(0.55)));
                        self.g.icon(i::GLOBE, b.middle(), 12.0, t.text);
                        self.spot(&Id::Link(n), seen(b));
                        end = b.x - 8.0;
                    }
                    if h.repeats {
                        self.g.icon(i::SYNC, (end - 6.0, row.cy()), 10.0, faded);
                        end -= 18.0;
                    }
                    // Where it is, or that its time is not to be relied on, stands beside the name.
                    let beside = if h.unsure { "time as written" } else { h.location.as_str() };
                    if !beside.is_empty() {
                        let wide = self.g.width(beside, 12.0, 500).ceil().min((end - x) * 0.4);
                        self.g.text(beside, rect(end - wide, row.y, wide, row.h), 12.0, 500, faded, Right);
                        end -= wide + 10.0;
                    }
                    self.g.text(&h.title, rect(x, row.y, (end - x).max(1.0), row.h), 13.5, 500, ink, Left);
                }
            }
        }
        if most > 0.0 {
            self.g.unclip();
            let whole = most + view.h;
            let high = (view.h * view.h / whole).max(18.0);
            let y = view.y + (up / most).clamp(0.0, 1.0) * (view.h - high);
            self.g.fill(rect(r.right() - 3.0, y, 3.0, high), 1.5, t.higher);
        }
    }
    /// What has been understood of what is typed, or the way to take the last thing back.
    fn under_the_list(&mut self, r: Rect) {
        let t = self.theme;
        if self.diary.unread && !self.diary.field.is_empty() {
            // It could not be kept, so it is not taken, and this is why.
            self.g.text("Cannot be added: agenda.txt cannot be read", rect(r.x + 8.0, r.y, r.w - 16.0, r.h), 12.5, 600, t.accent, Left);
        } else if !self.diary.field.is_empty() {
            let words = self.understood_words();
            let back = if self.diary.editing.is_some() { "Change: " } else { "" };
            self.g.text(&format!("{back}{words}"), rect(r.x + 8.0, r.y, r.w - 16.0, r.h), 12.5, 600, t.accent, Left);
        } else if let Some(word) = self.diary.undo.as_ref().map(|u| u.1) {
            let id = Id::BringBack;
            let (hot, down) = self.feel(&id);
            let wide = self.g.width(word, 12.0, 600).ceil() + 22.0;
            let b = rect(r.x, r.y, wide, r.h);
            self.g.fill(b.inset(down, down), b.h / 2.0, t.raised.mix(t.higher, hot));
            self.g.text(word, b, 12.0, 600, t.text, Centre);
            self.spot(&id, b);
        } else if self.diary.unread {
            self.g.text("agenda.txt cannot be read", rect(r.x + 8.0, r.y, r.w - 16.0, r.h), 12.5, 500, t.dim, Left);
        } else if let Some(f) = self.diary.feeds.iter().find(|f| !f.hidden && f.failed.is_some()) {
            // Said quietly: what was there is still there.
            let words = format!("{}: not up to date", f.called());
            self.g.text(&words, rect(r.x + 8.0, r.y, r.w - 16.0, r.h), 12.0, 500, t.dim, Left);
        }
    }
    fn event_field(&mut self, r: Rect) {
        let t = self.theme;
        let id = Id::EventField;
        let (hot, _) = self.feel(&id);
        self.g.fill(r, 16.0, t.raised.mix(t.higher, hot * 0.5));
        self.g.icon(if self.diary.editing.is_some() { i::CHECK } else { i::PLUS }, (r.x + 16.0, r.cy()), 12.0, t.dim);
        let text = rect(r.x + 31.0, r.y, r.w - 43.0, r.h);
        let q = self.diary.field.clone();
        let caret = self.g.width(q.before(q.caret), 13.5, 500);
        let off = (caret - text.w + 4.0).max(0.0);
        if q.is_empty() {
            let words = if self.diary.naming { "What is it called?" } else { "Type to add: dentist 15:00" };
            self.g.text(words, text.moved(5.0, 0.0), 13.5, 500, t.dim, Left);
        } else {
            self.g.clip(Rect { x: text.x - 2.0, w: text.w + 4.0, ..text }, 0.0);
            let (a, b) = q.range();
            if a != b {
                let (l, e) = (self.g.width(q.before(a), 13.5, 500), self.g.width(q.before(b), 13.5, 500));
                self.g.fill(rect(text.x + l - off, r.y + 6.0, e - l, r.h - 12.0), 5.0, t.held);
            }
            let all = self.g.width(&q.text, 13.5, 500) + 4.0;
            self.g.text(&q.text, Rect { x: text.x - off, w: all.max(text.w), ..text }, 13.5, 500, t.text, Left);
            self.g.unclip();
        }
        self.g.fill(rect(text.x + (caret - off).round(), r.y + 8.0, 2.0, r.h - 16.0), 1.0, t.accent);
        // A click adds what was typed.
        self.spot(&id, r);
    }
    /// The song, made small: its picture, its name and its three buttons.
    fn small_song(&mut self, r: Rect, track: &crate::os::media::Track) {
        let t = self.theme;
        let art = rect(r.x, r.y, 40.0, 40.0);
        self.art(art, 12.0, 17.0);
        let buttons = rect(r.right() - 3.0 * 40.0 - 8.0, r.y + 4.0, 3.0 * 40.0 + 8.0, 32.0);
        let words = rect(art.right() + 12.0, r.y + 2.0, buttons.x - art.right() - 24.0, 20.0);
        self.g.text(&track.title, words, 13.5, 700, t.text, Left);
        self.g.text(&track.artist, words.moved(0.0, 18.0), 12.0, 500, t.dim, Left);
        let c = buttons.split(3, 4.0);
        self.round_button(Id::Previous, c[0], i::PREVIOUS, 13.0, false, track.previous);
        self.round_button(Id::Play, c[1], if track.playing { i::PAUSE } else { i::PLAY }, 14.0, true, true);
        self.round_button(Id::Next, c[2], i::NEXT, 13.0, false, track.next);
    }
    /// An event in the hand goes with the pointer.
    pub(super) fn pulled_event(&mut self) {
        let t = self.theme;
        let (Some(g), Some((x, y))) = (self.diary.grab.as_ref().filter(|g| g.pulled), self.mouse) else { return };
        let title = g.title.clone();
        let wide = (self.g.width(&title, 13.0, 600).ceil() + 26.0).min(220.0);
        let chip = rect(x + 10.0, y + 8.0, wide, 28.0);
        self.g.fill(chip, 14.0, t.accent);
        self.g.text(&title, rect(chip.x + 13.0, chip.y, chip.w - 26.0, chip.h), 13.0, 600, t.on_accent, Left);
    }
}
