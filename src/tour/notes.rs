//! Notifications in stacks, pulled away, and waiting for the hand that is on them.
use super::Do::*;
use super::*;

fn from(id: u32, app: &str, title: &str) -> Toast {
    let body = "A short text that says what it is about, and then some more.".into();
    Toast { id, app: app.into(), source: String::new(), title: title.into(), body, icon: None, at: crate::os::now() - i64::from(id) * 200 }
}
fn some() -> Vec<Toast> {
    let all = [
        (11, "Messages", "Ana"),
        (12, "Mail", "The ferry times"),
        (13, "Messages", "Sunday"),
        (14, "Mail", "Your booking"),
        (15, "Messages", "Ana"),
        (16, "Weather", "Rain from noon"),
    ];
    all.map(|(id, app, title)| from(id, app, title)).to_vec()
}
fn told(s: &mut Shell, all: Vec<Toast>) {
    s.message(Msg::Toast(Event::All(all)));
}
fn stack(app: &str) -> Id {
    Id::Stack(app.into())
}
fn here(s: &Shell, id: &Id) -> bool {
    s.spots.iter().any(|p| p.0 == *id)
}
fn rest_at(s: &mut Shell, id: Id) -> bool {
    let Some(at) = s.spots.iter().rev().find(|p| p.0 == id).map(|p| p.1.middle()) else { return false };
    hand(s, Ev::Move, at);
    true
}
/// Press on it, pull it this far to the side, and let go.
fn flick(s: &mut Shell, id: Id, by: f32) -> bool {
    let Some(at) = s.spots.iter().rev().find(|p| p.0 == id).map(|p| p.1.middle()) else { return false };
    let on = (at.0 - 40.0, at.1);
    hand(s, Ev::Move, on);
    hand(s, |x, y| Ev::Press(Button::Left, x, y), on);
    hand(s, Ev::Move, (on.0 + by / 2.0, on.1));
    hand(s, Ev::Move, (on.0 + by, on.1));
    hand(s, |x, y| Ev::Release(Button::Left, x, y), (on.0 + by, on.1));
    true
}
fn wheel_click(s: &mut Shell, id: Id) -> bool {
    let Some(at) = s.spots.iter().rev().find(|p| p.0 == id).map(|p| p.1.middle()) else { return false };
    hand(s, Ev::Move, at);
    hand(s, |x, y| Ev::Press(Button::Middle, x, y), at);
    hand(s, |x, y| Ev::Release(Button::Middle, x, y), at);
    true
}
fn ids(s: &Shell) -> Vec<u32> {
    s.whole.news.iter().map(|t| t.id).collect()
}
/// The hand goes to the middle of the screen, where nothing is.
fn away(s: &mut Shell) {
    hand(s, Ev::Move, (s.g.w / 2.0, s.g.h / 2.0));
}
/// Where the second stack stood when the hand came.
static STOOD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
fn mail_at(s: &Shell) -> isize {
    s.spots.iter().find(|p| p.0 == stack("Mail")).map_or(-1, |p| p.1.y.round() as isize)
}

pub fn steps() -> Vec<Do> {
    vec![
        Round("notes"),
        Until(|s| !s.apps.apps.is_empty()),
        Wait(1200),
        Part("stacks"),
        Now(|s| {
            as_made(s);
            lit(s, true);
            told(s, some());
        }),
        Wait(300),
        Now(|s| s.quick(Page::News)),
        Wait(1100),
        Shot("n-01-stacks"),
        Check("the list is as deep as it says", roomy),
        Check("the newest of each app is on top, the others under it", |s| {
            here(s, &stack("Messages")) && here(s, &stack("Mail")) && here(s, &Id::Note(16)) && !here(s, &Id::Note(13))
        }),
        Check("the stack can be pointed at", |s| rest_at(s, stack("Messages"))),
        Wait(600),
        Shot("n-02-stack-pointed"),
        Now(|s| {
            STOOD.store(mail_at(s), Relaxed);
            let mut all = vec![from(2, "Calendar", "Dentist at three")];
            all.extend(s.whole.news.clone());
            told(s, all);
        }),
        Wait(600),
        Check("what comes while the hand is on the list waits", |s| mail_at(s) == STOOD.load(Relaxed) && !here(s, &Id::Note(2))),
        Now(away),
        Wait(700),
        Check("once the hand has left, it is there", |s| here(s, &Id::Note(2))),
        Check("a click spreads a stack", |s| s.poke(&stack("Messages"))),
        Wait(70),
        Shot("n-03-spreading"),
        Wait(900),
        Shot("n-04-spread"),
        Check("every one of it can be clicked", |s| [11, 13, 15].iter().all(|n| here(s, &Id::Note(*n)))),
        Check("spread out, the list is as deep as it says", roomy),
        Check("one of them can be pointed at", |s| rest_at(s, Id::Note(13))),
        Wait(500),
        Shot("n-05-spread-pointed"),
        Check("it gathers up again", |s| s.poke(&Id::StackLess("Messages".into()))),
        Wait(70),
        Shot("n-06-gathering"),
        Wait(900),
        Check("as it was", |s| !here(s, &Id::Note(13)) && here(s, &stack("Messages"))),
        Check("a card can be pulled a little", |s| flick(s, Id::Note(16), 50.0)),
        Wait(900),
        Check("and comes back", |s| ids(s).contains(&16) && s.whole.flick.is_none() && s.open == Some(Panel::Quick)),
        Check("or far", |s| flick(s, Id::Note(16), -180.0)),
        Wait(60),
        Shot("n-07-flying"),
        Wait(900),
        Check("and is gone", |s| !ids(s).contains(&16)),
        Check("the middle button takes a whole stack", |s| wheel_click(s, stack("Mail"))),
        Wait(1100),
        Check("all of that app", |s| !ids(s).iter().any(|n| [12, 14].contains(n))),
        Check("the cross of a stack does too", |s| s.poke(&Id::StackOff("Messages".into()))),
        Wait(900),
        Check("only the others are left", |s| ids(s) == [2]),
        Shot("n-08-after"),
        Now(|s| {
            away(s);
            s.prefs.group_news = false;
            told(s, some());
            s.settle();
        }),
        Wait(900),
        Check("without groups each stands alone", |s| here(s, &Id::Note(13)) && !s.spots.iter().any(|p| matches!(p.0, Id::Stack(_)))),
        Check("and the list is as deep as it says", roomy),
        Shot("n-09-alone"),
        Now(|s| {
            s.prefs.group_news = true;
            away(s);
            s.show(None);
        }),
        Wait(600),
        Now(|s| {
            lit(s, false);
            set_glass(s, true);
            told(s, some());
            s.quick(Page::News);
        }),
        Wait(1500),
        Shot("n-10-light-glass"),
        Check("spread on glass", |s| s.poke(&stack("Messages"))),
        Wait(90),
        Shot("n-11-light-glass-spreading"),
        Wait(900),
        Shot("n-12-light-glass-spread"),
        Now(|s| {
            s.show(None);
            set_glass(s, false);
            lit(s, true);
        }),
        Wait(600),
        Part("banner"),
        Now(|s| s.message(Msg::Toast(Event::New(from(30, "Messages", "Ana"))))),
        Wait(900),
        Check("the one that has come can be pointed at", |s| rest_at(s, Id::News)),
        Wait(400),
        Shot("n-13-banner-pointed"),
        Now(|s| s.message(Msg::Toast(Event::New(from(31, "Mail", "The ferry times"))))),
        Wait(600),
        Check("another one waits behind it", |s| s.whole.now.as_ref().is_some_and(|n| n.0.id == 30) && s.whole.next.as_ref().is_some_and(|n| n.id == 31)),
        Check("pulled away", |s| flick(s, Id::News, 220.0)),
        Wait(70),
        Shot("n-14-banner-flying"),
        Wait(1200),
        Check("the one that waited comes", |s| s.whole.now.as_ref().is_some_and(|n| n.0.id == 31)),
        Now(away),
        Wait(400),
        Check("the middle button puts that one away", |s| wheel_click(s, Id::News)),
        Wait(90),
        Shot("n-15-banner-leaving"),
        Wait(900),
        Check("nothing hangs there, and nothing is left behind", |s| s.whole.now.is_none() && s.news_in.x == 0.0),
    ]
}
