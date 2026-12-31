//! Why Suave has fallen, written down for whoever looks for the reason: the guard says with what it ended, and what a panic has to say comes just
//! before that. One short line each in `falls.txt`, the last forty, and never sent anywhere.
use std::path::{Path, PathBuf};

const KEPT: usize = 40;
const LONGEST: usize = 300;

pub fn place() -> PathBuf {
    super::home().join("falls.txt")
}
/// Write one more line, with the time and the version before it.
pub fn note(what: &str) {
    add(&place(), &line(super::now(), what));
}
fn line(now: i64, what: &str) -> String {
    let (day, secs) = (crate::base::date::Date::of(now), now.rem_euclid(86_400));
    let what: String = what.chars().map(|c| if c.is_control() { ' ' } else { c }).take(LONGEST).collect();
    format!("{}-{:02}-{:02} {:02}:{:02}:{:02}  {}  {what}", day.y, day.m, day.d, secs / 3600, secs / 60 % 60, secs % 60, env!("CARGO_PKG_VERSION"))
}
fn add(file: &Path, line: &str) {
    let old = std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut all: Vec<&str> = old.lines().filter(|l| !l.trim().is_empty()).collect();
    all.push(line);
    let text = all[all.len().saturating_sub(KEPT)..].join("\n") + "\n";
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(file)).and_then(|()| std::fs::write(file, text));
}
/// What an end is called, for those numbers that say something.
pub fn named(code: u32) -> String {
    let word = match code {
        0 => "ended by itself",
        1 | u32::MAX => "ended by another program",
        3 => "could not start",
        0xC000_0005 => "access violation",
        0xC000_0409 => "panic or a damaged stack",
        0xC000_00FD => "out of stack",
        0xC000_0374 => "damaged heap",
        0xC000_0017 | 0xC000_012D => "out of memory",
        _ => "ended",
    };
    format!("{word} (0x{code:08X})")
}
/// Before a panic ends this process, it is written down where it was.
pub fn listen() {
    std::panic::set_hook(Box::new(|p| {
        let at = p.location().map_or_else(String::new, |l| format!("{}:{}: ", l.file(), l.line()));
        let what = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.payload().downcast_ref::<String>().cloned());
        let who = std::thread::current().name().unwrap_or("a thread").to_owned();
        note(&format!("panic in {who} at {at}{}", what.unwrap_or_default()));
    }));
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_last_ones_are_kept_a_line_each() {
        let dir = std::env::temp_dir().join(format!("suave-test-falls-{}", std::process::id()));
        let file = dir.join("falls.txt");
        for k in 0..60 {
            add(&file, &line(1_798_588_837 + k, &format!("number {k}\nand\tmore")));
        }
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), KEPT);
        assert!(text.ends_with("number 59 and more\n"), "{text}");
        assert!(text.lines().last().unwrap().starts_with("2026-12-30 00:01:36  "), "{text}");
        assert!(line(0, &"x".repeat(5000)).len() < LONGEST + 40);
        // Whatever stands in it, it goes on.
        std::fs::write(&file, b"\xff\xfe\n\n\n").unwrap();
        add(&file, "next");
        assert!(std::fs::read(&file).unwrap().ends_with(b"\nnext\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn an_end_has_a_name() {
        assert_eq!(named(0xC000_0005), "access violation (0xC0000005)");
        assert_eq!((named(15), named(u32::MAX)), ("ended (0x0000000F)".into(), "ended by another program (0xFFFFFFFF)".into()));
    }
}
