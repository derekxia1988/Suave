//! What somebody means by a few letters.
use std::net::{Ipv4Addr, Ipv6Addr};

/// How well a name answers what was typed; None if it does not. Higher is better, all scores are between 1 and 1000.
/// In this order: the whole name, the start of the name, starts of words, first letters of words ("vsc" finds "Visual Studio
/// Code"), somewhere inside, letters in order with small gaps ("ntpd" finds "Notepad"), one typing mistake in words of four or
/// more letters ("chrmoe"). Several words may come in any order. Case and accents do not matter ("cafe" finds "Café"). A shorter
/// name wins between equals. Called for a few hundred names on every letter: no allocation for names that do not match, if possible.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let q = Query::of(query)?;
    // Most names lack a letter of what was typed, and a look at the bytes tells before anything is built. One lacking
    // letter can still be a mistake, but only in a word of four.
    if name.is_ascii() {
        let has = name.bytes().fold(0, |m, b| m | BYTES[usize::from(b & 127)]);
        if q.has & !has != 0 && lacking(&q.c[..q.n], has) > (q.n >= 4) as usize {
            return None;
        }
    }
    let l = Letters::of(name);
    let all = &q.c[..q.n];
    let tier = if l.all() == all {
        return Some(1000);
    } else if l.all().starts_with(all) {
        8
    } else if q.words == 1 {
        l.tier(all)?
    } else if l.starts_word(all) {
        WORDS
    } else {
        // Each word for itself; the worst of them says how good the whole is.
        let (mut worst, mut from, mut mistakes) = (WORDS, 0, 0);
        for &end in &q.ends[..q.words] {
            let tier = l.tier(&q.c[from..end as usize])?;
            mistakes += (tier == MISTAKE) as usize;
            if mistakes > 1 {
                return None;
            }
            (worst, from) = (worst.min(tier), end as usize);
        }
        worst
    };
    // Each tier has a hundred places, and the shorter name stands higher in them.
    Some(tier * 100 + 99 - l.n.min(99) as i32)
}

/// Does the name begin with what was typed, or do words of it? Then it is what was meant, before anything that the same words
/// ask of Suave: an app called "Lock" or "Event Viewer" stays the first answer.
pub fn fits(query: &str, name: &str) -> bool {
    score(query, name).is_some_and(|s| s >= WORDS * 100)
}
/// A name as it is put in order: small letters without accents, so that an "É" stands by the "E".
pub fn folded(name: &str) -> String {
    name.chars().map(fold).collect()
}

const WORDS: i32 = 7;
const INITIALS: i32 = 6;
const INSIDE: i32 = 5;
const GAPS: i32 = 3;
const MISTAKE: i32 = 1;

/// Lower case and without accents: the Latin letters of Europe and Vietnam, the Greek accents and the Cyrillic yo.
pub(crate) fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    // The wide forms of East Asian keyboards are the same letters.
    if ('\u{FF01}'..='\u{FF5E}').contains(&c) {
        return char::from((c as u32 - 0xFEE0) as u8).to_ascii_lowercase();
    }
    let c = c.to_lowercase().next().unwrap_or(c);
    match c as u32 {
        0xE0..=0xE5 | 0x100..=0x105 | 0x1CD..=0x1CE | 0x1E00..=0x1E01 | 0x1E9A | 0x1EA0..=0x1EB7 => 'a',
        0x1E02..=0x1E07 => 'b',
        0xE7 | 0x106..=0x10D | 0x1E08..=0x1E09 => 'c',
        0xF0 | 0x10E..=0x111 | 0x1E0A..=0x1E13 => 'd',
        0xE8..=0xEB | 0x112..=0x11B | 0x1E14..=0x1E1D | 0x1EB8..=0x1EC7 => 'e',
        0x1E1E..=0x1E1F => 'f',
        0x11C..=0x123 | 0x1E20..=0x1E21 => 'g',
        0x124..=0x127 | 0x1E22..=0x1E2B | 0x1E96 => 'h',
        0xEC..=0xEF | 0x128..=0x131 | 0x1CF..=0x1D0 | 0x1E2C..=0x1E2F | 0x1EC8..=0x1ECB => 'i',
        0x134..=0x135 => 'j',
        0x136..=0x138 | 0x1E30..=0x1E35 => 'k',
        0x139..=0x142 | 0x1E36..=0x1E3D => 'l',
        0x1E3E..=0x1E43 => 'm',
        0xF1 | 0x143..=0x14B | 0x1E44..=0x1E4B => 'n',
        0xF2..=0xF6 | 0xF8 | 0x14C..=0x151 | 0x1A0..=0x1A1 | 0x1D1..=0x1D2 | 0x1E4C..=0x1E53 | 0x1ECC..=0x1EE3 => 'o',
        0x1E54..=0x1E57 => 'p',
        0x154..=0x159 | 0x1E58..=0x1E5F => 'r',
        0x15A..=0x161 | 0x17F | 0x218..=0x219 | 0x1E60..=0x1E69 | 0x1E9B => 's',
        0x162..=0x167 | 0x21A..=0x21B | 0x1E6A..=0x1E71 | 0x1E97 => 't',
        0xF9..=0xFC | 0x168..=0x173 | 0x1AF..=0x1B0 | 0x1D3..=0x1DC | 0x1E72..=0x1E7B | 0x1EE4..=0x1EF1 => 'u',
        0x1E7C..=0x1E7F => 'v',
        0x174..=0x175 | 0x1E80..=0x1E89 | 0x1E98 => 'w',
        0x1E8A..=0x1E8D => 'x',
        0xFD | 0xFF | 0x176..=0x178 | 0x1E8E..=0x1E8F | 0x1E99 | 0x1EF2..=0x1EF9 => 'y',
        0x179..=0x17E | 0x1E90..=0x1E95 => 'z',
        0x3AC => 'α',
        0x3AD => 'ε',
        0x3AE => 'η',
        0x390 | 0x3AF | 0x3CA => 'ι',
        0x3CC => 'ο',
        0x3B0 | 0x3CB | 0x3CD => 'υ',
        0x3CE => 'ω',
        0x3C2 => 'σ',
        0x451 => 'е',
        _ => c,
    }
}
/// What a character means for where words begin and end.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Upper,
    Lower,
    Digit,
    /// A letter of a script without capitals.
    Letter,
    /// Signs like + # & belong to names ("C++", "C#").
    Sign,
    /// Between words.
    Break,
    /// Not there at all for a search: apostrophes, accents that stand by themselves, and what is invisible.
    Silent,
}
fn kind(c: char) -> Kind {
    match c {
        'a'..='z' => Kind::Lower,
        'A'..='Z' => Kind::Upper,
        '0'..='9' => Kind::Digit,
        ' ' | '-' | '_' | '.' | ',' | ':' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '/' | '\\' | '|' | '"' => Kind::Break,
        '\'' => Kind::Silent,
        '\0'..='\x7F' if c.is_ascii_control() => Kind::Break,
        '\0'..='\x7F' => Kind::Sign,
        '’' | '‘' | 'ʼ' | '\u{AD}' | '\u{300}'..='\u{36F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' => {
            Kind::Silent
        }
        '“' | '”' | '«' | '»' | '–' | '—' | '·' | '•' | '®' | '™' | '©' => Kind::Break,
        c if c.is_whitespace() || c.is_control() => Kind::Break,
        c if c.is_uppercase() => Kind::Upper,
        c if c.is_lowercase() => Kind::Lower,
        c if c.is_numeric() => Kind::Digit,
        c if c.is_alphabetic() => Kind::Letter,
        _ => Kind::Sign,
    }
}
/// A letter as a bit: which ones a name has, at a glance. Each of a to z has its own; the rest share, which only makes
/// the glance less sharp.
const fn bit(c: char) -> u64 {
    let n = c as u32;
    1 << if c.is_ascii_lowercase() { n - 'a' as u32 } else { 26 + n % 38 }
}
/// The bit of every ASCII byte once it is folded, looked up because this is the hottest thing there is.
const BYTES: [u64; 128] = {
    let mut all = [0; 128];
    let mut b = 0u8;
    while b < 128 {
        all[b as usize] = bit(b.to_ascii_lowercase() as char);
        b += 1;
    }
    all
};

/// How many letters of `q` are not among these.
fn lacking(q: &[char], has: u64) -> usize {
    q.iter().filter(|c| bit(**c) & has == 0).count()
}

/// The most that is looked at of a name, and of a query. Both fit into the bits of a number.
const NAME: usize = 128;
const QUERY: usize = 63;

/// The letters of a name without what separates its words, and where the words begin.
struct Letters {
    c: [char; NAME],
    n: usize,
    starts: u128,
    has: u64,
}
impl Letters {
    fn of(name: &str) -> Letters {
        let mut l = Letters { c: ['\0'; NAME], n: 0, starts: 0, has: 0 };
        let (mut before, mut earlier) = (Kind::Break, Kind::Break);
        for c in name.chars() {
            let now = kind(c);
            match now {
                Kind::Silent => continue,
                Kind::Break => {
                    before = now;
                    continue;
                }
                _ if l.n == NAME => break,
                _ => {}
            }
            // Words also begin inside "PowerPoint", "OBSStudio" and "Win32".
            use Kind::{Break, Digit, Letter, Lower, Upper};
            if matches!((before, now), (Break, _) | (Lower, Upper) | (Upper | Lower | Letter, Digit) | (Digit, Upper | Lower | Letter)) {
                l.starts |= 1 << l.n;
            } else if now == Lower && before == Upper && earlier == Upper {
                // Only now is it clear that the capital before this one began a word.
                l.starts |= 1 << (l.n - 1);
            }
            let c = fold(c);
            l.c[l.n] = c;
            l.has |= bit(c);
            l.n += 1;
            (earlier, before) = (before, now);
        }
        l
    }
    fn all(&self) -> &[char] {
        &self.c[..self.n]
    }
    /// Where each word begins.
    fn words(&self) -> impl Iterator<Item = usize> {
        let mut left = self.starts;
        std::iter::from_fn(move || {
            let at = (left != 0).then(|| left.trailing_zeros() as usize)?;
            left &= left - 1;
            Some(at)
        })
    }
    /// How one word of the query is found, the best way first. The word is not empty.
    fn tier(&self, q: &[char]) -> Option<i32> {
        let missing = lacking(q, self.has);
        // With one letter missing only a mistake explains it.
        if missing == 0 {
            if self.starts_word(q) {
                return Some(WORDS);
            } else if self.initials(q) {
                return Some(INITIALS);
            } else if self.all().windows(q.len()).any(|w| w[0] == q[0] && w == q) {
                return Some(INSIDE);
            } else if self.gaps(q) {
                return Some(GAPS);
            }
        }
        (missing <= 1 && q.len() >= 4 && self.words().any(|at| one_off(q, &self.all()[at..]))).then_some(MISTAKE)
    }
    /// From the start of a word on, and on into the next ones: "visualstu".
    fn starts_word(&self, q: &[char]) -> bool {
        self.words().any(|at| self.all()[at..].starts_with(q))
    }
    /// Cut into beginnings of words, in their order, some left out: "vsc", "gchrome".
    fn initials(&self, q: &[char]) -> bool {
        // Bit i: the first i letters of the query are accounted for. Every word adds what it can to what was there before it.
        let mut reach = 1u64;
        let mut words = self.words().peekable();
        while let Some(at) = words.next() {
            let word = &self.c[at..words.peek().copied().unwrap_or(self.n)];
            let mut from = reach & ((1 << q.len()) - 1);
            while from != 0 {
                let i = from.trailing_zeros() as usize;
                from &= from - 1;
                for k in 0..q[i..].iter().zip(word).take_while(|(a, b)| a == b).count() {
                    reach |= 1 << (i + k + 1);
                }
            }
        }
        reach & (1 << q.len()) != 0
    }
    /// In order, at most three letters skipped at a time, the first one at the start of a word.
    fn gaps(&self, q: &[char]) -> bool {
        if q.len() < 3 {
            return false;
        }
        let places = |c: char| self.all().iter().rev().fold(0u128, |m, x| m << 1 | (*x == c) as u128);
        // Bit i: the query so far can end at letter i.
        let mut ends = places(q[0]) & self.starts;
        for &c in &q[1..] {
            if ends == 0 {
                return false;
            }
            ends = (ends << 1 | ends << 2 | ends << 3 | ends << 4) & places(c);
        }
        ends != 0
    }
}
/// Does `q` start `n` but for one letter that is wrong, missing, too many, or changed places with its neighbour?
fn one_off(q: &[char], n: &[char]) -> bool {
    let i = q.iter().zip(n).take_while(|(a, b)| a == b).count();
    if i == q.len() {
        return true;
    }
    let rest = |a: usize, b: usize| n.get(b..).is_some_and(|n| n.starts_with(&q[a..]));
    let swapped = i + 1 < q.len() && i + 1 < n.len() && q[i] == n[i + 1] && q[i + 1] == n[i] && rest(i + 2, i + 2);
    // A wrong first letter is rare and would let nearly anything through.
    swapped || i > 0 && (rest(i + 1, i + 1) || rest(i + 1, i) || rest(i, i + 1))
}

/// The letters of what was typed, and where each of its words ends.
struct Query {
    c: [char; QUERY],
    ends: [u8; QUERY],
    n: usize,
    words: usize,
    has: u64,
}
impl Query {
    /// None if there is nothing to look for, or far too much.
    fn of(typed: &str) -> Option<Query> {
        let mut q = Query { c: ['\0'; QUERY], ends: [0; QUERY], n: 0, words: 0, has: 0 };
        for word in typed.split_whitespace() {
            let from = q.n;
            for c in word.chars().filter(|c| !matches!(kind(*c), Kind::Break | Kind::Silent)) {
                let c = fold(c);
                *q.c.get_mut(q.n)? = c;
                q.has |= bit(c);
                q.n += 1;
            }
            if q.n > from {
                q.ends[q.words] = q.n as u8;
                q.words += 1;
            }
        }
        (q.n > 0).then_some(q)
    }
}

/// Endings of countries, the common ones of the others, and those that are far more often the ending of a file.
const COUNTRIES: &str = "ac ad ae af ag ai al am ao aq ar as at au aw ax az ba bb bd be bf bg bh bi bj bm bn bo br bs bt bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do dz ec ee eg er es et eu fi fj fk fm fo fr ga gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw gy hk hm hn hr ht hu id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky kz la lb lc li lk lr ls lt lu lv ly ma mc md me mg mh mk ml mm mn mo mp mq mr ms mt mu mv mw mx my mz na nc ne nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py qa re ro rs ru rw sa sb sc sd se sg sh si sk sl sm sn so sr ss st su sv sx sy sz tc td tf tg th tj tk tl tm tn to tr tt tv tw tz ua ug uk us uy uz va vc ve vg vi vn vu wf ws ye yt za zm zw рф";
const GENERIC: &str = "com org net edu gov mil int info biz name pro app dev xyz online site shop store blog tech cloud page art wiki news live club design space website fun today world agency studio digital media email link help guru games game icu top vip work zone life plus museum coop aero jobs mobi travel tel cat post asia google youtube new nyc london berlin tokyo paris africa academy software systems tools network solutions services company center team social chat video photo pics music film earth green eco bio wtf rocks ninja moe";
const FILES: &str = "am cc md ml mm pm ps py rs sh so";

/// The address, if this is one: "github.com", "https://x.y/z", "localhost:3000", "192.168.1.1". Not "3.5", not "readme.md", not
/// "e.g.". Without a scheme it gets https, or http for localhost and private addresses. Only http and https are ever returned.
pub fn address(q: &str) -> Option<String> {
    let q = q.trim();
    if q.len() > 2048 || q.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    // "://" names a scheme only if nothing of a path came before it.
    let (scheme, rest) = match q.split_once("://") {
        Some((s, rest)) if !s.contains(['/', '?', '#']) => {
            let s = ["http", "https"].into_iter().find(|ok| s.eq_ignore_ascii_case(ok))?;
            (Some(s), rest)
        }
        _ => (None, q),
    };
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    // A name before "@" goes with a scheme; without one this is a mail address.
    let at = match authority.rsplit_once('@') {
        Some((_, at)) if scheme.is_some() => at,
        Some(_) => return None,
        None => authority,
    };
    // The port follows the last colon, unless that one is inside the brackets of an IPv6 address.
    let (host, port) = match at.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (at, None),
    };
    // Also what keeps "mailto:" and "javascript:" out: what follows their colon is not a number.
    if port.is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().map_or(true, |p| p == 0)) {
        return None;
    }
    let local = site(host, scheme.is_some(), port.is_some(), !tail.is_empty())?;
    let mut out = format!("{}://", scheme.unwrap_or(if local { "http" } else { "https" }));
    for c in rest.chars() {
        // These have no business in an address, and a quote could end the argument a browser is started with.
        if "\"<>\\^`{|}".contains(c) {
            out.push_str(&encode(c.encode_utf8(&mut [0; 4])));
        } else {
            out.push(c);
        }
    }
    Some(out)
}
/// Is this a host, and one nearby (true) or somewhere out there (false)? `given`: a scheme was typed, so it surely is meant
/// as an address.
fn site(host: &str, given: bool, port: bool, path: bool) -> Option<bool> {
    if let Some(six) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        let a: Ipv6Addr = six.parse().ok()?;
        let first = a.segments()[0];
        return Some(a.is_loopback() || first & 0xFFC0 == 0xFE80 || first & 0xFE00 == 0xFC00);
    }
    if let Ok(a) = host.parse::<Ipv4Addr>() {
        return Some(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified());
    }
    let host = if given { host.strip_suffix('.').unwrap_or(host) } else { host };
    let fits = |l: &str| {
        let n = l.chars().count();
        (1..=63).contains(&n) && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '-' || given && c == '_')
    };
    if !host.split('.').all(fits) {
        return None;
    }
    let end = host.rsplit('.').next()?.to_lowercase();
    let dots = host.matches('.').count();
    if end == "localhost" || dots > 0 && ["local", "lan", "arpa"].contains(&end.as_str()) {
        return Some(true);
    }
    if given {
        return Some(false);
    }
    let word = end.chars().count() >= 2 && (end.chars().all(char::is_alphabetic) || end.starts_with("xn--"));
    if dots == 0 || !word {
        return None;
    }
    // A port or a leading "www" says enough; otherwise the ending has to be a real one.
    let www = dots > 1 && host.get(..4).is_some_and(|w| w.eq_ignore_ascii_case("www."));
    let listed = |list: &str| list.split(' ').any(|l| l == end);
    (port || www || (listed(COUNTRIES) || listed(GENERIC)) && (path || !listed(FILES))).then_some(false)
}
/// For the query part of an address (UTF-8, percent-encoded, space as %20).
pub fn encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.extend(['%', HEX[b as usize >> 4] as char, HEX[b as usize & 15] as char]);
        }
    }
    out
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn tier(q: &str, name: &str) -> i32 {
        score(q, name).map_or(0, |s| s / 100)
    }

    #[test]
    fn each_way_of_finding() {
        assert_eq!(score("Notepad", "notepad"), Some(1000));
        for (q, name, want) in [
            ("note", "Notepad", 8),
            ("visualstu", "Visual Studio Code", 8),
            ("7zip", "7-Zip File Manager", 8),
            ("code", "Visual Studio Code", 7),
            ("studio co", "Visual Studio Code", 7),
            ("point", "Microsoft PowerPoint", 7),
            ("powerpoint", "Microsoft PowerPoint", 7),
            ("32", "Win32 Tools", 7),
            ("studio", "OBSStudio", 7),
            ("vsc", "Visual Studio Code", 6),
            ("vsc", "Microsoft Visual Studio Code", 6),
            ("vc", "Visual Studio Code", 6),
            ("viscod", "Visual Studio Code", 6),
            ("gchrome", "Google Chrome", 6),
            ("ps", "PowerShell", 6),
            ("tepa", "Notepad", 5),
            ("sual", "Visual Studio Code", 5),
            ("ntpd", "Notepad", 3),
            ("stm", "Steam", 3),
            ("chrmoe", "Google Chrome", 1),
            ("chorme", "Chrome", 1),
            ("hcrome", "Chrome", 1),
            ("chrpme", "Chrome", 1),
            ("chroome", "Chrome", 1),
            ("expolrer", "File Explorer", 1),
            ("fierfox", "Firefox", 1),
        ] {
            assert_eq!(tier(q, name), want, "{q} in {name}: {:?}", score(q, name));
        }
    }
    #[test]
    fn what_is_not_found() {
        for (q, name) in [
            ("", "Notepad"),
            ("   ", "Notepad"),
            ("-", "7-Zip"),
            ("a", ""),
            ("xyz", "Notepad"),
            ("npd", "Calculator"),
            // Three letters are too few to forgive a mistake, and a wrong first letter is not forgiven.
            ("cmr", "Chrome"),
            ("zhrzme", "Chrome"),
            ("xaint", "Paint"),
            // Two mistakes, in one word or in two.
            ("chmroe", "Chrome"),
            ("gogole chorme", "Google Chrome"),
            // Every word has to be found.
            ("code banana", "Visual Studio Code"),
        ] {
            assert_eq!(score(q, name), None, "{q} in {name}");
        }
    }
    #[test]
    fn words_in_any_order() {
        assert_eq!(tier("code visual", "Visual Studio Code"), 7);
        assert_eq!(tier("chrome google", "Google Chrome"), 7);
        assert_eq!(tier("code vs", "Visual Studio Code"), 6);
        assert_eq!(tier("chorme google", "Google Chrome"), 1);
        assert_eq!(tier("manager file", "7-Zip File Manager"), 7);
    }
    #[test]
    fn case_accents_and_signs() {
        for (q, name) in [
            ("cafe", "Café"),
            ("CAFÉ", "cafe"),
            ("cafe", "Cafe\u{301}"),
            ("uber", "Über"),
            ("lodz", "Łódź"),
            ("tieng viet", "Tiếng Việt"),
            ("елка", "Ёлка"),
            ("αβγ", "ΆΒΓ"),
            ("ＡＢＣ", "abc"),
            ("assassins creed", "Assassin’s Creed"),
            ("c++", "C++"),
        ] {
            assert_eq!(score(q, name), Some(1000), "{q} in {name}");
        }
        assert_eq!(tier("c#", "C++"), 0);
        assert_eq!(tier("c++", "C"), 0);
        assert_eq!(tier("notepad", "Notepad++"), 8);
    }
    #[test]
    fn a_shorter_name_wins_between_equals_and_never_over_a_better_way() {
        assert!(score("note", "Notepad") > score("note", "Notepad Plus Plus"));
        assert!(score("code", "Code Blocks Very Long Name Indeed") > score("code", "VS Code"));
        let long = "a".repeat(5000);
        assert!(score("aaa", &long) > score("aaa", "xaaa"));
        assert_eq!(score(&"a".repeat(64), &long), None);
        assert!(score(&"a".repeat(63), &long).is_some());
        assert!(score(&"a ".repeat(63), "a").is_some());
    }
    #[test]
    fn nonsense_never_panics_and_scores_stay_in_range() {
        let bits = ["a", "A", "b", "1", " ", "-", "'", "é", "\u{301}", "İ", "ǅ", "ß", "ﬁ", "😀", "\u{200D}", "中", "\u{0}", "\u{FFFD}", "+", ".", "Ａ", "Σ"];
        let mut x = 0x1234_5678_9abc_def1u64;
        let mut roll = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        for _ in 0..30_000 {
            let mut some = |most: usize| (0..roll(most)).map(|_| bits[roll(bits.len())]).collect::<String>();
            let (q, name) = (some(12), some(200));
            if let Some(s) = score(&q, &name) {
                assert!((1..=1000).contains(&s), "{q:?} {name:?} {s}");
            }
            let _ = (address(&q), address(&name), encode(&name));
        }
    }
    #[test]
    fn the_glance_at_the_bytes_hides_nothing() {
        // The same name with a mark that is not ASCII takes the long way round, and must score alike.
        let names = ["Notepad", "Visual Studio Code", "7-Zip (x64)", "PowerShell ISE", "OBS Studio", "Q&A - z_y.x+w#v"];
        let queries = ["n", "np", "npx", "ntpd", "vsc", "vsx", "chrm", "notx", "notxx", "xotepad", "7z", "studio obs", "power shell", "q&a", "c++", "zyx", "w#v", "é", "stúdio"];
        for name in names {
            for q in queries {
                assert_eq!(score(q, name), score(q, &format!("{name}\u{AD}")), "{q} in {name}");
            }
        }
    }
    #[test]
    fn every_name_finds_itself_and_its_beginnings() {
        for name in ["Notepad", "Visual Studio Code", "7-Zip", "Café Ünicode", "PowerShell 7 (x64)", "Πρόγραμμα", "计算器", "OBS Studio"] {
            assert_eq!(score(name, name), Some(1000), "{name}");
            assert_eq!(score(&name.to_uppercase(), name), Some(1000), "{name}");
            for (i, _) in name.char_indices().skip(1) {
                assert!(score(&name[..i], name).is_some_and(|s| s >= 800), "{:?} in {name}", &name[..i]);
            }
        }
    }
    #[test]
    fn a_name_that_fits_and_the_order_of_names() {
        for (q, name) in
            [("lock", "Lock"), ("event viewer", "Event Viewer"), ("event v", "Event Viewer"), ("dark", "Darktable"), ("viewer", "Event Viewer"), ("to do", "Microsoft To Do")]
        {
            assert!(fits(q, name), "{q} {name}");
        }
        for (q, name) in [("lock", "Clock"), ("event dentist", "Event Viewer"), ("restart", "Paint"), ("vsc", "Visual Studio Code"), ("", "Lock")] {
            assert!(!fits(q, name), "{q} {name}");
        }
        let mut names = ["Zed", "\u{c9}diteur", "Excel", "\u{fc}ber", "Ubuntu"];
        names.sort_by_key(|n| folded(n));
        assert_eq!(names, ["\u{c9}diteur", "Excel", "\u{fc}ber", "Ubuntu", "Zed"]);
    }
    #[test]
    fn addresses() {
        for (typed, meant) in [
            ("github.com", "https://github.com"),
            ("  GitHub.com  ", "https://GitHub.com"),
            ("sub.domain.co.uk/a?b=c#d", "https://sub.domain.co.uk/a?b=c#d"),
            ("https://x.y/z", "https://x.y/z"),
            ("HTTP://Example.com", "http://Example.com"),
            ("http://intranet", "http://intranet"),
            ("https://user@host.com/", "https://user@host.com/"),
            ("http://my_box.:8080/a", "http://my_box.:8080/a"),
            ("localhost", "http://localhost"),
            ("localhost:3000", "http://localhost:3000"),
            ("localhost:3000/api", "http://localhost:3000/api"),
            ("app.localhost", "http://app.localhost"),
            ("printer.local", "http://printer.local"),
            ("127.0.0.1", "http://127.0.0.1"),
            ("192.168.1.1", "http://192.168.1.1"),
            ("10.0.0.5:8080/x", "http://10.0.0.5:8080/x"),
            ("172.31.255.1", "http://172.31.255.1"),
            ("172.32.0.1", "https://172.32.0.1"),
            ("8.8.8.8", "https://8.8.8.8"),
            ("[::1]:8000", "http://[::1]:8000"),
            ("[fd12::1]", "http://[fd12::1]"),
            ("[2001:db8::1]", "https://[2001:db8::1]"),
            ("www.example.org", "https://www.example.org"),
            ("server.corp:8443", "https://server.corp:8443"),
            ("münchen.de", "https://münchen.de"),
            ("example.ai", "https://example.ai"),
            ("bun.sh/docs", "https://bun.sh/docs"),
            ("x.com/search?q=a://b", "https://x.com/search?q=a://b"),
            ("a.com/\"><x", "https://a.com/%22%3E%3Cx"),
        ] {
            assert_eq!(address(typed).as_deref(), Some(meant), "{typed}");
        }
    }
    #[test]
    fn not_addresses() {
        for typed in [
            "",
            " ",
            "3.5",
            "1.2.3",
            "300.1.1.1",
            "1.2.3.4.5",
            "readme.md",
            "Main.RS",
            "setup.exe",
            "notes.txt",
            "photo.jpg",
            "src/main.rs",
            "e.g.",
            "e.g",
            "i.e.",
            "node.js",
            "hello",
            "hello world",
            "github .com",
            "a@b.com",
            "mailto:a@b.com",
            "javascript:alert(1)",
            "file:///c:/x",
            "ftp://x.com",
            "data:text/html,x",
            "vbscript://x",
            r"C:\Windows",
            r"\\server\share",
            "12:30",
            "std::fmt",
            "note:",
            "localhost:",
            "localhost:0",
            "localhost:99999",
            "http://",
            "https:///x",
            "https:github.com",
            ".com",
            "com.",
            "a..com",
            "-a.com",
            "a-.com",
            "and/or",
            "km/h",
            "what?",
            "#tag",
            "end.Then",
        ] {
            assert_eq!(address(typed), None, "{typed}");
        }
        assert_eq!(address(&format!("{}.com", "a".repeat(5000))), None);
        assert_eq!(address(&format!("{}.com", "a".repeat(64))), None);
    }
    #[test]
    fn encoding() {
        assert_eq!(encode("a b&c=d/é?#%+"), "a%20b%26c%3Dd%2F%C3%A9%3F%23%25%2B");
        assert_eq!(encode("AZaz09-._~"), "AZaz09-._~");
        assert_eq!(encode("😀\0"), "%F0%9F%98%80%00");
        assert_eq!(encode(""), "");
        let all: String = (0..3000).filter_map(char::from_u32).collect();
        let out = encode(&all);
        assert!(out.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~%".contains(&b)));
        // And it can be read back.
        let mut back = vec![];
        let mut b = out.bytes();
        while let Some(c) = b.next() {
            back.push(if c == b'%' { u8::from_str_radix(std::str::from_utf8(&[b.next().unwrap(), b.next().unwrap()]).unwrap(), 16).unwrap() } else { c });
        }
        assert_eq!(back, all.as_bytes());
    }
    #[test]
    fn every_accented_letter_counts_as_the_plain_one() {
        for (plain, accented) in [
            ('a', "àáâãäåāăąǎǍḁẚạảấầậặẠ"),
            ('b', "ḃḅḇ"),
            ('c', "çćĉċčḉÇ"),
            ('d', "ðďđḋḍḓ"),
            ('e', "èéêëēĕėęěḕẹếệÉ"),
            ('f', "ḟ"),
            ('g', "ĝğġģḡ"),
            ('h', "ĥħḣḫẖ"),
            ('i', "ìíîïĩīĭįıǐḭịỉ"),
            ('j', "ĵ"),
            ('k', "ķĸḱḵ"),
            ('l', "ĺļľŀłḷḽ"),
            ('m', "ḿṁṃ"),
            ('n', "ñńņňŋṅṋÑ"),
            ('o', "òóôõöøōőơǒṍọợØ"),
            ('p', "ṕṗ"),
            ('r', "ŕŗřṙṟ"),
            ('s', "śŝşšſșṡṩẛ"),
            ('t', "ţťŧțṫṱẗ"),
            ('u', "ùúûüũūŭůűųưǔǜṳụự"),
            ('v', "ṽṿ"),
            ('w', "ŵẁẉẘ"),
            ('x', "ẋẍ"),
            ('y', "ýÿŷẏẙỳỹŸ"),
            ('z', "źżžẑẕ"),
            ('α', "ά"),
            ('ε', "έ"),
            ('η', "ή"),
            ('ι', "ΐίϊ"),
            ('ο', "ό"),
            ('υ', "ΰϋύ"),
            ('ω', "ώ"),
            ('σ', "ς"),
            ('е', "ё"),
            ('a', "Ａａ"),
        ] {
            for c in accented.chars() {
                assert_eq!(score(&plain.to_string(), &c.to_string()), Some(1000), "{c} is not {plain}");
            }
        }
    }
    #[test]
    fn a_control_character_parts_words() {
        assert_eq!(tier("cf", "Cool\u{1}Files"), tier("cf", "Cool Files"));
        assert_eq!(tier("cf", "Cool\u{85}Files"), tier("cf", "Cool Files"));
    }
}
