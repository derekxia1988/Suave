//! "Pin to Suave's dock" in the menus of Explorer and of the desktop, for programs, shortcuts and folders: a verb of the old kind,
//! which needs nothing loaded into Explorer. It is written for the user who is signed in, under their own classes, where Windows
//! adds it to what is there for everybody. Windows 11 lists such verbs under "Show more options".
use super::reg::{self, Root};
use std::path::Path;
use windows::core::Result;

/// The classes of the user who is signed in.
pub const CLASSES: &str = r"Software\Classes";
/// What gets the line: programs, shortcuts, folders, shortcuts to addresses, and the shortcuts of programs that update themselves.
const KINDS: [&str; 5] = ["exefile", "lnkfile", "Directory", "InternetShortcut", "Application.Reference"];
const VERB: &str = "SuavePin";
const WORDS: &str = "Pin to Suave's dock";
/// In our verb: which of the keys above it were not there before, and may go with it. The others are somebody else's, empty or not.
const MADE: &str = "Made";
const SHELL: u32 = 1;
const KIND: u32 = 2;

fn command(exe: &Path) -> String {
    format!("\"{}\" --pin \"%1\"", exe.display())
}
fn verb(classes: &str, kind: &str) -> String {
    format!(r"{classes}\{kind}\shell\{VERB}")
}
/// The values of the verb: what it says, its picture, and what it starts.
fn values(exe: &Path) -> [(&'static str, &'static str, String); 3] {
    [("", "MUIVerb", WORDS.into()), ("", "Icon", format!("\"{}\",0", exe.display())), (r"\command", "", command(exe))]
}
/// Is all of it there, as it should be for this program?
pub fn there(classes: &str, exe: &Path) -> bool {
    KINDS.iter().all(|kind| {
        let at = verb(classes, kind);
        values(exe).iter().all(|(below, name, v)| reg::text(Root::User, &format!("{at}{below}"), name).as_ref() == Some(v))
    })
}
/// Write what is missing or says something else.
pub fn add(classes: &str, exe: &Path) -> Result<()> {
    if there(classes, exe) {
        return Ok(());
    }
    for kind in KINDS {
        let at = verb(classes, kind);
        // Noted before anything else is written, and only the first time.
        if !reg::exists(&at) {
            let missing = |key: String, bit| if reg::exists(&key) { 0 } else { bit };
            let made = missing(format!(r"{classes}\{kind}\shell"), SHELL) | missing(format!(r"{classes}\{kind}"), KIND);
            reg::set_number(&at, MADE, made)?;
        }
        for (below, name, v) in values(exe) {
            reg::set_text(&format!("{at}{below}"), name, &v)?;
        }
    }
    Ok(())
}
/// Take our verb away, and the keys that were made to hold it.
pub fn remove(classes: &str) {
    for kind in KINDS {
        let at = verb(classes, kind);
        let made = reg::number(Root::User, &at, MADE).unwrap_or(0);
        reg::remove_tree(&at);
        if made & SHELL != 0 {
            reg::remove_empty(&format!(r"{classes}\{kind}\shell"));
        }
        if made & KIND != 0 {
            reg::remove_empty(&format!(r"{classes}\{kind}"));
        }
    }
}
/// As the setting says, for the installed program. Not on the thread that draws.
pub fn keep(on: bool) {
    let exe = crate::setup::place();
    if !on {
        remove(CLASSES);
    } else if exe.is_file() {
        let _ = add(CLASSES, &exe);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use windows::core::{w, Interface, HSTRING, PCSTR, PSTR};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Registry::{RegDeleteKeyW, RegDeleteTreeW, HKEY_CURRENT_USER};
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, GetMenuDefaultItem, GMDI_USEDISABLED};

    /// A key under the user's own that goes with the test.
    struct Trial(String);
    impl Trial {
        fn new(name: &str) -> Trial {
            Trial(format!(r"Software\SuaveTest\{name}-{}", std::process::id()))
        }
    }
    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.as_str())) };
            let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, w!(r"Software\SuaveTest")) };
        }
    }
    #[test]
    fn the_verb_is_written_and_taken_away_without_a_trace() {
        let t = Trial::new("verbs");
        let classes = &t.0;
        // Somebody else has something of their own under one of these.
        reg::set_text(&format!(r"{classes}\Directory\shell\theirs\command"), "", "x.exe").unwrap();
        reg::set_text(&format!(r"{classes}\lnkfile"), "Theirs", "1").unwrap();
        // And a key with nothing in it at all, as some programs leave them.
        reg::set_text(&format!(r"{classes}\exefile\shell"), "x", "").unwrap();
        reg::remove(&format!(r"{classes}\exefile\shell"), "x");
        let exe = Path::new(r"C:\Users\Tom & Ann\Programs\Suave\suave.exe");
        assert!(!there(classes, exe));
        add(classes, exe).unwrap();
        add(classes, exe).unwrap();
        assert!(there(classes, exe) && !there(classes, Path::new(r"C:\other\suave.exe")));
        for kind in KINDS {
            let at = format!(r"{classes}\{kind}\shell\SuavePin");
            assert_eq!(reg::text(Root::User, &at, "MUIVerb").as_deref(), Some("Pin to Suave's dock"));
            assert_eq!(reg::text(Root::User, &format!(r"{at}\command"), "").as_deref(), Some(r#""C:\Users\Tom & Ann\Programs\Suave\suave.exe" --pin "%1""#));
        }
        // Moved, it is written again.
        let moved = Path::new(r"D:\suave.exe");
        add(classes, moved).unwrap();
        assert!(there(classes, moved));
        remove(classes);
        remove(classes);
        assert!(!there(classes, moved));
        // What was made for the verb is gone, key and all.
        for kind in ["InternetShortcut", "Application.Reference"] {
            assert!(!reg::exists(&format!(r"{classes}\{kind}")), "{kind}");
        }
        assert!(!reg::exists(&format!(r"{classes}\lnkfile\shell")));
        assert!(!reg::exists(&format!(r"{classes}\exefile\shell\SuavePin")));
        // The empty one that was there stays.
        assert!(reg::exists(&format!(r"{classes}\exefile\shell")));
        // What was theirs stays.
        assert_eq!(reg::text(Root::User, &format!(r"{classes}\Directory\shell\theirs\command"), "").as_deref(), Some("x.exe"));
        assert_eq!(reg::text(Root::User, &format!(r"{classes}\lnkfile"), "Theirs").as_deref(), Some("1"));
    }

    /// The verb that a double click on this file would take.
    fn default_of(file: &Path) -> String {
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file), None).unwrap();
            let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject).unwrap();
            let popup = CreatePopupMenu().unwrap();
            let _ = menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_DEFAULTONLY);
            let chosen = GetMenuDefaultItem(popup, 0, GMDI_USEDISABLED);
            let mut b = [0u16; 128];
            if chosen != u32::MAX {
                let _ = menu.GetCommandString((chosen - 1) as usize, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32);
            }
            let _ = DestroyMenu(popup);
            let _ = PCSTR::null();
            crate::os::text(&b)
        }
    }
    /// Shortcuts have no verb of their own in their class: Windows opens them by a part of itself. A verb that is added to such a
    /// class must not become what a double click does. Tried with an ending and a class that nobody has, made for this test only
    /// and laid out as the class of shortcuts is.
    #[test]
    fn a_verb_of_ours_never_takes_the_double_click_away() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let ending = format!(".suavetest{}", std::process::id());
        let name = format!("SuaveTest.Link{}", std::process::id());
        struct Gone(String, String);
        impl Drop for Gone {
            fn drop(&mut self) {
                reg::remove_tree(&self.0);
                reg::remove_tree(&self.1);
            }
        }
        let gone = Gone(format!(r"{CLASSES}\{ending}"), format!(r"{CLASSES}\{name}"));
        reg::set_text(&gone.0, "", &name).unwrap();
        reg::set_text(&gone.1, "IsShortcut", "").unwrap();
        reg::set_text(&format!(r"{}\shellex\ContextMenuHandlers\{{00021401-0000-0000-C000-000000000046}}", gone.1), "", "").unwrap();
        let file = std::env::temp_dir().join(format!("suave-test-verb{ending}"));
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(w!(r"C:\Windows\System32\whoami.exe")).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(file.as_path()), true).unwrap();
        }
        let before = default_of(&file);
        reg::set_text(&format!(r"{}\shell\{VERB}", gone.1), "MUIVerb", WORDS).unwrap();
        reg::set_text(&format!(r"{}\shell\{VERB}\command", gone.1), "", &command(Path::new(r"C:\nowhere\suave.exe"))).unwrap();
        let after = default_of(&file);
        let _ = std::fs::remove_file(&file);
        println!("before {before:?}, after {after:?}");
        assert_ne!(after, VERB, "a double click would pin instead of opening (before: {before:?})");
        assert_eq!(before, after);
    }
}
