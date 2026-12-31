//! Which programs listen or look right now. Windows keeps a list of who may use the microphone and the camera, and writes into it
//! when each of them began and stopped: one that has not stopped is at it. The registry says when something in the list changes, by
//! an event that the thread which draws waits for along with everything else, so that nothing runs and nothing is asked in between.
use super::reg::{self, Root};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateEventW;

pub const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
pub const MIC: &str = "microphone";
pub const CAMERA: &str = "webcam";
/// Where programs that are not from the Store are listed, by their paths.
const FILES: &str = "NonPackaged";

/// Who is at it right now: a path of a program, or the family name of an app from the Store.
pub fn at_it(list: &str, what: &str) -> Vec<String> {
    at_it_since(list, what, started())
}
/// When Windows was started, in steps of 100 ns since 1601 as the list counts. What had not stopped before that was cut off with the
/// power, and is not at it any more.
fn started() -> u64 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    let now = u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime);
    // The clock may have been put right by a little since.
    now.saturating_sub(unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } * 10_000).saturating_sub(120 * 10_000_000)
}
fn at_it_since(list: &str, what: &str, since: u64) -> Vec<String> {
    let base = format!(r"{list}\{what}");
    // Begun, and not stopped.
    let busy = |key: &str| reg::long(Root::User, key, "LastUsedTimeStop") == Some(0) && reg::long(Root::User, key, "LastUsedTimeStart").is_some_and(|t| t > since);
    let mut all = vec![];
    for name in reg::keys(Root::User, &base) {
        if name == FILES {
            let files = format!(r"{base}\{FILES}");
            all.extend(reg::keys(Root::User, &files).into_iter().filter(|n| busy(&format!(r"{files}\{n}"))).map(|n| n.replace('#', r"\")));
        } else if busy(&format!(r"{base}\{name}")) {
            all.push(name);
        }
    }
    all
}

/// Waits for changes in the lists of the microphone and the camera. The rest of what Windows keeps there, such as who asked where
/// we are, would only wake us for nothing.
pub struct Watch {
    keys: Vec<HKEY>,
    event: HANDLE,
}
impl Watch {
    pub fn new(list: &str) -> Option<Watch> {
        let keys: Vec<HKEY> = [MIC, CAMERA]
            .into_iter()
            .filter_map(|what| {
                let mut key = HKEY::default();
                let path = HSTRING::from(format!(r"{list}\{what}"));
                unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &path, None, KEY_NOTIFY, &mut key) }.is_ok().then_some(key)
            })
            .collect();
        // It resets itself when a wait has seen it.
        let event = unsafe { CreateEventW(None, false, false, None) }.ok();
        let w = Watch { keys, event: event.unwrap_or_default() };
        (event.is_some() && w.arm()).then_some(w)
    }
    /// Ask to be told of the next change. Once told, it has to be asked again, and before looking, or a change could slip by.
    /// False where there is nothing to be told of.
    pub fn arm(&self) -> bool {
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC;
        let asked = self.keys.iter().filter(|k| unsafe { RegNotifyChangeKeyValue(**k, true, what, Some(self.event), true) }.is_ok()).count();
        asked > 0
    }
    /// What is to be waited for.
    pub fn handle(&self) -> isize {
        self.event.0 as isize
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // Closing a key ends what was asked of it.
        unsafe {
            for k in self.keys.drain(..) {
                let _ = RegCloseKey(k);
            }
            if !self.event.is_invalid() {
                let _ = CloseHandle(self.event);
            }
        }
    }
}

/// A name for one of them where nobody knows a better one: "Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe" is
/// "Windows Sound Recorder".
pub fn plain(family: &str) -> String {
    let name = family.split('_').next().unwrap_or(family);
    let name = name.rsplit('.').next().unwrap_or(name);
    let mut out = String::new();
    let mut small = false;
    for c in name.chars() {
        if c.is_uppercase() && small {
            out.push(' ');
        }
        small = c.is_lowercase();
        out.push(c);
    }
    out
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::WaitForSingleObject;

    /// A list of our own, gone afterwards whatever happens.
    struct Place(String);
    impl Place {
        fn new(name: &str) -> Place {
            Place(format!(r"Software\Suave.Test.{name}.{}", std::process::id()))
        }
        fn put(&self, key: &str, start: u64, stop: u64) {
            let path = HSTRING::from(format!(r"{}\{key}", self.0));
            for (name, v) in [("LastUsedTimeStart", start), ("LastUsedTimeStop", stop)] {
                let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &path, &HSTRING::from(name), REG_QWORD.0, Some(v.to_le_bytes().as_ptr() as _), 8) };
                assert!(r.is_ok());
            }
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.as_str())) };
        }
    }
    #[test]
    fn who_has_not_stopped_is_at_it() {
        let p = Place::new("mic");
        let at_it = |list: &str, what: &str| at_it_since(list, what, 0);
        assert_eq!(at_it(&p.0, MIC), Vec::<String>::new());
        p.put(r"microphone\Some.Recorder_abc", 5, 9);
        p.put(r"microphone\NonPackaged\C:#Tools#talk.exe", 7, 0);
        p.put(r"microphone\NonPackaged\C:#Tools#quiet.exe", 3, 4);
        p.put(r"microphone\Never.Used_abc", 0, 0);
        p.put(r"webcam\Some.Camera_abc", 8, 0);
        assert_eq!(at_it(&p.0, MIC), [r"C:\Tools\talk.exe"]);
        assert_eq!(at_it(&p.0, CAMERA), ["Some.Camera_abc"]);
        // One that was cut off with the power long ago.
        assert_eq!(at_it_since(&p.0, MIC, 7), Vec::<String>::new());
        assert!(super::at_it(&p.0, MIC).is_empty());
    }
    #[test]
    fn a_change_is_told_and_nothing_else() {
        let p = Place::new("watch");
        assert!(Watch::new(&p.0).is_none());
        p.put(r"microphone\A_a", 1, 2);
        p.put(r"location\B_b", 1, 2);
        let w = Watch::new(&p.0).expect("watching");
        let told = |ms| unsafe { WaitForSingleObject(w.event, ms) } == WAIT_OBJECT_0;
        assert!(!told(50));
        p.put(r"microphone\A_a", 3, 0);
        assert!(told(2000));
        assert!(w.arm());
        // What was written in two steps may be told of twice; then it is quiet.
        if told(50) {
            assert!(w.arm());
        }
        assert!(!told(50));
        // Another list is none of our business.
        p.put(r"location\B_b", 3, 0);
        assert!(!told(50));
        // A key that comes, far below.
        p.put(r"microphone\NonPackaged\C:#new.exe", 1, 0);
        assert!(told(2000));
    }
    #[test]
    fn a_family_name_becomes_words() {
        assert_eq!(plain("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe"), "Windows Sound Recorder");
        assert_eq!(plain("MSTeams_8wekyb3d8bbwe"), "MSTeams");
        assert_eq!(plain("plain"), "plain");
    }
    /// With the list of this computer, which is only read. No name is shown.
    #[test]
    #[ignore = "reads the list of this computer"]
    fn how_long_a_look_takes() {
        let t = Instant::now();
        let n = at_it(LIST, MIC).len() + at_it(LIST, CAMERA).len();
        println!("{n} at it, seen in {:?}", t.elapsed());
        assert!(t.elapsed() < Duration::from_millis(100));
        assert!(Watch::new(LIST).is_some());
    }
}
