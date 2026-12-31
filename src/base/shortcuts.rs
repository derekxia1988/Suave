//! Every shortcut that works while Suave runs: what Suave does, and what Windows goes on doing. Only the words and how they are found and
//! stood into columns; how they look is in `view`.
//!
//! The Windows ones are those of Microsoft's page "Keyboard shortcuts in Windows", without what Suave answers itself and without what
//! needs the taskbar or the old Start menu (Win+B, Win+T, Win+Shift+number and the like, Win+Shift+V for banners that are off).

/// Lines that belong together.
pub struct Group {
    pub name: &'static str,
    /// These keys mean this only in one place, and so may stand elsewhere for something else. The tests hold to that.
    #[cfg_attr(not(test), allow(dead_code))]
    pub place: bool,
    pub lines: &'static [Line],
}
/// Keys, and what they do. Keys that go together are parted by spaces, two ways to the same by " | ".
pub type Line = (&'static str, &'static str);
pub const PARTS: [&str; 2] = ["Suave", "Windows"];
pub const SHEET: [&[Group]; 2] = [SUAVE, WINDOWS];
/// The group whose keys count while Alt+Tab is going on.
pub const CHOOSING: &str = "While choosing a window";
/// These are only taken while windows tile.
pub const TILING: &str = "While windows tile";

const fn everywhere(name: &'static str, lines: &'static [Line]) -> Group {
    Group { name, place: false, lines }
}
const fn within(name: &'static str, lines: &'static [Line]) -> Group {
    Group { name, place: true, lines }
}

pub const SUAVE: &[Group] = &[
    everywhere(
        "Panels",
        &[
            ("Win | Alt Space", "Search"),
            ("Win S | Win Q", "Search too"),
            ("Ctrl Alt Space", "Search, if Alt Space is taken"),
            ("Win A", "Quick settings"),
            ("Win N", "Notifications"),
            ("Win X", "The menu of the bar"),
            ("Win /", "This list"),
            ("Esc", "Empty a field, or close"),
        ],
    ),
    everywhere(
        "Dock and desktops",
        &[
            ("Win 1-9", "Open, show or hide a dock app"),
            ("Win Shift 1-9", "One more window of it"),
            ("Win Ctrl LeftRight", "The desktop beside this one"),
            ("Win Tab", "All desktops at once"),
            ("Win D", "Show the desktop, and back"),
            ("Win T", "Windows tile, or stand freely"),
        ],
    ),
    everywhere(
        TILING,
        &[
            ("Win Arrows", "Go to the window beside"),
            ("Win Shift Arrows", "Change places with it"),
            ("Win Alt Arrows", "Larger or smaller"),
            ("Win F", "Let it float, or tile it again"),
            ("Win M", "Fill the screen, and back"),
            ("Win W", "Close it"),
        ],
    ),
    within(
        "In all desktops",
        &[
            ("Arrows", "Choose a desktop"),
            ("Wheel", "Choose a desktop too"),
            ("1-9", "Go to that desktop"),
            ("Tab | Shift Tab", "Choose a window on it"),
            ("Enter | Click", "Go there"),
            ("Del | MiddleClick", "Close that window"),
            ("A-Z", "Search"),
            ("Esc | RightClick", "Go back"),
        ],
    ),
    everywhere("Switching windows", &[("Alt Tab", "Choose the next window"), ("Alt Shift Tab", "Choose the one before"), ("Alt `", "Next window of this app")]),
    within(
        CHOOSING,
        &[
            ("LeftRight | Wheel", "Cycle through windows"),
            ("Del | W", "Close that window"),
            ("Q | M", "Quit the app, or minimise"),
            ("Esc", "Change nothing"),
            ("Alt", "Let go to switch to it"),
        ],
    ),
    everywhere("Volume keys", &[("VolUp | VolDown", "Louder, quieter"), ("Mute", "Sound off and on")]),
    within(
        "With the mouse",
        &[
            ("Wheel", "Volume, on the speaker"),
            ("Wheel", "Desktop, on the dots"),
            ("Wheel", "Month, on the calendar"),
            ("Wheel", "Brightness, on its slider"),
            ("RightClick", "Menu, on dock and bar"),
            ("RightClick", "All desktops, on the dots"),
            ("MiddleClick | Shift Click", "New window, on a dock app"),
            ("Click", "Minimise, on the app in front"),
            ("Drag", "Dock: pin, move, unpin, open"),
            ("RightClick", "Pin, on an app in search"),
        ],
    ),
    within(
        "In search",
        &[
            ("Arrows", "Choose an answer"),
            ("Tab | Shift Tab", "Next, previous"),
            ("Enter", "Open it"),
            ("Space", "Quick Look, on a chosen file"),
            ("Ctrl LeftRight", "A word at a time"),
            ("Shift LeftRight", "Mark text"),
            ("Ctrl Back", "Delete a word"),
            ("Ctrl A", "Mark everything"),
            ("Ctrl C | Ctrl X", "Copy, or cut"),
            ("Ctrl V", "Paste"),
            ("Ctrl H", "Clipboard history"),
        ],
    ),
    within("In the home panel", &[("Tab", "Month, to do or timer"), ("A-Z", "Type a task or an event"), ("Arrows | PageUpDown", "Choose a day")]),
    within("In the session screen", &[("LeftRight", "Choose, then Enter")]),
    within(
        "In this list",
        &[("A-Z", "Type to find a shortcut"), ("F4 | F5", "Edit or reload keys.toml"), ("Tab", "Suave or Windows"), ("UpDown", "Scroll"), ("PageUpDown", "Scroll a page")],
    ),
];

/// Those of the Windows half that Suave takes for itself while windows tile, so that they do not mean what is said there.
pub const TAKEN_BY_TILES: [&str; 10] =
    ["Win Up", "Win Down", "Win LeftRight", "Win Alt UpDown", "Win Shift Up", "Win Shift Down", "Win Shift LeftRight", "Win M", "Win W", "Win F"];

pub const WINDOWS: &[Group] = &[
    everywhere(
        "Snapping",
        &[
            ("Win Z", "Snap layouts"),
            ("Win Up", "Maximise the window"),
            ("Win Down", "Restore or minimise it"),
            ("Win LeftRight", "Snap to one side"),
            ("Win Alt UpDown", "Snap to the top or bottom half"),
            ("Win Shift Up", "Stretch to the full height"),
            ("Win Shift Down", "Undo snap or maximise"),
            ("Win Shift LeftRight", "Move to the other screen"),
            ("Win Shift Enter", "Full screen for a Store app"),
        ],
    ),
    everywhere(
        "All windows",
        &[
            ("Win ,", "Peek at the desktop"),
            ("Win M", "Minimise all windows"),
            ("Win Shift M", "Bring them back"),
            ("Win Home", "Minimise all but this one"),
            ("Alt F4", "Close the window"),
            ("Alt Esc", "Next window, as they were opened"),
            ("Ctrl Alt Tab", "Switcher of Windows that stays"),
        ],
    ),
    everywhere("Desktops", &[("Win Ctrl D", "New desktop"), ("Win Ctrl F4", "Close this desktop")]),
    everywhere(
        "Open",
        &[
            ("Win E", "File Explorer"),
            ("Win I", "Settings"),
            ("Win R", "Run"),
            ("Ctrl Shift Esc", "Task Manager"),
            ("Win V", "Clipboard history"),
            ("Win . | Win ;", "Emoji panel"),
            ("Win H", "Voice typing"),
            ("Win Alt H", "Keyboard focus to voice typing"),
            ("Win W", "Widgets"),
            ("Win G", "Game Bar"),
            ("Win K", "Cast to a display"),
            ("Win P", "Choose how screens show"),
            ("Win C", "Copilot"),
            ("Copilot", "Copilot, or search"),
            ("Win J", "Recall, on Copilot+ PCs"),
            ("Win F", "Feedback Hub"),
            ("Ctrl Esc", "Start menu of Windows"),
        ],
    ),
    everywhere(
        "Screenshots and recording",
        &[
            ("PrtScn", "Capture part of the screen"),
            ("Alt PrtScn", "Copy the window in front"),
            ("Win PrtScn", "Save the whole screen"),
            ("Win Shift S", "Snip to the clipboard"),
            ("Win Shift R", "Record part of the screen"),
            ("Win Shift T", "Copy text from the screen"),
        ],
    ),
    everywhere(
        "This computer",
        &[
            ("Win L", "Lock"),
            ("Ctrl Alt Del", "Security screen"),
            ("Win Pause", "About this PC"),
            ("Win Ctrl F", "Find PCs on a network"),
            ("Win Ctrl Q", "Quick Assist"),
            ("Win Ctrl V", "Windows' sound outputs"),
            ("Win Alt K", "Mute the mic in a call"),
            ("Win Alt B", "HDR on or off"),
            ("Win Alt D", "Windows' date and time"),
            ("Win O", "Lock the screen rotation"),
            ("Win Ctrl Shift B", "Restart the graphics driver"),
            ("Win Shift A", "Go to a Windows tip"),
        ],
    ),
    everywhere(
        "Input languages",
        &[
            ("Win Space", "Next input"),
            ("Win Shift Space", "The one before"),
            ("Win Ctrl Space", "The one used last"),
            ("Ctrl Shift", "Switch keyboard layout"),
            ("Ctrl Space", "Chinese input on or off"),
        ],
    ),
    everywhere(
        "Accessibility",
        &[
            ("Win U", "Accessibility settings"),
            ("Win Plus", "Magnify"),
            ("Win Minus", "Magnify less"),
            ("Win Esc", "Close the Magnifier"),
            ("Win Ctrl Enter", "Narrator"),
            ("Win Ctrl C", "Colour filters"),
            ("Alt F8", "Show password at sign-in"),
        ],
    ),
    everywhere(
        "Text",
        &[
            ("Ctrl X", "Cut"),
            ("Ctrl C", "Copy"),
            ("Ctrl V", "Paste"),
            ("Ctrl Ins", "Copy, the old way"),
            ("Shift Ins", "Paste, the old way"),
            ("Ctrl Shift V", "Paste as plain text"),
            ("Ctrl Z", "Undo"),
            ("Ctrl Y", "Redo"),
            ("Ctrl A", "Select all"),
            ("Ctrl F", "Find"),
            ("Ctrl H", "Find and replace"),
            ("Ctrl B", "Bold"),
            ("Ctrl I", "Italic"),
            ("Ctrl U", "Underline"),
            ("Win Shift Minus", "A long dash"),
        ],
    ),
    everywhere(
        "Moving in text",
        &[
            ("Ctrl LeftRight", "A word back or on"),
            ("Ctrl UpDown", "A paragraph back or on"),
            ("Home | End", "Start or end of the line"),
            ("Ctrl Home", "Start of the text"),
            ("Ctrl End", "End of the text"),
            ("PageUpDown", "A page up or down"),
            ("Shift Arrows", "Select"),
            ("Ctrl Shift LeftRight", "Select by words"),
            ("Ctrl Shift UpDown", "Select by paragraphs"),
            ("Shift Home", "Select to the line's start"),
            ("Shift End", "Select to the line's end"),
            ("Ctrl Back", "Delete the word before"),
            ("Ctrl Del", "Delete the word after"),
        ],
    ),
    everywhere(
        "In most apps",
        &[
            ("Alt Left", "Back"),
            ("Alt Right", "Forward"),
            ("Alt PageUpDown", "A screen up or down"),
            ("F2", "Rename"),
            ("F3", "Search"),
            ("F5 | Ctrl R", "Refresh"),
            ("F6", "Next part of the window"),
            ("F10", "Menu bar"),
            ("Alt A-Z", "Menu item with that letter"),
            ("Shift F10", "Menu of the selected thing"),
            ("Ctrl F4", "Close the document"),
            ("Esc", "Stop or leave"),
        ],
    ),
    within(
        "Dialog boxes",
        &[
            ("Tab | Shift Tab", "Next or earlier option"),
            ("Ctrl Tab", "Next tab"),
            ("Ctrl Shift Tab", "Tab before"),
            ("Ctrl 1-9", "Go to that tab"),
            ("Space", "Tick or clear a box"),
            ("F4", "Open the list"),
            ("Back", "Folder above, in Open"),
        ],
    ),
    within(
        "File Explorer",
        &[
            ("Ctrl N", "New window"),
            ("Ctrl T", "New tab"),
            ("Ctrl W", "Close the tab"),
            ("Ctrl Tab", "Next tab"),
            ("Ctrl Shift Tab", "Tab before"),
            ("Ctrl 1-9", "Go to that tab"),
            ("Alt D | Ctrl L", "Address bar"),
            ("F4", "Edit the address"),
            ("Ctrl E | Ctrl F", "Search box"),
            ("Alt Left | Back", "Folder before"),
            ("Alt Right", "Folder after"),
            ("Alt Up", "Folder above"),
            ("Ctrl Shift N", "New folder"),
            ("Del | Ctrl D", "Move to the Recycle Bin"),
            ("Shift Del", "Delete for good"),
            ("Alt Enter", "Properties"),
            ("Alt P", "Preview pane"),
            ("Alt Shift P", "Details pane"),
            ("Ctrl Shift E", "Open all folders in the tree"),
            ("Ctrl Shift 1-9", "Change the view"),
            ("Ctrl Wheel", "Size of the icons"),
            ("Ctrl Plus", "Fit all columns"),
            ("LeftRight", "Close or open a folder"),
            ("Home | End", "Top or bottom"),
            ("Ctrl Space", "Select one more"),
            ("F11", "Full screen"),
        ],
    ),
    within(
        "Command Prompt",
        &[("Ctrl M", "Mark mode"), ("Ctrl UpDown", "Scroll the output"), ("Ctrl Home", "To the top, on an empty line"), ("Ctrl End", "To the end, on an empty line")],
    ),
];

/// One key as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap<'a> {
    /// The Windows logo.
    Logo,
    Left,
    Up,
    Down,
    Right,
    Word(&'a str),
}

/// The keys a word of a line stands for, and how many of them. None for a word that nobody has heard of.
pub fn caps(token: &str) -> Option<([Cap<'_>; 4], usize)> {
    use Cap::{Down, Left, Logo, Right, Up, Word};
    let one = |c| Some(([c; 4], 1));
    let two = |a, b| Some(([a, b, a, b], 2));
    match token {
        "Win" => one(Logo),
        "Left" => one(Left),
        "Up" => one(Up),
        "Down" => one(Down),
        "Right" => one(Right),
        "LeftRight" => two(Left, Right),
        "UpDown" => two(Up, Down),
        "Arrows" => Some(([Left, Up, Down, Right], 4)),
        "PageUpDown" => two(Word("PgUp"), Word("PgDn")),
        "Back" => one(Word("Backspace")),
        "Plus" => one(Word("+")),
        "Minus" => one(Word("\u{2212}")),
        "VolUp" => one(Word("Vol +")),
        "VolDown" => one(Word("Vol \u{2212}")),
        "RightClick" => one(Word("Right click")),
        "MiddleClick" => one(Word("Middle click")),
        "1-9" => one(Word("1 \u{2013} 9")),
        "A-Z" => one(Word("A \u{2013} Z")),
        "Ctrl" | "Alt" | "Shift" | "Tab" | "Esc" | "Enter" | "Space" | "Del" | "Ins" | "Home" | "End" | "PgUp" | "PgDn" | "PrtScn" | "Pause" => one(Word(token)),
        "Copilot" | "Mute" | "Click" | "Wheel" | "Drag" | "Off" => one(Word(token)),
        "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" => one(Word(token)),
        _ if token.len() == 1 && token.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"/.,;`".contains(&b)) => one(Word(token)),
        _ => None,
    }
}

/// The keys of a line: every way to it, and every word of each way.
pub fn ways(keys: &str) -> impl Iterator<Item = std::str::Split<'_, char>> {
    keys.split(" | ").map(|w| w.split(' '))
}

/// What was typed, as the words that are looked for. "Win+S" is two of them.
pub fn words(typed: &str) -> Vec<String> {
    let typed = typed.to_lowercase();
    let all: Vec<&str> = typed.split_whitespace().collect();
    // A "+" that stands between two words only joins them, as in "win + s"; anywhere else it is the key.
    let joins = |i: usize| i > 0 && i + 1 < all.len();
    all.iter()
        .enumerate()
        .flat_map(|(i, w)| match *w {
            "+" if joins(i) => vec![],
            "+" => vec![*w],
            _ => w.split('+').filter(|p| !p.is_empty()).collect(),
        })
        .map(str::to_owned)
        .collect()
}
/// Is this the key somebody means? A single letter has to be the whole name, more of them may be its beginning.
pub fn meant(cap: Cap, word: &str) -> bool {
    let names: &[&str] = match cap {
        Cap::Logo => &["win", "windows", "super"],
        Cap::Left => &["left", "arrow", "arrows"],
        Cap::Up => &["up", "arrow", "arrows"],
        Cap::Down => &["down", "arrow", "arrows"],
        Cap::Right => &["right", "arrow", "arrows"],
        Cap::Word("Ctrl") => &["ctrl", "control"],
        Cap::Word("Esc") => &["esc", "escape"],
        Cap::Word("Del") => &["del", "delete"],
        Cap::Word("Ins") => &["ins", "insert"],
        Cap::Word("PrtScn") => &["prtscn", "print"],
        Cap::Word("PgUp") => &["pgup", "page"],
        Cap::Word("PgDn") => &["pgdn", "page"],
        Cap::Word("+") => &["+", "plus"],
        Cap::Word("\u{2212}") => &["-", "minus"],
        // Any one of the figures that the cap stands for.
        Cap::Word("1 \u{2013} 9") => return matches!(word.as_bytes(), [b'1'..=b'9']) || word == "1-9",
        Cap::Word(w) => return w.eq_ignore_ascii_case(word) || word.len() > 1 && w.to_lowercase().starts_with(word),
    };
    names.iter().any(|n| *n == word || word.len() > 1 && n.starts_with(word))
}
/// Every word has to be found: among the keys, in what they do, or in the name of the group.
fn matches(words: &[String], group: &Group, (keys, does): (&str, &str)) -> bool {
    // Asked for every line of every picture: without words there is nothing to prepare.
    if words.is_empty() {
        return true;
    }
    let (does, name) = (does.to_lowercase(), group.name.to_lowercase());
    let key = |word: &str| ways(keys).flatten().filter_map(caps).any(|(c, n)| c[..n].iter().any(|c| meant(*c, word)));
    words.iter().all(|w| w.len() > 1 && does.contains(w.as_str()) || w.len() > 2 && name.contains(w.as_str()) || key(w))
}
/// The parts of `text` (from, to, in bytes) that hold one of the words, in order and without overlaps.
pub fn marks(text: &str, words: &[String]) -> Vec<(usize, usize)> {
    // Lengths stay the same this way, and what is written here is plain.
    let low = text.to_ascii_lowercase();
    let mut all: Vec<(usize, usize)> = words.iter().filter(|w| w.len() > 1).flat_map(|w| low.match_indices(w.as_str()).map(|(at, s)| (at, at + s.len()))).collect();
    all.sort_unstable();
    all.dedup_by(|b, a| {
        let joined = b.0 <= a.1;
        a.1 = if joined { a.1.max(b.1) } else { a.1 };
        joined
    });
    all
}

/// A group as far as it is shown.
pub struct Found {
    pub part: usize,
    pub name: &'static str,
    pub lines: Vec<Line>,
}
/// Without words, all of one part. With them, whatever fits of both, Suave first.
pub fn found<'a>(words: &[String], part: usize, shown: impl Fn(usize, &'static str) -> Option<&'a str>) -> Vec<Found> {
    let parts = if words.is_empty() { part..part + 1 } else { 0..SHEET.len() };
    parts
        .flat_map(|p| SHEET[p].iter().map(move |g| (p, g)))
        .map(|(part, g)| Found {
            part,
            name: g.name,
            lines: g.lines.iter().copied().filter(|&(keys, does)| shown(part, keys).is_some_and(|keys| matches(words, g, (keys, does)))).collect(),
        })
        .filter(|f| !f.lines.is_empty())
        .collect()
}

/// Without the Windows keys that are Suave's while windows tile. A group of which nothing is left is gone.
pub fn without_taken(found: &mut Vec<Found>, changed: impl Fn(&str) -> bool) {
    for f in found.iter_mut().filter(|f| f.part == 1) {
        f.lines.retain(|l| !TAKEN_BY_TILES.contains(&l.0) || changed(l.0));
    }
    found.retain(|f| !f.lines.is_empty());
}

/// Which column each of these heights stands in, and how tall the tallest column is: in their order, `gap` apart, in at most `n`
/// columns that are as low as that allows.
pub fn columns(tall: &[f32], n: usize, gap: f32) -> (Vec<usize>, f32) {
    let stood = |most: f32| {
        let (mut at, mut deep, mut all) = (0, 0.0f32, 0.0f32);
        let each = tall.iter().map(|h| {
            if deep > 0.0 && deep + gap + h > most {
                (at, deep) = (at + 1, 0.0);
            }
            deep += if deep > 0.0 { gap + h } else { *h };
            all = all.max(deep);
            at
        });
        let each: Vec<usize> = each.collect();
        (each, all)
    };
    let fits = |most: f32| stood(most).0.last().is_none_or(|last| *last < n.max(1));
    let (mut low, mut high) = (tall.iter().copied().fold(0.0, f32::max), tall.iter().sum::<f32>() + gap * tall.len() as f32);
    while high - low > 0.5 {
        let middle = (low + high) / 2.0;
        if fits(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    stood(high)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::os::keys::tests::{Desk, ALL};
    use crate::os::keys::{Key, Take};
    use crate::tile::Way;
    use crate::tiles::Do;
    use std::collections::HashSet;
    use std::mem::discriminant;

    fn found(words: &[String], part: usize) -> Vec<Found> {
        super::found(words, part, |_, keys| Some(keys))
    }

    fn every() -> impl Iterator<Item = (usize, &'static Group, Line)> {
        SHEET.iter().enumerate().flat_map(|(p, part)| part.iter().flat_map(move |g| g.lines.iter().map(move |l| (p, g, *l))))
    }
    /// The codes of Windows for a word of a line; several where it stands for one of several keys, none for the mouse.
    fn codes(token: &str) -> Vec<u16> {
        match token {
            "Win" => vec![0x5B],
            "Ctrl" => vec![0x11],
            "Alt" => vec![0x12],
            "Shift" => vec![0x10],
            "Tab" => vec![0x09],
            "Back" => vec![0x08],
            "Enter" => vec![0x0D],
            "Pause" => vec![0x13],
            "Esc" => vec![0x1B],
            "Space" => vec![0x20],
            "PgUp" => vec![0x21],
            "PgDn" => vec![0x22],
            "PageUpDown" => vec![0x21, 0x22],
            "End" => vec![0x23],
            "Home" => vec![0x24],
            "Left" => vec![0x25],
            "Up" => vec![0x26],
            "Right" => vec![0x27],
            "Down" => vec![0x28],
            "LeftRight" => vec![0x25, 0x27],
            "UpDown" => vec![0x26, 0x28],
            "Arrows" => vec![0x25, 0x26, 0x27, 0x28],
            "PrtScn" => vec![0x2C],
            "Ins" => vec![0x2D],
            "Del" => vec![0x2E],
            "1-9" => (0x31..=0x39).collect(),
            "A-Z" => (0x41..=0x5A).collect(),
            // What that key sends is Win+Shift+F23.
            "Copilot" => vec![0x86],
            "Mute" => vec![0xAD],
            "VolDown" => vec![0xAE],
            "VolUp" => vec![0xAF],
            ";" => vec![0xBA],
            "Plus" => vec![0xBB],
            "," => vec![0xBC],
            "Minus" => vec![0xBD],
            "." => vec![0xBE],
            "/" => vec![0xBF],
            "`" => vec![0xC0],
            "Click" | "RightClick" | "MiddleClick" | "Drag" | "Wheel" => vec![],
            f if f.len() > 1 && f.starts_with('F') => vec![0x6F + f[1..].parse::<u16>().unwrap()],
            one if one.len() == 1 => vec![one.as_bytes()[0].into()],
            other => panic!("no code for {other}"),
        }
    }
    /// What the hook asks of us for this group's keys, whichever of them a word of the line may mean.
    fn heard(group: &str, way: std::str::Split<char>) -> Vec<Vec<Key>> {
        let mut all: Vec<Vec<i32>> = vec![vec![]];
        for token in way {
            let codes = codes(token);
            if !codes.is_empty() {
                all = all.iter().flat_map(|a| codes.iter().map(|c| a.iter().copied().chain([i32::from(*c)]).collect())).collect();
            }
        }
        all.iter()
            .map(|chord| {
                let mut hands = Desk::new(Take { overview: true, tile: group == TILING, ..ALL });
                if group == CHOOSING {
                    hands.keys(&[0x12, 0x09, -0x09]);
                }
                let keys: Vec<i32> = chord.iter().copied().chain(chord.iter().rev().map(|k| -k)).collect();
                // The hook knows this one by where it is on the keyboard.
                hands.above_tab(chord.contains(&0xC0));
                hands.keys(&keys)
            })
            .collect()
    }

    #[test]
    fn every_cap_is_known() {
        for (_, g, (keys, does)) in every() {
            for token in ways(keys).flatten() {
                assert!(caps(token).is_some(), "{}: no cap for {token:?} in {keys:?}", g.name);
            }
            // Longer than this ends in dots in a narrow column.
            assert!(does.chars().count() <= 32, "{does:?} is too long");
        }
    }
    #[test]
    fn nothing_is_there_twice() {
        let mouse = |w: &str| w.split(' ').all(|t| codes(t).is_empty());
        for (p, part) in SHEET.iter().enumerate() {
            let mut everywhere = HashSet::new();
            let general: HashSet<Line> = part.iter().filter(|g| !g.place).flat_map(|g| g.lines.iter().copied()).collect();
            for g in part.iter() {
                let mut here = HashSet::new();
                for (keys, does) in g.lines {
                    assert!(!g.place || !general.contains(&(*keys, *does)), "{p} {}: {keys} {does} says nothing new", g.name);
                    for way in keys.split(" | ").filter(|w| !mouse(w)) {
                        assert!(here.insert(way), "{}: {way} twice", g.name);
                        assert!(g.place || everywhere.insert(way), "{p} {}: {way} stands elsewhere already", g.name);
                    }
                }
            }
        }
        let names: HashSet<(usize, &str)> = SHEET.iter().enumerate().flat_map(|(p, part)| part.iter().map(move |g| (p, g.name))).collect();
        assert_eq!(names.len(), SUAVE.len() + WINDOWS.len());
    }
    /// One of each. A new key of the hook does not build until it is named here, and then the sheet has to show it.
    fn after(key: Option<Key>) -> Option<Key> {
        Some(match key {
            None => Key::Win,
            Some(Key::Win) => Key::Search,
            Some(Key::Search) => Key::Quick,
            Some(Key::Quick) => Key::News,
            Some(Key::News) => Key::Sheet,
            Some(Key::Sheet) => Key::Menu,
            Some(Key::Menu) => Key::Overview,
            Some(Key::Overview) => Key::Desktop,
            Some(Key::Desktop) => Key::App(0),
            Some(Key::App(n)) if n < 8 => Key::App(n + 1),
            Some(Key::App(_)) => Key::More(0),
            Some(Key::More(n)) if n < 8 => Key::More(n + 1),
            Some(Key::More(_)) => Key::Desk(-1),
            Some(Key::Desk(-1)) => Key::Desk(1),
            Some(Key::Desk(_)) => Key::Next,
            Some(Key::Next) => Key::Back,
            Some(Key::Back) => Key::Same(1),
            Some(Key::Same(_)) => Key::Step(1, 0),
            Some(Key::Step(..)) => Key::Choose,
            Some(Key::Choose) => Key::Cancel,
            Some(Key::Cancel) => Key::Close,
            Some(Key::Close) => Key::Quit,
            Some(Key::Quit) => Key::Small,
            Some(Key::Small) => Key::Louder,
            Some(Key::Louder) => Key::Quieter,
            Some(Key::Quieter) => Key::Mute,
            Some(Key::Mute) => Key::Tiling,
            Some(Key::Tiling) => Key::Tile(Do::Go(Way::Left)),
            Some(Key::Tile(Do::Go(_))) => Key::Tile(Do::Move(Way::Up)),
            Some(Key::Tile(Do::Move(_))) => Key::Tile(Do::Grow(Way::Right)),
            Some(Key::Tile(Do::Grow(_))) => Key::Tile(Do::Float),
            Some(Key::Tile(Do::Float)) => Key::Tile(Do::Fill),
            Some(Key::Tile(Do::Fill)) => Key::Tile(Do::Close),
            // Tongue is no key: it has no line.
            Some(Key::Tile(Do::Close) | Key::Tongue) => return None,
        })
    }
    #[test]
    fn every_key_of_the_hook_is_on_the_sheet() {
        let on: Vec<Key> = SUAVE.iter().flat_map(|g| g.lines.iter().flat_map(move |l| ways(l.0).flat_map(move |w| heard(g.name, w)))).flatten().collect();
        for key in std::iter::successors(after(None), |k| after(Some(*k))) {
            let there = match key {
                // Which way it steps is not a kind of its own.
                Key::Step(..) => on.iter().any(|k| discriminant(k) == discriminant(&key)),
                _ => on.contains(&key),
            };
            assert!(there, "{key:?} has no line in SUAVE");
        }
    }
    #[test]
    fn what_suave_says_about_the_windows_key_is_true() {
        for g in SUAVE.iter().filter(|g| !g.place) {
            for way in g.lines.iter().flat_map(|l| l.0.split(" | ")).filter(|w| w.starts_with("Win") || w.ends_with("Tab") || w.starts_with("Vol") || *w == "Mute") {
                assert!(heard(g.name, way.split(' ')).iter().all(|k| !k.is_empty()), "{way} is not taken by the hook");
            }
        }
    }
    #[test]
    fn what_stands_under_windows_is_left_to_windows() {
        for g in WINDOWS {
            for (keys, _) in g.lines {
                for way in ways(keys) {
                    let asked: Vec<Key> = heard(g.name, way).concat();
                    assert!(asked.is_empty(), "{keys} is Suave's: {asked:?}");
                }
            }
        }
        // Not by the hook, but Suave's all the same.
        assert!(every().all(|(p, _, (keys, _))| p == 0 || !keys.contains("Alt Space")));
    }
    #[test]
    fn while_windows_tile_the_windows_half_leaves_out_what_is_taken() {
        let mut taken = HashSet::new();
        for (keys, _) in WINDOWS.iter().flat_map(|g| g.lines) {
            let ours = ways(keys).any(|way| {
                let codes: Vec<i32> = way.flat_map(codes).map(i32::from).collect();
                // The modifiers stay down, and each key that the line may mean is pressed in turn.
                let (held, last): (Vec<i32>, Vec<i32>) = codes.into_iter().partition(|c| [0x5B, 0x10, 0x11, 0x12].contains(c));
                last.iter().any(|k| {
                    let chord: Vec<i32> = held.iter().copied().chain([*k]).collect();
                    let all: Vec<i32> = chord.iter().copied().chain(chord.iter().rev().map(|k| -k)).collect();
                    Desk::new(Take { overview: true, tile: true, ..ALL }).keys(&all).iter().any(|k| matches!(k, Key::Tile(_)))
                })
            });
            if ours {
                taken.insert(*keys);
            }
        }
        assert_eq!(taken, TAKEN_BY_TILES.into_iter().collect::<HashSet<_>>());
        let mut shown = found(&[], 1);
        without_taken(&mut shown, |_| false);
        let left: Vec<&str> = shown.iter().flat_map(|f| f.lines.iter().map(|l| l.0)).collect();
        assert!(!left.iter().any(|k| TAKEN_BY_TILES.contains(k)) && left.contains(&"Win Shift M") && left.contains(&"Win Shift Enter"));
        // The same keys in Suave's half stay: there they say what they do now.
        let mut suave = found(&[], 0);
        without_taken(&mut suave, |_| false);
        assert_eq!(suave.iter().map(|f| f.lines.len()).sum::<usize>(), SUAVE.iter().map(|g| g.lines.len()).sum::<usize>());
    }
    #[test]
    fn typing_finds() {
        let find = |q: &str| -> Vec<Line> { found(&words(q), 0).iter().flat_map(|f| f.lines.clone()).collect() };
        assert_eq!(find("win+s")[0], ("Win S | Win Q", "Search too"));
        assert_eq!(find("win + s"), find("win+s"));
        assert!(find("win 1").iter().any(|l| l.0 == "Win 1-9") && find("win 9").iter().any(|l| l.0 == "Win 1-9"));
        assert!(!find("win 0").iter().any(|l| l.0 == "Win 1-9"));
        assert!(find("win shift s").contains(&("Win Shift S", "Snip to the clipboard")));
        assert!(!find("win s").iter().any(|l| l.0 == "Win E"), "one letter is a key, not a part of a word");
        assert!(find("maximise").iter().any(|l| l.0 == "Win Up"));
        assert!(find("screenshot").contains(&("Win PrtScn", "Save the whole screen")));
        assert!(find("Control Z").iter().any(|l| l.0 == "Ctrl Z"));
        assert!(find("explorer").len() > 20, "a group is found by its name");
        assert_eq!(find("qqqq"), []);
        // Both parts when something is typed, one when not.
        let parts = |q: &str, p: usize| found(&words(q), p).iter().map(|f| f.part).collect::<HashSet<_>>();
        assert_eq!((parts("", 1), parts("lock", 0), parts("search", 1)), (HashSet::from([1]), HashSet::from([1]), HashSet::from([0, 1])));
        assert_eq!(found(&[], 0).iter().map(|f| f.lines.len()).sum::<usize>(), SUAVE.iter().map(|g| g.lines.len()).sum::<usize>());
    }
    #[test]
    fn what_was_found_is_marked() {
        let w = |q: &str| words(q);
        assert_eq!(marks("Snap to one side", &w("snap side")), [(0, 4), (12, 16)]);
        assert_eq!(marks("Close the window", &w("win window")), [(10, 16)]);
        assert_eq!(marks("Close the window", &w("e")), []);
        assert_eq!(words("  Win + S "), ["win", "s"]);
        assert_eq!(words("ctrl + +"), ["ctrl", "+"]);
        assert_eq!(words("+"), ["+"]);
        assert_eq!(words("ctrl++"), ["ctrl"]);
    }
    #[test]
    fn columns_are_as_low_as_they_can_be() {
        assert_eq!(columns(&[10.0, 20.0, 30.0], 3, 0.0), (vec![0, 0, 1], 30.0));
        assert_eq!(columns(&[50.0, 10.0, 10.0, 10.0], 2, 5.0), (vec![0, 1, 1, 1], 50.0));
        assert_eq!(columns(&[10.0, 10.0], 1, 4.0), (vec![0, 0], 24.0));
        assert_eq!(columns(&[], 3, 4.0), (vec![], 0.0));
        for n in 1..5 {
            let tall: Vec<f32> = SHEET[1].iter().map(|g| 32.0 + 28.0 * g.lines.len() as f32).collect();
            let (at, deep) = columns(&tall, n, 14.0);
            assert!(at.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1) && *at.last().unwrap() < n);
            assert!(deep >= tall.iter().sum::<f32>() / n as f32);
        }
    }
    #[test]
    fn a_key_is_meant_by_each_of_its_names() {
        use Cap::Word;
        for (cap, names) in [
            (Cap::Logo, &["win", "windows", "super", "sup"][..]),
            (Cap::Left, &["left", "arrows", "arr"]),
            (Cap::Up, &["up", "arrow"]),
            (Cap::Down, &["down", "arrow"]),
            (Cap::Right, &["right", "arrow"]),
            (Word("Ctrl"), &["ctrl", "control"]),
            (Word("Esc"), &["esc", "escape"]),
            (Word("Del"), &["del", "delete"]),
            (Word("Ins"), &["ins", "insert"]),
            (Word("PrtScn"), &["prtscn", "print"]),
            (Word("PgUp"), &["pgup", "page"]),
            (Word("PgDn"), &["pgdn", "page"]),
            (Word("+"), &["+", "plus"]),
            (Word("\u{2212}"), &["-", "minus"]),
            (Word("Backspace"), &["backspace", "back"]),
            (Word("F4"), &["f4"]),
        ] {
            for name in names {
                assert!(meant(cap, name), "{name} is not {cap:?}");
            }
            assert!(!meant(cap, "q") && !meant(cap, "zzz"), "{cap:?}");
        }
        // One letter has to be the whole name.
        assert!(!meant(Cap::Logo, "w") && !meant(Word("Ctrl"), "c") && meant(Word("C"), "c") && !meant(Word("Copilot"), "c"));
        assert!(caps("F13").is_none() && caps("s").is_none() && caps("").is_none() && caps("?").is_none());
    }
    #[test]
    fn words_that_meet_or_cover_one_another_are_marked_once() {
        assert_eq!(marks("window", &words("win indo dow")), [(0, 6)]);
        assert_eq!(marks("windows window", &words("window wind")), [(0, 6), (8, 14)]);
        // Letters that are not plain keep their places.
        assert_eq!(marks("\u{e9}cran \u{2013} Screen", &words("screen")), [(11, 17)]);
    }
}
