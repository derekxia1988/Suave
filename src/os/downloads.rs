//! The newest files of the Downloads folder, and small pictures of those that are pictures. All of it is read from the disk, so
//! none of it on the thread that draws. A file that lies only in the cloud is never opened: that would fetch it.
use super::picture::{self, Picture};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, SHGetKnownFolderPath, SHParseDisplayName, ShellExecuteExW, KF_FLAG_DONT_VERIFY, SEE_MASK_IDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// No more than these are shown.
pub const MOST: usize = 12;
/// A picture that is larger than this is shown by the icon of its kind.
const LARGEST: u64 = 64 << 20;

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const DIRECTORY: u32 = 0x10;
/// Offline, or to be fetched when it is opened or read: what keeps files in the cloud says one of these.
const AWAY: u32 = 0x1000 | 0x40000 | 0x40_0000;

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub path: String,
    /// When it came here or was last written, whichever is later, as Windows counts it.
    pub at: u64,
    pub size: u64,
    /// Only its name is here.
    pub cloud: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub folder: String,
    /// The newest first.
    pub files: Vec<File>,
    /// The folder could not be read.
    pub missing: bool,
}

/// The folder of the downloads, wherever it has been moved to.
pub fn folder() -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None) }.ok().map(|p| super::owned(p).into())
}

/// Open exactly this file or folder, as a double click in Explorer does: by its name alone Windows would also look for a program
/// of that name with `.exe` or another ending. What Windows asks or warns of, it asks here too. Not on the thread that draws.
pub fn open(path: &str) {
    crate::os::apps::refresh_variables();
    let Some(folder) = Path::new(path).parent() else { return };
    let folder = HSTRING::from(folder.as_os_str());
    let mut list = std::ptr::null_mut();
    if unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut list, 0, None) }.is_err() || list.is_null() {
        return;
    }
    let mut how = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_IDLIST | SEE_MASK_NOASYNC,
        lpDirectory: PCWSTR(folder.as_ptr()),
        lpIDList: list as _,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // Nothing to do if Windows says no: it has said why itself.
    let _ = unsafe { ShellExecuteExW(&mut how) };
    unsafe { CoTaskMemFree(Some(list as _)) };
}

/// Still on its way, or a note some program keeps beside a file it has open.
fn unfinished(name: &str) -> bool {
    const ENDINGS: [&str; 5] = [".crdownload", ".part", ".tmp", ".partial", ".opdownload"];
    let name = name.to_lowercase();
    ENDINGS.iter().any(|e| name.ends_with(e)) || name.starts_with("~$") || name == "desktop.ini"
}
/// Do these attributes say that the file lies only in the cloud, or otherwise not here?
pub fn away(attributes: u32) -> bool {
    attributes & AWAY != 0
}
/// Is this one to be shown? `attributes`: as Windows has them.
fn listed(name: &str, attributes: u32) -> bool {
    attributes & (HIDDEN | SYSTEM | DIRECTORY) == 0 && !unfinished(name)
}
/// The newest, and of those that came at once by their names.
fn newest(mut all: Vec<File>, most: usize) -> Vec<File> {
    all.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.name.cmp(&b.name)));
    all.truncate(most);
    all
}

/// What is newest in this folder.
pub fn list(folder: &Path) -> Listing {
    let mut listing = Listing { folder: folder.to_string_lossy().into_owned(), ..Default::default() };
    let Ok(entries) = std::fs::read_dir(folder) else {
        listing.missing = true;
        return listing;
    };
    let mut all = vec![];
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // What the folder itself says of it: the file is not touched.
        let Ok(about) = entry.metadata() else { continue };
        let attributes = about.file_attributes();
        if !listed(&name, attributes) {
            continue;
        }
        let at = about.creation_time().max(about.last_write_time());
        all.push(File { name, path: entry.path().to_string_lossy().into_owned(), at, size: about.file_size(), cloud: away(attributes) });
        // A folder may hold many thousands.
        if all.len() >= 16 * MOST {
            all = newest(all, MOST);
        }
    }
    listing.files = newest(all, MOST);
    listing
}

fn ending(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}
/// Is its content a picture that we can show small?
pub fn is_picture(name: &str) -> bool {
    matches!(ending(name).as_str(), "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "heif" | "avif")
}
/// May it be opened for its picture?
pub fn has_thumb(file: &File) -> bool {
    is_picture(&file.name) && !file.cloud && file.size > 0 && file.size <= LARGEST
}
/// Its picture, no longer than `px` on its longer side.
pub fn thumb(file: &File, px: u32) -> Option<Picture> {
    has_thumb(file).then(|| picture::load(&file.path, px)).flatten()
}
/// Under what the icon of its kind is asked for, which needs nothing of the file but the end of its name.
pub fn kind(name: &str) -> String {
    format!("\u{3}kind.{}", ending(name))
}
/// Under what the icon of this file is asked for: its own, or that of its kind if asking for its own would fetch it.
pub fn icon_of(file: &File) -> String {
    if file.cloud {
        kind(&file.name)
    } else {
        file.path.clone()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn file(name: &str, at: u64) -> File {
        File { name: name.into(), path: format!(r"C:\Nobody\{name}"), at, size: 10, cloud: false }
    }
    #[test]
    fn what_is_not_finished_or_hidden_is_left_out() {
        for name in ["a.crdownload", "Setup.EXE.CRDOWNLOAD", "b.part", "c.tmp", "d.partial", "e.opdownload", "~$letter.docx", "Desktop.ini"] {
            assert!(!listed(name, 0x20), "{name}");
        }
        for (name, attributes) in [("x", HIDDEN), ("y", SYSTEM), ("z", DIRECTORY), ("w", HIDDEN | 0x20)] {
            assert!(!listed(name, attributes), "{name}");
        }
        for name in ["report.pdf", "part", "tmp.txt", "a.crdownload.zip", "~draft.txt"] {
            assert!(listed(name, 0x20) && listed(name, 0x1000 | 0x400000), "{name}");
        }
    }
    #[test]
    fn the_newest_come_first_and_no_more_than_asked() {
        let all = vec![file("old", 1), file("b", 5), file("new", 9), file("a", 5)];
        assert_eq!(newest(all.clone(), 3).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["new", "a", "b"]);
        assert_eq!(newest(all, 12).len(), 4);
    }
    #[test]
    fn pictures_are_known_by_their_ending_and_cloud_files_are_not_opened() {
        assert!(is_picture("A.PNG") && is_picture("holiday.jpeg") && !is_picture("png") && !is_picture("a.png.zip"));
        assert!(has_thumb(&file("a.png", 1)));
        assert!(!has_thumb(&File { cloud: true, ..file("a.png", 1) }));
        assert!(!has_thumb(&File { size: LARGEST + 1, ..file("a.png", 1) }));
        assert!(thumb(&File { cloud: true, ..file("a.png", 1) }, 64).is_none());
        assert_eq!(icon_of(&file("Report.PDF", 1)), r"C:\Nobody\Report.PDF");
        assert_eq!(icon_of(&File { cloud: true, ..file("Report.PDF", 1) }), "\u{3}kind.pdf");
        assert_eq!(kind("README"), "\u{3}kind.");
    }
    #[test]
    fn a_folder_is_read_as_it_is() {
        let at = std::env::temp_dir().join(format!("suave-downloads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        assert!(list(&at).missing && list(&at).files.is_empty());
        std::fs::create_dir_all(at.join("a folder")).unwrap();
        assert!(!list(&at).missing && list(&at).files.is_empty());
        for n in 0..(16 * MOST + 5) {
            std::fs::write(at.join(format!("file {n:03}.txt")), "x").unwrap();
        }
        std::fs::write(at.join("half.crdownload"), "x").unwrap();
        // The one written last, a moment later than all the others.
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(at.join("newest.txt"), "hello").unwrap();
        let l = list(&at);
        assert_eq!((l.files.len(), l.files[0].name.as_str(), l.files[0].size, l.files[0].cloud), (MOST, "newest.txt", 5, false));
        assert!(l.files.iter().all(|f| f.name != "half.crdownload" && f.name != "a folder"));
        let _ = std::fs::remove_dir_all(&at);
    }
}
