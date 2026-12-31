//! A window on its way into the dock, or out of it: a live picture that shrinks into the icon of its program. Windows lets minimised windows
//! fly to where its own taskbar would have them, which nobody sees; so that is turned off for as long as one of ours flies.
use super::*;
use crate::os::Post;
use std::sync::Mutex;

/// Who lets windows fly, while there is a dock to fly to.
static HOME: Mutex<Option<Post<isize>>> = Mutex::new(None);
pub fn wear(to: Option<Post<isize>>) {
    *HOME.lock().unwrap_or_else(|e| e.into_inner()) = to;
}
/// This window is to be minimised. False: nobody lets it fly, so whoever asks does it himself.
pub fn send(h: isize) -> bool {
    let to = HOME.lock().unwrap_or_else(|e| e.into_inner()).clone();
    to.map(|to| to(h)).is_some()
}
/// Windows' own way of letting it come and go, on or off.
pub fn plain(h: isize, off: bool) {
    let off = BOOL(off as i32);
    let _ = unsafe { DwmSetWindowAttribute(hwnd(h), DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as _, 4) };
}
/// How fast one comes out of the dock and goes into it. Coming out is quicker, for somebody waits for the window.
const OUT: f32 = 18.0;
const IN: f32 = 13.0;
/// This close to the window the picture is as good as there: a part in a hundred is not seen.
const THERE: f32 = 0.01;
/// So many pictures at most one that has come out waits for its window to be up under it.
const WAIT: u8 = 30;
/// And so many more once it is, or the window would be seen to be painted.
const UNDER: u8 = 2;

/// What has become of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landed {
    /// It has come out of the dock: its window is to be shown now, under it.
    Out,
    /// It is gone, and Windows may have its own ways with the window again.
    Gone,
}
/// Where one that comes out of the dock is: on its way, lying where its window is to come up (for so many pictures already), or done.
/// `t`: from 0 at the window to 1 in the dock. `up`: its window is up.
fn coming(t: f32, waited: Option<u8>, up: bool) -> (Option<Landed>, Option<u8>) {
    match waited {
        None if t > THERE => (None, None),
        None => (Some(Landed::Out), Some(0)),
        Some(n) if up && n >= UNDER || n >= WAIT => (Some(Landed::Gone), None),
        Some(n) => (None, Some(n + 1)),
    }
}
/// Which picture Windows has of a window where `at` is seen of it and `all` is all of it: of one that is up it is all of it, of one that is
/// minimised only what was seen. Where the picture is to be put from the corner of what is seen, and how large it is. None for anything
/// else, such as the small sign Windows offers for a window it has no picture of.
fn pictured_part((w, t): (i32, i32), at: &RECT, all: &RECT) -> Option<((i32, i32), i32, i32)> {
    let like = |r: &RECT| (w - (r.right - r.left)).abs() <= 2 && (t - (r.bottom - r.top)).abs() <= 2;
    if like(all) {
        Some(((all.left - at.left, all.top - at.top), w, t))
    } else {
        like(at).then_some(((0, 0), w, t))
    }
}
/// What is seen of a window, and all of it with the edge that nobody sees.
pub fn sizes(h: isize) -> Option<(RECT, RECT)> {
    let mut all = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut all) }.ok()?;
    let seen = !unsafe { IsIconic(hwnd(h)) }.as_bool() && unsafe { IsWindowVisible(hwnd(h)) }.as_bool();
    attribute(hwnd(h), DWMWA_EXTENDED_FRAME_BOUNDS).filter(|_| seen).map(|at| (at, all))
}

struct Bird {
    h: isize,
    root: IDCompositionVisual3,
    clip: IDCompositionRectangleClip,
    _picture: IDCompositionVisual2,
    _live: Live,
    from: [f32; 4],
    to: [f32; 4],
    round: f32,
    /// 0 at the window, 1 in the dock.
    t: Spring,
    out: bool,
    /// For how many pictures it has lain where its window is to come up.
    waited: Option<u8>,
}
pub struct Fly {
    area: RECT,
    birds: Vec<Bird>,
    /// Last, so that the pictures are gone before the window is.
    kit: Kit,
}
impl Fly {
    pub fn new(area: (i32, i32, i32, i32), scale: f32, gpu: &ID3D11Device) -> Result<Fly> {
        let (x, y, w, h) = area;
        Ok(Fly { area: RECT { left: x, top: y, right: x + w, bottom: y + h }, birds: vec![], kit: Kit::new(area, scale, gpu, false)? })
    }
    pub fn up(&self) -> bool {
        !self.birds.is_empty()
    }
    /// `at`: what was seen of the window, `all`: with its unseen edge, `icon`: where it goes to, all in pixels of the screen. `out`: the
    /// other way round, out of the dock. `below`: the window that stays in front, 0 for none.
    pub fn go(&mut self, h: isize, at: RECT, all: RECT, icon: RECT, out: bool, round: f32, below: isize) -> Result<()> {
        if self.turn(h, out) {
            return Ok(());
        }
        let k = &self.kit;
        let part = |r: &RECT| [r.left - self.area.left, r.top - self.area.top, r.right - r.left, r.bottom - r.top].map(|v| v as f32);
        unsafe {
            let size = DwmQueryThumbnailSourceSize(Live(DwmRegisterThumbnail(k.win, hwnd(h))?).0)?;
            let (cut_from, w, t) = pictured_part((size.cx, size.cy), &at, &all).ok_or(E_BOUNDS)?;
            let (mut v, mut thumb) = (std::ptr::null_mut(), 0isize);
            (k.shared)(k.win, hwnd(h), 2, &shift::how(w, t), k.dev.as_raw(), &mut v, &mut thumb).ok()?;
            let live = Live(thumb);
            if v.is_null() {
                return Err(E_POINTER.into());
            }
            let picture: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
            let (root, cut): (IDCompositionVisual3, _) = (k.dev.CreateVisual()?.cast()?, k.dev.CreateVisual()?);
            root.SetOpacityMode(DCOMPOSITION_OPACITY_MODE_LAYER)?;
            let (from, to) = (part(&at), part(&icon));
            let clip = k.rounded(from[2], from[3], round)?;
            cut.SetClip(&clip)?;
            picture.SetOffsetX2(cut_from.0 as f32)?;
            picture.SetOffsetY2(cut_from.1 as f32)?;
            cut.AddVisual(&picture, false, None)?;
            root.AddVisual(&cut, false, None)?;
            k.root.AddVisual(&root, false, None)?;
            let mut t = Spring::unit(out as u8 as f32, if out { OUT } else { IN });
            t.go(!out as u8 as f32);
            self.birds.push(Bird { h, root, clip, _picture: picture, _live: live, from, to, round, t, out, waited: None });
        }
        self.put()?;
        self.raise(below);
        Ok(())
    }
    /// Turn one round on its way. False: it is not on the way.
    pub fn turn(&mut self, h: isize, out: bool) -> bool {
        let Some(b) = self.birds.iter_mut().find(|b| b.h == h) else { return false };
        if b.out != out {
            (b.out, b.waited) = (out, None);
            b.t.go(!out as u8 as f32);
        }
        true
    }
    /// This one's picture is not wanted any more. False: there was none.
    pub fn end(&mut self, h: isize) -> bool {
        let Some(n) = self.birds.iter().position(|b| b.h == h) else { return false };
        let b = self.birds.remove(n);
        unsafe {
            let _ = self.kit.root.RemoveVisual(&b.root);
            if self.birds.is_empty() {
                let _ = ShowWindow(self.kit.win, SW_HIDE);
            }
            let _ = self.kit.dev.Commit();
        }
        true
    }
    /// Above everything but the window `below`: also above a stage that has come since.
    pub fn raise(&self, below: isize) {
        let first = if below != 0 { hwnd(below) } else { HWND_TOPMOST };
        let _ = unsafe { SetWindowPos(self.kit.win, Some(first), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER) };
    }
    /// One picture. Says what has become of which.
    pub fn step(&mut self, dt: f32) -> Vec<(isize, Landed)> {
        if self.birds.is_empty() {
            return vec![];
        }
        let mut news = vec![];
        self.birds.iter_mut().for_each(|b| {
            b.t.step(dt);
            if b.out {
                let up = !unsafe { IsIconic(hwnd(b.h)) }.as_bool();
                let (said, waited) = coming(b.t.x, b.waited, up);
                b.waited = waited;
                news.extend(said.map(|s| (b.h, s)));
            } else if !b.t.moving() {
                news.push((b.h, Landed::Gone));
            }
        });
        let _ = self.put();
        let gone = |h: isize| news.contains(&(h, Landed::Gone));
        let (there, on): (Vec<Bird>, Vec<Bird>) = std::mem::take(&mut self.birds).into_iter().partition(|b| gone(b.h));
        self.birds = on;
        for b in &there {
            let _ = unsafe { self.kit.root.RemoveVisual(&b.root) };
        }
        if self.birds.is_empty() {
            let _ = unsafe { ShowWindow(self.kit.win, SW_HIDE) };
        }
        let _ = unsafe { self.kit.dev.Commit() };
        news
    }
    fn put(&self) -> Result<()> {
        for b in &self.birds {
            let t = b.t.x.clamp(0.0, 1.0);
            // It narrows sooner than it falls, as if it were drawn into the icon.
            let (size, way) = (1.0 - (1.0 - t).powf(1.6), t * t * (3.0 - 2.0 * t));
            let k = (b.to[2] / b.from[2]).max(b.to[3] / b.from[3]).min(1.0);
            let k = 1.0 + (k - 1.0) * size;
            let mid = |n: usize| {
                let (a, z) = (b.from[n] + b.from[n + 2] / 2.0, b.to[n] + b.to[n + 2] / 2.0);
                a + (z - a) * way
            };
            let (w, h) = (b.from[2] * k, b.from[3] * k);
            unsafe {
                b.root.cast::<IDCompositionVisual2>()?.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: mid(0) - w / 2.0, M32: mid(1) - h / 2.0 })?;
                round_off(&b.clip, b.from[2], b.from[3], b.round.max(26.0 * size / k.max(0.05) * 0.4))?;
                b.root.SetOpacity2(1.0 - ((t - 0.72) / 0.28).clamp(0.0, 1.0))?;
            }
        }
        unsafe { self.kit.dev.Commit() }
    }
}
impl Drop for Fly {
    fn drop(&mut self) {
        // Nobody would do it any more. What was on its way out is to be there all the same.
        self.birds.iter().filter(|b| b.out && b.waited.is_none()).for_each(|b| crate::os::window::show(b.h));
        self.birds.iter().for_each(|b| plain(b.h, false));
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_window_is_let_fly_only_while_somebody_lets_it() {
        let asked = Arc::new(Mutex::new(vec![]));
        wear(None);
        assert!(!send(5));
        let kept = asked.clone();
        wear(Some(Arc::new(move |h| kept.lock().unwrap().push(h))));
        assert!(send(6) && send(7));
        wear(None);
        assert!(!send(8));
        assert_eq!(*asked.lock().unwrap(), [6, 7]);
        // The picture of one that is up has its unseen edge, that of a minimised one has none.
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (at, all) = (r(67, 80, 473, 393), r(60, 80, 480, 400));
        assert_eq!(pictured_part((420, 320), &at, &all), Some(((-7, 0), 420, 320)));
        assert_eq!(pictured_part((406, 313), &at, &all), Some(((0, 0), 406, 313)));
        assert_eq!(pictured_part((160, 28), &at, &all), None);
        // One that comes out is shown when it is there, and its picture stays until it is up under it.
        assert_eq!((coming(0.5, None, false), coming(0.005, None, false)), ((None, None), (Some(Landed::Out), Some(0))));
        assert_eq!((coming(0.0, Some(0), true), coming(0.0, Some(UNDER), true)), ((None, Some(1)), (Some(Landed::Gone), None)));
        // One whose window does not come is not waited for for ever.
        assert_eq!((coming(0.0, Some(WAIT - 1), false), coming(0.0, Some(WAIT), false)), ((None, Some(WAIT)), (Some(Landed::Gone), None)));
        // No window, no sizes; and nothing happens to it.
        assert_eq!(sizes(0), None);
        plain(0, true);
    }

    /// With the real Windows, on a desktop of its own that nobody sees. The pictures themselves are only on the screen, but Windows says
    /// how large the one of a minimised window is.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn one_comes_out_of_the_dock_and_is_shown_when_it_is_there() {
        crate::desk::over::tests::unseen(w!("SuaveFlyTest"), flight);
    }
    fn flight(gpu: ID3D11Device) {
        use crate::desk::over::tests::pump;
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let hi = unsafe { GetModuleHandleW(None) }.unwrap();
        unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SuaveFlyTest"), ..Default::default() }) };
        let h =
            unsafe { CreateWindowExW(Default::default(), w!("SuaveFlyTest"), w!("test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60, 80, 420, 320, None, None, Some(hi.into()), None) }
                .unwrap();
        pump(150);
        for large in [false, true] {
            if large {
                let _ = unsafe { ShowWindow(h, SW_MAXIMIZE) };
                pump(150);
            }
            let (at, all) = sizes(id(h)).unwrap();
            let _ = unsafe { ShowWindow(h, SW_MINIMIZE) };
            pump(200);
            let (seen, whole) = crate::os::window::will_stand(id(h)).unwrap();
            println!("large {large}: stood {all:?} seen {at:?}, will stand {whole:?} seen {seen:?}");
            assert_eq!(whole, all, "where it comes back");
            assert!((seen.left - at.left).abs() <= 2 && (seen.right - at.right).abs() <= 2 && (seen.bottom - at.bottom).abs() <= 2, "{seen:?} {at:?}");
            let mut f = Fly::new((0, 0, 1024, 768), 1.0, &gpu).unwrap();
            let size = unsafe { DwmQueryThumbnailSourceSize(Live(DwmRegisterThumbnail(f.kit.win, h).unwrap()).0) }.unwrap();
            println!("the picture of the minimised one is {}x{}, all of it {}x{}", size.cx, size.cy, all.right - all.left, all.bottom - all.top);
            f.go(id(h), seen, whole, RECT { left: 500, top: 700, right: 544, bottom: 744 }, true, 8.0, 0).unwrap();
            assert!(f.up() && f.turn(id(h), true) && !f.turn(0, true));
            let mut said = vec![];
            for _ in 0..400 {
                let news = f.step(1.0 / 60.0);
                if news.iter().any(|n| n.1 == Landed::Out) {
                    let _ = unsafe { ShowWindow(h, SW_RESTORE) };
                }
                said.extend(news);
                pump(4);
                if !f.up() {
                    break;
                }
            }
            assert_eq!(said, [(id(h), Landed::Out), (id(h), Landed::Gone)]);
            // One whose window is wanted at once loses its picture, and nothing more is said of it.
            f.go(id(h), seen, whole, RECT { left: 500, top: 700, right: 544, bottom: 744 }, true, 8.0, 0).unwrap();
            assert!(f.end(id(h)) && !f.end(id(h)) && !f.up() && f.step(0.1).is_empty());
            assert_eq!(sizes(id(h)), Some((at, all)));
        }
        let _ = unsafe { DestroyWindow(h) };
    }
}
