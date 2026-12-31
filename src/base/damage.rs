//! What has to be painted again: boxes of whole pixels, and what differs between one picture, written down as a list, and the next.

/// From the left and top up to, but not including, the right and bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Area {
    /// The pixels that a box touches, with this much air around it. `x`, `y`, `r`, `b` are its edges in pixels.
    pub fn over(x: f32, y: f32, r: f32, b: f32, air: f32) -> Area {
        Area { l: (x - air).floor() as i32, t: (y - air).floor() as i32, r: (r + air).ceil() as i32, b: (b + air).ceil() as i32 }
    }
    pub fn empty(&self) -> bool {
        self.r <= self.l || self.b <= self.t
    }
    pub fn size(&self) -> i64 {
        if self.empty() {
            0
        } else {
            (self.r - self.l) as i64 * (self.b - self.t) as i64
        }
    }
    pub fn meets(&self, o: &Area) -> bool {
        !self.empty() && !o.empty() && self.l < o.r && o.l < self.r && self.t < o.b && o.t < self.b
    }
    pub fn both(&self, o: &Area) -> Area {
        Area { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) }
    }
    pub fn join(&self, o: &Area) -> Area {
        Area { l: self.l.min(o.l), t: self.t.min(o.t), r: self.r.max(o.r), b: self.b.max(o.b) }
    }
}

/// So many boxes at most: each is painted by itself.
pub const BOXES: usize = 3;

/// Put one more box to these, which never overlap: what overlaps or nearly fills a box together is one, and when there are too many
/// the two that waste the least become one.
pub fn add(all: &mut Vec<Area>, mut a: Area) {
    if a.empty() {
        return;
    }
    let waste = |a: &Area, b: &Area| a.join(b).size() - a.size() - b.size();
    loop {
        while let Some(i) = all.iter().position(|b| b.meets(&a) || waste(&a, b) <= 1024) {
            a = a.join(&all.swap_remove(i));
        }
        if all.len() < BOXES {
            return all.push(a);
        }
        let near = (0..all.len()).min_by_key(|i| waste(&a, &all[*i])).unwrap_or(0);
        a = a.join(&all.swap_remove(near));
    }
}

/// How far ahead the one list is searched for what the other has next.
const AHEAD: usize = 24;

/// Where the two lists differ: `run` gets the pieces of each that have no partner. What has one stands in both in the same order, so
/// wherever no piece without a partner reaches, the two pictures are the same.
pub fn differ<T: PartialEq>(old: &[T], new: &[T], mut run: impl FnMut(&[T], &[T])) {
    let (mut i, mut j) = (0, 0);
    // Where the run that is being gathered began.
    let mut from: Option<(usize, usize)> = None;
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            if let Some((a, b)) = from.take() {
                run(&old[a..i], &new[b..j]);
            }
            (i, j) = (i + 1, j + 1);
            continue;
        }
        from.get_or_insert((i, j));
        let on = (1..=AHEAD).find_map(|d| {
            if old.get(i + d) == Some(&new[j]) {
                Some((d, 0))
            } else if new.get(j + d) == Some(&old[i]) {
                Some((0, d))
            } else {
                None
            }
        });
        let (a, b) = on.unwrap_or((1, 1));
        (i, j) = (i + a, j + b);
    }
    let (a, b) = from.unwrap_or((i, j));
    if a < old.len() || b < new.len() {
        run(&old[a..], &new[b..]);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn at(l: i32, t: i32, r: i32, b: i32) -> Area {
        Area { l, t, r, b }
    }
    #[test]
    fn boxes_never_overlap_and_lose_nothing() {
        let mut all = vec![];
        let mut put = vec![];
        let mut seed = 7u32;
        for _ in 0..400 {
            let mut n = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as i32 % 900
            };
            let (x, y) = (n(), n());
            let a = at(x, y, x + 1 + n() % 60, y + 1 + n() % 60);
            add(&mut all, a);
            put.push(a);
            assert!(all.len() <= BOXES);
            assert!(all.iter().enumerate().all(|(i, a)| all[i + 1..].iter().all(|b| !a.meets(b))), "{all:?}");
            assert!(put.iter().all(|p| all.iter().any(|a| a.join(p) == *a)), "{all:?}");
        }
        add(&mut all, at(5, 5, 5, 9));
        assert!(all.iter().all(|a| !a.empty()));
    }
    #[test]
    fn boxes_far_apart_stay_apart() {
        let mut all = vec![];
        add(&mut all, at(0, 0, 100, 30));
        add(&mut all, at(1000, 900, 1100, 1000));
        assert_eq!(all.len(), 2);
        add(&mut all, at(100, 0, 140, 30));
        assert_eq!(all, [at(1000, 900, 1100, 1000), at(0, 0, 140, 30)]);
    }
    /// Every piece without a partner is told, and what is left of both lists is the same.
    fn check(old: &[u8], new: &[u8]) {
        let (mut gone, mut come) = (vec![], vec![]);
        differ(old, new, |a, b| {
            gone.extend(a.iter().map(|x| x as *const u8));
            come.extend(b.iter().map(|x| x as *const u8));
        });
        let kept = |all: &[u8], out: &[*const u8]| all.iter().filter(|x| !out.contains(&(*x as *const u8))).copied().collect::<Vec<_>>();
        assert_eq!(kept(old, &gone), kept(new, &come), "{old:?} {new:?}");
    }
    #[test]
    fn what_stays_is_the_same_in_both_and_in_the_same_order() {
        let mut seed = 3u32;
        for _ in 0..4000 {
            let mut list = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = (seed >> 8) % 60;
                (0..n).map(|k| ((seed.rotate_left(k % 31) ^ k.wrapping_mul(2654435761)) >> 24) as u8 % 7).collect::<Vec<_>>()
            };
            let (a, b) = (list(), list());
            check(&a, &b);
            check(&a, &a);
        }
    }
    #[test]
    fn one_change_is_told_alone() {
        let old: Vec<u32> = (0..100).collect();
        let mut new = old.clone();
        new[40] = 500;
        new.insert(70, 501);
        new.remove(10);
        let mut told = vec![];
        differ(&old, &new, |a, b| told.push((a.to_vec(), b.to_vec())));
        assert_eq!(told, [(vec![10], vec![]), (vec![40], vec![500]), (vec![], vec![501])]);
    }
    #[test]
    fn a_box_of_nothing_has_no_size_and_meets_nothing() {
        for empty in [at(5, 5, 5, 9), at(5, 5, 9, 5), at(9, 9, 5, 5)] {
            assert!(empty.empty() && empty.size() == 0 && !empty.meets(&at(0, 0, 100, 100)), "{empty:?}");
        }
        assert_eq!(at(-10, -10, 10, 10).size(), 400);
        assert_eq!(at(0, 0, i32::MAX, i32::MAX).size(), i32::MAX as i64 * i32::MAX as i64);
    }
}
