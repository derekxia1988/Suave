//! What somebody means who types "dentist 15:00", "lunch 12-13 with Ana", "birthday Ana every year" or "holiday until Friday":
//! the day, the time, how often and when to remind, in plain English with the clock of 24 or of 12 hours. Whatever is not
//! understood is the title, and nothing is made up: a number alone is no time, and words in quotes are only words.
//!
//! A day that the line does not name is the one the calendar has chosen (`base`). "Tomorrow" is always the day after today.
use super::agenda::{hm, iso, lead_words, read_iso, unit_minutes, Entry, Remind, Repeat, MORNING, MOST_LEAD};
use super::date::{clock, month_length, Date, DAYS, DAYS_LONG, MONTHS};

/// What the words are read against.
#[derive(Clone, Copy, Debug)]
pub struct When {
    pub base: Date,
    pub today: Date,
    /// The time of day now, in minutes.
    pub now: u16,
    /// "3/4" is the fourth of March, not the third of April.
    pub month_first: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    /// Empty if nothing is left to call it.
    pub title: String,
    pub date: Date,
    pub last: Date,
    pub time: Option<(u16, Option<u16>)>,
    pub repeat: Repeat,
    pub until: Option<Date>,
    pub remind: Remind,
}
impl Phrase {
    /// As an event to be added, or to stand in the place of `old`.
    pub fn entry(&self, old: Option<&Entry>) -> Entry {
        let mut e = Entry::new(&self.title, self.date);
        (e.last, e.time, e.repeat, e.until, e.remind) = (self.last, self.time, self.repeat, self.until, self.remind);
        // The days that were left out stay left out.
        if let Some(old) = old.filter(|_| self.repeat != Repeat::Never) {
            e.not = old.not.clone();
        }
        e
    }
}

struct Word {
    raw: String,
    /// In small letters and without the marks that may follow a word.
    low: String,
    quoted: bool,
}
fn words(text: &str) -> Vec<Word> {
    let mut all = vec![];
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        // Each kind of quote is closed by its own: a title in straight ones may hold the others.
        let straight = rest.strip_prefix('"').and_then(|r| r.split_once('"'));
        let curly = || rest.strip_prefix('\u{201c}').and_then(|r| r.split_once(['\u{201d}', '"']));
        if let Some((inner, after)) = straight.or_else(curly) {
            all.push(Word { raw: inner.trim().into(), low: String::new(), quoted: true });
            rest = after.trim_start();
            continue;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let raw = &rest[..end];
        let low = raw.to_lowercase();
        let mut low = low.trim_end_matches([',', ';', ':', '.', '!', '?']).to_string();
        for (long, short) in [("a.m", "am"), ("p.m", "pm")] {
            if low.ends_with(long) {
                low.truncate(low.len() - long.len());
                low += short;
            }
        }
        all.push(Word { raw: raw.into(), low, quoted: false });
        rest = rest[end..].trim_start();
    }
    all
}

struct Line<'a> {
    w: &'a [Word],
    when: When,
    /// The part of the day that was named: before noon or after it.
    part: Option<bool>,
    /// "tonight": twelve and the small hours are those after it.
    tonight: bool,
}

fn number(s: &str) -> Option<u32> {
    (!s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}
/// "a", "an", a number written out up to twelve, or one in figures.
fn count(s: &str) -> Option<u32> {
    const WRITTEN: [&str; 12] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    match s {
        "a" | "an" => Some(1),
        _ => WRITTEN.iter().position(|w| *w == s).map_or_else(|| number(s), |k| Some(k as u32 + 1)),
    }
}
/// "3", "3rd", "21st"
fn day_number(s: &str) -> Option<(u8, bool)> {
    let bare = ["st", "nd", "rd", "th"].iter().find_map(|e| s.strip_suffix(e));
    let n = number(bare.unwrap_or(s)).filter(|n| (1..=31).contains(n))?;
    Some((n as u8, bare.is_some()))
}
fn month_word(s: &str) -> Option<u8> {
    if s == "sept" {
        return Some(9);
    }
    MONTHS.iter().position(|m| m.eq_ignore_ascii_case(s) || s.len() == 3 && m[..3].eq_ignore_ascii_case(s)).map(|i| i as u8 + 1)
}
/// The day of the week, 0 for Monday, and whether it was written short.
fn weekday_word(s: &str) -> Option<(usize, bool)> {
    if let Some(i) = DAYS_LONG.iter().position(|d| d.eq_ignore_ascii_case(s) || s.strip_suffix('s').is_some_and(|s| d.eq_ignore_ascii_case(s))) {
        return Some((i, false));
    }
    let short = match s {
        "tues" => Some(1),
        "weds" => Some(2),
        "thur" | "thurs" => Some(3),
        _ => DAYS.iter().position(|d| d.eq_ignore_ascii_case(s)),
    };
    short.map(|i| (i, true))
}
/// The first such day of the week from `from` on.
fn next_weekday(from: Date, day: usize) -> Date {
    from.plus(((day + 7 - from.weekday()) % 7) as i64)
}
fn months_on(d: Date, n: u32) -> Date {
    let first = d.first_of(n.min(1200) as i32);
    Date { d: d.d.min(month_length(first.y, first.m)), ..first }
}

/// A time of day as it was written.
#[derive(Clone, Copy)]
struct Clock {
    h: u32,
    m: u32,
    pm: Option<bool>,
    /// Only a number: not a time unless something says so.
    bare: bool,
    /// "03:00", with both figures of the hour: as the clock of 24 hours writes it, so nothing is guessed about it.
    exact: bool,
}
fn one_clock(s: &str) -> Option<Clock> {
    let (s, pm) = match s.strip_suffix("am").map(|r| (r, false)).or_else(|| s.strip_suffix("pm").map(|r| (r, true))) {
        Some((r, pm)) => (r, Some(pm)),
        None => (s, None),
    };
    let two = |p: &str| number(p).filter(|_| p.len() <= 2);
    let (h, m, bare) = if let Some((h, m)) = s.split_once(':').or_else(|| s.split_once('.').filter(|_| pm.is_some())) {
        (two(h)?, two(m).filter(|_| m.len() == 2)?, false)
    } else if let Some((h, m)) = s.split_once('h') {
        // "15h" and "15h30".
        (two(h)?, if m.is_empty() { 0 } else { two(m).filter(|_| m.len() == 2)? }, false)
    } else {
        (two(s)?, 0, pm.is_none())
    };
    let exact = pm.is_none() && s.find(':') == Some(2);
    let fits = m < 60 && if pm.is_some() { (1..=12).contains(&h) } else { h < 24 };
    fits.then_some(Clock { h, m, pm, bare, exact })
}
impl Clock {
    /// In minutes from midnight. `guess`: a small number without "am" or "pm" is in the afternoon.
    fn minutes(self, guess: bool) -> u16 {
        let h = match self.pm {
            Some(pm) => self.h % 12 + if pm { 12 } else { 0 },
            None if guess && (1..7).contains(&self.h) => self.h + 12,
            None => self.h,
        };
        (h * 60 + self.m) as u16
    }
}
/// From one to another: what is said of one end holds for the other where that makes sense.
fn range(mut a: Clock, mut b: Clock) -> (u16, u16) {
    match (a.pm, b.pm) {
        (None, Some(pm)) if a.h <= 12 && a.h > 0 => {
            a.pm = Some(pm);
            // "11-1pm" begins in the morning.
            if a.minutes(false) > b.minutes(false) {
                a.pm = Some(!pm);
            }
        }
        (Some(pm), None) if b.h <= 12 && b.h > 0 => {
            b.pm = Some(pm);
            if b.minutes(false) < a.minutes(false) {
                b.pm = Some(!pm);
            }
        }
        _ => {}
    }
    let open = a.pm.is_none() && b.pm.is_none();
    // "3-4" is in the afternoon. Not "6-12", which would end before it began, nor what is written as "02:00".
    let guess = open && !a.exact && !b.exact && (1..7).contains(&a.h) && (a.h..12).contains(&b.h);
    let (from, mut to) = (a.minutes(guess), b.minutes(guess));
    // "9-5" ends in the afternoon.
    if to <= from && open && !b.exact && b.h < 12 && to + 720 > from && to + 720 < 1440 {
        to += 720;
    }
    (from, to)
}
/// "morning" and the like: whether it is after noon.
fn part_word(s: &str) -> Option<bool> {
    match s {
        "morning" => Some(false),
        "afternoon" | "evening" | "night" => Some(true),
        _ => None,
    }
}
const TO: [&str; 6] = ["to", "-", "\u{2013}", "till", "until", "til"];

/// What a stretch of words that was taken says.
enum Said {
    Day(Date, Option<Date>),
    Time(u16, Option<u16>),
    /// A time counted from now, with the day that falls on.
    Then(Date, u16),
    Every(Repeat, Option<usize>),
    /// The last day, as yet unread: where it stands.
    Until(usize),
    ForDays(u32),
    ForMinutes(u32),
    Remind(Remind),
    Nothing,
}

impl Line<'_> {
    /// A part of the day said at `i`, how many words that takes, and whether it says that it is today.
    fn part_at(&self, i: usize) -> Option<(bool, usize, bool)> {
        if self.w.get(i)?.quoted {
            return None;
        }
        let part = |k: usize| part_word(self.low(k));
        match self.low(i) {
            "in" if self.low(i + 1) == "the" => part(i + 2).map(|p| (p, 3, false)),
            "at" if self.low(i + 1) == "night" => Some((true, 2, false)),
            "this" => part(i + 1).map(|p| (p, 2, true)),
            _ => {
                let before = self.low(i.checked_sub(1)?);
                let day = matches!(before, "today" | "tomorrow" | "tmrw" | "tmr" | "yesterday") || weekday_word(before).is_some();
                part(i).filter(|_| day).map(|p| (p, 1, false))
            }
        }
    }
    /// The place of the next word if it is a weekday that belongs to the one at `i`: "mon, tue", "mon and tue", "mon & tue".
    fn next_day(&self, i: usize) -> Option<usize> {
        let joint = matches!(self.low(i + 1), "and" | "&" | "+") || self.w.get(i + 1).is_some_and(|w| w.raw == ",");
        let comma = self.w.get(i).is_some_and(|w| w.raw.ends_with(','));
        let k = i + 1 + joint as usize;
        (weekday_word(self.low(k)).is_some() && (joint || comma)).then_some(k)
    }
    /// Is the weekday at `i` one of several that something is to happen on? Several days a week are not to be had, and one of them alone
    /// would be wrong.
    fn one_of_several(&self, i: usize) -> bool {
        // From the first of such a row, which may begin with "every".
        let first = (0..i).find(|k| {
            let mut at = *k;
            weekday_word(self.low(at)).is_some() && std::iter::from_fn(|| self.next_day(at).inspect(|n| at = *n)).any(|n| n == i)
        });
        let first = first.unwrap_or(i);
        if first == i && self.next_day(i).is_none() {
            return false;
        }
        let every = first > 0 && matches!(self.low(first - 1), "every" | "each");
        let each = matches!(self.low(first).strip_suffix('s'), Some(d) if DAYS_LONG.iter().any(|l| l.eq_ignore_ascii_case(d)));
        // An "and" anywhere in the row, as in "Mon, Wed and Fri".
        let mut at = first;
        let joined = std::iter::from_fn(|| self.next_day(at).inspect(|n| at = *n)).any(|n| matches!(self.low(n - 1), "and" | "&" | "+"));
        // "friday, saturday" without any of that may be a day and something else.
        every || each || joined
    }
    fn low(&self, i: usize) -> &str {
        self.w.get(i).map_or("", |w| w.low.as_str())
    }
    /// A length of time: "30m", "30 min", "half an hour", "1h30", "an hour and a half", "1 hour and 30 minutes". The number, the
    /// minutes of its unit, and how many words.
    fn length(&self, i: usize) -> Option<(u32, u32, usize)> {
        if self.low(i) == "half" && matches!(self.low(i + 1), "a" | "an") && unit_minutes(self.low(i + 2)) == Some(60) {
            return Some((30, 1, 3));
        }
        // "1h30", "1h30m"
        if let Some((h, m)) = self.low(i).split_once('h') {
            let m = m.strip_suffix("min").or_else(|| m.strip_suffix('m')).unwrap_or(m);
            if let (Some(h), Some(m)) = (number(h), number(m).filter(|m| *m < 60)) {
                return Some((h * 60 + m, 1, 1));
            }
        }
        let (n, unit, used) = self.one_length(i)?;
        if unit == 60 {
            let and = (self.low(i + used) == "and") as usize;
            let k = i + used + and;
            if and == 1 && self.low(k) == "a" && self.low(k + 1) == "half" {
                return Some((n * 60 + 30, 1, used + 3));
            }
            if let Some((m, 1, more)) = self.one_length(k).filter(|l| l.0 < 60) {
                return Some((n * 60 + m, 1, used + and + more));
            }
        }
        Some((n, unit, used))
    }
    /// A number with its unit, in one word or two.
    fn one_length(&self, i: usize) -> Option<(u32, u32, usize)> {
        let s = self.low(i);
        let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 && digits < s.len() {
            return Some((number(&s[..digits])?, unit_minutes(&s[digits..])?, 1));
        }
        Some((count(s)?, unit_minutes(self.low(i + 1))?, 2))
    }
    fn remind(&self, i: usize) -> Option<(Said, usize)> {
        if self.low(i) == "no" && matches!(self.low(i + 1), "reminder" | "alert") {
            return Some((Said::Remind(Remind::Never), 2));
        }
        let named = matches!(self.low(i), "remind" | "reminder" | "alert");
        let mut j = i + named as usize;
        if named {
            if self.low(j) == "off" {
                return Some((Said::Remind(Remind::Never), j + 1 - i));
            }
            if self.low(j) == "at" && (self.low(j + 1) == "time" || self.low(j + 1) == "the" && self.low(j + 2) == "time") {
                j += if self.low(j + 1) == "the" { 3 } else { 2 };
                return Some((Said::Remind(Remind::Before(0)), j - i));
            }
        }
        let (n, unit, used) = self.length(j)?;
        j += used;
        let before = matches!(self.low(j), "before" | "early" | "earlier" | "ahead");
        // "30 min" alone may be how long it takes.
        if !named && !before {
            return None;
        }
        Some((Said::Remind(Remind::Before(n.saturating_mul(unit).min(MOST_LEAD))), j + before as usize - i))
    }
    fn every(&self, i: usize) -> Option<(Said, usize)> {
        let simple = |r| Some((Said::Every(r, None), 1));
        match self.low(i) {
            "daily" => return simple(Repeat::Daily),
            "weekly" => return simple(Repeat::Weekly(1)),
            "fortnightly" => return simple(Repeat::Weekly(2)),
            "monthly" => return simple(Repeat::Monthly(1)),
            "yearly" | "annually" => return simple(Repeat::Yearly(1)),
            "weekdays" => return simple(Repeat::Weekdays),
            "on" if self.low(i + 1) == "weekdays" => return Some((Said::Every(Repeat::Weekdays, None), 2)),
            "every" | "each" => {}
            word => {
                // "on Mondays"
                let on = (word == "on") as usize;
                let day = self.low(i + on);
                let (d, _) = weekday_word(day).filter(|(_, short)| !short && day.ends_with("days") && !self.one_of_several(i + on))?;
                return Some((Said::Every(Repeat::Weekly(1), Some(d)), 1 + on));
            }
        }
        let of = |unit: &str, n: u16| match unit {
            "week" | "weeks" => Some(Repeat::Weekly(n)),
            "month" | "months" => Some(Repeat::Monthly(n)),
            "year" | "years" => Some(Repeat::Yearly(n)),
            "day" | "days" => Some(if n == 1 { Repeat::Daily } else { Repeat::Days(n) }),
            _ => None,
        };
        let next = self.low(i + 1);
        if next == "weekday" || next == "weekdays" {
            return Some((Said::Every(Repeat::Weekdays, None), 2));
        }
        if let Some((day, _)) = weekday_word(next) {
            if self.one_of_several(i + 1) {
                return None;
            }
            return Some((Said::Every(Repeat::Weekly(1), Some(day)), 2));
        }
        // "every other week", "every two fridays"
        if let Some(n) = if next == "other" { Some(2) } else { count(next).filter(|n| *n > 0) } {
            let n = n.min(999) as u16;
            if let Some((day, _)) = weekday_word(self.low(i + 2)) {
                return (!self.one_of_several(i + 2)).then_some((Said::Every(Repeat::Weekly(n), Some(day)), 3));
            }
            return Some((Said::Every(of(self.low(i + 2), n)?, None), 3));
        }
        Some((Said::Every(of(next, 1)?, None), 2))
    }
    /// A day, said from `from` on. A date without a year is the next such day from `after` on: today for a beginning, and
    /// the beginning for an end, so that "28 dec to 3 jan" goes over the new year. Says how many words it took.
    fn day(&self, i: usize, from: Date, after: Date, loose: bool) -> Option<(Said, usize)> {
        let on = self.low(i) == "on";
        let j = i + on as usize;
        let prefixed = on || loose;
        let done = |d: Date, end: usize| Some((Said::Day(d, None), end - i));
        let today = self.when.today;
        let word = self.low(j);
        match word {
            "today" | "tonight" => return done(today, j + 1),
            "tomorrow" | "tmrw" | "tmr" | "tomorow" | "tommorow" => return done(today.plus(1), j + 1),
            "yesterday" => return done(today.plus(-1), j + 1),
            "day" if self.low(j + 1) == "after" && self.low(j + 2) == "tomorrow" => return done(today.plus(2), j + 3),
            "next" => {
                let next = self.low(j + 1);
                if let Some((d, _)) = weekday_word(next) {
                    return done(next_weekday(from.plus(1), d), j + 2);
                }
                return match next {
                    "week" => done(from.plus(7), j + 2),
                    "month" => done(months_on(from, 1), j + 2),
                    "year" => done(months_on(from, 12), j + 2),
                    _ => None,
                };
            }
            // Without a time "this afternoon" is today, and the part of the day stays in the title.
            "this" if self.part.is_none() && part_word(self.low(j + 1)).is_some() => return done(today, j + 1),
            "this" => {
                let (d, _) = weekday_word(self.low(j + 1))?;
                return done(next_weekday(from, d), j + 2);
            }
            "in" => {
                let n = count(self.low(j + 1))?;
                let d = match self.low(j + 2) {
                    "day" | "days" => today.plus(n.into()),
                    "week" | "weeks" => today.plus(i64::from(n) * 7),
                    "month" | "months" => months_on(today, n),
                    "year" | "years" => months_on(today, n.saturating_mul(12)),
                    _ => return None,
                };
                return done(d, j + 3);
            }
            _ => {}
        }
        if let Some((d, short)) = weekday_word(word) {
            if matches!(self.low(j.wrapping_sub(1)), "every" | "each") || self.one_of_several(j) {
                return None;
            }
            // "sat", "sun" and "wed" are words as well.
            let sure = prefixed
                || !short
                || !matches!(word, "sat" | "sun" | "wed")
                || one_clock(self.low(j + 1)).is_some_and(|c| !c.bare)
                || j > 0 && one_clock(self.low(j - 1)).is_some_and(|c| !c.bare);
            if !sure {
                return None;
            }
            // "Friday 8 January": the date counts.
            if let Some((Said::Day(d, last), used)) = self.date(j + 1, after, false) {
                return Some((Said::Day(d, last), j + 1 + used - i));
            }
            return done(next_weekday(from, d), j + 1);
        }
        if word == "the" || on {
            let k = j + (word == "the") as usize;
            if let Some((d, true)) = day_number(self.low(k)) {
                if month_word(self.low(k + 1)).is_none() && self.low(k + 1) != "of" {
                    let found = (0..24).map(|m| from.first_of(m)).filter_map(|f| Date::new(f.y, f.m, d)).find(|x| *x >= from)?;
                    return done(found, k + 1);
                }
            }
            if word == "the" {
                return self.date(k, after, true).map(|(s, used)| (s, k + used - i));
            }
        }
        // A date in numbers or with the name of its month.
        self.date(j, after, prefixed || j + 1 == self.w.len()).map(|(s, used)| (s, j + used - i))
    }
    /// A date: "2027-01-03", "3.1.2027", "3/1", "3 jan", "january 3rd 2027", "3-5 jan", "jan 3-5". `loose`: "3/1" is one here.
    fn date(&self, i: usize, after: Date, loose: bool) -> Option<(Said, usize)> {
        let word = self.low(i);
        if let Some(d) = read_iso(word) {
            return Some((Said::Day(d, None), 1));
        }
        if let Some((a, b)) = word.split_once("..") {
            let (a, b) = (read_iso(a)?, read_iso(b)?);
            return Some((Said::Day(a.min(b), Some(a.max(b))), 1));
        }
        // Without a year it is the next such day.
        let soon = |m: u8, d: u8| (after.y..after.y + 5).filter_map(|y| Date::new(y, m, d)).find(|x| *x >= after);
        let year = |k: usize| number(self.low(k)).filter(|y| (1900..=9999).contains(y) && self.low(k).len() == 4);
        let dated = |d: u8, m: u8, y: Option<u32>| match y {
            Some(y) => Date::new(y as i32, m, d),
            None => soon(m, d),
        };
        let dots: Vec<&str> = word.split('.').collect();
        if let [d, m, y] = dots[..] {
            let date = Date::new(number(y).filter(|_| y.len() == 4)? as i32, number(m)? as u8, number(d)? as u8)?;
            return Some((Said::Day(date, None), 1));
        }
        if let Some((a, rest)) = word.split_once('/') {
            let (b, y) = rest.split_once('/').map_or((rest, None), |(b, y)| (b, Some(y)));
            let y = match y {
                Some(y) => Some(number(y).filter(|_| y.len() == 4)?),
                None => None,
            };
            if !loose && y.is_none() {
                return None;
            }
            let (a, b) = (number(a)?, number(b)?);
            let (d, m) = if self.when.month_first { (b, a) } else { (a, b) };
            return Some((Said::Day(dated(u8::try_from(d).ok()?, u8::try_from(m).ok()?, y)?, None), 1));
        }
        // "3", "3rd" or "3-5".
        let days = |s: &str| -> Option<(u8, u8)> {
            match s.split_once(['-', '\u{2013}']) {
                Some((a, b)) => Some((day_number(a)?.0, day_number(b)?.0)),
                None => day_number(s).map(|d| (d.0, d.0)),
            }
        };
        let to = |k: usize| matches!(self.low(k), "to" | "-" | "\u{2013}").then(|| day_number(self.low(k + 1))).flatten().map(|d| d.0);
        let (days, month, mut used) = if let Some((a, b)) = days(word) {
            // "3 to 5 jan"
            if let (Some(b), Some(m)) = (to(i + 1), month_word(self.low(i + 3))) {
                ((a, b), m, 4)
            } else {
                let of = (self.low(i + 1) == "of") as usize;
                let m = month_word(self.low(i + 1 + of))?;
                // "12-13 May 5" is from twelve to one on the fifth.
                if a != b && day_number(self.low(i + 2 + of)).is_some() {
                    return None;
                }
                ((a, b), m, 2 + of)
            }
        } else {
            let m = month_word(word)?;
            let (a, b) = days(self.low(i + 1))?;
            // "jan 3 to 5"
            to(i + 2).filter(|_| a == b).map_or(((a, b), m, 2), |b| ((a, b), m, 4))
        };
        let y = year(i + used);
        used += y.is_some() as usize;
        let first = dated(days.0, month, y)?;
        let last = if days.1 != days.0 { Some(Date::new(first.y, month, days.1).filter(|l| *l > first)?) } else { None };
        Some((Said::Day(first, last), used))
    }
    /// A time or a stretch of time. Says how many words.
    fn time(&self, i: usize) -> Option<(Said, usize)> {
        let from = self.low(i) == "from";
        let at = matches!(self.low(i), "at" | "@");
        let mut j = i + (at || from) as usize;
        if self.low(i) == "in" {
            let (n, unit, used) = self.length(i + 1)?;
            if unit > 60 {
                return None;
            }
            let minutes = i64::from(self.when.now) + i64::from(n.saturating_mul(unit).min(100_000));
            return Some((Said::Then(self.when.today.plus(minutes / 1440), (minutes % 1440) as u16), 1 + used));
        }
        let word = self.low(j).trim_start_matches('@');
        let at = at || self.low(j).starts_with('@');
        match word {
            "noon" | "midday" => return Some((Said::Time(720, None), j + 1 - i)),
            "midnight" => return Some((Said::Time(0, None), j + 1 - i)),
            _ => {}
        }
        // "12 midnight"
        if let ("12", "noon" | "midday" | "midnight") = (word, self.low(j + 1)) {
            return Some((Said::Time(if self.low(j + 1) == "midnight" { 0 } else { 720 }, None), j + 2 - i));
        }
        // "tonight at 8": the part of the day that was named says which half of it is meant.
        let half = |mut c: Clock| {
            if self.tonight && c.pm.is_none() && !c.exact && (c.h == 12 || (1..=4).contains(&c.h)) {
                // Twelve is midnight, and one is the hour after it.
                c.pm = Some(false);
            } else if let (Some(pm), None, false) = (self.part, c.pm, c.exact) {
                c.pm = (1..=12).contains(&c.h).then_some(pm);
            }
            c
        };
        // "12-13", "9-10am", "11am-1pm"
        if let Some((a, b)) = word.split_once(['-', '\u{2013}']) {
            let (a, mut b) = (one_clock(a)?, one_clock(b)?);
            if b.pm.is_none() {
                if let "am" | "pm" = self.low(j + 1) {
                    b.pm = Some(self.low(j + 1) == "pm");
                    b.bare = false;
                    j += 1;
                }
            }
            let (a, b) = range(if b.pm.is_none() { half(a) } else { a }, b);
            return Some((Said::Time(a, Some(b)), j + 1 - i));
        }
        // One time, with "am" or "pm" perhaps standing apart. "at 15.30" without "am" is a time too.
        let clocked = |k: usize| -> Option<(Clock, usize)> {
            let word = self.low(k).trim_start_matches('@');
            let dotted = || word.split_once('.').filter(|_| at || from).and_then(|(h, m)| one_clock(&format!("{h}:{m}")));
            let mut c = one_clock(word).or_else(dotted)?;
            if c.pm.is_none() {
                if let "am" | "pm" = self.low(k + 1) {
                    if (1..=12).contains(&c.h) {
                        (c.pm, c.bare) = (Some(self.low(k + 1) == "pm"), false);
                        return Some((c, 2));
                    }
                }
            }
            Some((c, 1))
        };
        let (a, used) = clocked(j)?;
        j += used;
        if TO.contains(&self.low(j)) {
            if let Some((b, used)) = clocked(j + 1) {
                // "15:00 until 5 January" is a time and a day.
                if (!b.bare || from) && month_word(self.low(j + 1 + used)).is_none() {
                    let (a, b) = range(if b.pm.is_none() { half(a) } else { a }, b);
                    return Some((Said::Time(a, Some(b)), j + 1 + used - i));
                }
            }
        }
        if a.bare && !at {
            return None;
        }
        let a = half(a);
        Some((Said::Time(a.minutes(a.bare || at && a.pm.is_none() && !a.exact && !self.low(j - 1).contains(':')), None), j - i))
    }
    /// What the words from `i` on say, if they say anything that is not yet known.
    fn take(&self, i: usize, have: &Have) -> Option<(Said, usize)> {
        if self.w[i].quoted {
            return None;
        }
        if !have.remind {
            if let Some(found) = self.remind(i) {
                return Some(found);
            }
        }
        if !have.every {
            if let Some(found) = self.every(i) {
                return Some(found);
            }
        }
        if let Some((_, used, today)) = self.part.and_then(|_| self.part_at(i)) {
            return Some((if today && !have.day { Said::Day(self.when.today, None) } else { Said::Nothing }, used));
        }
        let word = self.low(i);
        if word == "all" && self.low(i + 1) == "day" {
            return Some((Said::Nothing, 2));
        }
        if !have.until && matches!(word, "until" | "till" | "til" | "through" | "thru") {
            if let Some((_, used)) = self.day(i + 1, self.when.base, self.when.today, true) {
                return Some((Said::Until(i + 1), 1 + used));
            }
        }
        if word == "for" {
            if let Some((n, unit, used)) = self.length(i + 1) {
                return match unit {
                    u if u >= 1440 => Some((Said::ForDays(n.saturating_mul(u / 1440).clamp(1, 3660)), 1 + used)),
                    u => Some((Said::ForMinutes(n.saturating_mul(u).min(1440)), 1 + used)),
                };
            }
        }
        // "from monday to friday", "from 3 jan until 5 jan"
        if word == "from" && !have.day {
            let first = self.day(i + 1, self.when.base, self.when.today, true);
            if let Some((Said::Day(a, Some(b)), used)) = first {
                return Some((Said::Day(a, Some(b)), 1 + used));
            }
            if let Some((Said::Day(a, None), used)) = first {
                let j = i + 1 + used;
                if TO.contains(&self.low(j)) {
                    if let Some((Said::Day(b, _), more)) = self.day(j + 1, a, a, true) {
                        return Some((Said::Day(a, Some(b.max(a))), j + 1 + more - i));
                    }
                }
                return Some((Said::Day(a, None), j - i));
            }
        }
        if !have.day {
            if let Some((said, used)) = self.day(i, self.when.base, self.when.today, false) {
                // "3 jan to 5 jan", "on 3 jan to 5 jan"
                let j = i + used;
                let on = self.low(i) == "on";
                let written = self.date(i + on as usize, self.when.today, on).is_some();
                if let (Said::Day(a, None), true, true) = (&said, matches!(self.low(j), "to" | "-" | "\u{2013}"), written) {
                    if let Some((Said::Day(b, None), more)) = self.date(j + 1, *a, on) {
                        return Some((Said::Day(*a, Some(b.max(*a))), used + 1 + more));
                    }
                }
                return Some((said, used));
            }
        }
        if !have.time {
            if let Some(found) = self.time(i) {
                return Some(found);
            }
        }
        None
    }
}

#[derive(Default)]
struct Have {
    day: bool,
    time: bool,
    every: bool,
    until: bool,
    remind: bool,
}

pub fn read(text: &str, when: &When) -> Phrase {
    let w = words(text);
    let tonight = w.iter().any(|w| w.low == "tonight");
    let mut line = Line { w: &w, when: *when, part: None, tonight };
    line.part = (0..w.len()).find_map(|i| if line.low(i) == "tonight" { Some(true) } else { line.part_at(i).map(|p| p.0) });
    let p = understand(&line, when);
    if p.time.is_some() || line.part.is_none() {
        return p;
    }
    // Without a time the part of the day says something that is written nowhere else, and stays in the title.
    line.part = None;
    understand(&line, when)
}
fn understand(line: &Line, when: &When) -> Phrase {
    let w = line.w;
    let mut have = Have::default();
    let (mut day, mut last, mut time, mut repeat, mut weekday) = (None, None, None, Repeat::Never, None);
    // The day is the next one of a name, as in "on Monday".
    let mut named = false;
    let (mut until, mut days, mut minutes, mut remind) = (None, None, None, Remind::Usual);
    // Where "for 10 minutes" stood among the words that are left.
    let mut for_at = None;
    let mut left: Vec<&Word> = vec![];
    let mut i = 0;
    // "remind me to call Ana"
    let asked_to = line.low(0) == "remind" && line.low(1) == "me";
    if asked_to {
        i = if line.low(2) == "to" { 3 } else { 2 };
        remind = Remind::Before(0);
    }
    while i < w.len() {
        let Some((said, used)) = line.take(i, &have) else {
            left.push(&w[i]);
            i += 1;
            continue;
        };
        match said {
            Said::Day(a, b) => {
                let by_name = |k: usize| weekday_word(line.low(k)).is_some();
                named = (i..i + used).any(by_name) && (i..i + used).all(|k| by_name(k) || matches!(line.low(k), "on" | "this"));
                (day, last, have.day) = (Some(a), b, true);
            }
            Said::Time(a, b) => (time, have.time) = (Some((a, b)), true),
            Said::Then(d, m) => (day, time, have.day, have.time) = (Some(d), Some((m, None)), true, true),
            Said::Every(r, d) => (repeat, weekday, have.every) = (r, d, true),
            Said::Until(at) => (until, have.until) = (Some(at), true),
            Said::ForDays(n) => days = Some(n),
            Said::ForMinutes(n) => (minutes, for_at) = (Some(n), Some((left.len(), i, used))),
            Said::Remind(r) => (remind, have.remind) = (r, true),
            Said::Nothing => {}
        }
        i += used.max(1);
    }
    // With no time it begins at, how long it takes can only be told by the title.
    if let (None, Some((at, i, used))) = (time, for_at) {
        left.splice(at..at, &w[i..i + used]);
    }
    let mut date = day.or_else(|| weekday.map(|d| next_weekday(when.base, d))).unwrap_or(when.base);
    // "tonight at midnight" is the night after today.
    if line.tonight && day == Some(when.today) && time.is_some_and(|t| t.0 < 5 * 60) {
        date = date.plus(1);
        last = last.map(|l| l.plus(1));
    }
    // To be reminded of something that is over helps nobody.
    if asked_to && date == when.today {
        let at = time.map_or(MORNING, |t| t.0);
        let unsaid = day.is_none() && weekday.is_none() && when.base == when.today;
        if at > when.now {
        } else if unsaid {
            date = date.plus(1);
        } else if named && repeat == Repeat::Never {
            date = date.plus(7);
        } else if day.is_some() && time.is_none() {
            // "today", with nine o'clock gone by: the next full hour, or the evening for "tonight".
            let next = (when.now / 60 + 1) * 60;
            let next = if line.tonight { next.max(20 * 60) } else { next };
            time = Some((next.min(1439), None));
        }
    }
    // The last day counts from the first.
    let until = until.and_then(|at| match line.day(at, date, date, true) {
        Some((Said::Day(d, _), _)) => Some(d.max(date)),
        _ => None,
    });
    if let (Some((a, None)), Some(m)) = (time, minutes) {
        time = Some((a, Some(((u32::from(a) + m) % 1440) as u16)));
    }
    let mut last = last.unwrap_or(date).max(date);
    if let Some(n) = days {
        last = date.plus(i64::from(n) - 1);
    }
    let until = match until {
        Some(u) if repeat == Repeat::Never => {
            last = u;
            None
        }
        u => u,
    };
    // What stands in quotes is a title as it is.
    while left.last().is_some_and(|w| !w.quoted && matches!(w.raw.as_str(), "-" | "\u{2013}" | "," | "@")) {
        left.pop();
    }
    // "remind me in 20 minutes to stretch"
    while left.first().is_some_and(|w| !w.quoted && (matches!(w.raw.as_str(), "-" | "\u{2013}" | "," | ":") || asked_to && w.raw.eq_ignore_ascii_case("to"))) {
        left.remove(0);
    }
    let quoted = left.last().is_some_and(|w| w.quoted);
    let mut title = left.iter().map(|w| w.raw.as_str()).collect::<Vec<_>>().join(" ");
    if !quoted {
        title.truncate(title.trim_end_matches(',').len());
    }
    Phrase { title, date, last, time, repeat, until, remind }
}

/// The day that is asked about in the search: "25 dec", "next friday", "days until 3 jan". Nothing but the day may be there.
pub fn day_asked(typed: &str, when: &When) -> Option<Date> {
    const ASKS: [&str; 7] = ["days until ", "days till ", "days to ", "how many days until ", "how long until ", "when is ", "what day is "];
    let t = typed.trim().trim_end_matches('?').trim_end();
    let asked = ASKS.iter().find_map(|a| t.get(..a.len()).filter(|h| h.eq_ignore_ascii_case(a)).map(|_| &t[a.len()..]));
    let w = words(asked.unwrap_or(t));
    // Without one of those words "fri" or "mon" is rather the beginning of a name.
    if asked.is_none() && matches!(&w[..], [one] if weekday_word(&one.low).is_some_and(|d| d.1)) {
        return None;
    }
    let line = Line { w: &w, when: *when, part: None, tonight: false };
    // Without one of those words, "sat" and "3/4" alone are read with care.
    match line.day(0, when.today, when.today, asked.is_some()) {
        Some((Said::Day(d, None), used)) if used == w.len() && w.iter().all(|w| !w.quoted) => Some(d),
        _ => None,
    }
}

/// What was typed in the search, if it says itself that it is for the calendar: "event dentist tomorrow 15:00", "remind me to
/// call Ana at 5". Nothing is guessed at without such a first word.
pub fn asked(typed: &str) -> Option<&str> {
    let t = typed.trim_start();
    let starts = |word: &str| t.get(..word.len()).is_some_and(|w| w.eq_ignore_ascii_case(word));
    for word in ["event", "new event", "add event"] {
        if starts(word) {
            let rest = &t[word.len()..];
            let rest = rest.strip_prefix(':').or_else(|| rest.starts_with(' ').then_some(rest))?;
            return Some(rest.trim()).filter(|r| !r.is_empty());
        }
    }
    (starts("remind me ") && t.len() > "remind me ".len()).then_some(t.trim_end())
}

/// An event as somebody would type it on its own first day, to be changed. Read again, it says the same.
pub fn typed(e: &Entry) -> String {
    let mut rest = String::new();
    if let Some((a, b)) = e.time {
        rest += &format!(" {}", hm(a));
        if let Some(b) = b {
            rest += &format!("-{}", hm(b));
        }
    }
    if e.last > e.date {
        // With a repetition "until" would end that instead.
        rest += &if e.repeat == Repeat::Never { format!(" until {}", iso(e.last)) } else { format!(" for {} days", e.long() + 1) };
    }
    let every = |n: u16, one: &str| if n <= 1 { format!(" every {one}") } else { format!(" every {n} {one}s") };
    rest += &match e.repeat {
        Repeat::Never => String::new(),
        Repeat::Daily => " every day".into(),
        Repeat::Days(n) => every(n, "day"),
        Repeat::Weekdays => " every weekday".into(),
        Repeat::Weekly(n) => every(n, "week"),
        Repeat::Monthly(n) => every(n, "month"),
        Repeat::Yearly(n) => every(n, "year"),
    };
    if let Some(u) = e.until {
        rest += &format!(" until {}", iso(u));
    }
    rest += &match e.remind {
        Remind::Usual => String::new(),
        Remind::Never => " no reminder".into(),
        Remind::Before(0) => " remind at time".into(),
        Remind::Before(m) => format!(" remind {}", lead_words(m)),
    };
    let plain = format!("{}{rest}", e.title);
    let when = When { base: e.date, today: e.date, now: 0, month_first: false };
    let b = read(&plain, &when);
    if (&b.title, b.date, b.last, b.time, b.repeat, b.until, b.remind) == (&e.title, e.date, e.last, e.time, e.repeat, e.until, e.remind) {
        plain
    } else {
        format!("\"{}\"{rest}", e.title.replace('"', "'"))
    }
}

/// What was understood, in a few words: "Mon 28 Dec · 15:00 – 16:00 · every week · 30 min before".
pub fn said(p: &Phrase, today: Date, h24: bool, usual: Option<u32>) -> String {
    let day = |d: Date| {
        let year = if d.y == today.y { String::new() } else { format!(" {}", d.y) };
        format!("{} {} {}{year}", DAYS[d.weekday()], d.d, &MONTHS[d.m as usize - 1][..3])
    };
    let mut all = vec![if p.last > p.date { format!("{} \u{2013} {}", day(p.date), day(p.last)) } else { day(p.date) }];
    let at = |m: u16| clock(i64::from(m) * 60, h24);
    all.push(match p.time {
        None => "all day".into(),
        Some((a, None)) => at(a),
        Some((a, Some(b))) => format!("{} \u{2013} {}", at(a), at(b)),
    });
    let every = |n: u16, one: &str| if n <= 1 { format!("every {one}") } else { format!("every {n} {one}s") };
    match p.repeat {
        Repeat::Never => {}
        Repeat::Daily => all.push("every day".into()),
        Repeat::Days(n) => all.push(every(n, "day")),
        Repeat::Weekdays => all.push("on weekdays".into()),
        Repeat::Weekly(n) => all.push(every(n, "week")),
        Repeat::Monthly(n) => all.push(every(n, "month")),
        Repeat::Yearly(n) => all.push(every(n, "year")),
    }
    if let Some(u) = p.until {
        all.push(format!("until {}", day(u)));
    }
    let lead = match p.remind {
        Remind::Never => None,
        Remind::Before(m) => Some(m),
        Remind::Usual => usual,
    };
    all.push(match lead {
        None => "no reminder".into(),
        Some(0) if p.time.is_none() => "reminder at 9".into(),
        Some(0) => "reminder".into(),
        Some(m) => format!("{} before", lead_words(m)),
    });
    all.join(" \u{b7} ")
}

/// The day a task of the to-do list is meant for, if it says one plainly: "pay rent 2027-01-03", "call Ana 3 jan". Without
/// a year it is that day of whichever year is asked about.
pub fn named_day(text: &str) -> Option<(Option<i32>, u8, u8)> {
    let w = words(text);
    for (i, word) in w.iter().enumerate() {
        if let Some(d) = read_iso(word.low.trim_matches(['(', ')', '@'])) {
            return Some((Some(d.y), d.m, d.d));
        }
        let next = w.get(i + 1).map_or("", |w| w.low.as_str());
        let pair = month_word(next).zip(day_number(&word.low)).or_else(|| month_word(&word.low).zip(day_number(next)));
        if let Some((m, (d, _))) = pair {
            // "3 jan 2028": that year and no other.
            let year = w.get(i + 2).map(|w| w.low.as_str()).filter(|y| y.len() == 4);
            let year = year.and_then(number).map(|y| y as i32).filter(|y| (1900..=9999).contains(y));
            // Without one, a leap year, so that the 29th of February is a day.
            if Date::new(year.unwrap_or(2028), m, d).is_some() {
                return Some((year, m, d));
            }
        }
    }
    None
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn d(y: i32, m: u8, d: u8) -> Date {
        Date { y, m, d }
    }
    /// A Sunday, a few days before the chosen Monday.
    fn when() -> When {
        When { base: d(2026, 12, 28), today: d(2026, 12, 27), now: 14 * 60 + 30, month_first: false }
    }
    fn p(text: &str) -> Phrase {
        read(text, &when())
    }
    fn at(h: u16, m: u16) -> Option<(u16, Option<u16>)> {
        Some((h * 60 + m, None))
    }
    fn from(a: u16, b: u16) -> Option<(u16, Option<u16>)> {
        Some((a * 60, Some(b * 60)))
    }
    #[test]
    fn the_examples() {
        let x = p("dentist 15:00");
        assert_eq!((x.title.as_str(), x.date, x.last, x.time, x.repeat), ("dentist", d(2026, 12, 28), d(2026, 12, 28), at(15, 0), Repeat::Never));
        let x = p("lunch 12-13 with Ana");
        assert_eq!((x.title.as_str(), x.time), ("lunch with Ana", from(12, 13)));
        let x = p("birthday Ana every year");
        assert_eq!((x.title.as_str(), x.repeat, x.time, x.date), ("birthday Ana", Repeat::Yearly(1), None, d(2026, 12, 28)));
        let x = p("standup 9:30 every weekday");
        assert_eq!((x.title.as_str(), x.repeat, x.time), ("standup", Repeat::Weekdays, at(9, 30)));
        let x = p("holiday until Friday");
        assert_eq!((x.title.as_str(), x.date, x.last, x.time), ("holiday", d(2026, 12, 28), d(2027, 1, 1), None));
    }
    #[test]
    fn times_in_both_clocks() {
        for (text, time) in [
            ("x 15:00", at(15, 0)),
            ("x 9:05", at(9, 5)),
            ("x 3pm", at(15, 0)),
            ("x 3 pm", at(15, 0)),
            ("x 3:30PM", at(15, 30)),
            ("x 3.30pm", at(15, 30)),
            ("x 3:30 p.m.", at(15, 30)),
            ("x 12am", at(0, 0)),
            ("x 12pm", at(12, 0)),
            ("x 15h", at(15, 0)),
            ("x 15h30", at(15, 30)),
            ("x at 5", at(17, 0)),
            ("x at 9", at(9, 0)),
            ("x at 15", at(15, 0)),
            ("x at 15.30", at(15, 30)),
            ("x at 05:00", at(5, 0)),
            ("x @ 18:00", at(18, 0)),
            ("x @6pm", at(18, 0)),
            ("x noon", at(12, 0)),
            ("x at midnight", at(0, 0)),
            ("x 9-10am", from(9, 10)),
            ("x 11-1pm", from(11, 13)),
            ("x 11am-1pm", from(11, 13)),
            ("x 3-4pm", from(15, 16)),
            ("x 3-4", from(15, 16)),
            ("x 9-5", from(9, 17)),
            ("x 12:00 - 13:00", from(12, 13)),
            ("x 12:00\u{2013}13:00", from(12, 13)),
            ("x from 9 to 10", from(9, 10)),
            ("x 2pm to 4pm", from(14, 16)),
            ("x 23:00-01:00", from(23, 1)),
            ("x 14:00 for 90 minutes", Some((840, Some(930)))),
            ("x in 20 minutes", at(14, 50)),
            ("x in 2 hours", at(16, 30)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.time), ("x", time), "{text}");
        }
        assert_eq!((p("x in 12 hours").date, p("x in 12 hours").time), (d(2026, 12, 28), at(2, 30)));
    }
    #[test]
    fn a_part_of_the_day_says_which_half_is_meant() {
        for (text, title, date, time) in [
            ("remind me tonight at 8 to call mum", "call mum", d(2026, 12, 27), at(20, 0)),
            ("flight tomorrow morning at 6", "flight", d(2026, 12, 28), at(6, 0)),
            ("x tonight at 10", "x", d(2026, 12, 27), at(22, 0)),
            ("x this evening at 7", "x", d(2026, 12, 27), at(19, 0)),
            ("x friday at 9 in the evening", "x", d(2027, 1, 1), at(21, 0)),
            ("x at 11 at night", "x", d(2026, 12, 28), at(23, 0)),
            ("x tomorrow evening 8-10", "x", d(2026, 12, 28), Some((1200, Some(1320)))),
            ("x tonight 10-1", "x", d(2026, 12, 27), Some((1320, Some(60)))),
            ("x tomorrow at 12 midnight", "x", d(2026, 12, 28), at(0, 0)),
            ("x tomorrow at 12 noon", "x", d(2026, 12, 28), at(12, 0)),
            // What was written out counts, and a part without a time stays where it stands.
            ("x tonight at 08:00", "x", d(2026, 12, 27), at(8, 0)),
            ("run tomorrow morning", "run morning", d(2026, 12, 28), None),
            ("good morning call at 9", "good morning call", d(2026, 12, 28), at(9, 0)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.time), (title, date, time), "{text}");
        }
    }
    #[test]
    fn of_several_weekdays_none_is_taken_alone() {
        for text in ["gym every monday, thursday 18:00", "gym every tue & thu 18:00", "gym every monday, wednesday and friday 18:00", "gym mondays and thursdays 18:00"] {
            let x = p(text);
            assert_eq!((x.repeat, x.date, x.time), (Repeat::Never, when().base, at(18, 0)), "{text}");
            assert!(x.title.len() > "gym".len(), "{text}: what was not understood is still to be read: {}", x.title);
        }
        for (text, date) in [("x on Mondays", d(2026, 12, 28)), ("x Tuesdays 7pm", d(2026, 12, 29)), ("x every friday", d(2027, 1, 1))] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.repeat, x.date), ("x", Repeat::Weekly(1), date), "{text}");
        }
    }
    #[test]
    fn stretches_of_days_and_of_time_are_told_apart() {
        for (text, title, date, last, time) in [
            ("lunch 12-13 May 5", "lunch", d(2027, 5, 5), d(2027, 5, 5), Some((720, Some(780)))),
            ("standup 9-10 jan 5", "standup", d(2027, 1, 5), d(2027, 1, 5), Some((540, Some(600)))),
            ("holiday from 3 to 5 jan", "holiday", d(2027, 1, 3), d(2027, 1, 5), None),
            ("x 3 jan to 5 jan", "x", d(2027, 1, 3), d(2027, 1, 5), None),
            ("x 3 jan - 5 jan", "x", d(2027, 1, 3), d(2027, 1, 5), None),
            ("x jan 3 to 5", "x", d(2027, 1, 3), d(2027, 1, 5), None),
            ("x 3-5 jan", "x", d(2027, 1, 3), d(2027, 1, 5), None),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.last, x.time), (title, date, last, time), "{text}");
        }
    }
    #[test]
    fn what_cannot_be_kept_stays_in_the_title() {
        assert_eq!(p("study for 2 hours tomorrow").title, "study for 2 hours");
        assert_eq!(p("remind me to boil eggs for 10 minutes").title, "boil eggs for 10 minutes");
        assert_eq!(p("\"Read \u{201c}Dune\u{201d}\" tomorrow").title, "Read \u{201c}Dune\u{201d}");
    }
    #[test]
    fn a_reminder_is_never_in_the_past() {
        let today = |text: &str| read(text, &When { base: when().today, ..when() }).date;
        assert_eq!(today("remind me to call Ana at 1"), d(2026, 12, 28));
        assert_eq!(today("remind me to call Ana at 5"), d(2026, 12, 27));
        assert_eq!(today("call Ana at 1"), d(2026, 12, 27), "an event may be noted down afterwards");
    }
    /// Sunday afternoon, with today chosen.
    fn now_at(now: u16) -> When {
        When { base: when().today, now, ..when() }
    }
    #[test]
    fn a_reminder_without_a_time_is_not_set_for_an_hour_that_is_gone() {
        let at_half_past_two = |text: &str| read(text, &now_at(14 * 60 + 30));
        // Nine o'clock is gone: tomorrow, when no day is named.
        let x = at_half_past_two("remind me to buy milk");
        assert_eq!((x.title.as_str(), x.date, x.last, x.time), ("buy milk", d(2026, 12, 28), d(2026, 12, 28), None));
        let x = at_half_past_two("remind me daily to water");
        assert_eq!((x.date, x.repeat), (d(2026, 12, 28), Repeat::Daily));
        // Today is named: the next full hour, or the evening.
        for (text, time) in [("remind me today to buy milk", at(15, 0)), ("remind me tonight to buy milk", at(20, 0))] {
            let x = at_half_past_two(text);
            assert_eq!((x.title.as_str(), x.date, x.time), ("buy milk", d(2026, 12, 27), time), "{text}");
        }
        assert_eq!(read("remind me today to x", &now_at(23 * 60 + 30)).time, at(23, 59));
        // Before nine it is today at nine, and a day to come is as said.
        let x = read("remind me to buy milk", &now_at(8 * 60 + 59));
        assert_eq!((x.date, x.time), (d(2026, 12, 27), None));
        assert_eq!(read("remind me to buy milk", &now_at(MORNING)).date, d(2026, 12, 28));
        assert_eq!(at_half_past_two("remind me tomorrow to x").time, None);
        assert_eq!(p("remind me to x").date, d(2026, 12, 28), "the day chosen in the calendar");
        // An event of today is noted down as it is.
        assert_eq!(at_half_past_two("buy milk").date, d(2026, 12, 27));
    }
    #[test]
    fn a_weekday_that_is_today_and_gone_is_next_week() {
        // A Monday afternoon.
        let monday = When { base: d(2026, 12, 28), today: d(2026, 12, 28), now: 14 * 60, month_first: false };
        for (text, date) in [
            ("remind me on monday at 9 to call Ana", d(2027, 1, 4)),
            ("remind me monday at 9 to call Ana", d(2027, 1, 4)),
            ("remind me this monday at 9 to call Ana", d(2027, 1, 4)),
            ("remind me on monday to call Ana", d(2027, 1, 4)),
            ("remind me monday at 15 to call Ana", d(2026, 12, 28)),
            ("remind me friday at 9 to call Ana", d(2027, 1, 1)),
            // A date that is written counts.
            ("remind me monday 28 december at 9 to call Ana", d(2026, 12, 28)),
            ("call Ana monday at 9", d(2026, 12, 28)),
        ] {
            let x = read(text, &monday);
            assert_eq!((x.title.as_str(), x.date), ("call Ana", date), "{text}");
        }
        // One that repeats begins where it is said to.
        assert_eq!(read("remind me every monday at 9 to x", &monday).date, d(2026, 12, 28));
    }
    #[test]
    fn lengths_as_they_are_spoken() {
        for (text, title, time) in [
            ("remind me in half an hour to call", "call", at(15, 0)),
            ("remind me in 1h30 to check", "check", at(16, 0)),
            ("remind me in 1h30m to check", "check", at(16, 0)),
            ("remind me in 1 hour 30 minutes to check the oven", "check the oven", at(16, 0)),
            ("remind me in 1 hour and 30 minutes to check the oven", "check the oven", at(16, 0)),
            ("remind me in an hour and a half to check", "check", at(16, 0)),
            ("x in five minutes", "x", at(14, 35)),
            ("x in twelve min", "x", at(14, 42)),
            ("x in 2 hours and more", "x and more", at(16, 30)),
            ("x in 1 hour 90 minutes", "x 90 minutes", at(15, 30)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.time), (title, time), "{text}");
        }
        assert_eq!(p("x 15:00 for an hour and a half").time, Some((900, Some(990))));
        assert_eq!(p("x 15:00 remind 1h30").remind, Remind::Before(90));
        assert_eq!(p("x 2 hours 30 min before").remind, Remind::Before(150));
        assert_eq!(p("x in 4 days").date, d(2026, 12, 31));
        // A half of something else is only words.
        assert_eq!(p("x in half a day").title, "x in half a day");
        assert_eq!(p("x in 1h75").title, "x in 1h75");
    }
    #[test]
    fn every_other_one_and_every_two_days() {
        for (text, title, repeat, date) in [
            ("gym every other friday", "gym", Repeat::Weekly(2), d(2027, 1, 1)),
            ("gym every two fridays", "gym", Repeat::Weekly(2), d(2027, 1, 1)),
            ("gym every three weeks", "gym", Repeat::Weekly(3), d(2026, 12, 28)),
            ("water plants every 2 days", "water plants", Repeat::Days(2), d(2026, 12, 28)),
            ("water plants every other day", "water plants", Repeat::Days(2), d(2026, 12, 28)),
            ("water plants every ten days", "water plants", Repeat::Days(10), d(2026, 12, 28)),
            ("x every one day", "x", Repeat::Daily, d(2026, 12, 28)),
            ("x every 5000 days", "x", Repeat::Days(999), d(2026, 12, 28)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.repeat, x.date), (title, repeat, date), "{text}");
        }
        assert_eq!(p("gym every other monday and friday").repeat, Repeat::Never);
        assert!(said(&p("x every 2 days"), d(2026, 12, 27), true, None).contains("every 2 days"));
    }
    #[test]
    fn twelve_tonight_is_the_night_after_today() {
        for (text, time) in [
            ("fireworks tonight at midnight", at(0, 0)),
            ("fireworks tonight at 12", at(0, 0)),
            ("fireworks tonight at 12 midnight", at(0, 0)),
            ("fireworks tonight at 1", at(1, 0)),
            ("fireworks tonight at 00:30", at(0, 30)),
            ("fireworks tonight 12-1", Some((0, Some(60)))),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.last, x.time), ("fireworks", d(2026, 12, 28), d(2026, 12, 28), time), "{text}");
        }
        assert_eq!(p("x tonight at 8").date, d(2026, 12, 27));
        assert_eq!(p("x today at midnight").date, d(2026, 12, 27));
        assert_eq!(p("x tomorrow at 12").time, at(12, 0));
        // On the last day of a year it is the next year's first.
        let eve = When { base: d(2026, 12, 31), today: d(2026, 12, 31), now: 20 * 60, month_first: false };
        assert_eq!(read("remind me tonight at midnight to cheer", &eve).date, d(2027, 1, 1));
    }
    #[test]
    fn an_end_is_counted_from_its_beginning_over_the_new_year() {
        let late = When { base: d(2026, 12, 30), today: d(2026, 12, 30), now: 600, month_first: false };
        for text in ["holiday 28 dec to 3 jan", "holiday 28 dec until 3 jan", "holiday from 28 dec to 3 jan", "holiday on 28 dec to 3 jan", "holiday from 28 dec till 3 january"] {
            let x = read(text, &late);
            assert_eq!((x.title.as_str(), x.date, x.last), ("holiday", d(2027, 12, 28), d(2028, 1, 3)), "{text}");
        }
        let summer = When { base: d(2026, 6, 1), today: d(2026, 6, 1), now: 600, month_first: false };
        assert_eq!(read("trip 2027-08-01 until 5 aug", &summer).last, d(2027, 8, 5));
        assert_eq!(read("gym every week 30 dec until 6 jan", &late).until, Some(d(2027, 1, 6)));
        for text in ["trip on 3 jan to 5 jan", "trip on 3/1 to 5/1"] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.last), ("trip", d(2027, 1, 3), d(2027, 1, 5)), "{text}");
        }
    }
    #[test]
    fn a_stretch_of_time_does_not_run_backwards() {
        for (text, a, b) in [
            ("x 0:30-1:00", 30, 60),
            ("x 00:30-1:00", 30, 60),
            ("x 6-12", 360, 720),
            ("x 6:00-12:00", 360, 720),
            ("x from 6 to 12", 360, 720),
            ("x 02:00-3:00", 120, 180),
            ("x 6-2", 360, 840),
            ("x 4-4", 960, 960),
        ] {
            assert_eq!(p(text).time, Some((a, Some(b))), "{text}");
        }
    }
    #[test]
    fn a_time_written_with_a_point() {
        for (text, time) in
            [("meeting at 3.30 am", at(3, 30)), ("meeting at 3.30 pm", at(15, 30)), ("meeting at 03.30", at(3, 30)), ("meeting from 15.30 to 16.30", Some((930, Some(990))))]
        {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.time), ("meeting", time), "{text}");
        }
    }
    #[test]
    fn this_afternoon_is_today_also_without_a_time() {
        let chosen = When { base: d(2027, 1, 15), ..when() };
        for text in ["dentist this afternoon", "dentist this morning", "dentist this evening"] {
            let x = read(text, &chosen);
            assert_eq!((x.date, x.time), (d(2026, 12, 27), None), "{text}");
            assert_eq!(x.title, text.replace("this ", ""), "{text}");
        }
    }
    #[test]
    fn three_weekdays_in_a_row_are_several() {
        for text in ["gym Mon, Wed and Fri", "gym monday, wednesday & friday", "gym Mon , Wed and Fri"] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.repeat), (text, when().base, Repeat::Never), "{text}");
        }
    }
    #[test]
    fn days() {
        for (text, date) in [
            ("x today", d(2026, 12, 27)),
            ("x tomorrow", d(2026, 12, 28)),
            ("x day after tomorrow", d(2026, 12, 29)),
            ("x friday", d(2027, 1, 1)),
            ("x on Monday", d(2026, 12, 28)),
            ("x next monday", d(2027, 1, 4)),
            ("x fri", d(2027, 1, 1)),
            ("x on sat", d(2027, 1, 2)),
            ("x next week", d(2027, 1, 4)),
            ("x next month", d(2027, 1, 28)),
            ("x in 3 days", d(2026, 12, 30)),
            ("x in a week", d(2027, 1, 3)),
            ("x 3 jan", d(2027, 1, 3)),
            ("x jan 3", d(2027, 1, 3)),
            ("x on January 3rd", d(2027, 1, 3)),
            ("x 3rd of january 2028", d(2028, 1, 3)),
            ("x 3 jan, 2028", d(2028, 1, 3)),
            ("x 2027-02-14", d(2027, 2, 14)),
            ("x 14.2.2027", d(2027, 2, 14)),
            ("x on 14/2", d(2027, 2, 14)),
            ("x 14/2", d(2027, 2, 14)),
            ("x the 15th", d(2027, 1, 15)),
            ("x on 31st", d(2026, 12, 31)),
            ("x friday 8 january", d(2027, 1, 8)),
            ("x 29 feb", d(2028, 2, 29)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date), ("x", date), "{text}");
        }
        assert_eq!(read("x 3/4", &When { month_first: true, ..when() }).date, d(2027, 3, 4));
        let x = p("dentist tomorrow 15:00");
        assert_eq!((x.title.as_str(), x.date, x.time), ("dentist", d(2026, 12, 28), at(15, 0)));
        let x = p("call Ana fri at 3");
        assert_eq!((x.title.as_str(), x.date, x.time), ("call Ana", d(2027, 1, 1), at(15, 0)));
    }
    #[test]
    fn spans_and_repeats() {
        for (text, first, last) in [
            ("x 3-5 jan", d(2027, 1, 3), d(2027, 1, 5)),
            ("x jan 3-5", d(2027, 1, 3), d(2027, 1, 5)),
            ("x from monday to friday", d(2026, 12, 28), d(2027, 1, 1)),
            ("x from 3 jan until 8 jan", d(2027, 1, 3), d(2027, 1, 8)),
            ("x until 2 january", d(2026, 12, 28), d(2027, 1, 2)),
            ("x for 3 days", d(2026, 12, 28), d(2026, 12, 30)),
            ("x for 2 weeks from tomorrow", d(2026, 12, 28), d(2027, 1, 10)),
            ("x 2027-01-05..2027-01-07", d(2027, 1, 5), d(2027, 1, 7)),
            ("x tomorrow till thursday", d(2026, 12, 28), d(2026, 12, 31)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.last), ("x", first, last), "{text}");
        }
        for (text, repeat) in [
            ("x daily", Repeat::Daily),
            ("x every day", Repeat::Daily),
            ("x weekly", Repeat::Weekly(1)),
            ("x every week", Repeat::Weekly(1)),
            ("x every other week", Repeat::Weekly(2)),
            ("x every 3 weeks", Repeat::Weekly(3)),
            ("x fortnightly", Repeat::Weekly(2)),
            ("x every month", Repeat::Monthly(1)),
            ("x annually", Repeat::Yearly(1)),
            ("x on weekdays", Repeat::Weekdays),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.repeat), ("x", repeat), "{text}");
        }
        let x = p("gym every thursday 18:00");
        assert_eq!((x.title.as_str(), x.repeat, x.date, x.time), ("gym", Repeat::Weekly(1), d(2026, 12, 31), at(18, 0)));
        let x = p("rent monthly until 2027-06-30");
        assert_eq!((x.date, x.last, x.until), (d(2026, 12, 28), d(2026, 12, 28), Some(d(2027, 6, 30))));
    }
    #[test]
    fn reminders() {
        for (text, remind) in [
            ("x remind 30m", Remind::Before(30)),
            ("x remind 30 min before", Remind::Before(30)),
            ("x reminder 1h", Remind::Before(60)),
            ("x remind 1 day", Remind::Before(1440)),
            ("x 10 minutes before", Remind::Before(10)),
            ("x remind at time", Remind::Before(0)),
            ("x remind off", Remind::Never),
            ("x no reminder", Remind::Never),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.remind), ("x", remind), "{text}");
        }
        let x = p("remind me to call Ana at 5");
        assert_eq!((x.title.as_str(), x.time, x.remind), ("call Ana", at(17, 0), Remind::Before(0)));
        let x = p("remind me in 20 minutes to stretch");
        assert_eq!((x.title.as_str(), x.time), ("stretch", at(14, 50)));
    }
    #[test]
    fn what_is_not_understood_is_the_title() {
        for text in [
            "buy 2 tickets",
            "enjoy the sun",
            "we sat down",
            "may the force be with you",
            "march with them",
            "1/2 marathon training",
            "version 3.5 release",
            "room 1205",
            "gym every monday and thursday",
            "chapter 7",
            "until it is done",
            "for the team",
            "at the lake",
            "from Ana to Ben",
            "99:99",
            "x in 3 parts",
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.time, x.repeat, x.remind), (text, d(2026, 12, 28), None, Repeat::Never, Remind::Usual), "{text}");
        }
        assert_eq!(p("\"9 to 5\" the film 20:00").title, "9 to 5 the film");
        assert_eq!(p("\"every week\"").title, "every week");
        assert_eq!(p("15:00").title, "");
        assert_eq!(p("lunch, tomorrow").title, "lunch");
        // Nothing that is typed stops it.
        for text in [
            "",
            "\"",
            "- - -",
            "@",
            "at",
            "in",
            "for",
            "until",
            "every",
            "remind",
            "remind me",
            "99999999999999999999h",
            "in 99999 hours",
            "every 99999 weeks",
            "31/2/2027",
            "x for 9999 weeks",
            "é🙂 é-é",
        ] {
            let _ = p(text);
        }
    }
    #[test]
    fn a_day_asked_about() {
        for (typed, date) in [
            ("25 dec", d(2027, 12, 25)),
            ("3 jan", d(2027, 1, 3)),
            ("January 3rd 2028", d(2028, 1, 3)),
            ("days until 3 jan", d(2027, 1, 3)),
            ("how many days until 31 december?", d(2026, 12, 31)),
            ("when is next friday", d(2027, 1, 1)),
            ("what day is 2027-03-01", d(2027, 3, 1)),
            ("friday", d(2027, 1, 1)),
            ("today", d(2026, 12, 27)),
            ("tomorrow", d(2026, 12, 28)),
            ("in 3 weeks", d(2027, 1, 17)),
            ("the 15th", d(2027, 1, 15)),
            ("days until sat", d(2027, 1, 2)),
        ] {
            assert_eq!(day_asked(typed, &when()), Some(date), "{typed}");
        }
        for typed in
            ["", "25", "may", "sun", "mon", "fri", "dentist friday", "friday 15:00", "3 jan to 5 jan", "3-5 jan", "days until", "days until christmas", "every day", "\"friday\""]
        {
            assert_eq!(day_asked(typed, &when()), None, "{typed}");
        }
    }
    #[test]
    fn a_first_word_is_needed_in_the_search() {
        assert_eq!(asked("event dentist tomorrow 15:00"), Some("dentist tomorrow 15:00"));
        assert_eq!(asked("Event: lunch"), Some("lunch"));
        assert_eq!(asked("remind me to call Ana"), Some("remind me to call Ana"));
        for q in ["dentist tomorrow 15:00", "events", "event", "event ", "eventually", "remind", "remind me", "é"] {
            assert_eq!(asked(q), None, "{q}");
        }
    }
    #[test]
    fn what_is_put_back_to_be_changed_says_the_same() {
        let all = [
            "2027-01-05 dentist",
            "2027-01-05 15:00-16:00 dentist [remind 30 min]",
            "2027-01-05..2027-01-08 holiday",
            "2027-01-05..2027-01-06 fair [every year]",
            "2027-01-05 09:30 standup [every weekday] [until 2027-03-01] [no reminder]",
            "2027-01-05 meet at 5 [every 2 weeks]",
            "2027-01-05 10:00 call mum tomorrow",
            "2027-01-05 9-5 [remind at time]",
            "2027-01-05 23:00-01:00 night [every month]",
        ];
        for l in all {
            let book = super::super::agenda::Book::read(l);
            let e = book.entries().next().unwrap();
            let t = typed(e);
            let back = read(&t, &When { base: e.date, today: e.date, now: 0, month_first: false }).entry(None);
            assert_eq!(
                (&back.title, back.date, back.last, back.time, back.repeat, back.until, back.remind),
                (&e.title, e.date, e.last, e.time, e.repeat, e.until, e.remind),
                "{l} as {t:?}"
            );
        }
    }
    #[test]
    fn what_was_understood_is_said() {
        let today = d(2026, 12, 27);
        assert_eq!(said(&p("dentist 15:00"), today, true, Some(10)), "Mon 28 Dec \u{b7} 15:00 \u{b7} 10 min before");
        assert_eq!(said(&p("x 12-13 every week"), today, false, None), "Mon 28 Dec \u{b7} 12:00 PM \u{2013} 1:00 PM \u{b7} every week \u{b7} no reminder");
        assert_eq!(said(&p("x until friday"), today, true, Some(0)), "Mon 28 Dec \u{2013} Fri 1 Jan 2027 \u{b7} all day \u{b7} reminder at 9");
    }
    #[test]
    fn a_task_may_name_its_day() {
        assert_eq!(named_day("pay rent 2027-01-03"), Some((Some(2027), 1, 3)));
        assert_eq!(named_day("call Ana (2027-01-03)"), Some((Some(2027), 1, 3)));
        assert_eq!(named_day("call Ana 3 jan"), Some((None, 1, 3)));
        assert_eq!(named_day("March 3rd: taxes"), Some((None, 3, 3)));
        assert_eq!(named_day("renew passport 3 jan 2028"), Some((Some(2028), 1, 3)));
        assert_eq!(named_day("renew passport jan 3, 2028"), Some((Some(2028), 1, 3)));
        assert_eq!(named_day("29 feb 2027"), None);
        assert_eq!(named_day("3 jan 500 people"), Some((None, 1, 3)));
        for t in ["buy milk", "1/2 marathon", "call at 5", "march on", "30 february"] {
            assert_eq!(named_day(t), None, "{t}");
        }
    }
    #[test]
    fn more_ways_of_saying_it() {
        for (text, date, time) in [
            ("x tues", d(2026, 12, 29), None),
            ("x weds", d(2026, 12, 30), None),
            ("x thur", d(2026, 12, 31), None),
            ("x thurs", d(2026, 12, 31), None),
            ("x sept 3", d(2027, 9, 3), None),
            ("x in two days", d(2026, 12, 29), None),
            ("x in three weeks", d(2027, 1, 17), None),
            ("x in 2 months", d(2027, 2, 27), None),
            ("x in 1 year", d(2027, 12, 27), None),
            ("x yesterday", d(2026, 12, 26), None),
            ("x next year", d(2027, 12, 28), None),
            ("x this friday", d(2027, 1, 1), None),
            ("x the 3 jan", d(2027, 1, 3), None),
            ("x all day friday", d(2027, 1, 1), None),
            ("x 3pm-4", d(2026, 12, 28), from(15, 16)),
            ("x 11am-1", d(2026, 12, 28), from(11, 13)),
            ("x 1pm-11", d(2026, 12, 28), from(13, 23)),
            ("x 9-10 pm", d(2026, 12, 28), from(21, 22)),
            ("x 9-10 am", d(2026, 12, 28), from(9, 10)),
        ] {
            let x = p(text);
            assert_eq!((x.title.as_str(), x.date, x.time), ("x", date, time), "{text}");
        }
        assert_eq!(p("x weekdays").repeat, Repeat::Weekdays);
        // "15 pm" is no time, and a day already said leaves "in 3 days" alone.
        assert_eq!((p("x 15 pm").title.as_str(), p("x 15 pm").time), ("x 15 pm", None));
        let x = p("x today in 3 days");
        assert_eq!((x.date, x.title.as_str()), (d(2026, 12, 27), "x in 3 days"));
        // A day or a month that is not there is only words.
        for text in ["x next banana", "x this year", "x in 3 fortnights"] {
            assert_eq!((p(text).title.as_str(), p(text).date), (text, d(2026, 12, 28)), "{text}");
        }
        // A second time or day is part of the title.
        assert_eq!(p("x 15:00 to 5 jan").time, at(15, 0));
        assert_eq!(p("x remind 1h no reminder").title, "x no reminder");
    }
    #[test]
    fn hours_written_with_two_figures_are_not_moved_to_the_afternoon() {
        for (text, a, b) in [("x 01:00-02:00", 60, 120), ("x 00:00-02:19", 0, 139), ("x 09:00-05:00", 540, 300), ("x 12:00-11:00", 720, 660), ("x 03:00 to 04:30", 180, 270)] {
            assert_eq!(p(text).time, Some((a, Some(b))), "{text}");
        }
        // One figure is still how somebody speaks.
        assert_eq!(p("x 1:00-2:00").time, from(13, 14));
        let mut e = Entry::new("night shift", d(2027, 1, 5));
        e.time = Some((60, Some(120)));
        assert_eq!(read(&typed(&e), &when()).time, e.time);
    }
    #[test]
    fn a_title_of_marks_alone_stays_when_it_is_quoted() {
        assert_eq!((p("\"-\" 15:00").title.as_str(), p("\"a,\"").title.as_str(), p("- a, -").title.as_str()), ("-", "a,", "a"));
    }
    #[test]
    fn a_changed_event_keeps_the_days_left_out_only_if_it_still_repeats() {
        let mut old = Entry::new("gym", d(2027, 1, 4));
        old.repeat = Repeat::Weekly(1);
        old.not = vec![d(2027, 1, 11)];
        assert_eq!(p("gym every week").entry(Some(&old)).not, old.not);
        assert!(p("gym").entry(Some(&old)).not.is_empty());
        assert!(p("gym every week").entry(None).not.is_empty());
    }
    #[test]
    fn every_kind_of_repetition_is_said() {
        let today = d(2026, 12, 27);
        for (text, part) in [
            ("x daily", "every day"),
            ("x weekdays", "on weekdays"),
            ("x every 2 weeks", "every 2 weeks"),
            ("x monthly", "every month"),
            ("x every 3 months", "every 3 months"),
            ("x yearly", "every year"),
            ("x daily until 3 jan", "until Sun 3 Jan 2027"),
        ] {
            assert!(said(&p(text), today, true, None).contains(part), "{text}: {}", said(&p(text), today, true, None));
        }
        assert!(said(&p("x 15:00 remind at time"), today, true, None).ends_with("reminder"));
        assert!(said(&p("x remind off"), today, true, Some(10)).ends_with("no reminder"));
        assert!(said(&p("x 15:00 remind 2h"), today, true, None).ends_with("2 h before"));
    }

    struct Rng(u64);
    impl Rng {
        fn n(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
        fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
            of[self.n(of.len() as u64) as usize]
        }
    }
    const WORDS: [&str; 62] = [
        "x",
        "at",
        "@",
        "from",
        "to",
        "until",
        "till",
        "for",
        "in",
        "on",
        "the",
        "next",
        "this",
        "every",
        "each",
        "other",
        "and",
        "of",
        "day",
        "days",
        "week",
        "weeks",
        "month",
        "months",
        "year",
        "remind",
        "me",
        "reminder",
        "no",
        "off",
        "before",
        "all",
        "am",
        "pm",
        "a",
        "two",
        "0",
        "1",
        "3",
        "12",
        "13",
        "99",
        "9999",
        "3rd",
        "31st",
        "friday",
        "sat",
        "jan",
        "feb",
        "today",
        "tomorrow",
        "noon",
        "15:00",
        "9-10",
        "11-1pm",
        "3/4",
        "1.2.2027",
        "2027-01-05",
        "30m",
        "\"",
        "-",
        "\u{e9}\u{1f642}",
    ];
    #[test]
    fn whatever_is_typed_makes_an_event_that_holds_together() {
        let mut r = Rng(0x5eed);
        for _ in 0..3000 {
            let text: Vec<&str> = (0..r.n(8)).map(|_| r.pick(&WORDS)).collect();
            let text = text.join(if r.n(10) == 0 { "" } else { " " });
            let w = When { month_first: r.n(2) == 0, now: r.n(1440) as u16, ..when() };
            let x = read(&text, &w);
            assert!(x.last >= x.date, "{text}: {x:?}");
            assert!(x.time.is_none_or(|(a, b)| a < 1440 && b.is_none_or(|b| b < 1440)), "{text}: {x:?}");
            assert!(x.until.is_none_or(|u| u >= x.date && x.repeat != Repeat::Never), "{text}: {x:?}");
            assert!(Date::new(x.date.y, x.date.m, x.date.d).is_some() && Date::new(x.last.y, x.last.m, x.last.d).is_some(), "{text}");
            let _ = (said(&x, w.today, false, Some(5)), named_day(&text), asked(&text));
        }
    }
    #[test]
    fn any_event_put_back_to_be_changed_says_the_same() {
        let mut r = Rng(77);
        for round in 0..1500 {
            let date = d(2027, 1, 1).plus(r.n(800) as i64);
            let title: Vec<&str> = (0..1 + r.n(4)).map(|_| r.pick(&WORDS)).filter(|w| *w != "\"").collect();
            let Some(title) = super::super::agenda::tidy(&title.join(" ")) else { continue };
            let mut e = Entry::new(&title, date);
            e.repeat =
                [Repeat::Never, Repeat::Daily, Repeat::Days(3), Repeat::Weekdays, Repeat::Weekly(1), Repeat::Weekly(3), Repeat::Monthly(2), Repeat::Yearly(1)][r.n(8) as usize];
            if r.n(3) == 0 {
                e.last = date.plus(r.n(10) as i64);
            }
            if r.n(2) == 0 {
                let a = r.n(1440) as u16;
                e.time = Some((a, (r.n(2) == 0).then(|| r.n(1440) as u16)));
            }
            if e.repeat != Repeat::Never && r.n(3) == 0 {
                e.until = Some(date.plus(r.n(400) as i64));
            }
            e.remind = [Remind::Usual, Remind::Never, Remind::Before(0), Remind::Before(30), Remind::Before(120), Remind::Before(2880)][r.n(6) as usize];
            let t = typed(&e);
            let back = read(&t, &When { base: e.date, today: e.date, now: 0, month_first: r.n(2) == 0 }).entry(None);
            assert_eq!(
                (&back.title, back.date, back.last, back.time, back.repeat, back.until, back.remind),
                (&e.title, e.date, e.last, e.time, e.repeat, e.until, e.remind),
                "{round}: {e:?} as {t:?}"
            );
        }
    }
    const SAID: [&str; 56] = [
        "lunch",
        "Ana",
        "tomorrow",
        "today",
        "tonight",
        "at",
        "on",
        "in",
        "next",
        "every",
        "until",
        "for",
        "remind",
        "me",
        "to",
        "monday",
        "fri",
        "jan",
        "december",
        "3",
        "15",
        "31",
        "2027",
        "15:00",
        "9pm",
        "noon",
        "midnight",
        "-",
        "to",
        "10",
        "minutes",
        "hours",
        "days",
        "week",
        "weeks",
        "month",
        "year",
        "morning",
        "evening",
        "before",
        "from",
        "no",
        "reminder",
        "weekday",
        "weekend",
        "\"",
        "'",
        ",",
        "@",
        "3/4",
        "25/12",
        "2027-02-30",
        "1st",
        "42nd",
        "half",
        "an",
    ];
    #[test]
    fn whatever_is_typed_is_read_into_a_day_and_a_time_that_exist() {
        use crate::base::chaos::Dice;
        let mut d_ = Dice::new(15);
        for round in 0..6000 {
            let text = d_.words(&SAID, 10);
            let now = When { base: d(2028, 2, 28), today: d(2028, 2, 28), now: (round % 1440) as u16, month_first: round % 2 == 0 };
            let p = read(&text, &now);
            let exists = |x: Date| Date::new(x.y, x.m, x.d) == Some(x);
            assert!(exists(p.date) && exists(p.last) && p.last >= p.date, "{text:?}: {p:?}");
            assert!(p.time.is_none_or(|(a, b)| a < 1440 && b.is_none_or(|b| b < 1440)), "{text:?}: {p:?}");
            assert!(p.until.is_none_or(|u| exists(u) && u >= p.date), "{text:?}: {p:?}");
            // And it can be said, asked about and looked for without harm.
            assert!(!said(&p, now.today, true, Some(10)).is_empty());
            let _ = (day_asked(&text, &now), asked(&text), named_day(&text));
        }
    }
    #[test]
    fn an_event_that_is_changed_says_the_same_until_something_is_typed() {
        use crate::base::chaos::Dice;
        let mut d_ = Dice::new(16);
        for _ in 0..3000 {
            let Some(title) = crate::base::agenda::tidy(&d_.words(&SAID, 6)) else { continue };
            // A title of spaces in a row is made one by typing it, as of any other text that is typed.
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            if title.contains('"') || title.is_empty() {
                continue;
            }
            let date = Date::numbered(19_000 + d_.under(3000) as i64);
            let mut e = Entry::new(&title, date);
            e.last = date.plus(*d_.pick(&[0, 0, 3]));
            let at = d_.under(1440) as u16;
            e.time = *d_.pick(&[None, Some((at, None)), Some((at, Some(at.saturating_add(30).min(1439))))]);
            e.repeat = *d_.pick(&[Repeat::Never, Repeat::Daily, Repeat::Days(2), Repeat::Weekdays, Repeat::Weekly(1), Repeat::Monthly(3), Repeat::Yearly(1)]);
            if e.repeat != Repeat::Never {
                e.until = *d_.pick(&[None, Some(date.plus(100))]);
            }
            e.remind = *d_.pick(&[Remind::Usual, Remind::Never, Remind::Before(0), Remind::Before(45), Remind::Before(1440)]);
            let typed = typed(&e);
            let back = read(&typed, &When { base: e.date, today: e.date, now: 0, month_first: false });
            assert_eq!(
                (back.title.as_str(), back.date, back.last, back.time, back.repeat, back.until, back.remind),
                (e.title.as_str(), e.date, e.last, e.time, e.repeat, e.until, e.remind),
                "typed as {typed:?}"
            );
        }
    }
}
