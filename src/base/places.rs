//! Looking up a town that is not in the list: what the service of Open-Meteo is asked and what it answers. It knows a town by its name alone and
//! nothing by "Springfield Illinois", so a name and what is said to tell it from others are taken apart here, and the answers sorted by that.
use super::find::fold;
use super::towns::Spot;

/// Who is asked, by https only.
pub const HOST: &str = "geocoding-api.open-meteo.com";
/// Shorter than this a name finds everything and nothing.
pub const LEAST: usize = 3;
const LONGEST: usize = 80;
/// No name of a town or a region is longer. Two of them are kept in the settings, which have an end as well.
const NAMED: usize = 40;

/// The names to ask for, one after the other until something fits, each with the words that are to fit the region or the country.
pub fn tries(text: &str) -> Vec<(String, Vec<String>)> {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(LONGEST).collect();
    let words = |s: &str| s.split([' ', ',']).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let all = words(&clean);
    let long = |name: &str| name.chars().count() >= LEAST;
    let mut out: Vec<(String, Vec<String>)> = vec![];
    if let Some((name, rest)) = clean.split_once(',') {
        // Whoever writes a comma has said where the name ends.
        out.push((words(name).join(" "), words(rest)));
    } else {
        out.push((all.join(" "), vec![]));
        // "Santa Rosa California": the last word may be the region, or the last two are "New York".
        out.extend((1..=2).filter(|n| all.len() > *n).map(|n| (all[..all.len() - n].join(" "), all[all.len() - n..].to_vec())));
    }
    out.retain(|t| long(&t.0));
    out
}
/// The address to ask for one name.
pub fn question(name: &str) -> String {
    let mut q = String::new();
    for b in name.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => q.push(b as char),
            _ => q += &format!("%{b:02X}"),
        }
    }
    format!("https://{HOST}/v1/search?name={q}&count=20&language=en&format=json")
}

/// One of the answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    name: String,
    /// The region, what lies within that, the country and its two letters.
    about: [String; 4],
    north: f32,
    east: f32,
}
/// The objects of the list, each without what stands in it in turn. A brace within a text is none.
fn objects(json: &str) -> Vec<&str> {
    let Some(list) = after(json, "results").and_then(|r| r.strip_prefix('[')) else { return vec![] };
    let (mut out, mut deep, mut from, mut text, mut escaped) = (vec![], 0u32, 0, false, false);
    for (k, c) in list.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if text => escaped = true,
            '"' => text = !text,
            _ if text => {}
            '{' => {
                if deep == 0 {
                    from = k + 1;
                }
                deep += 1;
            }
            '}' if deep > 0 => {
                deep -= 1;
                if deep == 0 {
                    out.push(&list[from..k]);
                }
            }
            ']' if deep == 0 => break,
            _ => {}
        }
        if out.len() >= 40 {
            break;
        }
    }
    out
}
/// What stands behind a name in one of them.
fn after<'a>(object: &'a str, name: &str) -> Option<&'a str> {
    Some(object.split_once(&format!("\"{name}\":"))?.1.trim_start())
}
fn text(object: &str, name: &str) -> String {
    let Some(rest) = after(object, name).and_then(|r| r.strip_prefix('"')) else { return String::new() };
    let (mut out, mut chars) = (String::new(), rest.chars());
    while let Some(c) = chars.next().filter(|c| *c != '"') {
        let c = match c {
            '\\' => match chars.next() {
                // Letters come as they are; those that are spelled out all fit into four figures.
                Some('u') => {
                    let four: String = chars.clone().take(4).take_while(char::is_ascii_hexdigit).collect();
                    (0..four.len()).for_each(|_| _ = chars.next());
                    u32::from_str_radix(&four, 16).ok().and_then(char::from_u32).unwrap_or(' ')
                }
                Some(c) => c,
                None => break,
            },
            c => c,
        };
        out.push(if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { ' ' } else { c });
        if out.len() > 4 * NAMED {
            break;
        }
    }
    let end = out.char_indices().nth(NAMED).map_or(out.len(), |(k, _)| k);
    out[..end].trim().to_owned()
}
fn number(object: &str, name: &str, most: f32) -> Option<f32> {
    let rest = after(object, name)?;
    rest[..rest.find([',', '}']).unwrap_or(rest.len())].trim().parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() <= most)
}
pub fn read(json: &str) -> Vec<Found> {
    let one = |o: &str| {
        let name = text(o, "name");
        let about = ["admin1", "admin2", "country", "country_code"].map(|n| text(o, n));
        (!name.is_empty()).then_some(Found { name, about, north: number(o, "latitude", 90.0)?, east: number(o, "longitude", 180.0)? })
    };
    objects(json).into_iter().filter_map(one).collect()
}
fn flat(s: &str) -> String {
    s.chars().map(fold).filter(|c| c.is_alphanumeric()).collect()
}
/// Those that all of these words fit, by the region, what lies within it or the country.
pub fn fitting(all: Vec<Found>, rest: &[String]) -> Vec<Found> {
    let fits = |f: &Found, w: &String| {
        let w = flat(w);
        f.about.iter().any(|a| a.split([' ', '-']).any(|p| flat(p).starts_with(&w)) || flat(a).starts_with(&w))
    };
    all.into_iter().filter(|f| rest.iter().all(|w| fits(f, w))).collect()
}
/// As they are offered, no two that cannot be told apart.
pub fn spots(all: &[Found], most: usize) -> Vec<Spot> {
    let tenth = |v: f32| (v * 10.0).round() / 10.0;
    let mut out: Vec<Spot> = vec![];
    for f in all {
        let place = f.about[..3].iter().find(|a| !a.is_empty() && flat(a) != flat(&f.name));
        // Those in brackets would be taken for where it is.
        let called = |p: Option<&String>| p.map_or(f.name.clone(), |p| format!("{}, {p}", f.name)).replace(['(', ')'], "");
        let mut name = called(place);
        if out.iter().any(|s| s.name == name) {
            // Two of a name in one region.
            let Some(within) = Some(&f.about[1]).filter(|a| !a.is_empty() && Some(*a) != place) else { continue };
            name = called(Some(within));
            if out.iter().any(|s| s.name == name) {
                continue;
            }
        }
        out.push(Spot { name, north: tenth(f.north), east: tenth(f.east) });
        if out.len() >= most {
            break;
        }
    }
    out
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    /// As the service has answered, shortened.
    const SPRINGFIELD: &str = r#"{"results":[{"id":4409896,"name":"Springfield","latitude":37.21533,"longitude":-93.29824,"country_code":"US","postcodes":["65801","65802"],"country":"United States","admin1":"Missouri","admin2":"Greene","admin3":"Springfield Township"},{"id":4250542,"name":"Springfield","latitude":39.80172,"longitude":-89.64371,"country_code":"US","country":"United States","admin1":"Illinois","admin2":"Sangamon"},{"id":1,"name":"Springfield","latitude":-43.33,"longitude":171.93,"country_code":"NZ","country":"New Zealand","admin1":"Canterbury"},{"id":2,"name":"Springfield","latitude":39.7,"longitude":-89.5,"country_code":"US","country":"United States","admin1":"Illinois","admin2":"Other"}],"generationtime_ms":0.8}"#;
    fn names(all: &[Found]) -> Vec<String> {
        spots(all, 9).into_iter().map(|s| s.name).collect()
    }
    #[test]
    fn a_name_and_its_region_are_taken_apart() {
        let t = |s: &str| tries(s).into_iter().map(|(n, r)| format!("{n}|{}", r.join("+"))).collect::<Vec<_>>();
        assert_eq!(t("Springfield Illinois"), ["Springfield Illinois|", "Springfield|Illinois"]);
        assert_eq!(t("springfield, new  zealand"), ["springfield|new+zealand"]);
        assert_eq!(t("Santa Rosa New Mexico"), ["Santa Rosa New Mexico|", "Santa Rosa New|Mexico", "Santa Rosa|New+Mexico"]);
        assert_eq!(t("Oslo"), ["Oslo|"]);
        assert_eq!(t("  "), Vec::<String>::new());
        assert_eq!(t("Ii Finland"), ["Ii Finland|"], "a name of two letters finds everything");
        assert!(tries(&"x".repeat(5000))[0].0.len() <= LONGEST);
    }
    #[test]
    fn what_is_asked_is_the_name_and_cannot_be_anything_else() {
        assert_eq!(question("Santa Rosa"), "https://geocoding-api.open-meteo.com/v1/search?name=Santa%20Rosa&count=20&language=en&format=json");
        assert!(question("a&count=9#/../é\r\n").contains("name=a%26count%3D9%23%2F..%2F%C3%A9%0D%0A&count=20"));
    }
    #[test]
    fn the_answers_are_read_and_told_apart() {
        let all = read(SPRINGFIELD);
        assert_eq!(names(&all), ["Springfield, Missouri", "Springfield, Illinois", "Springfield, Canterbury", "Springfield, Other"]);
        assert_eq!(spots(&all, 1), [Spot { name: "Springfield, Missouri".into(), north: 37.2, east: -93.3 }]);
        let only = |rest: &str| names(&fitting(all.clone(), &tries(&format!("Springfield, {rest}"))[0].1));
        assert_eq!(only("Illinois"), ["Springfield, Illinois", "Springfield, Other"]);
        assert_eq!(only("new zealand"), ["Springfield, Canterbury"]);
        assert_eq!(only("nz"), ["Springfield, Canterbury"]);
        assert!(only("France").is_empty());
    }
    #[test]
    fn odd_answers_do_no_harm() {
        for bad in ["", "{}", "{\"results\":[", "{\"results\":[{", "{\"results\":[{}]}", "[]", "{\"results\":[{\"name\":\"x\"}]}", "\u{0}"] {
            assert_eq!(read(bad), [], "{bad:?}");
        }
        let tricky = r#"{"results":[{"name":"A \"}{\" \u00e9(1, 2)\n","latitude":1.26,"longitude":2,"admin1":""},{"name":"B","latitude":91,"longitude":2},{"name":"C","latitude":1e400,"longitude":2}]}"#;
        let all = read(tricky);
        assert_eq!(all.len(), 1);
        assert_eq!(spots(&all, 9), [Spot { name: "A \"}{\" \u{e9}1, 2n".into(), north: 1.3, east: 2.0 }]);
        let one = |name: &str| read(&format!("{{\"results\": [{{\"name\": \"{name}\", \"latitude\": 1, \"longitude\": 2}}]}}"));
        assert_eq!((names(&one("A\\u1")), names(&one("A\\u")), names(&one("\\u00e9\\u0041b"))), (vec!["A".to_owned()], vec!["A".to_owned()], vec!["\u{e9}Ab".to_owned()]));
        assert_eq!(names(&one(&"\u{4eac}".repeat(60)))[0].chars().count(), NAMED);
        let twice = [one("Halle (Saale)"), one("Halle (Saale)")].concat();
        assert_eq!(names(&twice), ["Halle Saale"], "said once");
        // Cut anywhere, it is still only read as far as it goes.
        (0..SPRINGFIELD.len()).for_each(|n| assert!(read(&SPRINGFIELD[..n]).len() <= 4));
    }
    #[test]
    fn a_spoilt_answer_about_towns_gives_only_places_that_exist() {
        use crate::base::chaos::Dice;
        let mut d = Dice::new(11);
        let rest = vec!["Illinois".to_string()];
        for _ in 0..4000 {
            let text = String::from_utf8_lossy(&d.spoilt(SPRINGFIELD.as_bytes())).into_owned();
            let all = read(&text);
            assert!(all.len() <= 40);
            for f in &all {
                assert!(!f.name.is_empty() && f.name.chars().count() <= NAMED && !f.name.chars().any(char::is_control), "{:?}", f.name);
                assert!(f.north.abs() <= 90.0 && f.east.abs() <= 180.0);
            }
            let found = spots(&fitting(all, &rest), 6);
            assert!(found.len() <= 6 && found.iter().all(|s| !s.name.is_empty()));
        }
        // And whatever is typed gives names to ask for that are no longer than allowed.
        for _ in 0..3000 {
            let typed = d.words(&["Springfield", "new", ",", "Sa", "São", "de", "", "  ", "&", "#"], 12);
            for (name, rest) in tries(&typed) {
                assert!(name.chars().count() <= LONGEST && rest.len() <= LONGEST, "{typed:?}");
                assert!(question(&name).is_ascii());
            }
        }
    }
}
