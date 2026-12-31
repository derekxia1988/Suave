//! The clipboard history inside the search: asked for with Ctrl+H or with the line "Clipboard history", shown only then, and forgotten
//! when the search closes. What there is comes from Windows (os/history.rs); nothing of it is kept or written down.
use super::*;
use crate::os::history::{Clip, History};
use crate::sys::Clipping;

/// So high is one of them, and so many are seen at once.
pub const CLIP_ROW: f32 = 58.0;
pub const CLIP_ROWS: usize = 6;

/// What is asked of Windows while the search shows what was copied.
#[derive(Default)]
pub struct Clips {
    /// None until Windows has answered.
    pub told: Option<Told>,
}
pub enum Told {
    /// Newest first, with the pictures ready to be drawn.
    Listed(Vec<(Clip, Option<Kept>)>),
    Off,
    Refused,
}

/// Is this somebody who looks for the history by its name? From "clip" on.
fn offered(query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.len() >= 4 && "clipboard history".starts_with(&q)
}
/// Has it all of these words in it?
fn matches(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| text.contains(w))
}
/// The first two lines with something on them, each without the air around it, and tabs as one space.
pub fn lines(text: &str) -> [String; 2] {
    let mut all = text.lines().map(|l| l.replace('\t', " ").trim().to_string()).filter(|l| !l.is_empty());
    [all.next().unwrap_or_default(), all.next().unwrap_or_default()]
}

impl Shell {
    /// Ctrl+H, or the line in the search.
    pub(crate) fn clips_open(&mut self) {
        self.deeds(None);
        self.clips = Some(Clips::default());
        self.query = Field::default();
        self.sys.clips(Clipping::List);
        self.find();
    }
    /// Back to the apps.
    pub(crate) fn clips_close(&mut self) {
        self.clips = None;
        self.query = Field::default();
        self.find();
    }
    /// The line that offers it, in the answers to what was typed.
    pub(crate) fn clips_offer(q: &str, out: &mut Vec<Hit>) {
        if offered(q) {
            out.push(Hit { title: "Clipboard history".into(), note: "Ctrl+H".into(), what: What::History });
        }
    }
    /// What stands in the list while the history is shown: what matches what was typed, newest first, and at the far end the way to
    /// empty it.
    pub(crate) fn clips_find(&mut self) {
        let q = self.query.text.trim().to_string();
        self.grid = false;
        self.files.clear();
        let all = match self.clips.as_ref().and_then(|c| c.told.as_ref()) {
            Some(Told::Listed(all)) => all.as_slice(),
            _ => &[],
        };
        let mut hits: Vec<Hit> = all
            .iter()
            .enumerate()
            .filter(|(_, (c, _))| matches(&c.text, &q))
            .map(|(n, (c, _))| Hit { title: String::new(), note: String::new(), what: What::Clip(n, c.id.clone()) })
            .collect();
        if !hits.is_empty() && q.is_empty() {
            hits.push(Hit { title: "Clear all".into(), note: String::new(), what: What::ClipClear });
        }
        self.hits = hits;
        self.sel = (!self.hits.is_empty()).then_some(0);
        self.mark = None;
        self.scroll.set(0.0);
        self.settle();
    }
    pub(crate) fn clips_told(&mut self, history: History) {
        if self.open != Some(Panel::Start) || self.clips.is_none() {
            return;
        }
        let told = match history {
            History::Listed(all) => Told::Listed(all.into_iter().map(|mut c| (c.picture.take().and_then(Kept::new), c)).map(|(k, c)| (c, k)).collect()),
            History::Off => Told::Off,
            History::Refused | History::Failed => Told::Refused,
        };
        if let Some(c) = &mut self.clips {
            c.told = Some(told);
        }
        let (at, up) = (self.sel, self.scroll.goal);
        self.clips_find();
        // What was chosen stays where it was, as when one above it was taken away.
        self.sel = at.filter(|_| !self.hits.is_empty()).map(|i| i.min(self.hits.len() - 1)).or(self.sel);
        self.scroll.set(up.min(self.clips_most()));
    }
    /// The one in row `i` is wanted again.
    pub(crate) fn clip_pick(&mut self, i: usize) {
        match self.hits.get(i).map(|h| h.what.clone()) {
            Some(What::Clip(_, id)) => {
                // The panel stays until Windows has taken it: only a program in front may ask that.
                if self.discreet {
                    self.show(None);
                } else {
                    self.sys.clips(Clipping::Put(id));
                }
            }
            Some(What::ClipClear) => self.act(Id::ClipClear),
            _ => {}
        }
    }
    /// It is on the clipboard now, or Windows did not take it.
    pub(crate) fn clip_put(&mut self, done: bool) {
        if done && self.open == Some(Panel::Start) && self.clips.is_some() {
            self.show(None);
        } else if !done {
            self.say("Clipboard history", "suave:clips", "It could not be copied", "Open the history again and try once more", 6);
        }
    }
    pub(crate) fn clip_remove(&mut self, i: usize) {
        let Some(What::Clip(n, id)) = self.hits.get(i).map(|h| h.what.clone()) else { return };
        if let Some(Told::Listed(all)) = self.clips.as_mut().and_then(|c| c.told.as_mut()) {
            // Gone from the list at once; Windows is told, and then asked what there is.
            if n < all.len() {
                all.remove(n);
            }
        }
        self.sys.clips(Clipping::Remove(id));
        let (at, up) = (self.sel, self.scroll.goal);
        self.clips_find();
        self.sel = at.filter(|_| !self.hits.is_empty()).map(|i| i.min(self.hits.len() - 1));
        self.scroll.set(up.min(self.clips_most()));
    }
    pub(crate) fn clips_clear(&mut self) {
        self.sys.clips(Clipping::Clear);
        if let Some(c) = &mut self.clips {
            c.told = Some(Told::Listed(vec![]));
        }
        self.clips_find();
    }
    /// How high the list is.
    pub(crate) fn clips_h(&self) -> f32 {
        self.hits.len().clamp(1, CLIP_ROWS) as f32 * CLIP_ROW + if self.hits.is_empty() { 30.0 } else { 4.0 }
    }
    /// How far it can be rolled towards the older ones.
    pub(crate) fn clips_most(&self) -> f32 {
        self.hits.len().saturating_sub(CLIP_ROWS) as f32 * CLIP_ROW
    }
    /// Roll until row `i` is seen whole.
    pub(crate) fn clips_show(&mut self, i: usize) {
        let (low, high) = (i as f32 * CLIP_ROW, CLIP_ROWS as f32 * CLIP_ROW);
        let up = self.scroll.goal;
        self.scroll.go(if low < up {
            low
        } else if low + CLIP_ROW > up + high {
            low + CLIP_ROW - high
        } else {
            up
        });
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_history_is_offered_to_who_asks_for_it_by_name() {
        for yes in ["clip", "Clipb", " clipboard ", "clipboard h", "CLIPBOARD HISTORY"] {
            assert!(offered(yes), "{yes}");
        }
        for no in ["", "c", "cli", "history", "clips", "clipboard histories", "paint"] {
            assert!(!offered(no), "{no}");
        }
    }
    #[test]
    fn typing_keeps_what_has_all_the_words() {
        let text = "Meet Ana at the Harbour\nat ten";
        assert!(matches(text, "") && matches(text, "ana harbour") && matches(text, "TEN") && !matches(text, "ana station"));
    }
    #[test]
    fn two_lines_of_a_text_are_shown() {
        assert_eq!(lines("\n\n  first\tone  \n\n\nsecond\nthird"), ["first one".to_string(), "second".to_string()]);
        assert_eq!(lines("only"), ["only".to_string(), String::new()]);
        assert_eq!(lines("  \n\t"), [String::new(), String::new()]);
    }
}
