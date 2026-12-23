//! What a chart is drawn as: its table laid out as shapes and texts in a box. Colours are named by
//! what they are for ([`Ink`]), so the board's theme gives them; the same table and size always
//! give the same parts. Everything grows with the box.

use std::f64::consts::{PI, TAU};

use figcraft_doc::{Chart, ChartKind, Figure, figure};
use figcraft_geom::kurbo::Shape as _;
use figcraft_geom::{BezPath, Point, Rect};

/// How many colours series and slices have; what comes after the last goes into "Other".
pub(crate) const COLORS: usize = 8;

/// What a colour is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ink {
    Text,
    Weak,
    /// Grid lines.
    Edge,
    /// The card's own colour, between touching marks.
    Card,
    /// Chart colour `i`, and text on it.
    Series(usize),
    On(usize),
}

/// A colour and how much of it shows.
type Tone = (Ink, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pen {
    pub ink: Ink,
    pub width: f64,
    pub dash: bool,
}

/// How a text is set: its size, bold, and in the heading font.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Type {
    pub size: f64,
    pub bold: bool,
    pub heading: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Part {
    /// Shapes painted alike, as one path.
    Shape { path: BezPath, fill: Option<Tone>, stroke: Option<Pen> },
    /// A line of text with the point `anchor` of its box (0 to 1 each way) at `at`.
    Text { text: String, set: Type, ink: Ink, at: Point, anchor: (f64, f64) },
}

/// The width of a text.
pub(crate) type Measure<'a> = &'a dyn Fn(&str, Type) -> f64;

/// The box a kind is designed in, and new ones get.
pub(crate) fn base(kind: ChartKind) -> (f64, f64) {
    match kind {
        ChartKind::Number => (320.0, 200.0),
        ChartKind::Progress => (400.0, 260.0),
        ChartKind::Ring => (480.0, 220.0),
        ChartKind::Timeline | ChartKind::Steps => (720.0, 200.0),
        ChartKind::Compare => (520.0, 300.0),
        _ => (480.0, 320.0),
    }
}

/// Chart `c` drawn in a box `w` × `h`.
pub(crate) fn draw(c: &Chart, w: f64, h: f64, measure: Measure) -> Vec<Part> {
    let fits = |(bw, bh): (f64, f64)| (w / bw).min(h / bh);
    let mut size = fits(base(c.kind));
    let mut turned = false;
    if matches!(c.kind, ChartKind::Timeline | ChartKind::Steps) {
        // As large as its rows allow, lying or standing, whichever is larger.
        let rows = c.rows().clamp(2, 4) as f64;
        let (lying, standing) = (fits((180.0 * rows, 200.0)), fits((320.0, 80.0 + 95.0 * rows)));
        (size, turned) = (lying.max(standing), standing > lying);
    }
    let s = size.clamp(0.2, 20.0);
    let mut d = Draw { parts: Vec::new(), measure, s, first: usize::from(c.color) };
    let pad = 20.0 * s;
    let mut r = Rect::new(pad, pad, (w - pad).max(pad + 1.0), (h - pad).max(pad + 1.0));
    if !c.title.is_empty() {
        let set = Type { size: 20.0 * s, bold: true, heading: true };
        let title = d.fit(&c.title, set, r.width());
        d.text(title, set, Ink::Text, Point::new(r.x0, r.y0), (0.0, 0.0));
        r.y0 = (r.y0 + 40.0 * s).min(r.y1 - 1.0);
    }
    match c.kind {
        ChartKind::Pie | ChartKind::Donut => d.round(c, r),
        ChartKind::Number => d.numbers(c, r),
        ChartKind::Progress => d.progress(c, r),
        ChartKind::Ring => d.rings(c, r),
        ChartKind::Timeline | ChartKind::Steps if turned => d.standing(c, r),
        ChartKind::Timeline | ChartKind::Steps => d.lying(c, r),
        ChartKind::Compare => d.compare(c, r),
        ChartKind::Bar => d.bars(c, r),
        ChartKind::Column | ChartKind::Line | ChartKind::Area => d.upright(c, r),
        ChartKind::Scatter => d.scatter(c, r),
    }
    d.parts
}

pub(crate) struct Draw<'a> {
    pub parts: Vec<Part>,
    pub measure: Measure<'a>,
    /// The scale: 1 in the box the kind is designed in.
    pub s: f64,
    /// The first series' colour.
    pub first: usize,
}

/// Round numbers from at or below `lo` to at or above `hi`: the ends and the step between ticks.
fn scale(lo: f64, hi: f64) -> (f64, f64, f64) {
    let (lo, hi) = if hi > lo { (lo, hi) } else { (lo.min(0.0), if lo == 0.0 && hi == 0.0 { 1.0 } else { hi.max(0.0) }) };
    let raw = (hi - lo) / 4.0;
    let unit = 10_f64.powi(raw.log10().floor() as i32);
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|m| m * unit).find(|s| *s >= raw * 0.999).unwrap_or(unit * 10.0);
    ((lo / step).floor() * step, (hi / step).ceil() * step, step)
}

/// The ticks of a [`scale`].
fn ticks((lo, hi, step): (f64, f64, f64)) -> Vec<f64> {
    let n = ((hi - lo) / step).round().clamp(1.0, 12.0) as usize;
    (0..=n).map(|i| lo + step * i as f64).map(|v| if v.abs() < step * 1e-9 { 0.0 } else { v }).collect()
}

/// `v` with thousands grouped and `decimals` digits after the point.
fn grouped(v: f64, decimals: usize) -> String {
    let t = format!("{:.*}", decimals, v.abs());
    let (whole, rest) = t.split_once('.').map_or((t.as_str(), None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(rest) = rest {
        out.push('.');
        out.push_str(rest);
    }
    out
}

/// How a chart's numbers are written: as its first one is, short ones for big numbers.
struct Format {
    like: Figure,
    /// Every number in thousands, millions… and that unit's letter.
    unit: (f64, &'static str),
}

/// Where a row goes across, where a value goes up, and the height of nothing.
type Places<'a> = (&'a dyn Fn(usize) -> f64, &'a dyn Fn(f64) -> f64, f64);

impl Format {
    /// For the numbers of `c`, the biggest being `most`.
    fn of(c: &Chart, most: f64) -> Self {
        let all = || (0..c.rows()).flat_map(|r| (0..c.series()).map(move |k| (r, k))).filter_map(|(r, k)| figure(c.cell(r, k)));
        let like = Figure { decimals: all().map(|f| f.decimals).max().unwrap_or(0).min(3), ..all().next().unwrap_or_default() };
        let unit = match most {
            m if m >= 1e9 => (1e9, "B"),
            m if m >= 1e6 => (1e6, "M"),
            m if m >= 1e4 => (1e3, "K"),
            _ => (1.0, ""),
        };
        Self { like, unit }
    }

    fn write(&self, v: f64, decimals: usize) -> String {
        if v == 0.0 {
            return format!("{}0{}", self.like.before, self.like.after);
        }
        let (by, letter) = self.unit;
        let v = v / by;
        let decimals = if by > 1.0 { usize::from((v * 10.0).round() % 10.0 != 0.0) } else { decimals };
        let sign = if v < 0.0 { "\u{2212}" } else { "" };
        format!("{sign}{}{}{letter}{}", self.like.before, grouped(v, decimals), self.like.after)
    }

    fn value(&self, v: f64) -> String {
        self.write(v, self.like.decimals)
    }

    /// Tick `v` of an axis with ticks `step` apart.
    fn tick(&self, v: f64, step: f64) -> String {
        let step = step / self.unit.0;
        self.write(
            v,
            if step >= 1.0 && step.fract() == 0.0 { 0 } else { (1.0 - step.log10().floor()).clamp(1.0, 4.0) as usize - usize::from(step < 1.0) },
        )
    }
}

/// A bar from its foot to its end with the end's corners rounded: `upright`, or lying.
fn bar(path: &mut BezPath, across: (f64, f64), foot: f64, end: f64, radius: f64, upright: bool) {
    let ((a0, a1), len) = (across, (end - foot).abs());
    if len < 0.01 || a1 - a0 < 0.01 {
        return;
    }
    let r = radius.min((a1 - a0) / 2.0).min(len);
    let back = end - r * (end - foot).signum();
    let k = 0.552_284_75;
    let soft = end - r * (1.0 - k) * (end - foot).signum();
    let p = |a: f64, l: f64| if upright { Point::new(a, l) } else { Point::new(l, a) };
    path.move_to(p(a0, foot));
    path.line_to(p(a0, back));
    if r > 0.01 {
        path.curve_to(p(a0, soft), p(a0 + r * (1.0 - k), end), p(a0 + r, end));
        path.line_to(p(a1 - r, end));
        path.curve_to(p(a1 - r * (1.0 - k), end), p(a1, soft), p(a1, back));
    } else {
        path.line_to(p(a1, end));
    }
    path.line_to(p(a1, foot));
    path.close_path();
}

pub(crate) fn circle(path: &mut BezPath, at: Point, r: f64) {
    path.extend(figcraft_geom::kurbo::Circle::new(at, r).path_elements(0.01));
}

/// A ring's part (a pie's slice with no hole) from turn `a` to turn `b`, clockwise from the top.
fn wedge(path: &mut BezPath, c: Point, (outer, inner): (f64, f64), a: f64, b: f64) {
    let on = |r: f64, t: f64| Point::new(c.x + r * (t * TAU).sin(), c.y - r * (t * TAU).cos());
    if b - a >= 0.9999 {
        circle(path, c, outer);
        if inner > 0.0 {
            // The hole turns the other way round, so it stays empty.
            let mut hole = BezPath::new();
            circle(&mut hole, c, inner);
            path.extend(hole.reverse_subpaths());
        }
        return;
    }
    let steps = ((b - a) * 8.0).ceil().max(1.0) as usize;
    let k = |r: f64| r * 4.0 / 3.0 * ((b - a) / steps as f64 * TAU / 4.0).tan();
    let arc = |path: &mut BezPath, r: f64, back: bool| {
        for i in 0..steps {
            let at = |i: usize| a + (b - a) * i as f64 / steps as f64;
            let (t0, t1) = if back { (at(steps - i), at(steps - i - 1)) } else { (at(i), at(i + 1)) };
            let way = if back { -k(r) } else { k(r) };
            let ahead = |t: f64, by: f64| {
                let p = on(r, t);
                Point::new(p.x + by * (t * TAU).cos(), p.y + by * (t * TAU).sin())
            };
            path.curve_to(ahead(t0, way), ahead(t1, -way), on(r, t1));
        }
    };
    path.move_to(on(outer, a));
    arc(path, outer, false);
    path.line_to(if inner > 0.0 { on(inner, b) } else { c });
    if inner > 0.0 {
        arc(path, inner, true);
    }
    path.close_path();
}

/// The least and most of `v`.
fn span(v: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    v.fold(None, |s, v| Some(s.map_or((v, v), |(a, b): (f64, f64)| (a.min(v), b.max(v)))))
}

impl Draw<'_> {
    pub(crate) fn color(&self, i: usize) -> usize {
        (self.first + i) % COLORS
    }

    fn label(&self) -> Type {
        Type { size: 13.0 * self.s, bold: false, heading: false }
    }

    fn value(&self) -> Type {
        Type { bold: true, ..self.label() }
    }

    pub(crate) fn width(&self, text: &str, set: Type) -> f64 {
        (self.measure)(text, set)
    }

    /// `text` shortened to `room`; empty where not even a letter fits.
    pub(crate) fn fit(&self, text: &str, set: Type, room: f64) -> String {
        if self.width(text, set) <= room {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let cut = |n: usize| format!("{}…", chars.iter().take(n).collect::<String>().trim_end());
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.width(&cut(mid), set) <= room { lo = mid } else { hi = mid - 1 }
        }
        if lo == 0 { String::new() } else { cut(lo) }
    }

    /// `text` in lines of at most `room`, `most` of them; the last says with "…" that there was more.
    pub(crate) fn wrap(&self, text: &str, set: Type, room: f64, most: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        // A word too long for a line (or a language without spaces) breaks anywhere.
        let words = text.split_whitespace().flat_map(|w| {
            let long = self.width(w, set) > room;
            let parts: Vec<(String, bool)> =
                if long { w.chars().enumerate().map(|(i, c)| (c.to_string(), i == 0)).collect() } else { vec![(w.to_string(), true)] };
            parts
        });
        for (word, apart) in words {
            let next = if line.is_empty() || !apart { format!("{line}{word}") } else { format!("{line} {word}") };
            if line.is_empty() || self.width(&next, set) <= room {
                line = next;
            } else {
                lines.push(std::mem::replace(&mut line, word));
            }
        }
        lines.push(line);
        if lines.len() > most {
            let rest = lines.split_off(most.max(1) - 1).join(" ");
            lines.push(self.fit(&rest, set, room));
        }
        lines
    }

    /// Lines of text one under another, from `at` down; how tall they are.
    pub(crate) fn lines(&mut self, lines: Vec<String>, set: Type, ink: Ink, at: Point, across: f64) -> f64 {
        let step = set.size * 1.3;
        let n = lines.iter().filter(|l| !l.is_empty()).count();
        for (i, l) in lines.into_iter().enumerate() {
            self.text(l, set, ink, Point::new(at.x, at.y + step * (i as f64 + 0.5)), (across, 0.5));
        }
        n as f64 * step
    }

    pub(crate) fn text(&mut self, text: String, set: Type, ink: Ink, at: Point, anchor: (f64, f64)) {
        if !text.trim().is_empty() {
            self.parts.push(Part::Text { text, set, ink, at, anchor });
        }
    }

    pub(crate) fn fill(&mut self, path: BezPath, ink: Ink, alpha: f32) {
        if !path.elements().is_empty() {
            self.parts.push(Part::Shape { path, fill: Some((ink, alpha)), stroke: None });
        }
    }

    fn stroke(&mut self, path: BezPath, ink: Ink, width: f64) {
        self.pen(path, Pen { ink, width, dash: false });
    }

    pub(crate) fn pen(&mut self, path: BezPath, pen: Pen) {
        if !path.elements().is_empty() {
            self.parts.push(Part::Shape { path, fill: None, stroke: Some(pen) });
        }
    }

    /// Names beside their colours in rows from `at`, in a width of `room`; how tall that is.
    fn legend(&mut self, names: &[(String, usize)], at: Point, room: f64) -> f64 {
        let (set, s) = (self.label(), self.s);
        let (mut x, mut y) = (0.0, 0.0);
        for (name, color) in names {
            let name = self.fit(name, set, room - 16.0 * s);
            let w = 16.0 * s + self.width(&name, set);
            if x > 0.0 && x + w > room {
                (x, y) = (0.0, y + 20.0 * s);
            }
            let mut dot = BezPath::new();
            circle(&mut dot, Point::new(at.x + x + 5.0 * s, at.y + y + 9.0 * s), 5.0 * s);
            self.fill(dot, Ink::Series(*color), 1.0);
            self.text(name, set, Ink::Text, Point::new(at.x + x + 16.0 * s, at.y + y + 9.0 * s), (0.0, 0.5));
            x += w + 18.0 * s;
        }
        y + 20.0 * s
    }

    /// The series' legend at the top of `r`, where there is one: what is left of `r`.
    fn series_legend(&mut self, c: &Chart, mut r: Rect) -> Rect {
        let names: Vec<(String, usize)> = (0..c.series()).map(|k| (c.series_name(k).to_string(), self.color(k))).collect();
        if c.legend.unwrap_or(names.len() > 1) && names.iter().any(|n| !n.0.is_empty()) {
            let h = self.legend(&names, r.origin(), r.width());
            r.y0 = (r.y0 + h + 10.0 * self.s).min(r.y1 - 1.0);
        }
        r
    }

    /// Whether values are written on the marks of a chart with this many.
    fn labelled(c: &Chart) -> bool {
        c.labels.unwrap_or(!c.stacked && c.rows() * c.series() <= 12)
    }

    /// How far the bars and areas reach: each value, or what stacks up of them on either side of 0.
    fn reach(c: &Chart) -> (f64, f64) {
        let values = |r: usize| (0..c.series()).filter_map(move |k| c.value(r, k));
        let of = |r: usize| {
            if c.stacked && c.kind.stacks() {
                (values(r).filter(|v| *v < 0.0).sum::<f64>(), values(r).filter(|v| *v > 0.0).sum::<f64>())
            } else {
                span(values(r)).unwrap_or((0.0, 0.0))
            }
        };
        let (lo, hi) = span((0..c.rows()).flat_map(|r| <[f64; 2]>::from(of(r)))).unwrap_or((0.0, 0.0));
        (lo.min(0.0), hi.max(0.0))
    }

    /// Columns, lines and areas: values upwards, rows from left to right.
    fn upright(&mut self, c: &Chart, r: Rect) {
        let r = self.series_legend(c, r);
        let (s, set, bold) = (self.s, self.label(), self.value());
        let columns = c.kind == ChartKind::Column;
        let stacked = c.stacked && c.kind.stacks();
        let labelled = Self::labelled(c) && (columns || c.labels == Some(true));
        let reach = Self::reach(c);
        // Lines needn't start from 0, where that would flatten them.
        let reach = match span((0..c.rows()).flat_map(|r| (0..c.series()).filter_map(move |k| c.value(r, k)))) {
            Some((lo, hi)) if c.kind == ChartKind::Line && lo > 0.0 && hi - lo < lo * 0.5 => (lo - (hi - lo) * 0.15, hi),
            _ => reach,
        };
        let format = Format::of(c, reach.0.abs().max(reach.1.abs()));
        // Side by side, the values must fit over their columns, or an axis says them better.
        let fits = || {
            let room = Self::thickness(r.width() / c.rows().max(1) as f64, c, s);
            (0..c.rows())
                .flat_map(|i| (0..c.series()).filter_map(move |k| c.value(i, k)))
                .all(|v| self.width(&format.value(v), bold) <= room + 2.0 * s)
        };
        let labelled = labelled && (stacked || c.labels.is_some() || c.series() < 2 || fits());
        // Values on every column take the place of the axis.
        let bare = columns && labelled && !stacked;
        let sc = if bare { (reach.0, if reach.1 > reach.0 { reach.1 } else { reach.0 + 1.0 }, 1.0) } else { scale(reach.0, reach.1) };
        let marks = if bare { Vec::new() } else { ticks(sc) };
        let written: Vec<String> = marks.iter().map(|v| format.tick(*v, sc.2)).collect();
        let axis = written.iter().map(|t| self.width(t, set)).fold(0.0, f64::max);
        let left = r.x0 + if bare { 0.0 } else { axis + 10.0 * s };
        let above = if labelled { 20.0 * s } else { 8.0 * s };
        let below = if labelled && reach.0 < 0.0 { 18.0 * s } else { 0.0 };
        let plot = Rect::new(left.min(r.x1 - 1.0), r.y0 + above, r.x1, (r.y1 - 24.0 * s - below).max(r.y0 + above + 1.0));
        let y = |v: f64| plot.y1 - (v - sc.0) / (sc.1 - sc.0) * plot.height();
        let (mut grid, zero) = (BezPath::new(), y(0.0_f64.clamp(sc.0, sc.1)));
        for (v, t) in marks.iter().zip(written) {
            grid.move_to((plot.x0, y(*v)));
            grid.line_to((plot.x1, y(*v)));
            self.text(t, set, Ink::Weak, Point::new(plot.x0 - 10.0 * s, y(*v)), (1.0, 0.5));
        }
        if bare {
            grid.move_to((plot.x0, zero));
            grid.line_to((plot.x1, zero));
        }
        self.stroke(grid, Ink::Edge, s);
        let n = c.rows().max(1);
        let slot = plot.width() / n as f64;
        // Lines reach from edge to edge of the middle of their slots.
        let x = |row: usize| plot.x0 + slot * (row as f64 + 0.5);
        let every = (n as f64 * 34.0 * s / plot.width()).ceil().max(1.0) as usize;
        for row in (0..n).step_by(every) {
            let name = self.fit(c.row_name(row), set, slot * every as f64 - 6.0 * s);
            self.text(name, set, Ink::Weak, Point::new(x(row), r.y1), (0.5, 1.0));
        }
        if columns {
            self.columns(c, (slot, plot.x0), (&y, zero), labelled.then_some(&format), bold);
        } else {
            self.curves(c, (&x, &y, zero), labelled.then_some(&format), stacked);
        }
    }

    /// How wide the columns are in slots `slot` wide.
    fn thickness(slot: f64, c: &Chart, s: f64) -> f64 {
        let across = if c.stacked { 1.0 } else { c.series().max(1) as f64 };
        ((slot * 0.72 - 2.0 * s * (across - 1.0)) / across).clamp(1.0, 88.0 * s)
    }

    fn columns(&mut self, c: &Chart, (slot, x0): (f64, f64), (y, zero): (&dyn Fn(f64) -> f64, f64), labels: Option<&Format>, bold: Type) {
        let (s, stacked, gap) = (self.s, c.stacked, 2.0 * self.s);
        let across = if stacked { 1.0 } else { c.series().max(1) as f64 };
        let thick = Self::thickness(slot, c, s);
        let from = |row: usize, k: usize| {
            let group = thick * across + gap * (across - 1.0);
            x0 + slot * row as f64 + (slot - group) / 2.0 + if stacked { 0.0 } else { k as f64 * (thick + gap) }
        };
        let mut paths = vec![BezPath::new(); c.series()];
        let mut texts = Vec::new();
        for row in 0..c.rows() {
            let ends = Self::outermost(c, row);
            let mut base = (0.0, 0.0);
            for (k, path) in paths.iter_mut().enumerate() {
                let Some(v) = c.value(row, k) else { continue };
                let a = from(row, k);
                let side = if v < 0.0 { &mut base.0 } else { &mut base.1 };
                let start = if stacked { *side } else { 0.0 };
                *side += v;
                let lift = if stacked && start != 0.0 { gap * v.signum() } else { 0.0 };
                let foot = if stacked || start != 0.0 { y(start) - lift } else { zero };
                let end = y(start + v);
                let radius = if !stacked || ends == (Some(k), ends.1) || ends == (ends.0, Some(k)) { 6.0 * s } else { 0.0 };
                if (foot - end) * v.signum() > 0.0 {
                    bar(path, (a, a + thick), foot, end, radius, true);
                }
                if let Some(f) = labels {
                    let (mid, t) = (a + thick / 2.0, f.value(v));
                    if stacked {
                        if (end - foot).abs() > 18.0 * s && self.width(&t, bold) < thick - 4.0 * s {
                            texts.push((t, Ink::On(self.color(k)), Point::new(mid, (end + foot) / 2.0), (0.5, 0.5)));
                        }
                    } else if self.width(&t, bold) <= (slot / across).max(thick) {
                        let up = v >= 0.0;
                        let at = Point::new(mid, end + if up { -5.0 } else { 5.0 } * s);
                        texts.push((t, Ink::Text, at, (0.5, if up { 1.0 } else { 0.0 })));
                    }
                }
            }
        }
        for (k, path) in paths.into_iter().enumerate() {
            self.fill(path, Ink::Series(self.color(k)), 1.0);
        }
        for (t, ink, at, anchor) in texts {
            self.text(t, bold, ink, at, anchor);
        }
    }

    /// The last series of row `row` below and above 0: whose ends a stack's are.
    fn outermost(c: &Chart, row: usize) -> (Option<usize>, Option<usize>) {
        let last = |below: bool| (0..c.series()).rev().find(|k| c.value(row, *k).is_some_and(|v| if below { v < 0.0 } else { v > 0.0 }));
        (last(true), last(false))
    }

    fn curves(&mut self, c: &Chart, (x, y, zero): Places<'_>, labels: Option<&Format>, stacked: bool) {
        let (s, bold) = (self.s, self.value());
        let mut base = vec![0.0; c.rows()];
        for k in 0..c.series() {
            let color = Ink::Series(self.color(k));
            // Runs of rows that have a value: a gap breaks the line.
            let mut runs: Vec<Vec<(Point, Point, f64)>> = vec![Vec::new()];
            for (row, base) in base.iter_mut().enumerate() {
                let v = c.value(row, k);
                let v = if stacked { Some(v.unwrap_or(0.0)) } else { v };
                let Some(v) = v else {
                    runs.push(Vec::new());
                    continue;
                };
                let from = if stacked { y(*base) } else { zero };
                if stacked {
                    *base += v;
                }
                let top = Point::new(x(row), y(if stacked { *base } else { v }));
                if let Some(run) = runs.last_mut() {
                    run.push((top, Point::new(x(row), from), v));
                }
            }
            let (mut line, mut area, mut dots) = (BezPath::new(), BezPath::new(), BezPath::new());
            for run in &runs {
                for (i, (p, ..)) in run.iter().enumerate() {
                    if i == 0 {
                        line.move_to(*p)
                    } else {
                        line.line_to(*p)
                    }
                    if c.rows() <= 24 || run.len() == 1 {
                        circle(&mut dots, *p, 4.5 * s);
                    }
                }
                if let (Some((first, ..)), true) = (run.first(), run.len() > 1) {
                    area.move_to(*first);
                    run.iter().skip(1).for_each(|(p, ..)| area.line_to(*p));
                    run.iter().rev().for_each(|(_, b, _)| area.line_to(*b));
                    area.close_path();
                }
            }
            if c.kind == ChartKind::Area {
                self.fill(area, color, if stacked { 1.0 } else { 0.22 });
            }
            if stacked {
                self.stroke(line, Ink::Card, 2.0 * s);
            } else {
                self.stroke(line, color, 3.0 * s);
                if !dots.elements().is_empty() {
                    let stroke = Some(Pen { ink: Ink::Card, width: 2.0 * s, dash: false });
                    self.parts.push(Part::Shape { path: dots, fill: Some((color, 1.0)), stroke });
                }
            }
            for (p, _, v) in labels.iter().flat_map(|_| runs.iter().flatten()) {
                if let Some(f) = labels {
                    self.text(f.value(*v), bold, Ink::Text, Point::new(p.x, p.y - 8.0 * s), (0.5, 1.0));
                }
            }
        }
    }

    /// Bars lying down, a row each, from the top.
    fn bars(&mut self, c: &Chart, r: Rect) {
        let r = self.series_legend(c, r);
        let (s, set, bold) = (self.s, self.label(), self.value());
        let (stacked, labelled) = (c.stacked, Self::labelled(c));
        let reach = Self::reach(c);
        let format = Format::of(c, reach.0.abs().max(reach.1.abs()));
        let bare = labelled && !stacked;
        let sc = if bare { (reach.0, if reach.1 > reach.0 { reach.1 } else { reach.0 + 1.0 }, 1.0) } else { scale(reach.0, reach.1) };
        let n = c.rows().max(1);
        let names = (0..n).map(|i| self.width(c.row_name(i), set)).fold(0.0, f64::max).min(r.width() * 0.36);
        let tip = |below: bool| {
            let of = (0..n).flat_map(|i| (0..c.series()).filter_map(move |k| c.value(i, k))).filter(|v| (*v < 0.0) == below);
            of.map(|v| self.width(&format.value(v), bold)).fold(0.0, f64::max)
        };
        let (before, after) = if bare { (tip(true), tip(false)) } else { (0.0, 0.0) };
        let end = |w: f64| if w > 0.0 { w + 8.0 * s } else { 0.0 };
        // The last tick's text is centred on the plot's end.
        let edge = if bare { 0.0 } else { self.width(&format.tick(sc.1, sc.2), set) / 2.0 };
        let x0 = r.x0 + end(names) + 4.0 * s + end(before);
        let plot = Rect::new(
            x0.min(r.x1 - 1.0),
            r.y0,
            (r.x1 - end(after).max(edge)).max(x0 + 1.0),
            (r.y1 - if bare { 0.0 } else { 24.0 * s }).max(r.y0 + 1.0),
        );
        let x = |v: f64| plot.x0 + (v - sc.0) / (sc.1 - sc.0) * plot.width();
        let mut grid = BezPath::new();
        if !bare {
            for v in ticks(sc) {
                grid.move_to((x(v), plot.y0));
                grid.line_to((x(v), plot.y1));
                self.text(format.tick(v, sc.2), set, Ink::Weak, Point::new(x(v), r.y1), (0.5, 1.0));
            }
        }
        self.stroke(grid, Ink::Edge, s);
        let (slot, gap) = (plot.height() / n as f64, 2.0 * s);
        let across = if stacked { 1.0 } else { c.series().max(1) as f64 };
        let thick = ((slot * 0.72 - gap * (across - 1.0)) / across).clamp(1.0, 48.0 * s);
        let every = (18.0 * s / slot).ceil().max(1.0) as usize;
        let mut paths = vec![BezPath::new(); c.series()];
        let mut texts = Vec::new();
        for row in 0..c.rows() {
            let middle = plot.y0 + slot * (row as f64 + 0.5);
            if row % every == 0 {
                let name = self.fit(c.row_name(row), set, names + 0.01);
                self.text(name, set, Ink::Text, Point::new(r.x0, middle), (0.0, 0.5));
            }
            let group = thick * across + gap * (across - 1.0);
            let ends = Self::outermost(c, row);
            let mut base = (0.0, 0.0);
            for (k, path) in paths.iter_mut().enumerate() {
                let Some(v) = c.value(row, k) else { continue };
                let a = middle - group / 2.0 + if stacked { 0.0 } else { k as f64 * (thick + gap) };
                let side = if v < 0.0 { &mut base.0 } else { &mut base.1 };
                let start = if stacked { *side } else { 0.0 };
                *side += v;
                let foot = x(start) + if start != 0.0 { gap * v.signum() } else { 0.0 };
                let end = x(start + v);
                let radius = if !stacked || ends.0 == Some(k) || ends.1 == Some(k) { 6.0 * s } else { 0.0 };
                if (end - foot) * v.signum() > 0.0 {
                    bar(path, (a, a + thick), foot, end, radius, false);
                }
                if labelled && (thick >= 11.0 * s || across == 1.0) && row % every == 0 {
                    let (t, mid) = (format.value(v), a + thick / 2.0);
                    if !stacked {
                        let (dx, ax) = if v < 0.0 { (-6.0, 1.0) } else { (6.0, 0.0) };
                        texts.push((t, Ink::Text, Point::new(end + dx * s, mid), (ax, 0.5)));
                    } else if self.width(&t, bold) < (end - foot).abs() - 6.0 * s {
                        texts.push((t, Ink::On(self.color(k)), Point::new((end + foot) / 2.0, mid), (0.5, 0.5)));
                    }
                }
            }
        }
        for (k, path) in paths.into_iter().enumerate() {
            self.fill(path, Ink::Series(self.color(k)), 1.0);
        }
        for (t, ink, at, anchor) in texts {
            self.text(t, bold, ink, at, anchor);
        }
    }

    /// Points: the first column says how far right, each other one is a series of heights.
    fn scatter(&mut self, c: &Chart, r: Rect) {
        let r = self.series_legend(c, r);
        let (s, set) = (self.s, self.label());
        let across = |row: usize| figure(c.row_name(row)).map(|f| f.value);
        let xs = span((0..c.rows()).filter_map(across)).unwrap_or((0.0, 1.0));
        let ys = span((0..c.rows()).flat_map(|r| (0..c.series()).filter_map(move |k| c.value(r, k)))).unwrap_or((0.0, 1.0));
        let (sx, sy) = (scale(xs.0, xs.1), scale(ys.0, ys.1));
        let format = Format::of(c, ys.0.abs().max(ys.1.abs()));
        let names = Chart {
            cells: (0..=c.rows()).map(|i| vec![String::new(), c.cells.get(i).and_then(|r| r.first()).cloned().unwrap_or_default()]).collect(),
            ..Chart::default()
        };
        let along = Format::of(&names, xs.0.abs().max(xs.1.abs()));
        let written: Vec<(f64, String)> = ticks(sy).into_iter().map(|v| (v, format.tick(v, sy.2))).collect();
        let axis = written.iter().map(|t| self.width(&t.1, set)).fold(0.0, f64::max) + 10.0 * s;
        let named = !c.row_name_header().is_empty();
        let foot = if named { 44.0 } else { 24.0 } * s;
        let plot = Rect::new((r.x0 + axis).min(r.x1 - 1.0), r.y0 + 8.0 * s, r.x1 - 8.0 * s, (r.y1 - foot).max(r.y0 + 8.0 * s + 1.0));
        let x = |v: f64| plot.x0 + (v - sx.0) / (sx.1 - sx.0) * plot.width();
        let y = |v: f64| plot.y1 - (v - sy.0) / (sy.1 - sy.0) * plot.height();
        let mut grid = BezPath::new();
        for (v, t) in written {
            grid.move_to((plot.x0, y(v)));
            grid.line_to((plot.x1, y(v)));
            self.text(t, set, Ink::Weak, Point::new(plot.x0 - 10.0 * s, y(v)), (1.0, 0.5));
        }
        self.stroke(grid, Ink::Edge, s);
        for v in ticks(sx) {
            self.text(along.tick(v, sx.2), set, Ink::Weak, Point::new(x(v), plot.y1 + 6.0 * s), (0.5, 0.0));
        }
        if named {
            let name = self.fit(c.row_name_header(), set, plot.width());
            self.text(name, set, Ink::Text, Point::new(plot.center().x, r.y1), (0.5, 1.0));
        }
        for k in 0..c.series() {
            let mut dots = BezPath::new();
            for (px, v) in (0..c.rows()).filter_map(|row| across(row).zip(c.value(row, k))) {
                circle(&mut dots, Point::new(x(px), y(v)), 5.5 * s);
            }
            if !dots.elements().is_empty() {
                let stroke = Some(Pen { ink: Ink::Card, width: 1.5 * s, dash: false });
                self.parts.push(Part::Shape { path: dots, fill: Some((Ink::Series(self.color(k)), 1.0)), stroke });
            }
        }
    }

    /// Pies and donuts: the first series, a slice for each row.
    fn round(&mut self, c: &Chart, r: Rect) {
        let mut slices: Vec<(String, f64)> =
            (0..c.rows()).filter_map(|i| c.value(i, 0).filter(|v| *v > 0.0).map(|v| (c.row_name(i).to_string(), v))).collect();
        if slices.len() > COLORS {
            let rest = slices.split_off(COLORS - 1);
            slices.push(("Other".to_string(), rest.iter().map(|s| s.1).sum()));
        }
        let total: f64 = slices.iter().map(|s| s.1).sum();
        let (s, set) = (self.s, self.label());
        let names: Vec<(String, usize)> = slices.iter().enumerate().map(|(i, x)| (x.0.clone(), self.color(i))).collect();
        let mut room = r;
        if c.legend.unwrap_or(true) && names.iter().any(|n| !n.0.is_empty()) {
            let widest = names.iter().map(|n| self.width(&n.0, set)).fold(0.0, f64::max) + 18.0 * s;
            if r.width() > r.height() * 1.2 {
                // Beside it, one under another.
                let w = widest.min(r.width() * 0.45);
                let h = names.len() as f64 * 24.0 * s;
                for (i, n) in names.iter().enumerate() {
                    let at = Point::new(r.x1 - w, r.center().y - h / 2.0 + i as f64 * 24.0 * s);
                    self.legend(std::slice::from_ref(n), at, w);
                }
                room.x1 -= w + 24.0 * s;
            } else {
                let rows = (names.len() as f64 * (widest + 18.0 * s) / r.width()).ceil();
                let h = rows * 20.0 * s;
                self.legend(&names, Point::new(r.x0, r.y1 - h), r.width());
                room.y1 -= h + 14.0 * s;
            }
        }
        let outer = (room.width().min(room.height()) / 2.0).max(1.0);
        let inner = if c.kind == ChartKind::Donut { outer * 0.58 } else { 0.0 };
        let (mid, mut at) = (room.center(), 0.0);
        let mut texts = Vec::new();
        for (i, (_, v)) in slices.iter().enumerate() {
            let part = v / total;
            let mut path = BezPath::new();
            wedge(&mut path, mid, (outer, inner), at, at + part);
            let stroke = (slices.len() > 1).then_some(Pen { ink: Ink::Card, width: 2.5 * s, dash: false });
            self.parts.push(Part::Shape { path, fill: Some((Ink::Series(self.color(i)), 1.0)), stroke });
            let share = format!("{:.0}%", part * 100.0);
            let by = if inner > 0.0 { (outer + inner) / 2.0 } else { outer * 0.66 };
            let room = (part * PI).sin().abs().max(if part > 0.5 { 1.0 } else { 0.0 }) * 2.0 * by;
            if c.labels.unwrap_or(true) && room > self.width(&share, self.value()) + 4.0 * s && outer - inner > 26.0 * s {
                let a = (at + part / 2.0) * TAU;
                texts.push((share, Ink::On(self.color(i)), Point::new(mid.x + by * a.sin(), mid.y - by * a.cos())));
            }
            at += part;
        }
        for (t, ink, p) in texts {
            self.text(t, self.value(), ink, p, (0.5, 0.5));
        }
    }

    /// Rows that name or hold something, at most `most`; how many more there are goes in the corner
    /// of `r`.
    fn figures(&mut self, c: &Chart, most: usize, r: Rect) -> Vec<usize> {
        let mut rows: Vec<usize> = (0..c.rows()).filter(|r| !c.row_name(*r).is_empty() || !c.cell(*r, 0).is_empty()).collect();
        if rows.len() > most {
            let more = format!("+{}", rows.len() - most);
            self.text(more, self.label(), Ink::Weak, Point::new(r.x1, r.y1 + 16.0 * self.s), (1.0, 1.0));
            rows.truncate(most);
        }
        rows
    }

    /// A figure for each row, up to four beside one another: a stroke of colour, the value as typed,
    /// its name and, from the next column, a note.
    fn numbers(&mut self, c: &Chart, r: Rect) {
        let rows = self.figures(c, 12, r);
        let (s, gap, n) = (self.s, 24.0 * self.s, rows.len().max(1));
        // Three or, on a wide card, four in a row; four on another card are two and two.
        let across = if r.width() > r.height() * 2.2 && n % 4 != 1 {
            n.min(4)
        } else if n == 4 {
            2
        } else {
            n.min(3)
        };
        let down = n.div_ceil(across);
        let w = (r.width() - gap * (across - 1) as f64) / across as f64;
        let h = (r.height() - 12.0 * s * (down - 1) as f64) / down as f64;
        let big = |size: f64| Type { size, bold: true, heading: true };
        // As large as the longest value lets all of them be.
        let widest = rows.iter().map(|i| self.width(c.cell(*i, 0), big(100.0))).fold(1.0, f64::max);
        let noted = rows.iter().any(|i| !c.cell(*i, 1).is_empty());
        // The small print shrinks with its share of the card.
        let k = (h / (100.0 * s)).clamp(0.3, 1.0) * s;
        let (name, note) = (Type { size: 17.0 * k, ..self.value() }, Type { size: 13.0 * k, ..self.label() });
        let rest = (18.0 + 28.0 + if noted { 22.0 } else { 0.0 }) * k;
        let size = (w / widest * 99.0).min((h - rest).max(1.0) / 1.25).min(110.0 * s).max(1.0);
        for (i, row) in rows.into_iter().enumerate() {
            let x = r.x0 + (i % across) as f64 * (w + gap);
            let top = r.y0 + (i / across) as f64 * (h + 12.0 * s) + ((h - rest - size * 1.25) / 2.0).max(0.0);
            let mut mark = BezPath::new();
            mark.extend(figcraft_geom::kurbo::RoundedRect::new(x, top, x + (44.0 * k).min(w), top + 6.0 * k, 3.0 * k).path_elements(0.01));
            self.fill(mark, Ink::Series(self.color(i)), 1.0);
            let middle = top + 18.0 * k + size * 0.625;
            self.text(c.cell(row, 0).to_string(), big(size), Ink::Text, Point::new(x, middle), (0.0, 0.5));
            let y = middle + size * 0.625;
            let text = self.fit(c.row_name(row), name, w);
            self.text(text, name, Ink::Text, Point::new(x, y), (0.0, 0.0));
            let text = self.fit(c.cell(row, 1), note, w);
            self.text(text, note, Ink::Weak, Point::new(x, y + 28.0 * k), (0.0, 0.0));
        }
    }

    /// The number or dot of row `i` of a timeline or of steps, `r` big, at `at`.
    fn marker(&mut self, c: &Chart, i: usize, at: Point, r: f64) {
        let mut dot = BezPath::new();
        circle(&mut dot, at, r);
        let ink = Ink::Series(self.color(i));
        if c.kind == ChartKind::Steps {
            self.fill(dot, ink, 1.0);
            let set = Type { size: r * 1.05, bold: true, heading: true };
            self.text((i + 1).to_string(), set, Ink::On(self.color(i)), at, (0.5, 0.5));
        } else {
            self.parts.push(Part::Shape {
                path: dot,
                fill: Some((ink, 1.0)),
                stroke: Some(Pen { ink: Ink::Card, width: 3.0 * self.s, dash: false }),
            });
        }
    }

    /// A timeline or steps from left to right.
    fn lying(&mut self, c: &Chart, r: Rect) {
        let rows = self.figures(c, 10, r);
        let (s, steps) = (self.s, c.kind == ChartKind::Steps);
        let slot = r.width() / rows.len().max(1) as f64;
        let k = (slot / (130.0 * s)).clamp(0.55, 1.0) * s;
        let head = Type { size: 18.0 * k, bold: true, heading: true };
        let (bold, note) = (Type { size: 14.0 * k, ..self.value() }, Type { size: 13.0 * k, ..self.label() });
        let dot = if steps { 22.0 * k } else { 9.0 * k };
        // Steps have their number over their name; moments have their date over the line.
        let y = r.y0 + if steps { dot + 4.0 * s } else { 40.0 * k };
        let mut line = BezPath::new();
        line.move_to((r.x0 + if steps { dot } else { 0.0 }, y));
        line.line_to((if steps { r.x1 - slot + dot } else { r.x1 }, y));
        self.stroke(line, Ink::Edge, 3.0 * s);
        for (i, row) in rows.into_iter().enumerate() {
            let (x, room) = (r.x0 + slot * i as f64, slot - 14.0 * k);
            self.marker(c, i, Point::new(x + dot, y), dot);
            let mut at = Point::new(x, y + dot + 12.0 * k);
            let name = self.fit(c.row_name(row), head, room);
            if steps {
                at.y += self.lines(vec![name], head, Ink::Text, at, 0.0) + 2.0 * k;
            } else {
                self.text(name, head, Ink::Text, Point::new(x, y - dot - 8.0 * k), (0.0, 1.0));
            }
            self.story(c, row, (at, room, r.y1), (bold, note));
        }
    }

    /// What a moment or a step says under its name, from `at` in a width of `room` down to `end`: the
    /// first text of a moment in bold, the others plain.
    fn story(&mut self, c: &Chart, row: usize, (mut at, room, end): (Point, f64, f64), (bold, note): (Type, Type)) {
        let steps = c.kind == ChartKind::Steps;
        for k in 0..c.series().min(3) {
            let (set, ink) = if k == 0 && !steps { (bold, Ink::Text) } else { (note, Ink::Weak) };
            let most = ((end - at.y) / (set.size * 1.3) + 0.01).floor().max(0.0) as usize;
            if most == 0 || c.cell(row, k).is_empty() {
                continue;
            }
            let lines = self.wrap(c.cell(row, k), set, room, most);
            at.y += self.lines(lines, set, ink, at, 0.0) + set.size * 0.2;
        }
    }

    /// The same from top to bottom.
    fn standing(&mut self, c: &Chart, r: Rect) {
        let rows = self.figures(c, 10, r);
        let (s, steps) = (self.s, c.kind == ChartKind::Steps);
        let slot = r.height() / rows.len().max(1) as f64;
        let k = (slot / (84.0 * s)).clamp(0.4, 1.0) * s;
        let head = Type { size: 18.0 * k, bold: true, heading: true };
        let (bold, note) = (Type { size: 14.0 * k, ..self.value() }, Type { size: 13.0 * k, ..self.label() });
        let dot = if steps { 20.0 * k } else { 9.0 * k };
        let mut line = BezPath::new();
        line.move_to((r.x0 + dot, r.y0 + dot));
        line.line_to((r.x0 + dot, if steps { r.y1 - slot + dot } else { r.y1 }));
        self.stroke(line, Ink::Edge, 3.0 * s);
        for (i, row) in rows.into_iter().enumerate() {
            let y = r.y0 + slot * i as f64;
            self.marker(c, i, Point::new(r.x0 + dot, y + dot), dot);
            let x = r.x0 + 2.0 * dot + 14.0 * k;
            let room = r.x1 - x;
            let name = self.fit(c.row_name(row), head, room);
            let mut at = Point::new(x, y + dot - head.size * 0.65);
            at.y += self.lines(vec![name], head, Ink::Text, at, 0.0);
            self.story(c, row, (at, room, y + slot - 4.0 * k), (bold, note));
        }
    }

    /// The columns as cards side by side, a line for each row.
    fn compare(&mut self, c: &Chart, r: Rect) {
        let (n, rows) = (c.series().max(1), self.figures(c, 12, r));
        let (s, gap) = (self.s, 14.0 * self.s);
        let w = (r.width() - gap * (n - 1) as f64) / n as f64;
        let k = (w / (200.0 * s)).clamp(0.5, 1.0) * s;
        let head = Type { size: 18.0 * k, bold: true, heading: true };
        let (top, pad) = (44.0 * k, 14.0 * k);
        let slot = (r.height() - top - pad) / rows.len().max(1) as f64;
        let named = rows.iter().any(|i| !c.row_name(*i).is_empty());
        let size = (15.0 * k).min(slot / if named { 2.7 } else { 1.7 }).max(1.0);
        let (value, name) = (Type { size, bold: named, heading: false }, Type { size: size * 0.8, ..self.label() });
        for col in 0..n {
            let x = r.x0 + col as f64 * (w + gap);
            let (color, room) = (self.color(col), w - 2.0 * pad);
            let (mut body, mut band) = (BezPath::new(), BezPath::new());
            bar(&mut body, (x, x + w), r.y0 + top, r.y1, 10.0 * s, true);
            bar(&mut band, (x, x + w), r.y0 + top, r.y0, 10.0 * s, true);
            self.fill(body, Ink::Series(color), 0.12);
            self.fill(band, Ink::Series(color), 1.0);
            let text = self.fit(c.series_name(col), head, room);
            self.text(text, head, Ink::On(color), Point::new(x + pad, r.y0 + top / 2.0), (0.0, 0.5));
            for (i, row) in rows.iter().enumerate() {
                let mut at = Point::new(x + pad, r.y0 + top + pad * 0.7 + slot * i as f64);
                let end = at.y + slot;
                if named {
                    let text = self.fit(c.row_name(*row), name, room);
                    at.y += self.lines(vec![text], name, Ink::Weak, at, 0.0);
                }
                let most = ((end - at.y) / (size * 1.3) + 0.01).floor().max(1.0) as usize;
                let lines = self.wrap(c.cell(*row, col), value, room, most);
                self.lines(lines, value, Ink::Text, at, 0.0);
            }
        }
    }

    /// How much of its whole row `row` has: of the next column's number, or of 100.
    fn part(c: &Chart, row: usize) -> f64 {
        let Some(f) = figure(c.cell(row, 0)) else { return 0.0 };
        let of = c.value(row, 1).filter(|v| *v > 0.0);
        // "0.4" with nothing after it is a share already.
        let whole = of.unwrap_or(if f.value <= 1.0 && f.decimals > 0 && !f.after.contains('%') { 1.0 } else { 100.0 });
        (f.value / whole).clamp(0.0, 1.0)
    }

    fn progress(&mut self, c: &Chart, r: Rect) {
        let rows = self.figures(c, 20, r);
        let (s, slot) = (self.s, (r.height() / rows.len().max(1) as f64).min(84.0 * self.s));
        let top = r.y0 + (r.height() - slot * rows.len() as f64) / 2.0;
        let size = (15.0 * s).min(slot * 0.36);
        let thick = (14.0 * s).min(slot * 0.28).max(1.0);
        let (name, value) = (Type { size, ..self.label() }, Type { size, ..self.value() });
        let (mut track, mut done) = (BezPath::new(), BezPath::new());
        for (i, row) in rows.into_iter().enumerate() {
            let middle = top + slot * (i as f64 + 0.5);
            let y = middle + 3.0 * s;
            let said = c.cell(row, 0).to_string();
            let room = r.width() - self.width(&said, value) - 12.0 * s;
            let text = self.fit(c.row_name(row), name, room);
            self.text(text, name, Ink::Text, Point::new(r.x0, middle - 2.0 * s), (0.0, 1.0));
            self.text(said, value, Ink::Text, Point::new(r.x1, middle - 2.0 * s), (1.0, 1.0));
            let pill = |path: &mut BezPath, x1: f64| {
                path.extend(figcraft_geom::kurbo::RoundedRect::new(r.x0, y, x1, y + thick, thick / 2.0).path_elements(0.01));
            };
            pill(&mut track, r.x1);
            let part = Self::part(c, row);
            if part > 0.0 {
                pill(&mut done, (r.x0 + r.width() * part).max(r.x0 + thick));
            }
        }
        let color = Ink::Series(self.color(0));
        self.fill(track, color, 0.2);
        self.fill(done, color, 1.0);
    }

    fn rings(&mut self, c: &Chart, r: Rect) {
        let rows = self.figures(c, 12, r);
        let s = self.s;
        // As many across as make them largest.
        let n = rows.len().max(1);
        let named = rows.iter().any(|i| !c.row_name(*i).is_empty());
        let below = if named { 28.0 * s } else { 0.0 };
        let radius = |across: usize| {
            let (w, h) = (r.width() / across as f64, r.height() / n.div_ceil(across) as f64);
            ((w - 16.0 * s).min(h - below - 8.0 * s) / 2.0).max(1.0)
        };
        let across = (1..=n).max_by(|a, b| radius(*a).total_cmp(&radius(*b)).then(b.cmp(a))).unwrap_or(1);
        let outer = radius(across);
        let (w, h) = (r.width() / across as f64, r.height() / n.div_ceil(across) as f64);
        let inner = outer * 0.76;
        for (i, row) in rows.into_iter().enumerate() {
            let mid = Point::new(r.x0 + w * ((i % across) as f64 + 0.5), r.y0 + h * (i / across) as f64 + (h - below) / 2.0);
            let color = Ink::Series(self.color(i));
            let (part, mut track, mut done) = (Self::part(c, row), BezPath::new(), BezPath::new());
            wedge(&mut track, mid, (outer, inner), 0.0, 1.0);
            self.fill(track, color, 0.2);
            if part > 0.0 {
                wedge(&mut done, mid, (outer, inner), 0.0, part);
                self.fill(done, color, 1.0);
            }
            let said = c.cell(row, 0).to_string();
            let set = |size: f64| Type { size, bold: true, heading: true };
            let size = (inner * 1.5 / self.width(&said, set(100.0)).max(1.0) * 100.0).min(outer * 0.55);
            self.text(said, set(size), Ink::Text, mid, (0.5, 0.5));
            let name = self.fit(c.row_name(row), self.label(), w - 6.0 * s);
            self.text(name, self.label(), Ink::Text, Point::new(mid.x, mid.y + outer + 8.0 * s), (0.5, 0.0));
        }
    }
}
