//! The picture behind everything.
use super::picture::{load_cut, zeroed, Com, Cut, Picture};
use super::reg::{self, Root};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_BACKGROUND};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const HISTORY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers";
const DESKTOP: &str = r"Control Panel\Desktop";

/// Explorer serves this; without it there is no desktop to ask about.
fn desktop() -> Option<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.ok()
}
/// The screens that are there, by the name the desktop knows them by, and where they are.
fn screens(d: &IDesktopWallpaper) -> Vec<(HSTRING, RECT)> {
    let count = unsafe { d.GetMonitorDevicePathCount() }.unwrap_or(0).min(32);
    let one = |i| {
        let path = super::owned(unsafe { d.GetMonitorDevicePathAt(i) }.ok()?);
        let path = HSTRING::from(path);
        // Screens that were unplugged are still listed, without a box.
        let r = unsafe { d.GetMonitorRECT(&path) }.ok()?;
        (r.right > r.left && r.bottom > r.top).then_some((path, r))
    };
    (0..count).filter_map(one).collect()
}
/// The box of the screen with this corner and the box around all of them. The main one has its corner where Windows counts from.
fn layout(screens: &[(HSTRING, RECT)], at: (i32, i32)) -> (RECT, RECT) {
    let main = screens.iter().map(|s| s.1).find(|r| (r.left, r.top) == at).unwrap_or_else(|| {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        RECT { left: 0, top: 0, right: w.max(1), bottom: h.max(1) }
    });
    let all = screens.iter().fold(main, |a, (_, r)| RECT { left: a.left.min(r.left), top: a.top.min(r.top), right: a.right.max(r.right), bottom: a.bottom.max(r.bottom) });
    (main, all)
}
/// What Windows says is shown on the screen with this corner, whether that file is still there or not. Empty for a plain colour.
fn named(d: Option<&IDesktopWallpaper>, at: (i32, i32)) -> String {
    if let Some(d) = d {
        let main = screens(d).into_iter().find(|(_, r)| (r.left, r.top) == at);
        let shown = match &main {
            Some((path, _)) => unsafe { d.GetWallpaper(path) },
            None => unsafe { d.GetWallpaper(PCWSTR::null()) },
        };
        if let Ok(p) = shown {
            return super::owned(p);
        }
    }
    let mut wide = [0u16; 520];
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, wide.len() as u32, Some(wide.as_mut_ptr() as _), Default::default()) };
    if ok.is_ok() {
        super::text(&wide)
    } else {
        String::new()
    }
}
/// The file of the wallpaper on the main screen, as IDesktopWallpaper tells it; None for a plain colour or if it is gone.
/// With a slide show or Windows Spotlight: the picture shown right now.
pub fn file() -> Option<String> {
    let _com = Com::new();
    let d = desktop();
    Some(named(d.as_ref(), (0, 0))).filter(|f| !f.is_empty() && Path::new(f).is_file())
}

/// The plain colour, as a pixel.
fn colour(d: Option<&IDesktopWallpaper>) -> [u8; 4] {
    // Windows packs it as blue, green, red from the top byte down.
    let c = d.and_then(|d| unsafe { d.GetBackgroundColor() }.ok()).map_or_else(|| unsafe { GetSysColor(COLOR_BACKGROUND) }, |c| c.0);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Centre,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}
fn how(d: Option<&IDesktopWallpaper>) -> How {
    if let Some(p) = d.and_then(|d| unsafe { d.GetPosition() }.ok()) {
        return match p {
            DWPOS_CENTER => How::Centre,
            DWPOS_TILE => How::Tile,
            DWPOS_STRETCH => How::Stretch,
            DWPOS_FIT => How::Fit,
            DWPOS_SPAN => How::Span,
            _ => How::Fill,
        };
    }
    let said = |name| reg::text(Root::User, DESKTOP, name);
    written(said("TileWallpaper"), said("WallpaperStyle"))
}
/// The same as the control panel has written it down.
fn written(tile: Option<String>, style: Option<String>) -> How {
    if tile.as_deref() == Some("1") {
        return How::Tile;
    }
    match style.as_deref() {
        Some("0") => How::Centre,
        Some("2") => How::Stretch,
        Some("6") => How::Fit,
        Some("22") => How::Span,
        _ => How::Fill,
    }
}
/// Where the whole of a picture of `iw` by `ih` lies on a canvas of `w` by `h` that stands for the main screen: left, top,
/// width, height. It may reach far outside.
fn lie(how: How, (iw, ih): (u32, u32), (w, h): (u32, u32), main: RECT, all: RECT) -> (i64, i64, u32, u32) {
    let (iw, ih, fw, fh) = (iw as f64, ih as f64, w as f64, h as f64);
    let (mw, mh) = ((main.right - main.left) as f64, (main.bottom - main.top) as f64);
    let length = |v: f64| v.round().clamp(1.0, (1 << 24) as f64) as u32;
    let middle = |pw: u32, ph: u32| ((w as i64 - pw as i64) / 2, (h as i64 - ph as i64) / 2, pw, ph);
    match how {
        How::Fill => {
            let s = f64::max(fw / iw, fh / ih);
            let (x, _, pw, ph) = middle(length(iw * s).max(w), length(ih * s).max(h));
            // Windows cuts a third of what is too high off the top and two thirds off the bottom: faces tend to be up there.
            (x, (h as i64 - ph as i64) / 3, pw, ph)
        }
        How::Fit => {
            let s = f64::min(fw / iw, fh / ih);
            middle(length(iw * s).min(w), length(ih * s).min(h))
        }
        How::Stretch => (0, 0, w, h),
        // These two keep the pixels of the picture at the size of the pixels of the screen.
        How::Centre => middle(length(iw * fw / mw), length(ih * fw / mw)),
        How::Tile => (0, 0, length(iw * fw / mw), length(ih * fw / mw)),
        How::Span => {
            let (aw, ah) = ((all.right - all.left) as f64, (all.bottom - all.top) as f64);
            let s = f64::max(aw / iw, ah / ih);
            // Filled over all screens, then seen through the main one.
            let x = (aw - iw * s) / 2.0 - (main.left - all.left) as f64;
            let y = (ah - ih * s) / 2.0 - (main.top - all.top) as f64;
            ((x * fw / mw).round() as i64, (y * fh / mh).round() as i64, length(iw * s * fw / mw), length(ih * s * fh / mh))
        }
    }
}
/// The part of the placed picture that can be seen on the canvas, and where on the canvas it goes.
fn seen((x, y, pw, ph): (i64, i64, u32, u32), (w, h): (u32, u32)) -> Option<(Cut, u32, u32)> {
    let (left, top) = (x.max(0), y.max(0));
    let (right, bottom) = ((x + pw as i64).min(w as i64), (y + ph as i64).min(h as i64));
    (right > left && bottom > top).then(|| {
        let cut = Cut { w: pw, h: ph, x: (left - x) as u32, y: (top - y) as u32, cw: (right - left) as u32, ch: (bottom - top) as u32 };
        (cut, left as u32, top as u32)
    })
}
/// Lay `what` over the plain colour: its own colours are multiplied by alpha already.
fn over(to: &mut [u8], what: &[u8], colour: [u8; 4]) {
    for (t, p) in to.chunks_exact_mut(4).zip(what.chunks_exact(4)) {
        let rest = 255 - p[3] as u32;
        for i in 0..3 {
            t[i] = (p[i] as u32 + (colour[i] as u32 * rest + 127) / 255).min(255) as u8;
        }
        t[3] = 255;
    }
}
fn flatten(bgra: &mut [u8], colour: [u8; 4]) {
    for p in bgra.chunks_exact_mut(4) {
        if p[3] != 255 {
            let mut one = [0; 4];
            over(&mut one, p, colour);
            p.copy_from_slice(&one);
        }
    }
}
fn paint(canvas: &mut Picture, piece: &Picture, x: u32, y: u32, colour: [u8; 4]) {
    if x >= canvas.w || y >= canvas.h {
        return;
    }
    let wide = piece.w.min(canvas.w - x) as usize * 4;
    for row in 0..piece.h.min(canvas.h - y) {
        let to = ((y + row) as usize * canvas.w as usize + x as usize) * 4;
        let from = row as usize * piece.w as usize * 4;
        over(&mut canvas.bgra[to..to + wide], &piece.bgra[from..from + wide], colour);
    }
}
fn plain(w: u32, h: u32, colour: [u8; 4]) -> Option<Picture> {
    let mut bgra = zeroed(w, h)?;
    bgra.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&colour));
    Some(Picture { w, h, bgra })
}
/// The picture in this file, laid out on a canvas of `w` by `h`. None if the file is no picture.
fn lay(path: &str, how: How, (w, h): (u32, u32), main: RECT, all: RECT, colour: [u8; 4]) -> Option<Picture> {
    let (mut to, mut size, mut none) = ((0, 0), (0, 0), false);
    let piece = load_cut(path, |iw, ih| {
        let place = lie(how, (iw, ih), (w, h), main, all);
        size = (place.2, place.3);
        let part = seen(place, (w, h));
        // A picture that lies wholly on another screen is still a picture.
        none = part.is_none();
        let (cut, x, y) = part?;
        to = (x, y);
        Some(cut)
    });
    let Some(mut piece) = piece else { return if none { plain(w, h, colour) } else { None } };
    if how != How::Tile && (piece.w, piece.h) == (w, h) {
        // The usual case, the picture covers everything: no second canvas of the same size.
        flatten(&mut piece.bgra, colour);
        return Some(piece);
    }
    let mut canvas = plain(w, h, colour)?;
    if how == How::Tile {
        for y in (0..h).step_by(size.1.max(1) as usize) {
            for x in (0..w).step_by(size.0.max(1) as usize) {
                paint(&mut canvas, &piece, x, y, colour);
            }
        }
    } else {
        paint(&mut canvas, &piece, to.0, to.1, colour);
    }
    Some(canvas)
}
/// The wallpaper as large as asked, filling the area as Windows does it (respecting fill, fit, centre, tile, stretch, span well
/// enough), or the plain colour.
pub fn render(w: u32, h: u32) -> Picture {
    render_at((0, 0), w, h)
}
/// The same of another screen: the one with its corner here.
pub fn render_at(at: (i32, i32), w: u32, h: u32) -> Picture {
    let empty = || Picture { w: 0, h: 0, bgra: Vec::new() };
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return empty();
    }
    let _com = Com::new();
    let d = desktop();
    let colour = colour(d.as_ref());
    let name = named(d.as_ref(), at);
    let mut made = None;
    if !name.is_empty() {
        let how = how(d.as_ref());
        let (main, all) = layout(&d.as_ref().map(screens).unwrap_or_default(), at);
        made = lay(&name, how, (w, h), main, all, colour);
        if made.is_none() {
            // The original is gone or unreadable; Windows still shows the copy it made of it.
            let copy = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
            made = copy.and_then(|c| lay(c.to_str()?, how, (w, h), main, all, colour));
        }
    }
    made.or_else(|| plain(w, h, colour)).unwrap_or_else(empty)
}

/// Use this file on every screen. Windows fades to it by itself.
pub fn set(file: &str) -> bool {
    let Ok(full) = std::path::absolute(file) else { return false };
    let Some(name) = full.to_str().filter(|_| full.is_file()) else { return false };
    // Windows takes a file it cannot read without a word and shows black.
    let mut picture = false;
    load_cut(name, |_, _| {
        picture = true;
        None
    });
    if !picture {
        return false;
    }
    let _com = Com::new();
    desktop().is_some_and(|d| unsafe { d.SetWallpaper(PCWSTR::null(), &HSTRING::from(name)) }.is_ok())
}

/// Files that have been chosen, none of them the same picture as another.
#[derive(Default)]
struct Chosen {
    paths: Vec<String>,
    lengths: Vec<u64>,
}
/// The start and the end of a file: two pictures of the same length that agree in both are one picture.
fn sample(path: &str, len: u64) -> Option<Vec<u8>> {
    const PIECE: u64 = 32 << 10;
    let mut f = std::fs::File::open(path).ok()?;
    let mut b = vec![0; len.min(PIECE) as usize];
    f.read_exact(&mut b).ok()?;
    if len > PIECE {
        let start = b.len();
        b.resize(start + (len - PIECE).min(PIECE) as usize, 0);
        f.seek(SeekFrom::End(-((b.len() - start) as i64))).ok()?;
        f.read_exact(&mut b[start..]).ok()?;
    }
    Some(b)
}
impl Chosen {
    fn add(&mut self, path: &str, most: usize) {
        if self.paths.len() >= most {
            return;
        }
        let Some(len) = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() > 0).map(|m| m.len()) else { return };
        let lower = path.to_lowercase();
        let mut mine = None;
        for (have, l) in self.paths.iter().zip(&self.lengths) {
            if have.to_lowercase() == lower {
                return;
            }
            // Files are only opened when two are of equal length.
            if *l == len {
                mine = mine.or_else(|| sample(path, len));
                if mine.is_some() && mine == sample(have, len) {
                    return;
                }
            }
        }
        self.paths.push(path.to_owned());
        self.lengths.push(len);
    }
    fn add_folder(&mut self, dir: &Path, most: usize) {
        if self.paths.len() >= most {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| is_picture(p)).collect();
        files.sort();
        files.iter().filter_map(|p| p.to_str()).for_each(|p| self.add(p, most));
    }
}
fn is_picture(p: &Path) -> bool {
    let ending = p.extension().and_then(|e| e.to_str()).unwrap_or("");
    ["jpg", "jpeg", "jfif", "png", "bmp", "tif", "tiff", "webp", "heic"].iter().any(|e| ending.eq_ignore_ascii_case(e))
}
/// The folders in this one, by name.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut all: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    all.sort();
    all
}
/// Up to `most` wallpapers to choose from: the current one first, then those used before (Windows remembers five), then those
/// that come with Windows and with installed themes. No two that are the same picture.
pub fn choices(most: usize) -> Vec<String> {
    let mut all = Chosen::default();
    if let Some(now) = file() {
        all.add(&now, most);
    }
    for i in 0..5 {
        if let Some(before) = reg::text(Root::User, HISTORY, &format!("BackgroundHistoryPath{i}")) {
            all.add(&before, most);
        }
    }
    if let Some(windows) = std::env::var_os("SystemRoot") {
        // Not Web\4K, which holds the same pictures again at other sizes, nor Web\Screen, which is for the lock screen.
        let web = PathBuf::from(windows).join(r"Web\Wallpaper");
        all.add_folder(&web.join("Windows"), most);
        all.add_folder(&web, most);
        // Spotlight's folder has no pictures of its own: a copy of the first one and a thumbnail to stand in until it has fetched some.
        folders(&web).iter().filter(|f| !f.ends_with("Spotlight")).for_each(|f| all.add_folder(f, most));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        for theme in folders(&PathBuf::from(local).join(r"Microsoft\Windows\Themes")) {
            all.add_folder(&theme.join("DesktopBackground"), most);
        }
    }
    all.paths
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    const ONE: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn pictures_lie_as_windows_lays_them() {
        let at = |how, size| lie(how, size, (1920, 1080), ONE, ONE);
        assert_eq!(at(How::Fill, (3000, 3000)), (0, -280, 1920, 1920));
        assert_eq!(at(How::Fill, (4000, 1000)), (-1200, 0, 4320, 1080));
        assert_eq!(at(How::Fit, (3000, 3000)), (420, 0, 1080, 1080));
        assert_eq!(at(How::Stretch, (10, 20)), (0, 0, 1920, 1080));
        assert_eq!(at(How::Centre, (800, 600)), (560, 240, 800, 600));
        assert_eq!(at(How::Tile, (800, 600)), (0, 0, 800, 600));
        assert_eq!(at(How::Span, (3840, 2160)), (0, 0, 1920, 1080));
        // A preview at half the size keeps the proportions of what is on the screen.
        assert_eq!(lie(How::Centre, (800, 600), (960, 540), ONE, ONE), (280, 120, 400, 300));
        // Two screens side by side, the main one on the right: it shows the right half.
        let both = RECT { left: -1920, ..ONE };
        assert_eq!(lie(How::Span, (3840, 1080), (1920, 1080), ONE, both), (-1920, 0, 3840, 1080));
        assert!(lie(How::Fill, (1, 100_000), (1920, 1080), ONE, ONE).3 >= 1080);
    }
    #[test]
    fn only_what_shows_is_made() {
        let (cut, x, y) = seen((-100, 20, 400, 30), (200, 100)).unwrap();
        assert_eq!((cut, x, y), (Cut { w: 400, h: 30, x: 100, y: 0, cw: 200, ch: 30 }, 0, 20));
        assert!(seen((-500, 0, 400, 30), (200, 100)).is_none());
    }
    #[test]
    fn what_is_clear_shows_the_colour() {
        let mut p = [0, 0, 0, 0, 10, 20, 30, 255, 100, 0, 0, 128];
        flatten(&mut p, [200, 100, 50, 255]);
        assert_eq!(p, [200, 100, 50, 255, 10, 20, 30, 255, 200, 50, 25, 255]);
    }
    #[test]
    fn a_small_picture_is_tiled_and_centred() {
        let path = std::env::temp_dir().join(format!("suave-paper-{}.png", std::process::id()));
        let red = Picture { w: 8, h: 8, bgra: [0, 0, 255, 255].repeat(64) };
        super::super::picture::save(&path, &red).unwrap();
        let name = path.to_str().unwrap();
        let screen = RECT { left: 0, top: 0, right: 40, bottom: 24 };
        let at = |p: &Picture, x: usize, y: usize| p.bgra[(y * 40 + x) * 4..][..4].to_vec();
        let blue = [255, 0, 0, 255];
        let tiled = lay(name, How::Tile, (40, 24), screen, screen, blue).unwrap();
        assert!(tiled.bgra.chunks_exact(4).all(|p| p == [0, 0, 255, 255]));
        let centred = lay(name, How::Centre, (40, 24), screen, screen, blue).unwrap();
        assert_eq!((at(&centred, 0, 0), at(&centred, 20, 12), at(&centred, 39, 23)), (blue.to_vec(), vec![0, 0, 255, 255], blue.to_vec()));
        // Spanned over screens of which the main one is out of the picture's reach: still a canvas, not a failure.
        let filled = lay(name, How::Fill, (40, 24), screen, screen, blue).unwrap();
        assert_eq!((filled.w, filled.h, at(&filled, 39, 23)), (40, 24, vec![0, 0, 255, 255]));
        assert!(lay(r"C:\no\such.png", How::Fill, (40, 24), screen, screen, blue).is_none());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn the_same_picture_is_offered_once() {
        let dir = std::env::temp_dir().join(format!("suave-choices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let mut other = big.clone();
        *other.last_mut().unwrap() ^= 1;
        for (name, bytes) in [("a.jpg", &big), ("b.jpg", &big), ("c.jpg", &other), ("d.txt", &big), ("e.jpg", &vec![])] {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let mut all = Chosen::default();
        all.add_folder(&dir, 9);
        all.add(&dir.join("A.JPG").to_string_lossy(), 9);
        let names: Vec<_> = all.paths.iter().map(|p| p.rsplit('\\').next().unwrap()).collect();
        assert_eq!(names, ["a.jpg", "c.jpg"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn what_windows_shows_can_be_had() {
        let p = render(192, 108);
        assert_eq!((p.w, p.h, p.bgra.len()), (192, 108, 192 * 108 * 4));
        assert!(p.bgra.chunks_exact(4).all(|c| c[3] == 255));
        assert_eq!(render(0, 5).bgra.len(), 0);
        let list = choices(8);
        assert!(list.len() <= 8 && list.iter().all(|f| Path::new(f).is_file()));
        assert_eq!(list.first().cloned(), file().or_else(|| list.first().cloned()));
        assert!(choices(0).is_empty());
        assert!(!set(r"C:\no\such\picture.jpg") && !set(""));
    }
    #[test]
    fn the_control_panel_says_how_a_picture_lies() {
        let how = |tile: &str, style: &str| written(Some(tile.into()), Some(style.into()));
        let all = [("0", How::Centre), ("2", How::Stretch), ("6", How::Fit), ("10", How::Fill), ("22", How::Span), ("", How::Fill)];
        for (style, want) in all {
            assert_eq!(how("0", style), want, "{style}");
            // Tiled, the style says nothing.
            assert_eq!(how("1", style), How::Tile);
        }
        assert_eq!(written(None, None), How::Fill);
    }
    /// Changes nothing: only where one picture that was chosen as such is on every screen already.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn setting_the_wallpaper_that_is_set_already() {
        let _com = Com::new();
        let kind = reg::number(Root::User, HISTORY, "BackgroundType");
        let spotlight = reg::number(Root::User, r"Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings", "EnabledState");
        let d = desktop().expect("no desktop");
        let each: Vec<String> = screens(&d).iter().filter_map(|(p, _)| Some(super::super::owned(unsafe { d.GetWallpaper(p) }.ok()?))).collect();
        let Some(now) = file() else { return println!("skipped: no wallpaper file") };
        if kind != Some(0) || spotlight.unwrap_or(0) != 0 || each.iter().any(|e| *e != now) {
            return println!("skipped: a slide show, Spotlight or different pictures would not survive this");
        }
        assert!(set(&now));
        assert_eq!(file(), Some(now));
    }
}
