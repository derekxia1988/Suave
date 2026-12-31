//! Live pictures of the windows of one app, for what swells out of the dock: a stage like the one of the overview, but above the shell,
//! letting every click through. The shell says where each picture belongs; Windows keeps them moving by itself. There only while they
//! are seen.
use super::*;
use crate::base::rect::{rect, Rect};

/// The corners of a picture, in units.
const ROUND: f32 = 9.0;
/// Smaller than this, what Windows hands over is not a picture of the window.
const LEAST: i32 = 40;

struct Shot {
    h: isize,
    /// Placed and faded.
    frame: IDCompositionVisual3,
    clip: IDCompositionRectangleClip,
    /// What is made small.
    content: IDCompositionVisual2,
    /// Of what is seen of the window, in pixels.
    size: (f32, f32),
    /// Keeps the pictures coming.
    _live: Live,
}

/// Where a picture of this size stands in this box: as large as fits, in the middle, on whole pixels.
pub fn fit(r: Rect, size: (f32, f32)) -> Rect {
    let k = (r.w / size.0.max(1.0)).min(r.h / size.1.max(1.0));
    let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
    rect((r.x + (r.w - w) / 2.0).round(), (r.y + (r.h - h) / 2.0).round(), w, h)
}

pub struct Peek {
    shots: Vec<Shot>,
    /// Windows there is no picture of.
    blind: Vec<isize>,
    cut: IDCompositionRectangleClip,
    /// As things stand, so that nothing is told twice.
    placed: (Vec<(isize, Rect, f32)>, Rect),
    scale: f32,
    /// Last, so that the pictures are gone before the window is.
    kit: Kit,
}

impl Peek {
    /// `area` in pixels: left, top, width, height. Nothing is seen before `show`.
    pub fn new(area: (i32, i32, i32, i32), scale: f32, gpu: &ID3D11Device) -> Result<Peek> {
        let kit = Kit::new(area, scale, gpu, false)?;
        let cut = kit.rounded(0.0, 0.0, 0.0)?;
        unsafe { kit.root.SetClip(&cut)? };
        Ok(Peek { shots: vec![], blind: vec![], cut, placed: Default::default(), scale, kit })
    }
    /// Right below this window.
    pub fn show(&self, below: isize) {
        self.kit.show(below);
    }
    /// Have pictures of these windows and of no others.
    pub fn fill(&mut self, windows: &[isize]) {
        let root = &self.kit.root;
        self.shots.retain(|s| {
            let stays = windows.contains(&s.h);
            if !stays {
                let _ = unsafe { root.RemoveVisual(&s.frame) };
            }
            stays
        });
        self.blind.retain(|h| windows.contains(h));
        for &h in windows {
            if self.shots.iter().any(|s| s.h == h) || self.blind.contains(&h) {
                continue;
            }
            match self.shot(h) {
                Ok(s) => self.shots.push(s),
                // One that has just gone, or that Windows has no picture of: its box stays as the shell painted it.
                Err(_) => self.blind.push(h),
            }
        }
        // What is new has no place yet.
        self.placed = Default::default();
    }
    fn shot(&self, h: isize) -> Result<Shot> {
        const ENABLE_3D: u32 = 0x400_0000;
        let kit = &self.kit;
        let of = hwnd(h);
        unsafe {
            let size = DwmQueryThumbnailSourceSize(Live(DwmRegisterThumbnail(kit.win, of)?).0)?;
            // The picture also has the invisible edges around the window, and is cut to what is seen. A minimised one has none.
            let mut all = RECT::default();
            GetWindowRect(of, &mut all)?;
            let seen = attribute::<RECT>(of, DWMWA_EXTENDED_FRAME_BOUNDS).filter(|_| !IsIconic(of).as_bool() && (size.cx, size.cy) == (all.right - all.left, all.bottom - all.top));
            let (off, wide, tall) = seen.map_or(((0, 0), size.cx, size.cy), |s| ((all.left - s.left, all.top - s.top), s.right - s.left, s.bottom - s.top));
            if wide < LEAST || tall < LEAST {
                return Err(E_BOUNDS.into());
            }
            let whole = RECT { right: size.cx, bottom: size.cy, ..Default::default() };
            let mut p = DWM_THUMBNAIL_PROPERTIES { fVisible: TRUE, opacity: u8::MAX, rcSource: whole, rcDestination: whole, ..Default::default() };
            p.dwFlags = ENABLE_3D | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_RECTSOURCE | DWM_TNP_RECTDESTINATION;
            let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
            (kit.shared)(kit.win, of, 2, &p, kit.dev.as_raw(), &mut v, &mut id).ok()?;
            let live = Live(id);
            if v.is_null() {
                return Err(E_POINTER.into());
            }
            let picture: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
            picture.SetOffsetX2(off.0 as f32)?;
            picture.SetOffsetY2(off.1 as f32)?;
            let frame: IDCompositionVisual3 = kit.dev.CreateVisual()?.cast()?;
            let content = kit.dev.CreateVisual()?;
            let clip = kit.rounded(0.0, 0.0, 0.0)?;
            content.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            content.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            content.AddVisual(&picture, false, None)?;
            frame.SetClip(&clip)?;
            frame.AddVisual(&content, false, None)?;
            frame.SetOpacity2(0.0)?;
            kit.root.AddVisual(&frame, false, None)?;
            Ok(Shot { h, frame, clip, content, size: (wide as f32, tall as f32), _live: live })
        }
    }
    /// Each picture into its box and this visible; all in pixels of the stage. Nothing shows outside of `within`, whose corners are
    /// round.
    pub fn put(&mut self, places: &[(isize, Rect, f32)], within: Rect) -> Result<()> {
        if self.placed.0 == places && self.placed.1 == within {
            return Ok(());
        }
        unsafe {
            for s in &self.shots {
                let Some((_, r, alpha)) = places.iter().find(|p| p.0 == s.h) else {
                    s.frame.SetOpacity2(0.0)?;
                    continue;
                };
                let at = fit(*r, s.size);
                s.frame.SetOffsetX2(at.x)?;
                s.frame.SetOffsetY2(at.y)?;
                s.content.SetTransform2(&Matrix3x2 { M11: at.w / s.size.0, M12: 0.0, M21: 0.0, M22: at.h / s.size.1, M31: 0.0, M32: 0.0 })?;
                round_off(&s.clip, at.w, at.h, ROUND * self.scale)?;
                s.frame.SetOpacity2(alpha.clamp(0.0, 1.0))?;
            }
            self.cut.SetLeft2(within.x)?;
            self.cut.SetTop2(within.y)?;
            round_off(&self.cut, within.right(), within.bottom(), 32.0 * self.scale)?;
            self.kit.dev.Commit()?;
        }
        self.placed = (places.to_vec(), within);
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::desk::over::tests::{pump, taken, unseen};
    use crate::desk::over::{scaled, solid};

    #[test]
    fn a_picture_fits_its_box() {
        let r = rect(10.0, 20.0, 200.0, 124.0);
        assert_eq!(fit(r, (1920.0, 1080.0)), rect(10.0, 26.0, 200.0, 113.0));
        assert_eq!(fit(r, (400.0, 800.0)), rect(79.0, 20.0, 62.0, 124.0));
        assert_eq!(fit(r, (0.0, 0.0)).w, 0.0);
    }

    fn window(x: i32, y: i32, w: i32, h: i32) -> HWND {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let hi = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SuavePeekTest"), ..Default::default() });
            CreateWindowExW(Default::default(), w!("SuavePeekTest"), w!("test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, y, w, h, None, None, Some(hi.into()), None).unwrap()
        }
    }

    /// With the real Windows, for a second, on a desktop of its own that nobody sees. The pictures themselves are only on the screen.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn pictures_of_windows_come_and_leave_nothing() {
        unseen(w!("SuavePeekTest"), on);
    }
    fn on(gpu: ID3D11Device) {
        let (one, two) = (window(40, 40, 400, 300), window(500, 100, 600, 400));
        pump(150);
        let _ = unsafe { ShowWindow(two, SW_MINIMIZE) };
        pump(150);
        let begun = Instant::now();
        let mut peek = Peek::new((0, 0, 800, 600), 1.0, &gpu).unwrap();
        println!("a stage takes {:.1} ms", begun.elapsed().as_secs_f32() * 1000.0);
        let begun = Instant::now();
        peek.fill(&[id(one), id(two), 12345]);
        println!("its pictures take {:.1} ms", begun.elapsed().as_secs_f32() * 1000.0);
        for s in &peek.shots {
            println!("{} {:?} minimised: {}", s.h, s.size, unsafe { IsIconic(hwnd(s.h)) }.as_bool());
        }
        println!("no picture of {:?}; the two are {} and {}", peek.blind, id(one), id(two));
        assert!(peek.shots.iter().any(|s| s.h == id(one)) && peek.blind.contains(&12345));
        let win = peek.kit.win;
        let within = rect(0.0, 100.0, 800.0, 300.0);
        peek.put(&[(id(one), rect(20.0, 120.0, 200.0, 124.0), 1.0), (id(two), rect(240.0, 120.0, 200.0, 124.0), 0.5)], within).unwrap();
        // The pictures are only on the screen, so a mark in the middle of one shows where it ends up: as tall as its box, in the middle.
        let dot = solid(&gpu, &peek.kit.dev, [0, 255, 255, 255]).unwrap();
        let shot = peek.shots.iter().find(|s| s.h == id(one)).unwrap();
        let (w, h) = shot.size;
        unsafe {
            let v = peek.kit.dev.CreateVisual().unwrap();
            v.SetContent(&dot).unwrap();
            v.SetTransform2(&scaled(8.0, w / 2.0 - 32.0, h / 2.0 - 32.0)).unwrap();
            shot.content.AddVisual(&v, false, None).unwrap();
            peek.kit.dev.Commit().unwrap();
        }
        peek.show(0);
        pump(200);
        let marked = |out: &[u8], x: i32, y: i32| out[((y * 800 + x) * 4) as usize..][..3] == [0, 255, 255];
        let half = (32.0 * 124.0 / h) as i32;
        let out = taken(win, 800, 600);
        assert!(marked(&out, 120, 182) && marked(&out, 120 - half + 3, 182) && marked(&out, 120, 182 + half - 3), "the mark is not in the middle");
        assert!(!marked(&out, 120 - half - 3, 182) && !marked(&out, 120, 182 - half - 3) && !marked(&out, 340, 182), "the mark is too large");
        // What has not come out of the dock yet is not seen.
        peek.put(&[(id(one), rect(20.0, 120.0, 200.0, 124.0), 1.0)], rect(0.0, 182.0, 800.0, 200.0)).unwrap();
        pump(100);
        let out = taken(win, 800, 600);
        assert!(marked(&out, 120, 186) && !marked(&out, 120, 178), "it is not cut");
        peek.fill(&[id(two)]);
        peek.put(&[], within).unwrap();
        let pictures: Vec<isize> = peek.shots.iter().map(|s| s._live.0).collect();
        drop(peek);
        pump(50);
        assert!(!unsafe { IsWindow(Some(win)) }.as_bool(), "the stage is still there");
        assert!(pictures.iter().all(|p| unsafe { DwmUnregisterThumbnail(*p) }.is_err()), "a picture still comes");
        for h in [one, two] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}
