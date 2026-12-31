//! What the shell lays over the overview: names under the desktops, the marks of what would be chosen, crosses, the button for one
//! more, and the title of the window that is pointed at. The miniatures themselves are live pictures below; where there is none, in
//! a tour and for a window Windows has no picture of, a plain box stands for it.
use super::*;
use crate::shell::overview::layout::{self, Onto, Win, Zone, LABEL};
use crate::shell::overview::{Overview, ROUND};
use crate::theme::Theme;

impl Shell {
    pub(super) fn draw_overview(&mut self) {
        // Out of the shell while it is drawn, so that both can be used at once.
        let Some(o) = self.over.take() else { return };
        if o.ready {
            self.overview_under(&o);
            self.overview_over(&o);
            self.g.alpha = 1.0;
        }
        self.over = Some(o);
    }

    /// What lies where the live pictures would be.
    fn overview_under(&mut self, o: &Overview) {
        let (w, h) = (self.g.w, self.g.h);
        let t = self.over_theme();
        let q = o.openness(w);
        let cells = o.cells(w);
        let flying = o.flying();
        if !o.live() {
            self.g.alpha = o.alpha;
            // Only the opening: the frame is drawn already.
            // Where nothing frames the screen it is all covered, or with square corners at the bar.
            let floats = self.style.bar.floats();
            let [above, right, below, left] = crate::base::side::Side::ALL.map(|s| if floats { 0.0 } else { self.edge_of(s) });
            self.g.clip(rect(left, above, w - left - right, h - above - below), 26.0 * self.style.framed.x);
            self.g.fill(rect(0.0, 0.0, w, h), 0.0, t.body);
            let paper = self.papers.iter().position(|p| p.0 == self.paper);
            for (i, cell) in cells.iter().enumerate() {
                let round = ROUND * q;
                self.g.clip(*cell, round);
                match paper.and_then(|p| self.g.kept(&self.papers[p].1)) {
                    Some(b) => self.g.cover(b, *cell, round),
                    None => self.g.fill(*cell, round, t.higher),
                }
                for win in o.wins.iter().rev().filter(|x| x.on(i) && flying.is_none_or(|f| f.0 != x.h)) {
                    self.stand_in(layout::small(*cell, w, win.shown(q)), cell.w / w, win);
                }
                self.g.unclip();
            }
            if let Some((h, r)) = flying {
                if let Some(win) = o.wins.iter().find(|x| x.h == h) {
                    let r = o.seen_at(w, r);
                    self.stand_in(r, r.w / win.rest().w.max(1.0), win);
                }
            }
            // A panel is a part of the outline, which was drawn before all this.
            if self.start_d.x > 1.0 {
                let (long, deep) = self.around().tray;
                let dock = self.dock_at;
                let r = dock.rect((w, h), self.dock_mid() - long / 2.0, long, self.dock_lift(), deep);
                // Down to the edge; not over a bar that is between.
                let to_edge = if self.stacked() { 0.0 } else { 40.0 };
                self.g.fill(dock.toward(r, to_edge), 32.0, t.body);
            }
            self.g.unclip();
            return;
        }
        // Over the live pictures, only for those there are none of.
        self.g.alpha = o.alpha;
        for (i, cell) in cells.iter().enumerate() {
            let blind: Vec<&Win> = o.wins.iter().rev().filter(|x| x.on(i) && o.blind.contains(&x.h)).collect();
            if !blind.is_empty() {
                self.g.clip(*cell, ROUND * q);
                for win in blind {
                    self.stand_in(layout::small(*cell, w, win.shown(q)), cell.w / w, win);
                }
                self.g.unclip();
            }
        }
    }
    /// A box with the picture of its program, for a window that cannot be shown. `k`: how small the screen is.
    fn stand_in(&mut self, r: Rect, k: f32, win: &Win) {
        let t = self.over_theme();
        let round = 9.0 * k.min(1.0) + 1.0;
        self.g.fill(r.inset(-1.0, -1.0), round + 1.0, t.higher);
        self.g.fill(r, round, t.raised);
        let s = 40.0f32.min(r.h * 0.45).min(r.w * 0.45);
        if s >= 8.0 {
            self.picture(&win.app, r.centred(s, s));
        }
    }

    fn overview_over(&mut self, o: &Overview) {
        let w = self.g.w;
        let t = self.over_theme();
        let q = o.openness(w);
        let cells = o.cells(w);
        let plus = self.over_plus_of(o);
        // The miniatures lead, what is written on them follows, and it leaves first. It makes way for a panel that lies over it.
        let panels = self.start_in.x.max(self.quick_in.x).max(self.home_in.x).max(self.sheet.coming.x).max(self.ending.coming.x);
        let seen = smooth((q - 0.55) / 0.4) * (1.0 - panels * 2.5).max(0.0);
        let dragging = o.held().is_some();
        // What is written below a window in the hand would be written on it.
        let flying = o.flying().map(|f| o.seen_at(w, f.1));
        let clear = |r: Rect| flying.is_none_or(|f| layout::within(f, r).w * layout::within(f, r).h == 0.0);
        if seen > 0.01 {
            // Where the window would fall, or else what Enter would choose.
            if !dragging || matches!(o.onto, Some(Onto::To(_))) {
                self.g.alpha = seen;
                self.g.ring(o.seen_at(w, o.ring()).inset(-5.0, -5.0), ROUND + 5.0, 3.0, t.accent);
            }
            let hint = seen * smooth(o.hint.x);
            if let (Some(h), Some(cell), false) = (o.pick, cells.get(o.sel), dragging) {
                if let Some(win) = o.wins.iter().find(|x| x.h == h && x.on(o.sel)) {
                    let r = layout::within(layout::small(*cell, w, win.shown(q)), *cell);
                    self.g.alpha = hint;
                    self.g.ring(r.inset(-2.0, -2.0), 8.0 * cell.w / w + 3.0, 3.0, t.accent);
                }
            }
            for (i, cell) in cells.iter().enumerate() {
                let Some(name) = o.names.get(i).filter(|_| self.prefs.names) else { continue };
                let wide = (self.g.width(name, 13.0, 600) + 28.0).min(cell.w).round();
                let r = rect((cell.cx() - wide / 2.0).round(), cell.bottom() + (LABEL - 28.0), wide, 28.0);
                let (back, ink) = if i == o.now {
                    (t.accent, t.on_accent)
                } else if i == o.sel {
                    (t.higher, t.text)
                } else {
                    (t.body.faint(0.0), t.dim)
                };
                // A miniature that is still on its way has no name yet.
                self.g.alpha = seen * (1.0 - o.under_way(i) / 60.0).max(0.0) * clear(r) as u8 as f32;
                self.g.fill(r, 14.0, back);
                self.g.text(name, r.inset(10.0, 0.0), 13.0, 600, ink, Centre);
            }
            // One more desktop.
            let id = Id::Over(Zone::Add);
            let (hot, down) = self.feel(&id);
            let here = o.onto == Some(Onto::New);
            self.g.alpha = seen * (here || clear(plus)) as u8 as f32;
            let r = plus.inset(down * 2.0, down);
            self.g.fill(r, 20.0, if here { t.accent } else { t.raised.mix(t.higher, hot) });
            let ink = if here { t.on_accent } else { t.text };
            let words = self.g.width("New desktop", 13.5, 600);
            let left = (r.cx() - (words + 22.0) / 2.0).round();
            self.g.icon(i::PLUS, (left + 6.0, r.cy()), 12.0, ink);
            self.g.text("New desktop", rect(left + 22.0, r.y, words + 4.0, r.h), 13.5, 600, ink, Left);

            if !dragging {
                self.g.alpha = hint;
                self.title_of(o, &cells);
                if let (Some(i), hand) = o.on {
                    if let Some(cell) = cells.get(i) {
                        self.g.alpha = hint;
                        if let Some(win) = o.wins.iter().find(|x| Some(x.h) == hand && x.on(i)) {
                            let at = layout::close_at(layout::small(*cell, w, win.shown(q)), *cell);
                            self.corner(Id::Over(Zone::Close(win.h, i)), at, &t);
                        }
                        self.g.alpha = seen;
                        if cells.len() > 1 {
                            self.corner(Id::Over(Zone::Remove(i)), layout::remove_at(*cell), &t);
                        }
                    }
                }
            }
        }
        // What can be pointed at, once it has come to stand. The crosses are on top of it.
        if o.up() && q > 0.9 && panels < 0.01 {
            let all = self.over_zones_of(o);
            self.spots.extend(all.into_iter().map(|(z, r)| (Id::Over(z), r)));
        }
    }
    /// A round button with a cross, on a corner.
    fn corner(&mut self, id: Id, c: (f32, f32), t: &Theme) {
        let (hot, down) = self.feel(&id);
        let r = 13.0 + hot - down * 2.0;
        self.g.fill(rect(c.0 - r - 1.0, c.1 - r - 1.0, 2.0 * r + 2.0, 2.0 * r + 2.0), r + 1.0, t.higher);
        self.g.fill(rect(c.0 - r, c.1 - r, 2.0 * r, 2.0 * r), r, t.body.mix(t.higher, hot));
        self.g.icon(i::CROSS, c, 10.0, t.text);
    }
    /// The title of the window that is pointed at, or chosen with the keys.
    fn title_of(&mut self, o: &Overview, cells: &[Rect]) {
        let t = self.over_theme();
        let (desk, hand) = match o.on {
            (Some(i), Some(h)) => (i, h),
            _ => match o.pick {
                Some(h) => (o.sel, h),
                None => return,
            },
        };
        let (Some(cell), Some(win)) = (cells.get(desk), o.wins.iter().find(|x| x.h == hand && x.on(desk))) else { return };
        let r = layout::within(layout::small(*cell, self.g.w, win.rest()), *cell);
        let title = if self.discreet && !o.made_up() || win.title.is_empty() { self.name(&win.app) } else { win.title.clone() };
        let words = self.g.width(&title, 13.0, 600) + 2.0;
        let wide = (words + 52.0).min(cell.w - 16.0).round();
        let x = (r.cx() - wide / 2.0).clamp(cell.x + 8.0, (cell.right() - 8.0 - wide).max(cell.x + 8.0)).round();
        let y = (r.bottom() - 44.0).clamp(cell.y + 8.0, (cell.bottom() - 42.0).max(cell.y + 8.0)).round();
        let pill = rect(x, y, wide, 34.0);
        self.g.fill(pill.inset(-1.0, -1.0), 18.0, t.higher);
        self.g.fill(pill, 17.0, t.body);
        self.picture(&win.app, rect(pill.x + 11.0, pill.cy() - 10.0, 20.0, 20.0));
        self.g.text(&title, rect(pill.x + 39.0, pill.y, pill.w - 52.0, pill.h), 13.0, 600, t.text, Left);
    }
}
