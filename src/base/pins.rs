//! The apps that are pinned to the dock, in their order. Suave keeps its own list, one id on each line, because the taskbar of Windows
//! is not there to change its one. No Windows here.

/// Windows does not tell upper from lower case, neither in paths nor in app ids.
pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || (!a.is_ascii() && a.to_lowercase() == b.to_lowercase())
}
pub fn has(pins: &[String], id: &str) -> bool {
    pins.iter().any(|p| same(p, id))
}
/// Each line one id; what stands twice counts once. None: it says nothing.
pub fn read(text: &str) -> Option<Vec<String>> {
    if text.trim_matches('\0').is_empty() {
        return None;
    }
    let mut all: Vec<String> = vec![];
    for line in text.lines().map(|l| l.trim_start_matches('\u{feff}').trim()) {
        if !line.is_empty() && !has(&all, line) {
            all.push(line.to_owned());
        }
    }
    Some(all)
}
/// Also with no pins there is something in it: an empty file is what a power cut leaves behind, and says nothing.
pub fn write(pins: &[String]) -> String {
    if pins.is_empty() {
        "\n".into()
    } else {
        pins.iter().map(|p| format!("{p}\n")).collect()
    }
}
/// A new pin goes to the end.
pub fn pinned(pins: &[String], id: &str, on: bool) -> Vec<String> {
    let mut all: Vec<String> = pins.iter().filter(|p| on || !same(p, id)).cloned().collect();
    if on && !has(&all, id) {
        all.push(id.to_owned());
    }
    all
}

/// `new` are pinned before the `at`th of the pins that are shown, or behind them all, in their order. One that was pinned moves there.
pub fn inserted(pins: &[String], shown: &[String], new: &[String], at: usize) -> Vec<String> {
    // Counted with those that are on their way, as the dock shows them; put before the first from there on that stays.
    let before = shown.iter().filter(|s| has(pins, s)).skip(at).find(|s| !has(new, s));
    let mut all: Vec<String> = pins.iter().filter(|p| !has(new, p)).cloned().collect();
    let mut at = before.and_then(|b| all.iter().position(|a| same(a, b))).unwrap_or(all.len());
    for n in new {
        if !has(&all, n) {
            all.insert(at, n.clone());
            at += 1;
        }
    }
    all
}

/// Which of the pins Windows has now it did not have when they were last looked at, by their places. None looked at yet: none are new,
/// for those were there before Suave had its own list.
pub fn newly(seen: Option<&[String]>, now: &[String]) -> Vec<usize> {
    let Some(seen) = seen else { return vec![] };
    (0..now.len()).filter(|k| !has(seen, &now[*k]) && !has(&now[..*k], &now[*k])).collect()
}

/// What is written down of Windows' pins: what is there now, and, if not all of it could be told just now, what was there before as
/// well, or it would pass for new when it can be told again.
pub fn seen(before: Option<&[String]>, mut now: Vec<String>, whole: bool) -> Vec<String> {
    if !whole {
        let kept: Vec<String> = before.into_iter().flatten().filter(|b| !has(&now, b)).cloned().collect();
        now.extend(kept);
    }
    now
}

/// `moved` is put at place `to` of what is left of the row `shown` without it. Put among the pinned ones, or pinned already, it is
/// pinned where it was put; behind them it only changes its place for now. Gives the new row and the new pins. Pins that are not in
/// the row (apps that are gone for now) stay behind the pin they were behind.
pub fn moved(pins: &[String], shown: &[String], moved: &str, to: usize) -> (Vec<String>, Vec<String>) {
    let mut row: Vec<String> = shown.iter().filter(|s| !same(s, moved)).cloned().collect();
    // The pinned ones stand first.
    let among = row.iter().rposition(|s| has(pins, s)).map_or(0, |i| i + 1);
    let to = to.min(row.len());
    row.insert(to, moved.to_owned());
    let keep = has(pins, moved) || to < among;
    let mut new: Vec<String> = row.iter().filter(|s| has(pins, s) || keep && same(s, moved)).cloned().collect();
    let mut after: Option<&String> = None;
    for p in pins {
        if has(shown, p) || same(p, moved) {
            after = Some(p);
        } else {
            let at = after.and_then(|a| new.iter().position(|n| same(n, a))).map_or(0, |i| i + 1);
            new.insert(at, p.clone());
            after = Some(p);
        }
    }
    (row, new)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn v(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn comes_back_as_it_was_written() {
        let all = v(&["Microsoft.Windows.Explorer", r"C:\Tools\a b.exe", "Ünï!App"]);
        assert_eq!(read(&write(&all)), Some(all));
        assert_eq!(read("\u{feff}a\r\n\r\n  b  \nA\n"), Some(v(&["a", "b"])));
        // Nobody wants any is one thing, a file that was never finished another.
        assert_eq!(read(&write(&[])), Some(vec![]));
        assert_eq!((read(""), read("\0\0\0")), (None, None));
    }
    #[test]
    fn pinning_twice_changes_nothing() {
        let one = pinned(&v(&["a"]), "b", true);
        assert_eq!(one, v(&["a", "b"]));
        assert_eq!(pinned(&one, "B", true), one);
        assert_eq!(pinned(&one, "A", false), v(&["b"]));
        assert_eq!(pinned(&one, "c", false), one);
    }
    #[test]
    fn what_is_dropped_is_pinned_where_it_was_dropped() {
        let pins = v(&["a", "gone", "b", "c"]);
        // What is shown: the pins that can be, and two that are only open.
        let shown = v(&["a", "b", "c", "x", "y"]);
        assert_eq!(inserted(&pins, &shown, &v(&["n"]), 0), v(&["n", "a", "gone", "b", "c"]));
        assert_eq!(inserted(&pins, &shown, &v(&["n", "m", "N"]), 2), v(&["a", "gone", "b", "n", "m", "c"]));
        assert_eq!(inserted(&pins, &shown, &v(&["n"]), 9), v(&["a", "gone", "b", "c", "n"]));
        // One that is only open is pinned, one that is pinned already moves.
        assert_eq!(inserted(&pins, &shown, &v(&["y"]), 1), v(&["a", "gone", "y", "b", "c"]));
        assert_eq!(inserted(&pins, &shown, &v(&["C"]), 0), v(&["C", "a", "gone", "b"]));
        assert_eq!(inserted(&pins, &shown, &v(&["a"]), 0), v(&["gone", "a", "b", "c"]));
        // One that moves to the right is counted where it still stands.
        assert_eq!(inserted(&pins, &shown, &v(&["a"]), 2), v(&["gone", "b", "a", "c"]));
        assert_eq!(inserted(&pins, &shown, &v(&["a"]), 3), v(&["gone", "b", "c", "a"]));
        assert_eq!(inserted(&pins, &shown, &v(&["b"]), 1), v(&["a", "gone", "b", "c"]));
        assert_eq!(inserted(&[], &[], &v(&["n"]), 3), v(&["n"]));
    }
    #[test]
    fn only_what_windows_pins_from_now_on_is_new() {
        let now = v(&["a", "b", "c"]);
        assert_eq!(newly(None, &now), Vec::<usize>::new());
        assert_eq!(newly(Some(&v(&["a", "b", "c"])), &now), Vec::<usize>::new());
        assert_eq!(newly(Some(&v(&["B"])), &now), [0, 2]);
        assert_eq!(newly(Some(&[]), &v(&["a", "A"])), [0]);
        // Unpinned there and pinned again, it is new again.
        assert_eq!(newly(Some(&v(&["a", "c"])), &now), [1]);
    }
    #[test]
    fn what_cannot_be_told_for_a_moment_is_not_forgotten() {
        let before = v(&["a", "b"]);
        assert_eq!(seen(Some(&before), v(&["a"]), true), v(&["a"]));
        assert_eq!(seen(Some(&before), v(&["c", "A"]), false), v(&["c", "A", "b"]));
        assert_eq!(newly(Some(&seen(Some(&before), v(&["a"]), false)), &before), Vec::<usize>::new());
        assert_eq!(seen(None, v(&["a"]), false), v(&["a"]));
    }
    #[test]
    fn a_pin_moves_among_the_pins() {
        let pins = v(&["a", "b", "c"]);
        let shown = v(&["a", "b", "c", "x", "y"]);
        assert_eq!(moved(&pins, &shown, "c", 0), (v(&["c", "a", "b", "x", "y"]), v(&["c", "a", "b"])));
        // Also behind the others it stays pinned, and the pins keep their order among themselves.
        assert_eq!(moved(&pins, &shown, "a", 4), (v(&["b", "c", "x", "y", "a"]), v(&["b", "c", "a"])));
        assert_eq!(moved(&pins, &shown, "a", 99).1, v(&["b", "c", "a"]));
    }
    #[test]
    fn an_app_put_among_the_pins_is_pinned_and_behind_them_it_is_not() {
        let pins = v(&["a", "b"]);
        let shown = v(&["a", "b", "x", "y"]);
        assert_eq!(moved(&pins, &shown, "y", 1), (v(&["a", "y", "b", "x"]), v(&["a", "y", "b"])));
        assert_eq!(moved(&pins, &shown, "y", 2), (v(&["a", "b", "y", "x"]), v(&["a", "b"])));
        assert_eq!(moved(&[], &v(&["x", "y"]), "y", 0), (v(&["y", "x"]), v(&[])));
    }
    #[test]
    fn a_pin_that_cannot_be_shown_is_not_lost() {
        let pins = v(&["gone first", "a", "gone", "b"]);
        let shown = v(&["a", "b"]);
        assert_eq!(moved(&pins, &shown, "b", 0).1, v(&["gone first", "b", "a", "gone"]));
        assert_eq!(moved(&pins, &shown, "a", 1).1, v(&["gone first", "b", "a", "gone"]));
        assert_eq!(moved(&pins, &shown, "a", 0).1, pins);
    }
}
