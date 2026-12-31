//! The part of Explorer that paints the wallpaper. Windows allows every program 10,000 drawing objects, and there are versions of Windows whose
//! Explorer keeps a few for every window and tab that was ever opened. After many hours there are none left: the wallpaper turns black and menus
//! stay empty. Nobody but Explorer can give them back, by beginning anew. So we look now and then, and let it begin anew long before that, at a
//! moment when nobody notices: the screens are off or locked, no folder is open and nothing is being copied. Only if there was
//! never such a moment it is said, and then it is for the person to choose.
use super::reg::{self, Root};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, Owned, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How much of what is allowed may be in use before something is said, and before it begins anew when nobody is there.
const FULL: f32 = 0.9;
const EARLY: f32 = 0.5;
/// Formatting a drive, or giving a folder other owners, is done behind one of these.
const DIALOG: PCWSTR = w!("#32770");
/// Not more often than this by itself.
const REST: Duration = Duration::from_secs(6 * 3600);
/// Nobody is there after so many ms without a key or the pointer: longer than most films.
const AWAY: u32 = 3 * 3_600_000;
/// What Windows allows if nobody has changed it.
const USUAL: u32 = 10_000;
const QUOTAS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Windows";

fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
/// The process of the desktop, if it is Explorer's.
fn desktop() -> Option<u32> {
    let p = Some(pid(unsafe { FindWindowW(w!("Progman"), None) }.ok()?)).filter(|p| *p != 0)?;
    // Another shell may have a desktop of the same name.
    super::taskbar::program(p)?.file_name()?.eq_ignore_ascii_case("explorer.exe").then_some(p)
}
fn part(used: [u32; 2], allowed: [Option<u32>; 2]) -> f32 {
    let one = |k: usize| used[k] as f32 / allowed[k].filter(|q| *q >= 256).unwrap_or(USUAL) as f32;
    one(0).max(one(1))
}
/// The Explorer of the desktop, and how much of its room for drawing it uses. Takes some µs.
fn used() -> Option<(u32, f32)> {
    let p = desktop()?;
    let used = unsafe {
        let h = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p).ok()?);
        [GetGuiResources(*h, GR_GDIOBJECTS), GetGuiResources(*h, GR_USEROBJECTS)]
    };
    let allowed = ["GDIProcessHandleQuota", "USERProcessHandleQuota"].map(|n| reg::number(Root::Machine, QUOTAS, n));
    Some((p, part(used, allowed)))
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Need {
    Nothing,
    /// It can begin anew now, and nobody will know.
    Now,
    Say,
}
fn need(part: f32, unseen: impl FnOnce() -> bool) -> Need {
    match part {
        p if p < EARLY => Need::Nothing,
        _ if unseen() => Need::Now,
        p if p >= FULL => Need::Say,
        _ => Need::Nothing,
    }
}
fn nobody_there() -> bool {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut i).as_bool() && GetTickCount().wrapping_sub(i.dwTime) > AWAY }
}
/// See to it that it has room. The number of the one that is nearly full, where the person has to be asked.
/// `dark`: the screens are off or locked, so nobody sees it.
pub fn see_to(dark: bool) -> Option<u32> {
    let (p, part) = used()?;
    match need(part, || (dark || nobody_there()) && ![w!("OperationStatusWindow"), w!("CabinetWClass"), DIALOG].iter().any(|c| has(p, *c))) {
        Need::Nothing => None,
        Need::Now => {
            // A new one that is as full at once has another reason, and a third would not mend it.
            static LAST: Mutex<Option<Instant>> = Mutex::new(None);
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_none_or(|l| l.elapsed() > REST) {
                *last = Some(Instant::now());
                if anew() == Done::Failed {
                    super::falls::note("Explorer was full and could not be started anew");
                }
            }
            None
        }
        Need::Say => Some(p),
    }
}
/// Has it a window of this kind that can be seen? That of a copy means that it copies, moves or deletes something right now, which would stop in
/// the middle.
fn has(p: u32, class: PCWSTR) -> bool {
    unsafe extern "system" fn one(h: HWND, l: LPARAM) -> BOOL {
        let (p, class, found) = unsafe { &mut *(l.0 as *mut (u32, PCWSTR, bool)) };
        let mut name = [0u16; 40];
        let n = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
        if &name[..n] == unsafe { class.as_wide() } && pid(h) == *p && unsafe { IsWindowVisible(h) }.as_bool() {
            *found = true;
        }
        (!*found).into()
    }
    let mut what = (p, class, false);
    let _ = unsafe { EnumWindows(Some(one), LPARAM(&mut what as *mut _ as isize)) };
    what.2
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    Anew,
    /// It is copying files. Nothing was done.
    AtWork,
    Failed,
}
/// End it and have a new one, which Windows starts by itself. Takes some seconds.
pub fn anew() -> Done {
    let Some(old) = desktop() else { return Done::Failed };
    if has(old, w!("OperationStatusWindow")) {
        return Done::AtWork;
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, old).map(|h| Owned::new(h)) else { return Done::Failed };
        // With any other number than 0 Windows takes it for a fall, and starts it again.
        if TerminateProcess(*h, 1).is_err() || WaitForSingleObject(*h, 5000) != WAIT_OBJECT_0 {
            return Done::Failed;
        }
    }
    let wait = |s: u64| {
        let until = Instant::now() + Duration::from_secs(s);
        while Instant::now() < until {
            if desktop().is_some_and(|p| p != old) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    };
    // Where Windows was told not to do that, we do. Without a desktop it becomes the desktop, and does not open a folder.
    let there = wait(6) || super::open(&super::windows().join("explorer.exe").to_string_lossy()) && wait(10);
    if there {
        Done::Anew
    } else {
        Done::Failed
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_fuller_of_the_two_counts() {
        assert_eq!(part([9997, 8001], [Some(10_000), Some(10_000)]), 0.9997);
        assert_eq!(part([100, 9500], [Some(10_000), Some(10_000)]), 0.95);
        // Somebody allows more, and a number that makes no sense is not taken.
        assert_eq!(part([9997, 100], [Some(20_000), None]), 9997.0 / 20_000.0);
        assert_eq!(part([5000, 0], [Some(0), None]), 0.5);
    }
    #[test]
    fn nobody_is_at_work_in_a_process_that_is_not_there() {
        assert!(!has(u32::MAX, w!("OperationStatusWindow")));
    }
    #[test]
    fn it_begins_anew_early_if_nobody_sees_it_and_is_only_said_late() {
        assert_eq!(need(0.4, || panic!("not even looked")), Need::Nothing);
        assert_eq!((need(0.6, || true), need(0.6, || false)), (Need::Now, Need::Nothing));
        assert_eq!((need(0.95, || true), need(0.95, || false)), (Need::Now, Need::Say));
    }
    #[test]
    #[ignore = "looks at the Explorer of this computer"]
    fn how_full_it_is() {
        println!("{:?}, nobody there: {}", used(), nobody_there());
    }
}
