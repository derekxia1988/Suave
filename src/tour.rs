//! The shell shows itself: every panel once, with pictures of what it drew and the time of every frame.
use crate::agenda::Line;
use crate::base::colour::dominant;
use crate::base::date::Date;
use crate::base::drops::{Allow, Kind, Thing};
use crate::base::field::Field;
use crate::base::rect::{rect, Rect};
use crate::base::release::Version;
use crate::base::side::Side;
use crate::base::todo::List;
use crate::newer::Step;
use crate::os::battery::Battery;
use crate::os::jump::Jump;
use crate::os::keys::Key;
use crate::os::media::Track;
use crate::os::paper;
use crate::os::pick;
use crate::os::picture::{load, save, Picture};
use crate::os::toast::{Event, Toast};
use crate::os::tongue::Tongue;
use crate::os::tray::{Icon, Which};
use crate::os::update::Release;
use crate::os::window::Window;
use crate::prefs::{Dated, Engine, Hot, Marks, Material, Mode, Prefs};
use crate::settings::Opt;
use crate::shell::barmenu::{Deed, Kind as Menu};
use crate::shell::dock::layout::{Act, Row};
use crate::shell::items;
use crate::shell::overview::layout::{Win, Zone};
use crate::shell::{Id, Page, Panel, Shell, What, EMPTY, HOME_W, SETTINGS_W};
use crate::sys::Msg;
use crate::theme::Theme;
use crate::win::{Button, Ev};
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod asks;
mod day;
mod ends;
mod glimpse;
mod heads;
mod icons;
mod keys;
mod notes;
mod power;
mod reach_all;
mod shapes;
mod sky;
mod vitals;

enum Do {
    Wait(u64),
    /// However long it takes on a busy computer, but not for ever.
    Until(fn(&Shell) -> bool),
    Now(fn(&mut Shell)),
    Shot(&'static str),
    /// Something that must be true now.
    Check(&'static str, fn(&mut Shell) -> bool),
    /// The frames from here on belong to this.
    Part(&'static str),
    /// Something, and the pictures of what it does, a sixtieth of a second apart, cut to a part of the screen.
    Film(&'static str, fn(&mut Shell), (u32, u32, u32, u32)),
    /// Four seconds of the home panel coming and going while music plays, thirty pictures for each.
    Reel(&'static str, (u32, u32, u32, u32)),
    /// Pretend that a song plays, or that it has stopped.
    Music(bool),
    /// The song plays on, but nothing of it is heard.
    Hush,
    /// Put this wallpaper behind everything, and have its colour. In the round "show" only.
    Dress(&'static str),
    /// A picture with the loupe over this point, in parts of the screen: what it shows is what is there.
    Loupe(&'static str, (f32, f32)),
    /// From here on it is another round, for those who want only one of them.
    Round(&'static str),
}
use Do::*;

pub struct Tour {
    dir: PathBuf,
    /// Where the wallpapers of the round "show" are.
    papers: PathBuf,
    steps: std::vec::IntoIter<Do>,
    until: Instant,
    due: Option<(fn(&Shell) -> bool, Instant)>,
    back: Option<Picture>,
    /// The same as it is seen through glass, before it is toned.
    soft: Option<Picture>,
    part: &'static str,
    music: Option<Instant>,
    /// Since the one before; then hearing, painting, sending and showing, in milliseconds.
    checks: Vec<(&'static str, bool)>,
    frames: Vec<(&'static str, Option<Duration>, [f32; 4])>,
}

/// With the song open only its spectrum and line are painted anew. Each picture that takes a turn still has to be what a whole one
/// would be, with the bars of the spectrum where they are now.
fn parts_are_whole(s: &mut Shell) -> bool {
    fn next(s: &mut Shell) {
        s.advance(0.0);
        let _ = s.draw();
        let _ = s.g.end();
    }
    // The line stays where it is.
    if let Some(t) = &mut s.track {
        t.position = t.length;
    }
    s.rest();
    s.touch();
    // Each a little different, for one that is the same is not handed over and does not count.
    (0..6).for_each(|n| {
        s.levels.iter_mut().for_each(|l| l.set(0.2 + 0.02 * n as f32));
        next(s);
    });
    s.levels.iter_mut().enumerate().for_each(|(k, l)| l.set(0.3 + 0.02 * k as f32));
    let in_parts = s.quiet && s.g.settled();
    (0..3).for_each(|_| next(s));
    // One of each of those that take turns.
    let parts: Vec<_> = (0..crate::gfx::TURNS)
        .filter_map(|_| {
            next(s);
            s.copy().ok()
        })
        .collect();
    s.touch();
    s.g.spoilt();
    next(s);
    let Ok(whole) = s.copy() else { return false };
    // An edge that was drawn through the rounded cut of the panel may be a shade off.
    let same = |p: &Picture| p.bgra.iter().zip(&whole.bgra).all(|(a, b)| a.abs_diff(*b) <= 4);
    in_parts && parts.len() == crate::gfx::TURNS as usize && parts.iter().all(same)
}

fn ask(s: &mut Shell, q: &str) {
    s.query = Field::new(q);
    s.find();
}

fn note(id: u32, title: &str, body: &str) -> Toast {
    Toast { id, app: "Messages".into(), source: String::new(), title: title.into(), body: body.into(), icon: None, at: crate::os::now() - id as i64 * 400 }
}
/// Type into the sheet of shortcuts, from an empty field.
fn typed(s: &mut Shell, q: &str) {
    s.sheet.query = Field::default();
    q.chars().for_each(|c| s.event(Ev::Char(c)));
}
/// Dark or light, whatever this computer has chosen, and another colour with it so that all of it is made anew.
fn lit(s: &mut Shell, dark: bool) {
    s.wear(dark);
    s.message(Msg::Paper(String::new(), Some(crate::theme::oklch(0.6, 0.12, if dark { 265.0 } else { 40.0 }))));
}
fn found(s: &Shell) -> usize {
    s.sheet_lists(&crate::base::shortcuts::words(&s.sheet.query.text), s.sheet.part).0.iter().map(|f| f.0.lines.len()).sum()
}
/// Windows that nobody has, on so many desktops, for the overview. The front one first.
fn made_up(s: &Shell, desks: usize) -> Vec<Win> {
    let app = |n: &str| s.apps.apps.iter().find(|a| a.name == n).map_or_else(|| n.to_string(), |a| a.id.clone());
    let (w, h) = (s.g.w, s.g.h);
    let win = |n: isize, desk: usize, name: &str, title: &str, x: f32, y: f32, wide: f32, tall: f32| -> Win {
        let at: Rect = rect((x * w).round(), (y * h).round(), (wide * w).round(), (tall * h).round());
        Win { h: n, desk: Some(desk), at, rest: None, through: false, title: title.into(), app: app(name) }
    };
    let mut all = vec![
        win(3, 0, "Calculator", "Calculator", 0.66, 0.46, 0.2, 0.46),
        win(1, 0, "Notepad", "What to take to the lake on Sunday, and who brings what of it - Notepad", 0.01, 0.06, 0.48, 0.92),
        win(2, 0, "File Explorer", "Pictures", 0.51, 0.06, 0.48, 0.7),
        win(4, 1, "Terminal", "Terminal", 0.0, 0.04, 1.0, 0.96),
        win(5, 2, "Paint", "A map.png - Paint", 0.1, 0.12, 0.58, 0.68),
        win(6, 2, "Settings", "Settings", 0.42, 0.28, 0.48, 0.66),
    ];
    // More of the same for the others, one to three on each, and some desktops with none.
    for d in 3..desks {
        for k in 0..(d % 4) {
            let (n, at) = (d as isize * 10 + k as isize, 0.04 + 0.2 * k as f32);
            all.push(win(n, d, ["Photos", "Notepad", "Paint"][k], "One more", at, 0.08 + at * 0.5, 0.5, 0.6));
        }
    }
    all.retain(|x| x.desk.is_some_and(|d| d < desks));
    all
}
fn many(s: &mut Shell, desks: usize) {
    let w = made_up(s, desks);
    s.overview_made_up(desks, 0, w);
}
fn point(s: &mut Shell, z: Zone) {
    let at = s.over_spot(z);
    s.over_hand(Ev::Move, at);
}
fn key(s: &mut Shell, k: u16) {
    s.event(Ev::Key(k));
}
const BACK: u16 = 0x08;
const END: u16 = 0x23;
/// The window that somebody has clicked, or how many there were.
static CHOSEN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Where the windows stood before the desktop was shown.
static STOOD: std::sync::Mutex<Vec<(isize, windows::Win32::Foundation::RECT)>> = std::sync::Mutex::new(vec![]);
/// Those windows, from the front to the back as they lay.
fn stood() -> Vec<isize> {
    STOOD.lock().unwrap().iter().map(|w| w.0).collect()
}
/// Is every one of them up, and where it was?
fn all_up() -> bool {
    let all = STOOD.lock().unwrap();
    crate::os::away::here().is_empty() && all.iter().all(|w| crate::desk::fly::sizes(w.0).is_some_and(|now| now.0 == w.1))
}
/// Which of them lies over the others.
fn on_top() -> isize {
    let all = stood();
    crate::os::window::every().into_iter().map(|h| h.0 as isize).find(|h| all.contains(h)).unwrap_or(0)
}
/// As a program or somebody else would show it (9, restored) or put it down (6, minimised).
fn shown(h: isize, how: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SHOW_WINDOW_CMD};
    let _ = unsafe { ShowWindowAsync(windows::Win32::Foundation::HWND(h as _), SHOW_WINDOW_CMD(how)) };
}
use std::sync::atomic::Ordering::Relaxed;
fn middle_of(s: &Shell, id: &Id) -> Option<(i32, i32)> {
    let r = s.spots.iter().rev().find(|s| s.0 == *id)?.1;
    Some(((r.cx() * s.monitor.scale) as i32, ((r.y + r.h * 0.4) * s.monitor.scale) as i32))
}
/// Would Windows give us a click there? Only where our windows really are, and not far outside.
fn over_us(s: &Shell, id: &Id) -> bool {
    use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::WindowFromPoint};
    middle_of(s, id).is_some_and(|(x, y)| {
        let h = unsafe { WindowFromPoint(POINT { x: s.stage.0 + x, y: s.stage.1 + y }) }.0 as isize;
        if h != s.input {
            println!("at {x} {y} there is {h:x}, a {:?}, and not {:x}", crate::os::window::class(windows::Win32::Foundation::HWND(h as _)), s.input);
        }
        h == s.input
    })
}
/// The message Windows sends for a button, by the way it takes.
fn click_for_real(s: &Shell, id: &Id, what: u32) {
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::PostMessageW};
    if let Some((x, y)) = middle_of(s, id) {
        let _ = unsafe { PostMessageW(Some(HWND(s.input as _)), what, WPARAM(0), LPARAM((y << 16 | x & 0xFFFF) as isize)) };
    }
}
/// Tab until the ring stands on one like this.
fn until_on(s: &mut Shell, like: impl Fn(&Id) -> bool) -> bool {
    (0..=s.stops.len()).any(|_| {
        key(s, TAB);
        s.reach.as_ref().is_some_and(&like)
    })
}
/// Does the ring stand where it can be seen?
fn ring_in_sight(s: &mut Shell) -> bool {
    let (top, end) = s.sight();
    s.stops.iter().find(|p| Some(&p.id) == s.reach.as_ref()).is_some_and(|p| !p.rolls || p.at.y >= top - 0.5 && p.at.bottom() <= end + 0.5)
}
const ENTER: u16 = 0x0D;
/// Type into whatever takes letters.
fn write(s: &mut Shell, words: &str) {
    words.chars().for_each(|c| s.event(Ev::Char(c)));
}
/// The words of the list, ticked ones with a mark.
fn listed(s: &Shell) -> Vec<String> {
    s.planner.list.tasks.iter().map(|t| format!("{}{}", if t.done { "x " } else { "" }, t.text)).collect()
}
fn on_disk() -> String {
    std::fs::read_to_string(crate::os::home().join("todo.txt")).unwrap_or_default()
}
/// As somebody would write it with an editor. Only where the tour has a home of its own.
fn file(s: &Shell, text: &str) {
    if s.planner.kept {
        let _ = std::fs::create_dir_all(crate::os::home());
        let _ = std::fs::write(crate::os::home().join("todo.txt"), text);
    }
}
fn line(s: &Shell, n: usize) -> Id {
    Id::Task(s.planner.list.tasks[n].key)
}
fn middle(s: &Shell, id: &Id) -> (f32, f32) {
    s.spots.iter().rev().find(|p| p.0 == *id).map_or((-1.0, -1.0), |p| p.1.middle())
}
/// The pointer at this place, in units.
fn hand(s: &mut Shell, e: fn(i32, i32) -> Ev, at: (f32, f32)) {
    s.over_hand(e, at);
}
/// The pointer over one of the things that can be clicked.
fn rest_over(s: &mut Shell, id: Id) {
    let at = mid(s, &id);
    s.over_hand(Ev::Move, at);
}
/// The wheel, turned over the middle of what is open.
fn wheel(s: &mut Shell, by: i32) {
    let k = s.monitor.scale;
    let at = match s.open {
        Some(Panel::Quick) => (s.g.w - 200.0, 400.0),
        _ => (s.g.w / 2.0, s.g.h - 300.0),
    };
    s.event(Ev::Wheel(by, (at.0 * k) as i32, (at.1 * k) as i32));
}
/// Whether every picture that was compared came out the same. Direct2D clips the shapes themselves, so under a clip a soft edge
/// comes out a shade another way now and then, on a pixel or two of a corner more than a shade. What is left behind from an earlier
/// picture is hundreds of pixels.
fn exact(s: &mut Shell) -> bool {
    let e = &s.g.exact;
    if e.on {
        println!("exact: {} pictures compared, {} differ, by {} of 255 at most; most pixels of one off by more than 3: {}", e.compared, e.differed, e.worst, e.far);
    }
    e.far <= 2
}
/// Text and icons at many of the sizes a growing panel draws them at.
fn letters_stay_in(s: &mut Shell) -> bool {
    let ink = s.theme.text;
    s.g.begin(false);
    for n in 0..24 {
        s.g.shifted((0.0, 0.0), 0.8 + n as f32 * 0.0083, (0.0, 0.0));
        let y = 60.0 + n as f32 * 34.0;
        s.g.text("Hamburgefonstiv 0123", rect(40.3, y, 300.0, 20.0), 13.0, 500, ink, crate::gfx::Align::Left);
        s.g.text("j\u{c9}gy \u{1fa} f\u{ff} || more than will fit in here", rect(400.7, y + 0.4, 150.0, 20.0), 12.0, 400, ink, crate::gfx::Align::Left);
        s.g.icon('\u{e721}', (700.5, y), 16.0, ink);
    }
    let out = s.g.strays();
    s.touch();
    out.is_ok_and(|n| n == 0)
}
/// Windows that nobody has, for the question of what may be lost.
fn windows(titles: &[(&str, &str)], s: &mut Shell) {
    let app = |s: &Shell, n: &str| s.apps.apps.iter().find(|a| a.name == n).map_or_else(|| n.to_string(), |a| a.id.clone());
    s.wins = titles
        .iter()
        .enumerate()
        .map(|(k, (n, t))| Window { id: -(k as isize) - 2, title: t.to_string(), exe: String::new(), app: app(s, n), screen: 0, minimised: false, maximised: false })
        .collect();
}
const ESCAPE: u16 = 0x1B;
const TAB: u16 = 0x09;
const LEFT: u16 = 0x25;
const RIGHT: u16 = 0x27;
const UP: u16 = 0x26;
const DOWN: u16 = 0x28;
const HOME_KEY: u16 = 0x24;
const NEXT_PAGE: u16 = 0x22;

/// The settings as they are made, whatever an earlier run has left.
fn as_made(s: &mut Shell) {
    let was = std::mem::take(&mut s.prefs);
    s.apply(&was);
}
fn set_glass(s: &mut Shell, on: bool) {
    let was = s.prefs.clone();
    s.prefs.material = if on { Material::Glass } else { Material::Solid };
    s.apply(&was);
}
/// A few apps in the dock, with windows that nobody has, and the dock up.
fn lined_up(s: &mut Shell) {
    let usual = ["File Explorer", "Terminal", "Notepad", "Calculator", "Paint", "Photos", "Settings"];
    let found = usual.iter().filter_map(|n| s.apps.apps.iter().find(|a| a.name == *n));
    let windows = |k: usize| [vec![-1], vec![-1, -2], vec![-1, -2, -3]].get(k).cloned().unwrap_or_default();
    s.tasks = found.enumerate().map(|(k, a)| crate::row::App { id: a.id.clone(), windows: windows(k) }).collect();
    s.make_room(&s.tasks.clone());
    for id in s.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
        s.want(&id);
    }
    s.near = true;
    s.settle();
}
fn pointed(s: &mut Shell) {
    s.mouse = Some((s.g.w / 2.0 - 40.0, s.g.h - 40.0));
    s.touch();
}
/// Click on a slider at `v` of its way.
fn pull(s: &mut Shell, id: Id, v: f32) -> bool {
    let Some((_, a, b)) = s.tracks.iter().find(|t| t.0 == id).cloned() else { return false };
    let Some(r) = s.spots.iter().rev().find(|p| p.0 == id).map(|p| p.1) else { return false };
    let k = s.monitor.scale;
    let (x, y) = (((a + (b - a) * v) * k).round() as i32, (r.cy() * k) as i32);
    for e in [Ev::Move(x, y), Ev::Press(Button::Left, x, y), Ev::Release(Button::Left, x, y)] {
        s.event(e);
    }
    true
}
fn set(s: &mut Shell, o: Opt, n: usize) -> bool {
    s.poke(&Id::Set(o, n))
}
/// The row of an event of one's own on the day that is shown.
fn row_of(s: &Shell, title: &str) -> Id {
    let key = own(s, title);
    s.spots.iter().find(|p| matches!(p.0, Id::Entry(k, _) if k == key)).map_or(Id::Entry(key, 0), |p| p.0.clone())
}
/// Its cross.
fn off(row: Id) -> Id {
    match row {
        Id::Entry(k, start) => Id::EntryOff(k, start),
        other => other,
    }
}
/// Every line of the settings can be reached: nothing stands outside the panel.
fn inside_the_panel(s: &mut Shell) -> bool {
    let left = s.g.w - s.prefs.frame - SETTINGS_W;
    let deep = s.bar() + s.quick_h();
    let rows = s.spots.iter().filter(|p| matches!(p.0, Id::Set(..) | Id::Slide(_) | Id::Preset(_) | Id::Go(_) | Id::Reset));
    rows.clone().count() > 7 && rows.filter(|p| p.1.h > 0.0 && p.0 != Id::Go(Page::Main)).all(|p| p.1.x >= left && p.1.right() <= s.g.w && p.1.bottom() <= deep + 1.0)
}
/// Apps that every Windows has, so that the pictures of the dock show nothing of this computer.
const USUAL: [&str; 7] = ["File Explorer", "Terminal", "Notepad", "Calculator", "Paint", "Photos", "Settings"];
fn usual(s: &Shell, name: &str) -> String {
    s.apps.apps.iter().find(|a| a.name == name).map_or_else(|| name.to_string(), |a| a.id.clone())
}
/// A window that nobody has. The numbers are ones that no real window is likely to have.
const NOBODY: isize = 0x7FF0_0000;
fn opened(s: &mut Shell, n: isize, name: &str, title: &str) {
    let app = usual(s, name);
    // The owner falls back to the program name when Windows lists the app in another language.
    let w = Window { id: NOBODY + n, title: title.into(), exe: name.into(), app, screen: s.monitor.id, minimised: false, maximised: false };
    s.wins.push(w);
}
/// A dock of made-up windows: two pinned apps with some, one with none, and two that are only open.
fn docked(s: &mut Shell) {
    s.wins.clear();
    s.tasks.clear();
    s.slots.clear();
    s.bud_drop();
    let pins: Vec<String> = ["File Explorer", "Terminal", "Calculator"].iter().map(|n| usual(s, n)).collect();
    s.dock.pins = Some(pins);
    s.show_pins();
    opened(s, 1, "File Explorer", "Pictures");
    opened(s, 2, "File Explorer", "Downloads");
    opened(s, 3, "Terminal", "Windows PowerShell");
    opened(s, 4, "Notepad", "What to take to the lake on Sunday, and who brings what of it - Notepad");
    opened(s, 5, "Paint", "A map.png - Paint");
    s.relay();
    s.settle();
}
/// The wheel, turned over an app of the dock.
fn spin(s: &mut Shell, by: i32, name: &str) {
    let (at, k) = (icon_at(s, name), s.monitor.scale);
    s.over_hand(Ev::Move, at);
    s.event(Ev::Wheel(by, (at.0 * k) as i32, (at.1 * k) as i32));
}
/// A ribbon of five windows, two of them seen: the others wait behind those.
fn ribbon(s: &Shell) -> Vec<Win> {
    let wide = ((s.g.w - 30.0) / 2.0).round();
    let half = |right: bool| rect(if right { 20.0 + wide } else { 10.0 }, 54.0, wide, s.g.h - 64.0);
    let room = rect(20.0, 0.0, s.g.w - 40.0, s.g.h);
    let rests = crate::shell::overview::layout::side_by_side(&[half(false); 5], 10.0, room);
    let mut all = made_up(s, 3);
    let app = all.swap_remove(0).app;
    let win = |(n, rest): (usize, Rect)| Win {
        h: n as isize + 1,
        desk: Some(0),
        at: half(n > 2),
        rest: Some(rest),
        through: false,
        title: format!("Window {}", n + 1),
        app: app.clone(),
    };
    rests.into_iter().enumerate().map(win).collect()
}
fn mid(s: &Shell, id: &Id) -> (f32, f32) {
    s.spots.iter().rev().find(|p| p.0 == *id).map_or((-1.0, -1.0), |p| p.1.middle())
}
fn icon_at(s: &Shell, name: &str) -> (f32, f32) {
    mid(s, &Id::Dock(usual(s, name)))
}
fn rest_on(s: &mut Shell, name: &str) {
    let at = icon_at(s, name);
    s.over_hand(Ev::Move, at);
}
fn click_at(s: &mut Shell, at: (f32, f32), b: Button) {
    type Make = fn(i32, i32) -> Ev;
    s.over_hand(Ev::Move, at);
    let (down, up): (Make, Make) = match b {
        Button::Left => (|x, y| Ev::Press(Button::Left, x, y), |x, y| Ev::Release(Button::Left, x, y)),
        Button::Middle => (|x, y| Ev::Press(Button::Middle, x, y), |x, y| Ev::Release(Button::Middle, x, y)),
        Button::Right => (|x, y| Ev::Press(Button::Right, x, y), |x, y| Ev::Release(Button::Right, x, y)),
    };
    s.over_hand(down, at);
    s.over_hand(up, at);
}
fn menu_of(s: &mut Shell, name: &str) {
    let at = icon_at(s, name);
    click_at(s, at, Button::Right);
}
/// What Windows would say about the files File Explorer had open.
fn recent(s: &mut Shell) {
    let app = usual(s, "File Explorer");
    let file = |n: &str| Jump { name: n.into(), target: format!("C:\\Nobody\\{n}"), arguments: String::new() };
    s.message(Msg::Jumps(app, ["Notes for Sunday.txt", "A map.png", "Tickets for the train to the lake, both ways.pdf", "Budget.xlsx"].map(file).into()));
}
fn out(s: &Shell, name: &str, menu: bool) -> bool {
    s.dock.up && s.dock.shown.as_ref().is_some_and(|b| b.app == usual(s, name) && b.menu == menu)
}
/// Is all of the bud on the screen, and above the dock?
fn in_sight(s: &mut Shell) -> bool {
    let b = s.bud_box();
    b.x >= 0.0 && b.right() <= s.g.w && b.y >= s.bar() - 1.0 && b.bottom() <= s.g.h - s.dock_h()
}
/// The bud is gone and nothing of it is left, and nothing runs.
fn put_away(s: &mut Shell) -> bool {
    !s.dock.up && s.dock.shown.is_none() && s.dock.stage.is_none() && s.dock.h.x == 0.0 && s.open.is_none() && !s.restless()
}
fn pinned_order(s: &Shell, names: &[&str]) -> bool {
    s.apps.pins.iter().eq(names.iter().map(|n| usual(s, n)).collect::<Vec<_>>().iter())
}
fn docked_order(s: &Shell, names: &[&str]) -> bool {
    s.tasks.iter().map(|t| &t.id).eq(names.iter().map(|n| usual(s, n)).collect::<Vec<_>>().iter())
}
fn offers(s: &Shell, name: &str, row: Row) -> bool {
    s.bud_rows(&usual(s, name)).contains(&row)
}

/// Today and so many days on.
fn day(s: &Shell, n: i64) -> Date {
    s.today().plus(n)
}
/// Twelve days on, or as far as the sheet of this month goes.
fn far(s: &Shell) -> Date {
    (2..=12).rev().map(|n| day(s, n)).find(|d| s.spots.iter().any(|p| p.0 == Id::Day(d.number()))).unwrap_or_else(|| day(s, 2))
}
/// Events and calendars that nobody has, in files of the tour's own home.
fn diary(s: &mut Shell) {
    s.diary.kept = std::env::var_os("SUAVE_HOME").is_some();
    s.planner.kept = s.diary.kept;
    if !s.diary.kept {
        return;
    }
    let home = crate::os::home();
    let _ = std::fs::create_dir_all(&home);
    for f in ["agenda.txt", "calendars.txt", "todo.txt", "reminded", "holidays.ics"] {
        let _ = std::fs::remove_file(home.join(f));
    }
    let (a, b, c) = (iso(day(s, 0)), iso(day(s, 1)), iso(day(s, 3)));
    let agenda = format!(
        "# the tour's own\n{a} 09:30 standup [every weekday]\n{a} 12:00-13:00 lunch with Ana\n{a} 15:00 dentist [remind 30 min]\n{b} 18:30 film at the old cinema\n{c}..{} holiday\n{b} birthday Ana [every year]\n",
        iso(day(s, 5))
    );
    let _ = std::fs::write(home.join("agenda.txt"), agenda);
    let _ = std::fs::write(home.join("todo.txt"), format!("- [ ] pay rent {a}\n- [ ] Buy milk\n"));
    let stamp = |d: Date| format!("{:04}{:02}{:02}", d.y, d.m, d.d);
    let ics = format!(
        "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Team\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Design review\r\nDTSTART:{}T160000\r\nDTEND:{}T170000\r\nLOCATION:Room 4\r\nURL:https://example.org/meet\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:2\r\nSUMMARY:Founders day\r\nDTSTART;VALUE=DATE:{}\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:3\r\nSUMMARY:Planning\r\nDTSTART;TZID=Asia/Tokyo:{}T100000\r\nRRULE:FREQ=WEEKLY;COUNT=8\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        stamp(day(s, 0)),
        stamp(day(s, 0)),
        stamp(day(s, 8)),
        stamp(day(s, 2))
    );
    let file = home.join("holidays.ics");
    let _ = std::fs::write(&file, ics);
    let _ = std::fs::write(home.join("calendars.txt"), format!("2\tshown\t\t{}\n", file.display()));
    let _ = std::fs::write(home.join("reminded"), format!("{}", s.now));
}
fn iso(d: Date) -> String {
    crate::base::agenda::iso(d)
}
fn agenda_on_disk() -> String {
    std::fs::read_to_string(crate::os::home().join("agenda.txt")).unwrap_or_default()
}
fn titles(s: &Shell) -> Vec<String> {
    s.diary.book.entries().map(|e| e.title.clone()).collect()
}
fn own(s: &Shell, title: &str) -> u32 {
    s.diary.book.entries().find(|e| e.title == title).map_or(0, |e| e.key)
}
fn pointed_at(s: &mut Shell, id: Id) -> bool {
    let at = mid(s, &id);
    s.over_hand(Ev::Move, at);
    at.0 >= 0.0
}
fn press_at(s: &mut Shell, at: (f32, f32)) {
    s.over_hand(Ev::Move, at);
    s.over_hand(|x, y| Ev::Press(Button::Left, x, y), at);
}
fn release_at(s: &mut Shell, at: (f32, f32)) {
    s.over_hand(Ev::Move, at);
    s.over_hand(|x, y| Ev::Release(Button::Left, x, y), at);
}
/// The time of day now, in minutes.
fn minute(s: &Shell) -> u16 {
    (s.now.rem_euclid(86_400) / 60) as u16
}

fn fits(s: &mut Shell) -> bool {
    s.leaf_end.0 == s.page && (s.leaf_end.1 - s.page_h(s.page)).abs() < 0.5
}
/// A release that is made up, with the notes it might have: none, a few, or more than there is room for.
fn release(notes: usize) -> Release {
    let all = [
        "A list of all shortcuts, one key away",
        "An overview of every desktop",
        "Lighter on memory",
        "Updating from this page, and from the line that installs it, which now also says what is new before it does anything",
        "A menu for a right click in the dock",
        "Names for screen readers",
    ];
    Release { version: Version([0, 2, 0]), notes: all.iter().cycle().take(notes).map(|n| n.to_string()).collect() }
}
/// As if it had come from the thread that asks: on a tour nothing is ever asked.
fn told(s: &mut Shell, step: Step) {
    s.message(Msg::Update(step, false));
}

// ---- what is carried over the dock

const FOLDER: &str = r"C:\Windows\Web";
/// As if another program dragged these here.
fn carried(s: &mut Shell, things: &[(Kind, &str)]) {
    let things = things.iter().map(|(kind, id)| Thing { kind: *kind, id: if *kind == Kind::App { usual(s, id) } else { id.to_string() }, name: id.to_string() }).collect();
    s.event(Ev::Carried(things));
}
fn over(s: &mut Shell, at: (f32, f32)) {
    s.over_hand(Ev::Over, at);
}
/// Between these two in the dock, at the height of the icons.
fn between(s: &Shell, a: &str, b: &str) -> (f32, f32) {
    let (a, b) = (icon_at(s, a), icon_at(s, b));
    ((a.0 + b.0) / 2.0, a.1)
}
fn gap_at(s: &Shell) -> Option<usize> {
    s.slots.iter().filter(|x| x.there.goal > 0.0).position(|x| x.id == crate::shell::dock::carry::GAP_ID)
}
fn onto(s: &Shell, name: &str, can: bool) -> bool {
    s.dock.carry.as_ref().is_some_and(|c| c.onto == Some((usual(s, name), can)))
}
/// Nothing is left of what was carried, and nothing runs.
fn let_go_of(s: &mut Shell) -> bool {
    s.dock.carry.is_none() && s.dock.flight.is_none() && s.slots.iter().all(|x| !crate::shell::dock::carry::ghost(&x.id)) && !s.restless()
}
/// Press on an icon and pull it to this place.
fn pull_icon(s: &mut Shell, name: &str, to: (f32, f32)) {
    let from = icon_at(s, name);
    s.over_hand(Ev::Move, from);
    s.over_hand(|x, y| Ev::Press(Button::Left, x, y), from);
    s.over_hand(Ev::Move, ((from.0 + to.0) / 2.0, from.1 - 14.0));
    s.over_hand(Ev::Move, to);
}
fn release_here(s: &mut Shell) {
    let at = s.mouse.unwrap_or_default();
    s.over_hand(|x, y| Ev::Release(Button::Left, x, y), at);
}
/// Press on an icon and pull it well away above the dock.
fn pull_up(s: &mut Shell, name: &str) {
    let at = icon_at(s, name);
    pull_icon(s, name, (at.0, at.1 - 140.0));
}
const PROMPT: &str = r"C:\Windows\System32\cmd.exe";
const MADE_UP: &str = "Microsoft.AutoGenerated.{tour}";
fn refused(s: &Shell, app: &str) -> bool {
    s.dock.carry.as_ref().is_some_and(|c| c.onto == Some((app.to_owned(), false))) && crate::os::drag::said() == Some(Allow::Nothing)
}
/// Press on an app in the grid of the search.
fn press_hit(s: &mut Shell, name: &str) {
    let app = usual(s, name);
    let Some(k) = s.hits.iter().position(|h| h.what == What::App(app.clone())) else { return };
    let at = mid(s, &Id::Hit(k));
    s.over_hand(Ev::Move, at);
    s.over_hand(|x, y| Ev::Press(Button::Left, x, y), at);
}
/// The search, pulled out of, over this place.
fn pull_to(s: &mut Shell, at: (f32, f32)) {
    s.over_hand(Ev::Move, at);
}
fn dropped(s: &mut Shell) {
    let at = s.mouse.unwrap_or_default();
    s.over_hand(Ev::Dropped, at);
}
fn nothing_pinned(s: &mut Shell) {
    docked(s);
    s.wins.clear();
    s.tasks.clear();
    s.slots.clear();
    s.dock.pins = Some(vec![]);
    s.show_pins();
    s.relay();
    s.settle();
}

/// Everything that can be clicked is on the screen, and a click in its middle is taken.
fn all_reachable(s: &mut Shell) -> bool {
    let off: Vec<_> = s
        .spots
        .iter()
        .filter(|(_, r)| r.w > 0.0 && r.h > 0.0)
        .filter(|(_, r)| r.x < -0.5 || r.y < -0.5 || r.right() > s.g.w + 0.5 || r.bottom() > s.g.h + 0.5 || !s.takes(r.cx(), r.cy()))
        .cloned()
        .collect();
    if !off.is_empty() {
        println!("cannot be clicked at {:?}: {off:?}", s.bar_at);
    }
    off.is_empty()
}
/// The `n`th file of the folder in SUAVE_SLOW, for measuring by hand what large files do to the card of Quick Look.
fn glance_one(s: &mut Shell, n: usize) {
    let Some(at) = std::env::var_os("SUAVE_SLOW") else { return };
    let mut all: Vec<_> = std::fs::read_dir(at).into_iter().flatten().flatten().map(|e| e.path().to_string_lossy().into_owned()).collect();
    all.sort();
    if let Some(f) = all.get(n) {
        println!("asked for {f} at {:?}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap());
        s.glance_at(f, rect(900.0, 700.0, 200.0, 40.0));
    }
}
/// What the open panel offers to click lies in the box it was said to stand in.
fn contents_inside(s: &mut Shell) -> bool {
    let Some(b) = s.open.and_then(|p| s.panel_box(p)) else { return false };
    let its = |id: &Id| {
        matches!(
            id,
            Id::Play | Id::Previous | Id::Next | Id::MonthOn | Id::MonthBack | Id::Rail(_) | Id::Volume | Id::Dark | Id::Awake | Id::Set(..) | Id::Slide(_) | Id::Preset(_)
        ) || matches!(id, Id::Half(_) | Id::Field | Id::Hit(_) | Id::SignOut | Id::Hibernate)
    };
    let of: Vec<_> = s.spots.iter().filter(|p| its(&p.0) && p.1.w > 0.0 && p.1.h > 0.0).collect();
    let out: Vec<_> = of.iter().filter(|(_, r)| r.x < b.x - 1.0 || r.y < b.y - 1.0 || r.right() > b.right() + 1.0 || r.bottom() > b.bottom() + 1.0).collect();
    if !out.is_empty() || of.is_empty() {
        println!("not inside {b:?} at {:?}: {out:?} of {}", s.bar_at, of.len());
    }
    out.is_empty() && !of.is_empty()
}
/// Has the bar arrived at this side, and everything with it come to stand?
fn arrived(s: &Shell, side: Side) -> bool {
    s.bar_at == side && s.dock_at == s.wanted_sides().1 && !s.rise.moving() && s.rise.x == 1.0 && !s.dock_d.moving() && !s.quick_d.moving()
}
/// Another song begins, and says its name.
fn next_song(s: &mut Shell) {
    if let Some(mut t) = s.track.clone() {
        t.title = format!("{} again", t.title);
        s.message(Msg::Track(Some(t)));
    }
}
/// As on a screen of 1280 by 720, which 1920 by 1080 is at 150 %. The picture has it in its corner.
fn small_screen(s: &mut Shell, on: bool) {
    let (w, h) = if on { (1280.0, 720.0) } else { (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale) };
    (s.g.w, s.g.h) = (w, h);
    s.dock_w = s.dock_room();
    s.settle();
    s.touch();
}
/// Everything once with the bar at one side. `$n`: the answer of the setting; `$side`: where that is.
macro_rules! placed {
    ($name:literal, $n:literal, $side:expr) => {
        vec![
            Part($name),
            Now(|s| s.set(Opt::Side, $n)),
            Wait(110),
            Shot(concat!("p-", $name, "-00-on-the-way")),
            Until(|s| arrived(s, $side)),
            // No name under a pointer that was left somewhere.
            Now(|s| s.event(Ev::Leave)),
            Wait(700),
            Check(concat!($name, ": the bar is there, and the dock across from it"), |s| arrived(s, $side) && s.dock_at == $side.across()),
            Shot(concat!("p-", $name, "-01-rest")),
            Check(concat!($name, ": all of it can be clicked"), all_reachable),
            Check(concat!($name, ": and the timer counts in the pill"), |s| {
                s.planner_act(&Id::Counting(false));
                s.start_timer(299);
                true
            }),
            Wait(900),
            Shot(concat!("p-", $name, "-02-timer")),
            Check(concat!($name, ": the timer can be clicked"), |s| all_reachable(s) && s.spots.iter().any(|p| p.0 == Id::Tick)),
            Now(|s| {
                s.planner_close();
                s.planner.timer = None;
                s.planner.drawn.0 = None;
                s.touch();
            }),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(70),
            Shot(concat!("p-", $name, "-03-home-mid")),
            Wait(800),
            Shot(concat!("p-", $name, "-04-home")),
            Check(concat!($name, ": home stands beside the bar with what is in it"), |s| contents_inside(s) && all_reachable(s)),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(70),
            Shot(concat!("p-", $name, "-05-quick-mid")),
            Wait(800),
            Shot(concat!("p-", $name, "-06-quick")),
            Check(concat!($name, ": quick settings hang at the far end"), |s| contents_inside(s) && all_reachable(s)),
            Now(|s| s.quick(Page::Bar)),
            Wait(900),
            Shot(concat!("p-", $name, "-07-settings")),
            Check(concat!($name, ": and so do the settings"), |s| contents_inside(s) && all_reachable(s) && fits(s)),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| s.show(Some(Panel::Sheet))),
            Wait(900),
            Shot(concat!("p-", $name, "-08-sheet")),
            Check(concat!($name, ": the sheet fits"), |s| contents_inside(s) && all_reachable(s)),
            Now(|s| s.show(Some(Panel::Session))),
            Wait(800),
            Shot(concat!("p-", $name, "-09-session")),
            Check(concat!($name, ": the ways to stop can be clicked"), all_reachable),
            Now(|s| s.show(None)),
            Wait(500),
            Now(next_song),
            Wait(700),
            Shot(concat!("p-", $name, "-10-song")),
            Wait(3200),
            Now(|s| {
                s.message(Msg::Toast(Event::New(note(7, "Lunch on Sunday?", "I can bring the bread, if you bring the rest."))));
            }),
            Wait(700),
            Shot(concat!("p-", $name, "-11-news")),
            Check(concat!($name, ": a notification takes clicks where it is"), all_reachable),
            Now(|s| {
                s.whole.now = None;
                s.settle();
            }),
            Wait(500),
            Now(|s| s.louder()),
            Wait(400),
            Shot(concat!("p-", $name, "-12-volume")),
            Now(|s| s.on_key(Key::Next)),
            Wait(700),
            Shot(concat!("p-", $name, "-13-switcher")),
            Check(concat!($name, ": the switcher can be clicked"), all_reachable),
            Now(|s| s.on_key(Key::Cancel)),
            Wait(600),
            Now(|s| rest_on(s, "File Explorer")),
            Until(|s| s.dock.up),
            Wait(900),
            Shot(concat!("p-", $name, "-14-previews")),
            Check(concat!($name, ": the pictures swell out of the dock, beside it"), |s| out(s, "File Explorer", false) && in_sight(s) && all_reachable(s)),
            Check(concat!($name, ": and the pointer can go up into them"), |s| {
                let at = mid(s, &Id::Card(NOBODY + 2));
                s.over_hand(Ev::Move, at);
                s.hot == Some(Id::Card(NOBODY + 2))
            }),
            Now(|s| s.event(Ev::Leave)),
            Wait(900),
            Now(|s| {
                menu_of(s, "File Explorer");
                recent(s);
            }),
            Wait(900),
            Shot(concat!("p-", $name, "-15-menu")),
            Check(concat!($name, ": the menu too"), |s| out(s, "File Explorer", true) && in_sight(s) && all_reachable(s)),
            Now(|s| key(s, ESCAPE)),
            Wait(600),
            Now(|s| {
                let at = icon_at(s, "File Explorer");
                let to = icon_at(s, "Paint");
                s.over_hand(Ev::Move, at);
                s.over_hand(|x, y| Ev::Press(Button::Left, x, y), at);
                s.over_hand(Ev::Move, to);
            }),
            Wait(300),
            Shot(concat!("p-", $name, "-16-pull")),
            Now(|s| {
                let at = icon_at(s, "Paint");
                s.over_hand(|x, y| Ev::Release(Button::Left, x, y), at);
            }),
            Check(concat!($name, ": an icon is pulled along the dock"), |s| s.tasks.first().is_some_and(|t| t.id != usual(s, "File Explorer"))),
            Now(|s| {
                s.event(Ev::Leave);
                docked(s);
            }),
            Wait(600),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(70),
            Shot(concat!("p-", $name, "-17-search-mid")),
            Wait(800),
            Shot(concat!("p-", $name, "-18-search")),
            Check(concat!($name, ": the search comes out of the dock's side"), |s| contents_inside(s) && all_reachable(s)),
            Now(|s| s.show(None)),
            Wait(600),
            Now(|s| many(s, 4)),
            Wait(1200),
            Shot(concat!("p-", $name, "-19-desktops")),
            Check(concat!($name, ": the desktops keep clear of the bar"), |s| {
                let taken = Side::ALL.map(|x| s.thick(x));
                s.spots
                    .iter()
                    .filter(|p| matches!(p.0, Id::Over(Zone::Desk(_) | Zone::Add)))
                    .all(|(_, r)| r.y >= taken[0] && r.right() <= s.g.w - taken[1] && r.bottom() <= s.g.h - taken[2] && r.x >= taken[3])
            }),
            Now(|s| key(s, ESCAPE)),
            Wait(700),
            Now(|s| small_screen(s, true)),
            Wait(700),
            Shot(concat!("p-", $name, "-20-small")),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(800),
            Shot(concat!("p-", $name, "-21-small-home")),
            Check(concat!($name, ": home fits a small screen"), |s| contents_inside(s) && all_reachable(s)),
            Now(|s| s.quick(Page::Bar)),
            Wait(900),
            Shot(concat!("p-", $name, "-22-small-settings")),
            Check(concat!($name, ": the settings fit it too"), |s| contents_inside(s) && all_reachable(s)),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| menu_of(s, "File Explorer")),
            Wait(900),
            Shot(concat!("p-", $name, "-23-small-menu")),
            Check(concat!($name, ": and the menu"), |s| in_sight(s) && all_reachable(s)),
            Now(|s| key(s, ESCAPE)),
            Wait(600),
            Now(|s| small_screen(s, false)),
            Wait(600),
        ]
    };
}
/// The most pixels of one picture that may differ by more than a shade while the dock stands at a side of the screen. A whole
/// picture of an upright side now and then comes out of Direct2D a pixel away from the parts painted before, where the foot of the
/// dock leaves the frame; what is left behind from an earlier picture is hundreds.
const UPRIGHT_FAR: u32 = 100;
/// The bar and the dock at every side.
fn places() -> Vec<Do> {
    let mut all = vec![
        Round("place"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            // What the rounds before came to is kept for their own check.
            s.g.exact.before = std::mem::take(&mut s.g.exact.far);
            s.staged = true;
            s.apps.apps.retain(|a| USUAL.contains(&a.name.as_str()));
            s.sys.measure(false);
            s.cpu.set(0.24);
            s.memory.set(0.42);
            s.wear(true);
            docked(s);
        }),
        Dress("dusk"),
        Music(true),
        Wait(1500),
    ];
    all.extend(placed!("bottom", 1, Side::Bottom));
    all.extend(placed!("left", 2, Side::Left));
    all.extend(placed!("right", 3, Side::Right));
    all.extend(placed!("top", 0, Side::Top));
    all.extend(vec![
        Part("moving"),
        // Changed with the settings open: they go along.
        Now(|s| s.quick(Page::Bar)),
        Wait(900),
        Check("the side can be chosen on the page of the bar", |s| set(s, Opt::Side, 2)),
        Wait(60),
        Shot("p-move-0"),
        Wait(60),
        Shot("p-move-1"),
        Check("while it is on its way the bar has not left the screen's side", |s| s.bar_at == Side::Top && s.rise.x < 1.0),
        Until(|s| arrived(s, Side::Left) && s.open == Some(Panel::Quick)),
        Wait(900),
        Shot("p-move-2"),
        Check("and there the settings are open again, on the same page", |s| s.open == Some(Panel::Quick) && s.page == Page::Bar && contents_inside(s)),
        Check("the dock can be given a side of its own", |s| set(s, Opt::Side, 0)),
        Until(|s| arrived(s, Side::Top) && s.open == Some(Panel::Quick)),
        Now(|s| s.quick(Page::Dock)),
        Wait(900),
        Check("from the page of the dock", |s| set(s, Opt::DockSide, 2)),
        Until(|s| s.dock_at == Side::Left && !s.dock_d.moving()),
        Wait(900),
        Shot("p-move-3-dock-left"),
        Check("the dock is at the left, with the settings still open", |s| s.open == Some(Panel::Quick) && s.dock_at == Side::Left && all_reachable(s)),
        Now(|s| s.show(None)),
        Wait(600),
        Check("the bar can come to the side the dock was told", |s| {
            s.set(Opt::Side, 2);
            true
        }),
        Until(|s| arrived(s, Side::Left)),
        Wait(700),
        Check("and the dock stays there, on the bar", |s| s.dock_at == Side::Left && s.stacked() && all_reachable(s)),
        Shot("p-move-4-on-the-bar"),
        Now(|s| {
            s.set(Opt::DockSide, 4);
            s.set(Opt::Side, 0);
        }),
        Until(|s| arrived(s, Side::Top)),
        Wait(700),
        Check("asked for the top with the bar there, it stands on the bar", |s| s.dock_at == Side::Top && s.stacked() && all_reachable(s)),
        Shot("p-move-5-dock-top"),
        Now(|s| s.set(Opt::Side, 1)),
        Until(|s| arrived(s, Side::Bottom)),
        Wait(900),
        Shot("p-move-6-left-behind"),
        Check("and stays at the top when the bar leaves it", |s| s.dock_at == Side::Top && !s.stacked() && all_reachable(s)),
        // Light, and a high bar and a low one.
        Now(|s| {
            as_made(s);
            lit(s, false);
            s.set(Opt::Side, 2);
        }),
        Until(|s| arrived(s, Side::Left)),
        Wait(900),
        Shot("p-light-left"),
        Now(|s| s.show(Some(Panel::Home))),
        Wait(900),
        Shot("p-light-left-home"),
        Now(|s| s.show(None)),
        Wait(500),
        Now(|s| s.set(Opt::Side, 1)),
        Until(|s| arrived(s, Side::Bottom)),
        Wait(900),
        Shot("p-light-bottom"),
        Now(|s| {
            let was = s.prefs.clone();
            s.prefs.bar_height = 56.0;
            s.apply(&was);
        }),
        Wait(900),
        Shot("p-high-bottom"),
        Check("a high bar holds everything in its middle", all_reachable),
        Now(|s| s.set(Opt::Side, 3)),
        Until(|s| arrived(s, Side::Right)),
        Now(|s| s.set(Opt::LoadPercent, 0)),
        Wait(900),
        Shot("p-high-right"),
        Check("and upright", all_reachable),
        Now(|s| {
            let was = s.prefs.clone();
            s.prefs.bar_height = 36.0;
            s.apply(&was);
        }),
        Wait(900),
        Shot("p-low-right"),
        Now(|s| s.set(Opt::LoadPercent, 0)),
        Now(|s| s.set(Opt::Side, 0)),
        Until(|s| arrived(s, Side::Top)),
        Wait(900),
        Shot("p-low-top"),
        Check("a low one too", all_reachable),
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        // The music as a liquid, glass, and everything the pill can hold.
        Now(|s| {
            s.set(Opt::Side, 2);
            s.set(Opt::Music, 2);
        }),
        Until(|s| arrived(s, Side::Left)),
        Wait(900),
        Shot("p-liquid-left"),
        Now(|s| s.set(Opt::Side, 1)),
        Until(|s| arrived(s, Side::Bottom)),
        Wait(900),
        Shot("p-liquid-bottom"),
        Now(|s| {
            s.set(Opt::Music, 1);
            s.set(Opt::Material, 1);
            s.set(Opt::Side, 3);
        }),
        Until(|s| arrived(s, Side::Right)),
        Wait(900),
        Shot("p-glass-right"),
        Now(|s| s.show(Some(Panel::Home))),
        Wait(900),
        Shot("p-glass-right-home"),
        Now(|s| s.show(None)),
        Wait(500),
        Now(|s| {
            s.set(Opt::Material, 0);
            s.set(Opt::Clock, 2);
            s.set(Opt::Seconds, 0);
            s.set(Opt::Dated, 2);
            s.set(Opt::Side, 2);
            s.start_timer(3723);
        }),
        Until(|s| arrived(s, Side::Left)),
        Wait(1200),
        Shot("p-pill-full"),
        Check("an upright pill holds the seconds, the day and a long timer", all_reachable),
        Now(|s| {
            s.planner_close();
            s.planner.timer = None;
            s.planner.drawn.0 = None;
            as_made(s);
        }),
        Until(|s| arrived(s, Side::Top)),
        // And at rest nothing goes on, at any side.
        Music(false),
        Now(|s| s.set(Opt::Side, 2)),
        Until(|s| arrived(s, Side::Left)),
        Wait(2500),
        Check("standing at the left nothing runs", |s| !s.restless()),
        Now(|s| s.set(Opt::Side, 1)),
        Until(|s| arrived(s, Side::Bottom)),
        Wait(2500),
        Check("nor at the bottom", |s| !s.restless()),
        Now(|s| as_made(s)),
        Until(|s| arrived(s, Side::Top)),
        Wait(900),
        Check("at any side, painting in parts is what painting it whole gives, but for a pixel at a foot", |s| {
            println!("exact at the sides: most pixels of one picture off by more than 3: {}", s.g.exact.far);
            let ok = s.g.exact.far <= UPRIGHT_FAR;
            s.g.exact.far = s.g.exact.before;
            ok
        }),
    ]);
    all
}

/// A battery that is made up.
fn battery(s: &mut Shell, percent: u8, charging: bool) {
    s.on_battery(Some(Battery { percent, charging, plugged: charging, left: (!charging).then_some(percent as u32 * 180) }));
    s.touch();
}
/// Three layouts, two of them of one language, and somebody who listens.
fn has_items(s: &mut Shell) {
    let of = |id, short: &str, land: &str, name: &str, keys: &str| Tongue { id, short: short.into(), land: land.into(), name: name.into(), keys: keys.into() };
    s.items.tongues = vec![
        of(1, "EN", "GB", "English (United Kingdom)", "United States-International"),
        of(2, "EN", "US", "English (United States)", "US"),
        of(3, "DE", "DE", "German (Germany)", "German"),
    ];
    s.items.tongue = 1;
    s.items.mic = vec!["Sound Recorder".into()];
    battery(s, 64, false);
    s.settle();
}
/// A place on the bar where nothing is.
fn bare(s: &Shell) -> (f32, f32) {
    s.bar_at.point(s.screen(), s.bar_at.length(s.screen()) * 0.29, s.bar() / 2.0)
}
fn right_click(s: &mut Shell, id: Id) {
    let at = mid(s, &id);
    click_at(s, at, Button::Right);
}
fn there(s: &Shell, id: Id) -> bool {
    s.spots.iter().any(|p| p.0 == id)
}
fn menu_out(s: &Shell, kind: Menu) -> bool {
    s.open == Some(Panel::Bar) && s.menu.up && s.menu.kind == kind
}
/// The menu is all on the screen, beyond the bar, and every line of it can be clicked.
fn menu_stands(s: &mut Shell) -> bool {
    let b = s.barmenu_box();
    let on_screen = b.x >= 0.0 && b.y >= 0.0 && b.right() <= s.g.w && b.bottom() <= s.g.h;
    let lines: Vec<_> = s.spots.iter().filter(|p| matches!(p.0, Id::Row(_))).cloned().collect();
    let all = s.barmenu_rows().iter().filter(|r| r.chooses()).count();
    on_screen
        && lines.len() == all
        && lines.iter().all(|(_, r)| r.x >= b.x - 1.0 && r.right() <= b.right() + 1.0 && r.y >= b.y - 1.0 && r.bottom() <= b.bottom() + 1.0 && s.takes(r.cx(), r.cy()))
}
/// Nothing is left of the menu: no panel, nothing that moves, and no click is taken where it was.
fn menu_gone(s: &mut Shell) -> bool {
    let beyond = s.bar_at.point(s.screen(), s.bar_at.length(s.screen()) * 0.29, s.bar() + 120.0);
    !s.menu.up && s.menu.h.x == 0.0 && s.open.is_none() && !s.takes(beyond.0, beyond.1) && !s.restless()
}
/// The items and the menus with the bar at one side.
macro_rules! sided {
    ($name:literal, $n:literal, $side:expr) => {
        vec![
            Now(|s| s.set(Opt::Side, $n)),
            Until(|s| arrived(s, $side)),
            Now(|s| s.event(Ev::Leave)),
            Wait(700),
            Shot(concat!("i-", $name, "-0-bar")),
            Check(concat!($name, ": the battery, the layout and the dot stand in the bar"), |s| {
                [Id::Battery, Id::Tongue, Id::Listening].into_iter().all(|id| there(s, id)) && all_reachable(s)
            }),
            Now(|s| right_click(s, Id::Logo)),
            Wait(900),
            Shot(concat!("i-", $name, "-1-mark")),
            Check(concat!($name, ": the menu of the mark swells out of the bar"), |s| menu_out(s, Menu::Mark) && menu_stands(s)),
            Now(|s| key(s, ESCAPE)),
            Wait(600),
            Now(|s| {
                let at = bare(s);
                click_at(s, at, Button::Right);
            }),
            Wait(900),
            Shot(concat!("i-", $name, "-2-empty")),
            Check(concat!($name, ": and so does that of an empty place"), |s| menu_out(s, Menu::Empty) && menu_stands(s)),
            Now(|s| key(s, ESCAPE)),
            Wait(600),
            Now(|s| right_click(s, Id::Tongue)),
            Wait(900),
            Shot(concat!("i-", $name, "-3-layouts")),
            Check(concat!($name, ": and the list of layouts"), |s| menu_out(s, Menu::Tongues) && menu_stands(s)),
            Now(|s| key(s, ESCAPE)),
            Wait(600),
            Now(|s| rest_over(s, Id::Listening)),
            Wait(500),
            Shot(concat!("i-", $name, "-4-tip")),
            Now(|s| s.event(Ev::Leave)),
            Now(|s| s.on_key(Key::Menu)),
            Wait(900),
            Check(concat!($name, ": Win+X opens it, with a line chosen"), |s| menu_out(s, Menu::Mark) && s.menu.sel == Some(Row::Bar(Deed::TaskManager))),
            Now(|s| s.on_key(Key::Menu)),
            Wait(600),
            Check(concat!($name, ": and again closes it, with nothing left"), menu_gone),
        ]
    };
}
/// The battery, the keyboard layout, who listens, do not disturb, and the menus of the bar.
fn items() -> Vec<Do> {
    let mut all = vec![
        Round("items"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            s.staged = true;
            s.apps.apps.retain(|a| USUAL.contains(&a.name.as_str()));
            s.sys.measure(false);
            s.cpu.set(0.24);
            s.memory.set(0.42);
            s.wear(true);
            s.whole.news.clear();
            s.whole.now = None;
            docked(s);
        }),
        Dress("dusk"),
        Wait(1500),
        Part("items"),
        Check("a computer without a battery shows none", |s| !there(s, Id::Battery) && !there(s, Id::Tongue) && !there(s, Id::Listening)),
        Now(has_items),
        Wait(800),
        Shot("i-01-bar"),
        Check("with one it stands in the bar, and so do the layout and the dot", |s| [Id::Battery, Id::Tongue, Id::Listening].into_iter().all(|id| there(s, id))),
        Check("its percent can be asked for", |s| {
            s.set(Opt::Percent, 0);
            s.prefs.percent
        }),
        Wait(700),
        Shot("i-02-percent"),
        Check("so can those of the processor and the memory", |s| {
            let before = s.rings;
            s.set(Opt::LoadPercent, 0);
            s.count(0, &[0.23, 1.0]);
            s.prefs.load_percent && before > 0.0
        }),
        Wait(700),
        Check("and each has room for its own", |s| {
            let wide = |s: &mut Shell, words: &str| s.g.width(words, 12.5, 600);
            wide(s, "88 %") <= 34.0 && wide(s, "100") <= 34.0
        }),
        Shot("i-02-usage"),
        Check("a figure that changes is painted by itself", |s| {
            s.count(0, &[0.24, 0.51]);
            s.used[..2] == [24, 51] && s.ringing > 0
        }),
        Wait(700),
        Shot("i-02-usage-next"),
        Now(|s| s.set(Opt::LoadPercent, 0)),
        Now(|s| battery(s, 40, true)),
        Wait(500),
        Shot("i-03-charging"),
        Now(|s| battery(s, 87, true)),
        Wait(300),
        Shot("i-03-charging-full"),
        Now(|s| battery(s, 16, false)),
        Wait(300),
        Check("at 16 % nothing is said", |s| s.whole.now.is_none()),
        Now(|s| battery(s, 15, false)),
        Wait(900),
        Shot("i-04-low"),
        Check("at 15 % it says that it runs low", |s| s.whole.now.as_ref().is_some_and(|n| n.0.source == items::RUNNING_LOW && n.0.title == "15 % left")),
        Now(|s| {
            s.whole.now = None;
            battery(s, 14, false);
        }),
        Wait(300),
        Check("and only once", |s| s.whole.now.is_none()),
        Now(|s| battery(s, 5, false)),
        Wait(900),
        Check("and once more at 5 %", |s| s.whole.now.as_ref().is_some_and(|n| n.0.title == "5 % left")),
        Now(|s| {
            s.whole.now = None;
            s.settle();
            battery(s, 64, false);
        }),
        Wait(700),
        Now(|s| rest_over(s, Id::Battery)),
        Wait(500),
        Shot("i-05-tip-battery"),
        Now(|s| rest_over(s, Id::Tongue)),
        Wait(500),
        Shot("i-05-tip-layout"),
        Now(|s| s.event(Ev::Leave)),
        Check("a click on the layout goes to the next", |s| s.poke(&Id::Tongue) && s.items.tongue == 2),
        Wait(500),
        Shot("i-06-next-layout"),
        Now(|s| right_click(s, Id::Tongue)),
        Wait(70),
        Shot("i-07-layouts-mid"),
        Wait(900),
        Shot("i-07-layouts"),
        Check("a right click lists them", |s| menu_out(s, Menu::Tongues) && menu_stands(s)),
        Check("the arrows go through the list, and Enter takes one", |s| {
            [0x28, 0x28, 0x28].into_iter().for_each(|k| key(s, k));
            let third = s.menu.sel == Some(Row::Tongue(2));
            key(s, ENTER);
            third && s.items.tongue == 3 && !s.menu.up && s.open.is_none()
        }),
        Wait(700),
        Check("and nothing is left of the list", menu_gone),
        Part("menus"),
        Now(|s| right_click(s, Id::Logo)),
        Wait(70),
        Shot("i-10-mark-mid"),
        Wait(900),
        Shot("i-10-mark"),
        Check("a right click on the mark gives the menu", |s| menu_out(s, Menu::Mark) && menu_stands(s)),
        Wait(300),
        Check("standing open, nothing runs", |s| !s.restless()),
        Now(|s| rest_over(s, Id::Row(Row::Bar(Deed::Devices)))),
        Wait(500),
        Shot("i-11-mark-pointed"),
        Check("the pointer chooses a line, and the arrows go on from there", |s| {
            key(s, 0x28);
            s.menu.sel == Some(Row::Bar(Deed::Disks))
        }),
        Check("Enter does it and closes", |s| {
            key(s, ENTER);
            s.menu.done == Some(Deed::Disks) && !s.menu.up && s.open.is_none()
        }),
        // However long that takes on a busy computer.
        Until(|s| s.menu.h.x == 0.0),
        Wait(300),
        Check("nothing is left", menu_gone),
        Now(|s| right_click(s, Id::Logo)),
        Wait(700),
        Check("Power opens the session screen", |s| s.poke(&Id::Row(Row::Bar(Deed::Power))) && s.open == Some(Panel::Session) && !s.menu.up),
        Wait(900),
        Shot("i-12-power"),
        Now(|s| s.show(None)),
        Wait(600),
        Now(|s| right_click(s, Id::Logo)),
        Wait(700),
        Check("a click elsewhere closes it, and does what was clicked", |s| s.poke(&Id::Island) && s.open == Some(Panel::Home) && !s.menu.up),
        Wait(900),
        Now(|s| s.show(None)),
        Wait(600),
        Now(|s| right_click(s, Id::Logo)),
        Wait(700),
        Now(|s| right_click(s, Id::Logo)),
        Wait(700),
        Check("the same click again only closes it", menu_gone),
        Now(|s| {
            let at = bare(s);
            click_at(s, at, Button::Right);
        }),
        Wait(70),
        Shot("i-13-empty-mid"),
        Wait(900),
        Shot("i-13-empty"),
        Check("an empty place of the bar has a menu of its own, where it was asked for", |s| {
            let at = bare(s).0;
            menu_out(s, Menu::Empty) && menu_stands(s) && (s.barmenu_box().cx() - at).abs() < 2.0
        }),
        Check("do not disturb can be turned on there", |s| s.poke(&Id::Row(Row::Bar(Deed::Quiet))) && s.prefs.quiet && !s.menu.up),
        Wait(700),
        Shot("i-14-quiet"),
        Check("then the bell is crossed, and what comes waits without a word", |s| {
            let before = s.whole.unseen;
            s.message(Msg::Toast(Event::New(note(7, "Lunch on Sunday?", "I can bring the bread."))));
            s.whole.now.is_none() && s.whole.unseen == before + 1 && there(s, Id::Status(Page::News))
        }),
        Now(|s| rest_over(s, Id::Status(Page::News))),
        Wait(500),
        Shot("i-14-quiet-tip"),
        Now(|s| {
            s.event(Ev::Leave);
            s.quick(Page::News);
        }),
        Wait(900),
        Shot("i-15-notifications"),
        Check("do not disturb stands where the notifications are", |s| there(s, Id::Set(Opt::Quiet, 0)) && fits(s)),
        Check("and can be turned off there", |s| set(s, Opt::Quiet, 0) && !s.prefs.quiet),
        Wait(700),
        Shot("i-15-notifications-off"),
        Now(|s| s.quick(Page::Main)),
        Wait(900),
        Shot("i-16-quick"),
        Check("quick settings say how long the battery lasts", |s| fits(s) && s.items.battery.is_some_and(|b| b.left.is_some())),
        Now(|s| s.quick(Page::Bar)),
        Wait(900),
        Shot("i-17-settings-bar"),
        Check("the page of the bar offers what there is", |s| {
            there(s, Id::Set(Opt::Battery, 0)) && there(s, Id::Set(Opt::Language, 0)) && there(s, Id::Set(Opt::Listening, 0)) && fits(s)
        }),
        Now(|s| s.quick(Page::Notes)),
        Wait(900),
        Shot("i-18-settings-notes"),
        Check("and that of notifications the quiet", |s| there(s, Id::Set(Opt::Quiet, 0)) && fits(s)),
        Now(|s| s.quick(Page::Bar)),
        Wait(900),
        Check("each can be taken out of the bar", |s| set(s, Opt::Battery, 0) && set(s, Opt::Language, 0) && set(s, Opt::Listening, 0)),
        Now(|s| s.show(None)),
        Wait(900),
        Check("and then it is not there", |s| !there(s, Id::Battery) && !there(s, Id::Tongue) && !there(s, Id::Listening)),
        Now(|s| right_click(s, Id::Logo)),
        Wait(300),
        Now(|s| right_click(s, Id::Logo)),
        Now(|s| {
            s.set(Opt::Battery, 0);
            s.set(Opt::Language, 0);
            s.set(Opt::Listening, 0);
        }),
        Wait(900),
        Check("turned around half way it goes back all the same", menu_gone),
        Part("sides"),
    ];
    all.extend(sided!("left", 2, Side::Left));
    all.extend(sided!("right", 3, Side::Right));
    all.extend(sided!("bottom", 1, Side::Bottom));
    all.extend(sided!("top", 0, Side::Top));
    all.extend(vec![
        // Light, and on glass.
        Now(|s| lit(s, false)),
        Wait(900),
        Shot("i-light-0-bar"),
        Now(|s| right_click(s, Id::Logo)),
        Wait(900),
        Shot("i-light-1-mark"),
        Now(|s| key(s, ESCAPE)),
        Wait(600),
        Now(|s| battery(s, 12, false)),
        Wait(400),
        Now(|s| {
            s.whole.now = None;
            s.settle();
        }),
        Wait(700),
        Shot("i-light-2-low"),
        Now(|s| right_click(s, Id::Tongue)),
        Wait(900),
        Shot("i-light-3-layouts"),
        Now(|s| key(s, ESCAPE)),
        Wait(600),
        Now(|s| {
            lit(s, true);
            battery(s, 64, false);
            s.set(Opt::Material, 1);
        }),
        Wait(900),
        Now(|s| {
            let at = bare(s);
            click_at(s, at, Button::Right);
        }),
        Wait(900),
        Shot("i-glass-empty"),
        Now(|s| key(s, ESCAPE)),
        Wait(600),
        // Music as a liquid: the crests make way for the menu on either side of the pill.
        Now(|s| {
            s.set(Opt::Material, 0);
            s.set(Opt::Music, 2);
        }),
        Music(true),
        Wait(900),
        Now(|s| right_click(s, Id::Logo)),
        Wait(900),
        Shot("i-liquid-mark"),
        Now(|s| {
            key(s, ESCAPE);
            let at = (s.g.w * 0.68, s.bar() / 2.0);
            click_at(s, at, Button::Right);
        }),
        Wait(900),
        Shot("i-liquid-empty"),
        Now(|s| key(s, ESCAPE)),
        Music(false),
        Wait(900),
        // 1280 by 720.
        Now(|s| {
            as_made(s);
            small_screen(s, true);
        }),
        Wait(700),
        Shot("i-small-0-bar"),
        Now(|s| right_click(s, Id::Logo)),
        Wait(900),
        Shot("i-small-1-mark"),
        Check("on a small screen the menu fits", menu_stands),
        Now(|s| key(s, ESCAPE)),
        Wait(600),
        Now(|s| s.set(Opt::Side, 2)),
        Until(|s| arrived(s, Side::Left)),
        Wait(700),
        Shot("i-small-2-left"),
        Now(|s| right_click(s, Id::Logo)),
        Wait(900),
        Shot("i-small-3-left-mark"),
        Check("also out of an upright bar", menu_stands),
        Now(|s| key(s, ESCAPE)),
        Wait(600),
        Now(|s| {
            small_screen(s, false);
            as_made(s);
            (s.items.battery, s.items.tongues, s.items.mic) = (None, vec![], vec![]);
            s.settle();
            s.touch();
        }),
        Until(|s| arrived(s, Side::Top)),
        Wait(2500),
        Check("at rest nothing runs", |s| !s.restless()),
    ]);
    // The menus on a bar that floats, and between the three islands.
    let shaped: [(fn(&mut Shell), &'static str, &'static str); 2] =
        [(|s| s.set(Opt::Shape, 2), "i-floating-mark", "i-floating-bare"), (|s| s.set(Opt::Shape, 3), "i-islands-mark", "i-islands-bare")];
    for (shape, one, two) in shaped {
        all.extend(vec![
            Now(has_items),
            Now(shape),
            Wait(300),
            Until(|s| !s.busy()),
            Wait(900),
            Now(|s| right_click(s, Id::Logo)),
            Wait(900),
            Shot(one),
            Check("on this shape too the menu of the mark is all there", |s| menu_out(s, Menu::Mark) && menu_stands(s)),
            Now(|s| key(s, ESCAPE)),
            Wait(700),
            Now(|s| {
                let at = bare(s);
                click_at(s, at, Button::Right);
            }),
            Wait(900),
            Shot(two),
            Check("and the one of an empty place", menu_stands),
            Now(|s| key(s, ESCAPE)),
            Wait(900),
            Check("nor does anything run", |s| !s.menu.up && s.menu.h.x == 0.0 && !s.restless()),
        ]);
    }
    all
}

/// One look of the music, chosen, and a picture of it.
macro_rules! look {
    ($n:literal, $name:literal) => {
        [Now(|s| s.set(Opt::Music, $n)), Wait(700), Shot($name)]
    };
}
/// One look chosen while the music plays, and whether Windows shows it and nothing else.
macro_rules! shown {
    ($n:literal, $name:literal) => {
        [Now(|s| s.set(Opt::Music, $n)), Wait(400), Check($name, Shell::music_is_shown)]
    };
}
/// The song panel with a look in it.
macro_rules! sung {
    ($n:literal, $name:literal) => {
        [Now(|s| s.set(Opt::Music, $n)), Wait(300), Now(|s| s.show(Some(Panel::Home))), Wait(900), Shot($name), Now(|s| s.show(None)), Wait(500)]
    };
}
/// Everything that can stand in the bar at once, in each of its shapes and on two sides: nothing may touch, however small the screen is. Meant
/// for `SUAVE_AS`.
fn tight() -> Vec<Do> {
    fn apart(s: &mut Shell) -> bool {
        let [a, m, b] = s.pieces_goal();
        let pieces = s.prefs.bar_shape != crate::prefs::BarShape::Islands || a.1 + 4.0 <= m.0 && m.1 + 4.0 <= b.0;
        let (f, l) = s.crowd.left;
        pieces && (f >= 0.0 && l >= 0.0 || s.crowd.all_gone())
    }
    let mut all = vec![
        Round("tight"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            s.sys.measure(false);
            s.cpu.set(1.0);
            s.memory.set(0.42);
            s.used = [100, 42, 0];
            let p = &mut s.prefs;
            (p.meters, p.memory, p.load_percent, p.date, p.seconds, p.title, p.desktops, p.mark) = (true, true, true, true, true, true, true, true);
            (p.network, p.sound, p.bell, p.battery) = (true, true, true, true);
            s.wear(true);
        }),
        Dress("dusk"),
        Wait(1200),
    ];
    let shapes: [(fn(&mut Shell), &str, &str); 4] = [
        (|s| _ = s.set(Opt::Shape, 0), "tight-frame", "tight-frame-music"),
        (|s| _ = s.set(Opt::Shape, 1), "tight-straight", "tight-straight-music"),
        (|s| _ = s.set(Opt::Shape, 2), "tight-floating", "tight-floating-music"),
        (|s| _ = s.set(Opt::Shape, 3), "tight-islands", "tight-islands-music"),
    ];
    for (shape, shot, music) in shapes {
        all.extend([Now(shape), Wait(1500), Shot(shot), Check("nothing in the bar touches", apart), Music(true), Wait(1500), Shot(music), Check("nor while music plays", apart)]);
        all.extend([Now(|s| s.set(Opt::Side, 2)), Wait(1500), Check("nor where it stands upright", apart), Now(|s| s.set(Opt::Side, 0)), Music(false), Wait(1300)]);
    }
    // What stands in the last island stays in it, whatever hangs there, narrower or wider or as good as the same.
    fn held(s: &mut Shell) -> bool {
        let (from, to) = s.pieces_along()[2];
        let long = s.bar_at.length(s.screen());
        let bar: Vec<_> = s.spots.iter().filter(|p| matches!(p.0, Id::Load | Id::Weather | Id::Status(_) | Id::Battery)).map(|p| p.1).collect();
        !bar.is_empty()
            && to <= long
            && bar.iter().map(|r| if s.bar_at.upright() { (r.y, r.bottom()) } else { (r.x, r.right()) }).all(|r| r.0 >= from - 0.5 && r.1 <= to + 0.5)
            && to - from >= s.style.status - 0.5
    }
    fn change(s: &mut Shell, what: impl FnOnce(&mut crate::prefs::Prefs)) {
        let was = s.prefs.clone();
        what(&mut s.prefs);
        s.apply(&was);
    }
    fn wider(s: &mut Shell, on: bool) {
        s.weather.spot = on.then(|| crate::base::towns::find("Lisbon")).flatten();
        change(s, |p| (p.graphics, p.weather, p.traffic) = (on, on, on));
    }
    all.extend([Part("hung"), Now(|s| wider(s, true)), Wait(1400), Shot("hung-0-bar"), Check("everything stands in the last island", held)]);
    let steps: [(fn(&mut Shell), &str); 4] = [
        (|s| s.show(Some(Panel::Quick)), "hung-1-quick"),
        (|s| s.quick(crate::shell::Page::Bar), "hung-2-settings"),
        (|s| s.quick(crate::shell::Page::Main), "hung-3-back"),
        (|s| change(s, |p| (p.weather, p.traffic) = (false, false)), "hung-4-nearly-as-wide"),
    ];
    for (step, shot) in steps {
        // On the way there as well, and on every side and with news.
        all.extend([Now(step), Wait(90), Check("also on the way", held), Wait(1100), Check("and with that open", held), Check("as deep as it says", roomy), Shot(shot)]);
    }
    all.extend([Now(|s| s.show(None)), Wait(900), Now(|s| wider(s, true)), Wait(1200)]);
    all.push(Now(|s| s.message(Msg::Toast(Event::New(note(1, "Ana", "Are you coming to the lake on Sunday?"))))));
    all.extend([Wait(1000), Check("a banner hangs from it as well", held), Shot("hung-5-news"), Now(|s| s.whole.now = None), Wait(900)]);
    let sides: [(fn(&mut Shell), [&str; 3]); 3] = [
        (|s| s.set(Opt::Side, 1), ["hung-6-below", "hung-6-below-half", "hung-6-below-news"]),
        (|s| s.set(Opt::Side, 2), ["hung-7-left", "hung-7-left-half", "hung-7-left-news"]),
        (|s| s.set(Opt::Side, 3), ["hung-8-right", "hung-8-right-half", "hung-8-right-news"]),
    ];
    for (side, [open, half, news]) in sides {
        all.extend([
            Now(side),
            Wait(1500),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(110),
            Shot(half),
            Wait(1100),
            Check("on this side as well", held),
            Shot(open),
            Now(|s| s.show(None)),
            Wait(900),
        ]);
        all.extend([
            Now(|s| s.message(Msg::Toast(Event::New(note(1, "Ana", "Are you coming to the lake on Sunday?"))))),
            Wait(1100),
            Check("and with news", held),
            Shot(news),
            Now(|s| s.whole.now = None),
            Wait(900),
        ]);
    }
    all.extend([Now(|s| s.set(Opt::Side, 0)), Wait(1200)]);
    // A notification and the switcher, with so many windows that they would meet.
    fn body(s: &mut Shell) -> bool {
        s.style.there.iter().skip(1).all(|t| t.goal == 1.0)
    }
    all.extend([
        Part("meeting"),
        Now(|s| s.message(Msg::Toast(Event::New(note(1, "Ana", "Are you coming to the lake on Sunday?"))))),
        Wait(700),
        Check("a notification is out", |s| s.news_in.goal == 1.0 && body(s)),
        Now(|s| s.on_key(Key::Next)),
        Now(|s| {
            if let Some(w) = &mut s.whole.switch {
                w.all = w.all.iter().cycle().take(15).cloned().collect();
            }
        }),
        Wait(130),
        Now(|s| s.on_key(Key::Next)),
        Wait(700),
        Check("it waits for a wide switcher, and that has its glass", |s| s.whole.seen().is_some() && s.news_in.goal == 0.0 && s.style.there[1].goal == 1.0),
        Shot("hung-9-switcher"),
        Now(|s| s.on_key(Key::Cancel)),
        Wait(700),
        Check("then it is back", |s| s.news_in.goal == 1.0 && body(s)),
        Now(|s| s.whole.now = None),
        Now(|s| wider(s, false)),
        Wait(1200),
    ]);
    all
}
/// What touches or does not fit on the screen as everything is chosen now, in words.
fn squeezed(s: &mut Shell) -> Vec<String> {
    use crate::shell::Page;
    let mut bad = vec![];
    let (bar, dock, screen) = (s.bar_at, s.dock_at, s.screen());
    let whole = rect(0.0, 0.0, screen.0, screen.1).inset(-0.6, -0.6);
    let inside = |r: Rect| r.x >= whole.x && r.y >= whole.y && r.right() <= whole.right() && r.bottom() <= whole.bottom();
    let meet = |a: Rect, b: Rect| a.x < b.right() - 0.5 && b.x < a.right() - 0.5 && a.y < b.bottom() - 0.5 && b.y < a.bottom() - 0.5;
    let islands = s.prefs.bar_shape == crate::prefs::BarShape::Islands;
    let [a, m, b] = s.pieces_goal();
    // One that has made way for a panel can touch nothing.
    let there = [0, 1, 2].map(|n| s.style.there[n].goal > 0.0);
    if islands && (there[0] && there[1] && a.1 + 4.0 > m.0 || there[1] && there[2] && m.1 + 4.0 > b.0) {
        bad.push(format!("islands touch: {a:?} {m:?} {b:?}"));
    }
    let (f, l) = s.crowd.left;
    if f < 0.0 || l < 0.0 {
        bad.push(format!("the bar is too full: {f:.1} {l:.1}"));
    }
    let body =
        if islands { [a, m, b].map(|(from, to)| bar.rect(screen, from, to - from, 0.0, s.bar())).to_vec() } else { vec![bar.rect(screen, 0.0, bar.length(screen), 0.0, s.bar())] };
    let (mid, long) = s.dock_body();
    let d = dock.rect(screen, mid - long / 2.0, long, s.dock_lift_goal(), s.dock_h());
    if !inside(d) {
        bad.push(format!("the dock leaves the screen: {d:?}"));
    }
    if body.iter().any(|p| meet(*p, d)) {
        bad.push(format!("the dock meets the bar: {d:?} {body:?}"));
    }
    let page = s.page;
    for p in [Panel::Home, Panel::Start, Panel::Sheet, Panel::Session] {
        if let Some(r) = s.panel_box(p).filter(|r| !inside(*r)) {
            bad.push(format!("{p:?} leaves the screen: {r:?}"));
        }
    }
    for p in [Page::Main, Page::Net, Page::Blue, Page::Sound, Page::Look, Page::Tray, Page::News, Page::Bar] {
        s.page = p;
        if let Some(r) = s.panel_box(Panel::Quick).filter(|r| !inside(*r)) {
            bad.push(format!("Quick {p:?} leaves the screen: {r:?}"));
        }
    }
    s.page = page;
    bad
}
fn roomy(s: &mut Shell) -> bool {
    let bad = squeezed(s);
    let (shape, place) = (s.prefs.bar_shape, s.prefs.dock_side);
    bad.iter().for_each(|b| println!("SQUEEZED {:?} {shape:?} dock {place:?} of {}, screen {:?}: {b}", s.bar_at, s.tasks.len(), s.screen()));
    bad.is_empty()
}
/// Every shape of the bar with every place of the dock, with and without music, with few apps and with many, on one side of the screen.
fn mix(name: &'static str, side: fn(&mut Shell)) -> Vec<Do> {
    let mut all = vec![
        Round(name),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            s.sys.measure(false);
            s.cpu.set(1.0);
            s.memory.set(0.42);
            s.used = [100, 42, 0];
            let p = &mut s.prefs;
            (p.meters, p.memory, p.load_percent, p.date, p.seconds, p.title, p.desktops, p.mark) = (true, true, true, true, true, true, true, true);
            (p.network, p.sound, p.bell, p.battery) = (true, true, true, true);
            s.wear(true);
            lined_up(s);
        }),
        Now(side),
        Wait(1200),
    ];
    let shapes: [(fn(&mut Shell), &str, &str); 4] = [
        (|s| s.set(Opt::Shape, 0), "mix-frame", "mix-frame-home"),
        (|s| s.set(Opt::Shape, 1), "mix-straight", "mix-straight-home"),
        (|s| s.set(Opt::Shape, 2), "mix-floating", "mix-floating-home"),
        (|s| s.set(Opt::Shape, 3), "mix-islands", "mix-islands-home"),
    ];
    let docks: [fn(&mut Shell); 5] =
        [|s| s.set(Opt::DockSide, 0), |s| s.set(Opt::DockSide, 1), |s| s.set(Opt::DockSide, 2), |s| s.set(Opt::DockSide, 3), |s| s.set(Opt::DockSide, 4)];
    for (shape, shot, home) in shapes {
        all.push(Now(shape));
        for dock in docks {
            all.extend([Now(dock), Wait(650), Check("all of it fits", roomy), Music(true), Wait(450), Check("and with music", roomy), Music(false)]);
        }
        all.extend([
            Music(true),
            Wait(500),
            Shot(shot),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(700),
            Shot(home),
            Check("and with a panel open", roomy),
            Now(|s| s.show(None)),
            Music(false),
        ]);
    }
    all.extend([
        Now(|s| {
            s.tasks = s.apps.apps.iter().take(24).map(|a| crate::row::App { id: a.id.clone(), windows: vec![] }).collect();
            s.make_room(&s.tasks.clone());
            s.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>().iter().for_each(|id| s.want(id));
            s.settle();
        }),
        Wait(1500),
        Check("and with a dock full of apps", roomy),
        Now(|s| s.set(Opt::DockSide, 0)),
        Wait(1500),
        Check("on another side too", roomy),
        Shot("mix"),
    ]);
    all
}
/// The looks of the music: each in the bar at the top and at the left, dark and light and on glass, in the song panel, and their
/// little pictures in the settings.
fn looks() -> Vec<Do> {
    let mut all = vec![
        Round("looks"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            s.sys.measure(false);
            s.cpu.set(0.24);
            s.memory.set(0.42);
            s.wear(true);
        }),
        Dress("dusk"),
        Music(true),
        Wait(1500),
        Part("looks"),
    ];
    let top: [[Do; 3]; 9] = [
        look!(1, "k-top-bars"),
        look!(3, "k-top-silk"),
        look!(4, "k-top-aurora"),
        look!(5, "k-top-beads"),
        look!(6, "k-top-tide"),
        look!(7, "k-top-dots"),
        look!(8, "k-top-blocks"),
        look!(2, "k-top-liquid"),
        look!(0, "k-top-off"),
    ];
    all.extend(top.into_iter().flatten());
    all.extend([Now(|s| s.set(Opt::Side, 2)), Until(|s| arrived(s, Side::Left)), Wait(600)]);
    let left: [[Do; 3]; 7] = [
        look!(1, "k-left-bars"),
        look!(3, "k-left-silk"),
        look!(4, "k-left-aurora"),
        look!(5, "k-left-beads"),
        look!(6, "k-left-tide"),
        look!(7, "k-left-dots"),
        look!(8, "k-left-blocks"),
    ];
    all.extend(left.into_iter().flatten());
    all.extend([
        Now(|s| s.set(Opt::Side, 1)),
        Until(|s| arrived(s, Side::Bottom)),
        Wait(600),
        Now(|s| {
            lit(s, false);
            s.set(Opt::Material, 1);
        }),
        Wait(700),
    ]);
    let light: [[Do; 3]; 7] = [
        look!(1, "k-light-bars"),
        look!(3, "k-light-silk"),
        look!(4, "k-light-aurora"),
        look!(5, "k-light-beads"),
        look!(6, "k-light-tide"),
        look!(7, "k-light-dots"),
        look!(8, "k-light-blocks"),
    ];
    all.extend(light.into_iter().flatten());
    all.extend([
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        Until(|s| arrived(s, Side::Top)),
        Wait(600),
        Part("looks in the panel"),
    ]);
    let home: [[Do; 7]; 5] = [sung!(7, "k-home-dots"), sung!(8, "k-home-blocks"), sung!(3, "k-home-silk"), sung!(5, "k-home-beads"), sung!(6, "k-home-tide")];
    all.extend(home.into_iter().flatten());
    all.extend([
        // Every size, both colours of its own, and all of the free bar.
        Now(|s| {
            s.set(Opt::Music, 1);
            s.set(Opt::MusicSize, 0);
            s.set(Opt::MusicColour, 1);
        }),
        Wait(900),
        Shot("k-thin-fading-bars"),
        Now(|s| {
            s.set(Opt::Music, 5);
            s.set(Opt::MusicSize, 2);
            s.set(Opt::MusicColour, 2);
        }),
        Wait(700),
        Shot("k-wide-song-beads"),
        Now(|s| {
            s.set(Opt::Music, 3);
            s.set(Opt::MusicSize, 1);
            s.set(Opt::MusicColour, 1);
            s.set(Opt::MusicReach, 1);
        }),
        Wait(900),
        Shot("k-whole-silk"),
        Now(|s| {
            s.set(Opt::Music, 4);
            s.set(Opt::MusicColour, 0);
        }),
        Wait(700),
        Shot("k-whole-aurora"),
        Now(|s| s.set(Opt::Music, 6)),
        Wait(700),
        Shot("k-whole-tide"),
        Now(|s| as_made(s)),
        Wait(600),
        Part("looks in the settings"),
        Now(|s| s.quick(Page::Bar)),
        Wait(600),
        Now(|s| s.page_up.go((s.page_h(s.page) - s.quick_h()).max(0.0))),
        Wait(900),
        Shot("k-settings"),
        Check("the little pictures move while music plays", |s| s.looks_shown() && s.restless() && !s.swaying()),
        Check("a look is chosen by its card", |s| s.poke(&Id::Set(Opt::Music, 4)) && s.prefs.music == crate::prefs::Music::Aurora),
        Wait(600),
        Shot("k-settings-aurora"),
        Now(|s| lit(s, false)),
        Wait(700),
        Shot("k-settings-light"),
        Now(|s| lit(s, true)),
        Music(false),
        Wait(2000),
        Until(|s| !s.busy() && !s.paced() && s.ticking <= 1),
        Check("and hold still when it stops", |s| !s.restless()),
        Now(|s| s.show(None)),
        Wait(600),
        // From here on Windows shows the music, as in earnest.
        Part("looks shown by Windows"),
        Now(|s| s.humming_only = true),
        Music(true),
        Wait(1200),
    ]);
    let each: [[Do; 3]; 10] = [
        shown!(1, "Windows shows the bars"),
        shown!(3, "then the silk and nothing of the bars"),
        shown!(4, "then the light"),
        shown!(5, "then the beads"),
        shown!(6, "then the tide"),
        shown!(7, "then the dots"),
        shown!(8, "then the blocks"),
        shown!(2, "nothing of it stays beside the liquid"),
        shown!(0, "nor when it is off"),
        shown!(6, "and it comes back"),
    ];
    all.extend(each.into_iter().flatten());
    all.extend([
        Wait(1500),
        Check("while it plays nothing is painted for it", |s| s.swaying()),
        Hush,
        // The peaks of the blocks fall for a while.
        Wait(3500),
        // A minute that begins just then is painted, and has nothing to do with this.
        Until(|s| !s.busy() && !s.paced() && s.ticking <= 1),
        Check("in silence nothing runs", |s| !s.restless()),
        Music(false),
        Wait(2000),
        Until(|s| !s.busy() && !s.paced() && s.ticking <= 1),
        Check("and without music nothing of it is left", |s| s.g.back.music().is_some_and(|c| c.seen().0 == 0) && !s.restless()),
        Now(|s| {
            s.humming_only = false;
            as_made(s);
        }),
        Wait(600),
    ]);
    all
}

impl Tour {
    /// All of it, or only the round with this name.
    pub fn new(dir: &str, only: Option<&str>, papers: Option<&str>) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let mut steps = vec![
            Round("panels"),
            Until(|s| !s.apps.apps.is_empty()),
            Wait(2200),
            Shot("01-rest"),
            Part("search"),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(70),
            Shot("02-search-mid"),
            Wait(700),
            Shot("03-search"),
            Now(|s| ask(s, "se")),
            Wait(600),
            Shot("04-answers"),
            Now(|s| ask(s, "(12+3)*8/2.5")),
            Wait(400),
            Shot("05-sum"),
            Now(|s| s.show(None)),
            Wait(500),
            Part("home"),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(60),
            Shot("06-home-mid"),
            Wait(700),
            Shot("07-home"),
            Part("quick"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(1400),
            Shot("08-quick"),
            Round("pages"),
            Wait(1500),
            Part("pages"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Check("the arrow beside the volume can be clicked", |s| s.poke(&Id::Go(Page::Sound))),
            Wait(60),
            Shot("08-sound-mid"),
            Wait(1200),
            Shot("08-sound"),
            Check("the sound page is as deep as it says", roomy),
            Check("back to everything", |s| s.poke(&Id::Back) && s.page == Page::Main),
            Wait(400),
            Check("the page is as deep as it says", roomy),
            Check("the gear can be clicked", |s| s.poke(&Id::Go(Page::Look))),
            Wait(600),
            Shot("08-look"),
            Check("the settings are as deep as they say", roomy),
            Now(|s| {
                s.poke(&Id::Status(Page::Net));
            }),
            Wait(600),
            Shot("08-net"),
            Check("the network page is as deep as it says", roomy),
            Now(|s| s.show(None)),
            Wait(80),
            Shot("09-quick-closing"),
            Wait(400),
            Round("music"),
            Wait(1500),
            Part("music"),
            Music(true),
            Wait(500),
            Now(|s| s.settle()),
            Wait(3300),
            Shot("12-music"),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Shot("13-music-home"),
            Check("the open song panel painted in parts is the same as painted whole", parts_are_whole),
            Check("the next month can be reached", |s| s.poke(&Id::MonthOn)),
            Wait(70),
            Shot("14-month-mid"),
            Now(|s| s.show(None)),
            Wait(400),
            Part("liquid music"),
            Now(|s| s.prefs.music = crate::prefs::Music::Liquid),
            Wait(1200),
            Shot("15-music-liquid"),
            Now(|s| s.prefs.music = crate::prefs::Music::Bars),
            Part("a new song"),
            Now(next_song),
            Wait(900),
            Check("a click on the new song opens the player", |s| s.poke(&Id::Island) && s.open == Some(Panel::Home)),
            Wait(900),
            Now(|s| s.show(None)),
            Wait(600),
            Music(false),
            Wait(900),
            Round("whole"),
            Until(|s| !s.apps.apps.is_empty()),
            Wait(1200),
            Part("tray"),
            Now(|s| {
                let icon = |n: u32, chosen: bool| {
                    // A coloured ball for each, so that a mix-up would be seen.
                    let c = crate::theme::oklch(0.75, 0.13, n as f32 * 47.0);
                    let dot = |i: u32| {
                        let (x, y) = ((i % 32) as f32 - 15.5, (i / 32) as f32 - 15.5);
                        let a = (15.0 - x.hypot(y)).clamp(0.0, 1.0);
                        [c.b, c.g, c.r, 1.0].map(|v| (v * a * 255.0) as u8)
                    };
                    let picture = Some(Picture { w: 32, h: 32, bgra: (0..32 * 32).flat_map(dot).collect() });
                    Icon { which: Which::Window(n as isize, 0), tip: format!("Program number {n}"), picture, exe: String::new(), hidden: n == 9, chosen }
                };
                s.message(Msg::Tray((0..12).map(|n| icon(n, n < 3)).collect()));
            }),
            Wait(500),
            Shot("20-tray-bar"),
            Check("three icons stand in the bar", |s| {
                (0..3).all(|k| s.spots.iter().any(|p| p.0 == Id::Tray(Which::Window(k, 0)))) && !s.spots.iter().any(|p| p.0 == Id::Tray(Which::Window(4, 0)))
            }),
            Check("the arrow opens the others", |s| s.poke(&Id::Status(Page::Tray))),
            Wait(600),
            Shot("21-tray"),
            Check("they are all there but the hidden one", |s| (3..12).filter(|k| s.spots.iter().any(|p| p.0 == Id::Tray(Which::Window(*k, 0)))).eq([3, 4, 5, 6, 7, 8, 10, 11])),
            Check("that page is as deep as it says", roomy),
            Now(|s| s.show(None)),
            Wait(400),
            Part("news"),
            Now(|s| s.message(Msg::Toast(Event::New(note(1, "Ana", "Are you coming to the lake on Sunday? We would leave at nine and be back before it gets dark."))))),
            Wait(80),
            Shot("22-news-mid"),
            Wait(700),
            Shot("22-news"),
            Check("a notification hangs from the bar and takes clicks", |s| s.takes(s.g.w - 200.0, s.bar() + 40.0)),
            Check("its cross puts it away", |s| s.poke(&Id::Hush)),
            Wait(500),
            Check("and it is gone", |s| !s.takes(s.g.w - 200.0, s.bar() + 40.0) && s.whole.unseen == 1),
            Now(|s| {
                s.message(Msg::Toast(Event::All(
                    (1..5)
                        .map(|n| note(n, ["Ana", "Build finished", "Mum", "Update ready"][n as usize - 1], "A short text that says what it is about, and then some more."))
                        .collect(),
                )))
            }),
            Wait(400),
            Check("the bell opens the list", |s| s.poke(&Id::Status(Page::News))),
            Wait(700),
            Shot("23-news-list"),
            Check("the list is as deep as it says", roomy),
            Check("those of one app spread out", |s| s.poke(&Id::Stack("Messages".into()))),
            Wait(700),
            Check("one can be put away", |s| s.poke(&Id::NoteOff(2)) && s.whole.news.len() == 3),
            Check("or all of them", |s| s.poke(&Id::Clear) && s.whole.news.is_empty()),
            Wait(400),
            Shot("24-news-none"),
            Now(|s| s.show(None)),
            Wait(400),
            Part("switcher"),
            Now(|s| {
                s.on_key(Key::Next);
                s.month = s.whole.switch.as_ref().map_or(0, |w| w.at as i32);
            }),
            Wait(50),
            Check("a quick press shows nothing", |s| s.switch_in.goal == 0.0),
            Wait(80),
            Now(|s| s.on_key(Key::Next)),
            Wait(600),
            Shot("25-switcher"),
            Check("two presses are two steps", |s| s.whole.switch.as_ref().is_some_and(|w| w.at == (s.month as usize + 1) % w.all.len())),
            Check("one step back from the first window reaches the last", |s| {
                let Some(w) = &mut s.whole.switch else { return false };
                w.at = 0;
                s.on_key(Key::Step(-1, 0));
                s.whole.switch.as_ref().is_some_and(|w| w.at + 1 == w.all.len())
            }),
            Check("one step on goes around to the first", |s| {
                s.on_key(Key::Step(1, 0));
                s.whole.switch.as_ref().is_some_and(|w| w.at == 0)
            }),
            Now(|s| {
                s.month = 0;
                s.on_key(Key::Cancel);
            }),
            Wait(500),
            Check("Escape changes nothing", |s| s.whole.switch.is_none() && s.pill_d.goal == 0.0),
            Round("motion"),
            Wait(1500),
            Part("back and forth"),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(90),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(90),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(90),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(90),
            Now(|s| s.show(None)),
            Wait(700),
            Part("dock"),
            Now(|s| {
                s.near = true;
                s.mouse = Some((s.g.w / 2.0 - 40.0, s.g.h - 40.0));
                s.settle();
            }),
            Wait(600),
            Shot("10-dock"),
            Now(|s| {
                s.near = false;
                s.mouse = None;
                s.settle();
            }),
            Wait(500),
            Part("only repainting"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(700),
            Now(|s| s.shown_volume.go(0.9)),
            Wait(500),
            Now(|s| s.shown_volume.go(0.1)),
            Wait(500),
            Shot("11-repainted"),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| {
                // The computer is never quite idle, and its rings would show that.
                s.sys.measure(false);
                s.cpu.set(0.3);
                s.memory.set(0.5);
            }),
            Wait(300),
            Part("rest"),
            Wait(1500),
            Round("film"),
            Until(|s| !s.apps.apps.is_empty()),
            Wait(1500),
            Film("hover", |s| s.event(Ev::Move((s.g.w / 2.0) as i32, 20)), (700, 0, 520, 80)),
            Now(|s| s.event(Ev::Leave)),
            Film("home", |s| s.show(Some(Panel::Home)), (520, 0, 880, 330)),
            Film("home-out", |s| s.show(None), (520, 0, 880, 330)),
            Film("quick", |s| s.show(Some(Panel::Quick)), (1440, 0, 480, 520)),
            Film("quick-out", |s| s.show(None), (1440, 0, 480, 520)),
            Film("search", |s| s.show(Some(Panel::Start)), (560, 560, 800, 472)),
            Now(|s| s.show(None)),
            Film("sheet", |s| s.show(Some(Panel::Sheet)), (300, 0, 1320, 800)),
            Film("sheet-out", |s| s.show(None), (300, 0, 1320, 800)),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Film("sheet-from-quick", |s| s.show(Some(Panel::Sheet)), (300, 0, 1620, 800)),
            Now(|s| s.show(None)),
            Wait(700),
            Now(|s| s.set(Opt::Shape, 3)),
            // With all that somebody may have in the bar the last island is longer than the panel.
            Now(|s| {
                let p = &mut s.prefs;
                (p.graphics, p.load_percent, p.traffic, p.meters, p.memory) = (true, true, true, true, true);
                s.settle();
            }),
            Wait(1200),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Film("sheet-from-quick-isles", |s| s.show(Some(Panel::Sheet)), (300, 0, 1620, 800)),
            Now(|s| s.show(None)),
            Now(|s| s.set(Opt::Shape, 0)),
            Wait(1200),
            Round("pace"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.set(Opt::Shape, 3);
                s.set(Opt::Material, 1);
            }),
            Wait(2500),
            Part("by key"),
            Now(|s| s.show(Some(Panel::Sheet))),
            Wait(500),
            Part("rest"),
            Now(|s| s.show(None)),
            Wait(6000),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(4500),
            Part("from quick"),
            Now(|s| _ = s.poke(&Id::Sheet)),
            Wait(500),
            Part("rest"),
            Now(|s| s.show(None)),
            Wait(1000),
            Round("slow-files"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.set(Opt::Shape, 3);
                s.set(Opt::Material, 1);
                s.prefs.clear = 1.0;
                s.settle();
            }),
            Wait(2500),
            Part("one"),
            Now(|s| glance_one(s, 0)),
            Wait(3500),
            Now(|s| _ = s.glance_close()),
            Wait(700),
            Part("two"),
            Now(|s| glance_one(s, 1)),
            Wait(3500),
            Now(|s| _ = s.glance_close()),
            Wait(700),
            Part("three"),
            Now(|s| glance_one(s, 2)),
            Wait(3500),
            Now(|s| _ = s.glance_close()),
            Wait(700),
            Part("many"),
            Now(|s| glance_one(s, 3)),
            Wait(60),
            Now(|s| glance_one(s, 4)),
            Wait(60),
            Now(|s| glance_one(s, 5)),
            Wait(3500),
            Now(|s| _ = s.glance_close()),
            Wait(700),
            Part("rest"),
            Wait(500),
            Round("hands"),
            Now(|s| s.sys.measure(false)),
            Until(|s| !s.apps.apps.is_empty()),
            Wait(900),
            Part("hands on"),
            Check("nothing taken in the middle at rest", |s| !s.takes(s.g.w / 2.0, s.g.h / 2.0) && s.takes(s.g.w / 2.0, 20.0)),
            Check("the mark can be clicked", |s| s.poke(&Id::Logo)),
            Wait(450),
            Check("search is open and takes clicks", |s| s.open == Some(Panel::Start) && s.takes(s.g.w / 2.0, s.g.h - 200.0) && !s.takes(s.g.w / 2.0, s.g.h / 4.0)),
            Now(|s| "notep".chars().for_each(|c| s.event(Ev::Char(c)))),
            Wait(300),
            Check("typing finds an app first", |s| matches!(s.hits.first().map(|h| &h.what), Some(What::App(_))) && s.sel == Some(0)),
            Now(|s| s.event(Ev::Key(0x26))),
            Check("up goes to the next answer", |s| s.sel == Some(1)),
            Now(|s| s.event(Ev::Key(0x1B))),
            Check("Escape empties the field first", |s| s.open == Some(Panel::Start) && s.query.is_empty()),
            Now(|s| s.event(Ev::Key(0x1B))),
            Wait(400),
            Check("and then closes it", |s| s.open.is_none() && !s.takes(s.g.w / 2.0, s.g.h - 200.0)),
            Check("the pill can be clicked", |s| s.poke(&Id::Island)),
            Wait(400),
            Check("home is open", |s| s.open == Some(Panel::Home) && s.takes(s.g.w / 2.0, 200.0)),
            Check("the next month can be clicked", |s| s.poke(&Id::MonthOn) && s.month == 1),
            Check("the right end can be clicked", |s| s.poke(&Id::Status(Page::Main))),
            Wait(400),
            Check("quick settings took over", |s| s.open == Some(Panel::Quick) && s.takes(s.g.w - 200.0, 200.0) && !s.takes(s.g.w / 2.0, 200.0)),
            Check("the power button opens the session screen", |s| s.poke(&Id::Power) && s.open == Some(Panel::Session)),
            Wait(400),
            Check("shutting down asks first", |s| s.poke(&Id::Off) && !s.quit && s.armed.is_some()),
            Check("a double click is no answer", |s| s.poke(&Id::Off) && !s.quit),
            Wait(3300),
            Check("the question goes away by itself", |s| s.armed.is_none() && !s.quit),
            Check("the right end leads back", |s| s.poke(&Id::Status(Page::Main)) && s.open == Some(Panel::Quick)),
            Wait(400),
            Check("clicked again it closes", |s| s.poke(&Id::Status(Page::Main)) && s.open.is_none()),
            Wait(900),
            Now(|s| s.staged = true),
            Wait(400),
            Check("everything is at rest", |s| !s.restless()),
            Now(|s| s.staged = false),
            Now(|s| s.rebuild_soon(0)),
            Wait(1800),
            Check("it is back after the screen changed", |s| s.takes(s.g.w / 2.0, 20.0) && s.poke(&Id::Logo) && s.open == Some(Panel::Start)),
            Now(|s| s.show(None)),
            Wait(500),
            // Music for a while and nothing else: how much does that cost?
            Round("hum"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| s.humming_only = true),
            Music(true),
            Wait(5000),
            // As somebody has it who opens the panel at the end and then a page of the settings while music plays.
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(2500),
            Now(|s| s.quick(Page::Look)),
            Wait(2500),
            Now(|s| s.show(None)),
            Wait(1500),
            Part("hum"),
            Wait(9000),
            Shot("26-hum"),
            // A clock that turns over is not left behind by the bars.
            Now(|s| {
                if let Some(w) = s.swaps.get_mut("clock") {
                    w.now = w.now.chars().map(|c| if c.is_ascii_digit() { '7' } else { c }).collect();
                }
                s.touch();
            }),
            Wait(900),
            Check("the clock turns over while music plays", |s| s.swaps.get("clock").is_some_and(|w| w.t.x == 1.0 && !w.now.starts_with("7:77"))),
            // The dock follows the hand all the same.
            Now(|s| {
                s.near = true;
                s.settle();
            }),
            Wait(700),
            Now(|s| {
                let k = s.monitor.scale;
                s.event(Ev::Move((s.g.w / 2.0 * k) as i32, ((s.g.h - 40.0) * k) as i32));
            }),
            Wait(700),
            Check("icons grow under the pointer while music plays", |s| s.slots.iter().any(|i| i.size.goal > 1.2)),
            Now(|s| {
                let k = s.monitor.scale;
                s.event(Ev::Move((s.g.w / 2.0 * k) as i32 + 9, ((s.g.h - 40.0) * k) as i32));
            }),
            Check("and they follow a small step at once", |s| s.busy()),
            Now(|s| s.event(Ev::Leave)),
            Wait(700),
            Check("and shrink again when it leaves", |s| s.slots.iter().all(|i| i.size.x == 1.0)),
            // Every picture from here on is painted once more as a whole, and the two have to be the same in every pixel.
            Round("exact"),
            Until(|s| !s.apps.apps.is_empty()),
            Wait(1500),
            Part("exact"),
            // While a panel grows its letters are drawn small, and then they reach furthest out of their lines.
            Check("letters drawn small stay in the boxes they are painted in", letters_stay_in),
            Now(|s| {
                s.g.exact.on = true;
                s.touch();
            }),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(500),
            Now(|s| rest_over(s, Id::Hit(2))),
            Wait(250),
            Now(|s| rest_over(s, Id::Hit(8))),
            Wait(250),
            Now(|s| wheel(s, -240)),
            Wait(400),
            Now(|s| write(s, "se")),
            Wait(300),
            Now(|s| key(s, 0x26)),
            Wait(200),
            Now(|s| s.show(None)),
            Wait(60),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(500),
            Now(|s| rest_over(s, Id::Dark)),
            Wait(250),
            Now(|s| s.shown_volume.go(0.8)),
            Wait(300),
            Now(|s| {
                s.poke(&Id::Go(Page::Sound));
            }),
            Wait(500),
            Now(|s| {
                s.poke(&Id::Back);
            }),
            Wait(400),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(500),
            Now(|s| rest_over(s, Id::Preset(1))),
            Wait(250),
            Now(|s| wheel(s, -600)),
            Wait(300),
            Now(|s| s.show(None)),
            Wait(80),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(500),
            Now(|s| {
                s.poke(&Id::MonthOn);
            }),
            Wait(300),
            Now(|s| s.show(Some(Panel::Sheet))),
            Wait(500),
            Now(|s| write(s, "desk")),
            Wait(300),
            Now(|s| wheel(s, -600)),
            Wait(300),
            Now(|s| s.show(None)),
            Wait(400),
            Now(|s| {
                s.near = true;
                s.settle();
            }),
            Wait(400),
            Now(|s| s.over_hand(Ev::Move, (s.g.w / 2.0 - 90.0, s.g.h - 40.0))),
            Wait(150),
            Now(|s| s.over_hand(Ev::Move, (s.g.w / 2.0 - 30.0, s.g.h - 40.0))),
            Wait(900),
            Now(|s| s.over_hand(Ev::Move, (s.g.w / 2.0 + 60.0, s.g.h - 40.0))),
            Wait(600),
            Now(|s| {
                s.near = false;
                s.event(Ev::Leave);
            }),
            Wait(500),
            Now(|s| s.message(Msg::Toast(Event::New(note(1, "Ana", "Are you coming to the lake on Sunday?"))))),
            Wait(500),
            // Letters that reach far above and below their line, other scripts, and more than fits.
            Now(|s| {
                s.message(Msg::Toast(Event::New(note(
                    2,
                    "Ǻ\u{302}\u{30a} jÉgy \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{6f22}\u{5b57} \u{1f389}",
                    &"Ẫ\u{301}\u{307}gy \u{645}\u{631}\u{62d}\u{628}\u{627} ffj ".repeat(12),
                ))))
            }),
            Wait(150),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(600),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| {
                s.poke(&Id::Hush);
            }),
            Wait(500),
            Now(|s| many(s, 3)),
            Wait(900),
            Now(|s| key(s, 0x1B)),
            Wait(600),
            Now(|s| lit(s, false)),
            Wait(500),
            Now(|s| rest_over(s, Id::Logo)),
            Wait(300),
            Now(|s| lit(s, true)),
            Wait(500),
            Music(true),
            Wait(900),
            Now(|s| rest_over(s, Id::Status(Page::Main))),
            Wait(400),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(600),
            Now(|s| s.show(None)),
            Wait(400),
            Now(|s| s.prefs.music = crate::prefs::Music::Liquid),
            Wait(900),
            Now(|s| s.prefs.music = crate::prefs::Music::Bars),
            Music(false),
            Wait(900),
            Check("enough pictures were compared", |s| s.g.exact.compared > 250),
            // Nothing at all for a while: how much does that cost?
            Round("tab"),
            Wait(1500),
            Part("tab"),
            Now(|s| s.on_key(Key::Next)),
            Wait(60),
            Now(|s| s.on_key(Key::Next)),
            Wait(900),
            Check("the windows are there to choose from", |s| s.whole.switch.as_ref().is_some_and(|w| w.all.len() >= 3)),
            Shot("80-switcher"),
            Check("over each of them the mouse is ours", |s| (0..s.whole.switch.as_ref().map_or(0, |w| w.all.len())).all(|k| over_us(s, &Id::Switch(k)))),
            Now(|s| {
                let k = s.whole.switch.as_ref().map_or(0, |w| w.all.len()) - 1;
                CHOSEN.store(s.whole.switch.as_ref().map_or(0, |w| w.all[k].id), Relaxed);
                click_for_real(s, &Id::Switch(k), 0x0201);
            }),
            Wait(150),
            Now(|s| click_for_real(s, &Id::Switch(s.whole.switch.as_ref().map_or(1, |w| w.all.len()) - 1), 0x0202)),
            Wait(700),
            Check("a click ends the choice", |s| s.whole.switch.is_none()),
            Check("and takes that window", |s| s.stack().first().is_some_and(|w| w.id == CHOSEN.load(Relaxed))),
            Now(|s| s.on_key(Key::Next)),
            Wait(60),
            Now(|s| s.on_key(Key::Next)),
            Wait(700),
            Now(|s| {
                let k = s.whole.switch.as_ref().map_or(0, |w| w.at);
                CHOSEN.store(s.whole.switch.as_ref().map_or(0, |w| w.all[k].id), Relaxed);
                s.on_key(Key::Choose);
            }),
            Wait(700),
            Check("the keys take one as well", |s| s.stack().first().is_some_and(|w| w.id == CHOSEN.load(Relaxed))),
            Now(|s| s.on_key(Key::Next)),
            Wait(60),
            Now(|s| s.on_key(Key::Next)),
            Wait(700),
            Now(|s| CHOSEN.store(s.whole.switch.as_ref().map_or(0, |w| w.all.len() as isize), Relaxed)),
            Now(|s| click_for_real(s, &Id::Switch(1), 0x0207)),
            Wait(80),
            Now(|s| click_for_real(s, &Id::Switch(1), 0x0208)),
            Wait(300),
            Check("the middle button closes one and the others stay", |s| s.whole.switch.as_ref().is_some_and(|w| w.all.len() as isize == CHOSEN.load(Relaxed) - 1)),
            Now(|s| s.on_key(Key::Cancel)),
            Wait(400),
            // There is no wallpaper on the desktop of a tour, so a picture stands in for it.
            Now(|s| {
                let (w, h) = (s.stage.2 as u32, s.stage.3 as u32);
                let paper = Picture { w, h, bgra: vec![0x50; (w * h * 4) as usize] };
                s.stills.extend(crate::desk::still(s.g.device(), &paper).map(|t| (s.monitor.id, t)));
                *STOOD.lock().unwrap() = s.stack().iter().filter(|w| !w.minimised).filter_map(|w| Some((w.id, crate::desk::fly::sizes(w.id)?.0))).collect();
                s.on_key(Key::Desktop);
            }),
            Check("the windows are on their way out, over themselves", |s| s.desktop_moves() && crate::os::away::here().is_empty()),
            Until(|s| !s.desktop_moves()),
            Check("then they are down, and nothing of the stage is left", |s| {
                let (down, stood) = (crate::os::away::here().len(), STOOD.lock().unwrap().len());
                println!("down {down} of {stood}, {}", s.stirs());
                down == stood && stood >= 3 && !s.desktop_moves()
            }),
            Wait(300),
            Now(|s| s.on_key(Key::Desktop)),
            Until(|s| !s.desktop_moves()),
            Wait(300),
            Check("and back they are, each where it was", |_| {
                let stood = STOOD.lock().unwrap();
                crate::os::away::here().is_empty() && stood.iter().all(|w| crate::desk::fly::sizes(w.0).is_some_and(|now| now.0 == w.1))
            }),
            // Asked for again before they are down, they turn round and nothing has happened to them.
            Now(|s| s.on_key(Key::Desktop)),
            Wait(60),
            Now(|s| s.on_key(Key::Desktop)),
            Until(|s| !s.desktop_moves()),
            Check("turned round on their way, none has gone down", |_| {
                let stood = STOOD.lock().unwrap();
                crate::os::away::here().is_empty() && stood.iter().all(|w| crate::desk::fly::sizes(w.0).is_some_and(|now| now.0 == w.1))
            }),
            Check("and Windows has said of each that it is up, so none carries a note", |_| stood().iter().all(|h| !crate::os::away::noted(*h))),
            // With nothing drawn, as with a film up, the clock sees them down and up.
            Now(|s| {
                s.no_frames(true);
                s.on_key(Key::Desktop);
            }),
            Until(|s| !s.desktop_moves()),
            Check("with nothing drawn they go down all the same", |_| crate::os::away::here().len() == stood().len()),
            Now(|s| s.on_key(Key::Desktop)),
            Until(|s| !s.desktop_moves()),
            Wait(400),
            Check("and come back", |_| all_up()),
            Now(|s| s.no_frames(false)),
            // Without animations they are asked down at once, and one can be wanted before they are there.
            Now(|s| {
                s.still = true;
                s.on_key(Key::Desktop);
                let last = *stood().last().unwrap();
                CHOSEN.store(last, Relaxed);
                assert!(s.desktop_wants(last));
            }),
            Until(|s| !s.desktop_moves()),
            Wait(600),
            Check("one that is wanted while they go down brings them back, and lies on top", |_| all_up() && on_top() == CHOSEN.load(Relaxed)),
            // The word another screen sends.
            Now(|s| s.on_key(Key::Desktop)),
            Until(|s| !s.desktop_moves()),
            Wait(200),
            Now(|s| {
                let second = stood()[1];
                CHOSEN.store(second, Relaxed);
                s.message(Msg::Wanted(second));
            }),
            Until(|s| !s.desktop_moves()),
            Wait(600),
            Check("a window wanted from another screen brings all back, and lies on top", |_| all_up() && on_top() == CHOSEN.load(Relaxed)),
            Now(|s| s.message(Msg::Wanted(CHOSEN.load(Relaxed)))),
            Wait(300),
            Check("and asked again, nothing is put down for it", |s| all_up() && !s.desktop_moves()),
            // Brought up without Suave, as by an icon beside the clock, and then minimised by hand.
            Now(|s| s.on_key(Key::Desktop)),
            Until(|s| !s.desktop_moves()),
            Wait(200),
            Now(|_| shown(stood()[0], 9)),
            Wait(500),
            Check("one brought up by somebody else loses its note", |_| !crate::os::away::noted(stood()[0])),
            Now(|_| shown(stood()[0], 6)),
            Wait(500),
            Check("and minimised by hand it is none of those that are away", |_| !crate::os::away::here().contains(&stood()[0])),
            Now(|s| s.on_key(Key::Desktop)),
            Until(|s| !s.desktop_moves()),
            Wait(400),
            Check("the others come back and it stays down", |_| {
                let all = stood();
                crate::os::away::here().is_empty() && crate::os::window::minimised(all[0]) && all[1..].iter().all(|h| !crate::os::window::minimised(*h))
            }),
            // Nothing is left that we could put down.
            Now(|_| stood().iter().for_each(|h| shown(*h, 6))),
            Wait(500),
            Now(|s| {
                CHOSEN.store(s.asked_windows as isize, Relaxed);
                s.on_key(Key::Desktop);
            }),
            Check("with nothing to put down, Windows is asked to do it", |s| s.asked_windows as isize == CHOSEN.load(Relaxed) + 1 && !s.desktop_moves()),
            Now(|s| {
                s.still = !crate::os::wishes().motion;
                stood().iter().for_each(|h| shown(*h, 9));
            }),
            Wait(600),
            Now(|s| {
                s.stills.clear();
                s.on_key(Key::Next);
            }),
            Wait(60),
            Now(|s| s.on_key(Key::Next)),
            Wait(700),
            Now(|s| s.on_key(Key::Small)),
            Wait(700),
            Shot("81-switcher-small"),
            Check("M puts the chosen window down and chooses another", |s| {
                s.whole.switch.as_ref().is_some_and(|w| w.all.last().is_some_and(|x| x.minimised) && !w.all[w.at].minimised)
            }),
            Now(|s| s.on_key(Key::Quit)),
            Wait(600),
            Check("Q closes every window of the app", |s| s.whole.switch.is_none()),
            Now(|s| s.on_key(Key::Cancel)),
            Wait(400),
            Round("idle"),
            // As in earnest: Windows shows what it can show by itself.
            Now(|s| s.humming_only = true),
            Until(|s| !s.apps.apps.is_empty()),
            Wait(9000),
            Part("idle"),
            Wait(10000),
            Check("the arcs of the rings are left to Windows at rest", |s| s.lent || s.g.back.arcs.is_none()),
            // A new minute turns over in its place, and nothing else is painted for it.
            Part("a new minute"),
            Now(|s| {
                let last = s.now / 60 % 60 == 59;
                s.now += if last { -60 } else { 60 };
                if let Some(w) = s.swaps.get_mut("clock") {
                    w.now = w.now.chars().map(|c| if c.is_ascii_digit() { '7' } else { c }).collect();
                }
            }),
            Wait(120),
            Check("a new minute is painted by itself", |s| s.quiet && s.ticking > 0 && !s.busy() && s.restless()),
            Wait(900),
            Check("and then nothing is", |s| s.ticking <= 1 && !s.busy()),
            // And how quick is it when somebody comes back?
            Part("opening quick"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(700),
            Check("and painted while something is out", |s| !s.lent),
            Now(|s| s.show(None)),
            Wait(500),
            // Without animations a single picture may be all there is, and it must not leave the arcs of Windows lying over ours.
            Now(|s| {
                s.still = true;
                s.show(Some(Panel::Sheet));
            }),
            Wait(500),
            Check("also with animations off nothing of Windows' arcs is left over what is painted", |s| !s.lent && s.lingering == 0),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| s.still = !crate::os::wishes().motion),
            Part("opening search"),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(700),
            Round("sheet"),
            Until(|s| !s.apps.apps.is_empty()),
            Dress("tide"),
            Now(|s| lit(s, true)),
            Wait(1500),
            Part("sheet"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Shot("30-sheet-button"),
            Check("the button in quick settings opens the sheet", |s| s.poke(&Id::Sheet) && s.open == Some(Panel::Sheet)),
            Wait(80),
            Shot("31-sheet-mid"),
            Wait(900),
            Shot("32-sheet"),
            Check("Suave's half is all there without scrolling", |s| s.sheet.part == 0 && s.sheet_most() == 0.0),
            Check("a custom key can be found in place of the old one", |s| {
                let buttons = there(s, Id::EditKeys) && there(s, Id::ReloadKeys);
                s.shortcuts_read(crate::os::keys::bindings::read("quick = 'Ctrl+Alt+K'\nsearch = 'Ctrl+Shift+Space'"));
                let quick = |words| s.sheet_lists(&crate::base::shortcuts::words(words), 0).0.iter().any(|(g, _)| g.lines.iter().any(|l| l.1 == "Quick settings"));
                buttons && quick("ctrl alt k") && !quick("win a")
            }),
            Wait(600),
            Shot("32-sheet-changed"),
            Check("a bad edit leaves those keys alone", |s| {
                s.shortcuts_read(crate::os::keys::bindings::read("quick = 'K'"));
                s.sheet.changes.len() == 2 && s.sheet.note.is_some()
            }),
            Now(|s| {
                s.shortcuts_read(Ok(vec![]));
                s.sheet.note = None;
                s.settle();
            }),
            Wait(600),
            Check("it takes clicks, and what is below it does not", |s| s.takes(s.g.w / 2.0, s.bar() + s.sheet_h() - 20.0) && !s.takes(s.g.w / 2.0, s.bar() + s.sheet_h() + 40.0)),
            Check("Enter does nothing", |s| {
                s.event(Ev::Key(0x0D));
                s.open == Some(Panel::Sheet) && s.sheet.query.is_empty()
            }),
            // Said when Suave only runs beside the taskbar, which a tour is not.
            Now(|s| {
                s.sheet.beside = true;
                s.settle();
            }),
            Wait(600),
            Shot("46-sheet-beside"),
            Now(|s| {
                s.sheet.beside = false;
                s.settle();
            }),
            Wait(500),
            Check("a line that does something lights under the pointer", |s| {
                rest_over(s, Id::Do("Win A"));
                s.hot == Some(Id::Do("Win A"))
            }),
            Wait(300),
            Shot("47-sheet-line"),
            Check("and a click does it", |s| s.poke(&Id::Do("Win A")) && s.open == Some(Panel::Quick)),
            Wait(900),
            Check("back to the sheet", |s| {
                s.show(Some(Panel::Sheet));
                s.open == Some(Panel::Sheet)
            }),
            Wait(900),
            Check("the other name can be clicked", |s| s.poke(&Id::Half(1)) && s.sheet.part == 1),
            Wait(70),
            Shot("33-sheet-turning"),
            Wait(900),
            Shot("34-sheet-windows"),
            Check("that half is longer than the screen", |s| s.sheet_most() > 0.0),
            Now(|s| s.event(Ev::Wheel(-600, (s.g.w * s.monitor.scale / 2.0) as i32, (400.0 * s.monitor.scale) as i32))),
            Wait(600),
            Shot("35-sheet-scrolled"),
            Now(|s| s.event(Ev::Wheel(-12000, (s.g.w * s.monitor.scale / 2.0) as i32, (400.0 * s.monitor.scale) as i32))),
            Wait(600),
            Shot("36-sheet-end"),
            Check("the wheel stops at the end", |s| (s.sheet.scroll.x - s.sheet_most()).abs() < 0.5),
            Now(|s| typed(s, "desk")),
            Wait(500),
            Shot("37-sheet-found"),
            Check("typing searches both halves, from the top", |s| found(s) > 4 && s.sheet.scroll.x == 0.0),
            Now(|s| typed(s, "win shift")),
            Wait(400),
            Shot("38-sheet-keys"),
            Now(|s| typed(s, "ctrl")),
            Wait(400),
            Shot("39-sheet-many"),
            Now(|s| typed(s, "no such thing")),
            Wait(400),
            Shot("40-sheet-none"),
            Check("nothing is found and it says so", |s| found(s) == 0 && s.sheet_most() == 0.0),
            Check("Escape empties the field, and once more closes it", |s| {
                s.event(Ev::Key(0x1B));
                let empty = s.open == Some(Panel::Sheet) && s.sheet.query.is_empty();
                s.event(Ev::Key(0x1B));
                empty && s.open.is_none()
            }),
            Wait(600),
            Check("and nothing of it takes clicks", |s| !s.takes(s.g.w / 2.0, 300.0)),
            Check("Win+/ opens it, empty again", |s| {
                s.on_key(Key::Sheet);
                s.open == Some(Panel::Sheet) && s.sheet.query.is_empty()
            }),
            Wait(700),
            Now(|s| s.event(Ev::Key(0x09))),
            Wait(600),
            Check("Tab goes to the other half", |s| s.sheet.part == 0),
            Check("and Win+/ closes it", |s| {
                s.on_key(Key::Sheet);
                s.open.is_none()
            }),
            Wait(500),
            Now(|s| lit(s, false)),
            Wait(900),
            Now(|s| s.on_key(Key::Sheet)),
            Wait(900),
            Shot("41-sheet-light"),
            Now(|s| {
                s.poke(&Id::Half(1));
            }),
            Wait(900),
            Shot("42-sheet-light-windows"),
            Now(|s| typed(s, "snip")),
            Wait(400),
            Shot("43-sheet-light-found"),
            Check("a click beside it closes it", |s| {
                let y = (s.g.h * s.monitor.scale / 2.0) as i32;
                for e in [Ev::Move(30, y), Ev::Press(crate::win::Button::Left, 30, y), Ev::Release(crate::win::Button::Left, 30, y)] {
                    s.event(e);
                }
                s.open.is_none()
            }),
            Wait(500),
            // As on a screen of 1280 by 720, which 1920 by 1080 is at 150 %. The picture has it in its corner.
            Now(|s| {
                (s.g.w, s.g.h) = (1280.0, 720.0);
                s.sheet.part = 0;
                lit(s, true);
                s.settle();
            }),
            Wait(700),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Sheet);
            }),
            Wait(120),
            Shot("44-sheet-small-mid"),
            Wait(900),
            Shot("45-sheet-small"),
            Check("on a small screen it still fits", |s| s.sheet_h() <= s.g.h - s.bar() && s.sheet_w() <= s.g.w),
            Now(|s| {
                s.show(None);
                (s.g.w, s.g.h) = (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale);
                s.settle();
            }),
            Round("overview"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.staged = true;
                s.wins.clear();
                s.tasks.clear();
                s.slots.clear();
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
                s.wear(true);
            }),
            Dress("dusk"),
            Wait(1500),
            Part("overview"),
            Now(|s| {
                s.prefs.desktops = true;
                many(s, 3);
            }),
            Wait(70),
            Shot("40-over-mid"),
            Wait(900),
            Shot("41-over"),
            Check("three desktops and the button for one more", |s| {
                (0..3).all(|i| s.over_spot(Zone::Desk(i)).0 > 0.0) && s.over_spot(Zone::Desk(3)).0 < 0.0 && s.over_spot(Zone::Add).0 > 0.0
            }),
            Check("every click is for it", |s| s.takes(3.0, s.g.h / 2.0) && s.takes(s.g.w / 2.0, s.g.h - 3.0)),
            // Saving the picture asked for one more.
            Wait(300),
            Check("standing open, nothing runs", |s| !s.restless()),
            Now(|s| point(s, Zone::Window(2, 0))),
            Wait(300),
            Shot("42-over-hover"),
            Check("the cross closes the window", |s| s.poke(&Id::Over(Zone::Close(2, 0))) && s.over.as_ref().is_some_and(|o| o.wins.iter().all(|w| w.h != 2))),
            Wait(200),
            Check("the middle button closes one too", |s| {
                let at = s.over_spot(Zone::Window(3, 0));
                s.over_hand(|x, y| Ev::Press(Button::Middle, x, y), at);
                s.over_hand(|x, y| Ev::Release(Button::Middle, x, y), at);
                s.over.as_ref().is_some_and(|o| o.wins.iter().all(|w| w.h != 3))
            }),
            Wait(200),
            Now(|s| {
                let (from, to) = (s.over_spot(Zone::Window(1, 0)), s.over_spot(Zone::Desk(2)));
                s.over_hand(|x, y| Ev::Press(Button::Left, x, y), from);
                s.over_hand(Ev::Move, ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
                s.over_hand(Ev::Move, (to.0, to.1 - 60.0));
            }),
            Wait(300),
            Shot("43-over-drag"),
            Now(|s| {
                let to = s.over_spot(Zone::Desk(2));
                s.over_hand(|x, y| Ev::Release(Button::Left, x, y), (to.0, to.1 - 60.0));
            }),
            Wait(60),
            Shot("44-over-falling"),
            Wait(600),
            Shot("44-over-dropped"),
            Check("a pulled window is on the other desktop", |s| s.over.as_ref().is_some_and(|o| o.wins[0].h == 1 && o.wins[0].desk == Some(2))),
            Now(|s| {
                let (from, to) = (s.over_spot(Zone::Window(1, 2)), s.over_spot(Zone::Desk(0)));
                s.over_hand(|x, y| Ev::Press(Button::Left, x, y), from);
                s.over_hand(Ev::Move, to);
            }),
            Wait(200),
            Check("a window is in the hand", |s| s.over_holds()),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(700),
            Check("a panel takes it out of the hand", |s| !s.over_holds() && !s.busy() && s.over.as_ref().is_some_and(|o| o.wins.iter().any(|w| w.h == 1 && w.desk == Some(2)))),
            Now(|s| {
                s.show(None);
                s.say("Timer", "a tour", "Time is up", "The timer has ended", 9);
            }),
            Wait(900),
            Now(|s| {
                let at = mid(s, &Id::News);
                s.over_hand(Ev::Move, at);
            }),
            Wait(400),
            Now(|s| {
                let at = mid(s, &Id::Hush);
                click_at(s, at, Button::Left);
            }),
            Check("a notification over the miniatures takes a click", |s| s.whole.now.is_none() && s.over_up()),
            Wait(500),
            Check("the button makes a desktop", |s| s.poke(&Id::Over(Zone::Add)) && s.over.as_ref().is_some_and(|o| o.desks == 4) && s.desks.0 == 4),
            Wait(60),
            Shot("45-over-added-mid"),
            Wait(600),
            Shot("45-over-added"),
            Now(|s| point(s, Zone::Desk(3))),
            Wait(250),
            Shot("45-over-cross"),
            Check("its cross removes a desktop", |s| s.poke(&Id::Over(Zone::Remove(3))) && s.over.as_ref().is_some_and(|o| o.desks == 3)),
            Wait(600),
            Check("arrows choose a desktop", |s| {
                key(s, LEFT);
                s.over.as_ref().is_some_and(|o| o.sel == 1)
            }),
            Wait(200),
            Shot("46-over-chosen"),
            Now(|s| key(s, ENTER)),
            Wait(70),
            Shot("46-over-into"),
            Wait(700),
            Check("Enter goes there and nothing is left", |s| s.over.is_none() && s.desks.1 == 1 && !s.takes(3.0, s.g.h / 2.0)),
            Check("the middle button on the desktops opens it", |s| {
                let Some(r) = s.spots.iter().find(|p| p.0 == Id::Desk(0)).map(|p| p.1) else { return false };
                s.over_hand(|x, y| Ev::Press(Button::Middle, x, y), r.middle());
                s.over_hand(|x, y| Ev::Release(Button::Middle, x, y), r.middle());
                s.over_up()
            }),
            Now(|s| {
                s.over_drop();
                many(s, 3);
            }),
            Wait(800),
            Check("typing starts the search", |s| {
                s.event(Ev::Char('n'));
                s.open == Some(Panel::Start) && s.query.text == "n" && s.over_up()
            }),
            Wait(700),
            Shot("47-over-search"),
            Check("Escape goes back to the desktops", |s| {
                key(s, ESCAPE);
                s.open.is_none() && s.over_up()
            }),
            Wait(500),
            Now(|s| s.show(Some(Panel::Sheet))),
            Wait(900),
            Check("nothing under the sheet of shortcuts takes a click", |s| s.over_up() && !s.spots.iter().any(|p| matches!(p.0, Id::Over(_)))),
            Now(|s| s.show(None)),
            Wait(600),
            Check("and once more leaves", |s| {
                key(s, ESCAPE);
                !s.over_up()
            }),
            Wait(700),
            Check("and then nothing is left", |s| s.over.is_none() && !s.takes(3.0, s.g.h / 2.0) && !s.restless()),
            Now(|s| many(s, 11)),
            Wait(900),
            Now(|s| {
                key(s, RIGHT);
                key(s, RIGHT);
                key(s, TAB);
            }),
            Wait(300),
            Shot("48-over-many"),
            Check("Tab picks a window of the chosen desktop", |s| s.over.as_ref().is_some_and(|o| o.sel == 2 && o.pick.is_some())),
            Now(|s| s.over_drop()),
            Now(|s| s.overview_made_up(1, 0, vec![])),
            Wait(900),
            Shot("49-over-empty"),
            Now(|s| {
                s.over_drop();
                s.wear(false);
            }),
            Wait(900),
            Now(|s| many(s, 3)),
            Wait(80),
            Shot("50-over-light-mid"),
            Wait(900),
            Now(|s| point(s, Zone::Window(1, 0))),
            Wait(300),
            Shot("50-over-light"),
            Now(|s| s.overview()),
            Wait(700),
            Check("asked again it goes away", |s| s.over.is_none()),
            Now(|s| s.wear(true)),
            Wait(600),
            Now(|s| many(s, 3)),
            Wait(900),
            Check("a number is the desktop with that number", |s| {
                s.event(Ev::Char('3'));
                !s.over_up() && s.desks.1 == 2
            }),
            Wait(900),
            Now(|s| {
                let w = ribbon(s);
                s.overview_made_up(2, 0, w);
            }),
            Wait(900),
            Shot("51-over-ribbon"),
            Check("every window of a long ribbon can be pointed at by itself", |s| {
                let at: Vec<f32> = (1..=5).map(|h| s.over_spot(Zone::Window(h, 0)).0).collect();
                at[0] > 0.0 && at.windows(2).all(|p| p[1] > p[0] + 20.0)
            }),
            Now(|s| point(s, Zone::Window(4, 0))),
            Wait(400),
            Shot("51-over-ribbon-hover"),
            Now(|s| s.over_drop()),
            Wait(600),
            // The corners.
            Check("a corner is given something to do", |s| {
                s.set(Opt::Hot(0), Hot::Desks.at());
                s.prefs.hot_top_left == Hot::Desks
            }),
            Now(|s| s.event(Ev::Move(0, 0))),
            Wait(90),
            Shot("52-corner-swells"),
            Check("it is not there at once", |s| !s.over_up() && s.swelling.goal == 1.0),
            Wait(900),
            Check("resting in the corner shows all desktops", |s| s.over_up() && s.swelling.x == 0.0),
            Now(|s| s.event(Ev::Move(1, 1))),
            Wait(600),
            Check("staying there does nothing more", |s| s.over_up()),
            Now(|s| {
                s.event(Ev::Move(300, 300));
                s.event(Ev::Move(0, 0));
            }),
            Wait(900),
            Check("and coming again takes them away", |s| !s.over_up()),
            Wait(600),
            Check("the lower right one the search", |s| {
                s.set(Opt::Hot(3), Hot::Search.at());
                s.prefs.hot_bottom_right == Hot::Search
            }),
            Now(|s| {
                let k = s.monitor.scale;
                s.event(Ev::Move((s.g.w * k) as i32 - 1, (s.g.h * k) as i32 - 1));
            }),
            Wait(90),
            Shot("52-corner-swells-below"),
            Wait(900),
            Check("there is the search", |s| s.open == Some(Panel::Start)),
            Now(|s| {
                s.show(None);
                s.event(Ev::Leave);
            }),
            Wait(600),
            Check("and back to nothing", |s| {
                s.set(Opt::Hot(0), 0);
                s.set(Opt::Hot(3), 0);
                s.prefs.corners_hot() == [Hot::Nothing; 4]
            }),
            Now(|s| s.event(Ev::Move(0, 0))),
            Wait(400),
            Check("a corner that is given nothing does nothing", |s| !s.over_up() && s.swelling.goal == 0.0 && s.open.is_none()),
            Now(|s| s.event(Ev::Leave)),
            Wait(600),
            // A window that was pulled there, or something carried there, was not thrown at the corner.
            Now(|s| {
                s.set(Opt::Hot(0), Hot::Desks.at());
                s.corner_dropped((s.stage.0, s.stage.1));
                s.event(Ev::Move(0, 0));
            }),
            Wait(600),
            Check("a window let go in a corner does not set it off", |s| !s.over_up() && s.swelling.goal == 0.0),
            Now(|s| {
                s.event(Ev::Leave);
                s.event(Ev::Over(0, 0));
                s.event(Ev::Out);
                s.event(Ev::Move(0, 0));
            }),
            Wait(600),
            Check("nor does something carried there", |s| !s.over_up()),
            Now(|s| {
                s.event(Ev::Leave);
                s.event(Ev::Move(0, 0));
            }),
            Wait(900),
            Check("once it has been left it counts again", |s| s.over_up()),
            Now(|s| {
                s.over_drop();
                s.set(Opt::Hot(0), 0);
                s.event(Ev::Leave);
            }),
            Wait(600),
            Round("reach"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.staged = true;
                s.wins.clear();
                s.tasks.clear();
                s.slots.clear();
                s.sys.measure(false);
                as_made(s);
                lit(s, true);
            }),
            Dress("dusk"),
            Wait(1200),
            Part("reach"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Check("before a key there is no ring", |s| !s.by_key && s.reach.is_none() && s.stops.len() > 10),
            Now(|s| key(s, TAB)),
            Wait(300),
            Check("the first key shows where one is", |s| s.by_key && s.reach.is_some() && s.reach == s.stops.first().map(|s| s.id.clone())),
            Shot("70-ring"),
            Now(|s| key(s, RIGHT)),
            Check("right goes to the words beside it", |s| matches!(s.reach, Some(Id::Go(Page::Net)))),
            Now(|s| key(s, DOWN)),
            Check("down goes down", |s| s.reach.is_some() && !matches!(s.reach, Some(Id::Go(Page::Net)))),
            Check("tab comes to everything and round again", |s| {
                let begun = s.reach.clone();
                let mut seen = 0;
                for _ in 0..s.stops.len() {
                    key(s, TAB);
                    seen += 1;
                    if s.reach == begun {
                        break;
                    }
                }
                seen == s.stops.len() && s.reach == begun
            }),
            Check("it comes to the gear", |s| until_on(s, |id| *id == Id::Go(Page::Look))),
            Now(|s| key(s, ENTER)),
            Wait(900),
            Check("enter does what a click does, and the list goes on from there", |s| s.page == Page::Look && s.reach == Some(Id::Go(Page::Look))),
            Now(|s| key(s, DOWN)),
            Now(|s| key(s, ENTER)),
            Wait(900),
            Check("the next page of the list", |s| s.page == Page::Bar && s.reach == Some(Id::Go(Page::Bar))),
            Now(|s| key(s, RIGHT)),
            Wait(300),
            Check("right leads into the page", |s| s.stops.iter().any(|p| Some(&p.id) == s.reach.as_ref() && p.rolls)),
            Shot("71-in-the-page"),
            Now(|s| key(s, END)),
            Wait(700),
            Check("the last thing is brought into sight", ring_in_sight),
            Shot("72-the-end"),
            Now(|s| key(s, LEFT)),
            Now(|s| key(s, HOME_KEY)),
            Wait(600),
            Check("it comes to a slider", |s| s.poke(&Id::Go(Page::Look)) && !s.by_key),
            Wait(900),
            Check("a slider is reached", |s| until_on(s, |id| matches!(id, Id::Slide(_)))),
            Wait(700),
            Check("and is in sight", ring_in_sight),
            Shot("73-slider"),
            Check("right moves it, and left moves it back", |s| {
                let was = s.prefs.clone();
                key(s, RIGHT);
                let there = s.prefs != was;
                key(s, LEFT);
                there && s.prefs == was
            }),
            Now(|s| key(s, BACK)),
            Wait(900),
            Check("backspace leads back, to the gear", |s| s.page == Page::Main && s.reach == Some(Id::Go(Page::Look))),
            Now(|s| key(s, ESCAPE)),
            Wait(600),
            Check("and escape closes it", |s| s.open.is_none() && !s.by_key),
            Round("settings"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.staged = true;
                s.wins.clear();
                s.tasks.clear();
                s.slots.clear();
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
                as_made(s);
                s.sys.measure(false);
                lit(s, true);
            }),
            Dress("dusk"),
            Wait(1500),
            Part("settings"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Check("the gear leads to the settings", |s| s.poke(&Id::Go(Page::Look))),
            Wait(70),
            Shot("60-set-opening"),
            Wait(900),
            Shot("61-look"),
            Check("the look is as deep as it says", roomy),
            Check("all of it stands in the panel", inside_the_panel),
            Check("the panel takes clicks over its whole width", |s| s.takes(s.g.w - SETTINGS_W + 4.0, s.bar() + 200.0) && !s.takes(s.g.w - SETTINGS_W - 40.0, s.bar() + 200.0)),
            Check("the list leads to the bar", |s| s.poke(&Id::Go(Page::Bar))),
            Wait(70),
            Shot("62-turning"),
            Wait(800),
            Shot("63-bar"),
            Check("the bar page is as deep as it says", roomy),
            Check("all of the bar page stands in the panel", inside_the_panel),
            Check("to the dock", |s| s.poke(&Id::Go(Page::Dock))),
            Wait(800),
            Shot("64-dock-page"),
            Check("the dock page is as deep as it says", roomy),
            Check("it can be drawn with every side and shape of bar and dock", |s| {
                let was = s.prefs.clone();
                let mut drawn = true;
                for (bar, side, shape, long) in (0..4).flat_map(|b| (0..5).flat_map(move |d| (0..4).flat_map(move |s| (0..2).map(move |l| (b, d, s, l))))) {
                    let now = s.prefs.clone();
                    s.prefs.bar_side = crate::prefs::Place::nth(bar);
                    s.prefs.dock_side = crate::prefs::DockPlace::nth(side);
                    s.prefs.dock_shape = crate::prefs::DockShape::nth(shape);
                    s.prefs.dock_long = long == 1;
                    s.apply(&now);
                    s.rest();
                    drawn &= s.draw().is_ok();
                }
                let now = std::mem::replace(&mut s.prefs, was);
                s.apply(&now);
                s.rest();
                drawn
            }),
            Wait(900),
            Check("to the search", |s| s.poke(&Id::Go(Page::Search))),
            Wait(800),
            Shot("65-search-page"),
            Check("the search page is as deep as it says", roomy),
            Check("to the notifications", |s| s.poke(&Id::Go(Page::Notes))),
            Wait(800),
            Shot("66-notes-page"),
            Check("the notifications page is as deep as it says", roomy),
            Check("to the windows of other programs", |s| s.poke(&Id::Go(Page::Titles))),
            Wait(800),
            Shot("67-titles-page"),
            Check("the page of the windows is as deep as it says", roomy),
            Check("beads bring their line along", |s| {
                let before = s.prefs.window_line;
                set(s, Opt::Buttons, 1) && !before && s.prefs.window_line && s.prefs.buttons == crate::prefs::Buttons::Beads
            }),
            Wait(300),
            Check("which can go again", |s| s.poke(&Id::Set(Opt::WindowLine, 0)) && !s.prefs.window_line),
            Check("the corners as Windows has them", |s| set(s, Opt::Corners, 2) && s.prefs.corners == crate::prefs::Corners::Square),
            Wait(600),
            Shot("67-titles-page-on"),
            Check("and off again", |s| set(s, Opt::Buttons, 0)),
            Now(|s| {
                set(s, Opt::Corners, 0);
                set(s, Opt::Titles, 0);
            }),
            Check("to the desktops", |s| s.poke(&Id::Go(Page::Desks))),
            Wait(800),
            Shot("67-desks-page"),
            Check("the desktops page is as deep as it says", roomy),
            Check("to the page about Suave", |s| s.poke(&Id::Go(Page::About))),
            Wait(800),
            Shot("68-about-page"),
            Check("the about page is as deep as it says", roomy),
            Check("the page that is up does not close when its name is clicked", |s| s.poke(&Id::Go(Page::About)) && s.open == Some(Panel::Quick)),
            // The look: presets, colours, glass, corners.
            Check("back to the look", |s| s.poke(&Id::Go(Page::Look))),
            Wait(700),
            Check("a preset is one click", |s| s.poke(&Id::Preset(1)) && s.prefs.material == Material::Glass),
            Wait(1200),
            Shot("69-preset-glass"),
            Check("another one", |s| s.poke(&Id::Preset(2)) && s.prefs.hue == Some(255) && s.dark),
            Wait(1200),
            Shot("70-preset-ink"),
            Check("a light one", |s| s.poke(&Id::Preset(3)) && !s.dark),
            Wait(1200),
            Shot("71-preset-bloom"),
            Check("a broken file of a look changes nothing", |s| {
                // Only where a tour was told to write.
                if std::env::var_os("SUAVE_HOME").is_none() {
                    return true;
                }
                let was = s.prefs.clone();
                let _ = std::fs::write(Prefs::look_file(), "hue = = 3");
                s.load_look();
                s.prefs == was && s.settings.said.is_some_and(|w| w.starts_with("There is no look"))
            }),
            Check("the look can be saved", |s| s.poke(&Id::SaveLook) && s.settings.saved),
            Check("as it was made again", |s| s.poke(&Id::Preset(0)) && s.prefs == Prefs::default()),
            Wait(1200),
            Shot("72-preset-suave"),
            Check("and the saved one loaded", |s| s.poke(&Id::LoadLook) && s.prefs.round > 1.4 && s.prefs.mode == Mode::Light && s.prefs.hue == Some(350)),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Preset(0));
            }),
            Wait(900),
            Check("the line of colours gives an own one", |s| pull(s, Id::Hue, 0.4) && s.prefs.hue.is_some_and(|h| (130..160).contains(&h))),
            Wait(900),
            Shot("73-own-colour"),
            Check("the colour goes along with the hand that pulls", |s| {
                let Some((_, a, b)) = s.tracks.iter().find(|t| t.0 == Id::Hue).cloned() else { return false };
                let Some(y) = s.spots.iter().find(|p| p.0 == Id::Hue).map(|p| p.1.cy()) else { return false };
                let k = s.monitor.scale;
                let at = |v: f32| (((a + (b - a) * v) * k) as i32, (y * k) as i32);
                let far = |s: &Shell| {
                    let (h, vivid) = s.colouring();
                    let (is, to) = (s.theme.accent, Theme::new(s.dark, h, vivid).accent);
                    (is.r - to.r).abs().max((is.g - to.g).abs()).max((is.b - to.b).abs())
                };
                let (x, y0) = at(0.4);
                s.event(Ev::Move(x, y0));
                s.event(Ev::Press(Button::Left, x, y0));
                let mut worst = 0.0f32;
                for step in 1..=60 {
                    let (x, y) = at(0.4 + step as f32 * 0.005);
                    s.event(Ev::Move(x, y));
                    s.advance(0.008);
                    worst = worst.max(far(s));
                }
                let (x, y) = at(0.7);
                s.event(Ev::Release(Button::Left, x, y));
                worst < 0.02 && s.prefs.hue.is_some_and(|h| (249..=253).contains(&h))
            }),
            Check("strength can be pulled", |s| pull(s, Id::Slide(Opt::Vivid), 1.0) && s.prefs.vivid > 1.6),
            Wait(900),
            Shot("74-vivid"),
            Check("and the wallpaper's comes back", |s| s.poke(&Id::Wallpaper) && s.prefs.hue.is_none()),
            Check("light can be chosen", |s| set(s, Opt::Mode, 2) && !s.dark),
            Wait(900),
            Check("and as Windows has it", |s| set(s, Opt::Mode, 0) && s.dark == s.windows_dark),
            Now(|s| lit(s, true)),
            Wait(900),
            Check("glass can be had", |s| set(s, Opt::Material, 1) && s.prefs.material == Material::Glass),
            Wait(700),
            Check("and made clearer", |s| pull(s, Id::Slide(Opt::Clear), 1.0) && s.pane().body < 0.47),
            Wait(900),
            Shot("75-clear-glass"),
            Check("liquid glass can be chosen", |s| {
                let available = s.g.back.look() == crate::glass::Look::Glass;
                set(s, Opt::Material, 2) && s.prefs.material == Material::LiquidGlass && (!available || s.g.back.look() == s.pane().look)
            }),
            Wait(600),
            Check("the liquid controls fit", roomy),
            Check("dark tint changes only dark glass", |s| {
                pull(s, Id::Slide(Opt::DarkTint), 0.25) && (s.pane().body - 0.25).abs() < 0.01 && s.prefs.light_tint == crate::prefs::LIGHT_TINT
            }),
            Check("light tint can be removed independently", |s| pull(s, Id::Slide(Opt::LightTint), 0.0) && (s.pane().body - 0.25).abs() < 0.01),
            Check("automatic contrast can be disabled", |s| set(s, Opt::AutoContrast, 0) && !s.prefs.auto_contrast && (s.glass.x == 0.0 || s.g.back.look() == s.pane().look)),
            Wait(300),
            Check("automatic contrast can be restored", |s| set(s, Opt::AutoContrast, 0) && s.prefs.auto_contrast && (s.glass.x == 0.0 || s.g.back.look() == s.pane().look)),
            Check("liquid glass can be tinted", |s| pull(s, Id::Slide(Opt::Clear), 0.5) && s.pane().body > 0.5),
            Wait(600),
            Shot("75-liquid-dark"),
            Now(|s| lit(s, false)),
            Wait(800),
            Shot("75-liquid-light"),
            Check("liquid transparency can be turned off", |s| pull(s, Id::Slide(Opt::Clear), 0.0) && s.pane().body == 1.0),
            Wait(400),
            Check("full transparency shows the backdrop", |s| {
                pull(s, Id::Slide(Opt::Clear), 1.0) && s.pane().body == 0.0 && (s.glass.x == 0.0 || s.g.back.look() == s.pane().look)
            }),
            Wait(400),
            Shot("75-liquid-clear"),
            Now(|s| {
                lit(s, true);
                set(s, Opt::Material, 0);
                lined_up(s);
            }),
            Wait(1200),
            // The rest of the page is further down.
            Now(|s| s.page_up.go((s.page_h(s.page) - s.quick_h()).max(0.0))),
            Wait(500),
            Check("tight corners", |s| pull(s, Id::Slide(Opt::Round), 0.0) && s.prefs.round < 0.6),
            Check("and a thin frame", |s| pull(s, Id::Slide(Opt::Frame), 0.2) && s.prefs.frame == 4.0),
            Wait(900),
            Shot("76-tight"),
            Check("very round corners", |s| pull(s, Id::Slide(Opt::Round), 1.0) && s.prefs.round > 1.4),
            Check("a wide frame and a deep shadow", |s| pull(s, Id::Slide(Opt::Frame), 1.0) && pull(s, Id::Slide(Opt::Shadow), 1.0) && s.prefs.shadow > 1.9),
            Wait(900),
            Shot("77-round"),
            Now(|s| s.page_up.go((s.page_h(s.page) - s.quick_h()).max(0.0))),
            Wait(500),
            Check("instant", |s| pull(s, Id::Slide(Opt::Pace), 1.0) && s.prefs.pace > 2.9),
            Wait(300),
            Now(|s| s.page_up.go(0.0)),
            Wait(500),
            Check("back to how it looked", |s| s.poke(&Id::Preset(0)) && s.prefs.pace == 1.0),
            // The bar.
            Check("to the bar again", |s| s.poke(&Id::Go(Page::Bar))),
            Wait(900),
            Check("desktop buttons are off by default and can be turned on", |s| {
                !s.prefs.desktops && !s.spots.iter().any(|p| matches!(p.0, Id::Desk(_) | Id::NewDesk)) && set(s, Opt::Desktops, 0) && s.prefs.desktops
            }),
            Check("everything in the bar can be turned off", |s| {
                let all = [Opt::Mark, Opt::Desktops, Opt::Title, Opt::Meters, Opt::Memory, Opt::Network, Opt::Sound, Opt::Bell, Opt::Date];
                all.iter().all(|o| set(s, *o, 0)) && !s.prefs.mark && !s.prefs.date && !s.prefs.meters
            }),
            Wait(900),
            Shot("78-bar-bare"),
            Check("and nothing of it takes clicks", |s| {
                !s.spots.iter().any(|p| matches!(p.0, Id::Logo | Id::Desk(_) | Id::NewDesk | Id::Load | Id::Status(Page::Net | Page::Sound | Page::News)))
                    && s.spots.iter().any(|p| p.0 == Id::Status(Page::Main))
            }),
            Check("one ring alone", |s| set(s, Opt::Memory, 0)),
            Check("the date in another way", |s| set(s, Opt::Dated, 5) && s.prefs.date && s.prefs.dated == Dated::Iso),
            Check("and seconds", |s| set(s, Opt::Seconds, 0) && s.prefs.seconds),
            Wait(900),
            Shot("79-bar-seconds"),
            Now(|s| {
                s.show(None);
                // The rings would move by themselves and be counted with the clock.
                s.sys.measure(false);
                s.near = false;
                s.settle();
            }),
            Wait(1500),
            // Only the clock is painted while the seconds run.
            Part("seconds"),
            Wait(3000),
            Part("settings"),
            Shot("80-seconds"),
            // What comes down over the clock is not painted over by it.
            Music(true),
            Now(|s| {
                if let Some(t) = s.track.clone() {
                    s.message(Msg::Track(Some(Track { title: "Another one".into(), ..t })));
                }
            }),
            Wait(2400),
            Check("a song is shown", |s| s.song_in.x == 1.0),
            Check("and the clock does not paint over it", |s| !s.quiet),
            Shot("80-song-over-seconds"),
            Wait(1800),
            Music(false),
            Wait(900),
            Now(|s| s.on_key(Key::Next)),
            Wait(2400),
            Check("nor over the switcher", |s| s.whole.switch.is_none() || !s.quiet),
            Now(|s| s.on_key(Key::Cancel)),
            // Until it has gone, and one more second has passed.
            Wait(1900),
            Check("and then it is only the clock again", |s| s.quiet || s.busy()),
            Now(|s| {
                as_made(s);
                s.sys.measure(false);
                s.show(Some(Panel::Quick));
            }),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(700),
            // The dock.
            Check("the dock page", |s| s.poke(&Id::Go(Page::Dock))),
            Wait(800),
            Check("a larger dock with dots", |s| pull(s, Id::Slide(Opt::Icons), 1.0) && set(s, Opt::Marks, 1) && s.prefs.icons == 64.0 && s.prefs.marks == Marks::Dots),
            Check("how much it grows can be pulled", |s| pull(s, Id::Slide(Opt::Swell), 1.0) && s.prefs.swell > 0.79),
            Now(docked),
            Wait(900),
            Now(pointed),
            Wait(700),
            Shot("81-dock-large"),
            Check("growing and names can be turned off", |s| set(s, Opt::Magnify, 0) && set(s, Opt::Labels, 0)),
            Wait(300),
            Check("then there is no slider for it", |s| !s.tracks.iter().any(|t| t.0 == Id::Slide(Opt::Swell))),
            Now(|s| {
                pull(s, Id::Slide(Opt::Icons), 0.0);
                pointed(s);
            }),
            Wait(900),
            Shot("82-dock-small"),
            Check("and none grows", |s| s.slots.iter().all(|i| i.size.goal == 1.0)),
            // The search.
            Now(|s| {
                as_made(s);
                s.sys.measure(false);
                s.near = false;
                s.mouse = None;
                s.settle();
            }),
            Check("the search page", |s| s.poke(&Id::Go(Page::Search))),
            Wait(800),
            Check("seven apps in a row", |s| set(s, Opt::Columns, 3) && s.prefs.columns == 7),
            Check("an own address can be chosen", |s| set(s, Opt::Engine, 4) && s.prefs.engine == Engine::Own),
            Wait(700),
            Shot("83-own-empty"),
            Check("the page grows for it", roomy),
            Check("and written", |s| {
                let ok = s.poke(&Id::Own);
                "https://search.example.org/a/rather/long/way/to/it?with=words&q=%s".chars().for_each(|c| s.event(Ev::Char(c)));
                ok && s.settings.typing && s.prefs.own.ends_with("q=%s") && s.prefs.web_for("x").is_some_and(|u| u.starts_with("https://search.example.org/") && u.ends_with("q=x"))
            }),
            Wait(500),
            Shot("84-own-long"),
            Check("Enter ends the writing", |s| {
                key(s, ENTER);
                !s.settings.typing && s.open == Some(Panel::Quick)
            }),
            Wait(300),
            Shot("85-own-written"),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(900),
            Shot("86-seven"),
            Check("the grid has seven in a row and takes clicks", |s| s.takes(s.g.w / 2.0 - 400.0, s.g.h - 150.0)),
            Now(|s| s.show(None)),
            Wait(400),
            Now(|s| {
                s.show(Some(Panel::Quick));
            }),
            Wait(700),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(500),
            Now(|s| {
                s.poke(&Id::Go(Page::Search));
            }),
            Wait(700),
            Check("web and files can be turned off", |s| set(s, Opt::Web, 0) && set(s, Opt::Files, 0) && !s.prefs.web && !s.prefs.files),
            Wait(500),
            Shot("87-search-off"),
            Now(|s| {
                s.show(Some(Panel::Start));
                ask(s, "qqzzxx");
            }),
            Wait(900),
            Shot("88-nothing"),
            Check("nothing is found and nothing is offered", |s| s.hits.is_empty() && s.sel.is_none()),
            Check("Enter does nothing then", |s| {
                key(s, ENTER);
                s.open == Some(Panel::Start)
            }),
            Now(|s| {
                as_made(s);
                s.sys.measure(false);
                s.show(Some(Panel::Quick));
            }),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(600),
            // Notifications and desktops.
            Check("the notifications page", |s| s.poke(&Id::Go(Page::Notes))),
            Wait(800),
            Check("banners can be turned off", |s| set(s, Opt::Banners, 0) && !s.prefs.banners),
            Wait(500),
            Shot("89-no-banners"),
            Now(|s| {
                s.show(None);
                s.message(Msg::Toast(Event::New(note(7, "Ana", "Are you coming?"))));
            }),
            Wait(600),
            Check("then none hangs from the bar", |s| s.whole.now.is_none() && !s.takes(s.g.w - 200.0, s.bar() + 40.0)),
            Now(|s| {
                s.whole.unseen = 0;
                as_made(s);
                s.sys.measure(false);
                s.show(Some(Panel::Quick));
            }),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(600),
            Check("the desktops page", |s| s.poke(&Id::Go(Page::Desks))),
            Wait(800),
            Check("there at once", |s| set(s, Opt::Turn, 1) && s.prefs.glide && s.prefs.at_once),
            Check("or left to Windows", |s| set(s, Opt::Turn, 2) && !s.prefs.glide),
            Check("a corner of the screen is chosen", |s| set(s, Opt::HotOf, 1)),
            Wait(400),
            Check("and given something to do", |s| set(s, Opt::Hot(1), 2) && s.prefs.hot_top_right == Hot::Desktop),
            Wait(500),
            Shot("90-windows-turns"),
            Check("all desktops can be shown from there", |s| s.poke(&Id::AllDesks) && s.over_up()),
            Wait(900),
            Now(|s| s.over_drop()),
            Wait(300),
            // Back to how it was made asks twice.
            Now(|s| {
                s.show(Some(Panel::Quick));
            }),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(600),
            Now(|s| {
                s.poke(&Id::Preset(3));
            }),
            Wait(600),
            Check("to the page about Suave again", |s| s.poke(&Id::Go(Page::About))),
            Wait(800),
            Check("one click only asks", |s| s.poke(&Id::Reset) && s.prefs.hue == Some(350)),
            Check("a double click is no answer", |s| s.poke(&Id::Reset) && s.prefs.hue == Some(350)),
            Wait(900),
            Shot("91-reset-asks"),
            Check("the second click does it", |s| s.poke(&Id::Reset) && s.prefs == Prefs::default()),
            Wait(900),
            // Light.
            Now(|s| lit(s, false)),
            Wait(900),
            Shot("92-light-about"),
            Check("light look", |s| s.poke(&Id::Go(Page::Look))),
            Wait(900),
            Shot("93-light-look"),
            Check("light bar", |s| s.poke(&Id::Go(Page::Bar))),
            Wait(900),
            Shot("94-light-bar"),
            // Four outputs, two of them of one maker, and the end of the page, where one of them is chosen to be listened to.
            Now(|s| {
                let one = |id: &str, name: &str, of: &str| crate::os::sound::Device { id: id.into(), name: name.into(), of: of.into(), headphones: false };
                let all = vec![
                    one("a", "Speakers", "Realtek(R) Audio"),
                    one("b", "Digital Output", "Realtek(R) Audio"),
                    one("c", "Speakers", "7.1 Surround Sound"),
                    one("d", "Monitor", "HDMI Audio"),
                ];
                s.sound.out.devices = all;
                s.settle();
                s.page_up.set(s.page_h(s.page) - s.quick_h());
                s.touch();
            }),
            Wait(600),
            Check("which output the music listens to can be chosen", |s| s.poke(&Id::Set(Opt::MusicFrom, 3)) && s.prefs.music_from == "c"),
            Wait(600),
            Shot("94-listens-to"),
            Check("and left to Suave again", |s| s.poke(&Id::Set(Opt::MusicFrom, 0)) && s.prefs.music_from.is_empty()),
            Check("light dock", |s| s.poke(&Id::Go(Page::Dock))),
            Wait(900),
            Shot("95-light-dock"),
            Check("light search", |s| s.poke(&Id::Go(Page::Search))),
            Wait(900),
            Shot("96-light-search"),
            Check("light notifications", |s| s.poke(&Id::Go(Page::Notes))),
            Wait(900),
            Shot("97-light-notes"),
            Check("light desktops", |s| s.poke(&Id::Go(Page::Desks))),
            Wait(900),
            Shot("98-light-desks"),
            // As on a screen of 1280 by 720, which 1920 by 1080 is at 150 %. The picture has it in its corner.
            Now(|s| {
                (s.g.w, s.g.h) = (1280.0, 720.0);
                lit(s, true);
                s.settle();
            }),
            Check("small look", |s| s.poke(&Id::Go(Page::Look))),
            Wait(900),
            Shot("99-small-look"),
            Check("a long page can be scrolled", |s| s.page_h(s.page) > s.quick_h()),
            Now(|s| s.event(Ev::Wheel(-1200, ((s.g.w - 200.0) * s.monitor.scale) as i32, (400.0 * s.monitor.scale) as i32))),
            Wait(900),
            Shot("99-small-look-end"),
            Check("to its end", |s| (s.page_up.x - (s.page_h(s.page) - s.quick_h())).abs() < 0.5),
            Check("the list stays where it was", |s| s.spots.iter().any(|p| p.0 == Id::Go(Page::Bar) && p.1.h > 30.0)),
            Check("nothing hangs from the clock where the settings reach below it", |s| {
                let k = s.monitor.scale;
                s.event(Ev::Move((s.g.w / 2.0 * k) as i32, (20.0 * k) as i32));
                s.hot == Some(Id::Island) && s.pill_d.goal == 0.0
            }),
            Wait(300),
            Check("but it does beside the narrow panel", |s| {
                s.poke(&Id::Back);
                let k = s.monitor.scale;
                s.event(Ev::Move((s.g.w / 2.0 * k) as i32, (20.0 * k) as i32));
                s.pill_d.goal > 0.0
            }),
            Now(|s| s.mouse = None),
            Now(|s| {
                s.show(None);
                (s.g.w, s.g.h) = (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale);
                as_made(s);
                s.settle();
            }),
            Wait(600),
            Round("update"),
            Until(|s| !s.apps.apps.is_empty()),
            Dress("dusk"),
            Wait(1500),
            Part("about"),
            Now(|s| {
                // As the installed copy sees it.
                s.newer.installed = true;
                s.show(Some(Panel::Quick));
            }),
            Wait(900),
            Check("the gear leads to the settings", |s| s.poke(&Id::Go(Page::Look))),
            Wait(600),
            Shot("30-look"),
            Check("About can be opened from there", |s| s.poke(&Id::Go(Page::About))),
            Wait(70),
            Shot("31-about-mid"),
            Wait(900),
            Shot("31-about"),
            Check("the page is as deep as it says", roomy),
            Check("nothing is asked by itself", |s| !s.prefs.update_daily && s.newer.step == Step::Rest),
            Check("looking can be asked for", |s| s.poke(&Id::Update) && s.newer.step == Step::Looking),
            Wait(500),
            Shot("32-looking"),
            Check("a second click does not ask twice", |s| !s.poke(&Id::Update)),
            Now(|s| told(s, Step::Out(release(3)))),
            Wait(70),
            Shot("33-out-mid"),
            Wait(900),
            Shot("33-out"),
            Check("a newer one makes the page deeper, as it says", roomy),
            Check("the button updates", |s| s.poke(&Id::Update) && matches!(s.newer.step, Step::Fetching(_, 0))),
            Now(|s| told(s, Step::Fetching(release(3), 45))),
            Wait(700),
            Shot("34-fetching"),
            Check("while it comes there is nothing to click", |s| !s.spots.iter().any(|p| p.0 == Id::Update) && fits(s)),
            Now(|s| told(s, Step::Starting(release(3)))),
            Wait(700),
            Shot("35-installing"),
            Now(|s| told(s, Step::Failed(Some(release(3)), "Your virus scanner blocks the new one."))),
            Wait(700),
            Shot("36-failed"),
            Check("what failed can be tried again", |s| fits(s) && s.spots.iter().any(|p| p.0 == Id::Update)),
            Now(|s| told(s, Step::Out(release(4)))),
            Wait(800),
            Shot("37-long-line"),
            Check("a long line does not make the page deeper", roomy),
            Now(|s| told(s, Step::Out(release(9)))),
            Wait(800),
            Shot("37-long"),
            Check("a long list stays short", roomy),
            Now(|s| told(s, Step::Out(release(0)))),
            Wait(700),
            Shot("38-no-notes"),
            Now(|s| told(s, Step::Newest)),
            Wait(700),
            Shot("39-newest"),
            Check("the day's look can be chosen", |s| set(s, Opt::Daily, 0) && s.prefs.update_daily),
            Wait(500),
            Shot("40-daily"),
            Check("and taken back", |s| set(s, Opt::Daily, 0) && !s.prefs.update_daily),
            Now(|s| {
                s.newer.installed = false;
                told(s, Step::Out(release(2)));
            }),
            Wait(700),
            Shot("41-not-installed"),
            Now(|s| {
                s.newer.installed = true;
                told(s, Step::Out(release(3)));
                s.dark = false;
                s.recolour();
            }),
            Wait(1200),
            Shot("42-light-out"),
            Now(|s| told(s, Step::Fetching(release(3), 62))),
            Wait(700),
            Shot("43-light-fetching"),
            Now(|s| told(s, Step::Out(release(3)))),
            Wait(500),
            Check("the list leads to the look", |s| s.poke(&Id::Go(Page::Look)) && s.page == Page::Look),
            Wait(600),
            Shot("44-light-look"),
            Check("back leads to everything", |s| s.poke(&Id::Back) && s.page == Page::Main),
            Wait(600),
            Shot("45-light-main"),
            Now(|s| {
                s.dark = true;
                s.recolour();
            }),
            Wait(1200),
            Shot("46-main"),
            Now(|s| {
                told(s, Step::Rest);
                s.show(None);
            }),
            Wait(500),
            Round("dock"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.staged = true;
                s.apps.apps.retain(|a| USUAL.contains(&a.name.as_str()));
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
                s.wear(true);
                docked(s);
            }),
            Dress("dusk"),
            Wait(1500),
            Part("previews"),
            Now(|s| rest_on(s, "File Explorer")),
            Wait(150),
            Check("passing over an icon brings nothing out", |s| !s.dock.up && s.dock.h.x == 0.0),
            Until(|s| s.dock.up),
            Wait(50),
            Shot("50-previews-mid"),
            Wait(900),
            Shot("51-previews"),
            Check("resting on it brings its windows out, above the dock", |s| out(s, "File Explorer", false) && in_sight(s)),
            Check("with a card and a cross for each", |s| {
                [1, 2].iter().all(|n| mid(s, &Id::Card(NOBODY + n)).0 > 0.0 && mid(s, &Id::CardClose(NOBODY + n)).0 > 0.0) && mid(s, &Id::Card(NOBODY + 3)).0 < 0.0
            }),
            Check("and takes clicks there", |s| {
                let at = mid(s, &Id::Card(NOBODY + 1));
                s.takes(at.0, at.1)
            }),
            Wait(300),
            Check("standing out, nothing runs", |s| !s.restless()),
            Now(|s| {
                let at = mid(s, &Id::Card(NOBODY + 2));
                s.over_hand(Ev::Move, at);
            }),
            Wait(500),
            Shot("52-previews-card"),
            Check("the pointer can go up into it", |s| out(s, "File Explorer", false) && s.hot == Some(Id::Card(NOBODY + 2))),
            Check("and moving about in it moves nothing", |s| {
                let (to, b) = (s.dock.x.goal, s.bud_box());
                [0.1, 0.5, 0.9].iter().all(|k| {
                    s.over_hand(Ev::Move, (b.x + b.w * k, b.bottom() - 3.0));
                    s.swell();
                    s.dock_places().len() == s.slots.len() && s.dock.x.goal == to && s.slots.iter().all(|x| !x.size.moving())
                })
            }),
            Now(|s| rest_on(s, "Notepad")),
            Check("the next icon has it at once", |s| out(s, "Notepad", false)),
            Wait(60),
            Shot("53-glide-mid"),
            Wait(800),
            Shot("54-glide-long-title"),
            Check("the cross closes the window, and with the last one all of it goes back", |s| s.poke(&Id::CardClose(NOBODY + 4)) && !s.dock.up),
            Wait(700),
            Check("the app is gone from the dock", |s| !s.tasks.iter().any(|t| t.id == usual(s, "Notepad"))),
            Now(|s| {
                docked(s);
                (1..=8).for_each(|n| opened(s, 20 + n, "Paint", &format!("Sketch number {n} - Paint")));
                s.relay();
                s.settle();
            }),
            Wait(600),
            Now(|s| rest_on(s, "Paint")),
            Wait(1400),
            Shot("55-many"),
            Check("many windows get smaller pictures that fit the screen", |s| out(s, "Paint", false) && in_sight(s) && !s.bud_previews(&usual(s, "Paint")).list),
            Now(|s| {
                (1..=30).for_each(|n| opened(s, 40 + n, "Terminal", &format!("Terminal number {n}")));
                s.relay();
                s.settle();
            }),
            Wait(600),
            Now(|s| rest_on(s, "Terminal")),
            Wait(900),
            Shot("56-list"),
            Check("too many for pictures are a list", |s| out(s, "Terminal", false) && in_sight(s) && s.bud_previews(&usual(s, "Terminal")).list),
            Now(|s| s.event(Ev::Leave)),
            Wait(100),
            Check("leaving takes a moment", |s| s.dock.up),
            Wait(900),
            Check("and then nothing is left", put_away),
            Now(docked),
            Wait(600),
            Now(|s| {
                s.before = NOBODY + 1;
                rest_on(s, "File Explorer");
            }),
            Check("the wheel over an icon goes on to its next window, and shows which", |s| {
                spin(s, -120, "File Explorer");
                s.before == NOBODY + 2 && out(s, "File Explorer", false)
            }),
            Wait(900),
            Shot("57-wheel"),
            Check("and back", |s| {
                spin(s, 120, "File Explorer");
                s.before == NOBODY + 1
            }),
            Now(|s| {
                s.event(Ev::Leave);
                s.before = 0;
            }),
            Wait(1200),
            Check("and it goes when the pointer does", put_away),
            Now(docked),
            Wait(600),
            Now(|s| {
                let at = icon_at(s, "File Explorer");
                s.over_hand(Ev::Move, at);
                s.over_hand(|x, y| Ev::Press(Button::Left, x, y), at);
            }),
            Wait(700),
            Check("nothing comes out under a button that is held", |s| !s.dock.up && s.down.is_some()),
            Now(|s| {
                crate::win::let_go();
                s.event(Ev::Lost);
                s.event(Ev::Leave);
            }),
            Wait(300),
            Part("menu"),
            Now(|s| {
                menu_of(s, "File Explorer");
                recent(s);
            }),
            Wait(50),
            Shot("57-menu-mid"),
            Wait(900),
            Shot("58-menu"),
            Check("a right click brings the menu, and it has the keys", |s| s.open == Some(Panel::Menu) && out(s, "File Explorer", true) && in_sight(s)),
            Check("with recent files, windows and what can be done", |s| {
                let rows = s.bud_rows(&usual(s, "File Explorer"));
                [Row::Recent(3), Row::Window(1), Row::Act(Act::New), Row::Act(Act::Pin), Row::Act(Act::Close)].iter().all(|r| rows.contains(r))
            }),
            Wait(300),
            Check("standing open, nothing runs", |s| !s.restless()),
            Check("the arrows choose a line", |s| {
                key(s, 0x28);
                key(s, 0x28);
                s.dock.sel == Some(Row::Recent(1))
            }),
            Wait(300),
            Check("and what is chosen stays chosen when the files come later", |s| {
                s.dock.sel = Some(Row::Act(Act::New));
                s.forget_jumps();
                recent(s);
                s.dock.sel == Some(Row::Act(Act::New)) && offers(s, "File Explorer", Row::Recent(3))
            }),
            Now(|s| {
                let at = mid(s, &Id::Row(Row::Window(0)));
                s.over_hand(Ev::Move, at);
            }),
            Wait(400),
            Shot("59-menu-window"),
            Check("a window's line has its cross", |s| mid(s, &Id::CardClose(NOBODY + 1)).0 > 0.0 && s.dock.sel == Some(Row::Window(0))),
            Check("Escape closes it", |s| {
                key(s, ESCAPE);
                s.open.is_none()
            }),
            Wait(700),
            Now(|s| s.event(Ev::Leave)),
            Wait(600),
            Check("and then nothing is left", put_away),
            Now(|s| menu_of(s, "Calculator")),
            Wait(900),
            Shot("60-menu-bare"),
            Check("an app that does not run can be opened and unpinned", |s| out(s, "Calculator", true) && !offers(s, "Calculator", Row::Act(Act::Close))),
            Check("a click elsewhere closes it", |s| {
                click_at(s, (s.g.w / 4.0, s.g.h / 3.0), Button::Left);
                s.open.is_none() && !s.dock.up
            }),
            Wait(600),
            Now(|s| menu_of(s, "Calculator")),
            Wait(700),
            Check("so does a click on something else of the shell, which then does its own", |s| {
                let at = mid(s, &Id::Island);
                click_at(s, at, Button::Left);
                s.open == Some(Panel::Home) && !s.dock.up
            }),
            Wait(600),
            Now(|s| s.show(None)),
            Wait(600),
            Now(|s| menu_of(s, "Paint")),
            Wait(700),
            Check("pin to dock pins it", |s| s.poke(&Id::Row(Row::Act(Act::Pin))) && pinned_order(s, &["File Explorer", "Terminal", "Calculator", "Paint"])),
            Check("and the menu is gone", |s| s.open.is_none()),
            Wait(700),
            Now(|s| menu_of(s, "Paint")),
            Wait(700),
            Check("unpinned it stays for its window", |s| {
                s.poke(&Id::Row(Row::Act(Act::Pin))) && pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && s.tasks.iter().any(|t| t.id == usual(s, "Paint"))
            }),
            Wait(700),
            Part("drag"),
            Now(|s| {
                docked(s);
                s.near = true;
                s.settle();
            }),
            Wait(700),
            Now(|s| {
                let from = icon_at(s, "Notepad");
                let to = icon_at(s, "File Explorer");
                s.over_hand(Ev::Move, from);
                s.over_hand(|x, y| Ev::Press(Button::Left, x, y), from);
                s.over_hand(Ev::Move, ((from.0 + to.0) / 2.0, from.1 - 6.0));
                s.over_hand(Ev::Move, (to.0 - 20.0, from.1 - 6.0));
            }),
            Wait(60),
            Shot("61-drag-mid"),
            Wait(500),
            Shot("62-drag"),
            Check("an icon pulled among the pins takes its place there", |s| {
                docked_order(s, &["Notepad", "File Explorer", "Terminal", "Calculator", "Paint"]) && pinned_order(s, &["Notepad", "File Explorer", "Terminal", "Calculator"])
            }),
            Now(|s| {
                let at = s.mouse.unwrap_or_default();
                s.over_hand(|x, y| Ev::Release(Button::Left, x, y), at);
            }),
            Wait(600),
            Check("let go it stays, pinned, and nothing was started", |s| {
                s.dock.drag.is_none() && s.starting.is_none() && pinned_order(s, &["Notepad", "File Explorer", "Terminal", "Calculator"])
            }),
            Now(|s| {
                let from = icon_at(s, "Terminal");
                let to = (icon_at(s, "Paint").0 + 30.0, from.1);
                s.over_hand(Ev::Move, from);
                s.over_hand(|x, y| Ev::Press(Button::Left, x, y), from);
                s.over_hand(Ev::Move, to);
                // As when another takes the pointer: it is no longer held.
                crate::win::let_go();
                s.event(Ev::Lost);
            }),
            Check("a pull that is taken away leaves all as it was", |s| docked_order(s, &["Notepad", "File Explorer", "Terminal", "Calculator", "Paint"])),
            Now(|s| {
                s.event(Ev::Leave);
                s.near = false;
                docked(s);
            }),
            Wait(900),
            Part("calls"),
            Now(|s| s.called(NOBODY + 5)),
            Wait(900),
            Shot("63-calls"),
            Check("an app that asks for attention is marked", |s| s.dock.calling(&usual(s, "Paint")).is_some()),
            Wait(300),
            Check("and nothing runs for it", |s| !s.restless()),
            Check("its icon leads to that window, and the mark goes", |s| s.poke(&Id::Dock(usual(s, "Paint"))) && s.dock.calls.is_empty()),
            Wait(500),
            Now(|s| {
                s.event(Ev::Leave);
                s.near = false;
                s.prefs.dock = crate::prefs::Dock::Touch;
                s.settle();
            }),
            Wait(600),
            Check("a dock that is away", |s| s.dock_d.x == 0.0),
            Now(|s| s.called(NOBODY + 1)),
            Wait(600),
            Check("comes up for a call", |s| s.dock_d.x == s.dock_h()),
            Wait(4200),
            Check("and goes again by itself", |s| s.dock_d.x == 0.0 && !s.dock.calls.is_empty()),
            Now(|s| {
                s.prefs.dock = crate::prefs::Dock::Free;
                s.dock.calls.clear();
                s.settle();
            }),
            Wait(500),
            Part("deeds"),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(900),
            Check("a right click on an app in the search brings what can be done with it", |s| {
                let paint = usual(s, "Paint");
                let Some(k) = s.hits.iter().position(|h| h.what == What::App(paint.clone())) else { return false };
                let at = mid(s, &Id::Hit(k));
                click_at(s, at, Button::Right);
                s.dock.deeds.as_ref() == Some(&paint) && s.open == Some(Panel::Start)
            }),
            Wait(50),
            Shot("64-deeds-mid"),
            Wait(600),
            Shot("65-deeds"),
            Check("Escape goes back to the search", |s| {
                key(s, ESCAPE);
                s.dock.deeds.is_none() && s.open == Some(Panel::Start)
            }),
            Now(|s| {
                let at = mid(s, &Id::Hit(1));
                click_at(s, at, Button::Right);
            }),
            Wait(600),
            Check("a click elsewhere closes it and starts nothing", |s| {
                let at = mid(s, &Id::Hit(3));
                click_at(s, at, Button::Left);
                s.dock.deeds.is_none() && s.open == Some(Panel::Start) && s.starting.is_none()
            }),
            Now(|s| {
                let at = mid(s, &Id::Hit(1));
                click_at(s, at, Button::Right);
            }),
            Wait(600),
            Check("it pins there too", |s| {
                let on = s.dock.deeds.clone().is_some_and(|a| s.pinned(&a));
                let app = s.dock.deeds.clone().unwrap_or_default();
                s.poke(&Id::Deed(0)) && s.pinned(&app) != on && s.dock.deeds.is_none()
            }),
            Now(|s| s.show(None)),
            Wait(700),
            Part("light"),
            Now(|s| {
                docked(s);
                s.wear(false);
            }),
            Wait(900),
            Now(|s| rest_on(s, "File Explorer")),
            Wait(1400),
            Now(|s| {
                let at = mid(s, &Id::Card(NOBODY + 1));
                s.over_hand(Ev::Move, at);
            }),
            Wait(400),
            Shot("66-light-previews"),
            Now(|s| {
                menu_of(s, "File Explorer");
                recent(s);
            }),
            Wait(900),
            Now(|s| key(s, 0x26)),
            Wait(400),
            Shot("67-light-menu"),
            Now(|s| {
                s.show(None);
                s.called(NOBODY + 5);
            }),
            Wait(900),
            Shot("68-light-calls"),
            Now(|s| {
                s.dock.calls.clear();
                s.show(Some(Panel::Start));
            }),
            Wait(900),
            Now(|s| {
                let at = mid(s, &Id::Hit(0));
                click_at(s, at, Button::Right);
            }),
            Wait(600),
            Shot("69-light-deeds"),
            Now(|s| s.show(None)),
            Wait(700),
            // As on a screen of 1280 by 720. The picture has it in its corner.
            Now(|s| {
                s.wear(true);
                (s.g.w, s.g.h) = (1280.0, 720.0);
                docked(s);
                (1..=6).for_each(|n| opened(s, 20 + n, "File Explorer", &format!("Folder number {n}")));
                s.relay();
                s.settle();
            }),
            Wait(900),
            Now(|s| {
                menu_of(s, "File Explorer");
                recent(s);
            }),
            Wait(900),
            Shot("70-small-menu"),
            Check("on a small screen the menu still fits", |s| out(s, "File Explorer", true) && in_sight(s) && offers(s, "File Explorer", Row::Act(Act::Close))),
            Now(|s| {
                s.show(None);
                s.event(Ev::Leave);
            }),
            Wait(700),
            Now(|s| rest_on(s, "File Explorer")),
            Wait(1400),
            Shot("71-small-previews"),
            Check("and so do the pictures", |s| out(s, "File Explorer", false) && in_sight(s)),
            Now(|s| {
                s.event(Ev::Leave);
                (s.g.w, s.g.h) = (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale);
                s.settle();
            }),
            Wait(900),
            Round("home"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.staged = true;
                s.wins.clear();
                s.tasks.clear();
                s.slots.clear();
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
                s.ending.hibernate = Some(true);
                s.wear(true);
            }),
            Dress("dusk"),
            Music(true),
            Wait(1500),
            Part("home pages"),
            // The list in its file, in a home of its own: the list of whoever sits here is not touched.
            Now(|s| {
                s.planner.kept = std::env::var_os("SUAVE_HOME").is_some();
                s.planner.loaded = !s.planner.kept;
                file(s, "- [ ] by hand\n- [x] done\n");
                s.add_task("early");
            }),
            Until(|s| s.planner.loaded),
            Wait(100),
            Check("what was added before the file was read goes after what is in it", |s| !s.planner.kept || listed(s) == ["by hand", "early", "x done"]),
            Wait(900),
            Check("and is written down", |s| !s.planner.kept || on_disk() == "- [ ] by hand\n- [ ] early\n- [x] done\n"),
            Now(|s| {
                file(s, "- [ ] by hand, later\n");
                s.show(Some(Panel::Home));
            }),
            Wait(800),
            Check("what was changed in the file since then is seen", |s| !s.planner.kept || listed(s) == ["by hand, later"]),
            Now(|s| {
                s.show(None);
                file(s, "- [ ] by hand again\n");
                s.add_task("from the search");
            }),
            Wait(2600),
            Check("and stays when something is added", |s| !s.planner.kept || on_disk() == "- [ ] by hand again\n- [ ] from the search\n"),
            Now(|s| {
                s.planner.kept = false;
                s.planner.list = List::default();
                s.planner.reflow();
                s.whole.now = None;
                s.settle();
            }),
            Wait(600),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(800),
            Shot("60-month"),
            Check("the rail leads to the list", |s| s.poke(&Id::Rail(1)) && s.planner.page == 1),
            Wait(70),
            Shot("61-turning"),
            Wait(700),
            Shot("62-list-empty"),
            Check("an empty list has nothing to clear", |s| !s.spots.iter().any(|p| p.0 == Id::ClearDone)),
            Now(|s| write(s, "Buy milk")),
            Wait(300),
            Shot("63-list-typing"),
            Check("Enter adds it", |s| {
                key(s, ENTER);
                listed(s) == ["Buy milk"] && s.planner.field.is_empty()
            }),
            Check("Escape first empties the field", |s| {
                write(s, "x");
                key(s, ESCAPE);
                s.open == Some(Panel::Home) && s.planner.field.is_empty()
            }),
            Now(|s| {
                for t in ["Call Ana about Sunday", "Water the plants", "A line so long that it cannot fit beside its circle and ends in dots"] {
                    write(s, t);
                    key(s, ENTER);
                }
            }),
            Wait(600),
            Shot("64-list"),
            Check("a click ticks it", |s| {
                let first = line(s, 0);
                s.poke(&first) && s.planner.list.tasks.iter().any(|t| t.done)
            }),
            Wait(90),
            Shot("65-ticking"),
            Wait(700),
            Shot("66-ticked"),
            Check("the ticked one went to the end", |s| listed(s).last().is_some_and(|l| l == "x Buy milk")),
            Check("and the light stayed with the pointer", |s| s.hot == Some(line(s, 0))),
            Now(|s| {
                let from = middle(s, &line(s, 0));
                hand(s, |x, y| Ev::Press(Button::Left, x, y), from);
                hand(s, Ev::Move, (from.0, from.1 + 20.0));
                hand(s, Ev::Move, (from.0, from.1 + 62.0));
            }),
            Wait(100),
            Shot("67-pulling"),
            Now(|s| {
                let at = s.mouse.unwrap_or_default();
                hand(s, |x, y| Ev::Release(Button::Left, x, y), at);
            }),
            Wait(600),
            Shot("68-pulled"),
            Check("a pulled line takes its new place and is not ticked", |s| listed(s)[2] == "Call Ana about Sunday" && !s.planner.list.tasks[2].done),
            Now(|s| {
                let at = middle(s, &line(s, 1));
                hand(s, Ev::Move, at);
            }),
            Wait(300),
            Shot("69-cross"),
            Check("its cross takes it away", |s| {
                let cross = Id::TaskOff(s.planner.list.tasks[1].key);
                s.poke(&cross) && s.planner.list.tasks.len() == 3
            }),
            Wait(600),
            Shot("69-taken"),
            Check("it can be brought back to where it was", |s| {
                let was: Vec<String> = s.planner.removed.iter().map(|t| t.1.text.clone()).collect();
                s.poke(&Id::BringTask) && s.planner.list.tasks.len() == 4 && s.planner.list.tasks[1].text == was[0]
            }),
            Wait(600),
            Now(|s| rest_over(s, Id::Task(s.planner.list.tasks[1].key))),
            Wait(300),
            Shot("69-brought-back"),
            Check("and taken away again", |s| {
                let cross = Id::TaskOff(s.planner.list.tasks[1].key);
                s.poke(&cross) && s.planner.list.tasks.len() == 3
            }),
            Now(|s| {
                s.event(Ev::Leave);
                for n in 1..15 {
                    write(s, &format!("Thing number {n}"));
                    key(s, ENTER);
                }
            }),
            Wait(700),
            Shot("70-list-long"),
            Check("what was added is in sight", |s| s.planner.scroll.x > 0.0),
            Now(|s| {
                let at = middle(s, &Id::NewTask);
                let at = (at.0, at.1 - 60.0);
                s.event(Ev::Wheel(2400, (at.0 * s.monitor.scale) as i32, (at.1 * s.monitor.scale) as i32));
            }),
            Wait(600),
            Check("the wheel turns it back", |s| s.planner.scroll.x == 0.0),
            Now(|s| {
                let from = middle(s, &line(s, 0));
                hand(s, |x, y| Ev::Press(Button::Left, x, y), from);
                hand(s, Ev::Move, (from.0, from.1 + 30.0));
                hand(s, Ev::Move, (from.0, s.planner.top + crate::planner::VIEW + 12.0));
            }),
            Wait(500),
            Shot("98-pulled-past"),
            Check("a hand past the edge takes the list along, line by line", |s| s.planner.scroll.x > 60.0 && s.planner.scroll.x < s.planner.most_scroll()),
            Wait(1200),
            Check("up to its end", |s| s.planner.scroll.x == s.planner.most_scroll() && listed(s)[15] == "Water the plants"),
            Now(|s| {
                let at = s.mouse.unwrap_or_default();
                hand(s, |x, y| Ev::Release(Button::Left, x, y), at);
                s.planner.scroll.go(0.0);
            }),
            Wait(600),
            Now(|s| {
                let at = middle(s, &line(s, 2));
                s.event(Ev::Wheel(-240, (at.0 * s.monitor.scale) as i32, (at.1 * s.monitor.scale) as i32));
            }),
            Wait(600),
            Shot("71-list-scrolled"),
            Check("the ticked ones can be cleared", |s| s.poke(&Id::ClearDone) && !s.planner.list.tasks.iter().any(|t| t.done)),
            Now(|s| {
                while s.add_task("One more") {}
                write(s, "One too many");
                key(s, ENTER);
            }),
            Wait(700),
            Shot("98-list-full"),
            Check("what finds no room stays in the field", |s| s.planner.field.text == "One too many" && s.planner.list.full()),
            Now(|s| {
                key(s, ESCAPE);
                s.planner.unread = true;
            }),
            Wait(100),
            Shot("98-list-unread"),
            Now(|s| {
                s.planner.unread = false;
                s.planner.list.tasks.truncate(16);
                s.planner.reflow();
                s.planner.scroll.go(0.0);
            }),
            Check("Tab goes on to the timer", |s| {
                key(s, TAB);
                s.planner.page == 2
            }),
            Wait(700),
            Shot("72-timer"),
            Check("a length is one click", |s| s.poke(&Id::Length(300)) && s.planner.set == 300),
            Check("or typed", |s| {
                write(s, "15");
                s.planner.set == 900
            }),
            Check("and a step more or less", |s| s.poke(&Id::Plus) && s.planner.set == 960 && s.poke(&Id::Minus) && s.planner.set == 900),
            Wait(400),
            Shot("73-timer-set"),
            Check("start", |s| s.poke(&Id::Primary) && s.planner.timer.is_some_and(|t| t.running())),
            Wait(2400),
            Shot("74-timer-running"),
            Check("it counts down", |s| s.planner.drawn.1.starts_with("14:5")),
            Check("a minute more", |s| s.poke(&Id::Longer(60)) && s.planner.timer.is_some_and(|t| t.total.as_secs() == 960)),
            Check("pause", |s| s.poke(&Id::Primary) && s.planner.timer.is_some_and(|t| !t.running())),
            Wait(400),
            Shot("75-timer-paused"),
            Check("go on", |s| s.poke(&Id::Primary) && s.planner.timer.is_some_and(|t| t.running())),
            Now(|s| {
                s.show(None);
            }),
            Music(false),
            Wait(900),
            Shot("76-pill-timer"),
            Check("the pill shows it", |s| s.tick_now(Instant::now()).is_some() && s.spots.iter().any(|p| p.0 == Id::Tick)),
            // Saving the picture asked for one more.
            Wait(2000),
            Check("at rest but for the seconds", |s| !s.busy()),
            Part("counting"),
            Wait(10000),
            Part("home pages"),
            Shot("77-pill-later"),
            Check("a click on it leads to the timer", |s| s.poke(&Id::Tick) && s.open == Some(Panel::Home) && s.planner.page == 2 && !s.planner.stop),
            Wait(700),
            Check("the cross stops it", |s| s.poke(&Id::Zero) && s.planner.timer.is_none()),
            Now(|s| {
                s.show(None);
            }),
            Wait(600),
            Part("time is up"),
            Now(|s| s.start_timer(2)),
            Wait(2600),
            Shot("78-time-up"),
            Check("the end says so, once so far", |s| s.planner.rung == 1 && s.whole.now.as_ref().is_some_and(|n| n.0.title == "Time is up")),
            Wait(17500),
            Check("and at most thrice", |s| s.planner.rung == 3 && s.whole.now.is_some()),
            Check("a click on it opens the timer", |s| s.poke(&Id::News) && s.open == Some(Panel::Home) && s.planner.page == 2),
            Wait(800),
            Shot("79-timer-done"),
            Check("seen, it is quiet", |s| s.whole.now.is_none() && s.poke(&Id::Primary) && s.planner.timer.is_none()),
            Check("the stopwatch", |s| s.poke(&Id::Counting(true)) && s.poke(&Id::Primary) && s.planner.watch.running()),
            Wait(1300),
            Check("a lap", |s| s.poke(&Id::Lap) && s.planner.watch.laps.len() == 1),
            Wait(900),
            Shot("80-stopwatch"),
            Check("stop and back to nothing", |s| s.poke(&Id::Primary) && !s.planner.watch.running() && s.poke(&Id::Zero) && !s.planner.watch.used()),
            Check("back to the month", |s| s.poke(&Id::Rail(0)) && s.planner.page == 0),
            Now(|s| s.show(None)),
            Wait(600),
            Part("asked in the search"),
            Now(|s| {
                s.show(Some(Panel::Start));
                ask(s, "timer 10");
            }),
            Wait(700),
            Shot("81-search-timer"),
            Check("the search offers a timer first", |s| s.hits.first().is_some_and(|h| h.what == What::Timer(600))),
            Check("Enter starts it", |s| {
                key(s, ENTER);
                s.open.is_none() && s.planner.timer.is_some_and(|t| t.total.as_secs() == 600)
            }),
            // Or the panel would never have moved, and the picture could be an old one.
            Wait(600),
            Now(|s| s.planner.timer = None),
            Wait(50),
            Shot("98-pill-leaving"),
            Wait(600),
            Check("the pill has closed behind the timer", |s| s.planner.faded.is_none() && !s.busy()),
            Now(|s| {
                s.show(Some(Panel::Start));
                ask(s, "todo buy bread");
            }),
            Wait(700),
            Shot("82-search-todo"),
            Check("and adds to the list", |s| {
                key(s, ENTER);
                listed(s).contains(&"buy bread".to_string()) && s.open.is_none()
            }),
            Wait(900),
            Shot("83-added"),
            Wait(3000),
            Part("session"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Shot("84-quick"),
            Check("the power button opens the session screen", |s| s.poke(&Id::Power) && s.open == Some(Panel::Session)),
            Wait(70),
            Shot("85-session-mid"),
            Wait(900),
            Shot("86-session"),
            Check("it opens on Lock, and takes clicks only where it is", |s| {
                s.ending.sel == 0 && s.takes(s.g.w / 2.0, s.bar() + 60.0) && !s.takes(s.g.w / 2.0, s.bar() + s.session_h() + 40.0)
            }),
            Check("arrows choose", |s| {
                (0..3).for_each(|_| key(s, RIGHT));
                s.ending.sel == 3 && s.choices()[3] == Id::Hibernate
            }),
            Check("Enter asks first", |s| {
                key(s, ENTER);
                s.armed.as_ref().is_some_and(|a| a.0 == Id::Hibernate)
            }),
            Wait(300),
            Shot("87-session-asked"),
            Check("another one takes the question back", |s| {
                key(s, RIGHT);
                s.armed.is_none()
            }),
            Check("a second Enter too soon is no answer", |s| {
                key(s, ENTER);
                key(s, ENTER);
                s.armed.is_some()
            }),
            Wait(800),
            Check("a later one is, and a tour ends nothing", |s| {
                key(s, ENTER);
                s.armed.is_none() && s.open == Some(Panel::Session) && !s.quit
            }),
            Check("Escape closes it", |s| {
                key(s, ESCAPE);
                s.open.is_none()
            }),
            Wait(600),
            Now(|s| {
                windows(&[("Notepad", "*Shopping - Notepad"), ("Paint", "● A map.png - Paint"), ("Settings", "Settings")], s);
                s.show(Some(Panel::Session));
            }),
            Wait(900),
            Shot("88-session-unsaved"),
            Check("it says who may lose something", |s| s.ending.warning.as_deref() == Some("Notepad and Paint may have unsaved work")),
            Now(|s| {
                s.show(None);
                s.wins.clear();
            }),
            Wait(600),
            Part("colour"),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(900),
            Check("the picker takes the panel away", |s| s.poke(&Id::Pick) && s.open.is_none() && s.picking),
            Wait(600),
            Loupe("89-loupe", (0.62, 0.55)),
            Now(|s| s.message(Msg::Picked(Some(([58, 123, 213], true))))),
            Wait(700),
            Shot("90-picked"),
            Check("what was copied is said", |s| s.whole.now.as_ref().is_some_and(|n| n.0.title == "#3A7BD5 copied")),
            Wait(4200),
            Part("light"),
            Now(|s| {
                s.planner.page = 1;
                s.planner.list = List::default();
                for t in ["Buy milk", "Call Ana about Sunday", "Water the plants", "Book the boat"] {
                    s.add_task(t);
                }
                let key = s.planner.list.tasks[1].key;
                s.planner.list.toggle(key);
                s.planner.reflow();
                s.wear(false);
            }),
            Dress("tide"),
            Wait(900),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Shot("91-light-list"),
            Now(|s| key(s, TAB)),
            Wait(600),
            Check("a timer in the light", |s| s.poke(&Id::Primary) && s.planner.timer.is_some()),
            Wait(1700),
            Shot("92-light-timer"),
            Now(|s| s.show(None)),
            Wait(900),
            Shot("93-light-pill"),
            Now(|s| {
                windows(&[("Notepad", "*Shopping - Notepad")], s);
                s.show(Some(Panel::Session));
            }),
            Wait(900),
            Shot("94-light-session"),
            Now(|s| {
                s.show(None);
                s.wins.clear();
            }),
            Wait(600),
            Loupe("95-light-loupe", (0.985, 0.97)),
            // As on a screen of 1280 by 720, which 1920 by 1080 is at 150 %. The picture has it in its corner.
            Now(|s| {
                (s.g.w, s.g.h) = (1280.0, 720.0);
                s.wear(true);
                s.planner.page = 0;
                s.settle();
            }),
            Wait(900),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Shot("96-small-home"),
            Now(|s| s.show(Some(Panel::Session))),
            Wait(900),
            Shot("97-small-session"),
            Check("both fit a small screen", |s| s.session_w() < s.g.w - 40.0 && crate::shell::HOME_W < s.g.w - 40.0),
            Now(|s| {
                s.show(None);
                (s.g.w, s.g.h) = (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale);
                s.planner.timer = None;
                s.wear(true);
                s.settle();
            }),
            Wait(1500),
            Check("and then everything is at rest", |s| !s.restless()),
            Round("calendar"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                as_made(s);
                s.staged = true;
                s.wins.clear();
                s.tasks.clear();
                s.slots.clear();
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
                s.wear(true);
                diary(s);
                s.diary_look(true);
            }),
            Dress("dusk"),
            Wait(1200),
            Part("calendar"),
            Check("the file and the calendar beside it were read", |s| {
                !s.diary.kept || s.diary.book.len() == 6 && s.diary.feeds.len() == 1 && s.diary.feeds[0].name == "Team" && s.diary.feeds[0].failed.is_none()
            }),
            Check("and the next thing to be woken for is one time", |s| !s.diary.kept || s.diary.next_due.is_some_and(|d| d > s.now)),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Shot("cal-01-resting"),
            Check("with no day chosen nothing has taken the song's place", |s| s.diary.chosen.is_none() && s.diary.side.x == 0.0 && !s.spots.iter().any(|p| p.0 == Id::EventField)),
            Check("there are dots under today", |s| {
                let today = s.today();
                let first = today.first_of(0).week_from(s.first_day());
                let dots = s.day_dots(first);
                !s.diary.kept || dots[(today.number() - first.number()) as usize][0] > 0
            }),
            Check("a day lights up under the pointer", |s| {
                let id = Id::Day(day(s, 2).number());
                pointed_at(s, id.clone()) && s.hot == Some(id)
            }),
            Wait(300),
            Shot("cal-02-pointed"),
            Check("a click chooses it", |s| {
                let today = s.today();
                s.poke(&Id::Day(today.number())) && s.diary.chosen == Some(today)
            }),
            Wait(90),
            Shot("cal-03-choosing-mid"),
            Wait(700),
            Shot("cal-04-chosen"),
            Check("and the day says what it holds", |s| {
                let today = s.today();
                let lines = s.lines(today);
                !s.diary.kept || lines.len() >= 4 && lines.iter().any(|l| matches!(l, Line::Task { text, .. } if text.starts_with("pay rent")))
            }),
            Check("arrows go from day to day and week to week", |s| {
                key(s, RIGHT);
                let one = s.diary.chosen == Some(day(s, 1));
                key(s, DOWN);
                let two = s.diary.chosen == Some(day(s, 8));
                key(s, UP);
                key(s, LEFT);
                one && two && s.diary.chosen == Some(s.today())
            }),
            Check("Page Down goes a month on, Home back to today", |s| {
                key(s, NEXT_PAGE);
                let on = s.month == 1 && s.diary.chosen.is_some_and(|d| d.m != s.today().m);
                key(s, HOME_KEY);
                on && s.month == 0 && s.diary.chosen == Some(s.today())
            }),
            Check("a day without anything", |s| {
                let d = day(s, 20);
                s.choose_day(d);
                true
            }),
            Wait(800),
            Shot("cal-05-empty"),
            Now(|s| write(s, "dentist 15:00 with Dr. Lee")),
            Wait(400),
            Shot("cal-06-typing"),
            Check("what was understood is said as it is typed", |s| {
                let words = s.understood_words();
                let at = crate::base::date::clock(15 * 3600, s.clock24);
                words.contains(&at) && s.understood().title == "dentist with Dr. Lee" && s.understood().time == Some((900, None))
            }),
            Check("Enter adds it", |s| {
                key(s, ENTER);
                s.diary.field.is_empty() && titles(s).contains(&"dentist with Dr. Lee".to_string())
            }),
            Wait(900),
            Shot("cal-07-added"),
            Check("and it is written down, with the rest as it was", |s| {
                let line = format!("{} 15:00 dentist with Dr. Lee\n", iso(day(s, 20)));
                !s.diary.kept || agenda_on_disk().contains(&line) && agenda_on_disk().starts_with("# the tour's own\n")
            }),
            Check("a click on it puts it back into the field", |s| {
                let id = row_of(s, "dentist with Dr. Lee");
                s.poke(&id) && s.diary.editing.is_some() && s.diary.field.text == "dentist with Dr. Lee 15:00"
            }),
            Now(|s| write(s, " remind 30m")),
            Wait(400),
            Shot("cal-08-editing"),
            Check("and Enter changes it", |s| {
                key(s, ENTER);
                s.diary.book.entries().any(|e| e.title == "dentist with Dr. Lee" && e.remind == crate::base::agenda::Remind::Before(30))
                    && s.diary.book.len() == if s.diary.kept { 7 } else { 1 }
            }),
            Wait(400),
            Check("its cross shows under the pointer", |s| {
                let id = row_of(s, "dentist with Dr. Lee");
                pointed_at(s, id)
            }),
            Wait(400),
            Shot("cal-09-cross"),
            Check("and takes it away", |s| {
                let id = off(row_of(s, "dentist with Dr. Lee"));
                s.poke(&id) && !titles(s).contains(&"dentist with Dr. Lee".to_string())
            }),
            Wait(500),
            Shot("cal-10-bring-back"),
            Check("Bring back brings it back", |s| s.poke(&Id::BringBack) && titles(s).contains(&"dentist with Dr. Lee".to_string())),
            Wait(300),
            Now(|s| {
                let d = day(s, 1);
                s.choose_day(d);
            }),
            Wait(700),
            Check("one that comes again is under the pointer", |s| {
                let row = row_of(s, "birthday Ana");
                pointed_at(s, row)
            }),
            Wait(400),
            Check("and asks how much of it is to go", |s| {
                let key = own(s, "birthday Ana");
                s.poke(&off(row_of(s, "birthday Ana"))) && s.diary.asked.is_some_and(|a| a.0 == key)
            }),
            Wait(400),
            Shot("cal-11-asked"),
            Check("this day only", |s| {
                let key = own(s, "birthday Ana");
                let tomorrow = day(s, 1);
                s.poke(&Id::ThisDay(key, tomorrow.number())) && s.diary.book.get(key).is_some_and(|e| e.not == [tomorrow])
            }),
            Wait(400),
            Check("and back", |s| s.poke(&Id::BringBack) && s.diary.book.entries().any(|e| e.title == "birthday Ana" && e.not.is_empty())),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
            }),
            Wait(500),
            Now(|s| {
                s.event(Ev::Leave);
                let from = mid(s, &row_of(s, "lunch with Ana"));
                press_at(s, from);
                s.over_hand(Ev::Move, (from.0 + 30.0, from.1 + 4.0));
                let to = mid(s, &Id::Day(day(s, 2).number()));
                s.over_hand(Ev::Move, to);
            }),
            Wait(300),
            Shot("cal-12-dragging"),
            Check("an event pulled to another day goes there", |s| {
                let to = mid(s, &Id::Day(day(s, 2).number()));
                release_at(s, to);
                let moved = s.diary.book.entries().any(|e| e.title == "lunch with Ana" && e.date == day(s, 2));
                !s.diary.kept || moved && s.diary.chosen == Some(day(s, 2)) && s.diary.undo.as_ref().is_some_and(|u| u.1 == "Undo")
            }),
            Wait(600),
            Check("and Undo takes it back", |s| !s.diary.kept || s.poke(&Id::BringBack) && s.diary.book.entries().any(|e| e.title == "lunch with Ana" && e.date == s.today())),
            Now(|s| {
                key(s, ESCAPE);
                s.event(Ev::Leave);
            }),
            Wait(500),
            Check("Escape lets the day go", |s| s.diary.chosen.is_none() && s.open == Some(Panel::Home)),
            Now(|s| {
                let (a, b) = (mid(s, &Id::Day(day(s, 1).number())), mid(s, &Id::Day(far(s).number())));
                press_at(s, a);
                s.over_hand(Ev::Move, (a.0 + 20.0, a.1));
                s.over_hand(Ev::Move, b);
                release_at(s, b);
            }),
            Wait(800),
            Shot("cal-13-span"),
            Check("a pull across days marks them and counts them", |s| s.diary.span() == Some((day(s, 1), far(s)))),
            Check("and an event can be made for them", |s| {
                let last = far(s);
                let done = s.poke(&Id::SpanAdd);
                write(s, "trip");
                key(s, ENTER);
                done && s.diary.book.entries().any(|e| e.title == "trip" && e.date == day(s, 1) && e.last == last)
            }),
            Wait(600),
            Shot("cal-13b-span-added"),
            Check("Shift marks from the chosen day with the arrows too", |s| {
                s.unchoose();
                let today = s.today();
                s.choose_day(today);
                s.diary.other = Some(day(s, 3));
                s.diary.span() == Some((today, day(s, 3)))
            }),
            Now(|s| {
                s.unchoose();
                s.poke(&Id::MonthName);
            }),
            Wait(90),
            Shot("cal-14-zoom-mid"),
            Wait(700),
            Shot("cal-15-months"),
            Check("the name of the month leads out to the months", |s| {
                s.diary.level == 1 && s.spots.iter().any(|p| p.0 == Id::Cell(11)) && !s.spots.iter().any(|p| matches!(p.0, Id::Day(_)))
            }),
            Check("arrows move among them", |s| {
                let was = s.month;
                key(s, RIGHT);
                let one = s.month == was + 1;
                key(s, LEFT);
                one && s.month == was
            }),
            Check("and once more to the years", |s| s.poke(&Id::MonthName) && s.diary.level == 2),
            Wait(700),
            Shot("cal-16-years"),
            Check("a year leads back to its months", |s| {
                let year = s.today().y;
                let k = (year + 1).rem_euclid(12) as usize;
                s.poke(&Id::Cell(k)) && s.diary.level == 1 && s.shown_month().y == year - year.rem_euclid(12) + k as i32
            }),
            Wait(600),
            Check("and a month to its days", |s| s.poke(&Id::Cell(2)) && s.diary.level == 0 && s.shown_month().m == 3),
            Wait(700),
            Shot("cal-17-other-month"),
            Check("Today shows only then, and leads back", |s| s.poke(&Id::ToToday) && s.month == 0),
            Wait(700),
            Check("and is gone", |s| !s.spots.iter().any(|p| p.0 == Id::ToToday)),
            Check("the wheel turns the months", |s| {
                let at = mid(s, &Id::Day(s.today().number()));
                let k = s.monitor.scale;
                s.event(Ev::Wheel(-120, (at.0 * k) as i32, (at.1 * k) as i32));
                s.month == 1
            }),
            Wait(700),
            Check("and Today leads back again", |s| s.poke(&Id::ToToday) && s.month == 0),
            Now(|s| {
                let was = s.prefs.clone();
                (s.prefs.first_day, s.prefs.week_numbers, s.prefs.weekend) = (crate::prefs::FirstDay::Saturday, true, true);
                s.apply(&was);
            }),
            Wait(900),
            Shot("cal-18-weeks-saturday"),
            Check("a week that begins on Saturday", |s| {
                let today = s.today();
                let first = today.first_of(0).week_from(s.first_day());
                s.first_day() == 5 && first.weekday() == 5 && s.spots.iter().any(|p| p.0 == Id::Day(first.number()))
            }),
            Now(|s| {
                let was = s.prefs.clone();
                (s.prefs.first_day, s.prefs.weekend, s.prefs.month_size) = (crate::prefs::FirstDay::Monday, false, crate::prefs::MonthSize::Large);
                s.apply(&was);
            }),
            Wait(900),
            Shot("cal-19-large"),
            Check("large is larger, and fits", |s| s.home_size().0 > HOME_W && s.home_size().0 < s.g.w - 40.0 && s.takes(s.g.w / 2.0, s.bar() + s.home_size().1 - 6.0)),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
            }),
            Wait(800),
            Shot("cal-20-large-chosen"),
            Now(|s| {
                key(s, TAB);
            }),
            Wait(600),
            Shot("cal-21-large-list"),
            Check("beside the list the song has its place again", |s| s.planner.page == 1 && s.diary.side.x == 0.0 && !s.spots.iter().any(|p| p.0 == Id::EventField)),
            Now(|s| key(s, TAB)),
            Wait(600),
            Shot("cal-22-large-timer"),
            Now(|s| {
                key(s, TAB);
                let was = s.prefs.clone();
                s.prefs.month_size = crate::prefs::MonthSize::Compact;
                (s.prefs.week_numbers, s.prefs.zone, s.prefs.zone_name) = (false, "Tokyo Standard Time".into(), "Tokyo".into());
                s.apply(&was);
                s.unchoose();
            }),
            Wait(900),
            Shot("cal-23-zone"),
            Check("the clock of another zone stands under ours", |s| s.there().is_some_and(|t| t.0 == "Tokyo") && s.zone_room() > 0.0),
            Music(true),
            Wait(900),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
            }),
            Wait(900),
            Shot("cal-24-music-chosen"),
            Check("with music the song is made small, and nothing moves unseen", |s| {
                !s.waving() && !s.song_alone() && [Id::Previous, Id::Play, Id::Next].iter().all(|id| s.spots.iter().any(|p| p.0 == *id)) && !s.spots.iter().any(|p| p.0 == Id::Seek)
            }),
            Check("Escape gives the song its place back", |s| {
                key(s, ESCAPE);
                s.diary.chosen.is_none()
            }),
            Wait(900),
            Shot("cal-25-music-again"),
            Check("and it waves again", |s| s.waving() && s.spots.iter().any(|p| p.0 == Id::Seek)),
            Music(false),
            Now(|s| {
                let was = s.prefs.clone();
                s.prefs.zone.clear();
                s.apply(&was);
                s.show(None);
            }),
            Wait(600),
            Part("search"),
            Now(|s| {
                s.show(Some(Panel::Start));
                ask(s, "dentist tomorrow 15:00");
            }),
            Wait(500),
            Check("without a first word nothing is guessed", |s| !s.hits.iter().any(|h| matches!(h.what, What::Event(_)))),
            Now(|s| ask(s, "event dentist tomorrow 15:00")),
            Wait(600),
            Shot("cal-26-search"),
            Check("with one it is offered first", |s| s.hits.first().is_some_and(|h| matches!(h.what, What::Event(_)))),
            Check("and added", |s| {
                key(s, ENTER);
                s.open.is_none() && s.diary.book.entries().any(|e| e.title == "dentist" && e.date == day(s, 1) && e.time == Some((900, None)))
            }),
            Wait(900),
            Shot("cal-27-added-from-search"),
            Wait(4000),
            Part("reminder"),
            Now(|s| {
                let mut e = crate::base::agenda::Entry::new("stretch your legs", s.today());
                e.time = Some((minute(s), None));
                e.remind = crate::base::agenda::Remind::Before(0);
                s.diary.book.add(e);
                s.diary.told = s.now - 120;
                s.diary.next_due = Some(s.now);
            }),
            Wait(1500),
            Shot("cal-28-reminder"),
            Check("a reminder hangs from the bar", |s| s.whole.now.as_ref().is_some_and(|n| n.0.title == "stretch your legs" && n.0.source.starts_with(crate::agenda::REMIND))),
            // It hangs over all desktops as well, and there it is the same button.
            Now(|s| many(s, 2)),
            Wait(800),
            Now(|s| {
                let at = mid(s, &Id::Later);
                click_at(s, at, Button::Left);
            }),
            Check("Later puts it off ten minutes, and all desktops stay", |s| {
                s.over_up() && s.whole.now.is_none() && s.diary.later.len() == 1 && s.diary.later[0].0 == s.now + 600
            }),
            Now(|s| s.over_drop()),
            Wait(400),
            Now(|s| {
                s.diary.later.clear();
                let y = s.today().plus(-1);
                for (title, at) in [("water the plants", 600), ("call Ana", 660)] {
                    let mut e = crate::base::agenda::Entry::new(title, y);
                    e.time = Some((at, None));
                    s.diary.book.add(e);
                }
                s.diary.told = s.now - 2 * 86_400;
                s.diary.next_due = Some(s.now);
            }),
            Wait(1500),
            Shot("cal-29-missed"),
            Check("what was missed is told once, together", |s| {
                s.whole.now.as_ref().is_some_and(|n| n.0.title.ends_with("reminders while you were away") && n.0.body.contains("water the plants")) && s.now - s.diary.told < 4
            }),
            Check("a click on it opens the calendar", |s| s.poke(&Id::News) && s.open == Some(Panel::Home) && s.diary.chosen == Some(s.today().plus(-1))),
            Wait(600),
            Now(|s| s.show(None)),
            Wait(600),
            Now(|s| {
                for title in ["team call", "dentist"] {
                    let mut e = crate::base::agenda::Entry::new(title, s.today());
                    (e.time, e.remind) = (Some((minute(s), None)), crate::base::agenda::Remind::Before(0));
                    s.diary.book.add(e);
                }
                s.diary.told = s.now - 120;
                s.remind_now(false);
            }),
            Wait(900),
            Shot("cal-29b-two-at-once"),
            // The one that was put off above may have come due along with them.
            Check("two at one moment are told together, on time", |s| s.whole.now.as_ref().is_some_and(|n| n.0.title.ends_with(" reminders") && n.0.body.contains("team call"))),
            Check("and Later puts them all off", |s| {
                let both = s.poke(&Id::Later) && s.diary.later.len() >= 2 && s.diary.later.iter().all(|l| l.0 == s.now + 600);
                s.diary.later.clear();
                both
            }),
            Wait(600),
            Check("under do not disturb it only waits in the list", |s| {
                let mut e = crate::base::agenda::Entry::new("quiet one", s.today());
                (e.time, e.remind) = (Some((minute(s), None)), crate::base::agenda::Remind::Before(0));
                s.diary.book.add(e);
                s.diary.told = s.now - 120;
                s.remind_now(true);
                s.whole.now.is_none() && s.whole.news.first().is_some_and(|n| n.title == "quiet one")
            }),
            Now(|s| {
                s.clear_news();
                // Or what has just begun would be said before what is coming.
                // And whatever of the made-up day lies ahead at this hour.
                let today = s.today();
                let gone: Vec<u32> = s.diary.own(today, today.plus(1)).iter().filter(|h| h.time.is_some()).map(|h| h.key).collect();
                gone.into_iter().for_each(|k| _ = s.diary.book.remove(k));
                let was = s.prefs.clone();
                s.prefs.next_event = true;
                let mut e = crate::base::agenda::Entry::new("Dentist", crate::base::date::Date::of(s.now + 1200));
                e.time = Some((((s.now + 1200).rem_euclid(86_400) / 60) as u16, None));
                s.diary.book.add(e);
                s.apply(&was);
            }),
            Wait(1200),
            Shot("cal-30-next-in-bar"),
            Check("the pill says what begins soon", |s| s.diary.near.as_ref().is_some_and(|n| n.0.starts_with("Dentist in ")) && s.spots.iter().any(|p| p.0 == Id::NearEvent)),
            Check("a click there opens its day", |s| s.poke(&Id::NearEvent) && s.open == Some(Panel::Home) && s.diary.chosen.is_some()),
            Wait(600),
            Now(|s| {
                s.show(None);
                let was = s.prefs.clone();
                s.prefs.next_event = false;
                s.apply(&was);
            }),
            Wait(600),
            Check("a right click on the time is for a new event", |s| {
                let at = mid(s, &Id::Island);
                click_at(s, (at.0 - 30.0, at.1), Button::Right);
                s.open == Some(Panel::Home) && s.diary.chosen == Some(s.today())
            }),
            Wait(600),
            Now(|s| s.show(None)),
            Wait(3000),
            Check("at rest nothing runs, and what others hold is let go", |s| {
                s.tidy();
                !s.busy() && !s.restless() && s.diary.feeds.iter().all(|f| f.cal.is_none() || !s.diary.kept)
            }),
            Part("unreadable"),
            Now(|s| {
                if s.diary.kept {
                    let _ = std::fs::write(crate::os::home().join("agenda.txt"), "x".repeat(300 << 10));
                }
                s.show(Some(Panel::Home));
            }),
            Wait(900),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
                write(s, "lost? 17:00");
                key(s, ENTER);
            }),
            Wait(1500),
            Shot("cal-31-unreadable"),
            Check("a file that cannot be read is not written over", |s| !s.diary.kept || s.diary.unread && agenda_on_disk().len() == 300 << 10),
            Check("and what was typed stays where it is, for it could not be kept", |s| {
                !s.diary.kept || !s.diary.field.is_empty() && !s.diary.book.entries().any(|e| e.title == "lost?")
            }),
            Now(|s| {
                if s.diary.kept {
                    let _ = std::fs::write(crate::os::home().join("agenda.txt"), format!("{} 09:00 put right by hand\n", iso(s.today())));
                }
                s.show(None);
            }),
            Wait(600),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
                write(s, "lost? 17:00");
                key(s, ENTER);
            }),
            Wait(1500),
            Check("and once it can, what is added goes after what is in it", |s| {
                !s.diary.kept || agenda_on_disk() == format!("{a} 09:00 put right by hand\n{a} 17:00 lost?\n", a = iso(s.today()))
            }),
            Part("calendar settings"),
            Now(|s| {
                let mut bad = s.diary.feeds.first().cloned();
                if let Some(f) = &mut bad {
                    f.source = crate::os::feeds::Source::Web("https://calendar.example.org/private-SECRET/basic.ics".into());
                    (f.name, f.colour, f.failed, f.cal, f.fetched) = ("Holidays".into(), 3, Some(crate::os::feeds::NOT_REACHED), None, 0);
                }
                s.diary.feeds.extend(bad);
                s.touch();
            }),
            Wait(600),
            Shot("cal-31b-failed-subscription"),
            Now(|s| {
                s.show(None);
                s.diary.kept = false;
                s.quick(Page::Calendar);
            }),
            Wait(900),
            Shot("cal-32-settings"),
            Check("the page is as deep as it says", roomy),
            Check("and inside the panel", inside_the_panel),
            Now(|s| {
                s.page_up.go(2000.0);
                s.page_up.set((s.page_h(Page::Calendar) - s.quick_h()).max(0.0));
                s.touch();
            }),
            Wait(600),
            Shot("cal-33-settings-calendars"),
            Check("an address is never shown whole", |s| s.diary.feeds.iter().all(|f| !f.source.shown().contains("SECRET") && !f.called().contains("SECRET"))),
            Check("a calendar can be hidden", |s| {
                let hidden = |s: &Shell| s.diary.feeds.first().is_some_and(|f| f.hidden);
                s.poke(&Id::FeedShow(0)) && hidden(s) && s.poke(&Id::FeedShow(0)) && !hidden(s)
            }),
            Check("its colour changed", |s| {
                let was = s.diary.feeds.first().map_or(0, |f| f.colour);
                s.poke(&Id::FeedColour(0)) && s.diary.feeds.first().is_some_and(|f| f.colour != was)
            }),
            Check("and it can be taken away", |s| {
                let many = s.diary.feeds.len();
                s.poke(&Id::FeedOff(many - 1)) && s.diary.feeds.len() == many - 1
            }),
            Wait(600),
            Check("a right click on the time offers the settings of the calendar too", |s| {
                s.show(None);
                s.clock_deed(3);
                s.open == Some(Panel::Quick) && s.page == Page::Calendar
            }),
            Wait(900),
            Check("a wrong address is said to be one", |s| {
                s.poke(&Id::FeedField);
                write(s, "http://example.org/x.ics");
                key(s, ENTER);
                s.diary.said == Some("Only https addresses") && s.diary.feeds.len() == 1
            }),
            Now(|s| {
                key(s, ESCAPE);
                s.page_up.set(((s.page_h(Page::Calendar) - s.quick_h()).max(0.0) - 120.0).max(0.0));
                s.touch();
            }),
            Wait(400),
            Check("a city is found by its letters", |s| {
                s.poke(&Id::ZoneField);
                write(s, "tok");
                true
            }),
            Wait(700),
            Shot("cal-34-zone-typed"),
            Check("Enter takes the first", |s| {
                key(s, ENTER);
                s.prefs.zone == "Tokyo Standard Time" && s.prefs.zone_name == "Tokyo"
            }),
            Wait(400),
            Check("and the cross takes it away", |s| s.poke(&Id::ZoneOff) && s.prefs.zone.is_empty()),
            Now(|s| {
                s.show(None);
                s.diary.kept = std::env::var_os("SUAVE_HOME").is_some();
                s.diary.feeds.clear();
                diary(s);
                s.diary.later.clear();
                s.clear_news();
                s.diary_look(false);
                s.wear(false);
            }),
            Part("calendar light"),
            Dress("tide"),
            Wait(900),
            Now(|s| {
                s.show(Some(Panel::Home));
            }),
            Wait(900),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
            }),
            Wait(900),
            Shot("cal-35-light"),
            Now(|s| {
                s.unchoose();
            }),
            Wait(900),
            Shot("cal-36-light-month"),
            Now(|s| {
                s.poke(&Id::MonthName);
            }),
            Wait(700),
            Shot("cal-37-light-months"),
            Now(|s| {
                s.show(None);
                s.wear(true);
                let was = s.prefs.clone();
                s.prefs.material = Material::Glass;
                s.apply(&was);
            }),
            Dress("moss"),
            Wait(900),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
            }),
            Wait(900),
            Shot("cal-38-glass"),
            // As on a screen of 1280 by 720.
            Now(|s| {
                s.show(None);
                as_made(s);
                (s.g.w, s.g.h) = (1280.0, 720.0);
                s.settle();
            }),
            Wait(900),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Now(|s| {
                let today = s.today();
                s.choose_day(today);
            }),
            Wait(900),
            Shot("cal-39-small"),
            Now(|s| {
                let was = s.prefs.clone();
                (s.prefs.month_size, s.prefs.week_numbers) = (crate::prefs::MonthSize::Large, true);
                s.apply(&was);
            }),
            Wait(900),
            Shot("cal-40-small-large"),
            Check("both sizes fit a small screen", |s| s.home_size().0 < s.g.w - 40.0 && s.bar() + s.home_size().1 < s.g.h - 80.0),
            Now(|s| {
                s.show(None);
                as_made(s);
                (s.g.w, s.g.h) = (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale);
                s.settle();
            }),
            Wait(1500),
            Check("and then everything is at rest", |s| !s.restless()),
            Round("drop"),
            Until(|s| !s.apps.apps.is_empty()),
            Now(|s| {
                s.staged = true;
                s.apps.apps.retain(|a| USUAL.contains(&a.name.as_str()));
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
                s.wear(true);
                docked(s);
            }),
            Dress("dusk"),
            Wait(1500),
            Part("drop"),
            // An app that another program drags here: the icons make way, and it lands where the gap is.
            Now(|s| {
                carried(s, &[(Kind::App, "Photos")]);
                let at = between(s, "File Explorer", "Terminal");
                over(s, at);
            }),
            Wait(60),
            Shot("200-drop-gap-mid"),
            Wait(600),
            Shot("201-drop-gap"),
            Check("what is dragged here opens a gap between two pins", |s| {
                let (a, b) = (icon_at(s, "File Explorer"), icon_at(s, "Terminal"));
                gap_at(s) == Some(1) && b.0 - a.0 > 1.8 * (s.icon() + s.dock_space()) && crate::os::drag::said() == Some(Allow::Pin)
            }),
            Wait(300),
            Until(|s| !s.busy()),
            Check("and there, nothing runs", |s| !s.restless()),
            Now(dropped),
            Wait(70),
            Shot("202-dropped-mid"),
            Wait(700),
            Shot("203-dropped"),
            Wait(300),
            Check("let go, it is pinned there", |s| pinned_order(s, &["File Explorer", "Photos", "Terminal", "Calculator"])),
            Until(|s| !s.busy()),
            Check("and nothing of the drag is left", let_go_of),
            Now(docked),
            Wait(600),
            // A document: onto the middle of an app it is opened with it, between two it is pinned.
            Now(|s| {
                carried(s, &[(Kind::File, r"C:\Nobody\Notes for Sunday.txt")]);
                let at = icon_at(s, "Notepad");
                over(s, at);
            }),
            Wait(500),
            Shot("204-open-with"),
            Check("on the middle of an app a document is opened with it", |s| onto(s, "Notepad", true) && gap_at(s).is_none() && crate::os::drag::said() == Some(Allow::Open)),
            Now(|s| {
                let at = icon_at(s, "Calculator");
                over(s, at);
            }),
            Wait(400),
            Shot("205-refused"),
            Check("one that cannot open it refuses", |s| onto(s, "Calculator", false) && crate::os::drag::said() == Some(Allow::Nothing)),
            Now(|s| {
                let at = between(s, "Terminal", "Calculator");
                over(s, at);
            }),
            Wait(400),
            Check("and between two it would be pinned", |s| gap_at(s) == Some(2) && crate::os::drag::said() == Some(Allow::Pin)),
            Now(|s| {
                let at = icon_at(s, "File Explorer");
                over(s, at);
            }),
            Wait(100),
            Check("File Explorer does not open a document", |s| onto(s, "File Explorer", false)),
            Check("over the bar nothing is taken", |s| {
                over(s, (s.g.w / 2.0, 20.0));
                crate::os::drag::said() == Some(Allow::Nothing) && gap_at(s).is_none()
            }),
            Now(|s| s.event(Ev::Out)),
            Wait(900),
            Until(|s| !s.busy()),
            Check("gone again, all is as it was", |s| pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && let_go_of(s)),
            // Resting on a running app brings its windows up.
            Now(|s| {
                carried(s, &[(Kind::Folder, FOLDER)]);
                let at = icon_at(s, "File Explorer");
                over(s, at);
            }),
            Wait(300),
            Check("a folder opens with File Explorer", |s| onto(s, "File Explorer", true)),
            Check("and passing over brings nothing out", |s| !s.dock.up),
            Wait(1000),
            Shot("206-drag-previews"),
            Check("resting on a running app brings its windows up", |s| out(s, "File Explorer", false) && in_sight(s)),
            Now(|s| {
                let at = mid(s, &Id::Card(NOBODY + 2));
                over(s, at);
            }),
            Wait(100),
            Check("up on a window nothing is taken", |s| s.hot == Some(Id::Card(NOBODY + 2)) && crate::os::drag::said() == Some(Allow::Nothing)),
            Wait(900),
            Check("and resting there brings that window up, and the previews go", |s| !s.dock.up),
            Now(|s| s.event(Ev::Out)),
            Wait(900),
            Until(|s| !s.busy()),
            Check("and then nothing is left of it", |s| let_go_of(s) && s.dock.h.x == 0.0 && s.dock.stage.is_none()),
            // From a dock that is away.
            Now(|s| {
                s.prefs.dock = crate::prefs::Dock::Touch;
                s.settle();
            }),
            Wait(600),
            Check("a dock that is away", |s| s.dock_d.x == 0.0),
            Now(|s| {
                carried(s, &[(Kind::App, "Settings")]);
                over(s, (s.g.w / 2.0, s.g.h - 2.0));
            }),
            Wait(700),
            Check("comes up for what is dragged along the lower edge", |s| s.dock_d.x == s.dock_h() && gap_at(s).is_some()),
            Now(|s| s.event(Ev::Out)),
            Wait(700),
            Until(|s| !s.busy()),
            Check("and goes with it", |s| s.dock_d.x == 0.0 && let_go_of(s)),
            Now(|s| {
                s.prefs.dock = crate::prefs::Dock::Free;
                docked(s);
            }),
            Wait(900),
            // A folder of its own in the dock.
            Now(|s| s.pin_asked(vec![FOLDER.into(), r"C:\Windows\System32\notepad.exe".into()])),
            Wait(1200),
            Shot("207-asked"),
            Check("what `--pin` left is pinned at the end", |s| s.apps.pins.len() == 5 && s.apps.pins[3] == FOLDER && s.name(FOLDER) == "Web"),
            Check("and asked again it stays where it is", |s| {
                let was = s.apps.pins.clone();
                s.pin_asked(vec![FOLDER.into()]);
                s.apps.pins == was
            }),
            Now(|s| {
                let at = mid(s, &Id::Dock(FOLDER.into()));
                click_at(s, at, Button::Right);
            }),
            Wait(900),
            Shot("208-folder-menu"),
            Check("a folder's menu offers what fits it", |s| {
                let rows = s.bud_rows(FOLDER);
                [Act::New, Act::Folder, Act::Pin].iter().all(|a| rows.contains(&Row::Act(*a))) && !rows.contains(&Row::Act(Act::Admin))
            }),
            Now(|s| key(s, ESCAPE)),
            Wait(500),
            Check("a click on it waits for no window", |s| s.poke(&Id::Dock(FOLDER.into())) && s.starting.is_none()),
            Now(|s| {
                s.event(Ev::Leave);
                s.near = false;
                docked(s);
            }),
            Wait(900),
            // Pulled well away, a pin is unpinned.
            Part("unpin"),
            Now(|s| {
                let at = icon_at(s, "Calculator");
                pull_icon(s, "Calculator", (at.0 + 30.0, at.1 - 130.0));
            }),
            Wait(70),
            Shot("209-unpin-mid"),
            Wait(600),
            Shot("210-unpin"),
            Wait(300),
            Until(|s| !s.busy()),
            Check("pulled well away, a pin would be taken out, and its place closes", |s| {
                s.dock.out == Some(usual(s, "Calculator")) && s.slots.iter().any(|x| x.id == usual(s, "Calculator") && x.there.x == 0.0) && !s.restless()
            }),
            Now(release_here),
            Wait(80),
            Shot("211-unpinned-mid"),
            Wait(900),
            Check("let go there it is unpinned and gone", |s| pinned_order(s, &["File Explorer", "Terminal"]) && !s.tasks.iter().any(|t| t.id == usual(s, "Calculator"))),
            Until(|s| !s.busy()),
            Check("and then nothing runs", |s| let_go_of(s) && s.dock.out.is_none()),
            Now(|s| {
                let at = icon_at(s, "Notepad");
                pull_icon(s, "Notepad", (at.0, at.1 - 140.0));
            }),
            Wait(500),
            Shot("212-pull-open"),
            Check("an app that is only open has no word", |s| s.pulled_away() && s.dock.out.is_none()),
            Now(release_here),
            Wait(900),
            Until(|s| !s.busy()),
            Check("and goes back where it was", |s| docked_order(s, &["File Explorer", "Terminal", "Notepad", "Paint"]) && let_go_of(s)),
            Now(|s| {
                let at = icon_at(s, "File Explorer");
                pull_icon(s, "File Explorer", (at.0, at.1 - 150.0));
            }),
            Wait(300),
            Now(release_here),
            Wait(900),
            Check("an unpinned app with windows stays for them", |s| pinned_order(s, &["Terminal"]) && s.tasks.iter().any(|t| t.id == usual(s, "File Explorer"))),
            Now(|s| {
                docked(s);
                s.near = true;
                s.settle();
            }),
            Wait(600),
            Now(|s| {
                let at = icon_at(s, "Calculator");
                pull_icon(s, "Calculator", (at.0, at.1 - 140.0));
            }),
            Wait(300),
            Now(|s| {
                crate::win::let_go();
                s.event(Ev::Lost);
            }),
            Wait(600),
            Check("a pull that is taken away unpins nothing", |s| pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && s.dock.drag.is_none() && s.dock.out.is_none()),
            Now(docked),
            Wait(600),
            Now(|s| pull_up(s, "Calculator")),
            Wait(300),
            Check("an icon is in the hand, well away", |s| s.pulled_away() && s.dock.out.is_some()),
            Now(|s| key(s, ESCAPE)),
            Now(release_here),
            Wait(900),
            Check("Escape puts a pulled icon back", |s| pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && s.dock.drag.is_none() && s.dock.out.is_none()),
            Now(docked),
            Wait(600),
            Now(|s| pull_up(s, "Calculator")),
            Wait(300),
            Check("an icon is in the hand, well away", |s| s.pulled_away() && s.dock.out.is_some()),
            Now(|s| {
                let at = s.mouse.unwrap_or_default();
                s.over_hand(|x, y| Ev::Press(Button::Right, x, y), at);
                s.over_hand(|x, y| Ev::Release(Button::Right, x, y), at);
            }),
            Now(release_here),
            Wait(900),
            Check("so does the other button", |s| pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && s.dock.drag.is_none() && s.open.is_none()),
            Now(docked),
            Wait(600),
            Now(|s| pull_up(s, "Calculator")),
            Wait(300),
            Check("an icon is in the hand, well away", |s| s.pulled_away() && s.dock.out.is_some()),
            Now(|s| s.event(Ev::Hotkey(Key::Search))),
            Wait(900),
            Now(release_here),
            Wait(900),
            Check("and the search, which would take the dock from under it", |s| pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && s.dock.drag.is_none()),
            // With the search up there is no dock, and nothing is to land where it would be.
            Now(|s| {
                if s.open != Some(Panel::Start) {
                    s.show(Some(Panel::Start));
                }
                carried(s, &[(Kind::App, "Photos")]);
                over(s, (s.g.w / 2.0, s.g.h - 2.0));
            }),
            Wait(100),
            Check("nothing is pinned unseen under the search", |s| {
                let none = gap_at(s).is_none() && crate::os::drag::said() == Some(Allow::Nothing);
                dropped(s);
                none && pinned_order(s, &["File Explorer", "Terminal", "Calculator"])
            }),
            Now(|s| {
                if s.open.is_some() {
                    s.show(None);
                }
                docked(s);
            }),
            Wait(900),
            // One that is pinned already moves where it is let go, also to the right.
            Now(|s| {
                carried(s, &[(Kind::App, "File Explorer")]);
                let at = between(s, "Terminal", "Calculator");
                over(s, at);
            }),
            Wait(500),
            Now(dropped),
            Wait(900),
            Check("a pin dragged in again moves to where it is let go", |s| pinned_order(s, &["Terminal", "File Explorer", "Calculator"])),
            Now(|s| {
                docked(s);
                carried(s, &[(Kind::App, "Photos"); 30]);
                let at = between(s, "Terminal", "Calculator");
                over(s, at);
            }),
            Wait(100),
            Check("more than a dock holds is not pinned", |s| gap_at(s).is_none() && crate::os::drag::said() == Some(Allow::Nothing)),
            Now(|s| s.event(Ev::Out)),
            // A file is not handed to what would run it: a command prompt, or an entry that gives a program words of its own.
            Now(|s| {
                docked(s);
                s.apps.apps.push(crate::os::apps::App { id: MADE_UP.into(), name: "IDLE".into(), exe: r"C:\Windows\System32\notepad.exe".into() });
                s.pin_asked(vec![PROMPT.into()]);
                s.pin(MADE_UP, true);
            }),
            Wait(900),
            Now(|s| {
                carried(s, &[(Kind::File, r"C:\Nobody\script.py")]);
                let at = mid(s, &Id::Dock(PROMPT.into()));
                over(s, at);
            }),
            Wait(300),
            Check("a command prompt is handed no file", |s| refused(s, PROMPT)),
            Now(|s| {
                let at = mid(s, &Id::Dock(MADE_UP.into()));
                over(s, at);
            }),
            Wait(300),
            Check("nor is an entry that runs what it gets", |s| refused(s, MADE_UP)),
            Now(|s| {
                s.event(Ev::Out);
                s.apps.apps.retain(|a| a.id != MADE_UP);
                docked(s);
            }),
            Wait(900),
            Now(|s| {
                s.event(Ev::Leave);
                s.near = false;
                docked(s);
            }),
            Wait(900),
            // Out of the search into the dock.
            Part("pull"),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(900),
            Now(|s| press_hit(s, "Settings")),
            Now(|s| {
                let at = s.mouse.unwrap_or_default();
                pull_to(s, (at.0 + 40.0, at.1 + 40.0));
            }),
            Wait(60),
            Shot("213-pull-search-mid"),
            Check("an app pulled out of the search has it make way", |s| s.open.is_none() && s.dock.carry.as_ref().is_some_and(|c| c.inside)),
            Wait(700),
            Check("and the dock is there for it", |s| s.dock_d.x == s.dock_h()),
            Now(|s| {
                let at = between(s, "Terminal", "Calculator");
                pull_to(s, at);
            }),
            Wait(600),
            Shot("214-pull-search"),
            Check("over the dock the icons make way", |s| gap_at(s) == Some(2)),
            Now(release_here),
            Wait(900),
            Shot("215-pulled"),
            Wait(600),
            Until(|s| !s.busy()),
            Check("let go it is pinned there, and nothing was started", |s| {
                pinned_order(s, &["File Explorer", "Terminal", "Settings", "Calculator"]) && s.starting.is_none() && let_go_of(s)
            }),
            Now(|s| {
                docked(s);
                s.show(Some(Panel::Start));
            }),
            Wait(900),
            Now(|s| press_hit(s, "Photos")),
            Now(|s| pull_to(s, (s.g.w / 3.0, s.g.h / 3.0))),
            Wait(400),
            Now(release_here),
            Wait(900),
            Until(|s| !s.busy()),
            Check("let go elsewhere, nothing is pinned", |s| pinned_order(s, &["File Explorer", "Terminal", "Calculator"]) && s.open.is_none() && let_go_of(s)),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(900),
            Check("a click in the search is still a click", |s| {
                press_hit(s, "Paint");
                release_here(s);
                s.open.is_none() && s.dock.carry.is_none() && s.dock.press.is_none()
            }),
            Wait(900),
            // The empty dock.
            Part("empty"),
            Now(|s| {
                s.starting = None;
                nothing_pinned(s);
            }),
            Wait(1200),
            Shot("216-empty"),
            Wait(300),
            Until(|s| !s.busy()),
            Check("an empty dock says what goes there", |s| s.dock_d.x == s.dock_h() && s.slots.is_empty() && s.dock_w == EMPTY && !s.restless()),
            Now(|s| {
                carried(s, &[(Kind::App, "Paint")]);
                over(s, (s.g.w / 2.0, s.g.h - 30.0));
            }),
            Wait(70),
            Shot("217-empty-gap-mid"),
            Wait(600),
            Shot("218-empty-gap"),
            Now(dropped),
            Wait(900),
            Until(|s| !s.busy()),
            Check("and takes what is dragged there", |s| pinned_order(s, &["Paint"]) && let_go_of(s)),
            Now(|s| {
                s.wear(false);
                docked(s);
            }),
            Wait(1200),
            Now(|s| {
                carried(s, &[(Kind::File, r"C:\Nobody\Notes for Sunday.txt")]);
                let at = icon_at(s, "Notepad");
                over(s, at);
            }),
            Wait(500),
            Shot("219-light-open-with"),
            Now(|s| {
                let at = between(s, "Terminal", "Calculator");
                over(s, at);
            }),
            Wait(500),
            Shot("220-light-gap"),
            Now(|s| {
                s.event(Ev::Out);
            }),
            Wait(700),
            Now(|s| {
                let at = icon_at(s, "Calculator");
                pull_icon(s, "Calculator", (at.0 + 30.0, at.1 - 130.0));
            }),
            Wait(600),
            Shot("221-light-unpin"),
            Now(release_here),
            Wait(900),
            Now(nothing_pinned),
            Wait(1200),
            Shot("222-light-empty"),
            // As on a screen of 1280 by 720. The picture has it in its corner.
            Now(|s| {
                s.wear(true);
                (s.g.w, s.g.h) = (1280.0, 720.0);
                docked(s);
            }),
            Wait(1200),
            Now(|s| {
                carried(s, &[(Kind::File, r"C:\Nobody\Notes for Sunday.txt")]);
                let at = icon_at(s, "Notepad");
                over(s, at);
            }),
            Wait(500),
            Shot("223-small-open-with"),
            Now(|s| s.event(Ev::Out)),
            Wait(500),
            Now(|s| s.quick(Page::Dock)),
            Wait(1200),
            Shot("224-settings-dock"),
            Now(|s| s.event(Ev::Wheel(-6000, ((s.g.w - 200.0) * s.monitor.scale) as i32, (400.0 * s.monitor.scale) as i32))),
            Wait(700),
            Check("the line for Explorer's menu can be turned off and on", |s| set(s, Opt::Explorer, 0) && !s.prefs.explorer && set(s, Opt::Explorer, 0) && s.prefs.explorer),
            Now(|s| {
                s.show(None);
                (s.g.w, s.g.h) = (s.stage.2 as f32 / s.monitor.scale, s.stage.3 as f32 / s.monitor.scale);
                s.event(Ev::Leave);
                s.near = false;
                s.settle();
            }),
            Wait(1500),
            Until(|s| !s.busy()),
            Check("and then everything is at rest", |s| !s.restless()),
            Round("show"),
            Now(|s| {
                s.staged = true;
                s.wins.clear();
                s.tasks.clear();
                s.slots.clear();
                s.sys.measure(false);
                s.cpu.set(0.24);
                s.memory.set(0.42);
            }),
            Until(|s| !s.apps.apps.is_empty()),
            Dress("dusk"),
            Music(true),
            Now(|s| s.settle()),
            Wait(1800),
            Shot("bar"),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Shot("home"),
            Film("shut", |s| s.show(None), (480, 0, 960, 340)),
            Wait(600),
            Film("open", |s| s.show(Some(Panel::Home)), (480, 0, 960, 340)),
            Wait(600),
            Film("across", |s| s.show(Some(Panel::Quick)), (480, 0, 1440, 460)),
            Music(false),
            Now(|s| s.show(None)),
            Dress("tide"),
            Wait(900),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(1500),
            Shot("quick"),
            Now(|s| {
                s.poke(&Id::Go(Page::Look));
            }),
            Wait(700),
            Shot("look"),
            Now(vitals::show),
            Wait(900),
            Shot("resources"),
            Now(power::show),
            Wait(900),
            Shot("power"),
            Now(power::show_over),
            Now(sky::show),
            Wait(1200),
            Shot("weather"),
            Now(sky::show_over),
            Wait(400),
            Dress("iris"),
            Wait(900),
            Now(|s| {
                s.show(Some(Panel::Start));
                ask(s, "(12+3)*8/2.5");
            }),
            Wait(700),
            Shot("sum"),
            Now(|s| s.show(None)),
            Dress("moss"),
            Now(|s| {
                let say = [
                    ("Ana", "The lake on Sunday? We would leave at nine."),
                    ("Build finished", "Everything passed, in two minutes and ten seconds."),
                    ("Update ready", "It will be there the next time you start."),
                ];
                s.message(Msg::Toast(Event::All(say.iter().enumerate().map(|(n, (a, b))| note(n as u32 + 1, a, b)).collect())));
            }),
            Wait(900),
            Now(|s| {
                s.poke(&Id::Status(Page::News));
            }),
            Wait(900),
            Shot("news"),
            Now(|s| s.show(None)),
            Dress("dusk"),
            Wait(500),
            Now(|s| {
                let usual = ["File Explorer", "Terminal", "Notepad", "Calculator", "Paint", "Photos", "Settings"];
                s.tasks = usual
                    .iter()
                    .filter_map(|n| s.apps.apps.iter().find(|a| a.name == *n))
                    .enumerate()
                    .map(|(k, a)| crate::row::App { id: a.id.clone(), windows: if k < 3 { vec![-1] } else { vec![] } })
                    .collect();
                s.make_room(&s.tasks.clone());
                for id in s.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
                    s.want(&id);
                }
                s.near = true;
                s.settle();
            }),
            Wait(1500),
            Now(|s| {
                s.mouse = Some((s.g.w / 2.0 - 40.0, s.g.h - 40.0));
                s.touch();
            }),
            Wait(700),
            Shot("dock"),
            Now(|s| s.event(Ev::Leave)),
            // The other shapes, each at rest and with something open.
            Now(|s| {
                s.preset(5);
                // Clear enough to see what is behind it.
                let was = s.prefs.clone();
                s.prefs.clear = 1.0;
                s.apply(&was);
            }),
            Music(true),
            Now(|s| s.set(Opt::Music, 3)),
            Wait(2500),
            Shot("isles"),
            Reel("reel", (480, 0, 960, 340)),
            Wait(600),
            Film("isles-open", |s| s.show(Some(Panel::Home)), (480, 0, 960, 340)),
            Wait(900),
            Shot("isles-home"),
            Film("isles-shut", |s| s.show(None), (480, 0, 960, 340)),
            Wait(600),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(1500),
            Shot("isles-same-quick"),
            Now(|s| s.show(None)),
            Wait(600),
            // The same as frosted glass.
            Now(|s| {
                let was = s.prefs.clone();
                s.prefs.clear = 0.15;
                s.apply(&was);
            }),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(1500),
            Shot("isles-frosted"),
            Now(|s| s.show(None)),
            Wait(600),
            Dress("iris"),
            Wait(900),
            Now(|s| s.show(Some(Panel::Quick))),
            Wait(1500),
            Shot("isles-quick"),
            Now(|s| s.show(None)),
            Dress("tide"),
            Now(|s| s.preset(1)),
            Now(|s| s.set(Opt::Shape, 2)),
            Wait(2500),
            Shot("floating"),
            Dress("moss"),
            Now(|s| s.preset(0)),
            Now(|s| s.set(Opt::Side, 2)),
            Wait(2500),
            Shot("left"),
            Now(|s| s.set(Opt::Side, 0)),
            Dress("dusk"),
            Wait(2500),
        ];
        // Every look of the music, over the same evening.
        let shots = ["m-bars", "m-liquid", "m-silk", "m-aurora", "m-beads", "m-tide", "m-dots", "m-blocks"];
        let chosen: [fn(&mut Shell); 8] = [
            |s| s.set(Opt::Music, 1),
            |s| s.set(Opt::Music, 2),
            |s| s.set(Opt::Music, 3),
            |s| s.set(Opt::Music, 4),
            |s| s.set(Opt::Music, 5),
            |s| s.set(Opt::Music, 6),
            |s| s.set(Opt::Music, 7),
            |s| s.set(Opt::Music, 8),
        ];
        for (shot, choose) in shots.into_iter().zip(chosen) {
            steps.extend([Now(choose), Wait(1300), Shot(shot)]);
        }
        steps.extend([
            Now(|s| s.set(Opt::Music, 1)),
            Now(|s| {
                diary(s);
                s.diary_look(true);
            }),
            Wait(500),
            Now(|s| s.show(Some(Panel::Home))),
            Wait(900),
            Now(|s| {
                let id = Id::Day(day(s, 0).number());
                s.poke(&id);
            }),
            Wait(1200),
            Shot("calendar"),
            Now(|s| s.show(None)),
            Music(false),
            Wait(900),
        ]);
        for (page, shot) in [
            ((|s| s.quick(Page::Look)) as fn(&mut Shell), "set-look"),
            (|s| s.quick(Page::Bar), "set-bar"),
            (|s| s.quick(Page::Dock), "set-dock"),
            (|s| s.quick(Page::Titles), "set-titles"),
            (|s| s.quick(Page::Calendar), "set-calendar"),
            (|s| s.quick(Page::Search), "set-search"),
            (|s| s.quick(Page::Notes), "set-notes"),
            (|s| s.quick(Page::Desks), "set-desks"),
            (|s| s.quick(Page::About), "set-about"),
        ] {
            steps.extend([Now(page), Wait(1300), Shot(shot)]);
        }
        // Before the last round, which is for the pictures of the project page.
        let show = steps.iter().position(|d| matches!(d, Round("show"))).unwrap_or(steps.len());
        steps.splice(
            show..show,
            places()
                .into_iter()
                .chain(shapes::shapes())
                .chain(vitals::steps())
                .chain(day::steps())
                .chain(notes::steps())
                .chain(icons::steps())
                .chain(power::steps())
                .chain(sky::steps())
                .chain(glimpse::steps())
                .chain(keys::steps())
                .chain(asks::steps())
                .chain(ends::steps())
                .chain(looks())
                .chain(heads::heads())
                .chain(tight())
                .chain(mix("mix-top", |s| s.set(Opt::Side, 0)))
                .chain(mix("mix-bottom", |s| s.set(Opt::Side, 1)))
                .chain(mix("mix-left", |s| s.set(Opt::Side, 2)))
                .chain(mix("mix-right", |s| s.set(Opt::Side, 3)))
                .chain(items())
                .chain(reach_all::steps()),
        );
        steps.extend([
            Round("quit"),
            Now(|s| {
                s.turn(None, false);
                lit(s, true);
            }),
            Wait(1200),
            Check("Quit follows the sliders at the far end", |s| {
                let along = |id| s.bar_at.of(s.screen(), middle(s, &id)).0;
                there(s, Id::Quit) && along(Id::Quit) > along(Id::Status(Page::Main))
            }),
            Now(|s| rest_over(s, Id::Quit)),
            Wait(500),
            Shot("quit-dark"),
            Now(|s| lit(s, false)),
            Wait(800),
            Shot("quit-light"),
            Check("Quit lets the bar leave", |s| s.bar_in.goal > 0.0 && s.poke(&Id::Quit) && s.bar_in.goal == 0.0),
        ]);
        let mut round = "";
        let mut steps: Vec<Do> = steps
            .into_iter()
            .filter(|d| {
                if let Round(r) = d {
                    round = r;
                }
                // That one is only for those who ask for it.
                only.map_or(!(["show", "hum", "idle", "tight", "heads", "tab", "glimpse"].contains(&round) || round.starts_with("mix-") || round.starts_with("all-")), |o| {
                    o == round
                })
            })
            .collect();
        steps.push(Check("what was painted in parts is what painting it whole gives", exact));
        steps.push(Now(|s| s.quit = true));
        Self {
            dir: dir.into(),
            papers: papers.unwrap_or_default().into(),
            steps: steps.into_iter(),
            until: Instant::now(),
            due: None,
            back: None,
            soft: None,
            part: "start",
            music: None,
            checks: vec![],
            frames: vec![],
        }
    }
    pub fn patience(&self) -> u32 {
        self.until.saturating_duration_since(Instant::now()).as_millis() as u32 + 1
    }
    /// The made-up music has no ear to be its clock, so the wait for news ends when its next picture would be.
    pub fn nap(&self, most: Duration) -> Duration {
        let beat = crate::ear::PICTURE.as_nanos();
        self.music.map_or(most, |t| Duration::from_nanos((beat - t.elapsed().as_nanos() % beat) as u64))
    }
    pub fn step(&mut self, s: &mut Shell) {
        if let Some(t) = self.music {
            let at = t.elapsed().as_secs_f32();
            for (k, l) in s.levels.iter_mut().enumerate() {
                let k = k as f32;
                let beat = (1.0 - (at * 2.0).fract()).powi(3) * (-k / 6.0).exp();
                l.go((0.28 + 0.24 * (k * 0.7 + at * 5.0).sin() + 0.16 * (k * 1.9 - at * 8.0).sin() + 0.6 * beat).clamp(0.0, 1.0));
            }
        }
        while Instant::now() >= self.until {
            if let Some((f, end)) = self.due {
                if !f(s) && Instant::now() < end {
                    self.until = Instant::now() + Duration::from_millis(50);
                    return;
                }
                self.due = None;
            }
            let next = self.steps.next();
            if std::env::var_os("SUAVE_SAY").is_some() {
                // The last word before a fall says where it was.
                let what = match &next {
                    Some(Check(w, _)) => format!("check {w}"),
                    Some(Shot(w)) => format!("shot {w}"),
                    Some(Wait(ms)) => format!("wait {ms}"),
                    Some(Now(_)) => "do".into(),
                    _ => "other".into(),
                };
                println!("{what}: bar {:?} pieces {:?} thick {} screen {:?}", s.prefs.bar_side, s.pieces_goal(), s.bar(), (s.g.w, s.g.h));
            }
            match next {
                Some(Wait(ms)) => self.until = Instant::now() + Duration::from_millis(ms),
                Some(Until(f)) => self.due = Some((f, Instant::now() + Duration::from_secs(20))),
                Some(Now(f)) => f(s),
                Some(Part(p)) => self.part = p,
                Some(Music(on)) => {
                    self.music = on.then(Instant::now);
                    s.message(Msg::Track(on.then(|| Track {
                        app: String::new(),
                        title: "A quiet place to land".into(),
                        artist: "Low Tide".into(),
                        cover: Some(std::sync::Arc::new(self.cover())),
                        playing: true,
                        position: 83.0,
                        length: 214.0,
                        at: Instant::now(),
                        speed: 1.0,
                        next: true,
                        previous: true,
                        seek: true,
                    })));
                }
                Some(Hush) => {
                    self.music = None;
                    s.levels.iter_mut().for_each(|l| l.go(0.0));
                }
                Some(Check(n, f)) => {
                    let ok = f(s);
                    if !ok {
                        println!("FAIL {n}; still moving: {}", s.stirs());
                    }
                    self.checks.push((n, ok));
                }
                Some(Round(_)) => {}
                Some(Dress(name)) => {
                    let file = |n: &str| self.papers.join(format!("{n}.png")).to_string_lossy().into_owned();
                    if let Some(p) = load(&file(name), 1920) {
                        s.message(Msg::Paper(file(name), dominant(&p.bgra)));
                        self.back = Some(p);
                        self.soft = None;
                    }
                    if s.papers.is_empty() {
                        s.papers_asked = true;
                        for n in ["dusk", "tide", "moss", "iris"] {
                            if let Some(p) = load(&file(n), 420) {
                                s.message(Msg::Choice(file(n), p));
                            }
                        }
                    }
                }
                Some(Film(n, f, cut)) => {
                    s.rest();
                    f(s);
                    for k in 0..18 {
                        self.still(s, &format!("{n}-{k:02}"), Some(cut));
                        s.restless();
                        s.advance(1.0 / 60.0);
                        let _ = s.draw();
                        let _ = s.g.end();
                    }
                }
                Some(Reel(n, cut)) => {
                    const LONG: usize = 126;
                    s.rest();
                    // The music first gets into its stride. It is the same again after the last picture, so that the reel can go round.
                    for k in -60..LONG as i32 {
                        match k {
                            18 => s.show(Some(Panel::Home)),
                            92 => s.show(None),
                            _ => {}
                        }
                        for half in 0..2 {
                            let at = (k as f32 + half as f32 / 2.0) / LONG as f32 * std::f32::consts::TAU;
                            for (b, l) in s.levels.iter_mut().enumerate() {
                                let b = b as f32;
                                let beat = (0.5 + 0.5 * (at * 8.0).cos()).powi(3) * (-b / 7.0).exp();
                                l.go((0.30 + 0.24 * (b * 0.7 + at * 3.0).sin() + 0.16 * (b * 1.9 - at * 5.0).sin() + 0.5 * beat).clamp(0.0, 1.0));
                            }
                            s.restless();
                            s.advance(1.0 / 60.0);
                        }
                        let _ = s.draw();
                        let _ = s.g.end();
                        if k >= 0 {
                            self.still(s, &format!("{n}-{k:03}"), Some(cut));
                        }
                    }
                }
                Some(Shot(n)) => self.shot(s, n),
                Some(Loupe(n, at)) => self.loupe(s, n, at),
                None => return,
            }
        }
    }
    /// A piece out of the middle of the wallpaper will do for a record.
    fn cover(&mut self) -> Picture {
        const SIDE: u32 = 300;
        let whole = load(&self.papers.join("iris.png").to_string_lossy(), SIDE * 16 / 9).unwrap_or_else(|| paper::render(SIDE * 16 / 9, SIDE));
        let (x, side) = ((whole.w - whole.h) / 2, whole.h);
        let row = |r: u32| ((r * whole.w + x) * 4) as usize..((r * whole.w + x + side) * 4) as usize;
        Picture { w: side, h: side, bgra: (0..side).flat_map(|r| whole.bgra[row(r)].to_vec()).collect() }
    }
    /// A picture could not be painted: that is a fault in every round, whatever was to be seen on it.
    pub fn spoilt(&mut self, e: &windows::core::Error) {
        println!("a picture did not come out in {}: {e:?}", self.part);
        self.checks.push(("every picture came out", false));
    }
    pub fn frame(&mut self, since: Option<Duration>, work: [f32; 4]) {
        self.frames.push((self.part, since, work));
    }
    /// The loupe as it would hang beside a pointer there, drawn the way it is drawn in earnest and laid over the picture of the shell.
    fn loupe(&mut self, s: &mut Shell, name: &str, at: (f32, f32)) {
        self.shot(s, name);
        let file = self.dir.join(format!("{name}.png")).to_string_lossy().into_owned();
        let Some(mut screen) = load(&file, 1 << 14) else { return };
        let (x, y) = ((at.0 * screen.w as f32) as i32, (at.1 * screen.h as f32) as i32);
        let mut cells: pick::Cells = [0; pick::CELLS * pick::CELLS * 4];
        let half = (pick::CELLS / 2) as i32;
        for (k, cell) in cells.chunks_exact_mut(4).enumerate() {
            let (cx, cy) = (x - half + (k % pick::CELLS) as i32, y - half + (k / pick::CELLS) as i32);
            if (0..screen.w as i32).contains(&cx) && (0..screen.h as i32).contains(&cy) {
                let from = ((cy as u32 * screen.w + cx as u32) * 4) as usize;
                cell.copy_from_slice(&screen.bgra[from..from + 4]);
            }
        }
        let Some(glass) = pick::picture(&cells, s.monitor.scale, &s.loupe_colours()) else { return };
        let (w, h) = (screen.w as i32, screen.h as i32);
        let (left, top) = pick::place((x, y), (0, 0, w, h), (glass.w as i32, glass.h as i32), (24.0 * s.monitor.scale) as i32);
        for gy in 0..glass.h as i32 {
            for gx in 0..glass.w as i32 {
                let (tx, ty) = (left + gx, top + gy);
                if !(0..w).contains(&tx) || !(0..h).contains(&ty) {
                    continue;
                }
                let (from, to) = (((gy * glass.w as i32 + gx) * 4) as usize, ((ty * w + tx) * 4) as usize);
                let keep = 255 - glass.bgra[from + 3] as u32;
                for i in 0..3 {
                    screen.bgra[to + i] = (glass.bgra[from + i] as u32 + screen.bgra[to + i] as u32 * keep / 255).min(255) as u8;
                }
            }
        }
        let _ = save(&self.dir.join(format!("{name}.png")), &screen);
    }
    /// What the shell has drawn, on the wallpaper alone. No window of anybody is in it.
    fn shot(&mut self, s: &mut Shell, name: &str) {
        self.still(s, name, None);
    }
    fn still(&mut self, s: &mut Shell, name: &str, cut: Option<(u32, u32, u32, u32)>) {
        let Ok(top) = s.copy() else { return };
        let back = self.back.get_or_insert_with(|| paper::render(top.w, top.h));
        let mut out = back.clone();
        // Where there is glass, what Windows would show through it lies between the two.
        if s.glass.x > 0.0 && out.w == top.w {
            let soft = self.soft.get_or_insert_with(|| crate::glass::behind(back));
            crate::glass::through(&mut out, soft, &top, &s.pane(), s.theme.accent, s.night.x, s.glass.x);
        }
        for (o, t) in out.bgra.as_chunks_mut::<4>().0.iter_mut().zip(top.bgra.as_chunks::<4>().0) {
            let keep = 255 - t[3] as u32;
            for i in 0..3 {
                o[i] = (t[i] as u32 + o[i] as u32 * keep / 255).min(255) as u8;
            }
            o[3] = 255;
        }
        // The taskbar of Windows may have a part of the screen.
        let cut = cut.or(Some((0, 0, top.w, top.h)));
        if let Some((x, y, w, h)) = cut {
            let (x, y) = (x.min(out.w), y.min(out.h));
            let (w, h) = (w.min(out.w - x), h.min(out.h - y));
            let row = |r: u32| ((r * out.w + x) * 4) as usize..((r * out.w + x + w) * 4) as usize;
            let bgra = (y..y + h).flat_map(|r| out.bgra[row(r)].to_vec()).collect();
            out = Picture { w, h, bgra };
        }
        let _ = save(&self.dir.join(format!("{name}.png")), &out);
        // Saving takes longer than a frame and must not look like a slow one.
        self.until = Instant::now();
        self.frames.push(("saving", None, [0.0; 4]));
        s.touch();
    }
    pub fn report(&self) {
        let mut out = String::new();
        for (n, ok) in &self.checks {
            out += &format!("{} {n}\n", if *ok { "pass" } else { "FAIL" });
        }
        let mut parts: Vec<&str> = self.frames.iter().map(|f| f.0).filter(|p| *p != "saving").collect();
        parts.dedup();
        parts.sort();
        parts.dedup();
        for p in parts {
            // The frame after a picture was saved says nothing.
            let of: Vec<_> = self.frames.windows(2).filter(|w| w[1].0 == p && w[0].0 != "saving").map(|w| w[1]).collect();
            let (mut gap, mut work): (Vec<f32>, Vec<f32>) =
                (of.iter().filter_map(|f| f.1).map(|d| d.as_secs_f32() * 1000.0).collect(), of.iter().map(|f| f.2.iter().sum::<f32>()).collect());
            let first = work.first().copied().unwrap_or(0.0);
            gap.sort_by(f32::total_cmp);
            work.sort_by(f32::total_cmp);
            let q = |v: &[f32], k: f32| if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f32 * k) as usize] };
            out += &format!(
                "{p:15} frames {:4}  between: middle {:5.2} p95 {:5.2} p99 {:5.2} worst {:6.2} ms   work: first {:5.2} middle {:4.2} p99 {:4.2} worst {:5.2} ms\n",
                of.len(),
                q(&gap, 0.5),
                q(&gap, 0.95),
                q(&gap, 0.99),
                q(&gap, 1.0),
                first,
                q(&work, 0.5),
                q(&work, 0.99),
                q(&work, 1.0)
            );
        }
        let mut slow: Vec<_> = self.frames.windows(2).enumerate().filter(|(_, w)| w[0].0 != "saving" && w[1].0 != "saving").map(|(i, w)| (i, w[1])).collect();
        slow.sort_by(|a, b| b.1 .2.iter().sum::<f32>().total_cmp(&a.1 .2.iter().sum::<f32>()));
        for (i, f) in slow.iter().take(14) {
            out += &format!("slow: frame {i:4} {:15} hear {:6.2} paint {:6.2} send {:6.2} show {:6.2}\n", f.0, f.2[0], f.2[1], f.2[2], f.2[3]);
        }
        let _ = std::fs::write(self.dir.join("frames.txt"), &out);
        println!("{out}");
    }
}

/// Say who made the call that brought us down, also where that was in somebody else's code.
pub fn last_words() {
    windows_core::link!("kernel32.dll" "system" fn AddVectoredExceptionHandler(first: u32, f: unsafe extern "system" fn(*const *const u32) -> i32) -> *mut core::ffi::c_void);
    unsafe extern "system" fn fell(e: *const *const u32) -> i32 {
        if unsafe { **e } == 0xC000_0005 {
            println!("FELL\n{}", std::backtrace::Backtrace::force_capture());
        }
        0
    }
    if std::env::var_os("SUAVE_SAY").is_some() {
        unsafe { AddVectoredExceptionHandler(1, fell) };
    }
}
