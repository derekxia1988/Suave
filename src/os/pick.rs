//! A colour from anywhere on the screens: a loupe follows the pointer, a click copies the colour under it, Escape or another button
//! leaves. All of it happens on a thread of its own that lasts as long as the picking, with windows of its own: one without a
//! picture over all screens, which takes the clicks, and the loupe, which lets them through. Only the few pixels around the pointer
//! are ever copied. Nothing of this is there otherwise.
use super::picture::Picture;
use super::{clip, id, Post};
use crate::base::colour::Colour;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, BOOL};
use windows::Win32::Foundation::SIZE as Size;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Matrix3x2, Vector2};

/// Pixels of the screen across the loupe; odd, the middle one is the one that is picked.
pub const CELLS: usize = 13;
/// How large one of them is shown, the air around them, and the line with the value below.
const CELL: f32 = 9.0;
const EDGE: f32 = 10.0;
const LINE: f32 = 40.0;
pub const SIZE: (f32, f32) = (CELLS as f32 * CELL + 2.0 * EDGE, CELLS as f32 * CELL + EDGE + LINE);
/// From the pointer to the loupe.
const AWAY: i32 = 24;
/// Looked again this often, for what changes under a pointer that stands.
const LOOK: u32 = 50;
/// Nobody at the pointer for so long: the screens are given back.
const PATIENCE: Duration = Duration::from_secs(60);

/// What the loupe is drawn with.
#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub body: Colour,
    pub text: Colour,
    pub ring: Colour,
}

/// The pixels around the pointer, four bytes each as Windows keeps them: blue, green, red, one unused.
pub type Cells = [u8; CELLS * CELLS * 4];

/// Red, green and blue of the one in the middle.
pub fn middle(cells: &Cells) -> [u8; 3] {
    let at = (CELLS * (CELLS / 2) + CELLS / 2) * 4;
    [cells[at + 2], cells[at + 1], cells[at]]
}
/// "#3A7BD5"
pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
/// Where the loupe goes, in pixels: below and right of the pointer, or on the other side where that leaves the screen (left, top,
/// right, bottom) it is on.
pub fn place(at: (i32, i32), screen: (i32, i32, i32, i32), size: (i32, i32), away: i32) -> (i32, i32) {
    let side = |p: i32, lo: i32, hi: i32, long: i32| {
        let after = p + away;
        let q = if after + long <= hi { after } else { p - away - long };
        q.clamp(lo, (hi - long).max(lo))
    };
    (side(at.0, screen.0, screen.2, size.0), side(at.1, screen.1, screen.3, size.1))
}
/// A round sample of a colour, for the notification that says what was copied.
pub fn swatch(c: [u8; 3], side: u32) -> Picture {
    let r = side as f32 / 2.0;
    let dot = |i: u32| {
        let (x, y) = ((i % side) as f32 + 0.5 - r, (i / side) as f32 + 0.5 - r);
        let a = (r - 0.5 - x.hypot(y)).clamp(0.0, 1.0);
        [c[2], c[1], c[0], 255].map(|v| (v as f32 * a).round() as u8)
    };
    Picture { w: side, h: side, bgra: (0..side * side).flat_map(dot).collect() }
}

/// Draws the loupe into a bitmap of its own in memory.
struct Painter {
    dc: HDC,
    bitmap: HBITMAP,
    was: HGDIOBJ,
    bits: *mut u8,
    target: ID2D1DCRenderTarget,
    write: IDWriteFactory,
    format: IDWriteTextFormat,
    scale: f32,
    w: i32,
    h: i32,
}

fn rgba(c: Colour, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * a }
}
/// A bitmap of 32 bits that can be drawn on, rows from the top.
fn section(dc: HDC, w: i32, h: i32) -> Result<(HBITMAP, *mut u8)> {
    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let info = BITMAPINFO { bmiHeader: head, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    let b = unsafe { CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
    Ok((b, bits as *mut u8))
}

impl Painter {
    fn new(scale: f32) -> Result<Painter> {
        let (w, h) = ((SIZE.0 * scale).round() as i32, (SIZE.1 * scale).round() as i32);
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format =
                write.CreateTextFormat(w!("Segoe UI Variable Text"), None, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 15.0, w!(""))?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let target = factory.cast::<ID2D1Factory>()?.CreateDCRenderTarget(&props)?;
            let dc = CreateCompatibleDC(None);
            let (bitmap, bits) = match section(dc, w, h) {
                Ok(s) => s,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let was = SelectObject(dc, bitmap.into());
            Ok(Painter { dc, bitmap, was, bits, target, write, format, scale, w, h })
        }
    }
    fn paint(&self, cells: &Cells, colours: &Colours) -> Result<()> {
        unsafe {
            let t = &self.target;
            t.BindDC(self.dc, &RECT { left: 0, top: 0, right: self.w, bottom: self.h })?;
            t.BeginDraw();
            t.Clear(None);
            let k = self.scale;
            t.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 });
            let box_of = |x: f32, y: f32, w: f32, h: f32| D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
            let round = |r: D2D_RECT_F, q: f32| D2D1_ROUNDED_RECT { rect: r, radiusX: q, radiusY: q };
            let brush = t.CreateSolidColorBrush(&rgba(colours.body, 1.0), None)?;
            t.FillRoundedRectangle(&round(box_of(0.0, 0.0, SIZE.0, SIZE.1), 24.0), &brush);
            // The pixels, large and sharp, with round corners.
            let wide = CELLS as f32 * CELL;
            let glass = box_of(EDGE, EDGE, wide, wide);
            let opaque: Vec<u8> = cells.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            let small = t.CreateBitmap(
                D2D_SIZE_U { width: CELLS as u32, height: CELLS as u32 },
                Some(opaque.as_ptr() as _),
                CELLS as u32 * 4,
                &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 },
            )?;
            let large = t.CreateBitmapBrush(
                &small,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES { interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, ..Default::default() }),
                Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { M11: CELL, M12: 0.0, M21: 0.0, M22: CELL, M31: EDGE, M32: EDGE } }),
            )?;
            t.FillRoundedRectangle(&round(glass, 16.0), &large);
            // The middle one, in a line that shows on light and on dark.
            let at = EDGE + (CELLS / 2) as f32 * CELL;
            let white = t.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let black = t.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.55 }, None)?;
            t.DrawRoundedRectangle(&round(box_of(at - 2.0, at - 2.0, CELL + 4.0, CELL + 4.0), 3.0), &black, 1.0, None);
            t.DrawRoundedRectangle(&round(box_of(at - 0.75, at - 0.75, CELL + 1.5, CELL + 1.5), 2.0), &white, 1.5, None);
            // Its colour, and what it is called.
            let c = middle(cells);
            let is = t.CreateSolidColorBrush(&D2D1_COLOR_F { r: c[0] as f32 / 255.0, g: c[1] as f32 / 255.0, b: c[2] as f32 / 255.0, a: 1.0 }, None)?;
            let text: Vec<u16> = hex(c).encode_utf16().collect();
            let layout = self.write.CreateTextLayout(&text, &self.format, 100.0, LINE)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            const DOT: f32 = 18.0;
            const GAP: f32 = 9.0;
            let x = ((SIZE.0 - DOT - GAP - m.width) / 2.0).round();
            let cy = EDGE + wide + LINE / 2.0;
            let dot = D2D1_ELLIPSE { point: Vector2 { X: x + DOT / 2.0, Y: cy }, radiusX: DOT / 2.0, radiusY: DOT / 2.0 };
            t.FillEllipse(&dot, &is);
            brush.SetColor(&rgba(colours.ring, 1.0));
            t.DrawEllipse(&dot, &brush, 1.0, None);
            brush.SetColor(&rgba(colours.text, 1.0));
            t.DrawTextLayout(Vector2 { X: x + DOT + GAP, Y: cy - LINE / 2.0 }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            t.EndDraw(None, None)
        }
    }
    fn pixels(&self) -> Picture {
        let n = (self.w * self.h * 4) as usize;
        let bgra = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, n).to_vec()
        };
        Picture { w: self.w as u32, h: self.h as u32, bgra }
    }
}
impl Drop for Painter {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.was);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// The loupe as it looks, for pictures of it.
pub fn picture(cells: &Cells, scale: f32, colours: &Colours) -> Option<Picture> {
    let p = Painter::new(scale).ok()?;
    p.paint(cells, colours).ok()?;
    Some(p.pixels())
}

/// The screen around a point. What is beyond its edges is black.
struct Eye {
    screen: HDC,
    dc: HDC,
    bitmap: HBITMAP,
    was: HGDIOBJ,
    bits: *mut u8,
}
impl Eye {
    fn new() -> Result<Eye> {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let made = section(dc, CELLS as i32, CELLS as i32);
            let (bitmap, bits) = made.inspect_err(|_| {
                let _ = DeleteDC(dc);
                ReleaseDC(None, screen);
            })?;
            let was = SelectObject(dc, bitmap.into());
            Ok(Eye { screen, dc, bitmap, was, bits })
        }
    }
    fn look(&self, at: POINT, into: &mut Cells) -> bool {
        let half = (CELLS / 2) as i32;
        unsafe {
            if BitBlt(self.dc, 0, 0, CELLS as i32, CELLS as i32, Some(self.screen), at.x - half, at.y - half, SRCCOPY).is_err() {
                return false;
            }
            let _ = GdiFlush();
            let n = into.len();
            into.copy_from_slice(std::slice::from_raw_parts(self.bits, n));
        }
        true
    }
}
impl Drop for Eye {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.was);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
            ReleaseDC(None, self.screen);
        }
    }
}

/// What the window over the screens has been told.
#[derive(Clone, Copy, PartialEq)]
enum Told {
    Nothing,
    Moved,
    Picked,
    Left,
}
thread_local!(static TOLD: Cell<Told> = const { Cell::new(Told::Nothing) });
fn tell(t: Told) {
    // What ends it is not forgotten over what came after.
    if !matches!(TOLD.get(), Told::Picked | Told::Left) {
        TOLD.set(t);
    }
}
const CLASS: windows::core::PCWSTR = w!("Suave.Pick");

unsafe extern "system" fn over(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEMOVE => tell(Told::Moved),
        WM_TIMER => tell(Told::Moved),
        // On the way up, so that the button does not come up over some other program.
        WM_LBUTTONUP => tell(Told::Picked),
        WM_RBUTTONUP | WM_MBUTTONUP | WM_HOTKEY | WM_CLOSE | WM_DISPLAYCHANGE => tell(Told::Left),
        // Escape comes like this where the keyboard had to be taken.
        WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => tell(Told::Left),
        WM_MOUSEWHEEL => {}
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

/// Only one loupe at a time.
static PICKING: AtomicBool = AtomicBool::new(false);

/// What came of it: the colour that was picked, and whether it could be put on the clipboard. Nothing if it was left.
pub type Picked = Option<([u8; 3], bool)>;

/// What a test does instead of looking at the screen, showing windows and touching the clipboard: it is told the window.
struct Unseen {
    made: std::sync::mpsc::Sender<isize>,
    cells: Cells,
}

/// Let a loupe follow the pointer until something is picked or it is left. `false` if one is at it already.
pub fn start(colours: Colours, post: Post<Picked>) -> bool {
    if PICKING.swap(true, SeqCst) {
        return false;
    }
    super::spawn("pick", move || {
        let found = run(colours, None).unwrap_or(None);
        PICKING.store(false, SeqCst);
        post(found);
    });
    true
}

fn run(colours: Colours, unseen: Option<Unseen>) -> Result<Picked> {
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let cross = LoadCursorW(None, IDC_CROSS)?;
        let class = WNDCLASSW { lpfnWndProc: Some(over), hInstance: module, hCursor: cross, lpszClassName: CLASS, ..Default::default() };
        // Still there from last time, or new now.
        RegisterClassW(&class);
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let both = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // Without a picture of its own, this one is not seen and costs no memory, and still takes every click.
        let catch = CreateWindowExW(both | WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("Suave"), WS_POPUP, x, y, w, h, None, None, Some(module), None)?;
        let glass = CreateWindowExW(both | WS_EX_LAYERED | WS_EX_TRANSPARENT, CLASS, w!("Suave"), WS_POPUP, x, y, 1, 1, None, None, Some(module), None);
        let done = glass.and_then(|glass| {
            let done = follow(catch, glass, colours, unseen.as_ref());
            let _ = DestroyWindow(glass);
            done
        });
        let _ = DestroyWindow(catch);
        let _ = UnregisterClassW(CLASS, Some(module));
        done
    }
}

fn follow(catch: HWND, glass: HWND, colours: Colours, unseen: Option<&Unseen>) -> Result<Picked> {
    let eye = Eye::new()?;
    let mut painter: Option<Painter> = None;
    let mut cells: Cells = [0; CELLS * CELLS * 4];
    let mut shown: Option<(POINT, Cells)> = None;
    let mut moved = Instant::now();
    TOLD.set(Told::Moved);
    unsafe {
        match unseen {
            Some(u) => {
                let _ = u.made.send(id(catch));
            }
            None => {
                let _ = ShowWindow(catch, SW_SHOWNA);
                let _ = ShowWindow(glass, SW_SHOWNA);
                // Escape reaches us without taking the keyboard from anybody. Should another program have it, the keyboard is taken.
                if RegisterHotKey(Some(catch), 1, MOD_NOREPEAT, VK_ESCAPE.0 as u32).is_err() {
                    let _ = SetForegroundWindow(catch);
                }
            }
        }
        if SetTimer(Some(catch), 1, LOOK, None) == 0 {
            return Ok(None);
        }
        loop {
            let what = TOLD.get();
            if what != Told::Nothing {
                if what == Told::Left {
                    return Ok(None);
                }
                let mut at = POINT::default();
                if unseen.is_none() {
                    GetCursorPos(&mut at)?;
                }
                let seen = match unseen {
                    Some(u) => {
                        cells = u.cells;
                        true
                    }
                    None => eye.look(at, &mut cells),
                };
                if what == Told::Picked {
                    if !seen {
                        return Ok(None);
                    }
                    let c = middle(&cells);
                    return Ok(Some((c, unseen.is_some() || clip::write(&hex(c)))));
                }
                TOLD.set(Told::Nothing);
                if shown.as_ref().is_none_or(|(p, c)| *p != at || *c != cells) && seen {
                    if shown.as_ref().is_none_or(|(p, _)| *p != at) {
                        moved = Instant::now();
                    }
                    show(glass, &mut painter, at, &cells, &colours)?;
                    shown = Some((at, cells));
                }
                if moved.elapsed() > PATIENCE {
                    return Ok(None);
                }
            }
            let mut msg = MSG::default();
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                return Ok(None);
            }
            DispatchMessageW(&msg);
        }
    }
}

/// Draw the loupe for this point, as large as its screen asks for, and put it beside the pointer.
fn show(glass: HWND, painter: &mut Option<Painter>, at: POINT, cells: &Cells, colours: &Colours) -> Result<()> {
    unsafe {
        let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _: BOOL = GetMonitorInfoW(screen, &mut info);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let scale = dpi as f32 / 96.0;
        if painter.as_ref().is_none_or(|p| p.scale != scale) {
            *painter = None;
            *painter = Some(Painter::new(scale)?);
        }
        let Some(p) = painter else { return Ok(()) };
        p.paint(cells, colours)?;
        let r = info.rcMonitor;
        let (x, y) = place((at.x, at.y), (r.left, r.top, r.right, r.bottom), (p.w, p.h), (AWAY as f32 * scale) as i32);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(glass, None, Some(&POINT { x, y }), Some(&Size { cx: p.w, cy: p.h }), Some(p.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::super::hwnd;
    use super::*;
    use std::sync::mpsc::channel;

    fn colours() -> Colours {
        Colours { body: Colour::BLACK, text: Colour { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, ring: Colour::BLACK }
    }
    fn cells(c: [u8; 3]) -> Cells {
        let mut all = [0; CELLS * CELLS * 4];
        for p in all.chunks_exact_mut(4) {
            p.copy_from_slice(&[c[2], c[1], c[0], 0]);
        }
        all
    }
    #[test]
    fn colours_are_named_as_on_the_web() {
        assert_eq!(hex([58, 123, 213]), "#3A7BD5");
        assert_eq!(hex([0, 0, 0]), "#000000");
        let mut c = cells([1, 2, 3]);
        let at = (6 * CELLS + 6) * 4;
        c[at..at + 4].copy_from_slice(&[30, 20, 10, 0]);
        assert_eq!(middle(&c), [10, 20, 30]);
    }
    #[test]
    fn the_loupe_stays_on_its_screen() {
        let screen = (0, 0, 1920, 1080);
        let size = (137, 167);
        assert_eq!(place((100, 100), screen, size, 24), (124, 124));
        assert_eq!(place((1900, 1070), screen, size, 24), (1900 - 24 - 137, 1070 - 24 - 167));
        // A screen to the left of the main one.
        assert_eq!(place((-10, 500), (-1920, 0, 0, 1080), size, 24), (-10 - 24 - 137, 524));
        // One so small that neither side has room keeps it on the screen all the same.
        assert_eq!(place((50, 50), (0, 0, 150, 180), size, 24), (0, 0));
        for x in (-40..2000).step_by(37) {
            for y in (-40..1140).step_by(41) {
                let (px, py) = place((x, y), screen, size, 24);
                assert!(px >= 0 && py >= 0 && px + size.0 <= 1920 && py + size.1 <= 1080);
                // It never lies over the pixels it shows.
                if (0..1920).contains(&x) && (0..1080).contains(&y) {
                    let over = |a: i32, b: i32, l: i32| a + 6 >= b && a - 6 < b + l;
                    assert!(!(over(x, px, size.0) && over(y, py, size.1)), "{x},{y} under {px},{py}");
                }
            }
        }
    }
    #[test]
    fn a_swatch_is_round_and_of_that_colour() {
        let p = swatch([200, 100, 50], 32);
        let at = |x: usize, y: usize| &p.bgra[(y * 32 + x) * 4..][..4];
        assert_eq!(at(16, 16), [50, 100, 200, 255]);
        assert_eq!(at(0, 0), [0, 0, 0, 0]);
    }
    #[test]
    fn the_loupe_is_drawn() {
        let p = picture(&cells([58, 123, 213]), 1.0, &colours()).unwrap();
        assert_eq!((p.w, p.h), (137, 167));
        let at = |x: u32, y: u32| &p.bgra[((y * p.w + x) * 4) as usize..][..4];
        // The corner is empty, the middle of the glass is the colour.
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(40, 40), [213, 123, 58, 255]);
    }
    /// The windows are made and never shown, and nothing of the screen or the clipboard is touched: messages are posted to them
    /// as Windows would.
    #[test]
    fn a_click_picks_and_escape_leaves() {
        for (message, expect) in [(WM_LBUTTONUP, Some(([58, 123, 213], true))), (WM_HOTKEY, None), (WM_RBUTTONUP, None)] {
            let (made, window) = channel();
            let begun = std::thread::spawn(move || run(colours(), Some(Unseen { made, cells: cells([58, 123, 213]) })).unwrap());
            let w = window.recv_timeout(Duration::from_secs(10)).unwrap();
            unsafe {
                let _ = PostMessageW(Some(hwnd(w)), WM_MOUSEMOVE, WPARAM(0), LPARAM(0));
                PostMessageW(Some(hwnd(w)), message, WPARAM(0), LPARAM(0)).unwrap();
            }
            assert_eq!(begun.join().unwrap(), expect);
        }
    }
    #[test]
    fn what_ends_the_loupe_is_not_forgotten_over_what_comes_after() {
        // What reaches the window over the screens, on a thread of its own.
        std::thread::spawn(|| {
            let say = |m: u32, w: usize| {
                let answer = unsafe { over(HWND::default(), m, WPARAM(w), LPARAM(0)) };
                (TOLD.get(), answer.0)
            };
            // The wheel does nothing, and a click there gives nothing the keyboard.
            assert!(say(WM_MOUSEWHEEL, 0) == (Told::Nothing, 0));
            assert!(say(WM_MOUSEACTIVATE, 0) == (Told::Nothing, MA_NOACTIVATE as isize));
            assert!(say(WM_KEYDOWN, VK_SPACE.0 as usize).0 == Told::Nothing);
            assert!(say(WM_MOUSEMOVE, 0).0 == Told::Moved);
            for m in [WM_RBUTTONUP, WM_MBUTTONUP, WM_HOTKEY, WM_CLOSE, WM_DISPLAYCHANGE, WM_LBUTTONUP] {
                TOLD.set(Told::Moved);
                let ends = if m == WM_LBUTTONUP { Told::Picked } else { Told::Left };
                assert!(say(m, 0).0 == ends && say(WM_TIMER, 0).0 == ends && say(WM_LBUTTONUP, 0).0 == ends, "{m}");
            }
            TOLD.set(Told::Nothing);
            assert!(say(WM_KEYDOWN, VK_ESCAPE.0 as usize).0 == Told::Left);
        })
        .join()
        .unwrap();
    }
    #[test]
    fn a_second_loupe_is_not_let_loose() {
        PICKING.store(true, SeqCst);
        assert!(!start(colours(), std::sync::Arc::new(|_| panic!("none was started"))));
        PICKING.store(false, SeqCst);
    }
}
