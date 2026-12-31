//! The icons of the notification area, notifications, and the switcher.
use super::*;
use crate::desk::peek::fit;
use crate::motion::Spring;
use crate::os::toast::Toast;
use crate::shell::quick::*;
use crate::whole::{pile_h, piles, Pile, CARD, GAP, MOST_SPREAD, NEWS, PEEK, PILE_HEAD, SWITCH_H};

/// One icon of the notification area in the bar, and in the panel behind the arrow.
pub const TRAY: f32 = 28.0;
const TILE: f32 = 56.0;
pub const PER_ROW: usize = 6;
const WHEEL_STEP: f32 = crate::os::keys::WHEEL_MS as f32 / 1000.0;
/// Cover at least 90% of the distance before the next wheel step.
const FOLLOW: f32 = 4.0 / WHEEL_STEP;

/// Slide to a neighbour, but never sweep across the row when the choice wraps.
fn highlight(s: &mut Spring, at: f32) {
    if (s.goal - at).abs() > 1.0 {
        s.set(at);
    } else {
        s.go(at);
    }
}

/// "now", "5 min", "3 h", "2 d"
fn ago(secs: i64) -> String {
    match secs.max(0) / 60 {
        0 => "now".into(),
        m @ 1..60 => format!("{m} min"),
        m @ 60..1440 => format!("{} h", m / 60),
        m => format!("{} d", m / 1440),
    }
}

impl Shell {
    fn tray_icon(&mut self, i: usize, c: (f32, f32), size: f32) {
        let which = self.whole.tray[i].which.clone();
        let (hot, down) = self.feel(&Id::Tray(which.clone()));
        let s = size * (1.0 + hot * 0.06 - down * 0.12);
        let r = rect(c.0 - s / 2.0, c.1 - s / 2.0, s, s);
        match self.whole.pictures.get(&which) {
            Some(b) => self.g.image(b, r),
            None => self.g.fill(r, s * 0.3, self.theme.higher),
        }
    }
    /// The ones that are always visible, ending at `right`, and the arrow to the others. Says where they begin.
    pub(super) fn draw_tray(&mut self, right: f32) -> f32 {
        let t = self.theme;
        let (shown, others) = (self.whole.icons(true), self.whole.icons(false));
        let mut x = right;
        for i in shown.into_iter().rev() {
            x -= TRAY;
            let r = self.seat(x, TRAY, self.lit(32.0));
            let id = Id::Tray(self.whole.tray[i].which.clone());
            let (hot, _) = self.feel(&id);
            self.g.fill(r, 11.0, t.raised.faint(hot));
            self.tray_icon(i, r.middle(), 16.0);
            self.spot(&id, self.strip(x, TRAY, 0.0, self.bar()));
        }
        if !others.is_empty() {
            x -= TRAY;
            let id = Id::Status(Page::Tray);
            let (hot, down) = self.feel(&id);
            let on = self.anim(&id, 5, (self.open == Some(Panel::Quick) && self.page == Page::Tray) as u8 as f32, false);
            let r = self.seat(x, TRAY, self.lit(32.0));
            self.g.fill(r.inset(down, down), 11.0, t.raised.faint(hot).mix(t.accent, on));
            self.g.icon(i::DOWN, r.middle(), 10.0, t.dim.mix(t.text, hot).mix(t.on_accent, on));
            self.spot(&id, self.strip(x, TRAY, 0.0, self.bar()));
        }
        x
    }
    /// The ones behind the arrow. They come with their names: nobody remembers what 20 little pictures mean.
    pub(super) fn leaf_tray(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let y = self.head(p, "Running in the background", x, y, w);
        let all = self.whole.icons(false);
        let step = w / PER_ROW as f32;
        for (k, i) in all.iter().enumerate() {
            self.part(p, 1 + k / PER_ROW, (0.0, -6.0));
            let r = rect(x + (k % PER_ROW) as f32 * step, y + (k / PER_ROW) as f32 * TILE, step, TILE);
            let id = Id::Tray(self.whole.tray[*i].which.clone());
            let (hot, down) = self.feel(&id);
            self.g.fill(r.centred(48.0 - down * 2.0, 48.0 - down * 2.0), 16.0, t.raised.faint(hot));
            self.tray_icon(*i, r.middle(), 24.0);
            self.spot(&id, r);
        }
        let rows = all.len().div_ceil(PER_ROW).max(1) as f32 * TILE;
        let tip = match if self.by_key { &self.reach } else { &self.hot } {
            Some(Id::Tray(w)) => self.whole.tray.iter().find(|i| i.which == *w).map(|i| i.tip.lines().next().unwrap_or_default().to_string()).unwrap_or_default(),
            _ => String::new(),
        };
        self.part(p, 3, (0.0, -6.0));
        let tip = match &self.whole.deaf {
            Some((name, _)) => format!("Restart {name} to use its icon"),
            None if tip.is_empty() => "Left click opens, right click for the menu".to_string(),
            None => tip,
        };
        self.turning("tip", &tip, true, rect(x, y + rows, w, TIP), 12.5, 500, t.dim, Centre);
        y + rows + TIP
    }

    /// A small cross that only shows when it is needed.
    pub(super) fn cross(&mut self, id: Id, c: (f32, f32), seen: f32) {
        let t = self.theme;
        let (hot, _) = self.feel(&id);
        let a = self.g.alpha;
        self.g.alpha = a * seen.max(hot);
        self.g.fill(rect(c.0 - 13.0, c.1 - 13.0, 26.0, 26.0), 13.0, t.higher);
        self.g.icon(i::CROSS, c, 9.0, t.text);
        self.g.alpha = a;
        self.spot(&id, rect(c.0 - 15.0, c.1 - 15.0, 30.0, 30.0));
    }
    /// What is on a card. `hide`: how much the time makes way for the cross. `more`: how many lie under it, and how much that is said.
    fn toast(&mut self, n: &Toast, r: Rect, lines: u32, hide: f32, more: (usize, f32)) {
        let t = self.theme;
        let pic = rect(r.x + 14.0, r.y + 16.0, 36.0, 36.0);
        // What is our own to show, such as the colour that was picked, is no icon of an app.
        let dress = if n.source.starts_with("suave:") { (Default::default(), Default::default(), 1.0) } else { self.dress() };
        let faced = self.whole.senders.get(&n.source).is_some_and(|k| self.g.dressed(k, pic, dress));
        match faced {
            true => {}
            // Not everybody who has something to say has a face, and what is our own has a sign.
            false if n.source.is_empty() || n.source.starts_with("suave:") => {
                let sign = match n.source.as_str() {
                    crate::planner::RANG => i::TIMER,
                    crate::planner::LISTED => i::LIST,
                    s if s == crate::agenda::ADDED || s.starts_with(crate::agenda::REMIND) => i::CALENDAR,
                    crate::planner::PICKED => i::PICKER,
                    crate::shell::items::RUNNING_LOW => i::LOW_BATTERY,
                    crate::shell::power::CROWDED => i::SCREEN,
                    _ => i::BELL,
                };
                self.g.fill(pic, 11.0, t.raised);
                self.g.icon(sign, pic.middle(), 16.0, t.dim);
            }
            false => self.picture(&n.source, pic),
        }
        let (x, w) = (pic.right() + 14.0, r.right() - 16.0 - pic.right() - 14.0);
        let when = ago(self.now - n.at);
        let short = self.g.width(&when, 12.0, 500);
        let a = self.g.alpha;
        let chip = (more.0 > 0 && more.1 > 0.01).then(|| format!("{} more", more.0));
        let chip_wide = chip.as_ref().map_or(0.0, |c| self.g.width(c, 11.5, 600).ceil() + 16.0);
        let room = (w - short - 10.0 - if chip.is_some() { chip_wide + 8.0 } else { 0.0 }).max(1.0);
        self.g.text(&n.app, rect(x, r.y + 11.0, room, 16.0), 12.0, 500, t.dim, Left);
        if let Some(chip) = chip {
            let at = rect(x + self.g.width(&n.app, 12.0, 500).min(room) + 8.0, r.y + 10.0, chip_wide, 18.0);
            self.g.alpha = a * more.1;
            self.g.fill(at, 9.0, t.higher);
            self.g.text(&chip, at, 11.5, 600, t.text, Centre);
        }
        self.g.alpha = a * (1.0 - hide);
        self.g.text(&when, rect(x, r.y + 11.0, w, 16.0), 12.0, 500, t.dim, Right);
        self.g.alpha = a;
        self.g.text(&n.title, rect(x, r.y + 28.0, w, 18.0), 14.0, 600, t.text, Left);
        // A reminder says when in one line, and has its button beside it.
        let (w, lines) = if self.can_put_off(n) && lines > 1 { (w - 72.0, 1) } else { (w, lines) };
        self.g.lines(&n.body, rect(x, r.y + 47.0, w, 17.0 * lines as f32 + 2.0), 13.0, 500, t.dim);
    }
    /// "Later" on a reminder. It ends where the time above it does.
    fn put_off(&mut self, r: Rect) {
        let t = self.theme;
        let (hot, down) = self.feel(&Id::Later);
        self.g.fill(r.inset(down, down), 13.0, t.raised.mix(t.higher, hot));
        self.g.text("Later", r, 12.5, 600, t.text, Centre);
        self.spot(&Id::Later, r);
    }
    /// How far the card of `id` is pulled to the side, and how much is left to see of it there.
    fn pulled(&self, id: &Id, wide: f32) -> (f32, f32) {
        let x = self.whole.flick.as_ref().filter(|f| f.id == *id).map_or(0.0, |f| f.x.x);
        (x, smooth(1.0 - x.abs() / (wide * 0.8)))
    }
    /// The one that has just come. It hangs where the panel with all of them will be.
    pub(super) fn draw_news(&mut self) {
        let p = self.news_in.x;
        let Some(n) = self.whole.now.as_ref().map(|n| n.0.clone()).or_else(|| self.last_news.clone()).filter(|_| p > 0.01) else { return };
        self.g.clip(self.end_hanging(4.0), 34.0);
        let wide = self.hung(NEWS.0);
        self.grown_end(wide, p);
        self.part(p, 0, (0.0, -6.0));
        let b = self.end_box(wide, NEWS.1);
        let r = rect(b.x + 6.0, b.y + self.pad(-4.0, 4.0), wide - 12.0, NEWS.1);
        let (by, seen) = self.pulled(&Id::News, r.w);
        let r = r.moved(by, 0.0);
        let shown = self.g.alpha;
        self.g.alpha = shown * seen;
        let live = self.news_in.goal > 0.0;
        let (hot, _) = self.feel(&Id::News);
        let (on_cross, _) = self.feel(&Id::Hush);
        let hot = if live { hot.max(on_cross) } else { 0.0 };
        self.toast(&n, r, 2, hot, (0, 0.0));
        if live {
            self.spot(&Id::News, b);
            self.cross(Id::Hush, (r.right() - 18.0, r.y + 19.0), hot);
            if self.can_put_off(&n) {
                self.put_off(rect(r.right() - 76.0, r.bottom() - 30.0, 60.0, 26.0));
            }
        }
        self.g.alpha = shown;
        self.whole();
        self.g.unclip();
    }
    pub(super) fn leaf_news(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let mut y = self.head(p, "Notifications", x, y, w);
        if !self.whole.news.is_empty() {
            let id = Id::Clear;
            let (hot, down) = self.feel(&id);
            let wide = self.g.width("Clear", 13.0, 600) + 28.0;
            let r = rect(x + w - wide, y - HEAD + 2.0, wide, 32.0);
            self.g.fill(r.inset(down, down), 16.0, t.raised.mix(t.higher, hot));
            self.g.text("Clear", r, 13.0, 600, t.text, Centre);
            self.spot(&id, r);
        }
        // Where they come is also where they can be told to wait.
        self.part(p, 1, (0.0, -6.0));
        // Turned on, it says until when, and that can be chosen.
        let quiet = self.prefs.quiet;
        let high = SET * if quiet { 2.0 } else { 1.0 };
        self.g.fill(rect(x, y, w, high), SET / 2.0, t.raised);
        self.g.icon(i::QUIET, (x + 24.0, y + SET / 2.0), 16.0, t.text);
        self.switch_line(crate::settings::Opt::Quiet, "Do not disturb", quiet, x + 40.0, y, w - 48.0);
        if quiet {
            let until = self.prefs.quiet_until;
            let words = if until == 0 { "How long".into() } else { format!("Until {}", crate::base::date::clock(until.rem_euclid(86_400), self.clock24)) };
            self.g.text(&words, rect(x + 40.0, y + SET, 100.0, SET), 13.0, 500, t.dim, Left);
            let way = crate::shell::daylight::quiet_way(until);
            self.segment(crate::settings::Opt::QuietFor, x + w - 2.0, y + SET, &["No end", "1 hour", "Morning"], way);
        }
        y += high + 6.0;
        let all = piles(&self.listed_news(), self.prefs.group_news);
        if all.is_empty() {
            let words = if self.whole.refused { "Windows does not let us see them" } else { "Nothing new" };
            self.g.icon(i::BELL, (x + w / 2.0, y + 28.0), 22.0, t.dim);
            self.g.text(words, rect(x, y + 48.0, w, 24.0), 14.0, 500, t.dim, Centre);
            self.whole.list = Rect::default();
            return y + NOTE;
        }
        let top = y;
        for (k, pile) in all.iter().take(MOST_NEWS).enumerate() {
            self.part(p, 1 + k, (0.0, -6.0));
            let open = self.whole.spread.contains(&pile.key);
            // They glide to their new places as others go or come, on the same spring as a stack spreads, so that none runs into it.
            let id = Id::Stack(pile.key.clone());
            if p < 0.99 {
                self.anims.remove(&(id.clone(), 6));
            }
            let at = top + self.anim(&id, 6, (y - top) / 100.0, false) * 100.0;
            self.pile(pile, rect(x, at, w, CARD), open);
            y += pile_h(pile.notes.len(), open) + GAP;
        }
        self.whole.list = rect(x, top, w, y - top);
        y
    }
    /// The notifications of one app: a card, or a stack of them with two edges to be seen, or all of them spread out below a line with
    /// their name. `r`: where the first one stands.
    fn pile(&mut self, pile: &Pile, r: Rect, open: bool) {
        let t = self.theme;
        let n = pile.notes.len().min(MOST_SPREAD);
        if pile.notes.len() == 1 {
            return self.card(&pile.notes[0], r);
        }
        let key = &pile.key;
        let id = Id::Stack(key.clone());
        let e = self.anim(&id, 5, open as u8 as f32, false);
        let (by, seen) = self.pulled(&id, r.w);
        let shown = self.g.alpha;
        self.g.alpha = shown * seen;
        let r = r.moved(by, 0.0);
        if e > 0.01 {
            let a = self.g.alpha;
            self.g.alpha = a * smooth(e * 1.6 - 0.6);
            let line = rect(r.x, r.y - 6.0 * (1.0 - e), r.w, PILE_HEAD - 4.0);
            let close = (line.right() - 14.0, line.cy());
            let less = rect(close.0 - 14.0 - 6.0 - 84.0, line.y + 1.0, 84.0, line.h - 2.0);
            self.g.text(&pile.notes[0].app, rect(line.x + 8.0, line.y, (less.x - line.x - 16.0).max(1.0), line.h), 13.0, 600, t.dim, Left);
            let less_id = Id::StackLess(key.clone());
            let (hot, down) = self.feel(&less_id);
            self.g.fill(less.inset(down, down), less.h / 2.0, t.raised.mix(t.higher, hot));
            self.g.text("Show less", less, 12.0, 600, t.text, Centre);
            let off = Id::StackOff(key.clone());
            let (hot, down) = self.feel(&off);
            self.g.fill(rect(close.0 - 13.0, close.1 - 13.0, 26.0, 26.0).inset(down, down), 13.0, t.raised.mix(t.higher, hot));
            self.g.icon(i::CROSS, close, 9.0, t.text);
            if open {
                self.spot(&less_id, less);
                self.spot(&off, rect(close.0 - 15.0, close.1 - 15.0, 30.0, 30.0));
            }
            self.g.alpha = a;
        }
        // The first one is on top; each of the others shows only what the one above it leaves.
        let mut above: Option<f32> = None;
        for (i, note) in pile.notes.iter().take(n).enumerate() {
            let tucked = i.min(2) as f32;
            let y = lerp(r.y + tucked * PEEK, r.y + PILE_HEAD + i as f32 * (CARD + GAP), e);
            let inset = lerp(tucked * 12.0, 0.0, e);
            let there = if i < 3 { 1.0 } else { smooth(e * 2.0 - 0.5) };
            if there < 0.01 {
                continue;
            }
            let card = rect(r.x + inset, y, r.w - 2.0 * inset, CARD);
            let cut = above.filter(|a| *a > card.y);
            if let Some(a) = cut {
                self.g.clip(rect(card.x - 2.0, a, card.w + 4.0, (card.bottom() - a).max(0.0)), 0.0);
            }
            // A hair of the body between the two tells where one ends.
            above = Some(card.bottom() + 2.0);
            let a = self.g.alpha;
            self.g.alpha = a * there;
            if open || e > 0.99 {
                self.card(note, card);
            } else {
                // Gathered up, the whole stack is one thing to point at.
                let (hot, down) = if i == 0 { self.feel(&id) } else { (0.0, 0.0) };
                let (on_cross, _) = self.feel(&Id::StackOff(key.clone()));
                let hot = if i == 0 { hot.max(on_cross) } else { 0.0 };
                // The first one under stands out a little more than the one below it, as layers do.
                let under = if i == 1 { 1.0 - e } else { 0.0 };
                let back = t.raised.mix(t.higher, (hot * 0.6 + under * 0.5).min(1.0));
                self.g.fill(card.inset(down * 1.5, down * 1.5), 22.0, back);
                let words = if i == 0 { 1.0 } else { smooth(e * 2.0 - 1.0) };
                if words > 0.01 {
                    let b = self.g.alpha;
                    self.g.alpha = b * words;
                    self.toast(note, card, 1, hot, (if i == 0 { pile.notes.len() - 1 } else { 0 }, 1.0 - e));
                    self.g.alpha = b;
                }
                if i == 0 {
                    self.spot(&id, rect(card.x, card.y, card.w, pile_h(pile.notes.len(), false)));
                    self.cross(Id::StackOff(key.clone()), (card.right() - 18.0, card.y + 19.0), hot);
                }
            }
            self.g.alpha = a;
            if cut.is_some() {
                self.g.unclip();
            }
        }
        self.g.alpha = shown;
    }
    /// One notification of the list.
    fn card(&mut self, n: &Toast, r: Rect) {
        let t = self.theme;
        let id = Id::Note(n.id);
        let (by, seen) = self.pulled(&id, r.w);
        let r = r.moved(by, 0.0);
        let shown = self.g.alpha;
        self.g.alpha = shown * seen;
        let (hot, down) = self.feel(&id);
        let (on_cross, _) = self.feel(&Id::NoteOff(n.id));
        let hot = hot.max(on_cross);
        self.g.fill(r.inset(down * 1.5, down * 1.5), 22.0, t.raised.mix(t.higher, hot * 0.6));
        self.toast(n, r, 1, hot, (0, 0.0));
        self.spot(&id, r);
        self.cross(Id::NoteOff(n.id), (r.right() - 18.0, r.y + 19.0), hot);
        self.g.alpha = shown;
    }

    pub(super) fn draw_switch(&mut self) {
        let p = self.switch_in.x;
        if p < 0.01 {
            if self.whole.stage.is_some() || self.whole.no_stage {
                self.glimpses(&[], Rect::default());
            }
            return;
        }
        let t = self.theme;
        let Some((all, at)) = self.whole.switch.as_ref().map(|s| (s.all.clone(), s.at)).or_else(|| self.last_switch.clone()) else { return };
        let (wide, cell) = self.switch_w(all.len());
        self.g.clip(self.pill_box(), 32.0);
        self.grown_over(self.hung_wide(), wide, p);
        self.part(p, 0, (0.0, -6.0));
        let b = self.over_bar_box(wide, self.switch_h());
        let left = b.cx() - cell * all.len() as f32 / 2.0;
        let mark = self.anims.entry((Id::Switch(usize::MAX), 0)).or_insert_with(|| Spring::unit(at as f32, FOLLOW));
        let changed = mark.goal != at as f32;
        highlight(mark, at as f32);
        let at_x = mark.x;
        if changed {
            self.touch();
        }
        self.g.fill(rect(left + at_x * cell + 4.0, b.y + 16.0, cell - 8.0, cell - 8.0), cell * 0.27, t.held);
        for (k, w) in all.iter().enumerate() {
            let app = self.apps.owner(&w.app, &w.exe);
            // What a click would take.
            let (hot, down) = self.feel(&Id::Switch(k));
            let hot = if self.whole.switch.is_some() { hot * (at_x - k as f32).abs().min(1.0) } else { 0.0 };
            let cell_ = rect(left + k as f32 * cell + 4.0, b.y + 16.0, cell - 8.0, cell - 8.0).inset(down * 1.5, down * 1.5);
            self.g.fill(cell_, cell * 0.27, t.raised.faint(hot));
            let c = (left + (k as f32 + 0.5) * cell, b.y + 12.0 + cell / 2.0);
            let s = cell * 0.61;
            let (a, still) = (self.g.alpha, if w.minimised { 0.5 } else { 1.0 });
            self.g.alpha = a * still;
            self.picture(&app, rect(c.0 - s / 2.0, c.1 - s / 2.0, s, s));
            self.g.alpha = a;
            if self.whole.switch.is_some() {
                let x = left + k as f32 * cell;
                let r = column(self.bar_at, x, cell, b.y);
                self.spot(&Id::Switch(k), r);
            }
        }
        // A window without a name is called by its app.
        let title = all.get(at).map(|w| if self.discreet || w.title.trim().is_empty() { self.name(&self.apps.owner(&w.app, &w.exe)) } else { w.title.clone() }).unwrap_or_default();
        self.g.text(&title, rect(b.cx() - wide / 2.0 + 24.0, b.y + 16.0 + cell, wide - 48.0, 28.0), 14.0, 600, t.text, Centre);
        let mut shots = vec![];
        if let Some((w, h)) = self.glimpse() {
            let r = rect(b.cx() - w.min(wide - 40.0) / 2.0, b.y + SWITCH_H - 2.0, w.min(wide - 40.0), h);
            self.part(p, 3, (0.0, -10.0));
            let whole = self.g.alpha;
            for (k, win) in all.iter().enumerate() {
                // One fades into the next.
                let seen = self.anim(&Id::Switch(k), 7, (k == at) as u8 as f32, true);
                if seen < 0.01 {
                    continue;
                }
                self.g.alpha = whole * seen;
                let app = self.apps.owner(&win.app, &win.exe);
                if self.discreet || win.minimised {
                    // Windows has no picture of one that is put away; a tour has none of any.
                    let plate = fit(r, (1600.0, 900.0));
                    self.g.fill(plate, 9.0, t.raised);
                    self.picture(&app, plate.centred(56.0, 56.0));
                } else {
                    // Until it is there, and where there is none, its icon stands below it.
                    self.picture(&app, r.centred(48.0, 48.0));
                    shots.push((win.id, self.g.screen(r), self.g.alpha));
                }
            }
            self.g.alpha = whole;
            if self.whole.switch.is_some() {
                self.spot(&Id::Switch(at), r);
            }
        }
        let within = self.pill_box();
        self.glimpses(&shots, within);
        self.whole();
        self.g.unclip();
    }
}

/// Where a click takes the program whose place begins at `x`, in a switcher that begins at `y`. Under a bar at the top it goes up to the edge of
/// the screen. At the bottom the icons are at the far end, and the picture lies between them and the bar.
fn column(side: Side, x: f32, wide: f32, y: f32) -> Rect {
    if side == Side::Top {
        rect(x, 0.0, wide, y + SWITCH_H)
    } else {
        rect(x, y, wide, SWITCH_H)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_highlight_keeps_up_with_the_wheel_and_wraps_at_both_ends() {
        let mut mark = Spring::unit(0.0, FOLLOW);
        for at in 1..=8 {
            highlight(&mut mark, at as f32);
            assert!(mark.moving());
            mark.step(WHEEL_STEP);
            assert!((mark.x - at as f32).abs() < 0.1);
        }
        for at in [0.0, 8.0] {
            highlight(&mut mark, at);
            assert_eq!(mark.x, at);
            assert!(!mark.moving());
        }
    }
    #[test]
    fn a_click_on_an_icon_of_the_switcher_hits_it_on_every_side() {
        let (screen, cell) = ((1920.0, 1080.0), 92.0);
        for deep in [SWITCH_H, SWITCH_H + 270.0] {
            for side in [Side::Top, Side::Bottom] {
                let b = side.rect(screen, 720.0, 480.0, 48.0, deep);
                let r = column(side, 720.0, cell, b.y);
                assert!(r.has(720.0 + cell / 2.0, b.y + 12.0 + cell / 2.0), "{side:?} {deep}: {r:?}");
                // Nothing of the picture below them belongs to an icon.
                assert!(!r.has(720.0 + cell / 2.0, b.y + SWITCH_H + 20.0));
            }
            assert!(column(Side::Left, 300.0, cell, 400.0).has(340.0, 450.0));
        }
        assert!(column(Side::Top, 720.0, cell, 48.0).has(740.0, 1.0), "up to the edge");
    }
}
