//! The stage of the overview: every desktop as a miniature of the screen, made of live pictures of its wallpaper and windows. Where
//! they stand is decided by the shell; this only puts them there. It is there only while the overview is.
use super::*;
use crate::base::colour::Colour;
use crate::base::rect::Rect;

/// A live picture on the stage, and what it was made for: it is kept for as long as that stays the same.
struct Item {
    h: isize,
    at: RECT,
    active: bool,
    beads: isize,
    visual: IDCompositionVisual2,
    /// Keeps the pictures coming.
    _live: Vec<Live>,
}
/// One desktop: a box with round corners, and in it the screen made small.
struct Card {
    frame: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    content: IDCompositionVisual2,
    /// The wallpaper, and the icons that lie on it.
    paper: Option<Item>,
    /// Front to back.
    items: Vec<Item>,
}

pub struct Stage {
    cards: Vec<Card>,
    /// The window somebody drags, above all miniatures, on a visual of its own that moves it.
    held: Option<Item>,
    lift: IDCompositionVisual2,
    /// Everything that the camera moves.
    world: IDCompositionVisual2,
    /// What the frame is made of, behind the miniatures: the frame grows inward as the desktops shrink.
    back: IDCompositionVisual2,
    body: [u8; 4],
    /// The screen, in pixels.
    area: RECT,
    gpu: ID3D11Device,
    /// Last, so that the pictures are gone before the window is.
    kit: Kit,
}

/// Where the stage is to be, all in pixels of the screen.
pub struct Look<'a> {
    /// The world is on the screen at `world * s + (x, y)`.
    pub camera: (f32, f32, f32),
    /// The miniatures in the world.
    pub cells: &'a [Rect],
    /// Windows that are seen somewhere else on their desktop than they are, in pixels of that screen.
    pub moved: &'a [(isize, Rect)],
    /// Their corners, as they are seen.
    pub round: f32,
    /// The window that is dragged, in the world.
    pub lift: Option<Rect>,
    pub alpha: f32,
}

fn pixel(c: Colour) -> [u8; 4] {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [b(c.b), b(c.g), b(c.r), 255]
}
/// A small piece of one colour, to be stretched.
const DOT: u32 = 8;
pub(super) fn solid(gpu: &ID3D11Device, dev: &IDCompositionDesktopDevice, px: [u8; 4]) -> Result<IDCompositionSurface> {
    let all = [px; (DOT * DOT) as usize];
    unsafe {
        let s = dev.CreateSurface(DOT, DOT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
        let mut at = POINT::default();
        let page: ID3D11Texture2D = s.BeginDraw(None, &mut at)?;
        let to = D3D11_BOX { left: at.x as u32, top: at.y as u32, front: 0, right: at.x as u32 + DOT, bottom: at.y as u32 + DOT, back: 1 };
        gpu.GetImmediateContext()?.UpdateSubresource(&page, 0, Some(&to), all.as_ptr() as _, DOT * 4, 0);
        s.EndDraw()?;
        Ok(s)
    }
}
pub(super) fn scaled(s: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: x, M32: y }
}

impl Stage {
    /// `area` in pixels: left, top, width, height. Nothing is seen before `show`.
    pub fn new(area: (i32, i32, i32, i32), scale: f32, gpu: &ID3D11Device, body: Colour) -> Result<Stage> {
        let (x, y, w, h) = area;
        let kit = Kit::new(area, scale, gpu, true)?;
        unsafe {
            let (back, world, lift) = (kit.dev.CreateVisual()?, kit.dev.CreateVisual()?, kit.dev.CreateVisual()?);
            back.SetTransform2(&Matrix3x2 { M11: w as f32 / DOT as f32, M12: 0.0, M21: 0.0, M22: h as f32 / DOT as f32, M31: 0.0, M32: 0.0 })?;
            back.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
            back.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            world.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            world.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            kit.root.AddVisual(&back, false, None)?;
            kit.root.AddVisual(&world, false, None)?;
            world.AddVisual(&lift, false, None)?;
            let area = RECT { left: x, top: y, right: x + w, bottom: y + h };
            let mut me = Stage { cards: vec![], held: None, lift, world, back, body: [0; 4], area, gpu: gpu.clone(), kit };
            me.paint(body)?;
            Ok(me)
        }
    }
    /// The colour behind the miniatures. It changes when the theme does.
    pub fn paint(&mut self, body: Colour) -> Result<()> {
        let px = pixel(body);
        if px != self.body {
            unsafe { self.back.SetContent(&solid(&self.gpu, &self.kit.dev, px)?)? };
            self.body = px;
        }
        Ok(())
    }
    pub fn show(&self, below: isize) {
        self.kit.show(below);
    }
    fn card(&self) -> Result<Card> {
        unsafe {
            let (frame, content) = (self.kit.dev.CreateVisual()?, self.kit.dev.CreateVisual()?);
            let clip = self.kit.rounded(0.0, 0.0, 0.0)?;
            frame.SetClip(&clip)?;
            frame.AddVisual(&content, false, None)?;
            self.world.AddVisual(&frame, false, None)?;
            // What is held stays above.
            self.world.RemoveVisual(&self.lift)?;
            self.world.AddVisual(&self.lift, false, None)?;
            Ok(Card { frame, clip, content, paper: None, items: vec![] })
        }
    }
    /// A desktop has gone; those behind it move up.
    pub fn remove(&mut self, i: usize) {
        if i < self.cards.len() {
            let gone = self.cards.remove(i);
            let _ = unsafe { self.world.RemoveVisual(&gone.frame) };
        }
    }
    fn picture(&self, w: &Seen) -> Result<Item> {
        let mut live = vec![];
        let visual = self.kit.card(w, (self.area.left, self.area.top), &mut live)?;
        Ok(Item { h: w.h, at: w.at, active: w.active, beads: w.beads, visual, _live: live })
    }
    fn wallpaper(&self) -> Option<Item> {
        self.picture(&self.kit.backdrop(&self.area).ok()?).ok()
    }
    /// Show these windows, front to back, on `desks` miniatures. `held`: the one that is dragged, which is on none of them. Says
    /// which of them there is no picture of; whoever asked draws something in their place.
    pub fn fill(&mut self, desks: usize, windows: &[Seen], held: Option<isize>) -> Result<Vec<isize>> {
        // Pictures that are there are moved about rather than asked for again.
        let mut spare: Vec<Item> = self.held.take().into_iter().collect();
        unsafe { self.lift.RemoveAllVisuals()? };
        for c in &mut self.cards {
            unsafe { c.content.RemoveAllVisuals()? };
            spare.append(&mut c.items);
        }
        while self.cards.len() > desks {
            self.remove(self.cards.len() - 1);
        }
        while self.cards.len() < desks {
            let c = self.card()?;
            self.cards.push(c);
        }
        let mut blind = vec![];
        for i in 0..desks {
            if self.cards[i].paper.is_none() {
                self.cards[i].paper = self.wallpaper();
            }
            for w in windows.iter().filter(|w| w.desk.is_none_or(|d| d == i)) {
                let kept = spare.iter().position(|s| s.h == w.h && s.at == w.at && s.active == w.active && s.beads == w.beads).map(|k| spare.swap_remove(k));
                // A window that has just been closed is no reason to give up.
                let Some(item) = kept.or_else(|| self.picture(w).ok()) else {
                    blind.push(w.h);
                    continue;
                };
                if held == Some(w.h) && self.held.is_none() {
                    unsafe {
                        item.visual.SetOffsetX2(0.0)?;
                        item.visual.SetOffsetY2(0.0)?;
                        item.visual.SetTransform2(&scaled(1.0, 0.0, 0.0))?;
                        self.lift.AddVisual(&item.visual, false, None)?;
                    }
                    self.held = Some(item);
                } else {
                    unsafe {
                        item.visual.SetOffsetX2((item.at.left - self.area.left) as f32)?;
                        item.visual.SetOffsetY2((item.at.top - self.area.top) as f32)?;
                    }
                    self.cards[i].items.push(item);
                }
            }
            let c = &self.cards[i];
            // Back to front, each on top of the last one.
            for item in c.paper.iter().chain(c.items.iter().rev()) {
                unsafe { c.content.AddVisual(&item.visual, false, None)? };
            }
        }
        Ok(blind)
    }
    /// Put everything where it is now.
    pub fn put(&self, look: &Look) -> Result<()> {
        let (s, x, y) = look.camera;
        let (wide, tall) = ((self.area.right - self.area.left) as f32, (self.area.bottom - self.area.top) as f32);
        unsafe {
            self.world.SetTransform2(&scaled(s, x, y))?;
            for (c, r) in self.cards.iter().zip(look.cells) {
                c.frame.SetOffsetX2(r.x)?;
                c.frame.SetOffsetY2(r.y)?;
                c.content.SetTransform2(&scaled(r.w / wide, 0.0, 0.0))?;
                // Exactly as tall as the screen made small, which may be a part of a pixel more than the box: close up, that part is
                // large enough to be seen.
                round_off(&c.clip, r.w, r.w / wide * tall, look.round / s.max(0.01))?;
                for item in &c.items {
                    let at = look.moved.iter().find(|m| m.0 == item.h).map(|m| m.1);
                    let own = ((item.at.left - self.area.left) as f32, (item.at.top - self.area.top) as f32);
                    let (x, y, k) = at.map_or((own.0, own.1, 1.0), |r| (r.x, r.y, r.w / (item.at.right - item.at.left).max(1) as f32));
                    item.visual.SetTransform2(&scaled(k, 0.0, 0.0))?;
                    item.visual.SetOffsetX2(x)?;
                    item.visual.SetOffsetY2(y)?;
                }
            }
            if let (Some(item), Some(r)) = (&self.held, look.lift) {
                let k = r.w / (item.at.right - item.at.left).max(1) as f32;
                self.lift.SetTransform2(&scaled(k, r.x, r.y))?;
            }
            self.kit.root.SetOpacity2(look.alpha.clamp(0.0, 1.0))?;
            self.kit.dev.Commit()
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        // Out of sight first, or the pictures would be seen to go one by one.
        let _ = unsafe { ShowWindow(self.kit.win, SW_HIDE) };
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub(crate) mod tests {
    use super::*;
    use crate::base::rect::rect;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

    windows_core::link!("user32.dll" "system" fn PrintWindow(of: HWND, to: HDC, flags: u32) -> BOOL);
    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const c_void, flags: u32, access: u32, rights: *const c_void) -> isize);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desktop: isize) -> BOOL);
    windows_core::link!("user32.dll" "system" fn CloseDesktop(desktop: isize) -> BOOL);

    pub fn pump(ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut m = MSG::default();
        while Instant::now() < end {
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            // This also loads dwmapi.dll, which the shell has done long before it has a stage.
            let _ = unsafe { DwmFlush() };
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    fn window(x: i32, y: i32, w: i32, h: i32) -> HWND {
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let hi = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SuaveOverTest"), ..Default::default() });
            CreateWindowExW(WS_EX_TOOLWINDOW, w!("SuaveOverTest"), w!(""), WS_POPUP | WS_VISIBLE, x, y, w, h, None, None, Some(hi.into()), None).unwrap()
        }
    }
    /// What DirectComposition shows in this window, as blue, green, red, alpha. Live pictures of windows are not in it: only the
    /// screen itself has those.
    pub fn taken(win: HWND, w: i32, h: i32) -> Vec<u8> {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, bmp.into());
            // 2: also what DirectComposition puts there.
            assert!(PrintWindow(win, dc, 2).as_bool());
            let _ = GdiFlush();
            let out = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            out
        }
    }

    /// With the real Windows, for a second or so, on a desktop of its own that nobody sees.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn a_stage_takes_live_pictures_places_them_and_leaves_nothing() {
        unseen(w!("SuaveOverTest"), on);
    }
    /// Try something on a desktop of its own that nobody sees.
    pub fn unseen(name: PCWSTR, work: fn(ID3D11Device)) {
        let desktop = unsafe { CreateDesktopW(name, PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()) };
        assert_ne!(desktop, 0);
        let done = std::thread::spawn(move || {
            unsafe {
                assert!(SetThreadDesktop(desktop).as_bool());
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut gpu = None;
            unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut gpu), None, None) }
                .unwrap();
            work(gpu.unwrap());
        })
        .join();
        let _ = unsafe { CloseDesktop(desktop) };
        done.unwrap();
    }
    fn on(gpu: ID3D11Device) {
        let (one, two, all) = (window(40, 40, 240, 160), window(300, 160, 240, 160), window(520, 20, 80, 60));
        pump(100);
        let seen = |h: HWND, desk, x: i32, y: i32, w: i32, t: i32| Seen {
            h: id(h),
            desk,
            at: RECT { left: x, top: y, right: x + w, bottom: y + t },
            round: 8.0,
            shade: true,
            through: false,
            active: false,
            beads: 0,
        };
        let mut windows = [seen(one, Some(0), 40, 40, 240, 160), seen(two, Some(1), 300, 160, 240, 160), seen(all, None, 520, 20, 80, 60)];
        let grey = Colour { r: 0.2, g: 0.2, b: 0.2, a: 1.0 };
        let mut stage = Stage::new((0, 0, 640, 360), 1.0, &gpu, grey).unwrap();
        let win = stage.kit.win;
        assert_eq!(stage.fill(2, &windows, None).unwrap(), [], "no picture of these");
        let count = |s: &Stage| s.cards.iter().map(|c| c.items.len()).collect::<Vec<_>>();
        // The one that is on every desktop is on both.
        assert_eq!(count(&stage), [2, 2]);
        // A mark in each miniature, at a place of the screen, shows where the screen's places end up.
        let dot = solid(&gpu, &stage.kit.dev, [0, 255, 255, 255]).unwrap();
        for c in &stage.cards {
            unsafe {
                let v = stage.kit.dev.CreateVisual().unwrap();
                v.SetContent(&dot).unwrap();
                v.SetTransform2(&scaled(8.0, 320.0, 160.0)).unwrap();
                c.content.AddVisual(&v, false, None).unwrap();
            }
        }
        // Two miniatures of half the size side by side.
        let cells = [rect(0.0, 90.0, 320.0, 180.0), rect(320.0, 90.0, 320.0, 180.0)];
        let mut look = Look { camera: (1.0, 0.0, 0.0), cells: &cells, moved: &[], round: 0.0, lift: None, alpha: 1.0 };
        stage.put(&look).unwrap();
        stage.show(0);
        pump(200);
        let check = |out: &[u8], x: i32, y: i32, want: [u8; 3], what: &str| {
            let p = &out[((y * 640 + x) * 4) as usize..][..3];
            assert!(p.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 24), "{what} at {x},{y}: {p:?} instead of {want:?}");
        };
        let (mark, back) = ([0, 255, 255], [51, 51, 51]);
        let out = taken(win, 640, 360);
        // 64 units of the screen at half the size, from the middle of the screen.
        check(&out, 175, 185, mark, "the mark in the first");
        check(&out, 495, 185, mark, "the mark in the second");
        check(&out, 195, 185, back, "beside the mark");
        check(&out, 40, 30, back, "the backdrop");
        // Closer: the second miniature fills the whole, as it does before the stage goes.
        look.camera = (2.0, -640.0, -180.0);
        stage.put(&look).unwrap();
        pump(100);
        let out = taken(win, 640, 360);
        check(&out, 350, 190, mark, "where it really is");
        check(&out, 300, 190, back, "nothing of the first");
        // A window is taken up, carried and put down on the other desktop.
        stage.fill(2, &windows, Some(id(one))).unwrap();
        assert_eq!((count(&stage), stage.held.as_ref().map(|i| i.h)), (vec![1, 2], Some(id(one))));
        look.lift = Some(rect(330.0, 100.0, 120.0, 80.0));
        stage.put(&look).unwrap();
        windows[0].desk = Some(1);
        stage.fill(2, &windows, None).unwrap();
        assert_eq!((count(&stage), stage.held.is_none()), (vec![1, 3], true));
        // One desktop less.
        stage.remove(0);
        windows.iter_mut().for_each(|w| w.desk = w.desk.map(|_| 0));
        stage.fill(1, &windows, None).unwrap();
        assert_eq!(count(&stage), [3]);
        let pictures: Vec<isize> = stage.cards.iter().flat_map(|c| &c.items).flat_map(|i| &i._live).map(|l| l.0).collect();
        drop(stage);
        pump(30);
        assert!(!unsafe { IsWindow(Some(win)) }.as_bool(), "the stage is still there");
        assert!(pictures.iter().all(|p| unsafe { DwmUnregisterThumbnail(*p) }.is_err()), "a picture still comes");
        for h in [one, two, all] {
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}
