//! Drawing on the graphics card, straight into a transparent window that covers the screen. Nothing is
//! drawn while nothing moves; while something does, one picture is made for every refresh of the screen.
//! A picture is first written down as a list. Set beside the list of the one before, that says what differs, and only that is painted.
use crate::base::colour::Colour;
use crate::base::damage::{add, differ, Area};
use crate::base::rect::Rect;
use crate::base::tint::Dress;
use crate::glass::{reshaped, Backing, Frame, Pane};
use crate::liquid::{figures, Bend};
use crate::os::picture::Picture;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::thread::JoinHandle;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, SetProcessWorkingSetSize, SetThreadPriority, WaitForSingleObject, THREAD_PRIORITY_HIGHEST};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

struct Text {
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
    /// From the top of the layout to the middle of its capital letters.
    middle: f32,
    /// Where its ink is, from where the layout is put: left, top, right, bottom.
    ink: [f32; 4],
    /// The number of the whole picture it was last wanted for.
    seen: u32,
}

/// A picture kept in memory, and on the graphics card only from when it is first drawn until things come to rest. There a
/// small one takes far more than its size, and on many computers all of it counts twice.
pub struct Kept {
    picture: Picture,
    card: OnceCell<ID2D1Bitmap1>,
    /// The same in the other looks it has been asked for, the latest last.
    worn: RefCell<Vec<(Dress, ID2D1Bitmap1)>>,
    /// The pixels of the look made last, which stay when the card lets go: the dock is dressed again after every rest, and at once.
    made: RefCell<Option<(Dress, Picture)>>,
}
/// How many looks of one picture are kept on the card: the two that fade into each other, and those the settings show side by side.
const WARDROBE: usize = 8;
impl Kept {
    pub fn new(picture: Picture) -> Option<Kept> {
        whole(&picture).then(|| Kept { picture, card: OnceCell::new(), worn: RefCell::default(), made: RefCell::default() })
    }
    /// It goes to the card again when it is next drawn.
    pub fn let_go(&mut self) {
        self.card.take();
        self.worn.get_mut().clear();
    }
    /// The dressed pixels go as well, for one that is seen only now and then.
    pub fn undress(&mut self) {
        self.made.get_mut().take();
    }
}

fn whole(p: &Picture) -> bool {
    // One without height has nothing to show, and the driver of a graphics card falls over it. The numbers are multiplied where they cannot
    // run over.
    const MOST: u32 = 16_384;
    (1..=MOST).contains(&p.w) && (1..=MOST).contains(&p.h) && p.bgra.len() as u64 >= p.w as u64 * p.h as u64 * 4
}

/// More than so many times smaller, Windows does not draw a picture in its best way: it gives up, and the whole picture of the screen with
/// it. What grows out of a line or goes back into one is as small as that for a moment.
const FINEST: f32 = 8.0;
/// How a picture is made `down` times smaller.
fn smoothly(down: f32) -> D2D1_INTERPOLATION_MODE {
    if (0.99..=3.0).contains(&down) || down > FINEST {
        D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR
    } else {
        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
    }
}

/// One thing that is drawn. Two that are equal, in the same place of two pictures, give the same pixels.
#[derive(PartialEq)]
enum Op {
    Fill {
        r: Rect,
        q: f32,
        c: Colour,
    },
    Ring {
        r: Rect,
        q: f32,
        width: f32,
        c: Colour,
    },
    Line {
        p: Vec<(f32, f32)>,
        width: f32,
        c: Colour,
    },
    Mark {
        r: Rect,
        c: Colour,
    },
    Shape {
        bends: Vec<Bend>,
        c: Colour,
        along: Option<f32>,
    },
    Image {
        b: ID2D1Bitmap1,
        r: Rect,
        a: f32,
    },
    Cover {
        b: ID2D1Bitmap1,
        r: Rect,
        q: f32,
        a: f32,
    },
    Text {
        layout: IDWriteTextLayout,
        x: f32,
        y: f32,
        c: Colour,
    },
    /// `how`: as `FREE`, `CUT` or `LAYER`, which is only known once what is inside has been said.
    Clip {
        r: Rect,
        q: f32,
        /// Over this much it fades in from the upper end, and out to the lower one.
        top: f32,
        soft: f32,
        how: u8,
    },
    Unclip {
        how: u8,
    },
}
/// Nothing inside reaches the edge of the box, so there is nothing to clip.
const FREE: u8 = 0;
/// Something reaches over a straight part of the edge: a plain cut will do.
const CUT: u8 = 1;
/// Something reaches into a round corner, or fades out: it takes a layer of its own, which costs.
const LAYER: u8 = 2;

#[derive(PartialEq)]
struct Item {
    op: Op,
    /// Sized by and moved by.
    m: (f32, f32, f32),
    crisp: bool,
    /// Which boxes it is clipped to.
    under: u64,
    /// The pixels it can reach.
    at: Area,
}

/// A box that is clipped to, while what is in it is being said.
struct Open {
    item: usize,
    /// Left, top, right, bottom and how round, in pixels.
    edge: [f32; 4],
    q: f32,
    how: u8,
    under: u64,
}

/// What everything else lies on.
#[derive(PartialEq)]
struct Ground {
    opening: Vec<Bend>,
    /// Where the closed line of it begins that has a strength of its own, and how strong.
    own: Option<(usize, f32)>,
    body: Colour,
    pane: Pane,
    glass: f32,
    glint: Option<(f32, f32)>,
}

/// One cut of the typeface, made for sizes up to `most`, and how high its capitals are for every unit of size.
struct Cut {
    most: f32,
    name: HSTRING,
    capital: f32,
}

/// Is this the way the graphics card says that it went away?
pub fn gone(e: &Error) -> bool {
    [D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].contains(&e.code())
}

pub struct Gfx {
    /// The processor draws, for there was no graphics card when this was made.
    pub software: bool,
    d3d: ID3D11Device,
    factory: ID2D1Factory1,
    dc: ID2D1DeviceContext,
    swap: IDXGISwapChain2,
    ready: HANDLE,
    #[cfg_attr(not(feature = "tour"), allow(dead_code))]
    target: ID2D1Bitmap1,
    pub back: Backing,
    write: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    cuts: Vec<Cut>,
    icons: HSTRING,
    /// Digits that are all equally wide, so that columns of numbers stand straight and a clock does not wobble.
    even: Option<IDWriteTypography>,
    formats: HashMap<(bool, u32, u32), IDWriteTextFormat>,
    texts: HashMap<(String, u32, u32, u32), Text>,
    /// Counts the whole pictures, to tell which lines of text are still shown.
    pictures: u32,
    pub scale: f32,
    /// The size in units, not pixels.
    pub w: f32,
    pub h: f32,
    /// Everything is drawn this much visible.
    pub alpha: f32,
    /// How round the corners of boxes are; 1 as it was made.
    pub corners: f32,
    local: Matrix3x2,
    frame: Frame,
    /// Is what is drawn written down, to be painted at the end? Not while only parts are painted, which happens at once.
    writing: bool,
    list: Vec<Item>,
    ground: Option<Ground>,
    open: Vec<Open>,
    hard: bool,
    /// The list and the ground of the last picture that was handed over, if they can be relied on.
    was: Vec<Item>,
    ground_was: Option<Ground>,
    known: bool,
    /// What changed in the two pictures before: the one that is painted next still lacks it.
    stale: [Vec<Area>; 2],
    /// Parts painted since `was` was written.
    loose: Vec<Area>,
    /// Waited for the screen and then had nothing to hand over: no need to wait again.
    held: bool,
    size: (i32, i32),
    /// Lines of text that wrap, kept for as long as the others.
    blocks: HashMap<(String, u32, u32, u32, u32), Text>,
    #[cfg(feature = "tour")]
    pub exact: Exact,
    /// How many whole pictures in a row were the same but for the parts that `only` paints. The screen takes turns with a few of
    /// them, and a part can only be painted into one that is right everywhere else.
    alike: u32,
    /// The picture being made is one of those.
    like: bool,
    /// The parts painted into this picture, in pixels. None: all of it.
    parts: Vec<RECT>,
}
/// For the tour: is every picture that was partly painted the same as one painted whole?
#[cfg(feature = "tour")]
#[derive(Default)]
pub struct Exact {
    pub on: bool,
    pub compared: u32,
    /// Pictures with a pixel that differs, and by how much at most; the most pixels of one picture that differ by more than 3.
    pub differed: u32,
    pub worst: u8,
    pub far: u32,
    /// `far` as it was before a round that is held to its own limit.
    pub before: u32,
    /// The most pixels of one picture that are far off, as what is left behind from an earlier picture is.
    pub gross: u32,
    whole: Option<ID2D1Bitmap1>,
}
/// Pictures that take turns.
pub const TURNS: u32 = 3;
/// So many lines of text are kept laid out before those out of sight are let go.
const LINES: usize = 160;

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
const SAME: Matrix3x2 = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };

/// The corner of a box as round as was chosen. Circles stay circles, and what is only a few pixels thin keeps its round ends.
fn corner(w: f32, h: f32, radius: f32, round: f32) -> f32 {
    let half = (w.min(h) / 2.0).max(0.0);
    let r = radius.min(half).max(0.0);
    if round == 1.0 || w.min(h) <= 8.0 {
        return r;
    }
    // Buttons turn from circles into boxes and dots stretch into pills while one looks, so what is nearly a circle is nearly spared.
    let square = 1.0 - ((w - h).abs() / half).min(1.0);
    let full = ((r / half - 0.6) / 0.4).clamp(0.0, 1.0);
    let round = round + (1.0 - round) * square * full;
    (r * round).clamp(r.min(3.0), half)
}
fn quad(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}
fn pt(p: (f32, f32)) -> Vector2 {
    Vector2 { X: p.0, Y: p.1 }
}

thread_local!(static EARLY: RefCell<Option<JoinHandle<Result<ID3D11Device>>>> = const { RefCell::new(None) });
/// Begin to wake the graphics card. It is by far the slowest thing at the start, and needs nobody's help.
pub fn wake() {
    EARLY.with(|e| {
        *e.borrow_mut() = std::thread::Builder::new()
            .name("card".into())
            .spawn(|| {
                // Somebody waits for this, however busy the computer is.
                let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
                device()
            })
            .ok()
    });
}
fn device() -> Result<ID3D11Device> {
    // Without threads of its own the driver needs less of everything, and we have little to draw.
    let lean = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
    let mut d3d = None;
    let mut last = Error::empty();
    for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        match unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), lean, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None) } {
            Ok(()) => break,
            Err(e) => last = e,
        }
    }
    d3d.ok_or(last)
}

impl Gfx {
    pub fn new(window: HWND, w: i32, h: i32, scale: f32) -> Result<Gfx> {
        unsafe {
            let d3d = match EARLY.with(|e| e.borrow_mut().take()).and_then(|e| e.join().ok()) {
                // It may have gone again already, when the driver starts anew.
                Some(Ok(d)) if d.GetDeviceRemovedReason().is_ok() => d,
                _ => device()?,
            };
            let dxgi: IDXGIDevice = d3d.cast()?;
            // The same on the graphics card, where it is allowed.
            let _ = dxgi.SetGPUThreadPriority(5);
            let card = dxgi.GetAdapter()?;
            let software = card.cast::<IDXGIAdapter1>().and_then(|c| c.GetDesc1()).is_ok_and(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0);
            let maker: IDXGIFactory2 = card.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w as u32,
                Height: h as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: TURNS,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
                ..Default::default()
            };
            let swap: IDXGISwapChain2 = maker.CreateSwapChainForComposition(&d3d, &desc, None)?.cast()?;
            // One picture in reserve: a single slow one is then not seen, for a delay of one refresh.
            swap.SetMaximumFrameLatency(2)?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetDpi(96.0, 96.0);
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: FORMAT,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target = dc.CreateBitmapFromDxgiSurface(&swap.GetBuffer::<IDXGISurface>(0)?, Some(&props))?;
            dc.SetTarget(&target);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let back = Backing::new(window, &swap.cast()?)?;
            let frame = Frame::new(&dc, w, h, scale)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let capital = |name: &str| -> Option<f32> {
                let (mut all, mut i, mut yes) = (None, 0, BOOL(0));
                write.GetSystemFontCollection(&mut all, false).ok()?;
                let all: IDWriteFontCollection = all?;
                all.FindFamilyName(&HSTRING::from(name), &mut i, &mut yes).ok()?;
                if !yes.as_bool() {
                    return None;
                }
                let font = all.GetFontFamily(i).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
                let mut m = DWRITE_FONT_METRICS::default();
                font.GetMetrics(&mut m);
                Some(m.capHeight as f32 / m.designUnitsPerEm.max(1) as f32)
            };
            let cut = |most: f32, name: &str| capital(name).map(|capital| Cut { most, name: name.into(), capital });
            let mut cuts: Vec<Cut> = cut(f32::MAX, "Google Sans Flex").into_iter().collect();
            if cuts.is_empty() {
                // Small letters need more air between them than large ones; the typeface has a cut for each.
                cuts.extend([cut(12.4, "Segoe UI Variable Small"), cut(19.9, "Segoe UI Variable Text"), cut(f32::MAX, "Segoe UI Variable Display")].into_iter().flatten());
            }
            if cuts.last().is_none_or(|c| c.most < f32::MAX) {
                cuts.push(Cut { most: f32::MAX, name: "Segoe UI".into(), capital: 0.7 });
            }
            let icons = if capital("Segoe Fluent Icons").is_some() { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" }.into();
            let even = write.CreateTypography().ok().filter(|t| t.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 }).is_ok());
            let ends = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 1.0,
                ..Default::default()
            };
            let round = factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&ends, None)?;
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            // Last, because it has to be closed by hand and nothing may fail after it.
            let ready = swap.GetFrameLatencyWaitableObject();
            Ok(Gfx {
                software,
                d3d,
                factory,
                dc,
                swap,
                ready,
                target,
                back,
                write,
                brush,
                round,
                cuts,
                icons,
                even,
                formats: HashMap::new(),
                texts: HashMap::new(),
                pictures: 0,
                scale,
                w: w as f32 / scale,
                h: h as f32 / scale,
                alpha: 1.0,
                corners: 1.0,
                local: SAME,
                frame,
                writing: false,
                list: vec![],
                ground: None,
                open: vec![],
                hard: false,
                was: vec![],
                ground_was: None,
                known: false,
                stale: Default::default(),
                loose: vec![],
                held: false,
                size: (w, h),
                blocks: HashMap::new(),
                #[cfg(feature = "tour")]
                exact: Exact { on: std::env::var_os("SUAVE_EXACT").is_some(), ..Default::default() },
                alike: 0,
                like: false,
                parts: vec![],
            })
        }
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.d3d
    }
    /// Wait until the screen is ready for another picture. Drawing right after that keeps what is
    /// shown as close as possible to what the hand just did.
    pub fn wait(&mut self) {
        if !std::mem::take(&mut self.held) {
            unsafe {
                WaitForSingleObject(self.ready, 100);
            }
        }
    }
    /// `alike`: nothing differs from the one before but what could also be painted with `only`.
    pub fn begin(&mut self, alike: bool) {
        // Each line kept laid out takes some kilobytes, and clocks and titles bring new ones all day. Those of the last picture
        // stay; the rest are only kept while they are few.
        if self.texts.len() + self.blocks.len() > LINES {
            self.texts.retain(|_, t| t.seen == self.pictures);
            self.blocks.retain(|_, t| t.seen == self.pictures);
        }
        self.pictures = self.pictures.wrapping_add(1);
        (self.like, self.writing, self.hard) = (alike, true, false);
        self.alpha = 1.0;
        self.parts.clear();
        self.list.clear();
        self.open.clear();
        self.ground = None;
        self.local = SAME;
    }
    /// The last picture did not come out, so none is known to be right. The screen still waits for the one it has asked for: it does not ask
    /// again, and waiting for that would only end when the patience does.
    pub fn spoilt(&mut self) {
        (self.alike, self.known, self.held) = (0, false, true);
    }
    /// Is every picture that takes a turn the same by now?
    pub fn settled(&self) -> bool {
        self.alike >= TURNS
    }
    /// Begin a picture that stays as it is but for some parts.
    pub fn begin_parts(&mut self) {
        self.writing = false;
        self.alpha = 1.0;
        self.parts.clear();
        unsafe { self.dc.BeginDraw() };
        self.place(SAME);
    }
    /// Until `done`, paint nowhere but in this box, which lies inside the body and touches no edge of it.
    pub fn only(&mut self, r: Rect, body: Colour, pane: &Pane, glass: f32) {
        let k = self.scale;
        let px = RECT { left: (r.x * k).floor() as i32, top: (r.y * k).floor() as i32, right: (r.right() * k).ceil() as i32, bottom: (r.bottom() * k).ceil() as i32 };
        // Whole pixels, or the edge would be painted half over what is there.
        let at = D2D_RECT_F { left: px.left as f32 / k, top: px.top as f32 / k, right: px.right as f32 / k, bottom: px.bottom as f32 / k };
        unsafe {
            self.dc.PushAxisAlignedClip(&at, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        self.frame.inside(&self.dc, r, body, pane, glass);
        self.parts.push(px);
    }
    pub fn done(&self) {
        unsafe { self.dc.PopAxisAlignedClip() };
    }
    /// Hand the picture over. Says how long the drawing took to be sent, and the handing over itself.
    pub fn end(&mut self) -> Result<[f32; 2]> {
        if std::mem::take(&mut self.writing) {
            return self.render();
        }
        let t = std::time::Instant::now();
        unsafe {
            self.dc.EndDraw(None, None)?;
            let sent = t.elapsed();
            if self.parts.is_empty() {
                // The picture at hand is an older one, and without a part it would be shown whole.
                self.hold()?;
                return Ok([sent.as_secs_f32() * 1000.0, 0.0]);
            }
            let all: Vec<Area> = self.parts.iter().map(|p| Area { l: p.left, t: p.top, r: p.right, b: p.bottom }).collect();
            self.hand_over(&all)?;
            for a in &all {
                add(&mut self.loose, *a);
            }
            self.passed(all);
            Ok([sent.as_secs_f32() * 1000.0, (t.elapsed() - sent).as_secs_f32() * 1000.0])
        }
    }
    /// Show what is painted. `changed`: where it differs from what is shown; all over if nothing is said.
    fn hand_over(&self, changed: &[Area]) -> Result<()> {
        unsafe {
            if changed.is_empty() || changed == [self.screen_area()] {
                return self.swap.Present(1, DXGI_PRESENT(0)).ok();
            }
            // Windows has less to do as well when it knows where something has changed.
            let mut rects: Vec<RECT> = changed.iter().map(|a| RECT { left: a.l, top: a.t, right: a.r, bottom: a.b }).collect();
            let what = DXGI_PRESENT_PARAMETERS { DirtyRectsCount: rects.len() as u32, pDirtyRects: rects.as_mut_ptr(), ..Default::default() };
            self.swap.Present1(1, DXGI_PRESENT(0), &what).ok()
        }
    }
    /// One more picture has been handed over, which differed from the one before in these places.
    fn passed(&mut self, changed: Vec<Area>) {
        self.stale[1] = std::mem::replace(&mut self.stale[0], changed);
    }
    fn screen_area(&self) -> Area {
        Area { l: 0, t: 0, r: self.size.0, b: self.size.1 }
    }
    /// Paint this box again with the next picture, whatever is drawn there. A large shape that floats throws its shadow a little
    /// further than is looked after where the outline changes.
    pub fn again(&mut self, r: Rect) {
        let s = self.scale;
        add(&mut self.loose, Area::over(r.x * s, r.y * s, r.right() * s, r.bottom() * s, 0.0));
    }
    /// Where the list and the ground differ from those of the picture that is shown.
    fn changes(&self) -> Vec<Area> {
        let screen = self.screen_area();
        let mut all = vec![];
        let (Some(now), Some(was), true) = (&self.ground, &self.ground_was, self.known) else { return vec![screen] };
        if (now.body, now.pane, now.glass, now.own.map(|o| o.1)) != (was.body, was.pane, was.glass, was.own.map(|o| o.1)) {
            return vec![screen];
        }
        if now.opening != was.opening {
            reshaped(&was.opening, &now.opening, self.scale, |a| add(&mut all, a.both(&screen)));
        }
        if now.glint != was.glint {
            for (x, y) in now.glint.into_iter().chain(was.glint) {
                let (x, y) = (x * self.scale, y * self.scale);
                add(&mut all, Area::over(x, y, x, y, crate::glass::GLINT * self.scale + 2.0).both(&screen));
            }
        }
        differ(&self.was, &self.list, |a, b| a.iter().chain(b).for_each(|i| add(&mut all, i.at.both(&screen))));
        self.loose.iter().for_each(|a| add(&mut all, a.both(&screen)));
        all
    }
    /// Nothing to see, so nothing to hand over.
    fn hold(&mut self) -> Result<()> {
        // Nothing else would tell that the graphics card has gone.
        unsafe { self.d3d.GetDeviceRemovedReason()? };
        // The beat of the screen is waited for in place of the handing over; a moment before one that takes next to no time, but
        // without a compositor it takes none at all.
        let t = std::time::Instant::now();
        if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() || t.elapsed().as_micros() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.held = true;
        Ok(())
    }
    /// Paint what was written down, as far as the picture at hand lacks it, and hand it over.
    fn render(&mut self) -> Result<[f32; 2]> {
        let t = std::time::Instant::now();
        let changed = self.changes();
        if changed.is_empty() {
            self.hold()?;
            return Ok([0.0, 0.0]);
        }
        let mut areas = changed.clone();
        self.stale.iter().flatten().for_each(|a| add(&mut areas, *a));
        // Nearly all of it is as quick in one.
        if areas.iter().map(Area::size).sum::<i64>() > self.screen_area().size() * 3 / 4 {
            areas = vec![self.screen_area()];
        }
        // Not known again before all is out.
        self.known = false;
        let ground = self.ground.take().ok_or_else(Error::empty)?;
        unsafe {
            self.dc.BeginDraw();
            let painted =
                self.frame.ready(&self.dc, &ground.opening, ground.own, ground.glass, ground.pane.is_liquid()).map(|_| areas.iter().try_for_each(|a| self.paint_in(&ground, *a)));
            let ended = self.dc.EndDraw(None, None);
            painted??;
            ended?;
        }
        let sent = t.elapsed();
        #[cfg(feature = "tour")]
        self.compare(&ground)?;
        self.hand_over(&changed)?;
        self.passed(changed);
        self.loose.clear();
        std::mem::swap(&mut self.was, &mut self.list);
        (self.ground_was, self.known) = (Some(ground), true);
        self.alike = if self.like { self.alike + 1 } else { 1 };
        Ok([sent.as_secs_f32() * 1000.0, (t.elapsed() - sent).as_secs_f32() * 1000.0])
    }
    /// Everything that reaches into this box of pixels.
    unsafe fn paint_in(&self, ground: &Ground, a: Area) -> Result<()> {
        unsafe {
            let k = self.scale;
            let px = D2D_RECT_F { left: a.l as f32, top: a.t as f32, right: a.r as f32, bottom: a.b as f32 };
            self.dc.SetTransform(&SAME);
            self.dc.PushAxisAlignedClip(&px, D2D1_ANTIALIAS_MODE_ALIASED);
            self.dc.Clear(None);
            self.dc.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 });
            let at = Rect { x: px.left / k, y: px.top / k, w: (px.right - px.left) / k, h: (px.bottom - px.top) / k };
            let drawn = self.frame.draw(&self.dc, at, ground.body, &ground.pane, ground.glass, ground.glint);
            self.replay(a);
            self.dc.SetTransform(&SAME);
            self.dc.PopAxisAlignedClip();
            drawn
        }
    }
    fn replay(&self, a: Area) {
        let (mut skipping, mut placed, mut hard) = (0, None, false);
        for i in &self.list {
            match i.op {
                Op::Clip { .. } if skipping > 0 || !i.at.meets(&a) => skipping += 1,
                Op::Unclip { .. } if skipping > 0 => skipping -= 1,
                Op::Unclip { how } => unsafe {
                    match how {
                        CUT => self.dc.PopAxisAlignedClip(),
                        LAYER => self.dc.PopLayer(),
                        _ => {}
                    }
                },
                Op::Clip { .. }
                | Op::Fill { .. }
                | Op::Ring { .. }
                | Op::Line { .. }
                | Op::Mark { .. }
                | Op::Shape { .. }
                | Op::Image { .. }
                | Op::Cover { .. }
                | Op::Text { .. } => {
                    if skipping > 0 || !i.at.meets(&a) {
                        continue;
                    }
                    if placed != Some(i.m) {
                        placed = Some(i.m);
                        self.transform(i.m);
                    }
                    if hard != i.crisp {
                        hard = i.crisp;
                        self.edges(hard);
                    }
                    self.paint(&i.op, i.m.0);
                }
            }
        }
        if hard {
            self.edges(false);
        }
    }
    #[cfg(feature = "tour")]
    fn compare(&mut self, ground: &Ground) -> Result<()> {
        if !self.exact.on {
            return Ok(());
        }
        let painted = self.copy()?;
        let whole = self.spare()?;
        unsafe {
            self.dc.SetTarget(&whole);
            self.dc.BeginDraw();
            let done = self.paint_in(ground, self.screen_area());
            let ended = self.dc.EndDraw(None, None);
            self.dc.SetTarget(&self.target);
            done?;
            ended?;
            let right = self.read(&whole)?;
            let (mut far, mut gross, mut worst) = (0, 0, 0);
            for (a, b) in painted.bgra.chunks_exact(4).zip(right.bgra.chunks_exact(4)) {
                let off = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
                far += (off > 3) as u32;
                gross += (off > 16) as u32;
                worst = worst.max(off);
            }
            self.exact.compared += 1;
            self.exact.differed += (worst > 0) as u32;
            self.exact.far = self.exact.far.max(far);
            self.exact.gross = self.exact.gross.max(gross);
            self.exact.worst = self.exact.worst.max(worst);
        }
        Ok(())
    }
    /// A second picture of the screen, to paint into for the checks.
    #[cfg(feature = "tour")]
    fn spare(&mut self) -> Result<ID2D1Bitmap1> {
        if self.exact.whole.is_none() {
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            self.exact.whole = Some(unsafe { self.dc.CreateBitmap(self.target.GetPixelSize(), None, 0, &props)? });
        }
        self.exact.whole.clone().ok_or_else(Error::empty)
    }
    /// Draws every thing of the picture being written down, or else of the last one, by itself and within its clips, and counts
    /// what comes out beside the box that is kept for it: that would be left behind when the thing moves on.
    #[cfg(feature = "tour")]
    pub fn strays(&mut self) -> Result<u32> {
        let whole = self.spare()?;
        let (list, screen) = (std::mem::take(if self.writing { &mut self.list } else { &mut self.was }), self.screen_area());
        let (mut open, mut strays): (Vec<&Item>, u32) = (vec![], 0);
        for i in &list {
            match i.op {
                Op::Clip { .. } => open.push(i),
                Op::Unclip { .. } => {
                    open.pop();
                }
                _ if !i.at.empty() => unsafe {
                    self.dc.SetTarget(&whole);
                    self.dc.BeginDraw();
                    self.dc.Clear(None);
                    for c in open.iter().copied().chain([i]) {
                        self.transform(c.m);
                        self.edges(c.crisp);
                        self.paint(&c.op, c.m.0);
                    }
                    for c in open.iter().rev() {
                        match c.op {
                            Op::Clip { how: CUT, .. } => self.dc.PopAxisAlignedClip(),
                            Op::Clip { how: LAYER, .. } => self.dc.PopLayer(),
                            _ => {}
                        }
                    }
                    self.edges(false);
                    self.dc.SetTransform(&SAME);
                    let ended = self.dc.EndDraw(None, None);
                    self.dc.SetTarget(&self.target);
                    ended?;
                    // Only the surroundings are fetched back: the whole screen for every thing would take for ever.
                    let near = Area { l: i.at.l - 40, t: i.at.t - 40, r: i.at.r + 40, b: i.at.b + 40 }.both(&screen);
                    let size = D2D_SIZE_U { width: (near.r - near.l) as u32, height: (near.b - near.t) as u32 };
                    let props = D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: FORMAT,
                        dpiX: 96.0,
                        dpiY: 96.0,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                        ..Default::default()
                    };
                    let part = self.dc.CreateBitmap(size, None, 0, &props)?;
                    part.CopyFromBitmap(None, &whole, Some(&D2D_RECT_U { left: near.l as u32, top: near.t as u32, right: near.r as u32, bottom: near.b as u32 }))?;
                    let m = part.Map(D2D1_MAP_OPTIONS_READ)?;
                    for y in 0..size.height as i32 {
                        let row = std::slice::from_raw_parts(m.bits.add(y as usize * m.pitch as usize), size.width as usize * 4);
                        for (x, p) in row.chunks_exact(4).enumerate() {
                            let (x, y) = (near.l + x as i32, near.t + y);
                            strays += (p[3] > 3 && !(x >= i.at.l && x < i.at.r && y >= i.at.t && y < i.at.b)) as u32;
                        }
                    }
                    part.Unmap()?;
                },
                _ => {}
            }
        }
        *(if self.writing { &mut self.list } else { &mut self.was }) = list;
        Ok(strays)
    }
    /// Nothing will move for a while: give back what is only kept to be quick again. It is some megabytes, and the first picture
    /// afterwards takes a millisecond or two longer at most.
    /// `all`: also what the program as a whole has in memory.
    pub fn rest(&mut self, all: bool) {
        // Every line of text that was ever shown is kept laid out, and each takes some kilobytes. Laying out the few of a picture
        // again is quickly done.
        self.texts.clear();
        self.texts.shrink_to_fit();
        self.blocks.clear();
        unsafe {
            if let Ok(d) = self.dc.GetDevice() {
                d.ClearResources(0);
            }
            if let Ok(d) = self.d3d.cast::<IDXGIDevice3>() {
                d.Trim();
            }
            // Most of what is in memory was only needed to start, or by a panel. Others can have the room; what is needed again comes
            // back by itself, and quickly.
            if all {
                let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            }
        }
    }
    /// What was drawn last, for looking at it.
    #[cfg(feature = "tour")]
    pub fn copy(&self) -> Result<Picture> {
        self.read(&self.target)
    }
    /// What is on the screen. The buffer drawn into is an older one by now, and the older the more pictures were not handed over.
    #[cfg(feature = "tour")]
    pub fn shown(&self) -> Result<Picture> {
        unsafe {
            let front: ID3D11Texture2D = self.swap.GetBuffer(TURNS - 1)?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            front.GetDesc(&mut d);
            (d.Usage, d.BindFlags, d.MiscFlags, d.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, 0, D3D11_CPU_ACCESS_READ.0 as u32);
            let mut copy = None;
            self.d3d.CreateTexture2D(&d, None, Some(&mut copy))?;
            let (copy, dc) = (copy.ok_or_else(Error::empty)?, self.d3d.GetImmediateContext()?);
            dc.CopyResource(&copy, &front);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            dc.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let bgra =
                (0..d.Height as usize).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), d.Width as usize * 4)).copied().collect();
            dc.Unmap(&copy, 0);
            Ok(Picture { w: d.Width, h: d.Height, bgra })
        }
    }
    #[cfg(feature = "tour")]
    fn read(&self, from: &ID2D1Bitmap1) -> Result<Picture> {
        unsafe {
            let size = from.GetPixelSize();
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: FORMAT,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let b = self.dc.CreateBitmap(size, None, 0, &props)?;
            b.CopyFromBitmap(None, from, None)?;
            let m = b.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut bgra = Vec::with_capacity((size.width * size.height * 4) as usize);
            for y in 0..size.height as usize {
                bgra.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), size.width as usize * 4));
            }
            b.Unmap()?;
            Ok(Picture { w: size.width, h: size.height, bgra })
        }
    }
    pub fn lost(&self) -> bool {
        unsafe { self.d3d.GetDeviceRemovedReason().is_err() }
    }

    fn place(&mut self, m: Matrix3x2) {
        self.local = m;
        if !self.writing {
            self.transform((m.M11, m.M31, m.M32));
        }
    }
    fn transform(&self, (by, x, y): (f32, f32, f32)) {
        let s = self.scale;
        unsafe { self.dc.SetTransform(&Matrix3x2 { M11: by * s, M12: 0.0, M21: 0.0, M22: by * s, M31: x * s, M32: y * s }) };
    }
    /// Until `straight`, everything is moved by `d` and sized by `k` around `c`.
    pub fn shifted(&mut self, c: (f32, f32), k: f32, d: (f32, f32)) {
        self.place(Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: c.0 - c.0 * k + d.0, M32: c.1 - c.1 * k + d.1 });
    }
    pub fn straight(&mut self) {
        self.place(SAME);
    }
    /// On top of how things are moved now: sized by `k` around `q`. Gives back how it was, for `back_to`.
    pub fn zoom(&mut self, q: (f32, f32), k: f32) -> Matrix3x2 {
        let m = self.local;
        self.place(Matrix3x2 { M11: m.M11 * k, M12: 0.0, M21: 0.0, M22: m.M22 * k, M31: m.M31 + m.M11 * q.0 * (1.0 - k), M32: m.M32 + m.M22 * q.1 * (1.0 - k) });
        m
    }
    /// On top of how things are moved now: this far to the side. Gives back how it was, for `back_to`.
    pub fn moved(&mut self, x: f32) -> Matrix3x2 {
        let m = self.local;
        self.place(Matrix3x2 { M31: m.M31 + x * m.M11, ..m });
        m
    }
    pub fn back_to(&mut self, m: Matrix3x2) {
        self.place(m);
    }
    /// Where a box that is drawn now comes to stand.
    pub fn screen(&self, r: Rect) -> Rect {
        let m = &self.local;
        Rect { x: r.x * m.M11 + m.M31, y: r.y * m.M22 + m.M32, w: r.w * m.M11, h: r.h * m.M22 }
    }
    /// The edges of a box drawn now, in pixels.
    fn pixels(&self, r: Rect) -> [f32; 4] {
        let (r, k) = (self.screen(r), self.scale);
        [r.x * k, r.y * k, r.right() * k, r.bottom() * k]
    }
    fn item(&self, op: Op, under: u64, at: Area) -> Item {
        Item { op, m: (self.local.M11, self.local.M31, self.local.M32), crisp: self.hard, under, at }
    }
    /// The pixels of `edge` that nothing clips away.
    fn seen(&self, edge: [f32; 4]) -> Area {
        let at = Area::over(edge[0], edge[1], edge[2], edge[3], 1.0);
        self.open.iter().fold(at, |a, o| a.both(&Area::over(o.edge[0], o.edge[1], o.edge[2], o.edge[3], 1.0)))
    }
    /// Draw something that stays within `within`: now, or when the picture is handed over.
    #[cfg_attr(feature = "tour", track_caller)]
    fn emit(&mut self, op: Op, within: Rect) {
        #[cfg(feature = "tour")]
        sane("a box", &[(within.x, within.y), (within.w, within.h)]);
        if !self.writing {
            return self.paint(&op, self.local.M11);
        }
        let e = self.pixels(within);
        for o in &mut self.open {
            let [l, t, r, b] = o.edge;
            if e[0] < l - 0.01 || e[1] < t - 0.01 || e[2] > r + 0.01 || e[3] > b + 0.01 {
                o.how = o.how.max(CUT);
            }
            if (e[0] < l + o.q || e[2] > r - o.q) && (e[1] < t + o.q || e[3] > b - o.q) && o.q > 0.5 {
                o.how = LAYER;
            }
        }
        let item = self.item(op, self.open.last().map_or(0, |o| o.under), self.seen(e));
        self.list.push(item);
    }
    fn ink(&self, c: Colour) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }) };
        &self.brush
    }
    fn faded(&self, c: Colour) -> Colour {
        Colour { a: c.a * self.alpha, ..c }
    }
    /// `by`: how large it is drawn.
    fn paint(&self, op: &Op, by: f32) {
        unsafe {
            match op {
                Op::Fill { r, q, c } => self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: quad(*r), radiusX: *q, radiusY: *q }, self.ink(*c)),
                Op::Ring { r, q, width, c } => self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: quad(*r), radiusX: *q, radiusY: *q }, self.ink(*c), *width, None),
                Op::Line { p, width, c } => {
                    let draw = || -> Result<()> {
                        let g = self.factory.CreatePathGeometry()?;
                        let s = g.Open()?;
                        s.BeginFigure(pt(p[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                        s.AddLines(&p[1..].iter().map(|q| pt(*q)).collect::<Vec<_>>());
                        s.EndFigure(D2D1_FIGURE_END_OPEN);
                        s.Close()?;
                        self.dc.DrawGeometry(&g, self.ink(*c), *width, &self.round);
                        Ok(())
                    };
                    let _ = draw();
                }
                Op::Mark { r, c } => {
                    if let Ok(g) = self.trace(&crate::liquid::mark(*r)) {
                        self.dc.FillGeometry(&g, self.ink(*c), None);
                    }
                }
                Op::Shape { bends, c, along } => {
                    if let Ok(g) = self.trace(bends) {
                        match along {
                            Some(w) => self.dc.DrawGeometry(&g, self.ink(*c), *w, None),
                            None => self.dc.FillGeometry(&g, self.ink(*c), None),
                        }
                    }
                }
                Op::Image { b, r, a } => {
                    // Up to a third of its size, a few samples are as good to look at as the best there is, for a fraction of the work.
                    let down = b.GetPixelSize().width as f32 / (r.w * by * self.scale).max(1.0);
                    let how = smoothly(down);
                    self.dc.DrawBitmap(b, Some(&quad(*r)), *a, how, None, None);
                }
                Op::Cover { b, r, q, a } => {
                    let draw = || -> Result<()> {
                        let s = b.GetSize();
                        let k = (r.w / s.width).max(r.h / s.height);
                        let m = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: r.x + (r.w - s.width * k) / 2.0, M32: r.y + (r.h - s.height * k) / 2.0 };
                        let how = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                            extendModeX: D2D1_EXTEND_MODE_CLAMP,
                            extendModeY: D2D1_EXTEND_MODE_CLAMP,
                            interpolationMode: if 1.0 / (k * self.scale * by) > FINEST {
                                D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR
                            } else {
                                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
                            },
                        };
                        let brush = self.dc.CreateBitmapBrush(b, Some(&how), Some(&D2D1_BRUSH_PROPERTIES { opacity: *a, transform: m }))?;
                        self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: quad(*r), radiusX: *q, radiusY: *q }, &brush);
                        Ok(())
                    };
                    let _ = draw();
                }
                Op::Text { layout, x, y, c } => self.dc.DrawTextLayout(pt((*x, *y)), layout, self.ink(*c), D2D1_DRAW_TEXT_OPTIONS_NONE),
                Op::Clip { r, how: CUT, .. } => self.dc.PushAxisAlignedClip(&quad(*r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE),
                Op::Clip { r, q, top, soft, how: LAYER } => self.layer(*r, *q, *top, *soft),
                Op::Clip { .. } | Op::Unclip { .. } => {}
            }
        }
    }

    pub fn fill(&mut self, r: Rect, radius: f32, c: Colour) {
        let q = corner(r.w, r.h, radius, self.corners);
        self.emit(Op::Fill { r, q, c: self.faded(c) }, r);
    }
    pub fn ring(&mut self, r: Rect, radius: f32, width: f32, c: Colour) {
        let q = corner(r.w, r.h, radius, self.corners);
        self.emit(Op::Ring { r, q, width, c: self.faded(c) }, r.inset(-width / 2.0, -width / 2.0));
    }
    fn trace(&self, bends: &[Bend]) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            if bends.iter().any(|b| b.new) {
                // Figures that lie on each other are filled as one.
                s.SetFillMode(D2D1_FILL_MODE_WINDING);
            }
            for line in figures(bends) {
                let Some(first) = line.first() else { continue };
                s.BeginFigure(pt(first.from), D2D1_FIGURE_BEGIN_FILLED);
                for b in line {
                    s.AddLines(&[pt(b.from)]);
                    s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(b.c1), point2: pt(b.c2), point3: pt(b.to) });
                }
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            s.Close()?;
            Ok(g)
        }
    }
    /// The frame: everything but the opening, and its soft shadow on what is inside. On glass its edge catches the light. It lies
    /// under all else, and is said once in every picture.
    pub fn liquid(&mut self, opening: Vec<Bend>, own: Option<(usize, f32)>, body: Colour, pane: &Pane, glass: f32, mouse: Option<(f32, f32)>) {
        #[cfg(feature = "tour")]
        for b in &opening {
            sane("the outline", &[b.from, b.c1, b.c2, b.to]);
        }
        let glint = mouse.filter(|_| pane.is_liquid() && glass > 0.0);
        self.ground = Some(Ground { opening, own, body, pane: *pane, glass, glint });
    }
    /// Closed lines, filled as one, or only drawn along.
    pub fn shape(&mut self, bends: Vec<Bend>, c: Colour, along: Option<f32>) {
        let points = bends.iter().flat_map(|b| [b.from, b.c1, b.c2, b.to]);
        let (x0, y0, x1, y1) = points.fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)));
        #[cfg(feature = "tour")]
        bends.iter().for_each(|b| sane("a shape", &[b.from, b.c1, b.c2, b.to]));
        if x1 < x0 {
            return;
        }
        let half = along.unwrap_or(0.0) / 2.0;
        let within = Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }.inset(-half, -half);
        self.emit(Op::Shape { bends, c: self.faded(c), along }, within);
    }
    /// A line through points, with round ends.
    pub fn line(&mut self, p: &[(f32, f32)], width: f32, c: Colour) {
        if p.len() < 2 {
            return;
        }
        let (x0, y0, x1, y1) = p.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)));
        let within = Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }.inset(-width / 2.0, -width / 2.0);
        self.emit(Op::Line { p: p.to_vec(), width, c: self.faded(c) }, within);
    }
    /// The mark of the program, in a square: what two panels growing out of a frame leave open.
    pub fn mark(&mut self, r: Rect, c: Colour) {
        self.emit(Op::Mark { r, c: self.faded(c) }, r);
    }

    pub fn bitmap(&self, p: &Picture) -> Option<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        whole(p).then(|| unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.bgra.as_ptr() as _), p.w * 4, &props).ok() }).flatten()
    }
    /// The one of a kept picture that is on the card, put there now if it is not.
    pub fn kept<'a>(&self, k: &'a Kept) -> Option<&'a ID2D1Bitmap1> {
        // A failure is not remembered: the card may have room again for the next picture.
        if k.card.get().is_none() {
            let _ = k.card.set(self.bitmap(&k.picture)?);
        }
        k.card.get()
    }
    /// A kept picture dressed for one of the icon looks. It is made from the pixels when it is first wanted, and kept on the card.
    pub fn worn(&self, k: &Kept, d: Dress) -> Option<ID2D1Bitmap1> {
        if d.plain() {
            return self.kept(k).cloned();
        }
        if let Some(w) = k.worn.borrow().iter().find(|w| w.0 == d) {
            return Some(w.1.clone());
        }
        let mut made = k.made.borrow_mut();
        if made.as_ref().is_none_or(|m| m.0 != d) {
            let mut p = k.picture.clone();
            crate::base::tint::dress(&mut p.bgra, p.w as usize, p.h as usize, d);
            *made = Some((d, p));
        }
        let b = self.bitmap(&made.as_ref()?.1)?;
        let mut all = k.worn.borrow_mut();
        if all.len() >= WARDROBE {
            all.remove(0);
        }
        all.push((d, b.clone()));
        Some(b)
    }
    /// Draws it in its look; while the look changes, `t` of the way from `was` to `now`, the one fades into the other. Neither is
    /// ever faint at the same time as the other, or both together would let what is behind them through. Says whether there is one.
    pub fn dressed(&mut self, k: &Kept, r: Rect, (now, was, t): (Dress, Dress, f32)) -> bool {
        let a = self.alpha;
        if was != now && t < 1.0 {
            let t = crate::motion::smooth(t);
            if let Some(old) = self.worn(k, was) {
                self.alpha = a * (2.0 - 2.0 * t).min(1.0);
                self.image(&old, r);
            }
            self.alpha = a * (2.0 * t).min(1.0);
        }
        let new = self.worn(k, now);
        if let Some(b) = &new {
            self.image(b, r);
        }
        self.alpha = a;
        new.is_some()
    }
    pub fn image(&mut self, b: &ID2D1Bitmap1, r: Rect) {
        self.emit(Op::Image { b: b.clone(), r, a: self.alpha }, r);
    }
    /// A picture that fills the box and is cut to its round corners.
    pub fn cover(&mut self, b: &ID2D1Bitmap1, r: Rect, radius: f32) {
        let q = corner(r.w, r.h, radius, self.corners);
        self.emit(Op::Cover { b: b.clone(), r, q, a: self.alpha }, r);
    }

    /// Boxes that lie side by side have to meet without a seam, which two soft edges would leave. `false` puts the soft ones back.
    pub fn crisp(&mut self, on: bool) {
        self.hard = on;
        if !self.writing {
            self.edges(on);
        }
    }
    fn edges(&self, hard: bool) {
        unsafe { self.dc.SetAntialiasMode(if hard { D2D1_ANTIALIAS_MODE_ALIASED } else { D2D1_ANTIALIAS_MODE_PER_PRIMITIVE }) };
    }
    /// Until `unclip`, nothing is drawn outside this box.
    pub fn clip(&mut self, r: Rect, radius: f32) {
        self.clip_soft(r, radius, 0.0);
    }
    /// The same, but at the lower end it fades out over `soft`.
    pub fn clip_soft(&mut self, r: Rect, radius: f32, soft: f32) {
        self.clip_faded(r, radius, 0.0, soft);
    }
    /// What goes out of this box fades: over `top` at its upper end and over `soft` at its lower one.
    pub fn clip_faded(&mut self, r: Rect, radius: f32, top: f32, soft: f32) {
        let q = corner(r.w, r.h, radius, self.corners);
        if !self.writing {
            return self.layer(r, q, top, soft);
        }
        let edge = self.pixels(r);
        let (at, outer) = (self.seen(edge), self.open.last().map_or(0, |o| o.under));
        let under = [r.x, r.y, r.w, r.h, q, top, soft, self.local.M11, self.local.M31, self.local.M32]
            .iter()
            .fold(outer ^ 0xcbf2_9ce4_8422_2325, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x0100_0000_01b3));
        let item = self.item(Op::Clip { r, q, top, soft, how: FREE }, outer, at);
        let round = q * self.local.M11 * self.scale;
        self.open.push(Open { item: self.list.len(), edge, q: round, how: if soft > 0.5 || top > 0.5 { LAYER } else { FREE }, under });
        self.list.push(item);
    }
    pub fn unclip(&mut self) {
        if !self.writing {
            return unsafe { self.dc.PopLayer() };
        }
        let Some(o) = self.open.pop() else { return };
        let at = self.list[o.item].at;
        if let Op::Clip { how, .. } = &mut self.list[o.item].op {
            *how = o.how;
        }
        let item = self.item(Op::Unclip { how: o.how }, self.open.last().map_or(0, |o| o.under), at);
        self.list.push(item);
    }
    fn layer(&self, r: Rect, radius: f32, top: f32, soft: f32) {
        let fade = (top > 0.5 || soft > 0.5).then(|| self.fade(r, top, soft).ok()).flatten();
        unsafe {
            let mask = self
                .factory
                .cast::<ID2D1Factory>()
                .and_then(|f| f.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: quad(r), radiusX: radius, radiusY: radius }))
                .ok()
                .and_then(|g| g.cast::<ID2D1Geometry>().ok());
            let mut p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: quad(r),
                geometricMask: ManuallyDrop::new(mask),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: SAME,
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(fade.and_then(|b| b.cast().ok())),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&p, None);
            ManuallyDrop::drop(&mut p.geometricMask);
            ManuallyDrop::drop(&mut p.opacityBrush);
        }
    }
    /// There in the middle of the box; fading to nothing over `top` at its upper end and over `bottom` at its lower one.
    fn fade(&self, r: Rect, top: f32, bottom: f32) -> Result<ID2D1LinearGradientBrush> {
        let stop = |position: f32, a: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a } };
        let high = r.h.max(1.0);
        let first = (top / high).clamp(0.0, 1.0);
        let last = (1.0 - bottom / high).clamp(first, 1.0);
        let all = [stop(0.0, if top > 0.5 { 0.0 } else { 1.0 }), stop(first, 1.0), stop(last, 1.0), stop(1.0, if bottom > 0.5 { 0.0 } else { 1.0 })];
        unsafe {
            let stops = self.dc.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&all, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt((0.0, r.y)), endPoint: pt((0.0, r.bottom())) }, None, &stops)
        }
    }
    fn cut(&self, size: f32) -> &Cut {
        self.cuts.iter().find(|c| size <= c.most).unwrap_or(&self.cuts[self.cuts.len() - 1])
    }
    fn format(&mut self, icon: bool, size: f32, weight: u32) -> Option<IDWriteTextFormat> {
        let key = (icon, (size * 4.0) as u32, weight);
        if let Some(f) = self.formats.get(&key) {
            return Some(f.clone());
        }
        let f = unsafe {
            let f = self
                .write
                .CreateTextFormat(
                    if icon { &self.icons } else { &self.cut(size).name },
                    None,
                    DWRITE_FONT_WEIGHT(weight as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )
                .ok()?;
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            if let Ok(dots) = self.write.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots);
            }
            f
        };
        self.formats.insert(key, f.clone());
        Some(f)
    }
    fn lay(&mut self, s: &str, size: f32, weight: u32, room: f32, icon: bool) -> Option<&Text> {
        let key = (s.to_string(), (size * 4.0) as u32, weight + if icon { 10_000 } else { 0 }, (room * 2.0) as u32);
        if !self.texts.contains_key(&key) {
            let f = self.format(icon, size, weight)?;
            // It is one line, whatever somebody has put into a title: a second one would lie on what is below.
            let one = |c: char| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c };
            let wide: Vec<u16> = s.chars().map(one).collect::<String>().encode_utf16().collect();
            let layout = unsafe { self.write.CreateTextLayout(&wide, &f, room.max(1.0), 400.0).ok()? };
            let mut m = DWRITE_TEXT_METRICS::default();
            let mut line = [DWRITE_LINE_METRICS::default()];
            unsafe {
                // "11:10 PM" is a number too, or the clock would be wider while it turns than when it stands.
                let time = s.len() <= 8 && s.contains(':') && s.starts_with(|c: char| c.is_ascii_digit());
                if let (Some(t), false) = (&self.even, icon || s.contains(char::is_alphabetic) && !time) {
                    let _ = layout.SetTypography(t, DWRITE_TEXT_RANGE { startPosition: 0, length: s.len() as u32 });
                }
                layout.GetMetrics(&mut m).ok()?;
                let mut n = 0;
                let _ = layout.GetLineMetrics(Some(&mut line), &mut n);
            }
            let middle = if icon { m.height / 2.0 } else { line[0].baseline - self.cut(size).capital * size / 2.0 };
            let ink = ink(&layout, room.max(1.0), 400.0);
            self.texts.insert(key.clone(), Text { layout, w: m.widthIncludingTrailingWhitespace, h: m.height, middle, ink, seen: 0 });
        }
        let t = self.texts.get_mut(&key)?;
        t.seen = self.pictures;
        Some(t)
    }
    pub fn width(&mut self, s: &str, size: f32, weight: u32) -> f32 {
        self.lay(s, size, weight, 20_000.0, false).map_or(0.0, |t| t.w)
    }
    /// One line of text. The middle of its capital letters is the middle of the box, whatever the size, so that a
    /// large and a small text side by side both look centred. What does not fit ends in dots.
    pub fn text(&mut self, s: &str, r: Rect, size: f32, weight: u32, c: Colour, align: Align) {
        if s.is_empty() || self.alpha < 0.004 {
            return;
        }
        let Some(t) = self.lay(s, size, weight, r.w, false) else { return };
        let (layout, w, middle, ink) = (t.layout.clone(), t.w.min(r.w), t.middle, t.ink);
        let x = match align {
            Align::Left => r.x,
            Align::Centre => r.x + (r.w - w) / 2.0,
            Align::Right => r.x + r.w - w,
        };
        self.put(layout, ink, x, r.y + r.h / 2.0 - middle, c);
    }
    /// Several lines, from the top of the box down. What does not fit ends in dots.
    pub fn lines(&mut self, s: &str, r: Rect, size: f32, weight: u32, c: Colour) {
        if s.is_empty() || self.alpha < 0.004 {
            return;
        }
        let key = (s.to_string(), (size * 4.0) as u32, weight, (r.w * 2.0) as u32, (r.h * 2.0) as u32);
        if !self.blocks.contains_key(&key) {
            let Some(f) = self.format(false, size, weight) else { return };
            let made = unsafe { self.write.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), &f, r.w.max(1.0), r.h) };
            let Ok(layout) = made else { return };
            let _ = unsafe { layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP) };
            let ink = ink(&layout, r.w.max(1.0), r.h);
            self.blocks.insert(key.clone(), Text { layout, w: r.w, h: r.h, middle: 0.0, ink, seen: 0 });
        }
        let Some(t) = self.blocks.get_mut(&key) else { return };
        t.seen = self.pictures;
        let (layout, ink) = (t.layout.clone(), t.ink);
        self.put(layout, ink, r.x, r.y, c);
    }
    pub fn icon(&mut self, i: char, c: (f32, f32), size: f32, col: Colour) {
        let mut b = [0u8; 4];
        let Some(t) = self.lay(i.encode_utf8(&mut b), size, 400, 200.0, true) else { return };
        let (layout, w, h, ink) = (t.layout.clone(), t.w, t.h, t.ink);
        self.put(layout, ink, c.0 - w / 2.0, c.1 - h / 2.0, col);
    }
    fn put(&mut self, layout: IDWriteTextLayout, ink: [f32; 4], x: f32, y: f32, c: Colour) {
        // On whole pixels while nothing is scaled, so that small text is crisp.
        let s = self.scale;
        let (x, y) = if self.local.M11 == 1.0 { ((x * s).round() / s, (y * s).round() / s) } else { (x, y) };
        // A pixel of air around the ink: while it is drawn smaller, letters are snapped to pixels and reach that much further.
        let air = -1.0 / (s * self.local.M11.max(0.1));
        let within = Rect { x: x + ink[0], y: y + ink[1], w: ink[2] - ink[0], h: ink[3] - ink[1] }.inset(air, air);
        self.emit(Op::Text { layout, x, y, c: self.faded(c) }, within);
    }
}
/// Where the ink of a layout this wide and high is, from where it is put.
fn ink(layout: &IDWriteTextLayout, w: f32, h: f32) -> [f32; 4] {
    // How far it hangs over each side of the room it was given. Ellipses and overhanging letters are in it.
    unsafe { layout.GetOverhangMetrics() }.map_or([-20.0, -20.0, w + 20.0, h + 20.0], |o| [-o.left, -o.top, w + o.right, h + o.bottom])
}
impl Drop for Gfx {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.ready);
        }
    }
}

/// No picture needs a place far off the screen, or one that is no number: the driver of a graphics card may fall over it.
#[cfg(feature = "tour")]
#[track_caller]
fn sane(what: &str, p: &[(f32, f32)]) {
    if let Some(bad) = p.iter().find(|p| !p.0.is_finite() || !p.1.is_finite() || p.0.abs() > 20_000.0 || p.1.abs() > 20_000.0) {
        println!("INSANE {what} at {bad:?}, from {}", std::panic::Location::caller());
        std::process::exit(3);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn only_a_card_that_went_away_is_said_to_be_gone() {
        for code in [D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET] {
            assert!(gone(&Error::from_hresult(code)), "{code:?}");
        }
        for code in [windows::Win32::Foundation::E_FAIL, windows::Win32::Foundation::E_OUTOFMEMORY, windows::Win32::Foundation::S_OK] {
            assert!(!gone(&Error::from_hresult(code)), "{code:?}");
        }
    }
    #[test]
    fn a_picture_without_width_or_height_never_reaches_the_card() {
        let p = |w, h, bytes| Picture { w, h, bgra: vec![0; bytes] };
        assert!(whole(&p(2, 3, 24)));
        for bad in [p(0, 3, 24), p(168, 0, 0), p(0, 0, 0), p(2, 3, 23), p(65_536, 16_384, 64), p(u32::MAX, 1, 64)] {
            assert!(!whole(&bad), "{} {}", bad.w, bad.h);
        }
    }
    #[test]
    fn corners_follow_the_choice_and_circles_stay_round() {
        assert_eq!(corner(200.0, 60.0, 20.0, 1.0), 20.0);
        assert_eq!(corner(200.0, 60.0, 20.0, 0.5), 10.0);
        assert_eq!(corner(200.0, 60.0, 30.0, 1.45), 30.0, "never more than half");
        assert_eq!(corner(200.0, 60.0, 20.0, 1.45), 29.0);
        assert_eq!(corner(36.0, 36.0, 18.0, 0.55), 18.0, "a circle");
        assert_eq!(corner(16.0, 4.0, 2.0, 0.55), 2.0, "a mark");
        assert_eq!(corner(100.0, 40.0, 4.0, 0.55), 3.0, "never sharp");
        assert_eq!(corner(100.0, 40.0, 0.0, 1.45), 0.0, "what has no corners stays so");
    }
    #[test]
    fn corners_never_jump_while_something_changes_its_form() {
        for round in [0.55, 0.65, 1.25, 1.45] {
            // A round button that is pressed gets the corners of a box, and a dot becomes a pill.
            let pressed = (0..=70).map(|k| corner(34.0, 34.0, 17.0 - k as f32 / 10.0, round));
            let stretched = (0..=300).map(|k| corner(28.0 + k as f32 / 10.0, 28.0, 14.0, round));
            for all in [pressed.collect::<Vec<_>>(), stretched.collect()] {
                assert!(all.windows(2).all(|p| (p[0] - p[1]).abs() < 0.4 && p[1] <= p[0] + 0.001), "{round}: {all:?}");
            }
        }
    }
}
