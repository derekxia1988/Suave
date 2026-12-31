//! The file the settings are kept in: a name and a value on every line. It is TOML, so that any editor knows it, and this reads as
//! much of TOML as somebody might write into such a file. A file that is not TOML says nothing at all, rather than half of something.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Words(String),
    Whole(i64),
    Broken(f64),
    Yes(bool),
    /// A list, a table, a date: nothing a setting could be.
    Other,
}

/// What stands in the file before its first `[table]`, by name. None: it is not TOML.
pub fn read(file: &str) -> Option<Vec<(String, Value)>> {
    let mut r = Reader(file.strip_prefix('\u{feff}').unwrap_or(file));
    let mut all: Vec<(String, Value)> = vec![];
    let mut seen = Seen::default();
    let mut table = Path::new();
    loop {
        r.blank()?;
        if r.0.is_empty() {
            return Some(all);
        }
        if r.eat("[") {
            let many = r.eat("[");
            table = r.name()?;
            if !r.eat("]") || many && !r.eat("]") || !seen.head(&table, many) {
                return None;
            }
            first(&mut all, &table[0]);
        } else {
            let name = r.name()?;
            if !r.eat("=") {
                return None;
            }
            r.spaces();
            let value = r.value(0)?;
            if !seen.value(&table, &name) {
                return None;
            }
            if table.is_empty() {
                match name.len() {
                    1 => all.push((name[0].clone(), value)),
                    _ => first(&mut all, &name[0]),
                }
            }
        }
        r.line_end()?;
    }
}
/// A name that stands for a table: it is told once.
fn first(all: &mut Vec<(String, Value)>, name: &str) {
    if !all.iter().any(|a| a.0 == name) {
        all.push((name.into(), Value::Other));
    }
}

type Path = Vec<String>;
/// What the names so far have made, so that none is made twice.
#[derive(Default)]
struct Seen {
    values: Vec<Path>,
    /// By `[name]`, by `[[name]]`, and by names with dots in them.
    tables: Vec<Path>,
    lists: Vec<Path>,
    dotted: Vec<Path>,
}
impl Seen {
    /// Is something with a value on the way to this, not counting itself?
    fn under_a_value(&self, path: &[String]) -> bool {
        self.values.iter().any(|v| v.len() < path.len() && path.starts_with(v))
    }
    fn head(&mut self, path: &Path, many: bool) -> bool {
        if self.under_a_value(path) || self.values.contains(path) || self.tables.contains(path) || self.dotted.contains(path) {
            return false;
        }
        if many {
            // What has something in it already is a table, unless it was a list from the start.
            let filled = [&self.values, &self.tables, &self.lists, &self.dotted].iter().any(|some| some.iter().any(|p| p.starts_with(path)));
            if filled && !self.lists.contains(path) {
                return false;
            }
            // What the one before it holds may be said again in this one.
            for some in [&mut self.values, &mut self.tables, &mut self.lists, &mut self.dotted] {
                some.retain(|p| p.len() <= path.len() || !p.starts_with(path));
            }
            self.lists.push(path.clone());
        } else if self.lists.contains(path) {
            return false;
        } else {
            self.tables.push(path.clone());
        }
        true
    }
    fn value(&mut self, table: &Path, name: &[String]) -> bool {
        let path: Path = table.iter().chain(name).cloned().collect();
        // Given before, or a table already, or inside something that has a value, or dotted into a table that has a head.
        let taken = [&self.values, &self.tables, &self.lists].iter().any(|some| some.iter().any(|p| p.starts_with(&path)));
        let reached = (table.len() + 1..path.len()).any(|n| [&self.tables, &self.lists].iter().any(|some| some.iter().any(|p| p[..] == path[..n])));
        if taken || self.dotted.contains(&path) || self.under_a_value(&path) || reached {
            return false;
        }
        self.dotted.extend((table.len() + 1..path.len()).map(|n| path[..n].to_vec()));
        self.values.push(path);
        true
    }
}

struct Reader<'a>(&'a str);

/// How deep lists may lie in lists.
const DEEP: u8 = 40;

impl<'a> Reader<'a> {
    fn eat(&mut self, what: &str) -> bool {
        let rest = self.0.strip_prefix(what);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }
    fn peek(&self) -> Option<char> {
        self.0.chars().next()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.0 = &self.0[c.len_utf8()..];
        Some(c)
    }
    fn while_(&mut self, fits: impl Fn(char) -> bool) -> &'a str {
        let end = self.0.find(|c| !fits(c)).unwrap_or(self.0.len());
        let (taken, rest) = self.0.split_at(end);
        self.0 = rest;
        taken
    }
    fn spaces(&mut self) {
        self.while_(|c| c == ' ' || c == '\t');
    }
    /// A comment, up to the end of its line.
    fn comment(&mut self) -> Option<()> {
        if self.eat("#") {
            self.while_(|c| c == '\t' || !c.is_control());
            // What is left has to be the end of the line.
            if !(self.0.is_empty() || self.0.starts_with('\n') || self.0.starts_with("\r\n")) {
                return None;
            }
        }
        Some(())
    }
    fn newline(&mut self) -> bool {
        self.eat("\n") || self.eat("\r\n")
    }
    /// Spaces, comments and empty lines.
    fn blank(&mut self) -> Option<()> {
        loop {
            self.spaces();
            self.comment()?;
            if !self.newline() {
                return Some(());
            }
        }
    }
    fn line_end(&mut self) -> Option<()> {
        self.spaces();
        self.comment()?;
        (self.newline() || self.0.is_empty()).then_some(())
    }
    /// A name, or several with dots between them; spaces around each.
    fn name(&mut self) -> Option<Vec<String>> {
        let mut all = vec![];
        loop {
            self.spaces();
            all.push(match self.peek()? {
                q @ ('"' | '\'') => {
                    self.next();
                    self.string(q, false)?
                }
                _ => {
                    let bare = self.while_(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                    (!bare.is_empty()).then(|| bare.to_string())?
                }
            });
            self.spaces();
            if !self.eat(".") {
                return Some(all);
            }
        }
    }
    fn value(&mut self, depth: u8) -> Option<Value> {
        if depth > DEEP {
            return None;
        }
        match self.peek()? {
            q @ ('"' | '\'') => {
                self.next();
                let many = if q == '"' { self.eat("\"\"") } else { self.eat("''") };
                self.string(q, many).map(Value::Words)
            }
            '[' => {
                self.next();
                loop {
                    self.blank()?;
                    if self.eat("]") {
                        return Some(Value::Other);
                    }
                    self.value(depth + 1)?;
                    self.blank()?;
                    if !self.eat(",") {
                        return self.eat("]").then_some(Value::Other);
                    }
                }
            }
            '{' => {
                self.next();
                let mut names: Vec<Vec<String>> = vec![];
                loop {
                    self.blank()?;
                    if self.eat("}") {
                        return Some(Value::Other);
                    }
                    let name = self.name()?;
                    self.blank()?;
                    if !self.eat("=") || names.iter().any(|n| n.starts_with(&name) || name.starts_with(n)) {
                        return None;
                    }
                    names.push(name);
                    self.blank()?;
                    self.value(depth + 1)?;
                    self.blank()?;
                    if !self.eat(",") {
                        return self.eat("}").then_some(Value::Other);
                    }
                }
            }
            _ => {
                let mut word = self.while_(|c| c.is_ascii_alphanumeric() || "+-_.:".contains(c));
                // A date and a time may have a space between them.
                if date(word) && self.0.starts_with(' ') && self.0[1..].starts_with(|c: char| c.is_ascii_digit()) {
                    self.next();
                    let time = self.while_(|c| c.is_ascii_alphanumeric() || "+-_.:".contains(c));
                    return clock(time).then_some(Value::Other);
                }
                match word {
                    "true" => Some(Value::Yes(true)),
                    "false" => Some(Value::Yes(false)),
                    _ => {
                        if date(word.get(..10).unwrap_or("")) {
                            let rest = &word[10..];
                            return (rest.is_empty() || rest.strip_prefix(['T', 't']).is_some_and(clock)).then_some(Value::Other);
                        }
                        // A time by itself is nowhere on earth.
                        if clock(word) && !word.contains(['Z', 'z', '+', '-']) {
                            return Some(Value::Other);
                        }
                        word = word.trim();
                        number(word)
                    }
                }
            }
        }
    }
    /// After the quote that opened it; `many`: after three, and it may run over lines.
    fn string(&mut self, q: char, many: bool) -> Option<String> {
        let mut s = String::new();
        if many {
            // A new line right at the start is not part of it.
            self.newline();
        }
        loop {
            let c = self.next()?;
            if c == q {
                if !many {
                    return Some(s);
                }
                // Three end it; one or two more before them belong to it.
                let mut n = 1;
                while n < 5 && self.peek() == Some(q) {
                    self.next();
                    n += 1;
                }
                if n >= 3 {
                    s.extend(std::iter::repeat_n(q, n - 3));
                    return Some(s);
                }
                s.extend(std::iter::repeat_n(q, n));
            } else if c == '\\' && q == '"' {
                let e = self.next()?;
                match e {
                    'b' => s.push('\u{8}'),
                    't' => s.push('\t'),
                    'n' => s.push('\n'),
                    'f' => s.push('\u{c}'),
                    'r' => s.push('\r'),
                    'e' => s.push('\u{1b}'),
                    '"' => s.push('"'),
                    '\\' => s.push('\\'),
                    'x' | 'u' | 'U' => {
                        let n = match e {
                            'x' => 2,
                            'u' => 4,
                            _ => 8,
                        };
                        let digits = self.0.get(..n).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
                        s.push(char::from_u32(u32::from_str_radix(digits, 16).ok()?)?);
                        self.0 = &self.0[n..];
                    }
                    // A backslash at the end of a line takes the break and the space that follows out of it.
                    ' ' | '\t' | '\r' | '\n' if many => {
                        let gap = self.while_(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n');
                        let lone = e == '\r' && !gap.starts_with('\n') || gap.replace("\r\n", "").contains('\r');
                        if e != '\n' && !gap.contains('\n') || lone {
                            return None;
                        }
                    }
                    _ => return None,
                }
            } else if c == '\t' || !c.is_control() {
                s.push(c);
            } else if many && c == '\n' {
                s.push(c);
            } else if !(many && c == '\r' && self.peek() == Some('\n')) {
                return None;
            }
        }
    }
}

/// Are these digits, with these other marks at these places?
fn shaped(s: &str, shape: &str) -> bool {
    s.len() == shape.len() && s.bytes().zip(shape.bytes()).all(|(a, b)| if b == b'0' { a.is_ascii_digit() } else { a == b })
}
fn date(s: &str) -> bool {
    let two = |at: usize| s.get(at..at + 2).and_then(|n| n.parse::<u8>().ok()).unwrap_or(0);
    shaped(s, "0000-00-00") && (1..=12).contains(&two(5)) && (1..=31).contains(&two(8))
}
/// A time of day, with or without seconds, parts of them, and where on earth.
fn clock(s: &str) -> bool {
    let (mut s, zone) = match s.find(['Z', 'z', '+', '-']) {
        Some(at) => s.split_at(at),
        None => (s, ""),
    };
    if let Some((whole, part)) = s.split_once('.') {
        if whole.len() != 8 || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        s = whole;
    }
    let under = |at: usize, most: u8| s.get(at..at + 2).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| n <= most);
    let time = (shaped(s, "00:00") || shaped(s, "00:00:00") && under(6, 60)) && under(0, 23) && under(3, 59);
    time && (zone.is_empty() || zone.eq_ignore_ascii_case("z") || shaped(&zone[1..], "00:00"))
}
fn number(word: &str) -> Option<Value> {
    let (sign, bare) = match word.strip_prefix(['+', '-']) {
        Some(rest) => (&word[..1], rest),
        None => ("", word),
    };
    if bare == "inf" || bare == "nan" {
        let v = if bare == "inf" { f64::INFINITY } else { f64::NAN };
        return Some(Value::Broken(if sign == "-" { -v } else { v }));
    }
    // Digits with single underscores between them.
    let digits = |s: &str, base: u32| {
        let ok = !s.is_empty() && !s.starts_with('_') && !s.ends_with('_') && !s.contains("__") && s.chars().all(|c| c == '_' || c.is_digit(base));
        ok.then(|| s.replace('_', ""))
    };
    for (mark, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(rest) = bare.strip_prefix(mark) {
            return (sign.is_empty()).then(|| digits(rest, base)).flatten().and_then(|d| i64::from_str_radix(&d, base).ok()).map(Value::Whole);
        }
    }
    let (rest, exponent) = match bare.find(['e', 'E']) {
        Some(at) => (&bare[..at], Some(&bare[at + 1..])),
        None => (bare, None),
    };
    let (whole, part) = match rest.split_once('.') {
        Some((w, p)) => (w, Some(p)),
        None => (rest, None),
    };
    let whole = digits(whole, 10).filter(|d| d == "0" || !d.starts_with('0'))?;
    if part.is_none() && exponent.is_none() {
        return format!("{sign}{whole}").parse().ok().map(Value::Whole);
    }
    let mut all = format!("{sign}{whole}");
    if let Some(p) = part {
        all = all + "." + &digits(p, 10)?;
    }
    if let Some(e) = exponent {
        let bare = e.strip_prefix(['+', '-']).unwrap_or(e);
        all = all + "e" + &e[..e.len() - bare.len()] + &digits(bare, 10)?;
    }
    all.parse().ok().filter(|v: &f64| v.is_finite()).map(Value::Broken)
}

/// Words as they stand in such a file.
pub fn words(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            c if c.is_control() => out += &format!("\\u{:04X}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// As the parser this one stands in for reads it: none, or the names before the first table with their values.
    fn peer(s: &str) -> Option<Vec<(String, Value)>> {
        let value = |v: &toml::Value| match v {
            toml::Value::String(s) => Value::Words(s.clone()),
            toml::Value::Integer(i) => Value::Whole(*i),
            toml::Value::Float(f) => Value::Broken(*f),
            toml::Value::Boolean(b) => Value::Yes(*b),
            _ => Value::Other,
        };
        s.parse::<toml::Table>().ok().map(|t| t.iter().map(|(k, v)| (k.clone(), value(v))).collect())
    }
    fn same(s: &str) {
        let mine = read(s).map(|mut a| {
            a.sort_by(|a, b| a.0.cmp(&b.0));
            a
        });
        // Not a number is equal to nothing, so they are compared as they are written.
        assert_eq!(format!("{mine:?}"), format!("{:?}", peer(s)), "{s:?}");
    }

    const LINES: &[&str] = &[
        "a = 1",
        "a = -17",
        "a = +1_000",
        "a = 0x1F",
        "a = 0o17",
        "a = 0b101",
        "a = 007",
        "a = 1__0",
        "a = 9223372036854775807",
        "a = 9223372036854775808",
        "a = 1.5",
        "a = -0.0",
        "a = 1e3",
        "a = 1E-7",
        "a = 1_0.2_5e+1",
        "a = 1.",
        "a = .5",
        "a = inf",
        "a = -inf",
        "a = nan",
        "a = +nan",
        "a = +-1",
        "a = 0.41999998688697815",
        "a = true",
        "a = false",
        "a = True",
        "a = yes",
        "a = glass",
        "a = 'glass'",
        "a = \"glass\"",
        "a=\"glass\"",
        "  a   =   'x y'   # why",
        "a = ''",
        "a = \"\"",
        "a = \"q\\\"uo\\\\te\\t\\n\\u00e9\\U0001F600\"",
        "a = \"\\q\"",
        "a = \"\\x41\"",
        "a = \"\\e\"",
        "a = \"open",
        "a = 'open",
        "a = \"x\" y",
        "a = 'a' 'b'",
        "a = \"tab\there\"",
        "a = \"bell\u{7}\"",
        "a = 'é€'",
        "a = \"\"\"two\nlines\"\"\"",
        "a = \"\"\"\nfirst\"\"\"",
        "a = \"\"\"x \\\n    y\"\"\"",
        "a = '''x\\y'''",
        "a = \"\"\"\"q\"\"\"\"",
        "a = \"\"\"open",
        "a = [1, 2]",
        "a = []",
        "a = [\n  1, # one\n  'two',\n]",
        "a = [1 2]",
        "a = [1",
        "a = {x = 1, y = 'z'}",
        "a = {}",
        "a = {x = 1, x = 2}",
        "a = 1979-05-27",
        "a = 07:32:00",
        "a = 1979-05-27T07:32:00Z",
        "a = 1979-05-27 07:32:00.5+02:00",
        "a = 1979-13-27",
        "a.b = 1",
        "a . b = 1",
        "a.b = 1\na.c = 2",
        "a = 1\na.b = 2",
        "\"a\" = 1",
        "'a b' = 1",
        "\"\" = 1",
        "= 1",
        "a =",
        "a",
        "a = = 3",
        "this is = = not toml",
        "[t]",
        "[t]\nb = 1",
        "[[t]]\nb = 1\n[[t]]\nb = 2",
        "[t.u]\n[t]",
        "[t]\n[t]",
        "a = 1\n[a]",
        "[a]\n[b]",
        "[ a . b ]",
        "[a",
        "[]",
        "b = 2",
        "b = 'two'",
        "a = 1\nb = 2",
        "a = 1 b = 2",
        "a = 1,",
        "# only a remark",
        "",
        "\t",
        "a = 1\r\nb = 2\r\n",
        "a = 1\rb = 2",
        "\u{feff}a = 1",
        "a = 1\u{0}",
        "\u{0}\u{1}",
        "material = \"glass\"\nmeters = false\nhue = 210\nown = \"https://example.org/?q=%s\"",
        "[a.b]",
        "[[a]]",
        "[a]\nb.c = 1",
        "[a.b.c]",
        "t.u.v = 1",
        "[[a.b]]",
        "[[t.u]]\nc = 1\n[t.u.d]",
        "[[t]]\n[t.a]",
        "[t.a]\nx = 1",
        "[[a]]\nb = 1\n[a.c]",
        "x.y.z = 1",
        "[x.y]",
    ];

    #[test]
    fn reads_what_the_full_parser_reads() {
        for a in LINES {
            same(a);
            // And one after the other, where one can spoil what follows.
            for b in LINES {
                same(&format!("{a}\n{b}"));
            }
        }
    }
    #[test]
    fn words_come_back_as_they_were() {
        for s in ["", "plain", "a \"quote\" and a \\", "line\nand\ttab\r", "é€\u{1F600}", "\u{0}\u{1f}\u{7f}\u{85}"] {
            let line = format!("own = {}", words(s));
            assert_eq!(read(&line), Some(vec![("own".into(), Value::Words(s.into()))]), "{line}");
            same(&line);
        }
    }
    #[test]
    fn reads_the_same_whatever_is_done_to_it() {
        let mut seed = 11u64;
        let mut n = |m: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % m
        };
        const BITS: &[&str] = &[
            "a",
            "b",
            ".",
            "=",
            " ",
            "\n",
            "\"",
            "'",
            "[",
            "]",
            "{",
            "}",
            ",",
            "#",
            "1",
            "0",
            "_",
            "-",
            "+",
            ":",
            "T",
            "Z",
            "\\",
            "\r",
            "\t",
            "x",
            "e",
            "true",
            "inf",
            "u",
            "\"\"\"",
            "'''",
            "1979-05-27",
            "07:32",
            " = ",
        ];
        for i in 0..40_000 {
            let mut s = if i % 2 == 0 { String::new() } else { format!("{}\n{}", LINES[n(LINES.len())], LINES[n(LINES.len())]) };
            for _ in 0..1 + n(if i % 2 == 0 { 14 } else { 3 }) {
                let pick = n(s.chars().count() + 1);
                let at = s.char_indices().nth(pick).map_or(s.len(), |c| c.0);
                if n(4) == 0 && at < s.len() {
                    s.remove(at);
                } else {
                    s.insert_str(at, BITS[n(BITS.len())]);
                }
            }
            same(&s);
        }
    }
    #[test]
    fn lists_in_lists_without_end_say_nothing() {
        let deep = |n: usize| format!("a = {}{}", "[".repeat(n), "]".repeat(n));
        assert!(read(&deep(30)).is_some());
        for n in [50, 100, 100_000] {
            assert_eq!(read(&deep(n)), None, "{n}");
            assert_eq!(read(&format!("a = {}", "{b = ".repeat(n))), None, "{n}");
        }
    }
}
