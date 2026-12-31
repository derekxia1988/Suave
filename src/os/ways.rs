//! Small habits: of the country, of this person, of this computer.
use super::reg::{self, Root};
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Power::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const COUNTRY: &str = r"Control Panel\International";
const LOOK: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Are degrees counted in Fahrenheit where this computer is? By the country and not by the format: the format of the United States is used
/// far beyond them.
pub fn fahrenheit() -> bool {
    let mut b = [0u16; 16];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut b) };
    n > 0 && by_fahrenheit(&super::text(&b))
}
fn by_fahrenheit(country: &str) -> bool {
    ["US", "LR", "BS", "BZ", "KY", "PW", "FM", "MH"].contains(&country)
}
/// Does the clock count to 24?
pub fn clock24() -> bool {
    counts_to_24(reg::text(Root::User, COUNTRY, "iTime"))
}
fn counts_to_24(said: Option<String>) -> bool {
    said.is_some_and(|v| v == "1")
}
/// In which order Windows writes a date: "0" month, day, year; "1" day, month, year; "2" year, month, day.
pub fn date_order() -> Option<String> {
    reg::text(Root::User, COUNTRY, "iDate")
}
/// Are the decimals of a number written after a comma?
pub fn decimal_comma() -> bool {
    reg::text(Root::User, COUNTRY, "sDecimal").is_some_and(|v| v == ",")
}
/// Does the week begin on Monday, and not on Sunday?
pub fn monday() -> bool {
    begins_on_monday(reg::text(Root::User, COUNTRY, "iFirstDayOfWeek"))
}
/// Windows counts the days from Monday, which is 0; Sunday is 6.
fn begins_on_monday(first: Option<String>) -> bool {
    first.is_none_or(|v| v != "6")
}
/// Windows and the programs that ask it become dark or light.
pub fn set_dark(on: bool) {
    for name in ["SystemUsesLightTheme", "AppsUseLightTheme"] {
        let _ = reg::set_number(LOOK, name, u32::from(!on));
    }
    // Every program has to answer this one, and some are slow to.
    super::spawn("dark", || {
        let what = w!("ImmersiveColorSet");
        unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 400, None) };
    });
}
/// Keep the screen from going dark. It counts for as long as the thread lives that asked.
pub fn stay_awake(on: bool) {
    let how = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    unsafe { SetThreadExecutionState(how) };
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn few_count_in_fahrenheit() {
        assert_eq!(["US", "PH", "GB", "", "us"].map(by_fahrenheit), [true, false, false, false, false]);
        let _ = fahrenheit();
    }
    #[test]
    fn the_habits_of_the_country_are_read_as_windows_writes_them() {
        let say = |s: &str| Some(s.to_owned());
        assert!(counts_to_24(say("1")) && !counts_to_24(say("0")) && !counts_to_24(None));
        assert!(begins_on_monday(say("0")) && !begins_on_monday(say("6")) && begins_on_monday(None));
    }
    #[test]
    fn the_screen_is_kept_on_only_for_as_long_as_that_is_wanted() {
        // It counts for this thread alone, which is gone right after.
        std::thread::spawn(|| {
            let now = || unsafe {
                let was = SetThreadExecutionState(ES_CONTINUOUS);
                SetThreadExecutionState(was);
                was
            };
            stay_awake(true);
            assert_eq!(now(), ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
            stay_awake(false);
            assert_eq!(now(), ES_CONTINUOUS);
        })
        .join()
        .unwrap();
    }
}
