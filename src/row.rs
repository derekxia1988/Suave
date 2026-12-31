//! Which apps stand in the dock, and in which order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    /// Its windows, in the order they came.
    pub windows: Vec<isize>,
}
/// Pinned ones first, as they are pinned. Then those with windows, and each keeps its place for as long as it has one: whoever comes
/// later stands further to the right. `was`: the row before this one.
pub fn row(pins: &[String], open: &[(String, isize)], was: &[App]) -> Vec<App> {
    let mut all: Vec<App> = vec![];
    let old = was.iter().map(|a| &a.id).filter(|id| open.iter().any(|o| o.0 == **id));
    for id in pins.iter().chain(old).chain(open.iter().map(|o| &o.0)) {
        if !all.iter().any(|a| a.id == *id) {
            let windows = open.iter().filter(|o| o.0 == *id).map(|o| o.1).collect();
            all.push(App { id: id.clone(), windows });
        }
    }
    all
}

/// A title without the little wheel that some programs turn in front of it. Nobody needs to see that in the bar, and every turn of it
/// would cost a new picture.
pub fn steady(title: &str) -> &str {
    let wheel = |c: char| matches!(c, '\u{2800}'..='\u{28FF}' | '\u{25D0}'..='\u{25D3}' | '\u{2722}'..='\u{273F}' | '\u{00B7}' | '|' | '/' | '-' | '\\' | '*');
    let mut rest = title.chars();
    match (rest.next(), rest.next()) {
        (Some(c), Some(' ')) if wheel(c) => rest.as_str().trim_start(),
        _ => title,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn ids(r: &[App]) -> Vec<&str> {
        r.iter().map(|a| a.id.as_str()).collect()
    }
    #[test]
    fn everybody_keeps_their_place() {
        let pins = ["files".to_string(), "mail".into()];
        let open = |l: &[(&str, isize)]| l.iter().map(|(a, w)| (a.to_string(), *w)).collect::<Vec<_>>();
        let one = row(&pins, &open(&[("game", 1), ("mail", 2), ("notes", 3)]), &[]);
        assert_eq!(ids(&one), ["files", "mail", "game", "notes"]);
        // Windows lists them in another order now, and one has a second window.
        let two = row(&pins, &open(&[("notes", 3), ("game", 1), ("notes", 9), ("paint", 4)]), &one);
        assert_eq!(ids(&two), ["files", "mail", "game", "notes", "paint"]);
        assert_eq!(two[3].windows, [3, 9]);
        assert_eq!(ids(&row(&pins, &[], &two)), ["files", "mail"]);
    }
    #[test]
    fn a_wheel_in_a_title_stands_still() {
        for t in ["\u{280B} Building", "\u{2819} Building", "\u{2733} Building", "- Building", "Building"] {
            assert_eq!(steady(t), "Building");
        }
        for t in ["", "-", "/", "-x", "a b", "*.txt - Notepad", "\u{1F600} hello"] {
            assert_eq!(steady(t), t);
        }
    }
}
