//! Quick settings and the settings by the keyboard. Whatever can be clicked there says where it is while it is drawn, and that is all the keys
//! need: Tab goes from one to the next, the arrows to what lies that way, Enter and Space do what a click does.
use super::*;
use crate::settings;
use crate::tile::Way;

/// Something in the panel that can be clicked: where it is, also when it is scrolled out of sight, and whether it is scrolled at all.
#[derive(Clone, PartialEq, Debug)]
pub struct Stop {
    pub id: Id,
    pub at: Rect,
    pub rolls: bool,
}
/// One after the other as they were drawn, each once. A button that lies in the left half of a larger one comes before that: it was only drawn
/// later so that it takes the click.
pub fn in_line(all: impl Iterator<Item = Stop>) -> Vec<Stop> {
    let mut out: Vec<Stop> = vec![];
    for s in all.filter(|s| s.at.w > 0.5) {
        if let Some(o) = out.iter_mut().find(|o| o.id == s.id) {
            // A line and the switch at its end: the whole line.
            if s.at.w * s.at.h > o.at.w * o.at.h {
                o.at = s.at;
            }
            continue;
        }
        let inside = out.iter().position(|o| o.at.has(s.at.cx(), s.at.cy()) && s.at.cx() < o.at.cx());
        out.insert(inside.unwrap_or(out.len()), s);
    }
    out
}
/// What lies that way: the nearest, and what is in line goes before what is not.
pub fn toward(all: &[Stop], from: usize, way: Way) -> Option<usize> {
    let me = all.get(from)?.at;
    let score = |r: Rect| {
        // How far it is, and how far off the line. Of two that are both in line, the one whose middle is nearer.
        let aside = if matches!(way, Way::Left | Way::Right) { (me.cy() - r.cy()).abs() } else { (me.cx() - r.cx()).abs() };
        let (on, off, passed) = match way {
            Way::Left => (me.x - r.right(), apart((me.y, me.bottom()), (r.y, r.bottom())), me.cx() - r.cx()),
            Way::Right => (r.x - me.right(), apart((me.y, me.bottom()), (r.y, r.bottom())), r.cx() - me.cx()),
            Way::Up => (me.y - r.bottom(), apart((me.x, me.right()), (r.x, r.right())), me.cy() - r.cy()),
            Way::Down => (r.y - me.bottom(), apart((me.x, me.right()), (r.x, r.right())), r.cy() - me.cy()),
        };
        // One in the other counts by their middles.
        (passed > 1.0 && on > -me.w.min(me.h).max(24.0) - 1.0).then_some(on.max(0.0) + off * 4.0 + 0.05 * aside)
    };
    // To the side only what is in the same line: whoever goes right does not mean the line below.
    let level = matches!(way, Way::Left | Way::Right);
    let near = all.iter().enumerate().filter(|(n, s)| *n != from && (!level || apart((me.y, me.bottom()), (s.at.y, s.at.bottom())) == 0.0));
    near.filter_map(|(n, s)| Some((n, score(s.at)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0)
}
/// What takes away more than one thing at once. The keys never come to stand on it by themselves.
fn grave(id: &Id) -> bool {
    matches!(id, Id::Clear | Id::Reset | Id::Restart | Id::Off | Id::Sleep | Id::SignOut | Id::Hibernate | Id::Lock)
}
/// Who comes after one that is gone, the cross of a line for example with its line: another of its kind, or else whatever is nearest.
fn heir<'a>(all: &'a [Stop], was: &Stop) -> Option<&'a Stop> {
    let far = |s: &Stop| (s.at.cx() - was.at.cx()).abs() + (s.at.cy() - was.at.cy()).abs();
    let kind = std::mem::discriminant(&was.id);
    let of = |same: bool| {
        let fits = move |s: &&Stop| s.rolls == was.rolls && s.id != Id::Back && !grave(&s.id) && (!same || std::mem::discriminant(&s.id) == kind);
        all.iter().filter(fits).min_by(|a, b| far(a).total_cmp(&far(b)))
    };
    of(true).filter(|s| far(s) < 160.0).or_else(|| of(false))
}
fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    (b.0 - a.1).max(a.0 - b.1).max(0.0)
}

impl Shell {
    /// Is it all drawn and in its place, so that the ring can stand on something?
    pub(crate) fn reaches(&self) -> bool {
        self.open == Some(Panel::Quick) && self.by_key
    }
    /// The panel has been drawn, and this is what is on it. If what the keys were on is gone, they go to what stands nearest to where it was; with
    /// another page to what leads back, or to the first there is.
    pub(crate) fn stops_are(&mut self, stops: Vec<Stop>) {
        self.stops = stops;
        if !self.reaches() || self.page_in.x < 0.6 {
            return;
        }
        if let Some(s) = self.reach.as_ref().and_then(|r| self.stops.iter().find(|s| s.id == *r)) {
            return self.reach_was = Some((self.page, s.clone()));
        }
        let new = match self.reach_was.take().filter(|w| w.0 == self.page) {
            Some((_, was)) => heir(&self.stops, &was),
            None => {
                // All of the settings are behind the gear.
                let from = Id::Go(if self.page_was.setting().is_some() { Page::Look } else { self.page_was });
                let back = self.stops.iter().find(|s| s.id == from && self.page == Page::Main);
                back.or_else(|| self.stops.iter().find(|s| s.id != Id::Back && !grave(&s.id)))
            }
        };
        self.reach = new.or(self.stops.first()).map(|s| s.id.clone());
    }
    /// The pointer has taken over.
    pub(crate) fn reach_off(&mut self) {
        self.by_key = false;
    }
    fn typing_there(&self) -> bool {
        self.settings.typing || matches!(self.page, Page::Calendar | Page::Weather) && self.diary.typing.is_some()
    }
    pub(crate) fn reach_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        if self.typing_there() {
            if k != VK_TAB {
                return if self.settings.typing { self.address_key(k, ctrl, shift) } else { self.calendar_field(None, Some((k, ctrl, shift))) };
            }
            (self.settings.typing, self.diary.typing) = (false, None);
        }
        let way = match k {
            VK_LEFT => Some(Way::Left),
            VK_RIGHT => Some(Way::Right),
            VK_UP => Some(Way::Up),
            VK_DOWN => Some(Way::Down),
            _ => None,
        };
        let now = self.reach.as_ref().filter(|_| self.by_key).and_then(|r| self.stops.iter().position(|s| s.id == *r));
        self.dirty = true;
        if self.stops.is_empty() {
            return;
        }
        let last = self.stops.len() - 1;
        let to = match (now, k) {
            (_, VK_BACK) if self.page != Page::Main => {
                self.by_key = true;
                return self.quick(Page::Main);
            }
            (_, VK_PRIOR | VK_NEXT) => return self.roll(if k == VK_PRIOR { -1.0 } else { 1.0 } * self.quick_h() * 0.7),
            (_, VK_HOME) => 0,
            (_, VK_END) => last,
            // The first key only shows where one is.
            (None, VK_TAB) if shift => last,
            (None, _) if way.is_some() || k == VK_TAB => self.stops.iter().position(|s| s.id != Id::Back).unwrap_or(0),
            (Some(n), VK_TAB) => (n + if shift { last } else { 1 }) % (last + 1),
            (Some(n), VK_RETURN | VK_SPACE) => {
                let s = self.stops[n].clone();
                // Scrolled away since then: nobody presses what they do not see.
                if self.bring(&s) {
                    return;
                }
                // The letter it makes comes next, and is not meant for a field that opens now.
                self.no_space = k == VK_SPACE;
                let id = s.id;
                return match id {
                    Id::Tray(which) => self.click_tray(which, Button::Left),
                    id => self.act(id),
                };
            }
            (Some(n), _) => {
                let Some(way) = way else { return };
                let id = self.stops[n].id.clone();
                if matches!(way, Way::Left | Way::Right) && self.tracks.iter().any(|t| t.0 == id) {
                    let s = self.stops[n].clone();
                    if self.bring(&s) {
                        return;
                    }
                    return self.nudge_track(&id, if way == Way::Left { -1.0 } else { 1.0 });
                }
                let Some(to) = toward(&self.stops, n, way).or_else(|| self.across(n, way)) else { return };
                to
            }
            _ => return,
        };
        self.by_key = true;
        let s = self.stops[to].clone();
        self.bring(&s);
        self.reach = Some(s.id);
    }
    /// Bring it into sight, with a little of what is around it. True if it was not there, nor on its way.
    fn bring(&mut self, s: &Stop) -> bool {
        if !s.rolls {
            return false;
        }
        // Where it will be once the page has come to rest.
        let (top, end) = self.sight();
        let y = s.at.y + self.page_up.x - self.page_up.goal;
        let by = if y < top + 10.0 { y - top - 10.0 } else { (y + s.at.h - end + 10.0).max(0.0) };
        let was = self.page_up.goal;
        if by != 0.0 {
            self.roll(by);
        }
        self.page_up.goal != was && (y + s.at.h < top + 4.0 || y > end - 4.0)
    }
    /// Between the names of the settings and the page beside them there is not always something in the same line.
    fn across(&self, from: usize, way: Way) -> Option<usize> {
        let me = &self.stops[from];
        self.page.setting()?;
        match (way, me.rolls) {
            (Way::Right, false) => {
                let far = |s: &Stop| (s.at.cy() - me.at.cy()).abs();
                self.stops.iter().enumerate().filter(|s| s.1.rolls).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|s| s.0)
            }
            (Way::Left, true) => self.stops.iter().position(|s| s.id == Id::Go(self.page)),
            _ => None,
        }
    }
    /// What is seen of a page that is scrolled: from where to where. The names of the settings stay above it.
    pub(crate) fn sight(&self) -> (f32, f32) {
        let at = self.end_box(self.hung(self.page.wide()), self.quick_h());
        (at.y + if self.page.setting().is_some() { self.pad(quick::TOP, quick::END) + quick::HEAD - 6.0 } else { 0.0 }, at.bottom())
    }
    fn roll(&mut self, by: f32) {
        self.roll_to(self.page_up.goal + by);
    }
    fn roll_to(&mut self, to: f32) {
        let most = (self.page_h(self.page) - self.quick_h()).max(0.0);
        self.page_up.go(to.clamp(0.0, most));
        self.dirty = true;
    }
    /// One step of what can be pulled.
    fn nudge_track(&mut self, id: &Id, by: f32) {
        let step = |v: f32| (v + by * 0.05).clamp(0.0, 1.0);
        match id {
            Id::Volume => self.volume_by(by * 0.04),
            Id::Slide(o) => {
                // The smallest step that changes anything: some only have a few values.
                let was = settings::stands(&self.prefs, *o).0;
                let to = (2..=50).map(|n| (was + by * 0.02 * n as f32).clamp(0.0, 1.0)).find(|v| {
                    let mut p = self.prefs.clone();
                    settings::slid(&mut p, *o, *v);
                    (settings::stands(&p, *o).0 - was) * by > 0.0
                });
                if let Some(v) = to {
                    self.slide_to(*o, v);
                    self.windows_now();
                }
            }
            Id::Warmth => self.pull_to(id, step(self.current.night.map_or(0.0, |n| n.warmth))),
            Id::Light => self.pull_to(id, step(self.light.unwrap_or(1.0))),
            // Only louder brings back a sound that was switched off.
            Id::Mic if self.sound.mic.muted && by < 0.0 => {}
            Id::Mic => self.pull_to(id, step(self.sound.mic.volume)),
            Id::App(i) => {
                if let Some(v) = self.sound.voices.get(*i).filter(|s| !s.muted || by > 0.0).map(|s| s.volume) {
                    self.pull_to(id, step(v));
                }
            }
            Id::Hue => {
                self.pull_to(id, (f32::from(self.prefs.hue.unwrap_or(0)) / 359.0 + by * 0.02).rem_euclid(1.0));
                self.windows_now();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::settings::Opt;
    fn at(id: Id, x: f32, y: f32, w: f32, h: f32) -> Stop {
        Stop { id, at: Rect { x, y, w, h }, rolls: false }
    }
    /// Much like the first page of quick settings.
    fn page() -> Vec<Stop> {
        let all = [
            at(Id::Go(Page::Net), 0.0, 0.0, 200.0, 60.0),
            at(Id::Wifi, 0.0, 0.0, 54.0, 60.0),
            at(Id::Go(Page::Blue), 208.0, 0.0, 200.0, 60.0),
            at(Id::Bluetooth, 208.0, 0.0, 54.0, 60.0),
            at(Id::Dark, 0.0, 70.0, 60.0, 50.0),
            at(Id::Night, 70.0, 70.0, 60.0, 50.0),
            at(Id::Awake, 140.0, 70.0, 60.0, 50.0),
            at(Id::Volume, 0.0, 130.0, 350.0, 50.0),
            at(Id::Go(Page::Sound), 362.0, 132.0, 46.0, 46.0),
            at(Id::Lock, 0.0, 200.0, 90.0, 46.0),
            at(Id::Power, 300.0, 200.0, 90.0, 46.0),
        ];
        in_line(all.into_iter())
    }
    #[test]
    fn a_switch_comes_before_the_words_it_stands_in() {
        let ids: Vec<Id> = page().into_iter().map(|s| s.id).collect();
        assert_eq!(ids[..5], [Id::Wifi, Id::Go(Page::Net), Id::Bluetooth, Id::Go(Page::Blue), Id::Dark]);
        // A cross at the right end comes after its line, and one that is there twice only counts once, as the larger one.
        let twice =
            [at(Id::Note(1), 0.0, 0.0, 300.0, 40.0), at(Id::NoteOff(1), 270.0, 5.0, 25.0, 30.0), at(Id::Mute, 250.0, 50.0, 50.0, 30.0), at(Id::Mute, 0.0, 45.0, 300.0, 40.0)];
        let line = in_line(twice.into_iter().chain([at(Id::Lock, 0.0, 0.0, 0.0, 10.0)]));
        assert_eq!(line.iter().map(|s| (s.id.clone(), s.at.w)).collect::<Vec<_>>(), [(Id::Note(1), 300.0), (Id::NoteOff(1), 25.0), (Id::Mute, 300.0)]);
    }
    #[test]
    fn the_arrows_go_where_they_point() {
        let all = page();
        let go = |from: Id, way| toward(&all, all.iter().position(|s| s.id == from).unwrap(), way).map(|n| all[n].id.clone());
        assert_eq!(
            [go(Id::Wifi, Way::Right), go(Id::Go(Page::Net), Way::Right), go(Id::Bluetooth, Way::Left)],
            [Some(Id::Go(Page::Net)), Some(Id::Bluetooth), Some(Id::Go(Page::Net))]
        );
        assert_eq!([go(Id::Wifi, Way::Down), go(Id::Dark, Way::Down), go(Id::Volume, Way::Down)], [Some(Id::Dark), Some(Id::Volume), Some(Id::Lock)]);
        assert_eq!([go(Id::Go(Page::Sound), Way::Up), go(Id::Go(Page::Sound), Way::Left)], [Some(Id::Go(Page::Blue)), Some(Id::Volume)]);
        // At the edges there is nothing more, and right does not lead a line down.
        assert_eq!([go(Id::Wifi, Way::Up), go(Id::Awake, Way::Right), go(Id::Power, Way::Down), go(Id::Dark, Way::Left)], [None, None, None, None]);
    }
    #[test]
    fn who_is_gone_leaves_the_keys_to_a_neighbour_and_never_to_something_grave() {
        let note = |n: u32, y| [at(Id::Note(n), 0.0, y, 300.0, 60.0), at(Id::NoteOff(n), 270.0, y + 5.0, 24.0, 24.0)];
        let top = [at(Id::Back, 0.0, 0.0, 36.0, 36.0), at(Id::Clear, 250.0, 0.0, 60.0, 36.0), at(Id::Set(Opt::Quiet, 0), 0.0, 40.0, 300.0, 44.0)];
        let all: Vec<Stop> = top.iter().cloned().chain(note(2, 160.0)).chain(note(3, 230.0)).collect();
        // The cross of the first note was used: the next one's cross.
        assert_eq!(heir(&all, &note(1, 90.0)[1]).unwrap().id, Id::NoteOff(2));
        // The last note of all: the line above, and not the button that takes all of them away.
        assert_eq!(heir(&top, &note(1, 90.0)[1]).unwrap().id, Id::Set(Opt::Quiet, 0));
    }
    #[test]
    fn everything_can_be_reached_with_the_arrows_alone() {
        let all = page();
        let (mut seen, mut next) = (vec![0], vec![0]);
        while let Some(n) = next.pop() {
            for to in [Way::Left, Way::Right, Way::Up, Way::Down].into_iter().filter_map(|w| toward(&all, n, w)) {
                if !seen.contains(&to) {
                    seen.push(to);
                    next.push(to);
                }
            }
        }
        assert_eq!(seen.len(), all.len());
    }
}
