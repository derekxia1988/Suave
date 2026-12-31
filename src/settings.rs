//! What happens when something is chosen in the settings: it counts at once. What there is to choose is in `prefs`, how it looks in
//! `view/settings`.
use crate::base::field::{Field, Take};
use crate::os::clip;
use crate::prefs::{
    self, BarShape, Buttons, Clock, Corners, Dated, Dock, DockPlace, DockShape, DockSpot, Engine, FirstDay, IconLook, Marks, Material, Mode, MonthSize, Music, MusicColour,
    MusicReach, MusicSize, Place, Prefs, Reminding, StackView, Titles, OWN_LONGEST,
};
use crate::shell::{daylight, Id, Page, Shell};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Something that can be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Opt {
    Material,
    Mode,
    IconsLook,
    Vivid,
    Clear,
    LightTint,
    DarkTint,
    AutoContrast,
    Round,
    Shadow,
    Frame,
    Pace,
    Mark,
    Desktops,
    Title,
    Date,
    Meters,
    Memory,
    Network,
    Sound,
    Bell,
    Clock,
    Seconds,
    Dated,
    Music,
    MusicColour,
    MusicReach,
    MusicFrom,
    MusicSize,
    Lively,
    Dock,
    Icons,
    Magnify,
    Swell,
    Labels,
    Marks,
    Explorer,
    Columns,
    Files,
    Web,
    Engine,
    Banners,
    Groups,
    Stays,
    Turn,
    Names,
    Daily,
    Evening,
    Side,
    Height,
    DockSide,
    Shape,
    DockShape,
    DockRound,
    DockGap,
    DockAir,
    DockSpace,
    DockLong,
    DockSpot,
    /// The Downloads stack and the Recycle Bin at the end of the dock, and how the files of the first come out.
    Downloads,
    Bin,
    Stack,
    DockBody,
    DockLine,
    FirstDay,
    MonthSize,
    WeekNumbers,
    Weekend,
    Around,
    Reminders,
    Chime,
    NextEvent,
    Battery,
    Percent,
    LoadPercent,
    Graphics,
    Traffic,
    Weather,
    Degrees,
    Language,
    Listening,
    Quiet,
    QuietFor,
    SnapBar,
    Screens,
    Buttons,
    Corners,
    WindowLine,
    Titles,
    Tile,
    TileLayout,
    TileGap,
    DockRoom,
    /// What the corner does that is being set, and which one that is.
    Hot(u8),
    HotOf,
}

/// How Suave changes desktops, as it is offered.
pub const TURNS: [&str; 3] = ["Glide", "At once", "Windows"];

/// The speed in the middle of its slider is the one it was made with; calm on one side, instant on the other.
pub fn pace_at(v: f32) -> f32 {
    let ((slow, fast), v) = (prefs::PACE, v.clamp(0.0, 1.0));
    let p = if v < 0.5 { slow + (1.0 - slow) * v * 2.0 } else { 1.0 + (fast - 1.0) * (v - 0.5) * 2.0 };
    (p * 100.0).round() / 100.0
}
pub fn pace_of(p: f32) -> f32 {
    let (slow, fast) = prefs::PACE;
    let p = p.clamp(slow, fast);
    if p < 1.0 {
        (p - slow) / (1.0 - slow) / 2.0
    } else {
        0.5 + (p - 1.0) / (fast - 1.0) / 2.0
    }
}
pub fn pace_word(p: f32) -> &'static str {
    match p {
        p if p < 0.85 => "Calm",
        p if p < 1.25 => "Quick",
        p if p < 2.4 => "Brisk",
        _ => "Instant",
    }
}

/// Is it far from one colour to the other?
fn leap(a: &Prefs, b: &Prefs) -> bool {
    let far = match (a.hue, b.hue) {
        (Some(a), Some(b)) => a.abs_diff(b).min(360 - a.abs_diff(b)) > 20,
        (a, b) => a != b,
    };
    far || (a.vivid - b.vivid).abs() > 0.3
}

fn along((low, high): (f32, f32), v: f32) -> f32 {
    low + (high - low) * v.clamp(0.0, 1.0)
}
fn part((low, high): (f32, f32), x: f32) -> f32 {
    ((x - low) / (high - low)).clamp(0.0, 1.0)
}
/// A slider at `v`, from 0 to 1. Steps are whole hundredths, so that what is shown is what counts.
pub fn slid(p: &mut Prefs, o: Opt, v: f32) {
    // To hundredths again afterwards, or the top of a range would end a hair above it.
    let step = |x: f32, s: f32| ((x / s).round() * s * 100.0).round() / 100.0;
    match o {
        Opt::Vivid => p.vivid = step(along(prefs::VIVID, v), 0.05),
        Opt::Clear => p.clear = step(v.clamp(0.0, 1.0), 0.05),
        Opt::LightTint => p.light_tint = step(v.clamp(0.0, 1.0), 0.01),
        Opt::DarkTint => p.dark_tint = step(v.clamp(0.0, 1.0), 0.01),
        Opt::Round => p.round = step(along(prefs::ROUND, v), 0.05),
        Opt::Shadow => p.shadow = step(along(prefs::SHADOW, v), 0.1),
        Opt::Frame => p.frame = (v.clamp(0.0, 1.0) * prefs::MOST_FRAME).round(),
        Opt::Pace => p.pace = pace_at(v),
        Opt::Lively => p.lively = step(along(prefs::LIVELY, v), 0.1),
        Opt::Icons => p.icons = step(along(prefs::ICONS, v), 2.0),
        Opt::Swell => p.swell = step(along(prefs::SWELL, v), 0.02),
        Opt::Height => p.bar_height = along((prefs::BAR_HEIGHT.0, prefs::BAR_HEIGHT.2), v).round(),
        Opt::DockRound => p.dock_round = step(v.clamp(0.0, 1.0), 0.05),
        Opt::DockGap => p.dock_gap = along(prefs::DOCK_GAP, v).round(),
        Opt::TileGap => p.tile_gap = along(prefs::TILE_GAP, v).round(),
        Opt::DockAir => p.dock_air = along((prefs::DOCK_AIR.0, prefs::DOCK_AIR.2), v).round(),
        Opt::DockSpace => p.dock_space = along(prefs::DOCK_SPACE, v).round(),
        Opt::DockBody => p.dock_body = step(v.clamp(0.0, 1.0), 0.05),
        _ => {}
    }
}
/// Where that slider stands, and what is written beside it.
pub fn stands(p: &Prefs, o: Opt) -> (f32, String) {
    let percent = |x: f32| format!("{} %", (x * 100.0).round());
    match o {
        Opt::Vivid => (part(prefs::VIVID, p.vivid), percent(p.vivid)),
        Opt::Clear => (p.clear, percent(p.clear)),
        Opt::LightTint => (p.light_tint, percent(p.light_tint)),
        Opt::DarkTint => (p.dark_tint, percent(p.dark_tint)),
        Opt::Round => (part(prefs::ROUND, p.round), percent(p.round)),
        Opt::Shadow => (part(prefs::SHADOW, p.shadow), percent(p.shadow)),
        Opt::Frame => (p.frame / prefs::MOST_FRAME, format!("{}", p.frame.round())),
        Opt::Pace => (pace_of(p.pace), pace_word(p.pace).into()),
        Opt::Lively => (part(prefs::LIVELY, p.lively), percent(p.lively)),
        Opt::Icons => (part(prefs::ICONS, p.icons), format!("{}", p.icons.round())),
        // Said as how much larger the icon under the pointer gets.
        Opt::Swell => (part(prefs::SWELL, p.swell), percent(p.swell)),
        Opt::Height => (part((prefs::BAR_HEIGHT.0, prefs::BAR_HEIGHT.2), p.bar_height), format!("{}", p.bar_height.round())),
        Opt::DockRound => (p.dock_round, percent(p.dock_round)),
        Opt::DockGap => (part(prefs::DOCK_GAP, p.dock_gap), format!("{}", p.dock_gap.round())),
        Opt::TileGap => (part(prefs::TILE_GAP, p.tile_gap), format!("{}", p.tile_gap.round())),
        Opt::DockAir => (part((prefs::DOCK_AIR.0, prefs::DOCK_AIR.2), p.dock_air), format!("{}", p.dock_air.round())),
        Opt::DockSpace => (part(prefs::DOCK_SPACE, p.dock_space), format!("{}", p.dock_space.round())),
        Opt::DockBody => (p.dock_body, percent(p.dock_body)),
        _ => (0.0, String::new()),
    }
}
/// The `n`th answer to a question, or the other way round for what is on or off.
pub fn chosen(p: &mut Prefs, o: Opt, n: usize) {
    let flip = |b: &mut bool| *b = !*b;
    match o {
        Opt::Material => p.material = Material::nth(n),
        Opt::AutoContrast => flip(&mut p.auto_contrast),
        Opt::Mode => (p.mode, p.held_since) = (Mode::nth(n), 0),
        Opt::IconsLook => p.icons_look = IconLook::nth(n),
        Opt::Mark => flip(&mut p.mark),
        Opt::Desktops => flip(&mut p.desktops),
        Opt::Title => flip(&mut p.title),
        Opt::Date => flip(&mut p.date),
        Opt::Meters => flip(&mut p.meters),
        Opt::Memory => flip(&mut p.memory),
        Opt::Network => flip(&mut p.network),
        Opt::Sound => flip(&mut p.sound),
        Opt::Bell => flip(&mut p.bell),
        Opt::Battery => flip(&mut p.battery),
        Opt::Percent => flip(&mut p.percent),
        Opt::LoadPercent => flip(&mut p.load_percent),
        Opt::Graphics => flip(&mut p.graphics),
        Opt::Traffic => flip(&mut p.traffic),
        Opt::Weather => flip(&mut p.weather),
        // Two are offered; that of the country is only what it was made with.
        Opt::Degrees => p.degrees = prefs::Degrees::nth(n + 1),
        Opt::Language => flip(&mut p.language),
        Opt::Listening => flip(&mut p.mic),
        Opt::Quiet => {
            flip(&mut p.quiet);
            p.quiet_until = 0;
        }
        Opt::QuietFor => (p.quiet, p.quiet_until) = (true, daylight::quiet_until(n, crate::os::now())),
        Opt::Clock => p.clock = Clock::nth(n),
        Opt::Seconds => flip(&mut p.seconds),
        Opt::Dated => (p.dated, p.date) = (Dated::nth(n), true),
        Opt::Music => p.music = Music::nth(n),
        Opt::MusicColour => p.music_colour = MusicColour::nth(n),
        Opt::MusicReach => p.music_reach = MusicReach::nth(n),
        Opt::MusicSize => p.music_size = MusicSize::nth(n),
        Opt::Dock => p.dock = Dock::nth(n),
        Opt::Magnify => flip(&mut p.magnify),
        Opt::Labels => flip(&mut p.labels),
        Opt::Marks => p.marks = Marks::nth(n),
        Opt::Explorer => flip(&mut p.explorer),
        Opt::Columns => p.columns = (prefs::COLUMNS.0 + n as u8).min(prefs::COLUMNS.1),
        Opt::Files => flip(&mut p.files),
        Opt::Web => flip(&mut p.web),
        Opt::Engine => p.engine = Engine::nth(n),
        Opt::Banners => flip(&mut p.banners),
        Opt::Groups => flip(&mut p.group_news),
        Opt::Stays => p.stays = prefs::STAYS[n.min(prefs::STAYS.len() - 1)],
        Opt::Turn => (p.glide, p.at_once) = (n < 2, n == 1),
        Opt::Names => flip(&mut p.names),
        Opt::Hot(k) => p.heat(k.into(), prefs::Hot::nth(n)),
        Opt::Daily => flip(&mut p.update_daily),
        // Left to the hand, at two hours of the clock, or with the sun.
        Opt::Evening => (p.evening, p.by_sun) = (n > 0, n >= 2),
        Opt::SnapBar => flip(&mut p.snap_bar),
        Opt::Screens => p.screens = prefs::Screens::nth(n),
        Opt::Tile => flip(&mut p.tile),
        Opt::TileLayout => p.tile_layout = prefs::Layout::nth(n),
        Opt::Buttons => {
            // They were made with the line around them and a title bar that suits them; without is a choice as well.
            if (p.buttons, Buttons::nth(n)) == (Buttons::Windows, Buttons::Beads) {
                (p.window_line, p.titles) = (true, Titles::Suave);
            }
            p.buttons = Buttons::nth(n);
        }
        Opt::Corners => p.corners = Corners::nth(n),
        Opt::WindowLine => flip(&mut p.window_line),
        Opt::Titles => p.titles = Titles::nth(n),
        Opt::DockRoom => flip(&mut p.dock_room),
        Opt::Side => p.bar_side = Place::nth(n),
        Opt::DockSide => p.dock_side = DockPlace::nth(n),
        Opt::Shape => p.bar_shape = BarShape::nth(n),
        Opt::DockShape => p.dock_shape = DockShape::nth(n),
        Opt::DockLong => p.dock_long = n == 1,
        Opt::DockSpot => p.dock_spot = DockSpot::nth(n),
        Opt::Downloads => flip(&mut p.downloads),
        Opt::Bin => flip(&mut p.bin),
        Opt::Stack => p.stack = StackView::nth(n),
        Opt::DockLine => flip(&mut p.dock_line),
        Opt::FirstDay => p.first_day = FirstDay::nth(n),
        Opt::MonthSize => p.month_size = MonthSize::nth(n),
        Opt::WeekNumbers => flip(&mut p.week_numbers),
        Opt::Weekend => flip(&mut p.weekend),
        Opt::Around => flip(&mut p.around),
        Opt::Reminders => p.reminders = Reminding::nth(n),
        Opt::Chime => flip(&mut p.chime),
        Opt::NextEvent => flip(&mut p.next_event),
        _ => {}
    }
}
/// Which answer counts.
pub fn answer(p: &Prefs, o: Opt) -> usize {
    match o {
        Opt::Material => p.material.at(),
        Opt::Mode => p.mode.at(),
        Opt::QuietFor => daylight::quiet_way(p.quiet_until),
        Opt::Evening => match (p.evening, p.by_sun) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        },
        Opt::IconsLook => p.icons_look.at(),
        Opt::Clock => p.clock.at(),
        Opt::Dated => p.dated.at(),
        Opt::Music => p.music.at(),
        Opt::MusicColour => p.music_colour.at(),
        Opt::MusicReach => p.music_reach.at(),
        Opt::MusicSize => p.music_size.at(),
        Opt::Dock => p.dock.at(),
        Opt::Marks => p.marks.at(),
        Opt::Columns => (p.columns - prefs::COLUMNS.0) as usize,
        Opt::Engine => p.engine.at(),
        Opt::Stays => (0..prefs::STAYS.len()).min_by(|a, b| (prefs::STAYS[*a] - p.stays).abs().total_cmp(&(prefs::STAYS[*b] - p.stays).abs())).unwrap_or(1),
        Opt::Turn if !p.glide => 2,
        Opt::Turn => p.at_once as usize,
        Opt::Side => p.bar_side.at(),
        Opt::Screens => p.screens.at(),
        Opt::Hot(k) => p.corners_hot().get(usize::from(k)).map_or(0, |h| h.at()),
        Opt::TileLayout => p.tile_layout.at(),
        Opt::DockSide => p.dock_side.at(),
        Opt::Shape => p.bar_shape.at(),
        Opt::DockShape => p.dock_shape.at(),
        Opt::DockLong => p.dock_long as usize,
        Opt::DockSpot => p.dock_spot.at(),
        Opt::Stack => p.stack.at(),
        Opt::FirstDay => p.first_day.at(),
        Opt::MonthSize => p.month_size.at(),
        Opt::Reminders => p.reminders.at(),
        Opt::Buttons => p.buttons.at(),
        Opt::Corners => p.corners.at(),
        Opt::Titles => p.titles.at(),
        _ => 0,
    }
}

/// As much of it as fits into so many bytes, in whole letters.
fn within(s: &str, most: usize) -> &str {
    let end = (0..=most.min(s.len())).rev().find(|k| s.is_char_boundary(*k)).unwrap_or(0);
    &s[..end]
}

/// What the settings keep while they are open.
#[derive(Default)]
pub struct Settings {
    /// The address of one's own, as it is being written.
    pub address: Field,
    pub typing: bool,
    /// A saved look is there to be loaded.
    pub saved: bool,
    /// What saving or loading came to.
    pub said: Option<&'static str>,
    /// The corner of the screen whose doing is shown.
    pub corner: u8,
}

impl Shell {
    /// Dark or light: as chosen, or as Windows is.
    pub fn wanted_dark(&self) -> bool {
        match self.prefs.mode {
            Mode::System => self.windows_dark,
            Mode::Dark => true,
            Mode::Light => false,
            Mode::Auto => daylight::dark_at(&self.prefs, crate::os::now(), crate::os::ahead()),
        }
    }
    /// The colour of everything and how strong it is.
    pub fn colouring(&self) -> (f32, f32) {
        let (h, s) = self.prefs.hue.map_or((self.hue, self.strength), |h| (h.into(), 1.0));
        (h, s * self.prefs.vivid)
    }
    /// The settings have changed from `was`: see to whatever that touches, and write them down a moment later.
    pub fn apply(&mut self, was: &Prefs) {
        self.prefs.kept();
        let p = self.prefs.clone();
        // Another town has another evening, and another screen's head may have had the hand on its Dark tile.
        let turned = p.mode == Mode::Auto && (p.held_since, &p.town) != (was.held_since, &was.town);
        if p.mode != was.mode || turned {
            self.dark = self.wanted_dark();
            if p.mode != was.mode {
                self.items.windows_set = None;
                self.windows_follow();
            }
        }
        if (p.hue, p.vivid, p.mode, p.icons_look) != (was.hue, was.vivid, was.mode, was.icons_look) || turned {
            match self.down {
                Some(Id::Hue | Id::Slide(_)) => self.follow(leap(was, &p)),
                // A hand on another screen pulls at it.
                _ if self.echo && (p.mode, p.icons_look) == (was.mode, was.icons_look) && !turned && !leap(was, &p) => {
                    self.follow(false);
                    self.told_windows = Some(Instant::now() + Duration::from_millis(300));
                }
                _ => self.recolour(),
            }
        }
        if p.title && !was.title {
            // Nobody has listened to the titles in the meantime.
            self.look_soon(0);
        }
        if !p.banners {
            (self.whole.now, self.whole.next) = (None, None);
        }
        self.items_chosen(was);
        if (p.downloads, p.bin, p.stack) != (was.downloads, was.bin, was.stack) {
            self.ends_chosen();
        }
        if (p.material, p.auto_contrast, p.dock_body, p.dock_shape) != (was.material, was.auto_contrast, was.dock_body, was.dock_shape) {
            self.choose_glass();
        }
        if p.dock_spot != was.dock_spot {
            // The icons glide to their new place.
            let new = std::mem::replace(&mut self.prefs, was.clone());
            let old = self.dock_mid_goal();
            self.prefs = new;
            let by = old - self.dock_mid_goal();
            self.style.shift.set(self.style.shift.x + by);
            self.style.shift.go(0.0);
        }
        if (p.meters, p.memory) != (was.meters, was.memory) {
            self.sys.measure(p.meters || p.memory);
        }
        self.gauges_now();
        self.weather_now();
        if p.screens != was.screens {
            // Somebody wants it so, also after a fall.
            self.heads_wanted();
            self.heads_now();
        }
        if p.tile != was.tile {
            // The keys for it are ours or not.
            self.begin_whole();
            if !p.tile {
                self.shifts.clear();
            }
        } else if (p.tile_gap, p.tile_layout, p.pace) != (was.tile_gap, was.tile_layout, was.pace) {
            // Each stage of the gliding tiles has the speed it was made with.
            if p.pace != was.pace {
                self.shifts.clear();
            }
            self.tiles_now();
        }
        if (p.glide, p.tile) != (was.glide, was.tile) {
            self.stills_now();
        }
        if p.glide != was.glide {
            // The keys for it are ours or not.
            self.begin_whole();
        }
        if (p.snap_bar, p.bar_side) != (was.snap_bar, was.bar_side) {
            self.snap_now();
        }
        if (p.buttons, p.corners, p.window_line, p.titles) != (was.buttons, was.corners, was.window_line, was.titles) {
            self.windows_now();
        }
        if p.update_daily != was.update_daily {
            self.newer_daily();
        }
        if (p.evening, p.by_sun) != (was.evening, was.by_sun) || p.by_sun && p.town != was.town {
            self.night_look();
        }
        // A tour changes no registry.
        if p.explorer != was.explorer && !self.discreet && self.leads() {
            crate::os::asked::keep_verbs(p.explorer);
        }
        if p.month_size != was.month_size {
            self.planner.view = crate::planner::VIEW;
        }
        if (p.first_day, p.month_size, p.week_numbers) != (was.first_day, was.month_size, was.week_numbers) {
            self.diary.marked = false;
            self.diary.stale();
        }
        if (p.reminders, p.next_event) != (was.reminders, was.next_event) {
            self.diary_fetch();
            self.plan();
            self.near_now(true);
        }
        if p.music_from != was.music_from {
            crate::ear::from(&p.music_from);
        }
        if p.own != was.own && self.settings.address.text.trim() != p.own {
            self.settings.address = Field::new(&p.own);
            self.settings.typing = false;
        }
        self.moved_bar(was);
        self.kept_chosen();
    }
    /// One of the answers was clicked.
    pub fn set(&mut self, o: Opt, n: usize) {
        if o == Opt::HotOf {
            // Nothing is changed, only shown.
            self.settings.corner = n.min(prefs::CORNERS.len() - 1) as u8;
            return self.touch();
        }
        let was = self.prefs.clone();
        if o == Opt::MusicFrom {
            // The first says that it is to be found out.
            self.prefs.music_from = n.checked_sub(1).and_then(|n| self.sound.out.devices.get(n)).map(|d| d.id.clone()).unwrap_or_default();
        }
        chosen(&mut self.prefs, o, n);
        let homeless = o == Opt::Weather && self.prefs.weather && self.prefs.town.is_empty();
        self.settings.typing = false;
        self.apply(&was);
        // Without a town there is no weather: to where one is typed.
        if homeless && self.open == Some(crate::shell::Panel::Quick) {
            self.quick(Page::Weather);
        }
    }
    /// A slider is at `v`.
    pub fn slide_to(&mut self, o: Opt, v: f32) {
        let was = self.prefs.clone();
        slid(&mut self.prefs, o, v);
        if self.prefs != was {
            self.apply(&was);
        }
    }
    /// The line of colours is at `v`: from then on the colour is one's own.
    pub fn hue_to(&mut self, v: f32) {
        let was = self.prefs.clone();
        self.prefs.hue = Some((v.clamp(0.0, 1.0) * 359.0).round() as u16);
        if self.prefs != was {
            self.apply(&was);
        }
    }
    pub fn wallpaper_hue(&mut self) {
        let was = self.prefs.clone();
        self.prefs.hue = None;
        self.apply(&was);
    }
    pub fn preset(&mut self, n: usize) {
        let was = self.prefs.clone();
        self.prefs = self.prefs.preset(n);
        self.apply(&was);
    }
    pub fn save_look(&mut self) {
        // A tour only writes where it was told to.
        let may = !self.discreet || std::env::var_os("SUAVE_HOME").is_some();
        self.settings.said =
            Some(if may && self.real.as_ref().unwrap_or(&self.prefs).save_look() { "Saved as look.toml, beside your settings" } else { "The file could not be written" });
        self.settings.saved |= Prefs::look_file().is_file();
    }
    pub fn load_look(&mut self) {
        let Ok(text) = std::fs::read_to_string(Prefs::look_file()) else {
            self.settings.said = Some("The saved look could not be read");
            return;
        };
        let Some(look) = self.prefs.with_look(&text) else {
            self.settings.said = Some("There is no look in look.toml");
            return;
        };
        let was = std::mem::replace(&mut self.prefs, look);
        self.settings.said = Some("Your saved look is back");
        self.apply(&was);
    }
    /// Everything as it was made. The saved look stays where it is.
    pub fn reset(&mut self) {
        let was = std::mem::take(&mut self.prefs);
        self.settings.typing = false;
        self.apply(&was);
    }
    /// One of the pages is turned to.
    pub fn settings_open(&mut self) {
        self.settings.typing = false;
        self.settings.said = None;
        self.settings.address = Field::new(&self.prefs.own);
        if self.page == Page::Calendar {
            self.calendar_settings_open();
        }
        // Only the page that offers to load it has to know.
        if self.page == Page::Look {
            self.settings.saved = Prefs::look_file().is_file();
        }
    }

    // ---------------------------------------------------------------- the address of one's own

    fn address_changed(&mut self) {
        // Somebody may paste a book. What is shown is what counts, so the field ends where the setting does.
        let text = &self.settings.address.text;
        if text.len() > OWN_LONGEST {
            self.settings.address = Field::new(within(text, OWN_LONGEST));
        }
        let new = self.settings.address.text.trim().to_string();
        if new != self.prefs.own {
            self.prefs.own = new;
            self.kept_chosen();
        }
        self.touch();
    }
    pub fn address_type(&mut self, c: char) {
        if !c.is_control() && self.settings.address.text.len() < OWN_LONGEST {
            self.settings.address.insert(&c.to_string());
            self.address_changed();
        }
    }
    pub fn address_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        if k == VK_RETURN {
            self.settings.typing = false;
        } else {
            self.settings.address.key(k.0, ctrl, shift, Take::Trimmed, &mut clip::Shared);
        }
        self.address_changed();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const SLIDERS: [Opt; 18] = [
        Opt::Vivid,
        Opt::Clear,
        Opt::LightTint,
        Opt::DarkTint,
        Opt::Round,
        Opt::Shadow,
        Opt::Frame,
        Opt::Pace,
        Opt::Lively,
        Opt::Icons,
        Opt::Swell,
        Opt::Height,
        Opt::DockRound,
        Opt::DockGap,
        Opt::TileGap,
        Opt::DockAir,
        Opt::DockSpace,
        Opt::DockBody,
    ];
    #[test]
    fn every_slider_reaches_both_ends_and_stays_where_it_is_put() {
        for o in SLIDERS {
            let at = |v| {
                let mut p = Prefs::default();
                slid(&mut p, o, v);
                let mut kept = p.clone();
                kept.kept();
                assert_eq!(p, kept, "{o:?} at {v} is out of bounds");
                p
            };
            assert_ne!(at(0.0), at(1.0), "{o:?}");
            assert_eq!(at(-3.0), at(0.0));
            assert_eq!(at(7.0), at(1.0));
            for v in [0.0, 0.2, 0.5, 0.8, 1.0] {
                let p = at(v);
                let mut again = p.clone();
                slid(&mut again, o, stands(&p, o).0);
                assert_eq!(p, again, "{o:?} at {v} moves when it is only touched");
            }
            // As it was made, a slider shows that.
            let mut p = Prefs::default();
            slid(&mut p, o, stands(&Prefs::default(), o).0);
            assert_eq!(p, Prefs::default(), "{o:?}");
        }
        assert_eq!((pace_at(0.0), pace_at(0.5), pace_at(1.0)), (prefs::PACE.0, 1.0, prefs::PACE.1));
        assert_eq!([0.55, 1.0, 1.6, 3.0].map(pace_word), ["Calm", "Quick", "Brisk", "Instant"]);
    }
    #[test]
    fn a_small_step_of_the_hand_is_no_leap() {
        let of = |hue, vivid| Prefs { hue, vivid, ..Default::default() };
        assert!(!leap(&of(Some(5), 1.0), &of(Some(355), 1.0)));
        assert!(leap(&of(Some(5), 1.0), &of(Some(180), 1.0)));
        assert!(leap(&of(None, 1.0), &of(Some(5), 1.0)));
        assert!(!leap(&of(None, 1.0), &of(None, 1.05)) && leap(&of(None, 1.0), &of(None, 1.7)));
    }
    #[test]
    fn a_long_address_is_cut_between_letters() {
        assert_eq!(within("https", 300), "https");
        assert_eq!(within("aäb", 2), "a");
        assert_eq!(within("aäb", 3), "aä");
        assert_eq!(within(&"ü".repeat(400), OWN_LONGEST).len(), OWN_LONGEST);
    }
    #[test]
    fn what_is_chosen_is_what_is_shown() {
        for (o, answers) in [
            (Opt::Material, Material::ALL.len()),
            (Opt::Mode, 4),
            (Opt::Clock, 3),
            (Opt::QuietFor, 3),
            (Opt::Evening, 3),
            (Opt::Dated, 6),
            (Opt::Music, 3),
            (Opt::Dock, 3),
            (Opt::Marks, 2),
            (Opt::Columns, 4),
            (Opt::Engine, 5),
            (Opt::Stays, 4),
            (Opt::Turn, 3),
            (Opt::Side, 4),
            (Opt::Screens, 2),
            (Opt::TileLayout, 3),
            (Opt::DockSide, 5),
            (Opt::Shape, 4),
            (Opt::DockShape, 4),
            (Opt::DockLong, 2),
            (Opt::DockSpot, 3),
            (Opt::Stack, 2),
            (Opt::FirstDay, 4),
            (Opt::MonthSize, 2),
            (Opt::Reminders, 7),
            (Opt::Hot(0), 7),
            (Opt::Hot(3), 7),
        ] {
            for n in 0..answers {
                let mut p = Prefs::default();
                chosen(&mut p, o, n);
                assert_eq!(answer(&p, o), n, "{o:?}");
            }
        }
        for o in [Opt::Mark, Opt::Desktops, Opt::Title, Opt::Date, Opt::Meters, Opt::Memory, Opt::Network, Opt::Sound, Opt::Bell, Opt::Seconds] {
            let mut p = Prefs::default();
            chosen(&mut p, o, 0);
            assert_ne!(p, Prefs::default(), "{o:?}");
            chosen(&mut p, o, 0);
            assert_eq!(p, Prefs::default(), "{o:?}");
        }
        for o in [
            Opt::Magnify,
            Opt::Labels,
            Opt::Explorer,
            Opt::Files,
            Opt::Web,
            Opt::Banners,
            Opt::Names,
            Opt::Daily,
            Opt::AutoContrast,
            Opt::DockLine,
            Opt::WeekNumbers,
            Opt::Weekend,
            Opt::Around,
            Opt::Chime,
            Opt::NextEvent,
            Opt::Battery,
            Opt::Percent,
            Opt::LoadPercent,
            Opt::Graphics,
            Opt::Traffic,
            Opt::Weather,
            Opt::Language,
            Opt::Listening,
            Opt::Quiet,
            Opt::SnapBar,
            Opt::Tile,
            Opt::WindowLine,
            Opt::DockRoom,
            Opt::Downloads,
            Opt::Bin,
        ] {
            let mut p = Prefs::default();
            chosen(&mut p, o, 0);
            assert_ne!(p, Prefs::default(), "{o:?}");
        }
        // Choosing how the date is written shows it again.
        let mut p = Prefs { date: false, ..Default::default() };
        chosen(&mut p, Opt::Dated, 2);
        assert!(p.date);
    }
}
