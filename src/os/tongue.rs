//! The keyboard layouts: which there are, and which the window in front types with. Nothing here is asked on a clock. A new front
//! window is asked, so is it after Windows has told its shell of another layout and after the hook has seen the keys that change it.
use super::reg::{self, Root};
use super::{hwnd, text};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Globalization::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::*;

/// One layout. `id` is Windows' handle of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tongue {
    pub id: u32,
    /// "EN"
    pub short: String,
    /// "GB", to tell two of one language apart.
    pub land: String,
    /// "English (United Kingdom)"
    pub name: String,
    /// "United States-International"
    pub keys: String,
}

const LAYOUTS: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";

/// All there are, in the order Windows lists them.
pub fn all() -> Vec<u32> {
    let mut list = [HKL::default(); 32];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut list)) }.max(0) as usize;
    list[..n.min(list.len())].iter().map(|h| h.0 as usize as u32).collect()
}

fn locale(name: &[u16], what: u32) -> String {
    let mut out = [0u16; 128];
    unsafe { GetLocaleInfoEx(windows::core::PCWSTR(name.as_ptr()), what, Some(&mut out)) };
    text(&out)
}
/// The name under which Windows keeps the description of a layout. `marked`: the key that carries this number, for those that
/// are not named after their language.
fn kept_as(id: u32, marked: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let high = id >> 16;
    if high & 0xF000 == 0xF000 {
        marked(&format!("{:04x}", high & 0x0FFF))
    } else {
        Some(format!("{:08x}", if high == 0 { id & 0xFFFF } else { high }))
    }
}
pub fn describe(id: u32) -> Tongue {
    let mut name = [0u16; 85];
    unsafe { LCIDToLocaleName(id & 0xFFFF, Some(&mut name), 0) };
    let short = locale(&name, LOCALE_SISO639LANGNAME).to_uppercase().chars().take(2).collect();
    let marked = |number: &str| {
        reg::keys(Root::Machine, LAYOUTS).into_iter().find(|k| reg::text(Root::Machine, &format!(r"{LAYOUTS}\{k}"), "Layout Id").is_some_and(|v| v.eq_ignore_ascii_case(number)))
    };
    let keys = kept_as(id, &marked).and_then(|k| reg::text(Root::Machine, &format!(r"{LAYOUTS}\{k}"), "Layout Text")).unwrap_or_default();
    Tongue { id, short, land: locale(&name, LOCALE_SISO3166CTRYNAME), name: locale(&name, LOCALE_SLOCALIZEDDISPLAYNAME), keys }
}

/// The thread that takes the keys of this window. The one with the caret may be another, as in an app from the Store.
fn thread(window: isize) -> (u32, windows::Win32::Foundation::HWND) {
    let mut h = hwnd(window);
    let mut tid = unsafe { GetWindowThreadProcessId(h, None) };
    let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    if tid != 0 && unsafe { GetGUIThreadInfo(tid, &mut gui) }.is_ok() && !gui.hwndFocus.is_invalid() {
        h = gui.hwndFocus;
        tid = unsafe { GetWindowThreadProcessId(h, None) };
    }
    (tid, h)
}
/// What this window types with; 0 where Windows does not say, as for a console.
pub fn of(window: isize) -> u32 {
    let (tid, _) = thread(window);
    if tid == 0 {
        return 0;
    }
    unsafe { GetKeyboardLayout(tid) }.0 as usize as u32
}
/// Ask this window to type with that layout, as the switcher of Windows does.
pub fn ask(window: isize, id: u32) {
    let (tid, h) = thread(window);
    if tid != 0 {
        // The handle is what was listed, with its sign as Windows made it.
        let _ = unsafe { PostMessageW(Some(h), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(id as i32 as isize)) };
    }
}
/// The one after this in the list; the first if it is not there.
pub fn next(all: &[Tongue], now: u32) -> Option<u32> {
    let at = all.iter().position(|t| t.id == now).map_or(0, |i| i + 1);
    all.get(at % all.len().max(1)).map(|t| t.id)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn made(id: u32) -> Tongue {
        Tongue { id, short: String::new(), land: String::new(), name: String::new(), keys: String::new() }
    }
    #[test]
    fn the_next_goes_round() {
        let all = [made(1), made(2), made(3)];
        assert_eq!([1, 2, 3, 9].map(|n| next(&all, n)), [Some(2), Some(3), Some(1), Some(1)]);
        assert_eq!(next(&[], 1), None);
    }
    #[test]
    fn a_layout_is_looked_up_under_its_name() {
        let marked = |n: &str| (n == "0001").then(|| "00020409".to_string());
        // American, German, the international American one, and Dvorak on a British language.
        assert_eq!(kept_as(0x0409_0409, &marked).as_deref(), Some("00000409"));
        assert_eq!(kept_as(0x0407_0407, &marked).as_deref(), Some("00000407"));
        assert_eq!(kept_as(0xF001_0809, &marked).as_deref(), Some("00020409"));
        assert_eq!(kept_as(0x0409_0809, &marked).as_deref(), Some("00000409"));
        assert_eq!(kept_as(0xF0FF_0809, &marked), None);
    }
    /// With the layouts of this computer, which are only read.
    #[test]
    fn what_there_is_has_names() {
        let t = std::time::Instant::now();
        let every: Vec<Tongue> = all().into_iter().map(describe).collect();
        println!("{} layouts described in {:?}", every.len(), t.elapsed());
        for t in every {
            assert!(t.short.len() == 2 && !t.name.is_empty() && !t.keys.is_empty(), "{t:?}");
        }
    }
    /// With a window of our own that is never shown. The layout is asked for, and the message taken out before it is acted on.
    #[test]
    fn a_window_is_asked_and_told_what_it_types_with() {
        use windows::core::w;
        use windows::Win32::Foundation::HWND;
        assert_eq!(of(0), 0);
        let window: HWND = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_OVERLAPPED, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let h = window.0 as isize;
        assert_eq!(of(h), unsafe { GetKeyboardLayout(0) }.0 as usize as u32);
        let mut m = MSG::default();
        let mut heard = || unsafe { PeekMessageW(&mut m, Some(window), WM_INPUTLANGCHANGEREQUEST, WM_INPUTLANGCHANGEREQUEST, PM_REMOVE) }.as_bool().then_some(m.lParam.0);
        ask(0, 0x0409_0409);
        assert_eq!(heard(), None);
        // The handle keeps its sign, as for the layouts that are not named after their language.
        for (id, sent) in [(0x0409_0409u32, 0x0409_0409isize), (0xF001_0809, 0xF001_0809u32 as i32 as isize)] {
            ask(h, id);
            assert_eq!(heard(), Some(sent));
        }
        unsafe {
            let _ = DestroyWindow(window);
        }
    }
}
