//! The time zones of Windows, for calendars of others and for a second clock. Calendars name zones mostly by the names of the
//! tz database ("Europe/Berlin"); Windows has its own list ("W. Europe Standard Time"), which Outlook uses as well. The common
//! ones are matched by a table, and Windows does the arithmetic, with the rules of each year.
use crate::base::date::Date;
use crate::base::ical::Clocks;
use std::collections::HashMap;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::{EnumDynamicTimeZoneInformation, SystemTimeToTzSpecificLocalTimeEx, TzSpecificLocalTimeToSystemTimeEx, DYNAMIC_TIME_ZONE_INFORMATION as Info};

/// Names of the tz database for each zone of Windows, the common ones.
const NAMES: &[(&str, &str)] = &[
    ("Dateline Standard Time", "Etc/GMT+12"),
    ("Samoa Standard Time", "Pacific/Apia"),
    ("Hawaiian Standard Time", "Pacific/Honolulu US/Hawaii"),
    ("Alaskan Standard Time", "America/Anchorage America/Juneau US/Alaska"),
    ("Pacific Standard Time", "America/Los_Angeles America/Vancouver US/Pacific Canada/Pacific"),
    ("Pacific Standard Time (Mexico)", "America/Tijuana"),
    ("US Mountain Standard Time", "America/Phoenix US/Arizona"),
    ("Mountain Standard Time", "America/Denver America/Edmonton US/Mountain Canada/Mountain"),
    ("Central Standard Time", "America/Chicago America/Winnipeg US/Central Canada/Central"),
    ("Central Standard Time (Mexico)", "America/Mexico_City America/Monterrey"),
    ("Canada Central Standard Time", "America/Regina"),
    ("Central America Standard Time", "America/Guatemala America/Costa_Rica America/El_Salvador America/Managua"),
    ("Eastern Standard Time", "America/New_York America/Toronto America/Montreal America/Detroit US/Eastern Canada/Eastern"),
    ("US Eastern Standard Time", "America/Indiana/Indianapolis America/Indianapolis"),
    ("SA Pacific Standard Time", "America/Bogota America/Lima America/Guayaquil America/Panama"),
    ("Venezuela Standard Time", "America/Caracas"),
    ("Atlantic Standard Time", "America/Halifax Atlantic/Bermuda Canada/Atlantic"),
    ("SA Western Standard Time", "America/La_Paz America/Puerto_Rico America/Santo_Domingo"),
    ("Pacific SA Standard Time", "America/Santiago"),
    ("Paraguay Standard Time", "America/Asuncion"),
    ("Newfoundland Standard Time", "America/St_Johns"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("Argentina Standard Time", "America/Argentina/Buenos_Aires America/Buenos_Aires"),
    ("Montevideo Standard Time", "America/Montevideo"),
    ("Greenland Standard Time", "America/Nuuk America/Godthab"),
    ("Azores Standard Time", "Atlantic/Azores"),
    ("Cape Verde Standard Time", "Atlantic/Cape_Verde"),
    ("GMT Standard Time", "Europe/London Europe/Dublin Europe/Lisbon Atlantic/Canary GB Eire"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik Africa/Abidjan Africa/Accra Africa/Dakar"),
    ("W. Europe Standard Time", "Europe/Berlin Europe/Amsterdam Europe/Rome Europe/Vienna Europe/Zurich Europe/Stockholm Europe/Oslo Europe/Luxembourg Europe/Malta Europe/Monaco"),
    ("Romance Standard Time", "Europe/Paris Europe/Brussels Europe/Madrid Europe/Copenhagen"),
    ("Central Europe Standard Time", "Europe/Budapest Europe/Prague Europe/Belgrade Europe/Bratislava Europe/Ljubljana"),
    ("Central European Standard Time", "Europe/Warsaw Europe/Zagreb Europe/Sarajevo Europe/Skopje"),
    ("W. Central Africa Standard Time", "Africa/Lagos Africa/Algiers Africa/Tunis Africa/Kinshasa"),
    ("Morocco Standard Time", "Africa/Casablanca"),
    ("GTB Standard Time", "Europe/Athens Europe/Bucharest Asia/Nicosia"),
    ("FLE Standard Time", "Europe/Helsinki Europe/Kyiv Europe/Kiev Europe/Riga Europe/Sofia Europe/Tallinn Europe/Vilnius"),
    ("Israel Standard Time", "Asia/Jerusalem Asia/Tel_Aviv"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("South Africa Standard Time", "Africa/Johannesburg Africa/Maputo Africa/Harare"),
    ("Middle East Standard Time", "Asia/Beirut"),
    ("Jordan Standard Time", "Asia/Amman"),
    ("Turkey Standard Time", "Europe/Istanbul Asia/Istanbul"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("Belarus Standard Time", "Europe/Minsk"),
    ("Arab Standard Time", "Asia/Riyadh Asia/Kuwait Asia/Qatar Asia/Bahrain"),
    ("Arabic Standard Time", "Asia/Baghdad"),
    ("E. Africa Standard Time", "Africa/Nairobi Africa/Addis_Ababa Africa/Dar_es_Salaam"),
    ("Iran Standard Time", "Asia/Tehran"),
    ("Arabian Standard Time", "Asia/Dubai Asia/Muscat"),
    ("Caucasus Standard Time", "Asia/Yerevan"),
    ("Azerbaijan Standard Time", "Asia/Baku"),
    ("Georgian Standard Time", "Asia/Tbilisi"),
    ("Afghanistan Standard Time", "Asia/Kabul"),
    ("Pakistan Standard Time", "Asia/Karachi"),
    ("West Asia Standard Time", "Asia/Tashkent Asia/Samarkand"),
    ("Ekaterinburg Standard Time", "Asia/Yekaterinburg"),
    ("India Standard Time", "Asia/Kolkata Asia/Calcutta"),
    ("Sri Lanka Standard Time", "Asia/Colombo"),
    ("Nepal Standard Time", "Asia/Kathmandu Asia/Katmandu"),
    ("Central Asia Standard Time", "Asia/Almaty Asia/Bishkek"),
    ("Bangladesh Standard Time", "Asia/Dhaka"),
    ("Myanmar Standard Time", "Asia/Yangon Asia/Rangoon"),
    ("SE Asia Standard Time", "Asia/Bangkok Asia/Jakarta Asia/Ho_Chi_Minh Asia/Saigon Asia/Phnom_Penh Asia/Vientiane"),
    ("China Standard Time", "Asia/Shanghai Asia/Hong_Kong Asia/Chongqing Asia/Macau PRC Hongkong"),
    ("Singapore Standard Time", "Asia/Singapore Asia/Kuala_Lumpur Asia/Manila Singapore"),
    ("Taipei Standard Time", "Asia/Taipei"),
    ("W. Australia Standard Time", "Australia/Perth"),
    ("Ulaanbaatar Standard Time", "Asia/Ulaanbaatar"),
    ("Tokyo Standard Time", "Asia/Tokyo Japan"),
    ("Korea Standard Time", "Asia/Seoul ROK"),
    ("Cen. Australia Standard Time", "Australia/Adelaide"),
    ("AUS Central Standard Time", "Australia/Darwin"),
    ("E. Australia Standard Time", "Australia/Brisbane"),
    ("AUS Eastern Standard Time", "Australia/Sydney Australia/Melbourne Australia/Canberra"),
    ("West Pacific Standard Time", "Pacific/Guam Pacific/Port_Moresby"),
    ("Tasmania Standard Time", "Australia/Hobart"),
    ("Vladivostok Standard Time", "Asia/Vladivostok"),
    ("Central Pacific Standard Time", "Pacific/Guadalcanal Pacific/Noumea"),
    ("New Zealand Standard Time", "Pacific/Auckland NZ"),
    ("Fiji Standard Time", "Pacific/Fiji"),
    ("Tonga Standard Time", "Pacific/Tongatapu"),
    ("UTC", "UTC GMT Etc/UTC Etc/GMT Zulu"),
];

/// The zone of Windows that a name of the tz database means, also with something in front of it.
fn windows_name(name: &str) -> Option<&'static str> {
    let mut rest = name;
    loop {
        if let Some(found) = NAMES.iter().find(|n| n.1.split(' ').any(|z| z.eq_ignore_ascii_case(rest))) {
            return Some(found.0);
        }
        rest = rest.split_once('/')?.1;
    }
}

fn key(i: &Info) -> String {
    super::text(&i.TimeZoneKeyName)
}
/// Every zone Windows knows, for the list to choose from.
fn all() -> Vec<Info> {
    let mut out = vec![];
    for n in 0..1000 {
        let mut i = Info::default();
        if unsafe { EnumDynamicTimeZoneInformation(n, &mut i) } != 0 {
            break;
        }
        out.push(i);
    }
    out
}

fn system(wall: i64) -> SYSTEMTIME {
    let d = Date::numbered(wall.div_euclid(1440));
    let m = wall.rem_euclid(1440) as u16;
    SYSTEMTIME { wYear: d.y.clamp(1601, 9999) as u16, wMonth: d.m.into(), wDay: d.d.into(), wHour: m / 60, wMinute: m % 60, ..Default::default() }
}
fn minutes(t: SYSTEMTIME) -> Option<i64> {
    let d = Date::new(t.wYear.into(), t.wMonth as u8, t.wDay as u8)?;
    Some(d.number() * 1440 + i64::from(t.wHour) * 60 + i64::from(t.wMinute))
}

const PLACE: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones";
/// The line Windows shows for a zone, if it has one of this name.
fn shown(key: &str) -> Option<String> {
    let plain = !key.is_empty() && key.len() < 120 && !key.contains(['\\', '/']);
    plain.then(|| super::reg::text(super::reg::Root::Machine, &format!("{PLACE}\\{key}"), "Display")).flatten()
}
/// What Windows needs to work out the times of a zone: its name. The rules of each year it reads by that itself. (Counting
/// all zones through for the whole of this would take a tenth of a second.)
fn named(key: &str) -> Option<Info> {
    shown(key)?;
    let mut i = Info::default();
    for (to, from) in i.TimeZoneKeyName.iter_mut().zip(key.encode_utf16().take(127)) {
        *to = from;
    }
    Some(i)
}

/// The zones that have been asked for, so that each is looked up once.
#[derive(Default)]
pub struct Zones {
    known: HashMap<String, Option<Info>>,
}
impl Zones {
    /// Let go of all but this one.
    pub fn forget(&mut self, keep: &str) {
        self.known.retain(|name, _| name == keep);
        self.known.shrink_to_fit();
    }
    /// By the name of Windows or one of the tz database.
    fn find(&mut self, name: &str) -> Option<Info> {
        if let Some(found) = self.known.get(name) {
            return *found;
        }
        let found = named(name).or_else(|| windows_name(name).and_then(named));
        self.known.insert(name.to_string(), found);
        found
    }
}
impl Clocks for Zones {
    fn utc(&mut self, zone: Option<&str>, wall: i64) -> Option<i64> {
        let info = match zone {
            Some("UTC") => return Some(wall),
            Some(z) => Some(self.find(z)?),
            None => None,
        };
        let mut out = SYSTEMTIME::default();
        let done = unsafe { TzSpecificLocalTimeToSystemTimeEx(info.as_ref().map(|i| i as *const Info), &system(wall), &mut out) };
        // An hour that the clocks leap over counts as the one after it.
        match done {
            Ok(()) => minutes(out),
            Err(_) => {
                unsafe { TzSpecificLocalTimeToSystemTimeEx(info.as_ref().map(|i| i as *const Info), &system(wall + 60), &mut out) }.ok()?;
                minutes(out)
            }
        }
    }
    fn wall(&mut self, zone: Option<&str>, utc: i64) -> Option<i64> {
        let info = match zone {
            Some("UTC") => return Some(utc),
            Some(z) => Some(self.find(z)?),
            None => None,
        };
        let mut out = SYSTEMTIME::default();
        unsafe { SystemTimeToTzSpecificLocalTimeEx(info.as_ref().map(|i| i as *const Info), &system(utc), &mut out) }.ok()?;
        minutes(out)
    }
}

/// One to choose from: its name in Windows, and the line Windows shows for it, "(UTC+09:00) Osaka, Sapporo, Tokyo".
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub key: String,
    pub shown: String,
}
pub fn choices() -> Vec<Choice> {
    all()
        .iter()
        .map(|i| {
            let key = key(i);
            let shown = shown(&key).unwrap_or_else(|| key.clone());
            Choice { key, shown }
        })
        .collect()
}
/// The ones that answer to what was typed, each with the name to call it by: the city that was meant, where there is one.
pub fn matching(all: &[Choice], typed: &str, most: usize) -> Vec<(String, String)> {
    let q = typed.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut found: Vec<(u8, String, String)> = all
        .iter()
        .filter_map(|c| {
            let cities = c.shown.split_once(") ").map_or(c.shown.as_str(), |s| s.1);
            let plain = c.key.strip_suffix(" Standard Time").unwrap_or(&c.key);
            let city = cities.split(", ").find(|p| p.to_lowercase().starts_with(&q)).or_else(|| cities.split(", ").find(|p| p.to_lowercase().contains(&q)));
            // Also by the names of the tz database: "Berlin", "Kolkata".
            let named = || {
                NAMES
                    .iter()
                    .find(|n| n.0 == c.key)
                    .and_then(|n| n.1.split(' ').filter_map(|z| z.rsplit('/').next()).find(|z| z.to_lowercase().replace('_', " ").starts_with(&q)))
                    .map(|z| z.replace('_', " "))
            };
            let (rank, label) = if let Some(p) = city.filter(|p| p.to_lowercase().starts_with(&q)) {
                (0, p.to_string())
            } else if let Some(z) = named() {
                (1, z)
            } else if let Some(p) = city {
                (2, p.to_string())
            } else if plain.to_lowercase().contains(&q) || c.shown.to_lowercase().contains(&q) {
                (3, plain.to_string())
            } else {
                return None;
            };
            Some((rank, c.key.clone(), label))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().take(most).map(|f| (f.1, f.2)).collect()
}
/// What a clock shows in this zone at the moment `here` is shown on ours, in minutes since 1970.
pub fn there(zones: &mut Zones, key: &str, here: i64) -> Option<i64> {
    let utc = zones.utc(None, here)?;
    zones.wall(Some(key), utc)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn names_lead_to_zones_that_windows_has() {
        assert_eq!(windows_name("Europe/Berlin"), Some("W. Europe Standard Time"));
        assert_eq!(windows_name("/mozilla.org/20050126_1/Europe/London"), Some("GMT Standard Time"));
        assert_eq!(windows_name("Mars/Olympus"), None);
        let mut z = Zones::default();
        let have: Vec<String> = all().iter().map(key).collect();
        assert!(have.len() > 100);
        // Windows leaves a zone out now and then; most of these must be there.
        let missing: Vec<&str> = NAMES.iter().map(|n| n.0).filter(|k| !have.iter().any(|h| h == k)).collect();
        assert!(missing.len() < 3, "{missing:?}");
        assert!(z.find("Asia/Tokyo").is_some() && z.find("tokyo standard time").is_some() && z.find("Nowhere").is_none());
    }
    #[test]
    fn windows_counts_the_time_there() {
        let mut z = Zones::default();
        let at = |m: u8, d: u8, h: i64| Date { y: 2027, m, d }.number() * 1440 + h * 60;
        // Tokyo has no summer: 9 hours ahead of Greenwich all year.
        for m in [1, 7] {
            assert_eq!(z.utc(Some("Asia/Tokyo"), at(m, 10, 12)), Some(at(m, 10, 3)));
            assert_eq!(z.wall(Some("Tokyo Standard Time"), at(m, 10, 3)), Some(at(m, 10, 12)));
        }
        assert_eq!(z.utc(Some("Europe/London"), at(1, 10, 9)), Some(at(1, 10, 9)));
        assert_eq!(z.utc(Some("Europe/London"), at(7, 10, 9)), Some(at(7, 10, 8)));
        assert_eq!(z.utc(Some("Mars/Olympus"), at(1, 1, 1)), None);
        assert_eq!(z.utc(Some("UTC"), at(1, 1, 1)), Some(at(1, 1, 1)));
        // What the clocks leap over is still a time.
        assert!(z.utc(Some("Europe/London"), Date { y: 2027, m: 3, d: 28 }.number() * 1440 + 90).is_some());
        // There and back on this computer.
        let here = at(5, 5, 5);
        let utc = z.utc(None, here).unwrap();
        assert_eq!(z.wall(None, utc), Some(here));
        assert!(there(&mut z, "Tokyo Standard Time", here).is_some());
    }
    #[test]
    fn a_city_is_found_by_its_letters() {
        let all = choices();
        // Windows shows the city in its own language. The English name also comes from Asia/Tokyo.
        assert!(all.len() > 100 && all.iter().any(|c| c.key == "Tokyo Standard Time" && !c.shown.is_empty()));
        let tokyo = Choice { key: "Tokyo Standard Time".into(), shown: "(UTC+09:00) Osaka, Sapporo, Tokyo".into() };
        assert_eq!(matching(&[tokyo], "sapp", 3)[0].1, "Sapporo");
        assert_eq!(matching(&all, "tok", 3)[0], ("Tokyo Standard Time".to_string(), "Tokyo".to_string()));
        assert_eq!(matching(&all, "Berlin", 3)[0].0, "W. Europe Standard Time");
        assert_eq!(matching(&all, "kolkata", 3)[0], ("India Standard Time".to_string(), "Kolkata".to_string()));
        assert!(matching(&all, "", 3).is_empty() && matching(&all, "qqqq", 3).is_empty());
        assert!(matching(&all, "a", 6).len() == 6);
    }
}
