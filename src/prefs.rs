//! What can be chosen, kept in one small file. Whatever is missing or wrong in it is as it was made.
use crate::base::date::{Date, DAYS, DAYS_LONG, MONTHS};
use crate::base::find::encode;
use crate::base::flat::{self, Value};
use crate::base::music::Form;
use crate::base::side::Side;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

/// What a setting can be: read from the file, and written into it.
trait Kind: Sized + Clone {
    fn of(v: &Value) -> Option<Self>;
    /// None: nothing is written.
    fn in_file(&self) -> Option<String>;
}
impl Kind for bool {
    fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Yes(b) => Some(*b),
            _ => None,
        }
    }
    fn in_file(&self) -> Option<String> {
        Some(if *self { "true" } else { "false" }.into())
    }
}
impl Kind for f32 {
    fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Broken(v) => Some(*v as f32),
            Value::Whole(v) => Some(*v as f32),
            _ => None,
        }
    }
    fn in_file(&self) -> Option<String> {
        Some(format!("{self:?}"))
    }
}
impl Kind for u8 {
    fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Whole(v) => u8::try_from(*v).ok(),
            _ => None,
        }
    }
    fn in_file(&self) -> Option<String> {
        Some(self.to_string())
    }
}
impl Kind for i64 {
    fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Whole(v) => Some(*v),
            _ => None,
        }
    }
    fn in_file(&self) -> Option<String> {
        Some(self.to_string())
    }
}
impl Kind for Option<u16> {
    fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Whole(v) => u16::try_from(*v).ok().map(Some),
            _ => None,
        }
    }
    fn in_file(&self) -> Option<String> {
        self.map(|v| v.to_string())
    }
}
impl Kind for String {
    fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Words(w) => Some(w.clone()),
            _ => None,
        }
    }
    fn in_file(&self) -> Option<String> {
        Some(flat::words(self))
    }
}
/// The name of an answer as it stands in the file: `DayMonth` is `day-month`.
fn filed(answer: &str) -> String {
    let mut s = String::new();
    for c in answer.chars() {
        if c.is_ascii_uppercase() && !s.is_empty() {
            s.push('-');
        }
        s.push(c.to_ascii_lowercase());
    }
    s
}

/// A question with a few answers. The first word after the name is the answer nobody had to give.
/// What the looks of the music in 0.3.0 have become. Only asked where a word means nothing any more.
fn renamed(old: &str) -> &str {
    match old {
        "wave" | "ribbon" => "silk",
        "roots" => "tide",
        "glow" => "aurora",
        _ => old,
    }
}
macro_rules! choice {
    ($(#[$about:meta])* $question:ident, $usual:ident { $($answer:ident = $word:literal),+ }) => {
        $(#[$about])*
        #[derive(PartialEq, Eq, Clone, Copy, Debug)]
        pub enum $question { $($answer),+ }
        impl Kind for $question {
            fn of(v: &Value) -> Option<Self> {
                let Value::Words(w) = v else { return None };
                let named = |w: &str| [$((stringify!($answer), Self::$answer)),+].into_iter().find(|a| filed(a.0) == w).map(|a| a.1);
                named(w).or_else(|| named(renamed(w)))
            }
            fn in_file(&self) -> Option<String> {
                Some(flat::words(&filed([$(stringify!($answer)),+][self.at()])))
            }
        }
        impl $question {
            /// As they stand in the settings.
            #[allow(dead_code)]
            pub const WORDS: &'static [&'static str] = &[$($word),+];
            pub const ALL: &'static [Self] = &[$(Self::$answer),+];
            pub fn at(self) -> usize {
                self as usize
            }
            /// The nth answer; past the end it is the last one.
            pub fn nth(n: usize) -> Self {
                Self::ALL[n.min(Self::ALL.len() - 1)]
            }
        }
        impl Default for $question {
            fn default() -> Self {
                Self::$usual
            }
        }
    };
}
choice!(
    /// Which screens have a bar and a dock.
    Screens, Every { Every = "All of them", Main = "The main one" }
);
choice!(
    /// How windows share the screen while they tile.
    Layout, Spiral { Spiral = "Spiral", Main = "Main", Ribbon = "Ribbon" }
);
choice!(
    /// What a corner of the screen does when the pointer rests in it.
    Hot, Nothing { Nothing = "Nothing", Desks = "All desktops", Desktop = "Desktop", Search = "Search", Quick = "Quick settings", News = "Notifications", Lock = "Lock" }
);
/// The corners, in the order they are written down and shown.
pub const CORNERS: [&str; 4] = ["Top left", "Top right", "Bottom left", "Bottom right"];
choice!(Material, Solid { Solid = "Solid", Glass = "Glass", LiquidGlass = "Liquid Glass" });
choice!(
    /// What the app icons are dressed in, in the dock, the search, the switcher and wherever else they stand.
    IconLook, Plain { Plain = "As they are", Dark = "Dark", Tinted = "Tinted", Clear = "Clear" }
);
choice!(
    /// The side of the screen the bar stands at.
    Place, Top { Top = "Top", Bottom = "Bottom", Left = "Left", Right = "Right" }
);
choice!(
    /// Where the dock stands: across from the bar, or at a side of its own. At the bar's side it stands on the bar.
    DockPlace, Across { Across = "Across", Bottom = "Bottom", Left = "Left", Right = "Right", Top = "Top" }
);
impl Place {
    pub fn side(self) -> Side {
        match self {
            Place::Top => Side::Top,
            Place::Bottom => Side::Bottom,
            Place::Left => Side::Left,
            Place::Right => Side::Right,
        }
    }
}
impl DockPlace {
    pub fn side(self, bar: Side) -> Side {
        match self {
            DockPlace::Across => bar.across(),
            DockPlace::Bottom => Side::Bottom,
            DockPlace::Left => Side::Left,
            DockPlace::Right => Side::Right,
            DockPlace::Top => Side::Top,
        }
    }
}
choice!(
    /// How the bar stands: one with a frame around the screen, a plain strip, a piece by itself, or three of them.
    BarShape, Frame { Frame = "Frame", Straight = "Straight", Floating = "Floating", Islands = "Islands" }
);
choice!(
    /// The dock's own shape: as the bar has it, swelling out of its side, a strip along it, or a piece by itself.
    DockShape, Bar { Bar = "As the bar", Attached = "Attached", Straight = "Straight", Floating = "Floating" }
);
choice!(
    /// How the files of the Downloads stack come out.
    StackView, Fan { Fan = "Fan", Grid = "Grid" }
);
choice!(
    /// Where the dock's icons stand along its side.
    DockSpot, Middle { Start = "Start", Middle = "Middle", End = "End" }
);
impl BarShape {
    /// Off the edge of the screen, in pieces of its own.
    pub fn floats(self) -> bool {
        matches!(self, BarShape::Floating | BarShape::Islands)
    }
}
choice!(
    /// The buttons of the windows of other programs.
    Buttons, Windows { Windows = "Windows", Beads = "Beads" }
);
choice!(
    /// The title bars of the windows of other programs: as Windows has them, or of what Suave is made of.
    Titles, Windows { Windows = "Windows", Suave = "As Suave" }
);
choice!(
    /// How round the corners of all windows are, of what Windows offers.
    Corners, Windows { Windows = "Windows", Small = "Small", Square = "Square" }
);
choice!(
    /// Dark or light, or whatever Windows is.
    Mode, System { System = "As Windows", Dark = "Dark", Light = "Light", Auto = "Auto" }
);
choice!(
    /// What the bar does while music plays.
    Music, Bars { Off = "Off", Bars = "Bars", Liquid = "Liquid", Silk = "Silk", Aurora = "Aurora", Beads = "Beads", Tide = "Tide", Dots = "Dots", Blocks = "Blocks" }
);
impl Music {
    /// The picture that stands beside the pill. None where there is nothing to draw: the liquid is the outline itself.
    pub fn form(self) -> Option<Form> {
        match self {
            Music::Off | Music::Liquid => None,
            Music::Bars => Some(Form::Bars),
            Music::Silk => Some(Form::Silk),
            Music::Aurora => Some(Form::Aurora),
            Music::Beads => Some(Form::Beads),
            Music::Tide => Some(Form::Tide),
            Music::Dots => Some(Form::Dots),
            Music::Blocks => Some(Form::Blocks),
        }
    }
}
impl Prefs {
    /// Does the music reach along the whole bar? Only what is one line or one light can: it is made of as many pieces however long
    /// it is. Where every piece stands for itself, a long bar would take several times as many, and as many times the work.
    pub fn reaches(&self) -> bool {
        self.music_reach == MusicReach::Whole && self.music.can_reach()
    }
}
impl Music {
    pub fn can_reach(self) -> bool {
        matches!(self, Music::Silk | Music::Aurora | Music::Tide)
    }
}
choice!(
    /// The colour of the music: the accent, the accent that turns into a second colour further out, or that of the song's picture.
    MusicColour, Accent { Accent = "Accent", Fading = "Fading", Song = "Song" }
);
choice!(
    /// How far the music reaches along the bar.
    MusicReach, Near { Near = "By the clock", Whole = "Whole bar" }
);
choice! {
    /// How the weather is counted: as in the country Windows is set to, unless one is chosen.
    Degrees, Country { Country = "Country", Celsius = "Celsius", Fahrenheit = "Fahrenheit" }
}
choice!(
    /// How large its pieces are, and so how many there are.
    MusicSize, Normal { Thin = "Thin", Normal = "Normal", Wide = "Wide" }
);
choice!(
    /// When the dock is there: while nothing covers it, all the time, or only when the pointer asks for it.
    Dock, Free { Touch = "On touch", Free = "When free", Always = "Always" }
);
choice!(
    /// What stands under an app that is open.
    Marks, Lines { Lines = "Lines", Dots = "Dots" }
);
choice!(Clock, System { System = "Windows", H12 = "12 h", H24 = "24 h" });
choice!(
    /// How the date is written in the bar.
    Dated, DayMonth { DayMonth = "Sat 26 Dec", Month = "26 Dec", Day = "Saturday 26", Slash = "26/12", Us = "12/26", Iso = "2026-12-26" }
);
impl Dated {
    pub fn write(self, d: Date) -> String {
        let (day, month) = (DAYS[d.weekday()], &MONTHS[d.m as usize - 1][..3]);
        match self {
            Dated::DayMonth => format!("{day} {} {month}", d.d),
            Dated::Month => format!("{} {month}", d.d),
            Dated::Day => format!("{} {}", DAYS_LONG[d.weekday()], d.d),
            Dated::Slash => format!("{}/{}", d.d, d.m),
            Dated::Us => format!("{}/{}", d.m, d.d),
            Dated::Iso => format!("{}-{:02}-{:02}", d.y, d.m, d.d),
        }
    }
}
choice!(
    /// The day a week of the calendar begins with.
    FirstDay, Windows { Windows = "Windows", Monday = "Mon", Sunday = "Sun", Saturday = "Sat" }
);
choice!(
    /// How large the month is drawn, and the panel with it.
    MonthSize, Compact { Compact = "Compact", Large = "Large" }
);
choice!(
    /// How long before an event it is reminded of, where its line says nothing else.
    Reminding, AtTime { Off = "Off", AtTime = "At time", Five = "5 min", Ten = "10 min", Thirty = "30 min", Hour = "1 h", Day = "1 day" }
);
impl Reminding {
    pub fn minutes(self) -> Option<u32> {
        [None, Some(0), Some(5), Some(10), Some(30), Some(60), Some(1440)][self.at()]
    }
}
choice!(
    /// Who is asked when something is looked for on the web.
    Engine, Google { Google = "Google", DuckDuckGo = "DuckDuckGo", Bing = "Bing", Kagi = "Kagi", Own = "Own address" }
);
impl Engine {
    fn address(self) -> &'static str {
        match self {
            Engine::Google | Engine::Own => "https://www.google.com/search?q=%s",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=%s",
            Engine::Bing => "https://www.bing.com/search?q=%s",
            Engine::Kagi => "https://kagi.com/search?q=%s",
        }
    }
}
/// An address of one's own is only used when it is a web address with a place for the words: it is handed to Windows to open.
pub fn own_fits(s: &str) -> bool {
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    let plain = !s.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"');
    plain && s.len() <= OWN_LONGEST && rest.is_some_and(|r| !r.starts_with(['/', '?', '#', '%']) && !r.is_empty()) && s.contains("%s")
}
pub const OWN_LONGEST: usize = 300;
const ZONE_LONGEST: usize = 128;
/// The names of a town and its region, in letters of any script, and where it is.
const TOWN_LONGEST: usize = 512;

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    // How it looks.
    pub material: Material,
    pub mode: Mode,
    pub icons_look: IconLook,
    /// The hue of everything, in degrees. None: from the wallpaper.
    pub hue: Option<u16>,
    /// How strong that colour is: 1 as it was made, below it muted, above it vivid.
    pub vivid: f32,
    /// How clear the glass is, from frosted to clear.
    pub clear: f32,
    /// Minimum tint on Liquid Glass at full transparency, for each theme.
    pub light_tint: f32,
    pub dark_tint: f32,
    pub auto_contrast: bool,
    /// How round the corners are, 1 as it was made.
    pub round: f32,
    pub shadow: f32,
    /// How wide the frame is beside and below the windows.
    pub frame: f32,
    /// How fast things move, 1 as it was made.
    pub pace: f32,
    // The bar.
    pub bar_shape: BarShape,
    pub bar_side: Place,
    /// How high the bar is, and how wide where it stands upright.
    pub bar_height: f32,
    pub mark: bool,
    pub desktops: bool,
    pub title: bool,
    pub date: bool,
    pub dated: Dated,
    pub seconds: bool,
    pub clock: Clock,
    /// How busy the processor is, in the bar.
    pub meters: bool,
    pub memory: bool,
    /// Beside each of these two rings, how much it is in figures.
    pub load_percent: bool,
    /// A ring for the graphics card, and what goes over the network in figures.
    pub graphics: bool,
    pub traffic: bool,
    /// The output whose sound moves the bars, by its name in Windows. Empty: the one in use, or where its sound comes out.
    pub music_from: String,
    /// The weather, and the town it is asked for: its name, or two numbers. Without a town nobody is asked.
    pub weather: bool,
    pub town: String,
    pub degrees: Degrees,
    pub network: bool,
    pub sound: bool,
    pub bell: bool,
    /// The battery, on a computer that has one, and how full it is in figures beside it.
    pub battery: bool,
    pub percent: bool,
    /// The keyboard layout, where there are two or more.
    pub language: bool,
    /// A dot while a program listens or looks.
    pub mic: bool,
    pub music: Music,
    pub lively: f32,
    pub music_colour: MusicColour,
    pub music_reach: MusicReach,
    pub music_size: MusicSize,
    // The dock.
    pub dock_shape: DockShape,
    /// How round the dock is, from nearly square to a full pill.
    pub dock_round: f32,
    /// The air between a floating dock and the edge of the screen, between its own edge and the icons, and between two icons.
    pub dock_gap: f32,
    pub dock_air: f32,
    pub dock_space: f32,
    /// A floating dock as long as its side, not only as its icons.
    pub dock_long: bool,
    pub dock_spot: DockSpot,
    /// The Downloads folder and the Recycle Bin at the end of the dock, and how the files of the first come out.
    pub downloads: bool,
    pub bin: bool,
    pub stack: StackView,
    /// How much of a floating dock's body there is: all of it, some as glass, or none.
    pub dock_body: f32,
    /// A thin line around a floating dock.
    pub dock_line: bool,
    pub dock_side: DockPlace,
    pub dock: Dock,
    /// Where it is always shown, windows end at it.
    pub dock_room: bool,
    /// The size of its icons.
    pub icons: f32,
    pub magnify: bool,
    pub swell: f32,
    pub labels: bool,
    pub marks: Marks,
    /// "Pin to Suave's dock" in the menu Explorer has for programs, shortcuts and folders.
    pub explorer: bool,
    // Search.
    pub columns: u8,
    pub files: bool,
    pub web: bool,
    pub engine: Engine,
    /// An address of one's own, with %s where the words go.
    pub own: String,
    // Notifications.
    pub banners: bool,
    /// The notifications of one app lie as a stack in the list.
    pub group_news: bool,
    /// Do not disturb: nothing comes down from the bar, all of it waits in the list.
    pub quiet: bool,
    /// Until when, in seconds as `os::now` counts them; 0: until it is turned off.
    pub quiet_until: i64,
    /// Leave Windows its bar of snap layouts, which comes down from the upper edge while a window is dragged there.
    pub snap_bar: bool,
    pub screens: Screens,
    /// Windows stand beside each other and share the room, with so much air between two.
    pub tile: bool,
    pub tile_layout: Layout,
    pub tile_gap: f32,
    /// What the windows of other programs look like: their buttons, their corners, and the line around them.
    pub buttons: Buttons,
    pub corners: Corners,
    pub titles: Titles,
    pub window_line: bool,
    /// For how many seconds a banner stays.
    pub stays: f32,
    // Desktops.
    /// Suave glides from desktop to desktop itself; Windows would take the bar along.
    pub glide: bool,
    /// There at once instead of gliding.
    pub at_once: bool,
    pub names: bool,
    /// The corners of a screen, as in `CORNERS`.
    pub hot_top_left: Hot,
    pub hot_top_right: Hot,
    pub hot_bottom_left: Hot,
    pub hot_bottom_right: Hot,
    // The calendar.
    pub first_day: FirstDay,
    pub month_size: MonthSize,
    pub week_numbers: bool,
    /// Saturday and Sunday set apart.
    pub weekend: bool,
    /// The days of the months before and after are shown.
    pub around: bool,
    /// Another time zone under the clock of the home panel, by its name in Windows, and what to call it. Empty: none.
    pub zone: String,
    pub zone_name: String,
    pub reminders: Reminding,
    /// A sound with a reminder.
    pub chime: bool,
    /// What begins within the hour stands beside the date in the bar.
    pub next_event: bool,
    /// Ask GitHub once a day for a newer version. Only for those who choose it: by itself Suave sends nothing.
    pub update_daily: bool,
    /// The night light goes on in the evening and off in the morning.
    pub evening: bool,
    /// And then at sunset and sunrise of the weather's town, where one is chosen.
    pub by_sun: bool,
    /// What was chosen by hand while dark and light come by themselves, and when. 0: nothing. It holds until the next change.
    pub held_since: i64,
    pub held_dark: bool,
}

/// Every setting by the name it has in the file, so that none is read or written by hand.
macro_rules! settings {
    ($($name:ident $key:literal),+) => {
        impl Prefs {
            /// Take `v` for the setting of this name, if it fits.
            fn set(&mut self, key: &str, v: &Value) {
                match key {
                    $($key => {
                        if let Some(v) = Kind::of(v) {
                            self.$name = v;
                        }
                    })+
                    _ => {}
                }
            }
            /// The setting of this name, as it is in `from`.
            fn copy(&mut self, key: &str, from: &Prefs) {
                match key {
                    $($key => self.$name = from.$name.clone(),)+
                    _ => {}
                }
            }
            /// The same with nothing that somebody else's driver or window has a part in: for one that has fallen, nobody knows why.
            pub fn careful(&self) -> Prefs {
                let d = Prefs::default();
                Prefs {
                    material: Material::Solid,
                    music: Music::Off,
                    screens: Screens::Main,
                    glide: false,
                    tile: false,
                    window_line: false,
                    buttons: d.buttons,
                    corners: d.corners,
                    titles: d.titles,
                    dock_body: d.dock_body,
                    ..self.clone()
                }
            }
            /// Take over what somebody has changed, who began from `base`. All else stays as it is here.
            pub fn follow(&mut self, base: &Prefs, new: &Prefs) {
                $(if new.$name != base.$name {
                    self.$name = new.$name.clone();
                })+
            }
            /// Name and value of every setting there is something to say about.
            fn lines(&self) -> Vec<(&'static str, String)> {
                // A setting that is not named below would never be written down: then this does not build.
                let Prefs { $($name: _),+ } = self;
                [$(($key, Kind::in_file(&self.$name))),+].into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
            }
        }
    };
}
settings!(
    material "material", mode "mode", icons_look "icons-look", hue "hue", vivid "vivid", clear "clear", light_tint "light-tint", dark_tint "dark-tint", auto_contrast "auto-contrast",
    round "round", shadow "shadow", frame "frame", pace "pace", mark "mark",
    desktops "desktops", title "title", date "date", dated "dated", seconds "seconds", clock "clock", meters "meters", memory "memory", load_percent "load-percent", graphics "graphics", traffic "network-speed", weather "weather", town "weather-town", degrees "degrees",
    network "network", sound "sound", bell "bell", music "music", lively "lively", dock "dock", icons "icons", magnify "magnify", swell "swell",
    labels "labels", marks "marks", explorer "explorer", columns "columns", files "files", web "web", engine "engine", own "own", banners "banners", group_news "notification-groups", stays "stays",
    glide "glide", at_once "at-once", names "names", hot_top_left "corner-top-left", hot_top_right "corner-top-right", hot_bottom_left "corner-bottom-left", hot_bottom_right "corner-bottom-right", update_daily "update-daily", evening "night-light-by-itself", bar_side "bar-side", bar_height "bar-height", dock_side "dock-side",
    bar_shape "bar-shape", dock_shape "dock-shape", dock_round "dock-round", dock_gap "dock-gap", dock_air "dock-air", dock_space "dock-space",
    dock_long "dock-long", dock_spot "dock-place", dock_body "dock-body", dock_line "dock-line",
    downloads "dock-downloads", bin "dock-bin", stack "stack-view",
    music_colour "music-colour", music_reach "music-reach", music_size "music-size", music_from "music-listens-to",
    first_day "first-day", month_size "month-size", week_numbers "week-numbers", weekend "weekend-apart", around "days-around", zone "second-zone",
    zone_name "second-zone-name", reminders "reminders", chime "reminder-sound", next_event "next-in-bar",
    battery "battery", percent "percent", language "language", mic "mic", quiet "do-not-disturb", snap_bar "snap-bar", screens "screens", tile "tile", tile_layout "tile-layout", tile_gap "tile-gap", buttons "window-buttons", corners "window-corners", window_line "window-line", titles "title-bars", dock_room "dock-room",
    quiet_until "do-not-disturb-until", by_sun "night-light-by-the-sun", held_since "dark-by-hand-since", held_dark "dark-by-hand"
);
impl Default for Prefs {
    fn default() -> Self {
        Self {
            material: Default::default(),
            mode: Default::default(),
            icons_look: Default::default(),
            hue: None,
            vivid: 1.0,
            clear: 0.5,
            light_tint: LIGHT_TINT,
            dark_tint: DARK_TINT,
            auto_contrast: true,
            round: 1.0,
            shadow: 1.0,
            frame: 10.0,
            pace: 1.0,
            bar_shape: Default::default(),
            bar_side: Default::default(),
            bar_height: BAR_HEIGHT.1,
            mark: true,
            desktops: false,
            title: true,
            date: true,
            dated: Default::default(),
            seconds: false,
            clock: Default::default(),
            meters: true,
            memory: true,
            load_percent: false,
            graphics: false,
            traffic: false,
            weather: false,
            town: String::new(),
            music_from: String::new(),
            degrees: Degrees::Country,
            network: true,
            sound: true,
            bell: true,
            battery: true,
            percent: false,
            language: true,
            mic: true,
            music: Default::default(),
            lively: 1.0,
            dock_shape: Default::default(),
            dock_round: DOCK_ROUND,
            dock_gap: 10.0,
            dock_air: DOCK_AIR.1,
            dock_space: 10.0,
            dock_long: false,
            dock_spot: Default::default(),
            downloads: false,
            bin: false,
            stack: Default::default(),
            dock_body: 1.0,
            dock_line: false,
            music_colour: Default::default(),
            music_reach: Default::default(),
            music_size: Default::default(),
            dock_side: Default::default(),
            dock: Default::default(),
            icons: 44.0,
            magnify: true,
            swell: 0.42,
            labels: true,
            marks: Default::default(),
            explorer: true,
            columns: 5,
            files: true,
            web: true,
            engine: Default::default(),
            own: String::new(),
            banners: true,
            group_news: true,
            quiet: false,
            quiet_until: 0,
            snap_bar: false,
            screens: Default::default(),
            tile: false,
            tile_layout: Default::default(),
            tile_gap: 10.0,
            buttons: Default::default(),
            corners: Default::default(),
            titles: Default::default(),
            dock_room: true,
            window_line: false,
            stays: 5.2,
            glide: true,
            at_once: false,
            names: true,
            hot_top_left: Default::default(),
            hot_top_right: Default::default(),
            hot_bottom_left: Default::default(),
            hot_bottom_right: Default::default(),
            first_day: Default::default(),
            month_size: Default::default(),
            week_numbers: false,
            weekend: false,
            around: true,
            zone: String::new(),
            zone_name: String::new(),
            reminders: Default::default(),
            chime: true,
            next_event: false,
            update_daily: false,
            evening: false,
            by_sun: false,
            held_since: 0,
            held_dark: false,
        }
    }
}

pub const MOST_FRAME: f32 = 20.0;
/// From and to, for everything that is chosen on a slider.
pub const VIVID: (f32, f32) = (0.2, 1.7);
pub const ROUND: (f32, f32) = (0.55, 1.45);
pub const SHADOW: (f32, f32) = (0.0, 2.0);
pub const PACE: (f32, f32) = (0.55, 3.0);
pub const LIVELY: (f32, f32) = (0.4, 1.8);
pub const ICONS: (f32, f32) = (32.0, 64.0);
pub const SWELL: (f32, f32) = (0.1, 0.8);
/// As round as the dock was made.
pub const DOCK_ROUND: f32 = 0.6;
pub const LIGHT_TINT: f32 = 0.06;
pub const DARK_TINT: f32 = 0.10;
pub const DOCK_GAP: (f32, f32) = (0.0, 24.0);
/// Between windows that tile.
pub const TILE_GAP: (f32, f32) = (0.0, 30.0);
/// The least and the most air around the icons of the dock, with what it was made with between them.
pub const DOCK_AIR: (f32, f32, f32) = (6.0, 11.0, 20.0);
pub const DOCK_SPACE: (f32, f32) = (2.0, 22.0);
/// The lowest and the highest bar, with the one it was made with between them.
pub const BAR_HEIGHT: (f32, f32, f32) = (36.0, 44.0, 56.0);
pub const COLUMNS: (u8, u8) = (4, 7);
/// How long a banner can be asked to stay, in seconds.
pub const STAYS: [f32; 4] = [3.0, 5.2, 10.0, 20.0];
/// What a look is made of: these go into a saved one, and nothing else comes out of it.
pub const LOOK: [&str; 54] = [
    "graphics",
    "network-speed",
    "material",
    "mode",
    "icons-look",
    "hue",
    "vivid",
    "clear",
    "light-tint",
    "dark-tint",
    "auto-contrast",
    "round",
    "shadow",
    "frame",
    "pace",
    "mark",
    "desktops",
    "title",
    "date",
    "dated",
    "seconds",
    "clock",
    "meters",
    "memory",
    "load-percent",
    "network",
    "sound",
    "bell",
    "music",
    "lively",
    "icons",
    "magnify",
    "swell",
    "marks",
    "bar-side",
    "bar-height",
    "dock-side",
    "bar-shape",
    "dock-shape",
    "dock-round",
    "dock-gap",
    "dock-air",
    "dock-space",
    "dock-long",
    "dock-place",
    "dock-body",
    "dock-line",
    "music-colour",
    "music-reach",
    "music-size",
    "battery",
    "percent",
    "language",
    "mic",
];
/// Looks that are one click away. They leave what is in the bar and the dock, and where the two stand; their shape is part of
/// the look.
pub const PRESETS: [&str; 8] = ["Suave", "Glass", "Ink", "Bloom", "Line", "Isles", "Crystal", "Mono"];

/// Speeds were words once, and so were the sizes of the dock.
fn once(key: &str, word: &str) -> Option<f32> {
    let names: &[(&str, f32)] = match key {
        "pace" => &[("calm", 0.68), ("quick", 1.0), ("instant", 3.0)],
        "icons" => &[("small", 36.0), ("medium", 44.0), ("large", 54.0)],
        _ => &[],
    };
    names.iter().find(|n| n.0 == word).map(|n| n.1)
}

impl Prefs {
    /// What the corners do, as in `CORNERS`.
    pub fn corners_hot(&self) -> [Hot; 4] {
        [self.hot_top_left, self.hot_top_right, self.hot_bottom_left, self.hot_bottom_right]
    }
    pub fn heat(&mut self, corner: usize, with: Hot) {
        let all = [&mut self.hot_top_left, &mut self.hot_top_right, &mut self.hot_bottom_left, &mut self.hot_bottom_right];
        all.into_iter().nth(corner).into_iter().for_each(|c| *c = with);
    }
    /// Every line on its own, so that one mistake does not cost all the others.
    fn read(s: &str) -> Self {
        Self::default().onto(s, None)
    }
    /// What `s` says, laid onto these. `only`: nothing but these keys.
    fn onto(&self, s: &str, only: Option<&[&str]>) -> Self {
        let mut p = self.clone();
        let Some(all) = flat::read(s) else { return p };
        let said = |key: &str| all.iter().find(|a| a.0 == key).map(|a| &a.1);
        // Both rings were one choice once.
        let both_off = said("meters") == Some(&Value::Yes(false)) && said("memory").is_none();
        for (k, v) in &all {
            if only.is_some_and(|keys| !keys.contains(&k.as_str())) {
                continue;
            }
            match v {
                Value::Words(w) if once(k, w).is_some() => p.set(k, &Value::Broken(once(k, w).unwrap_or(1.0) as f64)),
                _ => p.set(k, v),
            }
        }
        p.memory &= !both_off;
        p.kept();
        p
    }
    /// Everything within its bounds.
    pub fn kept(&mut self) {
        let keep = |v: &mut f32, (low, high): (f32, f32), usual: f32| *v = if v.is_finite() { v.clamp(low, high) } else { usual };
        keep(&mut self.frame, (0.0, MOST_FRAME), 10.0);
        keep(&mut self.vivid, VIVID, 1.0);
        keep(&mut self.clear, (0.0, 1.0), 0.5);
        keep(&mut self.light_tint, (0.0, 1.0), LIGHT_TINT);
        keep(&mut self.dark_tint, (0.0, 1.0), DARK_TINT);
        keep(&mut self.round, ROUND, 1.0);
        keep(&mut self.shadow, SHADOW, 1.0);
        keep(&mut self.pace, PACE, 1.0);
        keep(&mut self.lively, LIVELY, 1.0);
        keep(&mut self.icons, ICONS, 44.0);
        keep(&mut self.swell, SWELL, 0.42);
        keep(&mut self.stays, (STAYS[0], 60.0), 5.2);
        keep(&mut self.bar_height, (BAR_HEIGHT.0, BAR_HEIGHT.2), BAR_HEIGHT.1);
        keep(&mut self.dock_round, (0.0, 1.0), DOCK_ROUND);
        keep(&mut self.dock_gap, DOCK_GAP, 10.0);
        keep(&mut self.tile_gap, TILE_GAP, 10.0);
        keep(&mut self.dock_air, (DOCK_AIR.0, DOCK_AIR.2), DOCK_AIR.1);
        keep(&mut self.dock_space, DOCK_SPACE, 10.0);
        keep(&mut self.dock_body, (0.0, 1.0), 1.0);
        self.columns = self.columns.clamp(COLUMNS.0, COLUMNS.1);
        self.hue = self.hue.map(|h| h % 360);
        if self.own.len() > OWN_LONGEST {
            self.own.clear();
        }
        if self.music_from.len() > TOWN_LONGEST {
            self.music_from.clear();
        }
        if self.town.len() > TOWN_LONGEST {
            self.town.clear();
        }
        if self.zone.len() > ZONE_LONGEST || self.zone_name.len() > ZONE_LONGEST {
            self.zone.clear();
            self.zone_name.clear();
        }
    }
    /// Where the words are looked for, if the web is offered at all.
    pub fn web_for(&self, words: &str) -> Option<String> {
        let own = self.engine == Engine::Own && own_fits(&self.own);
        let at = if own { self.own.as_str() } else { self.engine.address() };
        self.web.then(|| at.replace("%s", &encode(words)))
    }
    /// The preset with this number, with everything else as it is here.
    pub fn preset(&self, n: usize) -> Prefs {
        let usual = Prefs::default();
        let plain = Prefs {
            material: usual.material,
            mode: usual.mode,
            icons_look: usual.icons_look,
            hue: None,
            vivid: usual.vivid,
            clear: usual.clear,
            round: usual.round,
            shadow: usual.shadow,
            frame: usual.frame,
            pace: usual.pace,
            bar_shape: usual.bar_shape,
            dock_shape: usual.dock_shape,
            dock_round: usual.dock_round,
            dock_gap: usual.dock_gap,
            dock_air: usual.dock_air,
            dock_space: usual.dock_space,
            dock_long: usual.dock_long,
            dock_body: usual.dock_body,
            dock_line: usual.dock_line,
            ..self.clone()
        };
        match n {
            1 => Prefs { material: Material::Glass, clear: 1.0, round: 1.25, vivid: 1.2, shadow: 0.8, frame: 8.0, ..plain },
            2 => Prefs { mode: Mode::Dark, hue: Some(255), vivid: 0.3, round: 0.65, shadow: 1.3, frame: 4.0, pace: 1.6, ..plain },
            3 => Prefs { mode: Mode::Light, hue: Some(350), vivid: 1.5, round: 1.45, frame: 14.0, ..plain },
            4 => Prefs { bar_shape: BarShape::Straight, vivid: 0.55, round: 0.85, shadow: 0.7, ..plain },
            5 => Prefs { bar_shape: BarShape::Islands, material: Material::Glass, clear: 0.6, round: 1.25, ..plain },
            6 => Prefs { material: Material::Glass, icons_look: IconLook::Clear, clear: 0.9, round: 1.45, shadow: 0.6, frame: 12.0, ..plain },
            7 => Prefs { icons_look: IconLook::Tinted, vivid: 0.8, round: 1.15, shadow: 0.9, ..plain },
            _ => plain,
        }
    }
    /// The file as it is written.
    pub fn text(&self) -> String {
        self.lines().into_iter().map(|(k, v)| format!("{k} = {v}\n")).collect()
    }
    /// A file with only the look in it.
    pub fn look_text(&self) -> String {
        let mut all = self.lines();
        all.sort_by_key(|a| a.0);
        all.into_iter().filter(|(k, _)| LOOK.contains(k)).map(|(k, v)| format!("{k} = {v}\n")).collect()
    }
    /// These with the look from such a file; None if there is none in it. What it does not say is as it was made, not as it is now.
    pub fn with_look(&self, s: &str) -> Option<Prefs> {
        if !flat::read(s).is_some_and(|all| all.iter().any(|a| LOOK.contains(&a.0.as_str()))) {
            return None;
        }
        let usual = Prefs::default();
        let mut base = self.clone();
        LOOK.iter().for_each(|k| base.copy(k, &usual));
        Some(base.onto(s, Some(&LOOK)))
    }
    pub fn file() -> PathBuf {
        crate::os::home().join("suave.toml")
    }
    pub fn look_file() -> PathBuf {
        crate::os::home().join("look.toml")
    }
    pub fn load() -> Self {
        Self::load_from(&Self::file())
    }
    fn load_from(file: &std::path::Path) -> Self {
        // Somebody may just be looking at it: a virus scanner, or what keeps folders alike on several computers.
        for _ in 0..TRIES {
            match std::fs::read(file) {
                Ok(all) => {
                    let text = String::from_utf8_lossy(&all);
                    if flat::read(&text).is_none() {
                        // One slip of whoever wrote it by hand, and the next change here would write over all of it.
                        let _ = std::fs::write(file.with_extension("toml.bad"), &all);
                    }
                    return Self::read(&text);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(30)),
            }
        }
        if file.exists() {
            UNREAD.store(true, SeqCst);
        }
        Self::default()
    }
    /// To be called before the settings are written: a file that is there and could not be read at the start is kept beside, for what stands in
    /// it is not known here.
    pub fn keep_unread() {
        keep(&Self::file());
    }
    pub fn save_look(&self) -> bool {
        write(Self::look_file(), &self.look_text())
    }
}
/// So often it is tried to read them, for a second and a half in all.
const TRIES: u32 = 50;
static UNREAD: AtomicBool = AtomicBool::new(false);
fn keep(file: &std::path::Path) {
    // Still held, it is not written over either, and the next time this is tried again.
    if UNREAD.load(SeqCst) && std::fs::copy(file, file.with_extension("toml.bad")).is_ok() {
        UNREAD.store(false, SeqCst);
    }
}
fn write(f: PathBuf, s: &str) -> bool {
    let new = f.with_extension("new");
    // On the disk before it takes the name, or a power cut could leave an empty one.
    let written = || {
        std::fs::create_dir_all(f.parent().unwrap_or(&f))?;
        let mut to = std::fs::File::create(&new)?;
        std::io::Write::write_all(&mut to, s.as_bytes())?;
        to.sync_all()?;
        drop(to);
        std::fs::rename(&new, &f)
    };
    written().is_ok()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn two_changes_made_at_once_both_count() {
        let base = Prefs::default();
        let (mut here, mut there) = (base.clone(), base.clone());
        (here.clear, here.seconds, there.vivid, there.mode) = (0.3, true, 0.8, Mode::Dark);
        let (a, b) = (here.clone(), there.clone());
        here.follow(&base, &b);
        there.follow(&base, &a);
        assert!(here == there && here.clear == 0.3 && here.vivid == 0.8 && here.seconds && here.mode == Mode::Dark);
        // Of the same thing the last word counts, and what has not been changed changes nothing.
        here.follow(&here.clone(), &here.clone());
        assert_eq!(here, there);
    }
    /// Before 0.4 it stood across all the same. Whoever has chosen both for one side gets that now.
    #[test]
    fn a_dock_can_be_at_the_side_of_the_bar() {
        let p = Prefs::read("bar-side = \"bottom\"\ndock-side = \"bottom\"\n");
        assert_eq!((p.bar_side, p.dock_side), (Place::Bottom, DockPlace::Bottom));
        assert_eq!(p.dock_side.side(p.bar_side.side()), p.bar_side.side());
    }
    #[test]
    fn liquid_glass_is_kept_in_settings_and_saved_looks() {
        let p = Prefs::read("material = 'liquid-glass'\nclear = 0.75\nlight-tint = 0.03\ndark-tint = 0.21\nauto-contrast = false");
        assert_eq!(p.material, Material::LiquidGlass);
        assert_eq!((p.light_tint, p.dark_tint, p.auto_contrast), (0.03, 0.21, false));
        assert_eq!(Prefs::read(&p.text()), p);
        assert_eq!(Prefs::default().with_look(&p.look_text()), Some(p));
        let p = Prefs::read("light-tint = -1\ndark-tint = 2");
        assert_eq!((p.light_tint, p.dark_tint), (0.0, 1.0));
    }
    fn odd() -> Prefs {
        Prefs {
            material: Material::Glass,
            mode: Mode::Light,
            hue: Some(200),
            vivid: 1.5,
            round: 0.7,
            music: Music::Aurora,
            music_colour: MusicColour::Song,
            music_reach: MusicReach::Whole,
            music_size: MusicSize::Thin,
            frame: 4.0,
            date: false,
            dated: Dated::Iso,
            dock: Dock::Touch,
            icons: 58.0,
            columns: 7,
            bar_side: Place::Left,
            bar_height: 52.0,
            dock_side: DockPlace::Top,
            bar_shape: BarShape::Islands,
            dock_shape: DockShape::Floating,
            dock_round: 0.25,
            dock_gap: 0.0,
            dock_air: 16.0,
            dock_space: 4.0,
            dock_long: true,
            dock_spot: DockSpot::End,
            dock_body: 0.5,
            dock_line: true,
            engine: Engine::Own,
            own: "https://example.org/?q=%s".into(),
            network: false,
            battery: false,
            percent: true,
            load_percent: true,
            graphics: true,
            traffic: true,
            weather: true,
            town: "Lisbon".into(),
            music_from: "{0.0.0.00000000}.{an-output}".into(),
            degrees: Degrees::Celsius,
            quiet: true,
            snap_bar: true,
            screens: Screens::Main,
            tile: true,
            tile_layout: Layout::Ribbon,
            tile_gap: 4.0,
            buttons: Buttons::Beads,
            corners: Corners::Square,
            titles: Titles::Suave,
            dock_room: false,
            window_line: true,
            quiet_until: 1_800_000_000,
            by_sun: true,
            held_since: 1_790_000_000,
            held_dark: true,
            ..Default::default()
        }
    }
    #[test]
    fn comes_back_as_it_was_written() {
        let p = odd();
        assert_eq!(Prefs::read(&p.text()), p);
        assert_eq!(Prefs::read(""), Prefs::default());
        assert_eq!(Prefs::read("this is = = not toml"), Prefs::default());
    }
    #[test]
    fn one_mistake_does_not_cost_the_rest() {
        let p = Prefs::read("material = 'glass'\npace = 'backwards'\nframe = 900\nhue = 725\nunknown = 3\ndate = false\ncolumns = 900\nmode = 7");
        assert_eq!(p, Prefs { material: Material::Glass, frame: MOST_FRAME, hue: Some(5), date: false, ..Default::default() });
        let p = Prefs::read("vivid = 90\nround = -3\nshadow = nan\nicons = 9000\ncolumns = 1\nstays = 0\nclear = 'x'");
        assert_eq!(p, Prefs { vivid: VIVID.1, round: ROUND.0, icons: ICONS.1, columns: 4, stays: STAYS[0], ..Default::default() });
    }
    #[test]
    fn old_files_still_mean_the_same() {
        let p = Prefs::read("pace = 'calm'\nicons = 'large'\nmeters = false\nglide = false\nclock = 'h12'\ndock = 'always'\nmusic = 'liquid'");
        assert_eq!((p.pace, p.icons, p.meters, p.memory, p.glide), (0.68, 54.0, false, false, false));
        assert_eq!((p.clock, p.dock, p.music), (Clock::H12, Dock::Always, Music::Liquid));
        assert_eq!(Prefs::read("pace = 'instant'\nicons = 'small'").pace, 3.0);
        assert_eq!(Prefs::read("pace = 2\nicons = 40").pace, 2.0);
        // Turned off one by one, the other stays.
        assert!(Prefs::read("meters = false\nmemory = true").memory);
    }
    #[test]
    fn a_file_from_before_leaves_the_bar_where_it_was() {
        let p = Prefs::read("mark = false\nicons = 40.0\ndock = 'always'");
        assert_eq!((p.battery, p.percent, p.language, p.mic, p.quiet), (true, false, true, true, false));
        assert_eq!((p.bar_side, p.bar_height, p.dock_side), (Place::Top, 44.0, DockPlace::Across));
        assert_eq!((p.bar_shape, p.dock_shape, p.dock_spot, p.dock_long, p.dock_line), (BarShape::Frame, DockShape::Bar, DockSpot::Middle, false, false));
        assert_eq!((p.dock_round, p.dock_gap, p.dock_air, p.dock_space, p.dock_body), (0.6, 10.0, 11.0, 10.0, 1.0));
        let p = Prefs::read("bar-shape = 'islands'\ndock-shape = 'bar'\ndock-gap = 99\ndock-air = -4\ndock-body = 7\ndock-place = 'end'");
        assert_eq!((p.bar_shape, p.dock_shape, p.dock_gap, p.dock_air, p.dock_body, p.dock_spot), (BarShape::Islands, DockShape::Bar, 24.0, 6.0, 1.0, DockSpot::End));
        let p = Prefs::read("bar-side = 'bottom'\nbar-height = 200\ndock-side = 'left'");
        assert_eq!((p.bar_side, p.bar_height, p.dock_side), (Place::Bottom, BAR_HEIGHT.2, DockPlace::Left));
        assert_eq!(Prefs::read("bar-side = 'sideways'\nbar-height = nan").bar_height, 44.0);
    }
    #[test]
    fn the_dock_stands_where_it_was_told_also_at_the_bars_side() {
        for bar in Place::ALL {
            assert_eq!(DockPlace::Across.side(bar.side()), bar.side().across());
            for side in Side::ALL {
                let dock = *DockPlace::ALL.iter().find(|d| **d != DockPlace::Across && d.side(side) == side).unwrap();
                assert_eq!(dock.side(bar.side()), side, "{bar:?} {dock:?}");
            }
        }
        assert_eq!(DockPlace::Left.side(Side::Left), Side::Left);
        assert_eq!(Prefs::default().dock_side, DockPlace::Across);
    }
    #[test]
    fn the_web_is_asked_where_it_was_chosen() {
        let p = Prefs::default();
        assert_eq!(p.web_for("a b&c").unwrap(), "https://www.google.com/search?q=a%20b%26c");
        for e in Engine::ALL {
            let got = Prefs { engine: *e, own: "https://example.org/s/%s".into(), ..Default::default() }.web_for("x").unwrap();
            assert!(got.starts_with("https://") && got.ends_with('x') && !got.contains("%s"), "{got}");
        }
        assert_eq!(Prefs { web: false, ..Default::default() }.web_for("x"), None);
        // An address that does not fit is not opened.
        for bad in ["", "example.org/%s", "file:///c:/x%s", "https:///%s", "https://a.example/search", "https://a.example/ %s", "calc.exe %s", "https://%s"] {
            assert!(!own_fits(bad), "{bad}");
            assert!(Prefs { engine: Engine::Own, own: bad.into(), ..Default::default() }.web_for("x").unwrap().starts_with("https://www.google.com/"));
        }
        assert!(own_fits("http://localhost:8080/?q=%s"));
    }
    #[test]
    fn a_file_with_a_slip_in_it_is_kept_beside() {
        let dir = std::env::temp_dir().join(format!("suave-test-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, bad) = (dir.join("suave.toml"), dir.join("suave.toml.bad"));
        assert!(Prefs::load_from(&file) == Prefs::default() && !bad.exists());
        assert!(write(file.clone(), "icons = 52\n"));
        assert!(Prefs::load_from(&file).icons == 52.0 && !bad.exists());
        for slip in [&b"icons = 48,\nown = \"x"[..], b"icons = 48\nsecond-zone-name = \"M\xfcnchen\nx"] {
            std::fs::write(&file, slip).unwrap();
            assert!(Prefs::load_from(&file) == Prefs::default());
            assert_eq!(std::fs::read(&bad).unwrap(), slip);
        }
        // Held for a moment by somebody who shares it with nobody.
        std::fs::write(&file, "icons = 52\n").unwrap();
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0).open(&file).unwrap();
        let free = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(80));
            drop(held);
        });
        assert_eq!(Prefs::load_from(&file).icons, 52.0);
        free.join().unwrap();
        // Held for longer than anybody waits: what stood in it is kept beside before anything is written over it, once.
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0).open(&file).unwrap();
        assert!(Prefs::load_from(&file) == Prefs::default());
        std::fs::remove_file(&bad).unwrap();
        // The first change comes while it is still held.
        keep(&file);
        assert!(!bad.exists());
        drop(held);
        keep(&file);
        assert_eq!(std::fs::read(&bad).unwrap(), b"icons = 52\n");
        std::fs::remove_file(&bad).unwrap();
        keep(&file);
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_look_is_only_the_look() {
        let p = odd();
        let text = p.look_text();
        assert!(!text.contains("own") && !text.contains("engine") && !text.contains("update"), "{text}");
        let here = Prefs { engine: Engine::Kagi, update_daily: true, vivid: 0.5, ..Default::default() };
        let back = here.with_look(&text).unwrap();
        assert_eq!((back.material, back.hue, back.vivid, back.network, back.icons), (p.material, p.hue, p.vivid, p.network, p.icons));
        assert_eq!((back.engine, back.update_daily), (Engine::Kagi, true));
        // A look with the colour of the wallpaper takes an own one away.
        assert_eq!(p.with_look(&Prefs::default().look_text()).unwrap().hue, None);
        // Nothing else comes out of such a file, whatever stands in it.
        let sly = here.with_look("hue = 9\nown = 'https://bad.example/%s'\nweb = false").unwrap();
        assert_eq!((sly.hue, sly.own.as_str(), sly.web), (Some(9), "", true));
        // A file that is broken, or about something else, takes nothing away.
        for bad in ["", "hue = = 3", "web = false", "\u{0}\u{1}"] {
            assert_eq!(here.with_look(bad), None, "{bad:?}");
        }
    }
    #[test]
    fn presets_change_the_look_and_nothing_else() {
        let p = Prefs { engine: Engine::Bing, network: false, hue: Some(3), ..Default::default() };
        for n in 0..PRESETS.len() {
            let q = p.preset(n);
            let mut kept = q.clone();
            kept.kept();
            assert_eq!(q, kept, "{n} is out of bounds");
            assert_eq!((q.engine, q.network), (Engine::Bing, false));
        }
        assert_eq!(p.preset(0), Prefs { hue: None, ..p.clone() });
        for n in 0..PRESETS.len() {
            assert!((n + 1..PRESETS.len()).all(|m| p.preset(n) != p.preset(m)), "{n}");
        }
        // The first four are looks of the frame; choosing one from a floating bar goes back to it.
        let afloat = Prefs { bar_shape: BarShape::Floating, ..p.clone() };
        assert!((0..4).all(|n| afloat.preset(n).bar_shape == BarShape::Frame));
    }
    #[test]
    fn the_calendar_comes_back_and_old_files_have_it_as_it_was() {
        let p = Prefs {
            first_day: FirstDay::Saturday,
            month_size: MonthSize::Large,
            week_numbers: true,
            weekend: true,
            around: false,
            zone: "Tokyo Standard Time".into(),
            zone_name: "Tokyo".into(),
            reminders: Reminding::Ten,
            chime: false,
            next_event: true,
            ..Default::default()
        };
        assert_eq!(Prefs::read(&p.text()), p);
        let old = Prefs::read("material = 'glass'\nnames = false");
        let usual = Prefs::default();
        assert_eq!((old.first_day, old.month_size, old.week_numbers, old.weekend, old.around), (FirstDay::Windows, MonthSize::Compact, false, false, true));
        assert_eq!((old.zone, old.reminders, old.chime, old.next_event), (usual.zone, Reminding::AtTime, true, false));
        assert_eq!(Reminding::ALL.iter().map(|r| r.minutes()).collect::<Vec<_>>(), [None, Some(0), Some(5), Some(10), Some(30), Some(60), Some(1440)]);
        assert_eq!(Prefs::read(&format!("second-zone = '{}'", "x".repeat(500))).zone, "");
        // Where one lives is no part of a look.
        assert!(!p.look_text().contains("zone"));
    }
    #[test]
    fn a_look_of_the_music_that_is_gone_is_the_one_that_took_its_place() {
        for (old, new) in [
            ("wave", Music::Silk),
            ("ribbon", Music::Silk),
            ("dots", Music::Dots),
            ("blocks", Music::Blocks),
            ("roots", Music::Tide),
            ("glow", Music::Aurora),
            ("tide", Music::Tide),
        ] {
            assert_eq!(Music::of(&Value::Words(old.into())), Some(new), "{old}");
        }
        assert_eq!(Marks::of(&Value::Words("dots".into())), Some(Marks::Dots));
        assert_eq!(Marks::of(&Value::Words("wave".into())), None);
    }
    #[test]
    fn dates_are_written() {
        let d = Date { y: 2026, m: 1, d: 5 };
        let all: Vec<String> = Dated::ALL.iter().map(|s| s.write(d)).collect();
        assert_eq!(all, ["Mon 5 Jan", "5 Jan", "Monday 5", "5/1", "1/5", "2026-01-05"]);
    }
    #[test]
    fn a_value_of_another_kind_leaves_the_setting_as_it_was() {
        let p = Prefs::read("date = 1\nmarks = 'x'\nhue = 'red'\nown = 3\nsecond-zone = true\ncolumns = true\n");
        assert_eq!(p, Prefs::default());
        assert!(Prefs::read("hue = 70000").hue.is_none() && Prefs::read("columns = -1").columns == Prefs::default().columns);
        assert_eq!((Prefs::read("date = false").text().contains("date = false"), Prefs::default().text().contains("hue")), (true, false));
    }
    #[test]
    fn after_a_fall_nothing_of_drivers_or_windows_is_left_on() {
        let p = odd();
        let c = p.careful();
        assert_eq!((c.material, c.music, c.screens, c.glide, c.tile, c.window_line), (Material::Solid, Music::Off, Screens::Main, false, false, false));
        let d = Prefs::default();
        assert_eq!((c.buttons, c.corners, c.titles, c.dock_body), (d.buttons, d.corners, d.titles, d.dock_body));
        // All else is as somebody chose it.
        assert_eq!((c.hue, c.clear, c.own, c.zone, c.icons), (p.hue, p.clear, p.own.clone(), p.zone.clone(), p.icons));
    }
    #[test]
    fn what_is_too_long_to_be_meant_is_dropped() {
        let p = Prefs::read(&format!("own = '{}'", "a".repeat(OWN_LONGEST + 1)));
        assert_eq!(p.own, "");
        assert_eq!(Prefs::read(&format!("own = '{}'", "a".repeat(OWN_LONGEST))).own.len(), OWN_LONGEST);
        for long in ["second-zone", "second-zone-name"] {
            let p = Prefs::read(&format!("second-zone = 'x'\nsecond-zone-name = 'y'\n{long} = '{}'", "z".repeat(ZONE_LONGEST + 1)));
            assert_eq!((p.zone.as_str(), p.zone_name.as_str()), ("", ""), "{long}");
        }
    }
    #[test]
    fn any_bytes_in_the_file_make_settings_that_can_be_worn_and_written() {
        let parts =
            ["=", " ", "\n", "[", "]", "\"", "'", "#", "-", ".", "true", "1", "99999999999999999999", "nan", "inf", "pace", "frame", "hue", "columns", "own", "dock", "é", "\u{0}"];
        let mut s = 11u64;
        let mut n = |m: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % m as u64) as usize
        };
        for _ in 0..3000 {
            let text: String = (0..n(24)).map(|_| parts[n(parts.len())]).collect();
            let p = Prefs::read(&text);
            assert_eq!(Prefs::read(&p.text()), p, "{text:?}");
        }
    }
    /// Somebody writes the file by hand, another program spoils it, or it comes from a newer version.
    #[test]
    fn a_spoilt_settings_file_gives_settings_that_can_be_written_and_read_back_as_they_are() {
        use crate::base::chaos::Dice;
        let good = Prefs {
            bar_side: Place::Left,
            hue: Some(200),
            town: "Lisbon, 38.7, -9.1".into(),
            own: "https://example.org/?q=%s".into(),
            zone_name: "Tokyo".into(),
            ..Default::default()
        }
        .text();
        let mut d = Dice::new(21);
        for round in 0..1500 {
            let text = String::from_utf8_lossy(&d.spoilt(good.as_bytes())).into_owned();
            let p = Prefs::read(&text);
            let written = p.text();
            let again = Prefs::read(&written);
            assert_eq!(again, p, "round {round}:\n{text}\nwritten as\n{written}");
            // With a look from such a file laid on them they are as whole.
            if let Some(look) = Prefs::default().with_look(&text) {
                assert_eq!(Prefs::read(&look.text()), look, "round {round}");
            }
            // Whatever it says, what is drawn with stays within reason.
            assert!(p.icons.is_finite() && p.icons > 0.0 && p.frame.is_finite() && p.pace.is_finite() && p.pace > 0.0, "{text}");
            let _ = (p.web_for("a b"), p.preset(round % 7));
        }
    }
}
