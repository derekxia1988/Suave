//! The corners of a screen that do something when the pointer is thrown into one of them. It has to rest there a moment, for a corner is
//! also on the way to other things: the cross of a maximised window, or the next screen.
use std::time::{Duration, Instant};

/// So long the pointer rests in a corner before anything happens.
pub const DWELL: Duration = Duration::from_millis(150);
/// So large is a corner, in pixels of the screen.
pub const SIZE: i32 = 2;

/// The four corners of a screen of this size, as boxes of left, top, right and bottom: top left, top right, bottom left, bottom right.
pub fn boxes((w, h): (i32, i32)) -> [(i32, i32, i32, i32); 4] {
    [(0, 0), (w - SIZE, 0), (0, h - SIZE), (w - SIZE, h - SIZE)].map(|(x, y)| (x, y, x + SIZE, y + SIZE))
}
/// The corner this place of the screen is in.
pub fn at(screen: (i32, i32), (x, y): (i32, i32)) -> Option<usize> {
    boxes(screen).iter().position(|b| x >= b.0 && x < b.2 && y >= b.1 && y < b.3)
}

/// Where the pointer rests, and since when.
#[derive(Default, Debug)]
pub struct Rest {
    corner: Option<usize>,
    since: Option<Instant>,
}
impl Rest {
    /// The pointer is in this corner, or in none. `held`: a button is down, so something is being pulled there, which is no wish.
    /// Says whether anything has changed that is to be seen.
    pub fn moved(&mut self, corner: Option<usize>, held: bool, now: Instant) -> bool {
        let was = self.since.is_some();
        if corner != self.corner {
            (self.corner, self.since) = (corner, corner.filter(|_| !held).map(|_| now));
        } else if held {
            self.since = None;
        }
        was != self.since.is_some()
    }
    /// What brought the pointer to this corner was not meant for it, such as a window that was pulled there and let go: it has to be
    /// left before it does anything. Says whether anything has changed that is to be seen.
    pub fn spent(&mut self, corner: Option<usize>) -> bool {
        let was = self.since.is_some();
        if corner.is_some() {
            (self.corner, self.since) = (corner, None);
        }
        was != self.since.is_some()
    }
    /// The corner that fills, while it does.
    pub fn filling(&self) -> Option<usize> {
        self.corner.filter(|_| self.since.is_some())
    }
    /// When something is to happen.
    pub fn due(&self) -> Option<Instant> {
        self.since.map(|t| t + DWELL)
    }
    /// The corner whose time has come. It has to be left before it does anything again.
    pub fn take(&mut self, held: bool, now: Instant) -> Option<usize> {
        if self.due().is_none_or(|t| t > now) {
            return None;
        }
        self.since = None;
        self.corner.filter(|_| !held)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_corner_is_two_pixels_each_way() {
        let screen = (1920, 1080);
        assert_eq!([(0, 0), (1919, 0), (1, 1079), (1918, 1078)].map(|p| at(screen, p)), [Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!([(2, 0), (0, 2), (1917, 0), (960, 540), (-1, 0), (1920, 0)].map(|p| at(screen, p)), [None; 6]);
    }
    #[test]
    fn the_pointer_has_to_rest_and_to_leave_before_it_counts_again() {
        let t = Instant::now();
        let later = |ms| t + Duration::from_millis(ms);
        let mut r = Rest::default();
        assert!(r.moved(Some(1), false, t));
        assert_eq!((r.filling(), r.due()), (Some(1), Some(t + DWELL)));
        // Moving about within it does not begin anew.
        assert!(!r.moved(Some(1), false, later(100)));
        assert_eq!((r.take(false, later(149)), r.take(false, later(150))), (None, Some(1)));
        // Staying there does nothing more.
        assert!(!r.moved(Some(1), false, later(200)));
        assert_eq!((r.due(), r.take(false, later(1000))), (None, None));
        r.moved(None, false, later(1000));
        r.moved(Some(1), false, later(1100));
        assert_eq!(r.take(false, later(1250)), Some(1));
        // Gone before the time was up, nothing happens.
        r.moved(None, false, later(2000));
        r.moved(Some(0), false, later(2000));
        assert!(r.moved(None, false, later(2100)));
        assert_eq!(r.take(false, later(3000)), None);
        // With a button held it is a window that is pulled there, also if the button is let go in the corner.
        assert!(!r.moved(Some(2), true, later(3000)));
        r.moved(Some(2), false, later(3100));
        assert_eq!((r.filling(), r.take(false, later(4000))), (None, None));
        r.moved(None, false, later(4000));
        r.moved(Some(3), false, later(4000));
        assert_eq!(r.take(true, later(4200)), None);
    }
    #[test]
    fn a_window_that_was_let_go_in_a_corner_does_not_set_it_off() {
        let t = Instant::now();
        let later = |ms| t + Duration::from_millis(ms);
        let mut r = Rest::default();
        // Nothing was heard of the pointer while it pulled: the word that the move has ended comes, and then the pointer.
        assert!(!r.spent(Some(1)));
        assert!(!r.moved(Some(1), false, later(5)));
        assert_eq!((r.due(), r.take(false, later(1000))), (None, None));
        // Or the pointer first, and the word a moment later: it stops filling.
        r.moved(None, false, later(1000));
        r.moved(Some(1), false, later(1100));
        assert!(r.spent(Some(1)));
        assert_eq!(r.take(false, later(2000)), None);
        // Once it has been left it counts again, and a move that ends elsewhere says nothing about it.
        r.moved(None, false, later(2000));
        r.moved(Some(1), false, later(2100));
        assert!(!r.spent(None));
        assert_eq!(r.take(false, later(2300)), Some(1));
    }
}
