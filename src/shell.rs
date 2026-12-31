//! What the shell knows, and what happens when something happens. How it looks is in `view`.
pub mod barmenu;
pub mod clips;
pub mod daylight;
pub mod desktop;
pub mod dock;
pub mod glance;
pub mod heads;
pub mod items;
pub mod overview;
pub mod power;
pub mod reach;
pub mod search;
pub mod sky;
pub mod stack;
pub mod vitals;
use crate::agenda::{self, Diary};
mod places;
pub mod style;
use crate::base::colour::Colour;
use crate::base::corner;
use crate::base::date::Date;
use crate::base::field::{Did, Field, Take};
use crate::base::find::{address, fits, folded, score};
use crate::base::phrase;
use crate::base::rect::Rect;
use crate::base::side::Side;
use crate::base::sum;
use crate::base::tint::Dress;
use crate::base::{clockwork, pins, todo};
use crate::desk::fly::{self, Fly};
use crate::desk::shift::{Move, Shift};
use crate::desk::{self, Desks, Slide};
use crate::ear;
use crate::ending::Ending;
use crate::gfx::{Gfx, Kept};
use crate::glass::{plain, Look, Pane};
use crate::motion::{lerp, Spring, Swap};
use crate::newer::Newer;
use crate::os::keys::Key;
use crate::os::pick;
use crate::os::toast::Toast;
use crate::os::tray::Which;
use crate::os::window::{self, Change, Window, Windows};
use crate::os::{self, apps, clip, edge, light, load, media, net, session, sound, taskbar, ways, Screen};
use crate::planner::{self, Planner};
use crate::prefs::{BarShape, Clock, Dock, Hot, Material, Mode, Music, Prefs};
use crate::row::{row, steady, App};
use crate::settings::{Opt, Settings};
use crate::sheet::Sheet;
use crate::sys::{Ask, Link, Msg, Services};
use crate::theme::{hue, Theme};
use crate::view::Tune;
use crate::whole::{Whole, NEWS};
use crate::win::{self, Button, Ev};
use barmenu::Kind;
use dock::layout::{Hover, Row};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How wide the dock is with nothing in it but the words that say what goes there.
pub const EMPTY: f32 = 184.0;
/// How often the load is asked about.
const PULSE: Duration = Duration::from_secs(2);
/// How fast the rings go to where a new load puts them, whoever moves them.
pub const RING: f32 = 8.0;
pub const HOME_W: f32 = 836.0;
pub const HOME_H: f32 = 264.0;
/// The panel that names a new song, with what of it lies over the bar.
pub const SONG: (f32, f32) = (440.0, 78.0);
pub const QUICK_W: f32 = 400.0;
/// The settings come with a list of their pages beside them, and take more room than what is at a glance.
pub const SETTINGS_W: f32 = 660.0;
pub const LEVEL: (f32, f32) = (62.0, 250.0);
/// One app of the grid, and what is left and right of them all.
pub const APP_W: f32 = 124.0;
pub const APPS_EDGE: f32 = 20.0;
pub const CELL: f32 = 104.0;
pub const ROW: f32 = 54.0;
/// The field and what is around it.
pub const FIELD: f32 = 84.0;
const MOST_ROWS: f32 = 3.0;

/// The heights of what quick settings are made of. The panel is as deep as these add up to, so whoever draws it uses them too.
pub mod quick {
    pub const TOP: f32 = 10.0;
    pub const END: f32 = 18.0;
    pub const HEAD: f32 = 50.0;
    /// One thing of a list, and one line of the settings.
    pub const LINE: f32 = 52.0;
    pub const SET: f32 = 44.0;
    /// The name of a group.
    pub const NAME: f32 = 38.0;
    pub const SLIDE: f32 = 46.0;
    /// One of the small buttons at the foot of quick settings.
    pub const TOOL: f32 = 40.0;
    /// The line about the battery.
    pub const POWER: f32 = 32.0;
    pub const FOOT: f32 = 56.0;
    /// One notification, and what is written below the icons.
    pub const NOTE: f32 = 84.0;
    pub const MOST_NEWS: usize = 6;
    pub const TIP: f32 = 30.0;
    pub const MOST_APPS: usize = 5;
    pub const MOST_NETS: usize = 6;
}

/// How fast things follow. Large shapes take a little longer than small ones, nothing takes long.
mod speed {
    /// Width and depth alike: if one ran ahead, a panel would look stretched on its way.
    pub const SHAPE: f32 = 23.0;
    pub const SMALL: f32 = 34.0;
    pub const TOUCH: f32 = 46.0;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Home,
    Quick,
    Start,
    /// All shortcuts, under the bar.
    Sheet,
    /// The menu of an app, above the dock.
    Menu,
    /// Lock, sleep and the other ways to stop, out of the pill.
    Session,
    /// The menu of the bar, out of the bar where it was asked for.
    Bar,
}
/// What quick settings show: everything at a glance, or one thing in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Main,
    Net,
    Blue,
    Sound,
    /// The first of the settings; the others follow below.
    Look,
    /// The icons of the notification area that are not in the bar.
    Tray,
    News,
    /// Which version this is, and the way to a newer one.
    About,
    /// What keeps the computer busy.
    Load,
    /// The battery and the power modes.
    Power,
    Weather,
    // The other pages of the settings.
    Bar,
    Dock,
    Calendar,
    Search,
    Notes,
    Desks,
    Titles,
}
impl Page {
    /// The pages of the settings, in the order they are listed.
    pub const SETTINGS: [Page; 9] = [Page::Look, Page::Bar, Page::Dock, Page::Titles, Page::Calendar, Page::Search, Page::Notes, Page::Desks, Page::About];
    /// Its place in that list.
    pub fn setting(self) -> Option<usize> {
        Page::SETTINGS.iter().position(|p| *p == self)
    }
    pub fn wide(self) -> f32 {
        if self.setting().is_some() {
            SETTINGS_W
        } else {
            QUICK_W
        }
    }
}

/// Everything that can be pointed at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Logo,
    /// The cross of a row of the clipboard history, the way to its page in Windows, and emptying it.
    ClipOff(usize),
    ClipPage,
    ClipClear,
    Desk(usize),
    NewDesk,
    Island,
    /// One of the pictures at the right end of the bar, with the page it opens.
    Status(Page),
    Quit,
    /// How busy the computer is.
    Load,
    /// The weather in the bar; where a town is typed, and those that are offered.
    Weather,
    TownField,
    TownPick(usize),
    TownSeek,
    /// By whose it is and not by its place: that may be another's by the time the button comes up.
    Tray(Which),
    /// The notification that has just come, and the cross on it.
    News,
    Hush,
    Note(u32),
    NoteOff(u32),
    /// A stack of the notifications of one app: itself, the button that gathers it up again, and the cross that puts all of it away.
    Stack(String),
    StackLess(String),
    StackOff(String),
    Clear,
    Switch(usize),
    Dock(String),
    /// A file of the Downloads stack, by its path; an empty one is the folder itself.
    Piled(String),
    /// The card of Quick Look.
    Glance,
    /// A window in what swells out of the dock, and the cross on it.
    Card(isize),
    CardClose(isize),
    /// A line of the menu there, and one of the deeds in the search.
    Row(Row),
    Deed(usize),
    Previous,
    Play,
    Next,
    MonthBack,
    MonthOn,
    Month,
    Seek,
    Wifi,
    Bluetooth,
    Go(Page),
    Back,
    Dark,
    Awake,
    Mute,
    Volume,
    Light,
    /// The night light, and how warm it is.
    Night,
    Warmth,
    /// A power mode, on mains power or on battery.
    PowerMode(bool, crate::os::power::Mode),
    Output(usize),
    Mic,
    MicMute,
    App(usize),
    AppMute(usize),
    Join(usize),
    /// A setting and which of its answers, one that is pulled, and the line of colours.
    Set(Opt, usize),
    Slide(Opt),
    Hue,
    Wallpaper,
    Preset(usize),
    SaveLook,
    LoadLook,
    Reset,
    /// Where an address of one's own is written.
    Own,
    /// The settings of Windows, from the list of pages.
    Windows,
    AllDesks,
    /// The place in Windows where the rest is.
    More,
    Paper(usize),
    Lock,
    Sleep,
    Restart,
    Off,
    Field,
    Hit(usize),
    /// The button in quick settings, and the two halves of the sheet it opens.
    Sheet,
    Half(usize),
    EditKeys,
    ReloadKeys,
    /// Something in the overview of all desktops.
    Over(overview::layout::Zone),
    /// The button on the About page: look, or update.
    Update,
    /// The names beside the pages of the home panel.
    Rail(usize),
    /// The timer in the pill.
    Tick,
    /// One line of the to-do list, its cross, the field below it and the button that takes the ticked ones away.
    Task(u32),
    TaskOff(u32),
    NewTask,
    ClearDone,
    /// The task that was removed last comes back.
    BringTask,
    /// A line of the sheet of shortcuts that does what it says, by its keys.
    Do(&'static str),
    /// Timer or stopwatch.
    Counting(bool),
    Length(u32),
    Minus,
    Plus,
    Longer(u32),
    Primary,
    Zero,
    Lap,
    /// The power button, which opens the session screen, and what only that screen has.
    Power,
    SignOut,
    Hibernate,
    /// The Recycle Bin, from the search.
    EmptyBin,
    /// Pick a colour from the screen.
    Pick,
    /// A day of the calendar, by how many days it is after 1970; the name of the month, which leads out to the months and
    /// years; one of those; the way back to today; and the cross that lets the chosen day go.
    Day(i64),
    MonthName,
    Cell(usize),
    ToToday,
    DayClose,
    /// One's own event of the chosen day, its cross, and the answers to how much of a repeated one is to go.
    /// An event and the day it begins on: one that comes again can stand on a day twice, from the night before and anew.
    Entry(u32, i64),
    EntryOff(u32, i64),
    ThisDay(u32, i64),
    AllDays(u32),
    KeepIt,
    /// Another line of that day, by its place; the button with its web address; a task there.
    Line(usize),
    Link(usize),
    DayTask(u32),
    EventField,
    BringBack,
    SpanAdd,
    /// On a reminder.
    Later,
    /// What the pill says of the next event.
    NearEvent,
    /// The calendars of others in the settings, and the clock of another zone.
    FeedShow(usize),
    FeedColour(usize),
    FeedOff(usize),
    FeedField,
    FeedFile,
    ZoneField,
    ZonePick(usize),
    ZoneOff,
    /// The keyboard layout, the battery and the dot for who listens, in the bar.
    Tongue,
    Battery,
    Listening,
    /// The ring around what the keys are on.
    Reach,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    App(String),
    File(String),
    Copy(String),
    Web(String),
    /// Seconds.
    Timer(u32),
    Stopwatch,
    Todo(String),
    /// The words of an event, as typed.
    Event(String),
    /// Something to be done or turned.
    Verb(crate::base::verbs::Verb),
    /// The calendar on a day.
    Day(Date),
    /// What a clock shows elsewhere, to be copied.
    Time(String),
    /// The line that leads to the clipboard history.
    History,
    /// One of that history, by its place in it and the name Windows has for it.
    Clip(usize, String),
    ClipClear,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    pub note: String,
    pub what: What,
}

/// How long a question stands, and how long its answer has to wait: the second half of a double click is no answer.
const ASKED: Duration = Duration::from_secs(3);
const THOUGHT: Duration = Duration::from_millis(600);
#[derive(Debug, PartialEq)]
enum Sure {
    Ask,
    Wait,
    Yes,
}
fn sure(until: Option<Instant>, now: Instant) -> Sure {
    match until.map(|t| t.saturating_duration_since(now)) {
        None | Some(Duration::ZERO) => Sure::Ask,
        Some(left) if left > ASKED - THOUGHT => Sure::Wait,
        Some(_) => Sure::Yes,
    }
}

/// A place in the dock. It opens for an app that comes and closes behind one that has gone.
#[derive(Clone)]
pub struct Slot {
    pub id: String,
    pub there: Spring,
    pub size: Spring,
    /// How far from its place it still is, after it or another was pulled elsewhere.
    pub shift: Spring,
    /// Where in the row it was.
    at: usize,
}

/// What the pill says for a moment.
pub struct Song {
    pub until: Instant,
}

pub struct Shell {
    pub g: Gfx,
    pub(crate) show: isize,
    pub input: isize,
    pub monitor: Screen,
    /// The part of the screen that is ours, in pixels.
    pub stage: (i32, i32, i32, i32),
    edge: Option<edge::Edge>,
    /// And for a dock that is always there at another side.
    edge_dock: Option<edge::Edge>,
    room: bool,
    /// The sides the bar and the dock are at, which is not yet what was chosen while they are on their way there.
    pub bar_at: Side,
    pub dock_at: Side,
    /// 1 while the bar stands out of its side, 0 once it has sunk into the frame to go to another.
    pub rise: Spring,
    /// The page of quick settings that was open when the bar left, to be opened where it arrives.
    reopen: Option<Page>,
    /// The height of the bar has changed, and so the room it wants.
    retake: bool,
    /// What a dock on the bar's side had of the room asked for last.
    kept: (f32, f32),
    /// The sides and thicknesses of the room asked for last and the time before: Windows may still say the one before.
    strips: [(Side, i32); 2],
    strips_dock: [(Side, i32); 2],
    pub sys: Services,
    /// The number of its screen, for one that is not the main one's; and those others, for the one that leads.
    pub beside: Option<u32>,
    heads: Vec<(u32, std::thread::JoinHandle<()>)>,
    /// Is there more than one screen?
    pub many: bool,
    /// The head on which somebody goes through the windows.
    switching: Option<u32>,
    /// When to see which screens want one.
    heads_at: Option<Instant>,
    /// How often the main screen was still that of another head.
    waited: u8,
    /// The desktop that is seen in a moment, before the registry says so.
    desk_soon: Option<(usize, Instant)>,
    /// Until then the volume is shown elsewhere.
    level_quiet: Option<Instant>,
    /// The number of the screen it was built for.
    number: u32,
    /// Before that no other head begins, for the last fall may have been one of theirs; and how often one could not begin.
    heads_hold: Option<Instant>,
    failed: u32,
    /// Since when they have all been well: then a fall is forgotten.
    heads_since: Option<Instant>,
    /// When to paint the wallpapers of the other screens.
    stills_at: Option<Instant>,
    /// When to look at the wallpaper: once for all of a burst of news.
    paper_at: Option<Instant>,
    /// Explorer has not given our room back yet.
    unsettled: bool,
    /// The settings as every head knows them.
    agreed: Prefs,
    /// Whom to tell everything once more, and when.
    greeted: Option<(u32, Instant)>,
    /// What is applied comes from another head, which knows it.
    pub(crate) echo: bool,
    /// When to tell the windows of the colour that is being pulled at on another screen: not at every step.
    pub(crate) told_windows: Option<Instant>,
    pub quit: bool,
    /// What was chosen, while we run with less than that because we have fallen.
    pub(crate) real: Option<Prefs>,
    /// On the way out; gone by then at the latest.
    leaving: Option<Instant>,
    /// The shapes of the bar and the dock that are drawn now.
    pub style: style::Style,
    pub prefs: Prefs,
    pub settings: Settings,
    pub newer: Newer,
    save_at: Option<Instant>,
    /// For looking at pictures of it: names of windows are left out.
    pub discreet: bool,
    /// For pictures: which windows there really are is nobody's business.
    pub staged: bool,
    hidden: bool,
    /// What fills the screen, while something does. It still does so when somebody works on another screen.
    film: Option<isize>,

    pub theme: Theme,
    from: Theme,
    pub(crate) to: Theme,
    pub(crate) tint: Spring,
    /// What the app icons are dressed in now, and what they were in before: while the theme fades over, so do they.
    pub(crate) icon_dress: (Dress, Dress),
    pub dark: bool,
    /// What Windows says, which is not what is worn when something else was chosen.
    pub windows_dark: bool,
    /// 1 for dark, 0 for light, and how much of the body is glass.
    pub night: Spring,
    /// How clear the glass was when Windows was last told its tone.
    toned: f32,
    pub glass: Spring,
    /// The colour of the wallpaper, and how much of one it is.
    pub hue: f32,
    pub strength: f32,

    pub open: Option<Panel>,
    pub pill_w: Spring,
    pub pill_d: Spring,
    pub quick_w: Spring,
    pub quick_d: Spring,
    pub start_w: Spring,
    pub start_d: Spring,
    pub dock_w: f32,
    pub dock_d: Spring,
    /// The frame itself flows in at the start and out at the end.
    pub bar_in: Spring,
    /// Told to make room for a newer version, which has everything from us as it is.
    handed: bool,
    /// We are that newer version, since then.
    heir: Option<(crate::relay::Heir, Instant)>,
    /// Whether the apps and the wallpaper are known.
    told: (bool, bool),
    pub page: Page,
    pub page_was: Page,
    pub page_in: Spring,
    pub page_up: Spring,
    /// How far a list is stretched past its end; it comes back by itself. Only one is pushed at a time.
    pub stretch: Spring,
    /// And how far the page before was, which goes as it was.
    pub page_up_was: f32,
    /// It was to be tidied while something was up: that is still to be done.
    pub rest_owed: bool,
    /// The search was open since the last tidying; the icons of the first page of its grid have been asked for.
    found_icons: bool,
    warmed: bool,
    pub vitals: vitals::Chart,
    pub current: power::Current,
    pub weather: sky::Weather,
    /// What goes over the network, in and out, as the bar says it.
    pub flowing: (f64, f64),
    pub graphics: Spring,
    /// Where the light behind the pictures at the right end is.
    pub tab: Spring,
    pub level_d: Spring,
    level_until: Option<Instant>,
    pub side: Spring,
    /// How far each panel has come in, for what is inside it.
    pub home_in: Spring,
    pub song_in: Spring,
    pub quick_in: Spring,
    pub start_in: Spring,
    pub switch_in: Spring,
    pub news_in: Spring,
    pub sheet: Sheet,
    pub planner: Planner,
    pub diary: Diary,
    pub ending: Ending,
    /// A tour asked for the loupe; it never takes the screen.
    pub picking: bool,
    pub whole: Whole,
    /// What was shown last, for the way out.
    pub last_news: Option<Toast>,
    pub last_switch: Option<(Vec<Window>, usize)>,
    pub island_w: f32,
    /// What has stepped back in a bar that is too short.
    pub crowd: crate::view::crowd::Crowd,

    pub spots: Vec<(Id, Rect)>,
    /// What can be pulled: from where to where.
    pub tracks: Vec<(Id, f32, f32)>,
    pub hot: Option<Id>,
    /// What can be clicked in quick settings, for the keyboard; where that is, and whether it was used last and not the pointer.
    pub stops: Vec<reach::Stop>,
    pub reach: Option<Id>,
    pub by_key: bool,
    /// Where they were last, for when that goes away.
    reach_was: Option<(Page, reach::Stop)>,
    /// The next letter is a space that has been used up.
    no_space: bool,
    /// What the page beside the names of the settings has, before what is scrolled away was cut off.
    pub rolled: Vec<(Id, Rect)>,
    pub down: Option<Id>,
    pub anims: HashMap<(Id, u8), Spring>,
    pub swaps: HashMap<&'static str, Swap>,
    pub mouse: Option<(f32, f32)>,
    last_at: Option<(f32, f32)>,
    pub slots: Vec<Slot>,
    pub near: bool,
    pub dock: dock::Docking,
    /// The card of Quick Look.
    pub glance: glance::Glance,
    pub items: items::Items,
    pub menu: barmenu::BarMenu,
    region: Vec<(i32, i32, i32, i32)>,

    windows: Windows,
    pub wins: Vec<Window>,
    pub front: isize,
    /// The last window in front that was not ours.
    pub before: isize,
    /// The desktop that was shown when it was.
    before_on: usize,
    pub tasks: Vec<App>,
    pub starting: Option<(String, Instant)>,
    pub apps: apps::Catalogue,
    pub icons: HashMap<String, Option<Kept>>,
    asked: HashSet<String>,
    pub desks: (usize, usize),
    links: Option<Desks>,
    slide: Option<Slide>,
    /// The same on the other screens, and what is behind their windows: Windows gives a live picture of the main one's wallpaper only.
    along: Vec<(isize, Slide)>,
    pub(crate) stills: Vec<(isize, windows::Win32::Graphics::Direct3D11::ID3D11Texture2D)>,
    /// Windows on their way to their tiles, and who waits to hear that this can be seen: after so many pictures more.
    pub(crate) shifts: Vec<(isize, Shift)>,
    /// Windows that fly into the dock, and those that wait until their picture stands in their place: after so many pictures more.
    fly: Option<Fly>,
    falling: Vec<(isize, u8)>,
    /// What was seen of those that were put down, and all of each, as they stood, and whether they were snapped to a side.
    stood: Vec<(isize, RECT, RECT, bool)>,
    /// While windows go aside to show the desktop, and while they come back.
    desktop: Option<desktop::Desktop>,
    /// The windows there were when the desktop was shown.
    known: Option<Vec<isize>>,
    /// What is being done was asked for with the mouse.
    pointed: bool,
    /// How often Windows would have been asked to show the desktop.
    #[cfg(feature = "tour")]
    pub asked_windows: u32,
    /// The pointer in a corner of the screen, what grows there while it rests, and which corner that is.
    corner: corner::Rest,
    pub swelling: Spring,
    pub swelling_at: usize,
    shifting: Vec<(std::sync::mpsc::Sender<bool>, u8)>,
    pub over: Option<overview::Overview>,
    pub lead: Spring,
    pub trail: Spring,
    look_again: Vec<Instant>,

    pub sound: sound::Sound,
    pub shown_volume: Spring,
    pub net: net::Net,
    pub light: Option<f32>,
    pub shown_light: Spring,
    pub track: Option<media::Track>,
    pub cover: Option<ID2D1Bitmap1>,
    pub cover_was: Option<ID2D1Bitmap1>,
    pub cover_in: Spring,
    /// Where the hand is pulling the song to, 0 to 1.
    pub seek: Option<f32>,
    pub song: Option<Song>,
    pub levels: [Spring; ear::BANDS],
    pub music_in: Spring,
    /// Programs by a readable name.
    pub called: HashMap<String, String>,
    pub cpu: Spring,
    pub memory: Spring,
    /// The same two in whole percent, as they are said beside the rings.
    pub used: [u8; 3],
    meter: load::Meter,
    /// When to ask about the load next.
    measure_at: Instant,
    /// Windows draws the arcs of the rings, not we.
    pub lent: bool,
    /// What was painted of the rings last has arcs in it.
    pub inked: bool,
    /// For so many more pictures its arcs stay after that.
    pub lingering: u32,
    pub awake: bool,
    pub(crate) listening: bool,
    pub papers: Vec<(String, Kept)>,
    pub paper: String,
    pub papers_asked: bool,
    /// The clipboard history, while the search shows it.
    pub clips: Option<clips::Clips>,

    pub query: Field,
    pub hits: Vec<Hit>,
    pub grid: bool,
    pub sel: Option<usize>,
    pub mark: Option<[Spring; 4]>,
    pub scroll: Spring,
    search: u64,
    files: Vec<Hit>,

    pub clock24: bool,
    pub monday: bool,
    /// "3/4" is the fourth of March, as the date style of the bar or the order of Windows has it.
    pub month_first: bool,
    /// The list of time zones has been asked for by the search and is on its way.
    zones_coming: bool,
    pub now: i64,
    pub month: i32,
    pub month_was: i32,
    pub month_in: Spring,
    pub armed: Option<(Id, Instant)>,
    pub wave: f32,
    /// Goes on while an app is starting.
    pub wander: f32,
    /// The window whose title is in the bar.
    pub titled: isize,
    /// Where the title of the window in front stands.
    pub plate: Rect,
    /// And the pill with the time, which alone is new while its seconds run.
    pub clock_box: Rect,
    /// How visible the page is that is being drawn, and how far to the side it still is.
    pub veil: (f32, f32),
    /// The point a panel grows from, and how much of its size it has.
    pub fit: ((f32, f32), f32),
    /// How far what is drawn has gone with the island it hangs from, when that makes way.
    pub drift: (f32, f32),
    /// The page drawn last and how deep it was, to be held against `page_h`.
    pub leaf_end: (Page, f32),
    dirty: bool,
    /// Nothing in this picture is new but the music and the meters.
    pub quiet: bool,
    /// Where those were painted last: the room for the music, and the left end of the rings.
    pub sea: (f32, f32),
    pub rings: f32,
    /// For so many more pictures the rings are new.
    pub ringing: u32,
    /// The same for the title of the window in front.
    pub titling: u32,
    /// And for the clock while it shows seconds.
    pub ticking: u32,
    /// Something small has changed since the last picture.
    unpainted: bool,
    /// What stands beside the pill while music plays, and what was last drawn of it.
    pub tune: Tune,
    /// For the tour: show the bars as they are shown in earnest.
    pub humming_only: bool,
    next_due: Instant,
    /// Every how many beats of the screen the music is painted: 60 to 90 times a second is enough for it.
    pub beats: u32,
    pub still: bool,
    pub(crate) asleep: bool,
    pub(crate) locked: bool,
    /// What the wheel has turned since its last whole click.
    wheel: i32,
    /// The screen or the graphics card changed; start over then. Until then there is nothing to draw on.
    renew: Option<Instant>,
    /// And that only because Windows has said something about the screens.
    elsewhere: bool,
    /// When to see whether the room for windows is still what we think it is.
    recheck: Option<Instant>,
    /// How many times more to wait for the old taskbar with that.
    patient: u32,
    lost: bool,
    /// Something was started from the search. If nothing comes of it, the keyboard goes back then.
    hand_back: Option<Instant>,
}

/// What is left of this part of the screen beside a strip of so many pixels on one of its sides.
fn without((x, y, w, h): (i32, i32, i32, i32), (side, px): (Side, i32)) -> (i32, i32, i32, i32) {
    match side {
        Side::Top => (x, y + px, w, h - px),
        Side::Right => (x, y, w - px, h),
        Side::Bottom => (x, y, w, h - px),
        Side::Left => (x + px, y, w - px, h),
    }
}
fn stage_of(m: &Screen) -> (i32, i32, i32, i32) {
    os::room(m.id).unwrap_or((m.x, m.y, m.w, m.h))
}

fn beats(screen: isize) -> u32 {
    (os::rate(screen) / 80).max(1)
}
/// Where the windows go. A tour that is only there for its pictures (SUAVE_UNSEEN) stays out of the way of whoever sits at the computer.
fn aside(stage: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let far = if std::env::var_os("SUAVE_UNSEEN").is_some() { -30_000 } else { 0 };
    (stage.0 + far, stage.1, stage.2, stage.3)
}

/// What turns over in the bar and moves nothing around it. It is painted by itself.
fn alone(key: &str) -> bool {
    matches!(key, "clock" | "hours" | "date" | "title")
}

impl Shell {
    /// `whole`: there is no other shell. `room`: windows leave the bar free. `discreet`: only for looking at pictures of it.
    /// `beside`: it is for another screen than the main one.
    pub fn new(link: Link, whole: bool, room: bool, discreet: bool, beside: Option<heads::Beside>) -> Result<Shell> {
        let monitor = heads::own_screen(beside.as_ref().map(|b| b.screen)).ok_or_else(windows::core::Error::empty)?;
        // As the shell all of it is ours, also while Explorer still has to give back the room of its taskbar.
        let stage = if whole { (monitor.x, monitor.y, monitor.w, monitor.h) } else { stage_of(&monitor) };
        let (show, input) = win::pair(aside(stage))?;
        os::trace("windows");
        let g = Gfx::new(os::hwnd(show), stage.2, stage.3, monitor.scale)?;
        os::trace("graphics");
        let mut prefs = beside.as_ref().map_or_else(Prefs::load, |b| b.prefs.clone());
        let careful = beside.is_none() && !discreet && std::env::args().any(|a| a == taskbar::CAREFUL);
        let real = careful.then(|| prefs.clone());
        if careful {
            prefs = prefs.careful();
        }
        let windows_dark = os::wishes().dark;
        let dark = match prefs.mode {
            Mode::System => windows_dark,
            Mode::Auto => daylight::dark_at(&prefs, os::now(), os::ahead()),
            mode => mode == Mode::Dark,
        };
        let (first_hue, first_strength) = (prefs.hue.map_or(260.0, f32::from), if prefs.hue.is_some() { 1.0 } else { 0.35 } * prefs.vivid);
        let theme = Theme::new(dark, first_hue, first_strength);
        let dress = Dress::new(prefs.icons_look, dark, first_hue, first_strength);
        let bar_at = prefs.bar_side.side();
        let dock_at = prefs.dock_side.side(bar_at);
        // With as much air below what floats as above it. A dock that is kept clear on the bar's side is in it from the start,
        // so that windows move once.
        let px_bar = (style::room(&prefs, prefs.bar_shape) * monitor.scale) as i32;
        let kept = style::kept(&prefs);
        let heir = if whole && beside.is_none() { crate::relay::Heir::find() } else { None }.map(|h| (h, Instant::now()));
        if let Some((h, _)) = &heir {
            h.takes_room();
            h.later();
        }
        let part = Screen { x: stage.0, y: stage.1, w: stage.2, h: stage.3, ..monitor.clone() };
        let edge = room.then(|| edge::Edge::take(&part, px_bar, bar_at, edge::Of::Bar));
        let px_dock = (kept.1 * monitor.scale) as i32;
        let edge_dock = (room && px_dock > 0).then(|| edge::Edge::take(&part, px_dock, dock_at, edge::Of::Dock));
        let desks = desk::noted_now();
        let px = |x: f32| Spring::px(x, speed::SHAPE);
        // What is in a panel keeps step with the depth of the panel, or words would hang in the air before there is
        // anything to stand on.
        let part = |x: f32| Spring::unit(x, speed::SHAPE);
        let mut s = Shell {
            g,
            show,
            input,
            monitor,
            stage,
            edge,
            room,
            bar_at,
            dock_at,
            rise: Spring::unit(1.0, speed::SHAPE),
            reopen: None,
            retake: false,
            kept,
            strips: [(bar_at, px_bar); 2],
            strips_dock: [(dock_at, px_dock); 2],
            edge_dock,
            sys: beside.as_ref().map_or_else(|| Services::start(link.clone(), whole, discreet), |b| Services::beside(&b.shared, link.clone(), discreet)),
            beside: beside.as_ref().map(|b| b.screen),
            heads: vec![],
            many: false,
            switching: None,
            heads_at: None,
            greeted: None,
            stills_at: None,
            paper_at: None,
            unsettled: false,
            told_windows: None,
            level_quiet: None,
            desk_soon: None,
            waited: 0,
            number: 0,
            heads_hold: None,
            failed: 0,
            heads_since: None,
            agreed: prefs.clone(),
            echo: false,
            quit: false,
            real,
            leaving: None,
            save_at: None,
            discreet,
            staged: false,
            hidden: false,
            film: None,
            theme,
            from: theme,
            to: theme,
            tint: Spring::unit(1.0, 9.0),
            icon_dress: (dress, dress),
            dark,
            windows_dark,
            night: Spring::unit(dark as u8 as f32, 9.0),
            toned: -1.0,
            glass: Spring::unit(0.0, 9.0),
            hue: 260.0,
            strength: 0.35,
            open: None,
            pill_w: px(240.0),
            pill_d: px(0.0),
            quick_w: px(200.0),
            quick_d: px(0.0),
            start_w: px(400.0),
            start_d: px(0.0),
            dock_w: 0.0,
            dock_d: px(0.0),
            bar_in: Spring::unit(0.0, 13.0),
            handed: false,
            heir,
            told: (false, false),
            page: Page::Main,
            page_was: Page::Main,
            page_in: Spring::unit(1.0, 20.0),
            page_up: Spring::px(0.0, 24.0),
            page_up_was: 0.0,
            stretch: Spring::px(0.0, 16.0),
            rest_owed: false,
            found_icons: false,
            warmed: false,
            vitals: vitals::Chart::new(),
            current: power::Current::new(),
            weather: sky::Weather::new(),
            flowing: (0.0, 0.0),
            graphics: Spring::unit(0.0, RING),
            tab: Spring::px(0.0, 30.0),
            level_d: px(0.0),
            level_until: None,
            side: px(if prefs.bar_shape == BarShape::Straight { 0.0 } else { prefs.frame }),
            style: style::Style::new(&prefs),
            home_in: part(0.0),
            song_in: part(0.0),
            quick_in: part(0.0),
            start_in: part(0.0),
            switch_in: part(0.0),
            news_in: part(0.0),
            sheet: Sheet::default(),
            planner: Planner::new(!discreet || heads::tried()),
            diary: Diary::new(!discreet || heads::tried()),
            ending: Ending::default(),
            picking: false,
            whole: Whole { on: whole, ..Default::default() },
            last_news: None,
            last_switch: None,
            island_w: 200.0,
            crowd: Default::default(),
            spots: vec![],
            tracks: vec![],
            hot: None,
            stops: vec![],
            reach: None,
            by_key: false,
            reach_was: None,
            no_space: false,
            rolled: vec![],
            down: None,
            anims: HashMap::new(),
            swaps: HashMap::new(),
            mouse: None,
            last_at: None,
            slots: vec![],
            near: false,
            dock: Default::default(),
            glance: Default::default(),
            items: Default::default(),
            menu: Default::default(),
            region: vec![],
            windows: Windows::default(),
            wins: vec![],
            front: 0,
            before: 0,
            before_on: 0,
            tasks: vec![],
            starting: None,
            apps: Default::default(),
            icons: HashMap::new(),
            asked: HashSet::new(),
            desks,
            links: None,
            slide: None,
            along: vec![],
            stills: vec![],
            shifts: vec![],
            fly: None,
            falling: vec![],
            stood: vec![],
            desktop: None,
            known: None,
            pointed: false,
            #[cfg(feature = "tour")]
            asked_windows: 0,
            corner: Default::default(),
            swelling: Spring::unit(0.0, speed::SMALL),
            swelling_at: 0,
            shifting: vec![],
            over: None,
            lead: Spring::unit(desks.1 as f32, 30.0),
            trail: Spring::unit(desks.1 as f32, 17.0),
            look_again: vec![],
            sound: Default::default(),
            shown_volume: Spring::unit(0.0, speed::SMALL),
            net: Default::default(),
            light: None,
            shown_light: Spring::unit(0.0, speed::SMALL),
            track: None,
            cover: None,
            cover_was: None,
            cover_in: Spring::unit(1.0, 14.0),
            seek: None,
            song: None,
            levels: [Spring::unit(0.0, 95.0); ear::BANDS],
            music_in: Spring::unit(0.0, 9.0),
            called: HashMap::new(),
            cpu: Spring::unit(0.0, RING),
            memory: Spring::unit(0.0, RING),
            used: [0; 3],
            meter: load::Meter::default(),
            measure_at: Instant::now(),
            lent: false,
            inked: false,
            lingering: 0,
            awake: false,
            listening: false,
            papers: vec![],
            paper: String::new(),
            papers_asked: false,
            clips: None,
            query: Field::default(),
            hits: vec![],
            grid: true,
            sel: None,
            mark: None,
            scroll: Spring::px(0.0, 24.0),
            search: 0,
            files: vec![],
            clock24: false,
            monday: ways::monday(),
            month_first: false,
            zones_coming: false,
            now: os::now(),
            month: 0,
            month_was: 0,
            month_in: Spring::unit(1.0, 22.0),
            armed: None,
            wave: 0.0,
            wander: 0.0,
            titled: 0,
            plate: Rect::default(),
            clock_box: Rect::default(),
            veil: (1.0, 0.0),
            fit: ((0.0, 0.0), 1.0),
            drift: (0.0, 0.0),
            leaf_end: (Page::Main, 0.0),
            dirty: true,
            still: !os::wishes().motion,
            renew: None,
            elsewhere: false,
            // By then the taskbar has gone, and whatever else takes room is where it stays.
            recheck: whole.then(|| Instant::now() + Duration::from_millis(900)),
            patient: 12,
            lost: false,
            hand_back: None,
            quiet: false,
            sea: (0.0, 0.0),
            rings: 0.0,
            ringing: 0,
            titling: 0,
            ticking: 0,
            unpainted: false,
            tune: Default::default(),
            humming_only: false,
            next_due: Instant::now(),
            beats: 1,
            asleep: false,
            locked: !discreet && os::session::locked(),
            wheel: 0,
            newer: Default::default(),
            settings: Default::default(),
            prefs,
        };
        s.beats = beats(s.monitor.id);
        s.read_clock();
        s.sys.measure(s.prefs.meters || s.prefs.memory);
        if s.heir.is_some() {
            // It has never been away, as far as anybody can see.
            s.bar_in.set(1.0);
        }
        s.bar_in.go(1.0);
        s.begin_whole();
        // The installed copy sees that Explorer's menu leads to it, and only there.
        if !discreet && s.leads() && crate::setup::installed() {
            os::asked::keep_verbs(s.prefs.explorer);
        }
        if s.diary.kept {
            // Read once, so that the next reminder is known, and what was missed is told.
            s.diary_look(true);
        }
        s.choose_glass();
        s.glass.set(s.glass.goal);
        s.look();
        if s.heir.is_some() {
            s.side.set(s.side.goal);
        }
        s.items_begin();
        s.night_look();
        s.gauges_now();
        s.weather_now();
        win::show(show, true);
        win::show(input, true);
        s.many = os::screens().len() > 1;
        if careful {
            s.say("Suave", "suave:careful", "Suave has fallen several times", "It runs without glass, tiles and other screens until it starts anew", 20);
        }
        // The others need not be waited for: this one is to be seen first.
        s.number = os::screen_number(s.monitor.id);
        s.heads_begin();
        s.newer_started();
        Ok(s)
    }

    // ---------------------------------------------------------------- time

    /// How long the program may sleep if nothing else happens, in milliseconds.
    pub fn patience(&self) -> u32 {
        let now = Instant::now();
        let mut left = Duration::from_secs((60 - os::now().rem_euclid(60)) as u64) + Duration::from_millis(30);
        if self.counting() {
            // To the next second.
            let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_millis());
            left = Duration::from_millis(1010 - u64::from(into.min(999)));
        }
        let times = self
            .look_again
            .iter()
            .copied()
            .chain(self.level_until)
            .chain(self.song.as_ref().map(|s| s.until))
            .chain(self.armed.as_ref().map(|a| a.1))
            .chain(self.starting.as_ref().map(|a| a.1))
            .chain(self.renew)
            .chain(self.heads_at)
            .chain(self.stills_at)
            .chain(self.paper_at)
            .chain(self.told_windows)
            .chain(self.greeted.map(|g| g.1))
            .chain(self.recheck)
            .chain(self.save_at)
            .chain(self.leaving)
            .chain(self.whole.due())
            .chain(self.hand_back)
            .chain(self.corner.due())
            .chain(self.desktop_due())
            .chain(self.metered().then_some(self.measure_at))
            .chain(self.weather_due())
            .chain(self.dock_due())
            .chain(self.planner_due(now))
            .chain(self.diary_due(now));
        for t in times {
            left = left.min(t.saturating_duration_since(now));
        }
        left.as_millis() as u32 + 1
    }
    /// Is it time for something that `tick` does?
    pub fn due(&mut self) -> bool {
        // Asked a hundred times a second, so the answer is only looked up when it can have changed.
        let now = Instant::now();
        if now < self.next_due {
            return false;
        }
        self.tick();
        self.next_due = now + Duration::from_millis(self.patience().min(50) as u64);
        self.busy()
    }
    fn tick(&mut self) {
        let now = Instant::now();
        let local = os::now();
        // While only the bars of the music and the arcs of the rings move, no picture tells that the graphics card has gone.
        if !self.lost && self.g.lost() {
            self.rebuild_soon(100);
        }
        // With a panel open, or in a new hour, more than the clock can be new.
        if local / 3600 != self.now / 3600 || local / 60 != self.now / 60 && (self.open.is_some() || self.hidden || self.unseen()) {
            self.dirty = true;
        } else if local / 60 != self.now / 60 || local != self.now && self.counting() {
            // Only the clock is new: one more than there are pictures, as the next one counts it down before it is painted.
            (self.unpainted, self.ticking) = (true, crate::gfx::TURNS + 1);
        }
        self.now = local;
        if self.leaving.is_some_and(|t| t <= now || !self.bar_in.moving()) {
            self.quit = true;
        }
        if self.save_at.is_some_and(|t| t <= now) {
            self.save_at = None;
            self.save();
        }
        // A sleep may end a little early, and a second one for the rest would be a wake-up for nothing.
        if self.metered() && self.measure_at <= now + Duration::from_millis(20) {
            // After a long while out of sight the processors would be told of as they were all that time: that one only begins anew.
            let stale = now > self.measure_at + PULSE;
            // The first look has nothing to compare with and says that the processor does nothing: the next one comes soon.
            let first = self.used[..2] == [0; 2];
            self.measure_at = now + if stale || first { PULSE / 4 } else { PULSE };
            let (cpu, memory) = self.meter.sample();
            // In steps that can be seen. A shell that draws for a thousandth keeps the computer busy itself.
            let step = |v: f32| (v * 40.0).round() / 40.0;
            if !stale {
                self.count(0, &[cpu, memory]);
            }
            let cpu = if stale { self.cpu.goal } else { step(cpu) };
            self.load(0, &[cpu, step(memory)]);
        }
        self.weather_look();
        if self.retake && self.down.is_none() {
            self.retake = false;
            self.take_edge();
        }
        self.whole_tick(now);
        self.corner_tick(now);
        self.desktop_tick();
        self.newer_tick(now);
        self.daylight_tick();
        self.power_tick(now);
        self.dock_tick(now);
        self.planner_tick(now);
        self.diary_tick(now);
        if self.renew.is_some_and(|t| t <= now) {
            self.renew = None;
            self.rebuild();
        }
        if self.heads_since.take_if(|t| now.duration_since(*t) > Duration::from_secs(600)).is_some() {
            heads::note(Some(0));
        }
        if let Some((screen, _)) = self.greeted.take_if(|g| g.1 <= now) {
            self.greet(screen);
        }
        if self.heads_at.is_some_and(|t| t <= now) {
            self.heads_at = None;
            self.heads_now();
            self.stills_at = Some(now + Duration::from_millis(800));
        }
        if self.paper_at.take_if(|t| *t <= now).is_some() {
            self.sys.look_at_paper();
        }
        if self.told_windows.take_if(|t| *t <= now).is_some() {
            self.windows_now();
        }
        if self.stills_at.is_some_and(|t| t <= now) {
            self.stills_at = None;
            self.stills_now();
        }
        if self.hand_back.is_some_and(|t| t <= now) {
            self.hand_back = None;
            if self.open.is_none() && window::front() == self.input && window::exists(self.before) {
                self.give_back();
            }
        }
        if self.recheck.is_some_and(|t| t <= now) {
            self.recheck = None;
            // What we keep ourselves does not count, for with that every hidden taskbar would look as if it had room.
            let others = os::room(self.monitor.id).map(|a| [self.strips[0], self.strips_dock[0]].into_iter().fold(a, |a, (side, px)| without(a, (side, -px))));
            if self.whole.on && self.leads() && self.patient > 0 && others.is_some_and(taskbar::in_the_way) {
                // Explorer is slow today. Measured now, its old bar would count as somebody else's.
                self.patient -= 1;
                self.recheck = Some(now + Duration::from_millis(500));
            } else {
                // Our own strip is no news.
                if os::room(self.monitor.id).is_some_and(|a| a != self.stage && !self.ours(a)) {
                    self.rebuild_soon(0);
                }
            }
        }
        if self.look_again.iter().any(|t| *t <= now) {
            self.look_again.retain(|t| *t > now);
            self.look();
        }
        if self.level_until.is_some_and(|t| t <= now) {
            self.level_until = None;
            self.level_d.go(0.0);
        }
        // Nor does it go from under the pointer.
        if self.hot == Some(Id::Island) && self.song_in.goal > 0.0 {
            if let Some(s) = &mut self.song {
                s.until = s.until.max(now + Duration::from_millis(900));
            }
        }
        if self.song.as_ref().is_some_and(|s| s.until <= now) {
            self.song = None;
            self.settle();
        }
        if self.armed.as_ref().is_some_and(|a| a.1 <= now) {
            self.armed = None;
            self.dirty = true;
        }
        if self.starting.as_ref().is_some_and(|a| a.1 <= now) {
            self.starting = None;
            self.dirty = true;
        }
    }
    /// The load is only asked about while the rings are there to be seen.
    fn metered(&self) -> bool {
        self.sys.measuring() && !self.hidden_or_unseen()
    }
    /// The figures beside the rings. Only where one of them that is seen has changed is there anything to paint.
    pub(crate) fn count(&mut self, first: usize, parts: &[f32]) {
        let seen = [0, 1, 2].map(|k| self.ring_on(k));
        let mut news = false;
        for (k, v) in parts.iter().enumerate().map(|(k, v)| (first + k, v)) {
            let used = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
            news |= std::mem::replace(&mut self.used[k], used) != used && seen[k];
        }
        if news && self.figures_on() {
            (self.unpainted, self.ringing) = (true, crate::gfx::TURNS + 1);
        }
    }
    /// The rings from the `first` on have these goals now.
    pub(crate) fn load(&mut self, first: usize, goals: &[f32]) {
        let lent = self.lent && self.lends();
        let mut glide = false;
        let shown = [0, 1, 2].map(|k| self.ring_on(k));
        let rings = [&mut self.cpu, &mut self.memory, &mut self.graphics];
        for ((ring, shown), &v) in rings.into_iter().zip(shown).skip(first).zip(goals) {
            // Both are asked for at once; the one that is not in the bar costs no picture.
            if !shown {
                ring.set(v);
            } else if ring.goal != v {
                let far = (ring.goal - v).abs() > 0.25;
                if lent {
                    // Windows moves it, and no picture of ours is needed for that.
                    ring.set(v);
                    glide |= far;
                    // Unless an arc of ours is still under the one of Windows.
                    if self.inked {
                        (self.unpainted, self.ringing) = (true, crate::gfx::TURNS + 1);
                    }
                } else if far {
                    ring.go(v);
                } else {
                    // So small a step is not seen as a movement, and one picture is cheaper than forty.
                    ring.set(v);
                    (self.unpainted, self.ringing) = (true, crate::gfx::TURNS + 1);
                }
            }
        }
        if lent {
            self.arcs(glide);
        }
    }
    /// What else the bar measures begins or ends.
    pub(crate) fn gauges_now(&mut self) {
        let p = &self.prefs;
        self.sys.watch_gauges(p.graphics, p.traffic, !self.hidden_or_unseen());
    }
    pub(crate) fn gauges_told(&mut self, g: os::gauges::Gauges) {
        self.count(2, &[g.graphics]);
        self.load(2, &[(g.graphics * 40.0).round() / 40.0]);
        let words = |v: (f64, f64)| [v.0, v.1].map(|n| os::gauges::short(n, false));
        let new = (g.down, g.up);
        if self.speed_on() && words(new) != words(self.flowing) {
            (self.unpainted, self.ringing) = (true, crate::gfx::TURNS + 1);
        }
        self.flowing = new;
    }
    /// Are the seconds of the clock on the screen?
    fn counting(&self) -> bool {
        self.prefs.seconds && !self.hidden && !self.unseen()
    }
    /// A tour changes what it likes, and nothing of it is written down.
    fn save(&self) {
        if !self.discreet && self.leads() {
            self.sys.write_settings(self.real.as_ref().unwrap_or(&self.prefs).text());
        }
    }
    /// The line of the song waves while it can be seen.
    pub fn waving(&self) -> bool {
        self.open == Some(Panel::Home) && !self.song_covered() && self.track.as_ref().is_some_and(|t| t.playing)
    }
    /// Has what the chosen day holds taken the place of the song?
    fn song_covered(&self) -> bool {
        self.diary.side.goal > 0.0
    }
    /// The icons of the dock grow towards the pointer.
    pub fn swell(&mut self) {
        // In the hand nothing grows.
        let pulled = self.dock.drag.as_ref().is_some_and(|d| d.on) || self.dock.carry.is_some();
        let near = self.near && !pulled && self.open != Some(Panel::Start);
        let icon = self.icon();
        // While the pointer is on what stands above an icon, the icons keep still, and with them what stands there.
        let held = self.dock.shown.as_ref().filter(|_| self.dock.up && !pulled).map(|s| stack::place_of(&s.app).to_owned());
        let held = held.and_then(|a| self.slots.iter().position(|s| s.id == a)).and_then(|i| self.dock_rests().get(i).copied());
        let screen = self.screen();
        let at_pointer = self.mouse.filter(|_| near && !self.on_bud()).map(|m| self.dock_at.of(screen, m).0);
        let space = self.dock_space();
        let rest = self.slots.iter().map(|s| s.there.goal * (icon + space)).sum::<f32>() - space + self.dock_leads(|s| s.goal);
        let mut at = self.dock_mid() - rest / 2.0;
        let leads: Vec<f32> = (0..self.slots.len()).map(|i| self.dock_lead(i, |s| s.goal)).collect();
        for (s, lead) in self.slots.iter_mut().zip(leads) {
            at += lead;
            let c = at + icon / 2.0;
            at += s.there.goal * (icon + space);
            let focus = at_pointer.or(held).filter(|_| s.there.goal > 0.0);
            let most = if self.prefs.magnify { self.prefs.swell } else { 0.0 };
            // With something standing above them they grow less, or they would reach up into it.
            let most = if self.dock.up { most.min(0.18) } else { most };
            s.size.go(focus.map_or(1.0, |x| 1.0 + most * (-((x - c) / (icon * 2.0)).powi(2)).exp()));
        }
    }
    /// Do what is due, and say whether there is anything to draw.
    pub fn restless(&mut self) -> bool {
        self.tick();
        self.swell();
        self.ends_look();
        !self.hidden && !self.unseen() && !self.lost && (self.busy() || self.waving() && !self.still || self.humming())
    }
    /// Is what stands beside the pill on the screen and still moving on its own, though nothing is heard?
    fn settling(&self) -> bool {
        self.tune.falling && self.music_in.x > 0.0 && self.prefs.music.form().is_some()
    }
    /// Is the music moving the bars? Then there is news of it as often as it can be shown, and the ear is the clock. In a silent
    /// stretch of a song it is not, and whatever else moves goes at its own pace.
    pub fn paced(&self) -> bool {
        self.listening && self.levels.iter().any(|l| l.moving())
    }
    /// Only what goes on by itself for as long as it is there: the music and the meters.
    fn humming(&self) -> bool {
        // Arcs that Windows still shows go after a picture or two more, also when nothing else would ask for one.
        let arcs = !self.lent && self.lingering > 0;
        arcs || self.unpainted
            || self.settling()
            || self.ticking > 1
            || self.swaps.iter().any(|(k, s)| alone(k) && s.t.moving())
            || self.levels.iter().chain([&self.cpu, &self.memory, &self.graphics]).any(|s| s.moving())
    }
    /// Is there anything else to draw than that, and than a clock or a title turning over in its place?
    pub fn busy(&self) -> bool {
        let own = [
            &self.tint,
            &self.night,
            &self.glass,
            &self.pill_w,
            &self.pill_d,
            &self.quick_w,
            &self.quick_d,
            &self.start_w,
            &self.start_d,
            &self.dock_d,
            &self.level_d,
            &self.bar_in,
            &self.rise,
            &self.page_in,
            &self.page_up,
            &self.stretch,
            &self.vitals.flow,
            &self.current.warming,
            &self.tab,
            &self.cover_in,
            &self.month_in,
            &self.side,
            &self.home_in,
            &self.song_in,
            &self.quick_in,
            &self.start_in,
            &self.switch_in,
            &self.news_in,
            &self.lead,
            &self.trail,
            &self.shown_volume,
            &self.shown_light,
            &self.scroll,
            &self.sheet.coming,
            &self.sheet.turn,
            &self.sheet.scroll,
            &self.planner.turn,
            &self.planner.scroll,
            &self.ending.coming,
            &self.ending.light,
            &self.swelling,
        ];
        self.dirty
            || self.slide.as_ref().is_some_and(|s| s.heading().is_some())
            || self.shifts.iter().any(|s| s.1.up())
            || self.along.iter().any(|s| s.1.heading().is_some())
            || self.fly.as_ref().is_some_and(|f| f.up())
            || !self.falling.is_empty()
            || self.desktop_moves()
            || self.over_moving()
            || self.whole.flick.as_ref().is_some_and(|f| f.x.moving())
            || !self.still && self.starting.is_some()
            || self.dock.ends.tiles.moving()
            || own
                .into_iter()
                .chain(self.dock.springs())
                .chain(self.menu.springs())
                .chain(self.glance.springs())
                .chain(self.slots.iter().flat_map(|s| [&s.there, &s.size, &s.shift]))
                .chain(self.style.springs())
                .chain(self.swaps.iter().filter(|(k, _)| !alone(k)).map(|(_, s)| &s.t))
                .chain([&self.music_in])
                .chain(self.diary.springs())
                .chain(self.mark.iter().flatten())
                .chain(self.anims.values())
                .chain(self.planner.rows.values())
                .any(|s| s.moving())
    }
    /// What keeps it from resting, for a check that wants to know.
    #[cfg(feature = "tour")]
    pub fn stirs(&self) -> String {
        let mut all: Vec<String> = [
            ("dirty", self.dirty),
            ("slide", self.slide.as_ref().is_some_and(|s| s.heading().is_some())),
            ("overview", self.over_moving()),
            ("starting", self.starting.is_some()),
            ("fan", self.dock.ends.tiles.moving()),
            ("arcs", !self.lent && self.lingering > 0),
            ("unpainted", self.unpainted),
            ("settling", self.settling()),
            ("ticking", self.ticking > 1),
            ("waving", self.waving()),
            ("levels", self.levels.iter().any(|l| l.moving())),
            ("cpu or memory", self.cpu.moving() || self.memory.moving() || self.graphics.moving()),
            ("dock", self.dock.springs().into_iter().any(|s| s.moving())),
            ("menu", self.menu.springs().into_iter().any(|s| s.moving())),
            ("glance", self.glance.springs().into_iter().any(|s| s.moving())),
            ("slots", self.slots.iter().flat_map(|s| [&s.there, &s.size, &s.shift]).any(|s| s.moving())),
            ("style", self.style.springs().into_iter().any(|s| s.moving())),
            ("music", self.music_in.moving()),
            ("a pulled notification", self.whole.flick.as_ref().is_some_and(|f| f.x.moving())),
            ("diary", self.diary.springs().into_iter().any(|s| s.moving())),
        ]
        .into_iter()
        .filter(|w| w.1)
        .map(|w| w.0.to_owned())
        .collect();
        all.extend(self.swaps.iter().filter(|s| s.1.t.moving()).map(|s| format!("words {}", s.0)));
        all.extend(self.anims.iter().filter(|a| a.1.moving()).map(|a| format!("{:?}", a.0)));
        all.join(", ")
    }
    /// Nothing but the bars moves, and those Windows moves for us: no new picture is needed.
    pub fn swaying(&self) -> bool {
        let still =
            !self.cpu.moving() && !self.memory.moving() && !self.graphics.moving() && self.ringing == 0 && self.titling == 0 && self.ticking == 0 && self.planner.ticking == 0;
        // A clock or title that has just begun to turn over in the last picture is counted from the next one on.
        let still = still && !self.swaps.iter().any(|(k, s)| alone(k) && s.t.moving());
        let loud = self.levels.iter().any(|l| l.moving()) || self.settling();
        // The little pictures of the looks move too, and they are painted.
        let alone = self.prefs.music.form().is_some() && !(self.looks_shown() && self.listening);
        still && loud && alone && !self.hidden && !self.unseen() && !self.lost && self.beams() && !self.busy() && !self.waving() && self.home_in.x == 0.0
    }
    /// Is the panel of the song open and still? Nothing comes to lie on it, so its spectrum and its line can be painted by themselves.
    pub(crate) fn song_alone(&self) -> bool {
        self.home_in.x == 1.0 && self.open == Some(Panel::Home) && self.diary.side.x == 0.0 && !self.song_covered()
    }
    /// Can the picture stay as it is but for the music and the two rings?
    fn is_quiet(&self) -> bool {
        let panel = self.song_alone();
        // With the song covered nothing in the panel moves with the music either.
        let covered = self.home_in.x == 1.0 && self.open == Some(Panel::Home) && self.diary.side.x == 1.0 && !self.diary.side.moving();
        // As a liquid the music moves the edge of everything, but not while the panel is out.
        let small = panel || covered || self.prefs.music != Music::Liquid && self.home_in.x == 0.0;
        // The song and the switcher come down over what stands in the bar: painted by itself, it would lie on top of them.
        let over = self.song_in.x > 0.0 || self.switch_in.x > 0.0;
        let looks = self.looks_shown() && self.listening && self.levels.iter().any(|s| s.moving());
        !self.busy() && !over && !looks && (panel || !self.waving()) && (small || !self.levels.iter().any(|s| s.moving()))
    }
    /// Let `dt` seconds pass for the bars of the music alone.
    pub fn hum(&mut self, dt: f32) {
        self.levels.iter_mut().for_each(|l| l.step(dt));
        self.sway(self.music_up());
    }
    /// Let `dt` seconds pass.
    pub fn advance(&mut self, dt: f32) {
        self.share_clocks();
        // Told to show no animations: everything is there at once, and what would go on for ever stands still.
        let clock = if self.still { 0.0 } else { dt };
        let dt = if self.still { 2.0 } else { dt };
        self.quiet = self.is_quiet();
        self.ringing = if self.cpu.moving() || self.memory.moving() || self.graphics.moving() { crate::gfx::TURNS } else { self.ringing.saturating_sub(1) };
        // While one of them turns over, and until every picture that takes a turn has it as it is.
        let turns = |keys: &[&str]| keys.iter().any(|k| self.swaps.get(k).is_some_and(|s| s.t.moving()));
        let (title, clock_turns) = (turns(&["title"]), turns(&["clock", "hours", "date"]));
        self.titling = if title { crate::gfx::TURNS } else { self.titling.saturating_sub(1) };
        self.ticking = if clock_turns { crate::gfx::TURNS } else { self.ticking.saturating_sub(1) };
        self.planner.ticking = self.planner.ticking.saturating_sub(1);
        self.unpainted = false;
        let toning = self.night.moving() || self.tint.moving();
        self.dirty = false;
        self.shifts.iter_mut().for_each(|s| _ = s.1.step(dt));
        for (h, landed) in self.fly.as_mut().map(|f| f.step(dt * self.prefs.pace)).unwrap_or_default() {
            match landed {
                fly::Landed::Out => self.shown_up(h),
                fly::Landed::Gone => fly::plain(h, false),
            }
        }
        self.falling.retain_mut(|(h, left)| {
            if *left == 0 {
                window::minimise(*h);
                return false;
            }
            *left -= 1;
            true
        });
        self.shifting.retain_mut(|(up, left)| {
            let done = *left == 0;
            if done {
                let _ = up.send(true);
            }
            *left = left.saturating_sub(1);
            !done
        });
        if let Some(to) = self.slide.as_ref().and_then(|s| s.heading()) {
            // If Windows did not go along, all of them go back.
            if let Some(d) = &self.links {
                self.along.iter_mut().filter(|s| s.1.heading().is_some_and(|h| h != to)).for_each(|s| _ = s.1.along(to, d, 0, None));
            }
        }
        self.desktop_step(dt);
        let held = self.slide.as_ref().is_some_and(|s| s.waits());
        self.along.iter_mut().for_each(|s| {
            s.1.held = held;
            s.1.step(dt);
        });
        self.flick_step(dt * self.prefs.pace);
        let landed = self.slide.as_mut().is_some_and(|s| s.heading().is_some() && !s.step(dt));
        if landed {
            // Only now may we step aside for a film over there.
            self.look_soon(0);
        }
        let pace = self.prefs.pace;
        self.over_step(dt * pace);
        let springs = [
            &mut self.tint,
            &mut self.night,
            &mut self.glass,
            &mut self.pill_w,
            &mut self.pill_d,
            &mut self.quick_w,
            &mut self.quick_d,
            &mut self.start_w,
            &mut self.start_d,
            &mut self.dock_d,
            &mut self.level_d,
            &mut self.bar_in,
            &mut self.rise,
            &mut self.page_in,
            &mut self.page_up,
            &mut self.stretch,
            &mut self.vitals.flow,
            &mut self.current.warming,
            &mut self.tab,
            &mut self.cover_in,
            &mut self.month_in,
            &mut self.cpu,
            &mut self.memory,
            &mut self.graphics,
            &mut self.side,
            &mut self.home_in,
            &mut self.song_in,
            &mut self.quick_in,
            &mut self.start_in,
            &mut self.switch_in,
            &mut self.news_in,
            &mut self.lead,
            &mut self.trail,
            &mut self.shown_volume,
            &mut self.shown_light,
            &mut self.scroll,
            &mut self.sheet.coming,
            &mut self.sheet.turn,
            &mut self.sheet.scroll,
            &mut self.planner.turn,
            &mut self.planner.scroll,
            &mut self.ending.coming,
            &mut self.ending.light,
            &mut self.swelling,
        ];
        for s in springs
            .into_iter()
            .chain(self.diary.springs_mut())
            .chain(self.dock.springs_mut())
            .chain(self.menu.springs_mut())
            .chain(self.glance.springs_mut())
            .chain(self.slots.iter_mut().flat_map(|s| [&mut s.there, &mut s.size, &mut s.shift]))
            .chain(self.style.springs_mut())
            .chain(self.swaps.values_mut().map(|s| &mut s.t))
            .chain(self.mark.iter_mut().flatten())
            .chain(self.anims.values_mut())
            .chain(self.planner.rows.values_mut())
        {
            s.step(dt * pace);
        }
        self.glance.rest();
        // They set out one after another, and so are told the time themselves.
        self.ends_step(dt * pace);
        // Music keeps its own time.
        for s in self.levels.iter_mut().chain([&mut self.music_in]) {
            s.step(dt);
        }
        if self.waving() {
            self.wave += clock * 5.0;
        }
        self.wander = if self.starting.is_some() { self.wander + clock } else { 0.0 };
        // The place of a pin that is pulled away stays, closed, for it may come back.
        let out = &self.dock.out;
        self.slots.retain(|s| s.there.goal > 0.0 || s.there.moving() || out.as_ref() == Some(&s.id));
        let pane = self.pane();
        self.theme = self.from.mix(&self.to, crate::motion::smooth(self.tint.x)).on_glass(&pane, self.glass.x);
        if (toning || self.toned != pane.body) && self.g.back.look() != Look::Solid {
            let _ = self.g.back.tone(&pane, self.night.x, self.theme.accent);
            self.toned = pane.body;
        }
        if self.glass.goal == 0.0 && !self.glass.moving() && self.g.back.look() != Look::Solid && !self.clear_dock() {
            // The last thin body has been shown.
            let _ = self.g.back.set(Look::Solid);
        }
        self.dock_w = self.dock_room();
        // It follows its icon while the icons grow and move.
        if self.dock.up {
            self.bud_aim();
        }
        self.bud_rest();
        self.move_over();
        if self.open != Some(Panel::Quick) && self.quick_in.x < 0.01 && self.page != Page::Main {
            // Nothing of the page is seen any more.
            (self.page, self.page_was) = (Page::Main, Page::Main);
            self.page_up.set(0.0);
        }
        // What has come to rest and may never be seen again.
        if self.anims.len() > 500 {
            self.anims.retain(|_, s| s.moving());
        }
        // Who draws the arcs changes: every picture that takes a turn has to hear of it.
        let lent = self.lends();
        if std::mem::replace(&mut self.lent, lent) != lent {
            self.ringing = crate::gfx::TURNS;
        }
    }
    /// A value that follows `goal` from one picture to the next.
    pub fn anim(&mut self, id: &Id, part: u8, goal: f32, quick: bool) -> f32 {
        let s = self.anims.entry((id.clone(), part)).or_insert_with(|| Spring::unit(goal, if quick { speed::TOUCH } else { speed::SMALL }));
        if s.goal != goal {
            s.go(goal);
            self.dirty = true;
        }
        s.x
    }
    /// Let everything arrive that is on its way.
    #[cfg(feature = "tour")]
    pub fn rest(&mut self) {
        (0..40).for_each(|_| self.advance(0.03));
    }
    pub fn touch(&mut self) {
        self.dirty = true;
    }
    /// Things have come to rest: what only stands by to be quick again goes.
    pub fn tidy(&mut self) {
        self.diary_rest();
        // Somebody who stops to read for a moment has not left: what is being looked at stays on the card, laid out and in
        // memory, and it is tidied once it has closed.
        self.rest_owed = self.open.is_some() || self.over.is_some() || self.near;
        if !self.rest_owed {
            // Those of files that were found are some megabytes; those of the apps are wanted again in a moment.
            if std::mem::take(&mut self.found_icons) {
                let apps = self.apps.apps.iter().map(|a| a.id.as_str()).chain(self.apps.pins.iter().map(String::as_str));
                let shown = self.tasks.iter().map(|t| t.id.as_str()).chain(self.slots.iter().map(|s| s.id.as_str()));
                // The page of the sound shows the programs that make it.
                let shown = shown.chain(self.sound.voices.iter().map(|v| v.exe.as_str()));
                let keep: HashSet<&str> = apps.chain(shown).collect();
                self.icons.retain(|k, _| keep.contains(k.as_str()));
                self.asked.retain(|k| keep.contains(k.as_str()));
            }
            // Once, when all is still after the start: the first page of the search has its pictures when it is first opened.
            if !self.warmed && !self.apps.apps.is_empty() {
                self.warmed = true;
                for id in self.first_page() {
                    self.want(&id);
                }
            }
            self.icons.values_mut().flatten().for_each(Kept::let_go);
            // Only what stands in the dock keeps its dressed pixels, for it is drawn again in a moment.
            let dock: HashSet<&str> = self.slots.iter().map(|s| s.id.as_str()).filter(|_| !self.icon_dress.0.plain()).collect();
            self.icons.iter_mut().filter(|i| !dock.contains(i.0.as_str())).filter_map(|i| i.1.as_mut()).for_each(Kept::undress);
            self.whole.senders.values_mut().for_each(Kept::let_go);
            self.dock.ends.let_go();
            self.papers.iter_mut().for_each(|p| p.1.let_go());
            self.tune.rest();
            self.g.rest(self.leads());
        }
    }

    // ---------------------------------------------------------------- shape

    /// As large as was chosen, or as there is room for.
    pub fn icon(&self) -> f32 {
        self.prefs.icons.min((self.dock_share() - self.dock_space()).floor()).max(6.0)
    }
    /// How much of the dock's side there is for each app in it.
    pub fn dock_share(&self) -> f32 {
        let n = self.slots.iter().filter(|s| s.there.goal > 0.0).count().max(1) as f32;
        // Some air at both ends, and room for those that grow under the pointer.
        let line = if self.slots.iter().any(|s| s.there.goal > 0.0 && stack::is_end(&s.id)) { stack::DIVIDE } else { 0.0 };
        let room = self.opening_of(self.dock_at).1 - 122.0 - line;
        room / n
    }
    pub fn dock_h(&self) -> f32 {
        style::deep_with(&self.prefs, self.icon())
    }
    pub fn dock_room(&self) -> f32 {
        let space = self.dock_space();
        let apps = self.slots.iter().map(|s| s.there.x * (s.size.x * self.icon() + space)).sum::<f32>() - space + 32.0 + 2.0 * self.dock_air();
        let apps = apps + self.dock_leads(|s| s.x);
        apps.max(EMPTY * self.dock_empty())
    }
    /// How much of the dock is empty: 1 with no place in it, and nothing once there is one.
    pub fn dock_empty(&self) -> f32 {
        1.0 - self.slots.iter().map(|s| s.there.x).fold(0.0, f32::max).min(1.0)
    }
    /// How long a page of quick settings is.
    pub fn page_h(&self, p: Page) -> f32 {
        use quick::*;
        let list = |n: usize| n.max(1) as f32 * LINE;
        TOP + END
            + match p {
                Page::Main => {
                    let light = if self.light.is_some() { SLIDE + 8.0 } else { 0.0 };
                    let papers = if self.papers.is_empty() { 0.0 } else { 80.0 };
                    let power = if self.items.battery.is_some() { POWER } else { 0.0 };
                    let warmth = self.current.warming.goal * (SLIDE + 8.0);
                    68.0 * 3.0 + 4.0 + SLIDE + light + warmth + power + papers + 12.0 + TOOL
                }
                Page::Sound => {
                    let mic = if self.sound.mic.device.is_empty() { 0.0 } else { NAME + SLIDE };
                    HEAD + list(self.sound.out.devices.len()) + 6.0 + SLIDE + mic + NAME + list(self.heard().len()) + FOOT
                }
                Page::Net => HEAD + list(self.net.networks.len().min(MOST_NETS)) + FOOT,
                Page::Blue => HEAD + list(self.net.gadgets.len().min(MOST_NETS)) + FOOT,
                Page::Load => self.vitals.deep(),
                Page::Power => self.power_deep(),
                Page::Weather => self.weather_deep(),
                Page::Tray => HEAD + self.whole.icons(false).len().div_ceil(crate::view::PER_ROW).max(1) as f32 * 56.0 + TIP,
                Page::News => HEAD + SET * if self.prefs.quiet { 2.0 } else { 1.0 } + 6.0 + self.news_deep(),
                Page::Look | Page::Bar | Page::Dock | Page::Calendar | Page::Search | Page::Notes | Page::Desks | Page::Titles | Page::About => self.settings_h(p),
            }
    }
    pub fn quick_h(&self) -> f32 {
        self.page_h(self.page).min(self.page_most())
    }
    /// As deep as a page may be: it stays clear of the far side of the screen.
    pub fn page_most(&self) -> f32 {
        if self.bar_at.upright() {
            self.g.h - 2.0 * self.prefs.frame - 60.0
        } else {
            // A dock across from the bar has its own air as well, or a slit of the wallpaper shows between the two.
            let dock = if self.dock_at == self.bar_at.across() { self.dock_lift_goal() + self.dock_h() + 14.0 } else { 0.0 };
            self.g.h - self.bar() - dock.max(80.0)
        }
    }
    /// The programs whose loudness can be set.
    pub fn heard(&self) -> &[sound::Voice] {
        &self.sound.voices[..self.sound.voices.len().min(quick::MOST_APPS)]
    }
    pub fn columns(&self) -> usize {
        self.prefs.columns.into()
    }
    /// The search is as wide as its grid of apps.
    pub fn start_wide(&self) -> f32 {
        self.columns() as f32 * APP_W + 2.0 * APPS_EDGE
    }
    pub fn start_h(&self) -> f32 {
        // An empty list says so.
        let list = match () {
            _ if self.clips.is_some() => self.clips_h(),
            _ if self.grid => (self.hits.len().div_ceil(self.columns()) as f32).min(MOST_ROWS) * CELL,
            _ => self.hits.len().max(1) as f32 * ROW + 4.0,
        };
        18.0 + list + FIELD
    }
    /// Send every part of the shape where it belongs now.
    pub fn settle(&mut self) {
        // The chosen day takes the place of the song.
        let beside = self.on_calendar() && self.diary.chosen.is_some();
        if beside != self.song_covered() {
            self.diary.side.go(beside as u8 as f32);
            self.hear();
        }
        let is = |p| if self.open == Some(p) { 1.0 } else { 0.0 };
        let (home, quick, start) = (is(Panel::Home), is(Panel::Quick), is(Panel::Start));
        let switch = self.whole.seen().map(|s| (s.all.clone(), s.at));
        let choosing = switch.is_some();
        // On a small screen a notification and what hangs from the middle would lie over each other: it waits for the switcher, and the song for it.
        let (wide, most) = (self.switch_w(self.whole.switch.as_ref().map_or(1, |s| s.all.len())).0, self.switch_h());
        let news = self.whole.now.is_some() && self.open.is_none() && !(choosing && self.meets_news(wide, most));
        self.last_switch = switch.or(self.last_switch.take());
        self.last_news = self.whole.now.as_ref().map(|n| n.0.clone()).or(self.last_news.take());
        self.switch_in.go(choosing as u8 as f32);
        self.news_in.go(news as u8 as f32);
        let song = self.song.is_some() && self.open.is_none() && !choosing && !(news && self.meets_news(SONG.0, SONG.1));
        self.home_in.go(home);
        let sheet = is(Panel::Sheet);
        self.sheet.coming.go(sheet);
        let session = is(Panel::Session);
        self.ending.coming.go(session);
        self.quick_in.go(quick);
        self.start_in.go(start);
        self.song_in.go(song as u8 as f32);
        // On a small screen the settings reach below the clock, and nothing else can hang from the bar there.
        let bar = self.bar_at;
        let long = bar.length(self.screen());
        let free = quick == 0.0 || long - self.prefs.frame - bar.turn(self.hung(self.page.wide()), self.quick_h()).0 - 60.0 > (long + self.island_w) / 2.0 + 12.0;
        let hover = self.hot == Some(Id::Island) && free;
        let (w, d) = if choosing {
            self.over_bar_size(self.switch_w(self.whole.switch.as_ref().map_or(1, |s| s.all.len())).0, self.switch_h())
        } else if home > 0.0 {
            let (w, h) = self.home_size();
            bar.turn(w, h)
        } else if sheet > 0.0 {
            bar.turn(self.sheet_w(), self.sheet_h())
        } else if session > 0.0 {
            bar.turn(self.session_w(), self.session_h())
        } else if song {
            self.over_bar_size(SONG.0, SONG.1)
        } else if self.style.bar == BarShape::Islands {
            // A piece by itself grows all round under the pointer, so that its words stay in the middle.
            (self.middle_long() + if hover { 10.0 } else { 0.0 }, 0.0)
        } else {
            (self.island_w + 24.0, if hover { 7.0 } else { 0.0 })
        };
        self.pill_w.go(w);
        self.pill_d.go(d);
        let end = if quick > 0.0 {
            bar.turn(self.hung(self.page.wide()), self.quick_h())
        } else if news {
            bar.turn(self.hung(NEWS.0), NEWS.1)
        } else if self.style.bar == BarShape::Islands {
            // Not longer than the piece is by now, which glides.
            (self.style.status.min(250.0).min(if self.style.last.x > 0.0 { self.style.last.x } else { 250.0 }), 0.0)
        } else {
            (250.0, 0.0)
        };
        self.quick_w.go(if end.1 > 0.0 { self.hung_along(end.0) } else { end.0 });
        if self.style.last.x == 0.0 {
            self.style.last.set(self.style.status);
        }
        self.style.last.go(self.style.status);
        self.quick_d.go(end.1);
        let search = if start > 0.0 { self.dock_at.turn(self.start_wide(), self.start_h()) } else { (self.dock_w, 0.0) };
        self.start_w.go(search.0);
        self.start_d.go(search.1);
        let wanted = match self.prefs.dock {
            Dock::Always => true,
            Dock::Free => !self.covered(),
            Dock::Touch => false,
        };
        // A panel that reaches where the dock stands sends it away, and so does a way to another side or another shape.
        let (bar_to, dock_to) = self.wanted_sides();
        self.rise.go((bar_to == self.bar_at && !self.has_to_leave()) as u8 as f32);
        self.style.framed.go((self.style.bar == BarShape::Frame && !self.has_to_leave()) as u8 as f32);
        self.style.long.go(self.prefs.dock_long as u8 as f32);
        let low = self.dock_crowded() || dock_to != self.dock_at || self.wanted_forms().1 != self.style.dock;
        // One that stands on the bar, or is going to, is away while either of them moves.
        let low = low || (dock_to == bar_to) != self.stacked() || self.stacked() && self.has_to_leave();
        // The room for windows holds such a dock too. Where the sides are still to change, it is asked for on arrival.
        if style::kept(&self.prefs) != self.kept && (self.bar_at, self.dock_at) == (bar_to, dock_to) {
            self.retake = true;
        }
        // The overview has the whole opening to itself, inside a whole frame.
        let over = self.over_up();
        let pulled = self.dock.drag.as_ref().is_some_and(|d| d.on) || self.dock.carry.as_ref().is_some_and(|c| c.inside);
        let held = self.dock.up || pulled || self.dock.call_until.is_some();
        // With nothing in it it says what goes there, once it is known that there is nothing.
        let something = !self.tasks.is_empty() || !self.apps.apps.is_empty();
        let dock = start == 0.0 && !low && !over && something && (self.near || wanted || held) && self.leaving.is_none();
        self.dock_d.go(if dock { self.dock_h() } else { 0.0 });
        // A maximised window gets the whole width; only the round corners stay. What floats stays as it is.
        let full = self.wins.iter().any(|w| w.id == self.before && w.maximised && !w.minimised && w.screen == self.monitor.id);
        self.side.go(self.side_goal(full));
        // What is shut and stays shut has no width that anybody could see, so it need not glide there. The pill also holds the music
        // apart. Three pieces are seen whether or not anything hangs on them.
        let pieces = self.style.bar == BarShape::Islands;
        let quiet = self.prefs.music.form().is_none() || self.music_in.x == 0.0;
        for (w, d, seen) in [(&mut self.start_w, &self.start_d, false), (&mut self.quick_w, &self.quick_d, false), (&mut self.pill_w, &self.pill_d, !quiet || pieces)] {
            if d.x == 0.0 && d.goal == 0.0 && !seen {
                w.set(w.goal);
            }
        }
        // A page that got shorter has less to scroll.
        let most = (self.page_h(self.page) - self.quick_h()).max(0.0);
        if self.page_up.goal > most {
            self.page_up.go(most);
        }
        self.make_way();
        self.bud_aim();
        if self.menu.up {
            self.barmenu_aim();
        }
        self.reach();
    }
    /// Take the mouse where something can be clicked, and nowhere else.
    fn reach(&mut self) {
        let k = self.monitor.scale;
        let v = self.clickable();
        let px: Vec<_> = if self.hidden || self.leaving.is_some() {
            vec![]
        } else {
            let hot = corner::boxes((self.stage.2, self.stage.3)).into_iter().zip(self.prefs.corners_hot()).filter(|c| c.1 != Hot::Nothing).map(|c| c.0);
            v.iter().map(|b| ((b.x * k) as i32, (b.y * k) as i32, (b.right() * k).ceil() as i32, (b.bottom() * k).ceil() as i32)).chain(hot).collect()
        };
        if px != self.region {
            win::touch_only(self.input, &px);
            self.region = px;
        }
    }

    /// A film or a game fills the screen, but somebody asks for us.
    pub fn unhide(&mut self) {
        if self.hidden {
            self.hidden = false;
            // Or a picture that is the same as the last would not be handed over to a window that was away.
            self.g.spoilt();
            win::show(self.show, true);
            win::show(self.input, true);
            self.hear();
        }
    }
    /// All windows, the one used last first.
    pub fn stack(&mut self) -> Vec<Window> {
        self.windows.stack()
    }
    pub fn show(&mut self, p: Option<Panel>) {
        if self.hidden || self.leaving.is_some() {
            return;
        }
        let p = if p == self.open { None } else { p };
        self.turn(p, true);
    }
    /// `back`: if everything closes, the window from before gets the keyboard again.
    pub fn turn(&mut self, p: Option<Panel>, back: bool) {
        let was = self.open;
        self.hand_back = None;
        // What was found in it is let go once all is still, not while it can still be seen going.
        self.found_icons |= was == Some(Panel::Start);
        if was == Some(Panel::Home) && p != was {
            self.planner_turn(false);
        }
        if was == Some(Panel::Quick) && p != was {
            self.diary.typing = None;
            self.news_leave();
        }
        if p != was {
            self.glance_close();
        }
        self.glance.aimed = false;
        self.open = p;
        // Nobody has used a key in it yet.
        (self.by_key, self.reach, self.reach_was) = (false, None, None);
        self.seek = None;
        self.settings.typing = false;
        self.deeds(None);
        if p.is_some() {
            // The panel gets the pointer now, and with it the end of a pull.
            self.over_let_go();
            // An icon let go over it would be far from a dock that is not there, and unpinned.
            self.drag_off();
        }
        // A menu goes with its panel, and the pictures of windows make way for whatever else comes out.
        if was == Some(Panel::Menu) && p != was || p.is_some() && p != Some(Panel::Menu) {
            self.bud_close();
        }
        if p != Some(Panel::Bar) {
            self.barmenu_close();
        }
        if was == Some(Panel::Quick) && p != was {
            // The page stays what it is until the panel has closed. Only what it asked for is not needed any more.
            self.sys.watch_sound(false);
            self.sys.watch_net(false);
            self.sys.watch_vitals(false);
            self.sys.watch_power(false);
        }
        self.song = None;
        self.armed = None;
        match p {
            Some(Panel::Start) => {
                self.clips = None;
                self.query = Field::default();
                self.scroll.set(0.0);
                self.mark = None;
                if self.start_d.x < 1.0 {
                    self.start_w.set(self.dock_w.max(200.0));
                }
                self.find();
            }
            Some(Panel::Quick) => {
                // It would lie across the panel.
                self.level_until = None;
                self.level_d.go(0.0);
                let _ = self.sys.light.send(light::Cmd::Look);
                // How long the battery lasts is new with every look at it.
                self.power_changed();
                self.sys.night(None, None, daylight::nightly(&self.prefs));
                if !self.papers_asked {
                    self.papers_asked = true;
                    self.sys.choices(4);
                }
            }
            Some(Panel::Home) => {
                self.month = 0;
                self.want_list();
                self.planner_turn(true);
                self.diary_turn(true);
            }
            Some(Panel::Sheet) => self.sheet_open(),
            Some(Panel::Session) => self.session_open(),
            Some(Panel::Menu | Panel::Bar) | None => {}
        }
        if p.is_some() && !self.discreet {
            win::focus(self.input);
        } else if was.is_some() && p.is_none() && self.over.is_none() && window::front() == self.input && window::exists(self.before) {
            if back {
                self.give_back();
            } else {
                self.hand_back = Some(Instant::now() + Duration::from_millis(2500));
            }
        }
        self.hear();
        self.settle();
    }

    /// Turn to a page. What only that page shows is only then asked for.
    fn look_at(&mut self, p: Page) {
        let seen = self.open == Some(Panel::Quick);
        if seen && p == self.page {
            return;
        }
        self.page_was = self.page;
        self.page = p;
        self.page_in.set(if seen { 0.0 } else { 1.0 });
        self.page_in.go(1.0);
        self.page_up_was = self.page_up.x;
        self.page_up.set(0.0);
        self.armed = None;
        // What was typed on the page before is over, or the next Escape would go to a field that is not there.
        (self.settings.typing, self.diary.typing) = (false, None);
        if p.setting().is_some() {
            self.settings_open();
        }
        // At once when a page is turned to, and not only with the next look at what can be seen.
        let [_, _, net, sound] = watched(true, p);
        self.sys.watch_sound(sound);
        self.sys.watch_net(net);
        if p == Page::Load {
            self.vitals.begin();
        }
        if p == Page::Weather {
            self.weather_page();
        }
        if p == Page::News {
            self.whole.unseen = 0;
            (self.whole.now, self.whole.next) = (None, None);
            self.sys.tell_others(Msg::Seen);
        } else {
            self.news_leave();
        }
        // The page of the bar shows the looks of the music moving.
        self.hear();
    }
    /// Open quick settings at a page, or close them if that page is what is shown.
    pub fn quick(&mut self, p: Page) {
        if self.open != Some(Panel::Quick) {
            self.look_at(p);
            self.show(Some(Panel::Quick));
        } else if self.page == p {
            self.show(None);
        } else {
            self.look_at(p);
            self.settle();
        }
        self.dirty = true;
    }
    /// Something was chosen. It counts at once and is written down a moment later.
    pub fn kept_chosen(&mut self) {
        if !self.echo {
            let base = std::mem::replace(&mut self.agreed, self.prefs.clone());
            if let Some(real) = &mut self.real {
                real.follow(&base, &self.prefs);
            }
            self.sys.tell_others(Msg::Prefs(Box::new((base, self.prefs.clone()))));
        }
        self.save_at = Some(Instant::now() + Duration::from_millis(600));
        self.read_clock();
        self.hear();
        self.settle();
        self.dirty = true;
    }
    /// For pictures of both. Windows itself is left as it is.
    #[cfg(feature = "tour")]
    pub fn wear(&mut self, dark: bool) {
        self.dark = dark;
        self.recolour();
    }
    fn read_clock(&mut self) {
        self.clock24 = match self.prefs.clock {
            Clock::System => ways::clock24(),
            Clock::H12 => false,
            Clock::H24 => true,
        };
        self.month_first = agenda::month_before_day(self.prefs.dated, ways::date_order().as_deref());
    }
    // ---------------------------------------------------------------- windows and apps

    /// See which windows there are and what they cover.
    pub fn look(&mut self) {
        if self.staged {
            return;
        }
        let (wins, before) = (self.windows.list(), self.before);
        self.front = window::front();
        // Nor is a panel on another screen somebody we came from.
        if !window::own(self.front) && self.front != 0 {
            // A dialog belongs to its window.
            self.before = window::lead(self.front);
        }
        // Every window has a layout of its own.
        self.ask_tongue();
        let peers = self.next_of_app(&wins, 1).is_some();
        // Most of what Windows reports changes nothing that is shown.
        let title = self.title();
        self.wins = wins;
        // For the hook, which has no time to ask.
        if self.leads() {
            crate::os::keys::peers(peers);
        }
        let theirs = !window::own(self.front) && self.front != 0;
        self.dirty |= before != self.before || title != self.title() || self.whole.switch.is_some();
        self.whole.compare(&self.wins);
        self.relay();
        self.calm();
        // The registry follows a moment after a switch, and on the way we know better.
        let (n, now) = desk::noted_now();
        self.on_desk((
            n,
            self.slide.as_ref().and_then(|s| s.heading()).or_else(|| self.over_heading()).or_else(|| self.desk_soon.filter(|d| d.1 > Instant::now()).map(|d| d.0)).unwrap_or(now),
        ));
        if theirs {
            self.before_on = self.desks.1;
            self.desktop_watch();
        }
        self.over_refresh();
        let gliding = self.slide.as_ref().is_some_and(|s| s.heading().is_some());
        let full = !gliding && !self.discreet && self.over.is_none() && self.open.is_none() && self.whole.switch.is_none() && self.filled();
        if full != self.hidden {
            self.hidden = full;
            self.dirty = true;
            self.g.spoilt();
            if full {
                self.barmenu_drop();
                self.open = None;
                self.bud_drop();
                // Nobody would move it any more, and it lies above everything.
                self.shifts.clear();
                self.shifting.clear();
                self.along.clear();
                // What is on its way goes on without pictures, by the clock.
                self.desktop_unframe();
                for (h, _) in std::mem::take(&mut self.falling) {
                    window::minimise(h);
                }
                self.fly = None;
            }
            self.hear();
            win::show(self.show, !full);
            win::show(self.input, !full);
        }
        self.dock_w = self.dock_room();
        self.settle();
    }
    /// The keyboard goes back to the window it was taken from. Not to one on another desktop: Windows would follow it there, and whoever has
    /// gone to this one meant to. Then the window used last here gets it, or the desktop.
    pub(crate) fn give_back(&mut self) {
        if window::kept_here(self.before, self.before_on == self.desks.1) {
            return window::focus(self.before);
        }
        let there = self.stack().into_iter().find(|w| !w.minimised).map(|w| w.id);
        window::focus(there.unwrap_or_else(window::desktop));
    }
    /// Does something fill our screen: the window in front, or the one that did before somebody went on on another screen?
    fn filled(&mut self) -> bool {
        let fills = |h: isize| window::fullscreen(h) == Some(self.monitor.id);
        // The desktop reaches over all screens, so which one Windows gives it to says nothing about where somebody is.
        let here = !window::nowhere(self.front) && os::screen_of(self.front) == self.monitor.id;
        let film = if fills(self.front) { Some(self.front) } else { self.film.filter(|f| fills(*f) && !here) };
        self.film = film;
        film.is_some()
    }
    /// Which apps stand in the dock, from the windows there are and the pins.
    pub fn relay(&mut self) {
        let open: Vec<(String, isize)> = self.wins.iter().map(|w| (self.apps.owner(&w.app, &w.exe), w.id)).collect();
        let tasks = row(&self.apps.pins, &open, &self.tasks);
        if let Some((id, _)) = &self.starting {
            if tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                self.starting = None;
            }
        }
        self.make_room(&tasks);
        self.dirty |= tasks != self.tasks;
        self.tasks = tasks;
        for id in self.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
            self.want(&id);
        }
    }
    /// Places for the apps there are now; those that have gone keep theirs until it has closed.
    pub fn make_room(&mut self, tasks: &[App]) {
        let first = self.slots.is_empty();
        let mut old = std::mem::take(&mut self.slots);
        // The stack and the Recycle Bin stand beyond all apps.
        let ends = self.take_ends(&mut old, first);
        for t in tasks {
            let mut s = match old.iter().position(|s| s.id == t.id) {
                Some(i) => old.remove(i),
                None => {
                    let (there, size) = (Spring::unit(first as u8 as f32, 18.0), Spring::unit(1.0, speed::TOUCH));
                    Slot { id: t.id.clone(), there, size, shift: Spring::px(0.0, speed::SHAPE), at: 0 }
                }
            };
            s.there.go((self.dock.out.as_ref() != Some(&s.id)) as u8 as f32);
            self.slots.push(s);
        }
        for mut s in old {
            // Where something is about to land stays open while windows come and go.
            s.there.go((s.id == dock::carry::GAP_ID) as u8 as f32);
            s.size.go(1.0);
            let at = s.at.min(self.slots.len());
            self.slots.insert(at, s);
        }
        self.slots.extend(ends);
        for (i, s) in self.slots.iter_mut().enumerate() {
            s.at = i;
        }
    }
    fn on_desk(&mut self, d: (usize, usize)) {
        if d == self.desks {
            return;
        }
        let on = d.1 > self.desks.1;
        self.desks = d;
        if self.leads() {
            self.sys.tell_others(Msg::Desk(d.0, d.1));
        }
        // The windows that were shown are on the other desktop now.
        if self.dock.up && self.open != Some(Panel::Menu) {
            self.bud_close();
        }
        self.dirty = true;
        // The end that leads is the quicker one, so the mark stretches on its way.
        if on != (self.lead.x >= self.trail.x) {
            let (a, b) = (self.trail.x, self.lead.x);
            (self.lead, self.trail) = (Spring::unit(a, 30.0), Spring::unit(b, 17.0));
        }
        self.lead.go(d.1 as f32);
        self.trail.go(d.1 as f32);
    }
    /// Can Windows be asked about its desktops?
    pub fn has_desks(&self) -> bool {
        self.links.is_some()
    }
    /// Windows are about to go to their tiles. They wait until live pictures of them stand in their place.
    fn shift(&mut self, on: isize, moves: &[Move], up: std::sync::mpsc::Sender<bool>) {
        let busy = !self.prefs.tile || self.still || self.hidden || self.over.is_some() || self.slide.as_ref().is_some_and(|s| s.heading().is_some());
        if !busy && !self.shifts.iter().any(|s| s.0 == on) {
            // Each screen has a stage of its own.
            let screen = os::screens().into_iter().find(|s| s.id == on);
            let new = screen.and_then(|s| Shift::new((s.x, s.y, s.w, s.h), s.scale, 19.0 * self.prefs.pace, self.g.device()).ok());
            self.shifts.extend(new.map(|s| (on, s)));
        }
        let (face, skin) = if on == self.monitor.id { (self.show, self.input) } else { win::on_screen(on) };
        let still = self.stills.iter().find(|t| t.0 == on).map(|t| &t.1);
        let gone = !busy && self.shifts.iter_mut().any(|s| s.0 == on && s.1.go(moves, face, still));
        if gone {
            if let Some(f) = self.fly.as_ref().filter(|f| f.up()) {
                f.raise(self.show);
            }
            if let Some(n) = self.head_of(on) {
                self.sys.heads().one(n, Msg::Above);
            }
            if skin != 0 {
                win::raise(skin);
            }
            self.shifting.push((up, 2));
        } else {
            // Then they just jump.
            let _ = up.send(false);
        }
    }
    /// Minimise a window: it flies into the icon of its program in the dock.
    pub(crate) fn put_down(&mut self, h: isize) {
        // Into the dock of its own screen.
        if let Some(n) = self.head_of(os::screen_of(h)).filter(|_| self.leads()) {
            self.sys.heads().one(n, Msg::Small(h));
            return;
        }
        if self.discreet || self.falling.iter().any(|f| f.0 == h) {
            return;
        }
        // One on its way out of the dock goes back into it.
        if self.fly.as_mut().is_some_and(|f| f.turn(h, false)) {
            if !window::minimised(h) {
                self.falling.push((h, 2));
            }
            self.dirty = true;
            return;
        }
        let sent = !self.still && !self.hidden && self.fly_off(h).is_some();
        if !sent {
            window::minimise(h);
        }
    }
    fn fly_off(&mut self, h: isize) -> Option<()> {
        // A program of an administrator takes no orders from us: its window would stay while its picture flew away.
        let (at, all) = fly::sizes(h).filter(|_| window::takes_orders(h))?;
        self.fly_between(h, at, all, false)?;
        // Kept to come back to, for later nobody can say it as exactly.
        self.stood.retain(|s| s.0 != h && window::exists(s.0));
        self.stood.push((h, at, all, window::arranged(h)));
        fly::plain(h, true);
        win::raise(self.input);
        self.falling.push((h, 2));
        self.dirty = true;
        Some(())
    }
    /// Its picture goes out of its icon in the dock to where it will stand. None: then it just comes.
    fn fly_out(&mut self, h: isize) -> Option<()> {
        if self.still || self.hidden || self.discreet || !window::kept_here(h, true) || !window::takes_orders(h) {
            return None;
        }
        let (mut at, mut all) = window::will_stand(h)?;
        // Of one that was snapped Windows only says where it stood before that.
        if let Some(s) = self.stood.iter().find(|s| s.0 == h && (s.3 || s.2 == all)) {
            (at, all) = (s.1, s.2);
        }
        self.fly_between(h, at, all, true)?;
        fly::plain(h, true);
        win::raise(self.input);
        self.dirty = true;
        Some(())
    }
    /// Bring a window up. One that is minimised comes out of its icon in the dock, as it went in.
    pub(crate) fn bring_up(&mut self, h: isize) {
        // One that is down to show the desktop brings the others along.
        if self.desktop_wants(h) {
            return;
        }
        // One that was about to go down stays.
        self.falling.retain(|f| f.0 != h);
        if !self.pointed {
            // Asked with keys: what is typed next is meant for it, so it is there at once, with no picture on its way.
            if self.fly.as_mut().is_some_and(|f| f.end(h)) {
                fly::plain(h, false);
                self.dirty = true;
            }
            return window::show(h);
        }
        if self.fly.as_mut().is_some_and(|f| f.turn(h, true)) {
            fly::plain(h, true);
            self.dirty = true;
            return;
        }
        if !window::minimised(h) || self.fly_out(h).is_none() {
            window::show(h);
        }
    }
    /// Its picture has come out of the dock: now the window itself.
    fn shown_up(&mut self, h: isize) {
        window::show(h);
        self.look_soon(60);
        self.look_soon(260);
    }
    /// A picture of the window flies between its place and the icon of its program; `out`: out of the dock.
    fn fly_between(&mut self, h: isize, at: RECT, all: RECT, out: bool) -> Option<()> {
        let n = self.tasks.iter().position(|t| t.windows.contains(&h)).and_then(|t| self.slots.iter().position(|s| s.id == self.tasks[t].id))?;
        let (mid, size) = *self.dock_places().get(n)?;
        // Into the icon; or to where it is behind the edge, while the dock is away.
        let lift = if self.dock_d.goal > 0.0 { self.dock_lift_goal() + (self.dock_h() - size) / 2.0 } else { -size };
        let r = self.dock_at.rect(self.screen(), mid - size / 2.0, size.max(1.0), lift, size.max(1.0));
        let (k, (x, y)) = (self.monitor.scale, (self.stage.0 as f32, self.stage.1 as f32));
        let icon = [x + r.x * k, y + r.y * k, x + r.right() * k, y + r.bottom() * k].map(|v| v.round() as i32);
        if self.fly.is_none() {
            // Over all screens, for it may come from another one.
            let all = os::screens();
            let (l, t) = (all.iter().map(|s| s.x).min()?, all.iter().map(|s| s.y).min()?);
            let (r, b) = (all.iter().map(|s| s.x + s.w).max()?, all.iter().map(|s| s.y + s.h).max()?);
            self.fly = Fly::new((l, t, r - l, b - t), k, self.g.device()).ok();
        }
        let icon = RECT { left: icon[0], top: icon[1], right: icon[2], bottom: icon[3] };
        self.fly.as_mut()?.go(h, at, all, icon, out, 8.0 * k, self.show).ok()
    }
    /// The windows of the other screens go along. Before those of the main one, which has the desktops changed.
    fn glide_along(&mut self, to: usize) {
        let Some(d) = self.links.clone().filter(|_| self.many) else { return };
        for s in os::screens().into_iter().skip(1) {
            let Some(still) = self.stills.iter().find(|t| t.0 == s.id).map(|t| t.1.clone()) else { continue };
            if !self.along.iter().any(|a| a.0 == s.id) {
                let made = Slide::new((s.x, s.y, s.w, s.h), s.scale, 0, self.g.device()).ok();
                self.along.extend(made.map(|m| (s.id, m)));
            }
            let (face, skin) = win::on_screen(s.id);
            if let Some(a) = self.along.iter_mut().find(|a| a.0 == s.id) {
                a.1.pace(self.prefs.pace);
                a.1.along(to, &d, face, Some(&still));
            }
            if skin != 0 {
                win::raise(skin);
            }
        }
    }
    /// Have the wallpapers of the other screens at hand, where something may glide over them.
    pub(crate) fn stills_now(&mut self) {
        if self.leads() && self.many && (self.prefs.glide || self.prefs.tile) && !self.still {
            os::screens().iter().skip(1).for_each(|s| self.sys.still(s));
        } else {
            self.stills.clear();
        }
    }
    /// Let only the windows glide, if that is wished and can be done; or else the way Windows does it.
    pub fn go_to_desk(&mut self, to: usize) {
        if !self.leads() {
            self.sys.lead(Msg::Go(to));
            // As good as there. The next word on it comes from the one that leads.
            let (n, to) = (self.desks.0, to.min(self.desks.0.saturating_sub(1)));
            self.desk_soon = Some((to, Instant::now() + Duration::from_millis(600)));
            self.look_soon(700);
            return self.on_desk((n, to));
        }
        if self.over.is_some() {
            return self.over_leave(Some(to), None);
        }
        let (n, now) = self.desks;
        if to >= n || to == now {
            return;
        }
        // What is on its way aside or back arrives first: the windows of this desktop are not to be spoken to from another.
        self.desktop_end();
        if (self.still || self.prefs.at_once) && self.prefs.glide {
            if let Some(d) = &self.links {
                // No animations are wished: there at once.
                drop(d.switch(to));
                self.on_desk((n, to));
                self.look_soon(120);
                self.look_soon(450);
                return;
            }
        }
        if self.prefs.glide && self.slide.is_none() && self.links.is_some() {
            self.slide = Slide::new(self.stage, self.monitor.scale, self.show, self.g.device()).ok();
        }
        if self.prefs.glide && self.slide.is_some() {
            self.glide_along(to);
        }
        let pace = self.prefs.pace;
        let gliding = match (&mut self.slide, &self.links) {
            (Some(s), Some(d)) if self.prefs.glide => {
                s.pace(pace);
                s.go(to, d)
            }
            _ => false,
        };
        if gliding {
            // Coming from a film we were hidden, and nobody would move the stage.
            self.unhide();
            // The stage goes below what was put on top just now, and so must stay what feels the pointer.
            win::raise(self.input);
            self.on_desk((n, to));
        } else {
            desk::by_keys(now, to);
        }
        self.look_soon(120);
        self.look_soon(450);
    }
    fn new_desk(&mut self) {
        if self.over.is_some() {
            return self.over_add();
        }
        match &self.links {
            Some(d) => d.create(),
            None => desk::new_by_keys(),
        }
        self.look_soon(150);
        self.look_soon(600);
    }
    pub fn look_soon(&mut self, ms: u64) {
        self.look_again.push(Instant::now() + Duration::from_millis(ms));
    }
    /// Ask for an icon that is not there yet.
    pub fn want(&mut self, id: &str) {
        if !self.icons.contains_key(id) && self.asked.insert(id.into()) {
            self.sys.icon(id, (96.0 * self.monitor.scale) as i32);
        }
    }
    /// For the tour: click on something as a hand would, by way of the same events.
    #[cfg(feature = "tour")]
    pub fn poke(&mut self, id: &Id) -> bool {
        let Some(r) = self.spots.iter().rev().find(|s| s.0 == *id).map(|s| s.1) else { return false };
        let k = self.monitor.scale;
        let (x, y) = ((r.cx() * k) as i32, (r.cy() * k) as i32);
        for e in [Ev::Move(x, y), Ev::Press(Button::Left, x, y), Ev::Release(Button::Left, x, y)] {
            self.event(e);
        }
        true
    }
    /// Would the invisible window take a click here?
    #[cfg(feature = "tour")]
    pub fn takes(&self, x: f32, y: f32) -> bool {
        let k = self.monitor.scale;
        let (x, y) = ((x * k) as i32, (y * k) as i32);
        self.region.iter().any(|b| x >= b.0 && x < b.2 && y >= b.1 && y < b.3)
    }
    /// Is the title of the window in front in the bar? An upright one has no room for it.
    pub fn titles(&self) -> bool {
        self.prefs.title && !self.bar_at.upright()
    }
    pub fn title(&self) -> String {
        if self.discreet || !self.titles() {
            return String::new();
        }
        self.wins.iter().find(|w| w.id == self.before && !w.minimised).map(|w| steady(&w.title).to_string()).unwrap_or_default()
    }
    pub fn launch(&mut self, id: &str) {
        // A folder or a document brings up a window of another app, so there is none of its own to wait for.
        if self.apps.program(id).is_some() || !(crate::base::drops::is_path(id) || id.starts_with("::")) {
            self.starting = Some((id.into(), Instant::now() + Duration::from_secs(6)));
        }
        self.dirty = true;
        window::allow();
        let id = id.to_string();
        os::spawn("launch", move || {
            apps::launch(&id);
        });
    }

    // ---------------------------------------------------------------- search

    /// The apps as they stand in the grid: the pinned ones first, then all by name.
    fn grid_apps(&self) -> Vec<&apps::App> {
        let rank = |a: &apps::App| (self.apps.pins.iter().position(|p| *p == a.id).unwrap_or(usize::MAX), folded(&a.name));
        let mut all: Vec<&apps::App> = self.apps.apps.iter().collect();
        all.sort_by_cached_key(|a| rank(a));
        all
    }
    fn first_page(&self) -> Vec<String> {
        self.grid_apps().into_iter().take(MOST_ROWS as usize * self.columns()).map(|a| a.id.clone()).collect()
    }
    pub fn find(&mut self) {
        // Something was written: Space is a space until a file is chosen with the arrows again.
        self.glance.aimed = false;
        self.glance_close();
        let q = self.query.text.trim().to_string();
        self.search += 1;
        // Other words, other answers: a question that stood is taken back.
        self.armed = None;
        if self.clips.is_some() {
            return self.clips_find();
        }
        self.grid = q.is_empty();
        if self.grid {
            self.files.clear();
            self.hits = self.grid_apps().into_iter().map(|a| Hit { title: a.name.clone(), note: String::new(), what: What::App(a.id.clone()) }).collect();
            self.sel = None;
            self.mark = None;
        } else {
            if q.chars().count() >= 2 && self.prefs.files {
                // A tour asks the index nothing: the names of somebody's files are nobody's business, nor are they to come into
                // its pictures.
                if !self.discreet {
                    self.sys.find(self.search, &q);
                }
            } else {
                self.files.clear();
            }
            // Until the new answer is there, those of the old ones that would be in it as well.
            let words = q.to_lowercase();
            self.files.retain(|f| {
                let name = f.title.to_lowercase();
                words.split_whitespace().all(|w| name.contains(w))
            });
            self.rank(&q);
        }
        self.scroll.go(0.0);
        self.settle();
    }
    /// Answers that come later must not take away what somebody has moved to or is just clicking on. The best one stays the best one.
    fn keeping(&mut self, change: impl FnOnce(&mut Shell)) {
        let first = if self.grid { 0 } else { 1 };
        let at = |s: &Shell, i: usize| s.hits.get(i).map(|h| h.what.clone());
        let on = self.sel.filter(|i| *i >= first).and_then(|i| at(self, i));
        let held = if let Some(Id::Hit(i)) = self.down { Some((i, at(self, i))) } else { None };
        change(self);
        if let Some(i) = on.and_then(|w| self.hits.iter().position(|h| h.what == w)) {
            self.sel = Some(i);
        }
        if held.is_some_and(|(i, was)| at(self, i) != was) {
            self.down = None;
        }
    }
    /// What stands in a row of a list that comes from Windows and may be another one with the next word of it.
    fn in_row(&self, id: Option<&Id>) -> Option<String> {
        match *id? {
            Id::Join(i) => self.net.networks.get(i).map(|n| n.name.clone()),
            Id::Output(i) => self.sound.out.devices.get(i).map(|o| o.id.clone()),
            Id::AppMute(i) => self.sound.voices.get(i).map(|v| v.exe.clone()),
            _ => None,
        }
    }
    /// The rows change. Whatever is held or chosen by the keys there is let go if it is something else by now.
    fn rows_keep(&mut self, change: impl FnOnce(&mut Shell)) {
        let (held, chosen) = (self.in_row(self.down.as_ref()), self.in_row(self.reach.as_ref()));
        change(self);
        if held.is_some() && held != self.in_row(self.down.as_ref()) {
            self.down = None;
        }
        if chosen.is_some() && chosen != self.in_row(self.reach.as_ref()) {
            self.by_key = false;
        }
    }
    /// Best first.
    fn rank(&mut self, q: &str) {
        let asked = self.asked_of_suave(q);
        let mut found: Vec<(i32, &apps::App)> = self.apps.apps.iter().filter_map(|a| Some((score(q, &a.name)? + self.apps.pins.contains(&a.id) as i32 * 60, a))).collect();
        found.sort_by_key(|f| (-f.0, f.1.name.len()));
        found.truncate(5);
        // What is asked of Suave itself comes first, but after an app whose name fits: "Event Viewer" is not an event.
        let (mut out, rest): (Vec<_>, Vec<_>) = found.into_iter().map(|f| f.1).partition(|a| !asked.is_empty() && fits(q, &a.name));
        let app = |a: &apps::App| Hit { title: a.name.clone(), note: "App".into(), what: What::App(a.id.clone()) };
        let mut out: Vec<Hit> = out.drain(..).map(app).chain(asked).chain(rest.into_iter().map(app)).collect();
        Self::clips_offer(q, &mut out);
        out.extend(self.files.iter().take(6usize.saturating_sub(out.len())).cloned());
        let web = match address(q).filter(|_| self.prefs.web) {
            Some(u) => Some(Hit { title: q.into(), note: "Open".into(), what: What::Web(u) }),
            None => self.prefs.web_for(q).map(|u| Hit { title: q.into(), note: "Search the web".into(), what: What::Web(u) }),
        };
        out.extend(web);
        self.sel = (!out.is_empty()).then_some(0);
        self.hits = out;
        for h in self.hits.clone() {
            if let What::App(id) | What::File(id) = &h.what {
                self.want(id);
            }
        }
    }
    fn pick(&mut self, i: usize) {
        let Some(h) = self.hits.get(i).cloned() else { return };
        match h.what {
            What::Verb(v) => return self.do_verb(v),
            What::Day(day) => {
                // Over all desktops the calendar is not to be seen.
                self.over_leave(None, None);
                return self.open_calendar(Some(day));
            }
            What::History => return self.clips_open(),
            What::Clip(..) | What::ClipClear => return self.clip_pick(i),
            _ => {}
        }
        // Whatever is started may only come to the front while the keyboard is still ours to give.
        let ours = matches!(h.what, What::Copy(_) | What::Time(_) | What::Timer(_) | What::Stopwatch | What::Todo(_) | What::Event(_));
        self.turn(None, ours);
        if !ours {
            if self.over.is_some() {
                // As without the overview: what was started gets a moment to come to the front.
                self.hand_back = Some(Instant::now() + Duration::from_millis(2500));
            }
            self.over_leave(None, None);
        }
        match h.what {
            What::App(id) => self.launch(&id),
            What::File(p) => {
                window::allow();
                // Exactly this one, and not a program of the same name beside it. A drive by itself has nothing beside it.
                os::spawn("open", move || match std::path::Path::new(&p).parent() {
                    Some(_) => os::downloads::open(&p),
                    None => _ = os::open(&p),
                });
            }
            What::Web(p) => {
                window::allow();
                os::spawn("open", move || {
                    os::open(&p);
                });
            }
            What::Copy(s) | What::Time(s) => {
                clip::write(&s);
            }
            What::Verb(_) | What::Day(_) => {}
            What::Timer(secs) => self.start_timer(secs),
            What::Stopwatch => self.start_stopwatch(),
            What::History | What::Clip(..) | What::ClipClear => {}
            What::Event(text) => match self.add_event(&text) {
                Some(said) => self.say("Calendar", agenda::ADDED, "Added to your calendar", &said, 4),
                None => self.say("Calendar", agenda::ADDED, "Not added", "Give it a name: event dentist 15:00", 4),
            },
            What::Todo(text) => {
                if self.add_task(&text) {
                    self.say("To do", planner::LISTED, "Added to your list", &text, 3);
                } else {
                    self.say("To do", planner::LISTED, "The list is full", "Take some away first", 4);
                }
            }
        }
    }
    fn select(&mut self, by: i32) {
        let last = self.hits.len() as i32 - 1;
        if last < 0 {
            return;
        }
        let i = self.sel.map_or_else(|| (self.first_seen() as i32).min(last), |s| (s as i32 + by).clamp(0, last));
        if self.sel != Some(i as usize) {
            self.armed = None;
        }
        self.sel = Some(i as usize);
        if self.clips.is_some() {
            self.clips_show(i as usize);
        } else if self.grid {
            let y = (i as usize / self.columns()) as f32 * CELL;
            let (top, room) = (self.scroll.goal, MOST_ROWS * CELL);
            self.scroll.go(if y < top {
                y
            } else if y + CELL > top + room {
                y + CELL - room
            } else {
                top
            });
        }
        self.dirty = true;
    }
    /// The first app that can be seen whole: in a grid that was rolled down it is not the first of all.
    pub(crate) fn first_seen(&self) -> usize {
        // In the history that was rolled towards the older ones it is the lowest that is seen whole.
        if self.clips.is_some() {
            return (((self.scroll.goal - 1.0) / clips::CLIP_ROW).ceil().max(0.0) as usize).min(self.hits.len().saturating_sub(1));
        }
        if !self.grid || self.scroll.goal <= 0.0 {
            return 0;
        }
        (((self.scroll.goal - 1.0) / CELL).ceil() as usize * self.columns()).min(self.hits.len().saturating_sub(1))
    }
    fn most_scroll(&self) -> f32 {
        ((self.hits.len().div_ceil(self.columns()) as f32 - MOST_ROWS) * CELL).max(0.0)
    }

    // ---------------------------------------------------------------- what happens

    pub fn event(&mut self, e: Ev) {
        // What a click or the wheel asks for is watched by somebody with the mouse in the hand; what keys ask for is typed into at once.
        self.pointed = matches!(e, Ev::Release(..) | Ev::Wheel(..));
        self.take_event(e);
        self.pointed = false;
    }
    fn take_event(&mut self, e: Ev) {
        let k = self.monitor.scale;
        // Something carried into a corner and let go there was not thrown there.
        if let Ev::Over(x, y) | Ev::Dropped(x, y) = e {
            if self.corner.spent(corner::at((self.stage.2, self.stage.3), (x, y))) {
                self.corner_swells();
            }
        }
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        // What is dragged here by another program, and what was left to be pinned, is for the dock whatever else is up.
        match e {
            Ev::Carried(things) => return self.carry_begin(things),
            Ev::Over(x, y) if !self.over_up() => return self.carry_over(at(x, y)),
            Ev::Dropped(x, y) if !self.over_up() => return self.carry_drop(at(x, y)),
            Ev::Over(..) => return crate::os::drag::say(Some(crate::base::drops::Allow::Nothing)),
            Ev::Out | Ev::Dropped(..) => return self.carry_out(),
            // Before the apps are known it waits: they are asked for when they come.
            Ev::Pin if !self.apps.apps.is_empty() => return self.sys.asked(),
            _ => {}
        }
        // Before anybody takes it for their own: a corner is a corner under all desktops as well.
        match e {
            Ev::Move(x, y) => self.corner_point(Some((x, y))),
            Ev::Leave => self.corner_point(None),
            _ => {}
        }
        if self.over_event(&e) {
            return;
        }
        match e {
            Ev::Move(x, y) => self.pointer(Some(at(x, y))),
            Ev::Leave => self.pointer(None),
            Ev::Lost => {
                // Written down when we let go ourselves, and by now the next click may have begun.
                if !win::holds(self.input) {
                    self.down = None;
                    self.planner.grab = None;
                    self.planner.reflow();
                    self.diary_let_go();
                    self.dirty = true;
                    self.dock_let_go();
                    self.pull_cancel();
                    self.flick_release();
                }
            }
            Ev::Press(b, x, y) => {
                // While something is dragged nothing is pressed: one that is still carried was lost on the way.
                if self.dock.carry.as_ref().is_some_and(|c| !c.inside) {
                    self.carry_out();
                }
                // As everywhere in Windows, the other button takes a drag back.
                if b != Button::Left && self.drag_off() {
                    return self.pointer(Some(at(x, y)));
                }
                self.pointer(Some(at(x, y)));
                self.reach_off();
                self.down = self.hot.clone();
                self.dirty = true;
                win::hold(self.input);
                if let (Some(Id::Dock(app)), false) = (&self.down, self.dock.up) {
                    // Nothing comes out under a button that is held.
                    self.dock.hover = Hover::Shut(app.clone());
                }
                if b == Button::Left {
                    match self.down.clone() {
                        Some(Id::Dock(app)) => self.dock_press(&app),
                        Some(Id::Hit(k)) => self.pull_press(k),
                        Some(Id::Day(_)) => self.day_press(),
                        Some(id @ (Id::News | Id::Note(_) | Id::Stack(_))) => self.flick_press(id),
                        Some(Id::Entry(k, start)) => self.entry_press(k, start),
                        Some(Id::Task(k)) => {
                            if let Some(r) = self.spots.iter().rev().find(|s| s.0 == Id::Task(k)).map(|s| s.1) {
                                self.planner_press(k, at(x, y).1, r);
                            }
                            self.drag();
                        }
                        _ => self.drag(),
                    }
                }
            }
            Ev::Release(b, x, y) => {
                self.mouse = Some(at(x, y));
                let hit = self.under();
                let was = self.down.take();
                if matches!(was, Some(Id::Hue | Id::Slide(_))) {
                    // Not at every step of the hand.
                    self.windows_now();
                }
                win::let_go();
                self.dirty = true;
                if self.pull_release() || self.dock_drop() || self.flick_release() {
                    // The hand may have left the dock with it, and nobody else says so.
                    return self.pointer(self.mouse);
                }
                // Deeds close with a click elsewhere, which then does nothing else.
                if self.dock.deeds.is_some() && !matches!(hit, Some(Id::Deed(_))) && !matches!((b, &hit), (Button::Right, Some(Id::Hit(_)))) {
                    return self.deeds(None);
                }
                // So does the menu of the dock, and then what was clicked is done. The dock sees to it itself.
                // The card of Quick Look stands beside the files it is of, and a click on it is not elsewhere.
                if self.open == Some(Panel::Menu) && !self.on_bud() && !matches!(hit, Some(Id::Dock(_) | Id::Glance)) {
                    self.turn(None, true);
                }
                // And the menu of the bar. The click that opened it, made again, only closes it.
                let menu = (self.open == Some(Panel::Bar)).then_some(self.menu.kind);
                // The bar above it is elsewhere too.
                if menu.is_some() && !self.on_barmenu() {
                    self.turn(None, true);
                }
                // The end of a pull is no click.
                if self.diary_drop() || self.planner_drop() {
                } else if let (Some(Id::Seek), Some(v)) = (&was, self.seek.take()) {
                    if let Some(t) = &mut self.track {
                        (t.position, t.at) = (v as f64 * t.length, Instant::now());
                        let _ = self.sys.media.send(media::Cmd::Seek(t.position));
                    }
                } else if let Some(id) = was.clone().filter(|_| was == hit) {
                    match (b, id) {
                        (Button::Left, id) if !matches!(id, Id::Tray(_)) => self.act(id),
                        (Button::Right, Id::Dock(app)) => self.dock_menu(&app),
                        // Here a menu for the bar can take over: see `agenda::CLOCK_DEEDS`. Until then, a new event.
                        (Button::Right, Id::Island) => self.clock_deed(2),
                        // How long nothing is to disturb is chosen where the notifications are.
                        (Button::Right, Id::Set(Opt::Quiet, _)) if self.open != Some(Panel::Quick) || self.page != Page::News => self.quick(Page::News),
                        (Button::Right, Id::Piled(path)) => self.file_menu(&path),
                        (_, Id::Piled(_)) => {}
                        (_, Id::Dock(id)) if stack::is_end(&id) => self.end_middle(&id),
                        // The middle button: one more window.
                        (_, Id::Dock(id)) => {
                            self.dock_done(&id);
                            self.launch(&id);
                        }
                        (Button::Middle, Id::Card(h) | Id::CardClose(h)) => self.close_one(h),
                        // A notification goes without aiming at its small cross.
                        (Button::Middle, Id::News | Id::Hush | Id::Later) => self.flick_away(Id::News),
                        (Button::Middle, Id::Note(n) | Id::NoteOff(n)) => self.flick_away(Id::Note(n)),
                        (Button::Middle, Id::Stack(k) | Id::StackOff(k)) => self.flick_away(Id::Stack(k)),
                        (Button::Middle, Id::Switch(i)) => {
                            if let Some(s) = &mut self.whole.switch {
                                s.at = i;
                            }
                            self.on_key(Key::Close);
                        }
                        (Button::Right, Id::Hit(i)) => match self.hits.get(i).map(|h| h.what.clone()) {
                            Some(What::App(app)) => {
                                self.sel = Some(i);
                                self.deeds(Some(app));
                            }
                            // A file has none.
                            _ => self.deeds(None),
                        },
                        (Button::Right, Id::Card(_) | Id::CardClose(_) | Id::Row(_)) => {}
                        (Button::Right | Button::Middle, Id::Desk(_) | Id::NewDesk) => self.overview(),
                        (b, Id::Tray(i)) => self.click_tray(i, b),
                        (Button::Right, Id::Logo) if menu != Some(Kind::Mark) => self.bar_menu(Kind::Mark, barmenu::AT_MARK),
                        (Button::Right, Id::Tongue) if menu != Some(Kind::Tongues) => {
                            let along = self.mouse.map_or(0.0, |m| self.bar_at.of(self.screen(), m).0);
                            self.bar_menu(Kind::Tongues, along);
                        }
                        // As on the taskbar: the wheel pressed on the speaker is sound off and on.
                        (Button::Middle, Id::Status(Page::Sound)) if !self.discreet => self.act(Id::Mute),
                        _ => {}
                    }
                } else if let (Button::Right, None, None, Some(at)) = (b, &was, &hit, self.along_bar()) {
                    if menu != Some(Kind::Empty) {
                        self.bar_menu(Kind::Empty, at);
                    }
                } else if was.is_none() && self.open.is_some() && hit.is_none() && !self.inside() {
                    self.show(None);
                }
            }
            Ev::Wheel(d, x, y) => {
                self.mouse = Some(at(x, y));
                // One click of a wheel is 120. Touchpads send many small pieces of it: some things follow each of them, others
                // wait until they make a whole one.
                let part = d as f32 / 120.0;
                let clicks = os::keys::wheel_clicks(&mut self.wheel, d);
                match self.under() {
                    Some(Id::Status(Page::Sound) | Id::Volume | Id::Mute) => self.volume_by(part * 0.04),
                    Some(Id::Month | Id::MonthOn | Id::MonthBack | Id::MonthName | Id::ToToday | Id::Day(_) | Id::Cell(_)) => self.diary_wheel(clicks),
                    Some(Id::Entry(..) | Id::EntryOff(..) | Id::Line(_) | Id::Link(_) | Id::DayTask(_) | Id::ThisDay(..) | Id::AllDays(_) | Id::KeepIt | Id::DayClose) => {
                        self.lines_wheel(part, self.diary.most)
                    }
                    Some(Id::Warmth) => self.warmth((self.current.night.map_or(0.0, |n| n.warmth) + part * 0.05).clamp(0.0, 1.0)),
                    Some(Id::Light) => self.brightness((self.light.unwrap_or(1.0) + part * 0.05).clamp(0.0, 1.0)),
                    Some(Id::Task(_) | Id::TaskOff(_) | Id::NewTask | Id::ClearDone | Id::BringTask) => self.planner_wheel(part, clicks),
                    Some(Id::Length(_) | Id::Minus | Id::Plus | Id::Primary) if self.open == Some(Panel::Home) => self.planner_wheel(part, clicks),
                    Some(Id::Dock(app)) => self.dock_wheel(&app, clicks),
                    Some(Id::Card(_) | Id::CardClose(_)) if self.dock.shown.as_ref().is_some_and(|s| !s.menu) => {
                        let app = self.dock.shown.as_ref().map(|s| s.app.clone()).unwrap_or_default();
                        self.dock_wheel(&app, clicks);
                    }
                    Some(Id::Desk(_) | Id::NewDesk) => {
                        let (n, now) = self.desks;
                        self.go_to_desk((now as i32 - clicks).clamp(0, n as i32 - 1) as usize);
                    }
                    _ if self.open == Some(Panel::Sheet) => self.sheet_scroll(-part * 90.0),
                    _ if self.open == Some(Panel::Start) && self.clips.is_some() => {
                        // Towards the older ones, which are above.
                        self.scroll.go((self.scroll.goal + d as f32 / 120.0 * clips::CLIP_ROW).clamp(0.0, self.clips_most()));
                        self.sel = None;
                        self.dirty = true;
                    }
                    _ if self.open == Some(Panel::Start) && self.grid => {
                        let to = self.pushed(self.scroll.goal - d as f32 / 120.0 * CELL, self.most_scroll());
                        self.scroll.go(to);
                        self.sel = None;
                        self.dirty = true;
                    }
                    _ if self.open == Some(Panel::Quick) => {
                        let most = self.page_h(self.page) - self.quick_h();
                        let to = self.pushed(self.page_up.goal - d as f32 / 120.0 * 90.0, most.max(0.0));
                        self.page_up.go(to);
                        self.dirty = true;
                    }
                    _ => {}
                }
            }
            Ev::Key(k) => self.key(VIRTUAL_KEY(k)),
            Ev::Char(' ') if std::mem::take(&mut self.no_space) => {}
            Ev::Char(c) => {
                self.sheet_type(c);
                if self.open == Some(Panel::Quick) && self.settings.typing {
                    self.address_type(c);
                }
                self.planner_type(c);
                if self.open == Some(Panel::Quick) && matches!(self.page, Page::Calendar | Page::Weather) {
                    self.calendar_field(Some(c), None);
                }
                if self.open == Some(Panel::Start) && !c.is_control() {
                    self.deeds(None);
                    self.query.insert(&c.to_string());
                    self.find();
                }
            }
            Ev::Active(on) => {
                if !on && self.open.is_some() && !self.discreet {
                    self.show(None);
                }
            }
            Ev::Hotkey(Key::Search) | Ev::Show => match self.elsewhere().filter(|_| self.leads()) {
                Some(n) => _ = self.sys.heads().one(n, Msg::Key(Key::Search)),
                None => self.show(Some(Panel::Start)),
            },
            Ev::Hotkey(key) if !self.hidden => self.on_key(key),
            Ev::Hotkey(_) => {}
            Ev::Settings => {
                crate::tiles::again();
                // A keyboard may have been added.
                self.list_tongues();
                self.read_clock();
                self.monday = ways::monday();
                self.windows_dark = os::wishes().dark;
                let dark = self.wanted_dark();
                if dark != self.dark {
                    self.dark = dark;
                    self.recolour();
                }
                self.still = !os::wishes().motion;
                // The degrees may be counted another way in Windows.
                self.weather_now();
                self.choose_glass();
                if self.leads() {
                    self.paper_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(400));
                }
                // The Windows taskbar may have moved.
                // Not put off again and again by somebody who tells everybody about something all the time.
                self.recheck.get_or_insert_with(|| Instant::now() + Duration::from_millis(400));
            }
            // They come in threes, and the taskbar needs a moment to find its place.
            Ev::Display | Ev::Explorer => {
                // Another screen may have come or gone, which is nothing to us.
                let only = matches!(e, Ev::Display) && (self.renew.is_none() || self.elsewhere);
                crate::tiles::again();
                self.rebuild_soon(400);
                self.elsewhere = only;
                // It may come before Windows has put the plain table back, so once more a little later.
                self.night_look();
                self.current.look = Instant::now() + Duration::from_secs(3);
            }
            Ev::Power => self.choose_glass(),
            Ev::Battery => self.power_changed(),
            Ev::Listening => self.on_consent(),
            Ev::Asleep(on) => {
                self.over_drop();
                self.bud_drop();
                self.asleep = on;
                self.toasts_rest();
                if !on {
                    self.night_look();
                }
                self.dirty = true;
                // Over a long pause nothing is taken for granted: the next pictures are painted whole.
                self.g.spoilt();
                self.hear();
            }
            Ev::Locked(on) => {
                self.over_drop();
                self.bud_drop();
                self.locked = on;
                self.toasts_rest();
                if !on {
                    self.night_look();
                }
                self.dirty = true;
                self.g.spoilt();
                self.hear();
            }
            Ev::Quit => self.leave(),
            Ev::Restart => {
                // As it stands, without a word to anybody: in a moment we are there again.
                if self.whole.on {
                    taskbar::stay(taskbar::AGAIN);
                }
                // Without a guard it is whoever has asked who starts it again, and what is Windows' own is given back first.
                self.quit = true;
            }
            Ev::HandOver => self.hand_over(),
            Ev::End => self.quit = true,
            Ev::Carried(_) | Ev::Over(..) | Ev::Out | Ev::Dropped(..) | Ev::Pin => {}
        }
    }
    /// Is the pointer in a corner of the screen that does something? In pixels of the screen.
    fn corner_point(&mut self, at: Option<(i32, i32)>) {
        let hot = self.prefs.corners_hot();
        let on = at.filter(|_| !self.hidden && self.leaving.is_none()).and_then(|at| corner::at((self.stage.2, self.stage.3), at)).filter(|c| hot[*c] != Hot::Nothing);
        // The buttons are only asked about where it matters.
        let held = on.is_some() && self.pulled_along();
        if self.corner.moved(on, held, Instant::now()) {
            self.corner_swells();
        }
    }
    /// For a tour: draw nothing from now on, as with a film up or the screen off.
    #[cfg(feature = "tour")]
    pub fn no_frames(&mut self, on: bool) {
        self.lost = on;
        self.dirty = true;
    }
    /// A window that was moved or sized by hand has been let go, with the pointer at this place of all screens. Nothing was heard of it
    /// while that went on, and a corner it is in now was not meant.
    pub(crate) fn corner_dropped(&mut self, (x, y): (i32, i32)) {
        if self.corner.spent(corner::at((self.stage.2, self.stage.3), (x - self.stage.0, y - self.stage.1))) {
            self.corner_swells();
        }
    }
    /// Is a button of the mouse held, so that something may be on its way to the corner?
    fn pulled_along(&self) -> bool {
        self.down.is_some() || !self.discreet && [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(win::down_now)
    }
    fn corner_swells(&mut self) {
        if let Some(c) = self.corner.filling() {
            self.swelling_at = c;
        }
        self.swelling.go(self.corner.filling().is_some() as u8 as f32);
        self.dirty = true;
    }
    fn corner_tick(&mut self, now: Instant) {
        if self.corner.due().is_none_or(|t| t > now) {
            return;
        }
        let taken = self.corner.take(self.pulled_along(), now);
        self.corner_swells();
        if let Some(c) = taken {
            self.corner_does(self.prefs.corners_hot()[c]);
        }
    }
    fn corner_does(&mut self, what: Hot) {
        match what {
            Hot::Nothing => {}
            Hot::Desks => self.overview(),
            Hot::Desktop => self.show_desktop(),
            Hot::Search => self.show(Some(Panel::Start)),
            Hot::Quick => self.quick(Page::Main),
            Hot::News => self.quick(Page::News),
            Hot::Lock => self.act(Id::Lock),
        }
        self.touch();
    }
    /// Where a list that is pushed to `to` comes to stand, when it can be scrolled `most`. What is past an end only stretches it a
    /// little.
    pub fn pushed(&mut self, to: f32, most: f32) -> f32 {
        let held = to.clamp(0.0, most);
        if most > 0.5 && to != held && !self.still {
            self.stretch.set(stretched(self.stretch.x, to - held));
            self.stretch.go(0.0);
            self.dirty = true;
        }
        held
    }
    /// Something has moved under the pointer: see what is there now.
    pub(crate) fn point_again(&mut self) {
        let hot = self.under();
        if self.down.is_none() && hot != self.hot {
            self.hot = hot;
            self.dirty = true;
        }
    }
    /// How far along the bar the pointer is, if it is on the bar.
    fn along_bar(&self) -> Option<f32> {
        let (along, out) = self.bar_at.of(self.screen(), self.mouse?);
        (out < self.bar()).then_some(along)
    }
    fn under(&self) -> Option<Id> {
        let (x, y) = self.mouse?;
        self.spots.iter().rev().find(|s| s.1.has(x, y)).map(|s| s.0.clone())
    }
    fn pointer(&mut self, at: Option<(f32, f32)>) {
        // Windows also reports a pointer that stands still, when something appears under it. That is no choice.
        let moved = at.is_some() && at != self.last_at;
        self.last_at = at.or(self.last_at);
        self.dirty |= self.prefs.material == Material::LiquidGlass && self.glass.x > 0.0 && at != self.mouse;
        self.mouse = at;
        // While music plays nobody else asks for this.
        self.swell();
        if self.down.is_some() && at.is_some() {
            if matches!(self.down, Some(Id::Dock(_))) {
                return self.dock_pull();
            }
            if self.pulling() {
                return;
            }
            return self.drag();
        }
        let hot = self.under();
        if hot != self.hot {
            if let (Some(Id::Hit(i)), true) = (&hot, moved) {
                // What is under the pointer may be what was drawn before the last letter: that row may be gone.
                self.sel = Some(*i).filter(|i| *i < self.hits.len()).or(self.sel);
            } else if self.grid && moved && matches!(self.hot, Some(Id::Hit(_))) {
                self.sel = None;
            }
            let island = [&hot, &self.hot].iter().any(|h| **h == Some(Id::Island));
            if let (Some(id), true) = (&hot, moved) {
                self.session_point(&id.clone());
            }
            self.hot = hot;
            self.dirty = true;
            if island {
                self.settle();
            }
        }
        self.news_hold();
        let mut near = self.open != Some(Panel::Start) && at.is_some_and(|(x, y)| self.dock_band(x, y));
        // A dock on the bar's side waits until the pointer rests there: it is also on the way to the bar.
        if near && !self.near && self.stacked() && self.dock_d.goal == 0.0 {
            near = false;
            self.dock.knock.get_or_insert_with(|| Instant::now() + dock::KNOCK);
        } else {
            self.dock.knock = None;
        }
        if near != self.near {
            self.near = near;
            self.swell();
            self.settle();
        }
        self.bud_hover();
        if let (true, Some(Id::Piled(path))) = (moved, self.hot.clone()) {
            self.piled_point(&path);
        }
        // The arrows and the pointer choose the same line.
        if let (true, Some(Id::Row(i))) = (moved, &self.hot) {
            if self.menu.up {
                self.menu.sel = Some(*i);
            } else {
                self.dock.sel = Some(*i);
            }
        }
    }
    /// The button is held on something that can be pulled.
    fn drag(&mut self) {
        if self.flick_pull() {
            return;
        }
        if let (Some(Id::Task(_)), Some((_, y))) = (&self.down, self.mouse) {
            return self.planner_drag(y);
        }
        if self.diary_drag() {
            return;
        }
        let (Some(id), Some((x, _))) = (self.down.clone(), self.mouse) else { return };
        let Some((_, a, b)) = self.tracks.iter().find(|t| t.0 == id).cloned() else { return };
        self.pull_to(&id, ((x - a) / (b - a).max(1.0)).clamp(0.0, 1.0));
    }
    /// Something that can be pulled now stands there, from 0 to 1.
    fn pull_to(&mut self, id: &Id, v: f32) {
        match *id {
            Id::Volume => self.volume(v),
            Id::Light => self.brightness(v),
            Id::Warmth => self.warmth(v),
            Id::Seek => self.seek = Some(v),
            Id::Mic => {
                (self.sound.mic.volume, self.sound.mic.muted) = (v, false);
                let _ = self.sys.sound.send(sound::Cmd::MicVolume(v));
            }
            Id::App(i) => {
                if let Some(s) = self.sound.voices.get_mut(i) {
                    (s.volume, s.muted) = (v, false);
                    let _ = self.sys.sound.send(sound::Cmd::Voice(s.exe.clone(), v));
                }
            }
            Id::Slide(o) => self.slide_to(o, v),
            Id::Hue => self.hue_to(v),
            _ => {}
        }
        self.dirty = true;
    }
    pub fn volume(&mut self, v: f32) {
        self.sound.out.volume = v;
        self.shown_volume.go(v);
        let _ = self.sys.sound.send(sound::Cmd::Volume(v));
        self.louder();
        self.dirty = true;
    }
    /// Louder or quieter by this much. Only louder brings back a sound that was switched off.
    pub fn volume_by(&mut self, by: f32) {
        let was = self.sound.out.volume;
        let v = (was + by).clamp(0.0, 1.0);
        if by > 0.0 {
            self.sound.out.muted = false;
            return self.volume(v);
        }
        self.sound.out.volume = v;
        self.shown_volume.go(v);
        if v < was {
            let _ = self.sys.sound.send(sound::Cmd::Step(v - was));
        }
        self.louder();
        self.dirty = true;
    }
    fn brightness(&mut self, v: f32) {
        self.light = Some(v);
        self.shown_light.go(v);
        let _ = self.sys.light.send(light::Cmd::Set(v));
        self.dirty = true;
    }
    pub(crate) fn turn_month(&mut self, by: i32) {
        self.month_was = self.month;
        self.month += by;
        self.month_in.set(0.0);
        self.month_in.go(1.0);
        self.dirty = true;
    }
    /// Let the frame flow out of the picture, then end.
    fn leave(&mut self) {
        if !self.leads() {
            // All of us, or none.
            return self.sys.lead(Msg::Leave);
        }
        if !(self.handed && crate::relay::under_way()) {
            self.sys.tell_others(Msg::Leave);
        }
        self.going();
    }
    fn going(&mut self) {
        if self.handed && crate::relay::under_way() {
            // Somebody stands in for us already, and nothing is to move under that.
            self.quit = true;
        } else if self.leaving.is_none() {
            self.over_drop();
            self.bud_close();
            self.turn(None, true);
            self.leaving = Some(Instant::now() + Duration::from_millis(600));
            self.bar_in.go(0.0);
            self.settle();
        }
    }
    /// A newer version takes our place in a moment. Panels close, and it is told where bar and dock are.
    fn hand_over(&mut self) {
        if !self.whole.on || self.discreet {
            return;
        }
        self.over_drop();
        self.bud_close();
        self.turn(None, false);
        self.settle();
        let (bar, screen, k) = (self.bar_at, self.screen(), self.monitor.scale);
        let px = |r: Rect| {
            let at = |v: f32| (v * k).round() as i32;
            Some((self.stage.0 + at(r.x), self.stage.1 + at(r.y), at(r.w), at(r.h)))
        };
        let long = bar.length(screen);
        let (from, to) = if self.style.bar == crate::prefs::BarShape::Islands {
            self.pieces_along()[1]
        } else {
            (long / 2.0 - self.island_w / 2.0 - 8.0, long / 2.0 + self.island_w / 2.0 + 8.0)
        };
        let (mid, wide) = self.dock_body();
        // On the bar's side it begins where the bar ends.
        let from_edge = if self.stacked() { self.bar_goal() + 2.0 } else { 0.0 };
        let dock = self.dock_at.rect(screen, mid - wide / 2.0 - 30.0, wide + 60.0, from_edge, self.dock_lift_goal() + self.dock_h() + 6.0 - from_edge);
        // The frame at the other sides, with its round corners.
        let frame = if self.style.bar == crate::prefs::BarShape::Frame { self.side.goal } else { 0.0 };
        let more = [bar.ends().0, bar.ends().1, bar.across()]
            .into_iter()
            .filter(|_| frame > 0.5 && !self.hidden)
            .filter_map(|side| px(side.rect(screen, 0.0, side.length(screen), 0.0, frame)));
        // Only there is it deeper, and no more of the windows beside it is to stand still.
        let corner = frame + 34.0 * self.prefs.round;
        let corners = [(bar, self.bar_goal()), (bar.across(), 0.0)]
            .into_iter()
            .flat_map(|(side, out)| [0.0, long - corner].map(|a| (side, out, a)))
            .filter(|_| frame > 0.5 && !self.hidden)
            .filter_map(|(side, out, a)| px(side.rect(screen, a, corner, out, corner)));
        let more = more.chain(corners).collect();
        let room = [self.strips[0], self.strips_dock[0]].into_iter().filter(|s| s.1 > 0).collect();
        let t = self.theme;
        let parts = crate::relay::Parts {
            // Out of the way of a film there is nothing to be seen of us.
            bar: if self.hidden { None } else { px(bar.rect(screen, 0.0, long, 0.0, self.bar_goal() + 2.0)) },
            pill: px(bar.rect(screen, from, to - from, self.lift(), self.prefs.bar_height)),
            dock: if self.dock_d.goal > 0.0 && !self.hidden { px(dock) } else { None },
            more,
            room,
            body: t.body.alpha(1.0),
            text: t.text,
            accent: t.accent,
            scale: k,
        };
        self.handed = crate::relay::hand_over(&parts);
    }
    /// The new one, and can everything be seen by now? Then whoever has stood in for us can go.
    pub fn arrive(&mut self) {
        let Some((_, since)) = &self.heir else { return };
        let icons = !self.slots.is_empty() && self.slots.iter().all(|s| stack::is_end(&s.id) || self.icons.contains_key(&s.id));
        if since.elapsed() > Duration::from_millis(1500)
            || since.elapsed() > Duration::from_millis(300) && icons && self.told == (true, true) && !self.dock_d.moving() && !self.tint.moving() && !self.dirty
        {
            if let Some((heir, _)) = self.heir.take() {
                heir.seen();
            }
        }
    }
    /// Show how loud it is, unless that can be seen already.
    pub fn louder(&mut self) {
        self.sys.tell_others(Msg::Loud);
        self.show_level();
    }
    fn show_level(&mut self) {
        if self.open != Some(Panel::Quick) {
            self.level_d.go(LEVEL.0);
            self.level_until = Some(Instant::now() + Duration::from_millis(1300));
        }
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        self.no_space = false;
        // AltGr comes as Ctrl and Alt together, and makes letters.
        let (ctrl, shift) = (win::held(VK_CONTROL) && !win::held(VK_MENU), win::held(VK_SHIFT));
        if k == VK_ESCAPE && self.drag_off() {
            return;
        }
        if k == VK_ESCAPE && self.dock.deeds.is_some() {
            return self.deeds(None);
        }
        if k == VK_ESCAPE && self.glance_close() {
            return;
        }
        if k == VK_ESCAPE {
            // First what was typed into the list, then the panel.
            if self.open == Some(Panel::Home) && !self.planner.field.is_empty() {
                self.planner.field = Field::default();
                return self.touch();
            }
            if self.diary_escape() {
                return;
            }
            if self.open == Some(Panel::Quick) && self.diary.typing.is_some() {
                self.diary.typing = None;
                return self.touch();
            }
            // In the search and the list of shortcuts as well. Over all desktops Escape leads back to them at once.
            if self.open == Some(Panel::Start) && !self.query.is_empty() && !self.over_up() {
                self.query = Field::default();
                self.find();
                return self.touch();
            }
            if self.open == Some(Panel::Sheet) && !self.sheet.query.is_empty() {
                self.sheet.query = Field::default();
                return self.sheet_typed();
            }
            return self.show(None);
        }
        if self.open == Some(Panel::Menu) {
            return self.dock_key(k);
        }
        if self.open == Some(Panel::Bar) {
            return self.barmenu_key(k);
        }
        if self.open == Some(Panel::Sheet) {
            return self.sheet_key(k, ctrl, shift);
        }
        if self.open == Some(Panel::Quick) {
            return self.reach_key(k, ctrl, shift);
        }
        if self.open == Some(Panel::Home) {
            return self.planner_key(k, ctrl, shift);
        }
        if self.open == Some(Panel::Session) {
            return self.session_key(k, shift);
        }
        if self.open == Some(Panel::Start) {
            self.start_key(k, ctrl, shift);
        }
    }
    pub(crate) fn start_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        // The keys are for the search again.
        self.deeds(None);
        let step = if self.grid { self.columns() as i32 } else { 1 };
        // In the list the best answer is at the bottom, next to the field.
        let down = if self.grid { step } else { -step };
        let chosen = match k {
            VK_DOWN => Some(down),
            VK_UP => Some(-down),
            VK_LEFT if self.grid => Some(-1),
            VK_RIGHT if self.grid => Some(1),
            VK_TAB => Some(if shift { -1 } else { 1 }),
            _ => None,
        };
        match (chosen, k) {
            (Some(by), _) => {
                self.select(by);
                self.glance.aimed = true;
                self.glance_follow();
            }
            (None, VK_RETURN) => self.pick(self.sel.unwrap_or_else(|| self.first_seen())),
            // Backspace in an empty field leads back to the apps.
            (None, VK_BACK) if self.clips.is_some() && self.query.is_empty() => self.clips_close(),
            // Delete with nothing behind the caret takes the chosen one out of the history.
            (None, VK_DELETE) if !shift && self.clips.is_some() && self.query.caret == self.query.text.chars().count() && self.query.selected().is_empty() => {
                if let Some(i) = self.sel {
                    self.clip_remove(i);
                }
            }
            (None, VK_H) if ctrl && self.clips.is_none() => self.clips_open(),
            (None, VK_H) if ctrl => self.clips_close(),
            // On a file that the arrows chose it is Quick Look and no letter.
            (None, VK_SPACE) if self.glance_space() => self.no_space = true,
            _ => {
                if let Some(did) = self.query.key(k.0, ctrl, shift, Take::All, &mut clip::Shared) {
                    // Whoever moves in the field or writes means it again, and no file.
                    self.glance.aimed = false;
                    self.glance_close();
                    if did == Did::Changed {
                        self.find();
                    }
                }
            }
        }
        self.dirty = true;
    }

    pub fn act(&mut self, id: Id) {
        // What ends the session or empties the bin or the history asks for a second click.
        if matches!(id, Id::Restart | Id::Off | Id::Sleep | Id::SignOut | Id::Hibernate | Id::Reset | Id::EmptyBin | Id::ClipClear) {
            match sure(self.armed.as_ref().filter(|a| a.0 == id).map(|a| a.1), Instant::now()) {
                Sure::Ask => {
                    self.armed = Some((id, Instant::now() + ASKED));
                    return self.touch();
                }
                // Somebody who presses again and again has not read it: the wait begins anew.
                Sure::Wait => return self.armed = Some((id, Instant::now() + ASKED)),
                // A tour must not end the day of the one who watches.
                Sure::Yes if self.discreet && !matches!(id, Id::Reset | Id::ClipClear) => return self.armed = None,
                Sure::Yes => self.armed = None,
            }
        }
        let media = |c| {
            let _ = self.sys.media.send(c);
        };
        match id {
            Id::Logo => self.show(Some(Panel::Start)),
            Id::Quit => self.leave(),
            Id::ClipOff(i) => self.clip_remove(i),
            Id::ClipClear => self.clips_clear(),
            Id::ClipPage => self.settings("ms-settings:clipboard"),
            Id::Load => self.quick(Page::Load),
            Id::Weather => self.quick(Page::Weather),
            Id::TownField => self.diary.typing = Some(crate::agenda::Typing::Town),
            Id::TownPick(n) => self.town_pick(n),
            Id::TownSeek => self.town_seek(),
            Id::More if self.page == Page::Load => {
                window::allow();
                os::open_apart(os::tool("taskmgr.exe"));
                self.show(None);
            }
            Id::Island => self.show(Some(Panel::Home)),
            // The page that is up is already up; clicked in the list of the settings it does not close them.
            Id::Go(p) if p == self.page && p.setting().is_some() && self.open == Some(Panel::Quick) => {}
            Id::Status(p) | Id::Go(p) => self.quick(p),
            Id::Tray(_) => {}
            Id::News => {
                if let Some((t, _)) = self.whole.now.clone() {
                    self.answer(&t);
                }
            }
            Id::Hush => self.hush(),
            Id::Note(id) => {
                if let Some(t) = self.whole.news.iter().find(|t| t.id == id).cloned() {
                    self.show(None);
                    self.answer(&t);
                }
            }
            Id::NoteOff(id) => {
                if let Some(t) = self.whole.news.iter().find(|t| t.id == id).cloned() {
                    self.put_away(&t);
                }
            }
            Id::Stack(k) | Id::StackLess(k) => self.spread(&k),
            Id::StackOff(k) => self.put_away_pile(&k),
            Id::Clear => self.clear_news(),
            Id::Switch(i) => {
                if let Some(s) = &mut self.whole.switch {
                    s.at = i;
                    let id = s.all.get(i).map(|w| w.id);
                    self.on_key(Key::Choose);
                    self.whole.clicked = id.map(|id| (id, window::lead(window::front())));
                }
            }
            Id::Back => self.quick(Page::Main),
            Id::Sheet => self.show(Some(Panel::Sheet)),
            Id::Half(n) => self.sheet_half(n),
            Id::EditKeys => self.edit_shortcuts(),
            Id::ReloadKeys => self.reload_shortcuts(),
            Id::Do(keys) => self.sheet_do(keys),
            Id::Update => self.newer_click(),
            Id::Desk(i) => {
                self.go_to_desk(i);
            }
            Id::NewDesk => {
                self.new_desk();
            }
            Id::Card(h) => self.go_to_window(h),
            Id::CardClose(h) => self.close_one(h),
            Id::Row(row) if self.open == Some(Panel::Bar) => self.barmenu_row(row),
            Id::Row(row) => self.bud_row(row),
            Id::Tongue => self.next_tongue(),
            Id::Battery => self.quick(Page::Power),
            Id::Listening => self.quick(Page::Sound),
            Id::Deed(n) => self.deed(n),
            Id::Piled(path) => self.piled(&path),
            Id::Dock(id) if stack::is_end(&id) => self.end_click(&id),
            Id::Dock(id) => {
                self.dock_done(&id);
                // One that asks for attention: to the window that asks, wherever that is.
                if let Some(h) = self.dock.calling(&id).filter(|h| self.discreet || window::exists(*h)) {
                    return self.go_to_window(h);
                }
                let Some(t) = self.tasks.iter().find(|t| t.id == id).cloned() else { return };
                // As on the taskbar: with Shift one more window, with Ctrl and Shift as an administrator.
                if !self.discreet && win::down_now(VK_SHIFT) {
                    if win::down_now(VK_CONTROL) {
                        return self.as_admin(&id);
                    }
                    return self.launch(&id);
                }
                // A click on the app in front puts it away; with several windows it goes through them.
                let small = self.wins.iter().any(|w| w.id == self.before && w.minimised);
                match t.windows.iter().position(|w| *w == self.before).filter(|_| !small) {
                    Some(k) if t.windows.len() > 1 => self.bring_up(t.windows[(k + 1) % t.windows.len()]),
                    Some(_) => self.put_down(self.before),
                    None if t.windows.is_empty() => self.launch(&id),
                    None => {
                        // Coming from another app: the one that was used last.
                        let last = self.stack().iter().map(|w| w.id).find(|w| t.windows.contains(w)).unwrap_or(t.windows[0]);
                        self.bring_up(last);
                    }
                }
                self.look_soon(120);
            }
            Id::Previous => media(media::Cmd::Previous),
            Id::Play => {
                media(media::Cmd::Toggle);
                // Do not wait for the player to say so.
                if let Some(t) = &mut self.track {
                    (t.position, t.at) = (t.now(), Instant::now());
                    t.playing = !t.playing;
                }
                self.hear();
            }
            Id::Next => media(media::Cmd::Next),
            Id::MonthBack => self.diary_wheel(1),
            Id::MonthOn => self.diary_wheel(-1),
            Id::Month => {}
            Id::Day(_)
            | Id::MonthName
            | Id::Cell(_)
            | Id::ToToday
            | Id::DayClose
            | Id::Entry(..)
            | Id::EntryOff(..)
            | Id::ThisDay(..)
            | Id::AllDays(_)
            | Id::KeepIt
            | Id::Line(_)
            | Id::Link(_)
            | Id::DayTask(_)
            | Id::EventField
            | Id::BringBack
            | Id::SpanAdd
            | Id::Later
            | Id::NearEvent
            | Id::FeedShow(_)
            | Id::FeedColour(_)
            | Id::FeedOff(_)
            | Id::FeedField
            | Id::FeedFile
            | Id::ZoneField
            | Id::ZonePick(_)
            | Id::ZoneOff => self.diary_act(&id),
            Id::Wifi => {
                if let Some(on) = &mut self.net.wifi {
                    *on = !*on;
                    let _ = self.sys.net.send(net::Cmd::Wifi(*on));
                } else {
                    window::allow();
                    os::open_apart("ms-settings:network");
                }
            }
            Id::Bluetooth => {
                if let Some(on) = &mut self.net.bluetooth {
                    *on = !*on;
                    let _ = self.sys.net.send(net::Cmd::Bluetooth(*on));
                } else {
                    window::allow();
                    os::open_apart("ms-settings:bluetooth");
                }
            }
            Id::Dark => {
                self.dark = !self.dark;
                self.windows_dark = self.dark;
                // One that was chosen for Suave alone goes along. Where dark and light come by themselves, it holds until the next change.
                match self.prefs.mode {
                    Mode::System => {}
                    Mode::Auto => {
                        (self.prefs.held_since, self.prefs.held_dark) = (os::now(), self.dark);
                        self.items.windows_set = Some(self.dark);
                        self.kept_chosen();
                    }
                    Mode::Dark | Mode::Light => {
                        self.prefs.mode = if self.dark { Mode::Dark } else { Mode::Light };
                        self.kept_chosen();
                    }
                }
                self.recolour();
                ways::set_dark(self.dark);
            }
            Id::Mute => {
                self.sound.out.muted = !self.sound.out.muted;
                let _ = self.sys.sound.send(sound::Cmd::Mute(self.sound.out.muted));
            }
            Id::Night => self.night_click(),
            Id::PowerMode(mains, m) => self.power_mode(mains, m),
            Id::Awake => {
                self.stay_awake(!self.awake);
            }
            Id::Output(i) => {
                if let Some(d) = self.sound.out.devices.get(i) {
                    self.sound.out.device = d.id.clone();
                    let _ = self.sys.sound.send(sound::Cmd::Out(d.id.clone()));
                }
            }
            Id::MicMute => {
                self.sound.mic.muted = !self.sound.mic.muted;
                let _ = self.sys.sound.send(sound::Cmd::MicMute(self.sound.mic.muted));
            }
            Id::AppMute(i) => {
                if let Some(s) = self.sound.voices.get_mut(i) {
                    s.muted = !s.muted;
                    let _ = self.sys.sound.send(sound::Cmd::VoiceMute(s.exe.clone(), s.muted));
                }
            }
            Id::Join(i) => {
                let Some(n) = self.net.networks.get(i).cloned() else { return };
                if n.connected {
                    let _ = self.sys.net.send(net::Cmd::Leave);
                } else if n.known || !n.secure {
                    let _ = self.sys.net.send(net::Cmd::Join(n.name));
                } else {
                    // A password is Windows' business.
                    self.settings("ms-availablenetworks:");
                }
            }
            Id::Set(o, n) => self.set(o, n),
            Id::Wallpaper => self.wallpaper_hue(),
            Id::Preset(n) => self.preset(n),
            Id::SaveLook => self.save_look(),
            Id::LoadLook => self.load_look(),
            Id::Reset => self.reset(),
            Id::Own => self.settings.typing = true,
            Id::Windows => self.settings("ms-settings:"),
            Id::AllDesks => self.overview(),
            Id::More => self.settings(match self.page {
                Page::Sound => "ms-settings:sound",
                Page::Net => "ms-settings:network",
                Page::Blue => "ms-settings:bluetooth",
                Page::Power => "ms-settings:powersleep",
                Page::Weather => "https://open-meteo.com",
                Page::News => "ms-settings:notifications",
                Page::Notes => "ms-settings:notifications",
                Page::About => env!("CARGO_PKG_REPOSITORY"),
                _ => "ms-settings:",
            }),
            Id::Paper(i) => {
                if let Some((f, _)) = self.papers.get(i) {
                    self.sys.set_paper(&f.clone());
                }
            }
            // A tour must not lock the one who watches either.
            Id::Lock => {
                self.show(None);
                if !self.discreet {
                    session::lock();
                }
            }
            Id::Sleep => {
                self.show(None);
                session::sleep();
            }
            Id::Restart => {
                self.show(None);
                session::restart();
            }
            Id::Off => {
                self.show(None);
                session::shut_down();
            }
            Id::Hit(i) => self.pick(i),
            Id::Power => self.show(Some(Panel::Session)),
            Id::SignOut => {
                self.show(None);
                session::sign_out();
            }
            Id::Hibernate => {
                self.show(None);
                session::hibernate();
            }
            Id::EmptyBin => {
                self.show(None);
                self.sys.empty_bin();
            }
            Id::Pick => self.pick_colour(),
            Id::Rail(_)
            | Id::Tick
            | Id::Task(_)
            | Id::TaskOff(_)
            | Id::NewTask
            | Id::ClearDone
            | Id::BringTask
            | Id::Counting(_)
            | Id::Length(_)
            | Id::Minus
            | Id::Plus
            | Id::Longer(_)
            | Id::Primary
            | Id::Zero
            | Id::Lap => self.planner_act(&id),
            Id::Glance => {}
            Id::Volume | Id::Light | Id::Warmth | Id::Mic | Id::App(_) | Id::Slide(_) | Id::Hue | Id::Seek | Id::Field | Id::Over(_) | Id::Reach => {}
        }
        self.dirty = true;
    }

    /// Out of the way first, so that the screen is what is picked from. The keyboard goes back to whoever had it.
    fn pick_colour(&mut self) {
        self.show(None);
        if self.discreet {
            self.picking = true;
            return;
        }
        self.sys.pick(self.loupe_colours());
    }
    pub fn loupe_colours(&self) -> pick::Colours {
        let t = self.theme;
        pick::Colours { body: Colour { a: 1.0, ..t.body }, text: t.text, ring: t.higher }
    }
    fn picked(&mut self, found: pick::Picked) {
        let Some((c, copied)) = found else { return };
        let value = pick::hex(c);
        if let Some(b) = Kept::new(pick::swatch(c, (36.0 * self.monitor.scale) as u32)) {
            self.whole.senders.insert(planner::PICKED.into(), b);
        }
        let title = if copied { format!("{value} copied") } else { format!("Could not copy {value}") };
        self.say("Colour picker", planner::PICKED, &title, &format!("red {}, green {}, blue {}", c[0], c[1], c[2]), 4);
    }

    pub(crate) fn settings(&mut self, what: &'static str) {
        self.turn(None, false);
        // A tour opens nothing of Windows.
        if !self.discreet {
            window::allow();
            os::open_apart(what);
        }
    }
    /// The glass as it is now: as clear and with as deep a shadow as was chosen.
    pub fn pane(&self) -> Pane {
        let mut p = if self.prefs.material == Material::LiquidGlass { Pane::liquid(self.night.x, &self.prefs) } else { Pane::of(self.night.x, self.prefs.clear) };
        // On glass a deeper shadow than it was made with would bring out glass where there is only shadow.
        let deep = p.shade * self.prefs.shadow;
        // The same where the glass is only there for a clear dock.
        let glass = if self.clear_dock() { 1.0 } else { self.glass.x };
        p.shade = lerp(deep, deep.min(p.shade), glass);
        p
    }
    /// Glass if it was chosen and can be had. It is laid under the picture before the body gets thin, or the bare screen would
    /// flash through.
    pub fn choose_glass(&mut self) {
        let material = self.prefs.material != Material::Solid;
        // A clear dock is seen through, and what is behind it is blurred the same way; all else stays solid over it.
        let on = (material || self.clear_dock()) && plain().is_none();
        let on = on && self.g.back.tone(&self.pane(), self.night.x, self.to.accent).is_ok();
        self.glass.go((on && material) as u8 as f32);
        self.windows_now();
        self.dirty = true;
    }
    pub fn recolour(&mut self) {
        let (h, s) = self.colouring();
        self.from = self.from.mix(&self.to, crate::motion::smooth(self.tint.x));
        self.to = Theme::new(self.dark, h, s);
        self.icon_dress = (Dress::new(self.prefs.icons_look, self.dark, h, s), self.icon_dress.0);
        self.tint.set(0.0);
        self.tint.go(1.0);
        self.night.go(self.dark as u8 as f32);
        self.windows_now();
        self.dirty = true;
    }
    /// The colour under a hand that pulls at it. A change begun anew at every step would not get anywhere until the hand rests, so
    /// only a leap is one; for small steps the end of the change moves along with the hand.
    pub fn follow(&mut self, leap: bool) {
        if leap && !self.tint.moving() {
            return self.recolour();
        }
        let (h, s) = self.colouring();
        self.to = Theme::new(self.dark, h, s);
        let dress = Dress::new(self.prefs.icons_look, self.dark, h, s);
        if dress != self.icon_dress.0 {
            self.icon_dress = (dress, dress);
        }
        if !self.tint.moving() {
            // As good as there. Whatever else goes by the colour, like the glass, hears of it this way.
            self.from = self.to;
            self.windows_now();
            self.tint.set(0.98);
            self.tint.go(1.0);
        }
        self.dirty = true;
    }
    /// It goes with the thread that has asked for it, so it is always the same one.
    fn stay_awake(&mut self, on: bool) {
        if self.leads() {
            ways::stay_awake(on);
            self.sys.tell_others(Msg::Awake(on));
        } else {
            self.sys.lead(Msg::Awake(on));
        }
        self.awake = on;
    }
    /// Nobody looks: the display is off, or the session is locked.
    pub(crate) fn unseen(&self) -> bool {
        (self.asleep || self.locked) && !self.discreet
    }
    /// Not on the screen at all, so nothing needs to be drawn anew.
    pub(crate) fn hidden_or_unseen(&self) -> bool {
        self.hidden || self.unseen() || self.leaving.is_some()
    }
    /// Only the pill has something new.
    pub(crate) fn repaint_pill(&mut self) {
        (self.unpainted, self.ticking) = (true, crate::gfx::TURNS + 1);
    }
    /// Something small has changed, and the next picture paints only that.
    pub(crate) fn unpaint(&mut self) {
        self.unpainted = true;
    }
    /// Listen to the sound only while its waves can be seen.
    fn hear(&mut self) {
        self.gauges_now();
        // Nor is anything measured or looked for on behalf of a page while the screen is off.
        let seen = self.open == Some(Panel::Quick) && !self.hidden_or_unseen();
        let [vitals, power, net, sound] = watched(seen, self.page);
        self.sys.watch_vitals(vitals);
        self.sys.watch_power(power);
        self.sys.watch_net(net);
        self.sys.watch_sound(sound);
        let playing = self.track.as_ref().is_some_and(|t| t.playing);
        let song = self.open == Some(Panel::Home) && !self.song_covered();
        let on = playing && !self.hidden && !self.unseen() && (self.prefs.music != Music::Off || song || self.looks_shown());
        self.music_in.go(on as u8 as f32);
        if on != self.listening {
            self.listening = on;
            ear::from(&self.prefs.music_from);
            self.sys.listen(on);
            if !on {
                self.levels.iter_mut().for_each(|l| l.go(0.0));
            }
            // The middle one of three pieces is longer while it carries the music.
            if self.style.bar == BarShape::Islands {
                self.settle();
            }
        }
    }

    pub fn message(&mut self, m: Msg) {
        match m {
            Msg::Windows(Change::Title) if !self.titles() => return,
            Msg::Windows(Change::Title) => {
                let (now, was) = (window::caption(self.before), self.title());
                if let Some(w) = self.wins.iter_mut().find(|w| w.id == self.before) {
                    w.title = now;
                }
                // The cards of the dock say it too.
                // The piece at the start of the bar is as long as its title, and the music behind all of it begins after that.
                let longer = was != self.title() && (self.style.bar == BarShape::Islands || self.prefs.reaches());
                self.dirty |= self.dock.up || longer;
                if was != self.title() {
                    // One more than there are pictures: the next one counts it down before it is painted.
                    (self.unpainted, self.titling) = (true, crate::gfx::TURNS + 1);
                }
                return;
            }
            Msg::Windows(Change::Flash(h)) => return self.called(h),
            Msg::Windows(Change::Tongue) => return self.ask_tongue(),
            Msg::Windows(Change::Up(h)) => return self.desktop_came_up(h),
            Msg::Windows(Change::Dragged) => return self.corner_dropped(win::pointer()),
            Msg::Wanted(h) => self.desktop_asked(h),
            Msg::Windows(Change::Went(h)) if !self.windows.went(h) => return,
            Msg::Windows(c) => {
                // A program that opens a menu reports dozens of things. One look a moment later sees them all; the
                // second one is for the registry and Explorer, which follow later still.
                if c == Change::Front {
                    self.look();
                }
                let now = Instant::now();
                let due = |a: u64, b: u64, l: &[Instant]| l.iter().any(|t| (now + Duration::from_millis(a)..=now + Duration::from_millis(b)).contains(t));
                if !due(0, 60, &self.look_again) {
                    self.look_soon(60);
                }
                if c != Change::Moved && !due(61, 260, &self.look_again) {
                    self.look_soon(260);
                }
                return;
            }
            Msg::Apps(mut c) => {
                self.told.0 = true;
                // Suave's pins; the first time, those of Windows are taken for them.
                // While the list cannot be read, Windows' pins are shown and nothing is written.
                let first = self.dock.pins.is_none() && c.own.is_none() && !c.unread;
                let (fresh, seen) = (std::mem::take(&mut c.fresh), c.seen.take());
                let mended = self.apps.unread && !c.unread;
                self.dock.pins = self.dock.pins.take().filter(|_| !mended).or(c.own.take()).or_else(|| Some(c.pins.clone()).filter(|p| !p.is_empty() && !c.unread));
                self.apps = c;
                // A pin added a moment ago may not have been in the file yet when it was read.
                for id in self.own_pins() {
                    if !pins::has(&self.apps.gone, &id) {
                        self.apps.adopt(&id);
                    }
                }
                self.show_pins();
                if let (true, false, Some(pins)) = (first, self.discreet || !self.leads(), &self.dock.pins) {
                    apps::save_pins(pins);
                }
                // What has been pinned to the taskbar of Windows since it was last looked at joins ours, at the end. Out of habit
                // many will still do it there.
                if !self.discreet && !self.apps.unread && self.leads() {
                    let own = self.own_pins();
                    let new = fresh.iter().fold(own.clone(), |all, id| pins::pinned(&all, id, true));
                    if new != own {
                        fresh.iter().for_each(|id| self.apps.adopt(id));
                        self.dock.pins = Some(new);
                        self.show_pins();
                        self.keep_pins();
                    }
                    if let Some(seen) = seen {
                        apps::save_seen(&seen);
                    }
                }
                self.look();
                for id in self.apps.pins.clone() {
                    self.want(&id);
                }
                // What was copied has nothing to do with them.
                if self.open == Some(Panel::Start) && self.clips.is_none() {
                    let up = self.scroll.goal;
                    self.keeping(Shell::find);
                    self.scroll.go(up.min(self.most_scroll()));
                }
                // What was asked for before all was known.
                if self.leads() {
                    self.sys.asked();
                }
            }
            Msg::Asked(paths) => self.pin_asked(paths),
            Msg::Openers(endings, found) => self.openers_found(&endings, found),
            Msg::Clips(history) => self.clips_told(history),
            Msg::ClipPut(done) => self.clip_put(done),
            Msg::Icon(id, p) => {
                self.icons.insert(id, p.and_then(Kept::new));
            }
            Msg::Downloads(listing) => return self.downloads_told(listing),
            Msg::Thumb(path, at, p) => return self.thumb_told(path, at, p),
            Msg::Bin(state) => return self.bin_told(state),
            Msg::Glance(look) => return self.glance_told(*look),
            Msg::Sound(mut s) => {
                // While the hand is on it, the hand knows better than an answer that is on its way.
                match self.down {
                    Some(Id::Volume) => s.out.volume = self.sound.out.volume,
                    Some(Id::Mic) => (s.mic.volume, s.mic.muted) = (self.sound.mic.volume, self.sound.mic.muted),
                    Some(Id::App(i)) => {
                        let mine = self.sound.voices.get(i).cloned();
                        match mine.and_then(|m| Some((s.voices.iter().position(|v| v.exe == m.exe)?, m))) {
                            // Under the hand, it also keeps its place.
                            Some((k, m)) => {
                                let v = s.voices.remove(k);
                                s.voices.insert(i.min(s.voices.len()), sound::Voice { volume: m.volume, muted: m.muted, ..v });
                            }
                            // The program is gone, and so is what was held.
                            None => self.down = None,
                        }
                    }
                    _ => {}
                }
                for a in &s.voices {
                    if !self.called.contains_key(&a.exe) {
                        self.called.insert(a.exe.clone(), window::describe(&a.exe));
                    }
                }
                for exe in s.voices.iter().map(|a| a.exe.clone()).collect::<Vec<_>>() {
                    self.want(&exe);
                }
                let louder = (s.out.volume - self.sound.out.volume).abs() > 0.004 || s.out.muted != self.sound.out.muted;
                let first = self.sound.out.device.is_empty();
                self.rows_keep(|x| x.sound = s);
                self.shown_volume.go(self.sound.out.volume);
                if first {
                    self.shown_volume.set(self.sound.out.volume);
                } else if louder && self.down.is_none() && self.attended() && self.level_quiet.is_none_or(|t| t <= Instant::now()) {
                    self.show_level();
                }
                self.settle();
            }
            Msg::Jumps(app, found) => {
                // Only for the menu that asked, if it is still out.
                if self.dock.up && self.dock.shown.as_ref().is_some_and(|s| s.menu && s.app == app) {
                    self.forget_jumps();
                    self.dock.jumps = Some((app, found));
                    let files: Vec<String> = self.dock.jumps.iter().flat_map(|j| &j.1).map(|j| j.target.clone()).filter(|p| !apps::remote(p)).collect();
                    files.iter().for_each(|f| self.want(f));
                    self.settle();
                }
            }
            Msg::Prefs(p) => {
                let was = self.prefs.clone();
                self.prefs.follow(&p.0, &p.1);
                self.agreed.follow(&p.0, &p.1);
                if let Some(real) = &mut self.real {
                    real.follow(&p.0, &p.1);
                }
                if was != self.prefs {
                    self.echo = true;
                    self.apply(&was);
                    self.echo = false;
                }
            }
            Msg::Pins(pins) => {
                pins.iter().for_each(|id| self.apps.adopt(id));
                self.dock.pins = Some(pins);
                self.show_pins();
                self.relay();
                self.dock_w = self.dock_room();
                self.settle();
            }
            Msg::Joined(screen) => {
                self.failed = 0;
                self.greet(screen);
                // What came in just then may have got there before this, and be older now: once more.
                self.greeted = Some((screen, Instant::now() + Duration::from_millis(900)));
                return;
            }
            Msg::Parted(screen, well) => {
                // The next one there begins to count anew, and this is heard before its first word.
                self.planner.words.anew(screen);
                self.diary.words.anew(screen);
                // It may have been called back in the meantime, or the graphics driver was busy: then once more, and not for ever.
                self.failed = if well { 0 } else { self.failed + 1 };
                let after = if well { 50 } else { 2000 };
                if self.failed < 5 && self.heads_hold.is_none_or(|h| h <= Instant::now()) {
                    self.heads_at = Some(Instant::now() + Duration::from_millis(after));
                }
                self.along.retain(|a| os::screen_number(a.0) != screen);
                return;
            }
            Msg::Write(done) => {
                self.planner_close();
                self.diary_close();
                drop(done);
                return;
            }
            Msg::Loud => {
                self.level_quiet = Some(Instant::now() + Duration::from_millis(500));
                return;
            }
            Msg::Above => {
                if let Some(f) = self.fly.as_ref().filter(|f| f.up()) {
                    f.raise(self.show);
                    win::raise(self.input);
                }
                return;
            }
            Msg::Desk(n, now) => {
                self.desk_soon = Some((now, Instant::now() + Duration::from_millis(600)));
                self.on_desk((n, now));
            }
            Msg::Row(tasks) => {
                self.tasks = tasks;
                self.relay();
            }
            Msg::Tone(hue, strength) => {
                (self.hue, self.strength) = (hue, strength);
                self.recolour();
            }
            Msg::Still(screen, p) => {
                self.stills.retain(|s| s.0 != screen && os::screens().iter().any(|o| o.id == s.0));
                self.stills.extend(desk::still(self.g.device(), &p).map(|t| (screen, t)));
                return;
            }
            Msg::Go(to) => self.go_to_desk(to),
            Msg::Leave if self.leads() => self.leave(),
            Msg::Leave => self.going(),
            #[cfg(feature = "tour")]
            Msg::Do(f) => f(self),
            Msg::Ask(Ask::List) => return self.list_asked(),
            Msg::Ask(Ask::Diary) => return self.diary_asked(),
            Msg::List(word, base, text) => self.list_given(word, &base, &text),
            Msg::Book(word, base, text) => self.diary_given(word, &base, &text),
            Msg::Feeds(word, text) => self.feeds_given(word, &text),
            // Old by now: what was said since is on its way there, and is answered.
            Msg::Listed(heard, _) if heard != self.planner.words.said() => return,
            Msg::Listed(_, text) => self.list_read(text),
            Msg::Agenda(heard, _) if heard != self.diary.words.said() => return,
            Msg::Agenda(_, told) => self.diary_told(*told),
            Msg::Clocks(timer, watch) => self.clocks_told(timer, watch),
            Msg::Hush => self.hushed(),
            Msg::Away(Some(t)) => self.put_away(&t),
            Msg::Away(None) => self.clear_news(),
            Msg::Seen => (self.whole.unseen, self.whole.now, self.whole.next) = (0, None, None),
            Msg::Counted => self.whole.unseen = 0,
            Msg::Awake(on) if self.leads() => self.stay_awake(on),
            Msg::Awake(on) => self.awake = on,
            Msg::Desks(d) => {
                self.links = Some(d);
                // Win+Tab is ours from now on.
                self.begin_whole();
            }
            Msg::Update(step, quiet) => return self.on_newer(step, quiet),
            Msg::Ask(Ask::Newer) => return self.newer_click(),
            Msg::Setup(since) => self.on_setup(*since),
            Msg::Notes(text) => {
                text.iter().for_each(|t| crate::sys::list_is(t));
                self.list_read(text);
            }
            Msg::Diary(found) => self.diary_read(*found),
            Msg::Far(copy) => self.far_read(*copy),
            Msg::Unwritten => self.diary_unwritten(),
            Msg::NotesUnwritten => self.list_unwritten(),
            Msg::Fetched(got) => self.diary_fetched(*got),
            Msg::Zones(all) => {
                self.zones_coming = false;
                self.diary.choices = all;
                if crate::base::verbs::city(&self.query.text).is_some() {
                    self.answers_anew();
                }
                self.settle();
            }
            Msg::Chosen(path) => self.file_chosen(path),
            Msg::Picked(found) => self.picked(found),
            Msg::Hibernate(can) => {
                self.ending.hibernate = Some(can);
                self.answers_anew();
                self.settle();
            }
            Msg::Tongues(v) => self.on_tongues(v),
            Msg::Tray(v) => self.on_tray(v),
            Msg::Toast(e) => self.on_toast(e),
            Msg::Key(k) => return self.on_key(k),
            Msg::ReloadKeys => return self.reload_shortcuts(),
            Msg::KeysOpened(ok) => self.sheet.note = Some(if ok { "Save keys.toml, then press F5 to reload" } else { "Cannot open keys.toml" }.into()),
            Msg::Shortcuts(keys) => return self.shortcuts_read(keys),
            Msg::Small(h) => self.put_down(h),
            Msg::Tiled(on) => self.say_tiled(on),
            Msg::Shift(on, moves, up) => self.shift(on, &moves, up),
            Msg::Track(t) => {
                let new = t.as_ref().is_some_and(|t| t.playing && self.track.as_ref().is_some_and(|o| o.title != t.title) && !t.title.is_empty());
                let same = match (&t, &self.track) {
                    (Some(a), Some(b)) => match (&a.cover, &b.cover) {
                        (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                        (a, b) => a.is_none() && b.is_none(),
                    },
                    _ => false,
                };
                if !same {
                    self.cover_was = self.cover.take();
                    self.cover_in.set(0.0);
                    self.cover_in.go(1.0);
                    self.cover = t.as_ref().and_then(|t| t.cover.as_ref()).and_then(|c| self.g.bitmap(c));
                    self.tune.new_cover();
                }
                self.track = t;
                if self.track.is_none() {
                    self.song = None;
                }
                if new && self.open.is_none() {
                    self.song = Some(Song { until: Instant::now() + Duration::from_millis(3200) });
                }
                self.hear();
                self.settle();
            }
            Msg::Net(n) => {
                if n.online && !self.net.online {
                    self.weather.reached();
                }
                self.rows_keep(|s| s.net = n);
                self.settle();
            }
            Msg::Vitals(v) => self.vitals_told(v),
            Msg::Power(p) => self.power_told(p),
            Msg::Night(n) => self.night_told(n),
            Msg::Crowded(p) => self.crowded(p),
            Msg::Anew(d) => self.anew(d),
            Msg::Gauges(g) => self.gauges_told(g),
            Msg::Weather(about, at, got) => self.weather_told(about, at, got),
            Msg::Towns(text, got) => self.towns_told(text, got),
            // It is the light of the main screen.
            Msg::Light(_) if !self.leads() => return,
            Msg::Light(l) => {
                if self.down != Some(Id::Light) {
                    if self.light.is_none() {
                        self.shown_light.set(l.unwrap_or(1.0));
                    }
                    self.light = l;
                    self.shown_light.go(l.unwrap_or(1.0));
                }
                self.settle();
            }
            Msg::Paper(name, c) => {
                // Windows takes a moment to have it on all screens.
                // Somebody who tells everybody about something all the time does not put it off for good.
                if self.leads() {
                    self.stills_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(1500));
                }
                self.told.1 = true;
                self.paper = name;
                let (h, s) = c.map_or((self.hue, 0.25), |c| (hue(c), 1.0));
                if (h - self.hue).abs() > 0.5 || s != self.strength {
                    (self.hue, self.strength) = (h, s);
                    if self.prefs.hue.is_none() {
                        self.recolour();
                    }
                }
            }
            Msg::Choice(f, p) => {
                if let Some(b) = Kept::new(p).filter(|_| !self.papers.iter().any(|p| p.0 == f)) {
                    self.papers.push((f, b));
                }
                self.settle();
            }
            Msg::Files(n, v) => {
                if n == self.search && !self.grid && self.prefs.files {
                    self.files = v.into_iter().map(|f| Hit { note: if f.folder { "Folder" } else { "File" }.into(), title: f.name, what: What::File(f.path) }).collect();
                    let q = self.query.text.trim().to_string();
                    self.keeping(|s| s.rank(&q));
                    self.glance_follow();
                    self.settle();
                }
            }
            Msg::Bands(l) => {
                if self.listening {
                    for (s, v) in self.levels.iter_mut().zip(l) {
                        s.go(v);
                    }
                }
                return;
            }
        }
        self.dirty = true;
    }

    /// Start over a moment from now; asked again in the meantime, it is still once.
    pub fn rebuild_soon(&mut self, ms: u64) {
        self.lost |= self.g.lost();
        self.elsewhere = false;
        self.renew = Some(Instant::now() + Duration::from_millis(ms));
    }
    /// The screen has changed, or the graphics card has.
    fn rebuild(&mut self) {
        if self.leaving.is_some() {
            // No room is taken any more.
            return;
        }
        self.many = os::screens().len() > 1;
        // A screen may have come or gone.
        self.heads_at = self.leads().then(|| self.heads_hold.map_or_else(Instant::now, |h| h.max(Instant::now())));
        // One that the processor draws, because there was no graphics card for a moment, is made anew: it may be back.
        if std::mem::take(&mut self.elsewhere) && !self.lost && !self.g.lost() && !self.g.software {
            let whole = |m: &Screen| {
                self.whole.on && self.stage == (m.x, m.y, m.w, m.h) && (m.scale, &m.main) == (self.monitor.scale, &self.monitor.main) && os::screen_number(m.id) == self.number
            };
            if let Some(m) = heads::own_screen(self.beside).filter(whole) {
                // Ours is as it was. The room is looked at once more, for Windows has just handed it out anew.
                self.beats = beats(m.id);
                self.monitor = m;
                self.shifts.clear();
                self.along.clear();
                self.stills.clear();
                self.desktop_end();
                self.fly = None;
                self.recheck = Some(Instant::now() + Duration::from_millis(400));
                return self.look();
            }
        }
        self.edge = None;
        self.edge_dock = None;
        // Waited for once. After that it is only looked at now and then, or a bar beside an Explorer that hangs would stand still half of the time.
        if !edge::settle(if self.unsettled { Duration::ZERO } else { Duration::from_millis(400) }) {
            // Explorer is busy. Measured now, our own strip would count as somebody else's.
            self.unsettled = true;
            self.renew = Some(Instant::now() + Duration::from_millis(100));
            return;
        }
        self.unsettled = false;
        // While a driver restarts there may be no screen, or none that can be drawn on.
        let made = || {
            let m = heads::own_screen(self.beside)?;
            let stage = stage_of(&m);
            let (show, input) = win::pair(aside(stage)).ok()?;
            let Ok(g) = Gfx::new(os::hwnd(show), stage.2, stage.3, m.scale) else {
                win::destroy(show);
                win::destroy(input);
                return None;
            };
            Some((m, stage, show, input, g))
        };
        if self.beside.is_some() && heads::own_screen(self.beside).is_none() {
            // It is gone, or it is the main one by now, which has a head.
            self.quit = true;
            return;
        }
        let taken =
            || heads::own_screen(None).is_some_and(|s| Some(os::screen_number(s.id)).filter(|n| *n != crate::sys::LEADS).is_some_and(|n| self.sys.heads().there().contains(&n)));
        if self.leads() && self.waited < 40 && taken() {
            // Another one has it still. Measured now, the room it keeps would be missing for good. One that hangs is not waited for.
            self.waited += 1;
            self.renew = Some(Instant::now() + Duration::from_millis(50));
            return;
        }
        self.waited = 0;
        let Some((m, stage, show, input, g)) = made() else {
            self.lost = true;
            self.renew = Some(Instant::now() + Duration::from_secs(2));
            return;
        };
        self.lost = false;
        // Icons are read as large as the screen wants them.
        let same_size = m.scale == self.monitor.scale;
        let old = (std::mem::replace(&mut self.show, show), std::mem::replace(&mut self.input, input));
        // Pictures belong to the device they were made on. Those of the icons are still in memory, and as large as they were
        // wanted: they only go to the new one when next drawn, instead of letters standing there until they are read again.
        if same_size {
            self.icons.retain(|_, k| k.is_some());
            self.icons.values_mut().flatten().for_each(Kept::let_go);
            let icons = &self.icons;
            self.asked.retain(|k| icons.contains_key(k));
        } else {
            self.icons.clear();
            self.asked.clear();
        }
        self.papers.clear();
        self.papers_asked = false;
        self.clips = None;
        self.cover = self.track.as_ref().and_then(|t| t.cover.as_ref()).and_then(|c| g.bitmap(c));
        self.cover_was = None;
        self.slide = None;
        self.along.clear();
        self.stills.clear();
        self.shifts.clear();
        self.desktop_end();
        self.fly = None;
        self.over = None;
        self.bud_drop();
        self.glance = Default::default();
        self.barmenu_drop();
        self.whole.paint(&g);
        self.g = g;
        self.choose_glass();
        win::destroy(old.0);
        win::destroy(old.1);
        self.tune = Default::default();
        (self.lent, self.inked, self.lingering) = (false, false, 0);
        self.beats = beats(m.id);
        self.number = os::screen_number(m.id);
        self.monitor = m;
        self.stage = stage;
        self.region.clear();
        if self.open.is_some() {
            self.turn(None, false);
            self.hand_back = None;
        }
        self.hidden = false;
        self.dirty = true;
        self.hear();
        self.take_edge();
        win::show(self.show, true);
        win::show(self.input, true);
        self.look();
    }
    #[cfg(feature = "tour")]
    pub fn copy(&self) -> Result<crate::os::picture::Picture> {
        self.g.shown()
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    /// Give the edge back before leaving.
    pub fn close(&mut self) {
        self.over = None;
        self.bud_dark();
        // Now, for a thread that is still at it would be ended half way.
        if (self.save_at.take().is_some() || !crate::sys::settings_settled()) && !self.discreet && self.leads() {
            crate::sys::write_settings_now(&self.real.as_ref().unwrap_or(&self.prefs).text());
        }
        apps::finish_pins();
        self.planner_close();
        self.diary_close();
        self.sys.listen(false);
        if taskbar::stays().is_some() {
            // The session ends, or we begin anew: everything stays as it is.
            return;
        }
        self.items_end();
        // Not where whoever asked for it has never come: then everything is given back as always.
        if self.handed && crate::relay::under_way() {
            self.end_handed();
            return;
        }
        self.end_whole();
        self.edge = None;
        self.edge_dock = None;
        edge::settle(Duration::from_secs(2));
        if self.whole.on || !self.discreet && taskbar::hidden() {
            // It says no while Explorer hangs. Whoever ends us in the meantime is the installer, which goes on with it.
            let _ = (0..5).any(|_| taskbar::restore());
        }
        win::destroy(self.show);
        win::destroy(self.input);
    }
}

/// What is asked of the computer while a page can be seen: the processor and its like, the batteries, the networks and Bluetooth
/// devices, and how loud each program is.
fn watched(seen: bool, page: Page) -> [bool; 4] {
    [page == Page::Load, page == Page::Power, matches!(page, Page::Net | Page::Blue | Page::Power), page == Page::Sound].map(|on| on && seen)
}
/// How far a list gives, and how much of a push past its end it takes: the further it is, the less.
const GIVE: f32 = 26.0;
fn stretched(was: f32, past: f32) -> f32 {
    let taken = past * 0.15 * (1.0 - (was / GIVE).abs().min(1.0) * if was * past > 0.0 { 1.0 } else { 0.0 });
    (was + taken).clamp(-GIVE, GIVE)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_page_asks_only_while_it_can_be_seen() {
        for (page, wants) in [
            (Page::Main, [false, false, false, false]),
            (Page::Net, [false, false, true, false]),
            (Page::Blue, [false, false, true, false]),
            (Page::Power, [false, true, true, false]),
            (Page::Sound, [false, false, false, true]),
            (Page::Load, [true, false, false, false]),
        ] {
            assert_eq!(watched(true, page), wants);
            assert_eq!(watched(false, page), [false; 4]);
        }
    }
    #[test]
    fn a_strip_on_any_side_leaves_the_rest() {
        let stage = (0, 0, 1920, 1080);
        assert_eq!(without(stage, (Side::Top, 44)), (0, 44, 1920, 1036));
        assert_eq!(without(stage, (Side::Bottom, 44)), (0, 0, 1920, 1036));
        assert_eq!(without(stage, (Side::Left, 56)), (56, 0, 1864, 1080));
        assert_eq!(without(stage, (Side::Right, 56)), (0, 0, 1864, 1080));
    }
    #[test]
    fn a_double_click_never_ends_the_session() {
        let now = Instant::now();
        assert_eq!(sure(None, now), Sure::Ask);
        let until = Some(now + ASKED);
        for ms in [0, 40, 200, 500] {
            assert_eq!(sure(until, now + Duration::from_millis(ms)), Sure::Wait);
        }
        assert_eq!(sure(until, now + Duration::from_millis(1200)), Sure::Yes);
        assert_eq!(sure(until, now + ASKED), Sure::Ask);
    }
    #[test]
    fn a_list_gives_less_the_further_it_is_pushed_and_never_past_its_give() {
        let one = stretched(0.0, 90.0);
        let two = stretched(one, 90.0) - one;
        assert!(one > 10.0 && two > 0.0 && two < one);
        let far = (0..50).fold(0.0, |x, _| stretched(x, 90.0));
        assert!(far <= GIVE && far > GIVE - 1.0);
        // Pushed back the other way it goes at once.
        assert!(stretched(far, -90.0) < far - 10.0);
        assert_eq!(stretched(0.0, -1.0e6), -GIVE);
    }
}
