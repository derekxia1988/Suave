//! The session screen: a row of the ways to stop, out of the pill. The chosen one is lit, and one that has asked whether it is
//! meant is filled with the accent.
use super::*;
use crate::ending::{EDGE, GAP, NOTE, TILE};

impl Shell {
    pub(super) fn draw_session(&mut self) {
        let p = self.ending.coming.x;
        if p < 0.01 {
            return;
        }
        let t = self.theme;
        let w = self.session_w();
        let b = self.pill_box_of(w, self.session_h());
        let (x0, y0) = (b.x.round(), b.y + self.pad(8.0, 20.0));
        self.g.clip(self.hanging(self.pill_w.x, 10.0), 32.0);
        self.grown(self.anchor(), self.hung_wide(), w, p);
        self.drift = self.gone_with(1);
        let spots = self.spots.len();
        let all = self.choices();
        let place = |k: f32| rect(x0 + EDGE + k * (TILE.0 + GAP), y0, TILE.0, TILE.1);
        let goal = self.ending.sel.min(all.len() - 1) as f32 * (TILE.0 + GAP);
        if p < 0.05 {
            self.ending.light.set(goal);
        } else if self.ending.light.goal != goal {
            self.ending.light.go(goal);
            self.touch();
        }
        let light = self.ending.light.x / (TILE.0 + GAP);
        self.part(p, 0, (0.0, -6.0));
        self.g.fill(place(light), 28.0, t.raised);
        for (k, id) in all.iter().enumerate() {
            let (glyph, name, asked) = match id {
                Id::Lock => (i::LOCK, "Lock", "Lock"),
                Id::Sleep => (i::SLEEP, "Sleep", "Sleep?"),
                Id::SignOut => (i::SIGN_OUT, "Sign out", "Sign out?"),
                Id::Hibernate => (i::HIBERNATE, "Hibernate", "Hibernate?"),
                Id::Restart => (i::RESTART, "Restart", "Restart?"),
                _ => (i::POWER, "Shut down", "Shut down?"),
            };
            self.part(p, k, (0.0, -6.0));
            let r = place(k as f32);
            let (_, down) = self.feel(id);
            let armed = self.armed.as_ref().is_some_and(|a| a.0 == *id);
            let g = self.anim(id, 3, armed as u8 as f32, false);
            let near = (1.0 - (k as f32 - light).abs()).clamp(0.0, 1.0);
            let r = r.inset(down * 2.0, down * 2.0);
            self.g.fill(r, 28.0, t.accent.faint(g));
            let dot = rect(r.cx() - 28.0, r.y + 14.0, 56.0, 56.0);
            self.g.fill(dot, lerp(28.0, 18.0, near.max(g)), t.raised.mix(t.accent, near).mix(t.on_accent.faint(0.18), g));
            self.g.icon(glyph, dot.middle(), 22.0, t.text.mix(t.on_accent, near.max(g)));
            let a = self.g.alpha;
            let words = rect(r.x, r.y + 80.0, r.w, 20.0);
            self.g.alpha = a * smooth(1.0 - g * 2.0);
            self.g.text(name, words, 13.5, 600, t.text, Centre);
            self.g.alpha = a * smooth(g * 2.0 - 1.0);
            self.g.text(asked, words, 13.5, 700, t.on_accent, Centre);
            self.g.alpha = a;
            self.spot(id, place(k as f32));
        }
        if let Some(say) = self.ending.warning.clone() {
            self.part(p, all.len(), (0.0, -6.0));
            let wide = self.g.width(&say, 13.0, 500).ceil().min(w - 2.0 * EDGE - 24.0);
            let x = (b.cx() - (wide + 24.0) / 2.0).round();
            let y = y0 + TILE.1 + 6.0;
            self.g.icon(i::WARNING, (x + 8.0, y + (NOTE - 6.0) / 2.0), 13.0, t.accent);
            self.g.text(&say, rect(x + 24.0, y, wide + 2.0, NOTE - 6.0), 13.0, 500, t.dim, Left);
        }
        self.whole();
        self.g.unclip();
        if self.open != Some(Panel::Session) {
            self.spots.truncate(spots);
        }
    }
}
