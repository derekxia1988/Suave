//! Keys in every field and list, and messages that come seldom: a file that is held, a calendar that does not answer, what a notification of our
//! own leads to. Nothing is said to Windows here.
use super::Do::*;
use super::*;
use crate::agenda::Fetched;
use crate::base::date::Date;
use crate::planner;
use crate::shell::items;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

fn date(s: &Shell) -> Option<Date> {
    s.diary.other.or(s.diary.chosen)
}
fn day(s: &mut Shell, k: VIRTUAL_KEY, shift: bool) -> Option<Date> {
    s.diary_key(k, false, shift);
    date(s)
}
fn from(source: &str) -> Toast {
    Toast { source: source.into(), ..note(0, "A word", "of our own") }
}
/// The same keys in any field that holds "one two three".
fn field(press: &mut dyn FnMut(VIRTUAL_KEY, bool, bool), text: &mut dyn FnMut() -> String) -> bool {
    press(VK_BACK, false, false);
    let a = text() == "one two thre";
    press(VK_BACK, true, false);
    let b = text().trim_end() == "one two";
    press(VK_HOME, false, false);
    press(VK_DELETE, false, false);
    let c = text().trim_end() == "ne two";
    press(VK_DELETE, true, false);
    let d = text().trim() == "two";
    press(VK_END, false, false);
    press(VK_LEFT, true, false);
    press(VK_RIGHT, true, false);
    press(VK_LEFT, false, false);
    press(VK_RIGHT, false, false);
    press(VK_LEFT, true, true);
    press(VK_BACK, false, false);
    let e = text().trim().is_empty();
    if !(a && b && c && d && e) {
        println!("the field: {a} {b} {c} {d} {e}, {:?}", text());
    }
    a && b && c && d && e
}

pub fn steps() -> Vec<Do> {
    vec![
        Round("keys"),
        Until(|s| !s.apps.apps.is_empty()),
        Now(|s| {
            as_made(s);
            lit(s, true);
        }),
        Dress("dusk"),
        Wait(1000),
        Part("keys"),
        Now(|s| s.show(Some(Panel::Start))),
        Wait(500),
        Check("the grid is walked by the arrows", |s| {
            let wide = s.columns();
            [(VK_DOWN, 0), (VK_RIGHT, 1), (VK_DOWN, 1 + wide), (VK_LEFT, wide), (VK_UP, 0), (VK_TAB, 1)].into_iter().all(|(k, at)| {
                key(s, k.0);
                s.sel == Some(at)
            })
        }),
        Check("far down it scrolls along", |s| {
            (0..12).for_each(|_| key(s, VK_DOWN.0));
            s.hits.len() < 60 || s.scroll.goal > 0.0
        }),
        Check("the field of the search takes every key", |s| {
            ask(s, "one two three");
            let s = std::cell::RefCell::new(s);
            field(&mut |k, ctrl, shift| s.borrow_mut().start_key(k, ctrl, shift), &mut || s.borrow().query.text.clone())
        }),
        Now(|s| s.show(None)),
        Wait(400),
        Now(|s| s.show(Some(Panel::Home))),
        Wait(600),
        Check("tab turns the pages of the home panel", |s| {
            s.turn_page(planner::MONTH);
            [(false, planner::TODO), (false, planner::TIMER), (false, planner::MONTH), (true, planner::TIMER)].into_iter().all(|(shift, page)| {
                s.planner_key(VK_TAB, false, shift);
                s.planner.page == page
            })
        }),
        Check("minutes are typed, and taken back", |s| {
            "25".chars().for_each(|c| s.planner_type(c));
            let some = s.planner.set == 25 * 60;
            "07".chars().for_each(|c| s.planner_type(c));
            // No more than three figures.
            let more = s.planner.set == 250 * 60;
            s.planner_key(VK_BACK, false, false);
            some && more && s.planner.set == 25 * 60
        }),
        Check("and the last one taken back leaves the length from before", |s| {
            s.planner_key(VK_BACK, false, false);
            s.planner_key(VK_BACK, false, false);
            s.planner.set = 5 * 60;
            s.planner_type('2');
            let two = s.planner.set == 2 * 60;
            s.planner_key(VK_BACK, false, false);
            two && s.planner.set == 5 * 60
        }),
        Check("the arrows change them", |s| {
            let was = s.planner.set;
            s.planner_key(VK_UP, false, false);
            let up = s.planner.set;
            s.planner_key(VK_DOWN, false, false);
            up > was && s.planner.set == was
        }),
        Check("left and right go to the stopwatch and back", |s| {
            s.planner_key(VK_RIGHT, false, false);
            let there = s.planner.stop;
            s.planner_key(VK_LEFT, false, false);
            there && !s.planner.stop
        }),
        Check("the stopwatch is started once", |s| {
            s.start_stopwatch();
            s.start_stopwatch();
            let runs = s.planner.stop && s.planner.watch.running();
            s.planner_key(VK_SPACE, false, false);
            let stands = !s.planner.watch.running();
            s.planner_key(VK_LEFT, false, false);
            runs && stands
        }),
        Check("the field of the list takes every key", |s| {
            s.turn_page(planner::TODO);
            "one two three".chars().for_each(|c| s.planner_type(c));
            let s = std::cell::RefCell::new(s);
            field(&mut |k, ctrl, shift| s.borrow_mut().planner_key(k, ctrl, shift), &mut || s.borrow().planner.field.text.clone())
        }),
        Now(|s| s.turn_page(planner::MONTH)),
        Wait(500),
        Check("the arrows go from day to day", |s| {
            let today = s.today();
            day(s, VK_RETURN, false) == Some(today)
                && day(s, VK_RIGHT, false) == Some(today.plus(1))
                && day(s, VK_DOWN, false) == Some(today.plus(8))
                && day(s, VK_LEFT, false) == Some(today.plus(7))
                && day(s, VK_UP, false) == Some(today)
        }),
        Check("with shift they pull a span, over the end of the month too", |s| {
            let today = s.today();
            (0..5).for_each(|_| _ = day(s, VK_DOWN, true));
            let far = date(s) == Some(today.plus(35)) && s.diary.span().is_some();
            s.message(Msg::Key(Key::Search));
            s.show(Some(Panel::Home));
            far
        }),
        Now(|s| {
            s.diary_escape();
            s.diary_escape();
        }),
        Check("a page up is a month, on the last day where there is no such day", |s| {
            s.choose_day(Date::new(2027, 3, 31).unwrap());
            let before = day(s, VK_PRIOR, false) == Date::new(2027, 2, 28);
            before && day(s, VK_NEXT, false) == Date::new(2027, 3, 28)
        }),
        Check("the field of the calendar takes every key", |s| {
            let today = s.today();
            s.choose_day(today);
            "one two three".chars().for_each(|c| s.diary_type(c));
            let s = std::cell::RefCell::new(s);
            field(&mut |k, ctrl, shift| s.borrow_mut().diary_key(k, ctrl, shift), &mut || s.borrow().diary.field.text.clone())
        }),
        Check("the wheel turns months", |s| {
            let was = s.month;
            s.diary_wheel(-2);
            s.month == was + 2
        }),
        Check("among the months the arrows go on, and enter takes one", |s| {
            s.diary_key(VK_HOME, false, false);
            s.zoom_to(1);
            let was = s.month;
            let moved: Vec<i32> = [VK_RIGHT, VK_DOWN, VK_NEXT, VK_LEFT, VK_UP, VK_PRIOR]
                .into_iter()
                .map(|k| {
                    s.diary_key(k, false, false);
                    s.month - was
                })
                .collect();
            s.diary_key(VK_RETURN, false, false);
            moved == [1, 4, 16, 15, 12, 0] && s.diary.level == 0
        }),
        Check("and among the years", |s| {
            s.zoom_to(2);
            let was = s.month;
            s.diary_key(VK_RIGHT, false, false);
            let on = s.month - was;
            s.diary_key(VK_RETURN, false, false);
            let level = s.diary.level;
            s.diary_key(VK_HOME, false, false);
            on == 12 && level == 1
        }),
        Now(|s| {
            s.zoom_to(0);
            s.show(None);
        }),
        Wait(500),
        Part("messages"),
        Check("a list that cannot be written is said after some tries", |s| {
            s.whole.now = None;
            for _ in 0..5 {
                s.list_unwritten();
            }
            let quiet = s.whole.now.is_none();
            s.list_unwritten();
            quiet && s.whole.now.as_ref().is_some_and(|n| n.0.source == planner::LISTED)
        }),
        Check("so is a calendar", |s| {
            s.whole.now = None;
            (0..5).for_each(|_| s.diary_unwritten());
            let quiet = s.whole.now.is_none();
            s.diary_unwritten();
            quiet && s.whole.now.as_ref().is_some_and(|n| n.0.source == crate::agenda::ADDED)
        }),
        Wait(600),
        Check("a click on the word about the list leads to it", |s| {
            s.answer(&from(planner::LISTED));
            s.open == Some(Panel::Home) && s.planner.page == planner::TODO
        }),
        Check("on that about a low battery to the page about power", |s| {
            s.answer(&from(items::RUNNING_LOW));
            s.open == Some(Panel::Quick) && s.page == Page::Power
        }),
        Check("on that about the calendar to the calendar", |s| {
            s.answer(&from(crate::agenda::ADDED));
            s.open == Some(Panel::Home) && s.planner.page == planner::MONTH
        }),
        Check("on a reminder to its day", |s| {
            let to = s.today().plus(40);
            s.answer(&from(&format!("{}{}", crate::agenda::REMIND, to.number())));
            s.diary.chosen == Some(to)
        }),
        Check("and one that leads nowhere does nothing", |s| {
            s.show(None);
            s.answer(&from("suave:nothing"));
            s.answer(&from(""));
            s.open.is_none()
        }),
        Check("tiling on and off is said", |s| {
            s.whole.now = None;
            s.say_tiled(true);
            let on = s.whole.now.as_ref().is_some_and(|n| n.0.title == "Windows tile");
            s.say_tiled(false);
            on && s.whole.now.as_ref().is_some_and(|n| n.0.title == "Windows stand freely")
        }),
        Check("but not over a reminder", |s| {
            s.whole.now = Some((from(planner::RANG), Instant::now() + Duration::from_secs(5)));
            s.say_tiled(true);
            let stays = s.whole.now.as_ref().is_some_and(|n| n.0.source == planner::RANG);
            s.whole.now = None;
            stays
        }),
        Part("calendars of others"),
        Check("an address that is none is refused, and why is said", |s| {
            let n = s.diary.feeds.len();
            s.add_feed("not an address");
            s.diary.feeds.len() == n && s.diary.said.is_some()
        }),
        Check("one is added once", |s| {
            let n = s.diary.feeds.len();
            s.add_feed("https://example.org/one.ics");
            let once = s.diary.feeds.len();
            s.add_feed("https://example.org/one.ics");
            once == n + 1 && s.diary.feeds.len() == once && s.diary.said == Some("That calendar is there already")
        }),
        Check("one that does not answer says so, and its answer is known", |s| {
            let Some(source) = s.diary.feeds.last().map(|f| f.source.clone()) else { return false };
            s.diary_fetched(Fetched { source: source.clone(), got: Err("Nobody answers") });
            let wrong = s.diary.feeds.last().is_some_and(|f| f.failed == Some("Nobody answers") && !f.fetching);
            let cal = crate::base::ical::parse(b"BEGIN:VCALENDAR\r\nX-WR-CALNAME:Of the club\r\nEND:VCALENDAR\r\n").map(std::sync::Arc::new);
            let Some(cal) = cal else { return false };
            s.diary_fetched(Fetched { source, got: Ok(cal) });
            wrong && s.diary.feeds.last().is_some_and(|f| f.failed.is_none() && f.name == "Of the club")
        }),
        Check("there is no room without end", |s| {
            (0..80).for_each(|k| s.add_feed(&format!("https://example.org/{k}.ics")));
            s.diary.said == Some("No room for more calendars")
        }),
        Check("choosing no file changes nothing", |s| {
            let n = s.diary.feeds.len();
            s.file_chosen(None);
            s.diary.feeds.len() == n && s.page == Page::Calendar
        }),
        Now(|s| s.show(None)),
        Wait(500),
        Part("panels by key"),
        Check("each key opens its panel", |s| {
            let all =
                [(Key::Quick, Panel::Quick), (Key::Search, Panel::Start), (Key::Sheet, Panel::Sheet), (Key::News, Panel::Quick), (Key::Win, Panel::Start), (Key::Menu, Panel::Bar)];
            all.into_iter().all(|(k, p)| {
                s.on_key(k);
                s.open == Some(p)
            })
        }),
        Check("and the menu closes with its own", |s| {
            s.on_key(Key::Menu);
            s.open.is_none()
        }),
        Check("a change of the settings by another head is taken over", |s| {
            let was = s.prefs.clone();
            let mut new = was.clone();
            new.stays += 1.0;
            s.message(Msg::Prefs(Box::new((was.clone(), new.clone()))));
            let there = s.prefs.stays == new.stays;
            s.message(Msg::Prefs(Box::new((new, was))));
            there
        }),
        Wait(400),
    ]
}
