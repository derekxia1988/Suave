//! What stands between the picture and the screen. The picture is either shown as it is, or lies on glass:
//! what is behind the window, blurred by Windows and toned here so that text stays readable on it. The glass
//! takes its shape from the picture itself, so it can never lag behind.
use crate::base::colour::Colour;
use crate::base::damage::{differ, Area};
use crate::base::rect::Rect;
use crate::liquid::{figures, Bend};
use crate::prefs::Prefs;
use std::cell::{Cell, OnceCell, RefCell};
use std::f32::consts::TAU;
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::System::DispatcherQueueController;
use windows::System::Power::{EnergySaverStatus, PowerManager};
use windows::Win32::Foundation::{E_BOUNDS, E_INVALIDARG, E_NOTIMPL, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Matrix3x2, Vector2};

mod music;
pub use music::Canvas;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Solid,
    Glass,
    Liquid(Contrast),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Contrast {
    Off,
    Light,
    Dark,
}

/// How the glass looks in one of the two modes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub look: Look,
    /// How much of the colour of the body lies on the glass.
    pub body: f32,
    /// What is behind keeps this much of its range and starts at this brightness. The bend favours what lies
    /// between black and white, which is where the colours are.
    pub range: f32,
    pub floor: f32,
    pub bend: f32,
    /// The line along the edge where it faces the light, and the faint light that enters there.
    pub rim: f32,
    pub glow: f32,
    /// The shadow inside the opening, where it is deepest.
    pub shade: f32,
    /// How much white makes a field, and a button in it. Opaque ones would be lumps in the glass.
    pub raised: f32,
    pub higher: f32,
}
pub const DARK: Pane = Pane { look: Look::Glass, body: 0.56, range: 0.45, floor: 0.02, bend: 0.8, rim: 0.48, glow: 0.035, shade: 0.20, raised: 0.05, higher: 0.10 };
pub const LIGHT: Pane = Pane { look: Look::Glass, body: 0.56, range: 0.40, floor: 0.60, bend: 1.3, rim: 0.85, glow: 0.07, shade: 0.15, raised: 0.42, higher: 0.62 };

/// The clearest there is: nearly all of what is behind comes through, and it is the light along the edge that says where the glass is.
/// White words can still be read on it in front of a white wallpaper, and black ones in front of a black.
pub const DARK_CLEAR: Pane = Pane { look: Look::Glass, body: CLEAREST, range: 0.73, floor: 0.02, bend: 0.90, rim: 0.90, glow: 0.10, shade: 0.20, raised: 0.09, higher: 0.17 };
pub const LIGHT_CLEAR: Pane = Pane { look: Look::Glass, body: CLEAREST, range: 0.70, floor: 0.28, bend: 1.0, rim: 1.0, glow: 0.12, shade: 0.15, raised: 0.36, higher: 0.55 };
/// From here on the glass is not only thinner but clearer, up to these two.
pub const CLEAR_FROM: f32 = 0.8;

impl Pane {
    pub fn is_liquid(&self) -> bool {
        matches!(self.look, Look::Liquid(_))
    }
    fn fill(&self, body: Colour, glass: f32) -> D2D1_COLOR_F {
        let a = 1.0 + (self.body - 1.0) * glass;
        // One black alpha step marks untinted glass for the blur without adding white.
        if self.is_liquid() && a < 1.0 / 255.0 {
            return D2D1_COLOR_F { a: 1.0 / 255.0, ..Default::default() };
        }
        D2D1_COLOR_F { r: body.r, g: body.g, b: body.b, a }
    }
    pub fn liquid(dark: f32, prefs: &Prefs) -> Pane {
        let clear = prefs.clear;
        let mix = |light: f32, night: f32| light + (night - light) * dark;
        let contrast = if !prefs.auto_contrast {
            Contrast::Off
        } else if dark < 0.5 {
            Contrast::Light
        } else {
            Contrast::Dark
        };
        let body = 1.0 - clear + clear * mix(prefs.light_tint, prefs.dark_tint);
        let (bare, _) = mask(body, true);
        Pane {
            look: Look::Liquid(contrast),
            body,
            range: 1.0,
            floor: 0.0,
            bend: 1.0,
            rim: mix(0.90, 0.72),
            glow: mix(0.18, 0.23),
            shade: (bare - 1.0 / 255.0).max(0.0) * 0.67,
            raised: mix(0.26 - 0.14 * clear, 0.07),
            higher: mix(0.42 - 0.18 * clear, 0.15),
        }
    }
    /// As clear as was chosen, 0 to 1.
    pub fn of(dark: f32, clear: f32) -> Pane {
        let p = Pane::at(dark);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let body = if clear > 0.5 { mix(p.body, CLEAREST, clear * 2.0 - 1.0) } else { mix(FROSTED, p.body, clear * 2.0) };
        let k = ((clear - CLEAR_FROM) / (1.0 - CLEAR_FROM)).clamp(0.0, 1.0);
        let m = |f: fn(&Pane) -> f32| mix(f(&p), mix(f(&LIGHT_CLEAR), f(&DARK_CLEAR), dark), k);
        Pane {
            look: Look::Glass,
            body,
            range: m(|p| p.range),
            floor: m(|p| p.floor),
            bend: m(|p| p.bend),
            rim: m(|p| p.rim),
            glow: m(|p| p.glow),
            shade: m(|p| p.shade),
            raised: m(|p| p.raised),
            higher: m(|p| p.higher),
        }
    }
    /// Between the two, for the change from one mode to the other.
    pub fn at(dark: f32) -> Pane {
        let m = |f: fn(&Pane) -> f32| f(&LIGHT) + (f(&DARK) - f(&LIGHT)) * dark;
        Pane {
            look: Look::Glass,
            body: m(|p| p.body),
            range: m(|p| p.range),
            floor: m(|p| p.floor),
            bend: m(|p| p.bend),
            rim: m(|p| p.rim),
            glow: m(|p| p.glow),
            shade: m(|p| p.shade),
            raised: m(|p| p.raised),
            higher: m(|p| p.higher),
        }
    }
}

/// Strongly saturated colours can wash out white lettering even at low luminance.
fn saturation(look: Look) -> f32 {
    if look == Look::Liquid(Contrast::Dark) {
        1.12
    } else {
        1.6
    }
}
const TINT: f32 = 0.35;
/// Keep the mask above the shadow and below the body's 8-bit alpha, even at zero tint.
fn mask(body: f32, liquid: bool) -> (f32, f32) {
    if liquid {
        let full = ((body * 255.0).round() * 0.85 / 255.0).clamp(1.0 / 255.0, 0.15);
        (full * (2.0 / 3.0), full)
    } else {
        (0.26, 0.44)
    }
}
/// A white or black overlay whose opacity depends on the brightness behind the glass.
fn overlay(look: Look) -> Option<(f32, f32, f32)> {
    match look {
        Look::Liquid(Contrast::Light) => Some((1.0, 0.49, -0.72)),
        Look::Liquid(Contrast::Dark) => Some((0.0, -0.08, 0.85)),
        _ => None,
    }
}
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// How much body there is on the clearest glass that can be chosen, and on the most frosted.
pub const CLEAREST: f32 = 0.46;
pub const FROSTED: f32 = 0.86;

/// Why there is no glass to be had. Windows then puts one flat colour in its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plain {
    /// Transparency effects are off in the settings of Windows.
    Unwanted,
    Saving,
    Remote,
}
/// Ask again after `WM_SETTINGCHANGE`, `WM_POWERBROADCAST` and `WM_WTSSESSION_CHANGE`.
pub fn plain() -> Option<Plain> {
    if !crate::os::wishes().transparency {
        Some(Plain::Unwanted)
    } else if PowerManager::EnergySaverStatus().is_ok_and(|s| s == EnergySaverStatus::On) {
        Some(Plain::Saving)
    } else {
        (unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0).then_some(Plain::Remote)
    }
}

thread_local! {
    /// The compositor needs one on its thread, and a thread can only have one.
    static QUEUE: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
}
/// Before a thread ends that has drawn: its queue is closed while there is still somebody to do so.
pub fn end() {
    let Some(q) = QUEUE.take() else { return };
    let begun = std::time::Instant::now();
    if let Ok(done) = q.ShutdownQueueAsync() {
        while done.Status().is_ok_and(|s| s.0 == 0) && begun.elapsed() < std::time::Duration::from_millis(300) {
            crate::win::pump();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}
fn queue() -> Result<()> {
    QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        if q.is_none() {
            let how = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
            *q = Some(unsafe { CreateDispatcherQueueController(how)? });
        }
        Ok(())
    })
}

/// One step of what the compositor does with a picture. It wants to hear about it in the words of Direct2D: which effect it is, what
/// its numbers are, in order, and what goes in.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Node {
    /// With a name, some of its numbers can be changed later.
    name: HSTRING,
    effect: GUID,
    numbers: Vec<IPropertyValue>,
    from: Vec<IGraphicsEffectSource>,
}
enum Number {
    F32(f32),
    U32(u32),
    Bool(bool),
    Floats(Vec<f32>),
}
fn named(name: &HSTRING, effect: GUID, numbers: Vec<Number>, from: Vec<IGraphicsEffectSource>) -> Result<IGraphicsEffect> {
    let boxed = |n: &Number| match n {
        Number::F32(v) => PropertyValue::CreateSingle(*v),
        Number::U32(v) => PropertyValue::CreateUInt32(*v),
        Number::Bool(v) => PropertyValue::CreateBoolean(*v),
        Number::Floats(v) => PropertyValue::CreateSingleArray(v),
    };
    let numbers = numbers.iter().map(|n| boxed(n)?.cast()).collect::<Result<_>>()?;
    Ok(Node { name: name.clone(), effect, numbers, from }.into())
}
fn node(effect: GUID, numbers: Vec<Number>, from: Vec<IGraphicsEffectSource>) -> Result<IGraphicsEffect> {
    named(&HSTRING::new(), effect, numbers, from)
}
/// The numbers of the gamma curve that are ever changed, where they stand in its list.
const CURVE: [(&str, u32); 11] = [
    ("RedAmplitude", 0),
    ("RedExponent", 1),
    ("RedOffset", 2),
    ("GreenAmplitude", 4),
    ("GreenExponent", 5),
    ("GreenOffset", 6),
    ("BlueAmplitude", 8),
    ("BlueExponent", 9),
    ("BlueOffset", 10),
    ("AlphaAmplitude", 12),
    ("AlphaOffset", 14),
];

impl IGraphicsEffectSource_Impl for Node_Impl {}
impl IGraphicsEffect_Impl for Node_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.clone())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Node_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.effect)
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.numbers.len() as u32)
    }
    fn GetProperty(&self, n: u32) -> Result<IPropertyValue> {
        self.numbers.get(n as usize).cloned().ok_or(E_BOUNDS.into())
    }
    fn GetNamedPropertyMapping(&self, name: &PCWSTR, n: *mut u32, how: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        let name = unsafe { name.to_string() }.unwrap_or_default();
        let (_, at) = CURVE.iter().find(|c| c.0 == name).ok_or(E_INVALIDARG)?;
        unsafe {
            *n = *at;
            *how = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.from.len() as u32)
    }
    fn GetSource(&self, n: u32) -> Result<IGraphicsEffectSource> {
        self.from.get(n as usize).cloned().ok_or(E_BOUNDS.into())
    }
}

fn colour(c: Colour) -> Color {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color { A: byte(c.a), R: byte(c.r), G: byte(c.g), B: byte(c.b) }
}

/// The arcs of the rings in the bar, drawn by Windows for the same reason as the bars: a new load is a word to it and
/// not a picture of ours, also while the arc is on its way.
pub struct Arcs {
    all: ShapeVisual,
    ink: CompositionColorBrush,
    /// Told last.
    inked: Cell<Option<Colour>>,
    each: [Curve; 3],
    /// What a way that glides is made of.
    straight: LinearEasingFunction,
}
struct Curve {
    ring: CompositionEllipseGeometry,
    stroke: CompositionSpriteShape,
    /// Told last: where, how large and how full.
    told: Cell<((f32, f32), f32, f32)>,
}
impl Arcs {
    fn new(c: &Compositor) -> Result<Arcs> {
        let all = c.CreateShapeVisual()?;
        all.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        all.SetIsVisible(false)?;
        let ink = c.CreateColorBrush()?;
        let one = || -> Result<Curve> {
            let ring = c.CreateEllipseGeometry()?;
            ring.SetTrimEnd(0.0)?;
            let stroke = c.CreateSpriteShapeWithGeometry(&ring)?;
            stroke.SetStrokeBrush(&ink)?;
            stroke.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            stroke.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            all.Shapes()?.Append(&stroke)?;
            Ok(Curve { ring, stroke, told: Cell::new(((0.0, 0.0), 0.0, 0.0)) })
        };
        let each = [one()?, one()?, one()?];
        Ok(Arcs { all, ink, inked: Cell::new(None), each, straight: c.CreateLinearEasingFunction()? })
    }
    pub fn show(&self, on: bool) -> Result<()> {
        self.all.SetIsVisible(on)
    }
    pub fn colour(&self, c: Colour) -> Result<()> {
        if self.inked.replace(Some(c)) == Some(c) {
            return Ok(());
        }
        self.ink.SetColor(colour(c))
    }
    /// One of them, in pixels: its middle, how far out and how thick, and how much of the way around it goes, from the top.
    /// `speed`: that of a spring of ours that it is to move like, or 0 to be there at once.
    pub fn set(&self, k: usize, at: (f32, f32), radius: f32, width: f32, full: f32, speed: f32) -> Result<()> {
        let a = &self.each[k];
        let full = full.clamp(0.0, 1.0);
        let new = (at, radius, full);
        let old = a.told.replace(new);
        if (old.0, old.1) != (new.0, new.1) {
            let at = Vector2 { X: at.0, Y: at.1 };
            a.ring.SetCenter(at)?;
            a.ring.SetRadius(Vector2 { X: radius, Y: radius })?;
            a.stroke.SetStrokeThickness(width)?;
        }
        // An arc that goes nowhere is not drawn at all, so there is no dot to hide.
        if old.2 == full {
            Ok(())
        } else if speed > 0.0 {
            a.ring.StartAnimation(h!("TrimEnd"), &self.way(old.2, full, speed)?)
        } else {
            a.ring.StopAnimation(h!("TrimEnd"))?;
            a.ring.SetTrimEnd(full)
        }
    }
    /// The way a spring of ours would go, as points along it. The springs of Windows take their own time.
    fn way(&self, from: f32, to: f32, speed: f32) -> Result<ScalarKeyFrameAnimation> {
        const STEPS: u32 = 16;
        // As far as this it goes visibly.
        let time = 7.5 / speed;
        let way = self.all.Compositor()?.CreateScalarKeyFrameAnimation()?;
        way.SetDuration(TimeSpan { Duration: (time * 1e7) as i64 })?;
        for k in 0..=STEPS {
            let at = k as f32 / STEPS as f32;
            let gone = at * time * speed;
            let left = if k == STEPS { 0.0 } else { (1.0 + gone) * (-gone).exp() };
            way.InsertKeyFrameWithEasingFunction(at, to + (from - to) * left, &self.straight)?;
        }
        Ok(way)
    }
}

pub struct Backing {
    /// What the music is shown on, once there has been music to show, and until then what is needed to make it. Neither if this
    /// Windows cannot; it is painted then like everything else.
    music: Option<Canvas>,
    unmade: Option<(HWND, IDXGISwapChain1)>,
    pub arcs: Option<Arcs>,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    sprite: SpriteVisual,
    picture: CompositionSurfaceBrush,
    /// Made ahead: Windows may take from 2 ms to more than a second for it. `None` if it cannot.
    glass: Option<CompositionEffectBrush>,
    liquid: [OnceCell<Option<CompositionEffectBrush>>; 3],
    look: Cell<Look>,
}

impl Backing {
    /// Show the swap chain in the window. The thread has to pump messages, because that is when changes are sent.
    pub fn new(window: HWND, swap: &IDXGISwapChain1) -> Result<Backing> {
        queue()?;
        unsafe {
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            let compositor = Compositor::new()?;
            // Below the other tree a window can have, which is left for the music.
            let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
            let surface = compositor.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(swap)?;
            let picture = compositor.CreateSurfaceBrushWithSurface(&surface)?;
            // One pixel of the picture is one pixel of the screen.
            picture.SetStretch(CompositionStretch::None)?;
            picture.SetHorizontalAlignmentRatio(0.0)?;
            picture.SetVerticalAlignmentRatio(0.0)?;
            picture.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
            let sprite = compositor.CreateSpriteVisual()?;
            sprite.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            sprite.SetBrush(&picture)?;
            let root = compositor.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            root.Children()?.InsertAtTop(&sprite)?;
            let arcs = Arcs::new(&compositor).and_then(|a| root.Children()?.InsertAtTop(&a.all).map(|_| a)).ok();
            let unmade = Some((window, swap.clone()));
            target.SetRoot(&root)?;
            let glass = make(&compositor, &picture, Look::Glass).ok();
            Ok(Backing { music: None, unmade, arcs, compositor, _target: target, sprite, picture, glass, liquid: Default::default(), look: Cell::new(Look::Solid) })
        }
    }

    /// Can Windows be left to show the music? Not known to be otherwise until it has been tried.
    pub fn beams(&self) -> bool {
        self.music.is_some() || self.unmade.is_some()
    }
    /// Has there been anything for it to show?
    pub fn lit(&self) -> bool {
        self.music.is_some()
    }
    /// What the music is shown on, made the first time it is asked for: a few milliseconds that the start has no use for.
    pub fn music(&mut self) -> Option<&mut Canvas> {
        if let Some((window, swap)) = self.unmade.take() {
            self.music = Canvas::new(window, &swap).ok();
        }
        self.music.as_mut()
    }
    pub fn look(&self) -> Look {
        self.look.get()
    }
    fn brush(&self, look: Look) -> Result<&CompositionEffectBrush> {
        let brush = match look {
            Look::Liquid(contrast) => self.liquid[contrast as usize].get_or_init(|| make(&self.compositor, &self.picture, look).ok()),
            _ => &self.glass,
        };
        brush.as_ref().ok_or_else(|| E_NOTIMPL.into())
    }
    /// Never flashes if the picture is opaque at that moment: put the glass under it first and thin the body
    /// after that; on the way back thicken the body, and take the glass away once such a picture is out.
    pub fn set(&self, look: Look) -> Result<()> {
        if look == self.look.get() {
            return Ok(());
        }
        match look {
            Look::Solid => self.sprite.SetBrush(&self.picture)?,
            _ => self.sprite.SetBrush(self.brush(look)?)?,
        }
        self.look.set(look);
        Ok(())
    }
    /// `dark`: 1 for dark, 0 for light, and anything between on the way from one to the other. The glass takes a
    /// little of the colour of the accent, or it would be plain grey in front of a white page.
    pub fn tone(&self, p: &Pane, dark: f32, accent: Colour) -> Result<()> {
        let set = self.brush(p.look)?.Properties()?;
        if p.is_liquid() {
            let (bare, full) = mask(p.body, true);
            let k = 1.0 / (full - bare);
            set.InsertScalar(h!("shape.AlphaAmplitude"), k)?;
            set.InsertScalar(h!("shape.AlphaOffset"), -bare * k)?;
            return self.set(p.look);
        }
        let (r, f) = tones(p, accent, dark);
        for (n, v) in PROPS.iter().zip([r, [p.bend; 3], f].concat()) {
            set.InsertScalar(&HSTRING::from(*n), v)?;
        }
        self.set(p.look)
    }
}

/// The range and the floor of the three colours, with a little of the accent in them.
pub(crate) fn tones(p: &Pane, accent: Colour, dark: f32) -> ([f32; 3], [f32; 3]) {
    if p.is_liquid() {
        return ([1.0; 3], [0.0; 3]);
    }
    // As bright as without the tint.
    let bright = (LUMA[0] * accent.r + LUMA[1] * accent.g + LUMA[2] * accent.b).max(0.05);
    let t = [accent.r, accent.g, accent.b].map(|c| 1.0 + (c / bright - 1.0) * TINT);
    // In light glass the floor carries most of the light, so that is what is tinted there.
    (t.map(|t| p.range * (1.0 + (t - 1.0) * dark)), t.map(|t| p.floor * (1.0 + (t - 1.0) * (1.0 - dark))))
}

#[cfg(any(test, feature = "tour"))]
pub(crate) fn backdrop([r, g, b]: [f32; 3], look: Look) -> [f32; 3] {
    let grey = LUMA[0] * r + LUMA[1] * g + LUMA[2] * b;
    let (ink, base, slope) = overlay(look).unwrap_or_default();
    let alpha = (base + slope * grey).clamp(0.0, 1.0);
    [r, g, b].map(|v| (grey + (v - grey) * saturation(look)).clamp(0.0, 1.0) * (1.0 - alpha) + ink * alpha)
}

/// The picture over (what is behind, livelier and toned down, where the picture has a body).
fn make(compositor: &Compositor, picture: &CompositionSurfaceBrush, look: Look) -> Result<CompositionEffectBrush> {
    let from = |n: &HSTRING| CompositionEffectSourceParameter::Create(n)?.cast::<IGraphicsEffectSource>();
    let matrix =
        |values, input| node(CLSID_D2D1ColorMatrix, vec![Number::Floats(values), Number::U32(D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0 as u32), Number::Bool(true)], vec![input]);
    let over = |back, front| node(CLSID_D2D1Composite, vec![Number::U32(D2D1_COMPOSITE_MODE_SOURCE_OVER.0 as u32)], vec![back, front]);
    let mut lively = node(CLSID_D2D1Saturation, vec![Number::F32(saturation(look))], vec![from(h!("behind"))?])?.cast::<IGraphicsEffectSource>()?;
    if let Some((ink, base, slope)) = overlay(look) {
        let row = |a: f32| [ink * a, ink * a, ink * a, a];
        let [r, g, b] = LUMA.map(|v| row(slope * v));
        let contrast = matrix([r, g, b, [0.0; 4], row(base)].concat(), from(h!("behind"))?)?;
        lively = over(lively, contrast.cast()?)?.cast()?;
    }
    let liquid = matches!(look, Look::Liquid(_));
    let mut curve = vec![];
    for _ in 0..3 {
        curve.extend([Number::F32(DARK.range), Number::F32(DARK.bend), Number::F32(DARK.floor), Number::Bool(liquid)]);
    }
    curve.extend([Number::F32(1.0), Number::F32(1.0), Number::F32(0.0), Number::Bool(!liquid), Number::Bool(true)]);
    let (shape, props) = if liquid {
        let shape = named(h!("shape"), CLSID_D2D1GammaTransfer, curve, vec![from(h!("picture"))?])?;
        (shape, &["shape.AlphaAmplitude", "shape.AlphaOffset"][..])
    } else {
        lively = named(h!("tone"), CLSID_D2D1GammaTransfer, curve, vec![lively])?.cast()?;
        let (bare, full) = mask(0.0, false);
        let k = 1.0 / (full - bare);
        let mut only_alpha = vec![0.0; 20];
        (only_alpha[15], only_alpha[19]) = (k, -bare * k);
        (matrix(only_alpha, from(h!("picture"))?)?, &PROPS[..])
    };
    let cut = node(CLSID_D2D1AlphaMask, vec![], vec![lively, shape.cast()?]);
    let all = over(cut?.cast()?, from(h!("picture"))?)?;
    let names: windows_collections::IIterable<HSTRING> = props.iter().map(|n| HSTRING::from(*n)).collect::<Vec<_>>().into();
    let brush = compositor.CreateEffectFactoryWithProperties(&all, &names)?.CreateBrush()?;
    brush.SetSourceParameter(h!("behind"), &compositor.CreateHostBackdropBrush()?)?;
    brush.SetSourceParameter(h!("picture"), picture)?;
    Ok(brush)
}
const PROPS: [&str; 9] = [
    "tone.RedAmplitude",
    "tone.GreenAmplitude",
    "tone.BlueAmplitude",
    "tone.RedExponent",
    "tone.GreenExponent",
    "tone.BlueExponent",
    "tone.RedOffset",
    "tone.GreenOffset",
    "tone.BlueOffset",
];

/// The frame of the screen: the body with the opening cut out of it, the shadow it throws into the opening and,
/// on glass, the light at its edge. What floats by itself is body too, one closed line after the other; one of them,
/// the last, can have a strength of its own.
pub struct Frame {
    size: (f32, f32),
    scale: f32,
    /// The body in black at a quarter of the size, and the same blurred: that is the shadow. A stroke for every layer of it
    /// would keep the processor busy for longer than a picture may take.
    small: ID2D1Bitmap1,
    shadow: ID2D1Bitmap1,
    /// Pixels of these to a unit of the screen. The whole of each is the whole screen, also where its size does not divide
    /// by four: what stuck out past the screen would count as frame, and throw a shadow along that edge.
    fit: (f32, f32),
    blur: ID2D1Effect,
    /// The blurred opening gives the light or the shade just inside the rim.
    light: ID2D1Bitmap1,
    invert: ID2D1Effect,
    glow: ID2D1BitmapBrush1,
    glint: Option<ID2D1RadialGradientBrush>,
    ink: ID2D1SolidColorBrush,
    /// The shape drawn last, and the body made of it. Kept while the shape stands still, as it does while music
    /// plays or a slider is pulled.
    last: Vec<Bend>,
    body: Option<ID2D1GeometryRealization>,
    lit: bool,
    edge: Edge,
    /// Where in `last` the piece with a strength of its own begins, how strong it is, and what is made of it. Made only
    /// once there is such a piece.
    own: Option<Own>,
    own_edge: Option<Edge>,
}
struct Own {
    from: usize,
    strength: f32,
    body: ID2D1GeometryRealization,
}
/// How soft the shadow is.
const SOFT: f32 = 7.0;
/// Further than this from the edge, neither shadow nor light nor the line of the edge is seen, or changes when the edge does.
const REACH: f32 = 32.0;
/// The shadow and the light in it are so soft that a quarter of the size shows all there is of them, for a quarter of the
/// memory and of the blurring.
const PART: f32 = 0.25;
/// The width of the bevel and the reach of the reflection under the pointer, in screen units.
const BEVEL: f32 = 3.0;
pub const GLINT: f32 = 96.0;

impl Frame {
    /// `w` and `h` are pixels.
    pub fn new(dc: &ID2D1DeviceContext, w: i32, h: i32, scale: f32) -> Result<Frame> {
        unsafe {
            let how = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let part = (1.0 / PART) as u32;
            let size = D2D_SIZE_U { width: (w as u32).div_ceil(part), height: (h as u32).div_ceil(part) };
            let make = || dc.CreateBitmap(size, None, 0, &how);
            let (small, shadow, light) = (make()?, make()?, make()?);
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &small, true);
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(SOFT * scale * PART).to_le_bytes())?;
            // Or the shadow would fade towards the edges of the screen.
            blur.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &D2D1_BORDER_MODE_HARD.0.to_le_bytes())?;
            let invert = dc.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            invert.SetInput(0, &shadow, true);
            invert.SetValue(D2D1_COLORMATRIX_PROP_ALPHA_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0.to_le_bytes())?;
            let fit = (size.width as f32 * scale / w as f32, size.height as f32 * scale / h as f32);
            let stretch = Matrix3x2 { M11: 1.0 / fit.0, M12: 0.0, M21: 0.0, M22: 1.0 / fit.1, M31: 0.0, M32: 0.0 };
            let glow = dc.CreateBitmapBrush(
                &light,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
                }),
                Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: stretch }),
            )?;
            let ink = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let edge = Edge::new(dc)?;
            let size = (w as f32 / scale, h as f32 / scale);
            Ok(Frame { size, scale, small, shadow, fit, blur, light, invert, glow, glint: None, ink, last: vec![], body: None, lit: false, edge, own: None, own_edge: None })
        }
    }
    fn bevel(&mut self, dc: &ID2D1DeviceContext, liquid: bool) -> Result<()> {
        // Invert the shadow's alpha. A dark band under the bright rim gives the lens depth without whitening the centre.
        let mut m = [0f32; 20];
        let first = if liquid { 3 } else { 0 };
        m[12 + first..16].fill(-1.0);
        m[16 + first..20].fill(1.0);
        unsafe {
            self.invert.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &m.map(f32::to_le_bytes).concat())?;
            self.glint = if liquid {
                let stop = |position, a| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } };
                let stops =
                    dc.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&[stop(0.0, 0.85), stop(0.35, 0.38), stop(1.0, 0.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                Some(dc.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { radiusX: GLINT, radiusY: GLINT, ..Default::default() }, None, &stops)?)
            } else {
                None
            };
        }
        Ok(())
    }
    /// Make what a picture of this shape needs. Before anything is clipped, as it draws elsewhere on the way. `glass` is 0 for an
    /// opaque body and 1 for one on glass. `own`: where the closed line begins that has a strength of its own, and how strong.
    pub fn ready(&mut self, dc: &ID2D1DeviceContext, opening: &[Bend], own: Option<(usize, f32)>, glass: f32, liquid: bool) -> Result<()> {
        unsafe {
            let dc1: ID2D1DeviceContext1 = dc.cast()?;
            let liquid = liquid && glass > 0.0;
            let changed = self.body.is_none() || self.glint.is_some() != liquid;
            if changed {
                self.bevel(dc, liquid)?;
            }
            if changed || self.last != opening || self.own.as_ref().map(|o| (o.from, o.strength)) != own {
                let flat = 0.1 / self.scale;
                let width = if liquid { BEVEL } else { 1.0 / self.scale };
                let main = &opening[..own.map_or(opening.len(), |o| o.0.min(opening.len()))];
                self.body = Some(dc1.CreateFilledGeometryRealization(&self.around(dc, main)?, flat)?);
                self.edge.trace(dc, main, width)?;
                self.own = None;
                if let Some((from, strength)) = own.filter(|o| o.0 < opening.len()) {
                    let piece = &opening[from..];
                    let body = dc1.CreateFilledGeometryRealization(&self.piece(dc, piece)?, flat)?;
                    self.own = Some(Own { from, strength, body });
                    if self.own_edge.is_none() {
                        self.own_edge = Some(Edge::new(dc)?);
                    }
                    if let Some(e) = &mut self.own_edge {
                        e.trace(dc, piece, width)?;
                    }
                }
                self.last = opening.to_vec();
                self.lit = false;
                self.soften(&dc1)?;
            }
            if glass > 0.0 && !self.lit {
                paint(dc, &self.light, (1.0, 1.0), || {
                    dc.DrawImage(&self.invert.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
                    Ok(())
                })?;
                self.lit = true;
            }
        }
        Ok(())
    }
    /// The frame of the shape made ready, into the box `at` that is clipped to and empty. It has to be the first thing there.
    pub fn draw(&self, dc: &ID2D1DeviceContext, at: Rect, body: Colour, pane: &Pane, glass: f32, mouse: Option<(f32, f32)>) -> Result<()> {
        let back = pane.fill(body, glass);
        if self.clear_of(at) {
            if holds(&self.last, at.middle()) {
                return Ok(());
            }
            // A translucent dock leaves some of the inverted shadow even far inside it.
            let own = self.own.as_ref().filter(|o| winds(&self.last[o.from..], at.middle()) != 0);
            if own.is_none() || glass == 0.0 {
                let back = own.map_or(back, |o| D2D1_COLOR_F { a: back.a * o.strength, ..back });
                unsafe { dc.Clear(Some(&back)) };
                return Ok(());
            }
        }
        unsafe {
            let dc1: ID2D1DeviceContext1 = dc.cast()?;
            let (Some(shape), lit) = (&self.body, glass > 0.0) else { return Ok(()) };
            // Half of it lies under the body, so at the edge it is half as strong as in the picture of it.
            let all = D2D_RECT_F { left: 0.0, top: 0.0, right: self.size.0, bottom: self.size.1 };
            dc.DrawBitmap(&self.shadow, Some(&all), pane.shade * 2.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            // The body takes the place of the shadow instead of lying on it, or the shadow would shine through the glass.
            self.ink.SetColor(&back);
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            dc1.DrawGeometryRealization(shape, &self.ink);
            if let Some(o) = &self.own {
                self.ink.SetColor(&D2D1_COLOR_F { a: back.a * o.strength, ..back });
                dc1.DrawGeometryRealization(&o.body, &self.ink);
            }
            if lit {
                let glint = self.glint.as_ref().zip(mouse).map(|(brush, point)| {
                    brush.SetCenter(pt(point));
                    brush
                });
                let light = |shape: &ID2D1GeometryRealization, edge: &Edge, k: f32| {
                    self.band(dc, pane, k);
                    dc1.DrawGeometryRealization(shape, &self.glow);
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                    edge.draw(dc, at.inset(-BEVEL, -BEVEL), pane.rim * k, 1.0 / self.scale, pane.is_liquid(), glint);
                };
                light(shape, &self.edge, glass);
                if let (Some(o), Some(e)) = (&self.own, &self.own_edge) {
                    light(&o.body, e, glass * o.strength);
                }
            }
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            Ok(())
        }
    }
    /// Is this box so far from the edge that neither shadow nor light reaches it?
    fn clear_of(&self, at: Rect) -> bool {
        let at = at.inset(-REACH, -REACH);
        figures(&self.last).all(|line| {
            let mut before = line.last().map_or((0.0, 0.0), |b| b.to);
            line.iter().all(|b| {
                let (l, t, r, b2) = around(&[before, b.from, b.c1, b.c2, b.to]);
                before = b.to;
                r < at.x || l > at.right() || b2 < at.y || t > at.bottom()
            })
        })
    }
    fn band(&self, dc: &ID2D1DeviceContext, pane: &Pane, glass: f32) {
        unsafe {
            dc.SetPrimitiveBlend(if pane.is_liquid() { D2D1_PRIMITIVE_BLEND_SOURCE_OVER } else { D2D1_PRIMITIVE_BLEND_ADD });
            self.glow.SetOpacity(pane.glow * 2.0 * glass);
        }
    }
    /// The inside of the body, for a box that touches no edge of it: one colour, and the light that comes in from the edge.
    pub fn inside(&self, dc: &ID2D1DeviceContext, at: Rect, body: Colour, pane: &Pane, glass: f32) {
        unsafe {
            dc.Clear(Some(&pane.fill(body, glass)));
            if glass > 0.0 {
                self.band(dc, pane, glass);
                dc.FillRectangle(&D2D_RECT_F { left: at.x - 1.0, top: at.y - 1.0, right: at.right() + 1.0, bottom: at.bottom() + 1.0 }, &self.glow);
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            }
        }
    }
    unsafe fn soften(&self, dc: &ID2D1DeviceContext1) -> Result<()> {
        let Some(shape) = &self.body else { return Ok(()) };
        unsafe {
            self.ink.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
            paint(dc, &self.small, self.fit, || {
                dc.DrawGeometryRealization(shape, &self.ink);
                if let Some(o) = &self.own {
                    // A piece that is hardly there throws hardly a shadow.
                    self.ink.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: o.strength });
                    dc.DrawGeometryRealization(&o.body, &self.ink);
                }
                Ok(())
            })?;
            paint(dc, &self.shadow, (1.0, 1.0), || {
                dc.DrawImage(&self.blur.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
                Ok(())
            })
        }
    }
    /// Everything but the opening.
    unsafe fn around(&self, dc: &ID2D1DeviceContext, bends: &[Bend]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = dc.GetFactory()?.CreatePathGeometry()?;
            let s = g.Open()?;
            // The screen is walked the other way round than the opening, so that what the opening's line crosses of itself is body:
            // two panels that run into each other on their way stay one, with no hole between them. What floats is walked the
            // screen's way round, and so is body inside the opening.
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            let (l, t, r, b) = (-60.0, -60.0, self.size.0 + 60.0, self.size.1 + 60.0);
            s.BeginFigure(pt((l, t)), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLines(&[pt((l, b)), pt((r, b)), pt((r, t))]);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            walk(&s, bends);
            s.Close()?;
            Ok(g)
        }
    }
    /// A piece by itself.
    unsafe fn piece(&self, dc: &ID2D1DeviceContext, bends: &[Bend]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = dc.GetFactory()?.CreatePathGeometry()?;
            let s = g.Open()?;
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            walk(&s, bends);
            s.Close()?;
            Ok(g)
        }
    }
}
/// The closed lines of these bends, as figures.
unsafe fn walk(s: &ID2D1GeometrySink, bends: &[Bend]) {
    unsafe {
        for line in figures(bends) {
            let Some(first) = line.first() else { continue };
            s.BeginFigure(pt(first.from), D2D1_FIGURE_BEGIN_FILLED);
            for b in line {
                s.AddLines(&[pt(b.from)]);
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(b.c1), point2: pt(b.c2), point3: pt(b.to) });
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
    }
}
/// The box around some points: left, top, right, bottom.
fn around(p: &[(f32, f32)]) -> (f32, f32, f32, f32) {
    p.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)))
}
/// Is this point in the opening, and on nothing that floats? By how often a line from it to the right goes down across the
/// closed lines rather than up, as the fill of the frame has it.
fn holds(line: &[Bend], at: (f32, f32)) -> bool {
    winds(line, at) > 0
}
/// How often the lines go around the point; curves are taken as a few straight pieces.
fn winds(line: &[Bend], at: (f32, f32)) -> i32 {
    let mut turns = 0;
    for line in figures(line) {
        let Some(mut before) = line.last().map(|b| b.to) else { continue };
        let mut to = |p: (f32, f32)| {
            let q = std::mem::replace(&mut before, p);
            if (q.1 > at.1) != (p.1 > at.1) && at.0 < q.0 + (at.1 - q.1) / (p.1 - q.1) * (p.0 - q.0) {
                turns += if p.1 > q.1 { 1 } else { -1 };
            }
        };
        for b in line {
            to(b.from);
            for i in 1..=8 {
                let (t, u) = (i as f32 / 8.0, 1.0 - i as f32 / 8.0);
                let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                to((f(b.from.0, b.c1.0, b.c2.0, b.to.0), f(b.from.1, b.c1.1, b.c2.1, b.to.1)));
            }
        }
    }
    turns
}
/// Where the picture of the frame changes when the edge goes from `old` to `new`: a box, in pixels, around each stretch that differs,
/// old and new together, so that everything between the two is in it.
pub fn reshaped(old: &[Bend], new: &[Bend], scale: f32, mut mark: impl FnMut(Area)) {
    // Each bend with where the straight piece before it begins.
    let pieces = |line: &[Bend]| -> Vec<((f32, f32), Bend)> {
        let with = |line: &[Bend]| {
            let mut before = line.last().map_or((0.0, 0.0), |b| b.to);
            line.iter().map(|b| (std::mem::replace(&mut before, b.to), *b)).collect::<Vec<_>>()
        };
        figures(line).flat_map(with).collect()
    };
    differ(&pieces(old), &pieces(new), |a, b| {
        let all: Vec<_> = a.iter().chain(b).flat_map(|(q, b)| [*q, b.from, b.c1, b.c2, b.to]).collect();
        let (l, t, r, b) = around(&all);
        mark(Area::over(l * scale, t * scale, r * scale, b * scale, REACH * scale));
    });
}
/// Draw into another bitmap for a moment.
unsafe fn paint(dc: &ID2D1DeviceContext, on: &ID2D1Bitmap1, scale: (f32, f32), draw: impl FnOnce() -> Result<()>) -> Result<()> {
    unsafe {
        let (target, mut place) = (dc.GetTarget()?, Matrix3x2::default());
        dc.GetTransform(&mut place);
        dc.SetTarget(on);
        dc.SetTransform(&Matrix3x2 { M11: scale.0, M12: 0.0, M21: 0.0, M22: scale.1, M31: 0.0, M32: 0.0 });
        dc.Clear(None);
        let done = draw();
        dc.SetTarget(&target);
        dc.SetTransform(&place);
        done
    }
}

/// The light comes from the top left; the edges that face it are bright, those that face away catch a little from
/// the inside, and those along it are nearly dark.
struct Edge {
    /// The light for every direction once around. One brush serves every piece, laid anew for each: the directions never
    /// stop changing while the edge moves, so brushes kept for them would pile up on the graphics card.
    around: ID2D1LinearGradientBrush,
    /// The pieces of the shape there is now, each with where its light begins and ends, and the box it is in.
    pieces: Vec<((f32, f32, f32, f32), Piece)>,
}
enum Piece {
    Straight((f32, f32), (f32, f32), Lay),
    Round(ID2D1PathGeometry, Lay),
}
type Lay = ((f32, f32), (f32, f32));
const SUN: (f32, f32) = (-0.55, -0.835);

fn shine(n: (f32, f32)) -> f32 {
    let f = n.0 * SUN.0 + n.1 * SUN.1;
    0.10 + if f > 0.0 { 0.90 * f.powf(1.6) } else { 0.50 * (-f).powf(1.6) }
}

impl Edge {
    fn new(dc: &ID2D1DeviceContext) -> Result<Edge> {
        const STEPS: usize = 64;
        let stops: [D2D1_GRADIENT_STOP; STEPS + 1] = std::array::from_fn(|i| {
            let position = i as f32 / STEPS as f32;
            let (y, x) = (position * TAU).sin_cos();
            D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: shine((x, y)) } }
        });
        unsafe {
            let stops = dc.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_WRAP)?;
            Ok(Edge { around: dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(), None, &stops)?, pieces: vec![] })
        }
    }
    /// The light laid as `lay` says.
    fn lit(&self, l: &Lay) -> &ID2D1LinearGradientBrush {
        unsafe {
            self.around.SetStartPoint(pt(l.0));
            self.around.SetEndPoint(pt(l.1));
        }
        &self.around
    }
    /// Make the pieces for an edge `width` wide, inside the glass and right at its edge.
    fn trace(&mut self, dc: &ID2D1DeviceContext, opening: &[Bend], width: f32) -> Result<()> {
        let opening = &inset(opening, width / 2.0)[..];
        let factory: ID2D1Factory = unsafe { dc.GetFactory()? };
        self.pieces.clear();
        for (line, (i, b)) in figures(opening).flat_map(|line| line.iter().enumerate().map(move |b| (line, b))) {
            let before = line[(i + line.len() - 1) % line.len()].to;
            if let Some(n) = way(before, b.from) {
                self.pieces.push((around(&[before, b.from]), Piece::Straight(before, b.from, lay(before, b.from, n, n))));
            }
            if let (Some(n), Some(m)) = (way(b.from, b.c1), way(b.c2, b.to)) {
                unsafe {
                    let g = factory.CreatePathGeometry()?;
                    let s = g.Open()?;
                    s.BeginFigure(pt(b.from), D2D1_FIGURE_BEGIN_HOLLOW);
                    s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(b.c1), point2: pt(b.c2), point3: pt(b.to) });
                    s.EndFigure(D2D1_FIGURE_END_OPEN);
                    s.Close()?;
                    self.pieces.push((around(&[b.from, b.c1, b.c2, b.to]), Piece::Round(g, lay(b.from, b.to, n, m))));
                }
            }
        }
        Ok(())
    }
    /// Meant to be added to what is there: that way the pieces meet without a gap. Only what reaches into `at`.
    fn draw(&self, dc: &ID2D1DeviceContext, at: Rect, strength: f32, width: f32, liquid: bool, glint: Option<&ID2D1RadialGradientBrush>) {
        unsafe {
            if let Some(brush) = glint {
                brush.SetOpacity(strength);
            }
            for (_, p) in self.pieces.iter().filter(|(q, _)| q.2 >= at.x && q.0 <= at.right() && q.3 >= at.y && q.1 <= at.bottom()) {
                let line = |brush: &ID2D1Brush, w| match p {
                    Piece::Straight(a, b, _) => dc.DrawLine(pt(*a), pt(*b), brush, w, None),
                    Piece::Round(g, _) => dc.DrawGeometry(g, brush, w, None),
                };
                let (Piece::Straight(_, _, l) | Piece::Round(_, l)) = p;
                let sun = self.lit(l);
                if liquid {
                    sun.SetOpacity(strength * 0.24);
                    line(sun, BEVEL);
                }
                sun.SetOpacity(strength);
                line(sun, width);
                if let Some(brush) = glint {
                    line(brush, BEVEL);
                }
            }
        }
    }
}
/// Where a gradient that holds every direction once around has to begin and end, so that `from` gets what it holds for
/// direction `n` and `to` what it holds for `m`.
fn lay(from: (f32, f32), to: (f32, f32), n: (f32, f32), m: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let part = |n: (f32, f32)| n.1.atan2(n.0) / TAU;
    let begin = part(n);
    // The short way round.
    let turn = part(m) - begin;
    let turn = turn - turn.round();
    // A straight piece has one light, but the gradient has to have an end: it turns too little to be seen.
    let turn = if turn.abs() < 0.001 { 0.001 } else { turn };
    let all = ((to.0 - from.0) / turn, (to.1 - from.1) / turn);
    let start = (from.0 - all.0 * begin, from.1 - all.1 * begin);
    (start, (start.0 + all.0, start.1 + all.1))
}
/// Which way is out of the glass and into the opening, on the way from `a` to `b`.
fn way(a: (f32, f32), b: (f32, f32)) -> Option<(f32, f32)> {
    let l = (b.0 - a.0).hypot(b.1 - a.1);
    (l > 0.01).then(|| (-(b.1 - a.1) / l, (b.0 - a.0) / l))
}
/// The same line, further inside the glass by `d`.
fn inset(opening: &[Bend], d: f32) -> Vec<Bend> {
    let by = |p: (f32, f32), n: Option<(f32, f32)>| n.map_or(p, |n| (p.0 - n.0 * d, p.1 - n.1 * d));
    figures(opening)
        .flat_map(|line| line.iter().enumerate().map(move |b| (line, b)))
        .map(|(line, (i, b))| {
            // A square corner has no tangents of its own. Keep each stroke on the glass side of its straight edge.
            let n = way(b.from, b.c1).or_else(|| way(line[(i + line.len() - 1) % line.len()].to, b.from));
            let m = way(b.c2, b.to).or_else(|| way(b.to, line[(i + 1) % line.len()].from));
            Bend { from: by(b.from, n), c1: by(b.c1, n), c2: by(b.c2, m), to: by(b.to, m), new: b.new }
        })
        .collect()
}
fn pt(p: (f32, f32)) -> Vector2 {
    Vector2 { X: p.0, Y: p.1 }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// How much is painted at a point, on a solid frame or liquid glass.
    fn painted(w: u32, h: u32, opening: Rect, pane: Pane, mouse: Option<(f32, f32)>) -> impl Fn(u32, u32) -> u8 {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
        use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
        use windows::Win32::Graphics::Dxgi::IDXGIDevice;
        let corner = |p: (f32, f32)| Bend { from: p, c1: p, c2: p, to: p, new: false };
        let (r, b) = (opening.right(), opening.bottom());
        let ring = [(opening.x, opening.y), (r, opening.y), (r, b), (opening.x, b)].map(corner).to_vec();
        let pixels = (|| unsafe {
            let mut d3d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = factory.CreateDevice(&d3d.unwrap().cast::<IDXGIDevice>()?)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let size = D2D_SIZE_U { width: w, height: h };
            let how = |what| D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: what,
                ..Default::default()
            };
            let target = dc.CreateBitmap(size, None, 0, &how(D2D1_BITMAP_OPTIONS_TARGET))?;
            let back = dc.CreateBitmap(size, None, 0, &how(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
            let mut frame = Frame::new(&dc, w as i32, h as i32, 1.0)?;
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.Clear(None);
            let glass = if pane.is_liquid() { 1.0 } else { 0.0 };
            frame.ready(&dc, &ring, None, glass, pane.is_liquid())?;
            frame.draw(&dc, Rect { x: 0.0, y: 0.0, w: w as f32, h: h as f32 }, Colour::BLACK, &pane, glass, mouse)?;
            dc.EndDraw(None, None)?;
            back.CopyFromBitmap(None, &target, None)?;
            let m = back.Map(D2D1_MAP_OPTIONS_READ)?;
            let alpha: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| *m.bits.add((y * m.pitch + x * 4 + 3) as usize)).collect();
            back.Unmap()?;
            Result::Ok(alpha)
        })()
        .expect("Windows can always draw without a graphics card");
        move |x, y| pixels[(y * w + x) as usize]
    }
    #[test]
    fn the_reflection_follows_the_pointer_only_along_the_rim() {
        let draw = |mouse| painted(360, 180, Rect { x: 48.0, y: 48.0, w: 264.0, h: 84.0 }, Pane::liquid(0.0, &Prefs::default()), mouse);
        let still = draw(None);
        let lit = draw(Some((90.0, 46.0)));
        assert!(lit(90, 47).saturating_sub(still(90, 47)) > 30);
        assert_eq!(lit(90, 48), still(90, 48));
        assert_eq!(lit(260, 47), still(260, 47));
        assert_eq!(lit(90, 20), still(90, 20));
        assert_eq!(lit(90, 60), still(90, 60));
    }
    #[test]
    fn a_screen_of_any_size_gets_its_shadow_where_the_frame_is() {
        // Neither side divides by four, as on screens of 1366 or 1050 pixels. Beside a maximised window the opening reaches the
        // edge of the screen, and nothing may throw a shadow there.
        let at = painted(202, 102, Rect { x: 20.0, y: 20.0, w: 182.0, h: 82.0 }, Pane::at(1.0), None);
        assert!(at(20, 60) > 20 && at(100, 20) > 20, "the frame has a shadow: {} {}", at(20, 60), at(100, 20));
        assert_eq!((at(201, 60), at(100, 101)), (0, 0), "the right and the lower edge");
        // With the frame all around, what is as far from the one side as from the other looks the same.
        let at = painted(202, 102, Rect { x: 20.0, y: 20.0, w: 160.0, h: 60.0 }, Pane::at(1.0), None);
        for d in 0..16 {
            let (l, r, t, b) = (at(20 + d, 50), at(179 - d, 50), at(100, 20 + d), at(100, 79 - d));
            assert!(l.abs_diff(r) <= 6 && t.abs_diff(b) <= 6, "{d}: {l} {r}, {t} {b}");
        }
    }
    #[test]
    fn even_the_clearest_body_has_all_of_the_glass() {
        for dark in [0.0, 1.0] {
            for p in [Pane::of(dark, 1.0), Pane::liquid(dark, &Prefs { clear: 1.0, ..Prefs::default() })] {
                let (bare, full) = mask(p.body, p.is_liquid());
                assert!(p.shade < bare && bare < full && p.body > full, "{p:?}");
            }
        }
    }
    #[test]
    fn both_tints_keep_the_blur_separate_from_the_shadow() {
        let mut prefs = Prefs { clear: 1.0, ..Prefs::default() };
        for i in 0..=100 {
            prefs.light_tint = i as f32 / 100.0;
            prefs.dark_tint = 1.0 - prefs.light_tint;
            for (dark, tint) in [(0.0, prefs.light_tint), (1.0, prefs.dark_tint)] {
                let p = Pane::liquid(dark, &prefs);
                assert!((p.body - tint).abs() < 0.0001);
                let (bare, full) = mask(p.body, true);
                let fill = p.fill(Colour::WHITE, 1.0);
                assert!((fill.a * 255.0).round() / 255.0 >= full);
                assert!((p.shade * 4.0 / 3.0 * 255.0).round() / 255.0 < bare);
                if tint == 0.0 {
                    assert_eq!([fill.r, fill.g, fill.b], [0.0; 3]);
                }
            }
        }
    }
    #[test]
    fn contrast_follows_the_theme_and_can_be_turned_off() {
        let mut prefs = Prefs::default();
        let dark = Pane::liquid(1.0, &prefs).look;
        assert_eq!(backdrop([0.08; 3], dark), [0.08; 3]);
        assert!(backdrop([1.0; 3], dark)[0] < 0.45);
        prefs.auto_contrast = false;
        for mode in [0.0, 1.0] {
            let look = Pane::liquid(mode, &prefs).look;
            for grey in [0.0, 0.5, 1.0] {
                assert_eq!(backdrop([grey; 3], look), [grey; 3]);
            }
        }
    }
    #[test]
    fn liquid_transparency_changes_the_whole_range_without_whitening_bright_colours() {
        let mut previous = 1.0;
        for i in 0..=20 {
            let p = Pane::liquid(0.0, &Prefs { clear: i as f32 / 20.0, ..Prefs::default() });
            if i == 0 {
                assert_eq!(p.body, 1.0);
            } else {
                assert!(previous - p.body > 0.04);
            }
            previous = p.body;
        }
        assert!(previous < 0.2);
        let bright = [0.2, 0.9, 0.8];
        assert_eq!(backdrop(bright, Look::Liquid(Contrast::Light)), backdrop(bright, Look::Glass));
        assert!(backdrop([0.0; 3], Look::Liquid(Contrast::Light))[0] > 0.4);
    }
    #[test]
    fn both_ends_of_a_piece_get_the_light_of_their_own_direction() {
        let (from, to) = ((300.0, 40.0), (340.0, 95.0));
        // What the gradient holds at a point: the part of the way from its beginning to its end.
        let held = |p: (f32, f32), (a, b): ((f32, f32), (f32, f32))| {
            let all = (b.0 - a.0, b.1 - a.1);
            ((p.0 - a.0) * all.0 + (p.1 - a.1) * all.1) / (all.0 * all.0 + all.1 * all.1)
        };
        for i in 0..36 {
            let n = (i as f32 / 36.0 * TAU).sin_cos();
            // Straight on, a hair to either side, and round corners both ways, also across the seam of the circle.
            for turn in [0.0, 0.0002, -0.0002, 0.05, -0.05, 0.25, -0.25, 0.45, -0.45] {
                let m = ((i as f32 / 36.0 + turn) * TAU).sin_cos();
                let laid = lay(from, to, n, m);
                let light = |p| {
                    let (y, x) = (held(p, laid) * TAU).sin_cos();
                    shine((x, y))
                };
                assert!((light(from) - shine(n)).abs() < 0.01, "{i} {turn}");
                assert!((light(to) - shine(m)).abs() < 0.01, "{i} {turn}");
                // Never the long way round.
                assert!((held(to, laid) - held(from, laid)).abs() < 0.46, "{i} {turn}");
            }
        }
    }
}

/// For the pictures of the tour, a wallpaper as Windows blurs it behind a window.
#[cfg(feature = "tour")]
pub fn behind(of: &crate::os::picture::Picture) -> crate::os::picture::Picture {
    // Three times the mean of a stretch is as good as a bell curve.
    const REACH: usize = 29;
    let (w, h) = (of.w as usize, of.h as usize);
    let mut now: Vec<f32> = of.bgra.iter().map(|b| f32::from(*b)).collect();
    let mut line = vec![0.0; w.max(h)];
    for _ in 0..3 {
        for (lines, many, step, next) in [(h, w, 4, w * 4), (w, h, w * 4, 4)] {
            for n in 0..lines {
                for c in 0..3 {
                    let at = |k: usize| n * next + k * step + c;
                    let get = |now: &[f32], k: isize| now[at(k.clamp(0, many as isize - 1) as usize)];
                    let reach = REACH as isize;
                    let mut sum: f32 = (-reach..=reach).map(|k| get(&now, k)).sum();
                    for k in 0..many as isize {
                        line[k as usize] = sum / (2 * REACH + 1) as f32;
                        sum += get(&now, k + reach + 1) - get(&now, k - reach);
                    }
                    (0..many).for_each(|k| now[at(k)] = line[k]);
                }
            }
        }
    }
    let bgra = now.into_iter().map(|v| v.round() as u8).collect();
    crate::os::picture::Picture { w: of.w, h: of.h, bgra }
}
/// And that toned and laid under the picture `top` wherever it has a body, as `make` has Windows do it.
#[cfg(feature = "tour")]
pub fn through(out: &mut crate::os::picture::Picture, soft: &crate::os::picture::Picture, top: &crate::os::picture::Picture, p: &Pane, accent: Colour, dark: f32, glass: f32) {
    let (range, floor) = tones(p, accent, dark);
    let (bare, full) = mask(p.body, p.is_liquid());
    let curve = [2, 1, 0].map(|c| std::array::from_fn::<f32, 256, _>(|v| (range[c] * (v as f32 / 255.0).powf(p.bend) + floor[c]).clamp(0.0, 1.0) * 255.0));
    let all = out.bgra.as_chunks_mut::<4>().0.iter_mut().zip(soft.bgra.as_chunks::<4>().0).zip(top.bgra.as_chunks::<4>().0);
    for ((o, s), t) in all {
        let seen = ((f32::from(t[3]) / 255.0 - bare) / (full - bare)).clamp(0.0, 1.0) * glass;
        if seen > 0.0 {
            let rgb = backdrop([s[2], s[1], s[0]].map(|v| f32::from(v) / 255.0), p.look);
            for c in 0..3 {
                let at = (rgb[2 - c] * 255.0).round() as usize;
                o[c] = (f32::from(o[c]) * (1.0 - seen) + curve[c][at] * seen) as u8;
            }
        }
    }
}
