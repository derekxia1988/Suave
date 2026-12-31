//! The card of Quick Look: of the same stuff as everything else, growing out of the line it is about.
use super::*;
use crate::base::glance::{self, FOOT, LINE, PAD};
use crate::liquid::{at, Loop};
use crate::os::bin::size_words;
use crate::os::downloads;
use crate::shell::glance::Shown;

/// How round the card is.
const ROUND: f32 = 26.0;
/// How far around it its shadow can be told from none.
const SPREAD: f32 = 64.0;

impl Shell {
    /// Its closed line, to be made of what everything else is made of.
    pub(super) fn glance_loops(&self) -> Vec<Loop> {
        let r = self.glance.card();
        if !self.glance.seen() || self.glance.come.x <= 0.02 || r.w < 1.0 || r.h < 1.0 {
            return vec![];
        }
        // Walked the other way round than the opening of the frame, as whatever floats.
        let round = (ROUND * self.prefs.round).min(r.h / 2.0);
        let corners = [(r.x, r.y), (r.x, r.bottom()), (r.right(), r.bottom()), (r.right(), r.y)].map(|p| at(p.0, p.1, round));
        vec![Loop { corners: corners.to_vec(), island: true, own: false }]
    }
    pub(super) fn draw_glance(&mut self) {
        let (come, cross) = (self.glance.come.x, self.glance.cross.x);
        let there = self.glance.seen() && come > 0.02;
        let r = if there { self.glance.card() } else { Rect::default() };
        // The shadow of where it was goes with it.
        let was = std::mem::replace(&mut self.glance.painted, r);
        if was != r {
            for b in [was, r].into_iter().filter(|b| b.w > 0.0) {
                self.g.again(b.inset(-SPREAD, -SPREAD));
            }
        }
        if !there {
            return;
        }
        let t = self.theme;
        // It covers what it lies on. Of glass it is what its outline is made of, as everything else is, and has no ground of its own.
        self.g.alpha = smooth(come * 2.5) * (1.0 - self.glass.x);
        if self.g.alpha > 0.0 {
            self.g.fill(r, ROUND, t.body);
        }
        self.g.clip(r, ROUND);
        // Taken out of their places while they are drawn.
        let (was, now) = (self.glance.was.take(), self.glance.now.take());
        let seen = smooth(come * 2.0 - 0.8);
        if let Some(was) = was.as_ref().filter(|_| cross < 1.0) {
            self.g.alpha = seen * smooth(1.0 - cross * 1.8);
            self.glance_leaf(was, r);
        }
        self.g.alpha = seen * smooth(cross * 1.6 - 0.6);
        if let Some(now) = &now {
            self.glance_leaf(now, r);
        }
        (self.glance.was, self.glance.now) = (was, now);
        self.g.alpha = 1.0;
        self.g.unclip();
        if !self.glance.path.is_empty() {
            // Whatever it lies on is not clicked through it.
            self.spot(&Id::Glance, r);
        }
    }
    fn glance_leaf(&mut self, shown: &Shown, r: Rect) {
        let t = self.theme;
        let a = &shown.about;
        let area = rect(r.x + PAD, r.y + PAD, r.w - 2.0 * PAD, (r.h - 2.0 * PAD - FOOT).max(0.0));
        if let Some((kept, w, h)) = &shown.picture {
            if let Some(b) = self.g.kept(kept) {
                self.g.cover(b, glance::fitted(*w, *h, area), 12.0);
            }
        } else if !shown.words.is_empty() {
            self.g.fill(area, 14.0, t.raised);
            self.g.clip(area.inset(14.0, 10.0), 0.0);
            let fit = (area.h / LINE).ceil() as usize;
            for (k, line) in shown.words.iter().take(fit).enumerate() {
                let at = rect(area.x + 14.0, area.y + 10.0 + k as f32 * LINE, area.w - 28.0, LINE);
                self.g.text(line, at, 12.5, 400, t.text, Left);
            }
            self.g.unclip();
        } else if !shown.waiting {
            // Its icon only once it is known that there is nothing else to show, or it would flash before the picture.
            let side = area.h.min(96.0);
            let at = area.centred(side, side);
            if a.folder {
                self.g.icon(i::FOLDER, at.middle(), side * 0.7, t.accent);
            } else {
                // Its own icon, or that of its kind where its own would fetch it.
                let key = if a.cloud { downloads::kind(&a.name) } else { a.path.clone() };
                if let Some(b) = self.icons.get(&key).and_then(Option::as_ref).and_then(|k| self.g.kept(k)) {
                    self.g.image(b, at);
                } else {
                    self.want(&key);
                    self.g.icon(i::FILE, at.middle(), side * 0.6, t.dim);
                }
            }
        }
        let foot = rect(r.x + PAD, r.bottom() - PAD / 2.0 - FOOT, r.w - 2.0 * PAD, FOOT);
        let name = self.fit_name(&a.name, 15.0, 700, foot.w - 4.0);
        self.g.text(&name, rect(foot.x, foot.y + 8.0, foot.w, 24.0), 15.0, 700, t.text, Centre);
        let mut about = vec![];
        if a.missing {
            about.push("It is not there any more".to_owned());
        } else {
            if a.cloud {
                about.push("Only in the cloud".into());
            }
            about.push(a.kind.clone());
            if !a.folder {
                about.push(size_words(a.size));
            }
            if a.at != 0 {
                about.push(glance::when(a.at, self.now, self.clock24));
            }
        }
        self.g.text(&about.join("  \u{b7}  "), rect(foot.x, foot.y + 32.0, foot.w, 20.0), 12.5, 500, t.dim, Centre);
    }
}
