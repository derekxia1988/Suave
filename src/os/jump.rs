//! The files an app had open lately, as Windows keeps them for the list on its taskbar button. Asked only the documented way; what a
//! program writes into that list itself, its tasks, cannot be read back by any documented way, so it is not shown.
use super::{open, owned, text};
use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jump {
    pub name: String,
    /// The file or address, or the program of a link.
    pub target: String,
    /// Only a link has any.
    pub arguments: String,
}

fn link(l: &IShellLinkW) -> Jump {
    let (mut path, mut arguments, mut about) = ([0u16; 1024], [0u16; 1024], [0u16; 260]);
    unsafe {
        let _ = l.GetPath(&mut path, std::ptr::null_mut(), 0);
        let _ = l.GetArguments(&mut arguments);
        let _ = l.GetDescription(&mut about);
    }
    let title = l.cast::<IPropertyStore>().and_then(|s| unsafe { s.GetValue(&PKEY_Title) }).map(|v| if v.is_empty() { String::new() } else { v.to_string() });
    let target = text(&path);
    let name = title.ok().filter(|t| !t.is_empty()).unwrap_or_else(|| if about[0] != 0 { text(&about) } else { super::stem(&target) });
    Jump { name, target, arguments: text(&arguments) }
}
fn item(i: &IShellItem) -> Jump {
    let label = |kind| unsafe { i.GetDisplayName(kind) }.map(owned).unwrap_or_default();
    let target = Some(label(SIGDN_FILESYSPATH)).filter(|p| !p.is_empty()).unwrap_or_else(|| label(SIGDN_URL));
    Jump { name: label(SIGDN_NORMALDISPLAY), target, arguments: String::new() }
}
fn asked(app: &str, most: u32) -> Result<Vec<Jump>> {
    unsafe {
        let lists: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
        lists.SetAppID(&HSTRING::from(app))?;
        let all: IObjectArray = lists.GetList(ADLT_RECENT, most)?;
        let mut found = vec![];
        for n in 0..all.GetCount()?.min(most) {
            if let Ok(i) = all.GetAt::<IShellItem>(n) {
                found.push(item(&i));
            } else if let Ok(l) = all.GetAt::<IShellLinkW>(n) {
                found.push(link(&l));
            }
        }
        found.retain(|j| !j.name.is_empty() && !j.target.is_empty());
        Ok(found)
    }
}
/// The newest first. Reads from the disk: never on the thread that draws.
pub fn recent(app: &str, most: u32) -> Vec<Jump> {
    asked(app, most).unwrap_or_default()
}

fn run(program: &str, arguments: &str) {
    super::apps::refresh_variables();
    unsafe { ShellExecuteW(None, None, &HSTRING::from(program), &HSTRING::from(arguments), PCWSTR::null(), SW_SHOWNORMAL) };
}
/// What to run with what, where it is a program that is run: a link says it itself, a file goes to the program of the app.
fn line(exe: Option<&str>, jump: &Jump) -> Option<(String, String)> {
    if !jump.arguments.is_empty() {
        return Some((jump.target.clone(), jump.arguments.clone()));
    }
    Some((exe?.to_string(), word(&jump.target)))
}
/// A target as one word of a command line.
fn word(target: &str) -> String {
    // No name of a file has a quotation mark in it, so this cannot become more than one word.
    let t = target.replace('"', "");
    // A backslash before the closing mark would make that a part of the word, as for "D:\": those at the end are written twice.
    let slashes = t.len() - t.trim_end_matches('\\').len();
    format!("\"{t}{}\"", "\\".repeat(slashes))
}
/// Open it with the app it was taken from: by its program, or as Windows hands a file to an app from the Store.
pub fn start(app: &str, exe: Option<&str>, jump: &Jump) {
    super::window::allow();
    if let Some((program, arguments)) = line(exe, jump) {
        return run(&program, &arguments);
    }
    let handed = || -> Result<()> {
        unsafe {
            let file: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(jump.target.as_str()), None)?;
            let files: IShellItemArray = SHCreateShellItemArrayFromShellItem(&file)?;
            let to: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
            to.ActivateForFile(&HSTRING::from(app), &files, w!("open"))?;
            Ok(())
        }
    };
    if handed().is_err() {
        open(&jump.target);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn asking_about_nobody_is_no_harm() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        assert_eq!(recent("Suave.Nobody.Has.This.Id", 6), []);
        assert_eq!(recent("", 6), []);
    }
    /// As programs take their command line apart.
    fn taken(line: &str) -> Vec<String> {
        use windows::Win32::UI::Shell::CommandLineToArgvW;
        let mut n = 0;
        unsafe {
            let all = CommandLineToArgvW(&HSTRING::from(format!("x.exe {line}")), &mut n);
            assert!(!all.is_null());
            let words = std::slice::from_raw_parts(all, n as usize).iter().skip(1).map(|w| w.to_string().expect("a word")).collect();
            windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(all as _)));
            words
        }
    }
    #[test]
    fn a_target_arrives_as_the_one_word_it_is() {
        for t in [r"C:\a b\c.txt", r"D:\", r"C:\folder\", r"\\server\share\\", "https://a.b/?q=1&x=%20", "a b c"] {
            assert_eq!(taken(&word(t)), [t], "{t}");
        }
        // A mark cannot be in a name; whoever writes one anyway gets no second word out of it.
        assert_eq!(taken(&word(r#"a" --evil "b"#)), ["a --evil b"]);
        assert_eq!(taken(&word(r#"C:\x\" --evil"#)), [r"C:\x\ --evil"]);
    }
    #[test]
    fn a_link_is_run_as_it_says_and_a_file_by_the_app() {
        let file = Jump { name: "n".into(), target: r"C:\f.txt".into(), arguments: String::new() };
        let link = Jump { arguments: "-new".into(), ..file.clone() };
        assert_eq!(line(Some("app.exe"), &file), Some(("app.exe".into(), r#""C:\f.txt""#.into())));
        assert_eq!(line(Some("app.exe"), &link), Some((r"C:\f.txt".into(), "-new".into())));
        assert_eq!(line(None, &link), Some((r"C:\f.txt".into(), "-new".into())));
        assert_eq!(line(None, &file), None);
    }
    /// A link made here, never saved and never run.
    #[test]
    fn a_link_is_called_by_its_title_else_by_what_it_says_of_itself_else_by_its_program() {
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
        let made = |about: &str| -> IShellLinkW {
            unsafe {
                let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).expect("a link");
                l.SetPath(&HSTRING::from(std::env::current_exe().expect("me").as_path())).expect("path");
                l.SetArguments(w!("-a -b")).expect("arguments");
                l.SetDescription(&HSTRING::from(about)).expect("description");
                l
            }
        };
        let me = super::super::stem(&std::env::current_exe().expect("me").to_string_lossy());
        let one = link(&made(""));
        assert_eq!((one.name.as_str(), one.arguments.as_str()), (me.as_str(), "-a -b"));
        assert!(one.target.ends_with(".exe"));
        assert_eq!(link(&made("Does things")).name, "Does things");
        let l = made("Does things");
        let store: IPropertyStore = l.cast().expect("properties");
        let title = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from("New window");
        unsafe { store.SetValue(&PKEY_Title, &title) }.expect("title");
        assert_eq!(link(&l).name, "New window");
    }
    #[test]
    fn a_file_is_called_as_windows_shows_it() {
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
        let folder = std::env::temp_dir().join(format!("Suave.Test.jump.{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let path = folder.join("a note.suave-test");
        std::fs::write(&path, "x").expect("file");
        let found: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_path()), None) }.expect("item");
        let one = item(&found);
        // With or without its ending, as the user has set Explorer.
        assert!(one.name.starts_with("a note"), "{one:?}");
        assert!(one.target.to_lowercase().ends_with(r"\a note.suave-test"), "{one:?}");
        assert!(one.arguments.is_empty());
        std::fs::remove_dir_all(&folder).expect("removed");
    }
}
