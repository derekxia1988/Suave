//! What is carried: the place kept for it in the dock, the icon that goes with the hand, the word beside it, and what the empty
//! dock says.
use super::*;
use crate::base::side::Side;
use crate::shell::dock::carry::GAP_ID;

impl Shell {
    /// The dock with nothing in it says what goes there.
    pub(super) fn empty_dock(&mut self, shown: f32) {
        let empty = self.dock_empty();
        if empty < 0.01 {
            return;
        }
        let t = self.theme;
        let icon = self.icon();
        // Only once the box is wide enough for them, and gone before anything grows where they stand.
        self.g.alpha = smooth(shown) * smooth(empty * 3.0 - 2.0);
        let (dock, screen) = (self.dock_at, self.screen());
        let (mid, long, out) = (self.dock_mid(), self.dock_w, self.dock_off() + 13.0 + self.dock_air());
        if dock.upright() {
            // One word below the other, for there is no more room than an icon has.
            let r = dock.rect(screen, mid - 30.0, 60.0, out - 8.0, icon + 16.0);
            for (k, word) in ["Drag", "apps", "here"].into_iter().enumerate() {
                self.g.text(word, rect(r.x, r.y + k as f32 * 20.0, r.w, 20.0), 13.5, 500, t.dim, Centre);
            }
        } else {
            self.g.text("Drag apps here", dock.rect(screen, mid - long / 2.0, long, out, icon), 13.5, 500, t.dim, Centre);
        }
        self.g.alpha = 1.0;
    }
    /// The place kept in the gap for what is carried: a soft plate, and on it what would stand there, once it is known how that
    /// looks. A gap that is closing is only a gap.
    pub(super) fn kept_place(&mut self, id: &str, r: Rect) {
        if id != GAP_ID || r.w < 6.0 {
            return;
        }
        let t = self.theme;
        // While the hand is on an icon nothing is about to land here.
        let meant = self.dock.carry.as_ref().is_some_and(|c| c.onto.is_none());
        let shown = self.g.alpha;
        self.g.alpha = shown * self.anim(&Id::Dock(GAP_ID.into()), 0, meant as u8 as f32, true);
        self.g.fill(r, r.w * 0.28, t.raised);
        let kept = self.dock.carry.as_ref().and_then(|c| c.ids.first()).and_then(|i| self.icons.get(i)).and_then(Option::as_ref);
        if let Some(b) = kept.and_then(|k| self.g.worn(k, self.icon_dress.0)) {
            self.g.alpha *= 0.55;
            self.g.image(&b, r.inset(r.w * 0.1, r.h * 0.1));
        }
        self.g.alpha = shown;
    }
    /// What goes with the hand, over everything else.
    pub(super) fn draw_carried(&mut self) {
        let icon = self.icon();
        let held = self.dock.drag.as_ref().filter(|_| self.pulled_away()).map(|d| (d.app.clone(), d.grab));
        if let (Some((app, grab)), Some(m)) = (held, self.mouse) {
            let s = icon * 1.22;
            let (along, out) = self.dock_at.of(self.screen(), m);
            let (x, y) = self.dock_at.point(self.screen(), along - grab, out);
            self.picture(&app, rect(x - s / 2.0, y - s / 2.0, s, s));
            let unpin = self.anim(&Id::Dock(app), 9, self.dock.out.is_some() as u8 as f32, true);
            self.beside("Unpin", (x, y), s, unpin);
        }
        let inside = self.dock.carry.as_ref().filter(|c| c.inside).and_then(|c| c.ids.first().cloned());
        if let (Some(app), Some((x, y))) = (inside, self.mouse) {
            let s = icon * 1.15;
            self.picture(&app, rect(x - s / 2.0, y - s / 2.0, s, s));
        }
        // What was let go well away and has no place any more goes where it is.
        if let Some(f) = self.dock.flight.as_ref().filter(|f| f.gone && self.dock.flown.x < 1.0) {
            let (app, from, t) = (f.app.clone(), f.from, smooth(self.dock.flown.x));
            let s = icon * 1.22 * (1.0 - 0.4 * t);
            self.g.alpha = 1.0 - t;
            self.picture(&app, rect(from.0 - s / 2.0, from.1 - s / 2.0, s, s));
            self.g.alpha = 1.0;
        }
    }
    /// A small word to the right of what is in the hand, or to its left at the edge of the screen. `seen`: how far it has come.
    fn beside(&mut self, word: &str, at: (f32, f32), size: f32, seen: f32) {
        if seen < 0.01 {
            return;
        }
        let t = self.theme;
        let w = self.g.width(word, 13.0, 600) + 26.0;
        let right = at.0 + size / 2.0 + 8.0;
        let x = if right + w < self.g.w - 8.0 { right - (1.0 - seen) * 5.0 } else { at.0 - size / 2.0 - 8.0 - w + (1.0 - seen) * 5.0 };
        let r = rect(x, (at.1 - 15.5).clamp(self.thick(Side::Top) + 4.0, self.g.h - self.thick(Side::Bottom) - 39.0), w, 31.0);
        self.g.alpha = smooth(seen);
        self.g.fill(r, 13.0, t.lid);
        self.g.text(word, r, 13.0, 600, t.text, Centre);
        self.g.alpha = 1.0;
    }
}
