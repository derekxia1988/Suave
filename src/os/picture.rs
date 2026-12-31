//! Pictures as bytes: made from files, icons and bitmaps of Windows, by way of the Windows Imaging Component.
use windows::core::{w, Interface, Result, HSTRING};
use windows::Win32::Foundation::{E_INVALIDARG, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VT_UI2;
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};

/// Rows from top to bottom without gaps, four bytes each: blue, green, red, alpha, the colours multiplied by alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// No side of anything made here is longer, and no picture larger than this many bytes: a file that claims more is not believed.
const SIDE: u32 = 16_384;
const BYTES: u64 = 512 << 20;
/// Alpha up to this cannot be seen; a margin made of it is still a margin.
const FAINT: u8 = 8;

impl Picture {
    /// Cut away empty edges and give back a square with the thing in the middle, so that icons with and without a margin look
    /// equally large. One that is empty stays as it is.
    pub fn trimmed(self) -> Picture {
        let (w, h) = (self.w as usize, self.h as usize);
        if w == 0 || self.bgra.len() as u64 != w as u64 * h as u64 * 4 {
            return self;
        }
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for (y, row) in self.bgra.chunks_exact(w * 4).enumerate() {
            let seen = |p: &[u8]| p[3] > FAINT;
            if let Some(first) = row.chunks_exact(4).position(seen) {
                let last = w - 1 - row.chunks_exact(4).rev().position(seen).unwrap_or(0);
                (left, right) = (left.min(first), right.max(last + 1));
                (top, bottom) = (top.min(y), y + 1);
            }
        }
        if right == 0 {
            return self;
        }
        let (bw, bh) = (right - left, bottom - top);
        let side = bw.max(bh);
        if (side, side) == (w, h) {
            return self;
        }
        let Some(mut out) = zeroed(side as u32, side as u32) else { return self };
        let (dx, dy) = ((side - bw) / 2, (side - bh) / 2);
        for y in 0..bh {
            let (from, to) = (((top + y) * w + left) * 4, ((dy + y) * side + dx) * 4);
            out[to..to + bw * 4].copy_from_slice(&self.bgra[from..from + bw * 4]);
        }
        Picture { w: side as u32, h: side as u32, bgra: out }
    }
}

/// Room for that many pixels, or nothing: a failed allocation would otherwise end the program.
pub(super) fn zeroed(w: u32, h: u32) -> Option<Vec<u8>> {
    let n = (w as u64 * 4).checked_mul(h as u64).filter(|n| *n <= BYTES)? as usize;
    let mut v = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0);
    Some(v)
}

/// COM for as long as this lives, however the calling thread has it already. To be declared before anything it is needed for, so
/// that it goes last.
pub(super) struct Com(bool);
impl Com {
    pub(super) fn new() -> Com {
        // A thread that chose the other way of using COM says no here, and that is just as good.
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Which part of a picture is wanted: scale the whole of it, the right way up, to `w` by `h`, and keep the box of `cw` by `ch` at
/// `x`, `y` of that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cut {
    pub w: u32,
    pub h: u32,
    pub x: u32,
    pub y: u32,
    pub cw: u32,
    pub ch: u32,
}
impl Cut {
    pub(super) fn whole(w: u32, h: u32) -> Cut {
        Cut { w, h, x: 0, y: 0, cw: w, ch: h }
    }
    fn holds(&self) -> bool {
        let side = |full: u32, at: u32, len: u32| (1..=SIDE).contains(&len) && at as u64 + len as u64 <= full as u64 && full <= i32::MAX as u32;
        side(self.w, self.x, self.cw) && side(self.h, self.y, self.ch)
    }
    /// The same box in the picture as it lies in the file, before it is turned as `orientation` says.
    fn unturned(self, orientation: u16) -> Cut {
        let Cut { w, h, x, y, cw, ch } = self;
        // Size of the whole as it lies in the file.
        let (fw, fh) = if orientation >= 5 { (h, w) } else { (w, h) };
        let (x, y, cw, ch) = match orientation {
            2 => (fw - x - cw, y, cw, ch),
            3 => (fw - x - cw, fh - y - ch, cw, ch),
            4 => (x, fh - y - ch, cw, ch),
            5 => (y, x, ch, cw),
            6 => (y, fh - x - cw, ch, cw),
            7 => (fw - y - ch, fh - x - cw, ch, cw),
            8 => (fw - y - ch, x, ch, cw),
            _ => (x, y, cw, ch),
        };
        Cut { w: fw, h: fh, x, y, cw, ch }
    }
}
/// The whole, small enough to fit into `most` by `most`, never larger than it is.
fn fit(w: u32, h: u32, most: u32) -> Option<Cut> {
    let long = w.max(h).max(1) as u64;
    let most = most.min(SIDE) as u64;
    if most == 0 {
        return None;
    }
    if long <= most {
        return Some(Cut::whole(w, h));
    }
    let side = |s: u32| ((s as u64 * most + long / 2) / long).max(1) as u32;
    Some(Cut::whole(side(w), side(h)))
}

/// How the camera says its picture is to be turned, 1 to 8 as Exif counts; 1 is as it lies.
fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    unsafe {
        let Ok(reader) = frame.GetMetadataQueryReader() else { return 1 };
        let mut v = PROPVARIANT::default();
        if reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut v).is_err() {
            return 1;
        }
        let inner = &v.Anonymous.Anonymous;
        let o = if inner.vt == VT_UI2 { inner.Anonymous.uiVal } else { 1 };
        let _ = PropVariantClear(&mut v);
        if (1..=8).contains(&o) {
            o
        } else {
            1
        }
    }
}
/// Turned or mirrored as `orientation` says.
fn turned(p: Picture, orientation: u16) -> Option<Picture> {
    if !(2..=8).contains(&orientation) {
        return Some(p);
    }
    let (sw, sh) = (p.w as usize, p.h as usize);
    let (w, h) = if orientation >= 5 { (sh, sw) } else { (sw, sh) };
    let mut out = zeroed(w as u32, h as u32)?;
    for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
        for (x, to) in row.chunks_exact_mut(4).enumerate() {
            let (sx, sy) = match orientation {
                2 => (sw - 1 - x, y),
                3 => (sw - 1 - x, sh - 1 - y),
                4 => (x, sh - 1 - y),
                5 => (y, x),
                6 => (y, sh - 1 - x),
                7 => (sw - 1 - y, sh - 1 - x),
                _ => (sw - 1 - y, x),
            };
            let at = (sy * sw + sx) * 4;
            to.copy_from_slice(&p.bgra[at..at + 4]);
        }
    }
    Some(Picture { w: w as u32, h: h as u32, bgra: out })
}

/// An icon file holds the same thing in several sizes: the smallest that is large enough, or else the largest.
fn frame(d: &IWICBitmapDecoder, most: u32) -> Result<IWICBitmapFrameDecode> {
    unsafe {
        let mut best = 0;
        if d.GetContainerFormat()? == GUID_ContainerFormatIco {
            let mut found: Option<(u32, u32)> = None;
            for i in 0..d.GetFrameCount()?.min(64) {
                let (mut w, mut h) = (0, 0);
                if d.GetFrame(i).and_then(|f| f.GetSize(&mut w, &mut h)).is_err() {
                    continue;
                }
                let side = w.max(h);
                if found.is_none_or(|(_, have)| if side >= most { have < most || side < have } else { side > have }) {
                    found = Some((i, side));
                }
            }
            best = found.map_or(0, |(i, _)| i);
        }
        d.GetFrame(best)
    }
}
/// `want` is told the size of the picture, the right way up, and says which part of it to make.
fn pixels(f: &IWICImagingFactory, d: &IWICBitmapDecoder, most: u32, want: impl FnOnce(u32, u32) -> Option<Cut>) -> Option<Picture> {
    let frame = frame(d, most).ok()?;
    let (mut w, mut h) = (0, 0);
    unsafe { frame.GetSize(&mut w, &mut h) }.ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    // The decoder for HEIF turns the picture by itself, and the note of the camera must not turn it a second time.
    let heif = unsafe { d.GetContainerFormat() }.is_ok_and(|c| c == GUID_ContainerFormatHeif);
    let turn = if heif { 1 } else { orientation(&frame) };
    let (uw, uh) = if turn >= 5 { (h, w) } else { (w, h) };
    let cut = want(uw, uh).filter(Cut::holds)?.unturned(turn);
    let kind = unsafe { frame.GetPixelFormat() }.ok()?;
    // What has no alpha can be scaled first, straight out of the decoder: JPEG then decodes at a half, a quarter or an eighth.
    // With alpha the colours have to be multiplied first, or what is clear bleeds into the edges.
    let opaque = [GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat8bppGray, GUID_WICPixelFormat32bppCMYK].contains(&kind);
    let premultiplied = |s: &IWICBitmapSource| -> Result<IWICBitmapSource> {
        unsafe {
            let c = f.CreateFormatConverter()?;
            c.Initialize(s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            c.cast()
        }
    };
    let scaled = |s: &IWICBitmapSource| -> Result<IWICBitmapSource> {
        if (cut.w, cut.h) == (w, h) {
            return Ok(s.clone());
        }
        let how = if cut.w > w || cut.h > h { WICBitmapInterpolationModeHighQualityCubic } else { WICBitmapInterpolationModeFant };
        unsafe {
            let scaler = f.CreateBitmapScaler()?;
            scaler.Initialize(s, cut.w, cut.h, how)?;
            scaler.cast()
        }
    };
    let source: IWICBitmapSource = frame.cast().ok()?;
    let made = if opaque { scaled(&source).and_then(|s| premultiplied(&s)) } else { premultiplied(&source).and_then(|s| scaled(&s)) }.ok()?;
    let mut bgra = zeroed(cut.cw, cut.ch)?;
    let part = WICRect { X: cut.x as i32, Y: cut.y as i32, Width: cut.cw as i32, Height: cut.ch as i32 };
    unsafe { made.CopyPixels(&part, cut.cw * 4, &mut bgra) }.ok()?;
    turned(Picture { w: cut.cw, h: cut.ch, bgra }, turn)
}
fn open(f: &IWICImagingFactory, path: &str) -> Result<IWICBitmapDecoder> {
    unsafe { f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand) }
}
/// From a file, the part that `want` asks for once it knows the size.
pub(super) fn load_cut(path: &str, want: impl FnOnce(u32, u32) -> Option<Cut>) -> Option<Picture> {
    let _com = Com::new();
    let f = factory().ok()?;
    let d = open(&f, path).ok()?;
    pixels(&f, &d, SIDE, want)
}

/// From a file, scaled down so that it fits into `most` by `most` pixels (never up), with the orientation the camera noted.
/// Large photos must be decoded at a reduced size where the format allows it.
pub fn load(path: &str, most: u32) -> Option<Picture> {
    let _com = Com::new();
    let f = factory().ok()?;
    let d = open(&f, path).ok()?;
    pixels(&f, &d, most, |w, h| fit(w, h, most))
}
/// The same from bytes in memory.
pub fn decode(file: &[u8], most: u32) -> Option<Picture> {
    if file.is_empty() || file.len() > u32::MAX as usize {
        return None;
    }
    let _com = Com::new();
    let f = factory().ok()?;
    // The stream reads the bytes where they are; it and everything built on it is gone before this function ends.
    let d = unsafe {
        let stream = f.CreateStream().ok()?;
        stream.InitializeFromMemory(file).ok()?;
        f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?
    };
    pixels(&f, &d, most, |w, h| fit(w, h, most))
}
/// As PNG.
pub fn save(path: &std::path::Path, p: &Picture) -> Result<()> {
    if p.w == 0 || p.h == 0 || p.w > SIDE || p.h > SIDE || p.bgra.len() as u64 != p.w as u64 * p.h as u64 * 4 {
        return Err(E_INVALIDARG.into());
    }
    let _com = Com::new();
    let f = factory()?;
    // Written beside the file and then moved over it, so that nobody ever reads half a picture.
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}-{:?}.tmp", std::process::id(), std::thread::current().id()));
    let part = std::path::PathBuf::from(name);
    let done = png(&f, &HSTRING::from(part.as_os_str()), p).and_then(|()| Ok(std::fs::rename(&part, path)?));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}
fn png(f: &IWICImagingFactory, to: &HSTRING, p: &Picture) -> Result<()> {
    unsafe {
        let ours = f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?;
        // PNG keeps the colours as they were before they were multiplied by alpha.
        let straight = f.CreateFormatConverter()?;
        straight.Initialize(&ours, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let stream = f.CreateStream()?;
        stream.InitializeFromFilename(to, GENERIC_WRITE.0)?;
        let encoder = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or(E_INVALIDARG)?;
        frame.Initialize(options.as_ref())?;
        frame.SetSize(p.w, p.h)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&straight, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// A bitmap of GDI that is ours to delete.
struct Owned(HBITMAP);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { DeleteObject(self.0.into()) };
        }
    }
}
fn measure(b: HBITMAP) -> Option<BITMAP> {
    let mut m = BITMAP::default();
    let n = unsafe { GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) };
    (n != 0 && m.bmWidth > 0 && m.bmWidth as u32 <= SIDE && m.bmHeight > 0 && m.bmHeight as u32 <= 2 * SIDE).then_some(m)
}
/// The pixels of a bitmap as 32 bits each, rows from the top, whatever it was made as.
fn dib(b: HBITMAP, w: u32, h: u32) -> Option<Vec<u8>> {
    #[repr(C)]
    struct Info {
        info: BITMAPINFO,
        // GDI may write a table of colours behind the header; give it somewhere to go.
        _table: [u32; 3],
    }
    let mut i = Info { info: BITMAPINFO::default(), _table: [0; 3] };
    i.info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w as i32,
        biHeight: -(h as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let mut out = zeroed(w, h)?;
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let rows = GetDIBits(dc, b, 0, h, Some(out.as_mut_ptr() as _), &mut i.info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        (rows == h as i32).then_some(out)
    }
}
fn premultiply(bgra: &mut [u8]) {
    for p in bgra.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
}
/// The caller keeps the icon. Old icons without an alpha channel, with only a mask, have to come out right.
pub fn from_icon(i: HICON) -> Option<Picture> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(i, &mut info) }.ok()?;
    // Both are copies made for this question.
    let (mask, colour) = (Owned(info.hbmMask), Owned(info.hbmColor));
    if colour.0.is_invalid() {
        // Black and white: one bitmap of twice the height, above what to keep of the screen, below what to flip on it.
        let m = measure(mask.0)?;
        let (w, h) = (m.bmWidth as u32, m.bmHeight as u32 / 2);
        if h == 0 {
            return None;
        }
        let both = dib(mask.0, w, 2 * h)?;
        let (keep, flip) = both.split_at((w * h * 4) as usize);
        let mut bgra = zeroed(w, h)?;
        for ((to, k), f) in bgra.chunks_exact_mut(4).zip(keep.chunks_exact(4)).zip(flip.chunks_exact(4)) {
            let (clear, white) = (k[0] != 0, f[0] != 0);
            if !clear {
                let v = if white { 255 } else { 0 };
                to.copy_from_slice(&[v, v, v, 255]);
            } else if white {
                // Flipping what is behind cannot be said in a picture; black is what it looks like on light ground.
                to.copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        return Some(Picture { w, h, bgra });
    }
    let m = measure(colour.0)?;
    let (w, h) = (m.bmWidth as u32, m.bmHeight as u32);
    let mut bgra = dib(colour.0, w, h)?;
    if m.bmBitsPixel == 32 && bgra.chunks_exact(4).any(|p| p[3] != 0) {
        premultiply(&mut bgra);
    } else {
        let shape = dib(mask.0, w, h)?;
        for (p, s) in bgra.chunks_exact_mut(4).zip(shape.chunks_exact(4)) {
            if s[0] != 0 {
                p.fill(0);
            } else {
                p[3] = 255;
            }
        }
    }
    Some(Picture { w, h, bgra })
}
/// The caller keeps the bitmap. 32 bits; some have no alpha at all, which shows in it being zero everywhere.
pub fn from_bitmap(b: HBITMAP) -> Option<Picture> {
    let m = measure(b)?;
    let (w, h) = (m.bmWidth as u32, m.bmHeight as u32);
    let mut bgra = dib(b, w, h)?;
    if bgra.chunks_exact(4).all(|p| p[3] == 0) {
        bgra.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    } else if bgra.chunks_exact(4).any(|p| p[..3].iter().any(|c| *c > p[3])) {
        // A colour above its alpha cannot have been multiplied by it: some programs hand out bitmaps that are not.
        premultiply(&mut bgra);
    }
    Some(Picture { w, h, bgra })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreateIcon, DestroyIcon, LoadIconW, IDI_APPLICATION};

    fn blank(w: u32, h: u32) -> Picture {
        Picture { w, h, bgra: vec![0; (w * h * 4) as usize] }
    }
    fn dot(p: &mut Picture, x: u32, y: u32, c: [u8; 4]) {
        let at = ((y * p.w + x) * 4) as usize;
        p.bgra[at..at + 4].copy_from_slice(&c);
    }
    fn at(p: &Picture, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * p.w + x) * 4) as usize;
        p.bgra[at..at + 4].try_into().unwrap()
    }
    /// Every pixel tells where it came from.
    fn numbered(w: u32, h: u32) -> Picture {
        let mut p = blank(w, h);
        for y in 0..h {
            for x in 0..w {
                dot(&mut p, x, y, [x as u8, y as u8, 7, 255]);
            }
        }
        p
    }
    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("suave-picture-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn trimming_centres_in_a_square_and_leaves_the_empty_alone() {
        let mut p = blank(10, 8);
        dot(&mut p, 2, 3, [1, 1, 1, 255]);
        dot(&mut p, 5, 4, [2, 2, 2, 255]);
        dot(&mut p, 9, 0, [0, 0, 0, FAINT]);
        let t = p.trimmed();
        assert_eq!((t.w, t.h, t.bgra.len()), (4, 4, 64));
        assert_eq!(at(&t, 0, 1), [1, 1, 1, 255]);
        assert_eq!(at(&t, 3, 2), [2, 2, 2, 255]);
        assert_eq!(blank(5, 3).trimmed(), blank(5, 3));
        assert_eq!(numbered(6, 6).trimmed(), numbered(6, 6));
        let wrong = Picture { w: 9, h: 9, bgra: vec![255; 8] };
        assert_eq!(wrong.clone().trimmed(), wrong);
    }
    #[test]
    fn what_fits_is_not_touched_and_what_does_not_shrinks_in_proportion() {
        assert_eq!(fit(300, 200, 400), Some(Cut::whole(300, 200)));
        assert_eq!(fit(4000, 3000, 400), Some(Cut::whole(400, 300)));
        assert_eq!(fit(10_000, 3, 100), Some(Cut::whole(100, 1)));
        assert_eq!(fit(5, 5, 0), None);
        assert!(zeroed(u32::MAX, u32::MAX).is_none());
    }
    #[test]
    fn each_orientation_turns_the_right_way() {
        // 3 x 2: a b c / d e f, told apart by the two first bytes.
        let p = numbered(3, 2);
        let corner = |o| {
            let t = turned(p.clone(), o).unwrap();
            let c = at(&t, 0, 0);
            (t.w, t.h, c[0], c[1])
        };
        for (o, want) in [(1, (3, 2, 0, 0)), (2, (3, 2, 2, 0)), (3, (3, 2, 2, 1)), (4, (3, 2, 0, 1)), (5, (2, 3, 0, 0)), (6, (2, 3, 0, 1)), (7, (2, 3, 2, 1)), (8, (2, 3, 2, 0))] {
            assert_eq!(corner(o), want, "orientation {o}");
        }
    }
    #[test]
    fn cutting_then_turning_is_the_same_as_turning_then_cutting() {
        let file = numbered(7, 5);
        let crop = |p: &Picture, c: Cut| {
            let mut out = blank(c.cw, c.ch);
            for y in 0..c.ch {
                for x in 0..c.cw {
                    dot(&mut out, x, y, at(p, c.x + x, c.y + y));
                }
            }
            out
        };
        for o in 1..=8u16 {
            let upright = turned(file.clone(), o).unwrap();
            let want = Cut { w: upright.w, h: upright.h, x: 1, y: 2, cw: 3, ch: 2 };
            let lying = want.unturned(o);
            assert_eq!((lying.w, lying.h), (7, 5), "orientation {o}");
            assert_eq!(turned(crop(&file, lying), o).unwrap(), crop(&upright, want), "orientation {o}");
        }
    }
    #[test]
    fn a_png_comes_back_as_it_was_saved_and_shrinks_on_loading() {
        let dir = folder("png");
        let path = dir.join("p.png");
        let mut p = blank(64, 32);
        p.bgra.chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&[100, 50, 25, 255]));
        dot(&mut p, 0, 0, [64, 32, 0, 128]);
        dot(&mut p, 1, 0, [0, 0, 0, 0]);
        save(&path, &p).unwrap();
        save(&path, &p).unwrap();
        let name = path.to_str().unwrap();
        let back = load(name, 1000).unwrap();
        assert_eq!((back.w, back.h), (64, 32));
        for (a, b) in back.bgra.iter().zip(&p.bgra) {
            assert!(a.abs_diff(*b) <= 1);
        }
        let small = load(name, 16).unwrap();
        assert_eq!((small.w, small.h), (16, 8));
        assert_eq!(at(&small, 8, 4), [100, 50, 25, 255]);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(decode(&bytes, 16).unwrap(), small);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "a part was left behind");
        assert!(load(dir.join("none.png").to_str().unwrap(), 16).is_none());
        assert!(decode(b"not a picture", 16).is_none() && decode(&[], 16).is_none() && decode(&bytes[..40], 16).is_none());
        assert!(save(&path, &Picture { w: 2, h: 2, bgra: vec![0; 3] }).is_err());
        assert!(save(&dir.join("no").join("p.png"), &p).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_jpeg_is_turned_as_its_camera_noted() {
        let _com = Com::new();
        let dir = folder("jpeg");
        let path = dir.join("p.jpg");
        // Left half red, right half blue; noted as to be turned a quarter clockwise, so red ends up on top.
        let mut p = blank(64, 32);
        for (i, c) in p.bgra.chunks_exact_mut(4).enumerate() {
            c.copy_from_slice(if i % 64 < 32 { &[0, 0, 255, 255] } else { &[255, 0, 0, 255] });
        }
        unsafe {
            let f = factory().unwrap();
            let bitmap = f.CreateBitmapFromMemory(64, 32, &GUID_WICPixelFormat32bppBGRA, 256, &p.bgra).unwrap();
            let flat = f.CreateFormatConverter().unwrap();
            flat.Initialize(&bitmap, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let stream = f.CreateStream().unwrap();
            stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0).unwrap();
            let encoder = f.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()).unwrap();
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
            let (mut frame, mut options) = (None, None);
            encoder.CreateNewFrame(&mut frame, &mut options).unwrap();
            let frame = frame.unwrap();
            frame.Initialize(options.as_ref()).unwrap();
            frame.SetSize(64, 32).unwrap();
            let mut six = PROPVARIANT::default();
            (*six.Anonymous.Anonymous).vt = VT_UI2;
            (*six.Anonymous.Anonymous).Anonymous.uiVal = 6;
            frame.GetMetadataQueryWriter().unwrap().SetMetadataByName(w!("System.Photo.Orientation"), &six).unwrap();
            frame.WriteSource(&flat, std::ptr::null()).unwrap();
            frame.Commit().unwrap();
            encoder.Commit().unwrap();
        }
        for (most, w, h) in [(1000, 32, 64), (16, 8, 16)] {
            let got = load(path.to_str().unwrap(), most).unwrap();
            assert_eq!((got.w, got.h), (w, h));
            let (top, bottom) = (at(&got, w / 2, 1), at(&got, w / 2, h - 2));
            assert!(top[2] > 200 && top[0] < 60 && bottom[0] > 200 && bottom[2] < 60, "{top:?} {bottom:?}");
        }
        // The half that is asked for of the picture as it is seen.
        let lower = load_cut(path.to_str().unwrap(), |w, h| Some(Cut { w, h, x: 0, y: h / 2 + 2, cw: w, ch: h / 4 })).unwrap();
        assert_eq!((lower.w, lower.h), (32, 16));
        assert!(at(&lower, 16, 8)[0] > 200);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn icons_come_with_their_shape() {
        // An icon every Windows has; it is shared and must not be destroyed.
        let shared = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
        let p = from_icon(shared).unwrap();
        assert!(p.w >= 16 && p.w == p.h && p.bgra.chunks_exact(4).any(|c| c[3] == 255));
        assert!(p.bgra.chunks_exact(4).all(|c| c[..3].iter().all(|v| *v <= c[3])));
        // Black and white, 16 x 2 rows of 16 bits: left half kept, right half clear; lower row of pixels white.
        let keep: Vec<u8> = [0x00, 0xFF].repeat(16);
        let flip: Vec<u8> = [[0x00u8, 0x00]; 8].concat().into_iter().chain([[0xFFu8, 0x00]; 8].concat()).collect();
        let icon = unsafe { CreateIcon(None, 16, 16, 1, 1, keep.as_ptr(), flip.as_ptr()) }.unwrap();
        let p = from_icon(icon).unwrap();
        let _ = unsafe { DestroyIcon(icon) };
        assert_eq!((p.w, p.h), (16, 16));
        assert_eq!(at(&p, 0, 0), [0, 0, 0, 255]);
        assert_eq!(at(&p, 0, 15), [255, 255, 255, 255]);
        assert_eq!(at(&p, 15, 0), [0, 0, 0, 0]);
        assert!(from_icon(HICON::default()).is_none());
    }
    #[test]
    fn bitmaps_without_alpha_are_opaque_and_with_alpha_stay_as_they_are() {
        let make = |px: &[[u8; 4]; 2]| {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: 1, biHeight: -2, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let b = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.unwrap();
            unsafe { std::ptr::copy_nonoverlapping(px.as_flattened().as_ptr(), bits as *mut u8, 8) };
            let got = from_bitmap(b);
            drop(Owned(b));
            got.unwrap()
        };
        assert_eq!(make(&[[1, 2, 3, 0], [4, 5, 6, 0]]).bgra, [1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(make(&[[1, 2, 3, 9], [0, 0, 0, 0]]).bgra, [1, 2, 3, 9, 0, 0, 0, 0]);
        assert_eq!(make(&[[200, 100, 0, 128], [0, 0, 0, 255]]).bgra, [100, 50, 0, 128, 0, 0, 0, 255]);
        assert!(from_bitmap(HBITMAP::default()).is_none());
    }
}
