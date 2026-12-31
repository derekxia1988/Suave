//! The bar of snap layouts that Windows lets down from the upper edge while a window is dragged there. Under a bar of ours only its lower
//! lip would be seen, and while windows tile it would only take them out of their places. So then it is turned off, by the switch Windows has
//! for it in its own settings, and what that was before is written down first, as for the banners.
//!
//! Explorer looks at the switch when it starts, and never again. So it stays off when the person signs out: given back then, it would be on
//! all of the next day, whatever is said to Explorer later.
use super::toast::Switch;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
/// What the last one asked for wants, and one at a time.
static WISH: AtomicBool = AtomicBool::new(false);
static TURN: Mutex<()> = Mutex::new(());
/// The session ends, and we are there again in the next one.
static STAYS: AtomicBool = AtomicBool::new(false);

fn switch() -> Switch {
    Switch::of("snapbar", KEY, "EnableSnapBar")
}
/// Put it away, or give it back as it was. Giving back is done when this returns, for it may be the last thing we do. Asked to put it
/// away once more it does nothing: whoever has turned it on again in the settings of Windows meanwhile is to have it.
///
/// Bringing it back is waited for: whoever asks may end right after. `gently` is for the thread that draws, which stays.
pub fn away(yes: bool) {
    wish(yes, !yes);
}
pub fn gently(yes: bool) {
    wish(yes, false);
}
fn wish(yes: bool, wait: bool) {
    if !asked(yes, &STAYS, &WISH) {
        return;
    }
    let act = move || {
        let changed = {
            let _turn = TURN.lock();
            turn(&switch(), WISH.load(SeqCst))
        };
        if changed {
            say();
        }
    };
    // Never from the thread that draws: our own windows are told as well.
    if !wait {
        super::spawn("snap", act);
    } else {
        let _ = std::thread::Builder::new().name("snap".into()).spawn(act).map(|t| t.join());
    }
}
/// Whoever keeps such a switch in mind looks at it again. Words can only be sent along by waiting for each window, and one that hangs is not
/// waited for. Never from the thread that draws: our own windows are told as well.
pub(super) fn say() {
    let words = LPARAM(w!("TraySettings").as_ptr() as isize);
    let _ = unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), words, SMTO_ABORTIFHUNG, 100, None) };
}
/// Is there anything to do about this wish? It is noted.
fn asked(yes: bool, stays: &AtomicBool, wish: &AtomicBool) -> bool {
    !(!yes && stays.load(SeqCst)) && !(wish.swap(yes, SeqCst) && yes)
}
/// Turn the switch the way that is wished, and say whether that has changed anything.
fn turn(s: &Switch, away: bool) -> bool {
    let was = s.now();
    match away {
        true if was != Some(0) => _ = s.put_away(),
        true => (),
        false => s.bring_back(),
    }
    s.now() != was
}
/// The session ends. `back`: Suave starts again with the next one, so it stays as it is, and is not given back any more by whoever still cleans
/// up. Quitting and removing give it back also later, for what it was is written down.
pub fn session_ends(back: bool) {
    if back {
        STAYS.store(true, SeqCst);
    } else {
        away(false);
    }
}
/// Is there still something of ours in the settings of Windows?
pub fn ours() -> bool {
    switch().was().is_some()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::os::reg::{self, Root};

    #[test]
    fn it_is_asked_once_and_not_given_back_while_we_stay() {
        let (stays, wish) = (AtomicBool::new(false), AtomicBool::new(false));
        // Put away once, and not again: whoever turned it on since keeps it. Given back as often as it is said.
        assert_eq!([true, true, false, false, true].map(|yes| asked(yes, &stays, &wish)), [true, false, true, true, true]);
        stays.store(true, SeqCst);
        // The wish stays as it was: it is still away.
        assert_eq!([false, true].map(|yes| asked(yes, &stays, &wish)), [false, false]);
    }
    #[test]
    fn the_switch_goes_away_and_comes_back_and_says_when_it_has_moved() {
        // A key and a note of our own.
        let own = format!("Suave.Test.snap.{}", std::process::id());
        let (key, folder) = (format!(r"Software\{own}"), std::env::temp_dir().join(&own));
        let s = Switch::of(folder.join("snapbar").to_str().unwrap(), &key, "V");
        assert!(!turn(&s, false));
        assert!(turn(&s, true));
        assert_eq!((s.now(), s.was()), (Some(0), Some(None)));
        assert!(!turn(&s, true));
        assert!(turn(&s, false));
        assert_eq!((s.now(), s.was()), (None, None));
        // Off already, by the person: nothing of ours, and nothing moves.
        reg::set_number(&key, "V", 0).unwrap();
        assert!(!turn(&s, true) && !turn(&s, false));
        assert_eq!((reg::number(Root::User, &key, "V"), s.was()), (Some(0), None));
        reg::remove_tree(&key);
        let _ = std::fs::remove_dir_all(folder);
    }
}
