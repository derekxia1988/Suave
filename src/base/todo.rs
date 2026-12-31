//! The to-do list: what is on it, in which order, and the small file it is kept in. Open ones stand before the ticked ones.

/// No more than this can be added, and no line longer than that. What somebody wrote into the file by hand is all kept.
pub const MOST: usize = 100;
pub const LONGEST: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// Stays with it while it moves about; not written down.
    pub key: u32,
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub tasks: Vec<Task>,
    next: u32,
}

/// One line, without what cannot be shown and not longer than `most`. Nothing for an empty one.
fn tidy(text: &str, most: usize) -> Option<String> {
    let t: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t: String = t.trim().chars().take(most).collect();
    let t = t.trim_end();
    (!t.is_empty()).then(|| t.to_string())
}

impl List {
    pub fn full(&self) -> bool {
        self.tasks.len() >= MOST
    }
    pub fn open(&self) -> usize {
        self.tasks.iter().filter(|t| !t.done).count()
    }
    pub fn at(&self, key: u32) -> Option<usize> {
        self.tasks.iter().position(|t| t.key == key)
    }
    fn make(&mut self, text: String, done: bool) -> Task {
        self.next += 1;
        Task { key: self.next, text, done }
    }
    /// Put it after the other open ones. Says which it is, or nothing if there is nothing to put there or no room.
    pub fn add(&mut self, text: &str) -> Option<u32> {
        if self.full() {
            return None;
        }
        let t = self.make(tidy(text, LONGEST)?, false);
        let key = t.key;
        self.tasks.insert(self.open(), t);
        Some(key)
    }
    /// Tick it, or take the tick away. A ticked one goes to the end, an open one back to the end of the open ones.
    pub fn toggle(&mut self, key: u32) -> bool {
        let Some(i) = self.at(key) else { return false };
        let mut t = self.tasks.remove(i);
        t.done = !t.done;
        let to = if t.done { self.tasks.len() } else { self.open() };
        self.tasks.insert(to, t);
        true
    }
    /// Takes these out, and says where each of them was, so that they can be brought back.
    pub fn take(&mut self, gone: impl Fn(&Task) -> bool) -> Vec<(usize, Task)> {
        let (mut taken, mut at) = (vec![], 0);
        self.tasks.retain(|t| {
            at += 1;
            let out = gone(t);
            if out {
                taken.push((at - 1, t.clone()));
            }
            !out
        });
        taken
    }
    /// Back to where they were, as far as their own kind reaches, and as many as there is room for.
    pub fn put_back(&mut self, taken: Vec<(usize, Task)>) {
        for (at, t) in taken {
            if self.full() || self.at(t.key).is_some() {
                continue;
            }
            let open = self.open();
            let (from, past) = if t.done { (open, self.tasks.len()) } else { (0, open) };
            self.tasks.insert(at.clamp(from, past), t);
        }
    }
    /// Pull it to this place, as far as its own kind reaches. Says whether anything moved.
    pub fn move_to(&mut self, key: u32, to: usize) -> bool {
        let Some(i) = self.at(key) else { return false };
        let open = self.open();
        let (from, past) = if self.tasks[i].done { (open, self.tasks.len()) } else { (0, open) };
        let to = to.clamp(from, past - 1);
        if to == i {
            return false;
        }
        let t = self.tasks.remove(i);
        self.tasks.insert(to, t);
        true
    }
    /// "- [ ] buy milk", one to a line. A line without a box is an open one; only empty lines are left out, so that nothing that
    /// was written there is lost when the list is written again.
    pub fn read(text: &str) -> List {
        List::read_after(text, 0)
    }
    /// The same, with keys that come after this one.
    fn read_after(text: &str, next: u32) -> List {
        let mut all = List { tasks: vec![], next };
        let mut done = vec![];
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line).trim_start();
            let (rest, ticked) = match line.get(..3) {
                Some("[ ]") => (&line[3..], false),
                Some("[x]" | "[X]") => (&line[3..], true),
                _ => (line, false),
            };
            if let Some(t) = tidy(rest, usize::MAX) {
                let t = all.make(t, ticked);
                if ticked {
                    done.push(t);
                } else {
                    all.tasks.push(t);
                }
            }
        }
        all.tasks.append(&mut done);
        all
    }
    pub fn written(&self) -> String {
        self.tasks.iter().map(|t| format!("- [{}] {}\n", if t.done { 'x' } else { ' ' }, t.text)).collect()
    }
    /// The file says `text` now; `known` is what it said when it was read or written last. What stands in it counts, and what was
    /// added here in the meantime goes after that; what was taken away or ticked here stays so. Says whether there was any of that, so that it
    /// has to be written.
    pub fn take_over(&mut self, known: &str, text: &str) -> bool {
        let mut read = List::read_after(text, self.next);
        let mut old = List::read(known).tasks;
        let mut more = false;
        for t in std::mem::take(&mut self.tasks) {
            if let Some(i) = old.iter().position(|o| o.done == t.done && o.text == t.text) {
                old.remove(i);
                continue;
            }
            let new = read.make(t.text, t.done);
            let to = if new.done { read.tasks.len() } else { read.open() };
            read.tasks.insert(to, new);
            more = true;
        }
        // What was known and is not here any more was taken away here, or has become another one.
        for o in old {
            if let Some(i) = read.tasks.iter().position(|t| t.done == o.done && t.text == o.text) {
                read.tasks.remove(i);
                more = true;
            }
        }
        *self = read;
        more
    }
}

/// "todo buy milk", "to do: buy milk": what is to be added, if that was typed.
pub fn asked(typed: &str) -> Option<&str> {
    let t = typed.trim_start();
    for word in ["todo", "to do", "to-do"] {
        if t.get(..word.len()).is_some_and(|w| w.eq_ignore_ascii_case(word)) {
            let rest = &t[word.len()..];
            let rest = rest.strip_prefix(':').or_else(|| rest.starts_with(' ').then_some(rest))?;
            return Some(rest.trim()).filter(|r| !r.is_empty());
        }
    }
    None
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn what_was_done_on_two_screens_at_once_all_counts() {
        let known = "- [ ] a\n- [ ] b\n- [ ] c\n";
        // Here a is ticked and b taken away; there d has been added meanwhile.
        let mut here = List::read(known);
        let (a, b) = (here.tasks[0].key, here.tasks[1].key);
        here.toggle(a);
        here.take(|t| t.key == b);
        assert!(here.take_over(known, "- [ ] a\n- [ ] b\n- [ ] c\n- [ ] d\n"));
        let mut all: Vec<String> = here.written().lines().map(str::to_string).collect();
        all.sort();
        assert_eq!(all, ["- [ ] c", "- [ ] d", "- [x] a"]);
        // Of two that are alike one goes, not both.
        let mut here = List::read("- [ ] a\n- [ ] a\n");
        let first = here.tasks[0].key;
        here.take(|t| t.key == first);
        assert!(here.take_over("- [ ] a\n- [ ] a\n", "- [ ] a\n- [ ] a\n"));
        assert_eq!(here.written(), "- [ ] a\n");
        // Only put in another order there: that order counts, and there is nothing to say.
        let mut here = List::read(known);
        assert!(!here.take_over(known, "- [ ] c\n- [ ] a\n- [ ] b\n"));
        assert_eq!(here.written(), "- [ ] c\n- [ ] a\n- [ ] b\n");
    }
    fn texts(l: &List) -> Vec<(&str, bool)> {
        l.tasks.iter().map(|t| (t.text.as_str(), t.done)).collect()
    }
    #[test]
    fn ticked_ones_go_to_the_end_and_come_back() {
        let mut l = List::default();
        let a = l.add("a").unwrap();
        let b = l.add("b").unwrap();
        let c = l.add("c").unwrap();
        assert!(l.toggle(a) && l.toggle(b));
        assert_eq!(texts(&l), [("c", false), ("a", true), ("b", true)]);
        l.add("d");
        assert_eq!(texts(&l), [("c", false), ("d", false), ("a", true), ("b", true)]);
        l.toggle(b);
        assert_eq!(texts(&l), [("c", false), ("d", false), ("b", false), ("a", true)]);
        assert_eq!(l.open(), 3);
        l.take(|t| t.done);
        assert_eq!(l.tasks.len(), 3);
        assert!(l.take(|t| t.key == c).len() == 1 && l.take(|t| t.key == c).is_empty() && !l.toggle(c));
    }
    #[test]
    fn what_was_taken_out_comes_back_to_where_it_was() {
        let mut l = List::default();
        let keys: Vec<u32> = ["a", "b", "c", "d"].iter().map(|t| l.add(t).unwrap()).collect();
        l.toggle(keys[0]);
        l.toggle(keys[2]);
        let was = l.clone();
        let done = l.take(|t| t.done);
        assert_eq!(texts(&l), [("b", false), ("d", false)]);
        l.put_back(done.clone());
        assert_eq!(l, was);
        // Brought back twice it is there once.
        l.put_back(done);
        assert_eq!(l, was);
        let one = l.take(|t| t.key == keys[1]);
        l.add("e");
        l.put_back(one);
        assert_eq!(texts(&l), [("b", false), ("d", false), ("e", false), ("a", true), ("c", true)]);
    }
    #[test]
    fn pulled_ones_stay_among_their_kind() {
        let mut l = List::default();
        let keys: Vec<u32> = ["a", "b", "c", "d"].iter().map(|t| l.add(t).unwrap()).collect();
        l.toggle(keys[3]);
        assert!(l.move_to(keys[0], 2));
        assert_eq!(texts(&l), [("b", false), ("c", false), ("a", false), ("d", true)]);
        assert!(!l.move_to(keys[0], 9), "not below the ticked ones");
        assert!(l.move_to(keys[0], 0));
        assert!(!l.move_to(keys[3], 0), "a ticked one does not go up among the open ones");
        assert!(!l.move_to(999, 0));
    }
    #[test]
    fn the_file_is_plain_and_comes_back() {
        let mut l = List::default();
        l.add("buy milk");
        let b = l.add("call [x] Ana").unwrap();
        l.toggle(b);
        let text = l.written();
        assert_eq!(text, "- [ ] buy milk\n- [x] call [x] Ana\n");
        assert_eq!(texts(&List::read(&text)), texts(&l));
        // Written by hand.
        let l = List::read("\u{feff}# my list\n\n[X] done\n* plain line\n- [ ]   spaced  \r\n- [ ] \n");
        assert_eq!(texts(&l), [("# my list", false), ("plain line", false), ("spaced", false), ("done", true)]);
    }
    #[test]
    fn it_has_an_end_but_loses_nothing() {
        let many = format!("{}{}\n", "x\n".repeat(150), "long ".repeat(80));
        let mut l = List::read(&many);
        assert_eq!((l.tasks.len(), l.add("more")), (151, None));
        assert_eq!(List::read(&l.written()).written(), l.written());
        assert_eq!(l.tasks[150].text.len(), 399);
        let mut l = List::default();
        assert_eq!((l.add("  "), l.add("\t\n")), (None, None));
        l.add(&"é".repeat(500));
        assert_eq!(l.tasks[0].text.chars().count(), LONGEST);
        l.add("two\nlines");
        assert_eq!(l.tasks[1].text, "two lines");
    }
    #[test]
    fn what_was_added_early_is_not_lost() {
        let mut l = List::default();
        let k = l.add("early").unwrap();
        l.toggle(k);
        l.add("early open");
        assert!(l.take_over("", "- [ ] old\n- [x] older\n"));
        assert_eq!(texts(&l), [("old", false), ("early open", false), ("older", true), ("early", true)]);
    }
    #[test]
    fn what_was_changed_in_the_file_by_hand_counts() {
        let known = "- [ ] a\n- [ ] a\n- [x] b\n";
        let mut l = List::read(known);
        let keys: Vec<u32> = l.tasks.iter().map(|t| t.key).collect();
        // Taken away, ticked and added in an editor, while one was added here.
        l.add("here");
        assert!(l.take_over(known, "- [x] a\n- [ ] by hand\n"));
        assert_eq!(texts(&l), [("by hand", false), ("here", false), ("a", true)]);
        assert!(l.tasks.iter().all(|t| !keys.contains(&t.key)), "a key is never given twice");
        // Nothing of ours: the file as it is, and nothing to write.
        let known = l.written();
        assert!(!l.take_over(&known, "- [ ] only this\n"));
        assert_eq!(texts(&l), [("only this", false)]);
    }
    #[test]
    fn what_asks_for_the_list() {
        assert_eq!(asked("todo buy milk"), Some("buy milk"));
        assert_eq!(asked("  To do: call Ana "), Some("call Ana"));
        assert_eq!(asked("to-do x"), Some("x"));
        assert_eq!(asked("todo:x"), Some("x"));
        for q in ["todo", "todo ", "todoist", "today", "to dos x", "é", "toé"] {
            assert_eq!(asked(q), None, "{q}");
        }
    }
    #[test]
    fn whatever_the_file_of_the_list_says_nothing_of_it_is_lost_by_writing_it_again() {
        use crate::base::chaos::Dice;
        let words = ["- ", "* ", "[ ] ", "[x] ", "[X]", "buy", "milk", "-", "*", "[", "]", "3 jan", "\u{feff}", ""];
        let mut d = Dice::new(12);
        for _ in 0..3000 {
            let text = d.words(&words, 40);
            let once = List::read(&text);
            let written = once.written();
            let twice = List::read(&written);
            let of = |l: &List| l.tasks.iter().map(|t| (t.done, t.text.clone())).collect::<Vec<_>>();
            assert_eq!(of(&twice), of(&once), "{text:?} was written as {written:?}");
            assert_eq!(twice.written(), written);
            // Every line with something on it is still a line.
            assert!(once.tasks.iter().all(|t| !t.text.trim().is_empty()));
        }
    }
}
