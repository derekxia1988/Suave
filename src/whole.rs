//! What a shell has to do when there is no other: the icons of the notification area, notifications, the switcher behind Alt+Tab, and the
//! keys that used to belong to Windows.
use crate::agenda;
use crate::base::date::Date;
use crate::base::rect::Rect;
use crate::beads::Titles;
use crate::desk::peek::Peek;
use crate::gfx::{Gfx, Kept};
use crate::motion::Spring;
use crate::os::dress::Round;
use crate::os::keys::{self, Key, Take};
use crate::os::sound;
use crate::os::toast::{self, Toast};
use crate::os::tray::{self, Click, Icon, Which};
use crate::os::window::{self, Window};
use crate::planner;
use crate::shell::barmenu::{self, Kind};
use crate::shell::{Id, Page, Panel, Shell};
use crate::sys::Msg;
use crate::win::{self, Button};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, VK_DOWN};

/// So long it says that an icon will not answer.
const READ: Duration = Duration::from_millis(5200);
/// Alt+Tab pressed and let go faster than this only changes the window; nobody has to see how.
/// The source of our own word about the tiles.
const TILED: &str = "suave:tiles";
const GLANCE: Duration = Duration::from_millis(110);
pub const NEWS: (f32, f32) = (384.0, 92.0);
pub const SWITCH_H: f32 = 142.0;
/// A notification in the list, and the air after it.
pub const CARD: f32 = crate::shell::quick::NOTE - GAP;
pub const GAP: f32 = 8.0;
/// How far each of the cards under the first one of a stack can be seen, and there are two of them at most.
pub const PEEK: f32 = 7.0;
/// The line over a stack that is spread out, with its name and what closes it.
pub const PILE_HEAD: f32 = 32.0;
/// No more than these of one app are spread out; the rest come as they are put away.
pub const MOST_SPREAD: usize = 10;
/// A card that is pulled further than this goes; one that is pulled less than the first is only clicked.
const PULL: (f32, f32) = (8.0, 84.0);
/// How far one that goes flies.
const AWAY: f32 = 440.0;
/// The live picture of the chosen window below them: how wide it may be, how high, and the air below.
const GLIMPSE: (f32, f32, f32) = (440.0, 250.0, 20.0);
/// On a screen that is less high than this there is no room for it.
const GLIMPSE_FROM: f32 = 620.0;
const CELL: f32 = 92.0;

/// The windows that can be switched to, and the one that would be chosen now.
pub struct Switch {
    pub all: Vec<Window>,
    pub at: usize,
    since: Instant,
}

/// Notifications of one app, the newest first; where they are not grouped, each one alone.
pub struct Pile {
    /// What it is told apart by from the others, also while notes come and go.
    pub key: String,
    pub notes: Vec<Toast>,
}
/// How high a pile of `n` is.
pub fn pile_h(n: usize, spread: bool) -> f32 {
    match n {
        0 | 1 => CARD,
        _ if spread => PILE_HEAD + n.min(MOST_SPREAD) as f32 * (CARD + GAP) - GAP,
        _ => CARD + PEEK * (n - 1).min(2) as f32,
    }
}
/// The list as piles, in the order of the newest of each.
pub fn piles(news: &[Toast], by_app: bool) -> Vec<Pile> {
    let mut all: Vec<Pile> = vec![];
    for t in news {
        // One that nobody has put a name to goes by where it came from.
        let key = if !by_app {
            format!("{}\u{1}{}\u{1}{}", t.id, t.at, t.title)
        } else if t.app.is_empty() {
            t.source.clone()
        } else {
            t.app.clone()
        };
        match all.iter_mut().find(|p| by_app && p.key == key) {
            Some(p) => p.notes.push(t.clone()),
            None => all.push(Pile { key, notes: vec![t.clone()] }),
        }
    }
    all
}
/// Where a card that was let go `x` from its place flies to; None: it comes back.
fn flies(x: f32) -> Option<f32> {
    (x.abs() > PULL.1).then(|| AWAY.copysign(x))
}
/// What tells one notification of the list from another.
fn mark(t: &Toast) -> (u32, i64) {
    (t.id, t.at)
}

/// A notification that is pulled to the side, or flying off.
pub struct Flick {
    pub id: Id,
    /// Where the button went down, along the screen.
    down: f32,
    pub x: Spring,
    /// The button is still held.
    held: bool,
    pulled: bool,
    gone: bool,
    /// It hung from the bar and has gone: it stays out of the way while the bar takes back what held it.
    left: bool,
}

#[derive(Default)]
pub struct Whole {
    /// Has Windows been told to step back?
    pub on: bool,
    pub tray: Vec<Icon>,
    pub pictures: HashMap<Which, ID2D1Bitmap1>,
    pub pressed: Option<(Which, Instant)>,
    /// How many icons the bar has room for, once it has been drawn.
    pub room: Option<usize>,
    pub placed: Vec<(Which, (i32, i32, i32, i32))>,
    pub news: Vec<Toast>,
    pub senders: HashMap<String, Kept>,
    /// Came since somebody last looked.
    pub unseen: usize,
    pub now: Option<(Toast, Instant)>,
    /// One that came while the pointer was on the one that hangs there: it waits, or that one would change under the hand.
    pub next: Option<Toast>,
    /// The apps whose stack is spread out in the list.
    pub spread: HashSet<String>,
    /// Those that were in the list when the pointer came onto it. Newer ones wait, so that nothing moves under the hand.
    pub held: Option<Vec<(u32, i64)>>,
    /// Where the cards of the list were drawn last.
    pub list: Rect,
    pub flick: Option<Flick>,
    pub refused: bool,
    /// A program that was here before us and never said how it wants to hear of clicks, and until when to say so.
    pub deaf: Option<(String, Instant)>,
    pub switch: Option<Switch>,
    /// The window that was clicked there, until Alt is let go, and the one that was in front right after.
    pub clicked: Option<(isize, isize)>,
    /// The live pictures of the switcher, and that they could not be had this time.
    pub stage: Option<Peek>,
    pub no_stage: bool,
}
impl Whole {
    /// When something here has to happen by itself.
    pub fn due(&self) -> impl Iterator<Item = Instant> {
        let glance = self.switch.as_ref().map(|s| s.since + GLANCE).filter(|t| *t > Instant::now());
        self.now.as_ref().map(|n| n.1).into_iter().chain(glance).chain(self.deaf.as_ref().map(|d| d.1))
    }
    /// The switcher, once it is worth looking at.
    pub fn seen(&self) -> Option<&Switch> {
        self.switch.as_ref().filter(|s| s.since.elapsed() >= GLANCE)
    }
    /// Pictures belong to the device they were made on.
    pub fn paint(&mut self, g: &Gfx) {
        self.pictures = self.tray.iter().filter_map(|i| Some((i.which.clone(), g.bitmap(i.picture.as_ref()?)?))).collect();
        // These go to the new card when they are next drawn.
        self.senders.values_mut().for_each(Kept::let_go);
    }
    /// The icons that stand in the bar, or those behind the arrow, by their place in the list. Those that were chosen for the bar but
    /// find no room there are behind the arrow too.
    pub fn icons(&self, chosen: bool) -> Vec<usize> {
        let (mut bar, others): (Vec<usize>, Vec<usize>) = (0..self.tray.len()).filter(|i| !self.tray[*i].hidden).partition(|i| self.tray[*i].chosen);
        let over = bar.split_off(bar.len().min(self.room.unwrap_or(usize::MAX)));
        if chosen {
            bar
        } else {
            over.into_iter().chain(others).collect()
        }
    }
    /// Windows that have gone can no longer be switched to.
    pub fn compare(&mut self, wins: &[Window]) {
        if let Some(s) = &mut self.switch {
            let at = s.all.get(s.at).map(|w| w.id);
            s.all.retain(|w| wins.iter().any(|n| n.id == w.id));
            s.at = s.all.iter().position(|w| Some(w.id) == at).unwrap_or(s.at.min(s.all.len().saturating_sub(1)));
            if s.all.is_empty() {
                self.switch = None;
            }
        }
    }
}

impl Shell {
    /// Take over the keys. Without the taskbar gone they stay with Windows.
    pub(crate) fn take_shortcuts(&self) {
        if self.whole.on && self.leads() {
            self.sys.take_keys(Take {
                changes: self.sheet.changes.to_vec(),
                win: true,
                desks: self.prefs.glide,
                tab: true,
                volume: true,
                overview: self.has_desks(),
                tongue: self.tongues_shown(),
                tile: self.prefs.tile,
            });
        }
    }
    pub fn begin_whole(&mut self) {
        if self.whole.on && self.leads() {
            self.take_shortcuts();
            self.snap_now();
            if !self.discreet {
                crate::os::tabs::away();
            }
            self.windows_now();
            self.tiles_now();
            crate::desk::fly::wear(Some(self.sys.small()));
            if !self.discreet {
                // What one that fell has put down comes back up.
                crate::os::spawn("away", || crate::os::away::sweep(false));
            }
        }
    }
    /// Somebody takes over in a moment: only what is in our own hands is let go. What was changed in Windows stays, and the notes of how
    /// it was as well.
    pub fn end_handed(&mut self) {
        if self.whole.on {
            keys::take(Take::default(), std::sync::Arc::new(|_| {}));
            tray::stop();
            crate::os::away::all_back();
        }
    }
    pub fn end_whole(&mut self) {
        if self.whole.on && self.leads() {
            keys::take(Take::default(), std::sync::Arc::new(|_| {}));
            tray::stop();
            toast::banners(true);
            crate::os::snap::away(false);
            crate::os::tabs::back();
            crate::desk::fly::wear(None);
            // First the tiles give back where each stood, which the windows that are still down take along; then they come up.
            crate::tiles::off();
            crate::os::away::all_back();
            crate::beads::off();
        }
    }
    /// Windows tile, or stand as they like.
    pub fn tiles_now(&self) {
        if self.whole.on && !self.discreet && self.leads() {
            let post = self.sys.shift();
            let kind = match self.prefs.tile_layout {
                crate::prefs::Layout::Spiral => crate::tile::Kind::Spiral,
                crate::prefs::Layout::Main => crate::tile::Kind::Main,
                crate::prefs::Layout::Ribbon => crate::tile::Kind::Ribbon,
            };
            let (c, part) = (self.to.accent, |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32);
            let ink = part(c.r) | part(c.g) << 8 | part(c.b) << 16;
            let wish = crate::tiles::Wish { gap: self.prefs.tile_gap, kind, ink, speed: if self.still { 0.0 } else { 19.0 * self.prefs.pace } };
            crate::tiles::wear(self.prefs.tile.then_some(wish), move |on, moves, up| post((on, moves, up)));
        }
    }
    /// The windows of other programs, as they were chosen, in the colours there are now.
    pub fn windows_now(&self) {
        if self.whole.on && !self.discreet && self.leads() {
            use crate::prefs::{Buttons, Corners};
            let p = &self.prefs;
            let (h, s) = self.colouring();
            let skin = |dark| crate::beads::skin(dark, h, s);
            let corners = match p.corners {
                Corners::Windows => None,
                Corners::Small => Some(Round::Small),
                Corners::Square => Some(Round::Square),
            };
            let beads = p.buttons == Buttons::Beads;
            // Suave is only glass where Windows has its transparency on, and then so are these.
            let titles = match p.titles {
                crate::prefs::Titles::Windows => Titles::Windows,
                _ if self.glass.goal > 0.0 => Titles::Glass,
                _ => Titles::Colour,
            };
            // The place where a window will land has Suave's colour as well.
            self.tiles_now();
            crate::beads::wear(crate::beads::Wish {
                beads,
                corners,
                line: p.window_line,
                titles,
                glass: self.glass.goal > 0.0,
                skin: skin(self.dark),
                other: skin(!self.dark),
                dark: self.dark,
                still: self.still,
            });
        }
    }
    /// The bar of snap layouts Windows lets down from the upper edge would come out from under ours.
    pub fn snap_now(&self) {
        if self.whole.on && !self.discreet && self.leads() {
            // Tiles have their places, and nothing is to be dropped anywhere else.
            let p = &self.prefs;
            crate::os::snap::gently(p.tile || p.bar_side == crate::prefs::Place::Top && !p.snap_bar);
        }
    }

    /// For a tour, whose desktop has no windows: a switcher over those of the dock.
    #[cfg(feature = "tour")]
    pub fn switch_made_up(&mut self) {
        let made = |(n, id): (usize, &crate::row::App)| Window {
            id: 0x7FF1_0000 + n as isize,
            title: self.name(&id.id),
            exe: String::new(),
            app: id.id.clone(),
            screen: self.monitor.id,
            minimised: false,
            maximised: false,
        };
        let all: Vec<Window> = self.tasks.iter().enumerate().map(made).collect();
        if !all.is_empty() {
            let since = Instant::now().checked_sub(GLANCE).unwrap_or_else(Instant::now);
            self.whole.switch = Some(Switch { at: 1.min(all.len() - 1), all, since });
            self.settle();
            self.touch();
        }
    }
    /// How wide the switcher is, and one place in it.
    pub fn switch_w(&self, n: usize) -> (f32, f32) {
        let cell = ((self.g.w - 160.0) / n.max(1) as f32).min(CELL);
        let least = if self.glimpse().is_some() { GLIMPSE.0 + 40.0 } else { 260.0 };
        ((cell * n as f32 + 40.0).max(least.min(self.g.w - 80.0)), cell)
    }
    /// How large the picture of the chosen window may be, where there is room for one.
    pub fn glimpse(&self) -> Option<(f32, f32)> {
        let high = if self.bar_at.upright() { self.g.h - 160.0 } else { self.g.h };
        (high >= GLIMPSE_FROM && self.g.w >= 700.0).then(|| (GLIMPSE.0, (high * 0.28).min(GLIMPSE.1).round()))
    }
    /// How deep the switcher is with it.
    pub fn switch_h(&self) -> f32 {
        SWITCH_H + self.glimpse().map_or(0.0, |g| g.1 + GLIMPSE.2)
    }
    /// The live pictures: made when the switcher is seen, and gone with it. `shots`: window, box on the screen, and how visible.
    pub fn glimpses(&mut self, shots: &[(isize, Rect, f32)], within: Rect) {
        if self.discreet {
            return;
        }
        if shots.is_empty() && self.whole.switch.is_none() {
            (self.whole.stage, self.whole.no_stage) = (None, false);
            return;
        }
        if self.whole.stage.is_none() && !std::mem::replace(&mut self.whole.no_stage, true) {
            self.whole.stage = Peek::new(self.stage, self.monitor.scale, self.g.device()).ok().inspect(|s| s.show(self.input));
        }
        // Those beside the chosen one are made ready, for one of them comes next.
        let near = self.whole.switch.as_ref().map_or(vec![], |s| {
            let n = s.all.len();
            [s.at, (s.at + 1) % n.max(1), (s.at + n.max(1) - 1) % n.max(1)].iter().filter_map(|i| s.all.get(*i)).filter(|w| !w.minimised).map(|w| w.id).collect()
        });
        let Some(stage) = &mut self.whole.stage else { return };
        let mut all: Vec<isize> = shots.iter().map(|s| s.0).chain(near).collect();
        all.sort_unstable();
        all.dedup();
        stage.fill(&all);
        // The stage counts in pixels.
        let k = self.monitor.scale;
        let px = |r: Rect| Rect { x: (r.x * k).round(), y: (r.y * k).round(), w: (r.w * k).round(), h: (r.h * k).round() };
        let places: Vec<(isize, Rect, f32)> = shots.iter().map(|s| (s.0, px(s.1), s.2)).collect();
        if stage.put(&places, px(within)).is_err() {
            self.whole.stage = None;
        }
    }

    pub fn whole_tick(&mut self, now: Instant) {
        if self.whole.deaf.take_if(|d| d.1 <= now).is_some() {
            self.touch();
        }
        if self.whole.now.as_ref().is_some_and(|n| n.1 <= now) {
            // Nor does it end while it waits for the switcher, unseen.
            let waits = self.whole.seen().is_some() && self.news_in.goal == 0.0;
            if waits || self.on_banner() {
                self.whole.now.as_mut().unwrap().1 = now + Duration::from_secs_f32(self.prefs.stays / 3.0);
            } else {
                self.whole.now = None;
                self.news_next();
                self.settle();
            }
        }
        if self.whole.seen().is_some() && self.switch_in.goal == 0.0 {
            self.unhide();
            // Whatever else is always on top must not lie over what feels the mouse, while what shows is seen.
            win::raise(self.show);
            win::raise(self.input);
            self.settle();
        }
    }

    pub fn on_tray(&mut self, icons: Vec<Icon>) {
        for i in &icons {
            let old = self.whole.tray.iter().find(|o| o.which == i.which);
            if old.is_none_or(|o| o.picture != i.picture) {
                match i.picture.as_ref().and_then(|p| self.g.bitmap(p)) {
                    Some(b) => self.whole.pictures.insert(i.which.clone(), b),
                    None => self.whole.pictures.remove(&i.which),
                };
            }
        }
        self.whole.tray = icons;
        let gone: Vec<Which> = self.whole.pictures.keys().filter(|k| !self.whole.tray.iter().any(|i| i.which == **k)).cloned().collect();
        gone.iter().for_each(|k| drop(self.whole.pictures.remove(k)));
        self.settle();
    }
    pub fn on_toast(&mut self, e: toast::Event) {
        match e {
            toast::Event::All(v) => {
                v.iter().for_each(|t| self.sender(t));
                // Those of our own that wait stay at the top.
                self.whole.news = self.diary.unheard.iter().cloned().chain(v).collect();
                self.whole.unseen = self.whole.unseen.min(self.whole.news.len());
                self.share_news();
                self.settle();
            }
            toast::Event::New(t) => {
                if self.leads() {
                    self.sys.tell_others(Msg::Toast(toast::Event::New(t.clone())));
                }
                self.arrived(t)
            }
            toast::Event::Refused => self.whole.refused = true,
        }
    }
    /// The others show the same list. It is put together by the one that leads, which has notifications of our own to add.
    pub fn share_news(&self) {
        if self.leads() && self.sys.heads().many() {
            self.sys.tell_others(Msg::Toast(toast::Event::All(self.whole.news.clone())));
        }
    }
    fn sender(&mut self, t: &Toast) {
        if !self.whole.senders.contains_key(&t.source) {
            if let Some(k) = t.icon.as_deref().cloned().and_then(Kept::new) {
                self.whole.senders.insert(t.source.clone(), k);
            }
        }
    }
    fn arrived(&mut self, t: Toast) {
        self.sender(&t);
        let list = self.open == Some(Panel::Quick) && self.page == Page::News;
        if list && self.whole.held.is_some() {
            // It waits until the pointer has left the list. Till then nobody has seen it.
            self.whole.unseen += 1;
            return self.settle();
        }
        if list {
            // Somebody sees it come in, so it is unread on no screen.
            self.sys.tell_others(Msg::Counted);
            return;
        }
        self.whole.unseen += 1;
        // Once is enough, and that is on the main screen.
        if self.prefs.banners && !self.prefs.quiet && self.leads() {
            if self.whole.now.is_some() && self.on_banner() {
                self.whole.next = Some(t);
            } else {
                self.hang(t);
            }
        }
        self.settle();
    }
    fn hang(&mut self, t: Toast) {
        // What was pulled on the one before is not the new one's.
        self.whole.flick.take_if(|f| f.id == Id::News);
        self.whole.now = Some((t, Instant::now() + Duration::from_secs_f32(self.prefs.stays)));
    }
    /// The pointer is on the notification that hangs there, or pulls at it.
    fn on_banner(&self) -> bool {
        matches!(self.hot, Some(Id::News | Id::Hush | Id::Later)) || self.whole.flick.as_ref().is_some_and(|f| f.id == Id::News && f.held)
    }
    /// The one that has waited behind the one that has gone.
    pub(crate) fn news_next(&mut self) {
        if let Some(t) = self.whole.next.take() {
            self.hang(t);
        }
    }
    /// What the list shows: all there are, or, while the pointer is on it, those that were there when it came.
    pub fn listed_news(&self) -> Vec<Toast> {
        let held = self.whole.held.as_ref();
        self.whole.news.iter().filter(|t| held.is_none_or(|h| h.contains(&mark(t)))).cloned().collect()
    }
    /// How high the cards of the list are, with the air after each.
    pub fn news_deep(&self) -> f32 {
        let all = piles(&self.listed_news(), self.prefs.group_news);
        if all.is_empty() {
            return CARD + GAP;
        }
        all.iter().take(crate::shell::quick::MOST_NEWS).map(|p| pile_h(p.notes.len(), self.whole.spread.contains(&p.key)) + GAP).sum()
    }
    /// The pointer has moved: does it now stand on the list, or has it left it?
    pub(crate) fn news_hold(&mut self) {
        let list = self.open == Some(Panel::Quick) && self.page == Page::News;
        let on = list && self.mouse.is_some_and(|(x, y)| self.whole.list.has(x, y));
        if on != self.whole.held.is_some() {
            self.whole.held = on.then(|| self.whole.news.iter().map(mark).collect());
            if list && !on && self.whole.unseen > 0 {
                // What has waited stands in the list now.
                self.whole.unseen = 0;
                self.sys.tell_others(Msg::Counted);
            }
            self.touch();
            self.settle();
        }
    }
    /// The list is put away: the stacks close, and nothing is held back.
    pub(crate) fn news_leave(&mut self) {
        self.whole.spread.clear();
        self.whole.held = None;
        if let Some(f) = self.whole.flick.take_if(|f| f.id != Id::News) {
            self.flick_lands(f);
        }
    }
    /// Spread a stack out, or gather it up.
    pub(crate) fn spread(&mut self, key: &str) {
        if !self.whole.spread.remove(key) {
            self.whole.spread.insert(key.into());
        }
        self.settle();
        self.touch();
    }
    /// All of one stack are put away, in Windows too. Those that are held back stay, for nobody has seen them.
    pub(crate) fn put_away_pile(&mut self, key: &str) {
        let Some(pile) = piles(&self.listed_news(), self.prefs.group_news).into_iter().find(|p| p.key == key) else { return };
        pile.notes.iter().for_each(|t| self.put_away(t));
        self.whole.spread.remove(key);
    }
    /// The button goes down on a notification: it may be pulled away.
    pub(crate) fn flick_press(&mut self, id: Id) {
        if let Some((x, _)) = self.mouse {
            self.flick_ends();
            self.whole.flick = Some(Flick { id, down: x, x: Spring::px(0.0, 24.0), held: true, pulled: false, gone: false, left: false });
        }
    }
    /// The pointer moves with it.
    pub(crate) fn flick_pull(&mut self) -> bool {
        let Some((at, _)) = self.mouse else { return false };
        let Some(f) = self.whole.flick.as_mut().filter(|f| f.held) else { return false };
        let by = at - f.down;
        if f.pulled || by.abs() > PULL.0 {
            f.pulled = true;
            f.x.set(by);
            self.touch();
        }
        true
    }
    /// The button comes up. `true`: it was pulled, and that is no click.
    pub(crate) fn flick_release(&mut self) -> bool {
        let Some(f) = self.whole.flick.as_mut().filter(|f| f.held) else { return false };
        f.held = false;
        if !f.pulled {
            self.whole.flick = None;
            return false;
        }
        match flies(f.x.x) {
            Some(to) => (f.gone, _) = (true, f.x.go(to)),
            None => f.x.go(0.0),
        }
        self.touch();
        true
    }
    /// Away without a pull, as with the middle button.
    pub(crate) fn flick_away(&mut self, id: Id) {
        // Off the edge of the screen it lies nearest to.
        let to = if self.bar_at == crate::base::side::Side::Left { -AWAY } else { AWAY };
        let mut x = Spring::px(0.0, 24.0);
        x.go(to);
        self.flick_ends();
        self.whole.flick = Some(Flick { id, down: 0.0, x, held: false, pulled: true, gone: true, left: false });
        self.touch();
    }
    /// One step of a card on its way. Once one has gone, it is put away for good.
    pub(crate) fn flick_step(&mut self, dt: f32) {
        let Some(f) = &mut self.whole.flick else { return };
        f.x.step(dt);
        if f.held {
            return;
        }
        if f.left {
            if self.news_in.x < 0.02 {
                self.whole.flick = None;
            }
            return;
        }
        if !f.gone {
            if !f.x.moving() {
                self.whole.flick = None;
            }
            return;
        }
        // It is out of sight long before it has arrived.
        if (f.x.goal - f.x.x).abs() > 40.0 {
            return;
        }
        if let Some(f) = self.whole.flick.take() {
            self.flick_lands(f);
        }
    }
    /// Another one is touched: the one that is still on its way out is put away at once.
    fn flick_ends(&mut self) {
        if let Some(f) = self.whole.flick.take() {
            self.flick_lands(f);
        }
    }
    /// The other button, or Escape: one that is pulled goes back to its place. `true`: there was one.
    pub(crate) fn flick_back(&mut self) -> bool {
        let Some(f) = self.whole.flick.as_mut().filter(|f| f.held && f.pulled) else { return false };
        f.held = false;
        f.x.go(0.0);
        self.touch();
        true
    }
    fn flick_lands(&mut self, f: Flick) {
        if !f.gone {
            return;
        }
        match f.id {
            Id::News => {
                self.hush();
                if self.whole.now.is_none() {
                    self.whole.flick = Some(Flick { left: true, gone: false, ..f });
                }
            }
            Id::Note(id) => {
                if let Some(t) = self.whole.news.iter().find(|t| t.id == id).cloned() {
                    self.put_away(&t);
                }
            }
            Id::Stack(ref key) => self.put_away_pile(key),
            _ => {}
        }
        self.settle();
    }
    /// The notification that hangs there goes; it stays in the list.
    pub(crate) fn hush(&mut self) {
        if self.whole.now.as_ref().is_some_and(|n| n.0.source == planner::RANG) {
            self.hush_timer();
        }
        self.whole.now = None;
        self.news_next();
        self.settle();
    }
    /// Open what the notification is about, and put it away.
    pub fn answer(&mut self, t: &Toast) {
        self.put_away(t);
        // Those of our own lead to where they came from.
        match t.source.as_str() {
            "" => {}
            planner::RANG => self.planner_act(&Id::Tick),
            s if s.starts_with(agenda::REMIND) => {
                let day = s[agenda::REMIND.len()..].parse().ok();
                self.open_calendar(day.map(Date::numbered));
            }
            agenda::ADDED => self.open_calendar(None),
            crate::shell::items::RUNNING_LOW => self.quick(Page::Power),
            crate::shell::power::CROWDED => self.sys.explorer_anew(),
            crate::newer::FAILED => self.quick(Page::About),
            crate::newer::NEW => self.page_of_this_release(),
            planner::LISTED => {
                if self.open != Some(Panel::Home) {
                    self.show(Some(Panel::Home));
                }
                self.turn_page(planner::TODO);
            }
            s if s.starts_with("suave:") => {}
            _ => self.launch(&t.source.clone()),
        }
    }
    pub fn put_away(&mut self, t: &Toast) {
        if !self.leads() {
            self.sys.lead(Msg::Away(Some(Box::new(t.clone()))));
        } else if t.source.starts_with(agenda::REMIND) {
            // Our own: Windows has never heard of it.
            self.diary.unheard.retain(|n| n.id != t.id);
        } else if t.id != 0 {
            let _ = self.sys.toast.send(toast::Cmd::Dismiss(t.id));
        }
        self.whole.news.retain(|n| n.id != t.id);
        self.share_news();
        if self.whole.next.as_ref() == Some(t) {
            self.whole.next = None;
        }
        if self.whole.now.as_ref().is_some_and(|n| n.0 == *t) {
            self.whole.now = None;
            self.news_next();
        }
        self.settle();
    }
    /// With nobody there to see a banner, it is looked for less often.
    pub fn toasts_rest(&self) {
        if self.leads() {
            let _ = self.sys.toast.send(toast::Cmd::Rest(self.asleep || self.locked));
        }
    }
    pub fn clear_news(&mut self) {
        if self.leads() {
            let _ = self.sys.toast.send(toast::Cmd::Clear);
        } else {
            self.sys.lead(Msg::Away(None));
        }
        self.whole.news.clear();
        self.share_news();
        self.diary.unheard.clear();
        (self.whole.now, self.whole.next) = (None, None);
        self.whole.spread.clear();
        self.settle();
    }

    /// A click on an icon of the notification area goes to the program it belongs to, which opens its own menu or window.
    pub fn click_tray(&mut self, which: Which, b: Button) {
        let Some(icon) = self.whole.tray.iter().find(|i| i.which == which) else { return };
        let soon = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
        let again = self.whole.pressed.as_ref().is_some_and(|(k, t)| *k == which && t.elapsed() < soon);
        let c = match b {
            Button::Left if again => Click::Double,
            Button::Left => Click::Left,
            Button::Right => Click::Right,
            Button::Middle => Click::Middle,
        };
        self.whole.pressed = (c == Click::Left).then(|| (which.clone(), Instant::now()));
        let Some(r) = self.spots.iter().find(|s| matches!(&s.0, Id::Tray(w) if *w == which)).map(|s| s.1) else { return };
        let k = self.monitor.scale;
        window::allow();
        // Menus open beside the bar, away from its side.
        let (bar, screen) = (self.bar_at, self.screen());
        let (along, out) = bar.of(screen, r.middle());
        let face = (out + bar.turn(r.w, r.h).1 / 2.0).max(self.bar());
        let (x, y) = bar.point(screen, along, face);
        let at = (self.stage.0 + (x * k) as i32, self.stage.1 + (y * k) as i32);
        let px = |v: f32, o: i32| o + (v * k) as i32;
        tray::placed(&icon.which, (px(r.x, self.stage.0), px(r.y, self.stage.1), px(r.right(), self.stage.0), px(r.bottom(), self.stage.1)));
        if !tray::click(&icon.which, c, at.0, at.1) {
            let name = if icon.exe.is_empty() { "the program".into() } else { window::describe(&icon.exe) };
            self.whole.deaf = Some((name, Instant::now() + READ));
            if self.open == Some(Panel::Quick) && self.page == Page::Tray {
                self.touch();
            } else {
                self.quick(Page::Tray);
            }
        }
    }
    /// Some programs ask where their icon is, to open their window beside it.
    pub fn say_places(&mut self) {
        if !self.leads() {
            // There is one place for each. That of the one that was clicked is said with the click.
            return;
        }
        let k = self.monitor.scale;
        let px = |v: f32, o: i32| o + (v * k) as i32;
        let (x, y) = (self.stage.0, self.stage.1);
        let now: Vec<_> = self
            .spots
            .iter()
            .filter_map(|(id, r)| match id {
                Id::Tray(w) => Some((w.clone(), (px(r.x, x), px(r.y, y), px(r.right(), x), px(r.bottom(), y)))),
                _ => None,
            })
            .collect();
        if now != self.whole.placed {
            now.iter().for_each(|(w, at)| tray::placed(w, *at));
            self.whole.placed = now;
        }
    }

    pub fn on_key(&mut self, k: Key) {
        if let Some(n) = self.routed(&k) {
            self.sys.heads().one(n, Msg::Key(k));
            return;
        }
        match k {
            // What the keys did has not happened yet: a look in a moment, and another for a slow one.
            Key::Tongue => {
                self.look_soon(80);
                return self.look_soon(450);
            }
            Key::Menu => {
                self.unhide();
                if self.open == Some(Panel::Bar) && self.menu.kind == Kind::Mark {
                    self.show(None);
                } else {
                    self.bar_menu(Kind::Mark, barmenu::AT_MARK);
                    // With the keys, a line is chosen from the start.
                    self.barmenu_key(VK_DOWN);
                }
            }
            Key::More(n) => {
                if let Some(id) = self.tasks.get(n).map(|t| t.id.clone()) {
                    self.dock_done(&id);
                    self.launch(&id);
                }
            }
            Key::Overview => self.overview(),
            Key::Desktop => self.show_desktop(),
            Key::Win | Key::Search => {
                self.unhide();
                self.show(Some(Panel::Start));
            }
            Key::Quick => {
                self.unhide();
                self.quick(Page::Main);
            }
            Key::News => {
                self.unhide();
                self.quick(Page::News);
            }
            Key::Sheet => {
                self.unhide();
                self.show(Some(Panel::Sheet));
            }
            Key::App(n) => {
                if let Some(id) = self.tasks.get(n).map(|t| t.id.clone()) {
                    self.act(Id::Dock(id));
                }
            }
            Key::Desk(by) => {
                let (n, now) = self.desks;
                self.go_to_desk((now as i32 + by).clamp(0, n as i32 - 1) as usize);
            }
            Key::Tile(what) => crate::tiles::tell(what),
            Key::Tiling => {
                let was = self.prefs.clone();
                self.prefs.tile = !was.tile;
                self.apply(&was);
                let on = self.prefs.tile;
                match self.elsewhere() {
                    Some(n) => _ = self.sys.heads().one(n, Msg::Tiled(on)),
                    None => self.say_tiled(on),
                }
            }
            Key::Next => self.switch(1),
            Key::Back => self.switch(-1),
            // After a click Alt may still be held, and an arrow then is not a new choice.
            Key::Step(x, _) if self.whole.switch.is_some() => self.switch(x),
            Key::Step(..) => {}
            Key::Choose => {
                if let Some(s) = self.whole.switch.take() {
                    if let Some(w) = s.all.get(s.at) {
                        self.bring_up(w.id);
                    }
                    self.settle();
                    self.look_soon(60);
                } else if let Some(id) = self.whole.clicked.take().filter(|(id, front)| id != front && window::lead(window::front()) == *front).map(|c| c.0) {
                    // Clicked while Alt was still held, and it did not come. Whoever has gone elsewhere since then is left there.
                    self.bring_up(id);
                }
            }
            Key::Cancel => {
                self.whole.switch = None;
                self.settle();
                // Back behind the film, if there is one.
                self.look_soon(60);
            }
            Key::Quit => self.switch_quit(),
            Key::Small => self.switch_small(),
            Key::Same(by) => self.same_app(by),
            Key::Close => {
                if let Some(s) = &mut self.whole.switch {
                    if s.at < s.all.len() {
                        window::close(s.all.remove(s.at).id);
                        s.at = s.at.min(s.all.len().saturating_sub(1));
                    }
                    if s.all.is_empty() {
                        self.whole.switch = None;
                    }
                    self.settle();
                }
            }
            Key::Louder => self.step_volume(0.02),
            Key::Quieter => self.step_volume(-0.02),
            Key::Mute => {
                self.sound.out.muted = !self.sound.out.muted;
                let _ = self.sys.sound.send(sound::Cmd::Mute(self.sound.out.muted));
                self.louder();
            }
        }
        self.touch();
    }
    fn step_volume(&mut self, by: f32) {
        // On whole steps, wherever it was. A step that rounding would swallow still counts as one upwards.
        let was = self.sound.out.volume;
        let to = ((was + by) * 50.0).round().clamp(0.0, 50.0) / 50.0;
        self.volume_by(if by > 0.0 { (to - was).max(f32::EPSILON) } else { (to - was).min(0.0) });
    }
    /// Q in the switcher: every window of the chosen app is closed.
    fn switch_quit(&mut self) {
        let Some(s) = &self.whole.switch else { return };
        let owners: Vec<(isize, String)> = s.all.iter().map(|w| (w.id, self.apps.owner(&w.app, &w.exe))).collect();
        let Some((gone, at)) = without_app(&owners, s.at) else { return };
        gone.iter().for_each(|h| window::close(*h));
        if let Some(s) = &mut self.whole.switch {
            s.all.retain(|w| !gone.contains(&w.id));
            s.at = at;
            if s.all.is_empty() {
                self.whole.switch = None;
            }
        }
        self.settle();
    }
    /// M in the switcher: the chosen window goes down into the dock. It goes to the end of the row, and the next one is chosen: letting
    /// Alt go must not bring it up again.
    fn switch_small(&mut self) {
        let Some(s) = &mut self.whole.switch else { return };
        if s.all.get(s.at).is_none_or(|w| w.minimised) {
            return;
        }
        let mut w = s.all.remove(s.at);
        w.minimised = true;
        let h = w.id;
        s.all.push(w);
        if s.all.get(s.at).is_none_or(|w| w.minimised) {
            s.at = s.all.iter().position(|w| !w.minimised).unwrap_or(s.at);
        }
        if s.all.iter().all(|w| w.minimised) {
            self.whole.switch = None;
        }
        self.put_down(h);
        self.settle();
    }
    /// Alt and the key above Tab: the next window of the app in front, in the order they were opened, without showing anything else.
    fn same_app(&mut self, by: i32) {
        if self.open.is_some() || self.over.is_some() {
            return;
        }
        if let Some(next) = self.next_of_app(&self.wins, by) {
            if !self.discreet {
                window::show(next);
            }
            self.look_soon(60);
        }
    }
    /// The window that Alt and the key above Tab would go to from the one in front, among these.
    pub(crate) fn next_of_app(&self, wins: &[Window], by: i32) -> Option<isize> {
        let front = window::lead(window::front());
        let here: Vec<(isize, String)> = wins.iter().filter(|w| !w.minimised || w.id == front).map(|w| (w.id, self.apps.owner(&w.app, &w.exe))).collect();
        next_of(&here, front, by)
    }
    /// A word on the key that turns it on and off. Not over something that is said only once, such as a reminder.
    pub(crate) fn say_tiled(&mut self, on: bool) {
        if self.whole.now.as_ref().is_some_and(|n| n.0.source != TILED) {
            return;
        }
        let keys = crate::sheet::key_caps(&self.sheet.changes, 0, "Win T").replace(' ', "+");
        let (title, body) = match on {
            true if keys == "Off" => ("Windows tile", crate::prefs::Layout::WORDS[self.prefs.tile_layout.at()].into()),
            false if keys == "Off" => ("Windows stand freely", "Turn tiling on in App windows".into()),
            true => ("Windows tile", format!("{}. {keys} lets them stand freely", crate::prefs::Layout::WORDS[self.prefs.tile_layout.at()])),
            false => ("Windows stand freely", format!("{keys} tiles them again")),
        };
        self.say("Suave", TILED, title, &body, 3);
    }
    fn switch(&mut self, by: i32) {
        self.over_drop();
        self.bud_close();
        if self.whole.switch.is_none() {
            self.whole.clicked = None;
            let all = self.stack();
            if all.is_empty() {
                return;
            }
            // Nothing in front of us means that the first in the list is not the one we came from.
            let from = if all[0].id == window::lead(window::front()) { 0 } else { -((by > 0) as i32) };
            for id in all.iter().map(|w| self.apps.owner(&w.app, &w.exe)).collect::<Vec<_>>() {
                self.want(&id);
            }
            if self.open.is_some() {
                self.show(None);
            }
            let at = (from + by).rem_euclid(all.len() as i32) as usize;
            self.whole.switch = Some(Switch { all, at, since: Instant::now() });
            return;
        }
        if let Some(s) = &mut self.whole.switch {
            s.at = (s.at as i32 + by).rem_euclid(s.all.len() as i32) as usize;
            // Whoever presses twice wants to see.
            s.since = s.since.min(Instant::now().checked_sub(GLANCE).unwrap_or(s.since));
            self.unhide();
            self.settle();
        }
    }
}

/// The windows of the app of the one at `at`, and where the choice stands once they are gone.
fn without_app(all: &[(isize, String)], at: usize) -> Option<(Vec<isize>, usize)> {
    let app = &all.get(at)?.1;
    let gone = all.iter().filter(|w| w.1 == *app).map(|w| w.0).collect();
    let stay = all.iter().filter(|w| w.1 != *app).count();
    Some((gone, all[..at].iter().filter(|w| w.1 != *app).count().min(stay.saturating_sub(1))))
}
/// The window of the same app that is `by` places on from `front`, around at the ends. None where there is no other.
fn next_of(all: &[(isize, String)], front: isize, by: i32) -> Option<isize> {
    let app = &all.iter().find(|w| w.0 == front)?.1;
    let same: Vec<isize> = all.iter().filter(|w| w.1 == *app).map(|w| w.0).collect();
    let at = same.iter().position(|h| *h == front)?;
    same.get((at as i32 + by).rem_euclid(same.len() as i32) as usize).copied().filter(|h| *h != front)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn tray(chosen: &[bool]) -> Whole {
        let icon = |(n, c): (usize, &bool)| Icon { which: Which::Window(n as isize, 0), tip: String::new(), picture: None, exe: String::new(), hidden: false, chosen: *c };
        Whole { tray: chosen.iter().enumerate().map(icon).collect(), ..Default::default() }
    }
    fn note(id: u32, app: &str) -> Toast {
        Toast { id, app: app.into(), source: String::new(), title: format!("{id}"), body: String::new(), icon: None, at: 1000 - i64::from(id) }
    }
    #[test]
    fn notes_of_one_app_lie_as_a_pile_where_the_newest_came() {
        let news = [note(1, "Mail"), note(2, "Chat"), note(3, "Mail"), note(4, ""), note(5, "Mail")];
        let ids = |p: &Pile| p.notes.iter().map(|t| t.id).collect::<Vec<_>>();
        let all = piles(&news, true);
        assert_eq!(all.iter().map(ids).collect::<Vec<_>>(), [vec![1, 3, 5], vec![2], vec![4]]);
        assert_eq!(all[0].key, "Mail");
        let all = piles(&news, false);
        assert_eq!(all.iter().map(ids).collect::<Vec<_>>(), [[1], [2], [3], [4], [5]]);
        assert!((0..5).all(|a| (a + 1..5).all(|b| all[a].key != all[b].key)));
    }
    #[test]
    fn a_pile_shows_two_edges_at_most_and_spread_out_every_note() {
        assert_eq!((pile_h(1, false), pile_h(1, true)), (CARD, CARD));
        assert_eq!([2, 3, 9].map(|n| pile_h(n, false)), [CARD + PEEK, CARD + 2.0 * PEEK, CARD + 2.0 * PEEK]);
        assert_eq!(pile_h(3, true), PILE_HEAD + 3.0 * CARD + 2.0 * GAP);
        assert_eq!(pile_h(99, true), pile_h(MOST_SPREAD, true));
    }
    #[test]
    fn a_short_pull_comes_back_and_a_long_one_goes() {
        assert_eq!([flies(0.0), flies(60.0), flies(-60.0)], [None; 3]);
        assert_eq!([flies(120.0), flies(-90.0)], [Some(AWAY), Some(-AWAY)]);
    }
    #[test]
    fn the_windows_of_one_app_are_known_among_the_others() {
        let all: Vec<(isize, String)> = [(1, "a"), (2, "b"), (3, "a"), (4, "a"), (5, "b")].map(|w| (w.0, w.1.into())).into();
        assert_eq!([1, -1].map(|by| next_of(&all, 3, by)), [Some(4), Some(1)]);
        assert_eq!((next_of(&all, 4, 1), next_of(&all, 2, -1), next_of(&all, 9, 1), next_of(&all[..2], 1, 1)), (Some(1), Some(5), None, None));
        // Without them the choice stands on the one that came after, or on the last.
        assert_eq!(without_app(&all, 2), Some((vec![1, 3, 4], 1)));
        assert_eq!(without_app(&all, 0), Some((vec![1, 3, 4], 0)));
        assert_eq!(without_app(&all, 4), Some((vec![2, 5], 2)));
        assert_eq!(without_app(&all[..1], 0), Some((vec![1], 0)));
        assert_eq!(without_app(&all, 7), None);
    }
    #[test]
    fn what_finds_no_room_in_the_bar_is_behind_the_arrow() {
        let mut w = tray(&[true, false, true, true, false]);
        assert_eq!((w.icons(true), w.icons(false)), (vec![0, 2, 3], vec![1, 4]));
        w.room = Some(1);
        assert_eq!((w.icons(true), w.icons(false)), (vec![0], vec![2, 3, 1, 4]));
        w.room = Some(0);
        assert_eq!((w.icons(true).len(), w.icons(false).len()), (0, 5));
    }
}
