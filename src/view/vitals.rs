//! The page about what keeps the computer busy: a box for each part of it, with the last minute as a line.
use super::*;
use crate::liquid::Bend;
use crate::os::vitals::{bytes, hertz, speed};
use crate::shell::quick::NAME;
use crate::shell::vitals::{Of, CARD, GAP, KEPT, LINE, TALL};

const FROM: (f32, f32) = (0.0, -6.0);
const ROUND: f32 = 20.0;
/// How far above the end of its box a line lies that says nothing.
const FLOOR: f32 = 26.0;

/// The points of a line through these, with room for so many, the newest at the right end, rounded so that it flows and never goes beyond them.
pub(super) fn flowing(line: &[f32], kept: usize, left: f32, right: f32, low: f32, high: f32, flow: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 4;
    let step = (right - left) / (kept - 1).max(1) as f32;
    // The newest comes in from beyond the edge.
    let x = |k: usize| right + (1.0 - flow) * step - (line.len() - 1 - k) as f32 * step;
    let y = |k: usize| low + (high - low) * line[k].clamp(0.0, 1.0);
    let mut p = Vec::with_capacity(line.len() * STEPS);
    for k in 1..line.len() {
        for s in 0..STEPS {
            let t = s as f32 / STEPS as f32;
            p.push((x(k - 1) + step * t, lerp(y(k - 1), y(k), t * t * (3.0 - 2.0 * t))));
        }
    }
    if let Some(k) = line.len().checked_sub(1) {
        p.push((x(k), y(k)));
    }
    p
}

impl Shell {
    pub(super) fn leaf_load(&mut self, p: f32, x: f32, y: f32, w: f32) -> f32 {
        let t = self.theme;
        let v = self.vitals.now.clone();
        let mut y = self.head(p, "Resources", x, y, w);
        self.part(p, 1, FROM);

        // Before the first look there is nothing to say, and a nought would say something.
        let waiting = v.memory.total == 0;
        let r = rect(x, y, w, TALL);
        self.vital(r, i::CHIP, "Processor", &if waiting { String::new() } else { percent(v.busy) }, &[(Of::Busy, 1.0, t.accent)], 52.0);
        let mut said = vec![];
        if v.mhz > 0 {
            said.push(hertz(v.mhz));
        }
        if !v.cores.is_empty() {
            said.push(format!("{} threads", v.cores.len()));
        }
        if v.processes > 0 {
            said.push(format!("{} processes", v.processes));
        }
        self.g.text(&said.join("  \u{b7}  "), rect(r.x + 16.0, r.y + 33.0, r.w - 32.0, 16.0), 12.0, 500, t.dim, Left);
        self.cores(&v.cores, rect(r.x + 16.0, r.bottom() - 30.0, r.w - 32.0, 18.0));
        y += TALL + GAP;

        self.part(p, 2, FROM);
        let full = if waiting { String::new() } else { percent(v.memory.full()) };
        let mut boxes = vec![(i::MEMORY, "Memory".to_owned(), full, format!("{} of {}", bytes(v.memory.used as f64), bytes(v.memory.total as f64)), Of::Memory)];
        let many = v.cards.len() > 1;
        for (k, c) in v.cards.iter().enumerate() {
            let name = if many { format!("Graphics {}", k + 1) } else { "Graphics".into() };
            boxes.push((i::SCREEN, name, percent(c.busy), format!("{} of {}", bytes(c.used as f64), bytes(c.total as f64)), Of::Card(c.id)));
        }
        for d in &v.drives {
            boxes.push((i::DISK, format!("Drive {}", d.letter), percent(d.busy), format!("{} free", bytes(d.free as f64)), Of::Drive(d.letter)));
        }
        let half = (w - GAP) / 2.0;
        let n = boxes.len();
        for (k, (glyph, name, value, note, of)) in boxes.into_iter().enumerate() {
            // One that is left over has the whole line.
            let wide = if k + 1 == n && k % 2 == 0 { w } else { half };
            let r = rect(x + (k % 2) as f32 * (half + GAP), y + (k / 2) as f32 * (CARD + GAP), wide, CARD);
            self.vital(r, glyph, &name, &value, &[(of, 1.0, t.accent)], FLOOR);
            let foot = rect(r.x + 16.0, r.bottom() - 23.0, r.w - 32.0, 16.0);
            if waiting {
                continue;
            }
            self.g.text(&note, foot, 12.0, 500, t.dim, Left);
            // What a drive moves stands beside what is free on it, once it is worth saying.
            if let Some(moved) = v.drives.iter().find(|d| of == Of::Drive(d.letter)).map(|d| d.read + d.write).filter(|m| worth_saying(*m)) {
                self.g.text(&speed(moved), foot, 12.0, 600, t.text, Right);
            }
        }
        y += n.div_ceil(2) as f32 * (CARD + GAP);

        self.part(p, 3, FROM);
        let r = rect(x, y, w, CARD);
        let most = self.vitals.most();
        self.vital(r, i::GLOBE, "Network", "", &[(Of::Up, most, t.dim), (Of::Down, most, t.accent)], 14.0);
        let mut right = r.right() - 16.0;
        for (glyph, n, ink) in [(i::ARROW_UP, v.up, t.dim), (i::ARROW_DOWN, v.down, t.accent)] {
            // The room of the longest, so that nothing moves when the figures change.
            if !waiting {
                self.g.text(&speed(n), rect(right - 74.0, r.y + 12.0, 78.0, 20.0), 13.0, 600, t.text, Left);
                self.g.icon(glyph, (right - 84.0, r.y + 22.0), 11.0, ink);
            }
            right -= 106.0;
        }
        y += CARD;

        self.part(p, 4, FROM);
        self.g.text("Programs", rect(x + 4.0, y + 12.0, 200.0, NAME - 16.0), 13.0, 600, t.dim, Left);
        self.g.text("Processor", rect(x + w - 176.0, y + 12.0, 84.0, NAME - 16.0), 12.0, 500, t.dim, Right);
        self.g.text("Memory", rect(x + w - 84.0, y + 12.0, 80.0, NAME - 16.0), 12.0, 500, t.dim, Right);
        y += NAME;
        if v.top.is_empty() {
            self.g.text("Measuring", rect(x + 4.0, y, w - 8.0, LINE), 13.5, 500, t.dim, Left);
            y += LINE;
        }
        for program in &v.top {
            self.picture(&program.exe, rect(x + 4.0, y + 5.0, 26.0, 26.0));
            let name = self.name(&program.exe);
            self.g.text(&name, rect(x + 42.0, y, w - 218.0, LINE), 13.5, 600, t.text, Left);
            self.g.text(&percent(program.busy), rect(x + w - 152.0, y, 60.0, LINE), 13.0, 600, t.text, Right);
            self.g.text(&bytes(program.memory as f64), rect(x + w - 84.0, y, 80.0, LINE), 13.0, 500, t.dim, Right);
            y += LINE;
        }
        self.foot(p, 5, "Task Manager", x, y, w)
    }
    /// A box: what it is about, how much, and lines that say how it went. Each line comes with what fills the box, and its colour.
    fn vital(&mut self, r: Rect, glyph: char, name: &str, value: &str, lines: &[(Of, f32, Colour)], floor: f32) {
        let t = self.theme;
        self.g.fill(r, ROUND, t.raised);
        self.g.clip(r, ROUND);
        let (low, high) = (r.bottom() - floor, r.y + 40.0 + (floor - FLOOR).max(0.0) * 0.5);
        for (of, full, ink) in lines {
            let line: Vec<f32> = self.vitals.line(*of).map(|v| v / full.max(1e-6)).collect();
            if line.len() < 2 {
                continue;
            }
            let p = flowing(&line, KEPT, r.x, r.right(), low, high, self.vitals.flow.x.clamp(0.0, 1.0));
            let (a, b) = (p[0], p[p.len() - 1]);
            let edge = |from: (f32, f32), to: (f32, f32), new| Bend { from, c1: from, c2: to, to, new };
            let mut under: Vec<Bend> = p.windows(2).enumerate().map(|(k, s)| edge(s[0], s[1], k == 0)).collect();
            under.extend([edge(b, (b.0, r.bottom()), false), edge((b.0, r.bottom()), (a.0, r.bottom()), false), edge((a.0, r.bottom()), a, false)]);
            self.g.shape(under, ink.faint(0.16), None);
            self.g.line(&p, 2.0, *ink);
        }
        self.g.unclip();
        self.g.icon(glyph, (r.x + 24.0, r.y + 22.0), 15.0, t.dim);
        self.g.text(name, rect(r.x + 42.0, r.y + 12.0, r.w - 100.0, 20.0), 13.5, 600, t.text, Left);
        self.g.text(value, rect(r.right() - 76.0, r.y + 12.0, 60.0, 20.0), 15.0, 700, t.text, Right);
    }
    /// A little column for each core, all of them in one row however many there are.
    fn cores(&mut self, all: &[f32], r: Rect) {
        let t = self.theme;
        let all = &columns(all, 96);
        let n = all.len() as f32;
        let gap = if n > 48.0 { 1.0 } else { (r.w / n.max(1.0) * 0.25).clamp(2.0, 6.0) };
        let wide = ((r.w - gap * (n - 1.0)) / n.max(1.0)).max(1.0);
        for (k, v) in all.iter().enumerate() {
            let c = rect(r.x + k as f32 * (wide + gap), r.y, wide, r.h);
            let round = (wide / 2.0).min(4.0);
            self.g.fill(c, round, t.higher);
            // It glides from one look to the next.
            let v = self.anim(&Id::Load, 16 + k as u8, v.clamp(0.0, 1.0), true);
            let high = (r.h * v).max(round.min(2.0));
            self.g.fill(rect(c.x, c.bottom() - high, wide, high), round.min(high / 2.0), t.accent);
        }
    }
}
/// No more columns than these: where there are more cores, neighbours share one.
fn columns(all: &[f32], most: usize) -> Vec<f32> {
    let each = all.len().div_ceil(most).max(1);
    all.chunks(each).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect()
}
/// A megabyte a second: below that the free room of a drive is all there is to say, and the figure would only flicker.
fn worth_saying(moved: f64) -> bool {
    moved >= 1024.0 * 1024.0
}
fn percent(v: f32) -> String {
    format!("{} %", (v.clamp(0.0, 1.0) * 100.0).round())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_line_flows_in_from_the_right_and_stays_within() {
        let all: Vec<f32> = (0..=KEPT).map(|k| [0.0, 1.0, 0.3, 7.0, -2.0][k % 5]).collect();
        for flow in [0.0, 0.4, 1.0] {
            let p = flowing(&all, KEPT, 10.0, 128.0, 90.0, 40.0, flow);
            assert!(p.windows(2).all(|s| s[0].0 < s[1].0), "always on to the right");
            assert!(p.iter().all(|p| (40.0..=90.0).contains(&p.1)));
            let step = 118.0 / (KEPT - 1) as f32;
            assert!((p[p.len() - 1].0 - (128.0 + (1.0 - flow) * step)).abs() < 0.01);
            assert!(p[0].0 <= 10.0 + 0.01, "nothing is missing at the left");
        }
        assert_eq!(flowing(&[], KEPT, 0.0, 1.0, 0.0, 1.0, 1.0), []);
        assert_eq!(flowing(&[0.5], KEPT, 0.0, 10.0, 0.0, 4.0, 1.0), [(10.0, 2.0)]);
    }
    #[test]
    fn neighbours_share_a_column_where_there_are_too_many() {
        assert_eq!(columns(&[0.5, 1.0], 96), [0.5, 1.0]);
        assert_eq!(columns(&[], 96), [0.0f32; 0]);
        assert_eq!(columns(&[0.0, 1.0, 0.5, 0.5, 0.25], 3), [0.5, 0.5, 0.25]);
        assert!((97..600).all(|n| columns(&vec![0.5; n], 96).len() <= 96));
    }
    #[test]
    fn a_drive_says_its_speed_only_from_a_megabyte_a_second() {
        assert!(!worth_saying(0.0) && !worth_saying(900.0 * 1024.0) && worth_saying(4.0 * 1024.0 * 1024.0));
    }
    #[test]
    fn a_share_is_said_in_percent() {
        assert_eq!([percent(0.004), percent(0.996), percent(3.0), percent(-1.0)], ["0 %", "100 %", "100 %", "0 %"]);
    }
}
