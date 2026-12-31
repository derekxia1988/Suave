//! What lives at the lower edge, the dock and the search it turns into, and the level that shows at the right.
use super::*;
use crate::base::verbs::{Deed, Place, Switch, Verb};
use crate::motion::Spring;
use crate::prefs::Marks;
use crate::shell::dock::carry::ghost;
use crate::shell::search::verb_id;
use crate::shell::stack;

impl Shell {
    pub(super) fn draw_dock(&mut self) {
        let mut grown = self.dock_d.x / self.dock_h();
        // Out of the bar the piece comes thin, and its icons once there is room for them.
        if self.stacked() {
            grown = ((grown - 0.4) / 0.6).max(0.0);
        }
        let shown = grown * (1.0 - self.start_in.x * 2.5).max(0.0);
        if shown < 0.01 {
            return;
        }
        let t = self.theme;
        let (dock, screen) = (self.dock_at, self.screen());
        let mid = self.dock_mid();
        // The side of the icons that is towards the edge of the screen, as far out from it. Along the dock and out from its side is
        // how all of it is laid.
        let base = self.dock_off() + 13.0 + self.dock_air();
        let space = self.dock_space();
        // On a body that is seen through, the marks stand on a little of their own.
        let bare = if self.clear_dock() { 1.0 - self.prefs.dock_body } else { 0.0 };
        let at = |a: f32, long: f32, out: f32, deep: f32| dock.rect(screen, a, long, out, deep);
        let hand = self.mouse.map(|m| dock.of(screen, m));
        let clickable = self.dock_d.goal > 0.0 && self.open != Some(Panel::Start);
        let mut label = None;
        self.empty_dock(shown);
        // The one in the hand is drawn last, above the others, where the hand has it, and so is one on its way back.
        let pulled = self.dock.drag.as_ref().filter(|d| d.on).map(|d| (d.app.clone(), d.grab));
        let away = self.pulled_away();
        let mut order: Vec<(crate::shell::Slot, (f32, f32), f32)> = self.slots.clone().into_iter().zip(self.dock_places()).map(|(s, p)| (s, p, base)).collect();
        if let (Some((app, grab)), Some((x, y))) = (&pulled, hand) {
            if let Some(i) = order.iter().position(|o| o.0.id == *app) {
                let mut held = order.remove(i);
                let half = (self.dock_w / 2.0 - 16.0 - self.dock_air() - held.1 .1 / 2.0).max(0.0);
                held.1 .0 = (x - grab).clamp(mid - half, mid + half);
                held.2 = base.max(y - held.1 .1 / 2.0);
                // Well away, it is drawn over everything.
                if !away {
                    order.push(held);
                }
            }
        }
        if let Some(f) = self.dock.flight.as_ref().filter(|f| !f.gone) {
            if let Some(i) = order.iter().position(|o| o.0.id == f.app) {
                let t = smooth(self.dock.flown.x);
                let mut back = order.remove(i);
                let from = dock.of(screen, f.from);
                back.1 .0 = lerp(from.0, back.1 .0, t);
                back.2 = lerp(from.1 - back.1 .1 / 2.0, base, t);
                order.push(back);
            }
        }
        self.g.alpha = smooth(shown);
        self.dock_line(base, |r| r);
        for (slot, (c, size), base) in order {
            let there = slot.there.x;
            if ghost(&slot.id) {
                self.g.alpha = smooth(shown) * smooth(there);
                // It grows from the middle of its place, not from a dot at the foot of it.
                self.kept_place(&slot.id, at(c - size / 2.0, size, base + (self.icon() - size) / 2.0, size));
                continue;
            }
            let task = self.tasks.iter().find(|t| t.id == slot.id).cloned().unwrap_or_default();
            let id = Id::Dock(slot.id.clone());
            let (hot, down) = self.feel(&id);
            let held = pulled.as_ref().is_some_and(|p| p.0 == slot.id);
            let lift = self.anim(&id, 6, held as u8 as f32, true);
            // What is dragged here can be opened with this one.
            let onto = self.dock.carry.as_ref().is_some_and(|c| c.onto.as_ref().is_some_and(|o| o.0 == slot.id && o.1));
            let lit = self.anim(&id, 8, onto as u8 as f32, true);
            let s = size * (1.0 - down * 0.1 + lift * 0.22 + lit * 0.12);
            self.g.alpha = smooth(shown) * smooth(there);
            // An app that asks for attention stands on a plate until somebody looks, and so does one whose windows are out.
            let calls = self.dock.calling(&slot.id).is_some();
            let called = self.anim(&id, 5, calls as u8 as f32, false);
            let out = self.anim(&id, 7, (self.dock.up && self.dock.shown.as_ref().is_some_and(|s| stack::place_of(&s.app) == slot.id)) as u8 as f32, false);
            let plate = at(c - size / 2.0 - 3.0, size + 6.0, base - 3.0, size + 6.0);
            for (seen, colour) in [(out, t.raised), (called, t.held), (lit, t.held)] {
                if seen > 0.01 {
                    let a = self.g.alpha;
                    self.g.alpha = a * seen;
                    self.g.fill(plate, plate.w * 0.28, colour);
                    self.g.alpha = a;
                }
            }
            self.picture(&slot.id, at(c - s / 2.0, s, base - (s - size) / 2.0 + lift * 3.0, s));
            let front = task.windows.contains(&self.before) && !calls;
            let begun = self.starting.as_ref().is_some_and(|a| a.0 == slot.id);
            let open = self.anim(&id, 2, (!task.windows.is_empty() || begun) as u8 as f32, false);
            let on = self.anim(&id, 3, (front || begun) as u8 as f32, false);
            // While an app starts, its mark wanders from side to side until there is a window.
            let busy = self.anim(&id, 4, (begun && task.windows.is_empty()) as u8 as f32, false);
            let open = open.max(called);
            let on = on.max(called);
            let off = (self.wander * 7.0).sin() * 8.0 * busy;
            let ink = t.dim.mix(t.accent, on);
            if self.prefs.marks == Marks::Dots {
                // One for each window, up to three.
                let n = task.windows.len().clamp(1, 3);
                let d = lerp(4.0, 5.0, on) * open;
                if bare > 0.0 && open > 0.01 {
                    let w = (n - 1) as f32 * 8.0 + d + 4.0;
                    self.g.fill(at(c + off - w / 2.0, w, base - 8.0 - d / 2.0, d + 4.0), 5.0, t.body.faint(bare * open * 0.6));
                }
                for k in 0..n {
                    let x = c + off + (k as f32 - (n - 1) as f32 / 2.0) * 8.0;
                    self.g.fill(at(x - d / 2.0, d, base - 6.0 - d / 2.0, d), d / 2.0, ink);
                }
            } else {
                let w = lerp(5.0, 16.0, on) * open * (1.0 - busy * 0.4);
                if bare > 0.0 && open > 0.01 {
                    self.g.fill(at(c + off - w / 2.0 - 2.0, w + 4.0, base - 6.0 - 4.0 * open, 4.0 * open + 4.0), 4.0, t.body.faint(bare * open * 0.6));
                }
                self.g.fill(at(c + off - w / 2.0, w, base - 4.0 - 4.0 * open, 4.0 * open), 2.0, ink);
            }
            if onto {
                label = Some((format!("Open with {}", self.name(&slot.id)), c, base + size, lit, true));
            } else if hot > 0.01 && self.prefs.labels && label.as_ref().is_none_or(|l| !l.4) {
                label = Some((self.name(&slot.id), c, base + size, hot, false));
            }
            if clickable && slot.there.goal > 0.0 {
                // Not past the edge of the screen, where there is no frame under the dock.
                let out = (base - 16.0).max(0.0);
                self.spot(&id, at(c - size / 2.0 - space / 2.0, size + space, out, base + size + 4.0 - out));
            }
        }
        // Not where something else stands, or an icon is in the hand.
        if let Some((name, c, top, hot, _)) = label.filter(|l| !self.dock.up && self.dock.h.x < 8.0 && self.dock.ends.tiles.tiles.is_empty() && (l.4 || pulled.is_none())) {
            let w = self.g.width(&name, 13.0, 600) + 26.0;
            // Beyond the icon, away from the edge; beside it where the dock stands upright. Never past the end of the screen.
            let out = top + 13.0 - (1.0 - hot) * 5.0;
            let long = if dock.upright() { 31.0 } else { w };
            let from = (c - long / 2.0).clamp(8.0, (dock.length(screen) - long - 8.0).max(8.0));
            let r = if dock.upright() { at(from, 31.0, out, w) } else { at(from, w, out, 31.0) };
            self.g.alpha = hot * smooth(shown);
            self.g.fill(r, 13.0, t.lid);
            self.g.text(&name, r, 13.0, 600, t.text, Centre);
        }
        self.whole();
    }

    pub(super) fn draw_start(&mut self) {
        let p = self.start_in.x;
        if p < 0.01 {
            // Once it has flowed away, what was copied is forgotten.
            if self.open != Some(Panel::Start) {
                self.clips = None;
            }
            return;
        }
        let t = self.theme;
        let (dock, screen) = (self.dock_at, self.screen());
        let around = self.around();
        let ((long, deep), mid, lift) = (around.tray, around.mid, self.dock_lift());
        self.g.clip(dock.toward(dock.rect(screen, mid - long / 2.0, long, lift, deep), 34.0), 34.0);
        let spots = self.spots.len();
        let from = (0.0, 6.0);
        let all = self.start_wide();
        self.grown(dock.point(screen, mid, lift), if dock.upright() { deep } else { long }, all, p);
        let whole = self.dock_box_of(all, self.start_h());
        let x = whole.x + APPS_EDGE;
        let w = all - 2.0 * APPS_EDGE;

        let field = rect(x, whole.bottom() - 14.0 - 54.0, w, 54.0);
        self.part(p, 0, from);
        self.g.fill(field, 27.0, t.raised);
        // What can be done with an app takes the place of what was typed.
        let deeds = self.dock.deeds_in.x;
        let shown = self.g.alpha;
        self.g.alpha = shown * (1.0 - deeds * 2.0).max(0.0);
        self.g.icon(i::SEARCH, (field.x + 27.0, field.cy()), 17.0, t.dim);
        let text = rect(field.x + 52.0, field.y, field.w - 76.0, field.h);
        let q = self.query.clone();
        let caret = self.g.width(q.before(q.caret), 17.0, 500);
        // What is longer than the field moves along with the caret.
        let off = (caret - text.w + 4.0).max(0.0);
        if q.is_empty() {
            let hint = match () {
                _ if self.clips.is_some() => "Search what you copied",
                _ if self.prefs.files => "Search apps and files, or type a sum",
                _ => "Search apps, or type a sum",
            };
            self.g.text(hint, text.moved(5.0, 0.0), 17.0, 500, t.dim, Left);
        } else {
            self.g.clip(Rect { x: text.x - 2.0, w: text.w + 4.0, ..text }, 0.0);
            let (a, b) = q.range();
            if a != b {
                let (l, r) = (self.g.width(q.before(a), 17.0, 500), self.g.width(q.before(b), 17.0, 500));
                self.g.fill(rect(text.x + l - off, field.y + 14.0, r - l, 26.0), 7.0, t.held);
            }
            let all = self.g.width(&q.text, 17.0, 500) + 4.0;
            self.g.text(&q.text, Rect { x: text.x - off, w: all.max(text.w), ..text }, 17.0, 500, t.text, Left);
            self.g.unclip();
        }
        self.g.fill(rect(text.x + (caret - off).round(), field.y + 17.0, 2.0, 20.0), 1.0, t.accent);
        self.g.alpha = shown;
        if self.dock.deeds.is_none() {
            self.spot(&Id::Field, field);
        }
        self.draw_deeds(field, smooth(deeds * 2.0 - 1.0));

        self.part(p, 1, from);
        if self.clips.is_some() {
            self.draw_clips(x, w, field.y - 12.0);
        } else if self.grid {
            self.app_grid(x, w, field.y - 16.0);
        } else {
            self.answers(x, w, field.y - 12.0);
        }
        self.whole();
        self.g.unclip();
        if self.open != Some(Panel::Start) {
            self.spots.truncate(spots);
        }
    }
    /// The highlight glides from one thing to the next.
    pub(super) fn glide(&mut self, to: Option<Rect>, radius: f32, c: Colour) {
        let Some(r) = to else {
            self.mark = None;
            return;
        };
        let goal = [r.x, r.y, r.w, r.h];
        let m = self.mark.get_or_insert_with(|| goal.map(|v| Spring::px(v, 38.0)));
        let mut late = false;
        for (s, v) in m.iter_mut().zip(goal) {
            late |= s.goal != v;
            s.go(v);
        }
        let now = rect(m[0].x, m[1].x, m[2].x, m[3].x);
        if late {
            self.touch();
        }
        self.g.fill(now, radius, c);
    }
    fn app_grid(&mut self, x: f32, w: f32, bottom: f32) {
        let t = self.theme;
        let tall = self.start_h() - 18.0 - FIELD;
        let view = rect(x, bottom - tall, w, tall);
        self.g.clip(view, 22.0);
        let n = self.columns();
        let cw = w / n as f32;
        let place = |k: usize, up: f32| rect(view.x + (k % n) as f32 * cw, view.y + (k / n) as f32 * CELL - up, cw, CELL);
        let up = self.scroll.x + self.stretch.x;
        // Relative to the scrolled page, so that it does not lag behind while scrolling.
        let to = self.sel.filter(|k| *k < self.hits.len()).map(|k| place(k, 0.0).inset(3.0, 2.0));
        self.place(0.0, -up);
        self.glide(to, 24.0, t.raised);
        let a = self.g.alpha;
        self.part(self.start_in.x, 1, (0.0, 6.0));
        self.g.alpha = a;
        let first = (up / CELL).floor().max(0.0) as usize * n;
        let last = (first + n * 5).min(self.hits.len());
        for k in first..last {
            let r = place(k, up);
            if r.y > view.bottom() || r.bottom() < view.y {
                continue;
            }
            let What::App(app) = self.hits[k].what.clone() else { continue };
            self.want(&app);
            let id = Id::Hit(k);
            let (_, down) = self.feel(&id);
            let s = 48.0 * (1.0 - down * 0.1);
            self.picture(&app, rect(r.cx() - s / 2.0, r.y + 38.0 - s / 2.0, s, s));
            let name = self.hits[k].title.clone();
            self.g.text(&name, rect(r.x + 7.0, r.y + 70.0, r.w - 14.0, 22.0), 13.0, 500, t.text, Centre);
            let seen = Rect { y: r.y.max(view.y), h: r.bottom().min(view.bottom()) - r.y.max(view.y), ..r };
            self.spot(&id, seen);
        }
        self.g.unclip();
    }
    fn answers(&mut self, x: f32, w: f32, bottom: f32) {
        let t = self.theme;
        // The best answer is next to the field.
        let place = |k: usize| rect(x, bottom - (k + 1) as f32 * ROW, w, ROW - 3.0);
        let sel = self.sel;
        if self.hits.is_empty() {
            self.g.text("Nothing found", place(0), 14.0, 500, t.dim, Centre);
        }
        self.glide(sel.map(place), 25.0, t.held);
        for (k, h) in self.hits.clone().into_iter().enumerate() {
            let r = place(k);
            let on = self.anim(&Id::Hit(k), 2, (sel == Some(k)) as u8 as f32, true);
            let pic = rect(r.x + 14.0, r.cy() - 17.0, 34.0, 34.0);
            // A row that has asked whether it is meant is filled with the accent, as on the session screen.
            let asks = match h.what {
                What::Verb(v) => v.sure().filter(|_| verb_id(v).is_some_and(|id| self.armed.as_ref().is_some_and(|a| a.0 == id))),
                _ => None,
            };
            let sure = self.anim(&Id::Hit(k), 3, asks.is_some() as u8 as f32, false);
            if sure > 0.01 {
                self.g.fill(r, 25.0, t.accent.faint(sure));
            }
            let ink = |plain: Colour| plain.mix(t.on_held, on).mix(t.on_accent, sure);
            match &h.what {
                What::App(id) => self.picture(id, pic),
                What::File(id) if matches!(self.icons.get(id), Some(Some(_))) => self.file_picture(id, pic),
                other => {
                    let g = match other {
                        What::Copy(_) => i::SUM,
                        What::Time(_) => i::CLOCK,
                        What::History => i::CLIPBOARD,
                        What::Web(_) => i::GLOBE,
                        What::Timer(_) | What::Stopwatch => i::TIMER,
                        What::Todo(_) => i::LIST,
                        What::Event(_) | What::Day(_) => i::CALENDAR,
                        What::Verb(v) => self.verb_glyph(*v),
                        _ if h.note == "Folder" => i::FOLDER,
                        _ => i::FILE,
                    };
                    self.g.icon(g, pic.middle(), 19.0, ink(t.dim));
                }
            }
            let title = asks.unwrap_or(&h.title);
            // A switch says how it is, with its knob.
            let how = match h.what {
                What::Verb(Verb::Set(s, _)) => self.switched(s),
                _ => None,
            };
            let end = match how {
                Some(is) => {
                    let knob = rect(r.right() - 16.0 - 46.0, r.cy() - 13.0, 46.0, 26.0);
                    let o = self.anim(&Id::Hit(k), 9, is as u8 as f32, false);
                    let (_, down) = self.feel(&Id::Hit(k));
                    // On the chosen row the track has to be told from what lies under it.
                    self.g.fill(knob, 13.0, t.higher.mix(t.lid, on).mix(t.accent, o));
                    let s = lerp(12.0, 18.0, o);
                    let c = lerp(knob.x + 13.0, knob.right() - 13.0, o) + down * lerp(2.0, -2.0, o);
                    self.g.fill(rect(c - s / 2.0, knob.cy() - s / 2.0, s, s), s / 2.0, t.dim.mix(t.on_accent, o));
                    let word = if is { "On" } else { "Off" };
                    let wide = self.g.width("Off", 13.0, 500) + 2.0;
                    self.g.text(word, rect(knob.x - 10.0 - wide, r.y, wide, r.h), 13.0, 500, ink(t.dim), Right);
                    wide + 46.0 + 26.0
                }
                None => {
                    let note = match h.what {
                        What::Verb(Verb::Do(Deed::SignOut | Deed::Restart | Deed::ShutDown)) if asks.is_some() && self.may_lose().is_some() => "Unsaved work",
                        // A switch whose side is not known leads to where Windows has it.
                        What::Verb(Verb::Set(..)) => "Settings",
                        _ => h.note.as_str(),
                    };
                    let wide = self.g.width(note, 13.0, 500);
                    self.g.text(note, rect(r.right() - 20.0 - wide - 2.0, r.y, wide + 2.0, r.h), 13.0, 500, ink(t.dim), Left);
                    wide + 20.0
                }
            };
            self.g.text(title, rect(r.x + 62.0, r.y, r.w - 76.0 - end, r.h), 15.5, 600, ink(t.text), Left);
            self.spot(&Id::Hit(k), r);
        }
    }
    fn verb_glyph(&self, v: Verb) -> char {
        match v {
            Verb::Do(d) => match d {
                Deed::Lock => i::LOCK,
                Deed::Sleep => i::SLEEP,
                Deed::Hibernate => i::HIBERNATE,
                Deed::Restart => i::RESTART,
                Deed::ShutDown => i::POWER,
                Deed::SignOut => i::SIGN_OUT,
                Deed::EmptyBin => i::TRASH,
                Deed::Desktops => i::DESKS,
                Deed::ShowDesktop => i::SCREEN,
                Deed::Shortcuts => i::KEYBOARD,
                Deed::PickColour => i::PICKER,
                Deed::ClearNews => i::BELL,
            },
            Verb::Set(s, _) => match s {
                Switch::Dark => i::MOON,
                Switch::Light => i::SUN,
                Switch::Night => i::NIGHT,
                Switch::Quiet => i::QUIET,
                Switch::Wifi => i::WIFI[3],
                Switch::Bluetooth => i::BLUETOOTH,
                Switch::Mute => i::MUTE,
                Switch::Mic if self.sound.mic.muted => i::NO_MIC,
                Switch::Mic => i::MIC,
                Switch::Awake => i::AWAKE,
                Switch::Tile => i::TILES,
            },
            Verb::Open(p) => match p {
                Place::News => i::BELL,
                Place::Load => i::MONITOR,
                Place::Net => i::WIFI[3],
                Place::Blue => i::BLUETOOTH,
                Place::Sound => i::SPEAKERS,
                Place::Power => i::SPEED,
                Place::Weather => i::CLOUD,
                Place::About => i::ABOUT,
                Place::Dock => i::DOCK,
                Place::Bar => i::TOP_BAR,
                Place::Calendar => i::CALENDAR,
                Place::Desks => i::DESKS,
                Place::Titles => i::TITLES,
                Place::Look | Place::Search | Place::Notes => i::GEAR,
            },
        }
    }

    pub(super) fn draw_level(&mut self) {
        let d = self.level_d.x;
        if d < 1.0 {
            return;
        }
        let t = self.theme;
        let (side, screen) = (self.level_side(), self.screen());
        // It stands on whatever is on that side; with a whole panel there, there is no room for it.
        let around = self.around();
        let r = match around.apart.level {
            // A piece of its own where the bar floats.
            Some(p) => side.rect(screen, p.from, LEVEL.1, p.out, p.deep),
            None => {
                let under = around.under_level();
                if under >= 100.0 {
                    return;
                }
                let line = if side == self.bar_at { self.bar() } else { self.side.x };
                side.rect(screen, side.length(screen) / 2.0 - LEVEL.1 / 2.0, LEVEL.1, line + under, d)
            }
        };
        self.g.clip(side.toward(r, 30.0), 24.0);
        // What is in it comes with the box, a hair behind, rather than when it is half out.
        self.g.alpha = smooth(d / LEVEL.0 * 1.5 - 0.15);
        // It comes out with its inner face first.
        let c = if side == Side::Right { r.x + LEVEL.0 / 2.0 + 2.0 } else { r.right() - LEVEL.0 / 2.0 - 2.0 };
        let v = if self.sound.out.muted { 0.0 } else { self.shown_volume.x };
        self.g.text(&format!("{}", (v * 100.0).round()), rect(c - 28.0, r.y + 14.0, 56.0, 22.0), 14.0, 700, t.text, Centre);
        let bar = rect(c - 15.0, r.y + 44.0, 30.0, 156.0);
        self.g.fill(bar, 15.0, t.raised);
        let h = bar.h * v.clamp(0.0, 1.0);
        if h > 1.0 {
            self.g.fill(rect(bar.x, bar.bottom() - h, bar.w, h), 15.0, t.accent);
        }
        self.g.icon(self.speaker(), (c, r.bottom() - 26.0), 17.0, t.text);
        self.whole();
        self.g.unclip();
    }
}
