//! The sheet of shortcuts, a large bulge under the bar: the two halves and the field, then groups in columns with their keys as
//! small caps.
use super::*;
use crate::base::shortcuts::{caps, marks, ways, words, Cap, PARTS};
use crate::sheet::*;

const FROM: (f32, f32) = (0.0, -6.0);
/// The height of a key, the air between two that are pressed together, and the size of what is written on them.
const KEY: f32 = 22.0;
const APART: f32 = 4.0;
const LETTER: f32 = 11.5;
/// From the keys to what they do.
const BESIDE: f32 = 14.0;

impl Shell {
    pub(super) fn draw_sheet(&mut self) {
        let p = self.sheet.coming.x;
        if p < 0.01 {
            return;
        }
        let (wide, now) = (self.sheet_w(), self.pill_wide());
        self.g.clip(self.hanging(now, 10.0), 32.0);
        let across = if self.bar_at.upright() { self.pill_d.x } else { now };
        self.grown(self.anchor(), across, wide, p);
        let spots = self.spots.len();
        let goal = self.pill_box_of(wide, self.sheet_h());
        let x = goal.x.round() + SIDE;
        let w = wide - 2.0 * SIDE;
        let words = words(&self.sheet.query.text);
        let mut y = goal.y + self.pad(TOP, END);
        self.part(p, 0, FROM);
        self.sheet_head(rect(x, y, w, 40.0), &words);
        y += HEAD;
        if self.sheet.beside || self.sheet.note.is_some() {
            let t = self.theme;
            let note = self.sheet.note.as_deref().unwrap_or("Beside the taskbar, Win shortcuts and tiling stay with Windows.");
            self.g.text(note, rect(x, y - 8.0, w, 20.0), 13.0, 500, t.dim, Left);
            y += NOTE;
        }
        // The lists end where the panel ends, also while it is on its way.
        let shown = self.hanging(now, 0.0).bottom() - END;
        let end = if self.bar_at == Side::Top { shown } else { shown.min(goal.bottom() - self.pad(END, TOP)) };
        let view = rect(x - 8.0, y, w + 16.0, (end - y).max(0.0));
        let (up, most) = (self.sheet.scroll.x, self.sheet_most());
        self.g.clip_soft(view, 8.0, (most - up).clamp(0.0, 36.0));
        let t = self.sheet.turn.x;
        let way = if self.sheet.part > self.sheet.was { 1.0 } else { -1.0 };
        if t < 1.0 {
            self.veil = (smooth(1.0 - t * 2.2), -34.0 * way * t);
            if self.veil.0 > 0.01 {
                self.sheet_list(p, &words, self.sheet.was, rect(x, y, w, view.h), 0.0);
            }
            self.veil = (smooth(t * 1.5 - 0.5), 34.0 * way * (1.0 - t));
        }
        self.sheet_list(p, &words, self.sheet.part, rect(x, y, w, view.h), up);
        self.veil = (1.0, 0.0);
        self.part(p, 1, FROM);
        self.g.unclip();
        // Where one is in a long half.
        if most > 0.5 && view.h > 60.0 && t >= 1.0 {
            let long = (view.h * view.h / (view.h + most)).max(40.0);
            let at = view.y + (view.h - long) * (up / most).clamp(0.0, 1.0);
            self.g.fill(rect(x + w + 14.0, at, 4.0, long), 2.0, self.theme.higher);
        }
        self.whole();
        self.g.unclip();
        if self.open != Some(Panel::Sheet) {
            self.spots.truncate(spots);
        }
    }

    /// The names of the two halves, and the field.
    fn sheet_head(&mut self, r: Rect, words: &[String]) {
        let t = self.theme;
        let wide: Vec<f32> = PARTS.iter().map(|w| self.g.width(w, 13.5, 600).ceil() + 36.0).collect();
        let tabs = rect(r.x, r.y + 2.0, wide.iter().sum::<f32>() + 6.0, 36.0);
        self.g.fill(tabs, 18.0, t.raised);
        let start = |n: usize| tabs.x + 3.0 + wide[..n].iter().sum::<f32>();
        // The light glides to the half that is up, and goes out while both are searched.
        let id = Id::Half(usize::MAX);
        let part = self.sheet.part;
        let off = self.anim(&id, 0, (start(part) - tabs.x) / 400.0, false) * 400.0;
        let long = self.anim(&id, 1, wide[part] / 400.0, false) * 400.0;
        let lit = self.anim(&id, 2, words.is_empty() as u8 as f32, false);
        let light = rect(tabs.x + off, tabs.y + 3.0, long, 30.0);
        let a = self.g.alpha;
        self.g.alpha = a * lit;
        self.g.fill(light, 15.0, t.accent);
        self.g.alpha = a;
        for (n, word) in PARTS.into_iter().enumerate() {
            let b = rect(start(n), tabs.y, wide[n], tabs.h);
            let id = Id::Half(n);
            let (hot, _) = self.feel(&id);
            let near = (1.0 - (b.cx() - light.cx()).abs() / b.w).clamp(0.0, 1.0) * lit;
            self.g.text(word, b, 13.5, 600, t.dim.mix(t.text, hot).mix(t.on_accent, near), Centre);
            self.spot(&id, b.inset(0.0, -4.0));
        }
        if !words.is_empty() {
            let n: usize = self.sheet_lists(words, part).0.iter().map(|f| f.0.lines.len()).sum();
            self.g.text(&format!("{n} found"), rect(tabs.right() + 14.0, tabs.y, 120.0, tabs.h), 13.0, 500, t.dim, Left);
        }

        let width = (r.w - tabs.w - 12.0).min(340.0);
        let field = rect(r.right() - width, r.y + 2.0, width, 36.0);
        let start = tabs.right() + if words.is_empty() { 12.0 } else { 110.0 };
        if field.x - start >= 246.0 {
            self.action(Id::EditKeys, rect(start, tabs.y, 130.0, tabs.h), i::KEYBOARD, "Edit keys.toml", 0.0);
            self.action(Id::ReloadKeys, rect(start + 138.0, tabs.y, 96.0, tabs.h), i::REFRESH, "Reload", 0.0);
        }
        self.g.fill(field, 18.0, t.raised);
        self.g.icon(i::SEARCH, (field.x + 20.0, field.cy()), 14.0, t.dim);
        let text = rect(field.x + 40.0, field.y, field.w - 56.0, field.h);
        let q = self.sheet.query.clone();
        let caret = self.g.width(q.before(q.caret), 14.0, 500);
        let off = (caret - text.w + 4.0).max(0.0);
        if q.is_empty() {
            self.g.text("Type to search", text.moved(5.0, 0.0), 14.0, 500, t.dim, Left);
        } else {
            self.g.clip(Rect { x: text.x - 2.0, w: text.w + 4.0, ..text }, 0.0);
            let (a, b) = q.range();
            if a != b {
                let (from, to) = (self.g.width(q.before(a), 14.0, 500), self.g.width(q.before(b), 14.0, 500));
                self.g.fill(rect(text.x + from - off, field.y + 8.0, to - from, 20.0), 5.0, t.held);
            }
            let all = self.g.width(&q.text, 14.0, 500) + 4.0;
            self.g.text(&q.text, Rect { x: text.x - off, w: all.max(text.w), ..text }, 14.0, 500, t.text, Left);
            self.g.unclip();
        }
        self.g.fill(rect(text.x + (caret - off).round(), field.y + 10.0, 2.0, 16.0), 1.0, t.accent);
        self.spot(&Id::Field, field);
    }

    /// One half, or what was found in both, in its columns. `up`: how far it is scrolled.
    fn sheet_list(&mut self, p: f32, words: &[String], part: usize, view: Rect, up: f32) {
        let t = self.theme;
        let (lists, _) = self.sheet_lists(words, part);
        if lists.is_empty() {
            self.part(p, 2, FROM);
            let y = view.y + (view.h * 0.4).round();
            self.g.icon(i::SEARCH, (view.x + view.w / 2.0, y - 34.0), 30.0, t.dim);
            self.g.text("Nothing found", rect(view.x, y, view.w, 24.0), 17.0, 700, t.text, Centre);
            self.g.text("Try keys, like win e, or a word, like snip", rect(view.x, y + 28.0, view.w, 20.0), 13.0, 500, t.dim, Centre);
            return;
        }
        let n = self.sheet_columns();
        let changes = self.sheet.changes.clone();
        let column = ((view.w - BETWEEN * (n - 1) as f32) / n as f32).floor();
        // The keys of a column are as wide as its widest, so that what they do stands in one line.
        let mut keys = vec![0.0f32; n];
        for (found, k) in &lists {
            for line in &found.lines {
                keys[*k] = keys[*k].max(self.keys_width(key_caps(&changes, found.part, line.0)));
            }
        }
        let mut at = vec![view.y - up; n];
        let seen = |y: f32, h: f32| y < view.bottom() && y + h > view.y;
        // What is scrolled out at the top fades on its way, rather than going behind a knife.
        let top = |y: f32, h: f32| smooth((y + h - view.y) / h * 1.6 - 0.6);
        for (found, k) in &lists {
            let (x, y) = (view.x + *k as f32 * (column + BETWEEN), at[*k].round());
            at[*k] += NAME + LINE * found.lines.len() as f32 + AFTER;
            self.part(p, 1 + k, FROM);
            let shown = self.g.alpha;
            if seen(y, NAME) {
                self.g.alpha = shown * top(y, NAME);
                let head = rect(x, y, column, NAME - 6.0);
                self.g.text(found.name, head, 13.5, 700, t.accent, Left);
                if !words.is_empty() {
                    self.g.text(PARTS[found.part], head, 12.0, 500, t.dim, Right);
                }
            }
            for (row, line) in found.lines.iter().enumerate() {
                let r = rect(x, y + NAME + LINE * row as f32, column, LINE);
                if seen(r.y, r.h) {
                    self.g.alpha = shown * top(r.y, r.h);
                    self.sheet_line(r, keys[*k], (key_caps(&changes, found.part, line.0), line.1), words);
                }
            }
        }
    }
    fn sheet_line(&mut self, r: Rect, keys: f32, (shortcut, does): (&str, &str), words: &[String]) {
        let t = self.theme;
        let mut x = r.x;
        for (k, way) in ways(shortcut).enumerate() {
            if k > 0 {
                let or = self.g.width("or", LETTER, 500);
                self.g.text("or", rect(x + 3.0, r.y, or + 2.0, r.h), LETTER, 500, t.dim, Left);
                x += or + 14.0;
            }
            for cap in way.filter_map(caps).flat_map(|(c, n)| c.into_iter().take(n)) {
                let w = self.cap_width(cap);
                let lit = words.iter().any(|word| crate::base::shortcuts::meant(cap, word));
                self.cap(rect(x, (r.cy() - KEY / 2.0).round(), w, KEY), cap, lit);
                x += w + APART;
            }
        }
        let words_at = rect(r.x + keys + BESIDE, r.y, (r.w - keys - BESIDE).max(1.0), r.h);
        for (from, to) in marks(does, words) {
            let (a, b) = (self.g.width(&does[..from], 13.0, 500), self.g.width(&does[..to], 13.0, 500).min(words_at.w));
            if b > a {
                self.g.fill(rect(words_at.x + a - 1.0, r.cy() - 9.0, b - a + 2.0, 18.0), 4.0, t.held);
            }
        }
        self.g.text(does, words_at, 13.0, 500, t.text, Left);
    }
    fn cap_width(&mut self, c: Cap) -> f32 {
        match c {
            Cap::Logo => 28.0,
            Cap::Left | Cap::Up | Cap::Down | Cap::Right => 24.0,
            Cap::Word(w) => (self.g.width(w, LETTER, 600).ceil() + 14.0).max(24.0),
        }
    }
    fn keys_width(&mut self, shortcut: &str) -> f32 {
        let mut all = 0.0;
        for (k, way) in ways(shortcut).enumerate() {
            if k > 0 {
                all += self.g.width("or", LETTER, 500) + 14.0;
            }
            for cap in way.filter_map(caps).flat_map(|(c, n)| c.into_iter().take(n)) {
                all += self.cap_width(cap) + APART;
            }
        }
        all - APART
    }
    /// One key. `lit`: it is what was typed.
    fn cap(&mut self, r: Rect, c: Cap, lit: bool) {
        let t = self.theme;
        // Filled and not outlined: there are some hundreds of keys, and one shape each is enough to read as a key.
        let (back, ink) = if lit { (t.accent, t.on_accent) } else { (t.higher, t.text) };
        self.g.fill(r, 7.0, back);
        let middle = r.middle();
        match c {
            // The four squares of the Windows key.
            Cap::Logo => {
                let (x, y) = ((middle.0 - 5.5).round(), (middle.1 - 5.5).round());
                for k in 0..4 {
                    self.g.fill(rect(x + (k % 2) as f32 * 6.0, y + (k / 2) as f32 * 6.0, 5.0, 5.0), 0.5, ink);
                }
            }
            Cap::Left => self.g.icon(i::ARROW_LEFT, middle, 11.0, ink),
            Cap::Up => self.g.icon(i::ARROW_UP, middle, 11.0, ink),
            Cap::Down => self.g.icon(i::ARROW_DOWN, middle, 11.0, ink),
            Cap::Right => self.g.icon(i::ARROW_RIGHT, middle, 11.0, ink),
            Cap::Word(w) => self.g.text(w, r, LETTER, 600, ink, Centre),
        }
    }
}
