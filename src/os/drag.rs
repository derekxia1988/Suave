//! Our window as a place things can be dropped on, the way Windows has it for that (OLE). What is dragged is read once, as it
//! comes over the window; where it goes is decided by the shell, which says what the pointer is over. Nothing is ever moved, and
//! nothing of this is there while nothing is dragged.
use super::{hwnd, owned, text};
use crate::base::drops::{self, Allow, Kind, Thing};
use crate::win::{self, Ev};
use std::cell::{Cell, RefCell};
use windows::core::{implement, Ref, Result, PCWSTR};
use windows::Win32::Foundation::{POINT, POINTL, RECT};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MODIFIERKEYS_FLAGS, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

/// So many things at once are taken. Of more nothing is, rather than a part of them without a word.
const MOST: u32 = 100;

thread_local!(static SAID: Cell<Option<Allow>> = const { Cell::new(None) });
/// What the pointer is over, as far as the shell has seen. It is asked for dozens of times a second, so this is soon right.
pub fn say(a: Option<Allow>) {
    SAID.set(a);
}
#[cfg(any(test, feature = "tour"))]
pub fn said() -> Option<Allow> {
    SAID.get()
}

#[implement(IDropTarget)]
struct Target {
    window: isize,
    /// There is something here that can be pinned or opened.
    taken: Cell<bool>,
    /// Draws the picture of what is dragged while it is over us, as Windows does elsewhere.
    helper: RefCell<Option<IDropTargetHelper>>,
}
impl Target {
    fn new(window: isize) -> Target {
        Target { window, taken: Cell::new(false), helper: RefCell::new(None) }
    }
    /// Where this is in the window.
    fn within(&self, pt: &POINTL) -> (i32, i32) {
        let mut p = POINT { x: pt.x, y: pt.y };
        let _ = unsafe { ScreenToClient(hwnd(self.window), &mut p) };
        (p.x, p.y)
    }
    /// Says what a drop would do now, of what the source offers.
    fn answer(&self, y: i32, effect: *mut DROPEFFECT) {
        let Some(effect) = (unsafe { effect.as_mut() }) else { return };
        let allow = SAID.get().unwrap_or_else(|| {
            // Before the shell has looked: the lower half of the window is where the dock comes up.
            let mut r = RECT::default();
            let _ = unsafe { GetClientRect(hwnd(self.window), &mut r) };
            if y > r.bottom / 2 {
                Allow::Pin
            } else {
                Allow::Nothing
            }
        });
        effect.0 = drops::effect(if self.taken.get() { allow } else { Allow::Nothing }, effect.0);
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let data = data.ok()?;
        SAID.set(None);
        let things = read(data);
        self.taken.set(!things.is_empty());
        let (x, y) = self.within(pt);
        if self.taken.get() {
            win::say(Ev::Carried(things));
            win::say(Ev::Over(x, y));
        }
        self.answer(y, effect);
        let helper: Option<IDropTargetHelper> = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
        if let (Some(h), Some(effect)) = (&helper, unsafe { effect.as_ref() }) {
            let _ = unsafe { h.DragEnter(hwnd(self.window), data, &POINT { x: pt.x, y: pt.y }, *effect) };
        }
        *self.helper.borrow_mut() = helper;
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let (x, y) = self.within(pt);
        if self.taken.get() {
            win::say(Ev::Over(x, y));
        }
        self.answer(y, effect);
        if let (Some(h), Some(effect)) = (self.helper.borrow().as_ref(), unsafe { effect.as_ref() }) {
            let _ = unsafe { h.DragOver(&POINT { x: pt.x, y: pt.y }, *effect) };
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if self.taken.replace(false) {
            win::say(Ev::Out);
        }
        SAID.set(None);
        if let Some(h) = self.helper.borrow_mut().take() {
            let _ = unsafe { h.DragLeave() };
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let (x, y) = self.within(pt);
        self.answer(y, effect);
        if self.taken.replace(false) {
            win::say(Ev::Dropped(x, y));
        }
        SAID.set(None);
        if let (Some(h), Some(data), Some(effect)) = (self.helper.borrow_mut().take(), data.as_ref(), unsafe { effect.as_ref() }) {
            let _ = unsafe { h.Drop(data, &POINT { x: pt.x, y: pt.y }, *effect) };
        }
        Ok(())
    }
}

/// Let things be dropped on this window of ours. On its own thread, after `OleInitialize`.
pub fn accept(window: isize) {
    let target: IDropTarget = Target::new(window).into();
    let _ = unsafe { RegisterDragDrop(hwnd(window), &target) };
}
pub fn refuse(window: isize) {
    let _ = unsafe { RevokeDragDrop(hwnd(window)) };
}

// ---- what is in the hand

fn format(name: PCWSTR) -> u16 {
    unsafe { RegisterClipboardFormatW(name) as u16 }
}
fn asked(cf: u16) -> FORMATETC {
    FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
/// The bytes the source gives in this format, no more than it has.
fn bytes(data: &IDataObject, cf: u16) -> Option<Vec<u8>> {
    let mut m = unsafe { data.GetData(&asked(cf)) }.ok()?;
    // A source that answers with something else than was asked for is not taken at its word.
    let got = (m.tymed == TYMED_HGLOBAL.0 as u32).then(|| unsafe {
        let h = m.u.hGlobal;
        let (at, n) = (GlobalLock(h) as *const u8, GlobalSize(h).min(64 << 10));
        let got = (!at.is_null()).then(|| std::slice::from_raw_parts(at, n).to_vec());
        let _ = GlobalUnlock(h);
        got
    });
    unsafe { ReleaseStgMedium(&mut m) };
    got.flatten()
}
/// An address dragged from a browser, and the title of its page.
fn link(data: &IDataObject) -> Option<Thing> {
    let wide = |b: &[u8]| text(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    let url = match bytes(data, format(CFSTR_INETURLW)) {
        Some(b) => wide(&b),
        None => bytes(data, format(CFSTR_INETURLA)).map(|b| String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default()).into_owned())?,
    };
    // The title comes as the name of the file the browser would make of it: a count, and then what is known of each.
    let name = bytes(data, format(CFSTR_FILEDESCRIPTORW)).and_then(|b| {
        let at = 4 + std::mem::offset_of!(FILEDESCRIPTORW, cFileName);
        b.get(at..(at + 520).min(b.len())).map(wide)
    });
    drops::web_link(&url).then(|| Thing { name: name.unwrap_or_default(), id: url, kind: Kind::Link })
}
/// Files, folders and entries of the shell, such as an app out of a Start menu.
fn items(data: &IDataObject) -> Vec<Thing> {
    let Ok(all) = (unsafe { SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) }) else { return vec![] };
    let count = unsafe { all.GetCount() }.ok().filter(|n| *n <= MOST).unwrap_or(0);
    let apps: Option<IShellItem> = unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }.ok();
    let one = |n: u32| {
        let item = unsafe { all.GetItemAt(n) }.ok()?;
        let label = |kind| unsafe { item.GetDisplayName(kind) }.map(owned).unwrap_or_default();
        // A file that holds others, such as a zip, is a file.
        let is = unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }.unwrap_or_default();
        let folder = is.contains(SFGAO_FOLDER) && !is.contains(SFGAO_STREAM);
        // In the folder of all apps an item is known by its app id, and nothing else says that it came from there.
        let app = apps.as_ref().is_some_and(|a| unsafe { item.GetParent().and_then(|p| p.Compare(a, SICHINT_CANONICAL.0 as u32)) }.is_ok_and(|order| order == 0));
        let name = if app { SIGDN_PARENTRELATIVEPARSING } else { SIGDN_DESKTOPABSOLUTEPARSING };
        drops::thing(&label(name), &label(SIGDN_FILESYSPATH), folder, app, &label(SIGDN_NORMALDISPLAY))
    };
    (0..count).filter_map(one).collect()
}
fn read(data: &IDataObject) -> Vec<Thing> {
    let has = |cf: u16| unsafe { data.QueryGetData(&asked(cf)) }.0 == 0;
    if !has(CF_HDROP.0) && !has(format(CFSTR_SHELLIDLIST)) {
        return link(data).into_iter().collect();
    }
    let all = items(data);
    // Some browsers hand over a file they made for the moment along with the address: the address is what is meant.
    let passing = std::env::temp_dir().to_string_lossy().to_lowercase();
    if !all.is_empty() && all.iter().all(|t| t.id.to_lowercase().starts_with(&passing)) {
        if let Some(link) = link(data) {
            return vec![link];
        }
    }
    all
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::super::id;
    use super::*;
    use std::path::Path;
    use windows::core::{w, Interface, HSTRING};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoTaskMemFree, IPersistFile, STGMEDIUM};
    use windows::Win32::System::Memory::{GlobalAlloc, GMEM_MOVEABLE};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;

    fn ole() {
        let _ = unsafe { OleInitialize(None) };
    }
    /// What Explorer hands over when these are dragged.
    fn dragged(paths: &[&Path]) -> IDataObject {
        let lists: Vec<*const ITEMIDLIST> = paths
            .iter()
            .map(|p| {
                let mut list = std::ptr::null_mut();
                unsafe { SHParseDisplayName(&HSTRING::from(*p), None, &mut list, 0, None) }.unwrap();
                list as *const _
            })
            .collect();
        let all = unsafe { SHCreateShellItemArrayFromIDLists(&lists) }.unwrap();
        let data = unsafe { all.BindToHandler(None, &BHID_DataObject) }.unwrap();
        lists.iter().for_each(|l| unsafe { CoTaskMemFree(Some(*l as _)) });
        data
    }
    /// A data object with only what is put into it, as a browser has.
    fn plain(all: &[(PCWSTR, Vec<u8>)]) -> IDataObject {
        let data: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }.unwrap();
        for (name, bytes) in all {
            unsafe {
                let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(h) as *mut u8, bytes.len());
                let _ = GlobalUnlock(h);
                let mut m = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() };
                m.u.hGlobal = h;
                data.SetData(&asked(format(*name)), &m, true).unwrap();
            }
        }
        data
    }
    fn heard() -> Vec<Ev> {
        std::iter::from_fn(win::next).collect()
    }
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }
    /// As OLE calls it, with everything a source can offer but a move alone.
    fn enter(t: &IDropTarget, data: &IDataObject) -> u32 {
        let mut effect = DROPEFFECT(drops::COPY | drops::MOVE | drops::LINK);
        unsafe { t.DragEnter(data, MODIFIERKEYS_FLAGS(1), POINTL { x: 10, y: 20 }, &mut effect) }.unwrap();
        effect.0
    }
    fn over(t: &IDropTarget, offered: u32) -> u32 {
        let mut effect = DROPEFFECT(offered);
        unsafe { t.DragOver(MODIFIERKEYS_FLAGS(1), POINTL { x: 30, y: 40 }, &mut effect) }.unwrap();
        effect.0
    }
    fn drop_on(t: &IDropTarget, data: &IDataObject) -> u32 {
        let mut effect = DROPEFFECT(drops::COPY | drops::MOVE | drops::LINK);
        unsafe { t.Drop(data, MODIFIERKEYS_FLAGS(0), POINTL { x: 30, y: 40 }, &mut effect) }.unwrap();
        effect.0
    }

    #[test]
    fn files_folders_and_shortcuts_are_read_as_they_come_and_left_where_they_are() {
        ole();
        let dir = std::env::temp_dir().join(format!("suave-test-drag-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("A folder.v2")).unwrap();
        let (note, program, short, zip) = (dir.join("a note.txt"), dir.join("tool.exe"), dir.join("Short cut.lnk"), dir.join("packed.zip"));
        std::fs::write(&note, "x").unwrap();
        std::fs::write(&program, "MZ").unwrap();
        // An empty zip: the shell takes it for a folder, we do not.
        std::fs::write(&zip, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(note.as_path())).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(short.as_path()), true).unwrap();
        }
        let folder = dir.join("A folder.v2");
        let data = dragged(&[&note, &program, &short, &folder, &zip]);
        let target: IDropTarget = Target::new(0).into();
        heard();
        say(None);
        enter(&target, &data);
        let events = heard();
        let Some(Ev::Carried(things)) = events.first() else { panic!("{events:?}") };
        let got: Vec<(String, Kind)> = things.iter().map(|t| (t.id.to_lowercase(), t.kind)).collect();
        // The shell says the long names, also where the folder for passing things is known by a short one.
        let want = |p: &Path, k| (p.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_lowercase(), k);
        assert_eq!(got, [want(&note, Kind::File), want(&program, Kind::Program), want(&short, Kind::Shortcut), want(&folder, Kind::Folder), want(&zip, Kind::File)]);
        assert!(things.iter().all(|t| !t.name.is_empty()));
        // What the shell says decides, and never a move.
        for (allow, effect) in [(Allow::Pin, drops::LINK), (Allow::Open, drops::COPY), (Allow::Nothing, drops::NONE)] {
            say(Some(allow));
            assert_eq!(over(&target, drops::COPY | drops::MOVE | drops::LINK), effect);
            assert_eq!(over(&target, drops::MOVE), drops::NONE);
        }
        say(Some(Allow::Pin));
        assert_eq!(drop_on(&target, &data), drops::LINK);
        assert!(matches!(heard().last(), Some(Ev::Dropped(30, 40))));
        // Of more things than are taken nothing is, rather than a part of them without a word.
        say(None);
        heard();
        assert_eq!(enter(&target, &dragged(&vec![note.as_path(); MOST as usize + 1])), drops::NONE);
        assert!(heard().is_empty());
        // Everything lies where it lay.
        for p in [&note, &program, &short, &zip, &folder] {
            assert!(p.exists(), "{p:?}");
        }
        // Gone out again, it is gone.
        say(None);
        enter(&target, &data);
        unsafe { target.DragLeave() }.unwrap();
        assert!(matches!(heard().last(), Some(Ev::Out)));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_link_from_a_browser_is_read_and_text_is_not_taken() {
        ole();
        let target: IDropTarget = Target::new(0).into();
        let mut list = vec![1, 0, 0, 0];
        list.resize(4 + std::mem::size_of::<FILEDESCRIPTORW>(), 0);
        let title = wide("A page.url");
        list[4 + std::mem::offset_of!(FILEDESCRIPTORW, cFileName)..][..title.len()].copy_from_slice(&title);
        let data = plain(&[(CFSTR_INETURLW, wide("https://example.org/a?b=1")), (CFSTR_FILEDESCRIPTORW, list)]);
        heard();
        say(None);
        enter(&target, &data);
        assert_eq!(heard().first(), Some(&Ev::Carried(vec![Thing { id: "https://example.org/a?b=1".into(), kind: Kind::Link, name: "A page.url".into() }])));
        unsafe { target.DragLeave() }.unwrap();
        heard();
        // Only the old form of it.
        say(None);
        enter(&target, &plain(&[(CFSTR_INETURLA, b"http://example.org/\0junk".to_vec())]));
        assert!(matches!(heard().first(), Some(Ev::Carried(t)) if t[0].id == "http://example.org/"));
        unsafe { target.DragLeave() }.unwrap();
        heard();
        for no in [vec![(CFSTR_INETURLW, wide("javascript:alert(1)"))], vec![(w!("Some.Other.Format"), vec![1, 2, 3])]] {
            say(None);
            assert_eq!(enter(&target, &plain(&no)), drops::NONE);
            say(Some(Allow::Pin));
            assert_eq!(over(&target, drops::LINK), drops::NONE);
            assert!(heard().is_empty());
        }
    }
    #[test]
    fn an_app_out_of_the_folder_of_all_apps_is_an_app() {
        ole();
        unsafe {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).unwrap();
            let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).unwrap();
            let mut one = [None];
            // A computer without any app is not to be had, but nothing is lost if it were.
            let Some(item) = all.Next(&mut one, None).ok().and(one[0].take()) else { return };
            let list = SHGetIDListFromObject(&item).unwrap();
            let all = SHCreateShellItemArrayFromIDLists(&[list as *const _]).unwrap();
            let data: IDataObject = all.BindToHandler(None, &BHID_DataObject).unwrap();
            CoTaskMemFree(Some(list as _));
            let things = read(&data);
            assert!(things.len() == 1 && things[0].kind == Kind::App && !things[0].id.starts_with("::"), "{things:?}");
        }
    }
    #[test]
    fn a_window_takes_drops_until_it_says_no() {
        ole();
        use windows::Win32::UI::WindowsAndMessaging::*;
        let w = unsafe { CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 10, 10, Some(HWND_MESSAGE), None, None, None) }.unwrap();
        accept(id(w));
        let target: IDropTarget = Target::new(id(w)).into();
        // Taken: a second one is refused. Given back: there is room again.
        assert!(unsafe { RegisterDragDrop(w, &target) }.is_err());
        refuse(id(w));
        assert!(unsafe { RegisterDragDrop(w, &target) }.is_ok());
        refuse(id(w));
        let _ = unsafe { DestroyWindow(HWND(w.0)) };
    }
}
