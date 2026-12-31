//! Installing and removing Suave, for the user who is signed in, without administrator rights.
//! `suave.exe --install` copies the program to its place, lets Windows start it at sign-in without delay, takes the place of the
//! taskbar, and starts it. `suave.exe --uninstall` undoes each of these and leaves Windows exactly as it was. Both can be run
//! twice, after being interrupted, and over an older or newer version, and end in the right state.
//!
//! How it starts: programs under the registry key "Run" are started by Explorer one after the other, some ten seconds after it is up
//! itself. A task for the sign-in of this one user is started by Windows about when Explorer is, needs no administrator either, and
//! changes nothing for other programs, as taking away the delay of that key would. The key is only used where tasks are forbidden.
//! Windows does neither in safe mode.
use crate::os::{self, reg, taskbar, verbs};
use crate::prefs::Prefs;
use crate::relay::Relay;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{w, Owned, BOOL, BSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TokenUser, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName, WTS_CURRENT_SESSION};
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::WindowsAndMessaging::*;

const NAME: &str = "Suave";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Registered under this name, this message asks a window of Suave to end the program: the installer is about to replace or remove
/// it. Whoever does not know it is ended all the same, two seconds later.
pub const LEAVE: PCWSTR = w!("Suave.Leave");
/// The class of the window by which one copy of Suave finds the other, wherever it was started from. win.rs makes it.
const EARS: PCWSTR = w!("Suave.Ears");
/// `suave --update` waits to hear how it went and says so here: that one process is not ended with the others.
pub const WAITS: &str = "SUAVE_WAITS";
static SPARED: OnceLock<u32> = OnceLock::new();

/// Everything the installer touches, so that a test can put it somewhere else.
struct Places {
    /// Where the program goes, in a folder of its own.
    exe: PathBuf,
    /// The settings, if they may be deleted.
    home: Option<PathBuf>,
    /// Where what went wrong is written for the copy that comes back, and beside it that another has taken its place.
    said: PathBuf,
    /// The key for programs that start at sign-in.
    run: String,
    /// The task that does it better, and how it is taken away again.
    task: Option<String>,
    untask: fn(&Places) -> Result<(), String>,
    /// The classes of the user, where the line in Explorer's menu goes, and whether it is wanted.
    classes: String,
    menu: bool,
    /// Something that stands in for the one that runs, while another takes its place.
    relay: fn() -> Option<Relay>,
    stop: fn(&Path) -> Result<(), String>,
    start: fn(&Path) -> Result<(), String>,
    /// Gives back everything that Suave took from Windows while it ran.
    restore: fn() -> Result<(), String>,
}
impl Places {
    fn real() -> Result<Places, String> {
        // Without it we would end up in the folder for temporary files, and that is not ours to delete.
        if !std::env::var_os("LOCALAPPDATA").is_some_and(|d| Path::new(&d).is_absolute()) {
            return Err("Windows does not say where your programs belong (LOCALAPPDATA is not set). Nothing was changed.".into());
        }
        Ok(Places {
            exe: place(),
            // A folder that somebody chose themselves may hold other things of theirs.
            home: std::env::var_os("SUAVE_HOME").is_none().then(os::home),
            said: said(),
            run: RUN.into(),
            task: Some(NAME.into()),
            untask: not_at_sign_in,
            classes: verbs::CLASSES.into(),
            menu: Prefs::load().explorer,
            relay,
            stop,
            start,
            restore: give_back,
        })
    }
    fn beside(&self, ending: &str) -> PathBuf {
        self.exe.with_extension(ending)
    }
}

pub(crate) fn give_back() -> Result<(), String> {
    os::toast::banners(true);
    os::snap::away(false);
    os::tabs::back();
    os::place::sweep(false);
    let dressed = !os::dress::sweep(false, Duration::from_secs(3));
    if !taskbar::restore() {
        return Err("The taskbar of Windows does not answer. Please sign out and in again, and then repeat this.".into());
    }
    taskbar::settle(Duration::from_secs(2));
    // What toast.rs has written down goes when it has been put back.
    if os::home().join("banners").exists() {
        return Err("Windows does not let its own notifications be turned on again. Please repeat this.".into());
    }
    if os::snap::ours() {
        return Err("Windows does not let its bar of snap layouts be turned on again. Please repeat this.".into());
    }
    if os::tabs::ours() {
        return Err("Windows does not let the tabs of browsers be shown in its Alt+Tab again. Please repeat this.".into());
    }
    if dressed && !os::dress::sweep(false, Duration::ZERO) {
        return Err("A window that fills the screen or does not answer still has no buttons. Please leave the full screen or close it, and then repeat this.".into());
    }
    if os::place::left() {
        return Err("A window that fills the screen still stands where tiling put it. Please leave the full screen, and then repeat this.".into());
    }
    Ok(())
}

/// %LOCALAPPDATA%\Programs\Suave\suave.exe
pub fn place() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join(NAME).join("suave.exe")
}
fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.as_os_str().eq_ignore_ascii_case(b),
    }
}
/// Is this process the installed copy?
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|e| same(&e, &place()))
}
/// Is somebody installing or removing it just now?
pub fn at_work() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, TURN) }.is_ok_and(|h| unsafe { CloseHandle(h) }.is_ok())
}
/// End the installed copy and its guard, to give Windows back what is its own.
pub fn stop_installed() {
    let _ = stop(&place());
}
/// Start the installed copy. False if there is none.
pub fn start_installed() -> bool {
    // Should its guard do the same in this moment, one of the two leaves without a word.
    place().is_file() && taskbar::start(&place(), taskbar::WATCHED).is_some()
}
/// Does this window belong to the installed copy?
pub fn is_installed_one(ears: isize) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(ears as _), Some(&mut pid)) };
    taskbar::program(pid).is_some_and(|p| same(&p, &place()))
}
/// Are the settings to stay? None if something else was said than is known.
fn kept(more: &[String]) -> Option<bool> {
    match more {
        [] => Some(false),
        [one] if one.eq_ignore_ascii_case("--keep") => Some(true),
        _ => None,
    }
}
/// `--install`, `--uninstall` and `--uninstall --keep`: does it and says with what code to end. None for all other arguments.
pub fn answer(args: &[String]) -> Option<i32> {
    let done = match args.get(1)?.as_str() {
        "--install" => install(),
        "--uninstall" => match kept(&args[2..]) {
            Some(keep) => uninstall(keep),
            // Whatever was meant, it was not to lose everything.
            None => Err("Nothing was removed. It is  --uninstall --keep  to keep the settings, the to-do list and the calendar, or  --uninstall  to delete them too.".into()),
        },
        _ => return None,
    };
    let code = tell(&done, &said());
    // Only what an installation could not do is told after the next start, as an update that did not work.
    if args[1] != "--install" {
        forget_why();
    }
    Some(code)
}
/// Says how it went, and returns the code to end with. Started by the updater there is no console, so whoever waits for us reads
/// in `said` why it did not work.
fn tell(done: &Result<(), String>, said: &Path) -> i32 {
    match done {
        Err(e) => {
            say(&format!("  {e}"));
            let _ = said.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(said, e));
        }
        Ok(()) => _ = std::fs::remove_file(said),
    }
    i32::from(done.is_err())
}
/// Why the last installation did not work.
pub const SAID: &str = "setup-said";
/// Left by an installation that has put a new program over an old one.
pub const REPLACED: &str = "setup-replaced";
fn said() -> PathBuf {
    os::home().join(SAID)
}
/// Before another try: what the last one said is not to be taken for its answer.
pub fn forget_why() {
    let _ = std::fs::remove_file(said());
}
/// The first line of it, short enough for the About page.
pub fn why_not() -> Option<String> {
    first_line(&said())
}
pub(crate) fn first_line(said: &Path) -> Option<String> {
    let all = std::fs::read_to_string(said).ok()?;
    let first = all.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(first.chars().take(120).collect())
}
/// We are not a program for the console and have to ask for the one we were started from.
pub(crate) fn say(line: &str) {
    static CONSOLE: Once = Once::new();
    CONSOLE.call_once(|| {
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    });
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// Is this Windows older than 11?
pub fn too_old() -> bool {
    before_11(reg::text(reg::Root::Machine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber"))
}
/// Where Windows does not say, it is not held against it.
fn before_11(build: Option<String>) -> bool {
    build.and_then(|b| b.parse().ok()).is_some_and(|b: u32| b < 22000)
}
/// Only one at a time installs or removes: two of them would take the file from under each other, and none might be left.
struct Turn(HANDLE);
impl Turn {
    fn take(name: PCWSTR) -> Result<Option<Turn>, String> {
        let busy = || Err("Suave is being installed or removed at this very moment. Please wait for that.".into());
        unsafe {
            match CreateMutexW(None, false, name) {
                // One that has fallen in the middle has given it up.
                Ok(h) if matches!(WaitForSingleObject(h, 0), WAIT_OBJECT_0 | WAIT_ABANDONED) => Ok(Some(Turn(h))),
                Ok(h) => {
                    let _ = CloseHandle(h);
                    busy()
                }
                // It is somebody's with administrator rights.
                Err(e) if e.code() == E_ACCESSDENIED => busy(),
                Err(_) => Ok(None),
            }
        }
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
const TURN: PCWSTR = w!("Local\\Suave.Setup");

/// Says on the console, in plain words, what it does.
pub fn install() -> Result<(), String> {
    if too_old() {
        return Err("Suave needs Windows 11.".into());
    }
    right_person()?;
    let _turn = Turn::take(TURN)?;
    if let Some(waiting) = std::env::var(WAITS).ok().and_then(|p| p.parse().ok()) {
        let _ = SPARED.set(waiting);
        // Whatever is started from here is not to hand it on.
        std::env::remove_var(WAITS);
    }
    let from = std::env::current_exe().map_err(|e| format!("Suave cannot find its own file: {e}"))?;
    install_from(&from, &Places::real()?)
}
/// `keep`: leave the settings.
pub fn uninstall(keep: bool) -> Result<(), String> {
    right_person()?;
    let _turn = Turn::take(TURN)?;
    uninstall_from(&Places::real()?, keep)?;
    if !keep {
        os::tabs::forget();
    }
    Ok(())
}

fn install_from(from: &Path, p: &Places) -> Result<(), String> {
    let (new, old) = (p.beside("new"), p.beside("old"));
    if !p.exe.exists() && old.exists() {
        // The last time was interrupted at the worst moment.
        let _ = std::fs::rename(&old, &p.exe);
    }
    let was_there = p.exe.exists();
    let moving = !same(from, &p.exe);
    if moving {
        say("  Copying Suave to its place ...");
        // On the disk before the old one goes: after a power cut there has to be one that starts.
        let sync = |_| {
            // A copy is read-only where the one it is made from was.
            let mut may = std::fs::metadata(&new)?.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            may.set_readonly(false);
            std::fs::set_permissions(&new, may)?;
            std::fs::OpenOptions::new().write(true).open(&new).and_then(|f| f.sync_all())
        };
        let copied = p.exe.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::copy(from, &new)).and_then(sync);
        if let Err(e) = copied {
            tidy(p, was_there);
            return Err(format!("Suave could not be copied to {}: {e}", p.exe.display()));
        }
    }
    // Only now, with everything at hand, is there a moment without it. Nobody is to see that.
    let relay = if was_there && moving { (p.relay)() } else { None };
    if let Err(e) = (p.stop)(&p.exe) {
        tidy(p, was_there);
        return Err(e);
    }
    if moving {
        let _ = std::fs::remove_file(&old);
        let aside = if was_there { patiently(|| std::fs::rename(&p.exe, &old)) } else { Ok(()) };
        if let Err(e) = aside.and_then(|_| patiently(|| std::fs::rename(&new, &p.exe))) {
            return Err(go_back(p, was_there, format!("Suave could not be put in its place: {e}")));
        }
    }
    say("  Letting Windows start it when you sign in ...");
    let done = at_sign_in(p).and_then(|_| {
        say("  Starting it in place of the taskbar ...");
        (p.start)(&p.exe)
    });
    if let Err(e) = done {
        return Err(go_back(p, was_there, e));
    }
    // Suave does without it, so it is no reason to take all of it back.
    if !p.menu {
        verbs::remove(&p.classes);
    } else if let Err(e) = verbs::add(&p.classes, &p.exe) {
        say(&format!("  \"Pin to Suave's dock\" could not be added to the menu of Explorer: {}", e.message()));
    }
    // One that still runs from it (`suave --update`, waiting) can be moved but not deleted.
    if std::fs::remove_file(&old).is_err() && old.exists() {
        move_out(&old, [Some(std::env::temp_dir()), p.exe.parent().and_then(Path::parent).map(Path::to_owned)].into_iter().flatten());
    }
    if was_there && moving {
        let _ = p.said.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(p.said.with_file_name(REPLACED), ""));
    }
    relay.map(Relay::finish);
    say("  Suave is ready.");
    Ok(())
}
/// A virus scanner looks at every program that is new, and holds its file meanwhile.
fn patiently(what: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    // Held by somebody else, or refused because of that.
    let held = |e: &std::io::Error| matches!(e.raw_os_error(), Some(5 | 32 | 33));
    for _ in 0..30 {
        match what() {
            Err(e) if held(&e) => unsafe { Sleep(100) },
            done => return done,
        }
    }
    what()
}
/// The new one does not work: the old one again, or else nothing. Says how that went, after `why`.
fn go_back(p: &Places, was_there: bool, why: String) -> String {
    let as_before = format!("{why}\n  Everything is as it was before.");
    let _ = (p.stop)(&p.exe);
    // The one that comes back writes it again if it knows of it.
    verbs::remove(&p.classes);
    if was_there {
        let old = p.beside("old");
        if old.exists() {
            let _ = patiently(|| std::fs::remove_file(&p.exe));
            let _ = patiently(|| std::fs::rename(&old, &p.exe));
        }
        tidy(p, true);
        // Before it starts: it may be the only one left to say why nothing has changed.
        let _ = p.said.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&p.said, &why));
        if (p.start)(&p.exe).is_ok() {
            return as_before;
        }
        // It stays for the next sign-in. Until then there has to be a taskbar, and no guard that takes it away again.
        let _ = (p.stop)(&p.exe);
        return format!(
            "{why}\n  {}",
            (p.restore)().err().unwrap_or_else(|| "The Suave that was here before does not start now either, so the taskbar of Windows is back.".into())
        );
    }
    let left = [(p.untask)(p).err(), (p.restore)().err()];
    tidy(p, false);
    let left: Vec<String> = left.into_iter().flatten().collect();
    if left.is_empty() {
        as_before
    } else {
        format!("{why}\n  {}", left.join("\n  "))
    }
}
/// Take away what is only there in between, or everything of ours. The folder goes when nothing else is in it.
fn tidy(p: &Places, stays: bool) {
    let _ = std::fs::remove_file(p.beside("new"));
    if !stays {
        let _ = std::fs::remove_file(&p.exe);
        let _ = std::fs::remove_file(p.beside("old"));
        if let Some(folder) = p.exe.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }
}
fn uninstall_from(p: &Places, keep: bool) -> Result<(), String> {
    say("  Ending Suave ...");
    (p.stop)(&p.exe)?;
    say("  Giving the taskbar and the Start menu of Windows back ...");
    let back = (p.restore)();
    // Whatever else goes wrong, it does not come again by itself.
    let task = (p.untask)(p);
    verbs::remove(&p.classes);
    // The program and what it has written down are needed to repeat this.
    back?;
    say("  Removing the program ...");
    if std::env::current_exe().is_ok_and(|e| same(&e, &p.exe)) {
        // A running program cannot be deleted, but it can be moved, if only within its drive. The scripts sweep this up.
        let folders = [Some(std::env::temp_dir()), p.exe.parent().and_then(Path::parent).map(Path::to_owned)];
        move_out(&p.exe, folders.into_iter().flatten());
    }
    tidy(p, false);
    let mut left: Vec<String> = task.err().into_iter().collect();
    if p.exe.exists() {
        left.push(format!("This file could not be deleted: {}", p.exe.display()));
    }
    match &p.home {
        Some(home) if !keep && home.exists() => {
            if let Err(e) = std::fs::remove_dir_all(home) {
                left.push(format!("Your settings, to-do list and calendar in {} could not be deleted: {e}", home.display()));
            }
        }
        Some(home) if home.exists() => say(&format!("  Your settings, to-do list and calendar are still in {}", home.display())),
        _ => {}
    }
    if left.is_empty() {
        say("  Suave is gone, and Windows is as it was.");
        return Ok(());
    }
    Err(format!("Suave has ended and the taskbar of Windows is back, but something is left:\n  {}", left.join("\n  ")))
}
/// To the first of these folders that takes it.
fn move_out(exe: &Path, mut folders: impl Iterator<Item = PathBuf>) -> bool {
    let name = format!("suave-removed-{}.tmp", std::process::id());
    folders.any(|f| std::fs::rename(exe, f.join(&name)).is_ok())
}

// ---- At sign-in ------------------------------------------------------------------------------------------------------------

fn at_sign_in(p: &Places) -> Result<(), String> {
    if let Some(name) = &p.task {
        // The name is one for the whole computer. A task that starts the Suave of somebody else is left to them, also where we could change it.
        let free = |t: &ITaskFolder| unsafe { t.GetTask(&BSTR::from(name)).and_then(|t| t.Xml()) }.map_or(true, |x| starts(&x.to_string(), &p.exe));
        if tasks().is_ok_and(|t| free(&t) && make_task(&t, name, &p.exe).is_ok() || is_there(&t, name, &p.exe)) {
            reg::remove(&p.run, NAME);
            return Ok(());
        }
    }
    reg::set_text(&p.run, NAME, &format!("\"{}\"", p.exe.display())).map_err(|e| format!("Windows does not let Suave start when you sign in: {}", e.message()))
}
fn not_at_sign_in(p: &Places) -> Result<(), String> {
    reg::remove(&p.run, NAME);
    let Some(name) = &p.task else { return Ok(()) };
    let Ok(folder) = tasks() else {
        // Some people turn it off. Then it starts nothing, and we had to do without it as well.
        say("  The Task Scheduler of Windows does not run, so there is nothing to remove from it.");
        return Ok(());
    };
    // The name is one for the whole computer: the task may be that of another user of it.
    let text = unsafe { folder.GetTask(&BSTR::from(name)).and_then(|t| t.Xml()) }.ok().map(|x| x.to_string());
    remove_task(name, text.as_deref(), &p.exe, || unsafe { folder.DeleteTask(&BSTR::from(name), 0) })
}
/// Only a task that can be read and starts our own file is taken away. Of any other nothing is said: it is not for us to remove, nor for
/// the person to be told to.
fn remove_task(name: &str, text: Option<&str>, exe: &Path, delete: impl FnOnce() -> windows::core::Result<()>) -> Result<(), String> {
    if !text.is_some_and(|t| starts(t, exe)) {
        return Ok(());
    }
    match delete() {
        Err(e) if e.code() == E_ACCESSDENIED => {
            Err(format!("The task \"{name}\" was made by an administrator, and only one can remove it: open PowerShell as administrator and enter  schtasks /delete /tn {name} /f"))
        }
        Err(e) if e.code() != ERROR_FILE_NOT_FOUND.to_hresult() => Err(format!("The task \"{name}\" is still in the Task Scheduler: {}", e.message())),
        _ => Ok(()),
    }
}
fn tasks() -> windows::core::Result<ITaskFolder> {
    unsafe {
        // Whatever it is already is fine.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}
/// The user, as Windows itself calls them: this does not change with the name.
fn me() -> windows::core::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        // The longest there can be takes 68 bytes, after a pointer to it and a number.
        let (mut b, mut n) = ([0u64; 16], 0);
        GetTokenInformation(*token, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n)?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut text)?;
        let s = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0 as _)));
        Ok(s)
    }
}
fn make_task(folder: &ITaskFolder, name: &str, exe: &Path) -> windows::core::Result<()> {
    let me = me()?;
    // Made from a console with administrator rights, it would belong to the administrators, and the person could neither change nor
    // remove it later without these rights.
    let rights = format!("D:(A;;FA;;;{me})(A;;FA;;;BA)(A;;FA;;;SY)");
    let (none, text) = (VARIANT::default(), BSTR::from(task_text(&me, exe)));
    unsafe {
        let task = folder.RegisterTask(&BSTR::from(name), &text, TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)?;
        // Not with the call before: that ignores it for a task that is there already.
        task.SetSecurityDescriptor(&BSTR::from(rights), 0)
    }
}
/// Does a task that we may not change do the same already? A second way to start would start a second Suave.
fn is_there(folder: &ITaskFolder, name: &str, exe: &Path) -> bool {
    unsafe { folder.GetTask(&BSTR::from(name)).is_ok_and(|t| t.Enabled().is_ok_and(|on| on.as_bool()) && t.Xml().is_ok_and(|x| starts(&x.to_string(), exe))) }
}
/// Does the text of a task say that it starts this file?
fn starts(text: &str, exe: &Path) -> bool {
    text.to_lowercase().contains(&command(exe).to_lowercase())
}
fn command(exe: &Path) -> String {
    format!("<Command>{}</Command>", exe.display().to_string().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"))
}
/// `user`: their SID. Without these settings a task waits for mains power, is stopped after three days, and gets less of the
/// processor than others.
fn task_text(user: &str, exe: &Path) -> String {
    let command = command(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Suave when you sign in. "suave.exe --uninstall --keep" removes this and leaves your settings.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Me"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd></IdleSettings>
  </Settings>
  <Actions Context="Me"><Exec>{command}</Exec></Actions>
</Task>"#
    )
}

// ---- Starting and stopping -------------------------------------------------------------------------------------------------

/// With the password of an administrator, a console may belong to somebody else than the one who sits here: it would be installed
/// for them.
fn right_person() -> Result<(), String> {
    let mut name = PWSTR::null();
    let mut bytes = 0;
    let here = unsafe {
        let known = WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSUserName, &mut name, &mut bytes).is_ok();
        let s = if known { name.to_string().unwrap_or_default() } else { String::new() };
        if !name.is_null() {
            WTSFreeMemory(name.0 as _);
        }
        s
    };
    same_person(&here, &std::env::var("USERNAME").unwrap_or_default())
}
/// `here` is signed in, `me` is whose window this is. An empty one says nothing.
fn same_person(here: &str, me: &str) -> Result<(), String> {
    if here.is_empty() || me.is_empty() || here.to_lowercase() == me.to_lowercase() {
        return Ok(());
    }
    Err(format!("This window belongs to {me}, but {here} is signed in. Please use a PowerShell window that was opened without administrator rights."))
}
fn with_rights() -> bool {
    let (mut token, mut e, mut n) = (HANDLE::default(), TOKEN_ELEVATION::default(), 0);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let token = Owned::new(token);
        GetTokenInformation(*token, TokenElevation, Some(&mut e as *mut _ as _), size_of_val(&e) as u32, &mut n).is_ok() && e.TokenIsElevated != 0
    }
}
/// The processes that have a window of this class, except our own.
fn owners(class: PCWSTR) -> Vec<u32> {
    let (mut all, mut last) = (vec![], None);
    unsafe {
        while let (Ok(h), true) = (FindWindowExW(None, last, class, None), all.len() < 32) {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != 0 && pid != GetCurrentProcessId() {
                all.push(pid);
            }
            last = Some(h);
        }
    }
    all
}
/// The processes that run from this folder, except our own.
fn running(folder: &Path) -> Vec<u32> {
    let mut all = vec![];
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let list = Owned::new(list);
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(*list, &mut p).is_ok();
        while more {
            // The name first: that spares looking at all the others.
            let ours = p.th32ProcessID != GetCurrentProcessId() && SPARED.get() != Some(&p.th32ProcessID) && os::text(&p.szExeFile).to_lowercase().starts_with("suave");
            if ours && taskbar::program(p.th32ProcessID).is_some_and(|e| e.parent().is_some_and(|f| same(f, folder))) {
                all.push(p.th32ProcessID);
            }
            more = Process32NextW(*list, &mut p).is_ok();
        }
    }
    all
}
/// What one that is gone has left on Windows. Not while another takes over: that one goes on with it.
fn tidy_windows() {
    if !crate::relay::under_way() {
        os::snap::away(false);
        os::tabs::back();
        os::place::sweep(false);
        os::dress::sweep(false, Duration::from_secs(3));
        os::night::put_back();
    }
}
/// Is there a Suave that runs?
pub fn runs() -> bool {
    !owners(EARS).is_empty()
}
fn relay() -> Option<Relay> {
    if with_rights() {
        // The new one is started by Explorer then, and hears nothing from us.
        return None;
    }
    let ears = unsafe { FindWindowExW(None, None, EARS, None) }.ok()?;
    Relay::begin(ears.0 as isize)
}
/// End every copy that runs, from there or from wherever somebody tried it out: with a word first, and then without. A new one would
/// find the other, show that one, and end.
pub(crate) fn stop(exe: &Path) -> Result<(), String> {
    unsafe extern "system" fn tell(h: HWND, pids: LPARAM) -> BOOL {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if (*(pids.0 as *const Vec<u32>)).contains(&pid) {
                let _ = PostMessageW(Some(h), RegisterWindowMessageW(LEAVE), WPARAM(0), LPARAM(0));
            }
        }
        TRUE
    }
    let Some(folder) = exe.parent() else { return Ok(()) };
    let copies = || {
        let mut all = running(folder);
        all.extend(owners(EARS));
        all.sort();
        all.dedup();
        all
    };
    // One that was only just being started tells its guard anew, and that one is ended with the next round.
    let mut rounds = 0;
    loop {
        rounds += 1;
        // The guards first, or they would start them again.
        taskbar::dismiss(exe);
        owners(EARS).into_iter().filter_map(taskbar::program).for_each(|e| taskbar::dismiss(&e));
        let pids = copies();
        if pids.is_empty() {
            tidy_windows();
            return Ok(());
        }
        let open = |rights| pids.iter().filter_map(|p| unsafe { OpenProcess(rights, false, *p) }.ok().map(|h| unsafe { Owned::new(h) })).collect::<Vec<_>>();
        // So many seconds for all of them together.
        let wait = |all: &[Owned<HANDLE>], most: u64| {
            let until = Instant::now() + Duration::from_secs(most);
            for h in all {
                unsafe { WaitForSingleObject(**h, until.saturating_duration_since(Instant::now()).as_millis() as u32) };
            }
        };
        // Held until the end: as long as somebody holds one, Windows gives its number to nobody else.
        let held = open(PROCESS_SYNCHRONIZE);
        let _ = unsafe { EnumWindows(Some(tell), LPARAM(&pids as *const _ as isize)) };
        wait(&held, 2);
        let rest = open(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE);
        for h in &rest {
            let _ = unsafe { TerminateProcess(**h, 0) };
        }
        // They do nothing any more, but a busy graphics driver can take its time to let go of them.
        wait(&held, 15);
        if copies().is_empty() {
            // One that had to be ended by force has put nothing back, and an older one that comes after it knows nothing of this.
            tidy_windows();
            return Ok(());
        }
        if rounds == 4 {
            break;
        }
    }
    Err("Suave is running with administrator rights and cannot be ended from here. Please sign out and in again, and then repeat this.".into())
}
/// A virus scanner may still hold the file that has just been copied, and then Windows makes no process of it: a few more tries. Not
/// where it has been decided, nor where there is no program at all. One that was started and has ended is not started again.
fn started<T>(mut start: impl FnMut() -> Result<T, i32>, wait: impl FnMut()) -> Option<T> {
    // Not found, no such folder, and no program of this kind.
    const NEVER: [i32; 4] = [2, 3, 193, 216];
    let mut hopeless = false;
    let done = os::update::patiently(
        || match start() {
            Err(n) if NEVER.contains(&n) => {
                hopeless = true;
                Ok(None)
            }
            done => done.map(Some),
        },
        wait,
    );
    done.ok().flatten().filter(|_| !hopeless)
}
/// Start it, and see whether it stands.
fn start(exe: &Path) -> Result<(), String> {
    const WHILE: u32 = 1500;
    let failed = || "Suave does not start on this computer.".to_owned();
    if !with_rights() {
        let p = started(|| taskbar::start_or(exe, ""), || unsafe { Sleep(500) }).ok_or_else(failed)?;
        return if unsafe { WaitForSingleObject(*p, WHILE) } == WAIT_TIMEOUT { Ok(()) } else { Err(failed()) };
    }
    // It must not have our rights, or everything that is started from it would have them too. Explorer passes on its own.
    let explorer: OsString = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    taskbar::start(&PathBuf::from(explorer).join("explorer.exe"), &format!("\"{}\"", exe.display())).ok_or_else(failed)?;
    // The one with the window, and not its guard, which would also be there if Suave itself had fallen. A new program may be looked at for
    // viruses for many seconds before it begins.
    let one = |n: u32| {
        unsafe { Sleep(if n == 0 { WHILE } else { 250 }) };
        owners(EARS).into_iter().find_map(|p| unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, p) }.ok())
    };
    let p = (0..60).find_map(one).ok_or_else(failed)?;
    let p = unsafe { Owned::new(p) };
    if unsafe { WaitForSingleObject(*p, WHILE * 2) } != WAIT_TIMEOUT {
        return Err(failed());
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, read, write};
    use std::sync::Mutex;
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};

    /// What the installer asked for, in this order. One test at a time writes here.
    static DONE: Mutex<Vec<&str>> = Mutex::new(vec![]);
    static ALONE: Mutex<()> = Mutex::new(());
    fn note(s: &'static str) {
        DONE.lock().unwrap().push(s);
    }
    fn done() -> Vec<&'static str> {
        std::mem::take(&mut *DONE.lock().unwrap())
    }
    fn starts(exe: &Path) -> Result<(), String> {
        note("start");
        // A copy that is meant to be broken.
        if read(exe).is_ok_and(|b| b == b"broken") {
            return Err("It does not start.".into());
        }
        Ok(())
    }
    /// A folder and a key that vanish with it.
    struct Trial {
        folder: PathBuf,
        key: String,
        places: Places,
    }
    impl Trial {
        fn new(name: &str) -> Trial {
            let folder = std::env::temp_dir().join(format!("suave-test-{name}-{}", std::process::id()));
            let key = format!(r"Software\SuaveTest\{name}-{}", std::process::id());
            create_dir_all(folder.join("home")).unwrap();
            write(folder.join("home").join("settings"), "mine").unwrap();
            write(folder.join("one.exe"), "one").unwrap();
            write(folder.join("two.exe"), "two").unwrap();
            write(folder.join("broken.exe"), "broken").unwrap();
            let places = Places {
                exe: folder.join("Programs").join("suave.exe"),
                home: Some(folder.join("home")),
                said: folder.join("home").join(SAID),
                run: key.clone(),
                task: None,
                untask: not_at_sign_in,
                classes: format!(r"{key}\Classes"),
                menu: true,
                relay: || None,
                stop: |_| {
                    note("stop");
                    Ok(())
                },
                start: starts,
                restore: || {
                    note("restore");
                    Ok(())
                },
            };
            done();
            Trial { folder, key, places }
        }
        fn from(&self, name: &str) -> PathBuf {
            self.folder.join(name)
        }
        fn there(&self) -> Option<String> {
            std::fs::read_to_string(&self.places.exe).ok()
        }
        fn run(&self) -> Option<String> {
            reg::text(reg::Root::User, &self.key, NAME)
        }
        /// Is Explorer's line there, for the program in its place?
        fn menu(&self) -> bool {
            verbs::there(&self.places.classes, &self.places.exe)
        }
        /// Nothing in between is left behind.
        fn clean(&self) {
            assert!(!self.places.beside("new").exists() && !self.places.beside("old").exists());
        }
    }
    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.key.as_str())) };
            // The one above it goes when it is empty.
            let _ = unsafe { windows::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, w!(r"Software\SuaveTest")) };
        }
    }
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        ALONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn installed_updated_and_removed_twice_each() {
        let _one = alone();
        let t = Trial::new("round");
        for (name, text) in [("one.exe", "one"), ("one.exe", "one"), ("two.exe", "two"), ("one.exe", "one")] {
            install_from(&t.from(name), &t.places).unwrap();
            assert_eq!(done(), ["stop", "start"]);
            assert_eq!(t.there().as_deref(), Some(text));
            assert_eq!(t.run(), Some(format!("\"{}\"", t.places.exe.display())));
            assert!(t.menu());
            t.clean();
        }
        // From its own place there is nothing to copy.
        install_from(&t.places.exe, &t.places).unwrap();
        assert_eq!((t.there().as_deref(), done().len()), (Some("one"), 2));
        for _ in 0..2 {
            uninstall_from(&t.places, true).unwrap();
            assert_eq!(done(), ["stop", "restore"]);
            assert!(!t.places.exe.parent().unwrap().exists() && t.run().is_none() && t.from("home").exists() && !t.menu());
        }
        uninstall_from(&t.places, false).unwrap();
        assert!(!t.from("home").exists());
    }
    #[test]
    fn whoever_turned_the_menu_of_explorer_off_keeps_it_off() {
        let _one = alone();
        let mut t = Trial::new("menu");
        t.places.menu = false;
        install_from(&t.from("one.exe"), &t.places).unwrap();
        assert!(!t.menu());
        t.places.menu = true;
        install_from(&t.from("two.exe"), &t.places).unwrap();
        assert!(t.menu());
        // Turned off since, an update takes it away.
        t.places.menu = false;
        install_from(&t.from("one.exe"), &t.places).unwrap();
        assert!(!t.menu());
        uninstall_from(&t.places, false).unwrap();
        done();
    }
    #[test]
    fn a_file_that_is_held_for_a_moment_is_waited_for() {
        let _one = alone();
        use std::os::windows::fs::OpenOptionsExt;
        let t = Trial::new("held");
        let (a, b) = (t.from("one.exe"), t.from("moved.exe"));
        // Nobody else may touch it.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&a).unwrap();
        let begun = std::time::Instant::now();
        let free = std::thread::spawn(move || {
            unsafe { Sleep(250) };
            drop(held);
        });
        patiently(|| std::fs::rename(&a, &b)).unwrap();
        assert!(begun.elapsed().as_millis() >= 200 && b.exists());
        free.join().unwrap();
        // What is not there is not waited for.
        let begun = std::time::Instant::now();
        assert!(patiently(|| std::fs::remove_file(&a)).is_err() && begun.elapsed().as_millis() < 90);
    }
    #[test]
    fn one_that_does_not_start_leaves_everything_as_it_was() {
        let _one = alone();
        let t = Trial::new("broken");
        assert!(install_from(&t.from("broken.exe"), &t.places).is_err());
        assert_eq!(done(), ["stop", "start", "stop", "restore"]);
        assert!(!t.places.exe.parent().unwrap().exists() && t.run().is_none() && !t.menu());
        // Over one that works, that one comes back and runs again.
        install_from(&t.from("one.exe"), &t.places).unwrap();
        done();
        assert!(install_from(&t.from("broken.exe"), &t.places).is_err());
        assert_eq!(done(), ["stop", "start", "stop", "start"]);
        assert_eq!((t.there().as_deref(), t.run().is_some()), (Some("one"), true));
        t.clean();
        // Why is written down before the old one starts again, for it to say.
        assert_eq!(first_line(&t.places.said).as_deref(), Some("It does not start."));
        assert!(!t.places.said.with_file_name(REPLACED).exists());
        install_from(&t.from("two.exe"), &t.places).unwrap();
        assert!(t.places.said.with_file_name(REPLACED).exists());
        done();
    }
    #[test]
    fn interrupted_ones_can_be_repeated() {
        let _one = alone();
        let t = Trial::new("half");
        // The power went after the old one was put aside.
        create_dir_all(t.places.exe.parent().unwrap()).unwrap();
        write(t.places.beside("old"), "one").unwrap();
        write(t.places.beside("new"), "tw").unwrap();
        install_from(&t.from("two.exe"), &t.places).unwrap();
        assert_eq!(t.there().as_deref(), Some("two"));
        t.clean();
        // The folder of somebody who keeps something in it stays.
        write(t.places.beside("txt"), "theirs").unwrap();
        uninstall_from(&t.places, false).unwrap();
        assert!(t.places.beside("txt").exists() && !t.places.exe.exists());
    }
    #[test]
    fn only_one_installs_at_a_time() {
        const NAME: PCWSTR = w!("Local\\Suave.Test.Setup");
        let taken = || std::thread::spawn(|| Turn::take(NAME).map(|t| t.is_some())).join().unwrap();
        let first = Turn::take(NAME).unwrap();
        assert!(taken().unwrap_err().contains("at this very moment"));
        drop(first);
        assert_eq!(taken(), Ok(true));
        // One that ends without a word holds up nobody.
        std::thread::spawn(|| std::mem::forget(Turn::take(NAME))).join().unwrap();
        assert_eq!(taken(), Ok(true));
    }
    #[test]
    fn one_that_cannot_be_ended_is_left_alone() {
        let _one = alone();
        let mut t = Trial::new("stuck");
        install_from(&t.from("one.exe"), &t.places).unwrap();
        t.places.stop = |_| Err("no".into());
        done();
        assert!(install_from(&t.from("two.exe"), &t.places).is_err() && uninstall_from(&t.places, false).is_err());
        assert_eq!((done().len(), t.there().as_deref(), t.run().is_some()), (0, Some("one"), true));
        t.clean();
    }
    #[test]
    fn a_taskbar_that_does_not_answer_can_be_asked_again() {
        let _one = alone();
        let mut t = Trial::new("busy");
        install_from(&t.from("one.exe"), &t.places).unwrap();
        t.places.restore = || Err("busy".into());
        assert_eq!(uninstall_from(&t.places, false), Err("busy".into()));
        // It does not start again by itself, but it is there to be run again, with what it has written down.
        assert!(t.run().is_none() && t.places.exe.exists() && t.from("home").exists());
        t.places.restore = || Ok(());
        uninstall_from(&t.places, false).unwrap();
        assert!(!t.places.exe.exists() && !t.from("home").exists());
        // And an installation that failed does not claim that all is well.
        t.places.restore = || Err("busy".into());
        let e = install_from(&t.from("broken.exe"), &t.places).unwrap_err();
        assert!(e.contains("busy") && !e.contains("as it was"), "{e}");
    }
    /// As with `suave --update`: the process that waits runs from the file that is replaced.
    #[test]
    fn one_that_waits_for_the_installer_is_spared_and_its_file_moved() {
        let _one = alone();
        let t = Trial::new("waiting");
        let folder = t.places.exe.parent().unwrap();
        create_dir_all(folder).unwrap();
        // A program of Windows that does nothing for a while, under our name.
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        std::fs::copy(system.join("PING.EXE"), &t.places.exe).unwrap();
        let mut waiting = std::process::Command::new(&t.places.exe).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let seen = running(folder).contains(&waiting.id());
        let _ = SPARED.set(waiting.id());
        let spared = !running(folder).contains(&waiting.id());
        let done = install_from(&t.from("two.exe"), &t.places);
        let _ = waiting.kill();
        let _ = waiting.wait();
        let moved = std::env::temp_dir().join(format!("suave-removed-{}.tmp", std::process::id()));
        assert!(moved.exists());
        let _ = std::fs::remove_file(moved);
        assert!(seen && spared && done.is_ok(), "{seen} {spared} {done:?}");
        assert_eq!(t.there().as_deref(), Some("two"));
        t.clean();
    }
    #[test]
    fn only_what_is_known_is_done_when_removing() {
        let kept = |s: &str| super::kept(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!([kept(""), kept("--keep"), kept("--Keep")], [Some(false), Some(true), Some(true)]);
        for s in ["-keep", "--keep-settings", "--help", "--keep --now", "keep"] {
            assert_eq!(kept(s), None, "{s}");
        }
    }
    #[test]
    fn a_task_that_stays_does_not_keep_the_rest() {
        let _one = alone();
        let mut t = Trial::new("task-stays");
        install_from(&t.from("one.exe"), &t.places).unwrap();
        t.places.untask = |p| not_at_sign_in(p).and(Err("the task stays".into()));
        let e = uninstall_from(&t.places, false).unwrap_err();
        assert!(e.contains("the task stays"), "{e}");
        assert!(!t.places.exe.exists() && !t.from("home").exists() && t.run().is_none());
    }
    #[test]
    fn only_our_own_task_is_taken_away_or_spoken_of() {
        let exe = Path::new(r"C:\Users\Ann\AppData\Local\Programs\Suave\suave.exe");
        let ours = task_text("S-1-5-21-1", exe);
        let theirs = task_text("S-1-5-21-2", Path::new(r"C:\Users\Ben\AppData\Local\Programs\Suave\suave.exe"));
        let refused = || Err(E_ACCESSDENIED.into());
        // Another's, or one that cannot be read: it is not touched, and nothing is said.
        for text in [Some(theirs.as_str()), Some("<Task/>"), None] {
            assert_eq!(remove_task("Suave", text, exe, || panic!("not ours")), Ok(()));
        }
        assert_eq!(remove_task("Suave", Some(&ours), exe, || Ok(())), Ok(()));
        assert_eq!(remove_task("Suave", Some(&ours.to_uppercase()), exe, || Err(ERROR_FILE_NOT_FOUND.to_hresult().into())), Ok(()));
        assert!(remove_task("Suave", Some(&ours), exe, refused).is_err_and(|e| e.contains("schtasks /delete /tn Suave /f")));
        assert!(remove_task("Suave", Some(&ours), exe, || Err(E_FAIL.into())).is_err_and(|e| e.contains("still in the Task Scheduler")));
    }
    #[test]
    fn a_running_program_is_moved_to_where_it_can_be() {
        let _one = alone();
        let t = Trial::new("move");
        let goal = t.from("home");
        // Another drive refuses in the same way as a folder that is not there.
        assert!(move_out(&t.from("one.exe"), [t.from("none"), goal.clone()].into_iter()));
        assert!(!t.from("one.exe").exists() && goal.join(format!("suave-removed-{}.tmp", std::process::id())).exists());
        assert!(!move_out(&t.from("two.exe"), [t.from("none")].into_iter()) && t.from("two.exe").exists());
    }
    #[test]
    fn folders_with_odd_letters_do_not_break_the_task() {
        let s = task_text("S-1-5-21-1", Path::new(r"C:\Users\Tom & Ann\suave.exe"));
        assert!(s.contains(r"<UserId>S-1-5-21-1</UserId>") && s.contains(r"<Command>C:\Users\Tom &amp; Ann\suave.exe</Command>"));
        // Whoever follows its description does not lose their settings.
        assert!(s.contains("--uninstall --keep"));
    }
    #[test]
    fn windows_knows_who_we_are() {
        // S-1-5-21-... for accounts of this computer or a domain, S-1-12-1-... for those of work or school in the cloud.
        assert!(me().unwrap().starts_with("S-1-"));
    }
    #[test]
    fn one_that_cannot_be_copied_changes_nothing() {
        let _one = alone();
        let t = Trial::new("no-copy");
        let e = install_from(&t.from("none.exe"), &t.places).unwrap_err();
        assert!(e.contains("could not be copied"), "{e}");
        assert!(done().is_empty() && !t.places.exe.parent().unwrap().exists() && t.run().is_none());
        // Over one that is there, it stays and is not even ended.
        install_from(&t.from("one.exe"), &t.places).unwrap();
        done();
        assert!(install_from(&t.from("none.exe"), &t.places).is_err());
        assert_eq!((done().len(), t.there().as_deref(), t.run().is_some()), (0, Some("one"), true));
        t.clean();
    }
    /// Held open so that nobody can move or delete it.
    fn held(file: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(1).open(file).unwrap()
    }
    #[test]
    fn one_that_cannot_be_put_in_its_place_leaves_the_old_one_running() {
        let _one = alone();
        let t = Trial::new("no-move");
        install_from(&t.from("one.exe"), &t.places).unwrap();
        done();
        let hold = held(&t.places.exe);
        let e = install_from(&t.from("two.exe"), &t.places).unwrap_err();
        drop(hold);
        assert!(e.contains("could not be put in its place") && e.contains("as it was"), "{e}");
        assert_eq!(done(), ["stop", "stop", "start"]);
        assert_eq!(t.there().as_deref(), Some("one"));
        t.clean();
    }
    #[test]
    fn when_the_old_one_does_not_start_either_the_taskbar_comes_back() {
        let _one = alone();
        let t = Trial::new("both-broken");
        create_dir_all(t.places.exe.parent().unwrap()).unwrap();
        write(&t.places.exe, "broken").unwrap();
        let e = install_from(&t.from("broken.exe"), &t.places).unwrap_err();
        assert!(e.contains("does not start now either"), "{e}");
        // The guard is ended before the taskbar is given back, and it stays for the next sign-in.
        assert_eq!(done(), ["stop", "start", "stop", "start", "stop", "restore"]);
        assert!(t.places.exe.exists() && t.run().is_some());
    }
    #[test]
    fn where_windows_lets_nothing_start_at_sign_in_it_is_taken_back() {
        let _one = alone();
        let mut t = Trial::new("no-run");
        // No key has a name this long.
        t.places.run = format!(r"{}\{}", t.key, "x".repeat(300));
        let e = install_from(&t.from("one.exe"), &t.places).unwrap_err();
        assert!(e.contains("start when you sign in") && e.ends_with("as it was before."), "{e}");
        assert_eq!(done(), ["stop", "stop", "restore"]);
        assert!(!t.places.exe.parent().unwrap().exists());
        // What could not be undone is said, all of it.
        t.places.untask = |_| Err("the task stays".into());
        t.places.restore = || Err("busy".into());
        let e = install_from(&t.from("one.exe"), &t.places).unwrap_err();
        assert!(e.contains("\n  the task stays\n  busy") && !e.contains("as it was"), "{e}");
    }
    #[test]
    fn what_cannot_be_deleted_is_named() {
        let _one = alone();
        let t = Trial::new("left");
        install_from(&t.from("one.exe"), &t.places).unwrap();
        let (exe, settings) = (held(&t.places.exe), held(&t.from("home").join("settings")));
        let e = uninstall_from(&t.places, false).unwrap_err();
        drop((exe, settings));
        assert!(e.contains("This file could not be deleted") && e.contains("settings, to-do list and calendar"), "{e}");
        // All that could be done has been.
        assert!(t.run().is_none() && !t.menu());
        uninstall_from(&t.places, false).unwrap();
        assert!(!t.places.exe.exists() && !t.from("home").exists());
        done();
    }
    #[test]
    fn why_it_did_not_work_is_kept_until_it_does() {
        let _one = alone();
        let t = Trial::new("why");
        let said = t.from("new").join("setup-said");
        assert_eq!(first_line(&said), None);
        assert_eq!(tell(&Err("\n   \n  It does not start.  \n  Everything is as it was before.".into()), &said), 1);
        assert_eq!(first_line(&said).as_deref(), Some("It does not start."));
        // Short enough for the About page, counted in letters.
        tell(&Err("ü".repeat(500)), &said);
        assert_eq!(first_line(&said), Some("ü".repeat(120)));
        write(&said, " \n\n").unwrap();
        assert_eq!(first_line(&said), None);
        assert_eq!(tell(&Ok(()), &said), 0);
        assert!(!said.exists());
    }
    #[test]
    fn other_arguments_are_not_for_the_installer() {
        let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        for s in ["", "suave.exe", "suave.exe --whole", "suave.exe --Install", "suave.exe install --uninstall"] {
            assert_eq!(answer(&args(s)), None, "{s}");
        }
    }
    #[test]
    fn only_windows_10_and_older_are_too_old() {
        let old = |b: &str| before_11(Some(b.into()));
        assert!(old("19045") && old("21999") && !old("22000") && !old("26100"));
        assert!(!old("") && !old("not a number") && !before_11(None));
    }
    #[test]
    fn nobody_is_installed_for_somebody_else() {
        for (here, me) in [("Ann", "ann"), ("JÖRG", "jörg"), ("", "Ann"), ("Ann", "")] {
            assert_eq!(same_person(here, me), Ok(()), "{here} {me}");
        }
        let e = same_person("Ann", "Admin").unwrap_err();
        assert!(e.contains("belongs to Admin, but Ann is signed in"), "{e}");
    }
    #[test]
    fn the_installed_copy_is_the_one_in_its_place() {
        let _one = alone();
        assert!(place().ends_with(r"Programs\Suave\suave.exe"));
        assert!(!installed() && !is_installed_one(0));
        let t = Trial::new("same");
        let one = t.from("one.exe");
        assert!(same(&one, &t.from("home").join("..").join("ONE.exe")));
        assert!(!same(&one, &t.from("two.exe")));
        // Of files that are not there only the text is compared.
        assert!(same(&t.from("None.exe"), &t.from("none.exe")) && !same(&one, &t.from("none.exe")));
    }
    #[test]
    fn what_holds_the_name_of_the_turn_otherwise_does_not_stop_anybody() {
        const NAME: PCWSTR = w!("Local\\Suave.Test.NotAMutex");
        let other = unsafe { Owned::new(windows::Win32::System::Threading::CreateEventW(None, true, false, NAME).unwrap()) };
        assert!(Turn::take(NAME).is_ok_and(|t| t.is_none()));
        drop(other);
        assert!(Turn::take(NAME).is_ok_and(|t| t.is_some()));
    }
    #[test]
    fn neither_we_nor_programs_from_elsewhere_count_as_running_copies() {
        let _one = alone();
        let t = Trial::new("running");
        assert!(running(&t.folder).is_empty());
        assert!(!running(std::env::current_exe().unwrap().parent().unwrap()).contains(&std::process::id()));
        const CLASS: PCWSTR = w!("Suave.Test.Owned");
        unsafe {
            unsafe extern "system" fn dull(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(h, m, w, l) }
            }
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(dull), lpszClassName: CLASS, ..Default::default() });
            let h = CreateWindowExW(WS_EX_NOACTIVATE, CLASS, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            assert!(owners(CLASS).is_empty());
            DestroyWindow(h).unwrap();
        }
    }
    #[test]
    fn a_new_file_that_is_still_held_is_started_once_it_is_free() {
        // What Windows says, one try after the other, and then what comes of it and how often it was asked.
        let tried = |all: &[Result<u8, i32>]| {
            let mut n = 0;
            let done = super::started(
                || {
                    n += 1;
                    all[(n - 1).min(all.len() - 1)]
                },
                || {},
            );
            (done, n)
        };
        assert_eq!(tried(&[Ok(1)]), (Some(1), 1));
        assert_eq!(tried(&[Err(32), Err(5), Ok(2)]), (Some(2), 3), "held by a scanner for a moment");
        assert_eq!(tried(&[Err(32)]), (None, 8), "not for ever");
        assert_eq!(tried(&[Err(225), Ok(1)]), (None, 1), "the scanner has decided");
        assert_eq!(tried(&[Err(2), Ok(1)]), (None, 1), "there is no such file");
    }
    #[test]
    fn a_program_that_is_not_there_does_not_start() {
        // With administrator rights it would be Explorer that is asked, which may open a window.
        if !with_rights() {
            assert!(start(Path::new(r"C:\nowhere at all\suave.exe")).is_err());
        }
    }
    /// With the real Task Scheduler, but only asking it.
    #[test]
    fn a_task_that_is_not_there_is_neither_found_nor_missed() {
        let _one = alone();
        let mut t = Trial::new("no-task");
        let name = format!("SuaveTest-none-{}", std::process::id());
        if let Ok(folder) = tasks() {
            assert!(!is_there(&folder, &name, &t.places.exe));
        }
        t.places.task = Some(name);
        reg::set_text(&t.places.run, NAME, "x").unwrap();
        assert_eq!(not_at_sign_in(&t.places), Ok(()));
        assert_eq!(t.run(), None);
    }
    /// With the real Task Scheduler: a task that would do nothing, for a moment.
    #[test]
    #[ignore]
    fn a_task_for_oneself_needs_no_administrator() {
        let name = format!("SuaveTest-{}", std::process::id());
        let t = Instant::now();
        let (folder, exe, id) = (tasks().unwrap(), Path::new(r"C:\Windows\System32\whoami.exe"), BSTR::from(name.as_str()));
        // First without our rights, as an older one may be.
        let none = VARIANT::default();
        let plain = unsafe { folder.RegisterTask(&id, &BSTR::from(task_text(&me().unwrap(), exe)), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none) };
        let rights = || unsafe { folder.GetTask(&id).and_then(|t| t.GetSecurityDescriptor(7)) };
        let before = rights();
        let made = make_task(&folder, &name, exe);
        let again = make_task(&folder, &name, exe);
        let after = rights();
        let xml = unsafe { folder.GetTask(&id).and_then(|t| t.Xml()) };
        let found = [is_there(&folder, &name, exe), is_there(&folder, &name, Path::new(r"C:\other.exe"))];
        let _one = alone();
        let mut trial = Trial::new("task");
        trial.places.task = Some(name.clone());
        // It is taken away as the task of the file it starts.
        trial.places.exe = exe.into();
        let p = &trial.places;
        let gone = (not_at_sign_in(p), not_at_sign_in(p));
        println!("{:?}\n{}\nbefore {before:?}\nafter {after:?}", t.elapsed(), xml.unwrap());
        assert_eq!(found, [true, false]);
        assert!(after.unwrap().to_string().contains(&format!("(A;;FA;;;{})", me().unwrap())));
        assert!(plain.is_ok() && made.is_ok() && again.is_ok() && gone.0.is_ok() && gone.1.is_ok(), "{gone:?}");
        assert!(unsafe { folder.GetTask(&id) }.is_err());
    }
}
