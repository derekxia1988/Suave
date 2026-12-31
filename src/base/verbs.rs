//! Things to be done, as somebody would type them into the search: "lock", "wifi off", "turn on night light", "empty bin",
//! "dock settings", and "time in tokyo". Only the words; what is done for them is the search's.

/// What is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Dark,
    /// The other side of the same: on where `Dark` is off.
    Light,
    Night,
    Quiet,
    Wifi,
    Bluetooth,
    /// The sound is muted.
    Mute,
    /// The microphone is heard.
    Mic,
    Awake,
    Tile,
}
/// What is done once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Lock,
    Sleep,
    Hibernate,
    Restart,
    ShutDown,
    SignOut,
    EmptyBin,
    Desktops,
    ShowDesktop,
    Shortcuts,
    PickColour,
    ClearNews,
}
/// A page that opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Look,
    Bar,
    Dock,
    Titles,
    Calendar,
    Search,
    Notes,
    Desks,
    About,
    Weather,
    Net,
    Blue,
    Sound,
    Power,
    Load,
    News,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Do(Deed),
    /// With the side that was asked for, if the words say one.
    Set(Switch, Option<bool>),
    Open(Place),
}

impl Verb {
    /// What the row in the search says.
    pub fn name(self) -> &'static str {
        match self {
            Verb::Do(d) => match d {
                Deed::Lock => "Lock",
                Deed::Sleep => "Sleep",
                Deed::Hibernate => "Hibernate",
                Deed::Restart => "Restart",
                Deed::ShutDown => "Shut down",
                Deed::SignOut => "Sign out",
                Deed::EmptyBin => "Empty the Recycle Bin",
                Deed::Desktops => "All desktops",
                Deed::ShowDesktop => "Show the desktop",
                Deed::Shortcuts => "Keyboard shortcuts",
                Deed::PickColour => "Pick a colour",
                Deed::ClearNews => "Clear notifications",
            },
            Verb::Set(s, _) => match s {
                Switch::Dark => "Dark mode",
                Switch::Light => "Light mode",
                Switch::Night => "Night light",
                Switch::Quiet => "Do not disturb",
                Switch::Wifi => "Wi-Fi",
                Switch::Bluetooth => "Bluetooth",
                Switch::Mute => "Mute",
                Switch::Mic => "Microphone",
                Switch::Awake => "Stay awake",
                Switch::Tile => "Tiling",
            },
            Verb::Open(p) => match p {
                Place::Look => "Suave settings",
                Place::Bar => "Bar settings",
                Place::Dock => "Dock settings",
                Place::Titles => "Window settings",
                Place::Calendar => "Calendar settings",
                Place::Search => "Search settings",
                Place::Notes => "Notification settings",
                Place::Desks => "Desktop settings",
                Place::About => "About Suave",
                Place::Weather => "Weather settings",
                Place::Net => "Wi-Fi and network",
                Place::Blue => "Bluetooth devices",
                Place::Sound => "Sound settings",
                Place::Power => "Power modes",
                Place::Load => "Resources",
                Place::News => "Notifications",
            },
        }
    }
    /// What ends the session or cannot be undone asks for a second Enter, with the words it asks with.
    pub fn sure(self) -> Option<&'static str> {
        match self {
            Verb::Do(Deed::Sleep) => Some("Press Enter again to sleep"),
            Verb::Do(Deed::Hibernate) => Some("Press Enter again to hibernate"),
            Verb::Do(Deed::Restart) => Some("Press Enter again to restart"),
            Verb::Do(Deed::ShutDown) => Some("Press Enter again to shut down"),
            Verb::Do(Deed::SignOut) => Some("Press Enter again to sign out"),
            Verb::Do(Deed::EmptyBin) => Some("Press Enter again to empty it"),
            _ => None,
        }
    }
}

/// The phrases that are whole in themselves.
const WHOLE: &[(&str, Verb)] = &[
    ("lock|lock screen|lock computer|lock pc", Verb::Do(Deed::Lock)),
    ("sleep|go to sleep|sleep computer|sleep now|suspend", Verb::Do(Deed::Sleep)),
    ("hibernate", Verb::Do(Deed::Hibernate)),
    ("restart|reboot|restart computer|restart pc|reboot computer|reboot pc", Verb::Do(Deed::Restart)),
    ("shut down|shutdown|power off|poweroff|shut down computer|shutdown computer|shut down pc|turn off computer|turn off pc", Verb::Do(Deed::ShutDown)),
    ("sign out|signout|sign off|log out|logout|log off|logoff", Verb::Do(Deed::SignOut)),
    ("empty bin|empty recycle bin|empty trash|empty recycling bin", Verb::Do(Deed::EmptyBin)),
    ("all desktops|all windows|overview|mission control|task view", Verb::Do(Deed::Desktops)),
    ("show desktop", Verb::Do(Deed::ShowDesktop)),
    ("shortcuts|keyboard shortcuts|hotkeys", Verb::Do(Deed::Shortcuts)),
    ("pick colour|pick color|pick a colour|pick a color|colour picker|color picker|eyedropper", Verb::Do(Deed::PickColour)),
    ("clear notifications|clear all notifications", Verb::Do(Deed::ClearNews)),
    ("suave settings|appearance|appearance settings|look settings|theme settings", Verb::Open(Place::Look)),
    ("bar settings|menu bar settings|top bar settings", Verb::Open(Place::Bar)),
    ("dock settings", Verb::Open(Place::Dock)),
    ("window settings|title bar settings|window buttons", Verb::Open(Place::Titles)),
    ("calendar settings", Verb::Open(Place::Calendar)),
    ("search settings", Verb::Open(Place::Search)),
    ("notification settings|notifications settings", Verb::Open(Place::Notes)),
    ("desktop settings|desktops settings", Verb::Open(Place::Desks)),
    ("about suave|suave version", Verb::Open(Place::About)),
    ("weather settings", Verb::Open(Place::Weather)),
    ("wifi settings|network settings", Verb::Open(Place::Net)),
    ("bluetooth settings|bluetooth devices", Verb::Open(Place::Blue)),
    ("sound settings|volume settings", Verb::Open(Place::Sound)),
    ("power mode|power modes|power settings|battery settings", Verb::Open(Place::Power)),
    ("resources", Verb::Open(Place::Load)),
    ("notifications", Verb::Open(Place::News)),
];
/// What a switch may be called.
const SWITCHES: &[(&str, Switch)] = &[
    ("dark|dark mode|dark theme", Switch::Dark),
    ("light|light mode|light theme", Switch::Light),
    ("night light|nightlight|night shift|blue light filter", Switch::Night),
    ("do not disturb|dnd|focus|focus mode|quiet|quiet mode|silence notifications", Switch::Quiet),
    ("wifi|wireless|wlan", Switch::Wifi),
    ("bluetooth", Switch::Bluetooth),
    ("mute", Switch::Mute),
    ("mic|microphone", Switch::Mic),
    ("stay awake|keep awake|awake|caffeine|caffeinate", Switch::Awake),
    ("tiling|tile|tile windows|window tiling", Switch::Tile),
];

fn among<T: Copy>(table: &[(&str, T)], words: &str) -> Option<T> {
    table.iter().find(|(names, _)| names.split('|').any(|n| n == words)).map(|e| e.1)
}
/// The words that count: small letters, one space between them, without "the" and "my" and marks at the end.
fn plain(typed: &str) -> String {
    let low = typed.trim().trim_end_matches(['.', '!', '?']).to_lowercase().replace("wi-fi", "wifi").replace('\u{2019}', "'");
    low.split_whitespace().filter(|w| !matches!(*w, "the" | "my")).collect::<Vec<_>>().join(" ")
}

/// Takes this word off the front, if more follows it.
fn first(rest: &mut &str, word: &str) -> bool {
    rest.strip_prefix(word).and_then(|r| r.strip_prefix(' ')).inspect(|r| *rest = r).is_some()
}
/// The same at the end.
fn last(rest: &mut &str, word: &str) -> bool {
    rest.strip_suffix(word).and_then(|r| r.strip_suffix(' ')).inspect(|r| *rest = r).is_some()
}

/// What is asked for, if the words are those of something that can be done.
pub fn asked(typed: &str) -> Option<Verb> {
    if typed.len() > 80 {
        return None;
    }
    let words = plain(typed);
    if let Some(v) = among(WHOLE, &words) {
        return Some(v);
    }
    let (mut rest, mut side) = (words.as_str(), None);
    let turned = first(&mut rest, "turn") || first(&mut rest, "switch") || first(&mut rest, "toggle");
    if first(&mut rest, "on") || first(&mut rest, "enable") || last(&mut rest, "on") {
        side = Some(true);
    } else if first(&mut rest, "off") || first(&mut rest, "disable") || last(&mut rest, "off") {
        side = Some(false);
    }
    // "unmute", "mute mic": words that say the side themselves.
    let unmute = first(&mut rest, "unmute") || rest == "unmute";
    let mute = !unmute && first(&mut rest, "mute");
    if unmute || mute {
        let mic = matches!(rest, "mic" | "microphone");
        let sound = matches!(rest, "unmute" | "sound" | "volume" | "speakers" | "audio");
        return match (mic, sound) {
            (true, _) => Some(Verb::Set(Switch::Mic, Some(unmute))),
            (_, true) => Some(Verb::Set(Switch::Mute, Some(mute))),
            _ => None,
        };
    }
    // "sound off" is mute on.
    if matches!(rest, "sound" | "volume" | "speakers" | "audio") {
        return side.map(|on| Verb::Set(Switch::Mute, Some(!on)));
    }
    let switch = among(SWITCHES, rest)?;
    // "mute" alone is meant to mute, not to ask whether it is.
    if switch == Switch::Mute && side.is_none() && !turned {
        side = Some(true);
    }
    Some(Verb::Set(switch, side))
}

/// The city of "time in Tokyo", "what time is it in Tokyo".
pub fn city(typed: &str) -> Option<&str> {
    let t = typed.trim().trim_end_matches('?').trim_end();
    ["time in ", "time at ", "clock in ", "what time is it in ", "what's the time in "].iter().find_map(|p| {
        let head = t.get(..p.len()).filter(|h| h.eq_ignore_ascii_case(p))?;
        Some(t[head.len()..].trim()).filter(|c| !c.is_empty())
    })
}
/// The time there in words, and as it is copied. `here` and `there` are minutes since 1970 on either clock.
pub fn clock_there(city: &str, here: i64, there: i64, h24: bool) -> (String, String) {
    let at = super::date::clock(there.rem_euclid(1440) * 60, h24);
    let day = match there.div_euclid(1440) - here.div_euclid(1440) {
        0 => "",
        1.. => ", tomorrow",
        _ => ", yesterday",
    };
    (format!("{at} in {city}{day}"), at)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn what_is_asked_for() {
        use Deed::*;
        use Verb::{Do, Open, Set};
        for (typed, verb) in [
            ("lock", Do(Lock)),
            ("Lock the screen", Do(Lock)),
            ("sleep", Do(Sleep)),
            ("go to sleep", Do(Sleep)),
            ("hibernate", Do(Hibernate)),
            ("restart", Do(Restart)),
            ("REBOOT!", Do(Restart)),
            ("shut down", Do(ShutDown)),
            ("turn off the computer", Do(ShutDown)),
            ("log out", Do(SignOut)),
            ("sign out", Do(SignOut)),
            ("empty bin", Do(EmptyBin)),
            ("empty the recycle bin", Do(EmptyBin)),
            ("all desktops", Do(Desktops)),
            ("show desktop", Do(ShowDesktop)),
            ("show the desktop", Do(ShowDesktop)),
            ("shortcuts", Do(Shortcuts)),
            ("color picker", Do(PickColour)),
            ("clear notifications", Do(ClearNews)),
            ("dock settings", Open(Place::Dock)),
            ("Wi-Fi settings", Open(Place::Net)),
            ("notifications", Open(Place::News)),
            ("about suave", Open(Place::About)),
            ("dark", Set(Switch::Dark, None)),
            ("dark mode off", Set(Switch::Dark, Some(false))),
            ("light", Set(Switch::Light, None)),
            ("night light", Set(Switch::Night, None)),
            ("turn on night light", Set(Switch::Night, Some(true))),
            ("turn night light off", Set(Switch::Night, Some(false))),
            ("switch off wifi", Set(Switch::Wifi, Some(false))),
            ("toggle wifi", Set(Switch::Wifi, None)),
            ("wifi off", Set(Switch::Wifi, Some(false))),
            ("Wi-Fi on", Set(Switch::Wifi, Some(true))),
            ("disable bluetooth", Set(Switch::Bluetooth, Some(false))),
            ("enable bluetooth", Set(Switch::Bluetooth, Some(true))),
            ("bluetooth off", Set(Switch::Bluetooth, Some(false))),
            ("do not disturb", Set(Switch::Quiet, None)),
            ("dnd on", Set(Switch::Quiet, Some(true))),
            ("mute", Set(Switch::Mute, Some(true))),
            ("unmute", Set(Switch::Mute, Some(false))),
            ("mute off", Set(Switch::Mute, Some(false))),
            ("mute sound", Set(Switch::Mute, Some(true))),
            ("sound off", Set(Switch::Mute, Some(true))),
            ("sound on", Set(Switch::Mute, Some(false))),
            ("mute mic", Set(Switch::Mic, Some(false))),
            ("unmute the microphone", Set(Switch::Mic, Some(true))),
            ("mic off", Set(Switch::Mic, Some(false))),
            ("caffeine", Set(Switch::Awake, None)),
            ("tiling", Set(Switch::Tile, None)),
        ] {
            assert_eq!(asked(typed), Some(verb), "{typed}");
        }
    }
    #[test]
    fn other_words_are_only_words() {
        for typed in [
            "",
            "the",
            "loc",
            "locker",
            "lock file",
            "sleeping",
            "turn off",
            "turn",
            "on",
            "off",
            "sound",
            "volume",
            "mute the neighbours",
            "unmute ana",
            "empty",
            "desktop",
            "settings",
            "dark souls",
            "light off the porch",
            "wifi password",
        ] {
            assert_eq!(asked(typed), None, "{typed}");
        }
        assert_eq!(asked(&"lock ".repeat(40)), None);
    }
    #[test]
    fn what_cannot_be_undone_asks_twice() {
        for typed in ["sleep", "hibernate", "restart", "shut down", "sign out", "empty bin"] {
            assert!(asked(typed).and_then(Verb::sure).is_some(), "{typed}");
        }
        for typed in ["lock", "dark", "wifi off", "show desktop", "dock settings"] {
            assert_eq!(asked(typed).and_then(Verb::sure), None, "{typed}");
        }
    }
    #[test]
    fn every_phrase_has_a_name_and_leads_to_one_thing() {
        let all = WHOLE.iter().flat_map(|(n, v)| n.split('|').map(move |n| (n, *v)));
        let switches = SWITCHES.iter().flat_map(|(n, s)| n.split('|').map(move |n| (n, Verb::Set(*s, None))));
        let mut seen = vec![];
        for (name, verb) in all.chain(switches) {
            assert!(!seen.contains(&name), "{name} twice");
            seen.push(name);
            assert!(!verb.name().is_empty());
            match asked(name) {
                Some(Verb::Set(s, _)) => assert!(matches!(verb, Verb::Set(t, _) if t == s), "{name}"),
                found => assert_eq!(found, Some(verb), "{name}"),
            }
        }
    }
    #[test]
    fn the_time_in_a_city() {
        for (typed, meant) in
            [("time in tokyo", "tokyo"), ("Time in New York?", "New York"), ("what time is it in Lisbon", "Lisbon"), ("clock in  Paris ", "Paris"), ("time at Berlin", "Berlin")]
        {
            assert_eq!(city(typed), Some(meant), "{typed}");
        }
        for typed in ["time", "time in", "time in ", "timer 10", "in tokyo", "tim\u{e9} in x", "time in?"] {
            assert_eq!(city(typed), None, "{typed}");
        }
        let day = 20_000 * 1440;
        assert_eq!(clock_there("Tokyo", day + 600, day + 1080, true), ("18:00 in Tokyo".into(), "18:00".into()));
        assert_eq!(clock_there("Tokyo", day + 1200, day + 1440 + 240, true).0, "04:00 in Tokyo, tomorrow");
        assert_eq!(clock_there("Lima", day + 60, day - 240, false), ("8:00 PM in Lima, yesterday".into(), "8:00 PM".into()));
    }
}
