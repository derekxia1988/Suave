//! When the sun rises and sets at a place, worked out here, with nobody asked: good to a few minutes, which is enough for the light of
//! a screen. And with that, or with two hours of the clock where no place is known, whether it is day or evening.

const DAY: i64 = 86_400;

/// One day at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sun {
    /// It rises and sets, in seconds since 1970 in Greenwich.
    Rises(i64, i64),
    /// It does not set on this day, or does not rise.
    Up,
    Down,
}

/// `day`: days since 1970. `north` and `east` in degrees. By the usual short rule for it, which leaves out what moves it by seconds.
pub fn sun(day: i64, north: f64, east: f64) -> Sun {
    let (sin, cos) = (|d: f64| d.to_radians().sin(), |d: f64| d.to_radians().cos());
    // Days since noon of 1 January 2000, at the noon of this place.
    let noon = (day - 10_957) as f64 - east / 360.0;
    // How far the earth has got on its way round, and where the sun stands among the stars.
    let round = (357.5291 + 0.985_600_28 * noon).rem_euclid(360.0);
    let off = 1.9148 * sin(round) + 0.02 * sin(2.0 * round) + 0.0003 * sin(3.0 * round);
    let along = (round + off + 282.9372).rem_euclid(360.0);
    let highest = noon + 0.0053 * sin(round) - 0.0069 * sin(2.0 * along);
    // How far above or below the equator it stands, and how long from its highest until its upper edge touches the flat earth.
    let tilt = (sin(along) * sin(23.44)).asin().to_degrees();
    let wide = (sin(-0.833) - sin(north) * sin(tilt)) / (cos(north) * cos(tilt));
    if wide > 1.0 {
        return Sun::Down;
    }
    if wide < -1.0 {
        return Sun::Up;
    }
    let half = wide.acos().to_degrees() / 360.0;
    // Noon of 1 January 2000 in seconds since 1970.
    let at = |days: f64| 946_728_000 + (days * DAY as f64).round() as i64;
    Sun::Rises(at(highest - half), at(highest + half))
}

/// When it is day and when evening: by the sun where a place is given, and else by two times of the clock, in minutes from midnight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hours {
    pub morning: i64,
    pub evening: i64,
    pub place: Option<(f32, f32)>,
}
/// One change of the light: when, by the clock on the wall, and whether it is dark from then on.
type Turn = (i64, bool);
impl Hours {
    /// The changes of the day `day`. `ahead`: by how many seconds the clock on the wall is ahead of Greenwich.
    fn turns(&self, day: i64, ahead: i64) -> [Option<Turn>; 2] {
        let clock = |minutes: i64| day * DAY + minutes * 60;
        let Some((north, east)) = self.place else { return [Some((clock(self.morning), false)), Some((clock(self.evening), true))] };
        // The day of the place that lies at the noon of ours: far to the east or west of the computer's zone it is another one.
        let theirs = (day * DAY + DAY / 2 - ahead + (east as f64 * 240.0) as i64).div_euclid(DAY);
        match sun(theirs, north as f64, east as f64) {
            Sun::Rises(up, down) => [Some((up + ahead, false)), Some((down + ahead, true))],
            // Far in the north or south the sun says nothing on some days: then the midnight does.
            Sun::Up => [Some((clock(0), false)), None],
            Sun::Down => [Some((clock(0), true)), None],
        }
    }
    fn around(&self, now: i64, ahead: i64) -> impl Iterator<Item = Turn> + '_ {
        let today = now.div_euclid(DAY);
        (today - 2..=today + 2).flat_map(move |d| self.turns(d, ahead).into_iter().flatten())
    }
    /// The last change up to now: since when it is dark or light.
    pub fn last(&self, now: i64, ahead: i64) -> (i64, bool) {
        let past = self.around(now, ahead).filter(|t| t.0 <= now).max_by_key(|t| t.0);
        past.unwrap_or((now, false))
    }
    /// The next time it becomes dark, or light. None where the sun stays up or down for days.
    pub fn next(&self, now: i64, ahead: i64, dark: bool) -> Option<i64> {
        self.around(now, ahead).filter(|t| t.0 > now && t.1 == dark).map(|t| t.0).min()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::base::date::Date;

    /// Seconds since 1970 of a time of a day.
    fn at(y: i32, m: u8, d: u8, h: i64, min: i64) -> i64 {
        day(y, m, d) * DAY + h * 3600 + min * 60
    }
    fn day(y: i32, m: u8, d: u8) -> i64 {
        Date::new(y, m, d).expect("a day").number()
    }
    /// The times of almanacs, in Greenwich, to some minutes.
    #[test]
    fn the_sun_rises_and_sets_as_the_almanacs_say() {
        let near = |got: Sun, rise: i64, set: i64| {
            let Sun::Rises(a, b) = got else { panic!("{got:?}") };
            assert!((a - rise).abs() <= 360 && (b - set).abs() <= 360, "{} {} instead of {rise} {set}", a % DAY, b % DAY);
        };
        // Lisbon at the two ends of the year, and London at the longest day.
        near(sun(day(2026, 6, 21), 38.7, -9.1), at(2026, 6, 21, 5, 12), at(2026, 6, 21, 20, 5));
        near(sun(day(2026, 12, 21), 38.7, -9.1), at(2026, 12, 21, 7, 51), at(2026, 12, 21, 17, 18));
        near(sun(day(2026, 6, 21), 51.5, -0.1), at(2026, 6, 21, 3, 43), at(2026, 6, 21, 20, 21));
        near(sun(day(2027, 3, 20), 0.0, 0.0), at(2027, 3, 20, 6, 4), at(2027, 3, 20, 18, 11));
        // Far to the east the day begins on the day before in Greenwich.
        near(sun(day(2026, 12, 21), -33.9, 151.2), at(2026, 12, 20, 18, 41), at(2026, 12, 21, 9, 5));
        // North of the circle.
        assert_eq!((sun(day(2026, 6, 21), 69.6, 19.0), sun(day(2026, 12, 21), 69.6, 19.0)), (Sun::Up, Sun::Down));
        assert!(matches!(sun(day(2026, 3, 21), 89.0, 0.0), Sun::Rises(..) | Sun::Up | Sun::Down));
    }
    #[test]
    fn by_the_clock_it_is_dark_from_the_evening_to_the_morning() {
        let hours = Hours { morning: 7 * 60, evening: 19 * 60, place: None };
        let on = |h, m| at(2027, 3, 10, h, m);
        assert_eq!(hours.last(on(6, 59), 3600), (at(2027, 3, 9, 19, 0), true));
        assert_eq!(hours.last(on(7, 0), 3600), (on(7, 0), false));
        assert_eq!(hours.last(on(23, 30), 3600), (on(19, 0), true));
        assert_eq!((hours.next(on(12, 0), 0, true), hours.next(on(12, 0), 0, false)), (Some(on(19, 0)), Some(at(2027, 3, 11, 7, 0))));
    }
    #[test]
    fn by_the_sun_the_turns_follow_the_place_and_the_zone_of_the_computer() {
        // Lisbon in winter with the computer on its time, which is that of Greenwich then.
        let lisbon = Hours { morning: 0, evening: 0, place: Some((38.7, -9.1)) };
        let (since, dark) = lisbon.last(at(2026, 12, 21, 12, 0), 0);
        assert!(!dark && (since - at(2026, 12, 21, 7, 51)).abs() <= 360);
        assert!(lisbon.last(at(2026, 12, 21, 18, 0), 0).1 && lisbon.last(at(2026, 12, 21, 3, 0), 0).1);
        // Sydney with its own clock, eleven hours ahead: a day there is a day of the wall, not of Greenwich.
        let sydney = Hours { morning: 0, evening: 0, place: Some((-33.9, 151.2)) };
        let ahead = 11 * 3600;
        let (since, dark) = sydney.last(at(2026, 12, 21, 12, 0), ahead);
        assert!(!dark && (since - at(2026, 12, 21, 5, 41)).abs() <= 360, "{since}");
        let evening = sydney.next(at(2026, 12, 21, 12, 0), ahead, true).unwrap();
        assert!((evening - at(2026, 12, 21, 20, 5)).abs() <= 360);
        // Where the sun does not set it stays light, and the midnight says so.
        let north = Hours { morning: 0, evening: 0, place: Some((78.2, 15.6)) };
        assert_eq!(north.last(at(2026, 6, 21, 1, 0), 3600), (at(2026, 6, 21, 0, 0), false));
        assert!(north.last(at(2026, 12, 21, 12, 0), 3600).1 && north.next(at(2026, 12, 21, 12, 0), 3600, false).is_none());
    }
}
