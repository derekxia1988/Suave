//! What Quick Look shows of a file: what is known of it at once, and then its picture or its first lines. All of it on a thread of
//! its own and within a time, for a picture may come from a server, and the makers of the small pictures of Windows are other
//! people's programs. A file that lies only in the cloud is not opened: that would fetch it.
use super::downloads;
use super::picture::{self, Com, Picture};
use crate::base::glance::words;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::{FILETIME, SIZE};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Storage::FileSystem::{FileTimeToLocalFileTime, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHGetFileInfoW, SHFILEINFOW, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
};

/// So long a picture or the lines of a file are waited for.
const PATIENCE: Duration = Duration::from_secs(4);
/// After so long somebody should see that something is on its way.
const SOON: Duration = Duration::from_millis(300);
/// Of a file of words only so much is read.
const READ: u64 = 32 << 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub path: String,
    pub name: String,
    /// As Windows calls files of this ending, such as "Text Document".
    pub kind: String,
    pub size: u64,
    /// When it was last written, as the clock on the wall counted it then. 0: not known.
    pub at: i64,
    pub cloud: bool,
    pub folder: bool,
    /// It is not there, or cannot be asked about.
    pub missing: bool,
}

#[derive(Debug)]
pub enum Content {
    /// Still to come.
    Waiting,
    /// The same, and it takes its time: its icon stands there until then.
    Slow,
    /// Only the icon.
    Nothing,
    Picture(Picture),
    Words(Vec<String>),
}
#[derive(Debug)]
pub struct Look {
    pub about: About,
    pub content: Content,
}

/// What Windows calls a file of this name. No file is looked at.
fn kind_of(name: &str, folder: bool) -> String {
    if folder {
        return "Folder".into();
    }
    let _com = Com::new();
    let mut i = SHFILEINFOW::default();
    let done = unsafe { SHGetFileInfoW(&HSTRING::from(name), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
    let said = super::text(&i.szTypeName);
    if done == 0 || said.is_empty() {
        "File".into()
    } else {
        said
    }
}
/// Windows counts from 1601 in ten millionths of a second, in Greenwich.
fn wall_clock(written: u64) -> i64 {
    let utc = FILETIME { dwLowDateTime: written as u32, dwHighDateTime: (written >> 32) as u32 };
    let mut local = FILETIME::default();
    if written == 0 || unsafe { FileTimeToLocalFileTime(&utc, &mut local) }.is_err() {
        return 0;
    }
    (((local.dwHighDateTime as u64) << 32 | local.dwLowDateTime as u64) / 10_000_000) as i64 - 11_644_473_600
}

/// What the file says of itself, without opening it.
pub fn about(path: &str) -> About {
    let name = path.trim_end_matches('\\').rsplit(['\\', '/']).next().unwrap_or(path).to_owned();
    let Ok(m) = std::fs::metadata(path) else {
        return About { path: path.into(), kind: kind_of(&name, false), name, missing: true, ..Default::default() };
    };
    let folder = m.is_dir();
    About {
        path: path.into(),
        kind: kind_of(&name, folder),
        name,
        size: m.len(),
        at: wall_clock(m.last_write_time()),
        cloud: downloads::away(m.file_attributes()),
        folder,
        missing: false,
    }
}

/// The small picture Windows has of this file, or has one made, as large as `px`.
fn thumbnail(path: &str, px: i32) -> Option<Picture> {
    let _com = Com::new();
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let b = item.GetImage(SIZE { cx: px, cy: px }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let p = picture::from_bitmap(b);
        let _ = DeleteObject(b.into());
        p
    }
}
/// The first lines of a file that holds words.
fn first_lines(path: &str) -> Option<Vec<String>> {
    let f = std::fs::File::open(path).ok()?;
    let mut bytes = vec![];
    f.take(READ + 1).read_to_end(&mut bytes).ok()?;
    let cut = bytes.len() as u64 > READ;
    bytes.truncate(READ as usize);
    words(&bytes, cut)
}
/// What is in the file, as far as it can be shown, on this thread and for as long as it takes.
fn read(about: &About, px: u32) -> Content {
    if about.missing || about.cloud || about.folder {
        return Content::Nothing;
    }
    if downloads::is_picture(&about.name) {
        if let Some(p) = picture::load(&about.path, px) {
            return Content::Picture(p);
        }
    } else if let Some(lines) = first_lines(&about.path) {
        return Content::Words(lines);
    }
    // The first page of a document, or a moment of a film.
    thumbnail(&about.path, px as i32).map_or(Content::Nothing, Content::Picture)
}
/// The file that is to be seen now. Whoever holds an arrow down goes past many, and those are not read.
static WANTED: Mutex<String> = Mutex::new(String::new());
pub fn want(path: &str) {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = path.to_owned();
}
fn wanted(path: &str) -> bool {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) == path
}
/// The same, but not for longer than a moment: whoever does not answer is left behind. `slow` is called if it is not there soon.
pub fn content(about: &About, px: u32, slow: impl FnOnce()) -> Content {
    if !wanted(&about.path) {
        return Content::Nothing;
    }
    let (say, answer) = channel();
    let about = about.clone();
    super::spawn("glance", move || _ = say.send(read(&about, px)));
    answer
        .recv_timeout(SOON)
        .or_else(|_| {
            slow();
            answer.recv_timeout(PATIENCE - SOON)
        })
        .unwrap_or(Content::Nothing)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    /// Which file is wanted is one word for all.
    static ONE: Mutex<()> = Mutex::new(());
    /// As somebody sees it who has asked for it.
    fn seen(about: &About) -> Content {
        want(&about.path);
        content(about, 256, || {})
    }

    #[test]
    fn a_file_is_told_of_and_shown() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let at = std::env::temp_dir().join(format!("suave-glance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        let path = |n: &str| at.join(n).to_string_lossy().into_owned();
        std::fs::write(at.join("notes.txt"), "bread\nbutter\n").unwrap();
        std::fs::write(at.join("data.bin"), [0u8, 1, 2, 3]).unwrap();
        let a = about(&path("notes.txt"));
        assert_eq!((a.name.as_str(), a.size, a.cloud, a.folder, a.missing), ("notes.txt", 13, false, false, false));
        assert!(!a.kind.is_empty() && a.at > 1_600_000_000, "{a:?}");
        assert!(matches!(seen(&a), Content::Words(l) if l == ["bread", "butter"]));
        assert!(matches!(seen(&about(&path("data.bin"))), Content::Nothing));
        // Neither a folder, nor what is not there, nor what lies only in the cloud is opened.
        assert!(about(&at.to_string_lossy()).folder && about(&path("gone.txt")).missing);
        assert!(matches!(seen(&About { cloud: true, ..a }), Content::Nothing));
        let p = Picture { w: 8, h: 4, bgra: vec![200; 128] };
        picture::save(&at.join("small.png"), &p).unwrap();
        assert!(matches!(seen(&about(&path("small.png"))), Content::Picture(q) if (q.w, q.h) == (8, 4)));
        let _ = std::fs::remove_dir_all(&at);
    }
    #[test]
    fn a_file_that_somebody_has_gone_past_is_not_read() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("suave-test-past-{}.txt", std::process::id()));
        std::fs::write(&file, "bread").unwrap();
        let a = about(&file.to_string_lossy());
        want("another");
        assert!(matches!(content(&a, 256, || panic!("nobody waits for it")), Content::Nothing));
        assert!(matches!(seen(&a), Content::Words(_)));
        std::fs::remove_file(file).unwrap();
    }
    /// How long each file of the folder in SUAVE_SLOW takes to answer, by its ending and size, never by its name.
    #[test]
    #[ignore = "for measuring by hand"]
    fn how_long_files_take() {
        let Some(at) = std::env::var_os("SUAVE_SLOW") else { return };
        let mut all: Vec<_> = std::fs::read_dir(at).unwrap().flatten().filter(|e| e.path().is_file()).collect();
        all.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
        for e in all.into_iter().take(24) {
            let path = e.path().to_string_lossy().into_owned();
            let ending = path.rsplit('.').next().unwrap_or_default().to_owned();
            let time = |f: &mut dyn FnMut()| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_millis()
            };
            let mut a = About::default();
            let told = time(&mut || a = about(&path));
            let lines = time(&mut || _ = first_lines(&path));
            let load = time(&mut || _ = downloads::is_picture(&a.name).then(|| picture::load(&path, 640)));
            let mut there = false;
            let thumb = time(&mut || there = thumbnail(&path, 640).is_some());
            let icon = time(&mut || _ = crate::os::apps::icon(&path, 96));
            println!("{ending:6} {:6} MB  about {told:5}  read {lines:5}  decode {load:5}  thumbnail {thumb:5} {there:5}  icon {icon:5}  ms", a.size >> 20);
        }
    }
}
