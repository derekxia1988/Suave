//! What a shell has to do when there is no other: the icons of the notification area, notifications, the switcher behind Alt+Tab, and the
//! keys that used to belong to Windows.
use crate::agenda;
use crate::base::date::Date;
use crate::base::rect::Rect;
use crate::beads::Titles;
use crate::desk::peek::Peek;
use crate::gfx::Gfx;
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
use std::collections::HashMap;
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
    pub senders: HashMap<String, ID2D1Bitmap1>,
    /// Came since somebody last looked.
    pub unseen: usize,
    pub now: Option<(Toast, Instant)>,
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
        self.senders = self.news.iter().filter_map(|t| Some((t.source.clone(), g.bitmap(t.icon.as_ref()?)?))).collect();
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
        }
    }
    /// Somebody takes over in a moment: only what is in our own hands is let go. What was changed in Windows stays, and the notes of how
    /// it was as well.
    pub fn end_handed(&mut self) {
        if self.whole.on {
            keys::take(Take::default(), std::sync::Arc::new(|_| {}));
            tray::stop();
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
            crate::tiles::off();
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
            if matches!(self.hot, Some(Id::News | Id::Hush | Id::Later)) {
                self.whole.now.as_mut().unwrap().1 = now + Duration::from_secs_f32(self.prefs.stays / 3.0);
            } else {
                self.whole.now = None;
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
            if let Some(b) = t.icon.as_ref().and_then(|p| self.g.bitmap(p)) {
                self.whole.senders.insert(t.source.clone(), b);
            }
        }
    }
    fn arrived(&mut self, t: Toast) {
        self.sender(&t);
        if self.open == Some(Panel::Quick) && self.page == Page::News {
            return;
        }
        self.whole.unseen += 1;
        // Once is enough, and that is on the main screen.
        if self.prefs.banners && !self.prefs.quiet && self.leads() {
            self.whole.now = Some((t, Instant::now() + Duration::from_secs_f32(self.prefs.stays)));
        }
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
        if self.whole.now.as_ref().is_some_and(|n| n.0 == *t) {
            self.whole.now = None;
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
        self.whole.now = None;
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
                        window::show(w.id);
                    }
                    self.settle();
                    self.look_soon(60);
                } else if let Some(id) = self.whole.clicked.take().filter(|(id, front)| id != front && window::lead(window::front()) == *front).map(|c| c.0) {
                    // Clicked while Alt was still held, and it did not come. Whoever has gone elsewhere since then is left there.
                    window::show(id);
                }
            }
            Key::Cancel => {
                self.whole.switch = None;
                self.settle();
                // Back behind the film, if there is one.
                self.look_soon(60);
            }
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
    /// The first press goes to the window before this one, every other one step on, and around at the ends.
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

#[cfg(test)]
mod tests {
    use super::*;
    fn tray(chosen: &[bool]) -> Whole {
        let icon = |(n, c): (usize, &bool)| Icon { which: Which::Window(n as isize, 0), tip: String::new(), picture: None, exe: String::new(), hidden: false, chosen: *c };
        Whole { tray: chosen.iter().enumerate().map(icon).collect(), ..Default::default() }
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
