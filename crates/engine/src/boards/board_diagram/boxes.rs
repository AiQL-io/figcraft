//! Boxes and the lines between them, drawn: what [`super::read`] read, laid out by [`super::graph`].

use figcraft_geom::kurbo::Shape as _;
use figcraft_geom::{BezPath, Point, Rect, Vec2};

use super::curve::smooth;
use super::graph::{self, Block, Edge, Flow, Link, Placed, Route};
use crate::board_chart::draw::{COLORS, Draw, Ink, Pen, Type, circle};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Shape {
    #[default]
    Rect,
    Round,
    Stadium,
    Circle,
    Ring,
    Diamond,
    Hexagon,
    Cylinder,
    Subroutine,
    LeanRight,
    LeanLeft,
    Trapezoid,
    Funnel,
    Flag,
    Note,
    /// Where states start and end, choose, and part or meet.
    Start,
    End,
    Choice,
    Bar,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Node {
    pub title: String,
    pub shape: Shape,
    /// What kind of class it is, over its name.
    pub kind: String,
    /// Compartments under the title, each a list of rows of cells.
    pub parts: Vec<Vec<Vec<String>>>,
    /// Its colour among the diagram's.
    pub color: Option<usize>,
    pub group: bool,
    pub parent: Option<usize>,
}

/// What a line ends in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tip {
    #[default]
    None,
    Arrow,
    Circle,
    Cross,
    Triangle,
    Diamond,
    Hollow,
    One,
    ZeroOrOne,
    Many,
    ZeroOrMany,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Join {
    #[default]
    Solid,
    Dashed,
    Thick,
    Hidden,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Line {
    pub from: usize,
    pub to: usize,
    pub label: String,
    /// Texts beside its ends ("1", "0..*").
    pub start_note: String,
    pub end_note: String,
    pub start: Tip,
    pub end: Tip,
    pub join: Join,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Boxes {
    pub flow: Flow,
    pub nodes: Vec<Node>,
    pub lines: Vec<Line>,
}

pub(super) const TEXT: Type = Type { size: 14.0, bold: false, heading: false };
pub(super) const BOLD: Type = Type { bold: true, ..TEXT };
pub(super) const SMALL: Type = Type { size: 12.0, ..TEXT };
/// How wide a box's text gets before it wraps.
const WRAP: f64 = 210.0;
const ROW: f64 = 22.0;
/// How far a line's end stands off for its tip.
const TIP: f64 = 11.0;

/// `text` in lines of at most `room`.
pub(super) fn lines(d: &Draw, text: &str, set: Type, room: f64) -> Vec<String> {
    text.split('\n').flat_map(|l| d.wrap(l, set, room, 12)).filter(|l| !l.is_empty()).collect()
}

/// How large lines of text are.
pub(super) fn extent(d: &Draw, lines: &[String], set: Type) -> (f64, f64) {
    (lines.iter().map(|l| d.width(l, set)).fold(0.0, f64::max), lines.len() as f64 * set.size * 1.3)
}

impl Node {
    /// Its title set in bold: a class or entity, which has rows under it.
    fn listed(&self) -> bool {
        !self.parts.is_empty()
    }

    fn columns(&self, d: &Draw) -> Vec<f64> {
        let n = self.parts.iter().flatten().map(Vec::len).max().unwrap_or(0);
        let wide = |i: usize| self.parts.iter().flatten().filter_map(|r| r.get(i)).map(|t| d.width(&cell(d, t), SMALL)).fold(0.0, f64::max);
        (0..n).map(wide).collect()
    }

    fn size(&self, d: &Draw, upright: bool) -> (f64, f64) {
        if self.listed() {
            let title = extent(d, &lines(d, &self.title, BOLD, WRAP * 1.4), BOLD);
            let kind = if self.kind.is_empty() { (0.0, 0.0) } else { (d.width(&self.said_kind(), SMALL), 16.0) };
            let columns = self.columns(d);
            let used = columns.iter().filter(|w| **w > 0.0).count().saturating_sub(1) as f64;
            let wide = columns.iter().sum::<f64>() + used * 18.0;
            let rows: f64 = self.parts.iter().filter(|p| !p.is_empty()).map(|p| p.len() as f64 * ROW + 12.0).sum();
            return ((title.0.max(kind.0).max(wide) + 32.0).max(120.0), title.1 + kind.1 + 20.0 + rows);
        }
        let (w, h) = extent(d, &lines(d, &self.title, TEXT, WRAP), TEXT);
        match self.shape {
            Shape::Start => (20.0, 20.0),
            Shape::End => (24.0, 24.0),
            Shape::Choice => (36.0, 36.0),
            Shape::Bar if upright => (90.0, 7.0),
            Shape::Bar => (7.0, 90.0),
            Shape::Circle | Shape::Ring => {
                let side = (w.hypot(h) + 22.0).max(56.0);
                (side, side)
            }
            // The text's box touches the sides where width and height shares add up to one.
            Shape::Diamond => ((w * 1.35 + 44.0).max(104.0), (h * 1.9 + 34.0).max(72.0)),
            Shape::Hexagon | Shape::LeanLeft | Shape::LeanRight | Shape::Trapezoid | Shape::Funnel | Shape::Flag => ((w + 64.0).max(110.0), h + 28.0),
            Shape::Cylinder => ((w + 36.0).max(96.0), h + 44.0),
            Shape::Stadium => ((w + 48.0).max(96.0), h + 26.0),
            Shape::Subroutine => ((w + 52.0).max(110.0), h + 28.0),
            _ => ((w + 36.0).max(96.0), h + 28.0),
        }
    }

    fn said_kind(&self) -> String {
        format!("«{}»", self.kind)
    }
}

fn cell(d: &Draw, text: &str) -> String {
    d.fit(text, SMALL, WRAP * 1.4)
}

fn poly(points: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, at) in points.iter().enumerate() {
        if i == 0 { p.move_to(*at) } else { p.line_to(*at) }
    }
    p.close_path();
    p
}

pub(super) fn rounded(r: Rect, radius: f64) -> BezPath {
    r.to_rounded_rect(radius.min(r.width() / 2.0).min(r.height() / 2.0)).to_path(0.01)
}

fn outline(shape: Shape, r: Rect) -> BezPath {
    let (x0, y0, x1, y1, c) = (r.x0, r.y0, r.x1, r.y1, r.center());
    let slant = (r.height() * 0.4).min(22.0);
    match shape {
        Shape::Round => rounded(r, 12.0),
        Shape::Stadium => rounded(r, r.height() / 2.0),
        Shape::Circle | Shape::Ring | Shape::Start | Shape::End => {
            let mut p = BezPath::new();
            circle(&mut p, c, r.width().min(r.height()) / 2.0);
            p
        }
        Shape::Diamond | Shape::Choice => poly(&[(c.x, y0), (x1, c.y), (c.x, y1), (x0, c.y)]),
        Shape::Hexagon => poly(&[(x0 + slant, y0), (x1 - slant, y0), (x1, c.y), (x1 - slant, y1), (x0 + slant, y1), (x0, c.y)]),
        Shape::LeanRight => poly(&[(x0 + slant, y0), (x1, y0), (x1 - slant, y1), (x0, y1)]),
        Shape::LeanLeft => poly(&[(x0, y0), (x1 - slant, y0), (x1, y1), (x0 + slant, y1)]),
        Shape::Trapezoid => poly(&[(x0 + slant, y0), (x1 - slant, y0), (x1, y1), (x0, y1)]),
        Shape::Funnel => poly(&[(x0, y0), (x1, y0), (x1 - slant, y1), (x0 + slant, y1)]),
        Shape::Flag => poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0 + slant, c.y)]),
        Shape::Cylinder => {
            let e = 9.0;
            let mut p = BezPath::new();
            p.move_to((x0, y0 + e));
            p.curve_to((x0, y0 - e * 0.33), (x1, y0 - e * 0.33), (x1, y0 + e));
            p.line_to((x1, y1 - e));
            p.curve_to((x1, y1 + e * 0.33), (x0, y1 + e * 0.33), (x0, y1 - e));
            p.close_path();
            p
        }
        Shape::Note => poly(&[(x0, y0), (x1 - 12.0, y0), (x1, y0 + 12.0), (x1, y1), (x0, y1)]),
        Shape::Bar => rounded(r, 3.5),
        Shape::Rect | Shape::Subroutine => rounded(r, 6.0),
    }
}

impl Boxes {
    /// The boxes without their sizes: who holds whom.
    pub fn blocks_only(&self) -> Vec<Block> {
        self.nodes.iter().map(|n| Block { group: n.group, parent: n.parent, ..Block::default() }).collect()
    }

    fn color(&self, d: &Draw, i: usize) -> usize {
        d.color(self.nodes[i].color.unwrap_or(0)) % COLORS
    }

    /// Draws everything; how large it is.
    pub fn draw(&self, d: &mut Draw) -> (f64, f64) {
        let upright = matches!(self.flow, Flow::Down | Flow::Up);
        let blocks: Vec<Block> = self
            .nodes
            .iter()
            .zip(self.blocks_only())
            .map(|(n, b)| {
                if n.group {
                    let title = lines(d, &n.title, BOLD, WRAP * 1.6);
                    let (w, h) = extent(d, &title, BOLD);
                    return Block { size: (w + 40.0, 60.0), head: if title.is_empty() { 0.0 } else { h + 6.0 }, ..b };
                }
                let edge = match n.shape {
                    Shape::Diamond | Shape::Choice => Edge::Pointed,
                    Shape::Circle | Shape::Ring | Shape::Start | Shape::End => Edge::Round,
                    _ => Edge::Flat,
                };
                Block { size: n.size(d, upright), edge, ..b }
            })
            .collect();
        let links: Vec<Link> = self
            .lines
            .iter()
            .map(|l| {
                let said = lines(d, &l.label, SMALL, WRAP * 0.9);
                let (w, h) = extent(d, &said, SMALL);
                Link { from: l.from, to: l.to, label: (!said.is_empty()).then_some((w + 14.0, h + 8.0)) }
            })
            .collect();
        let placed = graph::place(&blocks, &links, self.flow);
        // Groups first, the ones inside others over them; then the lines, the boxes, and the labels.
        let mut groups: Vec<(usize, usize)> = (0..self.nodes.len()).filter(|i| self.nodes[*i].group).map(|i| (self.depth(i), i)).collect();
        groups.sort_unstable();
        for (depth, i) in groups {
            self.group(d, i, depth, placed.blocks[i]);
        }
        let said_at: Vec<(usize, Rect)> =
            links.iter().zip(&placed.routes).enumerate().filter_map(|(i, (l, r))| Some((i, Rect::from_center_size(r.label?, l.label?)))).collect();
        for i in 0..self.lines.len() {
            self.line(d, i, &placed, &said_at);
        }
        for (i, n) in self.nodes.iter().enumerate().filter(|(_, n)| !n.group) {
            self.node(d, n, self.color(d, i), placed.blocks[i]);
        }
        placed.size
    }

    /// Whether box `i` is `group` or in it.
    fn within(&self, i: usize, group: usize) -> bool {
        std::iter::successors(Some(i), |p| self.nodes[*p].parent).take(self.nodes.len()).any(|p| p == group)
    }

    fn depth(&self, i: usize) -> usize {
        std::iter::successors(self.nodes[i].parent, |p| self.nodes[*p].parent).take(self.nodes.len()).count()
    }

    fn group(&self, d: &mut Draw, i: usize, depth: usize, r: Rect) {
        let shape = rounded(r, 10.0);
        let color = d.color(4 + depth) % COLORS;
        d.fill(shape.clone(), Ink::Card, 1.0);
        d.fill(shape.clone(), Ink::Series(color), 0.08);
        d.pen(shape, Pen { ink: Ink::Edge, width: 1.0, dash: false });
        let title = lines(d, &self.nodes[i].title, BOLD, WRAP * 1.6);
        d.lines(title, BOLD, Ink::Text, Point::new(r.x0 + 14.0, r.y0 + 10.0), 0.0);
    }

    fn node(&self, d: &mut Draw, n: &Node, color: usize, r: Rect) {
        let shape = outline(n.shape, r);
        match n.shape {
            Shape::Start | Shape::Bar => return d.fill(shape, Ink::Text, 1.0),
            Shape::End => {
                d.pen(outline(n.shape, r.inset(-1.0)), Pen { ink: Ink::Text, width: 1.5, dash: false });
                return d.fill(outline(n.shape, r.inset(-6.0)), Ink::Text, 1.0);
            }
            _ => {}
        }
        // The card's colour under the tint, so lines and groups don't shine through.
        d.fill(shape.clone(), Ink::Card, 1.0);
        let note = n.shape == Shape::Note;
        let ink = if note { Ink::Weak } else { Ink::Series(color) };
        d.fill(shape.clone(), ink, if note { 0.12 } else { 0.16 });
        if n.listed() {
            return self.listed(d, n, color, r);
        }
        d.pen(shape, Pen { ink, width: if note { 1.0 } else { 1.5 }, dash: false });
        let mut more = BezPath::new();
        let mut middle = r.center();
        match n.shape {
            Shape::Ring => circle(&mut more, r.center(), r.width() / 2.0 - 5.0),
            Shape::Subroutine => {
                for x in [r.x0 + 9.0, r.x1 - 9.0] {
                    more.move_to((x, r.y0));
                    more.line_to((x, r.y1));
                }
            }
            Shape::Cylinder => {
                more.move_to((r.x0, r.y0 + 9.0));
                more.curve_to((r.x0, r.y0 + 21.0), (r.x1, r.y0 + 21.0), (r.x1, r.y0 + 9.0));
                middle.y += 6.0;
            }
            Shape::Note => {
                more.move_to((r.x1 - 12.0, r.y0));
                more.line_to((r.x1 - 12.0, r.y0 + 12.0));
                more.line_to((r.x1, r.y0 + 12.0));
            }
            Shape::Flag => middle.x += 8.0,
            _ => {}
        }
        d.pen(more, Pen { ink, width: if note { 1.0 } else { 1.5 }, dash: false });
        let said = lines(d, &n.title, TEXT, WRAP);
        let h = extent(d, &said, TEXT).1;
        d.lines(said, TEXT, Ink::Text, Point::new(middle.x, middle.y - h / 2.0), 0.5);
    }

    /// A class or entity: its name in a band of its colour, its rows under it.
    fn listed(&self, d: &mut Draw, n: &Node, color: usize, r: Rect) {
        let title = lines(d, &n.title, BOLD, WRAP * 1.4);
        let kind = if n.kind.is_empty() { 0.0 } else { 16.0 };
        let tall = extent(d, &title, BOLD).1 + kind + 20.0;
        let bare = n.parts.iter().all(Vec::is_empty);
        // Its lower corners are square where rows follow.
        let mut head = rounded(Rect::new(r.x0, r.y0, r.x1, r.y0 + tall), 6.0);
        if !bare {
            head = Rect::new(r.x0, r.y0 + tall / 2.0, r.x1, r.y0 + tall).to_path(0.01);
            d.fill(rounded(Rect::new(r.x0, r.y0, r.x1, r.y0 + tall), 6.0), Ink::Series(color), 1.0);
        }
        d.fill(head, Ink::Series(color), 1.0);
        if !n.kind.is_empty() {
            d.text(n.said_kind(), SMALL, Ink::On(color), Point::new(r.center().x, r.y0 + 17.0), (0.5, 0.5));
        }
        d.lines(title, BOLD, Ink::On(color), Point::new(r.center().x, r.y0 + 10.0 + kind), 0.5);
        d.pen(rounded(r, 6.0), Pen { ink: Ink::Series(color), width: 1.5, dash: false });
        let columns = n.columns(d);
        let mut y = r.y0 + tall;
        for (i, part) in n.parts.iter().filter(|p| !p.is_empty()).enumerate() {
            if i > 0 {
                let mut rule = BezPath::new();
                rule.move_to((r.x0, y));
                rule.line_to((r.x1, y));
                d.pen(rule, Pen { ink: Ink::Series(color), width: 1.0, dash: false });
            }
            y += 6.0;
            for row in part {
                let mut x = r.x0 + 16.0;
                for (k, (text, wide)) in row.iter().zip(&columns).enumerate() {
                    let said = cell(d, text);
                    d.text(said, SMALL, if k == 0 { Ink::Text } else { Ink::Weak }, Point::new(x, y + ROW / 2.0), (0.0, 0.5));
                    x += if *wide > 0.0 { wide + 18.0 } else { 0.0 };
                }
                y += ROW;
            }
            y += 6.0;
        }
    }

    fn line(&self, d: &mut Draw, at: usize, placed: &Placed, said_at: &[(usize, Rect)]) {
        let (l, route) = (&self.lines[at], &placed.routes[at]);
        if l.join == Join::Hidden {
            return;
        }
        let looped;
        let route = if l.from == l.to {
            looped = around(placed.blocks[l.from], extent(d, &lines(d, &l.label, SMALL, WRAP * 0.9), SMALL).0);
            &looped
        } else {
            route
        };
        let upright = l.from != l.to && matches!(self.flow, Flow::Down | Flow::Up);
        let mut points = route.points.clone();
        self.straighten(l, &mut points, upright);
        let (Some(start), Some(end)) = (points.first().copied(), points.last().copied()) else { return };
        // Away from the box at each end, along the flow.
        let away = |at: Point, b: Rect| {
            let c = b.center();
            if upright { Vec2::new(0.0, (at.y - c.y).signum()) } else { Vec2::new((at.x - c.x).signum(), 0.0) }
        };
        let (out, back) = (away(start, placed.blocks[l.from]), away(end, placed.blocks[l.to]));
        if l.start != Tip::None {
            retreat(&mut points, out, false);
        }
        if l.end != Tip::None {
            retreat(&mut points, back, true);
        }
        let width = if l.join == Join::Thick { 3.0 } else { 1.5 };
        let path = if l.from == l.to {
            let mut p = BezPath::new();
            p.move_to(points[0]);
            p.curve_to(points[1], points[2], points[3]);
            p
        } else {
            // Past every other box, and every other line's label.
            let ends = [l.from, l.to];
            let boxes = placed.blocks.iter().enumerate().filter(|(i, _)| !ends.iter().any(|e| self.within(*e, *i))).map(|(_, r)| *r);
            let labels = said_at.iter().filter(|(of, _)| *of != at).map(|(_, r)| *r);
            smooth(&points, route.label, &boxes.chain(labels).collect::<Vec<_>>(), upright)
        };
        d.pen(path, Pen { ink: Ink::Weak, width, dash: l.join == Join::Dashed });
        tip(d, l.start, start, out);
        tip(d, l.end, end, back);
        for (text, at, away, other) in [(&l.start_note, start, out, end), (&l.end_note, end, back, start)] {
            // On the side the line doesn't turn to.
            let (p, anchor) = if upright {
                let side = if other.x > at.x + 1.0 { -1.0 } else { 1.0 };
                (at + away * 22.0 + Vec2::new(side * 9.0, 0.0), ((1.0 - side) / 2.0, 0.5))
            } else {
                let side = if other.y < at.y - 1.0 { 1.0 } else { -1.0 };
                (at + away * (18.0 + d.width(text, SMALL) / 2.0) + Vec2::new(0.0, side * 7.0), (0.5, (1.0 - side) / 2.0))
            };
            d.text(text.clone(), SMALL, Ink::Text, p, anchor);
        }
        let said = lines(d, &l.label, SMALL, WRAP * 0.9);
        if let Some(at) = route.label.filter(|_| !said.is_empty()) {
            let (w, h) = extent(d, &said, SMALL);
            if l.from != l.to {
                d.fill(rounded(Rect::from_center_size(at, (w + 12.0, h + 6.0)), 5.0), Ink::Card, 1.0);
            }
            d.lines(said, SMALL, Ink::Text, Point::new(at.x, at.y - h / 2.0), 0.5);
        }
    }
}

impl Boxes {
    /// A line that is all but straight is made so, where an end's side is flat to move along.
    fn straighten(&self, l: &Line, points: &mut [Point], upright: bool) {
        let (Some(a), Some(b)) = (points.first().copied(), points.last().copied()) else { return };
        let off = if upright { b.x - a.x } else { b.y - a.y };
        if l.from == l.to || off.abs() > 9.0 || off == 0.0 {
            return;
        }
        let flat =
            |i: usize| !matches!(self.nodes[i].shape, Shape::Diamond | Shape::Choice | Shape::Circle | Shape::Ring | Shape::Start | Shape::End);
        let by = if upright { Vec2::new(off, 0.0) } else { Vec2::new(0.0, off) };
        let n = points.len() - 1;
        if flat(l.to) {
            points[n] = b - by;
        } else if flat(l.from) {
            points[0] = a + by;
        }
    }
}

/// A line's end moved off its box by its tip's length, and what lies nearer with it.
fn retreat(points: &mut [Point], away: Vec2, last: bool) {
    let n = points.len();
    let Some(end) = (if last { points.last() } else { points.first() }).copied() else { return };
    let stop = end + away * TIP;
    for k in 0..n {
        let i = if last { n - 1 - k } else { k };
        // How far the point is from the box, along the way out of it.
        if (points[i] - end).dot(away) >= TIP {
            break;
        }
        let p = &mut points[i];
        *p = if away.x == 0.0 { Point::new(p.x, stop.y) } else { Point::new(stop.x, p.y) };
    }
}

/// A line from box `r` to itself, beside it.
fn around(r: Rect, label: f64) -> Route {
    let (y, dy, x) = (r.center().y, (r.height() / 4.0).min(11.0), r.x1 + graph::LOOP * 0.95);
    let points = [(r.x1, y - dy), (x, y - dy * 1.6), (x, y + dy * 1.6), (r.x1, y + dy)].map(Point::from).to_vec();
    Route { points, label: Some(Point::new(x + label / 2.0, y)) }
}

/// What a line ends in at `at`, its box the other way from `away`.
pub(super) fn tip(d: &mut Draw, tip: Tip, at: Point, away: Vec2) {
    let side = Vec2::new(-away.y, away.x);
    let p = |along: f64, by: f64| at + away * along + side * by;
    let shape = |points: &[Point]| poly(&points.iter().map(|q| (q.x, q.y)).collect::<Vec<_>>());
    let pen = Pen { ink: Ink::Weak, width: 1.5, dash: false };
    let mut lines = BezPath::new();
    let mut segment = |a: Point, b: Point| {
        lines.move_to(a);
        lines.line_to(b);
    };
    match tip {
        Tip::None => {}
        Tip::Arrow => d.fill(shape(&[p(1.0, 0.0), p(TIP, 5.0), p(TIP, -5.0)]), Ink::Weak, 1.0),
        Tip::Triangle => {
            let t = shape(&[p(1.0, 0.0), p(TIP, 7.0), p(TIP, -7.0)]);
            d.fill(t.clone(), Ink::Card, 1.0);
            d.pen(t, pen);
        }
        Tip::Diamond | Tip::Hollow => {
            let t = shape(&[p(0.0, 0.0), p(TIP * 0.7, 5.0), p(TIP * 1.4, 0.0), p(TIP * 0.7, -5.0)]);
            d.fill(t.clone(), if tip == Tip::Hollow { Ink::Card } else { Ink::Weak }, 1.0);
            d.pen(t, pen);
        }
        Tip::Circle => {
            let mut c = BezPath::new();
            circle(&mut c, p(TIP / 2.0, 0.0), TIP / 2.0 - 0.75);
            d.fill(c.clone(), Ink::Card, 1.0);
            d.pen(c, pen);
        }
        Tip::Cross => {
            segment(p(1.0, 5.0), p(TIP, -5.0));
            segment(p(1.0, -5.0), p(TIP, 5.0));
        }
        Tip::One | Tip::ZeroOrOne | Tip::Many | Tip::ZeroOrMany => {
            segment(p(0.0, 0.0), p(TIP + 1.0, 0.0));
            if matches!(tip, Tip::Many | Tip::ZeroOrMany) {
                segment(p(TIP, 0.0), p(0.0, 7.0));
                segment(p(TIP, 0.0), p(0.0, -7.0));
            }
            let bar = match tip {
                Tip::One => Some((5.0, 10.0)),
                Tip::Many => Some((TIP + 3.0, TIP + 3.0)),
                Tip::ZeroOrOne => Some((5.0, 5.0)),
                _ => None,
            };
            for at in bar.into_iter().flat_map(|(a, b)| [a, b]) {
                segment(p(at, 6.0), p(at, -6.0));
            }
            if matches!(tip, Tip::ZeroOrOne | Tip::ZeroOrMany) {
                let mut c = BezPath::new();
                circle(&mut c, p(TIP + 4.0, 0.0), 4.0);
                d.fill(c.clone(), Ink::Card, 1.0);
                d.pen(c, pen);
            }
        }
    }
    d.pen(lines, pen);
}
