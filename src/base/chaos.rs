//! For tests of what reads what comes from outside: the same "random" input on every run, so that what is found is found again.

/// A generator of numbers with a fixed start.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed)
    }
    pub fn next(&mut self) -> u64 {
        // The constants of the generator of Knuth.
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    /// 0 to `n` - 1; 0 if there is nothing to choose from.
    pub fn under(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.under(all.len())]
    }
    /// Words and odd characters thrown together, up to so many of them.
    pub fn words(&mut self, from: &[&str], most: usize) -> String {
        const ODD: [&str; 16] = [" ", " ", " ", "\n", "\t", "\0", "\r\n", "é", "👨\u{200d}👩\u{200d}👧", "\u{301}", "\u{feff}", "%s", "\\", "\"", "99999999999999999999", "-"];
        (0..self.under(most + 1)).map(|_| if self.under(4) == 0 { *self.pick(&ODD) } else { *self.pick(from) }).collect::<Vec<_>>().join(if self.under(3) == 0 { "" } else { " " })
    }
    /// A good file with a few things gone wrong in it: bytes changed, pieces cut out, said twice or put elsewhere, or the end missing.
    pub fn spoilt(&mut self, good: &[u8]) -> Vec<u8> {
        let mut b = good.to_vec();
        for _ in 0..1 + self.under(6) {
            if b.is_empty() {
                break;
            }
            let at = self.under(b.len());
            let long = 1 + self.under((b.len() - at).min(40));
            match self.under(7) {
                0 => b[at] = self.next() as u8,
                1 => b[at] = *self.pick(b"0123456789{}[]\",:;=.-+ \n\0"),
                2 => drop(b.drain(at..at + long)),
                3 => {
                    let part = b[at..at + long].to_vec();
                    b.splice(at..at, part);
                }
                4 => {
                    let part: Vec<u8> = b.drain(at..at + long).collect();
                    let to = self.under(b.len() + 1);
                    b.splice(to..to, part);
                }
                5 => b.truncate(at),
                _ => {
                    let many = b"9".repeat(1 + self.under(30));
                    b.splice(at..at, many);
                }
            }
        }
        b
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_same_start_gives_the_same_run_and_every_choice_comes_up() {
        let run = |seed| {
            let mut d = Dice::new(seed);
            (0..50).map(|_| d.under(10)).collect::<Vec<_>>()
        };
        assert_eq!(run(1), run(1));
        assert_ne!(run(1), run(2));
        let all = run(3);
        assert!((0..10).all(|n| all.contains(&n)) && all.iter().all(|n| *n < 10));
        assert_eq!(Dice::new(1).under(0), 0);
    }
}
