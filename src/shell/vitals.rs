//! The page about what keeps the computer busy: what was measured last, and the minute before it.
use super::*;
use crate::os::vitals::Vitals;
use std::collections::VecDeque;
use std::sync::Arc;

/// So many looks are kept, one for each second.
pub const KEPT: usize = 60;
/// The deep box of the processor, one of the others, a line of the programs, and what is between them.
pub const TALL: f32 = 128.0;
pub const CARD: f32 = 96.0;
pub const LINE: f32 = 36.0;
pub const GAP: f32 = 8.0;
/// Bytes a second that fill the box of the network at least, or a quiet line would look like a storm.
const QUIET: f32 = 256.0 * 1024.0;

/// What a line is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Of {
    Busy,
    Memory,
    Card(u64),
    Drive(char),
    Down,
    Up,
}
pub struct Chart {
    pub now: Arc<Vitals>,
    past: Vec<(Of, VecDeque<f32>)>,
    /// How far the newest look has come in from the right.
    pub flow: Spring,
    /// What fills the box of the network, before the last look and since.
    top: (f32, f32),
}
impl Chart {
    pub fn new() -> Chart {
        Chart { now: Default::default(), past: vec![], flow: Spring::unit(1.0, 9.0), top: (QUIET, QUIET) }
    }
    /// Somebody opens the page. The boxes stay as they were the last time, the lines begin anew.
    pub fn begin(&mut self) {
        self.past.clear();
        self.top = (QUIET, QUIET);
        self.flow.set(1.0);
    }
    pub fn told(&mut self, v: Arc<Vitals>) {
        let mut seen = vec![(Of::Busy, v.busy), (Of::Memory, v.memory.full()), (Of::Down, v.down as f32), (Of::Up, v.up as f32)];
        seen.extend(v.cards.iter().map(|c| (Of::Card(c.id), c.busy)));
        seen.extend(v.drives.iter().map(|d| (Of::Drive(d.letter), d.busy)));
        self.past.retain(|p| seen.iter().any(|s| s.0 == p.0));
        for (of, v) in seen {
            let k = self.past.iter().position(|p| p.0 == of).unwrap_or_else(|| {
                self.past.push((of, VecDeque::with_capacity(KEPT + 1)));
                self.past.len() - 1
            });
            let line = &mut self.past[k].1;
            // One more than is seen, for it leaves at the left while the newest comes in.
            if line.len() > KEPT {
                line.pop_front();
            }
            line.push_back(v);
        }
        let most = self.line(Of::Down).chain(self.line(Of::Up)).fold(QUIET, f32::max);
        self.top = (self.top.1, most);
        self.now = v;
        self.flow.set(0.0);
        self.flow.go(1.0);
    }
    /// The last minute of it, the oldest first.
    pub fn line(&self, of: Of) -> impl Iterator<Item = f32> + '_ {
        self.past.iter().filter(move |p| p.0 == of).flat_map(|p| p.1.iter().copied())
    }
    /// What fills the box of the network just now.
    pub fn most(&self) -> f32 {
        self.top.0 + (self.top.1 - self.top.0) * self.flow.x.clamp(0.0, 1.0)
    }
    /// The small boxes: the memory, the cards and the drives.
    pub fn boxes(&self) -> usize {
        1 + self.now.cards.len() + self.now.drives.len()
    }
    /// How long the page is between its ends.
    pub fn deep(&self) -> f32 {
        use quick::{FOOT, HEAD, NAME};
        let small = self.boxes().div_ceil(2) as f32 * (CARD + GAP);
        HEAD + TALL + GAP + small + CARD + NAME + self.now.top.len().max(1) as f32 * LINE + FOOT
    }
}
impl Shell {
    pub(crate) fn vitals_told(&mut self, v: Arc<Vitals>) {
        // One that was under way when the page was left.
        if self.open != Some(Panel::Quick) || self.page != Page::Load {
            return;
        }
        for p in &v.top {
            if !self.called.contains_key(&p.exe) {
                self.called.insert(p.exe.clone(), p.name.clone());
            }
            self.want(&p.exe);
        }
        self.vitals.told(v);
        if self.still {
            self.vitals.flow.set(1.0);
        }
        self.dirty = true;
        self.settle();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::os::vitals::{Card, Drive, Memory};
    fn look(busy: f32, down: f64) -> Arc<Vitals> {
        Arc::new(Vitals { busy, down, memory: Memory { used: 1, total: 4, ..Default::default() }, ..Default::default() })
    }
    #[test]
    fn a_minute_is_kept_and_one_that_leaves() {
        let mut c = Chart::new();
        (0..200).for_each(|k| c.told(look(k as f32, 0.0)));
        let line: Vec<f32> = c.line(Of::Busy).collect();
        assert_eq!((line.len(), line[0], line[KEPT]), (KEPT + 1, 139.0, 199.0));
        assert_eq!(c.line(Of::Memory).last(), Some(0.25));
        assert_eq!(c.line(Of::Drive('C')).count(), 0);
        c.begin();
        assert_eq!((c.line(Of::Busy).count(), c.now.busy), (0, 199.0));
    }
    #[test]
    fn what_is_pulled_out_is_forgotten() {
        let mut c = Chart::new();
        let with = |d: &str| Arc::new(Vitals { drives: d.chars().map(|letter| Drive { letter, busy: 0.5, ..Default::default() }).collect(), ..Default::default() });
        for d in ["CD", "C", "CD"] {
            c.told(with(d));
        }
        assert_eq!((c.line(Of::Drive('C')).count(), c.line(Of::Drive('D')).count()), (3, 1));
    }
    #[test]
    fn the_box_of_the_network_grows_with_what_goes_through() {
        let mut c = Chart::new();
        c.told(look(0.0, 10.0));
        assert_eq!(c.most(), QUIET);
        c.told(look(0.0, 1e7));
        assert_eq!(c.most(), QUIET, "it begins where it was");
        c.flow.set(1.0);
        assert_eq!(c.most(), 1e7);
        c.flow.set(0.5);
        assert!(c.most() > QUIET && c.most() < 1e7);
    }
    #[test]
    fn the_page_has_room_for_every_box() {
        let mut c = Chart::new();
        let bare = c.deep();
        c.now = Arc::new(Vitals { cards: vec![Card::default()], ..Default::default() });
        assert_eq!((c.boxes(), c.deep()), (2, bare));
        c.now = Arc::new(Vitals { cards: vec![Card::default()], drives: vec![Drive::default(); 2], top: vec![Default::default(); 6], ..Default::default() });
        assert_eq!((c.boxes(), c.deep()), (4, bare + CARD + GAP + 5.0 * LINE));
    }
}
