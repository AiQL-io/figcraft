//! What a map is drawn as over its own shapes: its title, the places on it, and names where they
//! have room.

use figcraft_doc::{BoardMap, MAP_UNITS, MapPlace, MapShow, figure};
use figcraft_geom::kurbo::{RoundedRect, Shape as _};
use figcraft_geom::{Affine, BezPath, Point, Rect};

use crate::board_chart::draw::{Draw, Ink, Measure, Part, Pen, Type, circle};

/// How many shades countries' values come in.
pub(super) const SHADES: usize = 5;
/// The size new maps are designed in.
pub(super) const WIDTH: f64 = 720.0;
const TITLE: f64 = 56.0;

/// The scale of letters and marks on a card `w` × `h`.
fn scale(w: f64, h: f64) -> f64 {
    ((w * h) / (WIDTH * 420.0)).sqrt().clamp(0.2, 20.0)
}

/// How tall the title's band is on a card `w` × `h`.
fn band(m: &BoardMap, w: f64, h: f64) -> f64 {
    if m.title.is_empty() { 0.0 } else { (TITLE * scale(w, h)).min(h / 3.0) }
}

/// How tall a card `w` wide is that shows the whole area.
pub(super) fn height(m: &BoardMap, w: f64) -> f64 {
    let map = m.area.height() / MAP_UNITS * w;
    map + if m.title.is_empty() { 0.0 } else { TITLE * scale(w, map) }
}

/// How tall the map is for its width on a card `w` × `h`.
pub(super) fn shape(m: &BoardMap, w: f64, h: f64) -> f64 {
    ((h - band(m, w, h)) / w.max(1.0)).clamp(0.05, 20.0)
}

/// Where the map's units are on a card `w` × `h`: the area covers what the title leaves.
pub(super) fn frame(m: &BoardMap, w: f64, h: f64) -> Affine {
    let top = band(m, w, h);
    let tall = m.area.height();
    let k = (w / MAP_UNITS).max((h - top) / tall);
    Affine::translate(((w - MAP_UNITS * k) / 2.0, top + (h - top - tall * k) / 2.0)) * Affine::scale(k)
}

/// The number a place's value says.
pub(super) fn value(p: &MapPlace) -> Option<f64> {
    figure(&p.value).map(|f| f.value).filter(|v| v.abs() < 1e15)
}

/// The smallest and largest value on the map.
fn span(m: &BoardMap) -> Option<(f64, f64)> {
    m.places.iter().filter_map(value).fold(None, |s, v| Some(s.map_or((v, v), |(a, b): (f64, f64)| (a.min(v), b.max(v)))))
}

/// The shade of country `code`.
pub(super) fn shade(m: &BoardMap, code: &str) -> Option<usize> {
    let p = m.places.iter().find(|p| !code.is_empty() && p.country == code)?;
    let (Some(v), Some((lo, hi))) = (value(p), span(m)) else { return Some(SHADES / 2) };
    Some(if hi > lo { (((v - lo) / (hi - lo) * SHADES as f64) as usize).min(SHADES - 1) } else { SHADES - 1 })
}

struct Drawing<'a> {
    d: Draw<'a>,
    /// Where the map is on the card.
    view: Rect,
    /// What nothing may be written over.
    taken: Vec<Rect>,
}

pub(super) fn draw(m: &BoardMap, w: f64, h: f64, measure: Measure) -> Vec<Part> {
    let s = scale(w, h);
    let (top, to) = (band(m, w, h), frame(m, w, h));
    let mut g =
        Drawing { d: Draw { parts: Vec::new(), measure, s, first: usize::from(m.color) }, view: Rect::new(0.0, top, w, h), taken: Vec::new() };
    let at = |lat: f64, lon: f64| to * Point::from(m.area.at(lat, lon));
    g.credit(m);
    match m.show {
        MapShow::Countries => g.legend(m),
        MapShow::Bubbles => g.bubbles(m, &at),
        MapShow::Pins => g.pins(m, &at),
    }
    if m.show == MapShow::Countries {
        for p in &m.places {
            let c = at(p.lat, p.lon);
            let (up, side) = (14.0 * s, 26.0 * s);
            let steps = [(0.0, 0.0), (0.0, up), (0.0, -up), (side, 0.0), (-side, 0.0), (side, up), (-side, up), (side, -up), (-side, -up)];
            g.tag(p, &steps.map(|(x, y)| (Point::new(c.x + x, c.y + y), (0.5, 0.5))));
        }
    }
    let small = Type { size: 11.0 * s, bold: false, heading: false };
    for n in &m.names {
        let c = at(n.lat, n.lon);
        let r = Rect::from_center_size(c, (g.d.width(&n.text, small) + 6.0 * s, 14.0 * s));
        if g.free(r) && !m.places.iter().any(|p| p.name == n.text) {
            g.taken.push(r);
            g.d.text(n.text.clone(), small, Ink::Weak, c, (0.5, 0.5));
        }
    }
    if top > 0.0 {
        g.d.fill(Rect::new(0.0, 0.0, w, top).to_path(0.1), Ink::Card, 1.0);
        let set = Type { size: 22.0 * s, bold: true, heading: true };
        let title = g.d.fit(&m.title, set, w - 40.0 * s);
        g.d.text(title, set, Ink::Text, Point::new(20.0 * s, top / 2.0), (0.0, 0.5));
    }
    g.d.parts
}

fn pill(r: Rect, round: f64) -> BezPath {
    RoundedRect::from_rect(r, round).to_path(0.05)
}

impl Drawing<'_> {
    fn free(&self, r: Rect) -> bool {
        self.view.contains_rect(r) && self.taken.iter().all(|t| t.x1 <= r.x0 || r.x1 <= t.x0 || t.y1 <= r.y0 || r.y1 <= t.y0)
    }

    fn on_view(&self, p: Point) -> bool {
        self.view.contains(p)
    }

    /// Whose data the map is, in its bottom right corner.
    fn credit(&mut self, m: &BoardMap) {
        if m.credit.is_empty() {
            return;
        }
        let s = self.d.s;
        let set = Type { size: 9.0 * s, bold: false, heading: false };
        let text = self.d.fit(&m.credit, set, self.view.width() - 20.0 * s);
        let w = self.d.width(&text, set) + 12.0 * s;
        let r = Rect::new(self.view.x1 - w, self.view.y1 - 16.0 * s, self.view.x1, self.view.y1);
        self.d.fill(r.to_path(0.1), Ink::Card, 0.8);
        self.d.text(text, set, Ink::Weak, r.center(), (0.5, 0.5));
        self.taken.push(r);
    }

    /// The name and value of `p` on a small card at the first of `spots` that is free (each a point
    /// and which point of the card lies on it). It is left out where there is no room.
    fn tag(&mut self, p: &MapPlace, spots: &[(Point, (f64, f64))]) {
        let s = self.d.s;
        let (bold, plain) = (Type { size: 12.0 * s, bold: true, heading: false }, Type { size: 12.0 * s, bold: false, heading: false });
        let name = self.d.fit(&p.name, bold, 200.0 * s);
        let (nw, vw) = (self.d.width(&name, bold), self.d.width(&p.value, plain));
        let gap = if p.value.is_empty() || name.is_empty() { 0.0 } else { 5.0 * s };
        let (w, h) = (nw + gap + vw + 12.0 * s, 20.0 * s);
        if name.is_empty() && p.value.is_empty() {
            return;
        }
        let boxes = spots.iter().map(|(at, (ax, ay))| Rect::new(at.x - w * ax, at.y - h * ay, at.x + w * (1.0 - ax), at.y + h * (1.0 - ay)));
        let Some(r) = boxes.into_iter().find(|r| self.free(*r)) else { return };
        self.d.fill(pill(r, 5.0 * s), Ink::Card, 0.92);
        let (x, y) = (r.x0 + 6.0 * s, r.center().y);
        self.d.text(name, bold, Ink::Text, Point::new(x, y), (0.0, 0.5));
        self.d.text(p.value.clone(), plain, Ink::Weak, Point::new(x + nw + gap, y), (0.0, 0.5));
        self.taken.push(r);
    }

    fn pins(&mut self, m: &BoardMap, at: &dyn Fn(f64, f64) -> Point) {
        let (s, ink) = (self.d.s, Ink::Series(self.d.color(0)));
        let shown: Vec<(&MapPlace, Point)> = m.places.iter().map(|p| (p, at(p.lat, p.lon))).filter(|p| self.on_view(p.1)).collect();
        let (r, up) = (8.5 * s, 19.0 * s);
        self.taken.extend(shown.iter().map(|(_, p)| Rect::new(p.x - r, p.y - up - r, p.x + r, p.y)));
        // One path would leave holes where pins overlap; the lower ones stand in front.
        let mut order: Vec<Point> = shown.iter().map(|p| p.1).collect();
        order.sort_by(|a, b| a.y.total_cmp(&b.y));
        for p in order {
            let c = Point::new(p.x, p.y - up);
            let mut pin = BezPath::new();
            let k = r * 0.5523;
            pin.move_to(p);
            pin.curve_to((p.x - r * 0.35, p.y - up * 0.42), (c.x - r, c.y + r * 0.75), (c.x - r, c.y));
            pin.curve_to((c.x - r, c.y - k), (c.x - k, c.y - r), (c.x, c.y - r));
            pin.curve_to((c.x + k, c.y - r), (c.x + r, c.y - k), (c.x + r, c.y));
            pin.curve_to((c.x + r, c.y + r * 0.75), (p.x + r * 0.35, p.y - up * 0.42), (p.x, p.y));
            pin.close_path();
            self.d.parts.push(Part::Shape { path: pin, fill: Some((ink, 1.0)), stroke: Some(Pen { ink: Ink::Card, width: 1.5 * s, dash: false }) });
            let mut dot = BezPath::new();
            circle(&mut dot, c, 3.2 * s);
            self.d.fill(dot, Ink::Card, 1.0);
        }
        for (p, t) in shown {
            let mid = t.y - up;
            let spots = [
                (Point::new(t.x + r + 3.0 * s, mid), (0.0, 0.5)),
                (Point::new(t.x - r - 3.0 * s, mid), (1.0, 0.5)),
                (Point::new(t.x, mid - r - 3.0 * s), (0.5, 1.0)),
                (Point::new(t.x, t.y + 3.0 * s), (0.5, 0.0)),
                (Point::new(t.x + r + 3.0 * s, mid + 14.0 * s), (0.0, 0.5)),
                (Point::new(t.x - r - 3.0 * s, mid + 14.0 * s), (1.0, 0.5)),
            ];
            self.tag(p, &spots);
        }
    }

    fn bubbles(&mut self, m: &BoardMap, at: &dyn Fn(f64, f64) -> Point) {
        let (s, ink) = (self.d.s, Ink::Series(self.d.color(0)));
        let most = m.places.iter().filter_map(value).fold(0.0, |a: f64, v| a.max(v.abs()));
        // As large as the value is: twice the value, twice the area.
        let radius = |p: &MapPlace| if most > 0.0 { (value(p).map_or(0.0, f64::abs) / most).sqrt() * 32.0 * s } else { 0.0 }.max(4.0 * s);
        let mut shown: Vec<(&MapPlace, Point, f64)> =
            m.places.iter().map(|p| (p, at(p.lat, p.lon), radius(p))).filter(|p| self.on_view(p.1)).collect();
        shown.sort_by(|a, b| b.2.total_cmp(&a.2));
        for (_, c, r) in &shown {
            let mut path = BezPath::new();
            circle(&mut path, *c, *r);
            self.d.parts.push(Part::Shape { path, fill: Some((ink, 0.6)), stroke: Some(Pen { ink, width: 1.5 * s, dash: false }) });
        }
        let discs: Vec<Rect> = shown.iter().map(|(_, c, r)| Rect::from_center_size(*c, (r * 2.0, r * 2.0))).collect();
        for (p, c, r) in shown {
            let spots = [
                (c, (0.5, 0.5)),
                (Point::new(c.x + r + 3.0 * s, c.y), (0.0, 0.5)),
                (Point::new(c.x - r - 3.0 * s, c.y), (1.0, 0.5)),
                (Point::new(c.x, c.y - r - 3.0 * s), (0.5, 1.0)),
                (Point::new(c.x, c.y + r + 3.0 * s), (0.5, 0.0)),
            ];
            self.tag(p, if r > 24.0 * s { &spots } else { &spots[1..] });
        }
        // The map's own names keep clear of them.
        self.taken.extend(discs);
    }

    /// What the shades mean: the smallest value to the largest, in the bottom left corner.
    fn legend(&mut self, m: &BoardMap) {
        let Some((lo, hi)) = span(m).filter(|(lo, hi)| hi > lo) else { return };
        let said = |v: f64| m.places.iter().find(|p| value(p) == Some(v)).map(|p| p.value.clone()).unwrap_or_default();
        let (s, set) = (self.d.s, Type { size: 11.0 * self.d.s, bold: false, heading: false });
        let (lo, hi) = (said(lo), said(hi));
        let (a, b, step) = (self.d.width(&lo, set), self.d.width(&hi, set), 18.0 * s);
        let wide = a + b + step * SHADES as f64 + 28.0 * s;
        let r = Rect::new(self.view.x0 + 12.0 * s, self.view.y1 - 38.0 * s, self.view.x0 + 12.0 * s + wide, self.view.y1 - 12.0 * s);
        if r.x1 > self.view.x1 || r.y0 < self.view.y0 {
            return;
        }
        self.d.fill(pill(r, 6.0 * s), Ink::Card, 0.92);
        let y = r.center().y;
        self.d.text(lo, set, Ink::Text, Point::new(r.x0 + 8.0 * s, y), (0.0, 0.5));
        let x = r.x0 + 14.0 * s + a;
        for i in 0..SHADES {
            let x = x + step * i as f64;
            self.d.fill(Rect::new(x, y - 5.0 * s, x + step, y + 5.0 * s).to_path(0.1), Ink::Series(self.d.color(0)), strength(i));
        }
        self.d.text(hi, set, Ink::Text, Point::new(x + step * SHADES as f64 + 6.0 * s, y), (0.0, 0.5));
        self.taken.push(r);
    }
}

/// How strong shade `i` is.
pub(super) fn strength(i: usize) -> f32 {
    [0.2, 0.38, 0.56, 0.76, 1.0].get(i).copied().unwrap_or(1.0)
}
