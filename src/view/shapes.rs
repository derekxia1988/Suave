//! The shapes as they are offered in the settings: small drawn answers, and a picture of the dock as it is chosen. All of it is
//! the outline the shell itself is drawn with, made small.
use super::*;
use crate::base::colour::Colour;
use crate::base::side::Side;
use crate::liquid::{Around, Bar, Bend, Piece, Tray};
use crate::prefs::{BarShape, DockShape};
use crate::settings::Opt;
use crate::shell::style::{form_of, Form};

/// A screen that is made up for the small pictures: small enough for its parts to be seen.
const SMALL: (f32, f32) = (600.0, 330.0);
/// A drawn answer, and how high the picture in it is.
pub(super) const SHAPE_CARD: f32 = 82.0;
const FACE: f32 = 52.0;
/// The picture of the dock on its page.
pub(super) const PICTURE: f32 = 104.0;

/// The bar in this shape on that screen, and a dock of this form at the bottom.
fn made_up(shape: BarShape, form: Form) -> Around {
    let (w, h) = SMALL;
    let floats = shape.floats();
    let (air, high, deep) = (18.0, 46.0, 52.0);
    let frame = if shape == BarShape::Frame { 16.0 } else { 0.0 };
    let mut a = Around {
        w,
        h,
        bar: Side::Top,
        dock: Side::Bottom,
        level: Side::Right,
        thick: if floats { 0.0 } else { high },
        frame,
        pill: (190.0, if shape == BarShape::Islands { 0.0 } else { 20.0 }),
        tray: (260.0, deep),
        mid: w / 2.0,
        square: if shape == BarShape::Frame { 0.0 } else { 1.0 },
        round: 1.0,
        ..Default::default()
    };
    let piece = |from, to| Piece { from, to, out: air, deep: high, round: 18.0, ..Default::default() };
    match shape {
        BarShape::Floating => a.apart.bar = Bar::One(piece(air, w - air)),
        BarShape::Islands => a.apart.bar = Bar::Isles([piece(air, 140.0), piece(w / 2.0 - 95.0, w / 2.0 + 95.0), piece(w - 160.0, w - air)]),
        _ => {}
    }
    match form {
        Form::Attached => {}
        Form::Straight => a.apart.dock = Tray::Strip(deep),
        Form::Floating => a.apart.dock = Tray::Piece(Piece { from: w / 2.0 - 130.0, to: w / 2.0 + 130.0, out: air, deep, round: 20.0, ..Default::default() }),
    }
    a
}

/// Where a screen of this length, made `by` as large, begins so that `mid` of it is in the middle of a picture, which shows nothing beside it. Where
/// it is exactly as long as the picture the two ends are the same, and as sums they may still cross by a hair.
fn whole_way(begin: f32, along: f32, mid: f32, length: f32, by: f32) -> f32 {
    (begin + along / 2.0 - mid * by).clamp((begin + along - length * by).min(begin), begin)
}

impl Shell {
    /// The body of `a`, as large as `by` makes it, with the screen's corner at `at`: the frame around the opening and the
    /// pieces, as one.
    fn small(&mut self, a: &Around, at: (f32, f32), by: f32, ink: Colour) {
        let place = |p: (f32, f32)| (at.0 + p.0 * by, at.1 + p.1 * by);
        // The screen, walked the other way round than the opening: what is between the two is the frame.
        let screen = [(0.0, 0.0), (0.0, a.h), (a.w, a.h), (a.w, 0.0)];
        let mut all: Vec<Bend> = screen.map(|c| Bend { from: place(c), c1: place(c), c2: place(c), to: place(c), new: false }).into();
        for l in outline(&a.shape()) {
            let start = all.len();
            all.extend(soften(&l.corners).iter().map(|b| Bend { from: place(b.from), c1: place(b.c1), c2: place(b.c2), to: place(b.to), new: false }));
            if let Some(first) = all.get_mut(start) {
                first.new = true;
            }
        }
        self.g.shape(all, ink, None);
    }
    /// One of the drawn answers, and its name.
    fn shape_card(&mut self, o: Opt, n: usize, words: &str, a: &Around, r: Rect) {
        let t = self.theme;
        let id = Id::Set(o, n);
        let (hot, down) = self.feel(&id);
        let on = self.anim(&id, 2, (crate::settings::answer(&self.prefs, o) == n) as u8 as f32, false);
        let r = r.inset(down * 1.5, down * 1.5);
        self.g.fill(r, 18.0, t.raised.mix(t.higher, hot).mix(t.held, on));
        let face = rect(r.x + 6.0, r.y + 6.0, r.w - 12.0, FACE);
        let by = (face.w / a.w).max(face.h / a.h);
        let at = (face.cx() - a.w * by / 2.0, face.cy() - a.h * by / 2.0);
        self.g.clip(face, 11.0);
        self.g.fill(face, 0.0, t.lid);
        self.small(a, at, by, t.dim.mix(t.accent, on));
        self.g.unclip();
        self.g.text(words, rect(r.x, face.bottom() + 3.0, r.w, 18.0), 12.5, 600, t.text.mix(t.on_held, on), Centre);
        self.spot(&id, r);
    }
    /// The four shapes of the bar. Says where they end.
    pub(super) fn bar_shapes(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let cards = rect(x, y, w, SHAPE_CARD).split(BarShape::ALL.len(), 8.0);
        for (n, (shape, r)) in BarShape::ALL.iter().zip(cards).enumerate() {
            let a = made_up(*shape, form_of(DockShape::Bar, *shape));
            self.shape_card(Opt::Shape, n, BarShape::WORDS[n], &a, r);
        }
        y + SHAPE_CARD
    }
    /// The four shapes of the dock, each with the bar as it is.
    pub(super) fn dock_shapes(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let bar = self.prefs.bar_shape;
        let cards = rect(x, y, w, SHAPE_CARD).split(DockShape::ALL.len(), 8.0);
        for (n, (shape, r)) in DockShape::ALL.iter().zip(cards).enumerate() {
            let a = made_up(bar, form_of(*shape, bar));
            self.shape_card(Opt::DockShape, n, DockShape::WORDS[n], &a, r);
        }
        y + SHAPE_CARD
    }
    /// The dock as it is chosen, on the wallpaper: its side of the screen, as close as all of the dock allows. Says where it ends.
    pub(super) fn dock_picture(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let (side, screen) = (self.dock_at, self.screen());
        let high = if side.upright() { PICTURE * 1.6 } else { PICTURE };
        let face = if side.upright() { rect(x + (w - 220.0) / 2.0, y, 220.0, high) } else { rect(x, y, w, high) };
        let (h, lift) = (self.dock_h(), self.dock_lift());
        let (mid, long) = self.dock_body();
        // Along its side as much as the dock takes and a little more; the whole side where it is as long as that.
        let length = side.length(screen);
        let along = if side.upright() { face.h } else { face.w };
        let by = (along * 0.7 / long.max(1.0)).min((if side.upright() { face.w } else { face.h }) * 0.8 / (h + lift)).max(along / length).min(0.9);
        let begin = if side.upright() { face.y } else { face.x };
        let from = whole_way(begin, along, mid, length, by);
        let at = match side {
            Side::Top => (from, face.y),
            Side::Bottom => (from, face.bottom() - screen.1 * by),
            Side::Left => (face.x, from),
            Side::Right => (face.right() - screen.0 * by, from),
        };
        let whole = rect(at.0, at.1, screen.0 * by, screen.1 * by);
        self.g.clip(face, 16.0);
        match self.papers.iter().find(|q| q.0.eq_ignore_ascii_case(&self.paper)).and_then(|q| self.g.kept(&q.1)) {
            Some(b) => self.g.cover(b, whole, 0.0),
            None => self.g.fill(face, 0.0, t.higher),
        }
        let mut a = self.around();
        // As it stands when it is out and nothing has come out of it.
        (a.tray, a.mid, a.bud, a.out, a.waves, a.end, a.apart.level) = ((self.dock_w, h), self.dock_mid_goal(), (0.0, 0.0, 0.0), 0.0, Default::default(), (0.0, 0.0), None);
        a.pill = (self.island_w, 0.0);
        if let Bar::Isles(all) = &mut a.apart.bar {
            all.iter_mut().for_each(|p| p.deep = self.prefs.bar_height);
        }
        let floating = self.style.dock == Form::Floating;
        a.apart.dock = if self.style.dock == Form::Straight { Tray::Strip(h) } else { Tray::Swell };
        if floating {
            // Drawn by itself, with its own strength.
            a.tray.1 = 0.0;
        }
        self.small(&a, at, by, t.body);
        let placed = |r: Rect| rect(at.0 + r.x * by, at.1 + r.y * by, r.w * by, r.h * by);
        if floating {
            let r = placed(side.rect(screen, mid - long / 2.0, long, lift, h));
            // As the outline softens a corner: a little earlier than a circle would.
            let round = self.dock_round() * 1.28 * by * self.prefs.round;
            self.g.fill(r, round, t.body.faint(self.prefs.dock_body));
            if self.prefs.dock_line {
                self.g.ring(r, round, 1.2, t.dim.faint(0.7));
            }
        }
        let out = lift + 13.0 + self.dock_air();
        self.dock_line(out, placed);
        for (s, (c, size)) in self.slots.clone().iter().zip(self.dock_places()) {
            self.picture(&s.id, placed(side.rect(screen, c - size / 2.0, size, out, size)));
        }
        self.g.unclip();
        // On the bar's side the bar is a thick part of the picture, in the colour of the page: a line says where it ends.
        if self.stacked() {
            self.g.ring(face, 16.0, 1.0, t.higher);
        }
        y + high
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_dock_as_long_as_its_side_can_be_shown_wherever_the_page_stands() {
        for length in [720.0, 864.0, 1080.0, 1440.0f32] {
            for along in [104.0 * 1.6, 380.0f32] {
                for begin in (60..900).map(|b| b as f32 * 0.5) {
                    let by = along / length;
                    let from = whole_way(begin, along, length / 2.0, length, by);
                    assert!((from - begin).abs() < 0.01, "{length} {along} {begin}");
                }
            }
        }
    }
}
