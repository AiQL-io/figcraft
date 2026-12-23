//! Charts and figures on a board: a card ([`BoardItem::Chart`]) holding a small table and how to
//! show it. [`settle`] draws it in the normalize pass as ordinary layers (shapes painted alike are
//! one vector, each text a text layer), so an edit of the table, a resize, a theme, undo and an
//! edit from a live session all end in the same drawing, and every exporter knows how to draw it.
//! The drawing belongs to the chart: what is changed or added in it by hand is put right again.

use std::collections::BTreeSet;
use std::mem::discriminant;

use figcraft_color::{Color, Paint};
use figcraft_doc::{
    BOARD_COLORS, BoardItem, CHART_MAX_CELL, CHART_MAX_COLUMNS, CHART_MAX_ROWS, Chart, ChartKind, Document, FileKind, Node, NodeId, NodeKind, Sizing,
    StrokeAlign, StrokeCap, StrokeJoin, TABLE_GRID, TextAutoResize, TextData, VariableValue, VectorNetwork,
};
use figcraft_geom::kurbo::PathEl;
use figcraft_geom::{Affine, BezPath, Point, Rect};
use serde_json::{Value, json};

use crate::board::{coord, parent_of, require};
use crate::board_theme::{Look, Slot};
use crate::cmd::CommandSpec;
use crate::params::{boolean, get, id, num, string};
use crate::{Result, Session, bad, spec};

pub(crate) mod draw;
use draw::{Ink, Part, Type, draw};

/// How large a chart may be made.
const SIZE: std::ops::RangeInclusive<f64> = 80.0..=10_000.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "board.chart",
            "Chart",
            "{kind? (column|bar|line|area|pie|donut|scatter|number|progress|ring|timeline|steps|compare; default column), cells? ([[text or number…]…] row by row: the first row names the columns, the first cell of each other row names it, the rest are its values as they should be written, \"$1.2M\" or \"45%\"; at most 200 rows × 9 columns; default an example), title?, stacked? (column, bar, area), labels? (values on the marks; default where they fit), legend? (default with several series), color? (the first series' colour: a board colour or 0–7), source? (where the app around the editor got the table), x?, y? (its top-left in the parent; default the free place nearest the middle of the view), width?, height?, parent?, edit? (open its data; default false)} → {id, kind}  pie and donut show the first column of values, a slice per row. scatter takes the first column as numbers along the x axis. number shows each row's value in large type with its name and a note from the next column. progress and ring fill to each row's value out of the next column's, or of 100. timeline takes a row per moment: when, what, a note. steps takes a row per step: its name, what happens. compare makes a card of each column with a line for each row (leave row names empty for a plain list)",
            true,
            chart_cmd
        ),
        spec!(
            "board.chartEdit",
            "Edit chart",
            "{id? (default the selected chart), kind?, cells?, title?, stacked?, labels?, legend? (null for either: where it helps), color?, source? (where the app around the editor got the table)} → {id, kind}  changes only what is given",
            true,
            edit_cmd
        ),
        spec!(
            "board.chartData",
            "Chart data",
            "{id? (default the selected chart)} → {id, kind, title, cells, stacked, labels, legend, color, source}",
            false,
            data_cmd
        ),
        spec!(
            "board.charts",
            "List charts",
            "{} → {charts: [{id, kind, title, source}]}  the charts and figures on the active page, from the top left",
            false,
            list_cmd
        ),
    ]
}

/// A new chart's table: an example that says what goes where.
pub fn example(kind: ChartKind) -> Vec<Vec<String>> {
    let rows: &[&[&str]] = match kind {
        ChartKind::Column => &[&["", "Sales"], &["Q1", "42"], &["Q2", "58"], &["Q3", "51"], &["Q4", "74"]],
        ChartKind::Bar => &[&["", "Votes"], &["Search", "64"], &["Friends", "41"], &["Events", "28"], &["Ads", "17"]],
        ChartKind::Line | ChartKind::Area => &[
            &["", "This year", "Last year"],
            &["Jan", "24", "18"],
            &["Feb", "31", "22"],
            &["Mar", "28", "25"],
            &["Apr", "42", "27"],
            &["May", "49", "33"],
            &["Jun", "58", "36"],
        ],
        ChartKind::Pie | ChartKind::Donut => &[&["", "Share"], &["Product", "45"], &["Services", "30"], &["Support", "15"], &["Other", "10"]],
        ChartKind::Scatter => &[&["Price", "Rating"], &["12", "3.4"], &["18", "3.9"], &["25", "3.7"], &["31", "4.4"], &["38", "4.2"], &["45", "4.8"]],
        ChartKind::Number => &[&["", "Value", "Note"], &["Active customers", "1,284", "+12% this month"]],
        ChartKind::Progress => &[&["", "Done"], &["Research", "90%"], &["Design", "65%"], &["Launch", "30%"]],
        ChartKind::Ring => &[&["", "Done"], &["Budget", "72%"], &["Hiring", "45%"], &["Goals", "88%"]],
        ChartKind::Timeline => &[
            &["When", "What", "Note"],
            &["January", "Kickoff", "The team and the plan"],
            &["March", "First version", "Tried by ten customers"],
            &["June", "Launch", "Open to everyone"],
            &["September", "Review", "What we learned"],
        ],
        ChartKind::Steps => &[
            &["Step", "What happens"],
            &["Discover", "Talk to people and find the problem"],
            &["Design", "Sketch answers and pick one"],
            &["Build", "Make it small and working"],
            &["Learn", "Measure and decide what is next"],
        ],
        ChartKind::Compare => &[
            &["", "Option A", "Option B"],
            &["Price", "$20 a month", "$35 a month"],
            &["Setup", "One day", "Two weeks"],
            &["Support", "Email", "Phone and email"],
        ],
    };
    rows.iter().map(|r| r.iter().map(ToString::to_string).collect()).collect()
}

/// A board with nothing on it but a chart of `kind` with its example, for a picture of the kind.
pub fn preview(kind: ChartKind) -> Option<(Document, NodeId)> {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).ok()?;
    let made = s.execute("board.chart", &json!({"kind": kind.id(), "x": 0, "y": 0})).ok()?;
    Some((s.doc().ok()?.clone(), id(&made, "id")?))
}

/// The chart layer `id` is.
pub fn chart_of(doc: &Document, id: NodeId) -> Option<&Chart> {
    match doc.node(id)?.board.as_ref()? {
        BoardItem::Chart(c) => Some(c),
        _ => None,
    }
}

/// Whether `item` is drawn here from what it keeps.
fn is_drawing(item: &BoardItem) -> bool {
    matches!(item, BoardItem::Chart(_) | BoardItem::Diagram(_) | BoardItem::Map(_))
}

/// The chart or diagram `id` is or is part of.
fn drawing(doc: &Document, id: NodeId) -> Option<NodeId> {
    std::iter::once(id).chain(doc.ancestors(id)).find(|i| doc.node(*i).and_then(|n| n.board.as_ref()).is_some_and(is_drawing))
}

/// Space left around what is placed on a board by itself.
const APART: f64 = 40.0;

/// Where something `w` × `h` goes in `parent` when nobody says: the free place nearest the middle
/// of the view, so it never covers what is there.
pub(crate) fn free_spot(s: &Session, parent: NodeId, (w, h): (f64, f64)) -> Result<Point> {
    let ds = s.ds()?;
    let middle = ds.doc.world_transform(parent).inverse() * Point::new(ds.view.cx, ds.view.cy);
    let into = ds.doc.world_transform(parent).inverse();
    let taken: Vec<Rect> = ds
        .doc
        .node(parent)
        .map(|n| n.children.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|c| ds.doc.node(**c).is_some_and(|n| n.visible))
        .filter_map(|c| ds.doc.world_bounds(*c))
        .map(|b| into.transform_rect_bbox(b).inflate(APART - 0.5, APART - 0.5))
        .collect();
    let at = |x: f64, y: f64| Rect::new(x, y, x + w, y + h);
    let free = |r: Rect| taken.iter().all(|t| t.x1 <= r.x0 || r.x1 <= t.x0 || t.y1 <= r.y0 || r.y1 <= t.y0);
    let (x, y) = (middle.x - w / 2.0, middle.y - h / 2.0);
    if free(at(x, y)) {
        return Ok(Point::new(x, y));
    }
    // The nearest free place touches something on one side, or on two.
    let mut xs = vec![x];
    let mut ys = vec![y];
    for t in &taken {
        xs.extend([t.x0 - w, t.x1]);
        ys.extend([t.y0 - h, t.y1]);
    }
    let far = |p: &Point| (p.x - x).hypot(p.y - y);
    // A full board has too many to try; beside everything is always free.
    if taken.len() <= 150 {
        let all = xs.iter().flat_map(|x| ys.iter().map(|y| Point::new(*x, *y)));
        if let Some(p) = all.filter(|p| free(at(p.x, p.y))).min_by(|a, b| far(a).total_cmp(&far(b))) {
            return Ok(p);
        }
    }
    Ok(Point::new(taken.iter().map(|t| t.x1).fold(x, f64::max), y))
}

/// What `f` finds with texts as wide as page `page` of `doc` sets them.
pub(crate) fn measured<T>(doc: &Document, page: NodeId, f: impl FnOnce(draw::Measure) -> T) -> T {
    let look = Look::of(doc, page);
    f(&|text: &str, set: Type| figcraft_text::layout_cached(&lettering(&look, text, set), None, None).width)
}

/// The chart `id` is or is part of.
pub fn owner(doc: &Document, id: NodeId) -> Option<NodeId> {
    std::iter::once(id).chain(doc.ancestors(id)).find(|i| chart_of(doc, *i).is_some())
}

/// The chart colours as the active page shows them.
pub fn colors(s: &Session) -> [Color; draw::COLORS] {
    let look = s.page().ok().and_then(|p| Some(Look::of(s.doc().ok()?, p)));
    std::array::from_fn(|i| look.as_ref().map_or(Color::BLACK, |l| l.color(Slot::Chart(i))))
}

/// The chart colours in the order of the board's swatches, each where the board colour it goes by is.
pub fn swatches(s: &Session) -> [Color; draw::COLORS] {
    let (colors, themed) = (colors(s), themed(s));
    let at = |i: usize| if themed { i } else { crate::board_theme::CHART_COLORS.iter().position(|(b, _)| *b == i).unwrap_or(i) };
    std::array::from_fn(|i| colors.get(at(i)).copied().unwrap_or(Color::BLACK))
}

fn themed(s: &Session) -> bool {
    s.page().ok().and_then(|p| crate::board_theme::current(s.doc().ok()?, p)).is_some()
}

/// The chart colour a board colour stands for: the board's swatches name chart colours too.
pub(crate) fn color_index(s: &Session, c: Color) -> Option<u8> {
    let same = |a: Color| a.with_alpha(1.0).to_rgba8() == c.with_alpha(1.0).to_rgba8();
    let i = crate::board_theme::swatches(s).iter().position(|b| same(*b)).or_else(|| BOARD_COLORS.iter().position(|(_, b)| same(*b)))?;
    // Without a theme chart colours have an order of their own.
    let i = if themed(s) { i } else { crate::board_theme::CHART_COLORS.iter().position(|(b, _)| *b == i)? };
    u8::try_from(i).ok()
}

/// The fields of `p` put into `c`.
fn change(cmd: &str, s: &Session, p: &Value, c: &mut Chart) -> Result<()> {
    let given = |key: &str| get(p, key).filter(|v| !v.is_null());
    if let Some(k) = given("kind") {
        let known: Vec<&str> = ChartKind::ALL.iter().map(|k| k.id()).collect();
        c.kind = k.as_str().and_then(ChartKind::from_id).ok_or_else(|| bad(cmd, format!("unknown kind {k} ({})", known.join("|"))))?;
    }
    if let Some(t) = given("title") {
        c.title = t.as_str().ok_or_else(|| bad(cmd, "`title` is text"))?.to_string();
    }
    if let Some(t) = given("source") {
        c.source = t.as_str().ok_or_else(|| bad(cmd, "`source` is text"))?.to_string();
    }
    if let Some(v) = given("cells") {
        c.cells = cells_of(v).ok_or_else(|| bad(cmd, "`cells` is a list of rows, each a list of texts or numbers"))?;
        let (rows, columns) = (c.cells.len(), c.cells.iter().map(Vec::len).max().unwrap_or(0));
        if rows < 2 || columns < 2 {
            return Err(bad(cmd, "`cells` needs a row of column names and at least one row with a name and a value"));
        }
        if rows > CHART_MAX_ROWS + 1 || columns > CHART_MAX_COLUMNS {
            return Err(bad(
                cmd,
                format!("a chart holds at most {CHART_MAX_ROWS} rows and {CHART_MAX_COLUMNS} columns, not {} × {columns}", rows - 1),
            ));
        }
        if c.cells.iter().flatten().any(|t| t.chars().count() > CHART_MAX_CELL) {
            return Err(bad(cmd, format!("a cell holds at most {CHART_MAX_CELL} characters")));
        }
    }
    let flag = |key: &str| match given(key) {
        None => Ok(None),
        Some(_) => boolean(p, key).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is true or false"))),
    };
    if let Some(v) = flag("stacked")? {
        c.stacked = v;
    }
    // `null` is a value here: where it helps.
    if p.get("labels").is_some() {
        c.labels = flag("labels")?;
    }
    if p.get("legend").is_some() {
        c.legend = flag("legend")?;
    }
    if given("color").is_some() {
        let index = num(p, "color").filter(|v| v.fract() == 0.0 && (0.0..draw::COLORS as f64).contains(v)).map(|v| v as u8);
        let named = || string(p, "color").and_then(|c| figcraft_doc::board_color(&c)).and_then(|c| color_index(s, c));
        c.color = index.or_else(named).ok_or_else(|| bad(cmd, "`color` is a board colour or a number from 0 to 7"))?;
    }
    Ok(())
}

fn cells_of(v: &Value) -> Option<Vec<Vec<String>>> {
    let cell = |v: &Value| match v {
        Value::String(t) => Some(t.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Null => Some(String::new()),
        _ => None,
    };
    v.as_array()?.iter().map(|r| r.as_array()?.iter().map(cell).collect()).collect()
}

/// Cells copied from a spreadsheet, to go into a chart's table: a row per line, a tab between cells,
/// a cell holding a tab, a line break or a quote quoted. `None` for a text that is one cell.
pub fn pasted_cells(text: &str) -> Option<Vec<Vec<String>>> {
    let text = text.strip_suffix('\n').map_or(text, |t| t.strip_suffix('\r').unwrap_or(t));
    if !text.contains(['\t', '\n', '\r']) {
        return None;
    }
    let (mut rows, mut cell, mut quoted) = (vec![Vec::new()], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.next_if_eq(&'"').is_none() => quoted = false,
            '"' if !quoted && cell.is_empty() => quoted = true,
            '\t' | '\n' | '\r' if !quoted => {
                if let Some(row) = rows.last_mut() {
                    row.push(std::mem::take(&mut cell));
                }
                if c != '\t' {
                    chars.next_if(|n| c == '\r' && *n == '\n');
                    if rows.len() > CHART_MAX_ROWS {
                        return Some(rows);
                    }
                    rows.push(Vec::new());
                }
            }
            c => cell.push(c),
        }
    }
    if let Some(row) = rows.last_mut() {
        row.push(cell);
    }
    Some(rows)
}

fn chart_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.chart";
    require(s, cmd)?;
    let parent = parent_of(cmd, s, p)?;
    let mut chart = Chart::default();
    change(cmd, s, p, &mut chart)?;
    if chart.cells.is_empty() {
        chart.cells = example(chart.kind);
    }
    let chart = chart.tidied();
    let size = |key: &str, default: f64| match get(p, key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => {
            num(p, key).filter(|v| SIZE.contains(v)).ok_or_else(|| bad(cmd, format!("`{key}` is a size from {} to {}", SIZE.start(), SIZE.end())))
        }
    };
    let (dw, dh) = draw::base(chart.kind);
    let (w, h) = (size("width", dw)?, size("height", dh)?);
    let spot = free_spot(s, parent, (w, h))?;
    let (x, y) = (coord(cmd, p, "x", spot.x)?, coord(cmd, p, "y", spot.y)?);
    let kind = chart.kind;
    let doc = s.doc_mut()?;
    let id = doc.alloc_id();
    let mut n = Node::new(id, NodeKind::Frame, kind.label(), w, h);
    n.transform = Affine::translate((x, y));
    n.fills = vec![Paint::solid(Color::WHITE)];
    n.strokes = vec![Paint::solid(TABLE_GRID)];
    n.stroke.weight = 1.0;
    n.stroke.align = StrokeAlign::Inside;
    n.corners.radii = [8.0; 4];
    n.clip = false;
    n.board = Some(BoardItem::Chart(chart));
    doc.insert(n, parent, None)?;
    s.set_selection(vec![id]);
    if boolean(p, "edit") == Some(true) {
        s.request_ui("board.chartEditor", json!({"id": id}));
    }
    Ok(json!({"id": id, "kind": kind.id()}))
}

/// The chart `p` names, or the selected one.
fn target(cmd: &str, s: &Session, p: &Value) -> Result<NodeId> {
    let doc = s.doc()?;
    let at = id(p, "id").or_else(|| s.selection().first().copied());
    at.and_then(|i| owner(doc, i)).ok_or_else(|| bad(cmd, "select a chart"))
}

fn edit_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.chartEdit";
    require(s, cmd)?;
    let id = target(cmd, s, p)?;
    let Some(now) = chart_of(s.doc()?, id).cloned() else { return Err(bad(cmd, "select a chart")) };
    let mut chart = now.clone();
    change(cmd, s, p, &mut chart)?;
    let chart = chart.tidied();
    let kind = chart.kind;
    if chart != now {
        let n = s.doc_mut()?.get_mut(id)?;
        // A name nobody changed says what it is.
        if n.name == now.kind.label() {
            n.name = kind.label().into();
        }
        n.board = Some(BoardItem::Chart(chart));
    }
    Ok(json!({"id": id, "kind": kind.id()}))
}

fn data_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target("board.chartData", s, p)?;
    let c = chart_of(s.doc()?, id).cloned().unwrap_or_default();
    Ok(json!({
        "id": id, "kind": c.kind.id(), "title": c.title, "cells": c.cells, "stacked": c.stacked, "labels": c.labels, "legend": c.legend, "color": c.color, "source": c.source,
    }))
}

fn list_cmd(s: &mut Session, _: &Value) -> Result<Value> {
    let (page, doc) = (s.page()?, s.doc()?);
    let mut found: Vec<(NodeId, Point)> = all(doc)
        .into_iter()
        .filter(|id| doc.ancestors(*id).contains(&page))
        .map(|id| (id, doc.world_bounds(id).map_or(Point::ZERO, |b| Point::new(b.x0, b.y0))))
        .collect();
    found.sort_by(|(_, a), (_, b)| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let charts = found.into_iter().filter_map(|(id, _)| {
        let c = chart_of(doc, id)?;
        Some(json!({"id": id, "kind": c.kind.id(), "title": c.title, "source": c.source}))
    });
    Ok(json!({"charts": charts.collect::<Vec<_>>()}))
}

/// Draw the charts and diagrams among the layers `touched` (or holding one of them) again. A chart already
/// drawn so is not written to.
pub(crate) fn settle(doc: &mut Document, before: &Document, touched: &BTreeSet<NodeId>) {
    if doc.kind != FileKind::Board {
        return;
    }
    let of = |id: NodeId| {
        // A layer taken out of a chart is looked for where it was.
        let at = if doc.contains(id) { id } else { before.node(id)?.parent? };
        drawing(doc, at).filter(|c| !doc.ancestors(*c).iter().any(|a| doc.node(*a).is_some_and(|n| matches!(n.kind, NodeKind::Instance { .. }))))
    };
    let charts: BTreeSet<NodeId> = touched.iter().filter_map(|id| of(*id)).collect();
    for id in charts {
        redraw(doc, id);
    }
}

/// Every chart and diagram of `doc`: a theme changes their fonts, and with them where everything goes.
pub(crate) fn all(doc: &Document) -> Vec<NodeId> {
    doc.nodes().filter(|n| n.board.as_ref().is_some_and(is_drawing)).map(|n| n.id).collect()
}

/// Hundredths are as fine as a drawing gets, so it comes out the same on every machine.
fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn rounded(path: &BezPath) -> BezPath {
    let p = |p: Point| Point::new(round(p.x), round(p.y));
    path.elements()
        .iter()
        .map(|e| match *e {
            PathEl::MoveTo(a) => PathEl::MoveTo(p(a)),
            PathEl::LineTo(a) => PathEl::LineTo(p(a)),
            PathEl::QuadTo(a, b) => PathEl::QuadTo(p(a), p(b)),
            PathEl::CurveTo(a, b, c) => PathEl::CurveTo(p(a), p(b), p(c)),
            PathEl::ClosePath => PathEl::ClosePath,
        })
        .collect()
}

pub(crate) fn slot(ink: Ink) -> Slot {
    match ink {
        Ink::Text => Slot::Text,
        Ink::Weak => Slot::Weak,
        Ink::Edge => Slot::Edge,
        Ink::Card => Slot::Card,
        Ink::Series(i) => Slot::Chart(i),
        Ink::On(i) => Slot::OnChart(i),
    }
}

/// The text `text` set as `set`, in the look's fonts.
fn lettering(look: &Look, text: &str, set: Type) -> TextData {
    let font = if set.heading { Slot::Heading } else { Slot::Body };
    let mut td = TextData { characters: text.to_string(), auto_resize: TextAutoResize::WidthAndHeight, ..TextData::default() };
    if let VariableValue::String(family) = look.value(font) {
        td.style.font_family = family;
    }
    td.style.font_size = round(set.size.max(1.0));
    if set.bold {
        td.style.font_style = "Bold".into();
    }
    td
}

fn paint(n: &mut Node, look: &Look, ink: Ink, alpha: f32, fills: bool) {
    paint_slot(n, look, slot(ink), alpha, fills);
}

pub(crate) fn paint_slot(n: &mut Node, look: &Look, slot: Slot, alpha: f32, fills: bool) {
    let mut paint = Paint::solid(look.color(slot));
    // Its own opacity, which a theme's colour leaves as it is.
    paint.opacity *= alpha;
    let (list, key) = if fills { (&mut n.fills, "fills/0/color") } else { (&mut n.strokes, "strokes/0/color") };
    *list = vec![paint];
    if let Some(id) = look.binding(slot) {
        n.bound.insert(key.into(), id);
    }
}

/// The layer that shows `part`, in a chart `size` big.
fn layer(look: &Look, part: Part, size: (f64, f64)) -> Node {
    let none = NodeId(0);
    match part {
        Part::Shape { path, fill, stroke } => {
            let network = VectorNetwork::from_path(&rounded(&path));
            let mut n = Node::new(none, NodeKind::Vector { network: network.into() }, "Marks", size.0, size.1);
            n.fills.clear();
            n.strokes.clear();
            if let Some((ink, alpha)) = fill {
                paint(&mut n, look, ink, alpha, true);
            }
            if let Some(pen) = stroke {
                paint(&mut n, look, pen.ink, 1.0, false);
                n.stroke.weight = round(pen.width.max(0.25));
                n.stroke.align = StrokeAlign::Center;
                n.stroke.join = StrokeJoin::Round;
                if pen.dash {
                    n.stroke.dashes = [4.0, 4.0].map(|d| round(d * pen.width.max(0.25))).to_vec();
                }
                if pen.ink != Ink::Edge {
                    (n.stroke.cap_start, n.stroke.cap_end) = (StrokeCap::Round, StrokeCap::Round);
                }
            }
            n
        }
        Part::Text { text, set, ink, at, anchor } => {
            let td = lettering(look, &text, set);
            let mut n = Node::new(none, NodeKind::Text(td.into()), &text, 1.0, 1.0);
            n.strokes.clear();
            paint(&mut n, look, ink, 1.0, true);
            if let Some(id) = look.binding(if set.heading { Slot::Heading } else { Slot::Body }) {
                n.bound.insert("fontFamily".into(), id);
            }
            (n.child_layout.sizing_h, n.child_layout.sizing_v) = (Sizing::Hug, Sizing::Hug);
            if let Some((w, h)) = figcraft_text::auto_size(&n) {
                (n.width, n.height) = (w, h);
            }
            n.transform = Affine::translate((round(at.x - n.width * anchor.0), round(at.y - n.height * anchor.1)));
            n
        }
    }
}

/// Whether layer `n` already is what `want` says.
fn is_drawn(n: &Node, want: &Node) -> bool {
    n.kind == want.kind
        && n.name == want.name
        && n.fills == want.fills
        && n.strokes == want.strokes
        && n.stroke == want.stroke
        && n.bound == want.bound
        && n.transform == want.transform
        && (n.width, n.height) == (want.width, want.height)
        && n.child_layout == want.child_layout
        && n.visible
        && n.opacity == want.opacity
}

/// Make chart `id`'s layers what its table is drawn as: its shapes, then its texts over them. The
/// layers it has are used again in their order; one too many (left by an edit made at the same time
/// elsewhere, say) goes.
fn redraw(doc: &mut Document, id: NodeId) {
    let Some((chart, size)) = doc.node(id).map(|n| (n.board.clone(), (n.width, n.height))) else { return };
    let (Some(item), Some(page)) = (chart, doc.page_of(id)) else { return };
    if !(size.0.is_finite() && size.1.is_finite()) {
        return;
    }
    crate::board_theme::complete(doc);
    let look = Look::of(doc, page);
    let measure = |text: &str, set: Type| figcraft_text::layout_cached(&lettering(&look, text, set), None, None).width;
    let parts = match &item {
        BoardItem::Chart(chart) => draw(chart, size.0, size.1, &measure),
        BoardItem::Diagram(d) => crate::board_diagram::draw(d, size.0, size.1, &measure),
        BoardItem::Map(m) => crate::board_map::draw(m, size.0, size.1, &measure),
        _ => return,
    };
    // A map's own shapes lie under its marks.
    let mut drawn = if let BoardItem::Map(m) = &item { crate::board_map::settle_layers(doc, id, m, size, &look) } else { Vec::new() };
    let map = matches!(item, BoardItem::Map(_));
    // What a map writes is covered by what comes after it.
    let (texts, shapes): (Vec<Part>, Vec<Part>) = parts.into_iter().partition(|p| !map && matches!(p, Part::Text { .. }));
    let wanted: Vec<Node> = shapes.into_iter().chain(texts).map(|p| layer(&look, p, size)).collect();
    let mut have = doc.node(id).map(|n| n.children.clone()).unwrap_or_default();
    have.retain(|c| !drawn.contains(c));
    drawn.reserve(wanted.len());
    for want in wanted {
        let same = |c: &NodeId| doc.node(*c).is_some_and(|n| discriminant(&n.kind) == discriminant(&want.kind) && n.board.is_none());
        let Some(at) = have.iter().position(same) else {
            let new = doc.alloc_id();
            if doc.insert(Node { id: new, ..want }, id, None).is_ok() {
                drawn.push(new);
            }
            continue;
        };
        let c = have.remove(at);
        drawn.push(c);
        if doc.node(c).is_some_and(|n| !is_drawn(n, &want))
            && let Some(n) = doc.node_mut(c)
        {
            (n.kind, n.name, n.fills, n.strokes, n.stroke) = (want.kind, want.name, want.fills, want.strokes, want.stroke);
            (n.bound, n.transform, n.width, n.height) = (want.bound, want.transform, want.width, want.height);
            (n.child_layout, n.visible, n.opacity) = (want.child_layout, true, want.opacity);
        }
    }
    for c in have {
        let _ = doc.remove(c);
    }
    for (i, c) in drawn.iter().enumerate() {
        if doc.node(id).and_then(|n| n.children.get(i)) != Some(c) {
            let _ = doc.place(*c, id, i);
        }
    }
}
