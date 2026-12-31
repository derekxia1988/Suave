//! A calendar at an address: what Google, Outlook, iCloud and many others give to subscribe to. Fetched as the updater fetches
//! (WinHTTP, certificates as Windows accepts them, no cookies, no sign-in), by https only, within a size and a time. Such an
//! address is a secret, whoever has it can read the calendar: it is never said whole, and no error carries it.
//!
//! Everything here takes its time and is for a thread of its own.
use crate::base::places;
use crate::base::release::Url;
use crate::base::towns::Spot;
use crate::os::update;
use std::time::Duration;
use windows::core::w;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};

/// Larger than the calendar of a busy person with years in it.
pub const MOST: u64 = 10 << 20;
const PATIENCE: Duration = Duration::from_secs(30);
const LONGEST: usize = 2000;

pub const NOT_REACHED: &str = "Could not be reached";
pub const NOT_FOUND: &str = "Nothing is at that address";
pub const NOT_ONE: &str = "That is not a calendar";
pub const TOO_SLOW: &str = "Took too long to answer";

/// Where a calendar comes from.
#[derive(Clone, PartialEq)]
pub enum Source {
    Web(String),
    File(String),
}
impl Source {
    /// What was typed or pasted: an address (webcal:// means https://) or the path of a file, also in the quotes that "Copy
    /// as path" puts around it.
    pub fn read(typed: &str) -> Result<Source, &'static str> {
        let t = typed.trim().trim_matches('"').trim();
        let b = t.as_bytes();
        if b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') || t.starts_with(r"\\") {
            return Ok(Source::File(t.to_string()));
        }
        let low = t.to_ascii_lowercase();
        let address = match ["webcal://", "webcals://"].iter().find(|w| low.starts_with(*w)) {
            Some(w) => format!("https://{}", &t[w.len()..]),
            None => t.to_string(),
        };
        if address.to_ascii_lowercase().starts_with("http://") {
            return Err("Only https addresses");
        }
        let address = address.split('#').next().unwrap_or_default().to_string();
        match trusted(&address) {
            Some(_) => Ok(Source::Web(address)),
            None => Err("That is no calendar address"),
        }
    }
    /// The address or the path, for the file that keeps them.
    pub fn kept(&self) -> &str {
        match self {
            Source::Web(s) | Source::File(s) => s,
        }
    }
    /// What may be shown: the host of an address, the name of a file.
    pub fn shown(&self) -> String {
        match self {
            Source::Web(a) => trusted(a).map_or_else(String::new, |u| u.host),
            Source::File(p) => p.rsplit(['\\', '/']).next().unwrap_or(p).to_string(),
        }
    }
}
/// Never the address itself, also not by accident.
impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Source::Web(_) => write!(f, "Web({}, ..)", self.shown()),
            Source::File(_) => write!(f, "File({})", self.shown()),
        }
    }
}

/// An https address of a plain kind: a host, perhaps a port, and a path as addresses are written.
pub fn trusted(s: &str) -> Option<Url> {
    if s.len() > LONGEST || !s.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'"' | b'<' | b'>')) {
        return None;
    }
    let low = s.get(..8)?.to_ascii_lowercase();
    if low != "https://" {
        return None;
    }
    let (at, path) = split(&s[8..])?;
    let (host, port) = match at.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok().filter(|p| *p > 0)?),
        None => (at, 443),
    };
    let named = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    named.then(|| Url { secure: true, host: host.to_ascii_lowercase(), port, path })
}
/// Who is asked, and for what. Nobody's name before the host.
fn split(rest: &str) -> Option<(&str, String)> {
    let (at, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    if at.contains('@') || path.contains('#') {
        return None;
    }
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    Some((at, path))
}

fn fetch_by(trusted: fn(&str) -> Option<Url>, address: &str) -> Result<Vec<u8>, &'static str> {
    let mut all = vec![];
    update::get(trusted, address, MOST, PATIENCE, &mut all, &mut |_| {}).map_err(|e| match e {
        update::SLOW => TOO_SLOW,
        update::NONE => NOT_FOUND,
        _ => NOT_REACHED,
    })?;
    // A page that asks to sign in is not to be kept in the place of the calendar.
    let head = &all[..all.len().min(4096)];
    // Nor is a part of one, where the line broke on the way.
    let tail = &all[all.len().saturating_sub(4096)..];
    let has = |part: &[u8], word: &[u8]| part.windows(word.len()).any(|w| w.eq_ignore_ascii_case(word));
    (has(head, b"BEGIN:VCALENDAR") && has(tail, b"END:VCALENDAR")).then_some(all).ok_or(NOT_ONE)
}
/// The weather at a place, on a thread of its own: what goes out is in the address, and nothing else.
pub fn weather(address: &str) -> Result<Vec<u8>, &'static str> {
    little(|a| trusted(a).filter(|u| u.host == crate::base::weather::HOST), address)
}
/// Towns by a name that somebody has typed and asked to be looked up. Says those that fit best.
pub fn towns(text: &str) -> Result<Vec<Spot>, &'static str> {
    let ask = |a: &str| little(|a| trusted(a).filter(|u| u.host == places::HOST), a);
    look_up(text, ask)
}
fn look_up(text: &str, ask: impl Fn(&str) -> Result<Vec<u8>, &'static str>) -> Result<Vec<Spot>, &'static str> {
    let mut any = vec![];
    for (name, rest) in places::tries(text) {
        let all = places::read(&String::from_utf8_lossy(&ask(&places::question(&name))?));
        let fit = places::fitting(all.clone(), &rest);
        if !fit.is_empty() {
            return Ok(places::spots(&fit, crate::shell::sky::OFFERED));
        }
        // Better those of that name anywhere than none.
        any = if any.is_empty() { all } else { any };
    }
    Ok(places::spots(&any, crate::shell::sky::OFFERED))
}
fn little(only: fn(&str) -> Option<Url>, address: &str) -> Result<Vec<u8>, &'static str> {
    const LITTLE: u64 = 64 << 10;
    let mut all = vec![];
    // Nobody else is asked, also if the service sends us on.
    update::get(only, address, LITTLE, Duration::from_secs(15), &mut all, &mut |_| {}).map_err(|e| if e == update::SLOW { TOO_SLOW } else { NOT_REACHED })?;
    Ok(all)
}
pub fn fetch(address: &str) -> Result<Vec<u8>, &'static str> {
    fetch_by(trusted, address)
}

/// Let somebody choose a calendar file with the window of Windows, on a thread of its own that ends with it.
pub fn choose(done: impl FnOnce(Option<String>) + Send + 'static) {
    // That window wants a thread of this kind, and more of a stack than our own small ones.
    let _ = std::thread::Builder::new().name("file".into()).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        done(ask());
        unsafe { CoUninitialize() };
    });
}
fn ask() -> Option<String> {
    unsafe {
        let window: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let kinds = [COMDLG_FILTERSPEC { pszName: w!("Calendars"), pszSpec: w!("*.ics;*.ical;*.ifb") }, COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") }];
        window.SetFileTypes(&kinds).ok()?;
        window.Show(None).ok()?;
        let chosen = window.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(super::owned(chosen)).filter(|p| !p.is_empty())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_town_is_looked_up_by_its_name_and_then_by_less_of_it() {
        let asked = std::cell::RefCell::new(vec![]);
        let one = r#"{"results":[{"name":"Springfield","latitude":37.2,"longitude":-93.3,"country":"United States","admin1":"Missouri"},{"name":"Springfield","latitude":39.8,"longitude":-89.6,"country":"United States","admin1":"Illinois"}]}"#;
        let ask = |a: &str| {
            asked.borrow_mut().push(a.split("name=").nth(1).unwrap().split('&').next().unwrap().to_owned());
            Ok(if a.contains("name=Springfield&") { one } else { "{}" }.as_bytes().to_vec())
        };
        let names = |t: &str| look_up(t, ask).unwrap().into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names("Springfield Illinois"), ["Springfield, Illinois"]);
        assert_eq!(asked.take(), ["Springfield%20Illinois", "Springfield"]);
        assert_eq!(names("Springfield Atlantis"), ["Springfield, Missouri", "Springfield, Illinois"], "none fits, so all of that name");
        assert!(names("Nowhere at all").is_empty());
        assert_eq!(look_up("Springfield", |_| Err(NOT_REACHED)), Err(NOT_REACHED));
        assert_eq!(look_up("", |_| panic!("nobody is asked for nothing")), Ok(vec![]));
    }
    #[test]
    fn the_weather_is_asked_of_one_only() {
        assert_eq!(weather("https://example.org/v1/forecast"), Err(NOT_REACHED));
        assert_eq!(weather("http://api.open-meteo.com/v1/forecast"), Err(NOT_REACHED));
    }
    #[test]
    #[ignore = "asks the internet"]
    fn the_service_answers_as_expected() {
        let b = weather(&crate::base::weather::question(52.5, 13.4)).unwrap();
        let f = crate::base::weather::read(&String::from_utf8_lossy(&b)).unwrap();
        println!("{} bytes, {:?}, {} hours, {} days", b.len(), f.now, f.hours.len(), f.days.len());
        assert!(f.hours.len() >= 24 && f.days.len() == 6);
    }
    #[test]
    #[ignore = "asks the internet"]
    fn the_service_knows_small_towns() {
        let all = towns("Springfield Illinois").unwrap();
        println!("{all:?}");
        assert!(all[0].name == "Springfield, Illinois" && (all[0].north, all[0].east) == (39.8, -89.6));
        assert_eq!(towns("Xqzzwv").unwrap(), []);
    }
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn what_is_taken_for_an_address() {
        let web = |s: &str| match Source::read(s) {
            Ok(Source::Web(a)) => a,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(web("  https://calendar.google.com/calendar/ical/a%40b/private-123/basic.ics "), "https://calendar.google.com/calendar/ical/a%40b/private-123/basic.ics");
        assert_eq!(web("webcal://p12-caldav.icloud.com/published/2/abc"), "https://p12-caldav.icloud.com/published/2/abc");
        assert_eq!(web("WEBCAL://Example.org/x.ics#frag"), "https://Example.org/x.ics");
        assert_eq!(web("https://outlook.live.com/owa/calendar/1/2/cid-3/calendar.ics"), "https://outlook.live.com/owa/calendar/1/2/cid-3/calendar.ics");
        for p in [r"C:\Users\x\holidays.ics", "C:/x.ics", r#""D:\a b\c.ics""#, r"\\server\share\x.ics"] {
            assert!(matches!(Source::read(p), Ok(Source::File(_))), "{p}");
        }
        for bad in [
            "",
            "example.org/x.ics",
            "http://example.org/x.ics",
            "ftp://x/y",
            "file:///c:/x.ics",
            "https://",
            "https://a b.org/",
            "https://user:pw@host.org/x",
            "https://host.org:0/x",
            "https://ho_st/é",
            "holidays.ics",
        ] {
            assert!(Source::read(bad).is_err(), "{bad}");
        }
        let secret = Source::read("https://calendar.google.com/private-SECRET/basic.ics").unwrap();
        assert_eq!(secret.shown(), "calendar.google.com");
        assert!(!format!("{secret:?}").contains("SECRET"));
        assert_eq!(Source::read(r"C:\Users\x\holidays.ics").unwrap().shown(), "holidays.ics");
        let u = trusted("https://h.example:8443/a?b=c%3D&d").unwrap();
        assert_eq!((u.host.as_str(), u.port, u.path.as_str()), ("h.example", 8443, "/a?b=c%3D&d"));
        assert_eq!(trusted("https://h.example?x").unwrap().path, "/?x");
    }

    /// A web server of a few lines on this computer, one answer to each path.
    fn serve(answers: Vec<(&'static str, String, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let at = base.clone();
        std::thread::spawn(move || {
            for mut c in listener.incoming().flatten() {
                let (mut head, mut b) = (vec![], [0; 1024]);
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match c.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => head.extend_from_slice(&b[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or_default();
                let found = answers.iter().find(|a| a.0 == path);
                let (status, extra, body) = match found {
                    Some((_, status, body)) => (status.replace("BASE", &at), "", body.as_slice()),
                    None => ("404 X".to_string(), "", &b"no"[..]),
                };
                let out = format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n", body.len());
                let _ = c.write_all(out.as_bytes()).and_then(|_| c.write_all(body));
            }
        });
        base
    }
    fn local(s: &str) -> Option<Url> {
        let rest = s.strip_prefix("http://127.0.0.1:")?;
        let (port, path) = rest.split_at(rest.find('/')?);
        Some(Url { secure: false, host: "127.0.0.1".into(), port: port.parse().ok()?, path: path.into() })
    }
    #[test]
    fn a_calendar_is_fetched_and_nothing_else_is_taken_for_one() {
        let calendar = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20270101\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n".to_vec();
        let base = serve(vec![
            ("/a.ics?key=1", "200 OK".into(), calendar.clone()),
            ("/moved", "302 Found\r\nLocation: BASE/a.ics?key=1".into(), vec![]),
            ("/here", "302 Found\r\nLocation: /a.ics?key=1".into(), vec![]),
            ("/away", "302 Found\r\nLocation: http://example.invalid/x".into(), vec![]),
            ("/signin", "200 OK".into(), b"<html>Please sign in</html>".to_vec()),
            ("/cut", "200 OK".into(), calendar[..60].to_vec()),
            ("/round", "302 Found\r\nLocation: BASE/round".into(), vec![]),
            ("/large", "200 OK".into(), vec![b'x'; MOST as usize + 1]),
        ]);
        let get = |p: &str| fetch_by(local, &format!("{base}{p}"));
        assert_eq!(get("/a.ics?key=1"), Ok(calendar.clone()));
        assert_eq!(get("/moved"), Ok(calendar));
        assert_eq!(get("/none"), Err(NOT_FOUND));
        assert_eq!(get("/signin"), Err(NOT_ONE));
        assert_eq!(get("/cut"), Err(NOT_ONE));
        for p in ["/away", "/round", "/large"] {
            assert_eq!(get(p), Err(NOT_REACHED), "{p}");
        }
        // Out of the tests only https is asked at all.
        assert_eq!(fetch(&format!("{base}/a.ics?key=1")), Err(NOT_REACHED));
    }
    /// The address is whatever somebody pasted, and the answer whatever a stranger's server sends.
    #[test]
    fn odd_addresses_are_refused_or_read_as_what_they_are() {
        assert_eq!(Source::read("http://example.org/x"), Err("Only https addresses"));
        assert_eq!(Source::read("HTTP://example.org/x"), Err("Only https addresses"));
        assert_eq!(Source::read(&format!("https://h.org/{}", "a".repeat(LONGEST))), Err("That is no calendar address"));
        for bad in [
            "https://h.org:65536/",
            "https://h.org:/",
            "https://:443/",
            "https://h.org:443:80/",
            "https://[::1]/",
            "https://h.org/a\r\nHost: x",
            "https://h.org/\"x",
            "C:\\",
            "webcal://",
        ] {
            assert!(Source::read(bad).is_err(), "{bad:?}");
        }
        // Nothing before the host passes for it, also not behind a question mark.
        assert!(trusted("https://google.com@evil.example/x").is_none());
        assert_eq!(trusted("https://evil.example?@google.com").map(|u| u.host), Some("evil.example".into()));
        assert_eq!(trusted("HTTPS://H.Example/A").map(|u| (u.host, u.path)), Some(("h.example".into(), "/A".into())));
        // What is kept is what was read, and an address that is none shows nothing.
        let file = Source::read(r#""C:\x\y.ics""#).unwrap();
        assert_eq!((file.kept(), format!("{file:?}").as_str()), (r"C:\x\y.ics", "File(y.ics)"));
        let web = Source::read("webcals://h.org/s?k=1").unwrap();
        assert_eq!(web.kept(), "https://h.org/s?k=1");
        assert_eq!(Source::Web("nonsense SECRET".into()).shown(), "");
    }
    #[test]
    fn a_long_calendar_must_begin_and_end_as_one() {
        let long = |head: &str, tail: &str| format!("{head}{}{tail}", "X-FILL:x\r\n".repeat(2000)).into_bytes();
        let base = serve(vec![
            ("/whole", "200 OK".into(), long("begin:vcalendar\r\n", "End:VCalendar\r\n")),
            ("/late", "200 OK".into(), long(&format!("{}BEGIN:VCALENDAR\r\n", " ".repeat(5000)), "END:VCALENDAR\r\n")),
            ("/trailed", "200 OK".into(), long("BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n", "")),
            ("/empty", "200 OK".into(), vec![]),
        ]);
        let get = |p: &str| fetch_by(local, &format!("{base}{p}")).map(|all| all.len());
        assert_eq!(get("/whole"), Ok(20_032));
        for p in ["/late", "/trailed", "/empty"] {
            assert_eq!(get(p), Err(NOT_ONE), "{p}");
        }
    }
}
