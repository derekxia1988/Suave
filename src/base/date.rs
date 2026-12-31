//! Days of the calendar everybody uses, valid for any year from 1 to 9999.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    pub y: i32,
    /// 1 to 12.
    pub m: u8,
    /// 1 to 31.
    pub d: u8,
}
/// From Monday.
pub const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const DAYS_LONG: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// Days from 1970 to the first and the last day there is here.
const FIRST: i64 = days(1, 1, 1);
const LAST: i64 = days(9999, 12, 31);
/// Days from 1970 to a day. Years are counted from March, so that the leap day is the last of the year, and 400 of
/// them always have 146097 days.
const fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m > 2 { y } else { y - 1 };
    let (era, year) = (y.div_euclid(400), y.rem_euclid(400));
    let day = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + year * 365 + year / 4 - year / 100 + day - 719_468
}
impl Date {
    /// The day of a moment in seconds since 1970, in whatever time zone those are counted.
    pub fn of(secs: i64) -> Date {
        Date::at(secs.div_euclid(86_400))
    }
    /// The day so many days after 1970; beyond the ends of the calendar it stays at them.
    fn at(n: i64) -> Date {
        let n = n.clamp(FIRST, LAST) + 719_468;
        let (era, day) = (n / 146_097, n % 146_097);
        let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let march = (5 * day + 2) / 153;
        let m = if march < 10 { march + 3 } else { march - 9 };
        let y = era * 400 + year + i64::from(m <= 2);
        Date { y: y as i32, m: m as u8, d: (day - (153 * march + 2) / 5 + 1) as u8 }
    }
    /// Days since 1970.
    pub fn number(self) -> i64 {
        days(self.y as i64, self.m.clamp(1, 12) as i64, self.d as i64)
    }
    /// The day so many days after 1970.
    pub fn numbered(n: i64) -> Date {
        Date::at(n)
    }
    /// That day, if there is one.
    pub fn new(y: i32, m: u8, d: u8) -> Option<Date> {
        ((1..=9999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= month_length(y, m)).then_some(Date { y, m, d })
    }
    pub fn plus(self, days: i64) -> Date {
        Date::at(self.number().saturating_add(days))
    }
    /// The first day of the month that is `n` months away.
    pub fn first_of(self, n: i32) -> Date {
        let months = (self.y as i64 * 12 + self.m as i64 - 1 + n as i64).clamp(12, 9999 * 12 + 11);
        Date { y: (months / 12) as i32, m: (months % 12) as u8 + 1, d: 1 }
    }
    /// 0 for Monday to 6 for Sunday.
    pub fn weekday(self) -> usize {
        // The first day of 1970 was a Thursday.
        (self.number() + 3).rem_euclid(7) as usize
    }
    /// The day its week begins with, for a week that begins on this day of the week, 0 for Monday.
    pub fn week_from(self, first: usize) -> Date {
        self.plus(-(((self.weekday() + 7 - first % 7) % 7) as i64))
    }
    /// The number of its week as ISO 8601 counts them: a week belongs to the year its Thursday is in.
    pub fn week(self) -> u32 {
        let thursday = self.plus(3 - self.weekday() as i64);
        ((thursday.number() - Date { y: thursday.y, m: 1, d: 1 }.number()) / 7) as u32 + 1
    }
}
/// How many days a month has; 1 to 12.
pub fn month_length(y: i32, m: u8) -> u8 {
    match m {
        2 => 28 + (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as u8,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// "14:05" or "2:05 PM", of a moment in seconds since 1970.
pub fn clock(secs: i64, h24: bool) -> String {
    let minutes = secs.rem_euclid(86_400) / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if h24 {
        format!("{h:02}:{m:02}")
    } else {
        format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
    }
}

/// The clock in the parts that are drawn apart while the seconds run: hours and minutes, the seconds, and what follows them.
pub fn clock_parts(secs: i64, h24: bool) -> (String, String, String) {
    let all = clock(secs, h24);
    let (main, after) = all.split_at(all.find(' ').unwrap_or(all.len()));
    (main.into(), format!(":{:02}", secs.rem_euclid(60)), after.into())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date { y, m, d }
    }
    fn long(y: i32) -> bool {
        y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
    }
    fn length(y: i32, m: u8) -> u8 {
        match m {
            2 => 28 + long(y) as u8,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    #[test]
    fn every_day_of_the_calendar_in_turn() {
        // Counted by hand, one after the other, against the arithmetic. The first day of year 1 was a Monday.
        let (mut d, mut n) = (date(1, 1, 1), 0i64);
        loop {
            assert_eq!(Date::at(FIRST + n), d);
            assert_eq!(d.number(), FIRST + n);
            assert_eq!(d.weekday(), (n % 7) as usize);
            if d == date(9999, 12, 31) {
                break;
            }
            d = if d.d < length(d.y, d.m) {
                date(d.y, d.m, d.d + 1)
            } else if d.m < 12 {
                date(d.y, d.m + 1, 1)
            } else {
                date(d.y + 1, 1, 1)
            };
            n += 1;
        }
        assert_eq!(FIRST + n, LAST);
    }
    #[test]
    fn known_days() {
        assert_eq!((FIRST, LAST), (-719_162, 2_932_896));
        assert_eq!(Date::of(0), date(1970, 1, 1));
        assert_eq!(Date::of(-1), date(1969, 12, 31));
        assert_eq!(Date::of(86_399), date(1970, 1, 1));
        assert_eq!(Date::of(1_000_000_000), date(2001, 9, 9));
        assert_eq!(date(2026, 12, 26).weekday(), 5);
        assert_eq!(date(2024, 2, 28).plus(1), date(2024, 2, 29));
        assert_eq!(date(2100, 2, 28).plus(1), date(2100, 3, 1));
    }
    #[test]
    fn the_ends_hold() {
        for s in [i64::MIN, i64::MIN / 2, -1 << 60] {
            assert_eq!(Date::of(s), date(1, 1, 1));
        }
        assert_eq!(Date::of(i64::MAX), date(9999, 12, 31));
        assert_eq!(date(2000, 1, 1).plus(i64::MAX), date(9999, 12, 31));
        assert_eq!(date(2000, 1, 1).plus(i64::MIN), date(1, 1, 1));
        assert_eq!(date(2000, 1, 1).first_of(i32::MAX), date(9999, 12, 1));
        assert_eq!(date(2000, 1, 1).first_of(i32::MIN), date(1, 1, 1));
        assert_eq!(date(1, 1, 1).week_from(6), date(1, 1, 1));
        // Nonsense in the fields gives some day, not a panic.
        for d in [date(i32::MAX, 0, 0), date(i32::MIN, 255, 255), date(0, 13, 99)] {
            let _ = (d.plus(1), d.first_of(1), d.weekday(), d.week_from(0), d.week());
        }
    }
    #[test]
    fn months_away() {
        let d = date(2026, 12, 26);
        assert_eq!(d.first_of(0), date(2026, 12, 1));
        assert_eq!(d.first_of(1), date(2027, 1, 1));
        assert_eq!(d.first_of(-12), date(2025, 12, 1));
        for n in -3000..3000 {
            let f = d.first_of(n);
            assert_eq!(f.d, 1);
            assert_eq!(f.plus(length(f.y, f.m) as i64), d.first_of(n + 1));
        }
    }
    #[test]
    fn weeks_are_numbered_as_iso_has_it() {
        for (d, n) in [(date(2026, 12, 27), 52), (date(2026, 12, 28), 53), (date(2027, 1, 3), 53), (date(2027, 1, 4), 1), (date(2024, 12, 30), 1), (date(2021, 1, 1), 53)] {
            assert_eq!(d.week(), n, "{d:?}");
        }
        for first in 0..7 {
            for n in 0..400 {
                let d = date(2026, 1, 1).plus(n);
                let s = d.week_from(first);
                assert!(s.weekday() == first && s <= d && d < s.plus(7));
            }
        }
        assert_eq!((Date::new(2028, 2, 29), Date::new(2027, 2, 29), Date::new(2027, 13, 1)), (Some(date(2028, 2, 29)), None, None));
    }
    #[test]
    fn the_clock() {
        let t = |h: i64, m: i64| h * 3600 + m * 60 + 59;
        assert_eq!(clock(t(14, 5), true), "14:05");
        assert_eq!(clock(t(14, 5), false), "2:05 PM");
        assert_eq!(clock(t(0, 0), true), "00:00");
        assert_eq!(clock(t(0, 0), false), "12:00 AM");
        assert_eq!(clock(t(12, 0), false), "12:00 PM");
        assert_eq!(clock(t(23, 59), false), "11:59 PM");
        assert_eq!(clock(-60, true), "23:59");
        assert_eq!(clock(365 * 86_400 + t(9, 7), true), "09:07");
        let _ = (clock(i64::MIN, true), clock(i64::MAX, false));
    }
    #[test]
    fn the_clock_with_its_seconds() {
        let at = |h: i64, m: i64, s: i64| h * 3600 + m * 60 + s;
        let joined = |p: (String, String, String)| p.0 + &p.1 + &p.2;
        assert_eq!(joined(clock_parts(at(14, 5, 9), true)), "14:05:09");
        assert_eq!(joined(clock_parts(at(14, 5, 32), false)), "2:05:32 PM");
        assert_eq!(joined(clock_parts(at(0, 0, 0), false)), "12:00:00 AM");
    }
}
