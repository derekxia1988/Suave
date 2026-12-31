//! Calendars of others, in iCalendar (RFC 5545), as Google, Outlook, iCloud and holiday calendars send them. Only read, and
//! read with suspicion: whatever is in such a file, it must not stop anything, take for ever or grow without end. What is
//! not understood is passed over. Nothing in it is ever opened or run; of a web address only that it is one is kept.
//!
//! Time zones are named in these files and worked out elsewhere (`Clocks`): a time whose zone is not known is shown as
//! written, and marked.
use super::agenda::{Happening, Remind};
use super::date::Date;
use super::recur::{self, Freq, Rule};
use std::collections::HashMap;

/// No more events are read from one file, and no longer texts kept.
const MOST_ITEMS: usize = 20_000;
const LONGEST_LINE: usize = 64 << 10;
const LONGEST_TEXT: usize = 200;
const LONGEST_LINK: usize = 1000;
/// And no more times come out of all of one file for one look.
const MOST_OUT: usize = 4000;
const DEEPEST: usize = 16;
const DAY: i64 = 1440;

/// Turns the time of one place into that of another. Times are minutes since 1970, as a wall clock counts them, or in
/// Greenwich (`utc`). No zone means the one of this computer.
pub trait Clocks {
    fn utc(&mut self, zone: Option<&str>, wall: i64) -> Option<i64>;
    fn wall(&mut self, zone: Option<&str>, utc: i64) -> Option<i64>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    /// The same time wherever one is.
    Floating,
    Greenwich,
    /// One of `Calendar::zones`.
    Named(u16),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    date: Date,
    /// Minutes from midnight; none for a whole day.
    min: Option<u16>,
    zone: Zone,
}
impl Stamp {
    fn wall(self) -> i64 {
        self.date.number() * DAY + i64::from(self.min.unwrap_or(0))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    uid: String,
    title: String,
    location: String,
    link: Option<String>,
    start: Stamp,
    end: Option<Stamp>,
    /// In minutes; used where there is no end.
    lasts: Option<i64>,
    rule: Option<Box<Rule>>,
    until: Option<Stamp>,
    except: Vec<Stamp>,
    also: Vec<Stamp>,
    /// This one takes the place of the time of a repeated one that began then.
    replaces: Option<Stamp>,
    cancelled: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calendar {
    pub name: Option<String>,
    zones: Vec<String>,
    items: Vec<Item>,
}
impl Calendar {
    #[cfg(test)]
    #[cfg_attr(coverage_nightly, coverage(off))]
    pub fn len(&self) -> usize {
        self.items.len()
    }
}

// ---------------------------------------------------------------- reading

/// The lines as they were meant: a line that was broken is one again. Broken between bytes, which may be inside a letter.
fn unfolded(bytes: &[u8]) -> Vec<String> {
    let mut all = vec![];
    let mut line: Vec<u8> = vec![];
    let mut done = |line: &mut Vec<u8>| {
        if !line.is_empty() && line.len() <= LONGEST_LINE {
            all.push(String::from_utf8_lossy(line).into_owned());
        }
        line.clear();
    };
    for raw in bytes.split(|b| *b == b'\n') {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        match raw.first() {
            Some(b' ' | b'\t') => {
                // One that is far too long already only grows far enough to be seen as that.
                if line.len() <= LONGEST_LINE {
                    line.extend_from_slice(&raw[1..]);
                }
            }
            _ => {
                done(&mut line);
                line.extend_from_slice(raw);
            }
        }
    }
    done(&mut line);
    all
}

struct Property<'a> {
    name: String,
    params: Vec<(String, &'a str)>,
    value: &'a str,
}
impl Property<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|p| p.0 == name).map(|p| p.1)
    }
}
/// "NAME;KEY=value;OTHER="with : and ; in it":value"
fn property(line: &str) -> Option<Property<'_>> {
    let end = line.find([';', ':'])?;
    let name = line[..end].to_ascii_uppercase();
    let mut params = vec![];
    let mut rest = &line[end..];
    while let Some(after) = rest.strip_prefix(';') {
        let eq = after.find(['=', ';', ':'])?;
        let key = after[..eq].to_ascii_uppercase();
        rest = &after[eq..];
        let mut value = "";
        if let Some(mut v) = rest.strip_prefix('=') {
            // Several values with commas between them, each in quotes or not; the whole of them is one here.
            let all = v;
            loop {
                if let Some(quoted) = v.strip_prefix('"') {
                    v = &quoted[quoted.find('"')? + 1..];
                } else {
                    v = &v[v.find([',', ';', ':']).unwrap_or(v.len())..];
                }
                match v.strip_prefix(',') {
                    Some(more) => v = more,
                    None => break,
                }
            }
            value = &all[..all.len() - v.len()];
            value = value.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(value);
            rest = v;
        }
        if params.len() < 16 {
            params.push((key, value));
        }
    }
    Some(Property { name, params, value: rest.strip_prefix(':')? })
}

/// Without the backslashes, on one line, and not too long.
fn text(value: &str, most: usize) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    let mut n = 0;
    while let Some(c) = chars.next() {
        let c = match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => ' ',
                Some(c) => c,
                None => break,
            },
            c => c,
        };
        let c = if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { ' ' } else { c };
        out.push(c);
        n += 1;
        if n >= most {
            break;
        }
    }
    out.trim().to_string()
}

/// The first web address in a text, if there is one.
fn link_in(value: &str) -> Option<String> {
    let at = value.find("https://").into_iter().chain(value.find("http://")).min()?;
    // An escaped comma or semicolon belongs to it. A line that ends does not: "\n" stays as it is, and ends it.
    let rest = &value[at..].replace("\\,", ",").replace("\\;", ";");
    let end = rest.find(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\\')).unwrap_or(rest.len());
    let link = rest[..end].trim_end_matches(['.', ',', ';', ':', ')', ']', '\'', '|']);
    web(link)
}
/// Is it a web address and nothing else? Only such a thing is ever handed to Windows to open.
pub fn web(link: &str) -> Option<String> {
    let rest = link.strip_prefix("https://").or_else(|| link.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let plain = link.len() <= LONGEST_LINK
        && !link.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    (plain && !host.is_empty() && !host.contains('@')).then(|| link.to_string())
}

fn digits(s: &str) -> Option<u32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}
/// "20270105", "20270105T150000", "20270105T150000Z"; with the zone it names.
fn stamp(value: &str, zone: Option<&str>, zones: &mut Vec<String>) -> Option<Stamp> {
    let value = value.trim();
    let (day, time) = match value.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (value, None),
    };
    if day.len() != 8 {
        return None;
    }
    let date = Date::new(digits(day.get(..4)?)? as i32, digits(day.get(4..6)?)? as u8, digits(day.get(6..)?)? as u8)?;
    let Some(time) = time else { return Some(Stamp { date, min: None, zone: Zone::Floating }) };
    let (time, greenwich) = match time.strip_suffix(['Z', 'z']) {
        Some(t) => (t, true),
        None => (time, false),
    };
    let (h, m) = (digits(time.get(..2)?)?, digits(time.get(2..4)?)?);
    if h > 23 || m > 59 {
        return None;
    }
    let zone = if greenwich {
        Zone::Greenwich
    } else if let Some(name) = zone.map(str::trim).filter(|z| !z.is_empty()) {
        let name = text(name, 120);
        let at = match zones.iter().position(|z| *z == name) {
            Some(i) => i,
            None if zones.len() < 200 => {
                zones.push(name);
                zones.len() - 1
            }
            None => return Some(Stamp { date, min: Some((h * 60 + m) as u16), zone: Zone::Floating }),
        };
        Zone::Named(at as u16)
    } else {
        Zone::Floating
    };
    Some(Stamp { date, min: Some((h * 60 + m) as u16), zone })
}

/// "P1D", "PT1H30M", "P2W": in minutes.
fn duration(value: &str) -> Option<i64> {
    let v = value.trim();
    let v = v.strip_prefix('+').unwrap_or(v);
    let mut rest = v.strip_prefix('P')?;
    let (mut all, mut time) = (0i64, false);
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('T') {
            (rest, time) = (r, true);
            continue;
        }
        let n = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let many = i64::from(digits(rest.get(..n)?)?);
        let each = match (rest[n..].chars().next()?, time) {
            ('W', false) => 7 * DAY,
            ('D', false) => DAY,
            ('H', true) => 60,
            ('M', true) => 1,
            ('S', true) => 0,
            _ => return None,
        };
        all = all.saturating_add(many.saturating_mul(each));
        rest = &rest[n + 1..];
    }
    Some(all.min(3660 * DAY))
}

fn weekday(s: &str) -> Option<u8> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|d| *d == s).map(|i| i as u8)
}
/// The rule and, apart from it, until when. None for a rule that is not understood: better once than wrong for ever.
fn rule(value: &str, zones: &mut Vec<String>) -> Option<(Rule, Option<Stamp>)> {
    let mut freq = None;
    let mut r = Rule::new(Freq::Daily);
    let mut until = None;
    let mut named: Vec<String> = vec![];
    for part in value.split(';').filter(|p| !p.is_empty()) {
        let (key, v) = part.split_once('=')?;
        // Twice is not allowed, and could make a list as long as somebody likes.
        if named.iter().any(|n| n.eq_ignore_ascii_case(key)) || named.len() > 32 {
            return None;
        }
        named.push(key.into());
        let v = v.to_ascii_uppercase();
        let list = || v.split(',').take(64);
        let signed = |s: &str| s.trim().parse::<i32>().ok();
        match key.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match v.as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return None,
                });
            }
            "INTERVAL" => r.interval = digits(&v).filter(|n| *n > 0)?,
            "COUNT" => r.count = Some(digits(&v)?),
            "UNTIL" => until = Some(stamp(&v, None, zones)?),
            "BYDAY" => {
                for d in list() {
                    let d = d.trim();
                    let at = d.len().checked_sub(2)?;
                    let day = weekday(d.get(at..)?)?;
                    let ord = match &d[..at] {
                        "" => 0,
                        n => signed(n).filter(|n| (-53..=53).contains(n))? as i8,
                    };
                    r.byday.push((ord, day));
                }
            }
            "BYMONTHDAY" => {
                for d in list() {
                    r.bymonthday.push(signed(d).filter(|n| (-31..=31).contains(n) && *n != 0)? as i8);
                }
            }
            "BYMONTH" => {
                for m in list() {
                    r.bymonth.push(digits(m).filter(|m| (1..=12).contains(m))? as u8);
                }
            }
            "BYSETPOS" => {
                for p in list() {
                    r.bysetpos.push(signed(p).filter(|n| (-366..=366).contains(n) && *n != 0)? as i16);
                }
            }
            "WKST" => r.wkst = weekday(&v)?,
            // Seconds and hours have no meaning for whole days, the rest is not known here.
            "BYSECOND" | "BYMINUTE" | "BYHOUR" => {}
            "BYYEARDAY" | "BYWEEKNO" => return None,
            _ => {}
        }
    }
    r.freq = freq?;
    // Each once, or every one of them would be worked out for all the others.
    r.byday.sort_unstable_by_key(|d| (d.0, d.1));
    r.byday.dedup();
    r.bymonthday.sort_unstable();
    r.bymonthday.dedup();
    r.bymonth.sort_unstable();
    r.bymonth.dedup();
    r.bysetpos.sort_unstable();
    r.bysetpos.dedup();
    Some((r, until))
}

#[derive(Default)]
struct Reading {
    uid: String,
    title: String,
    location: String,
    url: Option<String>,
    meeting: Option<String>,
    in_location: Option<String>,
    in_description: Option<String>,
    start: Option<Stamp>,
    end: Option<Stamp>,
    lasts: Option<i64>,
    rule: Option<(Rule, Option<Stamp>)>,
    except: Vec<Stamp>,
    also: Vec<Stamp>,
    replaces: Option<Stamp>,
    cancelled: bool,
}
impl Reading {
    fn take(&mut self, p: &Property, zones: &mut Vec<String>) {
        let zone = p.param("TZID");
        match p.name.as_str() {
            "UID" => self.uid = text(p.value, LONGEST_TEXT),
            "SUMMARY" => self.title = text(p.value, LONGEST_TEXT),
            "LOCATION" => {
                self.location = text(p.value, LONGEST_TEXT);
                self.in_location = link_in(p.value);
            }
            "DESCRIPTION" => self.in_description = link_in(p.value),
            "URL" => self.url = web(p.value.trim()),
            "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" => self.meeting = web(p.value.trim()),
            "DTSTART" => self.start = stamp(p.value, zone, zones),
            "DTEND" => self.end = stamp(p.value, zone, zones),
            "DURATION" => self.lasts = duration(p.value),
            "RRULE" => self.rule = rule(p.value, zones),
            "EXDATE" => self.except.extend(p.value.split(',').filter_map(|v| stamp(v, zone, zones)).take(1000usize.saturating_sub(self.except.len()))),
            "RDATE" => self.also.extend(p.value.split(',').filter_map(|v| stamp(v.split('/').next()?, zone, zones)).take(1000usize.saturating_sub(self.also.len()))),
            "RECURRENCE-ID" => self.replaces = stamp(p.value, zone, zones),
            "STATUS" => self.cancelled = p.value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    fn item(self) -> Option<Item> {
        let start = self.start?;
        let link = self.url.or(self.meeting).or(self.in_location).or(self.in_description);
        // An address as the place is said by its button.
        let location = if link.is_some() && web(&self.location).is_some() { String::new() } else { self.location };
        let (rule, until) = match self.rule {
            Some((r, u)) => (Some(Box::new(r)), u),
            None => (None, None),
        };
        let title = if self.title.is_empty() { "(no title)".into() } else { self.title };
        Some(Item {
            uid: self.uid,
            title,
            location,
            link,
            start,
            end: self.end,
            lasts: self.lasts,
            rule,
            until,
            except: self.except,
            also: self.also,
            replaces: self.replaces,
            cancelled: self.cancelled,
        })
    }
}

/// Nothing if this is no calendar at all.
pub fn parse(bytes: &[u8]) -> Option<Calendar> {
    let mut cal = Calendar::default();
    let mut inside: Vec<String> = vec![];
    let mut is_one = false;
    let mut event: Option<Reading> = None;
    for line in unfolded(bytes) {
        let Some(p) = property(line.trim_start_matches('\u{feff}')) else { continue };
        match p.name.as_str() {
            "BEGIN" => {
                let what = p.value.trim().to_ascii_uppercase();
                is_one |= what == "VCALENDAR";
                if what == "VEVENT" && event.is_none() {
                    event = Some(Reading::default());
                }
                if inside.len() < DEEPEST {
                    inside.push(what);
                }
            }
            "END" => {
                let what = p.value.trim().to_ascii_uppercase();
                if let Some(at) = inside.iter().rposition(|w| *w == what) {
                    inside.truncate(at);
                }
                if what == "VEVENT" {
                    if let Some(item) = event.take().and_then(Reading::item) {
                        if cal.items.len() < MOST_ITEMS {
                            cal.items.push(item);
                        }
                    }
                }
            }
            // What is said of an alarm inside an event is not said of the event.
            _ => match (&mut event, inside.last().map(String::as_str)) {
                (Some(e), Some("VEVENT")) => e.take(&p, &mut cal.zones),
                (None, Some("VCALENDAR")) if p.name == "X-WR-CALNAME" => cal.name = Some(text(p.value, 60)).filter(|n| !n.is_empty()),
                _ => {}
            },
        }
    }
    cal.items.shrink_to_fit();
    is_one.then_some(cal)
}

// ---------------------------------------------------------------- when it takes place

struct Local<'a> {
    cal: &'a Calendar,
    clocks: &'a mut dyn Clocks,
}
impl<'a> Local<'a> {
    fn name(&self, z: Zone) -> Option<&'a str> {
        match z {
            Zone::Floating => None,
            Zone::Greenwich => Some("UTC"),
            Zone::Named(i) => self.cal.zones.get(usize::from(i)).map(String::as_str),
        }
    }
    /// The time of this computer for a time of a zone, and whether the zone was known.
    fn here(&mut self, wall: i64, zone: Zone) -> (i64, bool) {
        if zone == Zone::Floating {
            return (wall, true);
        }
        let name = self.name(zone);
        match self.clocks.utc(name, wall).and_then(|u| self.clocks.wall(None, u)) {
            Some(w) => (w, true),
            None => (wall, false),
        }
    }
    /// What a stamp says in another zone.
    fn there(&mut self, s: Stamp, zone: Zone) -> i64 {
        if s.zone == zone || s.zone == Zone::Floating || s.min.is_none() {
            return s.wall();
        }
        let from = self.name(s.zone);
        let Some(utc) = self.clocks.utc(from, s.wall()) else { return s.wall() };
        let to = self.name(zone);
        self.clocks.wall(to, utc).unwrap_or(s.wall())
    }
    /// The moment of a stamp as Greenwich counts it; one without a zone is read in `zone`. None where no zone says.
    fn moment(&mut self, s: Stamp, zone: Zone) -> Option<i64> {
        let of = if s.zone == Zone::Floating { zone } else { s.zone };
        if of == Zone::Floating {
            return None;
        }
        let name = self.name(of);
        self.clocks.utc(name, s.wall())
    }
    /// The time of this computer so many minutes after a time of a zone. Counted in Greenwich, so that a change to or from
    /// summer time on the way is neither lost nor made up.
    fn later(&mut self, wall: i64, zone: Zone, minutes: i64) -> Option<i64> {
        if zone == Zone::Floating {
            return None;
        }
        let name = self.name(zone);
        let utc = self.clocks.utc(name, wall)?;
        self.clocks.wall(None, utc + minutes)
    }
    /// How long it lasts: days for whole days, else minutes.
    fn length(&mut self, i: &Item) -> i64 {
        if i.start.min.is_none() {
            let days = match i.end {
                Some(e) => e.date.number() - i.start.date.number(),
                None => i.lasts.unwrap_or(DAY) / DAY,
            };
            return days.clamp(1, 3660);
        }
        let minutes = match i.end {
            // By the moments, where both are known: an hour across the start of summer time is still one hour.
            Some(e) => match (self.moment(i.start, i.start.zone), self.moment(e, i.start.zone).filter(|_| e.min.is_some())) {
                (Some(a), Some(b)) => b - a,
                _ => self.there(e, i.start.zone) - i.start.wall(),
            },
            None => i.lasts.unwrap_or(0),
        };
        minutes.clamp(0, 3660 * DAY)
    }
}

/// Hundreds of daily events with a number of times, all of them years old, stay well below this.
const MOST_STEPS: i64 = 2_000_000;
/// Every time something of this calendar takes place with a day from `from` to `to`, in the time of this computer.
pub fn happenings(cal: &Calendar, number: usize, from: Date, to: Date, clocks: &mut dyn Clocks, out: &mut Vec<Happening>) {
    let mut local = Local { cal, clocks };
    let (first, last) = (from.number(), to.number());
    let before = out.len();
    // Which times of the repeated ones are told of by themselves.
    let mut replaced: HashMap<&str, Vec<Stamp>> = HashMap::new();
    for i in &cal.items {
        if let Some(r) = i.replaces {
            replaced.entry(i.uid.as_str()).or_default().push(r);
        }
    }
    // A rule with a number of times is walked from its beginning. Of one calendar only so much, for the bar waits for it.
    let mut steps = MOST_STEPS;
    for i in &cal.items {
        if out.len() - before >= MOST_OUT || steps < 0 {
            break;
        }
        if i.cancelled {
            continue;
        }
        // One that happens once, far from the days asked about, is not worth a look at a clock.
        if i.rule.is_none() && i.also.is_empty() && (i.start.date > to.plus(2) || i.end.map_or(i.start.date.plus(i.lasts.unwrap_or(0) / DAY), |e| e.date) < from.plus(-2)) {
            continue;
        }
        let length = local.length(i);
        let whole = i.start.min.is_none();
        let days = if whole { length } else { length / DAY + 1 };
        // A day or two more to each side: a zone may move a time over midnight.
        let (wide_from, wide_to) = (from.plus(-days - 2), to.plus(2));
        let mut starts: Vec<i64> = vec![];
        match (&i.rule, i.replaces) {
            (Some(rule), None) => {
                let mut rule = (**rule).clone();
                let mut end = None;
                if let Some(u) = i.until {
                    // Given as a day it includes all of that day.
                    let wall = if u.min.is_none() { u.wall() + DAY - 1 } else { local.there(u, i.start.zone) };
                    end = Some(wall);
                    rule.until = Some(Date::numbered(wall.div_euclid(DAY)));
                }
                let minute = i64::from(i.start.min.unwrap_or(0));
                let begin = if rule.count.is_some() { i.start.date.number() } else { wide_from.number() };
                let each = match rule.freq {
                    recur::Freq::Daily => 1,
                    recur::Freq::Weekly => 7,
                    recur::Freq::Monthly => 28,
                    recur::Freq::Yearly => 365,
                };
                steps -= ((wide_to.number() - begin) / each).clamp(1, 40_000);
                if steps < 0 {
                    break;
                }
                for d in recur::days(&rule, i.start.date, wide_from, wide_to) {
                    let wall = d.number() * DAY + minute;
                    if end.is_none_or(|e| wall <= e) {
                        starts.push(wall);
                    }
                }
            }
            _ => starts.push(i.start.wall()),
        }
        if (i.rule.is_some() || !i.also.is_empty()) && i.replaces.is_none() {
            let others = replaced.get(i.uid.as_str()).map(Vec::as_slice).unwrap_or_default();
            // Times added and left out are work as well, and are counted before it is done.
            steps -= (i.also.len() + i.except.len() + others.len()) as i64;
            if steps < 0 {
                break;
            }
            for a in &i.also {
                let wall = local.there(*a, i.start.zone);
                starts.push(if a.min.is_none() && !whole { wall + i64::from(i.start.min.unwrap_or(0)) } else { wall });
            }
            // In order, so that each is looked up and not searched for: there can be a thousand of each.
            starts.sort_unstable();
            starts.dedup();
            let (mut days_gone, mut gone_at) = (vec![], vec![]);
            for gone in i.except.iter().chain(others) {
                let wall = local.there(*gone, i.start.zone);
                if gone.min.is_none() {
                    days_gone.push(wall.div_euclid(DAY));
                } else {
                    gone_at.push(wall);
                }
            }
            days_gone.sort_unstable();
            gone_at.sort_unstable();
            starts.retain(|s| days_gone.binary_search(&s.div_euclid(DAY)).is_err() && gone_at.binary_search(s).is_err());
        }
        for wall in starts {
            if out.len() - before >= MOST_OUT {
                break;
            }
            let (date, end_date, time, known) = if whole {
                let d = wall.div_euclid(DAY);
                (d, d + length - 1, None, true)
            } else {
                let (a, known) = local.here(wall, i.start.zone);
                let b = local.later(wall, i.start.zone, length).unwrap_or(a + length);
                // One that ends at midnight is over before the next day.
                let end_day = if b > a && b.rem_euclid(DAY) == 0 { b.div_euclid(DAY) - 1 } else { b.div_euclid(DAY) };
                (a.div_euclid(DAY), end_day, Some((a.rem_euclid(DAY) as u16, b.rem_euclid(DAY) as u16)), known)
            };
            if end_date < first || date > last {
                continue;
            }
            out.push(Happening {
                title: i.title.clone(),
                date: Date::numbered(date),
                last: Date::numbered(end_date),
                time,
                remind: Remind::Usual,
                location: i.location.clone(),
                link: i.link.clone(),
                calendar: number,
                key: 0,
                repeats: i.rule.is_some() || i.replaces.is_some(),
                unsure: !known,
            });
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod tests {
    use super::*;

    /// Zones that are so many minutes ahead of Greenwich all year, and one with a summer: April to September.
    pub struct Fake;
    impl Fake {
        fn ahead(zone: Option<&str>, wall: i64) -> Option<i64> {
            Some(match zone {
                // This computer is one hour ahead.
                None => 60,
                Some("UTC") => 0,
                Some("India") => 330,
                Some("Europe/Berlin" | "W. Europe Standard Time") => {
                    let m = Date::numbered(wall.div_euclid(DAY)).m;
                    if (4..=9).contains(&m) {
                        120
                    } else {
                        60
                    }
                }
                Some(_) => return None,
            })
        }
    }
    impl Clocks for Fake {
        fn utc(&mut self, zone: Option<&str>, wall: i64) -> Option<i64> {
            Some(wall - Fake::ahead(zone, wall)?)
        }
        fn wall(&mut self, zone: Option<&str>, utc: i64) -> Option<i64> {
            Some(utc + Fake::ahead(zone, utc)?)
        }
    }
    fn d(y: i32, m: u8, d: u8) -> Date {
        Date { y, m, d }
    }
    /// As Google sends it: folded lines, commas escaped, a repeated one with a day left out, one moved and one cancelled.
    pub const GOOGLE: &str = "BEGIN:VCALENDAR\r\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\r\nVERSION:2.0\r\nCALSCALE:GREGORIAN\r\nMETHOD:PUBLISH\r\nX-WR-CALNAME:Work\r\nX-WR-TIMEZONE:Europe/Berlin\r\nBEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:+0100\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nDTSTART:19700329T020000\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nDTSTART;TZID=Europe/Berlin:20270104T093000\r\nDTEND;TZID=Europe/Berlin:20270104T094500\r\nRRULE:FREQ=WEEKLY;WKST=MO;UNTIL=20270228T225959Z;BYDAY=MO,TH\r\nEXDATE;TZID=Europe/Berlin:20270107T093000\r\nDTSTAMP:20261227T100000Z\r\nUID:standup@google.com\r\nX-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\nSUMMARY:Stand-up\\, the whole te\r\n am\r\nLOCATION:Room 1\\; second floor\r\nDESCRIPTION:Join with <a href=\"https://example.org/x\">this</a>\\nand bring cof\r\n\tfee.\r\nSTATUS:CONFIRMED\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:This is an event reminder\r\nTRIGGER:-P0DT0H10M0S\r\nSUMMARY:not this\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;TZID=Europe/Berlin:20270112T110000\r\nDTEND;TZID=Europe/Berlin:20270112T111500\r\nUID:standup@google.com\r\nRECURRENCE-ID;TZID=Europe/Berlin:20270111T093000\r\nSUMMARY:Stand-up (moved)\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;TZID=Europe/Berlin:20270114T093000\r\nUID:standup@google.com\r\nRECURRENCE-ID:20270114T083000Z\r\nSTATUS:CANCELLED\r\nSUMMARY:Stand-up\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20270105T140000Z\r\nDTEND:20270105T150000Z\r\nUID:call@google.com\r\nSUMMARY:Call\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20270108\r\nDTEND;VALUE=DATE:20270111\r\nUID:away@google.com\r\nSUMMARY:Away\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    /// As Outlook sends it: zones by the names of Windows, the last working day of the month, a language on the title.
    pub const OUTLOOK: &str = "\u{feff}BEGIN:VCALENDAR\r\nPRODID:Microsoft Exchange Server 2010\r\nVERSION:2.0\r\nX-WR-CALNAME:Calendar\r\nBEGIN:VTIMEZONE\r\nTZID:W. Europe Standard Time\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nRRULE:FREQ=MONTHLY;INTERVAL=1;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1\r\nUID:040000008200E00074C5B7101A82E008\r\nSUMMARY;LANGUAGE=en-us:Report\r\nDTSTART;TZID=\"W. Europe Standard Time\":20270129T160000\r\nDTEND;TZID=\"W. Europe Standard Time\":20270129T170000\r\nCLASS:PUBLIC\r\nX-MICROSOFT-CDO-ALLDAYEVENT:FALSE\r\nLOCATION;LANGUAGE=en-us:Microsoft Teams Meeting\r\nX-MICROSOFT-SKYPETEAMSMEETINGURL:https://teams.microsoft.com/l/meetup-join/19%3a\r\n meeting\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Canceled: Lunch\r\nDTSTART;TZID=Mars/Olympus:20270106T120000\r\nDURATION:PT1H30M\r\nUID:lunch\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    /// As iCloud sends it: whole days with a length, an address as its own line, long parameters with colons in them.
    pub const ICLOUD: &str = "BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//Apple Inc.//iCloud 1.0//EN\nBEGIN:VEVENT\nUID:A1\nDTSTART;VALUE=DATE:20240229\nDURATION:P1D\nRRULE:FREQ=YEARLY;COUNT=5\nSUMMARY:Leap\nEND:VEVENT\nBEGIN:VEVENT\nUID:A2\nDTSTART:20270106T220000\nDTEND:20270107T000000\nSUMMARY:Film \u{1F3AC}\nURL;VALUE=URI:https://example.org/film?id=1\nX-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-ADDRESS=\"1 Road; Town: here\";X-TITLE=\"Cinema, big\":geo:1.0,2.0\nLOCATION:Cinema\\nMain Road\nEND:VEVENT\nEND:VCALENDAR\n";

    fn of(text: &str, from: Date, to: Date) -> Vec<(String, u8, u8, Option<(u16, u16)>)> {
        let cal = parse(text.as_bytes()).unwrap();
        let mut out = vec![];
        happenings(&cal, 1, from, to, &mut Fake, &mut out);
        out.sort_by_key(|h| h.begins());
        out.into_iter().map(|h| (h.title, h.date.m, h.date.d, h.time)).collect()
    }
    fn at(a: (u16, u16), b: (u16, u16)) -> Option<(u16, u16)> {
        Some((a.0 * 60 + a.1, b.0 * 60 + b.1))
    }

    /// A calendar of somebody who means harm: every number a thousand times, or a part named again and again. It is worked out in no time.
    #[test]
    fn a_rule_as_long_as_a_book_costs_nothing() {
        let many = |s: &str, n: usize| vec![s; n].join(",");
        let twice = format!("FREQ=YEARLY;{}", vec!["BYMONTH=1,2,3;BYMONTHDAY=1,2,3"; 900].join(";"));
        assert!(rule(&twice, &mut vec![]).is_none());
        let long = format!("FREQ=YEARLY;BYMONTH={};BYMONTHDAY={};BYDAY={}", many("1", 9000), many("7", 9000), many("MO", 9000));
        let r = rule(&long, &mut vec![]).unwrap().0;
        assert_eq!((r.bymonth, r.bymonthday, r.byday.len()), (vec![1], vec![7], 1));
        let begun = std::time::Instant::now();
        let all = format!("BEGIN:VCALENDAR\n{}END:VCALENDAR\n", format!("BEGIN:VEVENT\nDTSTART:20270101T100000\nRRULE:{long}\nSUMMARY:x\nEND:VEVENT\n").repeat(100));
        let _ = parse(all.as_bytes());
        assert!(begun.elapsed().as_secs() < 20);
    }
    #[test]
    fn times_added_and_left_out_are_merged_and_counted() {
        let event = |lines: &str| format!("BEGIN:VEVENT\n{lines}END:VEVENT\n");
        let cal = |events: String| format!("BEGIN:VCALENDAR\n{events}END:VCALENDAR\n");
        // Added out of order, twice, and where the rule has one already; left out by the day and by the minute.
        let one = event("UID:a\nSUMMARY:a\nDTSTART:20270104T100000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE:20270110T100000,20270108T100000,20270108T100000,20270105T100000,20270109T100000\nEXDATE:20270106T100000\nEXDATE;VALUE=DATE:20270109\n");
        let days: Vec<u8> = of(&cal(one), d(2027, 1, 1), d(2027, 1, 31)).iter().map(|h| h.2).collect();
        assert_eq!(days, [4, 5, 8, 10]);
        // Many that each leave out a great many: nothing comes of them, and yet the work ends before the last event.
        let moved: String = (0..2500).map(|n| event(&format!("UID:u\nSUMMARY:moved\nDTSTART:20200101T100000\nRECURRENCE-ID:2020010{}T100000\n", 1 + n % 9))).collect();
        let many: String = (0..1000).map(|_| event("UID:u\nSUMMARY:x\nDTSTART:20200101T100000\nRDATE:20200102T100000\n")).collect();
        let last = event("UID:z\nSUMMARY:last\nDTSTART:20270104T100000\n");
        assert_eq!(of(&cal(format!("{moved}{last}")), d(2027, 1, 1), d(2027, 1, 31)).len(), 1);
        assert_eq!(of(&cal(format!("{moved}{many}{last}")), d(2027, 1, 1), d(2027, 1, 31)), []);
    }
    #[test]
    fn what_google_sends() {
        let cal = parse(GOOGLE.as_bytes()).unwrap();
        assert_eq!((cal.name.as_deref(), cal.len()), (Some("Work"), 5));
        let got = of(GOOGLE, d(2027, 1, 4), d(2027, 1, 17));
        assert_eq!(
            got,
            [
                ("Stand-up, the whole team".to_string(), 1, 4, at((9, 30), (9, 45))),
                ("Call".into(), 1, 5, at((15, 0), (16, 0))),
                ("Away".into(), 1, 8, None),
                ("Stand-up (moved)".into(), 1, 12, at((11, 0), (11, 15))),
            ],
            "the 7th was left out, the 11th moved, the 14th cancelled"
        );
        let mut out = vec![];
        happenings(&cal, 1, d(2027, 1, 4), d(2027, 1, 10), &mut Fake, &mut out);
        let first = out.iter().find(|h| h.title.starts_with("Stand")).unwrap();
        assert_eq!((first.location.as_str(), first.link.as_deref()), ("Room 1; second floor", Some("https://meet.google.com/abc-defg-hij")));
        let away = out.iter().find(|h| h.title == "Away").unwrap();
        assert_eq!((away.date, away.last), (d(2027, 1, 8), d(2027, 1, 10)));
        // It ends where the rule says, and by the clock of its zone also in summer.
        assert!(of(GOOGLE, d(2027, 3, 1), d(2027, 3, 31)).is_empty());
        assert_eq!(of(GOOGLE, d(2027, 2, 25), d(2027, 2, 25))[0].3, at((9, 30), (9, 45)));
    }
    #[test]
    fn what_outlook_sends() {
        let got = of(OUTLOOK, d(2027, 1, 1), d(2027, 7, 31));
        let days: Vec<(u8, u8)> = got.iter().filter(|g| g.0 == "Report").map(|g| (g.1, g.2)).collect();
        assert_eq!(days, [(1, 29), (2, 26), (3, 31), (4, 30), (5, 31), (6, 30), (7, 30)]);
        // Berlin moves its clocks for summer and the fake computer does not.
        assert_eq!((got[1].3, got.iter().find(|g| g.1 == 4).unwrap().3), (at((16, 0), (17, 0)), at((15, 0), (16, 0))));
        let cal = parse(OUTLOOK.as_bytes()).unwrap();
        let mut out = vec![];
        happenings(&cal, 2, d(2027, 1, 6), d(2027, 1, 29), &mut Fake, &mut out);
        let lunch = out.iter().find(|h| h.title.contains("Lunch")).unwrap();
        assert_eq!((lunch.unsure, lunch.time), (true, at((12, 0), (13, 30))), "as written where the zone is not known");
        let report = out.iter().find(|h| h.title == "Report").unwrap();
        assert_eq!((report.link.as_deref(), report.calendar, report.repeats), (Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting"), 2, true));
    }
    #[test]
    fn what_icloud_sends() {
        let got = of(ICLOUD, d(2027, 1, 1), d(2027, 3, 31));
        assert_eq!(got, [("Film \u{1F3AC}".to_string(), 1, 6, at((22, 0), (0, 0)))], "no 29th of February in 2027");
        assert_eq!(of(ICLOUD, d(2028, 2, 1), d(2028, 3, 31))[0], ("Leap".into(), 2, 29, None));
        let mut out = vec![];
        happenings(&parse(ICLOUD.as_bytes()).unwrap(), 1, d(2027, 1, 7), d(2027, 1, 7), &mut Fake, &mut out);
        assert!(out.is_empty(), "what ends at midnight is not on the next day");
        happenings(&parse(ICLOUD.as_bytes()).unwrap(), 1, d(2027, 1, 6), d(2027, 1, 6), &mut Fake, &mut out);
        assert_eq!((out[0].location.as_str(), out[0].link.as_deref(), out[0].last), ("Cinema Main Road", Some("https://example.org/film?id=1"), d(2027, 1, 6)));
    }
    #[test]
    fn zones_move_times_over_midnight() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;TZID=India:20270110T023000\nRRULE:FREQ=DAILY;COUNT=2\nSUMMARY:early\nEND:VEVENT\nEND:VCALENDAR\n";
        // 02:30 in India is 22:00 the day before at home.
        assert_eq!(of(text, d(2027, 1, 9), d(2027, 1, 9)), [("early".to_string(), 1, 9, at((22, 0), (22, 0)))]);
        assert_eq!(of(text, d(2027, 1, 10), d(2027, 1, 10)), [("early".to_string(), 1, 10, at((22, 0), (22, 0)))]);
        assert!(of(text, d(2027, 1, 11), d(2027, 1, 11)).is_empty());
    }
    #[test]
    fn only_web_addresses_are_links() {
        for bad in ["file:///c:/x.exe", "javascript:alert(1)", "https://", "https://a b", "ms-settings:", "https://user@evil.example/", "https://x\"y", "C:\\a.exe"] {
            assert_eq!(web(bad), None, "{bad}");
        }
        assert_eq!(link_in("see (https://example.org/a_(b)).").as_deref(), Some("https://example.org/a_(b"));
        assert_eq!(link_in("\\nhttps://example.org/y\\n more").as_deref(), Some("https://example.org/y"));
        assert_eq!(link_in("https://maps.example.org/?q=52.5\\,13.4\\;z=3\\nmore").as_deref(), Some("https://maps.example.org/?q=52.5,13.4;z=3"));
    }
    #[test]
    fn nothing_that_is_fed_to_it_stops_it() {
        for bad in ["", "<html>sorry</html>", "BEGIN:VEVENT\nEND:VEVENT", "{}", "\u{0}\u{1}\u{2}"] {
            assert_eq!(parse(bad.as_bytes()), None, "{bad:?}");
        }
        let odd = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270101T250000\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:99999999\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20270101\nDTEND:10000101\nRRULE:FREQ=SECONDLY\nDURATION:P99999999999W\nEXDATE:,,,;;\nRECURRENCE-ID:x\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:00010101T000000Z\nRRULE:FREQ=DAILY;INTERVAL=4294967295;BYSETPOS=1\nSUMMARY;X=\"unclosed:a\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:99991231T235959\nDURATION:P3000D\nRRULE:FREQ=YEARLY\nEND:VEVENT\nEND:VEVENT\nEND:NOTHING\nBEGIN:VEVENT\nDTSTART:20270101";
        let cal = parse(odd.as_bytes()).unwrap();
        let mut out = vec![];
        happenings(&cal, 1, d(1, 1, 1), d(9999, 12, 31), &mut Fake, &mut out);
        assert!(out.len() <= MOST_OUT);
        // Deeply nested, very long lines, very many events.
        let deep = "BEGIN:VCALENDAR\n".to_string() + &"BEGIN:X\n".repeat(100_000);
        assert_eq!(parse(deep.as_bytes()).unwrap().len(), 0);
        let long = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270101\nSUMMARY:{}\n{}END:VEVENT\n", "x".repeat(1 << 20), " y\n".repeat(100_000));
        assert_eq!(parse(long.as_bytes()).unwrap().len(), 1);
        let many = "BEGIN:VCALENDAR\n".to_string() + &"BEGIN:VEVENT\nDTSTART:20270101\nRRULE:FREQ=DAILY\nEND:VEVENT\n".repeat(MOST_ITEMS + 50);
        let cal = parse(many.as_bytes()).unwrap();
        assert_eq!(cal.len(), MOST_ITEMS);
        let mut out = vec![];
        happenings(&cal, 1, d(2027, 1, 1), d(2027, 2, 11), &mut Fake, &mut out);
        assert_eq!(out.len(), MOST_OUT);
        // Cut anywhere, and with bytes changed, also inside letters.
        let samples = [GOOGLE, OUTLOOK, ICLOUD];
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n.max(1) as u64) as usize
        };
        for round in 0..1500 {
            let mut b = samples[round % 3].as_bytes().to_vec();
            for _ in 0..1 + next(8) {
                let at = next(b.len());
                match next(4) {
                    0 => b.truncate(at),
                    1 if !b.is_empty() => b[at] = next(256) as u8,
                    2 => drop(b.splice(at..at, b":;=\"\\\r\n T0Z-9".iter().cycle().skip(next(13)).take(next(9)).copied())),
                    _ => drop(b.drain(at..(at + next(40)).min(b.len()))),
                }
            }
            if let Some(cal) = parse(&b) {
                let mut out = vec![];
                happenings(&cal, 1, d(2027, 1, 1), d(2027, 2, 11), &mut Fake, &mut out);
            }
        }
    }
    #[test]
    fn a_calendar_made_to_be_slow_does_not_hold_up_the_bar() {
        let one = "BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:00010101\r\nRRULE:FREQ=DAILY;COUNT=999999\r\nSUMMARY:x\r\nEND:VEVENT\r\n";
        let cal = parse(format!("BEGIN:VCALENDAR\r\n{}END:VCALENDAR\r\n", one.repeat(5000)).as_bytes()).unwrap();
        let begun = std::time::Instant::now();
        happenings(&cal, 1, Date::numbered(20_000), Date::numbered(20_042), &mut Fake, &mut vec![]);
        assert!(begun.elapsed().as_millis() < 1500, "{:?}", begun.elapsed());
        // Years of daily events with a number are still there.
        let one = "BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20200101\r\nRRULE:FREQ=DAILY;COUNT=5000\r\nSUMMARY:x\r\nEND:VEVENT\r\n";
        let cal = parse(format!("BEGIN:VCALENDAR\r\n{}END:VCALENDAR\r\n", one.repeat(50)).as_bytes()).unwrap();
        let (from, mut out) = (Date { y: 2026, m: 12, d: 1 }, vec![]);
        happenings(&cal, 1, from, from.plus(1), &mut Fake, &mut out);
        assert_eq!(out.len(), 100);
    }
    #[test]
    fn odd_properties_are_read_as_far_as_they_go() {
        let p = property("SUMMARY;FLAG;X=1,\"a:b\",c;Y=:hello").unwrap();
        assert_eq!((p.name.as_str(), p.param("FLAG"), p.param("X"), p.param("Y"), p.value), ("SUMMARY", Some(""), Some("1,\"a:b\",c"), Some(""), "hello"));
        let many = format!("A{}:v", ";K=1".repeat(40));
        assert_eq!(property(&many).map(|p| (p.params.len(), p.value)), Some((16, "v")));
        for none in ["", "no colon", "A;b", "A;b=\"open:v", "A;x=1"] {
            assert!(property(none).is_none(), "{none:?}");
        }
        assert_eq!((text("a\\,b\\;c\\\\d\\ne\\", 99), text("abcdef", 3), text("a\u{202e}b\tc", 99)), ("a,b;c\\d e".into(), "abc".into(), "a b c".into()));
    }
    #[test]
    fn how_long_something_lasts() {
        for (v, minutes) in [("P1D", DAY), ("+PT1H30M", 90), ("P2W", 14 * DAY), ("P1DT2H", DAY + 120), ("PT30S", 0), ("P", 0), ("P99999D", 3660 * DAY), ("PT99999999999H", -1)] {
            assert_eq!(duration(v), (minutes >= 0).then_some(minutes), "{v}");
        }
        for bad in ["", "1D", "-P1D", "P1H", "PT1D", "P1", "PD", "P1X", "P1\u{e9}"] {
            assert_eq!(duration(bad), None, "{bad}");
        }
    }
    #[test]
    fn a_rule_that_says_more_than_is_known_is_still_read_and_a_wrong_one_is_not() {
        let r = rule("freq=weekly;BYSECOND=1;BYMINUTE=2;BYHOUR=3;X-NEW=4;WKST=SU;INTERVAL=2;", &mut vec![]).unwrap().0;
        assert_eq!((r.freq, r.interval, r.wkst), (Freq::Weekly, 2, 6));
        for bad in [
            "BYDAY=MO",
            "FREQ=HOURLY",
            "FREQ=DAILY;BYYEARDAY=1",
            "FREQ=DAILY;BYWEEKNO=1",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;COUNT=x",
            "FREQ=DAILY;UNTIL=soon",
            "FREQ=DAILY;BYDAY=XX",
            "FREQ=DAILY;BYDAY=54MO",
            "FREQ=DAILY;BYDAY=M",
            "FREQ=DAILY;BYMONTHDAY=0",
            "FREQ=DAILY;BYMONTHDAY=32",
            "FREQ=DAILY;BYMONTH=13",
            "FREQ=DAILY;BYSETPOS=0",
            "FREQ=DAILY;WKST=XX",
            "FREQ=DAILY;INTERVAL",
        ] {
            assert!(rule(bad, &mut vec![]).is_none(), "{bad}");
        }
    }
    /// Clocks that leap from 2:00 to 3:00 on 14 March 2027, at 7:00 in Greenwich, as those of New York do: the zone "Leaps",
    /// and this computer too where `here` says so.
    struct Summer {
        here: bool,
    }
    impl Summer {
        fn leaps(&self, zone: Option<&str>) -> bool {
            zone == Some("Leaps") || zone.is_none() && self.here
        }
    }
    impl Clocks for Summer {
        fn utc(&mut self, zone: Option<&str>, wall: i64) -> Option<i64> {
            let summer = wall >= d(2027, 3, 14).number() * DAY + 3 * 60;
            Some(if self.leaps(zone) { wall + if summer { 240 } else { 300 } } else { wall })
        }
        fn wall(&mut self, zone: Option<&str>, utc: i64) -> Option<i64> {
            let summer = utc >= d(2027, 3, 14).number() * DAY + 7 * 60;
            Some(if self.leaps(zone) { utc - if summer { 240 } else { 300 } } else { utc })
        }
    }
    #[test]
    fn an_hour_across_the_start_of_summer_time_is_one_hour() {
        let times = |event: &str, here: bool| {
            let text = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\n{event}\nSUMMARY:x\nEND:VEVENT\nEND:VCALENDAR\n");
            let mut out = vec![];
            happenings(&parse(text.as_bytes()).unwrap(), 1, d(2027, 3, 1), d(2027, 3, 31), &mut Summer { here }, &mut out);
            out.iter().map(|h| h.time.unwrap()).collect::<Vec<_>>()
        };
        // Written in Greenwich, seen where the clocks leap: from 1:30 to 3:30.
        assert_eq!(times("DTSTART:20270314T063000Z\nDTEND:20270314T073000Z", true), [(90, 210)]);
        // Written where they leap, seen in Greenwich: from 6:30 to 7:30.
        assert_eq!(times("DTSTART;TZID=Leaps:20270314T013000\nDTEND;TZID=Leaps:20270314T033000", false), [(390, 450)]);
    }
    #[test]
    fn every_second_day_of_another_calendar() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270104T100000\nRRULE:FREQ=DAILY;INTERVAL=2\nSUMMARY:x\nEND:VEVENT\nEND:VCALENDAR\n";
        let days: Vec<u8> = of(text, d(2027, 1, 1), d(2027, 1, 10)).iter().map(|h| h.2).collect();
        assert_eq!(days, [4, 6, 8, 10]);
    }
    #[test]
    fn so_many_zones_and_no_more() {
        let mut zones = vec![];
        for n in 0..300 {
            let s = stamp("20270101T100000", Some(&format!("zone{n}")), &mut zones).unwrap();
            assert_eq!(s.zone, if n < 200 { Zone::Named(n) } else { Zone::Floating });
        }
        assert_eq!((zones.len(), stamp("20270101T100000", Some("zone7"), &mut zones).unwrap().zone), (200, Zone::Named(7)));
        for bad in ["2027010", "20270101T1", "20270101T10", "20270132", "2027010aT100000", "\u{e9}\u{e9}\u{e9}\u{e9}", "20270101T\u{e9}\u{e9}"] {
            assert!(stamp(bad, None, &mut zones).is_none(), "{bad}");
        }
    }
}
