//! One unit into another, as it is typed into the search: "km in mi", "70 f in c", "3 gb in mb". It takes "in", "to" or "as"
//! and two units of one kind, with a number or a sum before the first, or none for one of it. Data is counted as the makers
//! of disks do (1 GB is 1000 MB; 1 GiB is 1024 MiB), and gallons, cups and the like are those of the United States. A
//! number that can be read two ways, or a unit that means two things ("ton"), gets no answer.
use super::sum;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Length,
    Weight,
    Speed,
    Area,
    Volume,
    Heat,
    Data,
    Time,
}
struct Unit {
    kind: Kind,
    /// Every way it is written, in small letters, parted by "|".
    names: &'static str,
    /// As it stands behind a number; "|" parts the word for one of it from that for more.
    shown: &'static str,
    /// How many of the first of its kind it is: metres, kilograms, litres and so on. Unused for temperatures.
    size: f64,
}
const fn unit(kind: Kind, names: &'static str, shown: &'static str, size: f64) -> Unit {
    Unit { kind, names, shown, size }
}

static UNITS: &[Unit] = &[
    unit(Kind::Length, "um|µm|micron|microns|micrometer|micrometers|micrometre|micrometres", "µm", 1e-6),
    unit(Kind::Length, "mm|millimeter|millimeters|millimetre|millimetres", "mm", 0.001),
    unit(Kind::Length, "cm|centimeter|centimeters|centimetre|centimetres", "cm", 0.01),
    unit(Kind::Length, "m|meter|meters|metre|metres", "m", 1.0),
    unit(Kind::Length, "km|kms|kilometer|kilometers|kilometre|kilometres", "km", 1000.0),
    unit(Kind::Length, "in|inch|inches", "in", 0.0254),
    unit(Kind::Length, "ft|foot|feet", "ft", 0.3048),
    unit(Kind::Length, "yd|yds|yard|yards", "yd", 0.9144),
    unit(Kind::Length, "mi|mile|miles", "mi", 1609.344),
    unit(Kind::Length, "nmi|nautical mile|nautical miles", "nmi", 1852.0),
    unit(Kind::Weight, "mg|milligram|milligrams", "mg", 1e-6),
    unit(Kind::Weight, "g|gram|grams|gramme|grammes", "g", 0.001),
    unit(Kind::Weight, "kg|kgs|kilo|kilos|kilogram|kilograms", "kg", 1.0),
    unit(Kind::Weight, "t|tonne|tonnes|metric ton|metric tons", "t", 1000.0),
    unit(Kind::Weight, "lb|lbs|pound|pounds", "lb", 0.453_592_37),
    unit(Kind::Weight, "oz|ounce|ounces", "oz", 0.028_349_523_125),
    unit(Kind::Weight, "st|stone|stones", "st", 6.350_293_18),
    unit(Kind::Speed, "m/s|mps|meters per second|metres per second", "m/s", 1.0),
    unit(Kind::Speed, "km/h|kmh|kph|kmph|km per hour|kilometers per hour|kilometres per hour", "km/h", 1.0 / 3.6),
    unit(Kind::Speed, "mph|mi/h|miles per hour", "mph", 0.447_04),
    unit(Kind::Speed, "kn|kt|kts|knot|knots", "kn", 1852.0 / 3600.0),
    unit(Kind::Speed, "ft/s|fps|feet per second", "ft/s", 0.3048),
    unit(Kind::Area, "mm2|sq mm|square millimeters|square millimetres", "mm²", 1e-6),
    unit(Kind::Area, "cm2|sq cm|square centimeter|square centimeters|square centimetre|square centimetres", "cm²", 1e-4),
    unit(Kind::Area, "m2|sqm|sq m|square meter|square meters|square metre|square metres", "m²", 1.0),
    unit(Kind::Area, "km2|sqkm|sq km|square kilometer|square kilometers|square kilometre|square kilometres", "km²", 1e6),
    unit(Kind::Area, "in2|sqin|sq in|square inch|square inches", "in²", 0.000_645_16),
    unit(Kind::Area, "ft2|sqft|sq ft|square foot|square feet", "ft²", 0.092_903_04),
    unit(Kind::Area, "yd2|sqyd|sq yd|square yard|square yards", "yd²", 0.836_127_36),
    unit(Kind::Area, "mi2|sqmi|sq mi|square mile|square miles", "mi²", 2_589_988.110_336),
    unit(Kind::Area, "ac|acre|acres", "acre|acres", 4_046.856_422_4),
    unit(Kind::Area, "ha|hectare|hectares", "ha", 10_000.0),
    unit(Kind::Volume, "ml|milliliter|milliliters|millilitre|millilitres", "ml", 0.001),
    unit(Kind::Volume, "cl|centiliter|centiliters|centilitre|centilitres", "cl", 0.01),
    unit(Kind::Volume, "dl|deciliter|deciliters|decilitre|decilitres", "dl", 0.1),
    unit(Kind::Volume, "l|liter|liters|litre|litres", "L", 1.0),
    unit(Kind::Volume, "m3|cubic meter|cubic meters|cubic metre|cubic metres", "m³", 1000.0),
    unit(Kind::Volume, "tsp|teaspoon|teaspoons", "tsp", 0.004_928_921_593_75),
    unit(Kind::Volume, "tbsp|tablespoon|tablespoons", "tbsp", 0.014_786_764_781_25),
    unit(Kind::Volume, "floz|fl oz|fluid ounce|fluid ounces", "US fl oz", 0.029_573_529_562_5),
    unit(Kind::Volume, "cup|cups", "cup|cups", 0.236_588_236_5),
    unit(Kind::Volume, "pt|pint|pints", "US pt", 0.473_176_473),
    unit(Kind::Volume, "qt|quart|quarts", "US qt", 0.946_352_946),
    unit(Kind::Volume, "gal|gallon|gallons|us gal|us gallon|us gallons", "US gal", 3.785_411_784),
    unit(Kind::Heat, "c|°c|celsius|centigrade", "°C", 0.0),
    unit(Kind::Heat, "f|°f|fahrenheit", "°F", 0.0),
    unit(Kind::Heat, "k|kelvin", "K", 0.0),
    unit(Kind::Data, "bit|bits", "bit|bits", 0.125),
    unit(Kind::Data, "kbit|kbits|kilobit|kilobits", "kbit", 125.0),
    unit(Kind::Data, "mbit|mbits|megabit|megabits", "Mbit", 125_000.0),
    unit(Kind::Data, "gbit|gbits|gigabit|gigabits", "Gbit", 125_000_000.0),
    unit(Kind::Data, "b|byte|bytes", "byte|bytes", 1.0),
    unit(Kind::Data, "kb|kilobyte|kilobytes", "kB", 1e3),
    unit(Kind::Data, "mb|megabyte|megabytes", "MB", 1e6),
    unit(Kind::Data, "gb|gigabyte|gigabytes", "GB", 1e9),
    unit(Kind::Data, "tb|terabyte|terabytes", "TB", 1e12),
    unit(Kind::Data, "pb|petabyte|petabytes", "PB", 1e15),
    unit(Kind::Data, "kib|kibibyte|kibibytes", "KiB", 1024.0),
    unit(Kind::Data, "mib|mebibyte|mebibytes", "MiB", 1_048_576.0),
    unit(Kind::Data, "gib|gibibyte|gibibytes", "GiB", 1_073_741_824.0),
    unit(Kind::Data, "tib|tebibyte|tebibytes", "TiB", 1_099_511_627_776.0),
    unit(Kind::Time, "ms|millisecond|milliseconds", "ms", 0.001),
    unit(Kind::Time, "s|sec|secs|second|seconds", "s", 1.0),
    unit(Kind::Time, "min|mins|minute|minutes", "min", 60.0),
    unit(Kind::Time, "h|hr|hrs|hour|hours", "h", 3600.0),
    unit(Kind::Time, "d|day|days", "day|days", 86_400.0),
    unit(Kind::Time, "w|wk|wks|week|weeks", "week|weeks", 604_800.0),
];

fn named(name: &str) -> Option<&'static Unit> {
    let name = name.replace('²', "2").replace('³', "3").replace("^2", "2").replace("^3", "3");
    UNITS.iter().find(|u| u.names.split('|').any(|n| n == name))
}
/// Words that only say that it is a temperature or an angle.
fn filler(word: &str) -> bool {
    matches!(word, "deg" | "degree" | "degrees" | "°")
}
/// The unit that these words name, all of them.
fn said(words: &[&str]) -> Option<&'static Unit> {
    let words = if words.len() > 1 && filler(words[0]) { &words[1..] } else { words };
    named(&words.join(" "))
}
/// The units that may be meant by the end of the words before "in", each with the number before it.
fn before<'a>(words: &[&'a str]) -> Vec<(Vec<&'a str>, &'static Unit)> {
    let apart = (1..=words.len().min(3)).rev().filter_map(|k| {
        let (amount, unit) = words.split_at(words.len() - k);
        Some((amount.to_vec(), named(&unit.join(" "))?))
    });
    // "70f", "3gb": number and unit in one word. The longest unit that the word ends with comes first.
    let glued = words.split_last().into_iter().flat_map(|(last, amount)| {
        last.char_indices().skip(1).filter_map(move |(at, _)| {
            let (number, unit) = last.split_at(at);
            let number_ends = number.ends_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | ')'));
            let unit = named(unit).filter(|_| number_ends)?;
            Some(([amount, &[number]].concat(), unit))
        })
    });
    apart.chain(glued).collect()
}
/// In the first unit of its kind, and back from it.
fn converted(v: f64, from: &Unit, to: &Unit) -> f64 {
    if from.kind != Kind::Heat {
        return v * from.size / to.size;
    }
    let celsius = match from.shown {
        "°F" => (v - 32.0) * 5.0 / 9.0,
        "K" => v - 273.15,
        _ => v,
    };
    match to.shown {
        "°F" => celsius * 9.0 / 5.0 + 32.0,
        "K" => celsius + 273.15,
        _ => celsius,
    }
}
/// Seven figures, or all of those before the decimal sign; a temperature has two decimals.
fn rounded(v: f64, kind: Kind) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let places = if kind == Kind::Heat { 2 } else { (6 - v.abs().log10().floor() as i32).clamp(0, 300) };
    let by = 10f64.powi(places);
    let r = (v * by).round() / by;
    // Too small or too large to be rounded so, it stays as it is.
    if r.is_finite() && r != 0.0 {
        r
    } else {
        v
    }
}

/// What it comes to, if this asks for one unit in another: the number as it is to be copied, and the unit behind it.
/// `comma`: the decimals come after a comma here, and the number is written that way.
pub fn convert(typed: &str, comma: bool) -> Option<(String, &'static str)> {
    // Longer than anybody types, and this bounds the work for what is pasted.
    if typed.len() > 200 {
        return None;
    }
    let low = typed.trim().trim_end_matches(['=', '?']).to_lowercase();
    let words: Vec<&str> = low.split_whitespace().collect();
    // "in" is also an inch, so each place where the line may part is tried.
    let parts = (1..words.len().saturating_sub(1)).filter(|i| matches!(words[*i], "in" | "to" | "as" | "into"));
    let (v, from, to) = parts.into_iter().find_map(|i| {
        let to = said(&words[i + 1..])?;
        before(&words[..i]).into_iter().find_map(|(mut amount, mut from)| {
            // "m" is metres, and minutes beside another time.
            let minutes = |u: &Unit, other: &Unit| u.shown == "m" && other.kind == Kind::Time;
            let mut to = to;
            if minutes(from, to) {
                from = named("min")?;
            }
            if minutes(to, from) {
                to = named("min")?;
            }
            if from.kind != to.kind {
                return None;
            }
            while amount.last().is_some_and(|w| filler(w)) {
                amount.pop();
            }
            let v = if amount.is_empty() { 1.0 } else { sum::value(&amount.join(" "), comma)? };
            Some((v, from, to))
        })
    })?;
    let v = rounded(converted(v, from, to), to.kind);
    if !v.is_finite() {
        return None;
    }
    let value = sum::shown(v, comma);
    let (one, more) = to.shown.split_once('|').unwrap_or((to.shown, to.shown));
    Some((value, if v == 1.0 { one } else { more }))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn is(typed: &str, want: &str) {
        let got = convert(typed, false).map(|(v, u)| format!("{v} {u}"));
        assert_eq!(got.as_deref(), Some(want), "{typed}");
    }
    #[test]
    fn what_is_asked_for() {
        for (typed, want) in [
            ("km in mi", "0.6213712 mi"),
            ("1 mi to km", "1.609344 km"),
            ("70 f in c", "21.11 °C"),
            ("70f in c", "21.11 °C"),
            ("70°F to °C", "21.11 °C"),
            ("70 degrees f in c", "21.11 °C"),
            ("-40 c in f", "-40 °F"),
            ("0 c in k", "273.15 K"),
            ("300 kelvin as celsius", "26.85 °C"),
            ("3 gb in mb", "3000 MB"),
            ("1 gib in mib", "1024 MiB"),
            ("8 bit in byte", "1 byte"),
            ("100 mbit in mb", "12.5 MB"),
            ("cm in inch", "0.3937008 in"),
            ("5 in in cm", "12.7 cm"),
            ("5 in to cm", "12.7 cm"),
            ("6 feet in m", "1.8288 m"),
            ("2 lbs in kg", "0.9071847 kg"),
            ("1 stone in pounds", "14 lb"),
            ("100 km/h in mph", "62.13712 mph"),
            ("60 miles per hour in km per hour", "96.56064 km/h"),
            ("10 knots in kmh", "18.52 km/h"),
            ("1 ha in acres", "2.471054 acres"),
            ("100m2 in sq ft", "1076.391 ft²"),
            ("3 sq m in cm²", "30000 cm²"),
            ("1 gal in l", "3.785412 L"),
            ("2 cups in ml", "473.1765 ml"),
            ("10 m in ft", "32.8084 ft"),
            ("90 min in h", "1.5 h"),
            ("90 m in hours", "1.5 h"),
            ("2 h in m", "120 min"),
            ("1 week in days", "7 days"),
            ("24 h in d", "1 day"),
            ("2*3 km in m", "6000 m"),
            ("1,5 km in m", "1500 m"),
            ("1234567890 km in m", "1234567890000 m"),
            ("0 km in mi", "0 mi"),
            ("km in mi?", "0.6213712 mi"),
            ("  KM   IN  MI  ", "0.6213712 mi"),
        ] {
            is(typed, want);
        }
    }
    #[test]
    fn with_a_decimal_comma() {
        assert_eq!(convert("2,5 km in m", true), Some(("2500".into(), "m")));
        assert_eq!(convert("km in mi", true), Some(("0,6213712".into(), "mi")));
        // A thousand or one and a half: no answer.
        assert_eq!(convert("1.500 km in m", true), None);
        assert_eq!(convert("1,000 km in mi", false), None);
    }
    #[test]
    fn what_gets_no_answer() {
        for typed in [
            "",
            "km",
            "km in",
            "in mi",
            "km in kg",
            "5 km in c",
            "10 min",
            "10 m",
            "2 tons in kg",
            "1 ton in lb",
            "km mi",
            "five km in mi",
            "5 apples in pears",
            "1/0 km in m",
            "to do buy milk",
            "in in",
            "log in to github",
            "5 usd in eur",
            "time in tokyo",
        ] {
            assert_eq!(convert(typed, false), None, "{typed}");
        }
        assert_eq!(convert(&"1".repeat(300), false), None);
        assert_eq!(convert(&format!("{} km in m", "9".repeat(150)), false).map(|c| c.1), Some("m"));
    }
    #[test]
    fn every_unit_goes_into_each_of_its_kind_and_back() {
        for from in UNITS {
            assert!(from.names.split('|').all(|n| named(n).is_some_and(|u| std::ptr::eq(u, from))), "{}: a name is taken twice", from.names);
            for to in UNITS.iter().filter(|u| u.kind == from.kind) {
                for v in [1.0, 37.5, 1234.0] {
                    let back = converted(converted(v, from, to), to, from);
                    assert!((back - v).abs() <= 1e-7 * v, "{v} {} in {}: {back}", from.shown, to.shown);
                }
            }
        }
    }
    #[test]
    fn rounding_never_makes_nothing_or_no_number() {
        assert_eq!(rounded(0.0, Kind::Length), 0.0);
        assert!(rounded(1e-320, Kind::Length) > 0.0);
        assert!(rounded(f64::INFINITY, Kind::Length).is_infinite());
        assert_eq!(rounded(1.23456789e12, Kind::Length), 1_234_567_890_000.0);
        assert_eq!(rounded(f64::MAX, Kind::Heat), f64::MAX);
    }
    #[test]
    fn whatever_is_asked_to_be_turned_into_another_unit_gives_a_number_or_nothing() {
        use crate::base::chaos::Dice;
        let parts = [
            "5",
            "0",
            "-40",
            "1e308",
            "99999999999999999999",
            "km",
            "mi",
            "in",
            "to",
            "c",
            "f",
            "k",
            "kg",
            "lb",
            "ft",
            "cm",
            "l",
            "gal",
            "b",
            "tb",
            "s",
            "h",
            "mph",
            "/",
            "*",
            "°",
            "'",
            "\"",
            "as",
            "per",
        ];
        let mut d = Dice::new(18);
        for round in 0..20_000 {
            let text = d.words(&parts, 6);
            if let Some((shown, unit)) = convert(&text, round % 2 == 0) {
                assert!(!shown.is_empty() && !unit.is_empty(), "{text:?}");
                assert!(!shown.contains("inf") && !shown.contains("NaN"), "{text:?} gave {shown} {unit}");
            }
        }
    }
}
