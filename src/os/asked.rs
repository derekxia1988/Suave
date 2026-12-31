//! `suave --pin <path>`, which the menu of Explorer starts. The copy that runs is handed the path in a file in Suave's own
//! folder, which only the user who is signed in can write to, and a message that only says to look there. With no copy running the
//! pin is written here. Whatever the path leads to, nothing is started because of it.
use super::{apps, home, verbs};
use crate::base::drops::{self, Thing};
use crate::base::pins;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

/// No more than this is taken at once; Explorer itself stops at fifteen.
const MOST: usize = 32;
/// Older than this, nobody remembers having asked.
const STALE: Duration = Duration::from_secs(600);

fn inbox() -> PathBuf {
    home().join("pin")
}
/// Put a path where the running copy looks for it.
fn leave(folder: &Path, path: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let name = format!("{}-{}", std::process::id(), since.as_nanos());
    let new = folder.join(format!("{name}.new"));
    std::fs::write(&new, path)?;
    // Under its last name only once all of it is there.
    std::fs::rename(&new, folder.join(format!("{name}.pin")))
}
/// What has been left, the oldest first; each file goes as it is read. Reads from the disk: not on the thread that draws.
fn take(folder: &Path) -> Vec<String> {
    let Ok(all) = std::fs::read_dir(folder) else { return vec![] };
    let mut files: Vec<(SystemTime, PathBuf)> = all
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "pin"))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), e.path()))
        .collect();
    files.sort();
    let mut got = vec![];
    for (at, file) in files.into_iter().take(MOST) {
        let small = file.metadata().is_ok_and(|m| m.len() <= 4 * drops::LONGEST as u64);
        let text = if small { std::fs::read_to_string(&file).unwrap_or_default() } else { String::new() };
        let _ = std::fs::remove_file(&file);
        // What was read is checked like what was typed.
        if drops::is_path(&text) && at.elapsed().is_ok_and(|a| a < STALE) && there(&text) {
            got.push(text);
        }
    }
    got
}
pub fn waiting() -> Vec<String> {
    take(&inbox())
}
/// A server is not asked: one that is away would keep whoever asks waiting.
fn there(path: &str) -> bool {
    apps::remote(path) || Path::new(path).exists()
}
/// A path as something for the dock. Asks the disk.
pub fn thing(path: &str) -> Thing {
    let folder = !apps::remote(path) && Path::new(path).is_dir();
    Thing { id: path.to_owned(), kind: drops::kind_of(path, folder), name: String::new() }
}

/// Keep an address as a shortcut in Suave's own folder, under the title of its page. An address that is kept already has its file.
pub fn keep_link(title: &str, url: &str) -> Option<String> {
    link_in(&home().join("links"), title, url)
}
fn link_in(folder: &Path, title: &str, url: &str) -> Option<String> {
    if !drops::web_link(url) {
        return None;
    }
    std::fs::create_dir_all(folder).ok()?;
    let (name, text) = (drops::file_name(title, url), drops::url_file(url));
    for n in 1..100 {
        let file = folder.join(if n == 1 { format!("{name}.url") } else { format!("{name} ({n}).url") });
        match std::fs::read_to_string(&file) {
            Ok(there) if there == text => {}
            // Another address by the same title has this name; nothing of it is written over.
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::write(&file, &text).ok()?,
            Err(_) => continue,
        }
        return file.into_os_string().into_string().ok();
    }
    None
}
/// One at a time, when several were chosen in Explorer at once.
fn alone<T>(name: PCWSTR, f: impl FnOnce() -> T) -> Option<T> {
    unsafe {
        let h = CreateMutexW(None, false, name).ok()?;
        let held = matches!(WaitForSingleObject(h, 15_000), WAIT_OBJECT_0 | WAIT_ABANDONED);
        let done = held.then(f);
        if held {
            let _ = ReleaseMutex(h);
        }
        let _ = CloseHandle(h);
        done
    }
}
/// With no copy running: into the list itself.
fn write_here(home: &Path, path: &str) -> Result<(), String> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let found = apps::load();
    if found.unread {
        return Err("The list of pins cannot be read just now. Please try again.".into());
    }
    let id = found.pin_id(&thing(path));
    apps::write_down(&found, &id, home).map_err(|e| format!("The pin could not be written: {e}"))
}
/// `suave --pin <path>`. `running`: tells the copy that runs, if there is one, and says whether there was.
pub fn command(argument: Option<&str>, running: impl Fn() -> bool) -> i32 {
    command_in(&home(), argument, running)
}
fn command_in(home: &Path, argument: Option<&str>, running: impl Fn() -> bool) -> i32 {
    let inbox = home.join("pin");
    let say = |e: &str| {
        crate::setup::say(e);
        1
    };
    let Some(path) = argument.and_then(drops::asked) else { return say("That is no path that can be pinned: give the full path of a file or a folder.") };
    if !there(&path) {
        return say("There is nothing at that path.");
    }
    let written = alone(w!("Local\\Suave.Pin"), || {
        let left = leave(&inbox, &path);
        if left.is_ok() && running() {
            return Ok(());
        }
        // Nobody to hand it to: what was left is taken back and written here.
        take_back(&inbox, &path);
        write_here(home, &path)
    });
    match written {
        Some(Ok(())) => 0,
        Some(Err(e)) => say(&e),
        None => say("Another pin is being written. Please try again."),
    }
}
fn take_back(folder: &Path, path: &str) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "pin") && std::fs::read_to_string(e.path()).is_ok_and(|t| pins::same(&t, path)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
/// Keep the line in Explorer's menu as the setting says.
pub fn keep_verbs(on: bool) {
    static WISH: AtomicBool = AtomicBool::new(true);
    static HAND: Mutex<()> = Mutex::new(());
    WISH.store(on, Ordering::SeqCst);
    // One at a time, and each by the last wish: a switch turned twice in a row ends as it stands.
    super::spawn("verbs", || {
        let _mine = HAND.lock();
        verbs::keep(WISH.load(Ordering::SeqCst));
    });
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn what_is_left_is_taken_once_and_checked() {
        let dir = std::env::temp_dir().join(format!("suave-test-asked-{}", std::process::id()));
        let inbox = dir.join("pin");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a note.txt");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(take(&inbox), Vec::<String>::new());
        leave(&inbox, &path).unwrap();
        // Somebody writes what should not be taken.
        for (n, bad) in ["relative.txt", r"C:\nothing\at\all.exe", "", "C:\\a\r\nb"].iter().enumerate() {
            std::fs::write(inbox.join(format!("bad{n}.pin")), bad).unwrap();
        }
        std::fs::write(inbox.join("long.pin"), format!("C:\\{}", "a".repeat(20_000))).unwrap();
        std::fs::write(inbox.join("half.new"), &path).unwrap();
        assert_eq!(take(&inbox), [path.clone()]);
        assert_eq!(take(&inbox), Vec::<String>::new());
        let left: Vec<_> = std::fs::read_dir(&inbox).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["half.new"]);
        assert!(file.exists());
        // What was left for nobody is taken back, and only that.
        leave(&inbox, &path).unwrap();
        leave(&inbox, r"C:\other").unwrap();
        take_back(&inbox, &path);
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn a_link_gets_a_file_of_its_own_and_takes_none_away() {
        let dir = std::env::temp_dir().join(format!("suave-test-links-{}", std::process::id()));
        let first = link_in(&dir, "A page.url", "https://a.example/").unwrap();
        assert!(first.ends_with(r"\A page.url"), "{first}");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "[InternetShortcut]\r\nURL=https://a.example/\r\n");
        assert_eq!(link_in(&dir, "A page", "https://a.example/").unwrap(), first);
        let other = link_in(&dir, "A page", "https://b.example/").unwrap();
        assert!(other.ends_with(r"\A page (2).url") && std::fs::read_to_string(&first).unwrap().contains("a.example"));
        assert_eq!(link_in(&dir, "x", "file:///c:/x"), None);
        // Whatever the title, it stays in the folder.
        let sly = link_in(&dir, r"..\..\..\Startup\x", "https://c.example/").unwrap();
        assert!(Path::new(&sly).parent() == Some(dir.as_path()), "{sly}");
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn what_is_asked_for_is_handed_to_the_running_copy() {
        let dir = std::env::temp_dir().join(format!("suave-test-command-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a thing.exe");
        std::fs::write(&file, "MZ").unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(command_in(&dir, Some(&path), || true), 0);
        assert_eq!(take(&dir.join("pin")), [path]);
        // The file itself was only looked at.
        assert_eq!(std::fs::read(&file).unwrap(), b"MZ");
        for bad in [None, Some(""), Some("notepad"), Some(r"C:\no such thing\x.exe"), Some(r"\\.\pipe\x"), Some("--install")] {
            assert_eq!(command_in(&dir, bad, || panic!("nobody is told of {bad:?}")), 1);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn folders_and_files_are_told_apart() {
        let dir = std::env::temp_dir();
        assert_eq!(thing(dir.to_string_lossy().trim_end_matches('\\')).kind, drops::Kind::Folder);
        assert_eq!(thing(r"C:\Windows\notepad.exe").kind, drops::Kind::Program);
        assert_eq!(thing(r"\\192.0.2.1\share\x").kind, drops::Kind::File);
    }
}
