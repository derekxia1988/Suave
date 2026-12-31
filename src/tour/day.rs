//! The clipboard history in the search, do not disturb for a while, and light by day and dark by evening. The history is made up:
//! that of this computer is never read. Nothing of it reaches Windows.
use super::Do::*;
use super::*;
use crate::newer::Since;
use crate::os::history::{Clip, History};
use crate::os::picture::Picture;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_BACK, VK_DELETE, VK_H, VK_UP};

fn words(id: usize, text: &str) -> Clip {
    Clip { id: id.to_string(), text: text.into(), picture: None }
}
fn painted() -> Picture {
    let (w, h) = (160u32, 90u32);
    let bgra = (0..w * h).flat_map(|i| [(i % w) as u8 + 60, (i / w) as u8 * 2, 200u8.saturating_sub((i % w) as u8), 255]).collect();
    Picture { w, h, bgra }
}
fn history() -> History {
    History::Listed(vec![
        words(1, "Meet Ana at the station\nTuesday at ten, by the clock"),
        words(2, "https://example.org/a/long/address/that/does/not/fit/into/one/line/and/goes/on/and/on/and/on"),
        Clip { id: "3".into(), text: "Picture".into(), picture: Some(painted()) },
        words(4, "Lisbon"),
        words(5, "    fn main() {\n\tprintln!(\"hello\");\n    }"),
        words(6, "Twelve eggs, flour, a lemon"),
        words(7, "Springfield 12"),
        words(8, "The last one of them, far up in the list"),
    ])
}
fn rows(s: &Shell) -> usize {
    s.hits.iter().filter(|h| matches!(h.what, What::Clip(..))).count()
}
fn type_words(s: &mut Shell, text: &str) {
    text.chars().for_each(|c| s.event(Ev::Char(c)));
}
fn key(s: &mut Shell, k: VIRTUAL_KEY) {
    s.event(Ev::Key(k.0));
}
fn click(s: &mut Shell, id: &Id, right: bool) -> bool {
    let Some((x, y)) = middle_of(s, id) else { return false };
    let b = if right { Button::Right } else { Button::Left };
    s.event(Ev::Move(x, y));
    s.event(Ev::Press(b, x, y));
    s.event(Ev::Release(b, x, y));
    true
}

/// Where the lines about dark and light are.
fn to_the_end(s: &mut Shell) {
    let most = s.page_h(s.page) - s.quick_h();
    s.page_up.go(most.max(0.0));
}

fn clips() -> Vec<Do> {
    vec![
        Round("clips"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        Dress("dusk"),
        Wait(1200),
        Part("clips"),
        Now(|s| s.show(Some(Panel::Start))),
        Wait(900),
        Now(|s| type_words(s, "clip")),
        Wait(700),
        Check("\"clip\" offers the history", |s| s.hits.iter().any(|h| h.what == What::History)),
        Shot("60-offered"),
        Check("and the line leads to it", |s| {
            let Some(k) = s.hits.iter().position(|h| h.what == What::History) else { return false };
            s.poke(&Id::Hit(k)) && s.clips.is_some() && s.query.is_empty()
        }),
        Wait(700),
        Check("before Windows answers it says so", |s| s.hits.is_empty() && s.open == Some(Panel::Start)),
        Shot("61-asking"),
        Now(|s| s.message(Msg::Clips(history()))),
        Wait(900),
        Check("the newest is chosen, and next to the field", |s| {
            let at = |k| s.spots.iter().find(|p| p.0 == Id::Hit(k)).map(|p| p.1.y);
            rows(s) == 8 && s.sel == Some(0) && at(0) > at(1)
        }),
        Shot("62-list"),
        Check("the arrows go back in time, and the list rolls along", |s| {
            (0..8).for_each(|_| key(s, VK_UP));
            s.sel == Some(8) && s.scroll.goal > 0.0 && s.hits[8].what == What::ClipClear
        }),
        Wait(900),
        Shot("63-far-end"),
        Check("rolled there with the wheel, Enter takes what is seen and not the newest", |s| {
            s.sel = None;
            s.first_seen() == 3
        }),
        Now(|s| type_words(s, "ana")),
        Wait(700),
        Check("typing filters", |s| rows(s) == 1 && s.sel == Some(0) && s.hits.len() == 1),
        Shot("64-filtered"),
        Now(|s| type_words(s, "zz")),
        Wait(700),
        Check("to nothing, and it says so", |s| s.hits.is_empty() && s.clips.is_some()),
        Shot("65-none"),
        Now(|s| (0..5).for_each(|_| key(s, VK_BACK))),
        Wait(700),
        Check("and back to all of them", |s| rows(s) == 8),
        Check("a cross takes one out", |s| s.poke(&Id::ClipOff(1)) && rows(s) == 7 && !s.hits.iter().any(|h| matches!(&h.what, What::Clip(_, id) if id == "2"))),
        Wait(700),
        Check("so does Delete with nothing to delete in the field", |s| {
            key(s, VK_DELETE);
            rows(s) == 6
        }),
        Check("Backspace in the empty field leads to the apps", |s| {
            key(s, VK_BACK);
            s.clips.is_none() && s.grid
        }),
        Wait(900),
        Check("Ctrl+H leads back", |s| {
            s.start_key(VK_H, true, false);
            s.clips.is_some()
        }),
        Now(|s| {
            s.message(Msg::Clips(History::Listed(vec![words(1, "one"), words(2, "two")])));
            lit(s, false);
        }),
        Wait(1200),
        Shot("66-light"),
        Check("emptying asks first", |s| s.poke(&Id::Hit(2)) && rows(s) == 2 && s.armed.as_ref().is_some_and(|a| a.0 == Id::ClipClear)),
        Wait(900),
        Shot("67-sure"),
        Check("and then does it", |s| s.poke(&Id::Hit(2)) && rows(s) == 0 && s.hits.is_empty()),
        Wait(700),
        Shot("68-empty"),
        Now(|s| s.message(Msg::Clips(History::Off))),
        Wait(900),
        Check("turned off in Windows, there is a way there", |s| s.spots.iter().any(|p| p.0 == Id::ClipPage)),
        Shot("69-off"),
        Now(|s| s.message(Msg::Clips(History::Refused))),
        Wait(900),
        Shot("69b-refused"),
        Now(|s| s.message(Msg::Clips(history()))),
        Wait(900),
        Check("one that is clicked is taken, and the panel flows away", |s| click(s, &Id::Hit(0), false) && s.open.is_none()),
        Wait(900),
        Check("and what was copied is forgotten", |s| s.clips.is_none()),
        Now(|s| s.message(Msg::Clips(history()))),
        Check("a late answer brings nothing back", |s| s.clips.is_none()),
        Wait(300),
    ]
}

fn daylight() -> Vec<Do> {
    vec![
        Round("daylight"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        Dress("dusk"),
        Wait(1200),
        Part("daylight"),
        Now(|s| s.show(Some(Panel::Quick))),
        Wait(900),
        Check("do not disturb on its tile", |s| s.poke(&Id::Set(Opt::Quiet, 0)) && s.prefs.quiet && s.prefs.quiet_until == 0),
        Wait(600),
        Check("a right click there leads to how long", |s| click(s, &Id::Set(Opt::Quiet, 0), true) && s.page == Page::News),
        Wait(900),
        Check("which is as deep as it says", roomy),
        Shot("70-no-end"),
        Check("till morning", |s| s.poke(&Id::Set(Opt::QuietFor, 2)) && s.prefs.quiet && s.prefs.quiet_until.rem_euclid(86_400) == 7 * 3600),
        Wait(900),
        Shot("71-morning"),
        Check("back", |s| s.poke(&Id::Back) && s.page == Page::Main),
        Wait(900),
        Shot("72-tile"),
        Check("when its time has come it ends by itself", |s| {
            s.prefs.quiet_until = crate::os::now() - 1;
            s.items.minute = 0;
            s.daylight_tick();
            !s.prefs.quiet && s.prefs.quiet_until == 0
        }),
        Now(|s| {
            let was = s.prefs.clone();
            (s.prefs.town, s.prefs.evening) = ("Lisbon".into(), true);
            s.apply(&was);
            s.quick(Page::Look);
        }),
        Wait(900),
        Check("the settings of the look fit", |s| fits(s)),
        Now(|s| to_the_end(s)),
        Wait(900),
        Shot("73-look"),
        Check("dark and light by themselves", |s| {
            s.set(Opt::Mode, 3);
            let dark = crate::shell::daylight::dark_at(&s.prefs, crate::os::now(), crate::os::ahead());
            s.prefs.mode == crate::prefs::Mode::Auto && s.dark == dark
        }),
        Wait(900),
        Shot("74-auto"),
        Check("a hand on the Dark tile holds", |s| {
            s.quick(Page::Main);
            true
        }),
        Wait(900),
        Check("until the next change", |s| {
            let was = s.dark;
            s.poke(&Id::Dark) && s.dark != was && s.prefs.mode == crate::prefs::Mode::Auto && {
                s.items.minute = 0;
                s.daylight_tick();
                s.dark != was
            }
        }),
        Wait(900),
        Shot("75-by-hand"),
        Check("and the night light follows the sun when told so", |s| {
            s.quick(Page::Look);
            s.set(Opt::Evening, 2);
            s.prefs.evening && s.prefs.by_sun
        }),
        Wait(900),
        Now(|s| to_the_end(s)),
        Wait(900),
        Shot("76-sun"),
        Now(|s| {
            s.show(None);
            as_made(s);
        }),
        Wait(900),
        // What the installed copy says after an update, and after one that did not work.
        Now(|s| {
            let lines = ["Night light", "Quick settings are cleaner"];
            s.on_setup(Since { failed: None, new: Some(lines.map(String::from).to_vec()) });
        }),
        Wait(900),
        Check("what is new is said", |s| s.whole.now.as_ref().is_some_and(|n| n.0.source == crate::newer::NEW)),
        Shot("77-new"),
        Now(|s| s.on_setup(Since { failed: Some("Suave does not start on this computer.".into()), new: None })),
        Wait(900),
        Shot("78-failed"),
        Check("a click on it leads to the About page, which says why too", |s| {
            click(s, &Id::News, false) && s.page == Page::About && matches!(s.newer.step, crate::newer::Step::Failed(None, _))
        }),
        Wait(900),
        Shot("79-about"),
        Now(|s| {
            s.newer.step = crate::newer::Step::Rest;
            s.show(None);
        }),
        Wait(600),
    ]
}

pub(super) fn steps() -> Vec<Do> {
    let mut all = clips();
    all.extend(daylight());
    all
}
