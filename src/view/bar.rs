//! The bar: the mark, the desktops, the pill with the time and the music around it, and what is on at the far end. It is laid out as
//! so far along it and so far across, and so stands at any side of the screen. An upright one has a pill of its own, with one thing
//! above the other. Where it is three pieces, the start, the pill and the far end each come and go by themselves.
use super::crowd::Step;
use super::*;
use crate::base::date::{clock, clock_parts, DAYS, MONTHS};
use crate::base::music::{Form, BESIDE};
use crate::prefs::BarShape;
use std::f32::consts::TAU;

/// Room for one picture at the far end.
const SEAT: f32 = 34.0;
/// The arc of a ring: how far out, and how thick.
const ARC: f32 = 10.5;
const THICK: f32 = 2.5;
/// Pictures until what Windows shows over ours can go.
const LINGER: u32 = 3;

impl Shell {
    /// So far along the bar and so far across it from the edge of the screen, this long and this thick.
    pub(super) fn strip(&self, a: f32, long: f32, o: f32, thick: f32) -> Rect {
        self.bar_at.rect(self.screen(), a, long, o, thick)
    }
    /// The same, in the middle of the bar.
    pub(super) fn seat(&self, a: f32, long: f32, thick: f32) -> Rect {
        self.strip(a, long, self.lift() + (self.prefs.bar_height - thick) / 2.0, thick)
    }
    /// The middle of the bar, this far along it.
    pub(super) fn centre(&self, a: f32) -> (f32, f32) {
        self.bar_at.point(self.screen(), a, self.lift() + self.prefs.bar_height / 2.0)
    }
    /// How thick what lies behind a picture is: thinner on a low bar, or it would touch its edges.
    pub(super) fn lit(&self, most: f32) -> f32 {
        most.min(self.prefs.bar_height - 6.0)
    }
    /// How large a button is that is lit. On a piece that floats it has a good deal of air around it, or it would seem to be cut off where
    /// the piece ends in a round.
    pub(super) fn button(&self) -> f32 {
        if self.style.bar.floats() {
            SEAT.min(self.prefs.bar_height - 12.0)
        } else {
            self.lit(SEAT)
        }
    }
    #[cfg(feature = "tour")]
    pub fn button_size(&self) -> f32 {
        self.button()
    }
    /// From the end of the bar to what stands first and to what stands last: more on a piece, whose end is round.
    fn ends_at(&self) -> (f32, f32) {
        if self.style.bar.floats() {
            // What stands there has its middle in the middle of the round end.
            let air = self.side.x + (self.prefs.bar_height - SEAT) / 2.0;
            (air, air)
        } else {
            (11.0, 9.0)
        }
    }
    /// From here on is drawn on this piece of the bar, which may be on its way. Says what has been written down so far.
    fn on_piece(&mut self, piece: usize, flow: f32) -> usize {
        let (up, (dx, dy)) = (self.piece_up(piece, flow), self.bar_at.inward());
        self.g.shifted((0.0, 0.0), 1.0, (dx * up, dy * up));
        // While a piece grows or shrinks, its words stay inside it.
        if self.style.bar == BarShape::Islands && piece != 1 && self.piece_moving(piece) {
            let (a, b) = self.pieces_along()[piece];
            let r = self.strip(a, b - a, self.lift(), self.prefs.bar_height);
            self.g.clip(r, self.prefs.bar_height / 2.0);
        }
        self.spots.len()
    }
    fn piece_moving(&self, piece: usize) -> bool {
        match piece {
            0 => self.style.first.moving(),
            _ => self.quick_w.moving() && self.quick_d.x == 0.0 || self.style.last.moving(),
        }
    }
    /// A piece that is on its way out takes no clicks.
    fn off_piece(&mut self, piece: usize, spots: usize) {
        if self.style.bar == BarShape::Islands {
            if piece != 1 && self.piece_moving(piece) {
                self.g.unclip();
            }
            if self.style.there[piece].goal == 0.0 {
                self.spots.truncate(spots);
            }
        }
    }
    /// The part of a box in the bar that lies in the middle of the bar, to be painted by itself.
    pub(super) fn within_bar(&self, r: Rect) -> Rect {
        let (a, long) = if self.bar_at.upright() { (r.y, r.h) } else { (r.x, r.w) };
        self.seat(a, long, self.lit(30.0))
    }
    /// `flow`: how far the bar has come from its side.
    pub(super) fn draw_bar(&mut self, flow: f32) {
        let seen = self.veil.0;
        let up = self.piece_up(1, flow);
        if seen < 0.01 {
            if self.beams() {
                // Nothing may be left hanging in the air.
                self.veil.0 = 0.0;
                self.sway(up);
            }
            return;
        }
        self.g.alpha = seen;
        let upright = self.bar_at.upright();
        let c = self.bar_at.length(self.screen()) / 2.0;
        let isles = self.style.bar == BarShape::Islands;
        let (begin, _) = self.ends_at();
        let high = self.prefs.bar_height;

        // What stands at the start, and where it ends.
        let spots = self.on_piece(0, flow);
        let mut end = begin - 10.0;
        if self.prefs.mark {
            self.logo(begin);
            end = begin + 34.0;
        }
        let desktops = self.prefs.desktops && !self.crowd.without(Step::Desktops);
        if desktops {
            end = self.dots(if self.prefs.mark { begin + 44.0 } else { begin });
        }

        // The window in front. It keeps clear of the music. An upright bar has no room for words like that.
        self.plate = Rect::default();
        // What stands beside the pill needs its room; the light only lies behind.
        let beside = self.prefs.music.form().is_some_and(|f| f != Form::Aurora);
        let mut first = end;
        if !upright {
            let from = end + 16.0;
            if isles {
                // As long as the words, and no longer than there is room for before the middle one.
                let title = self.title();
                let words = if title.is_empty() { 0.0 } else { self.g.width(&title, 13.0, 500).ceil() + 2.0 };
                let wide = words.min((c - self.island_w / 2.0 - from - 40.0).min(420.0)).max(0.0);
                self.plate = self.strip(from, wide, self.lift(), high);
                if wide > 0.0 {
                    first = from + wide;
                }
            } else {
                let waves = lerp(40.0, BESIDE + 36.0, if beside { self.music_in.x } else { 0.0 });
                self.plate = self.strip(from, (c - self.island_w / 2.0 - end - waves).clamp(0.0, 420.0), self.lift(), high);
            }
            self.headline();
        }
        self.off_piece(0, spots);
        if isles {
            let empty = !self.prefs.mark && !desktops && self.plate.w == 0.0;
            // The desktops have a pill of their own that ends as the mark begins; words want more air.
            let air = if self.plate.w > 0.0 { 14.0 } else { 6.0 };
            let long = if empty { 0.0 } else { (first - self.side.goal + air).round() };
            if (long - self.style.first.goal).abs() > 0.5 {
                self.style.first.go(long);
                self.settle();
                self.touch();
            }
        }

        let spots = self.on_piece(1, flow);
        self.island();
        self.off_piece(1, spots);

        let spots = self.on_piece(2, flow);
        let status = self.status();
        self.off_piece(2, spots);
        if isles {
            let long = (self.bar_at.length(self.screen()) - self.side.goal - status + 10.0).round();
            if (long - self.style.status).abs() > 0.5 {
                self.style.status = long;
                self.settle();
                self.touch();
            }
        }

        // Is there still air on both sides of the middle?
        let half = self.island_w / 2.0 + super::super::shell::style::MIDDLE_AIR;
        self.crowd.wants(self.wanted_in_bar());
        if self.crowd.see(c - half - end, status - (c + half)) {
            self.settle();
            self.touch();
        }

        let clear = match (upright, self.prefs.title) {
            (true, _) => 10.0,
            (false, true) => 76.0,
            (false, false) => 16.0,
        };
        // All along the bar it begins where the words of the title end, the old ones too while they turn over.
        let titled = !upright && self.prefs.title && self.prefs.reaches();
        let words = titled.then(|| {
            let now = self.title();
            let was = self.swaps.get("title").filter(|s| s.t.moving()).map(|s| s.was.clone()).unwrap_or_default();
            let wide = self.g.width(&now, 13.0, 500).max(self.g.width(&was, 13.0, 500)).min(self.plate.w);
            if wide > 0.0 {
                wide + 14.0
            } else {
                0.0
            }
        });
        self.sea = (words.map_or(end + clear, |w| self.plate.x + w), status - 6.0);
        if isles {
            // The music stays on the middle piece, which has made itself long enough for it.
            let [(_, a), (l, r), (b, _)] = self.pieces_along();
            self.sea = ((a + 8.0).max(l + 8.0), (b - 8.0).min(r - 8.0));
        }
        self.on_piece_of_music(flow);
        if self.beams() {
            self.sway(up);
        } else {
            self.music();
        }
        self.whole();
    }
    /// The music rides on the middle piece.
    fn on_piece_of_music(&mut self, flow: f32) {
        let (up, (dx, dy)) = (self.piece_up(1, flow), self.bar_at.inward());
        self.g.shifted((0.0, 0.0), 1.0, (dx * up, dy * up));
    }

    /// The mark opens the search.
    fn logo(&mut self, a: f32) {
        let t = self.theme;
        let r = self.seat(a, 34.0, 34.0);
        let (hot, down) = self.feel(&Id::Logo);
        let on = self.start_in.x;
        let s = self.button();
        self.g.fill(r.centred(s, s).inset(down * 1.5, down * 1.5), if self.style.bar.floats() { s / 2.0 } else { lerp(s / 2.0, 11.0, on) }, t.raised.faint(hot).mix(t.accent, on));
        self.g.mark(r.inset(8.5 + down, 8.5 + down), t.accent.mix(t.on_accent, on));
        // To the very end of the bar, which on a piece is not the end of the screen.
        let from = self.lift();
        self.spot(&Id::Logo, self.strip(from, a + 38.0 - from, 0.0, self.bar()));
    }
    /// Desktops, and one more that does not exist yet. The pill grows for a new one. Says where it ends.
    /// All that how long the things in the bar are depends on, as one number.
    fn wanted_in_bar(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let p = &self.prefs;
        let mut h = DefaultHasher::new();
        let on = [
            p.mark,
            p.desktops,
            p.title,
            p.date,
            p.seconds,
            p.meters,
            p.memory,
            p.load_percent,
            p.graphics,
            p.traffic,
            p.weather,
            p.network,
            p.sound,
            p.bell,
            p.battery,
            p.percent,
            p.language,
            p.mic,
        ];
        let more = (p.bar_shape as u8, p.dated as u8, self.clock24, self.bar_at as u8, p.bar_height.to_bits(), p.frame.to_bits(), self.desks.0);
        (on, more, self.g.w.to_bits(), self.g.h.to_bits()).hash(&mut h);
        h.finish()
    }
    fn dots(&mut self, x: f32) -> f32 {
        let t = self.theme;
        const STEP: f32 = 28.0;
        let n = self.desks.0;
        let many = self.anim(&Id::NewDesk, 2, n as f32, false);
        let long = (many + 1.0) * STEP + 4.0;
        self.g.fill(self.seat(x, long, 28.0), 14.0, t.raised);
        let at = |i: f32| x + 2.0 + i * STEP + STEP / 2.0;
        let (a, b) = (self.lead.x.min(self.trail.x), self.lead.x.max(self.trail.x));
        self.g.fill(self.seat(at(a) - 10.0, at(b) - at(a) + 20.0, 20.0), 10.0, t.accent);
        for i in 0..n {
            let id = Id::Desk(i);
            let (hot, _) = self.feel(&id);
            let near = 1.0 - (at(i as f32) - at((a + b) / 2.0)).abs().min(STEP) / STEP;
            let s = (7.0 + hot * 2.5) * (many - i as f32).clamp(0.0, 1.0);
            self.g.fill(self.seat(at(i as f32) - s / 2.0, s, s), s / 2.0, t.dim.mix(t.on_accent, near));
            self.spot(&id, self.strip(at(i as f32) - STEP / 2.0, STEP, 0.0, self.bar()));
        }
        let (hot, _) = self.feel(&Id::NewDesk);
        self.g.icon(i::PLUS, self.centre(at(many)), 10.0 + hot * 2.0, t.dim.mix(t.text, hot));
        self.spot(&Id::NewDesk, self.strip(at(many) - STEP / 2.0, STEP, 0.0, self.bar()));
        x + long
    }

    /// Does Windows show the music? For pictures of the shell it has to be painted.
    pub fn beams(&self) -> bool {
        (!self.discreet || self.humming_only) && self.g.back.beams()
    }
    /// From the middle of the bar to where the music begins. A panel that hangs below a lying bar is as long as the pill there; one
    /// beside an upright bar takes none of it.
    pub(super) fn pill_half(&self) -> f32 {
        if self.style.bar == BarShape::Islands {
            // The middle piece is as long as the music; its words are not.
            self.island_w / 2.0 + 6.0
        } else if self.bar_at.upright() {
            self.island_w / 2.0
        } else {
            self.pill_w.x.max(self.island_w) / 2.0
        }
    }

    /// The pill with the time, and the timer in it while one runs.
    pub(super) fn island(&mut self) {
        if self.bar_at.upright() {
            return self.island_upright();
        }
        const SIZES: (f32, f32) = (16.0, 13.5);
        let t = self.theme;
        let c = self.g.w / 2.0;
        let today = self.today();
        // With seconds, they and what follows them are written apart: a second that goes by is not worth a movement.
        let (now, secs, noon) = if self.prefs.seconds { clock_parts(self.now, self.clock24) } else { (clock(self.now, self.clock24), String::new(), String::new()) };
        let date = if self.prefs.date && !self.crowd.without(Step::Date) { self.prefs.dated.write(today) } else { String::new() };
        let main = self.g.width(&now, SIZES.0, 700);
        let ticks = if secs.is_empty() { 0.0 } else { self.g.width(&secs, SIZES.0, 700) };
        let after = if noon.is_empty() { 0.0 } else { self.g.width(&noon, SIZES.0, 700) };
        let a = main + ticks + after;
        let b = if date.is_empty() { 0.0 } else { self.g.width(&date, SIZES.1, 500) + 9.0 };
        let playing = self.track.as_ref().is_some_and(|t| t.playing);
        // Everything keeps its place in the middle while the picture of the song comes and goes.
        let art = self.anim(&Id::Play, 7, playing as u8 as f32, false) * (1.0 - self.home_in.x);
        let tick = self.planner.drawn.0.clone();
        let c_tick = tick.as_ref().map_or(0.0, |k| self.tick_width(k));
        if tick.is_some() {
            self.planner.faded = tick.clone();
        }
        // What begins soon stands beside the date.
        let near = self.diary.near.as_ref().filter(|_| !self.crowd.without(Step::Soon)).map(|n| n.0.clone()).unwrap_or_default();
        let soon = if near.is_empty() { 0.0 } else { self.g.width(&near, SIZES.1, 600).ceil() + 14.0 };
        let goal = (playing as u8 as f32 * 32.0 + a + b + soon + c_tick + 32.0).round();
        if (goal - self.island_w).abs() > 0.5 {
            self.island_w = goal;
            self.settle();
        }
        let was = self.g.alpha;
        self.g.alpha = was * (1.0 - self.song_in.x.max(self.switch_in.x) * 2.2).max(0.0);
        let shown = self.g.alpha;
        // It makes room and gives it back in one glide, also when it needs a digit less.
        let room = self.anim(&Id::Tick, 2, c_tick / 100.0, false) * 100.0;
        if room == 0.0 {
            self.planner.faded = None;
        }
        let wide = art * 32.0 + a + b + soon + room + 32.0;
        let r = self.seat(c - wide / 2.0, wide, self.lit(34.0));
        let (hot, down) = self.feel(&Id::Island);
        self.g.fill(r.inset(down * 2.0, down * 1.5), 17.0, t.raised.faint(hot * (1.0 - self.home_in.x)));
        let x = r.x + 16.0;
        let (cy, tall) = (r.cy(), self.bar());
        // The whole height of the bar, for words that are set by their middle.
        let words = |x: f32, w: f32| rect(x, cy - tall / 2.0, w, tall);
        // Only once there is room for it, or it would lie on the time.
        let seen = (art * 2.0 - 1.0).max(0.0);
        if seen > 0.01 {
            self.g.alpha = shown * seen;
            let s = 24.0 * lerp(0.6, 1.0, seen);
            self.art(rect(x + 6.0 - s / 2.0, cy - s / 2.0, s, s), 8.0, 13.0);
            self.g.alpha = shown;
        }
        let x = x + art * 32.0;
        self.rolling("clock", &now, words(x, main + 2.0), SIZES.0, 700, t.text);
        self.g.text(&secs, words(x + main, ticks + 2.0), SIZES.0, 700, t.text, Left);
        self.g.text(&noon, words(x + main + ticks, after + 2.0), SIZES.0, 700, t.text, Left);
        if !date.is_empty() {
            // On the same line as the clock, not in the same middle: they are read as one.
            self.turning("date", &date, true, words(x + a + 9.0, b + 2.0).moved(0.0, (SIZES.0 - SIZES.1) * 0.35), SIZES.1, 500, t.dim, Left);
        }
        self.clock_box = r;
        self.spot(&Id::Island, self.strip(r.x, r.w, 0.0, if self.song_in.goal > 0.0 { self.lift() + SONG.1 } else { self.bar() }));
        if !near.is_empty() {
            let at = words(x + a + b + 14.0, soon - 14.0).moved(0.0, (SIZES.0 - SIZES.1) * 0.35);
            self.g.fill(rect(at.x - 8.0, cy - 1.5, 3.0, 3.0), 1.5, t.accent);
            let (hot, _) = self.feel(&Id::NearEvent);
            self.g.text(&near, Rect { w: at.w + 2.0, ..at }, SIZES.1, 600, t.accent.mix(t.text, hot), Left);
            self.spot(&Id::NearEvent, self.strip(at.x - 6.0, at.w + 8.0, 0.0, self.bar()));
        }
        if let Some(k) = self.planner.faded.clone() {
            let from = x + a + b + soon;
            let wide = self.tick_width(&k);
            self.g.alpha = shown * smooth(room / wide * 2.0 - 1.0);
            self.draw_tick(&k, from, cy);
            if tick.is_some() {
                self.planner.seat = self.seat(from + 8.0, wide - 6.0, self.lit(30.0));
                self.spot(&Id::Tick, self.strip(from + 8.0, wide - 2.0, 0.0, self.bar()));
            }
        }
        self.g.alpha = was;
    }

    /// The same, standing: the song's picture, the hour above the minutes, the seconds and the half of the day below them if they are
    /// shown, then the day and the month, and the timer in the same way.
    fn island_upright(&mut self) {
        /// Air at both ends, a line of the time, of what follows it, and of the timer.
        const AIR: f32 = 12.0;
        const LINE: f32 = 19.0;
        const SMALL: f32 = 15.0;
        const COUNT: f32 = 16.0;
        let t = self.theme;
        let c = self.g.h / 2.0;
        let today = self.today();
        let (now, secs, noon) = if self.prefs.seconds { clock_parts(self.now, self.clock24) } else { (clock(self.now, self.clock24), String::new(), String::new()) };
        // Without seconds the half of the day still comes written after the minutes.
        let (time, noon) = match now.split_once(' ') {
            Some((time, half)) => (time.to_string(), half.to_string()),
            None => (now, noon.trim().to_string()),
        };
        let (hour, minute) = time.split_once(':').map_or((time.as_str(), ""), |p| p);
        let secs = secs.trim_start_matches(':');
        let date = (self.prefs.date && !self.crowd.without(Step::Date)).then(|| {
            let (day, month) = (DAYS[today.weekday()], &MONTHS[today.m as usize - 1][..3]);
            // The day and the month, or the day of the week and the day, as the date is written when it is lying.
            if self.prefs.dated == crate::prefs::Dated::Day {
                (day.to_string(), today.d.to_string())
            } else {
                (today.d.to_string(), month.to_string())
            }
        });
        let playing = self.track.as_ref().is_some_and(|t| t.playing);
        let art = self.anim(&Id::Play, 7, playing as u8 as f32, false) * (1.0 - self.home_in.x);
        let tick = self.planner.drawn.0.clone();
        let tall = |k: &crate::planner::Tick| 26.0 + k.text.split(':').count() as f32 * COUNT;
        let c_tick = tick.as_ref().map_or(0.0, tall);
        if tick.is_some() {
            self.planner.faded = tick.clone();
        }
        let a = LINE * 2.0 + if secs.is_empty() { 0.0 } else { LINE } + if noon.is_empty() { 0.0 } else { SMALL };
        let b = if date.is_some() { 8.0 + 17.0 + SMALL } else { 0.0 };
        let goal = (playing as u8 as f32 * 30.0 + a + b + c_tick + 2.0 * AIR).round();
        if (goal - self.island_w).abs() > 0.5 {
            self.island_w = goal;
            self.settle();
        }
        let room = self.anim(&Id::Tick, 2, c_tick / 100.0, false) * 100.0;
        if room == 0.0 {
            self.planner.faded = None;
        }
        let long = art * 30.0 + a + b + room + 2.0 * AIR;
        let r = self.seat(c - long / 2.0, long, self.lit(34.0));
        let (hot, down) = self.feel(&Id::Island);
        self.g.fill(r.inset(down * 1.5, down * 2.0), 17.0, t.raised.faint(hot * (1.0 - self.home_in.x)));
        let cx = r.cx();
        let shown = self.g.alpha;
        let mut y = r.y + AIR;
        let seen = (art * 2.0 - 1.0).max(0.0);
        if seen > 0.01 {
            self.g.alpha = shown * seen;
            let s = 24.0 * lerp(0.6, 1.0, seen);
            self.art(rect(cx - s / 2.0, y + 11.0 - s / 2.0, s, s), 8.0, 13.0);
            self.g.alpha = shown;
        }
        y += art * 30.0;
        // Digits are all as wide, so what turns over stays in the middle.
        let line = |y: f32, tall: f32| rect(r.x - 4.0, y, r.w + 8.0, tall);
        for (key, words) in [("hours", hour), ("clock", minute)] {
            let w = self.g.width(words, 16.0, 700);
            self.rolling(key, words, rect(cx - w / 2.0, y, w + 2.0, LINE), 16.0, 700, t.text);
            y += LINE;
        }
        if !secs.is_empty() {
            self.g.text(secs, line(y, LINE), 16.0, 700, t.dim, Centre);
            y += LINE;
        }
        if !noon.is_empty() {
            self.g.text(&noon, line(y, SMALL), 11.5, 600, t.dim, Centre);
            y += SMALL;
        }
        if let Some((above, below)) = date {
            self.turning("date", &above, true, line(y + 8.0, 17.0), 13.5, 600, t.text, Centre);
            self.g.text(&below, line(y + 25.0, SMALL), 11.5, 500, t.dim, Centre);
            y += b;
        }
        self.clock_box = r;
        self.spot(&Id::Island, self.strip(r.y, r.h, 0.0, self.bar()));
        if let Some(k) = self.planner.faded.clone() {
            let wide = tall(&k);
            self.g.alpha = shown * smooth(room / wide * 2.0 - 1.0);
            self.tick_ring(&k, (cx, y + 16.0));
            let ink = if k.done {
                t.accent
            } else if k.paused {
                t.dim
            } else {
                t.text
            };
            for (n, part) in k.text.split(':').enumerate() {
                self.g.text(part, line(y + 26.0 + n as f32 * COUNT, COUNT), 13.0, 600, ink, Centre);
            }
            if tick.is_some() {
                self.planner.seat = self.seat(y + 4.0, wide - 4.0, self.lit(30.0));
                self.spot(&Id::Tick, self.strip(y + 4.0, wide - 4.0, 0.0, self.bar()));
            }
        }
        self.g.alpha = shown;
    }

    pub(super) fn headline(&mut self) {
        let title = self.title();
        let new = std::mem::replace(&mut self.titled, self.before) != self.before;
        self.turning("title", &title, new, self.plate, 13.0, 500, self.theme.dim, Left);
    }
    /// Says where it begins.
    fn status(&mut self) -> f32 {
        /// What stands at the far end.
        #[derive(Clone, Copy)]
        enum Seat {
            /// A picture that opens a page of quick settings.
            Page(Page, char),
            Battery(crate::os::battery::Battery),
            Tongue,
            /// Somebody listens or looks.
            Dot,
            Quit,
        }
        let t = self.theme;
        let n = &self.net;
        let net = if !n.online {
            i::OFFLINE
        } else if n.wireless {
            i::WIFI[(n.bars.clamp(1, 4) - 1) as usize]
        } else {
            i::CABLE
        };
        let (blue, online) = (n.bluetooth == Some(true), net);
        let mut seats: Vec<(Seat, f32)> = vec![];
        if self.tongues_shown() {
            seats.push((Seat::Tongue, SEAT));
        }
        if self.prefs.mic && !(self.items.mic.is_empty() && self.items.camera.is_empty()) {
            seats.push((Seat::Dot, super::items::DOT));
        }
        if self.prefs.network {
            seats.push((Seat::Page(Page::Net, online), SEAT));
            if blue {
                seats.push((Seat::Page(Page::Blue, i::BLUETOOTH), SEAT));
            }
        }
        if self.prefs.sound {
            seats.push((Seat::Page(Page::Sound, self.speaker()), SEAT));
        }
        if let Some(b) = self.items.battery.filter(|_| self.prefs.battery) {
            let long = self.battery_long();
            seats.push((Seat::Battery(b), long));
        }
        // Being quiet is said whatever is chosen, or one would wonder why nothing comes.
        if self.prefs.quiet {
            seats.push((Seat::Page(Page::News, i::QUIET), SEAT));
        } else if self.prefs.bell && (self.whole.on || !self.whole.news.is_empty()) {
            seats.push((Seat::Page(Page::News, i::BELL), SEAT));
        }
        // This one stays whatever is chosen: it is the way back to the settings.
        let main = seats.len();
        seats.push((Seat::Page(Page::Main, i::SLIDERS), SEAT));
        seats.push((Seat::Quit, SEAT));
        let long = self.bar_at.length(self.screen());
        let (_, last) = self.ends_at();
        let left = long - last - seats.iter().map(|s| s.1).sum::<f32>();
        // Where each begins along the bar.
        let starts: Vec<f32> = seats.iter().scan(left, |at, s| Some(std::mem::replace(at, *at + s.1))).collect();
        // The light under them glides to the page that is open. The page behind the arrow has its own light on the arrow.
        let on = self.quick_in.x * (1.0 - self.anim(&Id::Status(Page::Tray), 4, (self.page == Page::Tray) as u8 as f32, true));
        let here = seats.iter().position(|s| matches!(s.0, Seat::Page(p, _) if p == self.page)).unwrap_or(main);
        let goal = starts[here] + SEAT / 2.0;
        if on < 0.02 {
            self.tab.set(goal);
        } else if self.tab.goal != goal {
            self.tab.go(goal);
            self.touch();
        }
        let tab = self.tab.x;
        let high = self.button();
        let id = |s: &Seat| match s {
            Seat::Page(page, _) => Id::Status(*page),
            Seat::Battery(_) => Id::Battery,
            Seat::Tongue => Id::Tongue,
            Seat::Dot => Id::Listening,
            Seat::Quit => Id::Quit,
        };
        for (k, (seat, wide)) in seats.iter().enumerate() {
            let (hot, down) = self.feel(&id(seat));
            // As large as it is when it is lit; what is longer than one picture has its own length.
            let long = if *wide == SEAT && self.style.bar.floats() { high } else { wide - 2.0 };
            let behind = self.seat(starts[k] + (wide - long) / 2.0 + down * 1.5, long - down * 3.0, high - down * 3.0);
            let shade = if matches!(seat, Seat::Quit) { t.warn } else { t.raised };
            self.g.fill(behind, 17.0, shade.faint(hot));
        }
        // Above the shade of the pointer, which mostly rests on what was just clicked.
        // On a piece that floats it stays a circle: the last one stands in the round corner, and anything square would reach out of it.
        let (square, wide) = if self.style.bar.floats() { (high / 2.0, high) } else { (lerp(17.0, 11.0, on), SEAT) };
        self.g.fill(self.seat(tab - wide / 2.0, wide, high), square, t.accent.faint(on));
        for (k, (seat, wide)) in seats.into_iter().enumerate() {
            let (x, y) = self.centre(starts[k] + wide / 2.0);
            let mut end = 0.0;
            match seat {
                Seat::Page(page, glyph) => {
                    let near = (1.0 - (starts[k] + wide / 2.0 - tab).abs() / SEAT).clamp(0.0, 1.0) * on;
                    self.g.icon(glyph, (x, y), 16.0, t.text.mix(t.on_accent, near));
                    if page == Page::News {
                        let some = self.anim(&Id::News, 4, (self.whole.unseen > 0) as u8 as f32, false);
                        self.g.fill(rect(x + 7.0 - 3.5 * some, y - 7.0 - 3.5 * some, 7.0 * some, 7.0 * some), 3.5, t.accent.mix(t.on_accent, near));
                    }
                }
                Seat::Quit => {
                    let (hot, _) = self.feel(&Id::Quit);
                    self.g.icon(i::CROSS, (x, y), 12.0, t.text.mix(t.on_accent, hot));
                    end = last - self.lift();
                }
                Seat::Battery(b) => self.draw_battery(b, starts[k], wide),
                Seat::Tongue => self.draw_tongue((x, y)),
                Seat::Dot => self.g.fill(rect(x - 4.0, y - 4.0, 8.0, 8.0), 4.0, t.warn),
            }
            self.spot(&id(&seat), self.strip(starts[k], wide + end, 0.0, self.bar()));
        }
        let mut left = left;
        let wide = self.gauges_wide();
        if wide > 0.0 {
            let x = left - 4.0 - self.rings_shown().max(1) as f32 * 2.0 - wide;
            left = x;
            self.rings = x;
            self.meters(x);
            self.spot(&Id::Load, self.strip(x, wide, 0.0, self.bar()));
        }
        if self.prefs.weather && !self.crowd.without(Step::Weather) {
            let long = self.sky_long();
            left -= long + 2.0;
            self.draw_weather(left, long);
            self.spot(&Id::Weather, self.strip(left, long, 0.0, self.bar()));
        }
        // The pill keeps its place, also when it gets longer for the music. One icon less, for the arrow.
        let least = if self.bar_at.upright() { 120.0 } else { 200.0 };
        let free = left - 6.0 - (long + self.island_w.max(least)) / 2.0 - super::super::shell::style::MIDDLE_AIR;
        let room = Some(((free / super::whole::TRAY).max(0.0) as usize).saturating_sub(1));
        if self.whole.room != room {
            self.whole.room = room;
            self.settle();
        }
        self.draw_tray(left - 6.0)
    }
    /// How many rings were chosen, and how wide they are together.
    fn rings_shown(&self) -> usize {
        (0..3).filter(|k| self.ring_on(*k)).count()
    }
    /// Is the ring of the processor there, that of the memory, or that of the graphics card?
    pub fn ring_on(&self, n: usize) -> bool {
        [self.prefs.meters, self.prefs.memory, self.prefs.graphics][n] && !self.crowd.without(Step::Rings)
    }
    pub fn figures_on(&self) -> bool {
        self.prefs.load_percent && !self.crowd.without(Step::Figures)
    }
    /// The rings, and beside them what goes over the network. Nothing: neither is there.
    pub(super) fn gauges_wide(&self) -> f32 {
        let rings = self.rings_shown();
        let speed = if self.speed_on() { self.speed_long() } else { 0.0 };
        if rings == 0 && speed == 0.0 {
            0.0
        } else {
            rings as f32 * self.ring_step() + 4.0 + speed
        }
    }
    pub fn speed_on(&self) -> bool {
        self.prefs.traffic && !self.crowd.without(Step::Figures)
    }
    /// Room for the longest there is, so that nothing in the bar moves.
    fn speed_long(&self) -> f32 {
        if self.bar_at.upright() {
            38.0
        } else {
            74.0
        }
    }
    /// What goes over the network: in above, out below.
    fn speeds(&mut self, a: f32) {
        let t = self.theme;
        let upright = self.bar_at.upright();
        let (x, y) = self.centre(a + self.speed_long() / 2.0);
        for (n, dy, glyph, ink) in [(self.flowing.0, -6.5, i::ARROW_DOWN, t.accent), (self.flowing.1, 6.5, i::ARROW_UP, t.dim)] {
            let words = crate::os::gauges::short(n, upright);
            if upright {
                self.g.text(&words, rect(x - 19.0, y + dy * 1.1 - 7.0, 38.0, 14.0), 11.0, 600, if dy < 0.0 { t.text } else { t.dim }, Centre);
            } else {
                self.g.icon(glyph, (x - 27.0, y + dy), 8.0, ink);
                self.g.text(&format!("{words}/s"), rect(x - 19.0, y + dy - 7.0, 58.0, 14.0), 11.0, 600, t.text, Left);
            }
        }
    }
    /// From one ring to the next: with room for its figures beside it, or below it where the bar stands upright.
    fn ring_step(&self) -> f32 {
        match (self.figures_on(), self.bar_at.upright()) {
            (false, _) => 30.0,
            (true, false) => 68.0,
            (true, true) => 46.0,
        }
    }
    /// How much it is, beside the ring whose seat begins at `a`. All of it is said in the same room, so that nothing in the bar moves.
    fn figures(&mut self, a: f32, percent: u8) {
        let ink = self.theme.text;
        if self.bar_at.upright() {
            let (x, y) = self.centre(a + 38.0);
            self.g.text(&percent.to_string(), rect(x - 18.0, y - 7.5, 36.0, 15.0), 11.5, 600, ink, Centre);
        } else {
            let (x, y) = self.centre(a + 33.0);
            // At a hundred the sign stands close, so that the figure needs no more room than the others.
            let words = if percent < 100 { format!("{percent} %") } else { format!("{percent}%") };
            self.g.text(&words, rect(x, y - 10.0, 36.0, 20.0), 12.5, 600, ink, Left);
        }
    }
    pub(super) fn meters(&mut self, x: f32) {
        let (hot, _) = self.feel(&Id::Load);
        self.g.fill(self.seat(x, self.gauges_wide(), self.lit(34.0)), 17.0, self.theme.raised.faint(hot));
        let [cpu, memory, graphics] = self.used;
        let glyphs = [(self.ring_on(0), self.cpu.x, i::CHIP, cpu), (self.ring_on(1), self.memory.x, i::MEMORY, memory), (self.ring_on(2), self.graphics.x, i::SCREEN, graphics)];
        for (k, (_, v, glyph, percent)) in glyphs.into_iter().filter(|b| b.0).enumerate() {
            let a = x + k as f32 * self.ring_step();
            self.gauge(self.centre(a + 17.0), v, glyph);
            if self.figures_on() {
                self.figures(a, percent);
            }
        }
        if self.speed_on() {
            self.speeds(x + self.rings_shown() as f32 * self.ring_step() + 2.0);
        }
        self.inked = !self.lent;
    }
    /// A ring that fills up, around a small picture of what it is about.
    fn gauge(&mut self, c: (f32, f32), v: f32, glyph: char) {
        let t = self.theme;
        self.g.ring(rect(c.0 - ARC, c.1 - ARC, ARC * 2.0, ARC * 2.0), ARC, THICK, t.higher);
        if !self.lent {
            let steps = (v.clamp(0.0, 1.0) * 48.0).ceil() as usize;
            let p: Vec<(f32, f32)> = (0..=steps).map(|k| (k as f32 / 48.0).min(v) * TAU).map(|a| (c.0 + a.sin() * ARC, c.1 - a.cos() * ARC)).collect();
            self.g.line(&p, THICK, t.accent);
        }
        self.g.icon(glyph, c, 10.0, t.dim);
    }
    /// May Windows draw the arcs? What it draws for us lies on top of the picture, so only while nothing is over that end of
    /// the bar, while the bar stands where it belongs, and while the arcs stand still in the pictures.
    pub fn lends(&self) -> bool {
        let out =
            [&self.level_d, &self.home_in, &self.song_in, &self.quick_in, &self.start_in, &self.switch_in, &self.news_in, &self.sheet.coming, &self.ending.coming, &self.menu.h];
        self.beams()
            && self.g.back.arcs.is_some()
            && self.open.is_none()
            && self.over.is_none()
            && self.down.is_none()
            && self.bar_in.x == 1.0
            && self.rise.x == 1.0
            && self.style.there[2].x == 1.0
            && !self.cpu.moving()
            && !self.memory.moving()
            && !self.graphics.moving()
            && out.into_iter().all(|s| s.x == 0.0 && !s.moving())
    }
    /// Tell Windows how the arcs stand, while it is the one that draws them. `glide`: from where they are, not at once.
    /// Costs nothing for arcs that have not changed.
    pub fn arcs(&mut self, glide: bool) {
        if !self.lent {
            return;
        }
        let speed = if glide && !self.still { RING * self.prefs.pace } else { 0.0 };
        let (x, k, accent) = (self.rings, self.g.scale, self.theme.accent);
        let all = [(self.ring_on(0), self.cpu.goal), (self.ring_on(1), self.memory.goal), (self.ring_on(2), self.graphics.goal)];
        let places = [0.0, 1.0, 2.0].map(|n| self.centre(x + 17.0 + n * self.ring_step()));
        let Some(arcs) = &self.g.back.arcs else { return };
        let mut seat = 0usize;
        for (n, (shown, v)) in all.into_iter().enumerate() {
            let c = places[seat.min(2)];
            let c = (c.0 * k, c.1 * k);
            seat += shown as usize;
            let _ = arcs.set(n, c, ARC * k, THICK * k, if shown { v } else { 0.0 }, speed);
        }
        let _ = arcs.colour(accent);
    }
    /// After a picture. Where we draw the arcs ourselves again, those of Windows stay as they are until such a picture is
    /// surely on the screen: the same arc twice cannot be seen, none at all can.
    pub(super) fn lend(&mut self) {
        self.arcs(false);
        let on = if self.lent { LINGER } else { self.lingering.saturating_sub(1) };
        if (on > 0) != (self.lingering > 0) {
            if let Some(a) = &self.g.back.arcs {
                let _ = a.show(on > 0);
            }
        }
        self.lingering = on;
    }
}
