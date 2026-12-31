//! What comes again: the days a rule of repetition falls on, as iCalendar (RFC 5545) means its rules. Only whole days: the time
//! of day is the same for all of them. Nothing is ever counted out further than asked, and never without an end.
use super::date::{month_length, Date};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: u32,
    pub count: Option<u32>,
    /// The last day it may fall on.
    pub until: Option<Date>,
    /// Which of its kind (2 the second, -1 the last, 0 every one) and which day of the week, 0 for Monday.
    pub byday: Vec<(i8, u8)>,
    /// Days of the month; negative ones count from its end.
    pub bymonthday: Vec<i8>,
    pub bymonth: Vec<u8>,
    pub bysetpos: Vec<i16>,
    /// The day a week begins with, for rules that skip weeks.
    pub wkst: u8,
    /// A day that a month does not have falls on its last one instead of not at all. Not how iCalendar means it, but how
    /// somebody means "every month" who says it on the 31st.
    pub clamp: bool,
}
impl Rule {
    pub fn new(freq: Freq) -> Rule {
        Rule { freq, interval: 1, count: None, until: None, byday: vec![], bymonthday: vec![], bymonth: vec![], bysetpos: vec![], wkst: 0, clamp: false }
    }
}

/// No rule is walked further than this many of its periods, nor gives more than this many days.
const MOST_PERIODS: i64 = 40_000;
const MOST_DAYS: usize = 1_000;

/// The days from `from` to `to` on which something falls that begins on `start` and follows `rule`. The start is always the first.
pub fn days(rule: &Rule, start: Date, from: Date, to: Date) -> Vec<Date> {
    let mut out = vec![];
    if to < from || start > to {
        return out;
    }
    let (from, to, start_n) = (from.number(), to.number(), start.number());
    let until = rule.until.map_or(i64::MAX, Date::number);
    let interval = i64::from(rule.interval.max(1));
    let mut count = 1u32;
    if start_n >= from && start_n <= to && start_n <= until {
        out.push(start);
    }
    // Without a count nothing before the first day asked for has to be walked through.
    let mut k = 0;
    if rule.count.is_none() && from > start_n {
        let asked = Date::numbered(from);
        let passed = match rule.freq {
            Freq::Daily => from - start_n,
            Freq::Weekly => (from - start_n) / 7,
            Freq::Monthly => i64::from(asked.y - start.y) * 12 + i64::from(asked.m) - i64::from(start.m),
            Freq::Yearly => i64::from(asked.y - start.y),
        };
        k = (passed / interval - 1).max(0);
    }
    let mut walked = 0;
    let mut found = vec![];
    while walked < MOST_PERIODS && out.len() < MOST_DAYS {
        walked += 1;
        found.clear();
        let Some(begins) = period(rule, start, k, &mut found) else { break };
        if begins > to || begins > until {
            break;
        }
        found.sort_unstable();
        found.dedup();
        if !rule.bysetpos.is_empty() {
            let all = found.len() as i64;
            let chosen: Vec<i64> =
                rule.bysetpos.iter().map(|p| if *p > 0 { i64::from(*p) - 1 } else { all + i64::from(*p) }).filter(|p| (0..all).contains(p)).map(|p| found[p as usize]).collect();
            found = chosen;
            found.sort_unstable();
            found.dedup();
        }
        for &d in &found {
            if d <= start_n {
                continue;
            }
            if d > until {
                return out;
            }
            count += 1;
            if rule.count.is_some_and(|c| count > c) || d > to || out.len() >= MOST_DAYS {
                return out;
            }
            if d >= from {
                out.push(Date::numbered(d));
            }
        }
        k += 1;
    }
    out
}

/// The days of the `k`th period after the first that the rule names, and on which day that period begins. None past the end of
/// the calendar.
fn period(rule: &Rule, start: Date, k: i64, out: &mut Vec<i64>) -> Option<i64> {
    let step = k.checked_mul(i64::from(rule.interval.max(1)))?;
    let in_month = |d: Date| rule.bymonth.is_empty() || rule.bymonth.contains(&d.m);
    let weekday_named = |d: Date| rule.byday.is_empty() || rule.byday.iter().any(|b| usize::from(b.1) == d.weekday());
    let monthday_named = |d: Date| {
        let long = month_length(d.y, d.m) as i16;
        rule.bymonthday.is_empty() || rule.bymonthday.iter().any(|&m| i16::from(d.d) == if m >= 0 { i16::from(m) } else { long + 1 + i16::from(m) })
    };
    match rule.freq {
        Freq::Daily => {
            let n = start.number().checked_add(step)?;
            let d = Date::numbered(n);
            if d.number() != n {
                return None;
            }
            if in_month(d) && weekday_named(d) && monthday_named(d) {
                out.push(n);
            }
            Some(n)
        }
        Freq::Weekly => {
            let week = start.week_from(rule.wkst.into()).number().checked_add(step.checked_mul(7)?)?;
            if Date::numbered(week).number() != week {
                return None;
            }
            for i in 0..7 {
                let d = Date::numbered(week + i);
                let named = if rule.byday.is_empty() { d.weekday() == start.weekday() } else { weekday_named(d) };
                if named && in_month(d) {
                    out.push(d.number());
                }
            }
            Some(week)
        }
        Freq::Monthly => {
            let months = i64::from(start.y) * 12 + i64::from(start.m) - 1 + step;
            if months > 9999 * 12 + 11 {
                return None;
            }
            let (y, m) = ((months / 12) as i32, (months % 12) as u8 + 1);
            if rule.bymonth.is_empty() || rule.bymonth.contains(&m) {
                month_days(rule, start, y, m, out);
            }
            Some(Date { y, m, d: 1 }.number())
        }
        Freq::Yearly => {
            let y = i64::from(start.y) + step;
            if y > 9999 {
                return None;
            }
            let y = y as i32;
            let first = Date { y, m: 1, d: 1 };
            if rule.bymonth.is_empty() && rule.bymonthday.is_empty() && !rule.byday.is_empty() {
                // "The 20th Monday of the year."
                let long = if month_length(y, 2) == 29 { 366 } else { 365 };
                nth_of(rule, first.number(), long, out);
            } else {
                let own = [start.m];
                let months: &[u8] = if !rule.bymonth.is_empty() {
                    &rule.bymonth
                } else if rule.bymonthday.is_empty() {
                    &own
                } else {
                    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
                };
                for &m in months {
                    if (1..=12).contains(&m) {
                        month_days(rule, start, y, m, out);
                    }
                }
            }
            Some(first.number())
        }
    }
}

/// Is the day one of those named by weekday? A number ("the last Friday") counts within its month, and within the year for a
/// yearly rule that names no month.
fn byday_holds(rule: &Rule, y: i32, m: u8, n: i64) -> bool {
    let (first, last) = if rule.freq == Freq::Yearly && rule.bymonth.is_empty() {
        (Date { y, m: 1, d: 1 }.number(), Date { y, m: 12, d: 31 }.number())
    } else {
        (Date { y, m, d: 1 }.number(), Date { y, m, d: month_length(y, m) }.number())
    };
    let (from_start, from_end) = ((n - first) / 7 + 1, -((last - n) / 7 + 1));
    let weekday = Date::numbered(n).weekday();
    rule.byday.iter().any(|&(ord, day)| usize::from(day) == weekday && (ord == 0 || i64::from(ord) == from_start || i64::from(ord) == from_end))
}

/// Of the days from `first` on, `long` of them, those named by weekday: all of them, or the nth from either end.
fn nth_of(rule: &Rule, first: i64, long: i64, out: &mut Vec<i64>) {
    let weekday = Date::numbered(first).weekday() as i64;
    for &(ord, day) in &rule.byday {
        let lead = (i64::from(day) - weekday).rem_euclid(7);
        let n = (long - lead + 6) / 7;
        if ord == 0 {
            out.extend((0..n).map(|k| first + lead + 7 * k));
        } else {
            let k = if ord > 0 { i64::from(ord) - 1 } else { n + i64::from(ord) };
            if (0..n).contains(&k) {
                out.push(first + lead + 7 * k);
            }
        }
    }
}

fn month_days(rule: &Rule, start: Date, y: i32, m: u8, out: &mut Vec<i64>) {
    let long = month_length(y, m);
    let first = Date { y, m, d: 1 }.number();
    let has = |d: i16| (1..=i16::from(long)).contains(&d);
    if !rule.bymonthday.is_empty() {
        for &d in &rule.bymonthday {
            let d = if d >= 0 { i16::from(d) } else { i16::from(long) + 1 + i16::from(d) };
            if has(d) {
                let n = first + i64::from(d) - 1;
                if rule.byday.is_empty() || byday_holds(rule, y, m, n) {
                    out.push(n);
                }
            }
        }
    } else if !rule.byday.is_empty() {
        nth_of(rule, first, long.into(), out);
    } else {
        let d = if rule.clamp { start.d.min(long) } else { start.d };
        if has(d.into()) {
            out.push(first + i64::from(d) - 1);
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn d(y: i32, m: u8, d: u8) -> Date {
        Date { y, m, d }
    }
    fn all(rule: &Rule, start: Date, from: Date, to: Date) -> Vec<String> {
        days(rule, start, from, to).iter().map(|d| format!("{}-{:02}-{:02}", d.y, d.m, d.d)).collect()
    }
    fn rule(freq: Freq, change: impl FnOnce(&mut Rule)) -> Rule {
        let mut r = Rule::new(freq);
        change(&mut r);
        r
    }
    #[test]
    fn daily_with_gaps_counts_and_ends() {
        let r = rule(Freq::Daily, |r| r.interval = 10);
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 5), d(2027, 2, 1)), ["2027-01-11", "2027-01-21", "2027-01-31"]);
        let r = rule(Freq::Daily, |r| r.count = Some(3));
        assert_eq!(all(&r, d(2027, 1, 30), d(2027, 1, 1), d(2027, 12, 1)), ["2027-01-30", "2027-01-31", "2027-02-01"]);
        assert!(all(&r, d(2027, 1, 30), d(2027, 2, 2), d(2027, 12, 1)).is_empty(), "counted from the start, not from what is asked");
        let r = rule(Freq::Daily, |r| r.until = Some(d(2027, 1, 3)));
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 1), d(2027, 2, 1)).len(), 3);
        // Weekdays.
        let r = rule(Freq::Daily, |r| r.byday = (0..5).map(|k| (0, k)).collect());
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 1), d(2027, 1, 6)), ["2027-01-01", "2027-01-04", "2027-01-05", "2027-01-06"]);
        // Long ago is not walked through.
        let r = Rule::new(Freq::Daily);
        assert_eq!(all(&r, d(1, 1, 1), d(9999, 12, 30), d(9999, 12, 31)), ["9999-12-30", "9999-12-31"]);
    }
    #[test]
    fn weekly_on_several_days_and_every_other_week() {
        let r = rule(Freq::Weekly, |r| r.byday = vec![(0, 1), (0, 3)]);
        assert_eq!(all(&r, d(2027, 1, 5), d(2027, 1, 1), d(2027, 1, 15)), ["2027-01-05", "2027-01-07", "2027-01-12", "2027-01-14"]);
        // RFC 5545: with WKST the weeks that are skipped are others.
        let base = |wkst| rule(Freq::Weekly, |r| (r.interval, r.count, r.byday, r.wkst) = (2, Some(4), vec![(0, 1), (0, 6)], wkst));
        assert_eq!(all(&base(0), d(1997, 8, 5), d(1997, 8, 1), d(1997, 9, 30)), ["1997-08-05", "1997-08-10", "1997-08-19", "1997-08-24"]);
        assert_eq!(all(&base(6), d(1997, 8, 5), d(1997, 8, 1), d(1997, 9, 30)), ["1997-08-05", "1997-08-17", "1997-08-19", "1997-08-31"]);
        // Without a day named it is the day it began on.
        let r = Rule::new(Freq::Weekly);
        assert_eq!(all(&r, d(2027, 1, 6), d(2027, 2, 1), d(2027, 2, 11)), ["2027-02-03", "2027-02-10"]);
    }
    #[test]
    fn monthly_by_day_of_month_and_by_weekday() {
        let second_tuesday = rule(Freq::Monthly, |r| r.byday = vec![(2, 1)]);
        assert_eq!(all(&second_tuesday, d(2027, 1, 12), d(2027, 1, 1), d(2027, 3, 31)), ["2027-01-12", "2027-02-09", "2027-03-09"]);
        let last_friday = rule(Freq::Monthly, |r| r.byday = vec![(-1, 4)]);
        assert_eq!(all(&last_friday, d(2027, 1, 29), d(2027, 2, 1), d(2027, 4, 30)), ["2027-02-26", "2027-03-26", "2027-04-30"]);
        let last_day = rule(Freq::Monthly, |r| r.bymonthday = vec![-1]);
        assert_eq!(all(&last_day, d(2027, 1, 31), d(2027, 2, 1), d(2027, 4, 30)), ["2027-02-28", "2027-03-31", "2027-04-30"]);
        // The 31st as iCalendar means it, and as somebody means it who says "every month".
        let r = Rule::new(Freq::Monthly);
        assert_eq!(all(&r, d(2027, 1, 31), d(2027, 2, 1), d(2027, 5, 31)), ["2027-03-31", "2027-05-31"]);
        let r = rule(Freq::Monthly, |r| r.clamp = true);
        assert_eq!(all(&r, d(2027, 1, 31), d(2027, 2, 1), d(2027, 4, 30)), ["2027-02-28", "2027-03-31", "2027-04-30"]);
        // The last working day, as Outlook writes it.
        let r = rule(Freq::Monthly, |r| (r.byday, r.bysetpos) = ((0..5).map(|k| (0, k)).collect(), vec![-1]));
        assert_eq!(all(&r, d(2027, 1, 29), d(2027, 2, 1), d(2027, 3, 31)), ["2027-02-26", "2027-03-31"]);
        // Every third month.
        let r = rule(Freq::Monthly, |r| r.interval = 3);
        assert_eq!(all(&r, d(2027, 1, 15), d(2028, 1, 1), d(2028, 6, 1)), ["2028-01-15", "2028-04-15"]);
    }
    #[test]
    fn yearly_and_the_leap_day() {
        let r = Rule::new(Freq::Yearly);
        assert_eq!(all(&r, d(2028, 2, 29), d(2029, 1, 1), d(2033, 1, 1)), ["2032-02-29"]);
        let r = rule(Freq::Yearly, |r| r.clamp = true);
        assert_eq!(all(&r, d(2028, 2, 29), d(2029, 1, 1), d(2030, 12, 31)), ["2029-02-28", "2030-02-28"]);
        // Fourth Thursday of November.
        let r = rule(Freq::Yearly, |r| (r.byday, r.bymonth) = (vec![(4, 3)], vec![11]));
        assert_eq!(all(&r, d(2026, 11, 26), d(2027, 1, 1), d(2028, 12, 31)), ["2027-11-25", "2028-11-23"]);
        let r = rule(Freq::Yearly, |r| (r.bymonth, r.bymonthday) = (vec![1, 7], vec![1]));
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 1), d(2028, 2, 1)), ["2027-01-01", "2027-07-01", "2028-01-01"]);
        let r = rule(Freq::Yearly, |r| r.byday = vec![(20, 0)]);
        assert_eq!(all(&r, d(1997, 5, 19), d(1998, 1, 1), d(1999, 12, 31)), ["1998-05-18", "1999-05-17"]);
    }
    #[test]
    fn a_numbered_weekday_beside_a_day_of_the_month_holds_both() {
        // The last Friday of the month, if it is the 23rd or the 30th: in May 2025 the 23rd is the fourth.
        let r = rule(Freq::Monthly, |r| (r.bymonthday, r.byday) = (vec![23, 30], vec![(-1, 4)]));
        assert_eq!(all(&r, d(2025, 5, 1), d(2025, 5, 2), d(2025, 5, 31)), ["2025-05-30"]);
        let r = rule(Freq::Monthly, |r| (r.bymonthday, r.byday) = (vec![23, 30], vec![(4, 4)]));
        assert_eq!(all(&r, d(2025, 5, 1), d(2025, 5, 2), d(2025, 5, 31)), ["2025-05-23"]);
        // In a year without a month named, the number counts through the year: only January holds the first Monday of it.
        let r = rule(Freq::Yearly, |r| (r.bymonthday, r.byday) = (vec![1, 2, 3, 4, 5, 6, 7], vec![(1, 0)]));
        assert_eq!(all(&r, d(2027, 1, 4), d(2028, 1, 1), d(2028, 12, 31)), ["2028-01-03"]);
        // With a month named it counts within that month.
        let r = rule(Freq::Yearly, |r| (r.bymonth, r.bymonthday, r.byday) = (vec![3], vec![1, 8], vec![(2, 0)]));
        assert_eq!(all(&r, d(2027, 3, 8), d(2028, 1, 1), d(2032, 12, 31)), ["2032-03-08"]);
    }
    #[test]
    fn the_last_year_there_is_is_no_leap_year() {
        let r = rule(Freq::Yearly, |r| r.byday = vec![(-1, 5)]);
        assert_eq!(all(&r, d(9999, 1, 1), d(9999, 1, 2), d(9999, 12, 31)), ["9999-12-25"]);
    }
    #[test]
    fn a_rule_that_never_falls_ends_all_the_same() {
        let r = rule(Freq::Monthly, |r| (r.bymonth, r.bymonthday) = (vec![2], vec![30]));
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 1), d(9999, 12, 31)), ["2027-01-01"]);
        let r = rule(Freq::Daily, |r| (r.count, r.interval) = (Some(u32::MAX), u32::MAX));
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 1), d(9999, 12, 31)), ["2027-01-01"]);
        let r = rule(Freq::Yearly, |r| (r.interval, r.byday, r.bysetpos) = (u32::MAX, vec![(99, 6), (-99, 0)], vec![0, 999, -999]));
        assert_eq!(all(&r, d(2027, 1, 1), d(1, 1, 1), d(9999, 12, 31)), ["2027-01-01"]);
        let r = Rule::new(Freq::Daily);
        assert_eq!(all(&r, d(2027, 1, 1), d(2027, 1, 1), d(9999, 12, 31)).len(), MOST_DAYS);
        assert!(all(&r, d(2027, 1, 1), d(2027, 2, 1), d(2027, 1, 1)).is_empty());
    }
    /// Any rule that can be written down, from a seed.
    fn any(next: &mut impl FnMut(u64) -> u64) -> (Rule, Date) {
        let mut r = Rule::new([Freq::Daily, Freq::Weekly, Freq::Monthly, Freq::Yearly][next(4) as usize]);
        r.interval = [0, 1, 1, 2, 3, 7, 400, u32::MAX][next(8) as usize];
        r.count = (next(4) == 0).then(|| next(30) as u32);
        let start = d(2026, 1, 1).plus(next(900) as i64);
        r.until = (next(4) == 0).then(|| start.plus(next(900) as i64));
        r.byday = (0..next(3)).map(|_| ([0i8, 1, 2, -1, -5, 53][next(6) as usize], next(7) as u8)).collect();
        r.bymonthday = (0..next(3).saturating_sub(1)).map(|_| [1i8, 15, 29, 31, -1, -31][next(6) as usize]).collect();
        r.bymonth = (0..next(3).saturating_sub(1)).map(|_| 1 + next(12) as u8).collect();
        r.bysetpos = (0..next(3).saturating_sub(1)).map(|_| [1i16, 2, -1, -30][next(4) as usize]).collect();
        r.wkst = next(7) as u8;
        r.clamp = next(2) == 0;
        (r, start)
    }
    #[test]
    fn days_come_in_order_and_a_window_shows_the_same_days_as_the_whole() {
        let mut seed = 0x9E37_79B9u64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for round in 0..1500 {
            let (rule, start) = any(&mut next);
            let all = days(&rule, start, start, start.plus(990));
            assert!(all.windows(2).all(|w| w[0] < w[1]), "{round} {rule:?} {start:?}");
            assert!(all.iter().all(|x| *x >= start && rule.until.is_none_or(|u| *x <= u)), "{round} {rule:?} {start:?}");
            assert!(rule.count.is_none_or(|c| all.len() <= c.max(1) as usize), "{round} {rule:?}");
            // The beginning is always the first of them, unless the rule ends before it.
            assert_eq!(all.first(), rule.until.is_none_or(|u| start <= u).then_some(&start), "{round} {rule:?}");
            // What was skipped to get to a later window is not missed.
            let from = start.plus(next(750) as i64);
            let to = from.plus(next(200) as i64);
            let within: Vec<Date> = all.iter().copied().filter(|x| (from..=to).contains(x)).collect();
            assert_eq!(days(&rule, start, from, to), within, "{round} {rule:?} {start:?} {from:?} {to:?}");
        }
    }
    #[test]
    fn nothing_past_the_end_of_the_calendar() {
        let end = d(9999, 12, 31);
        for freq in [Freq::Daily, Freq::Weekly, Freq::Monthly, Freq::Yearly] {
            let mut r = Rule::new(freq);
            assert!(days(&r, d(9999, 12, 1), d(9999, 12, 1), end).iter().all(|x| *x <= end), "{freq:?}");
            r.interval = u32::MAX;
            assert_eq!(days(&r, d(9999, 12, 1), d(9999, 12, 1), end), [d(9999, 12, 1)], "{freq:?}");
            assert_eq!(days(&r, end, d(1, 1, 1), end), [end], "{freq:?}");
        }
        assert_eq!(days(&Rule::new(Freq::Daily), end, end, d(2000, 1, 1)), []);
    }
}
