//! The settings: the list of their pages at the left, and the page that is up beside it. The list stays while the pages change.
use super::shapes::{PICTURE, SHAPE_CARD};
use super::*;
use crate::base::tint::Dress;
use crate::prefs::{
    self, BarShape, Buttons, Clock, Corners, Dated, Dock, DockPlace, DockSpot, Engine, IconLook, Layout, Marks, Material, Mode, Music, MusicColour, MusicReach, MusicSize, Place,
    StackView, Titles,
};
use crate::settings::{answer, stands, Opt, TURNS};
use crate::shell::quick::*;
use crate::shell::style::Form;
use crate::theme::{oklch, Theme};

const FROM: (f32, f32) = (0.0, -6.0);
/// The list of pages, and the air between it and the page.
const LIST: f32 = 176.0;
const BESIDE: f32 = 16.0;
/// One name of the list, and from one to the next.
const ITEM: f32 = 40.0;
const PITCH: f32 = 42.0;
/// A look that is one click away, or one of the looks of the icons: as high, and so many of them in a row.
const LOOK_CARD: f32 = 72.0;
const IN_A_ROW: usize = 4;
const BUTTON: f32 = 40.0;
/// A line of small words below what it is about.
const SAID: f32 = 24.0;
const CHIP: f32 = 38.0;
const CHIP_PITCH: f32 = 44.0;
/// The small screen on which a corner is chosen.
const LITTLE_SCREEN: f32 = 120.0;
const FIELD_H: f32 = 36.0;
/// Between a line and a block of choices that belong to no line of their own.
const AIR: f32 = 6.0;
/// How far the slider of a line reaches from its right end.
const PULLED: f32 = 170.0;

/// The icon and the name of each page, in the order of `Page::SETTINGS`.
const PAGES: [(char, &str); 9] = [
    (i::COLOUR, "Look"),
    (i::TOP_BAR, "Bar"),
    (i::DOCK, "Dock"),
    (i::TITLES, "App windows"),
    (i::CALENDAR, "Calendar"),
    (i::SEARCH, "Search"),
    (i::BELL, "Notifications"),
    (i::DESKS, "Desktops"),
    (i::ABOUT, "About"),
];

/// Suave's own, which no font has.
const MARK: char = '\u{1}';
impl Shell {
    /// How long a page of the settings is, the list beside it counted.
    pub fn settings_h(&self, page: Page) -> f32 {
        let body = match page {
            Page::Look => {
                let glass = if self.prefs.material == Material::LiquidGlass { 5.0 } else { 2.0 };
                glass * SET + NAME + 2.0 * LOOK_CARD + 8.0 + 10.0 + BUTTON + SAID + 8.0 + NAME + SHAPE_CARD + NAME + 4.0 * SET + NAME + LOOK_CARD + NAME + 4.0 * SET
            }
            Page::Bar => {
                // One more where there is a choice of screens.
                (2.0 + self.many as u8 as f32) * SET
                    + NAME
                    + self.bar_chips().len().div_ceil(3) as f32 * CHIP_PITCH
                    + NAME
                    + 2.0 * SET
                    + AIR
                    + 2.0 * CHIP_PITCH
                    + NAME
                    + Music::ALL.len().div_ceil(3) as f32 * super::music::CARD.0
                    + 4.0 * SET
                    + self.outputs_named().map_or(0.0, |all| NAME + all.len().div_ceil(2) as f32 * CHIP_PITCH + SAID)
            }
            Page::Dock => {
                let said = if self.on_the_bar() { SAID } else { 0.0 };
                SHAPE_CARD + 8.0 + said + self.picture_h() + NAME + 9.0 * SET + NAME + 3.0 * SET + NAME + self.dock_lines() as f32 * SET
            }
            Page::Calendar => self.calendar_h(),
            Page::Search => 3.0 * SET + NAME + 2.0 * CHIP_PITCH + if self.prefs.engine == Engine::Own { FIELD_H + 4.0 + SAID } else { 0.0 },
            Page::Notes => 4.0 * SET + 2.0 * SAID + FOOT,
            Page::Desks => SET + SAID + 2.0 * SET + NAME + LITTLE_SCREEN + AIR + 3.0 * CHIP_PITCH + SAID + FOOT,
            Page::Titles => 7.0 * SET + 2.0 * AIR + 5.0 * SAID,
            Page::About => self.about_h(),
            _ => 0.0,
        };
        (HEAD + body).max(self.list_h())
    }
    /// From one name of the list to the next: closer on a small screen, so that all of them can be reached. The list does not scroll.
    fn pitch(&self) -> f32 {
        let room = self.page_most() - TOP - END - HEAD - 8.0 + (PITCH - ITEM);
        (room / (Page::SETTINGS.len() + 1) as f32).clamp(26.0, PITCH)
    }
    fn list_h(&self) -> f32 {
        HEAD + (Page::SETTINGS.len() + 1) as f32 * self.pitch() + 8.0 - (PITCH - ITEM)
    }
    /// The whole of it: the list, and one page beside it. Says where it ends.
    pub(super) fn leaf_settings(&mut self, page: Page, p: f32, x: f32, y: f32, up: f32) -> f32 {
        let list = self.page_list(p, x, y);
        list.max(self.setting(page, p, x, y, up))
    }
    /// The names of the pages.
    pub(super) fn page_list(&mut self, p: f32, x: f32, y: f32) -> f32 {
        let t = self.theme;
        self.part(p, 0, FROM);
        self.round_button(Id::Back, rect(x, y, 36.0, 36.0), i::LEFT, 12.0, false, true);
        self.g.text("Settings", rect(x + 48.0, y, LIST - 48.0, 36.0), 17.0, 700, t.text, Left);
        let (top, pitch) = (y + HEAD, self.pitch());
        let item = pitch - (PITCH - ITEM);
        // The light glides to the page that is up.
        let at = self.page.setting().or(self.page_was.setting()).unwrap_or(0);
        let lit = self.anim(&Id::Go(Page::Look), 6, at as f32 / 10.0, true) * 10.0;
        self.g.fill(rect(x, top + lit * pitch, LIST, item), item / 2.0, t.held);
        for (k, (page, (glyph, name))) in Page::SETTINGS.into_iter().zip(PAGES).enumerate() {
            self.part(p, 1 + k / 2, FROM);
            let r = rect(x, top + k as f32 * pitch, LIST, item);
            let id = Id::Go(page);
            let (hot, down) = self.feel(&id);
            let near = (1.0 - (k as f32 - lit).abs()).clamp(0.0, 1.0);
            self.g.fill(r.inset(down * 1.5, down * 1.5), item / 2.0, t.raised.faint(hot * (1.0 - near)));
            let ink = t.text.mix(t.on_held, near);
            self.g.icon(glyph, (r.x + 22.0, r.cy()), 16.0, ink);
            self.g.text(name, rect(r.x + 44.0, r.y, r.w - 52.0, r.h), 14.0, 600, ink, Left);
            if page == Page::About {
                self.news_dot((r.right() - 18.0, r.cy()));
            }
            self.spot(&id, r);
        }
        let r = rect(x, top + Page::SETTINGS.len() as f32 * pitch + 8.0, LIST, item);
        let (hot, down) = self.feel(&Id::Windows);
        self.g.fill(r.inset(down * 1.5, down * 1.5), item / 2.0, t.raised.faint(hot));
        self.g.icon(i::GEAR, (r.x + 22.0, r.cy()), 16.0, t.dim);
        self.g.text("Windows settings", rect(r.x + 44.0, r.y, r.w - 48.0, r.h), 13.0, 500, t.dim.mix(t.text, hot), Left);
        self.spot(&Id::Windows, r);
        r.bottom()
    }
    /// One page, beside the list. `up`: how far it is scrolled; the list and the name of the page stay where they are.
    pub(super) fn setting(&mut self, page: Page, p: f32, x: f32, y: f32, up: f32) -> f32 {
        let x = x + LIST + BESIDE;
        let w = SETTINGS_W - 36.0 - LIST - BESIDE;
        let t = self.theme;
        self.part(p, 0, FROM);
        let name = PAGES[page.setting().unwrap_or(0)].1;
        self.g.text(name, rect(x + 4.0, y, w, 36.0), 17.0, 700, t.text, Left);
        // What has gone up does not show over the name, and takes no clicks there.
        let under = y + HEAD - 6.0;
        if up > 0.5 {
            // What goes under it fades on its way, rather than going behind a knife.
            self.g.clip_faded(rect(x - 12.0, under, w + 24.0, self.g.h), 8.0, up.min(14.0), 0.0);
        }
        let spots = self.spots.len();
        let top = y - up + HEAD;
        let end = match page {
            Page::Bar => self.set_bar(p, x, top, w),
            Page::Dock => self.set_dock(p, x, top, w),
            Page::Calendar => self.set_calendar(p, x, top, w),
            Page::Search => self.set_search(p, x, top, w),
            Page::Notes => self.set_notes(p, x, top, w),
            Page::Desks => self.set_desks(p, x, top, w),
            Page::Titles => self.set_titles(p, x, top, w),
            Page::About => self.leaf_about(p, x, top, w),
            _ => self.set_look(p, x, top, w),
        };
        self.rolled = self.spots[spots..].to_vec();
        if up > 0.5 {
            self.g.unclip();
            for s in self.spots.iter_mut().skip(spots) {
                let cut = (under - s.1.y).clamp(0.0, s.1.h);
                (s.1.y, s.1.h) = (s.1.y + cut, s.1.h - cut);
            }
        }
        end + up
    }

    // ---------------------------------------------------------------- the lines

    pub(super) fn word(&mut self, words: &str, x: f32, y: f32, w: f32) {
        let t = self.theme;
        self.g.text(words, rect(x + 4.0, y, w, SET), 14.0, 500, t.text, Left);
    }
    pub(super) fn said(&mut self, words: &str, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        // Nearer to the line it is about than to the next one.
        self.g.text(words, rect(x + 4.0, y - 5.0, w - 8.0, SAID), 12.0, 500, t.dim, Left);
        y + SAID
    }
    /// What draws nothing that can be clicked while it has no say, and is paler then.
    fn muted(&mut self, live: bool, draw: impl FnOnce(&mut Self)) {
        let (a, spots, tracks) = (self.g.alpha, self.spots.len(), self.tracks.len());
        if !live {
            self.g.alpha = a * 0.4;
        }
        draw(self);
        self.g.alpha = a;
        if !live {
            self.spots.truncate(spots);
            self.tracks.truncate(tracks);
        }
    }
    pub(super) fn choose(&mut self, o: Opt, label: &str, words: &[&str], x: f32, y: f32, w: f32) -> f32 {
        self.word(label, x, y, w / 2.0);
        let on = answer(&self.prefs, o);
        self.segment(o, x + w, y, words, on);
        y + SET
    }
    pub(super) fn switch_line(&mut self, o: Opt, label: &str, on: bool, x: f32, y: f32, w: f32) -> f32 {
        self.word(label, x, y, w - 60.0);
        self.toggle(o, x + w, y, on);
        self.spot(&Id::Set(o, 0), rect(x, y, w, SET));
        y + SET
    }
    fn pull_line(&mut self, o: Opt, label: &str, live: bool, x: f32, y: f32, w: f32) -> f32 {
        let (v, value) = stands(&self.prefs, o);
        self.muted(live, |s| {
            let t = s.theme;
            s.word(label, x, y, w - PULLED - 76.0);
            let v = s.anim(&Id::Slide(o), 3, v, true);
            s.g.text(&value, rect(x + w - PULLED - 70.0, y, 56.0, SET), 13.0, 600, t.dim, Right);
            s.thin(Id::Slide(o), x + w - PULLED, x + w - 4.0, y + SET / 2.0, v);
        });
        y + SET
    }
    /// Choices side by side, `n` in a row. What is on is filled and has a mark.
    pub(super) fn chips(&mut self, all: &[(Id, &str, bool)], n: usize, x: f32, y: f32, w: f32) -> f32 {
        self.chips_with(all, &[], n, x, y, w)
    }
    /// With `faces` each has its picture, and its colour says whether it is on.
    fn chips_with(&mut self, all: &[(Id, &str, bool)], faces: &[char], n: usize, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let wide = (w - 6.0 * (n - 1) as f32) / n as f32;
        for (k, (id, words, on)) in all.iter().enumerate() {
            let r = rect(x + (k % n) as f32 * (wide + 6.0), y + (k / n) as f32 * CHIP_PITCH, wide, CHIP);
            let (hot, down) = self.feel(id);
            let o = self.anim(id, 2, *on as u8 as f32, false);
            self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(CHIP / 2.0, 12.0, o.max(down)), t.raised.mix(t.higher, hot).mix(t.held, o));
            let ink = t.text.mix(t.on_held, o);
            if let Some(face) = faces.get(k) {
                let c = (r.x + 18.0, r.cy());
                let pale = t.dim.mix(t.on_held, o);
                if *face == MARK {
                    self.g.mark(rect(c.0 - 7.5, c.1 - 7.5, 15.0, 15.0), pale);
                } else {
                    self.g.icon(*face, c, 14.0, pale);
                }
                self.g.text(words, rect(r.x + 33.0, r.y, r.w - 38.0, r.h), 13.0, 600, ink, Left);
                self.spot(id, r);
                continue;
            }
            // The words make way for the mark.
            let long = self.g.width(words, 13.0, 600).min(r.w - 36.0);
            let left = r.cx() - long / 2.0 + 9.0 * o;
            self.g.text(words, rect(left, r.y, long + 2.0, r.h), 13.0, 600, ink, Left);
            let a = self.g.alpha;
            self.g.alpha = a * o;
            self.g.icon(i::CHECK, (left - 11.0, r.cy()), 11.0, ink);
            self.g.alpha = a;
            self.spot(id, r);
        }
        y + all.len().div_ceil(n) as f32 * CHIP_PITCH
    }
    /// A small screen with what each of its corners does written into it. The one that is chosen is lit.
    fn little_screen(&mut self, r: Rect, shown: usize, hot: [prefs::Hot; 4]) {
        let t = self.theme;
        self.g.fill(r, 18.0, t.raised);
        // A dock in the middle of the lower edge, so that it is seen for a screen.
        self.g.fill(rect(r.cx() - 34.0, r.bottom() - 13.0, 68.0, 6.0), 3.0, t.higher);
        self.g.fill(rect(r.cx() - 16.0, r.y + 7.0, 32.0, 6.0), 3.0, t.higher);
        for (n, does) in hot.into_iter().enumerate() {
            let id = Id::Set(Opt::HotOf, n);
            let words = prefs::Hot::WORDS[does.at()];
            let long = self.g.width(words, 13.0, 600).ceil() + 30.0;
            let (right, below) = (n % 2 == 1, n >= 2);
            let b = rect(if right { r.right() - 8.0 - long } else { r.x + 8.0 }, if below { r.bottom() - 8.0 - CHIP } else { r.y + 8.0 }, long, CHIP);
            let (pointed, down) = self.feel(&id);
            let o = self.anim(&id, 2, (n == shown) as u8 as f32, false);
            let nothing = does == prefs::Hot::Nothing;
            self.g.fill(b.inset(down * 1.5, down * 1.5), 12.0, t.higher.mix(t.held, o));
            let ink = if nothing { t.dim.mix(t.text, pointed) } else { t.text }.mix(t.on_held, o);
            self.g.text(words, b, 13.0, 600, ink, Centre);
            // All of that quarter belongs to it.
            self.spot(&id, rect(if right { r.cx() } else { r.x }, if below { r.cy() } else { r.y }, r.w / 2.0, r.h / 2.0));
        }
    }
    pub(super) fn action(&mut self, id: Id, r: Rect, glyph: char, words: &str, strong: f32) {
        let t = self.theme;
        let (hot, down) = self.feel(&id);
        self.g.fill(r.inset(down * 1.5, down * 1.5), lerp(r.h / 2.0, 13.0, down.max(strong)), t.raised.mix(t.higher, hot).mix(t.accent, strong));
        let ink = t.text.mix(t.on_accent, strong);
        let long = self.g.width(words, 13.0, 600).min(r.w - 40.0);
        let left = (r.cx() - (long + 24.0) / 2.0).round();
        self.g.icon(glyph, (left + 7.0, r.cy()), 14.0, ink);
        self.g.text(words, rect(left + 24.0, r.y, long + 2.0, r.h), 13.0, 600, ink, Left);
        self.spot(&id, r);
    }

    // ---------------------------------------------------------------- the pages

    fn set_look(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        self.part(p, 1, FROM);
        y = self.choose(Opt::Material, "Material", Material::WORDS, x, y, w);
        y = self.pull_line(Opt::Clear, "Transparency", self.prefs.material != Material::Solid, x, y, w);
        if self.prefs.material == Material::LiquidGlass {
            y = self.pull_line(Opt::LightTint, "Light tint", true, x, y, w);
            y = self.pull_line(Opt::DarkTint, "Dark tint", true, x, y, w);
            y = self.switch_line(Opt::AutoContrast, "Auto contrast", self.prefs.auto_contrast, x, y, w);
        }
        y = self.group("Looks", "", x, y, w);
        let wide = (w - 8.0 * (IN_A_ROW - 1) as f32) / IN_A_ROW as f32;
        let samples = self.icon_samples();
        samples.iter().for_each(|id| self.want(id));
        for n in 0..prefs::PRESETS.len() {
            let (column, row) = ((n % IN_A_ROW) as f32, (n / IN_A_ROW) as f32);
            self.preset_card(n, &samples, rect(x + column * (wide + 8.0), y + row * (LOOK_CARD + 8.0), wide, LOOK_CARD));
        }
        y += 2.0 * LOOK_CARD + 8.0 + 10.0;
        let c = rect(x, y, w, BUTTON).split(2, 8.0);
        self.action(Id::SaveLook, c[0], i::SAVE, "Save this look", 0.0);
        let saved = self.settings.saved;
        self.muted(saved, |s| s.action(Id::LoadLook, c[1], i::LOAD, "Load saved look", 0.0));
        y += BUTTON;
        let said = self.settings.said.unwrap_or("A saved look is one file, look.toml, beside your settings");
        y = self.said(said, x, y + 8.0, w);

        self.part(p, 2, FROM);
        y = self.group("Shape", "", x, y, w);
        y = self.bar_shapes(x, y, w);
        y = self.group("Colour", if self.prefs.hue.is_none() { "From the wallpaper" } else { "Your own" }, x, y, w);
        self.hue_line(x, y, w);
        y += SET;
        y = self.pull_line(Opt::Vivid, "Strength", true, x, y, w);
        y = self.choose(Opt::Mode, "Dark or light", Mode::WORDS, x, y, w);
        // Where the sun is and when it sets is worked out from the town of the weather: without one there is only the clock.
        let evening = format!("At {}", crate::base::date::clock(crate::os::night::EVENING * 60, self.clock24));
        let words: &[&str] = if crate::base::towns::find(&self.prefs.town).is_some() { &["Off", &evening, "At sunset"] } else { &["Off", &evening] };
        self.word("Night light", x, y, w / 3.0);
        self.segment(Opt::Evening, x + w, y, words, answer(&self.prefs, Opt::Evening).min(words.len() - 1));
        y += SET;

        self.part(p, 3, FROM);
        y = self.group("Icons", "Dock, search and switcher", x, y, w);
        for n in 0..IconLook::ALL.len() {
            self.icon_card(n, &samples, rect(x + n as f32 * (wide + 8.0), y, wide, LOOK_CARD));
        }
        y += LOOK_CARD;

        y = self.group("Frame and motion", "", x, y, w);
        y = self.pull_line(Opt::Round, "Round corners", true, x, y, w);
        y = self.pull_line(Opt::Shadow, "Shadow", true, x, y, w);
        // With floating pieces it is the air around them; a straight bar has none of it.
        let shape = self.prefs.bar_shape;
        y = self.pull_line(Opt::Frame, if shape.floats() { "Gap around" } else { "Frame" }, shape != BarShape::Straight, x, y, w);
        self.pull_line(Opt::Pace, "Speed", true, x, y, w)
    }
    /// Three apps of the dock, to show what the looks do to their icons; where it has fewer, some of the others.
    fn icon_samples(&self) -> Vec<String> {
        let mut all: Vec<String> = vec![];
        for id in self.tasks.iter().map(|t| &t.id).chain(self.apps.apps.iter().map(|a| &a.id)) {
            if all.len() == 3 {
                break;
            }
            if !all.contains(id) {
                all.push(id.clone());
            }
        }
        all
    }
    /// The three side by side in `dress`, `size` large and `apart` from one to the next, around the middle `at`.
    fn icons_shown(&mut self, samples: &[String], dress: Dress, at: (f32, f32), size: f32, apart: f32) {
        let left = at.0 - (apart * (samples.len().max(1) - 1) as f32 + size) / 2.0;
        for (k, app) in samples.iter().enumerate() {
            let r = rect((left + k as f32 * apart).round(), (at.1 - size / 2.0).round(), size, size);
            if !self.icons.get(app).and_then(Option::as_ref).is_some_and(|i| self.g.dressed(i, r, (dress, dress, 1.0))) {
                self.g.fill(r, size * 0.28, self.theme.higher);
            }
        }
    }
    /// One of the looks of the icons, as it would be here and now.
    fn icon_card(&mut self, n: usize, samples: &[String], r: Rect) {
        let t = self.theme;
        let id = Id::Set(Opt::IconsLook, n);
        let (hot, down) = self.feel(&id);
        let on = self.anim(&id, 2, (self.prefs.icons_look.at() == n) as u8 as f32, false);
        let r = r.inset(down * 1.5, down * 1.5);
        self.g.fill(r, 18.0, t.raised.mix(t.higher, hot).mix(t.held, on));
        let face = rect(r.x + 6.0, r.y + 6.0, r.w - 12.0, 40.0);
        self.g.fill(face, 12.0, t.body);
        let (h, s) = self.colouring();
        self.icons_shown(samples, Dress::new(IconLook::nth(n), self.dark, h, s), face.middle(), 22.0, 27.0);
        self.g.text(IconLook::WORDS[n], rect(r.x, r.y + 49.0, r.w, 18.0), 13.0, 600, t.text.mix(t.on_held, on), Centre);
        self.spot(&id, r);
    }
    /// A small picture of what a look is like, and its name.
    fn preset_card(&mut self, n: usize, samples: &[String], r: Rect) {
        let t = self.theme;
        let look = self.prefs.preset(n);
        let id = Id::Preset(n);
        let (hot, down) = self.feel(&id);
        let on = self.anim(&id, 2, (look == self.prefs) as u8 as f32, false);
        let r = r.inset(down * 1.5, down * 1.5);
        self.g.fill(r, 18.0, t.raised.mix(t.higher, hot).mix(t.held, on));
        let dark = look.mode == Mode::Dark || look.mode == Mode::System && self.windows_dark || look.mode == Mode::Auto && self.dark;
        let (hue, strength) = look.hue.map_or((self.hue, self.strength), |h| (h.into(), 1.0));
        let theirs = Theme::new(dark, hue, strength * look.vivid);
        // Its own corners, though all corners are as round as the present look says.
        let round = 11.0 * look.round / self.prefs.round;
        let face = rect(r.x + 6.0, r.y + 6.0, r.w - 12.0, 40.0);
        if look.bar_shape == BarShape::Frame {
            self.g.fill(face, round, theirs.body);
            if look.material != Material::Solid {
                self.g.ring(face.inset(1.0, 1.0), round, 1.5, theirs.text.faint(0.35));
            }
            self.g.fill(rect(face.x + 9.0, face.y + 10.0, face.w - 18.0, 8.0), 4.0, theirs.higher);
            if look.icons_look == IconLook::Plain {
                self.g.fill(rect(face.x + 9.0, face.y + 23.0, 30.0, 8.0), 4.0, theirs.accent);
                self.g.fill(rect(face.right() - 17.0, face.y + 23.0, 8.0, 8.0), 4.0, theirs.dim);
            } else {
                // One that dresses the icons shows them so.
                let dress = Dress::new(look.icons_look, dark, hue, strength * look.vivid);
                self.icons_shown(samples, dress, (face.cx(), face.y + 28.0), 14.0, 19.0);
            }
        } else {
            // One that brings a shape of its own shows it: a strip, or three pieces.
            self.g.fill(face, round, theirs.higher);
            if look.bar_shape == BarShape::Straight {
                self.g.clip(face, round);
                self.g.fill(rect(face.x, face.y, face.w, 13.0), 0.0, theirs.body);
                self.g.unclip();
                self.g.fill(rect(face.cx() - 14.0, face.y + 3.0, 28.0, 7.0), 3.5, theirs.accent);
            } else {
                for (a, long) in [(5.0, 20.0), (face.w / 2.0 - 16.0, 32.0), (face.w - 27.0, 22.0)] {
                    self.g.fill(rect(face.x + a, face.y + 6.0, long, 11.0), 5.5, theirs.body);
                }
                self.g.fill(rect(face.cx() - 9.0, face.y + 9.0, 18.0, 5.0), 2.5, theirs.accent);
            }
            self.g.fill(rect(face.cx() - 24.0, face.bottom() - 12.0, 48.0, 8.0), 4.0, theirs.body);
        }
        self.g.text(prefs::PRESETS[n], rect(r.x, r.y + 49.0, r.w, 18.0), 13.0, 600, t.text.mix(t.on_held, on), Centre);
        self.spot(&id, r);
    }
    /// The wallpaper's own colour, and then a line of all of them.
    fn hue_line(&mut self, x: f32, y: f32, w: f32) {
        let t = self.theme;
        let id = Id::Wallpaper;
        let (hot, down) = self.feel(&id);
        let from_paper = self.anim(&id, 2, self.prefs.hue.is_none() as u8 as f32, false);
        let c = (x + 18.0, y + SET / 2.0);
        let s = 24.0 + hot * 2.0 - down * 2.0;
        let dot = rect(c.0 - s / 2.0, c.1 - s / 2.0, s, s);
        match self.papers.iter().find(|q| q.0.eq_ignore_ascii_case(&self.paper)).and_then(|q| self.g.kept(&q.1)) {
            Some(b) => self.g.cover(b, dot, s / 2.0),
            None => self.g.fill(dot, s / 2.0, oklch(0.6, 0.1, self.hue)),
        }
        self.g.ring(rect(c.0 - 15.0, c.1 - 15.0, 30.0, 30.0), 15.0, 2.0, t.accent.faint(from_paper));
        self.spot(&id, rect(x, y, 36.0, SET));

        let line = rect(x + 44.0, c.1 - 10.0, w - 48.0, 20.0);
        let (a, b) = (line.x + 11.0, line.right() - 11.0);
        let (light, chroma) = if self.dark { (0.80, 0.115) } else { (0.62, 0.13) };
        let chroma = chroma * self.prefs.vivid.min(1.2);
        // Pieces of plain colour side by side; there are enough of them to read as one line.
        const PIECES: usize = 128;
        let piece = line.w / PIECES as f32;
        self.g.clip(line, 10.0);
        self.g.crisp(true);
        for k in 0..PIECES {
            let at = line.x + (k as f32 + 0.5) * piece;
            let hue = ((at - a) / (b - a)).clamp(0.0, 1.0) * 359.0;
            self.g.fill(rect(line.x + k as f32 * piece, line.y, piece, line.h), 0.0, oklch(light, chroma, hue));
        }
        self.g.crisp(false);
        self.g.unclip();
        if let Some(h) = self.prefs.hue {
            let (hot, down) = self.feel(&Id::Hue);
            let at = lerp(a, b, f32::from(h) / 359.0);
            let s = 22.0 + hot * 2.0 + down * 2.0;
            self.g.fill(rect(at - s / 2.0, c.1 - s / 2.0, s, s), s / 2.0, t.text);
            self.g.fill(rect(at - s / 2.0 + 3.0, c.1 - s / 2.0 + 3.0, s - 6.0, s - 6.0), s / 2.0, oklch(light, chroma, h.into()));
        }
        self.spot(&Id::Hue, line.inset(0.0, -10.0));
        self.tracks.push((Id::Hue, a, b));
    }

    /// What can stand in the bar. The battery and the keyboard layout only where there is one, or a choice of them.
    fn bar_chips(&self) -> Vec<(Opt, &'static str, bool, char)> {
        let q = &self.prefs;
        let mut all = vec![
            (Opt::Mark, "Mark", q.mark, MARK),
            (Opt::Desktops, "Desktops", q.desktops, i::DESKS),
            (Opt::Title, "Window title", q.title, i::TITLES),
            (Opt::Meters, "Processor", q.meters, i::CHIP),
            (Opt::Memory, "Memory", q.memory, i::MEMORY),
        ];
        all.push((Opt::Graphics, "Graphics", q.graphics, i::SCREEN));
        if q.meters || q.memory || q.graphics {
            all.push((Opt::LoadPercent, "Usage percent", q.load_percent, i::PERCENT));
        }
        all.extend([
            (Opt::Traffic, "Network speed", q.traffic, i::SPEED),
            (Opt::Weather, "Weather", q.weather, i::CLOUD),
            (Opt::Network, "Network", q.network, if self.net.wifi.is_none() { i::CABLE } else { i::WIFI[3] }),
            (Opt::Sound, "Sound", q.sound, i::VOLUME[2]),
            (Opt::Bell, "Notifications", q.bell, i::BELL),
            (Opt::Date, "Date", q.date, i::CALENDAR),
            (Opt::Listening, "Mic or camera", q.mic, i::MIC),
        ]);
        if self.items.tongues.len() > 1 {
            all.push((Opt::Language, "Language", q.language, i::KEYBOARD));
        }
        if self.items.battery.is_some() {
            all.extend([(Opt::Battery, "Battery", q.battery, i::BATTERY), (Opt::Percent, "Battery percent", q.percent, i::PERCENT)]);
        }
        all
    }
    fn set_bar(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let q = self.prefs.clone();
        self.part(p, 1, FROM);
        y = self.choose(Opt::Side, "Side", Place::WORDS, x, y, w);
        if self.many {
            y = self.choose(Opt::Screens, "Screens", crate::prefs::Screens::WORDS, x, y, w);
        }
        // An upright bar is as wide as a lying one is high.
        y = self.pull_line(Opt::Height, if q.bar_side.side().upright() { "Width" } else { "Height" }, true, x, y, w);
        y = self.group("In the bar", "", x, y, w);
        let chips = self.bar_chips();
        let shown: Vec<_> = chips.iter().map(|(o, words, on, _)| (Id::Set(*o, 0), *words, *on)).collect();
        let faces: Vec<char> = chips.iter().map(|c| c.3).collect();
        y = self.chips_with(&shown, &faces, 3, x, y, w);
        self.part(p, 2, FROM);
        y = self.group("Time and date", "", x, y, w);
        y = self.choose(Opt::Clock, "Clock", Clock::WORDS, x, y, w);
        y = self.switch_line(Opt::Seconds, "Seconds", q.seconds, x, y, w);
        // Today, written in every way. Choosing one also shows the date again.
        let today = self.today();
        let ways: Vec<String> = Dated::ALL.iter().map(|d| d.write(today)).collect();
        let ways: Vec<(Id, &str, bool)> = ways.iter().enumerate().map(|(n, s)| (Id::Set(Opt::Dated, n), s.as_str(), q.date && q.dated.at() == n)).collect();
        y = self.chips(&ways, 3, x, y + AIR, w);
        self.part(p, 3, FROM);
        y = self.group("Music", "", x, y, w);
        y = self.music_looks(x, y, w);
        // The liquid is the outline itself, and off is off: these say nothing there. Nor does the reach where every piece stands for
        // itself.
        let drawn = q.music.form().is_some();
        let from = y;
        self.muted(drawn, |s| _ = s.choose(Opt::MusicColour, "Colour", MusicColour::WORDS, x, from, w));
        self.muted(q.music.can_reach(), |s| _ = s.choose(Opt::MusicReach, "Reach", MusicReach::WORDS, x, from + SET, w));
        self.muted(drawn, |s| _ = s.choose(Opt::MusicSize, "Size", MusicSize::WORDS, x, from + 2.0 * SET, w));
        y = self.pull_line(Opt::Lively, "Liveliness", q.music != Music::Off, x, from + 3.0 * SET, w);
        if let Some(all) = self.outputs_named() {
            y = self.group("Listens to", "", x, y, w);
            // One that is not there now is not forgotten; until it is back it goes as if nothing were chosen.
            let on = self.sound.out.devices.iter().position(|d| d.id == q.music_from).map_or(0, |n| n + 1);
            let shown: Vec<_> = all.iter().enumerate().map(|(n, s)| (Id::Set(Opt::MusicFrom, n), s.as_str(), n == on)).collect();
            self.muted(q.music != Music::Off, |s| y = s.chips(&shown, 2, x, y, w));
            y = self.said("Automatic finds the output where the sound really comes out", x, y, w);
        }
        y
    }
    /// The outputs whose sound can move the bars, with the way to leave it to Suave before them; nothing where there is no choice.
    fn outputs_named(&self) -> Option<Vec<String>> {
        let all = &self.sound.out.devices;
        // Two of one maker are told apart by what they are.
        let alone = |of: &str| all.iter().filter(|d| d.of == of).count() == 1;
        let name = |d: &crate::os::sound::Device| if d.of.is_empty() || !alone(&d.of) { d.name.clone() } else { d.of.clone() };
        (all.len() > 1).then(|| std::iter::once("Automatic".into()).chain(all.iter().map(name)).collect())
    }
    /// How high the picture of the dock is: an upright side needs more.
    fn picture_h(&self) -> f32 {
        if self.dock_at.upright() {
            PICTURE * 1.6
        } else {
            PICTURE
        }
    }
    /// Is the dock chosen for the bar's side? Then it floats, and its shape has no say.
    fn on_the_bar(&self) -> bool {
        let (bar, dock) = self.wanted_sides();
        bar == dock
    }
    /// The lines about the dock's shape that mean something for the shape it has.
    fn dock_lines(&self) -> usize {
        match self.style.dock {
            Form::Attached => 4,
            Form::Straight => 3,
            Form::Floating => 8,
        }
    }
    fn set_dock(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let q = self.prefs.clone();
        self.part(p, 1, FROM);
        let (on_the_bar, from) = (self.on_the_bar(), y);
        self.muted(!on_the_bar, |s| _ = s.dock_shapes(x, from, w));
        y += SHAPE_CARD;
        if on_the_bar {
            y = self.said("On the side of the bar it floats", x, y, w);
        }
        y = self.dock_picture(x, y + 8.0, w);
        self.part(p, 2, FROM);
        y = self.group("Its shape", "", x, y, w);
        let form = self.style.dock;
        if form != Form::Straight {
            y = self.pull_line(Opt::DockRound, "Round", true, x, y, w);
        }
        y = self.pull_line(Opt::DockAir, "Air around the icons", true, x, y, w);
        y = self.pull_line(Opt::DockSpace, "Space between icons", true, x, y, w);
        y = self.choose(Opt::DockSpot, "Stands at the", DockSpot::WORDS, x, y, w);
        if form == Form::Floating {
            y = self.choose(Opt::DockLong, "Length", &["As the icons", "Whole side"], x, y, w);
            y = self.pull_line(Opt::DockGap, if on_the_bar { "Gap to the bar" } else { "Gap to the edge" }, true, x, y, w);
            y = self.pull_line(Opt::DockBody, "Background", true, x, y, w);
            y = self.switch_line(Opt::DockLine, "Line around it", q.dock_line, x, y, w);
        }
        self.part(p, 3, FROM);
        y = self.group("The dock", "", x, y, w);
        y = self.choose(Opt::DockSide, "Side", DockPlace::WORDS, x, y, w);
        y = self.choose(Opt::Dock, "Shown", Dock::WORDS, x, y, w);
        let from = y;
        self.muted(q.dock == Dock::Always, |s| _ = s.switch_line(Opt::DockRoom, "Windows end at the dock", q.dock_room, x, from, w));
        y += SET;
        y = self.pull_line(Opt::Icons, "Size", true, x, y, w);
        y = self.switch_line(Opt::Magnify, "Grow under the pointer", q.magnify, x, y, w);
        y = self.pull_line(Opt::Swell, "How much", q.magnify, x, y, w);
        y = self.switch_line(Opt::Labels, "Names under the pointer", q.labels, x, y, w);
        y = self.choose(Opt::Marks, "Open apps", Marks::WORDS, x, y, w);
        y = self.switch_line(Opt::Explorer, "Pin in Explorer's menu", q.explorer, x, y, w);
        // Last, so that the lines above stand where they always did.
        y = self.group("At its end", "", x, y, w);
        y = self.switch_line(Opt::Downloads, "Downloads folder", q.downloads, x, y, w);
        let from = y;
        self.muted(q.downloads, |s| _ = s.choose(Opt::Stack, "Its files come out as", StackView::WORDS, x, from, w));
        y += SET;
        self.switch_line(Opt::Bin, "Recycle Bin", q.bin, x, y, w)
    }
    fn set_search(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let q = self.prefs.clone();
        self.part(p, 1, FROM);
        y = self.choose(Opt::Columns, "Apps in a row", &["4", "5", "6", "7"], x, y, w);
        y = self.switch_line(Opt::Files, "Find files", q.files, x, y, w);
        y = self.switch_line(Opt::Web, "Offer the web", q.web, x, y, w);
        self.part(p, 2, FROM);
        y = self.group("Search engine", "", x, y, w);
        let engines: Vec<(Id, &str, bool)> = Engine::WORDS.iter().enumerate().map(|(n, s)| (Id::Set(Opt::Engine, n), *s, q.engine.at() == n)).collect();
        let from = y;
        self.muted(q.web, |s| _ = s.chips(&engines, 3, x, from, w));
        y += 2.0 * CHIP_PITCH;
        if q.engine == Engine::Own {
            self.part(p, 3, FROM);
            self.address_field(rect(x, y, w, FIELD_H));
            y += FIELD_H + 4.0;
            let words = if prefs::own_fits(&q.own) { "%s stands for the words" } else { "An address with https:// and %s for the words; till then, Google" };
            y = self.said(words, x, y, w);
        }
        y
    }
    /// Where an address of one's own is written.
    fn address_field(&mut self, r: Rect) {
        let t = self.theme;
        let typing = self.settings.typing;
        let (hot, _) = self.feel(&Id::Own);
        self.g.fill(r, r.h / 2.0, t.raised.mix(t.higher, if typing { 0.0 } else { hot }));
        if typing {
            self.g.ring(r.inset(1.0, 1.0), r.h / 2.0 - 1.0, 2.0, t.accent);
        }
        let text = rect(r.x + 16.0, r.y, r.w - 32.0, r.h);
        let q = self.settings.address.clone();
        let caret = self.g.width(q.before(q.caret), 14.0, 500);
        // What is longer than the field moves along with the caret.
        let off = if typing { (caret - text.w + 4.0).max(0.0) } else { 0.0 };
        if q.is_empty() {
            self.g.text("https://example.org/search?q=%s", text.moved(if typing { 5.0 } else { 0.0 }, 0.0), 14.0, 500, t.dim, Left);
        } else {
            self.g.clip(Rect { x: text.x - 2.0, w: text.w + 4.0, ..text }, 0.0);
            let (a, b) = q.range();
            if typing && a != b {
                let (from, to) = (self.g.width(q.before(a), 14.0, 500), self.g.width(q.before(b), 14.0, 500));
                self.g.fill(rect(text.x + from - off, r.y + 8.0, to - from, 20.0), 5.0, t.held);
            }
            // While it is written all of it is laid out; otherwise it ends in dots.
            let all = if typing { self.g.width(&q.text, 14.0, 500) + 4.0 } else { text.w };
            self.g.text(&q.text, Rect { x: text.x - off, w: all.max(text.w), ..text }, 14.0, 500, t.text, Left);
            self.g.unclip();
        }
        if typing {
            self.g.fill(rect(text.x + (caret - off).round(), r.y + 10.0, 2.0, 16.0), 1.0, t.accent);
        }
        self.spot(&Id::Own, r);
    }
    fn set_notes(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let banners = self.prefs.banners;
        self.part(p, 1, FROM);
        y = self.switch_line(Opt::Quiet, "Do not disturb", self.prefs.quiet, x, y, w);
        y = self.switch_line(Opt::Banners, "Show them as they arrive", banners, x, y, w);
        let from = y;
        self.muted(banners, |s| _ = s.choose(Opt::Stays, "Each stays for", &["3 s", "5 s", "10 s", "20 s"], x, from, w));
        y += SET;
        y = self.switch_line(Opt::Groups, "Group by app", self.prefs.group_news, x, y, w);
        self.part(p, 2, FROM);
        // Two lines of one sentence, closer than two of them would be.
        self.said("Which apps may say something, and when Windows is", x, y + 3.0, w);
        self.said("quiet by itself, is chosen in Windows.", x, y + 21.0, w);
        y += 2.0 * SAID;
        self.foot(p, 3, "Notification settings of Windows", x, y, w)
    }
    /// What the windows of other programs look like. All of it only where Suave has taken the place of the taskbar, for only then there is
    /// a guard that gives everything back.
    fn set_titles(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        let (q, whole) = (self.prefs.clone(), self.whole.on || self.discreet);
        self.part(p, 1, FROM);
        let from = y;
        self.muted(whole, |s| _ = s.switch_line(Opt::Tile, "Tile windows", q.tile, x, from, w));
        let from = y + SET;
        self.muted(whole && q.tile, |s| _ = s.choose(Opt::TileLayout, "Layout", Layout::WORDS, x, from, w));
        let words = match q.tile_layout {
            Layout::Spiral => "They share the screen; the newest takes half of the front one",
            Layout::Main => "One is large, and the others stand in a column beside it",
            Layout::Ribbon => "Side by side; what has no room waits beside the screen",
        };
        y = self.said(words, x, from + SET, w);
        let from = y;
        // Paled once, here: the line itself is not to do it again.
        self.muted(whole && q.tile, |s| _ = s.pull_line(Opt::TileGap, "Air between them", true, x, from, w));
        y = from + SET + AIR;
        let from = y;
        self.muted(whole, |s| _ = s.choose(Opt::Buttons, "Buttons", Buttons::WORDS, x, from, w));
        y += SET;
        let words = match whole {
            false => "Windows can be changed once Suave is installed",
            _ => "Beads: where Windows paints the buttons, as on Explorer",
        };
        y = self.said(words, x, y, w);
        y = self.said("Browsers and others that paint their own keep them", x, y - 6.0, w) + 6.0;
        self.part(p, 2, FROM);
        let from = y + AIR;
        self.muted(whole, |s| _ = s.choose(Opt::Titles, "Title bars", Titles::WORDS, x, from, w));
        y = from + SET;
        y = self.said("As Suave: glass, or its colour while Suave is solid", x, y, w);
        let from = y;
        self.muted(whole, |s| _ = s.choose(Opt::Corners, "Corners", Corners::WORDS, x, from, w));
        let from = from + SET;
        self.muted(whole, |s| _ = s.switch_line(Opt::WindowLine, "Line in Suave's colour", q.window_line, x, from, w));
        y = from + SET;
        self.said("Around windows with a title bar, lit on the front one", x, y, w)
    }
    fn set_desks(&mut self, p: f32, x: f32, mut y: f32, w: f32) -> f32 {
        self.part(p, 1, FROM);
        y = self.choose(Opt::Turn, "Changing desktops", &TURNS, x, y, w);
        let words = match answer(&self.prefs, Opt::Turn) {
            0 => "The windows glide; the wallpaper and the bar stay",
            1 => "The other desktop is there at once",
            _ => "Left to Windows, which moves the whole screen",
        };
        y = self.said(words, x, y, w);
        self.part(p, 2, FROM);
        y = self.switch_line(Opt::Names, "Names in all desktops", self.prefs.names, x, y, w);
        // While windows tile there is none.
        let (on, tile) = (self.prefs.snap_bar, self.prefs.tile);
        self.muted(!tile, |s| y = s.switch_line(Opt::SnapBar, "Snap bar of Windows at the top", on && !tile, x, y, w));
        self.part(p, 3, FROM);
        // One corner at a time: which, and then what it does.
        y = self.group("Corners of the screen", "", x, y, w);
        let shown = self.settings.corner;
        let hot = self.prefs.corners_hot();
        self.little_screen(rect(x, y, w, LITTLE_SCREEN - 8.0), usize::from(shown), hot);
        y += LITTLE_SCREEN + AIR;
        let on = hot[usize::from(shown)].at();
        let does: Vec<(Id, &str, bool)> = prefs::Hot::WORDS.iter().enumerate().map(|(n, s)| (Id::Set(Opt::Hot(shown), n), *s, on == n)).collect();
        y = self.chips(&does, 3, x, y, w);
        let set = hot.iter().filter(|h| **h != prefs::Hot::Nothing).count();
        let words = match set {
            0 => "Rest the pointer in a corner and it can do something",
            _ => "Rest the pointer in a corner for a moment",
        };
        y = self.said(words, x, y, w);
        self.action(Id::AllDesks, rect(x, y + 12.0, w, FOOT - 12.0), i::DESKS, "Show all desktops", 0.0);
        y + FOOT
    }
}
