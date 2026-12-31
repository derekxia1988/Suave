//! The list of what was copied, in the place of the answers of the search: the newest next to the field.
use super::*;
use crate::shell::clips::{lines, Told, CLIP_ROW};

impl Shell {
    pub(super) fn draw_clips(&mut self, x: f32, w: f32, bottom: f32) {
        let t = self.theme;
        let tall = self.clips_h();
        let view = rect(x, bottom - tall, w, tall);
        let told = self.clips.as_ref().and_then(|c| c.told.as_ref());
        // Why there is nothing, and where that can be changed.
        let (words, page) = match told {
            None => ("Asking Windows", false),
            Some(Told::Off) => ("The clipboard history is off in Windows", true),
            Some(Told::Refused) => ("Windows did not hand over the history", true),
            Some(Told::Listed(all)) if all.is_empty() => ("Nothing has been copied yet", false),
            Some(Told::Listed(_)) if self.hits.is_empty() => ("Nothing found", false),
            Some(Told::Listed(_)) => ("", false),
        };
        if !words.is_empty() {
            let row = rect(x, bottom - CLIP_ROW, w, CLIP_ROW - 3.0);
            if page {
                let label = "Windows settings";
                let wide = self.g.width(label, 13.0, 600) + 28.0;
                let button = rect(row.right() - wide - 8.0, row.cy() - 16.0, wide, 32.0);
                let id = Id::ClipPage;
                let (hot, down) = self.feel(&id);
                self.g.text(words, rect(row.x + 16.0, row.y, row.w - wide - 32.0, row.h), 14.0, 500, t.dim, Left);
                self.g.fill(button.inset(down, down), 16.0, t.raised.mix(t.higher, hot));
                self.g.text(label, button, 13.0, 600, t.text, Centre);
                self.spot(&id, button);
            } else {
                self.g.text(words, row, 14.0, 500, t.dim, Centre);
            }
            return;
        }
        let up = self.scroll.x;
        self.g.clip(view, 22.0);
        let place = |k: usize, up: f32| rect(x, bottom - (k + 1) as f32 * CLIP_ROW + up, w, CLIP_ROW - 3.0);
        let to = self.sel.filter(|k| *k < self.hits.len()).map(|k| place(k, 0.0));
        self.place(0.0, up);
        self.glide(to, 22.0, t.held);
        let a = self.g.alpha;
        self.part(self.start_in.x, 1, (0.0, 6.0));
        self.g.alpha = a;
        for k in 0..self.hits.len() {
            let r = place(k, up);
            if r.y > view.bottom() || r.bottom() < view.y {
                continue;
            }
            self.clip_row(k, r, view);
        }
        self.g.unclip();
    }
    fn clip_row(&mut self, k: usize, r: Rect, view: Rect) {
        let t = self.theme;
        let on = self.anim(&Id::Hit(k), 2, (self.sel == Some(k)) as u8 as f32, true);
        let (ink, faint) = (t.text.mix(t.on_held, on), t.dim.mix(t.on_held, on));
        // Only what is seen of a row takes the pointer.
        let seen = |r: Rect| Rect { y: r.y.max(view.y), h: (r.bottom().min(view.bottom()) - r.y.max(view.y)).max(0.0), ..r };
        let n = match &self.hits[k].what {
            What::Clip(n, _) => *n,
            _ => {
                let sure = self.armed.as_ref().is_some_and(|a| a.0 == Id::ClipClear);
                let words = if sure { "Click again: the history is emptied" } else { "Clear all" };
                self.g.text(words, r, 13.5, 600, if sure { t.accent } else { faint }, Centre);
                return self.spot(&Id::Hit(k), seen(r));
            }
        };
        let Some(Told::Listed(all)) = self.clips.as_ref().and_then(|c| c.told.as_ref()) else { return };
        let Some((clip, picture)) = all.get(n) else { return };
        let [first, second] = lines(&clip.text);
        let picture = picture.as_ref().and_then(|p| self.g.kept(p).cloned());
        // A picture stands where the small mark does, and the words of all of them begin in one line.
        match picture {
            Some(b) => self.g.cover(&b, rect(r.x + 10.0, r.cy() - 19.0, 44.0, 38.0), 10.0),
            None => self.g.icon(i::CLIPBOARD, (r.x + 32.0, r.cy()), 18.0, faint),
        }
        let left = r.x + 62.0;
        let wide = r.right() - left - 46.0;
        if second.is_empty() {
            self.g.text(&first, rect(left, r.y, wide, r.h), 14.5, 600, ink, Left);
        } else {
            self.g.text(&first, rect(left, r.y + 8.0, wide, 20.0), 14.5, 600, ink, Left);
            self.g.text(&second, rect(left, r.y + 29.0, wide, 18.0), 13.0, 500, faint, Left);
        }
        self.spot(&Id::Hit(k), seen(r));
        // The cross is there for the one that is chosen or under the pointer.
        let cross = (r.right() - 22.0, r.cy());
        if cross.1 > view.y + 13.0 && cross.1 < view.bottom() - 13.0 {
            self.cross(Id::ClipOff(k), cross, on);
        }
    }
}
