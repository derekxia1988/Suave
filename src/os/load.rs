//! How busy the computer is.
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Default)]
pub struct Meter {
    /// Time spent idle and time spent altogether, over all processors, at the last look.
    last: Option<(u64, u64)>,
    busy: f32,
}
/// Idle and total time since the computer started.
fn times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    // What Windows calls kernel time has the idle time in it.
    Some((n(idle), n(kernel) + n(user)))
}
/// None if no time has passed, so that there is nothing to say.
fn busy((idle0, all0): (u64, u64), (idle, all): (u64, u64)) -> Option<f32> {
    let passed = all.checked_sub(all0).filter(|p| *p > 0)?;
    Some((1.0 - idle.saturating_sub(idle0) as f32 / passed as f32).clamp(0.0, 1.0))
}
impl Meter {
    /// How busy all processors were since the last call and how full the memory is, both 0 to 1. The first call says 0 for the
    /// processors. Costs microseconds.
    pub fn sample(&mut self) -> (f32, f32) {
        if let Some(now) = times() {
            match self.last {
                Some(before) => {
                    if let Some(b) = busy(before, now) {
                        (self.busy, self.last) = (b, Some(now));
                    }
                }
                None => self.last = Some(now),
            }
        }
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let full = match unsafe { GlobalMemoryStatusEx(&mut m) } {
            Ok(()) if m.ullTotalPhys > 0 => (1.0 - m.ullAvailPhys as f64 / m.ullTotalPhys as f64) as f32,
            _ => 0.0,
        };
        (self.busy, full.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn busy_is_what_was_not_idle() {
        assert_eq!(busy((10, 100), (35, 200)), Some(0.75));
        assert_eq!(busy((10, 100), (10, 100)), None);
        assert_eq!(busy((10, 100), (500, 200)), Some(0.0));
        assert_eq!(busy((10, 100), (5, 200)), Some(1.0));
    }
    #[test]
    fn the_first_look_knows_only_the_memory() {
        let mut m = Meter::default();
        let (cpu, mem) = m.sample();
        assert!(cpu == 0.0 && mem > 0.0 && mem < 1.0);
        std::thread::sleep(std::time::Duration::from_millis(60));
        let (cpu, _) = m.sample();
        assert!((0.0..=1.0).contains(&cpu));
    }
}
