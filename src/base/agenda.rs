//! Events of one's own: what one is, the file they are kept in, on which days they fall, when to remind of them, and the few
//! words about days that the calendar says.
//!
//! The file is one line to an event, in the order they were written:
//!
//! ```text
//! 2027-01-05 15:00-16:00 dentist [every week] [until 2027-03-01] [not 2027-01-12] [remind 30 min]
//! 2027-01-08..2027-01-10 holiday
//! ```
//!
//! A line that was not changed here is written back as it was found, and so is every line that is not an event.
use super::date::{Date, DAYS_LONG, MONTHS};
use super::recur::{self, Freq, Rule};

/// No more than this can be added, and no title longer than that.
pub const MOST: usize = 1000;
pub const LONGEST: usize = 200;
const DAY_MINUTES: i64 = 1440;
/// An event of a whole day is reminded of as if it began at this time.
pub const MORNING: u16 = 9 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    /// Every so many days, two or more.
    Days(u16),
    /// Monday to Friday.
    Weekdays,
    Weekly(u16),
    Monthly(u16),
    Yearly(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Remind {
    /// As the settings say.
    #[default]
    Usual,
    Never,
    /// So many minutes before; 0 is at the time.
    Before(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Stays with it while it is here; not written down.
    pub key: u32,
    pub title: String,
    pub date: Date,
    /// The last day of one that lasts several.
    pub last: Date,
    /// When it begins, in minutes from midnight, and when it ends if that was said. None: the whole day.
    pub time: Option<(u16, Option<u16>)>,
    pub repeat: Repeat,
    /// The last day a repeated one may begin on.
    pub until: Option<Date>,
    /// Days a repeated one is left out on.
    pub not: Vec<Date>,
    pub remind: Remind,
    /// The line of the file it came from, as long as it says the same.
    raw: Option<String>,
}
impl Entry {
    pub fn new(title: &str, date: Date) -> Entry {
        Entry { key: 0, title: title.into(), date, last: date, time: None, repeat: Repeat::Never, until: None, not: vec![], remind: Remind::Usual, raw: None }
    }
    /// How many days after the first one it ends.
    pub fn long(&self) -> i64 {
        (self.last.number() - self.date.number()).max(0)
    }
    fn rule(&self) -> Option<Rule> {
        let (freq, interval) = match self.repeat {
            Repeat::Never => return None,
            Repeat::Daily => (Freq::Daily, 1),
            Repeat::Days(n) => (Freq::Daily, n),
            Repeat::Weekdays => (Freq::Weekly, 1),
            Repeat::Weekly(n) => (Freq::Weekly, n),
            Repeat::Monthly(n) => (Freq::Monthly, n),
            Repeat::Yearly(n) => (Freq::Yearly, n),
        };
        let mut r = Rule::new(freq);
        (r.interval, r.until, r.clamp) = (interval.max(1).into(), self.until, true);
        if self.repeat == Repeat::Weekdays {
            r.byday = (0..5).map(|d| (0, d)).collect();
        }
        Some(r)
    }
    /// The days it begins on from `from` to `to`.
    fn starts(&self, from: Date, to: Date) -> Vec<Date> {
        let mut all = match self.rule() {
            // One that begins on a day of the weekend does not take place then, if it is meant for weekdays.
            Some(r) => {
                let mut days = recur::days(&r, self.date, from, to);
                if self.repeat == Repeat::Weekdays {
                    days.retain(|d| d.weekday() < 5);
                }
                days
            }
            None if (from..=to).contains(&self.date) => vec![self.date],
            None => vec![],
        };
        all.retain(|d| !self.not.contains(d));
        all
    }
    /// Every time it takes place with a day from `from` to `to`: the first and the last day of it.
    pub fn occurrences(&self, from: Date, to: Date) -> Vec<(Date, Date)> {
        // From 23:00 to 1:00 is on two days.
        let over = self.last == self.date && matches!(self.time, Some((a, Some(b))) if b > 0 && b < a);
        let long = self.long() + i64::from(over);
        self.starts(from.plus(-long), to).into_iter().map(|d| (d, d.plus(long))).filter(|o| o.1 >= from).collect()
    }
    /// The line that says all of it.
    pub fn line(&self) -> String {
        if let Some(raw) = &self.raw {
            return raw.clone();
        }
        let mut s = iso(self.date);
        if self.last > self.date {
            s += &format!("..{}", iso(self.last));
        }
        if let Some((a, b)) = self.time {
            s += &format!(" {}", hm(a));
            if let Some(b) = b {
                s += &format!("-{}", hm(b));
            }
        }
        s += &format!(" {}", self.title);
        // A title such as "10:00 call mum" would be read as a time and what follows it.
        if self.time.is_none() && self.title.split_once(char::is_whitespace).is_some_and(|w| read_times(w.0).is_some()) {
            s += " [all day]";
        }
        let every = |n: u16, one: &str| if n <= 1 { format!("every {one}") } else { format!("every {n} {one}s") };
        let repeat = match self.repeat {
            Repeat::Never => None,
            Repeat::Daily => Some("every day".into()),
            Repeat::Days(n) => Some(every(n, "day")),
            Repeat::Weekdays => Some("every weekday".into()),
            Repeat::Weekly(n) => Some(every(n, "week")),
            Repeat::Monthly(n) => Some(every(n, "month")),
            Repeat::Yearly(n) => Some(every(n, "year")),
        };
        if let Some(r) = repeat {
            s += &format!(" [{r}]");
        }
        if let Some(u) = self.until {
            s += &format!(" [until {}]", iso(u));
        }
        for d in &self.not {
            s += &format!(" [not {}]", iso(*d));
        }
        match self.remind {
            Remind::Usual => {}
            Remind::Never => s += " [no reminder]",
            Remind::Before(0) => s += " [remind at time]",
            Remind::Before(m) => s += &format!(" [remind {}]", lead_words(m)),
        }
        s
    }
    /// An event from its line, if it is one: it has to begin with a date.
    fn read(line: &str) -> Option<Entry> {
        let mut rest = line.trim();
        let (first, after) = rest.split_once(char::is_whitespace)?;
        let (date, last) = match first.split_once("..") {
            Some((a, b)) => (read_iso(a)?, read_iso(b)?),
            None => (read_iso(first)?, read_iso(first)?),
        };
        rest = after.trim_start();
        let mut e = Entry::new("", date);
        e.last = last.max(date);
        // The tags, from the end. "[all day]" says that what looks like a time is the title.
        let mut all_day = false;
        while let Some(inner) = rest.strip_suffix(']') {
            let Some(at) = inner.rfind('[') else { break };
            let tag = inner[at + 1..].trim();
            if tag == "all day" {
                all_day = true;
            } else if !e.tag(tag) {
                break;
            }
            rest = inner[..at].trim_end();
        }
        if let Some((word, after)) = rest.split_once(char::is_whitespace) {
            let time = read_times(word);
            if time.is_some() && !all_day {
                (e.time, rest) = (time, after.trim_start());
            }
        }
        e.title = tidy(rest)?;
        e.not.reverse();
        e.raw = Some(line.to_string());
        Some(e)
    }
    /// Takes one tag, if it is one that is known.
    fn tag(&mut self, tag: &str) -> bool {
        let words: Vec<&str> = tag.split_whitespace().collect();
        match words[..] {
            ["every", "day"] => self.repeat = Repeat::Daily,
            ["every", "weekday"] => self.repeat = Repeat::Weekdays,
            ["every", "week"] => self.repeat = Repeat::Weekly(1),
            ["every", "month"] => self.repeat = Repeat::Monthly(1),
            ["every", "year"] => self.repeat = Repeat::Yearly(1),
            ["every", n, unit] => {
                let Some(n) = n.parse::<u16>().ok().filter(|n| *n > 0) else { return false };
                self.repeat = match unit {
                    "days" | "day" if n == 1 => Repeat::Daily,
                    "days" => Repeat::Days(n),
                    "weeks" => Repeat::Weekly(n),
                    "months" => Repeat::Monthly(n),
                    "years" => Repeat::Yearly(n),
                    _ => return false,
                };
            }
            ["until", d] => match read_iso(d) {
                Some(d) => self.until = Some(d),
                None => return false,
            },
            ["not", d] => match read_iso(d) {
                Some(d) => self.not.push(d),
                None => return false,
            },
            ["no", "reminder"] => self.remind = Remind::Never,
            ["remind", "at", "time"] => self.remind = Remind::Before(0),
            ["remind", n, unit] => match n.parse::<u32>().ok().and_then(|n| n.checked_mul(unit_minutes(unit)?)) {
                Some(m) => self.remind = Remind::Before(m.min(MOST_LEAD)),
                None => return false,
            },
            _ => return false,
        }
        true
    }
}
/// A reminder is at most this long before: two weeks.
pub const MOST_LEAD: u32 = 14 * 1440;
pub fn unit_minutes(word: &str) -> Option<u32> {
    Some(match word {
        "m" | "min" | "mins" | "minute" | "minutes" => 1,
        "h" | "hr" | "hrs" | "hour" | "hours" => 60,
        "d" | "day" | "days" => 1440,
        "w" | "wk" | "week" | "weeks" => 7 * 1440,
        _ => return None,
    })
}
/// "30 min", "1 h", "2 days"
pub fn lead_words(m: u32) -> String {
    match m {
        m if m >= 1440 && m % 1440 == 0 => format!("{} day{}", m / 1440, if m == 1440 { "" } else { "s" }),
        m if m >= 60 && m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{m} min"),
    }
}
pub fn iso(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.y, d.m, d.d)
}
/// "2027-01-05", also with single digits for month and day.
pub fn read_iso(s: &str) -> Option<Date> {
    let mut parts = s.split('-');
    let mut next = |most: usize| parts.next().filter(|p| !p.is_empty() && p.len() <= most && p.bytes().all(|b| b.is_ascii_digit()));
    let (y, m, d) = (next(4)?, next(2)?, next(2)?);
    if y.len() != 4 || parts.next().is_some() {
        return None;
    }
    Date::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}
pub fn hm(m: u16) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}
fn read_hm(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    let ok = |p: &str| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit());
    if !ok(h) || !ok(m) || m.len() != 2 {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}
/// "15:00" or "15:00-16:00"
fn read_times(word: &str) -> Option<(u16, Option<u16>)> {
    match word.split_once('-') {
        Some((a, b)) => read_hm(a).zip(read_hm(b)).map(|(a, b)| (a, Some(b))),
        None => read_hm(word).map(|a| (a, None)),
    }
}
/// One line, without what cannot be shown, without the brackets that would read as tags, and not too long.
pub fn tidy(title: &str) -> Option<String> {
    let t: String = title
        .chars()
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let t: String = t.trim().chars().take(LONGEST).collect();
    let t = t.trim_end();
    (!t.is_empty()).then(|| t.to_string())
}

#[derive(Clone, Debug, PartialEq)]
enum Line {
    Entry(Entry),
    /// Anything else, kept as it is.
    Other(String),
}

/// All that the file says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    lines: Vec<Line>,
    next: u32,
}
impl Book {
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.lines.iter().filter_map(|l| match l {
            Line::Entry(e) => Some(e),
            Line::Other(_) => None,
        })
    }
    pub fn len(&self) -> usize {
        self.entries().count()
    }
    pub fn full(&self) -> bool {
        self.len() >= MOST
    }
    pub fn get(&self, key: u32) -> Option<&Entry> {
        self.entries().find(|e| e.key == key)
    }
    pub fn read(text: &str) -> Book {
        Book::read_after(text, 0)
    }
    fn read_after(text: &str, next: u32) -> Book {
        let mut book = Book { lines: vec![], next };
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim_end();
            let l = match Entry::read(line) {
                Some(mut e) => {
                    book.next += 1;
                    e.key = book.next;
                    Line::Entry(e)
                }
                None => Line::Other(line.to_string()),
            };
            book.lines.push(l);
        }
        book
    }
    pub fn written(&self) -> String {
        self.lines
            .iter()
            .map(|l| match l {
                Line::Entry(e) => e.line(),
                Line::Other(s) => s.clone(),
            } + "\n")
            .collect()
    }
    /// Put it at the end. Says which it is, or nothing if there is no room or nothing to call it.
    pub fn add(&mut self, mut e: Entry) -> Option<u32> {
        if self.full() {
            return None;
        }
        e.title = tidy(&e.title)?;
        Some(self.push(e))
    }
    fn push(&mut self, mut e: Entry) -> u32 {
        self.next += 1;
        (e.key, e.raw) = (self.next, None);
        self.lines.push(Line::Entry(e));
        self.next
    }
    /// The one with this key says this from now on, and keeps its place.
    pub fn replace(&mut self, key: u32, mut e: Entry) -> bool {
        let Some(title) = tidy(&e.title) else { return false };
        for l in &mut self.lines {
            if let Line::Entry(old) = l {
                if old.key == key {
                    (e.key, e.title, e.raw) = (key, title, None);
                    *old = e;
                    return true;
                }
            }
        }
        false
    }
    pub fn remove(&mut self, key: u32) -> bool {
        let n = self.lines.len();
        self.lines.retain(|l| !matches!(l, Line::Entry(e) if e.key == key));
        self.lines.len() < n
    }
    /// The file says `text` now; `known` is what it said when it was read or written last. What stands in it counts, and what was
    /// added here in the meantime goes after that; what was taken away or changed here stays so. Says whether there was any of that, so that it
    /// has to be written.
    pub fn take_over(&mut self, known: &str, text: &str) -> bool {
        let mut read = Book::read_after(text, self.next);
        let mut old: Vec<String> = Book::read(known).entries().map(Entry::line).collect();
        let mut more = false;
        for l in std::mem::take(&mut self.lines) {
            let Line::Entry(e) = l else { continue };
            if let Some(i) = old.iter().position(|o| *o == e.line()) {
                old.remove(i);
                continue;
            }
            // What is in the book already is not dropped for want of room: the file may have filled it meanwhile.
            read.push(e);
            more = true;
        }
        // What was known and is not here any more was taken away here, or has become another one.
        for o in old {
            if let Some(i) = read.lines.iter().position(|l| matches!(l, Line::Entry(e) if e.line() == o)) {
                read.lines.remove(i);
                more = true;
            }
        }
        *self = read;
        more
    }
}

// ---------------------------------------------------------------- reminding

/// One time something takes place, from wherever it is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Happening {
    pub title: String,
    pub date: Date,
    pub last: Date,
    /// Minutes from midnight: when it begins and when it ends.
    pub time: Option<(u16, u16)>,
    pub remind: Remind,
    pub location: String,
    /// A web address, only ever http or https.
    pub link: Option<String>,
    /// 0 for one's own, else the number of the calendar it is from.
    pub calendar: usize,
    /// The key of an own one.
    pub key: u32,
    pub repeats: bool,
    /// Its time zone is not known, and it is shown with the time as it was written.
    pub unsure: bool,
}
impl Happening {
    pub fn of(e: &Entry, date: Date, last: Date) -> Happening {
        let time = e.time.map(|(a, b)| (a, b.unwrap_or(a)));
        Happening {
            title: e.title.clone(),
            date,
            last,
            time,
            remind: e.remind,
            location: String::new(),
            link: None,
            calendar: 0,
            key: e.key,
            repeats: e.repeat != Repeat::Never,
            unsure: false,
        }
    }
    /// Its beginning in seconds, counted as `os::now` counts.
    pub fn begins(&self) -> i64 {
        (self.date.number() * DAY_MINUTES + i64::from(self.time.map_or(0, |t| t.0))) * 60
    }
    /// When to say something about it. `usual`: what the settings say, nothing for not at all. Those of other calendars that
    /// last whole days, holidays mostly, are never reminded of.
    pub fn reminder(&self, usual: Option<u32>) -> Option<i64> {
        let before = match self.remind {
            Remind::Never => return None,
            Remind::Before(m) => m,
            Remind::Usual if self.calendar > 0 && self.time.is_none() => return None,
            Remind::Usual => usual?,
        };
        let at = self.date.number() * DAY_MINUTES + i64::from(self.time.map_or(MORNING, |t| t.0));
        Some((at - i64::from(before)) * 60)
    }
}
/// Is all of this said on time? What is more than five minutes late was missed, and is told as that.
pub fn on_time(due: &[(i64, Happening)], now: i64) -> bool {
    due.iter().all(|d| now - d.0 < 300)
}
/// What stands over reminders that are told together: `many` of them, one alone only if it was missed.
pub fn reminders_title(many: usize, on_time: bool) -> String {
    match (many, on_time) {
        (1, _) => "Missed while you were away".into(),
        (n, true) => format!("{n} reminders"),
        (n, false) => format!("{n} reminders while you were away"),
    }
}
/// The ones that have to be said after `after` and no later than `now`, the earliest first, each with its moment.
pub fn due(all: &[Happening], usual: Option<u32>, after: i64, now: i64) -> Vec<(i64, &Happening)> {
    let mut out: Vec<(i64, &Happening)> = all.iter().filter_map(|h| Some((h.reminder(usual)?, h))).filter(|r| r.0 > after && r.0 <= now).collect();
    out.sort_by_key(|r| (r.0, r.1.begins()));
    out
}
/// When the next one after `now` has to be said.
pub fn next_due(all: &[Happening], usual: Option<u32>, now: i64) -> Option<i64> {
    all.iter().filter_map(|h| h.reminder(usual)).filter(|at| *at > now).min()
}
/// What the pill says about something that begins within the hour: "Dentist in 20 min". Just begun, it says so for a while.
pub fn soon(all: &[Happening], now: i64) -> Option<(usize, String)> {
    let (at, i, h) = all.iter().enumerate().filter(|h| h.1.time.is_some()).map(|(i, h)| (h.begins(), i, h)).filter(|h| h.0 - now <= 3600 && now - h.0 < 300).min_by_key(|h| h.0)?;
    let short: String = h.title.chars().take(18).collect();
    let short = if short.len() < h.title.len() { format!("{}\u{2026}", short.trim_end()) } else { short };
    let left = (at - now + 59).div_euclid(60);
    Some((i, if left > 0 { format!("{short} in {left} min") } else { format!("{short} now") }))
}

// ---------------------------------------------------------------- words about days

/// "Today", "in 12 days", "3 weeks ago"
pub fn far(day: Date, today: Date) -> String {
    let n = day.number() - today.number();
    match n {
        0 => return "Today".into(),
        1 => return "Tomorrow".into(),
        -1 => return "Yesterday".into(),
        _ => {}
    }
    let d = n.abs();
    let (many, word) = match d {
        d if d < 14 => (d, "day"),
        d if d < 60 => (d / 7, "week"),
        d if d < 365 => ((d as f32 / 30.44).round() as i64, "month"),
        d => (d / 365, "year"),
    };
    let s = if many == 1 { "" } else { "s" };
    if n > 0 {
        format!("in {many} {word}{s}")
    } else {
        format!("{many} {word}{s} ago")
    }
}
/// The same by days alone, within a sentence: "today", "in 360 days", "12 days ago".
pub fn days_away(day: Date, today: Date) -> String {
    match day.number() - today.number() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        n if n > 0 => format!("in {n} days"),
        n => format!("{} days ago", -n),
    }
}
/// Of the days from `a` to `b`, both counted: how many there are, how many are Monday to Friday, and the same in weeks and days.
pub fn span(a: Date, b: Date) -> (i64, i64, String) {
    let (a, b) = (a.min(b), a.max(b));
    let n = b.number() - a.number() + 1;
    let working = n / 7 * 5 + (0..n % 7).filter(|k| (a.weekday() as i64 + k) % 7 < 5).count() as i64;
    let one = |n: i64, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let weeks = match (n / 7, n % 7) {
        (0, _) => String::new(),
        (w, 0) => one(w, "week"),
        (w, d) => format!("{} and {}", one(w, "week"), one(d, "day")),
    };
    (n, working, weeks)
}
/// "Monday 28 December", with the year when it is not this one.
pub fn long_day(d: Date, today: Date) -> String {
    let year = if d.y == today.y { String::new() } else { format!(" {}", d.y) };
    format!("{} {} {}{year}", DAYS_LONG[d.weekday()], d.d, MONTHS[d.m as usize - 1])
}
/// "28 Dec", with the year when it is not this one.
pub fn short_day(d: Date, today: Date) -> String {
    let year = if d.y == today.y { String::new() } else { format!(" {}", d.y) };
    format!("{} {}{year}", d.d, &MONTHS[d.m as usize - 1][..3])
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn d(y: i32, m: u8, d: u8) -> Date {
        Date { y, m, d }
    }
    #[test]
    fn a_line_comes_back_as_it_was() {
        let text = "\u{feff}# my events\n2027-01-05 15:00-16:00 dentist [remind 30 min]\n2027-1-8..2027-1-10   holiday\n\n2027-03-05 birthday Ana [every year]\nnonsense [every day]\n2027-02-30 no such day\n";
        let b = Book::read(text);
        assert_eq!(b.written(), text.trim_start_matches('\u{feff}'));
        let e: Vec<&Entry> = b.entries().collect();
        assert_eq!(e.len(), 3);
        assert_eq!((e[0].title.as_str(), e[0].date, e[0].time, e[0].remind), ("dentist", d(2027, 1, 5), Some((900, Some(960))), Remind::Before(30)));
        assert_eq!((e[1].title.as_str(), e[1].last), ("holiday", d(2027, 1, 10)));
        assert_eq!((e[2].title.as_str(), e[2].repeat), ("birthday Ana", Repeat::Yearly(1)));
    }
    #[test]
    fn what_is_written_is_read_the_same() {
        let mut b = Book::default();
        let mut all = vec![];
        for (k, repeat) in [
            Repeat::Never,
            Repeat::Daily,
            Repeat::Days(2),
            Repeat::Days(90),
            Repeat::Weekdays,
            Repeat::Weekly(1),
            Repeat::Weekly(2),
            Repeat::Monthly(1),
            Repeat::Monthly(6),
            Repeat::Yearly(1),
        ]
        .into_iter()
        .enumerate()
        {
            let mut e = Entry::new(&format!("thing {k} [x] #1"), d(2027, 1, 5));
            e.repeat = repeat;
            e.time = [None, Some((0, None)), Some((23 * 60 + 59, Some(60)))][k % 3];
            e.remind = [Remind::Usual, Remind::Never, Remind::Before(0), Remind::Before(90), Remind::Before(1440), Remind::Before(60)][k % 6];
            if repeat != Repeat::Never {
                (e.until, e.not) = (Some(d(2028, 1, 1)), vec![d(2027, 1, 12), d(2027, 2, 2)]);
            }
            let key = b.add(e).unwrap();
            all.push(b.get(key).unwrap().clone());
        }
        let again = Book::read(&b.written());
        for (a, b) in again.entries().zip(&all) {
            assert_eq!(
                (&a.title, a.date, a.last, a.time, a.repeat, a.until, &a.not, a.remind),
                (&b.title, b.date, b.last, b.time, b.repeat, b.until, &b.not, b.remind),
                "{}",
                b.line()
            );
        }
        assert_eq!(again.written(), b.written());
        assert_eq!(all[0].title, "thing 0 (x) #1", "brackets would read as tags");
    }
    #[test]
    fn days_of_repeated_ones() {
        let mut e = Entry::new("standup", d(2027, 1, 1));
        e.repeat = Repeat::Weekdays;
        e.not = vec![d(2027, 1, 5)];
        let days: Vec<u8> = e.occurrences(d(2027, 1, 1), d(2027, 1, 11)).iter().map(|o| o.0.d).collect();
        assert_eq!(days, [1, 4, 6, 7, 8, 11]);
        // Set up on a Saturday, it begins on Monday.
        e.date = d(2027, 1, 2);
        assert_eq!(e.occurrences(d(2027, 1, 1), d(2027, 1, 4)), [(d(2027, 1, 4), d(2027, 1, 4))]);
        // One that lasts is there on each of its days.
        let mut h = Entry::new("holiday", d(2026, 12, 30));
        h.last = d(2027, 1, 3);
        assert_eq!(h.occurrences(d(2027, 1, 1), d(2027, 1, 1)), [(d(2026, 12, 30), d(2027, 1, 3))]);
        assert!(h.occurrences(d(2027, 1, 4), d(2027, 2, 1)).is_empty());
        h.repeat = Repeat::Yearly(1);
        assert_eq!(h.occurrences(d(2028, 1, 1), d(2028, 1, 1)), [(d(2027, 12, 30), d(2028, 1, 3))]);
    }
    #[test]
    fn every_so_many_days() {
        let mut e = Entry::new("water plants", d(2027, 1, 30));
        e.repeat = Repeat::Days(3);
        let days: Vec<(u8, u8)> = e.occurrences(d(2027, 2, 1), d(2027, 2, 9)).iter().map(|o| (o.0.m, o.0.d)).collect();
        assert_eq!(days, [(2, 2), (2, 5), (2, 8)]);
        assert_eq!(e.line(), "2027-01-30 water plants [every 3 days]");
        assert_eq!(Book::read(&e.line()).entries().next().unwrap().repeat, Repeat::Days(3));
        assert_eq!(Book::read("2027-01-30 x [every 1 days]").entries().next().unwrap().repeat, Repeat::Daily);
    }
    #[test]
    fn what_was_changed_in_the_file_by_hand_counts() {
        let known = "2027-01-05 a\n# note\n2027-01-06 b\n";
        let mut book = Book::read(known);
        let keys: Vec<u32> = book.entries().map(|e| e.key).collect();
        book.add(Entry::new("here", d(2027, 1, 7)));
        assert!(book.take_over(known, "# other note\n2027-01-06 b changed\n"));
        assert_eq!(book.written(), "# other note\n2027-01-06 b changed\n2027-01-07 here\n");
        assert!(book.entries().all(|e| !keys.contains(&e.key)), "a key is never given twice");
        let known = book.written();
        assert!(!book.take_over(&known, "2027-01-08 only this\n"));
        assert_eq!(book.written(), "2027-01-08 only this\n");
    }
    #[test]
    fn it_has_an_end() {
        let mut b = Book::read(&"2027-01-01 x\n".repeat(MOST + 5));
        assert_eq!((b.len(), b.add(Entry::new("more", d(2027, 1, 1)))), (MOST + 5, None));
        assert_eq!(Book::default().add(Entry::new(" \t", d(2027, 1, 1))), None);
        let mut b = Book::default();
        let k = b.add(Entry::new(&"é".repeat(500), d(2027, 1, 1))).unwrap();
        assert_eq!(b.get(k).unwrap().title.chars().count(), LONGEST);
        assert!(!b.replace(k, Entry::new("", d(2027, 1, 1))) && b.remove(k) && !b.remove(k));
    }
    #[test]
    fn a_full_book_loses_nothing_that_was_changed_here() {
        let known: String = (0..MOST).map(|k| format!("2027-01-05 e{k}\n")).collect();
        let mut book = Book::read(&known);
        let first = book.entries().next().unwrap().key;
        assert!(book.replace(first, Entry::new("changed", d(2027, 1, 5))));
        assert!(book.take_over(&known, &known));
        assert_eq!(book.len(), MOST);
        assert!(book.written().contains("2027-01-05 changed\n") && !book.written().contains("2027-01-05 e0\n"));
        // Added here while the file was filled elsewhere: both stay.
        let known: String = (1..MOST).map(|k| format!("2027-01-05 e{k}\n")).collect();
        let mut book = Book::read(&known);
        book.add(Entry::new("here", d(2027, 1, 6))).unwrap();
        book.take_over(&known, &format!("{known}2027-01-07 there\n"));
        assert_eq!(book.len(), MOST + 1);
    }
    #[test]
    fn reminders_fall_where_they_should() {
        let mut a = Entry::new("a", d(2027, 1, 5));
        a.time = Some((15 * 60, None));
        let mut whole = Entry::new("whole", d(2027, 1, 5));
        whole.remind = Remind::Before(1440);
        let of = |e: &Entry| Happening::of(e, e.date, e.last);
        let mut theirs = of(&Entry::new("holiday", d(2027, 1, 5)));
        theirs.calendar = 1;
        let all = [of(&a), of(&whole), theirs];
        let at = |day: u8, h: i64, m: i64| d(2027, 1, day).number() * 86_400 + h * 3600 + m * 60;
        assert_eq!(all[0].reminder(Some(30)), Some(at(5, 14, 30)));
        assert_eq!(all[0].reminder(None), None);
        assert_eq!(all[1].reminder(None), Some(at(4, 9, 0)), "what was said for it counts also when the setting is off");
        assert_eq!(all[2].reminder(Some(0)), None, "a whole day of somebody else's calendar is not rung about");
        assert_eq!(next_due(&all, Some(0), at(4, 8, 0)), Some(at(4, 9, 0)));
        assert_eq!(next_due(&all, Some(0), at(4, 9, 0)), Some(at(5, 15, 0)));
        let said = due(&all, Some(0), at(4, 9, 0), at(5, 15, 0));
        assert_eq!(said.len(), 1);
        assert_eq!((said[0].0, said[0].1.title.as_str()), (at(5, 15, 0), "a"));
        assert_eq!(due(&all, Some(0), 0, at(6, 0, 0)).len(), 2);
        assert_eq!(soon(&all, at(5, 13, 59)), None);
        assert_eq!(soon(&all, at(5, 14, 40)).unwrap().1, "a in 20 min");
        assert_eq!(soon(&all, at(5, 14, 59) + 30).unwrap().1, "a in 1 min");
        assert_eq!(soon(&all, at(5, 15, 2)).unwrap().1, "a now");
        assert_eq!(soon(&all, at(5, 15, 5)), None);
    }
    #[test]
    fn two_at_one_moment_are_on_time() {
        let h = |title: &str| Happening::of(&Entry::new(title, d(2027, 1, 5)), d(2027, 1, 5), d(2027, 1, 5));
        let due = |a: i64, b: i64| [(a, h("a")), (b, h("b"))];
        assert!(on_time(&due(1000, 1000), 1000) && on_time(&due(1000, 1200), 1299));
        assert!(!on_time(&due(1000, 1200), 1300), "the older of them was missed");
        assert_eq!(reminders_title(2, true), "2 reminders");
        assert_eq!(reminders_title(3, false), "3 reminders while you were away");
        assert_eq!(reminders_title(1, false), "Missed while you were away");
    }
    #[test]
    fn words_about_days() {
        let today = d(2026, 12, 27);
        for (n, words) in [
            (0, "Today"),
            (1, "Tomorrow"),
            (-1, "Yesterday"),
            (12, "in 12 days"),
            (-21, "3 weeks ago"),
            (14, "in 2 weeks"),
            (75, "in 2 months"),
            (-400, "1 year ago"),
            (800, "in 2 years"),
        ] {
            assert_eq!(far(today.plus(n), today), words);
        }
        assert_eq!(span(d(2026, 12, 28), d(2027, 1, 8)), (12, 10, "1 week and 5 days".into()));
        assert_eq!(span(d(2027, 1, 9), d(2027, 1, 10)), (2, 0, "".into()));
        assert_eq!(span(d(2027, 1, 17), d(2027, 1, 4)), (14, 10, "2 weeks".into()));
        for n in 0..40 {
            let (a, b) = (d(2027, 3, 3), d(2027, 3, 3).plus(n));
            assert_eq!(span(a, b).1, (0..=n).filter(|k| a.plus(*k).weekday() < 5).count() as i64);
        }
        assert_eq!(long_day(d(2026, 12, 28), today), "Monday 28 December");
        for (n, words) in [(0, "today"), (1, "tomorrow"), (-1, "yesterday"), (360, "in 360 days"), (-12, "12 days ago")] {
            assert_eq!(days_away(today.plus(n), today), words);
        }
        assert_eq!((short_day(d(2027, 1, 3), today), lead_words(2880), lead_words(90), lead_words(120)), ("3 Jan 2027".into(), "2 days".into(), "90 min".into(), "2 h".into()));
    }
    #[test]
    fn one_over_midnight_is_on_both_days() {
        let b = Book::read("2027-01-05 23:00-01:00 train\n2027-01-05 21:00-23:00 film\n2027-01-05 22:00-00:00 dance\n");
        let day = Date { y: 2027, m: 1, d: 6 };
        let there: Vec<_> = b.entries().filter(|e| !e.occurrences(day, day).is_empty()).map(|e| e.title.as_str()).collect();
        assert_eq!(there, ["train"]);
        assert!(b.written().contains("2027-01-05 23:00-01:00 train"));
    }
    #[test]
    fn each_tag_is_read_and_a_wrong_one_is_part_of_the_title() {
        let one = |line: &str| Book::read(line).entries().next().cloned().unwrap();
        assert_eq!(one("2027-01-05 x [every 3 months]").repeat, Repeat::Monthly(3));
        assert_eq!(one("2027-01-05 x [every 2 years]").repeat, Repeat::Yearly(2));
        assert_eq!(one("2027-01-05 x [every 4 weeks]").repeat, Repeat::Weekly(4));
        assert_eq!(one("2027-01-05 x [every month]").repeat, Repeat::Monthly(1));
        assert_eq!(one("2027-01-05 x [every day]").repeat, Repeat::Daily);
        assert_eq!(one("2027-01-05 x [remind 2 weeks]").remind, Remind::Before(MOST_LEAD));
        assert_eq!(one("2027-01-05 x [remind 999 weeks]").remind, Remind::Before(MOST_LEAD), "never more than two weeks");
        for bad in [
            "x [every 0 weeks]",
            "x [every many weeks]",
            "x [every 2 fortnights]",
            "x [until soon]",
            "x [not then]",
            "x [remind 30]",
            "x [remind 30 moons]",
            "x [remind 999999999 weeks]",
            "x [whatever]",
            "x ]",
        ] {
            let e = one(&format!("2027-01-05 {bad}"));
            // Brackets that are no tag are not kept as brackets.
            assert_eq!((e.title, e.repeat, e.until, e.remind), (tidy(bad).unwrap(), Repeat::Never, None, Remind::Usual), "{bad}");
        }
    }
    #[test]
    fn what_is_no_date_or_time_is_not_read_as_one() {
        for bad in ["27-01-05", "20270-01-05", "2027-001-05", "2027-01", "2027-01-05-1", "2027-+1-05", "", "--"] {
            assert_eq!(read_iso(bad), None, "{bad}");
        }
        for bad in ["24:00", "12:60", "12:5", "1200", ":30", "12:", "123:00", "-1:00"] {
            assert_eq!(read_hm(bad), None, "{bad}");
        }
        assert_eq!(read_hm("7:05"), Some(425));
    }
    #[test]
    fn a_title_that_begins_like_a_time_stays_a_title() {
        for title in ["10:00 call mum", "9:00-10:00 slot", "x [all day]", "7:30"] {
            let mut b = Book::default();
            let k = b.add(Entry::new(title, d(2027, 1, 5))).unwrap();
            let again = Book::read(&b.written());
            let e = again.entries().next().unwrap();
            assert_eq!((e.title.as_str(), e.time), (b.get(k).unwrap().title.as_str(), None), "{}", b.written());
            assert_eq!(again.written(), b.written());
        }
    }
    #[test]
    fn what_was_taken_away_here_is_not_brought_back_by_the_file() {
        let known = "2027-01-05 a\n2027-01-06 b\n";
        let mut book = Book::read(known);
        let a = book.entries().next().unwrap().key;
        assert!(book.remove(a));
        // The file has been touched since, and still says both.
        assert!(book.take_over(known, "2027-01-05 a\n2027-01-06 b\n2027-01-07 c\n"));
        assert_eq!(book.written(), "2027-01-06 b\n2027-01-07 c\n");
        assert!(!book.replace(a, Entry::new("gone", d(2027, 1, 1))));
    }
    #[test]
    fn what_is_never_to_be_reminded_of_is_not() {
        let mut e = Entry::new("a", d(2027, 1, 5));
        e.remind = Remind::Never;
        assert_eq!(Happening::of(&e, e.date, e.last).reminder(Some(5)), None);
    }

    fn rng(state: &mut u64, n: u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state % n
    }
    #[test]
    fn any_bytes_make_a_book_that_is_written_as_it_was_found() {
        let parts =
            ["2027-01-05", "..", " ", "15:00", "-", "[", "]", "every", "day", "week", "not", "until", "remind", "0", "3", "x", "\t", "\u{feff}", "\u{1}", "é🙂", "\n", "\r\n"];
        let mut s = 9;
        for _ in 0..3000 {
            let text: String = (0..rng(&mut s, 20)).map(|_| parts[rng(&mut s, parts.len() as u64) as usize]).collect();
            let book = Book::read(&text);
            let written = book.written();
            assert_eq!(Book::read(&written).written(), written, "{text:?}");
            for e in book.entries() {
                assert!(e.last >= e.date && !e.title.is_empty() && e.title.chars().count() <= LONGEST, "{text:?}");
                let days = e.occurrences(d(2027, 1, 1), d(2027, 3, 1));
                assert!(days.windows(2).all(|w| w[0].0 < w[1].0) && days.iter().all(|o| o.0 <= o.1), "{text:?}");
            }
        }
    }
    /// Any title somebody can give an event, made as `tidy` leaves it.
    fn any_title(d: &mut crate::base::chaos::Dice) -> Option<String> {
        let words = ["dentist", "call", "Ana", "10:00", "25:99", "9-10", "every", "day", "all", "(all day)", "..", "2027-01-05", "until", "-", "#", "é"];
        tidy(&d.words(&words, 6))
    }
    #[test]
    fn an_event_written_to_the_file_reads_back_as_it_was() {
        use crate::base::chaos::Dice;
        let mut d = Dice::new(13);
        for _ in 0..6000 {
            let Some(title) = any_title(&mut d) else { continue };
            let date = Date::numbered(19_000 + d.under(5000) as i64);
            let mut e = Entry::new(&title, date);
            e.last = date.plus(*d.pick(&[0, 0, 1, 30]));
            let at = d.under(1440) as u16;
            e.time = *d.pick(&[None, Some((at, None)), Some((at, Some((at + 45) % 1440)))]);
            e.repeat = *d.pick(&[Repeat::Never, Repeat::Daily, Repeat::Days(3), Repeat::Weekdays, Repeat::Weekly(1), Repeat::Weekly(2), Repeat::Monthly(1), Repeat::Yearly(4)]);
            if e.repeat != Repeat::Never {
                e.until = *d.pick(&[None, Some(date.plus(400))]);
                e.not = d.pick(&[vec![], vec![date.plus(7)], vec![date.plus(7), date.plus(14)]]).clone();
            }
            e.remind = *d.pick(&[Remind::Usual, Remind::Never, Remind::Before(0), Remind::Before(15), Remind::Before(90), Remind::Before(2880), Remind::Before(20_160)]);
            let line = e.line();
            let back = Entry::read(&line).unwrap_or_else(|| panic!("{line:?} is no event"));
            let of = |e: &Entry| (e.title.clone(), e.date, e.last, e.time, e.repeat, e.until, e.not.clone(), e.remind);
            assert_eq!(of(&back), of(&e), "written as {line:?}");
        }
    }
    #[test]
    fn a_file_of_events_that_is_nonsense_is_kept_as_it_is() {
        use crate::base::chaos::Dice;
        let good =
            "# mine\n2027-01-05 15:00-16:00 dentist [remind 30 min]\n2027-01-08..2027-01-10 holiday\n2027-03-05 birthday Ana [every year] [not 2028-03-05]\nnonsense [every day]\n";
        let mut d = Dice::new(14);
        for _ in 0..3000 {
            let text = String::from_utf8_lossy(&d.spoilt(good.as_bytes())).into_owned();
            let book = Book::read(&text);
            // Not one line goes missing, whether it was understood or not.
            let written = book.written();
            let lines = |t: &str| t.trim_start_matches('\u{feff}').lines().map(|l| l.trim_end().to_string()).collect::<Vec<_>>();
            assert_eq!(lines(&written), lines(&text));
            assert_eq!(Book::read(&written).written(), written);
            // And whatever is in it can be asked when it happens.
            let from = Date::new(2027, 1, 1).unwrap();
            book.entries().for_each(|e| assert!(e.occurrences(from, from.plus(60)).len() <= 61));
        }
    }
}
