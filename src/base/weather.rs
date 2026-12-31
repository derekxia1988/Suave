//! What the weather service is asked and what it answers. The question is two numbers to a tenth of a degree and the words for what is
//! wanted; nothing else.

/// Who is asked, by https only.
pub const HOST: &str = "api.open-meteo.com";

/// What the sky does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunder,
}
/// Just now. In degrees Celsius, percent and km/h.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub warmth: f32,
    pub feels: f32,
    pub damp: f32,
    pub wind: f32,
    /// As the weather services of the world number it.
    pub code: u8,
    pub day: bool,
}
/// One hour, by its beginning in seconds since 1970 as the clocks there count them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hour {
    pub at: i64,
    pub warmth: f32,
    pub code: u8,
    /// How likely it is that something falls, 0 to 1.
    pub wet: f32,
    pub day: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Day {
    pub at: i64,
    pub code: u8,
    pub low: f32,
    pub high: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Forecast {
    pub now: Now,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    /// How far the clocks there are from Greenwich, in seconds.
    pub ahead: i64,
}

/// The address with the question.
pub fn question(north: f32, east: f32) -> String {
    format!(
        "https://{HOST}/v1/forecast?latitude={north:.1}&longitude={east:.1}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min\
         &timeformat=unixtime&timezone=auto&forecast_days=6&forecast_hours=30"
    )
}

/// What stands between the braces after this name. There are no braces within: every part of the answer is flat.
fn part<'a>(json: &'a str, name: &str) -> Option<&'a str> {
    let after = json.split_once(&format!("\"{name}\":"))?.1.trim_start().strip_prefix('{')?;
    Some(&after[..after.find('}')?])
}
/// What is said of this name: up to the next comma, or a whole list.
fn said<'a>(part: &'a str, name: &str) -> Option<&'a str> {
    let after = part.split_once(&format!("\"{name}\":"))?.1.trim_start();
    match after.strip_prefix('[') {
        Some(list) => Some(&list[..list.find(']')?]),
        None => Some(after[..after.find([',', '}']).unwrap_or(after.len())].trim()),
    }
}
fn number(part: &str, name: &str) -> Option<f64> {
    said(part, name)?.parse::<f64>().ok().filter(|v| v.is_finite())
}
/// A list of numbers. What is not known in it is nothing, and keeps its place.
fn numbers(part: &str, name: &str) -> Vec<Option<f64>> {
    let list = said(part, name).unwrap_or_default();
    if list.trim().is_empty() {
        return vec![];
    }
    list.split(',').take(400).map(|v| v.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect()
}
/// Nothing warmer or colder has ever been, and nothing blows faster.
fn sane(v: f64) -> Option<f32> {
    (-100.0..=70.0).contains(&v).then_some(v as f32)
}
fn sorted<T>(mut all: Vec<T>, by: impl Fn(&T) -> i64) -> Vec<T> {
    all.sort_by_key(by);
    all
}
fn kind(v: Option<f64>) -> u8 {
    // What is not known is shown as clouds.
    v.filter(|c| (0.0..=99.0).contains(c)).map_or(3, |c| c as u8)
}
/// The answer. None if it does not say how warm it is.
pub fn read(json: &str) -> Option<Forecast> {
    let ahead = number(json, "utc_offset_seconds").filter(|v| v.abs() <= 86_400.0).unwrap_or(0.0) as i64;
    let p = part(json, "current")?;
    let warmth = sane(number(p, "temperature_2m")?)?;
    let within = |name: &str, most: f64| number(p, name).map_or(0.0, |v| v.clamp(0.0, most) as f32);
    let now = Now {
        warmth,
        feels: number(p, "apparent_temperature").and_then(sane).unwrap_or(warmth),
        damp: within("relative_humidity_2m", 100.0),
        wind: within("wind_speed_10m", 500.0),
        code: kind(number(p, "weather_code")),
        day: number(p, "is_day") != Some(0.0),
    };
    let time = |v: Option<f64>| v.filter(|t| (0.0..1e11).contains(t)).map(|t| t as i64 + ahead);
    let get = |of: &[Option<f64>], k: usize| of.get(k).copied().flatten();
    let hours = part(json, "hourly").map_or(vec![], |p| {
        let [at, warm, code, wet, day] = ["time", "temperature_2m", "weather_code", "precipitation_probability", "is_day"].map(|n| numbers(p, n));
        let one = |k| {
            let wet = get(&wet, k).unwrap_or(0.0).clamp(0.0, 100.0) as f32 / 100.0;
            Some(Hour { at: time(get(&at, k))?, warmth: sane(get(&warm, k)?)?, code: kind(get(&code, k)), wet, day: get(&day, k) != Some(0.0) })
        };
        sorted((0..at.len()).filter_map(one).collect(), |h: &Hour| h.at)
    });
    let days = part(json, "daily").map_or(vec![], |p| {
        let [at, code, high, low] = ["time", "weather_code", "temperature_2m_max", "temperature_2m_min"].map(|n| numbers(p, n));
        let one = |k| {
            let (a, b) = (sane(get(&low, k)?)?, sane(get(&high, k)?)?);
            Some(Day { at: time(get(&at, k))?, code: kind(get(&code, k)), low: a.min(b), high: a.max(b) })
        };
        sorted((0..at.len()).filter_map(one).collect(), |d: &Day| d.at)
    });
    Some(Forecast { now, hours, days, ahead })
}
impl Forecast {
    /// The hours that are not over yet, this one first. `now`: seconds since 1970 in Greenwich.
    pub fn coming(&self, now: i64) -> impl Iterator<Item = &Hour> {
        let there = now + self.ahead;
        self.hours.iter().filter(move |h| h.at + 3600 > there)
    }
    /// The same of the days.
    pub fn ahead_of(&self, now: i64) -> impl Iterator<Item = &Day> {
        let there = now + self.ahead;
        self.days.iter().filter(move |d| d.at + 86_400 > there)
    }
}

/// The kind of sky of a number, and the words for it.
pub fn sky(code: u8) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, "Clear"),
        1 => (Sky::Clear, "Mostly clear"),
        2 => (Sky::Partly, "Partly cloudy"),
        45 | 48 => (Sky::Fog, "Fog"),
        51..=57 => (Sky::Drizzle, "Drizzle"),
        61 => (Sky::Rain, "Light rain"),
        62..=65 => (Sky::Rain, "Rain"),
        66 | 67 => (Sky::Rain, "Freezing rain"),
        71..=77 => (Sky::Snow, "Snow"),
        80..=82 => (Sky::Rain, "Showers"),
        85 | 86 => (Sky::Snow, "Snow showers"),
        95..=99 => (Sky::Thunder, "Thunderstorm"),
        _ => (Sky::Cloudy, "Cloudy"),
    }
}
/// As it is written, in the degrees Windows counts in.
pub fn degrees(celsius: f32, fahrenheit: bool) -> String {
    let v = if fahrenheit { celsius * 1.8 + 32.0 } else { celsius };
    // A rounded nothing has no sign.
    format!("{}\u{b0}", v.round() as i32)
}
/// "19 km/h", or miles where degrees are Fahrenheit.
pub fn wind(kmh: f32, miles: bool) -> String {
    if miles {
        format!("{} mph", (kmh / 1.609_344).round() as i32)
    } else {
        format!("{} km/h", kmh.round() as i32)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod tests {
    use super::*;
    /// As the service answers, but shorter and made up.
    pub const ANSWER: &str = r#"{"latitude":52.5,"longitude":13.4,"generationtime_ms":0.55,"utc_offset_seconds":3600,"timezone":"Europe/Berlin","elevation":43.0,"current_units":{"time":"unixtime","temperature_2m":"C","weather_code":"wmo code"},"current":{"time":1798557300,"interval":900,"temperature_2m":-3.4,"apparent_temperature":-8.2,"relative_humidity_2m":67,"weather_code":61,"wind_speed_10m":18.9,"is_day":0},"hourly_units":{"time":"unixtime","temperature_2m":"C"},"hourly":{"time":[1798556400,1798560000,1798563600],"temperature_2m":[7.8,null,7.3],"weather_code":[3,3,61],"precipitation_probability":[5,0,83],"is_day":[0,0,1]},"daily_units":{"time":"unixtime"},"daily":{"time":[1798498800,1798585200],"weather_code":[61,null],"temperature_2m_max":[8.0,9.3],"temperature_2m_min":[6.2,-0.1]}}"#;
    #[test]
    fn the_answer_is_read() {
        let f = read(ANSWER).unwrap();
        assert_eq!(f.now, Now { warmth: -3.4, feels: -8.2, damp: 67.0, wind: 18.9, code: 61, day: false });
        assert_eq!(f.ahead, 3600);
        // An hour nobody knows the warmth of is left out, and the others keep theirs.
        assert_eq!(f.hours.len(), 2);
        assert_eq!(f.hours[1], Hour { at: 1_798_567_200, warmth: 7.3, code: 61, wet: 0.83, day: true });
        assert_eq!(f.days, [Day { at: 1_798_502_400, code: 61, low: 6.2, high: 8.0 }, Day { at: 1_798_588_800, code: 3, low: -0.1, high: 9.3 }]);
    }
    #[test]
    fn what_is_over_is_not_shown() {
        let f = read(ANSWER).unwrap();
        assert_eq!(f.coming(1_798_557_300).count(), 2);
        assert_eq!(f.coming(1_798_560_100).count(), 1);
        assert_eq!((f.coming(1_798_900_000).count(), f.ahead_of(1_798_900_000).count()), (0, 0));
        assert_eq!(f.ahead_of(1_798_586_000).count(), 1);
    }
    #[test]
    fn less_than_all_is_enough_and_nonsense_is_nothing() {
        let f = read(r#"{"current":{"temperature_2m": 21, "weather_code": 0}}"#).unwrap();
        assert_eq!((f.now.warmth, f.now.feels, f.now.day, f.hours.len(), f.days.len()), (21.0, 21.0, true, 0, 0));
        for bad in [
            "",
            "{}",
            "null",
            r#"{"current_units":{"temperature_2m":1}}"#,
            r#"{"current":{"temperature_2m":"warm"}}"#,
            r#"{"current":{"temperature_2m":900}}"#,
            r#"{"current":{"temperature_2m":1"#,
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
        // Cut off anywhere, and with any byte changed, nothing falls over.
        for n in 0..ANSWER.len() {
            let _ = read(&ANSWER[..n]);
        }
        let mut seed = 5u32;
        for _ in 0..20_000 {
            let mut b = ANSWER.as_bytes().to_vec();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (seed >> 7) as usize % b.len();
                b[at] = b"0123456789-.,:[]{}\"en"[(seed >> 25) as usize % 21];
            }
            if let Some(f) = read(&String::from_utf8_lossy(&b)) {
                assert!(f.hours.iter().all(|h| (-100.0..=70.0).contains(&h.warmth) && (0.0..=1.0).contains(&h.wet)));
            }
        }
    }
    #[test]
    fn what_comes_in_disorder_is_put_in_order() {
        let f = read(r#"{"current":{"temperature_2m":1},"hourly":{"time":[7200,0,3600],"temperature_2m":[3,1,2]},"daily":{"time":[86400,0],"temperature_2m_max":[1,5],"temperature_2m_min":[4,2]}}"#).unwrap();
        assert_eq!(f.hours.iter().map(|h| h.warmth).collect::<Vec<_>>(), [1.0, 2.0, 3.0]);
        assert_eq!(f.days.iter().map(|d| (d.low, d.high)).collect::<Vec<_>>(), [(2.0, 5.0), (1.0, 4.0)]);
    }
    #[test]
    fn only_the_place_is_asked_about_to_a_tenth() {
        let q = question(-33.87, 151.21);
        assert!(q.starts_with("https://api.open-meteo.com/v1/forecast?latitude=-33.9&longitude=151.2&current="), "{q}");
        assert!(!q.contains(' ') && q.len() < 600, "{q}");
    }
    #[test]
    fn the_words_and_degrees() {
        assert_eq!([sky(0).1, sky(3).1, sky(63).1, sky(73).1, sky(95).1, sky(200).1], ["Clear", "Cloudy", "Rain", "Snow", "Thunderstorm", "Cloudy"]);
        assert_eq!([degrees(-0.3, false), degrees(21.6, false), degrees(21.6, true)], ["0\u{b0}", "22\u{b0}", "71\u{b0}"]);
        assert_eq!([wind(18.9, false), wind(18.9, true)], ["19 km/h", "12 mph"]);
    }
    #[test]
    fn a_spoilt_answer_about_the_weather_gives_nothing_wild() {
        use crate::base::chaos::Dice;
        let mut d = Dice::new(10);
        let mut read_some = 0;
        for _ in 0..6000 {
            let text = String::from_utf8_lossy(&d.spoilt(ANSWER.as_bytes())).into_owned();
            let Some(f) = read(&text) else { continue };
            read_some += 1;
            let sane = |v: f32| v.is_finite() && v.abs() <= 100.0;
            assert!(sane(f.now.warmth) && sane(f.now.feels) && (0.0..=100.0).contains(&f.now.damp) && (0.0..=500.0).contains(&f.now.wind) && f.now.code <= 99, "{text}");
            assert!(f.ahead.abs() <= 86_400);
            assert!(f.hours.iter().all(|h| sane(h.warmth) && (0.0..=1.0).contains(&h.wet)) && f.hours.windows(2).all(|w| w[0].at <= w[1].at), "{text}");
            assert!(f.days.iter().all(|d| sane(d.low) && sane(d.high) && d.low <= d.high) && f.days.windows(2).all(|w| w[0].at <= w[1].at), "{text}");
            // And what is drawn from it can be asked for.
            let now = f.hours.first().map_or(0, |h| h.at);
            assert!(f.coming(now).count() <= f.hours.len() && f.ahead_of(now).count() <= f.days.len());
        }
        assert!(read_some > 500, "most of them were still read: {read_some}");
    }
}
