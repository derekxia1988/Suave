//! More in the bar: the ring of the graphics card, what goes over the network, and the weather, all made up. Nobody is asked anything.
use super::Do::*;
use super::*;
use crate::agenda::Typing;
use crate::base::weather::{self, Forecast};
use crate::os::gauges::Gauges;
use std::sync::Arc;

/// Two days as the service would tell them, from this hour on.
fn told(code: u8, warm: f32) -> Arc<Forecast> {
    let mut f = Forecast { ahead: 8 * 3600, ..Default::default() };
    let there = crate::shell::sky::greenwich() + f.ahead;
    f.now = weather::Now { warmth: warm, feels: warm + 3.0, damp: 74.0, wind: 12.0, code, day: true };
    let begin = there - there.rem_euclid(3600);
    f.hours = (0..30)
        .map(|k| {
            let wave = (k as f32 * 0.26).sin();
            weather::Hour { at: begin + k * 3600, warmth: warm + 4.0 * wave, code, wet: (0.5 - 0.6 * wave).clamp(0.0, 1.0), day: k < 9 }
        })
        .collect();
    let today = there - there.rem_euclid(86_400);
    f.days = (0..6)
        .map(|k| weather::Day { at: today + k * 86_400, code: [2, 80, 61, 95, 0, 3][k as usize], low: warm - 5.0 + (k % 3) as f32, high: warm + 2.0 + (k % 4) as f32 })
        .collect();
    Arc::new(f)
}
fn looked_up() -> Vec<crate::base::towns::Spot> {
    [("Springfield, Missouri", 37.2, -93.3), ("Springfield, Illinois", 39.8, -89.6), ("Springfield, Massachusetts", 42.1, -72.6)]
        .into_iter()
        .map(|(n, north, east)| crate::base::towns::Spot { name: n.into(), north, east })
        .collect()
}
fn type_in(s: &mut Shell, words: &str) {
    s.poke(&Id::TownField);
    words.chars().for_each(|c| s.event(Ev::Char(c)));
}
pub fn tell(s: &mut Shell, code: u8, warm: f32) {
    if let Some(at) = s.weather.spot.clone() {
        s.message(Msg::Weather(at, crate::shell::sky::greenwich(), Ok(told(code, warm))));
    }
}
fn change(s: &mut Shell, f: impl FnOnce(&mut crate::prefs::Prefs)) {
    let was = s.prefs.clone();
    f(&mut s.prefs);
    s.apply(&was);
}
fn page(s: &Shell) -> bool {
    s.open == Some(Panel::Quick) && s.page == Page::Weather
}
fn there(s: &Shell, id: Id) -> bool {
    s.spots.iter().any(|p| p.0 == id)
}

/// For the pictures of the project page.
pub fn show(s: &mut Shell) {
    change(s, |p| (p.graphics, p.traffic, p.weather, p.town) = (true, true, true, "Lisbon".into()));
    s.set(Opt::Degrees, 0);
    s.message(Msg::Gauges(Gauges { graphics: 0.35, down: 5.3e6, up: 81_000.0 }));
    s.quick(Page::Weather);
    tell(s, 2, 29.4);
}
pub fn show_over(s: &mut Shell) {
    change(s, |p| (p.graphics, p.traffic, p.weather, p.town) = (false, false, false, String::new()));
    s.show(None);
}

pub fn steps() -> Vec<Do> {
    let mut all = vec![
        Round("sky"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        Dress("tide"),
        Wait(1200),
        Part("sky"),
        Check("as it was made there is neither weather nor speed", |s| !there(s, Id::Weather) && !s.speed_on() && !s.ring_on(2)),
        Now(|s| change(s, |p| (p.graphics, p.traffic) = (true, true))),
        Now(|s| s.message(Msg::Gauges(Gauges { graphics: 0.62, down: 5.3e6, up: 81_000.0 }))),
        Wait(1200),
        Check("three rings, and what goes over the network", |s| s.ring_on(2) && s.speed_on() && s.used[2] == 62 && there(s, Id::Load)),
        Shot("a0-gauges"),
        Check("a new figure is painted by itself", |s| {
            s.message(Msg::Gauges(Gauges { graphics: 0.62, down: 9.9e6, up: 81_000.0 }));
            s.ringing > 0 && s.flowing.0 == 9.9e6
        }),
        Wait(600),
        Check("the same once more paints nothing", |s| {
            s.ringing = 0;
            s.message(Msg::Gauges(Gauges { graphics: 0.62, down: 9.9e6 + 1.0, up: 81_000.0 }));
            s.ringing == 0
        }),
        Check("the network alone is there too, and opens the page", |s| {
            change(s, |p| (p.meters, p.memory, p.graphics) = (false, false, false));
            s.speed_on()
        }),
        Wait(700),
        Shot("a1-speed-alone"),
        Check("a click leads to the resources", |s| s.poke(&Id::Load) && s.page == Page::Load),
        Now(|s| s.show(None)),
        Wait(600),
        Part("weather"),
        Now(|s| s.quick(Page::Bar)),
        Wait(900),
        Check("the settings are as deep as they say", roomy),
        Check("the weather turned on without a town asks for one", |s| {
            s.set(Opt::Weather, 0);
            page(s) && s.diary.typing == Some(Typing::Town)
        }),
        Wait(900),
        Check("the page without a town is as deep as it says", roomy),
        Check("back from there Escape closes at once", |s| {
            s.quick(Page::Main);
            s.event(Ev::Key(0x1b));
            let closed = s.open.is_none();
            s.quick(Page::Weather);
            closed && s.diary.typing == Some(Typing::Town)
        }),
        Wait(900),
        Shot("a2-no-town"),
        Now(|s| "lis".chars().for_each(|c| s.event(Ev::Char(c)))),
        Wait(700),
        Check("towns are offered while one types", |s| roomy(s) && s.weather.answers().iter().any(|a| a.name == "Lisbon") && there(s, Id::TownPick(0))),
        Shot("a3-offered"),
        Now(|s| "bon".chars().for_each(|c| s.event(Ev::Char(c)))),
        Now(|s| key(s, ENTER)),
        Wait(700),
        Check("enter takes the first", |s| s.prefs.town == "Lisbon" && s.weather.spot.as_ref().is_some_and(|p| (p.north, p.east) == (38.7, -9.1)) && s.diary.typing.is_none()),
        Check("before the answer the page says so", |s| roomy(s) && s.weather.known().is_none() && s.weather.degrees() == "\u{2013}\u{b0}"),
        Now(|s| s.set(Opt::Degrees, 0)),
        Now(|s| tell(s, 2, 29.4)),
        Wait(1200),
        Check("then it is as deep as it says", |s| roomy(s) && s.weather.degrees() == "29\u{b0}"),
        Shot("a4-weather"),
        Check("an answer about another town is none", |s| {
            let at = crate::base::towns::find("Berlin").unwrap();
            s.message(Msg::Weather(at, crate::shell::sky::greenwich(), Ok(told(71, -8.0))));
            s.weather.degrees() == "29\u{b0}"
        }),
        Check("one that did not come leaves what is known", |s| {
            let at = s.weather.spot.clone().unwrap();
            s.message(Msg::Weather(at, crate::shell::sky::greenwich(), Err("Could not be reached")));
            s.weather.degrees() == "29\u{b0}" && s.weather.failed.is_some()
        }),
        Now(|s| type_in(s, "York")),
        Wait(400),
        Check("one whose name is only a part of another is looked up", |s| {
            let offered = s.weather.answers().iter().any(|a| a.name == "New York");
            key(s, ENTER);
            let asked = matches!(&s.weather.sought, Some((t, None)) if t == "York");
            key(s, ENTER);
            offered && asked && s.prefs.town == "Lisbon"
        }),
        Now(|s| (0..4).for_each(|_| key(s, 0x08))),
        Now(|s| type_in(s, "Springfield I")),
        Wait(700),
        Check("a town that is not in the list can be looked up", |s| {
            roomy(s) && s.weather.answers().is_empty() && there(s, Id::TownSeek) && !matches!(&s.weather.sought, Some((t, _)) if t == "Springfield I")
        }),
        Shot("a4b-look-up"),
        Now(|s| key(s, ENTER)),
        Wait(400),
        Check("enter does that, and it says so", |s| roomy(s) && !there(s, Id::TownSeek) && matches!(&s.weather.sought, Some((t, None)) if t == "Springfield I")),
        Now(|s| s.message(Msg::Towns("Springfield".into(), Ok(vec![])))),
        Check("the answer to other words is none", |s| matches!(&s.weather.sought, Some((_, None)))),
        Now(|s| s.message(Msg::Towns("Springfield I".into(), Err("Could not be reached")))),
        Wait(500),
        Check("one that did not work can be tried again", |s| roomy(s) && there(s, Id::TownSeek)),
        Now(|s| s.message(Msg::Towns("Springfield I".into(), Ok(vec![])))),
        Wait(500),
        Check("none of that name is said", |s| roomy(s) && !there(s, Id::TownSeek) && s.weather.seek_line().is_some()),
        Shot("a4c-not-found"),
        Now(|s| s.message(Msg::Towns("Springfield I".into(), Ok(looked_up())))),
        Wait(700),
        Check("what was found is offered", |s| roomy(s) && there(s, Id::TownPick(2)) && !there(s, Id::TownSeek)),
        Shot("a4d-found"),
        Now(|s| s.event(Ev::Char('l'))),
        Wait(300),
        Check("other words are another question", |s| s.weather.answers().is_empty() && there(s, Id::TownSeek)),
        Now(|s| key(s, 0x08)),
        Wait(300),
        Check("one of them is chosen", |s| s.poke(&Id::TownPick(1))),
        Wait(700),
        Check("and kept with where it is", |s| {
            s.prefs.town == "Springfield, Illinois (39.8, -89.6)" && s.weather.spot.as_ref().is_some_and(|p| p.name == "Springfield, Illinois" && p.north == 39.8)
        }),
        Now(|s| tell(s, 2, 24.0)),
        Wait(700),
        Shot("a4e-chosen"),
        Now(|s| lit(s, false)),
        Now(|s| {
            s.clock24 = !s.clock24;
            s.set(Opt::Degrees, 1);
            tell(s, 95, 31.0);
        }),
        Wait(1200),
        Check("degrees can be counted the other way", |s| s.weather.degrees() == "88\u{b0}"),
        Shot("a5-light"),
        Now(|s| {
            s.set(Opt::Degrees, 0);
            s.clock24 = !s.clock24;
            lit(s, true);
            s.show(None);
        }),
        Wait(700),
        Check("in the bar it opens the page", |s| s.poke(&Id::Weather) && page(s)),
        Wait(500),
        Now(|s| s.show(None)),
        Now(|s| change(s, |p| (p.meters, p.memory, p.graphics, p.load_percent) = (true, true, true, true))),
        Wait(900),
        Shot("a6-everything"),
    ];
    // Each sky, side by side in the pictures that follow.
    for (n, code) in [0u8, 2, 3, 45, 53, 63, 73, 95].into_iter().enumerate() {
        let shot: &'static str = ["b0-clear", "b1-partly", "b2-cloudy", "b3-fog", "b4-drizzle", "b5-rain", "b6-snow", "b7-thunder"][n];
        let turn: fn(&mut Shell) = [
            |s: &mut Shell| tell(s, 0, 21.0),
            |s: &mut Shell| tell(s, 2, 21.0),
            |s: &mut Shell| tell(s, 3, 9.0),
            |s: &mut Shell| tell(s, 45, 4.0),
            |s: &mut Shell| tell(s, 53, 11.0),
            |s: &mut Shell| tell(s, 63, 14.0),
            |s: &mut Shell| tell(s, 73, -6.0),
            |s: &mut Shell| tell(s, 95, 24.0),
        ][n];
        let _ = code;
        all.extend([Now(turn), Wait(300), Shot(shot)]);
    }
    all.extend([
        Now(|s| s.set(Opt::Side, 2)),
        Wait(1500),
        Check("upright all of it is there as well", |s| there(s, Id::Weather) && s.speed_on() && s.ring_on(2)),
        Shot("c0-upright"),
        Now(|s| s.set(Opt::Side, 0)),
        Now(|s| change(s, |p| p.bar_shape = crate::prefs::BarShape::Islands)),
        Wait(1500),
        Shot("c1-islands"),
        Check("the weather goes with its switch", |s| {
            s.set(Opt::Weather, 0);
            s.weather.spot.is_none()
        }),
        Wait(700),
        Check("and is gone from the bar", |s| !there(s, Id::Weather)),
        Now(|s| {
            s.flowing = (9.9e6, 9.9e6);
            s.sys.closely(true);
            s.gauges_now();
        }),
        Until(|s| s.flowing.1 != 9.9e6),
        Check("the real computer is measured while the bar is seen", |s| s.flowing.0 >= 0.0 && s.sys.gauging()),
        Now(|s| change(s, |p| (p.graphics, p.traffic) = (false, false))),
        Wait(300),
        Check("and no longer when nothing of it is in the bar", |s| !s.sys.gauging()),
        Now(|s| s.sys.closely(false)),
        Now(as_made),
        Wait(700),
    ]);
    all
}
