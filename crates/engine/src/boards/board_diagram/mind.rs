//! Mind maps: a thought in the middle, its branches to both sides, each in a colour of its own.

use figcraft_geom::{BezPath, Point, Rect};

use super::boxes::{BOLD, TEXT, extent, lines, rounded};
use super::read::{Read, Row, clean, wrong};
use crate::board_chart::draw::{COLORS, Draw, Ink, Pen, Type};

#[derive(Clone, Debug, Default)]
struct Thought {
    text: String,
    depth: usize,
    children: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Mind(Vec<Thought>);

/// A thought's text without its id and brackets.
fn said(s: &str) -> String {
    let s = s.trim();
    for (open, close) in [("((", "))"), ("))", "(("), ("{{", "}}"), ("(-", "-)"), ("[", "]"), (")", "("), ("(", ")")] {
        if let Some(inner) = s.strip_suffix(close)
            && let Some(i) = inner.find(open)
            && !inner[..i].contains(char::is_whitespace)
        {
            return clean(&inner[i + open.len()..]);
        }
    }
    clean(s)
}

pub(super) fn read(rows: &[Row]) -> Read<Mind> {
    let mut out: Vec<Thought> = Vec::new();
    // The thoughts a deeper one could belong to, with how far in each is written.
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        let text = row.trim();
        // Icons and classes are Mermaid's own looks.
        if text.is_empty() || text.starts_with("::icon") || text.starts_with(":::") {
            continue;
        }
        let indent = row.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        while open.last().is_some_and(|(i, _)| *i >= indent) {
            open.pop();
        }
        let at = out.len();
        let depth = match open.last() {
            Some((_, parent)) => {
                out[*parent].children.push(at);
                out[*parent].depth + 1
            }
            None if out.is_empty() => 0,
            None => return wrong(*n, "a mind map has one thought in its middle; indent this one under it"),
        };
        out.push(Thought { text: said(text), depth, children: Vec::new() });
        open.push((indent, at));
    }
    if out.is_empty() { wrong(last, "there is nothing in the mind map yet") } else { Ok(Mind(out)) }
}

const GAP: f64 = 14.0;
const STEP: f64 = 46.0;

impl Mind {
    fn set(depth: usize) -> Type {
        match depth {
            0 => Type { size: 18.0, bold: true, heading: true },
            1 => BOLD,
            _ => TEXT,
        }
    }

    fn size(&self, d: &Draw, i: usize) -> (f64, f64) {
        let t = &self.0[i];
        let set = Self::set(t.depth);
        let (w, h) = extent(d, &lines(d, &t.text, set, 190.0), set);
        match t.depth {
            0 => (w + 44.0, h + 30.0),
            1 => (w + 28.0, h + 16.0),
            _ => (w + 12.0, h + 10.0),
        }
    }

    /// How tall `i` is with everything under it.
    fn tall(&self, d: &Draw, i: usize) -> f64 {
        let under = &self.0[i].children;
        let all: f64 = under.iter().map(|c| self.tall(d, *c)).sum::<f64>() + GAP * under.len().saturating_sub(1) as f64;
        all.max(self.size(d, i).1)
    }

    /// Places `i` and what is under it, its middle left at `at`, growing to `way`.
    fn spread(&self, d: &Draw, i: usize, (at, way): (Point, f64), out: &mut Vec<Rect>) {
        let (w, h) = self.size(d, i);
        out[i] = Rect::new(at.x.min(at.x + w * way), at.y - h / 2.0, at.x.max(at.x + w * way), at.y + h / 2.0);
        self.fan(d, &self.0[i].children, (Point::new(at.x + (w + STEP) * way, at.y), way), out);
    }

    fn fan(&self, d: &Draw, of: &[usize], (at, way): (Point, f64), out: &mut Vec<Rect>) {
        let talls: Vec<f64> = of.iter().map(|c| self.tall(d, *c)).collect();
        let mut y = at.y - (talls.iter().sum::<f64>() + GAP * of.len().saturating_sub(1) as f64) / 2.0;
        for (c, tall) in of.iter().zip(talls) {
            self.spread(d, *c, (Point::new(at.x, y + tall / 2.0), way), out);
            y += tall + GAP;
        }
    }

    pub fn draw(&self, d: &mut Draw) -> (f64, f64) {
        let mut at = vec![Rect::ZERO; self.0.len()];
        let (w, h) = self.size(d, 0);
        at[0] = Rect::from_center_size((0.0, 0.0), (w, h));
        // The first branches to the right, the rest to the left, about as tall on either side.
        let branches = &self.0[0].children;
        let talls: Vec<f64> = branches.iter().map(|b| self.tall(d, *b)).collect();
        let all: f64 = talls.iter().sum();
        let mut right = 0;
        let mut sum = 0.0;
        while right < branches.len() && (sum + talls[right] / 2.0 <= all / 2.0 || right == 0) {
            sum += talls[right];
            right += 1;
        }
        self.fan(d, &branches[..right], (Point::new(w / 2.0 + STEP * 1.3, 0.0), 1.0), &mut at);
        self.fan(d, &branches[right..], (Point::new(-w / 2.0 - STEP * 1.3, 0.0), -1.0), &mut at);
        let whole = at.iter().fold(at[0], |a, b| a.union(*b));
        for r in &mut at {
            *r = *r - whole.origin().to_vec2();
        }
        for (k, b) in branches.iter().enumerate() {
            let color = d.color(k) % COLORS;
            self.branch(d, (0, *b), color, &at);
        }
        let color = d.color(branches.len()) % COLORS;
        let root = at[0];
        d.fill(rounded(root, root.height() / 2.0), Ink::Series(color), 1.0);
        self.words(d, 0, Ink::On(color), root);
        (whole.width(), whole.height())
    }

    fn words(&self, d: &mut Draw, i: usize, ink: Ink, r: Rect) {
        let set = Self::set(self.0[i].depth);
        let l = lines(d, &self.0[i].text, set, 190.0);
        let h = extent(d, &l, set).1;
        d.lines(l, set, ink, Point::new(r.center().x, r.center().y - h / 2.0), 0.5);
    }

    fn branch(&self, d: &mut Draw, (from, i): (usize, usize), color: usize, at: &[Rect]) {
        let (a, r) = (at[from], at[i]);
        let right = r.center().x > a.center().x;
        let foot = |i: usize, r: Rect| if self.0[i].depth > 1 { r.y1 } else { r.center().y };
        let start = Point::new(if right { a.x1 } else { a.x0 }, foot(from, a));
        let end = Point::new(if right { r.x0 } else { r.x1 }, foot(i, r));
        let m = (start.x + end.x) / 2.0;
        let mut p = BezPath::new();
        p.move_to(start);
        p.curve_to((m, start.y), (m, end.y), (end.x, end.y));
        if self.0[i].depth > 1 {
            // A smaller thought stands on its line.
            p.line_to((if right { r.x1 } else { r.x0 }, end.y));
        }
        d.pen(p, Pen { ink: Ink::Series(color), width: if self.0[i].depth == 1 { 3.0 } else { 1.5 }, dash: false });
        for c in &self.0[i].children {
            self.branch(d, (i, *c), color, at);
        }
        if self.0[i].depth == 1 {
            d.fill(rounded(r, 8.0), Ink::Series(color), 1.0);
            self.words(d, i, Ink::On(color), r);
        } else {
            self.words(d, i, Ink::Text, r);
        }
    }
}
