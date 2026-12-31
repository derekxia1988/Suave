//! What the search answers by itself: things to be done, switches, conversions, days and clocks elsewhere. Nothing that
//! would change the computer is pressed twice, and of the switches only do not disturb, which is Suave's own.
use super::Do::*;
use super::*;
use crate::base::verbs::{Deed, Switch, Verb};

const ENTER: u16 = 0x0D;
const ESCAPE: u16 = 0x1B;

fn open(s: &mut Shell, q: &str) {
    if s.open != Some(Panel::Start) {
        s.show(Some(Panel::Start));
    }
    ask(s, q);
}
/// The row of this verb, and that nothing stands before it but apps whose names fit.
fn offers(s: &Shell, v: Verb) -> bool {
    let Some(at) = s.hits.iter().position(|h| h.what == What::Verb(v)) else { return false };
    s.hits[..at].iter().all(|h| matches!(h.what, What::App(_)) && crate::base::find::fits(s.query.text.trim(), &h.title))
}
/// Choose the row of this verb, wherever the apps of this computer have put it.
fn choose(s: &mut Shell, v: Verb) {
    s.sel = s.hits.iter().position(|h| h.what == What::Verb(v));
    s.touch();
}
fn copies(s: &Shell, title: &str) -> bool {
    s.hits.iter().any(|h| h.note == "Copy" && h.title.contains(title))
}

pub fn steps() -> Vec<Do> {
    let mut steps = vec![
        Round("asks"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        Dress("dusk"),
        Wait(1000),
        Part("things to do"),
        Now(|s| open(s, "lock")),
        Wait(800),
        Shot("a01-lock"),
        Check("a word of something to do offers it", |s| offers(s, Verb::Do(Deed::Lock))),
        Now(|s| open(s, "empty the bin")),
        Wait(500),
        Shot("a02-bin"),
        Check("emptying the bin asks first, and the panel stays", |s| {
            choose(s, Verb::Do(Deed::EmptyBin));
            key(s, ENTER);
            s.open == Some(Panel::Start) && s.armed.as_ref().is_some_and(|a| a.0 == Id::EmptyBin)
        }),
        Wait(500),
        Shot("a03-bin-asks"),
        Check("Escape empties the field and takes the question back", |s| {
            key(s, ESCAPE);
            s.open == Some(Panel::Start) && s.query.is_empty() && s.grid && s.armed.is_none()
        }),
        Check("and closes with the next one", |s| {
            key(s, ESCAPE);
            s.open.is_none()
        }),
        Wait(600),
        Now(|s| open(s, "restart")),
        Wait(600),
        Check("so does restarting, and a second Enter at once is not taken for an answer", |s| {
            choose(s, Verb::Do(Deed::Restart));
            key(s, ENTER);
            key(s, ENTER);
            s.open == Some(Panel::Start) && s.armed.as_ref().is_some_and(|a| a.0 == Id::Restart)
        }),
        Wait(500),
        Shot("a04-restart-asks"),
        Check("other words take the question back", |s| {
            ask(s, "restar");
            ask(s, "restart");
            s.armed.is_none()
        }),
        Part("switches"),
        Now(|s| open(s, "do not disturb")),
        Wait(600),
        Shot("a05-quiet-off"),
        Check("a switch shows how it is", |s| offers(s, Verb::Set(Switch::Quiet, None)) && s.switched(Switch::Quiet) == Some(false)),
        Check("Enter turns it, and the panel stays", |s| {
            choose(s, Verb::Set(Switch::Quiet, None));
            key(s, ENTER);
            s.open == Some(Panel::Start) && s.prefs.quiet
        }),
        Wait(70),
        Shot("a06-quiet-gliding"),
        Wait(600),
        Shot("a07-quiet-on"),
        Check("asked for the side it is on, it stays there", |s| {
            ask(s, "dnd on");
            choose(s, Verb::Set(Switch::Quiet, Some(true)));
            key(s, ENTER);
            s.prefs.quiet
        }),
        Check("and off is off", |s| {
            ask(s, "turn off do not disturb");
            choose(s, Verb::Set(Switch::Quiet, Some(false)));
            key(s, ENTER);
            !s.prefs.quiet && s.open == Some(Panel::Start)
        }),
        Now(|s| open(s, "wifi off")),
        Wait(600),
        Shot("a08-wifi"),
        Now(|s| open(s, "night light")),
        Wait(900),
        Shot("a09-night"),
        Now(|s| open(s, "mute")),
        Wait(600),
        Shot("a10-mute"),
        Now(|s| open(s, "dark")),
        Wait(600),
        Shot("a11-dark"),
        Now(|s| open(s, "dock settings")),
        Wait(600),
        Shot("a12-dock-settings"),
        Check("a page of the settings opens from here", |s| {
            choose(s, Verb::Open(crate::base::verbs::Place::Dock));
            key(s, ENTER);
            s.open == Some(Panel::Quick) && s.page == Page::Dock
        }),
        Wait(700),
        Now(|s| s.show(None)),
        Wait(600),
        Part("answers"),
        Now(|s| open(s, "70 f in c")),
        Wait(700),
        Shot("a13-temperature"),
        Check("one unit is given in another", |s| copies(s, "\u{b0}C")),
        Now(|s| open(s, "3 gb in mb")),
        Wait(400),
        Shot("a14-data"),
        Now(|s| open(s, "1234567*98765")),
        Wait(400),
        Shot("a15-sum"),
        Check("a large sum keeps every figure", |s| copies(s, "121932009755")),
        Now(|s| open(s, "time in tokyo")),
        Until(|s| s.hits.iter().any(|h| matches!(h.what, What::Time(_)))),
        Wait(500),
        Shot("a16-tokyo"),
        Check("the clock of a city stands as an answer", |s| s.hits.iter().any(|h| matches!(h.what, What::Time(_)) && h.title.contains(" in Tokyo"))),
        Now(|s| open(s, "event viewer")),
        Wait(600),
        Shot("a17-event-viewer"),
        Check("an app whose name fits stays the first answer", |s| {
            let there = s.apps.apps.iter().any(|a| a.name == "Event Viewer");
            s.hits.iter().any(|h| matches!(h.what, What::Event(_))) && (!there || s.hits.first().is_some_and(|h| h.title == "Event Viewer") && s.sel == Some(0))
        }),
        Now(|s| open(s, "days until 3 jan")),
        Wait(600),
        Shot("a18-day"),
        Check("a day is answered with how far it is, and Enter goes there", |s| {
            let Some(What::Day(day)) = s.hits.first().map(|h| h.what.clone()) else { return false };
            let said = s.hits[0].title.ends_with("days") || s.hits[0].title.ends_with("tomorrow") || s.hits[0].title.ends_with("today");
            key(s, ENTER);
            said && s.open == Some(Panel::Home) && s.diary.chosen == Some(day)
        }),
        Wait(900),
        Shot("a19-that-day"),
        Now(|s| s.show(None)),
        Wait(600),
        Part("light"),
        Now(|s| lit(s, false)),
        Wait(900),
        Now(|s| open(s, "shut down")),
        Wait(600),
        Check("in light as well", |s| {
            choose(s, Verb::Do(Deed::ShutDown));
            key(s, ENTER);
            s.armed.as_ref().is_some_and(|a| a.0 == Id::Off)
        }),
        Wait(500),
        Shot("a20-light-asks"),
        Now(|s| open(s, "bluetooth")),
        Wait(600),
        Shot("a21-light-switch"),
        Now(|s| {
            s.show(None);
            lit(s, true);
        }),
        Wait(900),
        Part("the list of shortcuts"),
        Now(|s| {
            s.show(Some(Panel::Sheet));
            typed(s, "win + s");
        }),
        Wait(900),
        Shot("a22-sheet-found"),
        Check("a plus with room around it only joins the keys", |s| found(s) > 0),
        Check("Escape empties the field of the list first", |s| {
            key(s, ESCAPE);
            s.open == Some(Panel::Sheet) && s.sheet.query.is_empty()
        }),
        Check("and then closes it", |s| {
            key(s, ESCAPE);
            s.open.is_none()
        }),
        Wait(600),
    ];
    // The rows stand beside a dock on every side.
    let sides: [(fn(&mut Shell), &'static str); 3] =
        [(|s| s.set(Opt::DockSide, 2), "a23-dock-left"), (|s| s.set(Opt::DockSide, 3), "a24-dock-right"), (|s| s.set(Opt::DockSide, 4), "a25-dock-top")];
    steps.push(Part("at every side"));
    for (side, shot) in sides {
        steps.extend([Now(side), Wait(900), Now(|s| open(s, "do not disturb")), Wait(800), Shot(shot), Now(|s| s.show(None)), Wait(500)]);
    }
    steps.extend([Now(as_made), Wait(500)]);
    steps
}
