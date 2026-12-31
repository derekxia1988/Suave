//! The battery, on a computer that has one. Windows says when something about it has changed (see `win`), and only then is it
//! asked.
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub charging: bool,
    /// On mains power.
    pub plugged: bool,
    /// So many seconds until it is empty, if Windows knows.
    pub left: Option<u32>,
}

/// What Windows answers, in our words. None where there is no battery, or it cannot tell.
pub fn of(s: &SYSTEM_POWER_STATUS) -> Option<Battery> {
    // Of the flags, 128 is "no battery" and all of them are "unknown"; 8 is "charging".
    if s.BatteryFlag == 255 || s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    let plugged = s.ACLineStatus == 1;
    let left = (!plugged && s.BatteryLifeTime != u32::MAX && s.BatteryLifeTime > 0).then_some(s.BatteryLifeTime);
    Some(Battery { percent: s.BatteryLifePercent, charging: s.BatteryFlag & 8 != 0, plugged, left })
}
pub fn read() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    of(&s)
}

/// From here down it is low, and shown so; from `LAST` down it is nearly empty.
pub const LOW: u8 = 15;
pub const LAST: u8 = 5;

/// Which of the two has been said, so that each is said once for one way down.
#[derive(Debug, Default)]
pub struct Warned(Option<u8>);
impl Warned {
    /// Is it news that the battery is low? Says the percent then.
    pub fn warn(&mut self, b: Option<Battery>) -> Option<u8> {
        let b = b?;
        // On mains, or well above again, the next way down is a new one. A percent up and down again is not.
        if b.plugged || b.percent > LOW + 2 {
            self.0 = None;
            return None;
        }
        let level = if b.percent <= LAST {
            LAST
        } else if b.percent <= LOW {
            LOW
        } else {
            return None;
        };
        (self.0.is_none_or(|said| level < said)).then(|| {
            self.0 = Some(level);
            b.percent
        })
    }
}

/// "3 h 12 min", "45 min"
pub fn lasting(secs: u32) -> String {
    let min = (secs / 60).max(1);
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}
/// All there is to say about it, in a few words.
pub fn words(b: Battery) -> String {
    let more = match b.left {
        _ if b.plugged && b.percent >= 100 => ", full".into(),
        _ if b.charging => ", charging".into(),
        _ if b.plugged => ", plugged in".into(),
        Some(left) => format!(", {} left", lasting(left)),
        None => String::new(),
    };
    format!("{} %{more}", b.percent)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn status(line: u8, flag: u8, percent: u8, secs: u32) -> SYSTEM_POWER_STATUS {
        SYSTEM_POWER_STATUS { ACLineStatus: line, BatteryFlag: flag, BatteryLifePercent: percent, BatteryLifeTime: secs, ..Default::default() }
    }
    fn at(percent: u8, plugged: bool) -> Option<Battery> {
        Some(Battery { percent, charging: plugged, plugged, left: None })
    }
    #[test]
    fn what_windows_says_is_read() {
        assert_eq!(of(&status(0, 0, 64, 11_520)), Some(Battery { percent: 64, charging: false, plugged: false, left: Some(11_520) }));
        assert_eq!(of(&status(1, 8, 40, u32::MAX)), Some(Battery { percent: 40, charging: true, plugged: true, left: None }));
        assert_eq!(of(&status(0, 2, 12, u32::MAX)).map(|b| (b.percent, b.left)), Some((12, None)));
        // A desktop computer, one that cannot tell, and nonsense.
        for s in [status(1, 128, 255, u32::MAX), status(255, 255, 255, u32::MAX), status(1, 0, 255, 0)] {
            assert_eq!(of(&s), None);
        }
    }
    #[test]
    fn each_low_is_said_once_on_the_way_down() {
        let mut w = Warned::default();
        assert_eq!([60, 16].map(|p| w.warn(at(p, false))), [None, None]);
        assert_eq!([15, 14, 16, 15, 9].map(|p| w.warn(at(p, false))), [Some(15), None, None, None, None]);
        assert_eq!([5, 4, 1].map(|p| w.warn(at(p, false))), [Some(5), None, None]);
        // Plugged in, and down again another day.
        assert_eq!(w.warn(at(3, true)), None);
        assert_eq!(w.warn(at(3, false)), Some(3));
        // Charged enough, without the cable having been seen.
        assert_eq!([30, 12].map(|p| w.warn(at(p, false))), [None, Some(12)]);
        assert_eq!(w.warn(None), None);
    }
    #[test]
    fn time_is_said_in_a_few_words() {
        assert_eq!([30, 2700, 3600, 11_520].map(lasting), ["1 min", "45 min", "1 h", "3 h 12 min"]);
        assert_eq!(words(Battery { percent: 64, charging: false, plugged: false, left: Some(11_520) }), "64 %, 3 h 12 min left");
        assert_eq!(words(Battery { percent: 100, charging: false, plugged: true, left: None }), "100 %, full");
        assert_eq!(words(Battery { percent: 40, charging: true, plugged: true, left: None }), "40 %, charging");
        assert_eq!(words(Battery { percent: 40, charging: false, plugged: false, left: None }), "40 %");
    }
    #[test]
    fn the_edges_of_what_windows_says() {
        // A percent beyond all there is, and "no battery" beside other flags.
        assert_eq!(of(&status(0, 0, 101, 60)), None);
        assert_eq!(of(&status(0, 128 | 1, 50, 60)), None);
        assert_eq!(of(&status(0, 0, 100, 0)).map(|b| (b.percent, b.left)), Some((100, None)));
        // Whether it is on mains is not known: it is taken not to be.
        assert_eq!(of(&status(255, 0, 50, 60)).map(|b| (b.plugged, b.left)), Some((false, Some(60))));
        assert_eq!(of(&status(1, 8, 50, 60)).map(|b| b.left), Some(None));
        // Two above low is still the same way down; three above begins a new one.
        let mut w = Warned::default();
        assert_eq!([15, 17, 15, 18, 15].map(|p| w.warn(at(p, false))), [Some(15), None, None, None, Some(15)]);
        assert_eq!(words(Battery { percent: 100, charging: true, plugged: true, left: None }), "100 %, full");
        assert_eq!(lasting(0), "1 min");
        assert_eq!(lasting(u32::MAX), "1193046 h 28 min");
    }
}
