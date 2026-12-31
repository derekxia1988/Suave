//! The ways to stop for now.
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::Security::*;
use windows::Win32::System::Power::{IsPwrHibernateAllowed, SetSuspendState};
use windows::Win32::System::Shutdown::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Every user may shut the computer down, but a program has to say that it means to.
fn permit() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return;
        }
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut luid).is_ok() {
            let wish = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            let _ = AdjustTokenPrivileges(token, false, Some(&wish), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}
/// Is the session locked just now? Windows tells of every change, but not how it is when somebody begins to listen.
pub fn locked() -> bool {
    use windows::Win32::System::RemoteDesktop::*;
    let (mut found, mut bytes) = (windows::core::PWSTR::null(), 0);
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut found, &mut bytes).is_err() || found.is_null() {
            return false;
        }
        let whole = bytes as usize >= size_of::<WTSINFOEXW>();
        let info = found.0 as *const WTSINFOEXW;
        let locked = whole && (*info).Level == 1 && (*info).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        WTSFreeMemory(found.0 as _);
        locked
    }
}
pub fn lock() {
    let _ = unsafe { LockWorkStation() };
}
/// Asking returns when the computer has woken up again, so not on the thread that draws.
pub fn sleep() {
    super::spawn("sleep", || {
        permit();
        unsafe { SetSuspendState(false, false, false) };
    });
}
/// Is there hibernation on this computer, and may it be used?
pub fn can_hibernate() -> bool {
    unsafe { IsPwrHibernateAllowed() }
}
/// Returns when the computer has woken up again, so not to be asked on the thread that draws.
pub fn hibernate() {
    super::spawn("hibernate", || {
        permit();
        unsafe { SetSuspendState(true, false, false) };
    });
}
/// Programs are asked to close, and those with something unsaved may say no.
pub fn sign_out() {
    let _ = unsafe { ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) };
}
/// Has this window told Windows that it holds back the end of the session, as programs do while they save or wait for an answer?
/// Windows keeps the reason with the window, so asking waits for nobody.
pub fn holds_back(window: isize) -> bool {
    let mut n = 0;
    unsafe { ShutdownBlockReasonQuery(super::hwnd(window), None, &mut n) }.is_ok() && n > 0
}
/// Programs with something unsaved are asked, and may say no.
fn end(how: SHUTDOWN_FLAGS) -> bool {
    permit();
    unsafe { InitiateShutdownW(None, None, 0, how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) == 0 }
}
/// Is the computer to keep a part of itself for a quicker start? Whoever has turned that off, as one does beside another system on the same
/// disk, gets a whole shutdown.
fn quick_start() -> bool {
    const SAID: [&str; 2] = [r"SOFTWARE\Policies\Microsoft\Windows\System", r"SYSTEM\CurrentControlSet\Control\Session Manager\Power"];
    SAID.iter().find_map(|p| super::reg::number(super::reg::Root::Machine, p, "HiberbootEnabled")).is_none_or(|v| v != 0)
}
pub fn restart() {
    end(SHUTDOWN_RESTART);
}
pub fn shut_down() {
    if !quick_start() || !end(SHUTDOWN_POWEROFF | SHUTDOWN_HYBRID) {
        end(SHUTDOWN_POWEROFF);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Another process has to be able to read it, so this starts itself once more to ask. The window is never shown.
    #[test]
    fn a_reason_is_read_from_another_process() {
        const ASK: &str = "SUAVE_TEST_WINDOW";
        if let Some(h) = std::env::var(ASK).ok().and_then(|h| h.parse().ok()) {
            println!("held:{}", holds_back(h));
            return;
        }
        let w: HWND = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_OVERLAPPED, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let other = |expect: &str| {
            let me = std::env::current_exe().unwrap();
            let out = std::process::Command::new(me)
                .args(["--exact", "os::session::tests::a_reason_is_read_from_another_process", "--nocapture"])
                .env(ASK, (w.0 as isize).to_string())
                .output()
                .unwrap();
            assert!(String::from_utf8_lossy(&out.stdout).contains(expect), "{}", String::from_utf8_lossy(&out.stdout));
        };
        other("held:false");
        unsafe { ShutdownBlockReasonCreate(w, &HSTRING::from("Suave tries this")) }.unwrap();
        other("held:true");
        unsafe {
            let _ = ShutdownBlockReasonDestroy(w);
            let _ = DestroyWindow(w);
        }
    }
    /// Only the right of this very process is switched on, as it is before anything is asked of Windows. Nothing is stopped.
    #[test]
    fn the_right_to_shut_down_is_taken_up() {
        let enabled = || unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).expect("token");
            let mut luid = LUID::default();
            LookupPrivilegeValueW(None, w!("SeShutdownPrivilege"), &mut luid).expect("known");
            let mut room = [0u64; 512];
            let mut size = 0;
            GetTokenInformation(token, TokenPrivileges, Some(room.as_mut_ptr() as _), size_of_val(&room) as u32, &mut size).expect("privileges");
            let _ = CloseHandle(token);
            let all = room.as_ptr() as *const TOKEN_PRIVILEGES;
            let first = std::ptr::addr_of!((*all).Privileges) as *const LUID_AND_ATTRIBUTES;
            let held = std::slice::from_raw_parts(first, (*all).PrivilegeCount as usize);
            held.iter().find(|p| p.Luid == luid).map(|p| p.Attributes.0 & SE_PRIVILEGE_ENABLED.0 != 0)
        };
        // Some accounts for services do not have it at all.
        let Some(_) = enabled() else { return };
        permit();
        assert_eq!(enabled(), Some(true));
    }
    #[test]
    fn a_window_that_is_not_there_holds_nothing_back() {
        assert!(!holds_back(0));
        assert!(!holds_back(-1));
        assert!(!holds_back(isize::MAX));
    }
}
