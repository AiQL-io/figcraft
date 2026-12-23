//! Sequence diagrams: who takes part side by side, and what they say to each other from top to
//! bottom.

use std::collections::HashMap;

use figcraft_geom::{BezPath, Point, Rect, Vec2};

use super::boxes::{BOLD, SMALL, Tip, extent, lines, rounded, tip};
use super::read::{Read, Row, clean, snippet, word, wrong};
use crate::board_chart::draw::{COLORS, Draw, Ink, Pen, circle};

#[derive(Clone, Debug, Default)]
struct Part {
    title: String,
    person: bool,
}

#[derive(Clone, Debug)]
enum Event {
    Message {
        from: usize,
        to: usize,
        text: String,
        dashed: bool,
        start: Tip,
        end: Tip,
    },
    /// Over these, or beside the first (`-1` left, `1` right).
    Note {
        over: (usize, usize),
        side: i8,
        text: String,
    },
    On(usize),
    Off(usize),
    /// `alt`, `loop`… with what it says; `else`, `and`, `option`; and the end.
    Open {
        kind: String,
        text: String,
    },
    Next(String),
    Close,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Sequence {
    title: String,
    parts: Vec<Part>,
    /// Participants boxed together: the first and last, and the name.
    groups: Vec<(usize, usize, String)>,
    events: Vec<Event>,
    numbered: bool,
}

/// Arrows, longer ones first: dashed, and what is at each end.
const ARROWS: &[(&str, bool, Tip, Tip)] = &[
    ("<<-->>", true, Tip::Arrow, Tip::Arrow),
    ("<<->>", false, Tip::Arrow, Tip::Arrow),
    ("-->>", true, Tip::None, Tip::Arrow),
    ("->>", false, Tip::None, Tip::Arrow),
    ("--x", true, Tip::None, Tip::Cross),
    ("-x", false, Tip::None, Tip::Cross),
    ("--)", true, Tip::None, Tip::Arrow),
    ("-)", false, Tip::None, Tip::Arrow),
    ("-->", true, Tip::None, Tip::None),
    ("->", false, Tip::None, Tip::None),
];

#[derive(Default)]
struct Reader {
    out: Sequence,
    at: HashMap<String, usize>,
    /// What is open: a frame, or a box around participants.
    frames: usize,
    boxed: Option<(usize, String)>,
    active: Vec<usize>,
}

impl Reader {
    fn part(&mut self, (n, id): Row) -> Read<usize> {
        let id = id.trim();
        if id.is_empty() {
            return wrong(n, "a participant's name is missing");
        }
        Ok(*self.at.entry(id.to_string()).or_insert_with(|| {
            self.out.parts.push(Part { title: clean(id), person: false });
            self.active.push(0);
            self.out.parts.len() - 1
        }))
    }

    fn turn_off(&mut self, n: usize, part: usize) -> Read<()> {
        if self.active[part] == 0 {
            return wrong(n, format!("{} isn't active here", snippet(&self.out.parts[part].title)));
        }
        self.active[part] -= 1;
        self.out.events.push(Event::Off(part));
        Ok(())
    }

    fn message(&mut self, (n, s): Row) -> Read<()> {
        let (body, text) = s.split_once(':').unwrap_or((s, ""));
        // The arrow that starts first; of those, the longest.
        let found = ARROWS.iter().filter_map(|a| body.find(a.0).map(|i| (i, a))).min_by_key(|(i, a)| (*i, usize::MAX - a.0.len()));
        let Some((i, (mark, dashed, start, end))) = found else { return wrong(n, format!("can't read {}", snippet(s))) };
        let to = body[i + mark.len()..].trim();
        let (on, to) = to.strip_prefix('+').map_or((false, to), |t| (true, t));
        let (off, to) = to.strip_prefix('-').map_or((false, to), |t| (true, t));
        let (from, to) = (self.part((n, &body[..i]))?, self.part((n, to))?);
        self.out.events.push(Event::Message { from, to, text: clean(text), dashed: *dashed, start: *start, end: *end });
        if on {
            self.active[to] += 1;
            self.out.events.push(Event::On(to));
        }
        if off {
            self.turn_off(n, from)?;
        }
        Ok(())
    }

    fn note(&mut self, (n, rest): Row) -> Read<()> {
        let (place, text) = rest.split_once(':').ok_or_else(|| format!("line {n}: a note needs its text after `:`"))?;
        let lower = place.to_ascii_lowercase();
        let (side, who) = [("left of ", -1), ("right of ", 1), ("over ", 0)]
            .into_iter()
            .find_map(|(p, side)| lower.starts_with(p).then(|| (side, &place[p.len()..])))
            .ok_or_else(|| format!("line {n}: a note is `left of`, `right of` or `over` someone"))?;
        let mut over = Vec::new();
        for w in who.split(',') {
            over.push(self.part((n, w))?);
        }
        let ends = (over.iter().copied().min().unwrap_or(0), over.iter().copied().max().unwrap_or(0));
        self.out.events.push(Event::Note { over: ends, side, text: clean(text) });
        Ok(())
    }

    fn row(&mut self, (n, s): Row) -> Read<()> {
        let (head, rest) = word(s);
        match head.to_ascii_lowercase().as_str() {
            "participant" | "actor" | "create" | "destroy" if !s.contains("->") => {
                if head.eq_ignore_ascii_case("destroy") {
                    return Ok(());
                }
                let (head, rest) = if head.eq_ignore_ascii_case("create") { word(rest) } else { (head, rest) };
                let (id, name) = rest.split_once(" as ").map_or((rest, None), |(a, b)| (a, Some(b)));
                let id = id.split_once('@').map_or(id, |(a, _)| a);
                let at = self.part((n, id))?;
                self.out.parts[at].person = head.eq_ignore_ascii_case("actor");
                if let Some(name) = name {
                    self.out.parts[at].title = clean(name);
                }
            }
            "autonumber" => self.out.numbered = rest != "off",
            "title" | "title:" => self.out.title = clean(rest.trim_start_matches(':')),
            "activate" => {
                let at = self.part((n, rest))?;
                self.active[at] += 1;
                self.out.events.push(Event::On(at));
            }
            "deactivate" => {
                let at = self.part((n, rest))?;
                self.turn_off(n, at)?;
            }
            "note" => self.note((n, rest))?,
            "box" => {
                // Its colour is the theme's to give.
                let (first, after) = word(rest);
                let color = first.starts_with("rgb") || first.eq_ignore_ascii_case("transparent") || first.starts_with('#');
                let rest = if color { rest.rsplit_once(')').map_or(after, |(_, t)| t) } else { rest };
                self.boxed = Some((self.out.parts.len(), clean(rest)));
            }
            "alt" | "opt" | "loop" | "par" | "critical" | "break" | "rect" => {
                self.frames += 1;
                let text = if head == "rect" { String::new() } else { clean(rest) };
                self.out.events.push(Event::Open { kind: head.to_ascii_lowercase(), text });
            }
            "else" | "and" | "option" if self.frames > 0 => self.out.events.push(Event::Next(clean(rest))),
            "end" if rest.is_empty() => {
                if let Some((first, name)) = self.boxed.take() {
                    if self.out.parts.len() > first {
                        self.out.groups.push((first, self.out.parts.len() - 1, name));
                    }
                } else if self.frames > 0 {
                    self.frames -= 1;
                    self.out.events.push(Event::Close);
                } else {
                    return wrong(n, "`end` closes nothing");
                }
            }
            "acctitle:" | "accdescr:" | "link" | "links" => {}
            _ => self.message((n, s))?,
        }
        Ok(())
    }
}

pub(super) fn read(rows: &[Row]) -> Read<Sequence> {
    let mut r = Reader::default();
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        for one in row.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            r.row((*n, one))?;
        }
    }
    if r.frames > 0 || r.boxed.is_some() {
        return wrong(last, "a frame is opened and never closed with `end`");
    }
    if r.out.parts.is_empty() {
        return wrong(last, "there is nothing in the diagram yet");
    }
    Ok(r.out)
}

const HEAD_WRAP: f64 = 150.0;
const NOTE_WRAP: f64 = 180.0;
const NEAR: f64 = 120.0;

/// Who is active, and where along their line.
type Bars = Vec<(usize, Rect)>;

/// A frame open while drawing: where it starts, its kind, and who is in it.
struct Frame {
    top: f64,
    kind: String,
    text: String,
    span: (f64, f64),
    /// Where its parts are divided, and what each says.
    cuts: Vec<(f64, String)>,
}

impl Sequence {
    /// Where across each participant stands, and the room all of them take.
    fn columns(&self, d: &Draw) -> (Vec<f64>, f64) {
        let n = self.parts.len();
        let heads: Vec<f64> = self.parts.iter().map(|p| extent(d, &lines(d, &p.title, BOLD, HEAD_WRAP), BOLD).0 + 32.0).collect();
        let heads: Vec<f64> = heads.into_iter().map(|w| w.max(96.0)).collect();
        // What has to fit between two participants: (from, to, room).
        let mut needs: Vec<(usize, usize, f64)> = (1..n).map(|i| (i - 1, i, ((heads[i - 1] + heads[i]) / 2.0 + 24.0).max(NEAR))).collect();
        let (mut before, mut after) = (heads.first().map_or(0.0, |w| w / 2.0), heads.last().map_or(0.0, |w| w / 2.0));
        for e in &self.events {
            match e {
                Event::Message { from, to, text, .. } => {
                    let number = if self.numbered { 24.0 } else { 0.0 };
                    let wide = extent(d, &lines(d, text, SMALL, 240.0), SMALL).0 + 34.0 + number;
                    let (a, b) = (*from.min(to), *from.max(to));
                    if a < b {
                        needs.push((a, b, wide));
                    } else if a + 1 < n {
                        needs.push((a, a + 1, wide + 40.0));
                    } else {
                        after = after.max(wide + 40.0);
                    }
                }
                Event::Note { over, side, text } => {
                    let wide = extent(d, &lines(d, text, SMALL, NOTE_WRAP), SMALL).0 + 24.0;
                    match side {
                        -1 if over.0 == 0 => before = before.max(wide + 16.0),
                        -1 => needs.push((over.0 - 1, over.0, wide + 32.0)),
                        1 if over.0 + 1 == n => after = after.max(wide + 16.0),
                        1 => needs.push((over.0, over.0 + 1, wide + 32.0)),
                        _ if over.0 == over.1 => {
                            if over.0 > 0 {
                                needs.push((over.0 - 1, over.0, wide / 2.0 + 24.0));
                            } else {
                                before = before.max(wide / 2.0);
                            }
                            if over.0 + 1 < n {
                                needs.push((over.0, over.0 + 1, wide / 2.0 + 24.0));
                            } else {
                                after = after.max(wide / 2.0);
                            }
                        }
                        _ => needs.push((over.0, over.1, wide - 40.0)),
                    }
                }
                _ => {}
            }
        }
        let deep = self.nesting() as f64 * 10.0;
        let mut x = vec![before + 12.0 + deep; n];
        for i in 1..n {
            // As far on as every need that ends here asks.
            x[i] = needs.iter().filter(|q| q.1 == i).map(|q| x[q.0] + q.2).fold(x[i - 1] + NEAR, f64::max);
        }
        let wide = x.last().copied().unwrap_or(0.0) + after + 12.0 + deep;
        (x, wide)
    }

    fn nesting(&self) -> usize {
        let (mut now, mut most) = (0_usize, 0);
        for e in &self.events {
            match e {
                Event::Open { .. } => now += 1,
                Event::Close => now = now.saturating_sub(1),
                _ => {}
            }
            most = most.max(now);
        }
        most
    }

    pub fn draw(&self, d: &mut Draw) -> (f64, f64) {
        let (x, wide) = self.columns(d);
        let mut top = 0.0;
        if !self.title.is_empty() {
            let set = crate::board_chart::draw::Type { size: 18.0, bold: true, heading: true };
            d.text(self.title.clone(), set, Ink::Text, Point::new(wide / 2.0, 0.0), (0.5, 0.0));
            top += 36.0;
        }
        let boxed = if self.groups.is_empty() { 0.0 } else { 30.0 };
        let heads: Vec<Vec<String>> = self.parts.iter().map(|p| lines(d, &p.title, BOLD, HEAD_WRAP)).collect();
        let people = self.parts.iter().any(|p| p.person);
        let tall = heads.iter().map(|h| extent(d, h, BOLD).1).fold(0.0, f64::max) + 24.0 + if people { 18.0 } else { 0.0 };
        let start = top + boxed + tall;
        // What is said is drawn on a sheet of its own: the lifelines under it end where it does.
        let mut sheet = Draw { parts: Vec::new(), measure: d.measure, s: 1.0, first: d.first };
        let (bottom, bars, frames) = self.events(&mut sheet, &x, start + 18.0);
        let bottom = bottom + 14.0;
        for (i, (a, b, name)) in self.groups.iter().enumerate() {
            let half = |p: usize| (extent(d, &heads[p], BOLD).0 + 32.0).max(96.0) / 2.0 + 10.0;
            let r = Rect::new(x[*a] - half(*a), top, x[*b] + half(*b), bottom);
            d.fill(rounded(r, 10.0), Ink::Series(d.color(4 + i) % COLORS), 0.08);
            let name = d.fit(name, SMALL, r.width() - 16.0);
            d.text(name, SMALL, Ink::Weak, Point::new(r.center().x, top + 15.0), (0.5, 0.5));
        }
        let mut lives = BezPath::new();
        for at in &x {
            lives.move_to((*at, start));
            lives.line_to((*at, bottom));
        }
        d.pen(lives, Pen { ink: Ink::Edge, width: 1.5, dash: false });
        for (part, r) in bars {
            let color = d.color(part) % COLORS;
            d.fill(rounded(r, 3.0), Ink::Card, 1.0);
            d.fill(rounded(r, 3.0), Ink::Series(color), 0.35);
        }
        for r in frames {
            d.pen(rounded(r, 6.0), Pen { ink: Ink::Weak, width: 1.0, dash: false });
        }
        d.parts.append(&mut sheet.parts);
        for (i, p) in self.parts.iter().enumerate() {
            let (w, h) = extent(d, &heads[i], BOLD);
            let r = Rect::from_center_size((x[i], top + boxed + tall / 2.0), ((w + 32.0).max(96.0), tall));
            let color = d.color(i) % COLORS;
            d.fill(rounded(r, 8.0), Ink::Series(color), 1.0);
            let mut y = r.center().y - h / 2.0;
            if p.person {
                y += 9.0;
                let mut who = BezPath::new();
                circle(&mut who, Point::new(x[i], y - 15.0), 4.5);
                who.extend(shoulders(Point::new(x[i], y - 2.0)));
                d.fill(who, Ink::On(color), 1.0);
            }
            d.lines(heads[i].clone(), BOLD, Ink::On(color), Point::new(x[i], y), 0.5);
        }
        (wide, bottom)
    }

    /// Draws what happens from `y` down: where it ends, the bars of who is active, and the frames.
    fn events(&self, d: &mut Draw, x: &[f64], mut y: f64) -> (f64, Bars, Vec<Rect>) {
        let (mut bars, mut frames) = (Vec::new(), Vec::new());
        let mut active: Vec<Vec<f64>> = vec![Vec::new(); x.len()];
        let mut open: Vec<Frame> = Vec::new();
        let mut number = 0;
        let mut heard = y;
        for e in &self.events {
            match e {
                Event::Message { from, to, text, dashed, start, end } => {
                    number += 1;
                    let at = (*from, *to);
                    let half = |p: usize| if active[p].is_empty() { 0.0 } else { 5.0 };
                    let ends = (x[*from], x[*to], half(*from), half(*to));
                    let span = self.message(d, (at, ends), (text, *dashed, (*start, *end)), number, &mut y);
                    heard = y;
                    grow(&mut open, span);
                    y += 16.0;
                }
                Event::Note { over, side, text } => {
                    let said = lines(d, text, SMALL, NOTE_WRAP.max(x[over.1] - x[over.0]));
                    let (w, h) = extent(d, &said, SMALL);
                    let (w, h) = (w + 24.0, h + 16.0);
                    let r = match side {
                        -1 => Rect::new(x[over.0] - 12.0 - w, y, x[over.0] - 12.0, y + h),
                        1 => Rect::new(x[over.0] + 12.0, y, x[over.0] + 12.0 + w, y + h),
                        _ => {
                            let wide = w.max(x[over.1] - x[over.0] + if over.0 == over.1 { 0.0 } else { 40.0 });
                            Rect::from_center_size(((x[over.0] + x[over.1]) / 2.0, y + h / 2.0), (wide, h))
                        }
                    };
                    let color = d.color(3) % COLORS;
                    d.fill(rounded(r, 4.0), Ink::Card, 1.0);
                    d.fill(rounded(r, 4.0), Ink::Series(color), 0.2);
                    d.lines(said, SMALL, Ink::Text, Point::new(r.center().x, r.y0 + 8.0), 0.5);
                    grow(&mut open, (r.x0, r.x1));
                    y = r.y1 + 16.0;
                }
                Event::On(p) => active[*p].push(heard),
                Event::Off(p) => {
                    let Some(from) = active[*p].pop() else { continue };
                    bars.push((*p, bar(x[*p], active[*p].len(), from, heard.max(from + 12.0))));
                }
                Event::Open { kind, text } => {
                    y += 4.0;
                    open.push(Frame { top: y, kind: kind.clone(), text: text.clone(), span: (f64::MAX, f64::MIN), cuts: Vec::new() });
                    y += if kind == "rect" { 12.0 } else { 34.0 };
                }
                Event::Next(text) => {
                    if let Some(f) = open.last_mut() {
                        f.cuts.push((y, text.clone()));
                        y += 30.0;
                    }
                }
                Event::Close => {
                    let Some(f) = open.pop() else { continue };
                    let least = d.width(&f.text, SMALL) + d.width(&f.kind, BOLD) + 60.0;
                    let (a, b) = if f.span.0 > f.span.1 { (x[0] - 30.0, x[x.len() - 1] + 30.0) } else { (f.span.0 - 10.0, f.span.1 + 10.0) };
                    let r = Rect::new(a, f.top, b.max(a + least.min(x[x.len() - 1] - x[0] + 60.0)), y);
                    frame(d, &f, r);
                    frames.push(r);
                    grow(&mut open, (r.x0, r.x1));
                    y += 14.0;
                }
            }
        }
        for (p, starts) in active.iter().enumerate() {
            for (depth, from) in starts.iter().enumerate() {
                bars.push((p, bar(x[p], depth, *from, y)));
            }
        }
        bars.sort_by(|a, b| a.1.x0.total_cmp(&b.1.x0));
        (y, bars, frames)
    }

    /// One message at `y`, which goes on to its line: how far it reaches from side to side.
    fn message(
        &self,
        d: &mut Draw,
        ((from, to), (x0, x1, h0, h1)): ((usize, usize), (f64, f64, f64, f64)),
        (text, dash, (start, end)): (&str, bool, (Tip, Tip)),
        number: usize,
        y: &mut f64,
    ) -> (f64, f64) {
        let said = lines(d, text, SMALL, 240.0_f64.max((x1 - x0).abs() - 40.0));
        let (w, h) = extent(d, &said, SMALL);
        let mut path = BezPath::new();
        let pen = Pen { ink: Ink::Weak, width: 1.5, dash };
        let span;
        let (first, last);
        if from == to {
            let a = x0 + h0;
            let (top, tall) = (*y + 6.0, h.max(18.0) + 6.0);
            path.move_to((a, top));
            path.line_to((a + 30.0, top));
            path.line_to((a + 30.0, top + tall));
            path.line_to((a + if end == Tip::None { 0.0 } else { 10.0 }, top + tall));
            d.lines(said, SMALL, Ink::Text, Point::new(a + 38.0, top + (tall - h) / 2.0), 0.0);
            (first, last) = (Point::new(a, top), Point::new(a, top + tall));
            tip(d, end, last, Vec2::new(1.0, 0.0));
            span = (x0 - 20.0, a + 44.0 + w);
            *y = top + tall;
        } else {
            let way = (x1 - x0).signum();
            let (a, b) = (x0 + h0 * way, x1 - h1 * way);
            d.lines(said, SMALL, Ink::Text, Point::new((a + b) / 2.0, *y), 0.5);
            *y += h + 5.0;
            let stand = |t: Tip| if t == Tip::None { 0.0 } else { 10.0 };
            path.move_to((a + stand(start) * way, *y));
            path.line_to((b - stand(end) * way, *y));
            (first, last) = (Point::new(a, *y), Point::new(b, *y));
            tip(d, start, first, Vec2::new(way, 0.0));
            tip(d, end, last, Vec2::new(-way, 0.0));
            span = (x0.min(x1) - 20.0, x0.max(x1) + 20.0);
        }
        d.pen(path, pen);
        if self.numbered {
            let mut dot = BezPath::new();
            circle(&mut dot, first, 9.0);
            let color = d.color(from) % COLORS;
            d.fill(dot, Ink::Series(color), 1.0);
            let set = crate::board_chart::draw::Type { size: 10.0, ..BOLD };
            d.text(number.to_string(), set, Ink::On(color), first, (0.5, 0.5));
        }
        span
    }
}

fn grow(open: &mut [Frame], (a, b): (f64, f64)) {
    if let Some(f) = open.last_mut() {
        f.span = (f.span.0.min(a), f.span.1.max(b));
    }
}

fn bar(x: f64, depth: usize, from: f64, to: f64) -> Rect {
    Rect::new(x - 5.0, from, x + 5.0, to) + Vec2::new(depth as f64 * 4.0, 0.0)
}

fn shoulders(at: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((at.x - 8.0, at.y));
    p.curve_to((at.x - 8.0, at.y - 10.0), (at.x + 8.0, at.y - 10.0), (at.x + 8.0, at.y));
    p.close_path();
    p
}

/// A frame's name in its corner, what it says, and its parts' borders.
fn frame(d: &mut Draw, f: &Frame, r: Rect) {
    let mut rules = BezPath::new();
    for (y, _) in &f.cuts {
        rules.move_to((r.x0, *y));
        rules.line_to((r.x1, *y));
    }
    d.pen(rules, Pen { ink: Ink::Weak, width: 1.0, dash: true });
    if f.kind != "rect" {
        let set = crate::board_chart::draw::Type { size: 12.0, ..BOLD };
        let w = d.width(&f.kind, set) + 18.0;
        d.fill(rounded(Rect::new(r.x0, r.y0, r.x0 + w, r.y0 + 22.0), 6.0), Ink::Weak, 0.2);
        d.text(f.kind.clone(), set, Ink::Text, Point::new(r.x0 + 9.0, r.y0 + 11.0), (0.0, 0.5));
        let said = d.fit(&f.text, SMALL, r.width() - w - 16.0);
        d.text(said, SMALL, Ink::Text, Point::new(r.x0 + w + 8.0, r.y0 + 11.0), (0.0, 0.5));
    }
    for (y, text) in &f.cuts {
        let said = d.fit(text, SMALL, r.width() - 20.0);
        d.text(said, SMALL, Ink::Text, Point::new(r.x0 + 10.0, y + 12.0), (0.0, 0.5));
    }
}
