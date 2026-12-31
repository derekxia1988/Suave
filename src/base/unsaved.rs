//! Whether a window says in its title that there is something unsaved in it, the way many editors do: "*notes - Notepad",
//! "● main.rs - Code", "report.txt* - Editor". It is only what the program says about itself; no more than "may" follows from it.

pub fn unsaved(title: &str) -> bool {
    let title = title.trim();
    let marks = ['*', '●', '•'];
    // At the start, but a row of stars is decoration.
    let mut first = title.chars();
    let start = first.next().is_some_and(|c| marks.contains(&c)) && first.next().is_some_and(|c| !marks.contains(&c));
    // Or at the end of the name of the file, before the name of the program.
    let name = title.rsplit_once(" - ").map_or(title, |(name, _)| name).trim_end();
    let mut last = name.chars().rev();
    let end = last.next().is_some_and(|c| marks.contains(&c)) && last.next().is_some_and(|c| !marks.contains(&c));
    start || end
}

/// "Notepad may have unsaved work", "Notepad and Paint ...", "3 programs ...". Nothing when there is nobody to name: that would
/// say more than is known.
pub fn warning(names: &[String]) -> Option<String> {
    let who = match names {
        [] => return None,
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        more => format!("{} programs", more.len()),
    };
    Some(format!("{who} may have unsaved work"))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn marks_in_titles_are_read() {
        for t in ["*Untitled - Notepad", "● main.rs - suave - Visual Studio Code", "• draft - Sublime Text", "report.txt * - Editor", "*new 1 - Notepad++", "notes.md*"] {
            assert!(unsaved(t), "{t}");
        }
        for t in ["Untitled - Notepad", "", "*", "** Sale ** - Shop", "5 * 3 = 15 - Calculator", "Pictures - File Explorer", "a* - b - c", "***"] {
            assert!(!unsaved(t), "{t}");
        }
    }
    #[test]
    fn who_is_named() {
        let n = |v: &[&str]| warning(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(n(&[]), None);
        assert_eq!(n(&["Paint"]).unwrap(), "Paint may have unsaved work");
        assert_eq!(n(&["Paint", "Notepad"]).unwrap(), "Paint and Notepad may have unsaved work");
        assert_eq!(n(&["a", "b", "c"]).unwrap(), "3 programs may have unsaved work");
    }
}
