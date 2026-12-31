//! Alt+Tab of Windows can list every tab of a browser as if it were a window. For each of them Explorer makes a hidden window, and in some versions
//! of Windows it keeps a few drawing objects of every one for good: after some two thousand tabs it has none left, and the wallpaper turns
//! black. While Suave runs nobody sees that list, for Alt+Tab is ours. So it is turned off, by the switch Windows has for it in its own
//! settings ("Show tabs from apps when snapping or pressing Alt+Tab"), and what that was before is written down first, as for the snap bar.
use super::toast::Switch;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
/// "Don't show tabs". Without a value Windows shows some.
const NONE: u32 = 3;
/// One at a time, and nobody turns it off any more once it has been given back.
static TURN: Mutex<()> = Mutex::new(());
static OVER: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicBool = AtomicBool::new(false);

fn switch() -> Switch {
    Switch::of("tabs", KEY, "MultiTaskingAltTabFilter").to(NONE)
}
/// Turn it off. Says whether that has changed anything. If we did that before and it is on now, somebody has turned it on again in the settings of
/// Windows. That is written down, and from then on it is theirs: also after the next start, and if they turn it off themselves one day.
fn put_away(s: &Switch) -> bool {
    if s.retaken() {
        s.leave();
    }
    !s.left() && s.now() != Some(NONE) && s.put_away()
}
fn bring_back(s: &Switch) -> bool {
    if s.retaken() {
        s.leave();
    }
    let was = s.now();
    if !s.left() {
        s.bring_back();
    }
    s.now() != was
}
/// Not waited for: it writes to the disk, and tells every window. Once is enough.
pub fn away() {
    if ASKED.swap(true, SeqCst) {
        return;
    }
    super::spawn("tabs", || {
        let _turn = TURN.lock();
        if !OVER.load(SeqCst) && put_away(&switch()) {
            super::snap::say();
        }
    });
}
/// As it was before. Done when this returns, for it may be the last thing we do.
pub fn back() {
    OVER.store(true, SeqCst);
    let act = || {
        let _turn = TURN.lock();
        if bring_back(&switch()) {
            super::snap::say();
        }
    };
    let _ = std::thread::Builder::new().name("tabs".into()).spawn(act).map(|t| t.join());
}
/// The session ends. `back`: Suave starts again with the next one, so it stays as it is.
pub fn session_ends(back: bool) {
    if back {
        OVER.store(true, SeqCst);
    } else {
        self::back();
    }
}
/// Is there still something of ours in the settings of Windows?
pub fn ours() -> bool {
    let s = switch();
    !s.left() && s.was().is_some()
}
/// Suave is removed with all that it has written down, also whose choice this was.
pub fn forget() {
    switch().forget();
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::os::reg::{self, Root};
    /// A key and a folder of our own, gone afterwards whatever happens.
    struct Own(String, std::path::PathBuf);
    impl Own {
        fn new(name: &str) -> Own {
            let own = format!("Suave.Test.tabs.{name}.{}", std::process::id());
            Own(format!(r"Software\{own}"), std::env::temp_dir().join(own))
        }
        fn switch(&self) -> Switch {
            Switch::of(self.1.join("tabs").to_str().unwrap(), &self.0, "V").to(NONE)
        }
        fn set(&self, v: u32) {
            reg::set_number(&self.0, "V", v).unwrap();
        }
        fn is(&self) -> Option<u32> {
            reg::number(Root::User, &self.0, "V")
        }
        /// Nothing of ours is left.
        fn clean(&self) -> bool {
            !self.1.join("tabs").exists() && reg::text(Root::User, &self.0, "V.Suave").is_none()
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            reg::remove_tree(&self.0);
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    #[test]
    fn it_goes_and_comes_back_as_it_was() {
        for (name, before) in [("unset", None), ("five", Some(1)), ("all", Some(0))] {
            let o = Own::new(name);
            before.into_iter().for_each(|v| o.set(v));
            assert!(put_away(&o.switch()));
            assert_eq!(o.is(), Some(NONE));
            // The next start finds it as it is to be.
            assert!(!put_away(&o.switch()));
            assert!(bring_back(&o.switch()));
            assert_eq!(o.is(), before, "{name}");
            assert!(o.clean() && !bring_back(&o.switch()));
        }
    }
    #[test]
    fn who_never_wanted_it_keeps_it_off() {
        let o = Own::new("theirs");
        o.set(NONE);
        assert!(!put_away(&o.switch()) && o.clean());
        assert!(!bring_back(&o.switch()));
        assert_eq!(o.is(), Some(NONE));
    }
    #[test]
    fn who_turns_it_on_again_has_it_from_then_on() {
        let o = Own::new("again");
        assert!(put_away(&o.switch()));
        o.set(2);
        // Not at the next start, nor after Suave has ended or was installed anew in between.
        assert!(!put_away(&o.switch()) && !bring_back(&o.switch()) && !put_away(&o.switch()));
        assert_eq!(o.is(), Some(2));
        // Off once more, but by themselves: that is not given back to them as something of ours.
        o.set(NONE);
        assert!(!bring_back(&o.switch()) && !put_away(&o.switch()));
        assert_eq!((o.is(), o.switch().was()), (Some(NONE), None));
        o.switch().forget();
        assert!(o.clean());
    }
    #[test]
    fn it_is_theirs_as_well_if_suave_ends_before_it_has_seen_that() {
        let o = Own::new("ended");
        assert!(put_away(&o.switch()));
        o.set(1);
        assert!(!bring_back(&o.switch()) && !put_away(&o.switch()));
        assert_eq!(o.is(), Some(1));
    }
    #[test]
    fn a_power_cut_in_between_is_nobodys_choice() {
        let o = Own::new("cut");
        assert!(put_away(&o.switch()));
        // The file was on the disk already, and what stands in the registry was not.
        reg::remove_tree(&o.0);
        assert!(put_away(&o.switch()));
        assert_eq!(o.is(), Some(NONE));
        assert!(bring_back(&o.switch()) && o.clean());
        assert_eq!(o.is(), None);
    }
    #[test]
    fn with_no_place_for_the_note_nothing_is_changed() {
        let o = Own::new("nowhere");
        // A file stands where the folder should be.
        std::fs::write(&o.1, "").unwrap();
        assert!(!put_away(&o.switch()));
        assert_eq!(o.is(), None);
        let _ = std::fs::remove_file(&o.1);
    }
}
