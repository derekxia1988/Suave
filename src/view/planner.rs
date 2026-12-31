//! Beside the music: the names on a narrow rail, and the page of the one that is chosen: the month, the list, or the timer and
//! the stopwatch. All three have the same box, so the panel never changes its size.
use super::*;
use crate::base::clockwork::{tenths, written};
use crate::base::date::clock;
use crate::planner::{Tick, MONTH, PRESETS, ROW, TIMER, TODO};
use std::f32::consts::TAU;
use std::time::Instant;

/// The rail and one of its names.
pub(super) const RAIL: f32 = 52.0;
const NAMED: (f32, f32) = (56.0, 8.0);
/// The ring around the time.
const DIAL: f32 = 60.0;

impl Shell {
    /// `r`: the rail; `p`: how far the panel has come.
    pub(super) fn rail(&mut self, r: Rect, p: f32) {
        let t = self.theme;
        self.part(p, 1, (0.0, -6.0));
        let top = r.y + (r.h - 3.0 * NAMED.0 - 2.0 * NAMED.1) / 2.0;
        let at = self.anim(&Id::Rail(usize::MAX), 0, self.planner.page as f32 / 2.0, false) * 2.0;
        let pill = |k: f32| rect(r.cx() - 22.0, (top + k * (NAMED.0 + NAMED.1) + 2.0).round(), 44.0, 32.0);
        for k in 0..3 {
            let id = Id::Rail(k);
            let (hot, down) = self.feel(&id);
            self.g.fill(pill(k as f32).inset(down * 1.5, down * 1.5), 16.0, t.raised.faint(hot));
        }
        self.g.fill(pill(at), 16.0, t.accent);
        for (k, (glyph, name)) in [(i::CALENDAR, "Month"), (i::LIST, "To do"), (i::TIMER, "Timer")].into_iter().enumerate() {
            let on = (1.0 - (k as f32 - at).abs()).clamp(0.0, 1.0);
            let b = pill(k as f32);
            self.g.icon(glyph, b.middle(), 16.0, t.text.mix(t.on_accent, on));
            // While the light passes over a name, the name stays readable on it.
            let words = rect(r.x - 4.0, b.bottom() + 3.0, r.w + 8.0, 16.0);
            let under = (1.0 - (pill(at).cy() - words.cy()).abs() / 24.0).clamp(0.0, 1.0);
            self.g.text(name, words, 11.5, 600, t.dim.mix(t.text, on).mix(t.on_accent, under), Centre);
            // Something is counting, and it is not on screen here.
            if k == TIMER && self.planner.page != TIMER && self.tick_now(Instant::now()).is_some_and(|k| !k.paused) {
                self.g.fill(rect(b.right() - 9.0, b.y + 3.0, 6.0, 6.0), 3.0, t.accent);
            }
            self.spot(&Id::Rail(k), rect(r.x, b.y - 2.0, r.w, NAMED.0));
        }
    }
    /// The pages lie beside each other; one slides out while the next comes in.
    pub(super) fn pages(&mut self, r: Rect, p: f32) {
        let turn = self.planner.turn.x;
        if turn < 1.0 {
            let way = (self.planner.page as f32 - self.planner.was as f32).signum();
            let (spots, tracks) = (self.spots.len(), self.tracks.len());
            self.veil = (smooth(1.0 - turn * 2.2), -20.0 * way * turn);
            if self.veil.0 > 0.01 {
                self.page_of(self.planner.was, r, p);
            }
            self.spots.truncate(spots);
            self.tracks.truncate(tracks);
            self.veil = (smooth(turn * 1.5 - 0.5), 20.0 * way * (1.0 - turn));
        }
        self.page_of(self.planner.page, r, p);
        self.veil = (1.0, 0.0);
    }
    fn page_of(&mut self, page: usize, r: Rect, p: f32) {
        self.part(p, 2, (0.0, -6.0));
        match page {
            MONTH => self.calendar(r),
            TODO => self.list_page(r, p),
            _ => self.timer_page(r, p),
        }
    }

    // ---------------------------------------------------------------- the list

    fn list_page(&mut self, r: Rect, p: f32) {
        let t = self.theme;
        let head = rect(r.x, r.y, r.w, 28.0);
        self.g.text("To do", head.moved(8.0, 0.0), 16.0, 700, t.text, Left);
        let (open, all) = (self.planner.list.open(), self.planner.list.tasks.len());
        let say = if self.planner.unread {
            // Nothing is written over it, so nothing that is added now would last.
            "todo.txt cannot be read".to_string()
        } else if self.planner.list.full() {
            "The list is full".to_string()
        } else {
            format!("{open} left")
        };
        // What can be done with the whole list, from the right.
        let clear = (open < all).then_some((Id::ClearDone, "Clear done"));
        let bring = (!self.planner.removed.is_empty()).then_some((Id::BringTask, "Bring it back"));
        let deeds: Vec<(Id, &str)> = clear.into_iter().chain(bring).filter(|_| !self.planner.unread).collect();
        let none = deeds.is_empty();
        let mut right = r.right();
        let both = deeds.len() > 1;
        for (id, words) in deeds {
            let (hot, down) = self.feel(&id);
            // Beside the other, bringing back is only its arrow, or the two would lie on the name of the list.
            let arrow = both && id == Id::BringTask;
            let wide = if arrow { 28.0 } else { self.g.width(words, 12.5, 600).ceil() + 22.0 };
            let b = rect(right - wide, r.y, wide, 28.0);
            self.g.fill(b.inset(down, down), 14.0, t.raised.mix(t.higher, hot));
            if arrow {
                self.g.icon(i::UNDO, b.middle(), 13.0, t.text);
            } else {
                self.g.text(words, b, 12.5, 600, t.text, Centre);
            }
            self.spot(&id, b);
            right = b.x - 6.0;
        }
        if none && (open > 0 || self.planner.unread) {
            self.g.text(&say, rect(r.x + 60.0, r.y, r.w - 68.0, 28.0), 12.5, 500, t.dim, Right);
        }
        self.part(p, 3, (0.0, -6.0));
        let top = r.y + 36.0;
        self.planner.top = top;
        // As many whole lines as there is room for above the field.
        let tall = ((r.h - 36.0 - 40.0) / ROW).floor() * ROW;
        self.planner.view = tall;
        let view = rect(r.x, top, r.w, tall);
        if all == 0 {
            self.g.icon(i::LIST, (r.cx(), top + 56.0), 24.0, t.dim);
            self.g.text("Nothing to do", rect(r.x, top + 80.0, r.w, 22.0), 14.0, 500, t.dim, Centre);
            self.spot(&Id::NewTask, view);
        } else {
            self.g.clip(rect(view.x - 2.0, view.y, view.w + 4.0, view.h), 10.0);
            let up = self.planner.scroll.x;
            let held = self.planner.grab.as_ref().filter(|g| g.pulled).map(|g| g.key);
            let going = self.planner.ticked.filter(|k| self.planner.rows.get(k).is_some_and(|s| s.moving()));
            let mut lines: Vec<(u32, String, bool)> = self.planner.list.tasks.iter().map(|t| (t.key, t.text.clone(), t.done)).collect();
            // The one in the hand, or on its way to its new place, passes over the others.
            lines.sort_by_key(|l| held == Some(l.0) || going == Some(l.0));
            for (key, text, done) in lines {
                let at = self.planner.rows.get(&key).map_or(0.0, |s| s.x);
                let row = rect(r.x, top + at - up, r.w, ROW - 2.0);
                if row.bottom() < view.y || row.y > view.bottom() {
                    continue;
                }
                if held == Some(key) || going == Some(key) {
                    self.g.fill(row, 12.0, crate::base::colour::Colour { a: 1.0, ..t.body });
                }
                self.task(key, &text, done, row, view, held == Some(key));
            }
            self.g.unclip();
            let most = self.planner.most_scroll();
            if most > 0.0 {
                let whole = most + tall;
                let high = (tall * tall / whole).max(20.0);
                let y = top + (up / most).clamp(0.0, 1.0) * (tall - high);
                self.g.fill(rect(r.right() + 5.0, y, 3.0, high), 1.5, t.higher);
            }
        }
        self.part(p, 4, (0.0, -6.0));
        self.new_task(rect(r.x, r.bottom() - 32.0, r.w, 32.0));
    }
    fn task(&mut self, key: u32, text: &str, done: bool, row: Rect, view: Rect, held: bool) {
        let t = self.theme;
        let id = Id::Task(key);
        let (hot, down) = self.feel(&id);
        let (on_cross, _) = self.feel(&Id::TaskOff(key));
        let hot = hot.max(on_cross);
        let o = self.anim(&id, 2, done as u8 as f32, false);
        let lift = self.anim(&id, 3, held as u8 as f32, true);
        self.g.fill(row, 12.0, t.raised.faint(hot.max(lift)));
        if lift > 0.01 {
            self.g.ring(row.inset(0.75, 0.75), 11.0, 1.5, t.accent.faint(lift));
        }
        let c = (row.x + 15.0, row.cy());
        let s = 17.0 - down * 2.0;
        let dot = rect(c.0 - s / 2.0, c.1 - s / 2.0, s, s);
        self.g.ring(dot.inset(0.75, 0.75), s / 2.0 - 0.75, 1.5, t.dim.mix(t.accent, o));
        self.g.fill(dot, s / 2.0, t.accent.faint(o));
        let a = self.g.alpha;
        self.g.alpha = a * o;
        self.g.icon(i::CHECK, c, 10.0, t.on_accent);
        self.g.alpha = a;
        let words = rect(row.x + 31.0, row.y, row.w - 31.0 - 28.0, row.h);
        self.g.text(text, words, 13.5, 500, t.text.mix(t.dim, o), Left);
        if o > 0.01 {
            // The line goes through it from the start to the end.
            let wide = self.g.width(text, 13.5, 500).min(words.w);
            self.g.fill(rect(words.x, row.cy() - 0.5, wide * o, 1.25), 0.6, t.dim);
        }
        let seen = |b: Rect| rect(b.x, b.y.max(view.y), b.w, (b.bottom().min(view.bottom()) - b.y.max(view.y)).max(0.0));
        self.spot(&id, seen(row));
        if hot > 0.01 && !held {
            self.g.alpha = a * hot;
            self.g.icon(i::CROSS, (row.right() - 14.0, row.cy()), 10.0, t.dim.mix(t.text, on_cross));
            self.g.alpha = a;
            self.spot(&Id::TaskOff(key), seen(rect(row.right() - 28.0, row.y, 28.0, row.h)));
        }
    }
    /// Typing on this page goes here.
    fn new_task(&mut self, r: Rect) {
        let t = self.theme;
        let id = Id::NewTask;
        let (hot, _) = self.feel(&id);
        self.g.fill(r, 16.0, t.raised.mix(t.higher, hot * 0.5));
        self.g.icon(i::PLUS, (r.x + 16.0, r.cy()), 12.0, t.dim);
        let text = rect(r.x + 31.0, r.y, r.w - 43.0, r.h);
        let q = self.planner.field.clone();
        let caret = self.g.width(q.before(q.caret), 13.5, 500);
        let off = (caret - text.w + 4.0).max(0.0);
        if q.is_empty() {
            self.g.text("Type to add a task", text.moved(5.0, 0.0), 13.5, 500, t.dim, Left);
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

    // ---------------------------------------------------------------- the timer and the stopwatch

    fn timer_page(&mut self, r: Rect, p: f32) {
        let t = self.theme;
        self.two_ways(rect(r.cx() - 104.0, r.y, 208.0, 28.0));
        // What is between the two rows stays in the middle of a larger box.
        let lower = ((r.h - 228.0) / 2.0).round();
        let now = Instant::now();
        let stop = self.planner.stop;
        let timer = self.planner.timer;
        let done = timer.is_some_and(|t| t.done(now));
        let c = (r.cx(), r.y + 34.0 + lower + DIAL);
        self.part(p, 3, (0.0, -6.0));
        // The ring: what is left of the timer, or the seconds going round.
        let part = match (stop, timer) {
            (true, _) => {
                let t = self.planner.watch.passed(now);
                (t.as_secs() % 60) as f32 / 60.0 + t.subsec_millis() as f32 / 60_000.0
            }
            (false, Some(t)) => {
                if done {
                    1.0
                } else {
                    t.part(now)
                }
            }
            (false, None) => 0.0,
        };
        let resting = !done && (if stop { self.planner.watch.used() && !self.planner.watch.running() } else { timer.is_some_and(|t| !t.running()) });
        self.arc(c, DIAL - 3.0, part, resting);
        let (time, under) = match (stop, timer) {
            (true, _) => (tenths(self.planner.watch.passed(now)), String::new()),
            (false, Some(k)) => {
                let under = if done {
                    "Time is up".into()
                } else if k.running() {
                    format!("Ends {}", clock(self.now + k.shown(now) as i64, self.clock24))
                } else {
                    "Paused".into()
                };
                (written(k.shown(now).into()), under)
            }
            (false, None) => (written(self.planner.set.into()), "Scroll or type".into()),
        };
        let size = if time.len() > 7 { 22.0 } else { 28.0 };
        let up = if under.is_empty() { 0.0 } else { 8.0 };
        self.g.text(&time, rect(c.0 - DIAL, c.1 - 18.0 - up, DIAL * 2.0, 36.0), size, 700, if done { t.accent } else { t.text }, Centre);
        self.g.text(&under, rect(c.0 - DIAL, c.1 + 10.0, DIAL * 2.0, 18.0), 12.0, 500, t.dim, Centre);
        self.spot(&Id::Primary, rect(c.0 - DIAL, c.1 - DIAL, DIAL * 2.0, DIAL * 2.0));

        self.part(p, 4, (0.0, -6.0));
        let chips = rect(r.x + (r.w - 224.0) / 2.0, r.y + 162.0 + lower, 224.0, 24.0);
        if stop {
            if let Some((n, took)) = self.planner.watch.last_lap() {
                self.g.text(&format!("Lap {n}   {}", tenths(took)), chips, 13.0, 600, t.dim, Centre);
            }
        } else if timer.is_none() {
            // The same air around each of them, and so not the same width.
            const APART: f32 = 6.0;
            let words = PRESETS.map(|m| format!("{m} min"));
            let wide = words.each_ref().map(|w| self.g.width(w, 12.5, 600).ceil());
            let air = (chips.w - 3.0 * APART - wide.iter().sum::<f32>()) / 4.0;
            let mut x = chips.x;
            for ((m, word), w) in PRESETS.into_iter().zip(&words).zip(wide) {
                self.chip(Id::Length(m * 60), rect(x, chips.y, w + air, chips.h), word, self.planner.set == m * 60);
                x += w + air + APART;
            }
        } else {
            for (b, m) in rect(chips.cx() - 68.0, chips.y, 136.0, chips.h).split(2, 8.0).into_iter().zip([1u32, 5]) {
                self.chip(Id::Longer(m * 60), b, &format!("+{m} min"), false);
            }
        }
        self.part(p, 5, (0.0, -6.0));
        let row = rect(r.x, r.bottom() - 32.0, r.w, 32.0);
        let side = |x: f32| rect(x, row.y, 40.0, row.h);
        let middle = rect(row.x + 48.0, row.y, row.w - 96.0, row.h);
        if stop {
            let w = &self.planner.watch;
            let (running, used) = (w.running(), w.used());
            self.round_button(Id::Zero, side(row.x), i::REFRESH, 13.0, false, used);
            self.round_button(Id::Primary, middle, if running { i::PAUSE } else { i::PLAY }, 14.0, true, true);
            self.round_button(Id::Lap, side(row.right() - 40.0), i::FLAG, 13.0, false, running);
        } else {
            match timer {
                None => {
                    self.round_button(Id::Minus, side(row.x), i::MINUS, 13.0, false, self.planner.set > 60);
                    self.round_button(Id::Primary, middle, i::PLAY, 14.0, true, true);
                    self.round_button(Id::Plus, side(row.right() - 40.0), i::PLUS, 13.0, false, true);
                }
                Some(_) if done => self.round_button(Id::Primary, row, i::CHECK, 17.0, true, true),
                Some(k) => {
                    self.round_button(Id::Zero, side(row.x), i::CROSS, 12.0, false, true);
                    let rest = rect(row.x + 48.0, row.y, row.w - 48.0, row.h);
                    self.round_button(Id::Primary, rest, if k.running() { i::PAUSE } else { i::PLAY }, 14.0, true, true);
                }
            }
        }
    }
    /// Timer or stopwatch; the light glides to the one that is up.
    fn two_ways(&mut self, r: Rect) {
        let t = self.theme;
        self.g.fill(r, 14.0, t.raised);
        let half = (r.w - 6.0) / 2.0;
        let at = self.anim(&Id::Counting(false), 2, self.planner.stop as u8 as f32, false);
        let lit = rect(r.x + 3.0 + at * half, r.y + 3.0, half, r.h - 6.0);
        self.g.fill(lit, 11.0, t.accent);
        for (k, word) in ["Timer", "Stopwatch"].into_iter().enumerate() {
            let id = Id::Counting(k == 1);
            let (hot, _) = self.feel(&id);
            let b = rect(r.x + 3.0 + k as f32 * half, r.y, half, r.h);
            let on = (1.0 - (k as f32 - at).abs()).clamp(0.0, 1.0);
            self.g.text(word, b, 13.0, 600, t.dim.mix(t.text, hot).mix(t.on_accent, on), Centre);
            self.spot(&id, b);
        }
    }
    fn chip(&mut self, id: Id, r: Rect, word: &str, on: bool) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let o = self.anim(&id, 2, on as u8 as f32, false);
        self.g.fill(r.inset(down, down), r.h / 2.0, t.raised.mix(t.higher, hot).mix(t.held, o));
        self.g.text(word, r, 12.5, 600, t.text.mix(t.on_held, o), Centre);
        self.spot(&id, r);
    }
    /// A ring of which a part is drawn, clockwise from the top.
    fn arc(&mut self, c: (f32, f32), radius: f32, part: f32, resting: bool) {
        let t = self.theme;
        self.g.ring(rect(c.0 - radius, c.1 - radius, radius * 2.0, radius * 2.0), radius, 5.0, t.raised);
        let part = part.clamp(0.0, 1.0);
        let steps = (part * 120.0).ceil() as usize;
        let p: Vec<(f32, f32)> = (0..=steps).map(|k| (k as f32 / 120.0).min(part) * TAU).map(|a| (c.0 + a.sin() * radius, c.1 - a.cos() * radius)).collect();
        self.g.line(&p, 5.0, if resting { t.dim } else { t.accent });
    }

    // ---------------------------------------------------------------- in the pill

    /// How wide the timer is in the pill, with the air before it. Measured with zeros: some digits stand a hair closer together than
    /// others, and the pill must not move with every second.
    pub(super) fn tick_width(&mut self, k: &Tick) -> f32 {
        let even: String = k.text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        14.0 + 14.0 + 6.0 + self.g.width(&even, 13.5, 600).ceil()
    }
    /// The ring of the timer around `c`: how much of it is left.
    pub(super) fn tick_ring(&mut self, k: &Tick, c: (f32, f32)) {
        let t = self.theme;
        let ink = if k.paused { t.dim } else { t.accent };
        self.g.ring(rect(c.0 - 6.0, c.1 - 6.0, 12.0, 12.0), 6.0, 2.0, t.higher);
        if k.done {
            self.g.fill(rect(c.0 - 7.0, c.1 - 7.0, 14.0, 14.0), 7.0, t.accent);
            self.g.icon(i::CHECK, c, 9.0, t.on_accent);
        } else {
            let part = k.part.clamp(0.0, 1.0);
            let steps = (part * 32.0).ceil() as usize;
            let p: Vec<(f32, f32)> = (0..=steps).map(|n| (n as f32 / 32.0).min(part) * TAU).map(|a| (c.0 + a.sin() * 6.0, c.1 - a.cos() * 6.0)).collect();
            self.g.line(&p, 2.0, ink);
        }
    }
    /// Small and calm: a ring and the time, from `x` on, in the bar whose middle is at `cy`.
    pub(super) fn draw_tick(&mut self, k: &Tick, x: f32, cy: f32) {
        let t = self.theme;
        let c = (x + 14.0 + 6.5, cy);
        self.tick_ring(k, c);
        let words = rect(c.0 + 13.0, cy - self.bar() / 2.0, self.g.width(&k.text, 13.5, 600) + 4.0, self.bar());
        self.g.text(
            &k.text,
            words,
            13.5,
            600,
            if k.done {
                t.accent
            } else if k.paused {
                t.dim
            } else {
                t.text
            },
            Left,
        );
    }
}
