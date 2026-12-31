//! Windows on their way from one place to another, for the tiling. A program may take three pictures' time to change its size once, so its
//! window does that a single time, behind a stage: what is seen are live pictures that glide, and grow or shrink as they go.
use super::*;

/// One window that goes somewhere, in pixels of the screen: what is seen of it, and what is to be.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Move {
    pub h: isize,
    pub to: RECT,
    /// It is seen to come from there, if it stood somewhere else in truth.
    pub from: Option<RECT>,
    /// It leaves the screen there, and its window will stand somewhere else.
    pub leaves: bool,
}
struct Card {
    h: isize,
    root: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    picture: IDCompositionVisual2,
    live: Live,
    shade: Vec<(IDCompositionVisual2, usize, usize)>,
    round: f32,
    /// Left, top, width, height.
    at: [Spring; 4],
    /// How large its window was when it was looked at last, with the edge that is not seen.
    size: (i32, i32),
    /// The beads that stand on it, how far from its right edge and from its top.
    beads: Option<(IDCompositionVisual2, Live, f32, f32)>,
    leaves: bool,
}
pub struct Shift {
    area: RECT,
    cards: Vec<Card>,
    paper: Vec<Live>,
    alpha: f32,
    up: bool,
    /// Since when nothing moves any more on it; the windows below may need a little longer.
    rests: Option<Instant>,
    speed: f32,
    /// What is behind all of them, and the window that stays in front, 0 for none.
    back: Option<IDCompositionVisual2>,
    below: isize,
    /// When it was seen last who belongs on it.
    looked: Instant,
    /// Windows that are not there yet, and from where each is to come once it is.
    expected: Vec<(isize, RECT)>,
    /// It does not go, however still everything is, for whoever has asked has more to do below it.
    pub held: bool,
    /// Last, so that the pictures are gone before the window is.
    kit: Kit,
}

/// So often it is looked who has come or gone while windows glide.
const AGAIN: Duration = Duration::from_millis(50);

/// Can this one still be seen?
fn alive(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }
}
fn outer(h: isize) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd(h), &mut r) };
    r
}
fn frame(h: isize) -> Option<RECT> {
    attribute(hwnd(h), DWMWA_EXTENDED_FRAME_BOUNDS)
}
pub(super) fn how(w: i32, h: i32) -> DWM_THUMBNAIL_PROPERTIES {
    const ENABLE_3D: u32 = 0x400_0000;
    let all = RECT { right: w, bottom: h, ..Default::default() };
    let dw = ENABLE_3D | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_RECTSOURCE | DWM_TNP_RECTDESTINATION;
    DWM_THUMBNAIL_PROPERTIES { dwFlags: dw, fVisible: TRUE, opacity: u8::MAX, rcSource: all, rcDestination: all, ..Default::default() }
}

/// The small windows of ours that stand for the buttons of others.
fn beads(h: HWND) -> bool {
    let mut b = [0u16; 16];
    let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n]) == "Suave.Beads" && unsafe { IsWindowVisible(h) }.as_bool()
}
/// Beads that are seen, with where they are.
pub(super) fn beads_at(h: HWND) -> Option<(isize, RECT)> {
    let seen = beads(h) && attribute::<u32>(h, DWMWA_CLOAKED).unwrap_or(0) == 0;
    seen.then(|| (id(h), outer(id(h))))
}
impl Kit {
    /// A live picture of a window as it is, on another.
    pub(super) fn pin(&self, h: isize, on: &IDCompositionVisual2) -> Result<(IDCompositionVisual2, Live)> {
        let all = outer(h);
        unsafe {
            let (mut v, mut thumb) = (std::ptr::null_mut(), 0isize);
            (self.shared)(self.win, hwnd(h), 2, &how(all.right - all.left, all.bottom - all.top), self.dev.as_raw(), &mut v, &mut thumb).ok()?;
            let live = Live(thumb);
            if v.is_null() {
                return Err(E_POINTER.into());
            }
            let picture: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
            on.AddVisual(&picture, false, None)?;
            Ok((picture, live))
        }
    }
}
impl Shift {
    /// `area` in pixels: left, top, width, height. `speed` as for a spring; 0 is at once.
    pub fn new(area: (i32, i32, i32, i32), scale: f32, speed: f32, gpu: &ID3D11Device) -> Result<Shift> {
        let (x, y, w, h) = area;
        let area_ = RECT { left: x, top: y, right: x + w, bottom: y + h };
        Ok(Shift {
            area: area_,
            cards: vec![],
            paper: vec![],
            alpha: 1.0,
            up: false,
            rests: None,
            speed,
            back: None,
            below: 0,
            looked: Instant::now(),
            expected: vec![],
            held: false,
            kit: Kit::new(area, scale, gpu, true)?,
        })
    }
    pub fn up(&self) -> bool {
        self.up
    }
    /// Has everything come to stand?
    pub fn rested(&self) -> bool {
        !self.cards.iter().any(|c| c.at.iter().any(Spring::moving))
    }
    /// This window will be there in a moment. It is to be seen to come from `from`, and never anywhere else before.
    pub fn expect(&mut self, h: isize, from: RECT) {
        self.expected.push((h, from));
    }
    /// Are all that were expected there?
    pub fn all_come(&self) -> bool {
        self.expected.is_empty()
    }
    /// Show everything as it is, and begin to move these. Only when this has come back, and one more picture has been shown, may the windows
    /// themselves be moved. `below`: the window that stays in front of it, 0 for none. False if there is no stage to be had.
    pub fn go(&mut self, moves: &[Move], below: isize, behind: Option<&ID3D11Texture2D>) -> bool {
        // Whoever is on its way goes on from where it is seen, also when others have come since then.
        let before: Vec<isize> = self.cards.iter().map(|c| c.h).collect();
        let new = !self.up;
        let there = if new { self.raise(below, behind) } else { self.renew() };
        if there.is_err() {
            self.lower();
            return false;
        }
        (self.alpha, self.rests) = (1.0, None);
        for m in moves {
            if let Some(c) = self.cards.iter_mut().find(|c| c.h == m.h) {
                c.leaves = m.leaves;
                if let Some(from) = m.from.filter(|_| !before.contains(&m.h)) {
                    c.at.iter_mut().zip(self::parts(&from, &self.area)).for_each(|(s, v)| s.set(v));
                }
                for (s, v) in c.at.iter_mut().zip(self::parts(&m.to, &self.area)) {
                    s.go(v);
                }
            }
        }
        self.put().is_ok()
    }
    fn raise(&mut self, below: isize, behind: Option<&ID3D11Texture2D>) -> Result<()> {
        self.back = Some(self.kit.behind(&self.area, behind, &mut self.paper)?);
        self.below = below;
        self.renew()?;
        self.up = true;
        self.put()?;
        if below != 0 {
            self.kit.show(below);
        } else {
            unsafe {
                let _ = SetWindowPos(self.kit.win, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER);
            }
        }
        Ok(())
    }
    /// All that belongs on the stage, from the lowest to the highest: with those that are on it already, wherever their windows are by now.
    fn cast(&self) -> Vec<HWND> {
        let all = all_windows().into_iter().skip_while(|h| self.below != 0 && id(*h) != self.below);
        let mut all: Vec<HWND> = all
            .filter(|h| {
                if self.cards.iter().any(|c| c.h == id(*h)) {
                    alive(*h) && attribute::<u32>(*h, DWMWA_CLOAKED).unwrap_or(0) == 0
                } else {
                    beads(*h) || self.shown(*h).is_some()
                }
            })
            .collect();
        all.reverse();
        all
    }
    /// Take in who has come since, let go who has gone, and put them as the windows lie. Nobody who is on the way notices any of it, and all of
    /// it is seen at once.
    fn renew(&mut self) -> Result<()> {
        self.looked = Instant::now();
        let cast = self.cast();
        let now: Vec<isize> = cast.iter().filter(|h| !beads(**h)).map(|h| id(*h)).collect();
        if self.up && now.iter().eq(self.cards.iter().map(|c| &c.h)) {
            return Ok(());
        }
        let front = id(unsafe { GetForegroundWindow() });
        let mut old = std::mem::take(&mut self.cards);
        unsafe {
            self.kit.root.RemoveAllVisuals()?;
            let back = self.back.as_ref().ok_or(E_POINTER)?;
            self.kit.root.AddVisual(back, false, None)?;
        }
        for h in cast {
            if beads(h) {
                // They stand right above their window, and go with it.
                if let (Some(c), Some(at)) = (self.cards.last_mut().filter(|c| c.beads.is_none()), frame(id(h))) {
                    // Counted from where the window itself stands, which its picture may not have reached yet.
                    let its = frame(c.h).map(|r| parts(&r, &self.area)).unwrap_or(c.at.map(|s| s.x));
                    let (right, top) = (its[0] + its[2] - (at.left - self.area.left) as f32, (at.top - self.area.top) as f32 - its[1]);
                    c.beads = self.kit.pin(id(h), &c.root).ok().map(|(v, live)| (v, live, right, top));
                }
                continue;
            }
            let card = match old.iter().position(|c| c.h == id(h)) {
                Some(n) => Some(old.swap_remove(n)),
                None => self.shown(h).and_then(|(at, round)| self.card(id(h), at, round, id(h) == front).ok()),
            };
            if let Some(mut c) = card {
                if let Some(n) = self.expected.iter().position(|e| e.0 == c.h) {
                    let from = parts(&self.expected.remove(n).1, &self.area);
                    for (s, from) in c.at.iter_mut().zip(from) {
                        let to = s.goal;
                        s.set(from);
                        s.go(to);
                    }
                }
                unsafe { self.kit.root.AddVisual(&c.root, false, None)? };
                self.cards.push(c);
            }
        }
        Ok(())
    }
    /// Is something of it on this screen, and where? With how round its corners are.
    fn shown(&self, h: HWND) -> Option<(RECT, f32)> {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || is_backdrop(h) || attribute::<u32>(h, DWMWA_CLOAKED).unwrap_or(0) != 0 {
                return None;
            }
            let (at, a) = (frame(id(h))?, &self.area);
            let speck = at.right - at.left < 20 || at.bottom - at.top < 20;
            if speck || at.left >= a.right || at.right <= a.left || at.top >= a.bottom || at.bottom <= a.top {
                return None;
            }
            let framed = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32).contains(WS_CAPTION | WS_THICKFRAME);
            if !framed && owner(h) == GetCurrentProcessId() {
                return None;
            }
            let k = GetDpiForWindow(h) as f32 / 96.0;
            // As it was asked for: none, small, or as Windows has them.
            let round = match attribute::<u32>(h, DWMWA_WINDOW_CORNER_PREFERENCE) {
                _ if !framed || IsZoomed(h).as_bool() => 0.0,
                Some(1) => 0.0,
                Some(3) => 4.0 * k,
                _ => 8.0 * k,
            };
            Some((at, round))
        }
    }
    fn card(&self, h: isize, at: RECT, round: f32, active: bool) -> Result<Card> {
        let (all, kit) = (outer(h), &self.kit);
        let size = (all.right - all.left, all.bottom - all.top);
        unsafe {
            let (mut v, mut thumb) = (std::ptr::null_mut(), 0isize);
            (kit.shared)(kit.win, hwnd(h), 2, &how(size.0, size.1), kit.dev.as_raw(), &mut v, &mut thumb).ok()?;
            let live = Live(thumb);
            if v.is_null() {
                return Err(E_POINTER.into());
            }
            let picture: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
            let (root, cut) = (kit.dev.CreateVisual()?, kit.dev.CreateVisual()?);
            let mut shade = vec![];
            if let (true, Some(shades)) = (round > 0.0 || size.0 > 200, &kit.shades) {
                let r = kit.reach;
                let third = |n: usize| [(0.0, 2.0 * r), (2.0 * r, 1.0), (2.0 * r + 1.0, 2.0 * r)][n];
                for i in 0..3 {
                    for j in (0..3).filter(|j| (i, *j) != (1, 1)) {
                        let ((x, w), (y, h)) = (third(i), third(j));
                        let v = kit.dev.CreateVisual()?;
                        v.SetContent(&shades[active as usize])?;
                        v.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
                        v.SetClip2(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h })?;
                        root.AddVisual(&v, false, None)?;
                        shade.push((v, i, j));
                    }
                }
            }
            let clip = kit.rounded((at.right - at.left) as f32, (at.bottom - at.top) as f32, round)?;
            cut.SetClip(&clip)?;
            cut.AddVisual(&picture, false, None)?;
            root.AddVisual(&cut, false, None)?;
            let at = parts(&at, &self.area).map(|v| Spring::px(v, if self.speed > 0.0 { self.speed } else { 1000.0 }));
            Ok(Card { h, root, clip, picture, live, shade, round, at, size, beads: None, leaves: false })
        }
    }
    /// One picture. False when it is over and the stage is gone.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.up {
            return false;
        }
        // One that has gone down or closed would stay on it, and one that has come would be behind it. A tip or a menu does that all the time,
        // and is no reason for the others to jump.
        let gone = |c: &Card| !alive(hwnd(c.h));
        if (self.looked.elapsed() > AGAIN || self.cards.iter().any(gone)) && self.renew().is_err() {
            self.lower();
            return false;
        }
        let mut moving = false;
        for s in self.cards.iter_mut().flat_map(|c| c.at.iter_mut()) {
            if self.speed > 0.0 {
                s.step(dt);
            } else {
                s.set(s.goal);
            }
            moving |= s.moving();
        }
        if moving {
            self.rests = None;
        } else if !self.held {
            let since = self.rests.get_or_insert_with(Instant::now).elapsed();
            // Not before the windows are where their pictures are.
            let there = |c: &Card| c.leaves || frame(c.h).is_none_or(|r| parts(&r, &self.area).iter().zip(&c.at).all(|(a, b)| (a - b.goal).abs() < 2.0));
            if since > Duration::from_millis(250) || self.cards.iter().all(there) {
                self.alpha -= dt / FADE;
            }
        }
        if self.alpha <= 0.0 {
            self.lower();
            return false;
        }
        let _ = self.put();
        true
    }
    fn put(&mut self) -> Result<()> {
        let reach = self.kit.reach;
        for c in &mut self.cards {
            let [x, y, w, h] = c.at.map(|s| s.x);
            let (w, h) = (w.max(1.0), h.max(1.0));
            let (all, seen) = (outer(c.h), frame(c.h));
            let size = (all.right - all.left, all.bottom - all.top);
            unsafe {
                if size != c.size && size.0 > 0 && size.1 > 0 {
                    c.size = size;
                    let _ = DwmUpdateThumbnailProperties(c.live.0, &how(size.0, size.1));
                }
                c.root.SetOffsetX2(x)?;
                c.root.SetOffsetY2(y)?;
                round_off(&c.clip, w, h, c.round)?;
                if let Some((v, _, right, top)) = &c.beads {
                    v.SetOffsetX2(w - right)?;
                    v.SetOffsetY2(*top)?;
                }
                if let Some(s) = seen.filter(|s| s.right > s.left && s.bottom > s.top) {
                    let (kx, ky) = (w / (s.right - s.left) as f32, h / (s.bottom - s.top) as f32);
                    let (dx, dy) = ((all.left - s.left) as f32 * kx, (all.top - s.top) as f32 * ky);
                    c.picture.SetTransform2(&Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: dx, M32: dy })?;
                }
                // The corners of the shadow stay as they are, and what is between them is stretched.
                let third = |n: usize, long: f32| match n {
                    0 => (1.0, -reach),
                    1 => ((long - 2.0 * reach).max(0.0), reach - 2.0 * reach * (long - 2.0 * reach).max(0.0)),
                    _ => (1.0, long - 3.0 * reach - 1.0),
                };
                for (v, i, j) in &c.shade {
                    let ((kx, dx), (ky, dy)) = (third(*i, w), third(*j, h));
                    v.SetTransform2(&Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: dx, M32: dy })?;
                }
            }
        }
        unsafe {
            self.kit.root.SetOpacity2(self.alpha.clamp(0.0, 1.0))?;
            self.kit.dev.Commit()
        }
    }
    fn lower(&mut self) {
        unsafe {
            let _ = ShowWindow(self.kit.win, SW_HIDE);
            let _ = self.kit.root.RemoveAllVisuals();
            self.cards.clear();
            self.expected.clear();
            self.held = false;
            self.paper.clear();
            self.back = None;
            let _ = self.kit.dev.Commit();
        }
        self.up = false;
    }
}
impl Drop for Shift {
    fn drop(&mut self) {
        self.lower();
    }
}
/// As places on the stage: left, top, width, height.
fn parts(r: &RECT, area: &RECT) -> [f32; 4] {
    [r.left - area.left, r.top - area.top, r.right - r.left, r.bottom - r.top].map(|v| v as f32)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::desk::over::tests::{pump, unseen};

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn places_on_a_stage_are_counted_from_its_corner() {
        assert_eq!(parts(&r(-1900, 20, -1600, 220), &r(-1920, 0, 0, 1080)), [20.0, 20.0, 300.0, 200.0]);
        let p = how(640, 480);
        let (from, to) = (p.rcSource, p.rcDestination);
        assert_eq!((from, to, p.opacity, p.fVisible.as_bool()), (r(0, 0, 640, 480), r(0, 0, 640, 480), 255, true));
    }

    fn window(class: PCWSTR, style: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32) -> HWND {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let hi = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: class, ..Default::default() });
            CreateWindowExW(Default::default(), class, w!("test"), style | WS_VISIBLE, x, y, w, h, None, None, Some(hi.into()), None).unwrap()
        }
    }
    /// Steps until the stage is gone; how many pictures that took.
    fn run(stage: &mut Shift) -> usize {
        let mut n = 0;
        while stage.step(1.0 / 60.0) {
            n += 1;
            assert!(n < 2000, "it never ends");
            pump(2);
        }
        n
    }

    /// With the real Windows, on a desktop of its own that nobody sees.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn windows_glide_to_their_places_and_the_stage_goes() {
        unseen(w!("SuaveShiftTest"), on);
    }
    fn on(gpu: ID3D11Device) {
        let (one, two) = (window(w!("SuaveShiftTest"), WS_OVERLAPPEDWINDOW, 40, 40, 400, 300), window(w!("SuaveShiftTest"), WS_OVERLAPPEDWINDOW, 500, 100, 300, 300));
        let speck = window(w!("SuaveShiftTest"), WS_POPUP, 0, 0, 5, 5);
        let beads = window(w!("Suave.Beads"), WS_POPUP, 300, 40, 80, 20);
        let _ = unsafe { SetWindowPos(beads, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        pump(150);
        let picture = crate::os::picture::Picture { w: 1000, h: 700, bgra: vec![0x40; 1000 * 700 * 4] };
        let behind = still(&gpu, &picture).unwrap();
        let mut stage = Shift::new((0, 0, 1000, 700), 1.0, 30.0, &gpu).unwrap();
        assert!(!stage.step(0.1), "nothing is up");
        let at = |h: HWND| frame(id(h)).unwrap();
        let go = Move { h: id(one), to: at(two), from: None, leaves: false };
        // Without a wallpaper and without a picture of one there is no stage to be had.
        assert!(!stage.go(&[go], 0, None) && !stage.up());
        assert!(stage.go(&[go], 0, Some(&behind)) && stage.up());
        let on_it: Vec<isize> = stage.cards.iter().map(|c| c.h).collect();
        assert!(on_it.contains(&id(one)) && on_it.contains(&id(two)) && !on_it.contains(&id(speck)) && !on_it.contains(&id(beads)));
        assert_eq!(stage.cards.iter().filter(|c| c.beads.is_some()).count(), 1, "the beads go with their window");
        let card = |s: &Shift, h: HWND| s.cards.iter().find(|c| c.h == id(h)).unwrap().at.map(|s| s.goal);
        assert_eq!(card(&stage, one), parts(&at(two), &stage.area));
        // Its window is not there yet, so it waits, but not for ever.
        let begun = Instant::now();
        run(&mut stage);
        assert!(begun.elapsed() >= Duration::from_millis(250) && !stage.up() && stage.cards.is_empty());
        // Where the windows are there, it goes at once. One seen to come from elsewhere starts there.
        let come = Move { h: id(one), to: at(one), from: Some(r(-400, 40, 0, 340)), leaves: false };
        assert!(stage.go(&[come], id(two), Some(&behind)));
        assert!(stage.cards.iter().find(|c| c.h == id(one)).unwrap().at[0].x < 0.0);
        assert!(run(&mut stage) > 3);
        // At once, without any movement; and one that leaves is not waited for.
        let mut jump = Shift::new((0, 0, 1000, 700), 1.0, 0.0, &gpu).unwrap();
        assert!(jump.go(&[Move { h: id(one), to: r(2000, 0, 2400, 300), from: None, leaves: true }], 0, Some(&behind)));
        let begun = Instant::now();
        run(&mut jump);
        assert!(begun.elapsed() < Duration::from_millis(2000));
        // What comes and goes while they glide, as a tip or a menu does, does not disturb them.
        assert!(stage.go(&[Move { h: id(one), to: r(500, 300, 900, 600), from: None, leaves: false }], 0, Some(&behind)));
        (0..3).for_each(|_| _ = stage.step(0.016));
        let x = |s: &Shift| s.cards.iter().find(|c| c.h == id(one)).map(|c| c.at[0].x);
        let half = x(&stage).unwrap();
        assert!(half > 45.0 && half < 495.0, "{half}");
        let tip = window(w!("SuaveShiftTest"), WS_OVERLAPPEDWINDOW, 100, 400, 200, 150);
        pump(60);
        assert!(stage.step(0.0) && stage.cards.iter().any(|c| c.h == id(tip)), "it is seen above them at once");
        assert!((x(&stage).unwrap() - half).abs() < 1.0);
        let _ = unsafe { DestroyWindow(tip) };
        assert!(stage.step(0.0) && !stage.cards.iter().any(|c| c.h == id(tip)));
        assert!((x(&stage).unwrap() - half).abs() < 1.0);
        // Another order for one that has come in between: the first goes on from where it is seen.
        assert!(stage.go(&[Move { h: id(two), to: r(40, 40, 340, 340), from: None, leaves: false }], 0, Some(&behind)));
        assert!((x(&stage).unwrap() - half).abs() < 1.0);
        // Held it stays, however still; and one that is expected comes from where it was said.
        stage.held = true;
        let late = window(w!("SuaveShiftTest"), WS_OVERLAPPEDWINDOW, 300, 200, 300, 200);
        let _ = unsafe { ShowWindow(late, SW_HIDE) };
        stage.expect(id(late), r(1000, 200, 1300, 400));
        assert!(!stage.all_come());
        (0..100).for_each(|_| assert!(stage.step(0.05)));
        assert!(stage.rested());
        let _ = unsafe { ShowWindow(late, SW_SHOWNOACTIVATE) };
        pump(80);
        assert!(stage.step(0.0) && stage.all_come() && !stage.rested());
        let come = stage.cards.iter().find(|c| c.h == id(late)).unwrap();
        assert_eq!((come.at[0].x, come.at[0].goal), (1000.0, parts(&at(late), &stage.area)[0]));
        stage.held = false;
        let _ = unsafe { DestroyWindow(late) };
        // One that goes down leaves alone.
        let _ = unsafe { ShowWindow(one, SW_MINIMIZE) };
        pump(100);
        assert!(stage.step(0.016) && x(&stage).is_none() && stage.cards.iter().any(|c| c.h == id(two)));
        run(&mut stage);
        let _ = unsafe { ShowWindow(one, SW_SHOWNOACTIVATE) };
        let win = stage.kit.win;
        drop(stage);
        pump(30);
        assert!(!unsafe { IsWindow(Some(win)) }.as_bool(), "the stage is still there");
        for h in [one, two, speck, beads] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}
