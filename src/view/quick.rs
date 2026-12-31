//! Quick settings: one page with everything at a glance, and a page for each thing that has more to it.
use super::*;
use crate::settings::Opt;
use crate::shell::quick::*;
use crate::shell::reach::{in_line, Stop};

/// How round a tile is, and how large one of the tools.
const TILE_ROUND: f32 = 22.0;

/// Where the pages lie beside each other; the way they slide follows from that. Those of the settings come last, in their order.
fn rank(p: Page) -> i32 {
    let at = [Page::Main, Page::Weather, Page::Load, Page::Power, Page::Tray, Page::Net, Page::Blue, Page::Sound, Page::News].iter().position(|q| *q == p);
    at.or_else(|| p.setting().map(|n| 9 + n)).unwrap_or(0) as i32
}
const FROM: (f32, f32) = (0.0, -6.0);

impl Shell {
    pub(super) fn draw_quick(&mut self) {
        let p = self.quick_in.x;
        if p < 0.01 {
            return;
        }
        let at = self.page_at(self.page);
        // A longer page is uncovered from the top; its end comes out of the dark instead of from behind a knife. With the bar
        // elsewhere, only what is left to scroll does, at the end of the panel.
        let left = self.page_h(self.page) - self.quick_h() - self.page_up.x;
        let to_go = if self.bar_at == Side::Top { (self.quick_d.goal - self.quick_d.x).abs().max(left) } else { left };
        let soft = (to_go * 1.5).clamp(0.0, 40.0);
        let mut shown = self.end_hanging(4.0);
        if self.bar_at != Side::Top && self.page_h(self.page) > self.quick_h() {
            let end = self.end_box(self.hung(self.page.wide()), self.quick_h()).bottom();
            shown.h = shown.h.min(end - shown.y).max(0.0);
        }
        self.g.clip_soft(shown, 34.0, soft);
        // By the narrowest there is: what is wider is uncovered as the panel widens, and is not made small first.
        self.grown_end(self.hung(QUICK_W), p);
        let spots = self.spots.len();
        let y = at.y + self.pad(TOP, END);
        let t = self.page_in.x;
        let way = (rank(self.page) - rank(self.page_was)).signum() as f32;
        // From one page of the settings to another the list stays, and only what is beside it changes.
        let beside = self.page.setting().is_some() && self.page_was.setting().is_some() && t < 1.0;
        if beside {
            self.page_list(p, at.x + 18.0, y);
        }
        if t < 1.0 {
            self.veil = (smooth(1.0 - t * 2.2), if beside { 0.0 } else { -34.0 * way * t });
            if self.veil.0 > 0.01 {
                let (kept, pulled) = (self.spots.len(), self.tracks.len());
                if beside {
                    self.setting(self.page_was, p, at.x + 18.0, y - 14.0 * way * t, self.page_up_was);
                } else {
                    self.leaf(self.page_was, p, self.page_up_was);
                }
                self.spots.truncate(kept);
                self.tracks.truncate(pulled);
            }
        }
        let up = self.page_up.x + self.stretch.x;
        if beside {
            self.veil = (smooth(t * 1.5 - 0.5), 0.0);
            self.setting(self.page, p, at.x + 18.0, y + 14.0 * way * (1.0 - t), up);
        } else {
            self.veil = (smooth(t * 1.5 - 0.5), 34.0 * way * (1.0 - t));
            self.leaf(self.page, p, up);
        }
        self.veil = (1.0, 0.0);
        if self.open == Some(Panel::Quick) {
            // Before anything is cut off, for the keys go on from there.
            let settings = self.page.setting().is_some();
            let whole = |id: &Id, r: Rect| self.rolled.iter().find(|s| settings && s.0 == *id).map_or(r, |s| s.1);
            let rolls = |id: &Id| !settings || self.rolled.iter().any(|s| s.0 == *id);
            let stops = self.spots[spots..].iter().map(|(id, r)| Stop { id: id.clone(), at: whole(id, *r), rolls: rolls(id) });
            let stops = in_line(stops);
            self.stops_are(stops);
            self.ring_now(p, up);
        }
        self.whole();
        self.g.unclip();
        if self.open != Some(Panel::Quick) {
            self.spots.truncate(spots);
        }
        // What has been scrolled out of sight takes no clicks.
        let seen = self.strip(self.bar_at.length(self.screen()) - self.side.x - self.quick_w.x, self.quick_w.x, self.bar(), self.quick_d.x);
        for s in self.spots.iter_mut().skip(spots) {
            let (top, end) = (s.1.y.max(seen.y), s.1.bottom().min(seen.bottom()));
            (s.1.y, s.1.h) = (top, (end - top).max(0.0));
        }
    }
    /// Where the keys are.
    fn ring_now(&mut self, p: f32, up: f32) {
        let on = self.reach.as_ref().filter(|_| self.reaches() && p > 0.9).and_then(|r| self.stops.iter().find(|s| s.id == *r)).cloned();
        let shown = self.anim(&Id::Reach, 0, on.is_some() as u8 as f32, true);
        let Some(s) = on else { return };
        // Kept as a place on the page, so that it goes along when that is scrolled.
        let up = if s.rolls { up } else { 0.0 };
        let r = s.at.inset(1.0, 1.0);
        let new = shown < 0.02;
        let [x, y, w, h] = [(1, r.x), (2, r.y + up), (3, r.w), (4, r.h)].map(|(n, v)| {
            if new {
                // It does not come flying from where it was the last time.
                self.anims.remove(&(Id::Reach, n));
            }
            self.anim(&Id::Reach, n, v / 1000.0, true) * 1000.0
        });
        let cut = s.rolls && self.page.setting().is_some() && up > 0.5;
        if cut {
            let (top, end) = self.sight();
            self.g.clip(rect(x - 8.0, top, w + 16.0, end - top), 0.0);
        }
        self.whole();
        let ink = self.theme.text;
        // A dark line below it, or a light one: it is seen on whatever has the same colour as well.
        let at = rect(x, y - up, w, h);
        self.g.ring(at, (h / 2.0).min(23.0), 5.0, self.theme.body.faint(shown));
        self.g.ring(at, (h / 2.0).min(23.0), 2.0, ink.faint(shown));
        if cut {
            self.g.unclip();
        }
    }
    /// Where a page comes to stand.
    fn page_at(&self, page: Page) -> Rect {
        self.end_box(self.hung(page.wide()), self.page_h(page).min(self.page_most()))
    }
    /// `up`: how far the page is scrolled.
    fn leaf(&mut self, page: Page, p: f32, up: f32) {
        let at = self.page_at(page);
        let (x, w) = (at.x + 18.0, self.hung(page.wide()) - 36.0);
        let top = at.y + self.pad(TOP, END);
        let y = top - up;
        let end = match page {
            Page::Main => self.leaf_main(p, x, y, w),
            Page::Net => self.leaf_net(p, x, y, w),
            Page::Blue => self.leaf_blue(p, x, y, w),
            Page::Sound => self.leaf_sound(p, x, y, w),
            Page::Tray => self.leaf_tray(p, x, y, w),
            Page::Load => self.leaf_load(p, x, y, w),
            Page::Weather => self.leaf_weather(p, x, y, w),
            Page::Power => self.leaf_power(p, x, y, w),
            Page::News => self.leaf_news(p, x, y, w),
            // The list of the settings does not scroll with them.
            _ => self.leaf_settings(page, p, x, top, up) - up,
        };
        // The line for the warmth takes its room at once and comes into it a little later.
        let end = if page == Page::Main { end + (self.current.warming.goal - self.warming()) * (SLIDE + 8.0) } else { end };
        debug_assert!((end - y + TOP + END - self.page_h(page)).abs() < 0.5, "{page:?} is {} deep, not {}", end - y + TOP + END, self.page_h(page));
        self.leaf_end = (page, end - y + TOP + END);
    }

    // ---------------------------------------------------------------- the pieces

    /// The name of a page and the way back. Says where the page goes on.
    pub(super) fn head(&mut self, p: f32, title: &str, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        self.part(p, 0, FROM);
        self.round_button(Id::Back, rect(x, y, 36.0, 36.0), i::LEFT, 12.0, false, true);
        self.g.text(title, rect(x + 48.0, y, w - 48.0, 36.0), 17.0, 700, t.text, Left);
        y + HEAD
    }
    pub(super) fn group(&mut self, name: &str, note: &str, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let r = rect(x + 4.0, y + 12.0, w - 8.0, NAME - 16.0);
        self.g.text(name, r, 13.0, 600, t.dim, Left);
        self.g.text(note, Rect { x: r.x + 110.0, w: r.w - 110.0, ..r }, 13.0, 500, t.dim, Right);
        y + NAME
    }
    /// One thing of a list. `on`: the one that is in use.
    pub(super) fn item(&mut self, id: Option<Id>, r: Rect, glyph: char, words: (&str, &str), on: bool) {
        let t = self.theme;
        let r = rect(r.x, r.y, r.w, LINE - 4.0);
        let (hot, down) = id.as_ref().map_or((0.0, 0.0), |i| self.feel(i));
        let o = match &id {
            Some(i) => self.anim(i, 2, on as u8 as f32, false),
            None => on as u8 as f32,
        };
        self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(24.0, 16.0, o.max(down)), t.raised.mix(t.higher, hot).mix(t.held, o));
        let ink = t.text.mix(t.on_held, o);
        self.g.icon(glyph, (r.x + 26.0, r.cy()), 18.0, ink);
        let w = r.w - 52.0 - 44.0;
        if words.1.is_empty() {
            self.g.text(words.0, rect(r.x + 50.0, r.y, w, r.h), 14.0, 600, ink, Left);
        } else {
            self.g.text(words.0, rect(r.x + 50.0, r.y + 7.0, w, 18.0), 14.0, 600, ink, Left);
            self.g.text(words.1, rect(r.x + 50.0, r.y + 25.0, w, 16.0), 12.0, 500, t.dim.mix(t.on_held, o), Left);
        }
        let a = self.g.alpha;
        self.g.alpha = a * o;
        self.g.icon(i::CHECK, (r.right() - 24.0, r.cy()), 14.0, ink);
        self.g.alpha = a;
        if let Some(id) = id {
            self.spot(&id, r);
        }
    }
    pub(super) fn foot(&mut self, p: f32, n: usize, words: &str, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        self.part(p, n, FROM);
        let r = rect(x, y + 12.0, w, FOOT - 12.0);
        let (hot, down) = self.feel(&Id::More);
        self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(22.0, 14.0, down), t.raised.mix(t.higher, hot));
        self.g.text(words, r, 13.5, 600, t.text, Centre);
        self.spot(&Id::More, r);
        y + FOOT
    }
    fn slider(&mut self, id: Id, r: Rect, v: f32, glyph: char) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let slab = r.inset(0.0, 2.0 + down);
        let half = slab.h / 2.0;
        // The end of what is filled is round as well, so even at nothing there is room for the picture in it.
        let (a, b) = (r.x + half, r.right() - half);
        let x = lerp(a, b, v.clamp(0.0, 1.0));
        self.g.fill(slab, half, t.raised.mix(t.higher, hot * 0.5));
        self.g.fill(rect(slab.x, slab.y, x + half - slab.x, slab.h), half, t.accent);
        self.g.icon(glyph, (r.x + 24.0, r.cy()), 18.0, t.on_accent);
        // Where the number stands, the filled part may be below it.
        let over = ((x + half - (r.right() - 48.0)) / 32.0).clamp(0.0, 1.0);
        self.g.text(&format!("{}", (v * 100.0).round()), rect(r.right() - 66.0, r.y, 48.0, r.h), 13.5, 600, t.dim.mix(t.on_accent, over), Right);
        self.spot(&id, r.inset(0.0, -4.0));
        self.tracks.push((id, a, b));
    }
    /// A small slider between `a` and `b`.
    pub(super) fn thin(&mut self, id: Id, a: f32, b: f32, y: f32, v: f32) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let x = lerp(a + 2.0, b - 2.0, v.clamp(0.0, 1.0));
        self.g.fill(rect(a, y - 3.0, (x - 5.0 - a).max(0.0), 6.0), 3.0, t.accent);
        self.g.fill(rect(x + 5.0, y - 3.0, (b - x - 5.0).max(0.0), 6.0), 3.0, t.higher);
        let tall = 14.0 + hot * 2.0 + down * 2.0;
        self.g.fill(rect(x - 2.0, y - tall / 2.0, 4.0, tall), 2.0, t.accent);
        self.spot(&id, rect(a - 6.0, y - 12.0, b - a + 12.0, 24.0));
        self.tracks.push((id, a + 2.0, b - 2.0));
    }
    /// Some words of which one counts. The light glides to it.
    pub(super) fn segment(&mut self, what: Opt, right: f32, y: f32, words: &[&str], on: usize) {
        let t = self.theme;
        let wide: Vec<f32> = words.iter().map(|w| self.g.width(w, 13.0, 600).ceil() + 24.0).collect();
        let all: f32 = wide.iter().sum();
        let r = rect(right - all - 6.0, y + (SET - 34.0) / 2.0, all + 6.0, 34.0);
        self.g.fill(r, 17.0, t.raised);
        let start = |n: usize| r.x + 3.0 + wide[..n].iter().sum::<f32>();
        let id = Id::Set(what, usize::MAX);
        let key = |s: &mut Self, part: u8, goal: f32| s.anim(&id, part, goal / 400.0, false) * 400.0;
        let (off, w) = (key(self, 0, start(on) - r.x), key(self, 1, wide[on]));
        let lit = rect(r.x + off, r.y + 3.0, w, 28.0);
        self.g.fill(lit, 14.0, t.accent);
        for (n, word) in words.iter().enumerate() {
            let b = rect(start(n), r.y, wide[n], r.h);
            let id = Id::Set(what, n);
            let (hot, _) = self.feel(&id);
            let near = (1.0 - (b.cx() - lit.cx()).abs() / b.w).clamp(0.0, 1.0);
            self.g.text(word, b, 13.0, 600, t.dim.mix(t.text, hot).mix(t.on_accent, near), Centre);
            self.spot(&id, b.inset(0.0, -5.0));
        }
    }
    pub(super) fn toggle(&mut self, what: Opt, right: f32, y: f32, on: bool) {
        let t = self.theme;
        let id = Id::Set(what, 0);
        let (hot, down) = self.feel(&id);
        let o = self.anim(&id, 2, on as u8 as f32, false);
        let r = rect(right - 50.0, y + (SET - 30.0) / 2.0, 50.0, 30.0);
        self.g.fill(r, 15.0, t.higher.mix(t.held, hot * 0.6).mix(t.accent, o));
        // The knob is a drop: it grows when it is on, and stretches while it is held.
        let s = lerp(14.0, 22.0, o);
        let wide = s + down * 5.0;
        let c = lerp(r.x + 15.0, r.right() - 15.0, o) + down * lerp(2.5, -2.5, o);
        self.g.fill(rect(c - wide / 2.0, r.cy() - s / 2.0, wide, s), s / 2.0, t.dim.mix(t.on_accent, o));
    }

    // ---------------------------------------------------------------- the pages

    /// A picture that switches, and words that lead to more.
    fn tile(&mut self, id: Id, more: Page, r: Rect, on: bool, glyph: char, words: (&str, &str)) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let (warm, held) = self.feel(&Id::Go(more));
        let o = self.anim(&id, 2, on as u8 as f32, false);
        let squeeze = down.max(held);
        self.g.fill(r.inset(squeeze * 1.5, squeeze * 1.5), lerp(TILE_ROUND, 15.0, squeeze), t.raised.mix(t.higher, warm.max(hot) * 0.7).mix(t.accent, o));
        let ink = t.text.mix(t.on_accent, o);
        // The picture alone turns it on and off.
        self.g.fill(rect(r.x + 10.0, r.cy() - 20.0, 40.0, 40.0), 20.0, ink.faint(0.12 * hot.max(0.0)));
        self.tile_words(r, glyph, words, o, 32.0);
        self.g.icon(i::RIGHT, (r.right() - 18.0 + warm * 2.0, r.cy()), 11.0, t.dim.mix(t.on_accent, o));
        self.spot(&Id::Go(more), r);
        self.spot(&id, rect(r.x, r.y, 54.0, r.h));
    }
    fn small_tile(&mut self, id: Id, r: Rect, on: bool, glyph: char) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let o = self.anim(&id, 2, on as u8 as f32, false);
        self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(lerp(r.h / 2.0, 18.0, o), 13.0, down), t.raised.mix(t.higher, hot).mix(t.accent, o));
        self.g.icon(glyph, r.middle(), 19.0, t.text.mix(t.on_accent, o));
        self.spot(&id, r);
    }
    /// How far the line for the warmth of the night light has come out.
    fn warming(&self) -> f32 {
        Some(self.current.warming.x.clamp(0.0, 1.0)).filter(|x| *x > 0.01).unwrap_or(0.0)
    }
    /// Something that is on or off: as large as a tile that leads somewhere, and all of it is the switch.
    fn switch_tile(&mut self, id: Id, r: Rect, on: bool, glyph: char, words: (&str, &str)) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let o = self.anim(&id, 2, on as u8 as f32, false);
        self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(TILE_ROUND, 15.0, down), t.raised.mix(t.higher, hot * 0.7).mix(t.accent, o));
        self.tile_words(r, glyph, words, o, 22.0);
        self.spot(&id, r);
    }
    /// The picture, the name and how it is, in the same place on every tile. `end`: what is kept free on the right.
    fn tile_words(&mut self, r: Rect, glyph: char, words: (&str, &str), on: f32, end: f32) {
        let t = self.theme;
        let ink = t.text.mix(t.on_accent, on);
        self.g.icon(glyph, (r.x + 30.0, r.cy()), 19.0, ink);
        let w = r.w - 56.0 - end;
        self.g.text(words.0, rect(r.x + 56.0, r.y + 12.0, w, 18.0), 14.0, 600, ink, Left);
        self.g.text(words.1, rect(r.x + 56.0, r.y + 31.0, w, 16.0), 12.0, 500, t.dim.mix(t.on_accent, on), Left);
    }
    /// The ways to more, small and in one row: the tools on the left, and what ends the work on the right. The name of the one under the
    /// pointer or the keyboard stands above it.
    fn tools(&mut self, x: f32, y: f32, w: f32) {
        let t = self.theme;
        let left = [
            (Id::Go(Page::Look), i::GEAR, "Settings"),
            (Id::Go(Page::Load), i::MONITOR, "Resources"),
            (Id::Go(Page::Power), i::SPEED, "Power modes"),
            (Id::Pick, i::PICKER, "Pick a colour"),
            (Id::Sheet, i::KEYBOARD, "Shortcuts"),
        ];
        // The last one opens the session screen, where the rest of the ways to stop are.
        let right = [(Id::Lock, i::LOCK, "Lock"), (Id::Power, i::POWER, "Sleep, restart, shut down")];
        let step = TOOL + 6.0;
        let from = x + w + 6.0 - right.len() as f32 * step;
        let places: Vec<f32> = (0..left.len()).map(|k| x + k as f32 * step).chain((0..right.len()).map(|k| from + k as f32 * step)).collect();
        let mut named = None;
        for ((id, glyph, name), at) in left.into_iter().chain(right).zip(places) {
            let r = rect(at, y, TOOL, TOOL);
            let (hot, down) = self.feel(&id);
            self.g.fill(r.inset(down * 1.5, down * 1.5), TOOL / 2.0, t.raised.mix(t.higher, hot));
            self.g.icon(glyph, r.middle(), 16.0, t.text);
            self.spot(&id, r);
            if hot > named.map_or(0.02, |n: (f32, f32, &str)| n.0) {
                named = Some((hot, r.cx(), name));
            }
        }
        self.news_dot((x + TOOL / 2.0 + 9.0, y + TOOL / 2.0 - 9.0));
        if let Some((hot, cx, name)) = named {
            let wide = self.g.width(name, 12.5, 600).ceil() + 24.0;
            let b = rect((cx - wide / 2.0).clamp(x, x + w - wide).round(), y - 34.0 + (1.0 - hot) * 4.0, wide, 28.0);
            let was = self.g.alpha;
            self.g.alpha = was * hot;
            self.g.fill(b, 14.0, t.held);
            self.g.text(name, b, 12.5, 600, t.on_held, Centre);
            self.g.alpha = was;
        }
    }
    /// A picture and a word below it, both within the tile.
    pub(super) fn word_tile(&mut self, id: Id, r: Rect, on: bool, glyph: char, word: &str) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let o = self.anim(&id, 2, on as u8 as f32, false);
        self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(lerp(20.0, 16.0, o), 12.0, down), t.raised.mix(t.higher, hot).mix(t.accent, o));
        self.g.icon(glyph, (r.cx(), r.cy() - 9.0), 18.0, t.text.mix(t.on_accent, o));
        self.g.text(word, rect(r.x + 6.0, r.cy() + 4.0, r.w - 12.0, 14.0), 12.0, 600, t.text.mix(t.on_accent, o), Centre);
        self.spot(&id, r);
    }
    fn leaf_main(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let t = self.theme;
        self.part(p, 0, FROM);
        let c = rect(x, y, w, 60.0).split(2, 8.0);
        let n = self.net.clone();
        let (name, glyph) = if n.wifi.is_none() { ("Network", if n.online { i::CABLE } else { i::OFFLINE }) } else { ("Wi-Fi", i::WIFI[3]) };
        let sub = match () {
            _ if n.wifi == Some(false) => "Off",
            _ if !n.online => "Not connected",
            _ if self.discreet => "Connected",
            _ => n.name.as_str(),
        };
        self.tile(Id::Wifi, Page::Net, c[0], n.wifi == Some(true) || n.wifi.is_none() && n.online, glyph, (name, sub));
        let device = n.gadgets.iter().find(|d| d.connected).map(|d| d.name.as_str());
        let sub = match n.bluetooth {
            None => "Not available",
            Some(false) => "Off",
            Some(true) => device.filter(|_| !self.discreet).unwrap_or("On"),
        };
        self.tile(Id::Bluetooth, Page::Blue, c[1], n.bluetooth == Some(true), i::BLUETOOTH, ("Bluetooth", sub));
        y += 68.0;

        let word = |on: bool| if on { "On" } else { "Off" };
        let night = self.current.night.is_some_and(|n| n.on);
        let [evening, morning] = crate::shell::daylight::night_times(&self.prefs, crate::os::now(), crate::os::ahead());
        let clock24 = self.clock24;
        let hour = |s: i64| crate::base::date::clock(s, clock24);
        let nightly = if !self.prefs.evening {
            word(night).into()
        } else if night {
            format!("Until {}", hour(morning))
        } else {
            format!("From {}", hour(evening))
        };
        self.part(p, 1, FROM);
        let c = rect(x, y, w, 60.0).split(2, 8.0);
        self.switch_tile(Id::Dark, c[0], self.dark, i::MOON, ("Dark", word(self.dark)));
        self.switch_tile(Id::Night, c[1], night, i::NIGHT, ("Night light", &nightly));
        y += 68.0;
        let c = rect(x, y, w, 60.0).split(2, 8.0);
        let quiet = match self.prefs.quiet_until {
            until if self.prefs.quiet && until != 0 => format!("Until {}", hour(until.rem_euclid(86_400))),
            _ => word(self.prefs.quiet).into(),
        };
        self.switch_tile(Id::Set(Opt::Quiet, 0), c[0], self.prefs.quiet, i::QUIET, ("Do not disturb", &quiet));
        self.switch_tile(Id::Awake, c[1], self.awake, i::AWAKE, ("Keep awake", word(self.awake)));
        y += 72.0;

        self.part(p, 2, FROM);
        self.slider(Id::Volume, rect(x, y, w - 54.0, SLIDE), self.shown_volume.x, self.speaker());
        self.round_button(Id::Go(Page::Sound), rect(x + w - 46.0, y + 2.0, 46.0, SLIDE - 4.0), i::RIGHT, 12.0, false, true);
        y += SLIDE;
        if self.light.is_some() {
            y += 8.0;
            self.part(p, 3, FROM);
            self.slider(Id::Light, rect(x, y, w, SLIDE), self.shown_light.x, i::SUN);
            y += SLIDE;
        }
        let out = self.warming();
        if out > 0.0 {
            self.part(p, 3, FROM);
            let was = self.g.alpha;
            self.g.alpha = was * smooth(out * 1.6 - 0.6);
            let v = self.anim(&Id::Warmth, 3, self.current.night.map_or(0.0, |n| n.warmth), true);
            let (spots, tracks) = (self.spots.len(), self.tracks.len());
            self.slider(Id::Warmth, rect(x, y + 8.0 * out, w, SLIDE), v, i::NIGHT);
            // On its way it lies over its neighbours, and takes no clicks that are meant for them.
            if out < 0.95 {
                self.spots.truncate(spots);
                self.tracks.truncate(tracks);
            }
            self.g.alpha = was;
            y += (SLIDE + 8.0) * out;
        }
        if self.items.battery.is_some() {
            self.part(p, 3, FROM);
            self.power_line(x, y, w);
            y += POWER;
        }
        if !self.papers.is_empty() {
            y += 12.0;
            self.part(p, 4, FROM);
            let n = self.papers.len();
            let grow: Vec<f32> = (0..n).map(|k| 1.0 + self.paper_on(k) * 0.45 + self.feel(&Id::Paper(k)).0 * 0.18).collect();
            let unit = (w - 8.0 * (n - 1) as f32) / grow.iter().sum::<f32>();
            let mut at = x;
            for (k, g) in grow.iter().enumerate() {
                let r = rect(at, y, unit * g, 68.0);
                let on = self.paper_on(k);
                if let Some(b) = self.g.kept(&self.papers[k].1) {
                    self.g.cover(b, r.inset(on * 5.0, on * 5.0), lerp(24.0, 13.0, on));
                }
                if on > 0.01 {
                    self.g.ring(r.inset(1.25, 1.25), 17.0, 2.5, t.accent.faint(on));
                }
                self.spot(&Id::Paper(k), r);
                at += r.w + 8.0;
            }
            y += 68.0;
        }
        y += 12.0;

        self.part(p, 5, FROM);
        self.tools(x, y, w);
        y + TOOL
    }
    fn paper_on(&mut self, k: usize) -> f32 {
        let on = self.papers[k].0.eq_ignore_ascii_case(&self.paper);
        self.anim(&Id::Paper(k), 2, on as u8 as f32, false)
    }

    fn leaf_net(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let n = self.net.clone();
        let mut y = self.head(p, if n.wifi.is_none() { "Network" } else { "Wi-Fi" }, x, y, w);
        self.part(p, 1, FROM);
        if n.networks.is_empty() {
            let words = match () {
                _ if n.wifi == Some(false) => ("Wi-Fi is off", ""),
                _ if n.blocked => ("Windows hides the networks", "It wants the location permission first"),
                _ if n.online => (if self.discreet { "Connected" } else { n.name.as_str() }, if n.wireless { "Wireless" } else { "By cable" }),
                _ => ("Not connected", ""),
            };
            self.item(None, rect(x, y, w, LINE), if n.wifi.is_none() { i::CABLE } else { i::WIFI[3] }, words, n.online);
            y += LINE;
        }
        for (k, net) in n.networks.iter().take(MOST_NETS).enumerate() {
            self.part(p, 1 + k, FROM);
            let bars = i::WIFI[((net.signal * 4.0) as usize).min(3)];
            let sub = match () {
                _ if net.connected => "Connected",
                _ if n.failed.as_ref() == Some(&net.name) => "That did not work",
                _ if net.known => "Known",
                _ if net.secure => "Needs a password",
                _ => "Open to everybody",
            };
            self.item(Some(Id::Join(k)), rect(x, y, w, LINE), bars, (if self.discreet { "A network" } else { &net.name }, sub), net.connected);
            y += LINE;
        }
        self.foot(p, 4, "Network settings", x, y, w)
    }
    fn leaf_blue(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let n = self.net.clone();
        let mut y = self.head(p, "Bluetooth", x, y, w);
        self.part(p, 1, FROM);
        if n.gadgets.is_empty() {
            let words = match n.bluetooth {
                None => ("This computer has no Bluetooth", ""),
                Some(false) => ("Bluetooth is off", ""),
                Some(true) => ("No devices yet", "Pair one in the Windows settings"),
            };
            self.item(None, rect(x, y, w, LINE), i::BLUETOOTH, words, false);
            y += LINE;
        }
        for (k, d) in n.gadgets.iter().take(MOST_NETS).enumerate() {
            self.part(p, 1 + k, FROM);
            let sub = match (d.connected, d.battery) {
                (true, Some(b)) => format!("Connected, {b} % left"),
                (true, None) => "Connected".into(),
                _ => "Not connected".into(),
            };
            self.item(None, rect(x, y, w, LINE), i::BLUETOOTH, (if self.discreet { "A device" } else { &d.name }, &sub), d.connected);
            y += LINE;
        }
        self.foot(p, 4, "Bluetooth settings", x, y, w)
    }
    fn leaf_sound(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let mut y = self.head(p, "Sound", x, y, w);
        let s = self.sound.out.clone();
        self.part(p, 1, FROM);
        if s.devices.is_empty() {
            self.item(None, rect(x, y, w, LINE), i::MUTE, ("Nothing to play sound on", ""), false);
            y += LINE;
        }
        for (k, d) in s.devices.iter().enumerate() {
            self.part(p, 1 + k, FROM);
            // "Speakers (Realtek Audio)": what it is, and what it belongs to.
            self.item(Some(Id::Output(k)), rect(x, y, w, LINE), if d.headphones { i::HEADPHONES } else { i::SPEAKERS }, (&d.name, &d.of), d.id == s.device);
            y += LINE;
        }
        y += 6.0;
        self.part(p, 2, FROM);
        self.slider(Id::Volume, rect(x, y, w - 54.0, SLIDE), self.shown_volume.x, self.speaker());
        self.small_tile(Id::Mute, rect(x + w - 46.0, y + 2.0, 46.0, SLIDE - 4.0), s.muted, i::MUTE);
        y += SLIDE;
        if !self.sound.mic.device.is_empty() {
            self.part(p, 3, FROM);
            let name = self.sound.mic.devices.iter().find(|d| d.id == self.sound.mic.device).map(|d| d.of.clone()).unwrap_or_default();
            y = self.group("Microphone", &name, x, y, w);
            let v = self.anim(&Id::Mic, 3, if self.sound.mic.muted { 0.0 } else { self.sound.mic.volume }, false);
            self.slider(Id::Mic, rect(x, y, w - 54.0, SLIDE), v, if self.sound.mic.muted { i::NO_MIC } else { i::MIC });
            self.small_tile(Id::MicMute, rect(x + w - 46.0, y + 2.0, 46.0, SLIDE - 4.0), self.sound.mic.muted, i::NO_MIC);
            y += SLIDE;
        }
        self.part(p, 4, FROM);
        y = self.group("Apps", "", x, y, w);
        let apps = self.heard().to_vec();
        if apps.is_empty() {
            self.item(None, rect(x, y, w, LINE), i::APP, ("No app is making a sound", ""), false);
            y += LINE;
        }
        for (k, a) in apps.iter().enumerate() {
            self.part(p, 4 + k, FROM);
            let was = self.g.alpha;
            self.g.alpha = was * lerp(1.0, 0.45, self.anim(&Id::AppMute(k), 2, a.muted as u8 as f32, false));
            self.picture(&a.exe, rect(x + 6.0, y + 7.0, 34.0, 34.0));
            let name = if a.exe.is_empty() { "Another program".into() } else { self.name(&a.exe) };
            self.g.text(&name, rect(x + 52.0, y + 5.0, w - 160.0, 18.0), 13.5, 600, t.text, Left);
            self.g.text(&format!("{}", (a.volume * 100.0).round()), rect(x + w - 106.0, y + 5.0, 54.0, 18.0), 12.5, 500, t.dim, Right);
            let v = self.anim(&Id::App(k), 3, a.volume, true);
            self.thin(Id::App(k), x + 52.0, x + w - 52.0, y + 33.0, v);
            self.g.alpha = was;
            self.small_tile(Id::AppMute(k), rect(x + w - 40.0, y + 4.0, 40.0, 40.0), a.muted, i::MUTE);
            y += LINE;
        }
        self.foot(p, 5, "Sound settings", x, y, w)
    }
    /// A small mark on the way to the About page while a newer version is known.
    pub(super) fn news_dot(&mut self, at: (f32, f32)) {
        if self.newer.step.release().is_some() {
            self.g.fill(rect(at.0 - 4.0, at.1 - 4.0, 8.0, 8.0), 4.0, self.theme.accent);
        }
    }
}
