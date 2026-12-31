//! Two screens, each with a head: whether the second one knows everything, whether what is done there arrives here and the other way round,
//! and whether it goes and comes back. With SUAVE_HEADS, and SUAVE_HOME in an empty folder.
use super::*;
use crate::base::date::Date;

/// Ask another head something, and wait for the answer. None: there is none, or it does not answer.
fn beside<T: Send + 'static>(s: &Shell, f: impl FnOnce(&mut Shell) -> T + Send + 'static) -> Option<T> {
    let n = s.sys.heads().there().into_iter().find(|n| *n != 0)?;
    let (tx, rx) = std::sync::mpsc::channel();
    s.sys.heads().one(n, Msg::Do(Box::new(move |s| _ = tx.send(f(s)))));
    rx.recv_timeout(Duration::from_secs(3)).ok()
}
fn there(f: fn(&mut Shell)) -> impl Fn(&mut Shell) {
    move |s| _ = beside(s, f)
}
fn two(s: &Shell) -> bool {
    s.sys.heads().there().len() == 2
}
fn tasks(s: &mut Shell) -> Vec<String> {
    let mut all: Vec<String> = s.planner.list.tasks.iter().map(|t| t.text.clone()).collect();
    all.sort();
    all
}
fn events(s: &mut Shell) -> Vec<String> {
    let mut all: Vec<String> = s.diary.book.entries().map(|e| e.title.clone()).collect();
    all.sort();
    all
}
fn event(s: &mut Shell, title: &str) {
    s.choose_day(Date::of(s.now).plus(3));
    s.add_event(title);
}
fn file(name: &str, all: &[String]) -> bool {
    std::fs::read_to_string(crate::os::home().join(name)).is_ok_and(|t| all.iter().all(|k| t.contains(k.as_str())))
}
/// As if somebody had pulled the cable, or put it back.
fn unplug(s: &mut Shell, out: bool) {
    crate::os::ALONE.store(out, std::sync::atomic::Ordering::SeqCst);
    if let Some(n) = s.sys.heads().there().get(1) {
        s.sys.heads().one(*n, Msg::Do(Box::new(|b| b.event(crate::win::Ev::Display))));
    }
    s.event(crate::win::Ev::Display);
}
/// Is this the same on both?
macro_rules! alike {
    ($s:ident, |$b:ident| $what:expr) => {{
        let here = {
            let $b: &mut Shell = $s;
            $what
        };
        beside($s, |$b: &mut Shell| $what) == Some(here)
    }};
}
pub(super) fn heads() -> Vec<Do> {
    vec![
        Round("heads"),
        Until(|s| !s.apps.apps.is_empty() && two(s)),
        Now(|s| {
            as_made(s);
            lined_up(s);
        }),
        Wait(1500),
        Check("the other screen has a head", |s| two(s)),
        Check("it is as large as its screen, and stands on it", |s| {
            let other = crate::os::screens().into_iter().nth(1);
            // Less what a Suave that is installed here has taken for its own bar.
            let room = other.as_ref().and_then(|o| crate::os::room(o.id));
            other.zip(room).is_some_and(|(o, r)| {
                beside(s, |b| (b.g.w, b.g.h, b.monitor.id))
                    .is_some_and(|b| b == (r.2 as f32 / o.scale, r.3 as f32 / o.scale, o.id) || b == (o.w as f32 / o.scale, o.h as f32 / o.scale, o.id))
            })
        }),
        Check("only one of us leads", |s| s.leads() && beside(s, |b| b.leads()) == Some(false)),
        Check("it knows the apps and the pins", |s| alike!(s, |b| (b.apps.apps.len(), b.own_pins()))),
        Check("and the colour of the wallpaper", |s| alike!(s, |b| (b.hue, b.dark))),
        Now(|s| there(|b| b.set(Opt::Seconds, 0))(s)),
        Wait(400),
        Check("a setting changed there counts here", |s| s.prefs.seconds && alike!(s, |b| b.prefs.clone())),
        Now(|s| s.set(Opt::Shape, 3)),
        Wait(900),
        Check("and the other way round", |s| alike!(s, |b| b.prefs.clone())),
        Now(|s| there(|b| b.slide_to(Opt::Vivid, 0.8))(s)),
        Now(|s| s.slide_to(Opt::Clear, 0.3)),
        Wait(1200),
        Check("two changed at the same moment end up alike", |s| alike!(s, |b| b.prefs.clone())),
        Now(|s| {
            there(|b| {
                let last = b.apps.apps.last().map(|a| a.id.clone()).unwrap_or_default();
                b.pin(&last, true);
            })(s)
        }),
        Wait(400),
        Check("a pin made there is here as well", |s| s.apps.apps.last().is_some_and(|a| s.pinned(&a.id)) && alike!(s, |b| b.own_pins())),
        // Nothing of the lists may be lost.
        Now(|s| _ = s.add_task("one, here")),
        Wait(900),
        Now(|s| there(|b| b.show(Some(Panel::Home)))(s)),
        Wait(900),
        Check("what is to be done is known there", |s| beside(s, tasks) == Some(vec!["one, here".into()])),
        Now(|s| {
            s.sys.heads().one(s.sys.heads().there()[1], Msg::Do(Box::new(|b| _ = b.add_task("two, there"))));
            s.add_task("three, here at the same moment");
        }),
        Wait(2000),
        Check("what was added on both at once is on both", |s| tasks(s).len() == 3 && alike!(s, |b| tasks(b))),
        Check("and in the file", |s| file("todo.txt", &tasks(s))),
        // Many at once, with some ticked and some taken away in between, on both.
        Now(|s| {
            let n = s.sys.heads().there()[1];
            for i in 0..12 {
                s.sys.heads().one(
                    n,
                    Msg::Do(Box::new(move |b| {
                        b.add_task(&format!("there {i}"));
                        if i % 3 == 2 {
                            let k = b.planner.list.tasks.iter().find(|t| t.text == format!("there {}", i - 1)).map(|t| t.key).unwrap_or(0);
                            b.planner.list.toggle(k);
                            b.list_changed();
                        }
                    })),
                );
                s.add_task(&format!("here {i}"));
                if i % 4 == 3 {
                    let k = s.planner.list.tasks.iter().find(|t| t.text == format!("here {}", i - 2)).map(|t| t.key).unwrap_or(0);
                    s.planner.list.take(|t| t.key == k);
                    s.list_changed();
                }
                std::thread::sleep(Duration::from_millis(7));
            }
        }),
        Wait(2500),
        Check("a storm of changes on both: nothing is lost, nothing comes back, nothing is there twice", |s| {
            let all = tasks(s);
            let n = |p: &str| all.iter().filter(|t| t.starts_with(p)).count();
            let done = s.planner.list.tasks.iter().filter(|t| t.done).count();
            // Of twelve there four are ticked, and of twelve here three are gone.
            let right = n("there ") == 12 && n("here ") == 9 && done == 4 && all.windows(2).all(|w| w[0] != w[1]);
            if !right || !alike!(s, |b| tasks(b)) {
                println!("here {all:?} done {done}, there {:?}", beside(s, tasks));
            }
            right && alike!(s, |b| (tasks(b), b.planner.list.tasks.iter().filter(|t| t.done).count()))
        }),
        Check("and all of it is in the file", |s| file("todo.txt", &tasks(s))),
        Now(|s| {
            s.sys.heads().one(s.sys.heads().there()[1], Msg::Do(Box::new(|b| event(b, "tea there"))));
            event(s, "lunch here");
        }),
        Wait(2600),
        Check("so are one's own events", |s| events(s) == ["lunch here", "tea there"] && alike!(s, |b| events(b))),
        Check("and they are in their file", |s| file("agenda.txt", &events(s))),
        Now(|s| there(|b| b.start_timer(90))(s)),
        Wait(500),
        Check("a timer started there runs here", |s| s.planner.timer.is_some_and(|t| t.running()) && alike!(s, |b| b.planner.timer)),
        Now(|s| {
            s.planner.timer = None;
            s.touch();
        }),
        Wait(500),
        Check("and taken away here it is gone there", |s| beside(s, |b| b.planner.timer.is_none()) == Some(true)),
        Now(|s| there(|b| b.show(None))(s)),
        Now(|s| there(|b| b.start_timer(1))(s)),
        Wait(1700),
        Check("a timer that runs out rings on the main screen, whoever sees it first", |s| {
            s.planner.rung == 1 && s.planner.timer.is_some_and(|t| t.done(Instant::now())) && s.whole.now.is_some()
        }),
        Now(|s| there(|b| b.show(Some(Panel::Home)))(s)),
        Wait(500),
        Check("and is quiet as soon as somebody looks at it on the other one", |s| s.whole.now.is_none() && s.planner_due(Instant::now()).next().is_none()),
        Now(|s| there(|b| b.show(None))(s)),
        Wait(600),
        Check("then it is gone on both", |s| s.planner.timer.is_none() && beside(s, |b| b.planner.timer.is_none()) == Some(true)),
        Now(|s| _ = s.sys.heads().one(s.sys.heads().there()[1], Msg::Key(crate::os::keys::Key::Quick))),
        Wait(900),
        Check("a key for that screen opens it there, and not here", |s| s.open.is_none() && beside(s, |b| b.open) == Some(Some(Panel::Quick))),
        Now(|s| there(|b| b.show(None))(s)),
        // A notification that somebody watches coming in on one screen is unread on none.
        Now(|s| there(|b| b.quick(Page::News))(s)),
        Wait(600),
        Now(|s| {
            let t = crate::os::toast::Toast { id: 9001, app: "Mail".into(), source: "a mail".into(), title: "Ana".into(), body: "Lunch?".into(), icon: None, at: crate::os::now() };
            s.on_toast(crate::os::toast::Event::New(t));
        }),
        Wait(600),
        Check("seen coming in there, it is unread here as well as there", |s| s.whole.unseen == 0 && beside(s, |b| b.whole.unseen) == Some(0)),
        Now(|s| there(|b| b.newer_click())(s)),
        Wait(500),
        Check("the other screen's button for a newer version is pressed by the main one, and both show it", |s| {
            s.newer.step == crate::newer::Step::Looking && alike!(s, |b| b.newer.step.clone())
        }),
        Now(|s| s.on_newer(crate::newer::Step::Newest, false)),
        Wait(500),
        Check("and what comes of it", |s| alike!(s, |b| b.newer.step.clone())),
        Now(|s| there(|b| b.show(None))(s)),
        Wait(400),
        Now(|s| {
            there(|b| _ = b.add_task("four, on the way out"))(s);
            s.set(Opt::Screens, 1);
        }),
        Wait(1800),
        Check("told so, it goes", |s| s.sys.heads().there() == [0]),
        Check("and what was said there last is not lost", |s| tasks(s).iter().any(|t| t == "four, on the way out")),
        Now(|s| s.set(Opt::Screens, 0)),
        Until(two),
        Wait(2000),
        Check("and it comes back as if it had never been away", |s| alike!(s, |b| (b.apps.apps.len(), b.own_pins(), b.prefs.clone(), b.bar_in.x > 0.9))),
        // Chosen, and chosen otherwise before the first has happened.
        Now(|s| s.set(Opt::Screens, 1)),
        Wait(250),
        Now(|s| s.set(Opt::Screens, 0)),
        Wait(2600),
        Check("changed twice in a moment, the last word counts", |s| two(s) && beside(s, |b| b.bar_in.x > 0.9) == Some(true)),
        // The other screen is unplugged. Both hear of it from Windows, in any order.
        Now(|s| {
            there(|b| _ = b.add_task("five, unplugged"))(s);
            // The weather is chosen while there is one screen.
            let was = s.prefs.clone();
            (s.prefs.weather, s.prefs.town) = (true, "Lisbon".into());
            s.apply(&was);
            super::sky::tell(s, 2, 18.0);
            unplug(s, true);
        }),
        Wait(1800),
        Check("without its screen it goes", |s| s.sys.heads().there() == [0] && !s.many),
        Check("and what was said there last is here", |s| tasks(s).iter().any(|t| t == "five, unplugged")),
        Check("the bar of the main screen has not moved", |s| s.bar_in.x == 1.0 && !s.bar_in.moving()),
        Now(|s| unplug(s, false)),
        Until(two),
        Wait(1800),
        Check("plugged in again, it is back", |s| alike!(s, |b| (b.own_pins(), b.prefs.clone()))),
        Check("it knows the town and the weather there", |s| s.weather.known().is_some() && alike!(s, |b| (b.weather.spot.clone(), b.weather.degrees()))),
        Check("ten times in a row", |s| {
            for _ in 0..10 {
                unplug(s, true);
                unplug(s, false);
            }
            true
        }),
        Wait(3000),
        Check("and there is one head for each screen", |s| two(s) && beside(s, |b| b.bar_in.x > 0.9) == Some(true)),
        Shot("heads-main"),
        Now(|s| there(|b| b.show(Some(Panel::Home)))(s)),
        Wait(1200),
        Now(|s| {
            let dir = std::env::args().skip_while(|a| a != "--tour").nth(1).unwrap_or_default();
            beside(s, move |b| b.copy().is_ok_and(|p| crate::os::picture::save(&std::path::Path::new(&dir).join("heads-second.png"), &p).is_ok()));
        }),
        Check("both are still there", |s| two(s)),
    ]
}
