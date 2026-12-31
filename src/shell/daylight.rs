//! What the clock decides, looked at once with every minute, which wakes us anyway: dark and light where they come by themselves, and
//! do not disturb that was chosen for a while.
use super::*;
use crate::base::sun::Hours;
use crate::base::towns;
use crate::os::night;
use crate::prefs::Mode;

/// Light by day and dark by evening, where no town is chosen: in minutes from midnight.
const MORNING: i64 = 7 * 60;
const EVENING: i64 = 19 * 60;

/// The town of the weather, also while no weather is asked for.
fn place(prefs: &Prefs) -> Option<(f32, f32)> {
    towns::find(&prefs.town).map(|s| (s.north, s.east))
}
/// When the light changes by itself.
pub fn day(prefs: &Prefs) -> Hours {
    Hours { morning: MORNING, evening: EVENING, place: place(prefs) }
}
/// When the night light comes and goes. None where it is left to the hand.
pub fn nightly(prefs: &Prefs) -> Option<Hours> {
    prefs.evening.then(|| Hours { morning: night::MORNING, evening: night::EVENING, place: place(prefs).filter(|_| prefs.by_sun) })
}
/// At what times of the clock the night light comes and goes, in seconds from midnight: for the words about it.
pub fn night_times(prefs: &Prefs, now: i64, ahead: i64) -> [i64; 2] {
    let hours = nightly(&Prefs { evening: true, ..prefs.clone() });
    let next = |dark, usual: i64| hours.and_then(|h| h.next(now, ahead, dark)).map_or(usual * 60, |t| t.rem_euclid(86_400));
    [next(true, night::EVENING), next(false, night::MORNING)]
}
/// Is it dark now? A choice made by hand holds until the next change. `ahead`: of Greenwich.
pub fn dark_at(prefs: &Prefs, now: i64, ahead: i64) -> bool {
    let (since, dark) = day(prefs).last(now, ahead);
    // One from the future is from before the clock was set back.
    if prefs.held_since > since && prefs.held_since <= now + 7200 {
        prefs.held_dark
    } else {
        dark
    }
}

/// Until when do not disturb is to last, chosen as the `n`th way: until it is turned off, for an hour, or until the morning.
pub fn quiet_until(n: usize, now: i64) -> i64 {
    let morning = now - now.rem_euclid(86_400) + night::MORNING * 60;
    match n {
        1 => now + 3600,
        2 if morning > now => morning,
        2 => morning + 86_400,
        _ => 0,
    }
}
/// Which of those ways it looks like.
pub fn quiet_way(until: i64) -> usize {
    match until {
        0 => 0,
        t if t.rem_euclid(86_400) == night::MORNING * 60 => 2,
        _ => 1,
    }
}
/// Is its time over? Also when it lies further ahead than anything that can be chosen: the clock was set back.
fn quiet_over(until: i64, now: i64) -> bool {
    until != 0 && (now >= until || until - now > 2 * 86_400)
}

impl Shell {
    /// With every new minute.
    pub(crate) fn daylight_tick(&mut self) {
        let now = os::now();
        if std::mem::replace(&mut self.items.minute, now / 60) == now / 60 {
            return;
        }
        if self.leads() && self.prefs.quiet && quiet_over(self.prefs.quiet_until, now) {
            let was = self.prefs.clone();
            (self.prefs.quiet, self.prefs.quiet_until) = (false, 0);
            self.apply(&was);
        }
        if self.prefs.mode == Mode::Auto {
            let dark = self.wanted_dark();
            if dark != self.dark {
                self.dark = dark;
                self.recolour();
            }
            self.windows_follow();
        }
    }
    /// Windows and its programs turn with it, once for each change: what somebody chooses there in between stays until the next one.
    /// Not while something fills the screen, a film or a game, which it would disturb: then with a later minute.
    pub(crate) fn windows_follow(&mut self) {
        if self.prefs.mode != Mode::Auto || self.discreet || !self.leads() || self.hidden {
            return;
        }
        if self.items.windows_set.replace(self.dark) != Some(self.dark) && os::wishes().dark != self.dark {
            self.windows_dark = self.dark;
            ways::set_dark(self.dark);
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// A day begins here.
    const DAY: i64 = 86_400 * 20_000;
    fn at(h: i64, m: i64) -> i64 {
        DAY + h * 3600 + m * 60
    }

    #[test]
    fn dark_comes_in_the_evening_and_a_hand_holds_until_the_next_change() {
        let auto = Prefs { mode: Mode::Auto, ..Prefs::default() };
        assert_eq!([at(6, 59), at(7, 0), at(18, 59), at(19, 0)].map(|t| dark_at(&auto, t, 0)), [true, false, false, true]);
        // Chosen light at eight in the evening: light until the morning, and dark again the next evening.
        let held = Prefs { held_since: at(20, 0), held_dark: false, ..auto.clone() };
        assert_eq!([at(20, 1), at(30, 0), at(31, 0), at(43, 0)].map(|t| dark_at(&held, t, 0)), [false, false, false, true]);
        // Chosen dark at noon: it holds until the evening, which is dark anyway, and the morning after is light.
        let held = Prefs { held_since: at(12, 0), held_dark: true, ..auto.clone() };
        assert_eq!([at(12, 1), at(19, 0), at(31, 0)].map(|t| dark_at(&held, t, 0)), [true, true, false]);
        // The clock was set back by days: the choice is from a time that has not come, and counts no more.
        assert!(!dark_at(&Prefs { held_since: at(100, 0), held_dark: true, ..auto }, at(12, 0), 0));
    }
    #[test]
    fn with_a_town_the_sun_counts_and_the_night_light_only_when_told_so() {
        let mut p = Prefs { town: "Lisbon".into(), evening: true, ..Prefs::default() };
        assert!(day(&p).place.is_some() && nightly(&p).is_some_and(|h| h.place.is_none() && h.evening == night::EVENING));
        assert_eq!(night_times(&p, at(12, 0), 0), [20 * 3600, 7 * 3600]);
        p.by_sun = true;
        assert!(nightly(&p).is_some_and(|h| h.place.is_some()));
        // In October the sun of Lisbon sets long before eight.
        assert!(night_times(&p, at(12, 0), 0)[0] < 19 * 3600);
        p.town.clear();
        assert!(day(&p) == Hours { morning: MORNING, evening: EVENING, place: None } && nightly(&p).is_some_and(|h| h.place.is_none()));
        p.evening = false;
        assert_eq!(nightly(&p), None);
    }
    #[test]
    fn do_not_disturb_can_end_in_an_hour_or_in_the_morning() {
        assert_eq!((quiet_until(0, at(22, 0)), quiet_until(1, at(22, 0))), (0, at(23, 0)));
        assert_eq!([quiet_until(2, at(22, 0)), quiet_until(2, at(6, 0)), quiet_until(2, at(7, 0))], [at(31, 0), at(7, 0), at(31, 0)]);
        assert_eq!([0, at(31, 0), at(23, 12)].map(quiet_way), [0, 2, 1]);
        assert!(!quiet_over(0, at(0, 0)) && !quiet_over(at(23, 0), at(22, 59)) && quiet_over(at(23, 0), at(23, 0)));
        assert!(quiet_over(at(200, 0), at(12, 0)), "set back");
    }
}
