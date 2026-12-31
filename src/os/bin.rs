//! The Recycle Bin of all drives: how much is in it, and its being emptied. Both can take a while, so neither on the thread that
//! draws.
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

/// Where Explorer shows it.
pub const PLACE: &str = "shell:RecycleBinFolder";
/// Under what its two icons are asked for.
pub const EMPTY_ICON: &str = "\u{3}bin";
pub const FULL_ICON: &str = "\u{3}bin-full";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub items: u64,
    pub bytes: u64,
}

/// What is in it, or nothing if Windows does not say.
pub fn query() -> Option<State> {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut i) }.ok()?;
    let (items, bytes) = (i.i64NumItems, i.i64Size);
    Some(State { items: items.max(0) as u64, bytes: bytes.max(0) as u64 })
}

/// As Explorer writes a size, to three figures at most.
pub fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 999.5 && unit + 1 < UNITS.len() {
        v /= 1024.0;
        unit += 1;
    }
    let digits = if v >= 99.95 {
        0
    } else if v >= 9.995 {
        1
    } else {
        2
    };
    let text = format!("{v:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    format!("{text} {}", UNITS[unit])
}
/// What is asked before it is emptied.
pub fn question(s: State) -> String {
    let things = if s.items == 1 { "thing" } else { "things" };
    format!("Delete {} {things} ({}) for good?", s.items, size_words(s.bytes))
}
/// How much is in it.
pub fn words(s: State) -> String {
    match s.items {
        0 => "Nothing in it".into(),
        1 => format!("1 thing, {}", size_words(s.bytes)),
        n => format!("{n} things, {}", size_words(s.bytes)),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn sizes_are_written_to_three_figures() {
        for (bytes, words) in [
            (0, "0 bytes"),
            (999, "999 bytes"),
            (1024, "1 KB"),
            (1536, "1.5 KB"),
            (10 * 1024 + 100, "10.1 KB"),
            (512 * 1024, "512 KB"),
            (1023 * 1024, "1 MB"),
            (3_600_000, "3.43 MB"),
            (5 << 30, "5 GB"),
            (u64::MAX, "16777216 TB"),
        ] {
            assert_eq!(size_words(bytes), words, "{bytes}");
        }
    }
    #[test]
    fn what_is_in_it_is_said_in_words() {
        assert_eq!(words(State::default()), "Nothing in it");
        assert_eq!(words(State { items: 1, bytes: 2048 }), "1 thing, 2 KB");
        assert_eq!(words(State { items: 12, bytes: 3 << 20 }), "12 things, 3 MB");
        assert_eq!(question(State { items: 12, bytes: 3 << 20 }), "Delete 12 things (3 MB) for good?");
        assert_eq!(question(State { items: 1, bytes: 10 }), "Delete 1 thing (10 bytes) for good?");
    }
}
