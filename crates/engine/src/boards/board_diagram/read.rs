//! Diagrams written in Mermaid's text syntax, read into what [`super::boxes`] draws: flowcharts,
//! class, state and entity diagrams. What can't be drawn is refused with its line and the reason,
//! never left out in silence; colours written in a diagram are left to the board's theme, which
//! gives each class of boxes a colour of its own.

use std::collections::HashMap;

use super::boxes::{Boxes, Join, Line, Node, Shape, Tip};
use super::graph::Flow;

pub(super) type Read<T> = std::result::Result<T, String>;

/// A line of the source with its number.
pub(super) type Row<'a> = (usize, &'a str);

pub(super) fn wrong<T>(line: usize, what: impl std::fmt::Display) -> Read<T> {
    Err(format!("line {line}: {what}"))
}

/// Text as it is shown: without quotes and Markdown marks, `<br>` as a line break, `#quot;` and
/// `#35;` as what they stand for.
pub(super) fn clean(text: &str) -> String {
    let t = text.trim();
    let t = t.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(t).trim();
    let t = t.strip_prefix('`').and_then(|t| t.strip_suffix('`')).unwrap_or(t);
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(c) = rest.chars().next() {
        let lower: String = rest.chars().take(6).collect::<String>().to_ascii_lowercase();
        if lower.starts_with("<br") || lower.starts_with("\\n") {
            let end = if c == '\\' { 2 } else { rest.find('>').map_or(rest.len(), |i| i + 1) };
            out.push('\n');
            rest = rest.get(end..).unwrap_or_default();
        } else if c == '<' && tag(rest).is_some() {
            rest = tag(rest).and_then(|n| rest.get(n..)).unwrap_or_default();
        } else if let Some((said, n)) = entity(rest) {
            out.push(said);
            rest = rest.get(n..).unwrap_or_default();
        } else if rest.starts_with("**") || rest.starts_with("__") {
            rest = rest.get(2..).unwrap_or_default();
        } else {
            out.push(c);
            rest = rest.get(c.len_utf8()..).unwrap_or_default();
        }
    }
    out.split('\n').map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// How long the formatting tag `s` starts with is.
fn tag(s: &str) -> Option<usize> {
    let end = s.find('>')?;
    let name = s.get(1..end)?.trim_matches('/').split_whitespace().next()?;
    matches!(name.to_ascii_lowercase().as_str(), "b" | "i" | "u" | "em" | "strong" | "small" | "span" | "sub" | "sup" | "code").then_some(end + 1)
}

/// The character an entity (`#quot;`, `&amp;`, `#9829;`) stands for, and its length.
fn entity(s: &str) -> Option<(char, usize)> {
    let body = s.strip_prefix(['#', '&'])?;
    let end = body.find(';').filter(|e| (1..=8).contains(e))?;
    let name = body.get(..end)?;
    let c = match name {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "apos" => '\'',
        "nbsp" => ' ',
        n => char::from_u32(n.trim_start_matches('#').parse().ok()?).filter(|c| !c.is_control())?,
    };
    Some((c, end + 2))
}

pub(super) fn snippet(s: &str) -> String {
    let short: String = s.trim().chars().take(40).collect();
    if s.trim().chars().count() > 40 { format!("`{short}…`") } else { format!("`{short}`") }
}

/// Cuts `s` at the first `mark` outside quotes and brackets.
fn split_outside<'a>(s: &'a str, mark: &str) -> Option<(&'a str, &'a str)> {
    let (mut quoted, mut depth) = (false, 0_i32);
    for (i, c) in s.char_indices() {
        if !quoted && depth <= 0 && s[i..].starts_with(mark) {
            return Some((&s[..i], &s[i + mark.len()..]));
        }
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The first word of `s` and what comes after it.
pub(super) fn word(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    s.split_once(char::is_whitespace).map_or((s, ""), |(a, b)| (a, b.trim()))
}

/// Boxes by their id, made when first named.
#[derive(Default)]
struct Names {
    out: Boxes,
    at: HashMap<String, usize>,
    /// The groups open here, the innermost last.
    open: Vec<usize>,
    /// Colour classes in the order they are first used.
    classes: Vec<String>,
}

impl Names {
    fn node(&mut self, id: &str, shape: Shape) -> usize {
        if let Some(i) = self.at.get(id).copied() {
            // Named before its group was opened: it belongs where it is named inside one.
            if self.out.nodes[i].parent.is_none()
                && let Some(g) = self.open.last().copied()
                && g != i
                && !self.holds(i, g)
            {
                self.out.nodes[i].parent = Some(g);
            }
            return i;
        }
        let i = self.push(Node { title: id.to_string(), shape, ..Node::default() });
        self.at.insert(id.to_string(), i);
        i
    }

    fn push(&mut self, n: Node) -> usize {
        self.out.nodes.push(Node { parent: self.open.last().copied(), ..n });
        self.out.nodes.len() - 1
    }

    /// Whether group `g` is `inner`, or holds it.
    fn holds(&self, g: usize, inner: usize) -> bool {
        let mut at = Some(inner);
        for _ in 0..=self.out.nodes.len() {
            match at {
                Some(i) if i == g => return true,
                Some(i) => at = self.out.nodes[i].parent,
                None => return false,
            }
        }
        true
    }

    fn open(&mut self, id: &str, title: String) {
        let i = self.node(id, Shape::Rect);
        self.out.nodes[i].group = true;
        self.out.nodes[i].title = title;
        self.open.push(i);
    }

    fn class(&mut self, ids: &str, name: &str) {
        let name = name.trim().trim_end_matches(';');
        if name.is_empty() || name == "default" {
            return;
        }
        let color = self.classes.iter().position(|c| c == name).unwrap_or_else(|| {
            self.classes.push(name.to_string());
            self.classes.len() - 1
        });
        for id in ids.split(',').map(str::trim).filter(|i| !i.is_empty()) {
            let i = self.node(id, Shape::Rect);
            self.out.nodes[i].color = Some(color + 1);
        }
    }

    fn done(self, last: usize) -> Read<Boxes> {
        if !self.open.is_empty() {
            return wrong(last, "a group is opened and never closed");
        }
        if self.out.nodes.is_empty() {
            return wrong(last, "there is nothing in the diagram yet");
        }
        for l in &self.out.lines {
            if super::graph::nested(&self.out.blocks_only(), l.from, l.to) {
                let name = |i: usize| self.out.nodes[i].title.replace('\n', " ");
                return Err(format!("a line can't join `{}` and `{}`: one of them is inside the other", name(l.from), name(l.to)));
            }
        }
        Ok(self.out)
    }
}

/// Statements that only say how things are coloured or what a click does.
fn only_style(head: &str) -> bool {
    matches!(head, "classDef" | "style" | "linkStyle" | "click" | "accTitle:" | "accDescr:" | "accTitle" | "accDescr" | "link" | "links" | "callback")
}

// ---- Flowcharts ----

/// Brackets around a flowchart box's text, and the shape they mean. Longer ones first.
const BRACKETS: &[(&str, &[(&str, Shape)])] = &[
    ("(((", &[(")))", Shape::Ring)]),
    ("((", &[("))", Shape::Circle)]),
    ("([", &[("])", Shape::Stadium)]),
    ("[[", &[("]]", Shape::Subroutine)]),
    ("[(", &[(")]", Shape::Cylinder)]),
    ("[/", &[("/]", Shape::LeanRight), ("\\]", Shape::Trapezoid)]),
    ("[\\", &[("\\]", Shape::LeanLeft), ("/]", Shape::Funnel)]),
    ("{{", &[("}}", Shape::Hexagon)]),
    ("{", &[("}", Shape::Diamond)]),
    ("[", &[("]", Shape::Rect)]),
    ("(", &[(")", Shape::Round)]),
    (">", &[("]", Shape::Flag)]),
];

/// Names of shapes in `A@{ shape: … }`.
fn named_shape(name: &str) -> Shape {
    match name {
        "rounded" | "event" => Shape::Round,
        "stadium" | "pill" | "terminal" => Shape::Stadium,
        "circle" | "circ" | "sm-circ" | "start" => Shape::Circle,
        "dbl-circ" | "double-circle" | "stop" => Shape::Ring,
        "diam" | "diamond" | "decision" | "question" => Shape::Diamond,
        "hex" | "hexagon" | "prepare" => Shape::Hexagon,
        "cyl" | "cylinder" | "database" | "db" | "disk" | "das" => Shape::Cylinder,
        "fr-rect" | "subproc" | "subprocess" | "subroutine" | "framed-rectangle" => Shape::Subroutine,
        "lean-r" | "lean-right" | "in-out" => Shape::LeanRight,
        "lean-l" | "lean-left" | "out-in" => Shape::LeanLeft,
        "trap-b" | "trapezoid" | "priority" => Shape::Trapezoid,
        "trap-t" | "inv-trapezoid" | "manual" => Shape::Funnel,
        "odd" => Shape::Flag,
        "note" | "comment" | "notch-rect" | "card" | "doc" | "document" => Shape::Note,
        _ => Shape::Rect,
    }
}

/// How a link's text starts: how many bytes, its line, the arrow at its start, and whether it is
/// whole (a closed one can be followed by `|text|`, an open one by its text).
struct Opening {
    len: usize,
    line: Line,
    whole: bool,
}

/// The link at the start of `s`.
fn opening(s: &str) -> Option<Opening> {
    let b = s.as_bytes();
    let tip = |c: u8| match c {
        b'<' | b'>' => Some(Tip::Arrow),
        b'o' => Some(Tip::Circle),
        b'x' => Some(Tip::Cross),
        _ => None,
    };
    let start = b.first().copied().filter(|c| *c != b'>').and_then(tip).filter(|_| matches!(b.get(1), Some(b'-' | b'=')));
    let mut i = usize::from(start.is_some());
    let from = i;
    let mut join = Join::Solid;
    match b.get(i)? {
        b'~' if s.starts_with("~~~") => {
            let len = s.bytes().take_while(|c| *c == b'~').count();
            return Some(Opening { len, line: Line { join: Join::Hidden, ..Line::default() }, whole: true });
        }
        b'=' => {
            join = Join::Thick;
            i += b[i..].iter().take_while(|c| **c == b'=').count();
        }
        b'-' if b.get(i + 1) == Some(&b'.') => {
            join = Join::Dashed;
            i += 1;
            i += b[i..].iter().take_while(|c| **c == b'.').count();
            i += b[i..].iter().take_while(|c| **c == b'-').count();
        }
        b'-' => i += b[i..].iter().take_while(|c| **c == b'-').count(),
        _ => return None,
    }
    if i - from < 2 {
        return None;
    }
    // `--x` ends in a cross; `--xyz` is a line to `xyz`… written so by nobody: Mermaid takes the cross.
    let end = b.get(i).copied().and_then(tip).filter(|_| b.get(i) != Some(&b'<'));
    let long = i - from >= 3 && (join != Join::Dashed || b.get(i.wrapping_sub(1)) == Some(&b'-'));
    i += usize::from(end.is_some());
    let line = Line { start: start.unwrap_or_default(), end: end.unwrap_or_default(), join, ..Line::default() };
    Some(Opening { len: i, line, whole: end.is_some() || long })
}

/// The link at the start of `s` with its label, and what comes after it.
fn link(s: &str) -> Option<(Line, &str)> {
    let open = opening(s)?;
    let rest = &s[open.len..];
    if open.whole {
        let trimmed = rest.trim_start();
        if let Some((text, after)) = trimmed.strip_prefix('|').and_then(|r| r.split_once('|')) {
            return Some((Line { label: clean(text), ..open.line }, after));
        }
        return Some((open.line, rest));
    }
    // `-- text -->`: the text ends where a link of the same kind closes it.
    let mut quoted = false;
    for (i, c) in rest.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        if quoted || i == 0 || !matches!(c, '-' | '=' | '.') {
            continue;
        }
        let (tail, at) = if c == '.' { (format!("-{}", &rest[i..]), 1) } else { (rest[i..].to_string(), 0) };
        if let Some(close) = opening(&tail).filter(|c| c.line.join == open.line.join && (c.whole || at == 1)) {
            let line = Line { label: clean(&rest[..i]), start: open.line.start, end: close.line.end, join: open.line.join, ..Line::default() };
            return Some((line, &rest[i + close.len - at..]));
        }
    }
    None
}

/// The box `s` starts with, and what comes after it.
fn flow_node<'a>(names: &mut Names, (n, s): Row<'a>) -> Read<(usize, &'a str)> {
    let s = s.trim_start();
    // An id goes on to a space, a bracket or a link; a dash alone may be part of it.
    let stop = s.char_indices().find(|(i, c)| {
        c.is_whitespace()
            || "[](){}<>|&;@\"".contains(*c)
            || s[*i..].starts_with(":::")
            || (*i > 0 && matches!(c, '-' | '=' | '~') && opening(&s[*i..]).is_some())
    });
    let (id, mut rest) = s.split_at(stop.map_or(s.len(), |(i, _)| i));
    if id.is_empty() {
        return wrong(n, format!("expected a box at {}", if s.is_empty() { "the end of the line".to_string() } else { snippet(s) }));
    }
    let known = names.at.contains_key(id);
    let at = names.node(id, Shape::Rect);
    if let Some(body) = rest.strip_prefix("@{") {
        let Some((body, after)) = split_outside(body, "}") else { return wrong(n, "`@{` is never closed") };
        let mut left = body;
        while !left.trim().is_empty() {
            let (one, more) = split_outside(left, ",").unwrap_or((left, ""));
            left = more;
            match one.split_once(':').map(|(k, v)| (k.trim(), clean(v))) {
                Some(("shape", v)) => names.out.nodes[at].shape = named_shape(&v),
                Some(("label", v)) => names.out.nodes[at].title = v,
                _ => {}
            }
        }
        rest = after;
    } else if let Some((open, closes)) = BRACKETS.iter().find(|(open, _)| rest.starts_with(open)) {
        let body = &rest[open.len()..];
        let quoted = body.trim_start().starts_with('"');
        let from = if quoted { body.find('"').and_then(|a| body[a + 1..].find('"').map(|b| a + b + 2)).unwrap_or(0) } else { 0 };
        let found = closes.iter().filter_map(|(c, shape)| body[from..].find(c).map(|i| (from + i, c.len(), *shape))).min_by_key(|f| f.0);
        let Some((end, len, shape)) = found else { return wrong(n, format!("the text of `{id}` is never closed ({} expected)", closes[0].0)) };
        names.out.nodes[at].title = clean(&body[..end]);
        names.out.nodes[at].shape = shape;
        rest = &body[end + len..];
    } else if !known {
        names.out.nodes[at].title = clean(id);
    }
    if let Some(r) = rest.strip_prefix(":::") {
        let end = r.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).unwrap_or(r.len());
        names.class(id, &r[..end]);
        rest = &r[end..];
    }
    Ok((at, rest))
}

/// Boxes joined with `&`.
fn flow_nodes<'a>(names: &mut Names, (n, mut s): Row<'a>) -> Read<(Vec<usize>, &'a str)> {
    let mut all = Vec::new();
    loop {
        let (at, rest) = flow_node(names, (n, s))?;
        all.push(at);
        match rest.trim_start().strip_prefix('&') {
            Some(more) => s = more,
            None => return Ok((all, rest)),
        }
    }
}

fn flow_statement(names: &mut Names, (n, s): Row) -> Read<()> {
    let (head, rest) = word(s);
    match head {
        "subgraph" => {
            let (id, title) = match rest.find('[').filter(|_| rest.trim_end().ends_with(']')) {
                Some(i) => (rest[..i].trim(), clean(rest[i + 1..].trim_end().trim_end_matches(']'))),
                None => (rest, clean(rest)),
            };
            let unnamed = format!("subgraph {n}");
            names.open(if id.is_empty() { &unnamed } else { id.trim_matches('"') }, title);
            return Ok(());
        }
        "end" if rest.is_empty() => {
            return if names.open.pop().is_some() { Ok(()) } else { wrong(n, "`end` closes nothing") };
        }
        // Everything in a diagram flows the same way, so that lines between groups stay readable.
        "direction" => return Ok(()),
        "class" => {
            let (ids, class) = rest.rsplit_once(char::is_whitespace).unwrap_or((rest, ""));
            names.class(ids, class);
            return Ok(());
        }
        h if only_style(h) => return Ok(()),
        _ => {}
    }
    let (mut from, mut rest) = flow_nodes(names, (n, s))?;
    while !rest.trim().is_empty() {
        let at = rest.trim_start();
        // A link may have a name of its own: `A e1@--> B`.
        let at = at.split_once('@').filter(|(id, r)| !id.contains(char::is_whitespace) && opening(r).is_some()).map_or(at, |(_, r)| r);
        let Some((line, after)) = link(at) else { return wrong(n, format!("can't read {}", snippet(at))) };
        let (to, after) = flow_nodes(names, (n, after))?;
        for (a, b) in from.iter().flat_map(|a| to.iter().map(move |b| (*a, *b))) {
            names.out.lines.push(Line { from: a, to: b, ..line.clone() });
        }
        (from, rest) = (to, after);
    }
    Ok(())
}

pub(super) fn flowchart(head: &str, rows: &[Row]) -> Read<Boxes> {
    let mut names = Names::default();
    let (way, extra) = word(head.trim_end_matches(';'));
    names.out.flow = if way.is_empty() { Flow::Down } else { Flow::from_id(way).ok_or_else(|| format!("unknown direction {}", snippet(way)))? };
    let mut last = 1;
    let first = (1, extra);
    for (n, row) in std::iter::once(&first).chain(rows) {
        last = *n;
        let mut left = *row;
        while !left.trim().is_empty() {
            let (one, more) = split_outside(left, ";").unwrap_or((left, ""));
            if !one.trim().is_empty() {
                flow_statement(&mut names, (*n, one.trim()))?;
            }
            left = more;
        }
    }
    // Without colours of their own, boxes are coloured by what their shape says.
    if names.classes.is_empty() {
        for b in &mut names.out.nodes {
            b.color = Some(match b.shape {
                Shape::Diamond | Shape::Hexagon => 1,
                Shape::Cylinder | Shape::Subroutine => 2,
                Shape::Stadium | Shape::Circle | Shape::Ring => 3,
                _ => 0,
            });
        }
    }
    names.done(last)
}

// ---- Class diagrams ----

/// A type written with `~` for its brackets: `List~Order~`.
fn generic(s: &str) -> String {
    let mut open = false;
    s.chars()
        .map(|c| match c {
            '~' => {
                open = !open;
                if open { '<' } else { '>' }
            }
            c => c,
        })
        .collect()
}

/// The relation in a class diagram's line: the text before it, itself, the text after it.
fn relation(s: &str) -> Option<(&str, Line, &str)> {
    let mut quoted = false;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        if quoted || !(s[i..].starts_with("--") || s[i..].starts_with("..")) {
            continue;
        }
        let join = if c == '-' { Join::Solid } else { Join::Dashed };
        let (before, after) = (&s[..i], &s[i + 2..]);
        let (start, left) = [("<|", Tip::Triangle), ("<", Tip::Arrow), ("*", Tip::Diamond), ("()", Tip::Circle)]
            .into_iter()
            .find_map(|(t, tip)| before.strip_suffix(t).map(|b| (tip, b)))
            .or_else(|| before.strip_suffix('o').filter(|b| b.ends_with([' ', '"'])).map(|b| (Tip::Hollow, b)))
            .unwrap_or((Tip::None, before));
        let (end, right) = [("|>", Tip::Triangle), (">", Tip::Arrow), ("*", Tip::Diamond), ("()", Tip::Circle)]
            .into_iter()
            .find_map(|(t, tip)| after.strip_prefix(t).map(|b| (tip, b)))
            .or_else(|| after.strip_prefix('o').filter(|b| b.starts_with([' ', '"'])).map(|b| (Tip::Hollow, b)))
            .unwrap_or((Tip::None, after));
        return Some((left, Line { start, end, join, ..Line::default() }, right));
    }
    None
}

fn member(node: &mut Node, text: &str) {
    let text = text.trim();
    if let Some(note) = text.strip_prefix("<<").and_then(|t| t.strip_suffix(">>")) {
        node.kind = note.trim().to_string();
        return;
    }
    if text.is_empty() {
        return;
    }
    node.parts.resize_with(2, Vec::new);
    // Methods have brackets; `$` and `*` at the end only say static and abstract.
    let part = usize::from(text.contains('('));
    node.parts[part].push(vec![generic(text.trim_end_matches(['$', '*']))]);
}

fn class_name(names: &mut Names, (n, s): Row) -> Read<usize> {
    let s = s.trim();
    let (s, style) = s.split_once(":::").map_or((s, None), |(a, b)| (a.trim(), Some(b)));
    let (id, title) = match s.split_once('[') {
        Some((id, t)) => (id.trim(), Some(clean(t.trim_end().trim_end_matches(']')))),
        None => (s, None),
    };
    let id = id.trim_matches('`');
    if id.is_empty() || id.contains(char::is_whitespace) {
        return wrong(n, format!("can't read the class name {}", snippet(s)));
    }
    let plain = id.split('~').next().unwrap_or(id);
    let new = !names.at.contains_key(plain);
    let at = names.node(plain, Shape::Rect);
    if new {
        let node = &mut names.out.nodes[at];
        node.title = generic(id);
        node.parts.resize_with(1, Vec::new);
    }
    if let Some(t) = title {
        names.out.nodes[at].title = t;
    }
    if let Some(c) = style {
        names.class(plain, c);
    }
    Ok(at)
}

fn note(names: &mut Names, text: &str, on: Option<usize>) {
    let i = names.push(Node { title: clean(text), shape: Shape::Note, ..Node::default() });
    if let Some(on) = on {
        names.out.nodes[i].parent = names.out.nodes[on].parent;
        names.out.lines.push(Line { from: on, to: i, join: Join::Dashed, ..Line::default() });
    }
}

pub(super) fn class(rows: &[Row]) -> Read<Boxes> {
    let mut names = Names::default();
    let mut inside: Option<usize> = None;
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        let s = row.trim().trim_end_matches(';').trim();
        if let Some(c) = inside {
            match s.strip_suffix('}') {
                Some(end) => {
                    member(&mut names.out.nodes[c], end);
                    inside = None;
                }
                None => member(&mut names.out.nodes[c], s),
            }
            continue;
        }
        let (head, rest) = word(s);
        match head {
            "" => {}
            "direction" => names.out.flow = Flow::from_id(rest).ok_or_else(|| format!("line {n}: unknown direction {}", snippet(rest)))?,
            "namespace" => {
                let name = rest.trim_end_matches('{').trim();
                names.open(&format!("namespace {name}"), clean(name));
            }
            "}" => {
                if names.open.pop().is_none() {
                    return wrong(*n, "`}` closes nothing");
                }
            }
            "note" => match rest.strip_prefix("for ").map(word) {
                Some((id, text)) => {
                    let on = class_name(&mut names, (*n, id))?;
                    note(&mut names, text, Some(on));
                }
                None => note(&mut names, rest, None),
            },
            "class" => {
                let (name, body) = rest.split_once('{').map_or((rest, None), |(a, b)| (a, Some(b)));
                let at = class_name(&mut names, (*n, name))?;
                if let Some(body) = body {
                    match body.split_once('}') {
                        Some((members, _)) => member(&mut names.out.nodes[at], members),
                        None => {
                            member(&mut names.out.nodes[at], body);
                            inside = Some(at);
                        }
                    }
                }
            }
            "cssClass" => {
                let (ids, class) = rest.rsplit_once(char::is_whitespace).unwrap_or((rest, ""));
                names.class(ids.trim().trim_matches('"'), class);
            }
            h if only_style(h) => {}
            h if h.starts_with("<<") => {
                let Some((kind, id)) = s.split_once(">>") else { return wrong(*n, "`<<` is never closed") };
                let at = class_name(&mut names, (*n, id))?;
                names.out.nodes[at].kind = kind.trim_start_matches('<').trim().to_string();
            }
            _ => class_line(&mut names, (*n, s))?,
        }
    }
    if inside.is_some() {
        return wrong(last, "a class is opened with `{` and never closed");
    }
    names.done(last)
}

/// `A "1" --> "*" B : label`, `A : member`, or a class alone.
fn class_line(names: &mut Names, (n, s): Row) -> Read<()> {
    let (body, label) = split_outside(s, ":").filter(|(_, l)| !l.starts_with(':')).map_or((s, None), |(a, b)| (a, Some(b)));
    if let Some((left, line, right)) = relation(body) {
        let end = |s: &str, first: bool| {
            let s = s.trim();
            let cut =
                if first { s.strip_suffix('"').and_then(|t| t.rfind('"')) } else { s.strip_prefix('"').and_then(|t| t.find('"')).map(|i| i + 2) };
            match cut {
                Some(i) if first => (s[..i].to_string(), clean(&s[i..])),
                Some(i) => (s[i..].to_string(), clean(&s[..i])),
                None => (s.to_string(), String::new()),
            }
        };
        let ((a, start_note), (b, end_note)) = (end(left, true), end(right, false));
        let (from, to) = (class_name(names, (n, &a))?, class_name(names, (n, &b))?);
        names.out.lines.push(Line { from, to, label: clean(label.unwrap_or_default()), start_note, end_note, ..line });
        return Ok(());
    }
    let at = class_name(names, (n, body))?;
    if let Some(m) = label {
        member(&mut names.out.nodes[at], m);
    }
    Ok(())
}

// ---- State diagrams ----

/// A state, or where a group of them starts or ends (`[*]`).
fn state_name(names: &mut Names, (n, s): Row, start: bool) -> Read<usize> {
    let s = s.trim();
    let (s, style) = s.split_once(":::").map_or((s, None), |(a, b)| (a.trim(), Some(b)));
    if s.is_empty() || s.contains(char::is_whitespace) {
        return wrong(n, format!("can't read the state {}", snippet(s)));
    }
    if s == "[*]" {
        let id = format!("[*] {start} {:?}", names.open.last());
        let at = names.node(&id, if start { Shape::Start } else { Shape::End });
        names.out.nodes[at].title.clear();
        return Ok(at);
    }
    let at = names.node(s, Shape::Round);
    if let Some(c) = style {
        names.class(s, c);
    }
    Ok(at)
}

/// `state "Long name" as s`, `state s { … }`, `state s <<choice>>`.
fn state_head(names: &mut Names, (n, rest): Row) -> Read<()> {
    let (body, opens) = rest.trim().strip_suffix('{').map_or((rest.trim(), false), |b| (b.trim(), true));
    let (id, title) = match body.strip_prefix('"').and_then(|b| b.split_once('"')) {
        Some((title, after)) => (after.trim().strip_prefix("as ").unwrap_or(title).trim(), Some(clean(title))),
        None => (body, None),
    };
    let (id, kind) = id.split_once("<<").map_or((id, None), |(a, b)| (a.trim(), Some(b.trim_end_matches('>').trim())));
    let new = !names.at.contains_key(id);
    if opens {
        let title = title.unwrap_or_else(|| if new { id.to_string() } else { names.out.nodes[names.at[id]].title.clone() });
        names.open(id, title);
        return Ok(());
    }
    let at = state_name(names, (n, id), true)?;
    if let Some(t) = title {
        names.out.nodes[at].title = t;
    }
    match kind {
        Some("choice") => (names.out.nodes[at].shape, names.out.nodes[at].title) = (Shape::Choice, String::new()),
        Some("fork" | "join") => (names.out.nodes[at].shape, names.out.nodes[at].title) = (Shape::Bar, String::new()),
        _ => {}
    }
    Ok(())
}

pub(super) fn state(rows: &[Row]) -> Read<Boxes> {
    let mut names = Names::default();
    let mut last = 1;
    let mut noted: Option<(usize, Vec<String>)> = None;
    for (n, row) in rows {
        last = *n;
        let s = row.trim();
        if let Some((on, mut text)) = noted.take() {
            if s == "end note" {
                note(&mut names, &text.join("<br>"), Some(on));
            } else {
                text.push(s.to_string());
                noted = Some((on, text));
            }
            continue;
        }
        let (head, rest) = word(s);
        match head {
            "" | "hide" | "scale" => {}
            "direction" => {
                // Only the whole diagram's: groups flow as it does.
                if names.open.is_empty() {
                    names.out.flow = Flow::from_id(rest).ok_or_else(|| format!("line {n}: unknown direction {}", snippet(rest)))?;
                }
            }
            "--" => return wrong(*n, "states side by side (`--`) can't be drawn yet; use a composite state for each"),
            "}" => {
                if names.open.pop().is_none() {
                    return wrong(*n, "`}` closes nothing");
                }
            }
            "state" => state_head(&mut names, (*n, rest))?,
            "note" => {
                let (_, on) = rest.split_once(" of ").ok_or_else(|| format!("line {n}: a note says where it is: `note right of State`"))?;
                let (id, text) = on.split_once(':').map_or((on, None), |(a, b)| (a, Some(b)));
                let on = state_name(&mut names, (*n, id), true)?;
                match text {
                    Some(t) => note(&mut names, t, Some(on)),
                    None => noted = Some((on, Vec::new())),
                }
            }
            "class" => {
                let (ids, class) = rest.rsplit_once(char::is_whitespace).unwrap_or((rest, ""));
                names.class(ids, class);
            }
            h if only_style(h) => {}
            _ => state_line(&mut names, (*n, s))?,
        }
    }
    if noted.is_some() {
        return wrong(last, "a note is never closed with `end note`");
    }
    names.done(last)
}

fn state_line(names: &mut Names, (n, s): Row) -> Read<()> {
    if let Some((from, rest)) = s.split_once("-->") {
        let (to, label) = rest.split_once(" :").or_else(|| rest.split_once(": ")).unwrap_or((rest, ""));
        let (from, to) = (state_name(names, (n, from), true)?, state_name(names, (n, to), false)?);
        names.out.lines.push(Line { from, to, label: clean(label), end: Tip::Arrow, ..Line::default() });
        return Ok(());
    }
    let (id, text) = s.split_once(':').filter(|(_, t)| !t.starts_with(':')).map_or((s, None), |(a, b)| (a, Some(b)));
    let at = state_name(names, (n, id), true)?;
    if let Some(t) = text {
        let node = &mut names.out.nodes[at];
        // A second description goes under the first.
        node.title = if node.title == id.trim() { clean(t) } else { format!("{}\n{}", node.title, clean(t)) };
    }
    Ok(())
}

// ---- Entity diagrams ----

fn many(mark: &str) -> Option<Tip> {
    Some(match mark {
        "||" => Tip::One,
        "|o" | "o|" => Tip::ZeroOrOne,
        "}|" | "|{" => Tip::Many,
        "}o" | "o{" => Tip::ZeroOrMany,
        _ => return None,
    })
}

fn entity_name(names: &mut Names, (n, s): Row) -> Read<usize> {
    let s = s.trim();
    let (s, style) = s.split_once(":::").map_or((s, None), |(a, b)| (a.trim(), Some(b)));
    let (id, title) = match s.strip_suffix(']').and_then(|b| b.split_once('[')) {
        Some((id, t)) => (id.trim(), Some(clean(t))),
        None => (s, None),
    };
    let id = id.trim_matches('"');
    if id.is_empty() {
        return wrong(n, format!("can't read the entity {}", snippet(s)));
    }
    let at = names.node(id, Shape::Rect);
    let node = &mut names.out.nodes[at];
    node.parts.resize_with(1, Vec::new);
    if let Some(t) = title {
        node.title = t;
    }
    if let Some(c) = style {
        names.class(id, c);
    }
    Ok(at)
}

/// `CUSTOMER ||--o{ ORDER : places`: the text before the relation, itself, the text after.
fn entity_relation(s: &str) -> Option<(&str, Line, &str)> {
    ["--", ".."].into_iter().find_map(|mark| {
        let (left, right) = split_outside(s, mark)?;
        let start = left.get(left.len().checked_sub(2)?..).and_then(many)?;
        let end = right.get(..2).and_then(many)?;
        let join = if mark == "--" { Join::Solid } else { Join::Dashed };
        Some((&left[..left.len() - 2], Line { start, end, join, ..Line::default() }, &right[2..]))
    })
}

/// `type name PK, FK "comment"` as the cells of a row.
fn attribute(s: &str) -> Vec<String> {
    let (body, comment) = s.split_once('"').map_or((s, ""), |(a, b)| (a, b.trim_end_matches('"')));
    let (kind, rest) = word(body);
    let (name, keys) = word(rest);
    vec![name.to_string(), generic(kind), keys.trim().to_string(), clean(comment)]
}

pub(super) fn entities(rows: &[Row]) -> Read<Boxes> {
    let mut names = Names::default();
    let mut inside: Option<usize> = None;
    let mut last = 1;
    for (n, row) in rows {
        last = *n;
        let s = row.trim();
        let (head, rest) = word(s);
        if let Some(at) = inside {
            let (body, ends) = s.strip_suffix('}').map_or((s, false), |b| (b.trim(), true));
            if !body.is_empty() {
                names.out.nodes[at].parts[0].push(attribute(body));
            }
            if ends {
                inside = None;
            }
            continue;
        }
        if head.is_empty() || only_style(head) {
            continue;
        }
        if head == "direction" {
            names.out.flow = Flow::from_id(rest).ok_or_else(|| format!("line {n}: unknown direction {}", snippet(rest)))?;
            continue;
        }
        if head == "class" {
            let (ids, class) = rest.rsplit_once(char::is_whitespace).unwrap_or((rest, ""));
            names.class(ids, class);
            continue;
        }
        // The marks at a relation's ends are brackets too: its label is what comes after them.
        if let Some((a, line, rest)) = entity_relation(s) {
            let (b, label) = split_outside(rest, ":").filter(|(_, l)| !l.starts_with(':')).unwrap_or((rest, ""));
            let (from, to) = (entity_name(&mut names, (*n, a))?, entity_name(&mut names, (*n, b))?);
            names.out.lines.push(Line { from, to, label: clean(label), ..line });
        } else if let Some(name) = s.strip_suffix('{') {
            inside = Some(entity_name(&mut names, (*n, name))?);
        } else if let Some((name, body)) = s.strip_suffix('}').and_then(|b| b.split_once('{')) {
            let at = entity_name(&mut names, (*n, name))?;
            if !body.trim().is_empty() {
                names.out.nodes[at].parts[0].push(attribute(body));
            }
        } else if s.split_whitespace().count() == 1 || s.contains('[') {
            entity_name(&mut names, (*n, s))?;
        } else {
            return wrong(*n, format!("can't read {} (a relation is written like `A ||--o{{ B : has`)", snippet(s)));
        }
    }
    if inside.is_some() {
        return wrong(last, "an entity is opened with `{` and never closed");
    }
    names.done(last)
}
