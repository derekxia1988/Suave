//! What is known about a release of Suave apart from how it is fetched: its version, which addresses may be asked for it, the
//! checksum beside it, and what has changed.
use std::fmt;

/// Where the releases are. Every address that is asked first is built from this.
pub const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
/// github.com and the hosts it sends a file of a release on to. No other is ever asked.
const HOSTS: [&str; 3] = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"];

/// Compared as numbers: 0.10.0 is newer than 0.9.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub [u32; 3]);
impl Version {
    /// Three numbers with dots, and nothing around them.
    pub fn read(s: &str) -> Option<Version> {
        let mut parts = s.split('.');
        let mut n = [0; 3];
        for v in &mut n {
            let p = parts.next()?;
            if p.len() > 9 || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *v = p.parse().ok()?;
        }
        parts.next().is_none().then_some(Version(n))
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0[0], self.0[1], self.0[2])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// From the first slash on, with the question, if there is one.
    pub path: String,
}
/// Only https, only the hosts above, on the usual port, with nobody's name before the host. Anything unusual is refused rather
/// than understood.
pub fn trusted(s: &str) -> Option<Url> {
    if !s.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return None;
    }
    let rest = s.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = host.to_ascii_lowercase();
    if !HOSTS.contains(&host.as_str()) || !(path.is_empty() || path.starts_with('/')) || path.contains('#') {
        return None;
    }
    Some(Url { secure: true, host, port: 443, path: if path.is_empty() { "/".into() } else { path.into() } })
}

/// GitHub answers the question for the newest release by sending on to ".../releases/tag/v0.2.0". Anything else is no answer.
pub fn tag(location: &str, releases: &str) -> Option<Version> {
    let start = format!("{releases}/tag/v");
    let head = location.get(..start.len())?;
    head.eq_ignore_ascii_case(&start).then(|| Version::read(&location[start.len()..])).flatten()
}

/// The first word of 64 hex digits: "abc...  suave.exe", as the release writes it.
pub fn checksum(s: &str) -> Option<[u8; 32]> {
    let word = s.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let mut out = [0; 32];
    for (k, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&word[2 * k..2 * k + 2], 16).ok()?;
    }
    Some(out)
}

const MOST_NOTES: usize = 40;
const LONGEST_NOTE: usize = 160;

/// "## 0.2.0", also as "## [0.2.0] - 2027-01-01" or "## v0.2.0".
fn heading(line: &str) -> Option<Option<Version>> {
    let rest = line.strip_prefix("## ")?.trim_start_matches([' ', '[', 'v']);
    Some(Version::read(rest.split(|c: char| !c.is_ascii_digit() && c != '.').next().unwrap_or_default()))
}
/// Without the marks of Markdown, and without anything that could steer a console.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    // [words](address) keeps its words.
    while let Some((before, after)) = rest.split_once('[') {
        let link = after.split_once("](").and_then(|(words, more)| Some((words, more.split_once(')')?.1)));
        out += before;
        match link {
            Some((words, more)) => (out, rest) = (out + words, more),
            None => (out, rest) = (out + "[", after),
        }
    }
    out += rest;
    let out: String = out.chars().filter(|c| !c.is_control() && !matches!(c, '`' | '*' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    out.trim().chars().take(LONGEST_NOTE).collect()
}
/// What CHANGELOG.md says about the versions after `from` up to `to`, one line for each thing, the newest version first. A
/// version that has only sentences gives those.
pub fn notes(changelog: &str, from: Version, to: Version) -> Vec<String> {
    let mut all: Vec<(Version, Vec<String>, Vec<String>)> = vec![];
    let (mut inside, mut open) = (false, false);
    for line in changelog.lines() {
        if let Some(v) = heading(line) {
            inside = v.is_some_and(|v| v > from && v <= to);
            open = false;
            if let (true, Some(v)) = (inside, v) {
                all.push((v, vec![], vec![]));
            }
            continue;
        }
        let Some((_, things, said)) = all.last_mut().filter(|_| inside) else { continue };
        let text = line.trim();
        if let Some(thing) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
            things.push(thing.to_owned());
            open = true;
        } else if text.is_empty() || text.starts_with('#') {
            open = false;
        } else if open && line.starts_with([' ', '\t']) {
            // The same thing goes on in the next line.
            if let Some(last) = things.last_mut() {
                last.push(' ');
                last.push_str(text);
            }
        } else {
            said.push(text.to_owned());
        }
    }
    all.sort_by_key(|s| std::cmp::Reverse(s.0));
    let lines = all.into_iter().flat_map(|(_, things, said)| if things.is_empty() { said } else { things });
    lines.map(|l| plain(&l)).filter(|l| !l.is_empty()).take(MOST_NOTES).collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn v(s: &str) -> Version {
        Version::read(s).unwrap()
    }
    #[test]
    fn versions_are_numbers() {
        assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.99") && v("0.2.0") == v("0.2.0") && v("0.2.1") > v("0.2.0"));
        assert_eq!(v("12.0.305").to_string(), "12.0.305");
        for bad in ["", "1", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-beta", "1.2. 3", "1..3", "+1.2.3", "1.2.-3", "4294967296.0.0", "../..", "1.2.3/"] {
            assert_eq!(Version::read(bad), None, "{bad}");
        }
    }
    #[test]
    fn both_scripts_get_the_same_releases_as_the_updater() {
        assert!(include_str!("../../install.ps1").contains(&format!("$releases = '{RELEASES}'")));
        assert!(include_str!("../../uninstall.ps1").contains(&format!("$source = '{RELEASES}/latest/download'")));
    }
    #[test]
    fn only_the_known_hosts_and_only_by_https() {
        let u = trusted(&format!("{RELEASES}/latest")).unwrap();
        assert_eq!((u.secure, u.host.as_str(), u.port, u.path.as_str()), (true, "github.com", 443, "/derekxia1988/Suave/releases/latest"));
        assert_eq!(trusted("https://release-assets.githubusercontent.com/a/b?sig=x%3D&se=1").unwrap().path, "/a/b?sig=x%3D&se=1");
        assert_eq!(trusted("https://Objects.GitHubUserContent.com").unwrap().path, "/");
        for bad in [
            "http://github.com/x",
            "HTTPS://github.com/x",
            "https://github.com.evil.example/x",
            "https://evil.example/github.com",
            "https://github.com@evil.example/x",
            "https://user@github.com/x",
            "https://github.com:8443/x",
            "https://github.com:443/x",
            "https://github.com./x",
            "https://api.github.com/x",
            "https://raw.githubusercontent.com/x",
            "https://githubusercontent.com/x",
            "https://github.com\\@evil.example/x",
            "https://github.com/a b",
            "https://github.com/a\r\nHost: evil",
            "https://github.com/x#y",
            "https://github.com?x",
            "https://gíthub.com/x",
            "//github.com/x",
            "/relative",
            "",
        ] {
            assert_eq!(trusted(bad), None, "{bad}");
        }
    }
    #[test]
    fn the_newest_is_read_from_where_github_sends_us() {
        let base = RELEASES;
        assert_eq!(tag("https://github.com/derekxia1988/Suave/releases/tag/v0.2.0", base), Some(v("0.2.0")));
        assert_eq!(tag("https://github.com/DerekXia1988/suave/releases/tag/v10.0.1", base), Some(v("10.0.1")));
        for bad in [
            "https://github.com/VoxDroid/Suave/releases/tag/v9.9.9",
            "https://evil.example/derekxia1988/Suave/releases/tag/v9.9.9",
            "https://github.com/derekxia1988/Suave/releases",
            "https://github.com/derekxia1988/Suave/releases/tag/0.2.0",
            "https://github.com/derekxia1988/Suave/releases/tag/v0.2.0-beta",
            "https://github.com/derekxia1988/Suave/releases/tag/v0.2.0/../x",
            "",
        ] {
            assert_eq!(tag(bad, base), None, "{bad}");
        }
    }
    #[test]
    fn a_checksum_is_sixty_four_hex_digits() {
        let hex = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let sum = checksum(&format!("{hex}  suave.exe\n")).unwrap();
        assert_eq!((sum[0], sum[1], sum[31]), (0xba, 0x78, 0xad));
        assert_eq!(checksum(&hex.to_uppercase()), Some(sum));
        assert_eq!(checksum(&format!("SHA256 (suave.exe) = {hex}")), Some(sum));
        for bad in ["", "not found", &hex[1..], &format!("{hex}0"), &"g".repeat(64)] {
            assert_eq!(checksum(bad), None, "{bad}");
        }
    }
    const LOG: &str = "# Changes\n\n## 0.3.0\n\n- A list of all `shortcuts`.\n- Lighter, see [the design](docs/DESIGN.md)\n  in **two** lines.\n\n### Fixed\n\n* The dock.\n\n\
                       ## [0.2.0] - 2027-01-01\n\nSmall things.\n\n## v0.1.0\n\nThe first one.\n";
    #[test]
    fn what_has_changed_since() {
        let all = ["A list of all shortcuts.", "Lighter, see the design in two lines.", "The dock.", "Small things."];
        assert_eq!(notes(LOG, v("0.1.0"), v("0.3.0")), all);
        assert_eq!(notes(LOG, v("0.2.0"), v("0.3.0")), all[..3]);
        assert_eq!(notes(LOG, v("0.1.0"), v("0.2.0")), ["Small things."]);
        assert_eq!(notes(LOG, v("0.0.1"), v("0.1.0")), ["The first one."]);
        assert!(notes(LOG, v("0.3.0"), v("0.3.0")).is_empty() && notes("", v("0.1.0"), v("0.2.0")).is_empty());
    }
    #[test]
    fn notes_cannot_steer_a_console_or_grow_without_end() {
        let odd = format!("## 0.2.0\n- a\u{1b}[31mred\u{7}\u{202e} [b\n- {}\n{}", "x".repeat(1000), "- y\n".repeat(100));
        let n = notes(&odd, v("0.1.0"), v("0.2.0"));
        assert_eq!(n[0], "a[31mred [b");
        assert_eq!((n[1].len(), n.len()), (LONGEST_NOTE, MOST_NOTES));
    }
    /// Whatever the answers and the list of changes say, however they got spoilt: nothing falls, and what is let through is what may be.
    #[test]
    fn spoilt_answers_about_versions_are_read_or_refused() {
        use crate::base::chaos::Dice;
        let good = [
            "https://github.com/VoxDroid/Suave/releases/tag/v0.9.0",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1/2?sp=r&sig=a%2Fb",
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08  suave.exe\r\n",
            "# Changes\n\n## [0.9.0] - 2027-01-01\n\n- [Tiles](https://example.org) keep their **share**.\n  Also after a restart.\n\n## 0.8.0\n\nA sentence.\n",
        ];
        let mut d = Dice::new(9);
        for round in 0..6000 {
            let text = String::from_utf8_lossy(&d.spoilt(good[round % good.len()].as_bytes())).into_owned();
            if let Some(u) = trusted(&text) {
                assert!(HOSTS.contains(&u.host.as_str()) && u.secure && u.port == 443 && u.path.starts_with('/'), "{text:?} gave {u:?}");
                assert!(text.to_ascii_lowercase().starts_with(&format!("https://{}", u.host)), "{text:?} gave {u:?}");
            }
            if let Some(v) = tag(&text, RELEASES) {
                assert!(text.ends_with(&v.to_string()) || text.contains('0'), "{text:?} gave {v}");
            }
            if let Some(sum) = checksum(&text) {
                let hex: String = sum.iter().map(|b| format!("{b:02x}")).collect();
                assert!(text.to_ascii_lowercase().contains(&hex), "{text:?}");
            }
            let all = notes(&text, Version([0, 0, 0]), Version([u32::MAX, 0, 0]));
            assert!(all.len() <= MOST_NOTES && all.iter().all(|l| !l.is_empty() && l.chars().count() <= LONGEST_NOTE && !l.chars().any(char::is_control)), "{all:?}");
        }
    }
}
