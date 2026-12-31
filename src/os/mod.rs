//! What Suave has to ask Windows. Whatever may take time has a thread of its own and posts what it finds.
#![allow(dead_code)]
pub mod apps;
pub mod asked;
pub mod away;
pub mod battery;
pub mod bin;
pub mod clip;
pub mod consent;
pub mod downloads;
pub mod drag;
pub mod dress;
pub mod edge;
pub mod explorer;
pub mod falls;
pub mod feeds;
pub mod files;
pub mod gauges;
pub mod glance;
pub mod history;
pub mod jump;
pub mod keys;
pub mod light;
pub mod load;
pub mod media;
pub mod net;
pub mod night;
pub mod paper;
pub mod pick;
pub mod picture;
pub mod place;
pub mod power;
pub mod reg;
pub mod session;
pub mod snap;
pub mod sound;
pub mod tabs;
pub mod taskbar;
pub mod toast;
pub mod tongue;
pub mod tray;
pub mod update;
pub mod verbs;
pub mod vitals;
pub mod ways;
pub mod window;
pub mod zones;

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED};
use windows::Win32::System::Console::{FreeConsole, GetConsoleMode, GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimePreciseAsFileTime};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where a thread hands over what it has found.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

/// A thread that may use COM. It asks for little stack: there are a dozen of them and they do small things.
pub fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let begun = std::thread::Builder::new().name(name.to_owned()).stack_size(256 << 10).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        work()
    });
    debug_assert!(begun.is_ok(), "no thread for {name}");
}

/// Belong to no console any more. Windows closes what it had given us to read and write there, but the numbers of it stay with the process:
/// a program started later would be handed something that is gone, which Windows refuses, and whatever is opened next may get the same
/// number and be written into. So they are forgotten as well. A file that somebody has given us to write into stays.
pub fn leave_console() {
    unsafe {
        let all = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| (which, GetStdHandle(which).unwrap_or_default()));
        let of_console = all.map(|(_, h)| GetConsoleMode(h, &mut Default::default()).is_ok());
        let _ = FreeConsole();
        for ((which, h), console) in all.into_iter().zip(of_console) {
            if console || GetHandleInformation(h, &mut 0).is_err() {
                let _ = SetStdHandle(which, HANDLE::default());
            }
        }
    }
}

/// For finding out where the time goes at the start: with SUAVE_TRACE set to a file, a line for each step with the milliseconds since the
/// process was made. Otherwise nothing.
pub fn trace(what: &str) {
    let Some(file) = std::env::var_os("SUAVE_TRACE") else { return };
    let mut t = [FILETIME::default(); 4];
    let now = unsafe {
        let [made, b, c, d] = &mut t;
        let _ = GetProcessTimes(GetCurrentProcess(), made, b, c, d);
        GetSystemTimePreciseAsFileTime()
    };
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
        let _ = writeln!(f, "{:8.1} ms  {} {what}", n(now).saturating_sub(n(t[0])) as f64 / 1e4, std::process::id());
    }
}

/// Handles of windows travel between threads as plain numbers.
pub fn hwnd(id: isize) -> HWND {
    HWND(id as *mut _)
}
pub fn id(h: HWND) -> isize {
    h.0 as isize
}
/// Up to the first zero.
pub fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
/// A text that Windows made for us and that we have to give back.
pub fn owned(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}
/// `C:\Tools\some.app.exe` is "some.app".
pub fn stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(a, _)| if a.is_empty() { name } else { a }).to_owned()
}
/// Written beside it and on the disk before it takes its place: whatever happens, there is the old one or the new one.
pub fn write_whole(file: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    let mut f = std::fs::File::create(&new)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&new, file)
}
/// The folder of Windows.
pub fn windows() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from)
}
/// The folder for everything Suave writes down.
pub fn home() -> PathBuf {
    let given = std::env::var_os("SUAVE_HOME").map(PathBuf::from);
    given.or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Suave"))).unwrap_or_else(std::env::temp_dir)
}
/// Now, in seconds since 1970, as the clock on the wall counts them.
pub fn now() -> i64 {
    let t = since_1970(&unsafe { GetLocalTime() });
    #[cfg(feature = "tour")]
    let t = t + pretended(t);
    t
}
/// For a tour: with `SUAVE_CLOCK=86390` the clock stands so many seconds after midnight when it begins, here ten seconds before the next one.
#[cfg(feature = "tour")]
fn pretended(t: i64) -> i64 {
    static BY: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *BY.get_or_init(|| std::env::var("SUAVE_CLOCK").ok().and_then(|v| v.parse::<i64>().ok()).map_or(0, |v| v - t.rem_euclid(86_400)))
}
/// By how many seconds the clock on the wall is ahead of Greenwich: whole quarters of an hour.
pub fn ahead() -> i64 {
    let world = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // Between the two looks at the clock a second may have passed. A tour that pretends the time keeps the zone.
    let wall = since_1970(&unsafe { GetLocalTime() });
    (wall - world + 450).div_euclid(900) * 900
}
/// When that was by the clock on the wall, in seconds as `now` counts them; `at`: in steps of 100 ns since 1601 in Greenwich. By the
/// rules of that day, also when the clock has been put forward or back since.
pub fn wall(at: i64) -> Option<i64> {
    let ft = FILETIME { dwLowDateTime: at as u32, dwHighDateTime: (at >> 32) as u32 };
    let (mut world, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&ft, &mut world).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &world, &mut here).ok()?;
    }
    Some(since_1970(&here))
}
fn since_1970(t: &SYSTEMTIME) -> i64 {
    // Days since 1970: years begin in March here, so that the leap day is the last of the year.
    let (y, m) = if t.wMonth > 2 { (t.wYear as i64, t.wMonth as i64 - 3) } else { (t.wYear as i64 - 1, t.wMonth as i64 + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + t.wDay as i64 - 719_469;
    days * 86_400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub id: isize,
    /// In pixels.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub main: bool,
}
/// How large the shell is drawn on a screen: as large as Windows was told to draw everything, but never so large that its panels no longer fit
/// beside or under the bar.
fn fitting(w: i32, h: i32, scale: f32) -> f32 {
    const LEAST: (f32, f32) = (900.0, 500.0);
    scale.min(w as f32 / LEAST.0).min(h as f32 / LEAST.1).max(0.5)
}
/// All screens, the main one first.
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(m, &mut i).as_bool() {
                let (mut dpi, mut same) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
                let r = i.rcMonitor;
                let s = Screen {
                    id: m.0 as isize,
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    scale: fitting(r.right - r.left, r.bottom - r.top, dpi as f32 / 96.0),
                    main: i.dwFlags & MONITORINFOF_PRIMARY != 0,
                };
                (*(out.0 as *mut Vec<Screen>)).push(s);
            }
            TRUE
        }
    }
    let mut all: Vec<Screen> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize));
    }
    all.sort_by_key(|s| !s.main);
    #[cfg(feature = "tour")]
    {
        pretend(&mut all);
        if let (true, Some(m)) = (all.len() == 1 && std::env::var_os("SUAVE_SECOND").is_some(), all.first().cloned()) {
            all.push(Screen { id: SECOND, x: m.x + m.w, main: false, ..m });
        }
        if ALONE.load(std::sync::atomic::Ordering::SeqCst) {
            all.truncate(1);
        }
    }
    all
}
/// For a tour: as if all other screens had been unplugged.
#[cfg(feature = "tour")]
pub static ALONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// For a tour on a computer with one screen: with `SUAVE_SECOND` there is another one beside it, that nobody sees.
#[cfg(feature = "tour")]
const SECOND: isize = -77;
/// For a tour the main screen can be another one: `SUAVE_AS=1280x720x1.5` is as wide, as high and as large as that.
#[cfg(feature = "tour")]
fn pretend(all: &mut [Screen]) {
    let n: Vec<f32> = std::env::var("SUAVE_AS").unwrap_or_default().split('x').filter_map(|v| v.parse().ok()).collect();
    if let ([w, h, scale], Some(s)) = (&n[..], all.first_mut()) {
        (s.w, s.h, s.scale) = (*w as i32, *h as i32, fitting(*w as i32, *h as i32, *scale));
    }
}
/// The screen a window is on, or most of it.
pub fn screen_of(window: isize) -> isize {
    unsafe { MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST) }.0 as isize
}
/// The screen this place is on, or the nearest to it.
pub fn screen_below((x, y): (i32, i32)) -> isize {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }.0 as isize
}
/// The number Windows has for a screen, as in DISPLAY2. It is the same again when the screen has been off.
pub fn screen_number(screen: isize) -> u32 {
    #[cfg(feature = "tour")]
    if screen == SECOND {
        return 77;
    }
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let _ = unsafe { GetMonitorInfoW(HMONITOR(screen as *mut _), &mut i.monitorInfo) };
    i.szDevice.iter().filter(|c| (48..58).contains(*c)).fold(0, |n, c| n.wrapping_mul(10).wrapping_add(*c as u32 - 48))
}
/// How many pictures a second a screen shows.
pub fn rate(screen: isize) -> u32 {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        let known = GetMonitorInfoW(HMONITOR(screen as *mut _), &mut i.monitorInfo).as_bool();
        let told = known && EnumDisplaySettingsW(PCWSTR(i.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).as_bool();
        // 0 and 1 mean that Windows does not know either.
        if told && m.dmDisplayFrequency > 1 {
            m.dmDisplayFrequency
        } else {
            60
        }
    }
}
/// The part of a screen that windows may fill: left, top, width, height.
pub fn room(screen: isize) -> Option<(i32, i32, i32, i32)> {
    #[cfg(feature = "tour")]
    if screen == SECOND || std::env::var_os("SUAVE_AS").is_some() {
        return screens().into_iter().find(|s| s.id == screen).map(|s| (s.x, s.y, s.w, s.h));
    }
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(HMONITOR(screen as *mut _), &mut i) }.as_bool();
    let r = i.rcWork;
    known.then_some((r.left, r.top, r.right - r.left, r.bottom - r.top))
}

/// What has been chosen for all of Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wishes {
    pub dark: bool,
    pub motion: bool,
    pub transparency: bool,
    pub contrast: bool,
}
pub fn wishes() -> Wishes {
    const LOOK: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let on = |name: &str| reg::number(reg::Root::User, LOOK, name).unwrap_or(1) != 0;
    let mut motion = BOOL(1);
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut motion as *mut _ as _), Default::default());
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, Some(&mut contrast as *mut _ as _), Default::default());
    }
    Wishes { dark: !on("AppsUseLightTheme"), motion: motion.as_bool(), transparency: on("EnableTransparency"), contrast: contrast.dwFlags.contains(HCF_HIGHCONTRASTON) }
}

/// A program that comes with Windows, by its whole path. By its name alone Windows would look for it in the folder we were started from
/// first, where anybody could have put another one.
pub fn tool(name: &str) -> String {
    let mut at = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut at)) } as usize;
    let system = String::from_utf16_lossy(&at[..n.min(at.len())]);
    match name {
        // It lies one above the others.
        "explorer.exe" => format!(r"{}\explorer.exe", system.rsplit_once('\\').map_or(system.as_str(), |s| s.0)),
        "powershell.exe" => format!(r"{system}\WindowsPowerShell\v1.0\powershell.exe"),
        // An app from the Store, which Windows gives a name of its own for each user.
        "wt.exe" => format!(r"{}\Microsoft\WindowsApps\wt.exe", std::env::var("LOCALAPPDATA").unwrap_or_default()),
        _ => format!(r"{system}\{name}"),
    }
}
/// The folder in which it begins, as from Explorer: a file in its own, for it may look for others beside it. All else with the person, and not where
/// we happen to have been started.
fn begins_in(what: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(what);
    let own = if path.is_absolute() && path.extension().is_some() { path.parent() } else { None };
    own.map(Into::into).or_else(|| std::env::var_os("USERPROFILE").map(Into::into)).unwrap_or_default()
}
/// Open a file, a folder, an address or a page of the settings with whatever is meant for it. It comes back when that has been started,
/// so that the thread that asks may end. Never on the thread that draws: see `open_apart`.
pub fn open(what: &str) -> bool {
    apps::refresh_variables();
    let (file, begins) = (HSTRING::from(what), HSTRING::from(begins_in(what).as_path()));
    let ask = |quiet: u32| {
        let mut how = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | quiet,
            lpFile: PCWSTR(file.as_ptr()),
            lpDirectory: PCWSTR(begins.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut how) }
    };
    // Without a box about what is not there. Where no program is chosen for it yet, Windows is let ask which one.
    match ask(SEE_MASK_FLAG_NO_UI) {
        Err(e) if e.code() == ERROR_NO_ASSOCIATION.to_hresult() => ask(0).is_ok(),
        done => done.is_ok(),
    }
}
/// Open it without the thread that draws waiting for it: a page of the settings or a web address can take some hundred milliseconds,
/// the first time most. Hand on the right to come to the front before this (`window::allow`), while it is still ours.
pub fn open_apart(what: impl Into<String>) {
    let what = what.into();
    apart("open", move || {
        open(&what);
    });
}
/// A thread for opening something. The shell of Windows wants COM in this way, and not in that of `spawn`.
pub fn apart(name: &str, work: impl FnOnce() + Send + 'static) {
    let begun = std::thread::Builder::new().name(name.to_owned()).stack_size(256 << 10).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        work()
    });
    debug_assert!(begun.is_ok(), "no thread for {name}");
}
/// Windows lets a program take the keyboard only in answer to an input of its own. This is one: a key that no program knows.
pub fn earn_focus() {
    let key = |up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    unsafe { SendInput(&[key(false), key(true)], size_of::<INPUT>() as i32) };
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_file_begins_in_its_own_folder() {
        let home = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        assert_eq!(begins_in(r"C:\A b\build\clean.bat"), std::path::PathBuf::from(r"C:\A b\build"));
        for other in ["ms-settings:about", "https://example.org/a.html", "taskmgr.exe", r"C:\Some folder", ""] {
            assert_eq!(begins_in(other), home, "{other}");
        }
    }
    #[test]
    fn what_is_opened_has_a_thread_of_its_own_as_the_shell_of_windows_wants_it() {
        use windows::Win32::System::Com::{CoGetApartmentType, APTTYPE, APTTYPEQUALIFIER, APTTYPE_MAINSTA, APTTYPE_STA};
        let (say, hear) = std::sync::mpsc::channel();
        apart("opening", move || {
            let (mut kind, mut how) = (APTTYPE::default(), APTTYPEQUALIFIER::default());
            let known = unsafe { CoGetApartmentType(&mut kind, &mut how) }.is_ok();
            say.send((std::thread::current().name().map(str::to_owned), known && (kind == APTTYPE_STA || kind == APTTYPE_MAINSTA))).unwrap();
        });
        assert_eq!(hear.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), (Some("opening".to_owned()), true));
        // What is not there is said at once, and no box comes up about it.
        assert!(!open(r"C:\nowhere at all\nothing.suave-test"));
    }
    #[test]
    fn tools_of_windows_are_known_by_their_whole_path() {
        for name in ["taskmgr.exe", "explorer.exe", "powershell.exe", "devmgmt.msc", "diskmgmt.msc"] {
            let p = tool(name);
            assert!(std::path::Path::new(&p).is_absolute() && std::path::Path::new(&p).is_file(), "{p}");
        }
        // Not everybody has this one, but it is never looked for by its name alone.
        assert!(std::path::Path::new(&tool("wt.exe")).is_absolute());
    }
    #[test]
    fn a_stem_loses_the_folder_and_the_ending() {
        for (p, s) in [(r"C:\A b\some.app.exe", "some.app"), ("plain", "plain"), (r"C:\x\.profile", ".profile"), ("a/b.txt", "b"), ("", "")] {
            assert_eq!(stem(p), s);
        }
    }
    #[test]
    fn there_is_a_main_screen() {
        let all = screens();
        assert!(all.first().is_none_or(|s| s.main && s.w > 0 && s.scale > 0.0));
    }
    #[test]
    fn on_a_small_screen_the_shell_is_drawn_smaller_and_elsewhere_as_windows_says() {
        for (w, h, scale) in [(1920, 1080, 1.0), (1920, 1080, 2.0), (1366, 768, 1.5), (1280, 720, 1.25), (3840, 2160, 3.0), (1080, 1920, 1.0)] {
            assert_eq!(fitting(w, h, scale), scale, "{w} {h} {scale}");
        }
        for (w, h, scale) in [(1920, 1080, 2.5), (1280, 720, 1.5), (800, 600, 1.0), (1024, 600, 1.25), (1080, 1920, 1.5)] {
            let k = fitting(w, h, scale);
            assert!(k < scale && w as f32 / k >= 899.9 && h as f32 / k >= 499.9, "{w} {h} {scale}: {k}");
        }
    }
    #[test]
    fn days_are_counted_over_leap_days_and_centuries() {
        let at = |y, m, d| since_1970(&SYSTEMTIME { wYear: y, wMonth: m, wDay: d, ..Default::default() }) / 86_400;
        for (y, m, d, days) in [(1970, 1, 1, 0), (1970, 3, 1, 59), (1972, 2, 29, 789), (1999, 12, 31, 10_956), (2000, 2, 29, 11_016), (2000, 3, 1, 11_017), (2026, 12, 29, 20_816)]
        {
            assert_eq!(at(y, m, d), days, "{y}-{m}-{d}");
        }
        // 2100 is no leap year, 2000 and 2400 are.
        assert_eq!((at(2100, 3, 1) - at(2100, 2, 28), at(2400, 3, 1) - at(2400, 2, 28)), (1, 2));
        let t = SYSTEMTIME { wYear: 1970, wMonth: 1, wDay: 2, wHour: 3, wMinute: 4, wSecond: 5, ..Default::default() };
        assert_eq!(since_1970(&t), 86_400 + 3 * 3600 + 4 * 60 + 5);
        // The clock on the wall is never a day from the one of the world.
        let world = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!((now() - world).abs() < 86_400);
    }
    #[test]
    fn what_windows_hands_over_as_text_is_read_up_to_its_end() {
        assert_eq!(text(&[b'a' as u16, 0xDC00, 0, b'b' as u16]), "a\u{fffd}");
        assert_eq!((text(&[]), text(&[0]), text(&[b'x' as u16])), (String::new(), String::new(), "x".to_owned()));
        assert_eq!(owned(PWSTR::null()), "");
        let made = unsafe { windows::Win32::UI::Shell::SHStrDupW(windows::core::w!("made by Windows")) }.unwrap();
        assert_eq!(owned(made), "made by Windows");
        assert_eq!(id(hwnd(-7)), -7);
    }
    #[test]
    fn a_screen_that_is_not_there_has_no_number_and_the_usual_rate() {
        assert_eq!((screen_number(0), rate(0), room(0)), (0, 60, None));
        let Some(s) = screens().into_iter().next() else { return };
        assert!(screen_number(s.id) >= 1 && rate(s.id) > 1);
        assert_eq!(screen_below((s.x + s.w / 2, s.y + s.h / 2)), s.id);
        // Somewhere far off it is the nearest one, not none.
        assert!(screens().iter().any(|o| o.id == screen_below((-100_000, -100_000))));
        assert!(room(s.id).is_some_and(|(_, _, w, h)| w > 0 && h > 0 && w <= s.w && h <= s.h));
    }
    #[test]
    fn a_thread_of_ours_may_use_com_and_its_steps_can_be_traced() {
        let (say, hear) = std::sync::mpsc::channel();
        spawn("test", move || {
            let com = unsafe {
                windows::Win32::System::Com::CoCreateInstance::<_, windows::Win32::UI::Shell::IShellLinkW>(
                    &windows::Win32::UI::Shell::ShellLink,
                    None,
                    windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
                )
            };
            say.send((std::thread::current().name().map(str::to_owned), com.is_ok())).unwrap();
        });
        assert_eq!(hear.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), (Some("test".to_owned()), true));
        let file = std::env::temp_dir().join(format!("suave-test-trace-{}", std::process::id()));
        trace("not asked for");
        std::env::set_var("SUAVE_TRACE", &file);
        trace("a step of the test");
        std::env::remove_var("SUAVE_TRACE");
        let said = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        let line = said.lines().find(|l| l.ends_with("a step of the test")).unwrap_or_else(|| panic!("{said}"));
        assert!(line.split_whitespace().next().and_then(|ms| ms.parse::<f64>().ok()).is_some_and(|ms| ms >= 0.0), "{line}");
        assert!(line.contains(&format!("ms  {} ", std::process::id())) && !said.contains("not asked for"));
    }
}
