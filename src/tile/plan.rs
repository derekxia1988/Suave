//! The three ways in which windows can share a screen, behind one door. *Spiral* is the tree in `tile.rs`. The other two are a row of windows,
//! each with its share:
//!
//! *Main*: the first is large, the others stand in a column beside it, or in several where one is too short for them.
//!
//! *Ribbon*: they stand side by side, as many as there is room for, and together those fill the screen. The others wait at both ends. They have
//! to be somewhere, and beside the screen there may be another one: so each stands exactly behind the last that is seen on its side.
use super::{beside, Gap, Id, Least, Place, Room, Seam, Spiral, Way, PART};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Spiral,
    Main,
    Ribbon,
}
/// Where all of them are.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Laid {
    pub places: Vec<(Id, Place)>,
    pub seams: Vec<Seam>,
    /// Those of a ribbon that are not seen: where they stand meanwhile, and where they would be if the screen went on there.
    pub hidden: Vec<(Id, Place, Place)>,
}
impl Laid {
    /// Where each window is to be put, seen or not.
    pub fn all(&self) -> impl Iterator<Item = (Id, Place)> + '_ {
        self.places.iter().copied().chain(self.hidden.iter().map(|h| (h.0, h.1)))
    }
}

/// The windows of one desktop on one screen.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    kind: Kind,
    tree: Spiral,
    /// Of the other two: who, and how much of the row it would like.
    row: Vec<(Id, f32)>,
    /// How much of the screen the large one has.
    main: Option<f32>,
    /// The first that is seen of a ribbon.
    from: usize,
    /// Those of a ribbon that have the screen for themselves whenever they are seen.
    full: Vec<Id>,
}

/// This part of a window, from each edge, is where another one is put beside it.
const EDGE: f32 = 0.27;
const MAIN: f32 = 0.56;
/// As many columns can the small ones have beside the large one.
const COLUMNS: usize = 3;
/// Those of a ribbon that want a little more than there is get along with a little less.
const SQUEEZE: f32 = 1.12;

/// `total` for all of them by their shares, but nobody gets less than its least while there is enough for that.
fn share(total: i32, of: &[(f32, i32)]) -> Vec<i32> {
    let least: i64 = of.iter().map(|o| o.1 as i64).sum();
    let total = total.max(0);
    let by = |parts: Vec<f64>| {
        // Rounded so that nothing is left over: each ends where the sum of all up to it does.
        let (sum, mut run, mut last) = (parts.iter().sum::<f64>().max(1e-9), 0.0, 0);
        let cut = |p: &f64| {
            run += p;
            let end = (run / sum * total as f64).round() as i32;
            end - std::mem::replace(&mut last, end)
        };
        parts.iter().map(cut).collect::<Vec<i32>>()
    };
    if least >= total as i64 {
        return by(of.iter().map(|o| o.1.max(1) as f64).collect());
    }
    // Whoever would get too little gets its least, and the others share the rest.
    let mut fixed = vec![false; of.len()];
    loop {
        let rest = total as f64 - of.iter().zip(&fixed).filter(|f| *f.1).map(|f| f.0 .1 as f64).sum::<f64>();
        let sum = of.iter().zip(&fixed).filter(|f| !*f.1).map(|f| f.0 .0 as f64).sum::<f64>().max(1e-9);
        let want: Vec<f64> = of.iter().zip(&fixed).map(|(o, f)| if *f { o.1 as f64 } else { rest * o.0 as f64 / sum }).collect();
        // A pixel more than that, for what is rounded away.
        let short: Vec<usize> = (0..of.len()).filter(|n| !fixed[*n] && want[*n] < of[*n].1 as f64).collect();
        if short.is_empty() {
            let mut out = by(want);
            // Rounding may still take one from somebody who has no more to give.
            while let Some(n) = (0..out.len()).find(|n| out[*n] < of[*n].1) {
                let Some(rich) = (0..out.len()).filter(|m| out[*m] > of[*m].1).max_by_key(|m| out[*m] - of[*m].1) else { break };
                (out[n], out[rich]) = (out[n] + 1, out[rich] - 1);
            }
            return out;
        }
        short.into_iter().for_each(|n| fixed[n] = true);
    }
}
fn long(p: (i32, i32), level: bool) -> i32 {
    if level {
        p.0
    } else {
        p.1
    }
}
/// The room of a row, cut into places of these lengths, with the gaps between them.
fn cut(at: Place, level: bool, gap: i32, sizes: &[i32]) -> (Vec<Place>, Vec<Place>) {
    let (mut places, mut gaps, mut off) = (vec![], vec![], 0);
    for (n, s) in sizes.iter().enumerate() {
        places.push(if level { Place { x: at.x + off, w: *s, ..at } } else { Place { y: at.y + off, h: *s, ..at } });
        off += s;
        if n + 1 < sizes.len() {
            gaps.push(if level { Place { x: at.x + off, w: gap, ..at } } else { Place { y: at.y + off, h: gap, ..at } });
            off += gap;
        }
    }
    (places, gaps)
}
fn sum(all: &[i32], gap: i32) -> i32 {
    all.iter().sum::<i32>() + gap * (all.len() as i32 - 1).max(0)
}

impl Plan {
    pub fn new(kind: Kind) -> Plan {
        Plan { kind, ..Plan::default() }
    }
    /// The same windows in the same order, another way.
    pub fn turned(&self, kind: Kind, front: Option<Id>, room: Room, least: Least) -> Plan {
        let mut p = if kind == self.kind { self.clone() } else { Plan::new(kind) };
        let mut last = None;
        for i in self.ids() {
            if p.open(i, last, room, least) {
                last = Some(i);
            }
        }
        front.into_iter().for_each(|f| _ = p.show(f, room, least));
        p
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn ids(&self) -> Vec<Id> {
        match self.kind {
            Kind::Spiral => self.tree.ids(),
            _ => self.row.iter().map(|r| r.0).collect(),
        }
    }
    pub fn has(&self, id: Id) -> bool {
        match self.kind {
            Kind::Spiral => self.tree.has(id),
            _ => self.at(id).is_some(),
        }
    }
    fn at(&self, id: Id) -> Option<usize> {
        self.row.iter().position(|r| r.0 == id)
    }
    /// Do the others stand around each other as they do there? What is seen of a ribbon just now does not matter.
    pub fn alike(&self, other: &Plan) -> bool {
        self.kind == other.kind && self.tree == other.tree && self.ids() == other.ids()
    }

    // ---------------------------------------------------------------- the large one and the others

    /// The small ones, cut into columns of so many each.
    fn columns(&self, cuts: &[usize]) -> Vec<&[(Id, f32)]> {
        let mut rest = &self.row[1..];
        let cut = |n: &usize| {
            let (column, after) = rest.split_at((*n).min(rest.len()));
            rest = after;
            column
        };
        cuts.iter().map(cut).collect()
    }
    /// All ways to cut so many into so many columns, the most even ones first, and of these the ones that fill up towards the end.
    fn cuts(small: usize, columns: usize) -> Vec<Vec<usize>> {
        let mut all: Vec<Vec<usize>> = match columns {
            0 | 1 => vec![vec![small]],
            _ => (1..small).flat_map(|n| Self::cuts(small - n, columns - 1).into_iter().map(move |rest| [vec![n], rest].concat())).collect(),
        };
        all.sort_by_key(|c| (c.iter().max().copied().unwrap_or(0) - c.iter().min().copied().unwrap_or(0), c.clone()));
        all
    }
    /// What a column needs: across, and along.
    fn column_need(of: &[(Id, f32)], level: bool, gap: i32, least: Least) -> (i32, i32) {
        let across = of.iter().map(|r| long(least(r.0), level)).max().unwrap_or(0);
        (across, sum(&of.iter().map(|r| long(least(r.0), !level)).collect::<Vec<_>>(), gap))
    }
    /// How the small ones are cut into columns, and whether all of them have room. If there is a way at all it is found: so whoever goes never
    /// leaves the others without room.
    fn spread(&self, room: Room, least: Least) -> (Vec<usize>, bool) {
        let (level, small) = (wide(room), self.row.len() - 1);
        let (along, across) = if level { (room.at.h, room.at.w) } else { (room.at.w, room.at.h) };
        let main = least(self.row[0].0);
        let holds = |cuts: &Vec<usize>, even: bool| {
            let columns = self.columns(cuts);
            let need: Vec<(i32, i32)> = columns.iter().map(|c| Self::column_need(c, level, room.gap, least)).collect();
            let fits = need.iter().all(|c| c.1 <= along) && long(main, !level) <= along;
            let wide = long(main, level) + need.iter().map(|c| c.0 + room.gap).sum::<i32>() <= across;
            // Even, if nobody would have to give anything for it.
            let halves = columns.iter().all(|c| {
                let each = (along - room.gap * (c.len() as i32 - 1)) / c.len().max(1) as i32;
                c.iter().all(|r| long(least(r.0), !level) <= each)
            });
            fits && wide && (!even || halves)
        };
        // Few columns first, and each number only when it comes to that: there are many ways to cut many windows.
        let find = |even| (1..=COLUMNS.min(small)).find_map(|n| Self::cuts(small, n).into_iter().find(|c| holds(c, even)));
        let found = find(true).or_else(|| find(false));
        (found.clone().unwrap_or(vec![small]), found.is_some())
    }
    fn lay_main(&self, room: Room, least: Least) -> Laid {
        let mut out = Laid::default();
        if self.row.len() < 2 {
            out.places.extend(self.row.first().map(|r| (r.0, room.at)));
            return out;
        }
        let (level, cuts) = (wide(room), self.spread(room, least).0);
        let columns = self.columns(&cuts);
        let need: Vec<i32> = columns.iter().map(|c| Self::column_need(c, level, room.gap, least).0).collect();
        let main = self.main.unwrap_or(MAIN);
        let total = if level { room.at.w } else { room.at.h } - room.gap;
        let sizes = share(total, &[(main, long(least(self.row[0].0), level)), (1.0 - main, sum(&need, room.gap))]);
        let (halves, gaps) = cut(room.at, level, room.gap, &sizes);
        out.places.push((self.row[0].0, halves[0]));
        out.seams.push(Seam { at: gaps[0], level, how: Gap::Main, of: room.at });
        let each = share(long((halves[1].w, halves[1].h), level) - room.gap * (cuts.len() as i32 - 1), &need.iter().map(|l| (1.0, *l)).collect::<Vec<_>>());
        let (stands, between) = cut(halves[1], level, room.gap, &each);
        out.seams.extend(between.into_iter().map(|at| Seam { at, level, how: Gap::Fixed, of: halves[1] }));
        for (column, at) in columns.into_iter().zip(stands) {
            let along = long((at.w, at.h), !level) - room.gap * (column.len() as i32 - 1);
            let sizes = share(along, &column.iter().map(|r| (r.1, long(least(r.0), !level))).collect::<Vec<_>>());
            let (places, gaps) = cut(at, !level, room.gap, &sizes);
            out.places.extend(column.iter().map(|r| r.0).zip(places));
            let pairs = column.windows(2).map(|w| Gap::Between(w[0].0, w[1].0));
            out.seams.extend(gaps.into_iter().zip(pairs).map(|(g, how)| Seam { at: g, level: !level, how, of: at }));
        }
        out
    }

    // ---------------------------------------------------------------- the ribbon

    /// From this one on: the first that is not seen any more.
    fn until(&self, from: usize, room: Room, least: Least) -> usize {
        let (mut wish, mut need, mut n) = (0.0, 0, from);
        while let Some(r) = self.row.get(n) {
            if n > from && (self.filled(r.0) || self.filled(self.row[from].0)) {
                break;
            }
            (wish, need) = (wish + r.1, need + least(r.0).0 + if n > from { room.gap } else { 0 });
            if n > from && (wish > SQUEEZE || need > room.at.w) {
                break;
            }
            n += 1;
        }
        n
    }
    /// The first one so that nothing is empty at the end: if all from here on are seen, those before them may be as well.
    fn start(&self, from: usize, room: Room, least: Least) -> usize {
        let mut from = from.min(self.row.len().saturating_sub(1));
        while from > 0 {
            // One that fills the screen is an end as well: nobody shares it with that.
            let end = self.until(from, room, least);
            let ends = self.row.get(end).is_none_or(|r| self.filled(r.0));
            if !ends || self.until(from - 1, room, least) != end {
                break;
            }
            from -= 1;
        }
        from
    }
    fn lay_ribbon(&self, room: Room, least: Least) -> Laid {
        let mut out = Laid::default();
        if self.row.is_empty() {
            return out;
        }
        let from = self.start(self.from, room, least);
        let to = self.until(from, room, least);
        let seen = &self.row[from..to];
        let sizes = share(room.at.w - room.gap * (seen.len() as i32 - 1), &seen.iter().map(|r| (r.1, least(r.0).0)).collect::<Vec<_>>());
        let (places, gaps) = cut(room.at, true, room.gap, &sizes);
        out.places.extend(seen.iter().map(|r| r.0).zip(places.iter().copied()));
        let pairs = seen.windows(2).map(|w| Gap::Between(w[0].0, w[1].0));
        out.seams.extend(gaps.into_iter().zip(pairs).map(|(at, how)| Seam { at, level: true, how, of: room.at }));
        let wide = |r: &(Id, f32)| ((room.at.w as f32 * if self.filled(r.0) { 1.0 } else { r.1 }).round() as i32).clamp(1, room.at.w.max(1));
        // One that cannot be as narrow as the one it stands behind reaches farther in, behind the others, and never out of the screen.
        let behind = |r: &(Id, f32), end: Place| end.w.max(least(r.0).0).min(room.at.w);
        let mut x = room.at.x;
        for r in self.row[..from].iter().rev() {
            x -= wide(r) + room.gap;
            out.hidden.push((r.0, Place { w: behind(r, places[0]), ..places[0] }, Place { x, w: wide(r), ..room.at }));
        }
        let mut x = room.at.x + room.at.w + room.gap;
        for r in &self.row[to..] {
            let (end, w) = (places[places.len() - 1], behind(r, places[places.len() - 1]));
            out.hidden.push((r.0, Place { x: end.x + end.w - w, w, ..end }, Place { x, w: wide(r), ..room.at }));
            x += wide(r) + room.gap;
        }
        out
    }
    pub fn filled(&self, id: Id) -> bool {
        self.full.contains(&id)
    }
    /// Only on a ribbon: it gets the whole screen, or its share again. True if that is news.
    pub fn fill(&mut self, id: Id, on: bool) -> bool {
        if self.kind != Kind::Ribbon || !self.has(id) || self.filled(id) == on {
            return false;
        }
        self.full.retain(|i| *i != id);
        self.full.extend(on.then_some(id));
        true
    }
    /// Move the ribbon so far that this one is seen, and no farther. True: it has moved.
    pub fn show(&mut self, id: Id, room: Room, least: Least) -> bool {
        let Some(n) = self.at(id).filter(|_| self.kind == Kind::Ribbon) else { return false };
        let was = self.start(self.from, room, least);
        let mut from = was.min(n);
        while self.until(from, room, least) <= n {
            from += 1;
        }
        self.from = from;
        from != was
    }
    /// How much of a ribbon a new one gets: half of the screen, a third of one that is very wide, and all of one that stands upright.
    fn usual(room: Room) -> f32 {
        match room.at.w as f32 / room.at.h.max(1) as f32 {
            r if r > 2.2 => 1.0 / 3.0,
            r if r < 1.0 => 1.0,
            _ => 0.5,
        }
    }

    // ---------------------------------------------------------------- all three

    /// Where each of them stands, and the gaps between them.
    pub fn lay(&self, room: Room, least: Least) -> Laid {
        match self.kind {
            Kind::Spiral => {
                let (places, seams) = self.tree.lay(room, least);
                Laid { places, seams, hidden: vec![] }
            }
            Kind::Main => self.lay_main(room, least),
            Kind::Ribbon => self.lay_ribbon(room, least),
        }
    }
    /// Is there room for all of them?
    pub fn fits(&self, room: Room, least: Least) -> bool {
        match self.kind {
            Kind::Spiral => self.tree.fits(room, least),
            Kind::Main => match &self.row[..] {
                [] => true,
                [one] => within(least(one.0), room),
                _ => self.spread(room, least).1,
            },
            Kind::Ribbon => self.row.iter().all(|r| within(least(r.0), room)),
        }
    }
    /// One more, at `front`. False: there is no room for it, nothing has changed, and it had better float.
    pub fn open(&mut self, new: Id, front: Option<Id>, room: Room, least: Least) -> bool {
        if self.kind == Kind::Spiral {
            return self.tree.open(new, front, room, least);
        }
        if self.has(new) {
            return true;
        }
        let mut tried = self.clone();
        match self.kind {
            // The large one stays, whoever comes.
            Kind::Main => tried.row.push((new, tried.even())),
            _ => {
                let after = front.and_then(|f| self.at(f)).map_or(self.row.len(), |n| n + 1);
                tried.row.insert(after, (new, Self::usual(room)));
                tried.from += usize::from(after < tried.from);
                tried.show(new, room, least);
            }
        }
        // One that is alone gets all there is, even if it would like more.
        // On a ribbon nobody has to make room for it.
        let fits = self.row.is_empty() || if self.kind == Kind::Ribbon { within(least(new), room) } else { tried.fits(room, least) };
        if fits {
            *self = tried;
        }
        fits
    }
    /// As this one stands, but of the size that those that are there have now.
    pub fn sized(mut self, now: &Plan) -> Plan {
        // One that is empty says nothing about it: everybody was away.
        self.main = now.main.or(self.main);
        self.full.retain(|i| now.filled(*i) || !now.has(*i));
        self.full.extend(now.full.iter().filter(|i| !self.full.contains(i)).copied().collect::<Vec<_>>());
        for r in &mut self.row {
            r.1 = now.at(r.0).map_or(r.1, |n| now.row[n].1);
        }
        self
    }
    /// The share by which a new one in a column gets as much as the others on average.
    fn even(&self) -> f32 {
        let small = self.row.iter().skip(1);
        let n = small.clone().count();
        if n == 0 {
            1.0
        } else {
            small.map(|r| r.1).sum::<f32>() / n as f32
        }
    }
    /// As this one is, but only with those that are there.
    pub fn only(&self, there: impl Fn(Id) -> bool) -> Plan {
        let mut p = self.clone();
        self.ids().into_iter().filter(|i| !there(*i)).for_each(|i| p.close(i));
        p
    }
    pub fn close(&mut self, id: Id) {
        self.tree.close(id);
        self.full.retain(|i| *i != id);
        if let Some(n) = self.at(id) {
            self.row.remove(n);
            self.from -= usize::from(n < self.from);
        }
    }
    /// Each in the place of the other. False: one of them is too large for that, and nothing has changed.
    pub fn swap(&mut self, one: Id, other: Id, room: Room, least: Least) -> bool {
        if self.kind == Kind::Spiral {
            return self.tree.swap(one, other, room, least);
        }
        let (Some(a), Some(b)) = (self.at(one), self.at(other)) else { return false };
        self.only_if(a != b, room, least, |p| {
            // In a column the place has its size; on a ribbon each keeps its own.
            if p.kind == Kind::Ribbon {
                p.row.swap(a, b);
                p.show(one, room, least);
            } else {
                (p.row[a].0, p.row[b].0) = (other, one);
            }
        })
    }
    /// Put one that is there beside another. False: there is no room for the two, or no such place, and nothing has changed.
    pub fn put(&mut self, id: Id, beside: Id, way: Way, room: Room, least: Least) -> bool {
        if self.kind == Kind::Spiral {
            return self.tree.put(id, beside, way, room, least);
        }
        // The line in which the other one stands: the large one is alone in its own.
        let along = way.level() == (self.kind == Kind::Ribbon || !wide(room));
        if id == beside || !along || !self.has(id) || self.kind == Kind::Main && self.at(beside) == Some(0) {
            return false;
        }
        self.only_if(self.has(beside), room, least, |p| {
            let was = p.row.remove(p.at(id).unwrap());
            let n = p.at(beside).unwrap() + usize::from(!way.first());
            p.row.insert(n, was);
            p.show(id, room, least);
        })
    }
    fn only_if(&mut self, may: bool, room: Room, least: Least, what: impl FnOnce(&mut Plan)) -> bool {
        if !may {
            return false;
        }
        let mut tried = self.clone();
        what(&mut tried);
        let fits = tried.fits(room, least);
        if fits {
            *self = tried;
        }
        fits
    }
    /// The gap has been pulled so that the first part ends here.
    pub fn pull(&mut self, seam: &Seam, to: i32, room: Room, least: Least) {
        let now = if seam.level { seam.at.x } else { seam.at.y };
        match &seam.how {
            Gap::Fork(_) => self.tree.pull(seam, to),
            Gap::Fixed => {}
            Gap::Main => {
                let (from, long) = if seam.level { (seam.of.x, seam.of.w - seam.at.w) } else { (seam.of.y, seam.of.h - seam.at.h) };
                self.main = Some(((to - from) as f32 / long.max(1) as f32).clamp(PART, 1.0 - PART));
            }
            Gap::Between(a, b) => {
                let (Some(n), Some(m)) = (self.at(*a), self.at(*b)) else { return };
                let laid = self.lay(room, least);
                let size = |i: Id| laid.places.iter().find(|p| p.0 == i).map_or(0, |p| long((p.1.w, p.1.h), seam.level));
                let (a, b) = (size(*a), size(*b));
                let both = (a + b).max(1);
                let first = (a + to - now).clamp((both as f32 * PART) as i32, (both as f32 * (1.0 - PART)) as i32);
                // Only these two change, and together they keep what they had.
                let had = self.row[n].1 + self.row[m].1;
                self.row[n].1 = had * first as f32 / both as f32;
                self.row[m].1 = had - self.row[n].1;
            }
        }
    }
    /// The gap nearest to this window that lies across that way is moved by so many pixels.
    pub fn grow(&mut self, id: Id, way: Way, by: i32, room: Room, least: Least) {
        if self.kind == Kind::Spiral {
            return self.tree.grow(id, way, by, room, least);
        }
        if way.level() && self.fill(id, false) {
            // It gives the others room again, and that is the step.
            self.show(id, room, least);
            return;
        }
        let laid = self.lay(room, least);
        let by = if way.first() { -by } else { by };
        let Some((_, p)) = laid.places.iter().find(|p| p.0 == id) else { return };
        // The one it touches: at the side it is to grow to, or else at the other one.
        let far = |s: &&Seam| {
            let (a, b, at) = if s.level { (p.x, p.x + p.w, s.at.x) } else { (p.y, p.y + p.h, s.at.y) };
            let ahead = if way.first() { at < a } else { at >= b };
            (!ahead, (at - a).abs().min((at - b).abs()))
        };
        let across = |s: &&Seam| {
            let (p, s) = (*p, s.at);
            // Without air between them a gap is a line, and can be moved all the same.
            if way.level() {
                s.y < p.y + p.h && p.y < s.y + s.h
            } else {
                s.x < p.x + p.w && p.x < s.x + s.w
            }
        };
        let seam = laid.seams.iter().filter(|s| s.level == way.level() && s.how != Gap::Fixed).filter(across).min_by_key(far);
        if let Some(s) = seam {
            let now = if s.level { s.at.x } else { s.at.y };
            self.pull(s, now + by, room, least);
        } else if let (Kind::Ribbon, true, Some(n)) = (self.kind, way.level() && self.row.len() > 1, self.at(id)) {
            // It has the screen for itself: made narrower, it lets its neighbour in.
            self.row[n].1 = (self.row[n].1.min(1.0) + by as f32 / room.at.w.max(1) as f32).clamp(0.2, 1.0);
            self.show(id, room, least);
        }
    }
    /// How they stand once this one is let go here: near an edge of another it goes beside that, where there is such a place, and in its middle
    /// the two change places. None: over none of the others.
    pub fn dropped(&self, id: Id, at: (i32, i32), room: Room, least: Least) -> Option<Plan> {
        let (on, p) = self.lay(room, least).places.into_iter().find(|t| t.0 != id && t.1.has(at.0, at.1))?;
        let (u, v) = ((at.0 - p.x) as f32 / p.w.max(1) as f32, (at.1 - p.y) as f32 / p.h.max(1) as f32);
        let mut near = [(u, Way::Left), (1.0 - u, Way::Right), (v, Way::Up), (1.0 - v, Way::Down)];
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut to = self.clone();
        // In a row only two of the edges lead anywhere.
        let rows = self.kind != Kind::Spiral;
        let beside = near.into_iter().take(if rows { 4 } else { 1 }).any(|(far, way)| far < EDGE && to.put(id, on, way, room, least));
        (beside || to.swap(id, on, room, least)).then_some(to)
    }
    /// The window that is reached from this one by going that way. On a ribbon also one that is not seen.
    pub fn next(&self, id: Id, way: Way, room: Room, least: Least) -> Option<Id> {
        if self.kind != Kind::Ribbon {
            return beside(&self.lay(room, least).places, id, way);
        }
        let n = self.at(id).filter(|_| way.level())?;
        self.row.get(if way.first() { n.checked_sub(1)? } else { n + 1 }).map(|r| r.0)
    }
}
/// Wider than high: the large one stands beside the others, and not above them.
fn wide(room: Room) -> bool {
    room.at.w >= room.at.h
}
fn within(need: (i32, i32), room: Room) -> bool {
    need.0 <= room.at.w && need.1 <= room.at.h
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    const ROOM: Room = Room { at: Place { x: 10, y: 64, w: 1900, h: 940 }, gap: 10 };
    const TALL: Room = Room { at: Place { x: -1070, y: 40, w: 1060, h: 1800 }, gap: 10 };
    fn small(_: Id) -> (i32, i32) {
        (100, 80)
    }
    fn filled(kind: Kind, n: isize, room: Room) -> Plan {
        let mut p = Plan::new(kind);
        (1..=n).for_each(|i| assert!(p.open(i, Some(i - 1), room, &small)));
        p
    }
    fn of(p: &Plan, id: Id, room: Room) -> Place {
        p.lay(room, &small).places.into_iter().find(|q| q.0 == id).unwrap().1
    }
    fn seen(p: &Plan) -> Vec<Id> {
        p.lay(ROOM, &small).places.iter().map(|q| q.0).collect()
    }
    /// What is seen fills the room together with the gaps, none lies over another, and nobody is forgotten.
    fn whole(p: &Plan, room: Room, least: Least) {
        let l = p.lay(room, least);
        let area = |p: &Place| p.w as i64 * p.h as i64;
        if !l.places.is_empty() {
            assert_eq!(l.places.iter().map(|q| area(&q.1)).sum::<i64>() + l.seams.iter().map(|s| area(&s.at)).sum::<i64>(), area(&room.at), "{l:?}");
        }
        for (n, (_, a)) in l.places.iter().enumerate() {
            assert!(a.x >= room.at.x && a.y >= room.at.y && a.x + a.w <= room.at.x + room.at.w && a.y + a.h <= room.at.y + room.at.h && a.w >= 0 && a.h >= 0, "{l:?}");
            for (_, b) in &l.places[n + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "{a:?} {b:?}");
            }
        }
        // Behind one that is seen, and in truth beside the screen.
        for (_, at, truly) in &l.hidden {
            assert!(at.x >= room.at.x && at.x + at.w <= room.at.x + room.at.w && (at.y, at.h) == (room.at.y, room.at.h), "{l:?}");
            assert!(l.places.iter().any(|q| q.1.x >= at.x && q.1.x + q.1.w <= at.x + at.w), "{l:?}");
            assert!(truly.x + truly.w <= room.at.x || truly.x >= room.at.x + room.at.w, "{l:?}");
        }
        let (mut a, mut b): (Vec<Id>, Vec<Id>) = (l.all().map(|q| q.0).collect(), p.ids());
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
    #[test]
    fn shares_come_out_even_and_nobody_gets_too_little() {
        assert_eq!(share(100, &[(1.0, 0), (1.0, 0), (1.0, 0)]), [33, 34, 33]);
        assert_eq!(share(100, &[(1.0, 60), (1.0, 0), (1.0, 0)]), [60, 20, 20]);
        assert_eq!(share(100, &[(1.0, 60), (9.0, 30), (0.0, 5)]), [60, 35, 5]);
        // Not enough for all.
        assert_eq!(share(90, &[(1.0, 60), (1.0, 120)]), [30, 60]);
        assert_eq!(share(0, &[(1.0, 60), (1.0, 120)]), [0, 0]);
        assert_eq!(share(-7, &[(1.0, 1)]), [0]);
        assert!(share(100, &[]).is_empty());
    }
    #[test]
    fn a_large_one_and_a_column() {
        let p = filled(Kind::Main, 4, ROOM);
        assert_eq!(of(&p, 1, ROOM), Place { x: 10, y: 64, w: 1058, h: 940 });
        assert_eq!([2, 3, 4].map(|i| (of(&p, i, ROOM).x, of(&p, i, ROOM).h)), [(1078, 307), (1078, 306), (1078, 307)]);
        whole(&p, ROOM, &small);
        // Alone it has everything, and on an upright screen it stands above the others.
        assert_eq!(of(&filled(Kind::Main, 1, ROOM), 1, ROOM), ROOM.at);
        let p = filled(Kind::Main, 3, TALL);
        assert_eq!((of(&p, 1, TALL).w, of(&p, 2, TALL).y, of(&p, 2, TALL).w), (1060, of(&p, 3, TALL).y, 525));
        whole(&p, TALL, &small);
    }
    #[test]
    fn a_column_that_is_too_short_becomes_two() {
        let least = |_: Id| (300, 280);
        let mut p = Plan::new(Kind::Main);
        for i in 1..=5 {
            assert!(p.open(i, None, ROOM, &least));
        }
        let l = p.lay(ROOM, &least);
        let mut columns: Vec<i32> = l.places[1..].iter().map(|q| q.1.x).collect();
        columns.dedup();
        assert_eq!(columns.len(), 2, "{l:?}");
        assert!(l.places.iter().all(|q| q.1.w >= 300 && q.1.h >= 280));
        whole(&p, ROOM, &least);
        // And when all are full, nobody else gets in.
        let mut n = 5;
        while p.open(n + 1, None, ROOM, &least) {
            n += 1;
            whole(&p, ROOM, &least);
        }
        let before = p.clone();
        assert!(n >= 9 && !p.open(99, None, ROOM, &least) && p == before, "{n}");
    }
    #[test]
    fn another_becomes_the_large_one() {
        let mut p = filled(Kind::Main, 3, ROOM);
        assert_eq!((p.next(3, Way::Left, ROOM, &small), p.next(1, Way::Right, ROOM, &small)), (Some(1), Some(2)));
        assert!(p.swap(3, 1, ROOM, &small));
        assert_eq!(p.ids(), [3, 2, 1]);
        assert_eq!(of(&p, 3, ROOM).h, 940);
        // Beside the large one there is no place; in the column there is.
        assert!(!p.put(2, 3, Way::Right, ROOM, &small) && !p.put(2, 3, Way::Up, ROOM, &small));
        assert!(p.put(2, 1, Way::Down, ROOM, &small) && p.ids() == [3, 1, 2]);
        // The large one goes, and the next is it.
        p.close(3);
        assert_eq!((p.ids(), of(&p, 1, ROOM).h), (vec![1, 2], 940));
    }
    #[test]
    fn a_ribbon_shows_as_many_as_there_is_room_for() {
        let mut p = filled(Kind::Ribbon, 4, ROOM);
        assert_eq!((p.ids(), seen(&p)), (vec![1, 2, 3, 4], vec![3, 4]));
        whole(&p, ROOM, &small);
        assert_eq!([3, 4].map(|i| of(&p, i, ROOM).w), [945, 945]);
        // No farther than it has to.
        assert!(!p.show(3, ROOM, &small) && p.show(2, ROOM, &small));
        assert_eq!(seen(&p), [2, 3]);
        assert!(p.show(1, ROOM, &small) && !p.show(2, ROOM, &small));
        assert_eq!(seen(&p), [1, 2]);
        assert!(p.show(4, ROOM, &small));
        // One in between comes right after the one in front, and is seen.
        assert!(p.open(9, Some(1), ROOM, &small));
        assert_eq!((p.ids(), seen(&p).contains(&9)), (vec![1, 9, 2, 3, 4], true));
        // Nothing stays empty at the end.
        p.show(4, ROOM, &small);
        p.close(4);
        assert_eq!(seen(&p), [2, 3]);
        [1, 9, 2].into_iter().for_each(|i| p.close(i));
        assert_eq!((seen(&p), of(&p, 3, ROOM)), (vec![3], ROOM.at));
        p.close(3);
        assert!(p.lay(ROOM, &small) == Laid::default());
    }
    #[test]
    fn a_ribbon_is_as_wide_as_the_screen_allows() {
        let wide = Room { at: Place { x: 0, y: 0, w: 3440, h: 1400 }, gap: 10 };
        let count = |r: Room| filled(Kind::Ribbon, 6, r).lay(r, &small).places.len();
        assert_eq!((count(wide), count(ROOM), count(TALL)), (3, 2, 1));
        // Two that need more than half each are shown one by one.
        let mut p = Plan::new(Kind::Ribbon);
        (1..=2).for_each(|i| assert!(p.open(i, None, ROOM, &|_| (1000, 500))));
        assert_eq!(p.lay(ROOM, &|_| (1000, 500)).places, [(2, ROOM.at)]);
        // One that is larger than the screen has no place on it.
        assert!(!p.open(3, None, ROOM, &|i| if i == 3 { (2000, 500) } else { (1000, 500) }));
    }
    #[test]
    fn going_along_a_ribbon_and_moving_on_it() {
        let mut p = filled(Kind::Ribbon, 4, ROOM);
        let go = |p: &Plan, i, w| p.next(i, w, ROOM, &small);
        assert_eq!([go(&p, 3, Way::Left), go(&p, 1, Way::Left), go(&p, 4, Way::Right), go(&p, 3, Way::Up)], [Some(2), None, None, None]);
        assert!(p.swap(3, 2, ROOM, &small));
        assert_eq!((p.ids(), seen(&p)), (vec![1, 3, 2, 4], vec![3, 2]));
        assert!(p.put(4, 1, Way::Left, ROOM, &small));
        assert_eq!((p.ids(), seen(&p)), (vec![4, 1, 3, 2], vec![4, 1]));
        assert!(!p.put(4, 1, Way::Up, ROOM, &small) && !p.put(4, 4, Way::Left, ROOM, &small) && !p.swap(4, 77, ROOM, &small));
    }
    #[test]
    fn a_gap_is_pulled_and_only_its_two_change() {
        let mut p = filled(Kind::Main, 4, ROOM);
        let l = p.lay(ROOM, &small);
        let (large, first) = (l.seams[0].clone(), l.seams.iter().find(|s| s.how == Gap::Between(2, 3)).unwrap().clone());
        let last = of(&p, 4, ROOM);
        p.pull(&first, first.at.y + 60, ROOM, &small);
        assert_eq!((of(&p, 2, ROOM).h, of(&p, 3, ROOM).h, of(&p, 4, ROOM)), (367, 246, last));
        p.pull(&large, 700, ROOM, &small);
        assert_eq!(of(&p, 1, ROOM).w, 690);
        p.grow(1, Way::Right, 50, ROOM, &small);
        assert_eq!(of(&p, 1, ROOM).w, 740);
        p.grow(3, Way::Left, 40, ROOM, &small);
        assert_eq!(of(&p, 1, ROOM).w, 700);
        whole(&p, ROOM, &small);
        // On a ribbon the two that are seen share it, and one that is alone lets its neighbour in.
        let mut p = filled(Kind::Ribbon, 3, ROOM);
        p.grow(3, Way::Left, 100, ROOM, &small);
        assert_eq!((seen(&p), of(&p, 3, ROOM).w), (vec![2, 3], 1045));
        whole(&p, ROOM, &small);
        let mut p = filled(Kind::Ribbon, 2, TALL);
        (0..8).for_each(|_| p.grow(2, Way::Left, 100, TALL, &small));
        (0..8).for_each(|_| p.grow(1, Way::Left, 100, TALL, &small));
        whole(&p, TALL, &small);
    }
    #[test]
    fn let_go_over_another_one() {
        let drop = |p: &Plan, i, x, y| p.dropped(i, (x, y), ROOM, &small).map(|p| p.ids());
        let p = filled(Kind::Spiral, 3, ROOM);
        assert_eq!((drop(&p, 1, 1400, 90), drop(&p, 1, 1400, 300)), (Some(vec![1, 2, 3]), Some(vec![2, 1, 3])));
        // Over itself, or over nothing.
        assert_eq!((drop(&p, 1, 300, 300), drop(&p, 1, 5, 5)), (None, None));
        // The large one is only ever changed for another; in the column there is a place above and one below each.
        let p = filled(Kind::Main, 4, ROOM);
        assert_eq!((drop(&p, 4, 20, 500), drop(&p, 4, 500, 500)), (Some(vec![4, 2, 3, 1]), Some(vec![4, 2, 3, 1])));
        assert_eq!((drop(&p, 4, 1400, 70), drop(&p, 4, 1400, 200)), (Some(vec![1, 4, 2, 3]), Some(vec![1, 4, 3, 2])));
        // On a ribbon, left and right.
        let mut p = filled(Kind::Ribbon, 3, ROOM);
        assert_eq!((drop(&p, 2, 1890, 70), drop(&p, 2, 1400, 70)), (Some(vec![1, 3, 2]), Some(vec![1, 3, 2])));
        p.show(1, ROOM, &small);
        assert_eq!(drop(&p, 2, 20, 500), Some(vec![2, 1, 3]));
    }
    #[test]
    fn one_that_waits_never_reaches_out_of_the_screen() {
        let least = |i: Id| if i == 1 || i == 4 { (1200, 500) } else { (300, 200) };
        let mut p = Plan::new(Kind::Ribbon);
        (1..=4).for_each(|i| assert!(p.open(i, Some(i - 1), ROOM, &least)));
        p.show(2, ROOM, &least);
        let l = p.lay(ROOM, &least);
        assert_eq!(l.places.iter().map(|q| q.0).collect::<Vec<_>>(), [2, 3]);
        let of = |i| l.hidden.iter().find(|h| h.0 == i).unwrap().1;
        assert_eq!((of(1).x, of(1).w, of(4).x + of(4).w, of(4).w), (10, 1200, 1910, 1200));
        whole(&p, ROOM, &least);
    }
    #[test]
    fn without_air_between_them_the_keys_still_move_a_gap() {
        let room = Room { gap: 0, ..ROOM };
        for kind in [Kind::Main, Kind::Ribbon] {
            let mut p = Plan::new(kind);
            (1..=2).for_each(|i| assert!(p.open(i, Some(i - 1), room, &small)));
            let w = |p: &Plan, i| p.lay(room, &small).places.iter().find(|q| q.0 == i).unwrap().1.w;
            let (a, b) = (w(&p, 1), w(&p, 2));
            p.grow(2, Way::Left, 40, room, &small);
            assert_eq!((w(&p, 1), w(&p, 2)), (a - 40, b + 40), "{kind:?}");
        }
    }
    #[test]
    fn who_comes_back_leaves_the_others_as_large_as_they_are_now() {
        let mut p = filled(Kind::Main, 3, ROOM);
        let was = p.clone();
        p.close(3);
        p.grow(1, Way::Right, 200, ROOM, &small);
        let wide = of(&p, 1, ROOM).w;
        assert!(was.only(|i| i != 3).alike(&p));
        // Where everybody was away, nothing is known that would be newer.
        assert_eq!(was.clone().sized(&Plan::new(p.kind())).main, was.main);
        let back = was.sized(&p);
        assert_eq!((back.ids(), of(&back, 1, ROOM).w), (vec![1, 2, 3], wide));
    }
    #[test]
    fn one_that_is_too_large_does_not_keep_the_others_off_a_ribbon() {
        let least = |i: Id| if i == 1 { (2500, 500) } else { (300, 200) };
        let mut p = Plan::new(Kind::Ribbon);
        assert!((1..=3).all(|i| p.open(i, Some(i - 1), ROOM, &least)) && !p.open(9, None, ROOM, &|_| (2500, 100)));
    }
    #[test]
    fn one_that_fills_the_screen_stands_alone_and_is_glided_past() {
        let mut p = filled(Kind::Ribbon, 4, ROOM);
        p.show(1, ROOM, &small);
        assert!(p.fill(2, true) && !p.fill(2, true) && p.filled(2));
        // Neither the one before nor the one after shares the screen with it.
        for (go, want) in [(1, vec![1]), (2, vec![2]), (3, vec![3, 4]), (2, vec![2]), (1, vec![1])] {
            p.show(go, ROOM, &small);
            assert_eq!(seen(&p), want, "{go}");
            whole(&p, ROOM, &small);
        }
        // Going back from it, those before it share the screen as they did.
        let mut q = filled(Kind::Ribbon, 4, ROOM);
        assert!(q.fill(3, true));
        for (go, want) in [(3, vec![3]), (2, vec![1, 2]), (1, vec![1, 2]), (3, vec![3]), (4, vec![4])] {
            q.show(go, ROOM, &small);
            assert_eq!(seen(&q), want, "{go}");
            whole(&q, ROOM, &small);
        }
        p.show(2, ROOM, &small);
        assert_eq!(of(&p, 2, ROOM), ROOM.at);
        // Beside the screen it is as wide as that.
        p.show(3, ROOM, &small);
        let l = p.lay(ROOM, &small);
        assert_eq!(l.hidden.iter().find(|h| h.0 == 2).unwrap().2.w, ROOM.at.w);
        // Smaller again, it has the share it had. Whoever goes and comes back is as it was.
        p.show(2, ROOM, &small);
        let q = p.only(|i| i != 3).sized(&p);
        assert!(q.filled(2) && !p.clone().fill(9, true));
        p.grow(2, Way::Left, 40, ROOM, &small);
        assert!(!p.filled(2) && seen(&p).len() == 2);
        p.fill(2, true);
        p.close(2);
        assert!(!p.filled(2) && p.open(2, Some(1), ROOM, &small) && !p.filled(2));
        // The other ways know nothing of it.
        assert!(!filled(Kind::Spiral, 2, ROOM).fill(1, true) && !filled(Kind::Main, 2, ROOM).fill(1, true));
    }
    #[test]
    fn from_one_way_to_another() {
        let kinds = [Kind::Spiral, Kind::Main, Kind::Ribbon];
        for a in kinds {
            for b in kinds {
                let p = filled(a, 5, ROOM);
                let q = p.turned(b, Some(2), ROOM, &small);
                assert_eq!((q.kind(), q.ids().len(), q.has(2)), (b, 5, true));
                assert!(q.lay(ROOM, &small).places.iter().any(|x| x.0 == 2));
                whole(&q, ROOM, &small);
                assert_eq!(p.alike(&q), a == b);
            }
        }
    }
    /// Whatever is done in whatever order, on both kinds of screen.
    #[test]
    fn nothing_breaks_them() {
        let mut seed = 0x9E37_79B9u32;
        let mut dice = move |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        let least = |id: Id| (90 + (id as i32 * 37) % 260, 60 + (id as i32 * 53) % 200);
        for (kind, room) in [(Kind::Main, ROOM), (Kind::Main, TALL), (Kind::Ribbon, ROOM), (Kind::Ribbon, TALL), (Kind::Spiral, ROOM)] {
            let (mut p, mut there) = (Plan::new(kind), vec![]);
            for new in 1..if cfg!(debug_assertions) { 700 } else { 3000 } {
                let one = |d: u32| there.get(d as usize % there.len().max(1)).copied();
                let (a, b) = (one(dice(97)), one(dice(89)));
                let way = [Way::Left, Way::Right, Way::Up, Way::Down][dice(4) as usize];
                match (dice(8), a, b) {
                    (0 | 1, ..) if there.len() < 14 => {
                        if p.open(new, a, room, &least) {
                            there.push(new);
                        }
                    }
                    (2, Some(a), _) => {
                        p.close(a);
                        there.retain(|i| *i != a);
                    }
                    (3, Some(a), Some(b)) => _ = p.swap(a, b, room, &least),
                    (4, Some(a), Some(b)) => _ = p.put(a, b, way, room, &least),
                    (5, Some(a), _) => p.grow(a, way, dice(300) as i32, room, &least),
                    (6, Some(a), _) => {
                        p.fill(a, dice(3) == 0);
                        p.show(a, room, &least);
                        assert!(p.lay(room, &least).places.iter().any(|q| q.0 == a));
                    }
                    _ => {
                        let seams = p.lay(room, &least).seams;
                        if let Some(seam) = seams.get(dice(23) as usize) {
                            p.pull(seam, dice(2000) as i32 - 200, room, &least);
                        }
                    }
                }
                let (mut ids, mut all) = (p.ids(), there.clone());
                ids.sort();
                all.sort();
                assert_eq!(ids, all);
                whole(&p, room, &least);
                if there.len() > 1 {
                    assert!(p.fits(room, &least), "{kind:?}");
                    for (id, q) in p.lay(room, &least).places {
                        assert!(q.w >= least(id).0 && q.h >= least(id).1, "{kind:?} {id} {q:?} {:?}", least(id));
                    }
                }
            }
        }
    }
}
