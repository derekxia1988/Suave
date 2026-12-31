//! The two places at the end of the dock as they are seen: their icons, the line before them, the files of the stack as a fan of
//! capsules or as a grid in the bud, and the words of their menus. What they do is in `shell/stack.rs`.
use super::*;
use crate::base::fan;
use crate::liquid::{at, soften, Loop};
use crate::os::bin;
use crate::os::downloads::{self, File};
use crate::shell::dock::layout::End;
use crate::shell::stack::{self, Item, BEFORE, BETWEEN};

/// A picture in the grid, and where its middle is in its cell.
const LARGE: f32 = 50.0;
const UP: f32 = 34.0;

impl Shell {
    /// An icon that was asked for by this name, if it is there by now; asked for if it was not.
    fn asked_icon(&mut self, key: &str, r: Rect) -> bool {
        if let Some(b) = self.icons.get(key).and_then(Option::as_ref).and_then(|k| self.g.kept(k)) {
            self.g.image(b, r);
            return true;
        }
        self.want(key);
        false
    }
    /// Its small picture, if it is a picture and has been read.
    fn thumb(&mut self, f: &File, r: Rect, radius: f32) -> bool {
        let kept = self.dock.ends.thumbs.get(&f.path).filter(|t| t.0 == f.at).and_then(|t| t.1.as_ref());
        let Some(b) = kept.and_then(|k| self.g.kept(k)) else { return false };
        self.g.cover(b, r, radius);
        true
    }
    /// The picture of one of the two places, or of a file of the stack.
    pub(super) fn end_picture(&mut self, id: &str, r: Rect) {
        let t = self.theme;
        if id == stack::BIN {
            let full = self.dock.ends.bin.is_some_and(|b| b.items > 0);
            if !self.asked_icon(if full { bin::FULL_ICON } else { bin::EMPTY_ICON }, r) {
                self.g.fill(r, r.w * 0.28, t.higher);
                self.g.icon(i::TRASH, r.middle(), r.h * 0.46, t.dim);
            }
        } else if id == stack::STACK {
            self.stack_icon(r);
        } else if let Some(path) = stack::file_of(id) {
            let file = self.dock.ends.listing.as_ref().and_then(|l| l.files.iter().find(|f| f.path == path)).cloned();
            if let Some(f) = file {
                self.stacked_picture(&f, r, r.w * 0.22);
            }
        }
    }
    /// A file as its picture, or else as the icon of its kind, or else as a sheet.
    fn stacked_picture(&mut self, f: &File, r: Rect, radius: f32) {
        if !self.thumb(f, r, radius) && !self.asked_icon(&downloads::icon_of(f), r) {
            let t = self.theme;
            self.g.icon(i::FILE, r.middle(), r.h * 0.55, t.dim);
        }
    }
    /// The icon of the stack: the newest file lying on two sheets that are a little askew.
    fn stack_icon(&mut self, r: Rect) {
        let t = self.theme;
        let s = r.w;
        let paper = Colour::WHITE.mix(t.body, 0.06);
        let (c, edge) = (r.middle(), t.dim.faint(0.55));
        // The two below.
        for (dx, dy, degrees, shade) in [(-0.07, -0.01, -13.0, 0.42), (0.08, -0.03, 11.0, 0.22)] {
            let corners = fan::turned((c.0 + s * dx, c.1 + s * dy), s * 0.62, s * 0.76, degrees).map(|p| at(p.0, p.1, s * 0.09));
            self.g.shape(soften(&corners), paper.mix(t.dim, shade), None);
            self.g.shape(soften(&corners), edge, Some(1.0));
        }
        let front = rect(c.0 - s * 0.35, c.1 - s * 0.28, s * 0.70, s * 0.72);
        let newest = self.dock.ends.newest().cloned();
        let radius = s * 0.12;
        match newest {
            Some(f) if self.thumb(&f, front, radius) => {}
            other => {
                self.g.fill(front, radius, paper);
                let within = rect(c.0 - s * 0.24, front.cy() - s * 0.24, s * 0.48, s * 0.48);
                match other {
                    Some(f) => self.stacked_picture(&f, within, s * 0.08),
                    None => self.g.icon(i::DOWNLOAD, front.middle(), s * 0.36, t.accent.mix(Colour::BLACK, 0.25)),
                }
            }
        }
        self.g.ring(front, radius, 1.0, edge);
    }

    /// Where the line between the apps and the two places stands, along the dock, in the room that was made for it, and how much of
    /// it there is.
    fn dock_line_at(&self) -> Option<(f32, f32)> {
        let i = self.slots.iter().position(|s| stack::is_end(&s.id))?;
        let lead = self.dock_lead(i, |s| s.x);
        if lead <= 0.01 {
            return None;
        }
        // There is room only behind something, so there is a place before this one.
        let (c, size) = *self.dock_places().get(i)?;
        let between = self.dock_space() * self.slots.get(i.checked_sub(1)?)?.there.x + lead;
        Some((c - size / 2.0 - between / 2.0, lead / stack::DIVIDE))
    }
    /// The line. `from`: the side of the icons that is towards the edge. `placed`: for a picture of the dock, where a box comes to
    /// stand in it.
    pub(super) fn dock_line(&mut self, from: f32, placed: impl Fn(Rect) -> Rect) {
        let Some((gap, seen)) = self.dock_line_at() else { return };
        let (dock, screen, icon) = (self.dock_at, self.screen(), self.icon());
        let a = self.g.alpha;
        self.g.alpha = a * seen;
        self.g.fill(placed(dock.rect(screen, gap - 0.75, 1.5, from + icon * 0.14, icon * 0.72)), 0.75, self.theme.dim.faint(0.55));
        self.g.alpha = a;
    }

    /// What a picture in the fan or the grid is of, in a box this large: round in the fan, a little square in the grid.
    fn item_picture(&mut self, item: &Item, r: Rect, round: bool) {
        let t = self.theme;
        let radius = if round { r.w / 2.0 } else { r.w * 0.22 };
        match item {
            Item::File(f) => {
                if !self.thumb(f, r, radius) {
                    self.g.fill(r, radius, t.raised);
                    let icon = r.centred(r.w * 0.68, r.h * 0.68);
                    self.stacked_picture(f, icon, 4.0);
                }
            }
            Item::Folder => {
                self.g.fill(r, radius, t.accent);
                self.g.icon(i::FOLDER, r.middle(), r.h * 0.46, t.on_accent);
            }
            Item::Note(_) => {
                self.g.fill(r, radius, t.raised);
                self.g.icon(i::DOWNLOAD, r.middle(), r.h * 0.44, t.dim);
            }
        }
    }

    /// The closed lines of the capsules that are out, to be made of what everything else is made of.
    pub(super) fn fan_loops(&self) -> Vec<Loop> {
        let e = &self.dock.ends;
        let tiles = e.tiles.tiles.iter().zip(&e.laid.fan.tiles);
        tiles
            .filter(|(s, _)| s.x > 0.02)
            .map(|(s, to)| {
                let r = fan::grown(*to, e.laid.fan.left, e.laid.from, s.x);
                let round = r.h / 2.0 * self.prefs.round.clamp(0.3, 1.0);
                // Walked the other way round than the opening of the frame, as whatever floats.
                let corners = [(r.x, r.y), (r.x, r.bottom()), (r.right(), r.bottom()), (r.right(), r.y)].map(|p| at(p.0, p.1, round));
                Loop { corners: corners.to_vec(), island: true, own: false }
            })
            .collect()
    }
    /// What is on the capsules.
    pub(super) fn draw_fan(&mut self) {
        let springs: Vec<f32> = self.dock.ends.tiles.tiles.iter().map(|s| s.x).collect();
        if springs.is_empty() {
            return;
        }
        let t = self.theme;
        let laid = self.dock.ends.laid.clone();
        let (out, sel) = (self.dock.ends.tiles.out(), self.dock.ends.sel);
        // From the far end, so that those nearer the dock lie on top on their way.
        for (k, s) in springs.into_iter().enumerate().rev() {
            let (Some(item), Some(to), Some(name)) = (laid.items.get(k), laid.fan.tiles.get(k).copied(), laid.names.get(k)) else { continue };
            if s < 0.02 {
                continue;
            }
            let r = fan::grown(to, laid.fan.left, laid.from, s);
            self.g.alpha = smooth(s * 1.8);
            let id = item.path().map(|p| Id::Piled(p.to_owned()));
            let mut down = 0.0;
            if let Some(id) = &id {
                let (hot, pressed) = self.feel(id);
                let chosen = self.anim(id, 2, (sel == Some(k)) as u8 as f32, true);
                down = pressed;
                let near = hot.max(chosen);
                if near > 0.01 {
                    self.g.fill(r.inset(3.0 + down, 3.0 + down), r.h / 2.0, t.higher.faint(near * (1.0 - pressed * 0.3)));
                }
            }
            let c = fan::picture_at(r, laid.fan.left);
            let d = fan::PICTURE * r.h / fan::TALL - down * 2.0;
            self.item_picture(item, rect(c.0 - d / 2.0, c.1 - d / 2.0, d, d), true);
            // The name comes once the capsule is nearly in its place, or names on their way would lie across each other.
            let words = smooth((s - 0.8) / 0.19);
            if words > 0.0 {
                let wide = to.w - BEFORE - BETWEEN - fan::TALL;
                let edge = fan::TALL / 2.0 + BETWEEN;
                let x = if laid.fan.left { c.0 - edge - wide } else { c.0 + edge };
                self.g.alpha = words;
                let ink = if matches!(item, Item::Note(_)) { t.dim } else { t.text };
                let align = if laid.fan.left { Align::Right } else { Left };
                // A little more room than it was measured with, or the last letter may not fit.
                let text = rect(if laid.fan.left { x - 4.0 } else { x }, c.1 - 12.0, wide + 4.0, 24.0);
                self.g.text(name, text, 13.0, 600, ink, align);
            }
            if let Some(id) = id.filter(|_| out && s > 0.5) {
                self.spot(&id, to);
            }
        }
        self.g.alpha = 1.0;
    }

    /// The same files where there is no room for a fan, or where a grid was chosen: in the bud. `from`: its upper left corner.
    pub(super) fn bud_grid(&mut self, from: (f32, f32), come: f32, out_of: (f32, f32)) {
        if self.fan_fits() {
            return;
        }
        let t = self.theme;
        let items = stack::items(self.dock.ends.listing.as_ref());
        let grid = self.stack_grid();
        let sel = self.dock.ends.sel;
        for (k, (item, cell)) in items.iter().zip(&grid.cells).enumerate() {
            let r = cell.moved(from.0, from.1);
            self.part(come, k / 2, out_of);
            let id = item.path().map(|p| Id::Piled(p.to_owned()));
            let mut down = 0.0;
            if let Some(id) = &id {
                let (hot, pressed) = self.feel(id);
                let chosen = self.anim(id, 2, (sel == Some(k)) as u8 as f32, true);
                down = pressed;
                let near = hot.max(chosen);
                if near > 0.01 {
                    self.g.fill(r.inset(3.0 + down, 2.0 + down), 20.0, t.raised.mix(t.higher, pressed).faint(near));
                }
                self.spot(id, r);
            }
            let d = LARGE - down * 3.0;
            self.item_picture(item, rect(r.cx() - d / 2.0, r.y + UP - d / 2.0, d, d), false);
            let name = self.fit_name(item.name(), 12.5, 500, r.w - 12.0);
            let ink = if matches!(item, Item::Note(_)) { t.dim } else { t.text };
            self.g.text(&name, rect(r.x + 4.0, r.y + 63.0, r.w - 8.0, 22.0), 12.5, 500, ink, Centre);
        }
    }

    /// The glyph and the words of a line of their menus.
    pub(super) fn end_words(&self, what: End, id: &str) -> (char, &'static str) {
        match what {
            End::Open if id == stack::STACK => (i::FOLDER, "Open folder"),
            End::Open => (i::OPEN, "Open"),
            End::Show => (i::FOLDER, "Show in folder"),
            End::Copy => (i::COPY, "Copy"),
            End::Empty if self.emptying() => (i::TRASH, "Yes, empty it"),
            End::Empty => (i::TRASH, "Empty the Recycle Bin"),
            End::Remove => (i::UNPIN, "Remove from dock"),
        }
    }
}
