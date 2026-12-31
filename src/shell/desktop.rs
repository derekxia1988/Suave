//! Showing the desktop: the windows glide out past the nearest side of their screen, and back to exactly where they were. Meanwhile they
//! are minimised, so that none can be lost (see `os/away.rs`); what is seen to glide are live pictures of them on a stage, as when windows
//! go to their tiles. Tiles keep the places of those that are down.
use super::Shell;
use crate::desk::fly;
use crate::desk::shift::{Move, Shift};
use crate::os::keys::Key;
use crate::os::{self, away, window};
use crate::sys::Msg;
use crate::win;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// So long at most windows are waited for, to go down or to come up.
const PATIENCE: Duration = Duration::from_millis(700);
/// And so long for their pictures to have gone.
const LONGEST: Duration = Duration::from_millis(1600);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    /// The pictures are on their way out, over the windows.
    Out,
    /// The windows go down behind the pictures. `true`: they are wanted back already.
    Down(bool),
    /// They come up, and their pictures come in.
    Back,
}
pub struct Desktop {
    /// Each screen that has windows to move, with its stage.
    stages: Vec<(isize, Shift)>,
    step: Step,
    since: Instant,
    /// Those that move, from the front to the back, with what was seen of each.
    windows: Vec<(isize, RECT)>,
    /// Who gets the keyboard when they are back.
    front: isize,
    /// Of those that are going down, the ones Windows has said are coming up meanwhile.
    came: Vec<isize>,
}

/// Where this window of the screen is when it is out of sight past the nearest side, with `air` for its shadow. Sides come first: of one in
/// the middle it is the left one.
fn aside(at: RECT, screen: RECT, air: i32) -> RECT {
    let (x, y) = ((at.left + at.right) / 2, (at.top + at.bottom) / 2);
    let part = |d: i32, of: i32| d as f32 / of.max(1) as f32;
    let (wide, tall) = (screen.right - screen.left, screen.bottom - screen.top);
    let ways = [
        (part(x - screen.left, wide), (screen.left - at.right - air, 0)),
        (part(screen.right - x, wide), (screen.right - at.left + air, 0)),
        (part(y - screen.top, tall), (0, screen.top - at.bottom - air)),
        (part(screen.bottom - y, tall), (0, screen.bottom - at.top + air)),
    ];
    let (dx, dy) = ways.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or((0, 0), |w| w.1);
    RECT { left: at.left + dx, top: at.top + dy, right: at.right + dx, bottom: at.bottom + dy }
}

impl Shell {
    /// Win+D, or a corner: the windows go aside, or come back.
    pub fn show_desktop(&mut self) {
        if !self.leads() {
            // The windows of all screens go and come together.
            return self.sys.lead(Msg::Key(Key::Desktop));
        }
        match self.desktop.as_ref().map(|d| d.step) {
            Some(Step::Out) => return self.turn_back(),
            Some(Step::Down(again)) => {
                if let Some(d) = &mut self.desktop {
                    d.step = Step::Down(!again);
                }
                return;
            }
            Some(Step::Back) => self.desktop_end(),
            None => {}
        }
        let down = away::here();
        // Those that have been asked to come up already and are slow about it are not a desktop that is shown.
        if down.iter().all(|h| away::coming(*h)) {
            self.windows_down();
        } else {
            self.windows_back(down, None);
        }
    }
    /// Is anything shown in place of the windows just now?
    pub(crate) fn desktop_moves(&self) -> bool {
        self.desktop.is_some()
    }
    /// This window is wanted while the desktop is shown: all of them come back, and it gets the keyboard. False: it is none of those, and
    /// whoever asks brings it up.
    pub(crate) fn desktop_wants(&mut self, h: isize) -> bool {
        if !self.leads() {
            // Only the one that leads knows what is under way, so it is told of every window that is wanted.
            self.sys.lead(Msg::Wanted(h));
            return away::noted(h);
        }
        if let Some(d) = self.desktop.as_mut().filter(|d| d.windows.iter().any(|w| w.0 == h)) {
            d.front = h;
            match d.step {
                // The keyboard at once: what is typed next is meant for this one.
                Step::Back => window::focus(h),
                Step::Down(_) => {
                    d.step = Step::Down(true);
                    window::focus(h);
                }
                Step::Out => {
                    self.turn_back();
                    window::focus(h);
                }
            }
            return true;
        }
        if !away::is(h) {
            return false;
        }
        let down = away::here();
        let here = down.contains(&h);
        if here {
            self.windows_back(down, Some(h));
        }
        here
    }
    /// Somebody on another screen wants this window. Nothing is ever put down for that.
    pub(crate) fn desktop_asked(&mut self, h: isize) {
        if !self.desktop_wants(h) && away::noted(h) {
            // Not down yet, or one that hangs: it comes by itself.
            away::back(h);
            window::focus(h);
        }
    }
    /// Windows says that this one is coming up, whoever has brought it.
    pub(crate) fn desktop_came_up(&mut self, h: isize) {
        if !self.leads() {
            return;
        }
        match &mut self.desktop {
            // While they go down, word of an earlier coming up may still be on its way to us. It is looked at once they are down.
            Some(d) if matches!(d.step, Step::Down(_)) && d.windows.iter().any(|w| w.0 == h) => d.came.push(h),
            _ => away::came_up(h),
        }
    }
    /// A window that was not there when the desktop was shown has come to the front: the others are not to be missed beside it.
    pub(crate) fn desktop_watch(&mut self) {
        let Some(known) = &self.known else { return };
        let new = self.wins.iter().any(|w| w.id == self.front && !w.minimised) && !known.contains(&self.front);
        if new && self.desktop.is_none() {
            let down = away::here();
            if !down.is_empty() {
                self.windows_back(down, Some(self.front));
            }
        }
    }
    /// The screens with their rooms, and what a stage of each needs.
    fn stage_on(&mut self, screen: isize) -> Option<(Shift, RECT, f32)> {
        let s = os::screens().into_iter().find(|s| s.id == screen)?;
        let stage = Shift::new((s.x, s.y, s.w, s.h), s.scale, 19.0 * self.prefs.pace, self.g.device()).ok()?;
        Some((stage, RECT { left: s.x, top: s.y, right: s.x + s.w, bottom: s.y + s.h }, s.scale))
    }
    /// Show what `stage` is to show, below what is ours on that screen. False: there is no stage to be had.
    fn stage_go(&self, screen: isize, stage: &mut Shift, moves: &[Move]) -> bool {
        let (face, skin) = if screen == self.monitor.id { (self.show, self.input) } else { win::on_screen(screen) };
        let still = self.stills.iter().find(|t| t.0 == screen).map(|t| &t.1);
        let up = stage.go(moves, face, still);
        if up && skin != 0 {
            win::raise(skin);
        }
        up
    }
    fn windows_down(&mut self) {
        let all = self.stack();
        let down: Vec<isize> = all.iter().filter(|w| !w.minimised && window::takes_orders(w.id) && window::fullscreen(w.id).is_none()).map(|w| w.id).collect();
        // Nothing that we could put down: only windows of an administrator, ones that hang or a film, or nothing at all. Win+D was ours to
        // take, so Windows is asked to do what it would have done.
        let Some(&front) = down.first() else { return self.to_windows() };
        // One that is down already counts as new when it is brought up.
        self.known = Some(all.iter().filter(|w| !w.minimised).map(|w| w.id).collect());
        self.over_drop();
        self.bud_drop();
        self.whole.switch = None;
        if self.open.is_some() {
            self.show(None);
        }
        let windows: Vec<(isize, RECT)> = down.iter().filter_map(|h| Some((*h, fly::sizes(*h)?.0))).collect();
        let mut stages = vec![];
        if !self.still && !self.unframed() {
            let mut screens: Vec<isize> = down.iter().map(|h| os::screen_of(*h)).collect();
            screens.sort_unstable();
            screens.dedup();
            for on in screens {
                let Some((mut stage, all, scale)) = self.stage_on(on) else { continue };
                let air = (88.0 * scale) as i32;
                let moves: Vec<Move> = windows.iter().filter(|w| os::screen_of(w.0) == on).map(|w| Move { h: w.0, to: aside(w.1, all, air), from: None, leaves: true }).collect();
                stage.held = true;
                if self.stage_go(on, &mut stage, &moves) {
                    stages.push((on, stage));
                }
            }
        }
        // Without Windows' own way of letting them go, which would be seen below the pictures, or instead of them.
        windows.iter().for_each(|w| fly::plain(w.0, true));
        let still = stages.is_empty();
        self.desktop = Some(Desktop { stages, step: Step::Out, since: Instant::now(), windows, front, came: vec![] });
        if still {
            self.put_all_down();
        }
        self.dirty = true;
    }
    fn to_windows(&mut self) {
        // A tour must not sweep away the windows of the one who watches.
        #[cfg(feature = "tour")]
        if self.discreet {
            self.asked_windows += 1;
            return;
        }
        away::by_windows();
    }
    /// Behind their pictures, from the back to the front.
    fn put_all_down(&mut self) {
        let Some(d) = &mut self.desktop else { return };
        d.windows.iter().enumerate().rev().for_each(|(n, w)| _ = away::put(w.0, n));
        (d.step, d.since) = (Step::Down(false), Instant::now());
        // Going down like that they keep the keyboard, and what is typed would go to one that nobody sees.
        if !self.discreet && d.windows.iter().any(|w| w.0 == window::lead(window::front())) {
            window::focus(window::desktop());
        }
    }
    /// Asked again while the pictures are on their way out: they turn round, and nothing has happened to the windows.
    fn turn_back(&mut self) {
        let Some(mut d) = self.desktop.take() else { return };
        for (on, stage) in &mut d.stages {
            let moves: Vec<Move> = d.windows.iter().filter(|w| os::screen_of(w.0) == *on).map(|w| Move { h: w.0, to: w.1, from: None, leaves: false }).collect();
            self.stage_go(*on, stage, &moves);
        }
        (d.step, d.since) = (Step::Back, Instant::now());
        self.known = None;
        self.desktop = Some(d);
        self.dirty = true;
    }
    fn windows_back(&mut self, down: Vec<isize>, want: Option<isize>) {
        let Some(&first) = down.first() else { return };
        let front = want.unwrap_or(first);
        self.known = None;
        let windows: Vec<(isize, RECT)> = down.iter().filter_map(|h| Some((*h, window::will_stand(*h)?.0))).collect();
        let mut stages: Vec<(isize, Shift)> = vec![];
        if !self.still && !self.unframed() {
            for w in &windows {
                let on = os::screen_of(w.0);
                if !stages.iter().any(|s| s.0 == on) {
                    let Some((mut stage, ..)) = self.stage_on(on) else { continue };
                    stage.held = true;
                    if self.stage_go(on, &mut stage, &[]) {
                        stages.push((on, stage));
                    }
                }
                let screen = os::screens().into_iter().find(|s| s.id == on);
                if let (Some((_, stage)), Some(s)) = (stages.iter_mut().find(|s| s.0 == on), screen) {
                    stage.expect(w.0, aside(w.1, RECT { left: s.x, top: s.y, right: s.x + s.w, bottom: s.y + s.h }, (88.0 * s.scale) as i32));
                }
            }
        }
        windows.iter().for_each(|w| fly::plain(w.0, true));
        down.iter().rev().for_each(|h| away::back(*h));
        // Before the pictures have moved: what is typed now is meant for this one.
        window::focus(front);
        self.desktop = Some(Desktop { stages, step: Step::Back, since: Instant::now(), windows, front, came: vec![] });
        self.dirty = true;
    }
    /// No pictures are drawn: a film is up, the screen is off, or there is nothing to draw with.
    fn unframed(&self) -> bool {
        self.hidden || self.unseen() || self.lost
    }
    /// Without pictures to draw, or a stage, the clock sees the windows down and up.
    pub(crate) fn desktop_tick(&mut self) {
        let unframed = self.unframed();
        let Some(d) = &mut self.desktop else { return };
        if unframed {
            d.stages.clear();
        }
        if d.stages.is_empty() {
            self.desktop_step(0.0);
        }
    }
    /// Until when at the latest, while the clock has to see to it.
    pub(crate) fn desktop_due(&self) -> Option<Instant> {
        let d = self.desktop.as_ref()?;
        (d.stages.is_empty() || self.unframed()).then(|| d.since + PATIENCE + Duration::from_millis(1))
    }
    /// The stages go at once, and the windows go on their way without them.
    pub(crate) fn desktop_unframe(&mut self) {
        if let Some(d) = &mut self.desktop {
            d.stages.clear();
        }
    }
    /// One picture.
    pub(crate) fn desktop_step(&mut self, dt: f32) {
        let Some(d) = &mut self.desktop else { return };
        let waited = d.since.elapsed();
        match d.step {
            Step::Out => {
                if d.stages.iter().all(|s| s.1.rested()) || waited > LONGEST {
                    self.put_all_down();
                }
            }
            Step::Down(_) => {
                if d.windows.iter().all(|w| window::minimised(w.0) || !window::exists(w.0)) || waited > PATIENCE {
                    d.stages.iter_mut().for_each(|s| s.1.held = false);
                }
            }
            Step::Back => {
                let there = d.stages.iter().all(|s| s.1.all_come() && s.1.rested()) && d.windows.iter().all(|w| !window::minimised(w.0));
                if there || waited > LONGEST {
                    d.stages.iter_mut().for_each(|s| s.1.held = false);
                }
            }
        }
        let Some(d) = &mut self.desktop else { return };
        d.stages.retain_mut(|s| s.1.step(dt));
        // Without a stage there is nothing to wait for but the windows.
        let done = d.stages.is_empty()
            && match d.step {
                Step::Out => false,
                Step::Down(_) => d.windows.iter().all(|w| window::minimised(w.0) || !window::exists(w.0)) || d.since.elapsed() > PATIENCE,
                Step::Back => d.windows.iter().all(|w| !window::minimised(w.0)) || d.since.elapsed() > PATIENCE,
            };
        if done {
            let (step, front) = (d.step, d.front);
            let all: Vec<isize> = d.windows.iter().map(|w| w.0).collect();
            self.desktop_over();
            match step {
                // Asked for while they went down.
                Step::Down(true) => self.windows_back(all.into_iter().filter(|h| away::noted(*h)).collect(), Some(front)),
                Step::Back => {
                    // Unless somebody has gone on to something else in the meantime.
                    let now = window::lead(window::front());
                    if window::nowhere(now) || all.contains(&now) {
                        window::focus(front);
                    }
                    // Each program has come up in its own time, and they may lie in another order.
                    away::restack(std::iter::once(front).chain(all.into_iter().filter(|h| *h != front)).collect());
                    self.look_soon(60);
                    self.look_soon(260);
                }
                _ => self.look_soon(60),
            }
        }
    }
    /// The stages go, and Windows has its own ways with the windows again.
    fn desktop_over(&mut self) {
        if let Some(d) = self.desktop.take() {
            // One that came up while they went down, and is up still, was brought up by somebody.
            d.came.iter().filter(|h| !window::minimised(**h)).for_each(|h| away::came_up(*h));
            d.windows.iter().for_each(|w| fly::plain(w.0, false));
            self.dirty = true;
        }
    }
    /// At once, without a movement: the screen goes dark or changes, or something else takes its place.
    pub(crate) fn desktop_end(&mut self) {
        match self.desktop.as_ref().map(|d| (d.step, d.front, d.windows.iter().map(|w| w.0).collect::<Vec<_>>())) {
            Some((Step::Out, ..)) => self.put_all_down(),
            Some((Step::Down(true), front, all)) => {
                all.into_iter().rev().for_each(away::back);
                window::focus(front);
            }
            _ => {}
        }
        self.desktop_over();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_window_goes_out_past_the_side_it_is_nearest_to() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = r(1920, 0, 3840, 1080);
        // The left half goes left, the right half right, with the air for its shadow.
        assert_eq!(aside(r(1930, 50, 2870, 1070), screen, 88), r(892, 50, 1832, 1070));
        assert_eq!(aside(r(2890, 50, 3830, 1070), screen, 88), r(3928, 50, 4868, 1070));
        // A flat one at the top goes up, a flat one at the bottom down.
        assert_eq!(aside(r(2400, 50, 3360, 300), screen, 0), r(2400, -250, 3360, 0));
        assert_eq!(aside(r(2400, 800, 3360, 1070), screen, 0), r(2400, 1080, 3360, 1350));
        // One that fills the screen goes to the left.
        assert_eq!(aside(screen, screen, 0), r(0, 0, 1920, 1080));
    }
}
