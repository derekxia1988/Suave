//! What the search answers by itself, above the files and the web: an event or a task to be added, a timer, something to be
//! done ("lock", "wifi off"), a conversion, a sum, a day, the time in a city. The words are read in `base`; here the rows are
//! made, and what is chosen is done.
use super::*;
use crate::base::agenda as words;
use crate::base::units;
use crate::base::verbs::{self, Deed, Place, Switch, Verb};

impl Shell {
    /// In the order they are given; an app whose name fits what was typed goes before them.
    pub(super) fn asked_of_suave(&mut self, q: &str) -> Vec<Hit> {
        let mut out = vec![];
        let hit = |title: String, note: &str, what: What| Hit { title, note: note.into(), what };
        if let Some(text) = phrase::asked(q) {
            out.push(hit(self.event_words(text), "Calendar", What::Event(text.into())));
        }
        if let Some(text) = todo::asked(q) {
            out.push(hit(format!("Add to the list: {text}"), "To do", What::Todo(text.into())));
        }
        match clockwork::asked(q) {
            Some(clockwork::Asked::Timer(secs)) => out.push(hit(format!("Start a timer of {}", clockwork::spoken(secs)), "Timer", What::Timer(secs))),
            Some(clockwork::Asked::Stopwatch) => out.push(hit("Start the stopwatch".into(), "Timer", What::Stopwatch)),
            None => {}
        }
        if let Some(v) = verbs::asked(q).filter(|v| self.can_do(*v)) {
            let note = match v {
                Verb::Do(_) => "Action",
                Verb::Set(..) => "",
                Verb::Open(Place::News | Place::Load | Place::Net | Place::Blue | Place::Sound | Place::Power) => "Open",
                Verb::Open(_) => "Settings",
            };
            out.push(hit(v.name().into(), note, What::Verb(v)));
        }
        let comma = ways::decimal_comma();
        if let Some((v, unit)) = units::convert(q, comma) {
            out.push(hit(format!("{v} {unit}"), "Copy", What::Copy(v)));
        }
        let sum = sum::eval(q, comma).map(|v| sum::shown(v, comma));
        if let Some(s) = &sum {
            out.push(hit(s.clone(), "Copy", What::Copy(s.clone())));
        }
        // "3/4" is a sum before it is a day.
        if let Some(day) = phrase::day_asked(q, &self.when_today()).filter(|_| sum.is_none()) {
            let today = self.today();
            out.push(hit(format!("{}, {}", words::long_day(day, today), words::days_away(day, today)), "Calendar", What::Day(day)));
        }
        if let Some((title, at)) = verbs::city(q).and_then(|city| self.time_in(city)) {
            out.push(hit(title, "Copy", What::Time(at)));
        }
        out
    }
    /// What the clock shows there, in words and as it is copied. The list of zones is read when a city is first asked about,
    /// and the row comes with it.
    fn time_in(&mut self, city: &str) -> Option<(String, String)> {
        if self.diary.choices.is_empty() {
            if !std::mem::replace(&mut self.zones_coming, true) {
                self.sys.later_message("zones", || Msg::Zones(crate::os::zones::choices()));
            }
            return None;
        }
        let (key, name) = crate::os::zones::matching(&self.diary.choices, city, 1).pop()?;
        let here = self.now.div_euclid(60);
        let there = crate::os::zones::there(&mut self.diary.zones, &key, here)?;
        Some(verbs::clock_there(&name, here, there, self.clock24))
    }
    /// Something that was asked for has arrived; the answers are made anew, without taking away what is chosen.
    pub(super) fn answers_anew(&mut self) {
        if self.open == Some(Panel::Start) && !self.grid {
            let q = self.query.text.trim().to_string();
            self.keeping(|s| s.rank(&q));
            self.dirty = true;
            self.settle();
        }
    }
    fn can_do(&mut self, v: Verb) -> bool {
        match v {
            // Only where the computer can; the answer comes later when it is not known yet.
            Verb::Do(Deed::Hibernate) => {
                if self.ending.hibernate.is_none() {
                    self.sys.ask_hibernate();
                }
                self.ending.hibernate == Some(true)
            }
            // So that the switch shows how it is.
            Verb::Set(Switch::Night, _) => {
                if self.current.night.is_none() {
                    self.sys.night(None, None, daylight::nightly(&self.prefs));
                }
                true
            }
            _ => true,
        }
    }
    /// On or off, if it is known.
    pub fn switched(&self, s: Switch) -> Option<bool> {
        Some(match s {
            Switch::Dark => self.dark,
            Switch::Light => !self.dark,
            Switch::Night => self.current.night?.on,
            Switch::Quiet => self.prefs.quiet,
            Switch::Wifi => self.net.wifi?,
            Switch::Bluetooth => self.net.bluetooth?,
            Switch::Mute => self.sound.out.muted,
            Switch::Mic => !self.sound.mic.muted,
            Switch::Awake => self.awake,
            Switch::Tile => self.prefs.tile,
        })
    }
    /// A switch in the search: turned, or left where the side that was asked for is the one it is on. The panel stays.
    fn flip_switch(&mut self, s: Switch, want: Option<bool>) {
        match self.switched(s) {
            Some(on) if want == Some(on) => return,
            Some(_) => {}
            // Windows knows: its own page has it. A tour opens nothing.
            None if self.discreet => return,
            None => self.turn(None, false),
        }
        match s {
            Switch::Dark | Switch::Light => self.act(Id::Dark),
            Switch::Night => self.act(Id::Night),
            Switch::Quiet => self.set(Opt::Quiet, 0),
            Switch::Wifi => self.act(Id::Wifi),
            Switch::Bluetooth => self.act(Id::Bluetooth),
            Switch::Mute => self.act(Id::Mute),
            Switch::Mic => self.act(Id::MicMute),
            Switch::Awake => self.act(Id::Awake),
            Switch::Tile => self.set(Opt::Tile, 0),
        }
        self.dirty = true;
    }
    pub(super) fn do_verb(&mut self, v: Verb) {
        // What ends the session asks twice, and the panel stays for the second Enter: that is `act`.
        if let Some(id) = verb_id(v) {
            return self.act(id);
        }
        // What goes elsewhere leaves the overview, if the search was typed over it.
        if matches!(v, Verb::Open(_) | Verb::Do(Deed::ShowDesktop | Deed::Shortcuts)) {
            self.over_leave(None, None);
        }
        match v {
            Verb::Set(s, want) => self.flip_switch(s, want),
            Verb::Open(place) => self.quick(page(place)),
            Verb::Do(d) => match d {
                Deed::Desktops => {
                    self.turn(None, true);
                    // Where they are all there already, only the search goes.
                    if !self.over_up() {
                        self.overview();
                    }
                }
                Deed::ShowDesktop => {
                    self.turn(None, true);
                    if !self.discreet {
                        self.show_desktop();
                    }
                }
                Deed::Shortcuts => self.show(Some(Panel::Sheet)),
                Deed::ClearNews => {
                    self.turn(None, true);
                    self.clear_news();
                }
                _ => {}
            },
        }
    }
}

/// What a verb is where there is a button for it elsewhere.
pub fn verb_id(v: Verb) -> Option<Id> {
    Some(match v {
        Verb::Do(Deed::Lock) => Id::Lock,
        Verb::Do(Deed::Sleep) => Id::Sleep,
        Verb::Do(Deed::Hibernate) => Id::Hibernate,
        Verb::Do(Deed::Restart) => Id::Restart,
        Verb::Do(Deed::ShutDown) => Id::Off,
        Verb::Do(Deed::SignOut) => Id::SignOut,
        Verb::Do(Deed::EmptyBin) => Id::EmptyBin,
        Verb::Do(Deed::PickColour) => Id::Pick,
        _ => return None,
    })
}
fn page(p: Place) -> Page {
    match p {
        Place::Look => Page::Look,
        Place::Bar => Page::Bar,
        Place::Dock => Page::Dock,
        Place::Titles => Page::Titles,
        Place::Calendar => Page::Calendar,
        Place::Search => Page::Search,
        Place::Notes => Page::Notes,
        Place::Desks => Page::Desks,
        Place::About => Page::About,
        Place::Weather => Page::Weather,
        Place::Net => Page::Net,
        Place::Blue => Page::Blue,
        Place::Sound => Page::Sound,
        Place::Power => Page::Power,
        Place::Load => Page::Load,
        Place::News => Page::News,
    }
}
