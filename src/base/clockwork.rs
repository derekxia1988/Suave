//! A timer and a stopwatch, how their time is written, and what somebody means who types "timer 10". The moment it is now is
//! always given, so that all of it can be tried without waiting.
use std::time::{Duration, Instant};

/// The longest that can be set: 99 hours and a bit.
pub const LONGEST: u32 = 99 * 3600 + 59 * 60 + 59;

/// Counts down to nothing. While it rests, `since` is empty and `left` says what is still to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    pub total: Duration,
    left: Duration,
    since: Option<Instant>,
}
impl Timer {
    pub fn start(secs: u32, now: Instant) -> Timer {
        let total = Duration::from_secs(secs.clamp(1, LONGEST).into());
        Timer { total, left: total, since: Some(now) }
    }
    pub fn running(&self) -> bool {
        self.since.is_some()
    }
    pub fn left(&self, now: Instant) -> Duration {
        self.since.map_or(self.left, |t| self.left.saturating_sub(now.saturating_duration_since(t)))
    }
    pub fn done(&self, now: Instant) -> bool {
        self.left(now).is_zero()
    }
    pub fn pause(&mut self, now: Instant) {
        (self.left, self.since) = (self.left(now), None);
    }
    pub fn resume(&mut self, now: Instant) {
        if self.since.is_none() && !self.left.is_zero() {
            self.since = Some(now);
        }
    }
    /// So much longer. One that has run out goes on again.
    pub fn add(&mut self, secs: u32, now: Instant) {
        let ran_out = self.done(now);
        let most = Duration::from_secs(LONGEST.into());
        let left = (self.left(now) + Duration::from_secs(secs.into())).min(most);
        self.total = if ran_out { left } else { (self.total + Duration::from_secs(secs.into())).min(most) };
        self.left = left;
        if ran_out || self.since.is_some() {
            self.since = Some(now);
        }
    }
    /// When it will have run out, if it runs.
    pub fn end(&self) -> Option<Instant> {
        self.since.map(|t| t + self.left)
    }
    /// How much is still to go, from 1 to 0.
    pub fn part(&self, now: Instant) -> f32 {
        (self.left(now).as_secs_f32() / self.total.as_secs_f32().max(1.0)).clamp(0.0, 1.0)
    }
    /// What it shows: whole seconds, counted up, so that 10:00 stands until a whole second has gone.
    pub fn shown(&self, now: Instant) -> u32 {
        let l = self.left(now);
        l.as_secs() as u32 + u32::from(l.subsec_nanos() > 0)
    }
    /// How long until it shows something else.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        let l = self.since.map(|_| self.left(now)).filter(|l| !l.is_zero())?;
        let part = Duration::from_nanos(l.subsec_nanos().into());
        Some(if part.is_zero() { Duration::from_secs(1) } else { part })
    }
}

/// Counts up, and remembers the laps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stopwatch {
    before: Duration,
    since: Option<Instant>,
    /// When each lap ended, counted from the start.
    pub laps: Vec<Duration>,
}
/// More laps than this and the oldest go.
pub const MOST_LAPS: usize = 99;
impl Stopwatch {
    pub fn running(&self) -> bool {
        self.since.is_some()
    }
    pub fn passed(&self, now: Instant) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |t| now.saturating_duration_since(t))
    }
    /// Has it been started since it was last set back?
    pub fn used(&self) -> bool {
        self.since.is_some() || !self.before.is_zero()
    }
    pub fn toggle(&mut self, now: Instant) {
        match self.since {
            Some(_) => (self.before, self.since) = (self.passed(now), None),
            None => self.since = Some(now),
        }
    }
    pub fn lap(&mut self, now: Instant) {
        if self.running() {
            if self.laps.len() >= MOST_LAPS {
                self.laps.remove(0);
            }
            self.laps.push(self.passed(now));
        }
    }
    pub fn reset(&mut self) {
        *self = Stopwatch::default();
    }
    /// How long the last lap took, and its number.
    pub fn last_lap(&self) -> Option<(usize, Duration)> {
        let n = self.laps.len();
        let end = *self.laps.last()?;
        let from = if n > 1 { self.laps[n - 2] } else { Duration::ZERO };
        Some((n, end.saturating_sub(from)))
    }
    /// How long until it shows something else, when it shows parts of so many milliseconds.
    pub fn next(&self, now: Instant, step: u32) -> Option<Duration> {
        self.since?;
        let step = Duration::from_millis(step.max(1).into()).as_nanos();
        let into = self.passed(now).as_nanos() % step;
        Some(Duration::from_nanos((step - into) as u64))
    }
}

/// "0:05", "9:59", "1:02:03"
pub fn written(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
/// The same with tenths, for the stopwatch: "0:42.7".
pub fn tenths(t: Duration) -> String {
    format!("{}.{}", written(t.as_secs()), t.subsec_millis() / 100)
}
/// "10 minutes", "1 hour 30 minutes", "45 seconds"
pub fn spoken(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let one = |n: u32, word: &str| (n > 0).then(|| format!("{n} {word}{}", if n == 1 { "" } else { "s" }));
    [one(h, "hour"), one(m, "minute"), one(s, "second")].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Timer(u32),
    Stopwatch,
}
/// What was typed in the search, if it asks for one of them: "timer 10", "timer 1:30", "10 min", "1h 30m", "stopwatch". Without the
/// word "timer" a unit is needed that cannot be mistaken for anything else, so that sums and names are left alone.
pub fn asked(typed: &str) -> Option<Asked> {
    let t = typed.trim().to_lowercase();
    if t == "stopwatch" || t == "stop watch" {
        return Some(Asked::Stopwatch);
    }
    let (rest, named) = if let Some(r) = t.strip_prefix("timer ") {
        (r, true)
    } else if let Some(r) = t.strip_suffix(" timer") {
        (r, true)
    } else {
        (t.as_str(), false)
    };
    let secs = span(rest.trim(), named)?;
    (1..=LONGEST).contains(&secs).then_some(Asked::Timer(secs))
}
/// A length of time. `named`: it is known to be one, so "10" means minutes and "m" and "s" are enough.
fn span(s: &str, named: bool) -> Option<u32> {
    if named && s.contains(':') {
        let parts: Vec<u32> = s.split(':').map(|p| p.parse().ok().filter(|_| !p.is_empty() && p.len() <= 3)).collect::<Option<_>>()?;
        return match parts[..] {
            [m, s] if s < 60 => m.checked_mul(60)?.checked_add(s),
            [h, m, s] if m < 60 && s < 60 => h.checked_mul(3600)?.checked_add(m * 60 + s),
            _ => None,
        };
    }
    // Numbers with their units, one after the other: "1h 30min".
    let mut rest = s;
    let (mut all, mut last, mut parts) = (0u32, u32::MAX, 0);
    let mut plain = false;
    while !rest.is_empty() {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let n: u32 = rest.get(..digits).filter(|d| !d.is_empty() && d.len() <= 6)?.parse().ok()?;
        rest = rest[digits..].trim_start();
        let letters = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
        let (unit, short) = match &rest[..letters] {
            "h" | "hr" | "hrs" | "hour" | "hours" => (3600, false),
            "min" | "mins" | "minute" | "minutes" => (60, false),
            "sec" | "secs" | "second" | "seconds" => (1, false),
            "m" => (60, true),
            "s" => (1, true),
            // A last number without a unit is the next smaller one: "1h30", and after "timer" a single one is minutes.
            "" if rest.is_empty() && parts > 0 && last > 1 => (last / 60, false),
            "" if rest.is_empty() && parts == 0 && named => (60, false),
            _ => return None,
        };
        // Each unit once, the larger first.
        if unit >= last {
            return None;
        }
        plain |= !short;
        all = all.checked_add(n.checked_mul(unit)?)?;
        (last, parts) = (unit, parts + 1);
        rest = rest[letters..].trim_start();
    }
    // "10 m" may be ten metres.
    (parts > 0 && (named || plain)).then_some(all)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }
    #[test]
    fn a_timer_counts_down_rests_and_goes_on() {
        let t0 = Instant::now();
        let mut t = Timer::start(600, t0);
        assert_eq!((t.shown(t0), t.shown(t0 + Duration::from_millis(1)), t.shown(t0 + s(1))), (600, 600, 599));
        assert_eq!(t.next(t0 + Duration::from_millis(300)), Some(Duration::from_millis(700)));
        assert_eq!(t.next(t0), Some(s(1)));
        assert_eq!(t.end(), Some(t0 + s(600)));
        t.pause(t0 + s(100));
        assert_eq!((t.left(t0 + s(5000)), t.running(), t.next(t0 + s(100)), t.end()), (s(500), false, None, None));
        t.resume(t0 + s(200));
        assert_eq!(t.left(t0 + s(300)), s(400));
        assert!(!t.done(t0 + s(699)) && t.done(t0 + s(700)) && t.done(t0 + s(9999)));
        assert_eq!((t.shown(t0 + s(700)), t.next(t0 + s(700)), t.part(t0 + s(700))), (0, None, 0.0));
        // More time for one that has run out starts it again with just that.
        t.add(60, t0 + s(800));
        assert_eq!((t.left(t0 + s(800)), t.total, t.running()), (s(60), s(60), true));
        assert_eq!(t.part(t0 + s(830)), 0.5);
        t.pause(t0 + s(830));
        t.add(60, t0 + s(900));
        assert_eq!((t.left(t0 + s(900)), t.total, t.running()), (s(90), s(120), false));
        assert_eq!(Timer::start(0, t0).total, s(1));
        assert_eq!(Timer::start(u32::MAX, t0).total, s(LONGEST.into()));
    }
    #[test]
    fn a_stopwatch_counts_up_and_keeps_its_laps() {
        let t0 = Instant::now();
        let mut w = Stopwatch::default();
        assert!(!w.used() && w.next(t0, 100).is_none());
        w.lap(t0);
        assert_eq!(w.last_lap(), None, "no laps while it stands");
        w.toggle(t0);
        assert_eq!(w.next(t0 + Duration::from_millis(1234), 100), Some(Duration::from_millis(66)));
        w.lap(t0 + s(5));
        w.lap(t0 + s(12));
        assert_eq!(w.last_lap(), Some((2, s(7))));
        w.toggle(t0 + s(20));
        assert_eq!((w.passed(t0 + s(500)), w.running(), w.used()), (s(20), false, true));
        w.toggle(t0 + s(30));
        assert_eq!(w.passed(t0 + s(31)), s(21));
        for n in 0..200 {
            w.lap(t0 + s(40 + n));
        }
        assert_eq!(w.laps.len(), MOST_LAPS);
        w.reset();
        assert_eq!(w, Stopwatch::default());
    }
    #[test]
    fn time_is_written_as_people_read_it() {
        assert_eq!((written(0), written(65), written(600), written(3723)), ("0:00".into(), "1:05".into(), "10:00".into(), "1:02:03".into()));
        assert_eq!(tenths(Duration::from_millis(62_749)), "1:02.7");
        assert_eq!((spoken(600), spoken(5400), spoken(61), spoken(1)), ("10 minutes".into(), "1 hour 30 minutes".into(), "1 minute 1 second".into(), "1 second".into()));
    }
    #[test]
    fn what_asks_for_a_timer() {
        let timer = |q| match asked(q) {
            Some(Asked::Timer(s)) => Some(s),
            _ => None,
        };
        for (q, secs) in [
            ("timer 10", 600),
            ("Timer 10 ", 600),
            ("10 min", 600),
            ("10min", 600),
            ("5 minutes", 300),
            ("90 sec", 90),
            ("1 h", 3600),
            ("2 hours", 7200),
            ("1h 30m", 5400),
            ("1h30", 5400),
            ("2min30", 150),
            ("timer 1:30", 90),
            ("timer 1:00:00", 3600),
            ("timer 90s", 90),
            ("timer 5m", 300),
            ("25 min timer", 1500),
            ("timer 25", 1500),
        ] {
            assert_eq!(timer(q), Some(secs), "{q}");
        }
        for q in [
            "10",
            "10 m",
            "5s",
            "timer",
            "timer 0",
            "timer x",
            "timer 10 apples",
            "min",
            "ten min",
            "30m 1h",
            "1h 1h",
            "1:30",
            "timer 1:75",
            "timer 999999",
            "1,5 min",
            "3+4",
            "timer 4294967295h",
            "",
        ] {
            assert_eq!(asked(q), None, "{q}");
        }
        assert_eq!(asked("Stopwatch"), Some(Asked::Stopwatch));
    }
}
