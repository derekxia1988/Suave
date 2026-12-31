//! Where the card of Quick Look stands, how large it is, and what it makes of the beginning of a file of words. Nothing here asks
//! Windows.
use super::date::{clock, Date, MONTHS};
use super::rect::{rect, Rect};

/// Air around what is on the card, and the room for the two lines about the file below it.
pub const PAD: f32 = 18.0;
pub const FOOT: f32 = 58.0;
/// A line of a file of words.
pub const LINE: f32 = 18.0;
/// The largest card there is.
const MOST: (f32, f32) = (640.0, 600.0);
/// Narrower, and the line about the file has no room.
const NARROW: f32 = 424.0;
/// Between the card and what it keeps clear of.
const APART: f32 = 12.0;
/// Smaller than this much of what was wanted, a card beside is no use, and it lies over what it would have kept clear of.
const WORTH: f32 = 0.7;

/// What there is to show of a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A picture of so many pixels.
    Picture(u32, u32),
    /// So many lines of words.
    Words(usize),
    /// Only its icon: nothing else is known, or nothing yet.
    Icon,
}

/// How large a card for this would be.
pub fn size(kind: Kind) -> (f32, f32) {
    let around = 2.0 * PAD;
    let (most_w, most_h) = (MOST.0 - around, MOST.1 - around - FOOT);
    let (w, h) = match kind {
        Kind::Picture(w, h) if w > 0 && h > 0 => {
            // As large as it is, at most, but not so small that its name has no room.
            let k = (most_w / w as f32).min(most_h / h as f32).min(1.0);
            ((w as f32 * k).max(NARROW), (h as f32 * k).max(220.0))
        }
        Kind::Words(n) => (520.0, (n as f32 * LINE).clamp(120.0, most_h)),
        _ => (NARROW, 190.0),
    };
    ((w + around).round(), (h + around + FOOT).round())
}

/// Where a card of this size stands within `free`: beside `avoid` if there is room, above it first; else over it, in the middle.
/// Smaller than wanted where there is less room.
pub fn place(free: Rect, avoid: Rect, want: (f32, f32)) -> Rect {
    let above = rect(free.x, free.y, free.w, avoid.y - APART - free.y);
    let right = rect(avoid.right() + APART, free.y, free.right() - avoid.right() - APART, free.h);
    let left = rect(free.x, free.y, avoid.x - APART - free.x, free.h);
    let below = rect(free.x, avoid.bottom() + APART, free.w, free.bottom() - avoid.bottom() - APART);
    let fits = |r: Rect| (r.w / want.0).min(r.h / want.1).clamp(0.0, 1.0);
    let mut best = (free, 0.0);
    for region in [above, right, left, below] {
        let k = fits(region);
        if k > best.1 {
            best = (region, k);
        }
    }
    let (region, k) = if best.1 >= WORTH { best } else { (free, fits(free)) };
    let (w, h) = ((want.0 * k).round(), (want.1 * k).round());
    // Level with what it keeps clear of, as far as the room lets it.
    let along = |at: f32, from: f32, long: f32, size: f32| (at - size / 2.0).clamp(from, (from + long - size).max(from)).round();
    rect(along(avoid.cx(), region.x, region.w, w), along(avoid.cy(), region.y, region.h, h), w, h)
}

/// The largest box of this shape within `area`, in its middle. Never larger than the picture itself.
pub fn fitted(w: u32, h: u32, area: Rect) -> Rect {
    if w == 0 || h == 0 {
        return area;
    }
    let k = (area.w / w as f32).min(area.h / h as f32).min(1.0);
    area.centred((w as f32 * k).round(), (h as f32 * k).round())
}

/// No more than these many lines of no more than these many letters.
const LINES: usize = 40;
const LETTERS: usize = 110;

/// The first lines of a file, or nothing if it does not hold words. `cut`: there is more of the file than these bytes.
pub fn words(bytes: &[u8], cut: bool) -> Option<Vec<String>> {
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let wide: Vec<u16> = rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            String::from_utf16_lossy(&wide)
        }
        _ => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            match std::str::from_utf8(bytes) {
                Ok(s) => s.to_owned(),
                // A letter that was cut in two at the end is no fault.
                Err(e) if cut && e.error_len().is_none() => String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned(),
                Err(_) => return None,
            }
        }
    };
    let odd = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}');
    if text.chars().any(odd) {
        return None;
    }
    let line = |l: &str| l.trim_end().replace('\t', "    ").chars().take(LETTERS).collect::<String>();
    let mut all: Vec<String> = text.lines().take(LINES).map(line).collect();
    while all.last().is_some_and(String::is_empty) {
        all.pop();
    }
    (!all.is_empty()).then_some(all)
}

/// When a file was written, said as one would: `then` and `now` as the clock on the wall counts them.
pub fn when(then: i64, now: i64, h24: bool) -> String {
    let (day, today) = (Date::of(then), Date::of(now));
    match today.number() - day.number() {
        0 => format!("Today, {}", clock(then, h24)),
        1 => format!("Yesterday, {}", clock(then, h24)),
        _ => format!("{} {} {}", day.d, &MONTHS[(day.m as usize).clamp(1, 12) - 1][..3], day.y),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn within(free: Rect, r: Rect) -> bool {
        r.x >= free.x - 0.5 && r.y >= free.y - 0.5 && r.right() <= free.right() + 0.5 && r.bottom() <= free.bottom() + 0.5
    }
    #[test]
    fn a_card_is_as_large_as_what_it_shows_needs() {
        assert_eq!(size(Kind::Picture(4000, 3000)), (640.0, 547.0));
        assert_eq!(size(Kind::Picture(100, 100)), (460.0, 314.0));
        assert!(size(Kind::Picture(9000, 100)).0 <= MOST.0 && size(Kind::Picture(100, 9000)).1 <= MOST.1);
        assert_eq!(size(Kind::Picture(0, 0)), size(Kind::Icon));
        assert!(size(Kind::Words(1)).1 < size(Kind::Words(20)).1 && size(Kind::Words(4000)).1 == MOST.1);
    }
    #[test]
    fn it_stands_beside_what_it_keeps_clear_of_where_there_is_room() {
        let free = rect(12.0, 52.0, 1896.0, 1016.0);
        // The search, low in the middle: the card above it.
        let search = rect(660.0, 640.0, 600.0, 428.0);
        let r = place(free, search, (640.0, 547.0));
        assert!(within(free, r) && r.bottom() <= search.y && r.cx() == search.cx(), "{r:?}");
        // A fan at the right: the card to the right of it if it fits, or to the left.
        let fan = rect(1500.0, 300.0, 380.0, 700.0);
        let r = place(free, fan, (640.0, 547.0));
        assert!(within(free, r) && (r.right() <= fan.x || r.bottom() <= fan.y), "{r:?}");
        // A tall search on a small screen leaves no room beside it: the card lies over it, whole and in sight.
        let free = rect(12.0, 52.0, 1256.0, 656.0);
        let search = rect(340.0, 100.0, 600.0, 608.0);
        let r = place(free, search, (640.0, 600.0));
        assert!(within(free, r) && r.w >= 640.0 * WORTH, "{r:?}");
        // Whatever is asked, it stays on the screen.
        for avoid in [rect(0.0, 0.0, 1280.0, 720.0), rect(600.0, 300.0, 10.0, 10.0), rect(-50.0, 700.0, 100.0, 100.0)] {
            for want in [(340.0, 290.0), (640.0, 600.0), (3000.0, 2000.0)] {
                assert!(within(free, place(free, avoid, want)), "{avoid:?} {want:?} {:?}", place(free, avoid, want));
            }
        }
    }
    #[test]
    fn a_picture_keeps_its_shape_and_is_never_blown_up() {
        let area = rect(0.0, 0.0, 600.0, 400.0);
        assert_eq!(fitted(1200, 400, area), rect(0.0, 100.0, 600.0, 200.0));
        assert_eq!(fitted(100, 50, area), rect(250.0, 175.0, 100.0, 50.0));
        assert_eq!(fitted(0, 50, area), area);
    }
    #[test]
    fn words_are_told_from_other_bytes() {
        assert_eq!(words(b"one\r\ntwo\tthree  \n\n\n", false), Some(vec!["one".into(), "two    three".into()]));
        assert_eq!(words(&[0xEF, 0xBB, 0xBF, b'a'], false), Some(vec!["a".into()]));
        assert_eq!(words(&[0xFF, 0xFE, b'h', 0, b'i', 0], false), Some(vec!["hi".into()]));
        // A letter cut in two at the end of what was read is left out; in the middle it is not words.
        assert_eq!(words(&[b'a', 0xC3], true), Some(vec!["a".into()]));
        for bytes in [&b""[..], b"\n\n", b"a\0b", b"MZ\x90\x00\x03", &[b'a', 0xC3, b'b'], &[b'a', 0xC3]] {
            assert_eq!(words(bytes, false), None, "{bytes:?}");
        }
        let long = "x\n".repeat(100) + &"y".repeat(500);
        assert_eq!(words(long.as_bytes(), false).map(|l| l.len()), Some(LINES));
        assert_eq!(words("z".repeat(500).as_bytes(), false).map(|l| l[0].len()), Some(LETTERS));
    }
    #[test]
    fn the_day_is_said_as_one_would() {
        let now = Date::new(2026, 12, 30).map(|d| d.number() * 86_400 + 15 * 3600).unwrap_or(0);
        assert_eq!(when(now - 3600, now, true), "Today, 14:00");
        assert_eq!(when(now - 86_400, now, true), "Yesterday, 15:00");
        assert_eq!(when(now - 40 * 86_400, now, true), "20 Nov 2026");
    }
}
