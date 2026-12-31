//! How the shell looks. Everything is drawn anew for every picture; what can be clicked is written down on the way.
mod about;
mod bar;
mod barmenu;
mod calendar;
mod carry;
mod clips;
pub mod crowd;
mod day;
mod dock;
mod ending;
mod glance;
mod home;
mod items;
mod month;
mod music;
mod overview;
mod planner;
mod power;
mod quick;
mod settings;
mod shapes;
mod sheet;
mod sky;
mod stack;
mod start;
mod vitals;
mod whole;

use crate::base::colour::Colour;
use crate::base::date::{DAYS, MONTHS};
use crate::base::rect::{rect, Rect};
use crate::base::tint::Dress;
use crate::gfx::Align::{self, *};
pub use music::Tune;
pub use whole::PER_ROW;

use crate::base::side::Side;
use crate::glass::Pane;
use crate::liquid::{outline, soften};
use crate::motion::{lerp, smooth, Swap};
use crate::os::stem;
use crate::shell::style::Form;
use crate::shell::*;

/// Letters of the icon font that comes with Windows.
mod i {
    macro_rules! letters {
        ($($name:ident $at:literal)+) => { $(pub const $name: char = at($at);)+ };
    }
    const fn at(place: u32) -> char {
        match char::from_u32(place) {
            Some(c) => c,
            None => panic!("no such letter"),
        }
    }
    /// Weakest first.
    pub const VOLUME: [char; 4] = [at(0xE992), at(0xE993), at(0xE994), at(0xE995)];
    pub const WIFI: [char; 4] = [at(0xE872), at(0xE873), at(0xE874), at(0xE701)];
    letters! {
        SEARCH 0xE721
        SUM 0xE8EF
        APP 0xECAA
        FILE 0xE7C3
        FOLDER 0xE8B7
        GLOBE 0xE774
        GEAR 0xE713
        SLIDERS 0xE9E9
        AWAKE 0xEC32
        MOON 0xE708
        SUN 0xE706
        BELL 0xEA8F
        CHIP 0xE950
        MEMORY 0xEEA0
        CABLE 0xE839
        OFFLINE 0xF384
        BLUETOOTH 0xE702
        MIC 0xE720
        NO_MIC 0xF781
        SPEAKERS 0xE7F5
        HEADPHONES 0xE7F6
        MUTE 0xE74F
        NOTE 0xEC4F
        PREVIOUS 0xF8AC
        PLAY 0xF5B0
        PAUSE 0xF8AE
        NEXT 0xF8AD
        SLEEP 0xEC46
        LOCK 0xE72E
        RESTART 0xE777
        POWER 0xE7E8
        PLUS 0xE710
        CHECK 0xE73E
        CROSS 0xE711
        LEFT 0xE76B
        DOWN 0xE70D
        RIGHT 0xE76C
        KEYBOARD 0xE765
        ARROW_LEFT 0xE72B
        ARROW_RIGHT 0xE72A
        ARROW_UP 0xE74A
        ARROW_DOWN 0xE74B
        SYNC 0xE895
        DOWNLOAD 0xE896
        WARNING 0xE7BA
        COLOUR 0xE790
        TOP_BAR 0xE737
        TITLES 0xE78B
        DOCK 0xE90E
        DESKS 0xE7C4
        ABOUT 0xE946
        SAVE 0xE74E
        LOAD 0xE8E5
        PIN 0xE718
        CLIPBOARD 0xE77F
        UNPIN 0xE77A
        SHIELD 0xEA18
        CALENDAR 0xE787
        CLOCK 0xE917
        TRASH 0xE74D
        COPY 0xE8C8
        OPEN 0xE8A7
        TILES 0xE8A9
        LIST 0xE9D5
        TIMER 0xE916
        FLAG 0xE7C1
        REFRESH 0xE72C
        UNDO 0xE7A7
        MINUS 0xE738
        SIGN_OUT 0xF3B1
        HIBERNATE 0xE823
        PICKER 0xEF3C
        QUIET 0xE7ED
        MONITOR 0xE9D9
        TERMINAL 0xE756
        RUN 0xE768
        DEVICES 0xE772
        DISK 0xEDA2
        SCREEN 0xE7F4
        LOW_BATTERY 0xE851
        BATTERY 0xE83F
        PERCENT 0xE94C
        NIGHT 0xF08C
        SPEED 0xEC4A
        BALANCED 0xEC49
        LEAF 0xE8BE
        PLUG 0xE945
        CLOUD 0xE753
    }
}
impl Shell {
    pub fn draw(&mut self) -> windows::core::Result<()> {
        self.g.corners = self.prefs.round;
        if self.quiet && self.g.settled() {
            self.draw_parts();
            return Ok(());
        }
        self.spots.clear();
        self.tracks.clear();
        self.g.begin(self.quiet);
        self.veil = (1.0, 0.0);
        (self.fit, self.drift) = (((0.0, 0.0), 1.0), (0.0, 0.0));
        // Around the opening there is one line, and the frame is all beyond it; what floats follows, each a line of its own.
        let (mut edge, mut dock) = (vec![], 0..0);
        let mut lines = outline(&self.shape());
        // The capsules of the fan are of the same stuff, and lie on it as whatever floats.
        let after = lines.len().min(1);
        lines.splice(after..after, self.fan_loops().into_iter().chain(self.glance_loops()));
        for l in lines {
            let mut bends = soften(&l.corners);
            if let (false, Some(first)) = (edge.is_empty(), bends.first_mut()) {
                first.new = true;
            }
            if l.own {
                dock = edge.len()..edge.len() + bends.len();
            }
            edge.append(&mut bends);
        }
        // The dock's piece can have a strength of its own, and a thin line around it.
        let own = (self.clear_dock() && !dock.is_empty()).then_some((dock.start, self.prefs.dock_body));
        let ring = (self.prefs.dock_line && self.style.dock == Form::Floating && !dock.is_empty()).then(|| edge[dock].to_vec());
        let pane = self.pane();
        // Around the overview the frame and what is in it are one surface, without a shadow between them.
        let open = self.over.as_ref().map_or(0.0, |o| o.openness(self.g.w) * o.alpha);
        let pane = Pane { shade: pane.shade * smooth(self.bar_in.x) * (1.0 - open), ..pane };
        self.g.liquid(edge, own, self.theme.body, &pane, self.glass.x, self.mouse);
        if let Some(mut ring) = ring {
            if let Some(first) = ring.first_mut() {
                first.new = false;
            }
            self.g.shape(ring, self.theme.dim.faint(0.55), Some(1.2));
        }
        self.draw_overview();
        // Before what is in the bar, which it must not cover.
        self.draw_corner();
        // What stands in the bar comes in with it, out of its side.
        let flow = smooth(self.bar_in.x) * smooth(self.rise.x);
        self.veil.0 = smooth(flow * 2.5 - 1.5);
        self.draw_bar(flow);
        self.veil = (1.0, 0.0);
        self.draw_dock();
        self.draw_bud();
        self.draw_fan();
        self.draw_home();
        self.draw_sheet();
        self.draw_session();
        self.draw_song();
        self.draw_switch();
        self.draw_news();
        self.draw_quick();
        self.draw_start();
        self.draw_level();
        self.draw_bar_menu();
        self.draw_glance();
        self.draw_carried();
        self.draw_tip();
        self.lend();
        self.say_places();
        self.g.straight();
        self.g.alpha = 1.0;
        Ok(())
    }

    /// A soft swelling grows out of a corner of the screen while the pointer rests in it.
    fn draw_corner(&mut self) {
        let s = self.swelling.x;
        if s <= 0.01 {
            return;
        }
        let (w, h) = (self.g.w, self.g.h);
        let (x, y) = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)][self.swelling_at.min(3)];
        let round = |r: f32| rect(x - r, y - r, 2.0 * r, 2.0 * r);
        let (body, accent) = (self.theme.body, self.theme.accent);
        // Large enough to come out of the frame and not only to lie on it.
        self.g.fill(round(46.0 * s), 46.0 * s, body);
        self.g.fill(round(18.0 * s), 18.0 * s, accent.faint(s));
    }

    /// While music plays this is all that happens, for hours. The rest of the picture is right already.
    fn draw_parts(&mut self) {
        self.g.begin_parts();
        if self.beams() {
            self.sway(self.music_up());
        }
        let (body, pane, glass) = (self.theme.body, self.pane(), self.glass.x);
        if self.titling > 0 && self.titles() && self.stands(0) {
            let r = self.plate;
            self.g.only(rect(r.x - 4.0, r.cy() - 14.0, r.w + 8.0, 28.0), body, &pane, glass);
            self.headline();
            self.g.done();
        }
        if self.song_alone() {
            let r = self.song_strip();
            let (spots, tracks) = (self.spots.len(), self.tracks.len());
            self.g.only(r, body, &pane, glass);
            self.draw_song_strip();
            self.g.done();
            self.spots.truncate(spots);
            self.tracks.truncate(tracks);
        }
        // The clock, or a timer, which has a place of its own in the pill.
        let timed = self.planner.ticking > 0 && self.planner.drawn.0.is_some();
        let clock = self.ticking > 0;
        if (clock || timed) && self.stands(1) {
            let r = self.clock_box;
            let spots = self.spots.len();
            let seat = if clock { self.within_bar(r) } else { self.planner.seat };
            self.g.only(seat, body, &pane, glass);
            self.island();
            self.g.done();
            self.spots.truncate(spots);
        }
        // After the words, which it may lie beside: what they are painted in can reach into it.
        for r in self.music_strips() {
            let spots = self.spots.len();
            self.g.only(r, body, &pane, glass);
            self.music();
            // The light runs on below the words of the pill, which is painted with it.
            if self.prefs.music == crate::prefs::Music::Aurora {
                self.island();
            }
            self.g.done();
            self.spots.truncate(spots);
        }
        // Every picture that takes a turn has to get the rings as they are now.
        if self.gauges_wide() > 0.0 && self.ringing > 0 && self.stands(2) {
            self.g.only(self.seat(self.rings, self.gauges_wide(), self.lit(30.0)), body, &pane, glass);
            self.meters(self.rings);
            self.g.done();
        }
        self.lend();
    }

    fn spot(&mut self, id: &Id, r: Rect) {
        // What is on its way out of sight may have less than no height by a hair.
        self.spots.push((id.clone(), Rect { w: r.w.max(0.0), h: r.h.max(0.0), ..r }));
    }
    /// How much a thing is pointed at and pressed.
    fn feel(&mut self, id: &Id) -> (f32, f32) {
        // What the keys are on is lit as well.
        let hot = self.hot.as_ref() == Some(id) && self.mouse.is_some() || self.by_key && self.reach.as_ref() == Some(id);
        let down = self.down.as_ref() == Some(id);
        (self.anim(id, 0, hot as u8 as f32, true), self.anim(id, 1, down as u8 as f32, true))
    }
    /// The `n`th thing in a panel that is `p` open: they follow each other closely. What is in it grows with the panel and is seen from the
    /// beginning, so that nobody waits before an empty box; on the way back it is gone a little earlier.
    fn part(&mut self, p: f32, n: usize, from: (f32, f32)) {
        let a = smooth((p - 0.06 - (n as f32 * 0.015).min(0.075)) / 0.42);
        self.g.alpha = a * self.veil.0;
        self.place(from.0 * (1.0 - a) + self.veil.1, from.1 * (1.0 - a));
    }
    /// Draw from here on as large as the panel is by now, and this far away from its place.
    fn place(&mut self, x: f32, y: f32) {
        let ((c, k), d) = (self.fit, self.drift);
        self.g.shifted(c, k, (x * k + d.0, y * k + d.1));
    }
    /// What is in a panel grows with it, out of the edge the panel hangs on. Otherwise the edge would cut through it on
    /// the way. One that is wide from the beginning uncovers it as well, or it would be a stamp in the middle of an empty box.
    fn grown(&mut self, from: (f32, f32), now: f32, whole: f32, p: f32) {
        self.fit = (from, if p >= 1.0 && now >= whole { 1.0 } else { (now / whole).min(lerp(0.55, 1.0, p)).clamp(0.2, 1.0) });
    }
    /// The same for what lies over the bar itself, and so grows out of the edge of the screen: the song and the switcher. Beside an
    /// upright bar it grows out of the bar like everything else.
    fn grown_over(&mut self, now: f32, whole: f32, p: f32) {
        let (bar, screen) = (self.bar_at, self.screen());
        let middle = bar.length(screen) / 2.0;
        if bar.upright() {
            self.grown(self.anchor(), now, whole, p);
        } else {
            let out = (self.prefs.bar_height + self.pill_d.x) / SONG.1;
            self.grown(bar.point(screen, middle, self.lift()), now, whole, out);
        }
    }
    fn whole(&mut self) {
        (self.fit, self.drift) = (((0.0, 0.0), 1.0), (0.0, 0.0));
        self.g.alpha = 1.0;
        self.g.straight();
    }
    pub fn name(&self, id: &str) -> String {
        if let Some(name) = crate::shell::stack::title(id) {
            return name;
        }
        self.apps.name(id).map(str::to_owned).or_else(|| self.called.get(id).cloned()).unwrap_or_else(|| stem(id))
    }
    /// The icon of an app, in the look that was chosen for them.
    fn picture(&mut self, id: &str, r: Rect) {
        if crate::shell::stack::mine(id) {
            return self.end_picture(id, r);
        }
        let dress = self.dress();
        if !self.icons.get(id).and_then(Option::as_ref).is_some_and(|k| self.g.dressed(k, r, dress)) {
            self.letter(id, r);
        }
    }
    /// The picture of a file is what it is, not a sign for a program: it stays as it is in every look.
    fn file_picture(&mut self, id: &str, r: Rect) {
        if let Some(b) = self.icons.get(id).and_then(Option::as_ref).and_then(|k| self.g.kept(k)) {
            return self.g.image(b, r);
        }
        self.letter(id, r);
    }
    /// What the icons wear now, what they wore before, and how far the one has turned into the other.
    fn dress(&self) -> (Dress, Dress, f32) {
        (self.icon_dress.0, self.icon_dress.1, self.tint.x)
    }
    /// For a program whose picture is not there: the first letter of its name.
    fn letter(&mut self, id: &str, r: Rect) {
        let t = self.theme;
        self.g.fill(r, r.w * 0.28, t.higher);
        let first = self.name(id).chars().next().unwrap_or(' ').to_uppercase().to_string();
        self.g.text(&first, r, r.h * 0.44, 600, t.dim, Centre);
    }

    /// A text that turns into the next one instead of being replaced. `news`: whether this change is worth it; a
    /// window that counts in its title is not.
    #[allow(clippy::too_many_arguments)]
    fn turning(&mut self, key: &'static str, s: &str, news: bool, r: Rect, size: f32, weight: u32, c: Colour, align: Align) {
        let w = self.swaps.entry(key).or_insert_with(|| Swap::new(s));
        if news {
            w.to(s);
        } else if w.now != s {
            w.now = s.into();
        }
        let (t, was) = (w.t.x, w.was.clone());
        let a = self.g.alpha;
        if t < 1.0 {
            self.g.alpha = a * smooth(1.0 - t * 1.8);
            self.g.text(&was, r.moved(0.0, -6.0 * t), size, weight, c, align);
        }
        self.g.alpha = a * smooth(t * 1.6 - 0.6);
        self.g.text(s, r.moved(0.0, 6.0 * (1.0 - t)), size, weight, c, align);
        self.g.alpha = a;
    }
    /// The same for a clock: only the digits that change turn over. Says how wide it is.
    fn rolling(&mut self, key: &'static str, s: &str, r: Rect, size: f32, weight: u32, c: Colour) -> f32 {
        let w = self.swaps.entry(key).or_insert_with(|| Swap::new(s));
        w.to(s);
        let (t, was) = (w.t.x, w.was.clone());
        if t >= 1.0 || was.chars().count() != s.chars().count() {
            self.g.text(s, r, size, weight, c, Left);
            return self.g.width(s, size, weight);
        }
        let a = self.g.alpha;
        let mut x = r.x;
        for (o, n) in was.chars().zip(s.chars()) {
            let (o, n) = (o.to_string(), n.to_string());
            let w = self.g.width(&n, size, weight);
            let b = rect(x, r.y, w + 2.0, r.h);
            if o == n {
                self.g.text(&n, b, size, weight, c, Left);
            } else {
                self.g.alpha = a * smooth(1.0 - t * 1.7);
                self.g.text(&o, b.moved(0.0, -size * 0.7 * t), size, weight, c, Left);
                self.g.alpha = a * smooth(t * 1.7 - 0.7);
                self.g.text(&n, b.moved(0.0, size * 0.7 * (1.0 - t)), size, weight, c, Left);
                self.g.alpha = a;
            }
            x += w;
        }
        x - r.x
    }
    /// The picture of the song; a new one comes up through the old one.
    fn art(&mut self, r: Rect, radius: f32, note: f32) {
        let t = self.theme;
        let (a, p) = (self.g.alpha, smooth(self.cover_in.x));
        let blank = |s: &mut Self| {
            s.g.fill(r, radius, t.raised);
            s.g.icon(i::NOTE, r.middle(), note, t.dim);
        };
        if p < 1.0 {
            match &self.cover_was {
                Some(b) => self.g.cover(b, r, radius),
                None => blank(self),
            }
        }
        self.g.alpha = a * p;
        match &self.cover {
            Some(b) => self.g.cover(b, r, radius),
            None => blank(self),
        }
        self.g.alpha = a;
    }
    fn round_button(&mut self, id: Id, r: Rect, glyph: char, size: f32, strong: bool, live: bool) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        let (back, ink) = if strong { (t.accent, t.on_accent) } else { (t.raised.mix(t.higher, hot), t.text) };
        let round = lerp(if strong { 16.0 } else { r.h / 2.0 }, 11.0, down);
        self.g.fill(r.inset(-down * 2.0, 0.0), round, back);
        let was = self.g.alpha;
        self.g.alpha *= if live { 1.0 } else { 0.4 };
        self.g.icon(glyph, r.middle(), size, ink);
        self.g.alpha = was;
        if live {
            self.spot(&id, r);
        }
    }
    /// The far end of the bar, where quick settings and notifications hang, as they are now, with `into` of the bar and a little
    /// more than the frame beyond the end.
    fn end_hanging(&self, into: f32) -> Rect {
        let (long, screen) = (self.quick_w.x, self.screen());
        let gone = self.gone_with(2);
        self.strip(self.bar_at.length(screen) - self.side.x - long, long + 34.0, self.bar() - into, self.quick_d.x + into).moved(gone.0, gone.1)
    }
    /// What is in them grows out of that corner. `whole`: how wide it all is.
    fn grown_end(&mut self, whole: f32, p: f32) {
        let (bar, screen) = (self.bar_at, self.screen());
        let now = if bar.upright() { self.quick_d.x } else { self.quick_w.x };
        self.grown(bar.point(screen, bar.length(screen) - self.side.x, self.bar()), now, whole, p);
        self.drift = self.gone_with(2);
    }
    /// Where what hangs on the bar grows from: the middle of its inner side.
    fn anchor(&self) -> (f32, f32) {
        self.bar_at.point(self.screen(), self.bar_at.length(self.screen()) / 2.0, self.bar())
    }
    /// How wide what hangs from the pill is by now.
    fn hung_wide(&self) -> f32 {
        if self.bar_at.upright() {
            self.pill_d.x
        } else {
            self.pill_w.x
        }
    }
    /// How far from the top of its box what is in a panel begins: `near` below a bar at the top, `far` above one at the bottom, and
    /// between the two beside an upright one.
    pub(crate) fn pad(&self, near: f32, far: f32) -> f32 {
        match self.bar_at {
            Side::Top => near,
            Side::Bottom => far,
            _ => (near + far) / 2.0,
        }
    }
    fn speaker(&self) -> char {
        if self.sound.out.muted || self.sound.out.volume < 0.005 {
            i::MUTE
        } else if self.sound.out.devices.iter().any(|d| d.headphones && d.id == self.sound.out.device) {
            i::HEADPHONES
        } else {
            i::VOLUME[(self.sound.out.volume * 3.0).ceil().clamp(1.0, 3.0) as usize]
        }
    }
}
