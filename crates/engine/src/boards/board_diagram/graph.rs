//! Boxes joined by lines, laid out in ranks along a direction: flowcharts, classes, states and
//! entities all end here. Boxes may hold others (a group); each group is laid out by itself, and a
//! line that leaves it goes through a port on its border, so no line crosses a box. A label is
//! laid out like a box of its own, so nothing lies over it.
//!
//! Everything here is in flow space: `along` the direction and `across` it. [`place`] turns that
//! into the drawing's x and y.

use figcraft_geom::{Point, Rect};

/// Which way a graph flows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Flow {
    #[default]
    Down,
    Up,
    Right,
    Left,
}

impl Flow {
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id.trim().to_ascii_uppercase().as_str() {
            "TD" | "TB" | "V" => Flow::Down,
            "BT" | "^" => Flow::Up,
            "LR" | ">" => Flow::Right,
            "RL" | "<" => Flow::Left,
            _ => return None,
        })
    }

    /// Whether it runs down or up the page.
    fn upright(self) -> bool {
        matches!(self, Flow::Down | Flow::Up)
    }
}

/// How a box's border runs, for where lines meet it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Edge {
    #[default]
    Flat,
    /// Pointed in the middle of each side.
    Pointed,
    Round,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Block {
    /// As drawn, in x and y. A group's comes from what it holds; this is the least it gets.
    pub size: (f64, f64),
    pub group: bool,
    pub parent: Option<usize>,
    pub edge: Edge,
    /// Room a group keeps above what it holds, for its title.
    pub head: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Link {
    pub from: usize,
    pub to: usize,
    /// The label's size; nothing where there is none.
    pub label: Option<(f64, f64)>,
}

/// Where a link runs: from its start to its end through points, straight between two with the same
/// place across the flow and in a curve along it otherwise.
#[derive(Clone, Debug, Default)]
pub(super) struct Route {
    pub points: Vec<Point>,
    pub label: Option<Point>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Placed {
    pub blocks: Vec<Rect>,
    pub routes: Vec<Route>,
    pub size: (f64, f64),
}

/// Space between ranks at least, between boxes in a rank, and around lines.
const RANK_GAP: f64 = 30.0;
const GAP: f64 = 44.0;
const LINE_GAP: f64 = 18.0;
/// Space inside a group's border.
const INSIDE: f64 = 22.0;
/// Room beside a box for a line from it to itself.
pub(super) const LOOP: f64 = 38.0;

type Pair = (f64, f64);

/// What stands in a rank of one group.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Block(usize),
    /// Where link `.0` crosses the group's border.
    Port(usize),
    /// Link `.0` passing a rank, and its label.
    Pass,
    Label,
}

#[derive(Clone, Debug)]
struct Cell {
    what: What,
    rank: i32,
    /// Across and along.
    size: Pair,
    /// Its middle across the flow, and its start along it.
    x: f64,
    y: f64,
}

/// A piece of a link inside one group, from the earlier rank to the later.
#[derive(Clone, Debug)]
struct Piece {
    link: usize,
    /// Cells it runs through, its ends included.
    cells: Vec<usize>,
}

/// One group (or the whole graph) laid out.
#[derive(Clone, Debug, Default)]
struct Level {
    size: Pair,
    /// Each block's start, across and along.
    starts: Vec<(usize, Pair)>,
    /// Each link's run through the group, and where its label is.
    runs: Vec<(usize, Vec<Pair>, Option<Pair>)>,
    /// Where across a link crosses the border.
    ports: Vec<(usize, f64)>,
}

struct Graph<'a> {
    blocks: &'a [Block],
    links: &'a [Link],
    flow: Flow,
    /// Per link: the group both ends are in, and whether it runs against the flow there.
    meets: Vec<(Option<usize>, bool)>,
}

/// `block` and the groups it is in, inside out.
fn chain(blocks: &[Block], block: usize) -> Vec<usize> {
    let mut out = vec![block];
    while let Some(p) = out.last().and_then(|b| blocks.get(*b)).and_then(|b| b.parent) {
        if out.contains(&p) {
            break;
        }
        out.push(p);
    }
    out
}

/// Whether one of a link's ends is a group the other is in: it can't be drawn.
pub(super) fn nested(blocks: &[Block], a: usize, b: usize) -> bool {
    a != b && (chain(blocks, a).contains(&b) || chain(blocks, b).contains(&a))
}

impl Graph<'_> {
    /// The block right inside `group` that holds `block`.
    fn child(&self, group: Option<usize>, block: usize) -> Option<usize> {
        chain(self.blocks, block).into_iter().find(|b| self.blocks[*b].parent == group)
    }

    /// The innermost group both ends of `l` are in.
    fn meet(&self, l: &Link) -> Option<usize> {
        let b = chain(self.blocks, l.to);
        chain(self.blocks, l.from).into_iter().skip(1).find(|g| b.iter().skip(1).any(|x| x == g))
    }

    /// Finds the links that run against the flow, so that without them nothing goes round in a circle.
    fn orient(&mut self) {
        self.meets = self.links.iter().map(|l| (self.meet(l), false)).collect();
        let groups = std::iter::once(None).chain((0..self.blocks.len()).filter(|b| self.blocks[*b].group).map(Some));
        for g in groups {
            let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.blocks.len()];
            let mut entered = vec![false; self.blocks.len()];
            for (i, l) in self.links.iter().enumerate().filter(|(i, _)| self.meets[*i].0 == g) {
                if let (Some(a), Some(b)) = (self.child(g, l.from), self.child(g, l.to))
                    && a != b
                {
                    out[a].push((b, i));
                    entered[b] = true;
                }
            }
            // From where nothing leads to first, then in the order written.
            let mine: Vec<usize> = (0..self.blocks.len()).filter(|b| self.blocks[*b].parent == g).collect();
            let starts = mine.iter().filter(|b| !entered[**b]).chain(mine.iter()).copied().collect::<Vec<_>>();
            let mut state = vec![0_u8; self.blocks.len()];
            for s in starts {
                if state[s] != 0 {
                    continue;
                }
                state[s] = 1;
                let mut stack = vec![(s, 0)];
                while let Some((b, next)) = stack.last_mut() {
                    let Some((to, link)) = out[*b].get(*next).copied() else {
                        state[*b] = 2;
                        stack.pop();
                        continue;
                    };
                    *next += 1;
                    match state[to] {
                        0 => {
                            state[to] = 1;
                            stack.push((to, 0));
                        }
                        1 => self.meets[link].1 = true,
                        _ => {}
                    }
                }
            }
        }
    }

    /// `(across, along)` of a size in x and y, and back.
    fn turn(&self, (a, b): Pair) -> Pair {
        if self.flow.upright() { (a, b) } else { (b, a) }
    }

    /// Lays out what is in `group`, the groups in it first. `done` gets every group's own layout.
    fn level(&self, group: Option<usize>, done: &mut Vec<Option<Level>>) -> Level {
        let mine: Vec<usize> = (0..self.blocks.len()).filter(|b| self.blocks[*b].parent == group).collect();
        let mut cells = Vec::with_capacity(mine.len());
        for b in &mine {
            let block = &self.blocks[*b];
            let size = if block.group {
                let inner = self.level(Some(*b), done);
                let size = inner.size;
                done[*b] = Some(inner);
                size
            } else {
                let loops = self.links.iter().filter(|l| l.from == *b && l.to == *b);
                let beside = loops.map(|l| LOOP + l.label.map_or(0.0, |s| s.0)).fold(0.0, f64::max);
                self.turn((block.size.0 + 2.0 * beside, block.size.1))
            };
            cells.push(Cell { what: What::Block(*b), rank: 0, size, x: 0.0, y: 0.0 });
        }
        let at = |b: usize| mine.iter().position(|m| *m == b);
        let mut ends: Vec<(usize, usize, usize)> = Vec::new();
        for (i, l) in self.links.iter().enumerate() {
            let (meet, back) = self.meets[i];
            if l.from == l.to {
                continue;
            }
            if meet == group {
                let (a, b) = (self.child(group, l.from).and_then(at), self.child(group, l.to).and_then(at));
                if let (Some(a), Some(b)) = (a, b)
                    && a != b
                {
                    ends.push(if back { (i, b, a) } else { (i, a, b) });
                }
                continue;
            }
            let Some(g) = group else { continue };
            // One end is in here and the other outside: through the border on the side it goes.
            for (end, leaves) in [(l.from, !back), (l.to, back)] {
                if end != g
                    && chain(self.blocks, end).contains(&g)
                    && let Some(c) = self.child(group, end).and_then(at)
                {
                    cells.push(Cell { what: What::Port(i), rank: if leaves { i32::MAX } else { -1 }, size: (0.0, 0.0), x: 0.0, y: 0.0 });
                    let port = cells.len() - 1;
                    ends.push(if leaves { (i, c, port) } else { (i, port, c) });
                }
            }
        }
        rank(&mut cells, &ends);
        let pieces = self.pieces(&mut cells, &ends);
        let offset = |c: usize, link: usize| match cells[c].what {
            What::Block(b) => done[b].as_ref().and_then(|l| l.ports.iter().find(|p| p.0 == link)).map_or(0.0, |p| p.1),
            _ => 0.0,
        };
        let joints: Vec<Joint> = pieces
            .iter()
            .flat_map(|p| p.cells.windows(2).map(|w| Joint { a: w[0], b: w[1], from: offset(w[0], p.link), to: offset(w[1], p.link) }))
            .collect();
        let ranks = order(&cells, &joints);
        across(&mut cells, &ranks, &joints);
        self.finish(group, cells, &ranks, (&pieces, &joints), done)
    }

    /// Every link as the cells it passes, one in each rank on its way.
    fn pieces(&self, cells: &mut Vec<Cell>, ends: &[(usize, usize, usize)]) -> Vec<Piece> {
        let mut out = Vec::with_capacity(ends.len());
        for (link, a, b) in ends.iter().copied() {
            let (from, to) = (cells[a].rank, cells[b].rank);
            let whole = !matches!(cells[a].what, What::Port(_)) && !matches!(cells[b].what, What::Port(_));
            let label = self.links[link].label.filter(|_| whole).map(|s| ((from + to) / 2, self.turn(s)));
            let mut through = vec![a];
            for rank in from + 1..to {
                let label = label.filter(|l| l.0 == rank);
                let (what, size) = label.map_or((What::Pass, (0.0, 0.0)), |l| (What::Label, l.1));
                cells.push(Cell { what, rank, size, x: 0.0, y: 0.0 });
                through.push(cells.len() - 1);
            }
            through.push(b);
            out.push(Piece { link, cells: through });
        }
        out
    }

    /// Where along the flow the ranks go, and with that everything in the group.
    fn finish(
        &self,
        group: Option<usize>,
        mut cells: Vec<Cell>,
        ranks: &[Vec<usize>],
        (pieces, joints): (&[Piece], &[Joint]),
        done: &[Option<Level>],
    ) -> Level {
        // What a group keeps free inside its border: before and after, across and along.
        let head = group.map_or(0.0, |g| self.blocks[g].head);
        let pad = if group.is_some() { INSIDE } else { 0.0 };
        let (mut left, mut before, mut after) = (pad, pad, pad);
        match self.flow {
            Flow::Down => before += head,
            Flow::Up => after += head,
            Flow::Right | Flow::Left => left += head,
        }
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for c in &cells {
            (lo, hi) = (lo.min(c.x - c.size.0 / 2.0), hi.max(c.x + c.size.0 / 2.0));
        }
        if lo > hi {
            (lo, hi) = (0.0, 0.0);
        }
        let least = group.map_or((0.0, 0.0), |g| self.turn(self.blocks[g].size));
        let spare = ((least.0 - (hi - lo) - left - pad) / 2.0).max(0.0);
        for c in &mut cells {
            c.x += left + spare - lo;
        }
        // Lines that go far across get more room to do it in.
        let mut y = before;
        let mut spans = Vec::with_capacity(ranks.len());
        for (i, r) in ranks.iter().enumerate() {
            let tall = r.iter().map(|c| cells[*c].size.1).fold(0.0, f64::max);
            for c in r {
                cells[*c].y = y + (tall - cells[*c].size.1) / 2.0;
            }
            spans.push((y, y + tall));
            y += tall;
            if i + 1 < ranks.len() {
                let shift =
                    joints.iter().filter(|j| r.contains(&j.a)).map(|j| (cells[j.a].x + j.from - cells[j.b].x - j.to).abs()).fold(0.0, f64::max);
                y += (RANK_GAP + shift * 0.08).min(RANK_GAP * 2.2);
            }
        }
        let size = ((hi - lo + left + pad + 2.0 * spare).max(least.0), (y + after).max(least.1));
        let first = cells.iter().map(|c| c.rank).min().unwrap_or(0);
        let span = |c: usize| spans.get((cells[c].rank - first) as usize).copied().unwrap_or_default();
        let sides = self.sides(&cells, pieces, done);
        let mut level = Level { size, ..Level::default() };
        for (p, (from, to)) in pieces.iter().zip(sides) {
            let mut run = Vec::with_capacity(p.cells.len() * 2);
            let mut label = None;
            for (i, c) in p.cells.iter().copied().enumerate() {
                let (cell, (top, bottom)) = (&cells[c], span(c));
                match cell.what {
                    What::Port(link) => {
                        let border = if i == 0 { 0.0 } else { size.1 };
                        run.push((cell.x, border));
                        level.ports.push((link, cell.x - size.0 / 2.0));
                    }
                    What::Block(b) => {
                        let by = if i == 0 { from } else { to };
                        let x = cell.x + by;
                        let short = self.dent(b, by, cell.size);
                        let (end, edge) = if i == 0 { (cell.y + cell.size.1 - short, bottom) } else { (cell.y + short, top) };
                        run.extend(if i == 0 { [(x, end), (x, edge)] } else { [(x, edge), (x, end)] });
                    }
                    What::Pass | What::Label => {
                        run.extend([(cell.x, top), (cell.x, bottom)]);
                        if cell.what == What::Label {
                            label = Some((cell.x, cell.y + cell.size.1 / 2.0));
                        }
                    }
                }
            }
            level.runs.push((p.link, run, label));
        }
        for c in &cells {
            if let What::Block(b) = c.what {
                level.starts.push((b, (c.x - c.size.0 / 2.0, c.y)));
            }
        }
        level
    }

    /// How far in from the ends of box `b`, `by` across from its middle, its border is.
    fn dent(&self, b: usize, by: f64, cell: Pair) -> f64 {
        if self.blocks[b].group {
            return 0.0;
        }
        let (w, h) = self.turn(self.blocks[b].size);
        // Room for a line to itself is part of the cell, not of the box.
        let beside = (cell.1 - h) / 2.0;
        let part = (by.abs() / (w / 2.0).max(1.0)).min(1.0);
        beside
            + match self.blocks[b].edge {
                Edge::Flat => 0.0,
                Edge::Pointed => part * h / 2.0,
                Edge::Round => (1.0 - (1.0 - part * part).sqrt()) * h / 2.0,
            }
    }

    /// Where across from its boxes' middles each piece starts and ends: a box's lines side by side
    /// in the order of where they go, a group's at its ports.
    fn sides(&self, cells: &[Cell], pieces: &[Piece], done: &[Option<Level>]) -> Vec<Pair> {
        let mut out = vec![(0.0, 0.0); pieces.len()];
        for (c, cell) in cells.iter().enumerate() {
            let What::Block(b) = cell.what else { continue };
            for start in [true, false] {
                let end = |p: &Piece| if start { p.cells.first().copied() } else { p.cells.last().copied() };
                let next =
                    |p: &Piece| if start { p.cells.get(1).copied() } else { p.cells.len().checked_sub(2).and_then(|i| p.cells.get(i)).copied() };
                let mut here: Vec<(usize, f64)> =
                    pieces.iter().enumerate().filter(|(_, p)| end(p) == Some(c)).map(|(i, p)| (i, next(p).map_or(0.0, |n| cells[n].x))).collect();
                here.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                let wide = self.turn(self.blocks[b].size).0;
                let step = (wide * 0.6 / here.len().max(1) as f64).min(26.0);
                let n = here.len() as f64;
                for (k, (piece, _)) in here.into_iter().enumerate() {
                    let port = done[b].as_ref().and_then(|l| l.ports.iter().find(|p| p.0 == pieces[piece].link)).map(|p| p.1);
                    let by = port.unwrap_or((k as f64 - (n - 1.0) / 2.0) * step);
                    if start { out[piece].0 = by } else { out[piece].1 = by }
                }
            }
        }
        out
    }
}

/// Two neighbouring cells of a link, and where across from their middles it meets them.
#[derive(Clone, Copy, Debug)]
struct Joint {
    a: usize,
    b: usize,
    from: f64,
    to: f64,
}

/// Gives every cell its rank: two after what leads to it, so a label fits between.
fn rank(cells: &mut [Cell], ends: &[(usize, usize, usize)]) {
    let port = |c: &Cell| matches!(c.what, What::Port(_));
    let inner: Vec<(usize, usize)> = ends.iter().filter(|(_, a, b)| !port(&cells[*a]) && !port(&cells[*b])).map(|(_, a, b)| (*a, *b)).collect();
    let mut into = vec![0_usize; cells.len()];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); cells.len()];
    for (a, b) in &inner {
        into[*b] += 1;
        out[*a].push(*b);
    }
    let fed = into.clone();
    let mut ready: Vec<usize> = (0..cells.len()).filter(|c| into[*c] == 0).collect();
    while let Some(c) = ready.pop() {
        for b in &out[c] {
            cells[*b].rank = cells[*b].rank.max(cells[c].rank.saturating_add(2));
            into[*b] -= 1;
            if into[*b] == 0 {
                ready.push(*b);
            }
        }
    }
    // What nothing leads to stands right before what it leads to.
    for c in 0..cells.len() {
        if fed[c] == 0
            && !port(&cells[c])
            && let Some(first) = out[c].iter().map(|b| cells[*b].rank).min()
        {
            cells[c].rank = first - 2;
        }
    }
    let last = cells.iter().filter(|c| !port(c)).map(|c| c.rank).max().unwrap_or(0);
    for c in cells.iter_mut().filter(|c| c.rank == i32::MAX) {
        c.rank = last + 1;
    }
}

/// How many joints between two neighbouring ranks cross.
fn crossings(place: &[usize], cells: &[Cell], joints: &[Joint]) -> usize {
    let mut by: Vec<(i32, usize, usize)> = joints.iter().map(|j| (cells[j.a].rank, place[j.a], place[j.b])).collect();
    by.sort_unstable();
    let mut n = 0;
    for (i, a) in by.iter().enumerate() {
        n += by[i + 1..].iter().take_while(|b| b.0 == a.0).filter(|b| b.1 > a.1 && b.2 < a.2).count();
    }
    n
}

/// The cells of each rank in the order that crosses fewest lines.
fn order(cells: &[Cell], joints: &[Joint]) -> Vec<Vec<usize>> {
    let (Some(first), Some(last)) = (cells.iter().map(|c| c.rank).min(), cells.iter().map(|c| c.rank).max()) else { return Vec::new() };
    let mut ranks: Vec<Vec<usize>> = vec![Vec::new(); (last - first + 1) as usize];
    for (i, c) in cells.iter().enumerate() {
        ranks[(c.rank - first) as usize].push(i);
    }
    let mut place = vec![0_usize; cells.len()];
    let number = |ranks: &[Vec<usize>], place: &mut Vec<usize>| {
        for r in ranks {
            for (i, c) in r.iter().enumerate() {
                place[*c] = i;
            }
        }
    };
    number(&ranks, &mut place);
    let mut best = (crossings(&place, cells, joints), ranks.clone());
    for round in 0..12 {
        let down = round % 2 == 0;
        let n = ranks.len();
        for i in 0..n {
            let r = if down { i } else { n - 1 - i };
            let mut keyed: Vec<(f64, usize)> = ranks[r]
                .iter()
                .map(|c| {
                    let next = joints.iter().filter_map(|j| match (down, j.a == *c, j.b == *c) {
                        (true, _, true) => Some(place[j.a] as f64 + j.from * 0.001),
                        (false, true, _) => Some(place[j.b] as f64 + j.to * 0.001),
                        _ => None,
                    });
                    let (sum, n) = next.fold((0.0, 0), |(s, n), p| (s + p, n + 1));
                    (if n > 0 { sum / f64::from(n) } else { place[*c] as f64 }, *c)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            ranks[r] = keyed.into_iter().map(|k| k.1).collect();
            for (i, c) in ranks[r].iter().enumerate() {
                place[*c] = i;
            }
        }
        let now = crossings(&place, cells, joints);
        if now < best.0 {
            best = (now, ranks.clone());
        }
        if best.0 == 0 {
            break;
        }
    }
    best.1
}

/// Puts cells side by side so lines run as straight as the space between them allows.
fn across(cells: &mut [Cell], ranks: &[Vec<usize>], joints: &[Joint]) {
    let thin = |c: &Cell| !matches!(c.what, What::Block(_));
    let gap = |a: &Cell, b: &Cell| (a.size.0 + b.size.0) / 2.0 + if thin(a) || thin(b) { LINE_GAP } else { GAP };
    for r in ranks {
        let mut x = 0.0;
        for (i, c) in r.iter().enumerate() {
            if i > 0 {
                x += gap(&cells[r[i - 1]], &cells[*c]);
            }
            cells[*c].x = x;
        }
        for c in r {
            cells[*c].x -= x / 2.0;
        }
    }
    let mut near: Vec<Vec<(usize, f64, f64, bool)>> = vec![Vec::new(); cells.len()];
    for j in joints {
        let weight = match (thin(&cells[j.a]), thin(&cells[j.b])) {
            (true, true) => 8.0,
            (false, false) => 1.0,
            _ => 2.0,
        };
        near[j.a].push((j.b, j.to - j.from, weight, false));
        near[j.b].push((j.a, j.from - j.to, weight, true));
    }
    for round in 0..40 {
        // Down, up, then both ways at once.
        let way = if round >= 28 { None } else { Some(round % 2 == 0) };
        let n = ranks.len();
        for i in 0..n {
            let r = &ranks[if way == Some(false) { n - 1 - i } else { i }];
            let mut wants = Vec::with_capacity(r.len());
            let mut shift = 0.0;
            for (k, c) in r.iter().enumerate() {
                if k > 0 {
                    shift += gap(&cells[r[k - 1]], &cells[*c]);
                }
                let seen = near[*c].iter().filter(|e| way.is_none_or(|w| w == e.3));
                let (sum, weight) = seen.fold((0.0, 0.0), |(s, w), e| (s + (cells[e.0].x + e.1) * e.2, w + e.2));
                let (want, weight) = if weight > 0.0 { (sum / weight, weight) } else { (cells[*c].x, 0.05) };
                wants.push((want - shift, weight, shift));
            }
            for (c, x) in r.iter().zip(apart(&wants)) {
                cells[*c].x = x;
            }
        }
    }
}

/// The places nearest to those wanted, each `(place, weight, shift)`, that stay in order.
fn apart(wants: &[(f64, f64, f64)]) -> Vec<f64> {
    let mut pools: Vec<(f64, f64, usize)> = Vec::new();
    for (want, weight, _) in wants {
        pools.push((*want, *weight, 1));
        while let [.., a, b] = pools.as_slice()
            && a.0 > b.0
        {
            let both = ((a.0 * a.1 + b.0 * b.1) / (a.1 + b.1), a.1 + b.1, a.2 + b.2);
            pools.truncate(pools.len() - 2);
            pools.push(both);
        }
    }
    let flat = pools.into_iter().flat_map(|p| std::iter::repeat_n(p.0, p.2));
    flat.zip(wants).map(|(x, w)| x + w.2).collect()
}

/// Lays the graph out.
pub(super) fn place(blocks: &[Block], links: &[Link], flow: Flow) -> Placed {
    let mut g = Graph { blocks, links, flow, meets: Vec::new() };
    g.orient();
    let mut done: Vec<Option<Level>> = vec![None; blocks.len()];
    let whole = g.level(None, &mut done);
    // Each group's start, from the outside in.
    let mut starts = vec![(0.0, 0.0); blocks.len()];
    let mut open: Vec<(Option<usize>, Pair)> = vec![(None, (0.0, 0.0))];
    while let Some((group, at)) = open.pop() {
        let level = group.map_or(Some(&whole), |b| done[b].as_ref());
        for (b, s) in level.map(|l| l.starts.as_slice()).unwrap_or_default() {
            starts[*b] = (at.0 + s.0, at.1 + s.1);
            if blocks[*b].group {
                open.push((Some(*b), starts[*b]));
            }
        }
    }
    let total = whole.size;
    // From flow space to x and y.
    let point = |(x, y): Pair| match flow {
        Flow::Down => Point::new(x, y),
        Flow::Up => Point::new(x, total.1 - y),
        Flow::Right => Point::new(y, x),
        Flow::Left => Point::new(total.1 - y, x),
    };
    let rects = (0..blocks.len())
        .map(|b| {
            let size = done[b].as_ref().map_or_else(|| g.turn(blocks[b].size), |l| l.size);
            let loops = links.iter().filter(|l| l.from == b && l.to == b).map(|l| LOOP + l.label.map_or(0.0, |s| s.0)).fold(0.0, f64::max);
            let beside = if blocks[b].group { (0.0, 0.0) } else { g.turn((loops, 0.0)) };
            let s = (starts[b].0 + beside.0, starts[b].1 + beside.1);
            Rect::from_points(point(s), point((s.0 + size.0, s.1 + size.1)))
        })
        .collect();
    let routes = (0..links.len()).map(|i| g.route(i, &whole, &done, &starts, &point)).collect();
    Placed { blocks: rects, routes, size: g.turn(total) }
}

impl Graph<'_> {
    /// Link `i` from start to end, put together from its runs through the groups on its way.
    fn route(&self, i: usize, whole: &Level, done: &[Option<Level>], starts: &[Pair], point: &dyn Fn(Pair) -> Point) -> Route {
        let l = &self.links[i];
        let (meet, back) = self.meets[i];
        let inside = |end: usize| chain(self.blocks, end).into_iter().skip(1).take_while(|g| Some(*g) != meet).collect::<Vec<_>>();
        let (first, last) = if back { (l.to, l.from) } else { (l.from, l.to) };
        let way = inside(first).into_iter().map(Some).chain([meet]).chain(inside(last).into_iter().rev().map(Some));
        let mut route = Route::default();
        for g in way {
            let (level, at) = g.map_or((Some(whole), (0.0, 0.0)), |b| (done[b].as_ref(), starts[b]));
            let Some((_, run, label)) = level.and_then(|l| l.runs.iter().find(|r| r.0 == i)) else { continue };
            route.points.extend(run.iter().map(|p| point((p.0 + at.0, p.1 + at.1))));
            route.label = route.label.or(label.map(|p| point((p.0 + at.0, p.1 + at.1))));
        }
        if back {
            route.points.reverse();
        }
        route
    }
}
