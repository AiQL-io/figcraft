//! Diagrams on a board, written in Mermaid's text syntax: a card ([`BoardItem::Diagram`]) keeps the
//! text, and is drawn from it in the board's look as a chart is from its table
//! ([`crate::board_chart::settle`]), so a change of the text, the theme or the card's size draws it
//! again. What can't be drawn is refused with its line and the reason.

use figcraft_color::{Color, Paint};
use figcraft_doc::{BoardItem, DIAGRAM_MAX_SOURCE, Diagram, Document, Node, NodeId, NodeKind, StrokeAlign, TABLE_GRID};
use figcraft_geom::{Affine, Point};
use serde_json::{Value, json};

use crate::board::{coord, parent_of, require};
use crate::board_chart::draw::{Draw, Ink, Measure, Part, Pen, Type};
use crate::cmd::CommandSpec;
use crate::params::{boolean, get, id, num, string};
use crate::{Result, Session, bad, spec};

mod boxes;
mod curve;
mod figures;
mod graph;
mod mind;
mod plan;
mod read;
mod sequence;
use read::{Read, Row, snippet, word};

/// Space around the drawing on its card.
const PAD: f64 = 24.0;
/// The most boxes, participants or tasks, and lines between them.
const MOST: usize = 400;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "board.diagram",
            "Diagram",
            "{source? (Mermaid text: flowchart or graph (subgraphs, classes), sequenceDiagram, classDiagram, stateDiagram-v2, erDiagram, gantt, mindmap, timeline, pie or xychart-beta; default an example), kind? (an example of this kind instead: flowchart|sequence|class|state|er|gantt|mindmap), color? (the first colour, 0–7), x?, y? (its top-left in the parent; default the free place nearest the middle of the view), width?, height? (default as large as it needs), parent?, edit? (open its text; default false)} → {id, kind, width, height}  one card that keeps its text and is drawn from it in the board's theme: colours written in the text are left to the theme, which gives each class of boxes its own. Text that can't be drawn is refused with its line and the reason. For shapes to move one by one use board.mermaid",
            true,
            diagram_cmd
        ),
        spec!(
            "board.diagramEdit",
            "Edit diagram",
            "{id? (default the selected diagram), source?, color? (0–7)} → {id, kind, width, height}  the card grows or shrinks with what the text needs, at the scale it has",
            true,
            edit_cmd
        ),
        spec!("board.diagramData", "Diagram text", "{id? (default the selected diagram)} → {id, kind, source, color}", false, data_cmd),
        spec!(
            "board.diagramCheck",
            "Check diagram text",
            "{source} → {kind} when it can be drawn, else {error: its line and the reason}  changes nothing",
            false,
            check_cmd
        ),
    ]
}

/// The kinds the picker offers, each with its name (an English catalog key) and an example.
pub const KINDS: [(&str, &str, &str); 7] = [
    (
        "flowchart",
        "Flowchart",
        "flowchart TD\n  A([Order placed]) --> B{In stock?}\n  B -->|Yes| C[Pack and ship]\n  B -->|No| D[Order more]\n  D --> C\n  C --> E([Delivered])",
    ),
    (
        "sequence",
        "Sequence diagram",
        "sequenceDiagram\n  actor C as Customer\n  participant S as Shop\n  participant W as Warehouse\n  C->>S: Place an order\n  S->>+W: Reserve the items\n  W-->>-S: Reserved\n  S-->>C: Order confirmed",
    ),
    (
        "class",
        "Class diagram",
        "classDiagram\n  class Customer {\n    +name: String\n    +placeOrder()\n  }\n  class Order {\n    +number: Int\n    +total() Money\n  }\n  Customer \"1\" --> \"0..*\" Order : places",
    ),
    (
        "state",
        "State diagram",
        "stateDiagram-v2\n  [*] --> Draft\n  Draft --> Review : submit\n  Review --> Draft : ask for changes\n  Review --> Published : approve\n  Published --> [*]",
    ),
    (
        "er",
        "Entity diagram",
        "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER ||--|{ ITEM : contains\n  ORDER {\n    int id PK\n    date placed\n  }",
    ),
    (
        "gantt",
        "Project plan",
        "gantt\n  title Launch plan\n  dateFormat YYYY-MM-DD\n  section Design\n  Research :done, a, 2026-01-05, 10d\n  Sketches :active, b, after a, 7d\n  section Build\n  First version :c, after b, 21d\n  Launch :milestone, after c, 0d",
    ),
    ("mindmap", "Mind map", "mindmap\n  root((Launch))\n    Product\n      Price\n      Free trial\n    Market\n      Ads\n      Events\n    Team"),
];

/// What a diagram's text says, read.
enum Said {
    Boxes(boxes::Boxes),
    Sequence(sequence::Sequence),
    Plan(plan::Plan),
    Mind(mind::Mind),
    /// Figures the charts already draw.
    Chart(figcraft_doc::Chart),
}

/// The text without its front matter, comments and settings: its first line, and the rest.
fn rows(source: &str) -> Read<(&str, Vec<Row<'_>>)> {
    let mut out: Vec<Row> = Vec::new();
    let mut front = false;
    let mut setting = false;
    for (i, row) in source.lines().enumerate() {
        let t = row.trim();
        if t == "---" && (front || out.is_empty()) {
            front = !front;
            continue;
        }
        // Text pasted with the fence around it.
        if front || t.is_empty() || t.starts_with("```") {
            continue;
        }
        if setting || t.starts_with("%%{") {
            setting = !t.ends_with("}%%");
            continue;
        }
        let row = row.split_once("%%").map_or(row, |(a, _)| a);
        if !row.trim().is_empty() {
            out.push((i + 1, row));
        }
    }
    if out.is_empty() {
        return Err("write a diagram, starting with its kind, like `flowchart TD`".into());
    }
    let first = out.remove(0);
    Ok((first.1.trim(), out))
}

/// Reads `source`: the kind it is, by its Mermaid name, and what it says.
fn read(source: &str) -> Read<(&'static str, Said)> {
    if source.len() > DIAGRAM_MAX_SOURCE {
        return Err(format!("a diagram's text holds at most {DIAGRAM_MAX_SOURCE} bytes"));
    }
    let (first, rows) = rows(source)?;
    let (kind, rest) = word(first);
    let (kind, read) = match kind.trim_end_matches([';', ':']) {
        "flowchart" | "graph" | "flowchart-elk" => ("flowchart", Said::Boxes(read::flowchart(rest, &rows)?)),
        "sequenceDiagram" => ("sequence", Said::Sequence(sequence::read(&rows)?)),
        "classDiagram" | "classDiagram-v2" => ("class", Said::Boxes(read::class(&rows)?)),
        "stateDiagram" | "stateDiagram-v2" => ("state", Said::Boxes(read::state(&rows)?)),
        "erDiagram" => ("er", Said::Boxes(read::entities(&rows)?)),
        "gantt" => ("gantt", Said::Plan(plan::read(&rows)?)),
        "mindmap" => ("mindmap", Said::Mind(mind::read(&rows)?)),
        "pie" => ("pie", Said::Chart(figures::pie(rest, &rows)?)),
        "timeline" => ("timeline", Said::Chart(figures::timeline(&rows)?)),
        "xychart-beta" | "xychart" => ("xychart", Said::Chart(figures::xy(rest, &rows)?)),
        other => {
            return Err(format!(
                "{} can't be drawn; a diagram starts with flowchart, sequenceDiagram, classDiagram, stateDiagram-v2, erDiagram, gantt, mindmap, timeline, pie or xychart-beta",
                snippet(other)
            ));
        }
    };
    let many = match &read {
        Said::Boxes(b) => b.nodes.len().max(b.lines.len()),
        _ => rows.len() / 4,
    };
    if many > MOST {
        return Err(format!("a diagram holds at most {MOST} boxes and {MOST} lines, not {many}"));
    }
    Ok((kind, read))
}

/// The kind of diagram `source` is, or why it can't be drawn.
pub fn check(source: &str) -> Read<&'static str> {
    read(source).map(|r| r.0)
}

/// The drawing at its own size: its parts, and how large it is with the space around it.
fn natural(d: &Diagram, measure: Measure) -> (Vec<Part>, (f64, f64)) {
    let mut draw = Draw { parts: Vec::new(), measure, s: 1.0, first: usize::from(d.color) };
    let (w, h) = match read(&d.source) {
        Ok((_, Said::Boxes(b))) => b.draw(&mut draw),
        Ok((_, Said::Sequence(s))) => s.draw(&mut draw),
        Ok((_, Said::Plan(p))) => p.draw(&mut draw),
        Ok((_, Said::Mind(m))) => m.draw(&mut draw),
        Ok((_, Said::Chart(mut c))) => {
            c.color = d.color;
            let (w, h) = crate::board_chart::draw::base(c.kind);
            // Its own margins are the card's.
            let size = (w - 2.0 * PAD, h - 2.0 * PAD);
            draw.parts = moved(crate::board_chart::draw::draw(&c, w, h, measure), 1.0, (-PAD, -PAD));
            size
        }
        // Commands refuse it; a file edited elsewhere can still hold it.
        Err(why) => {
            let lines = boxes::lines(&draw, &why, boxes::TEXT, 360.0);
            let size = boxes::extent(&draw, &lines, boxes::TEXT);
            draw.lines(lines, boxes::TEXT, Ink::Weak, Point::ZERO, 0.0);
            size
        }
    };
    (draw.parts, (w + 2.0 * PAD, h + 2.0 * PAD))
}

fn moved(parts: Vec<Part>, s: f64, by: (f64, f64)) -> Vec<Part> {
    let to = Affine::translate(by) * Affine::scale(s);
    parts
        .into_iter()
        .map(|p| match p {
            Part::Shape { path, fill, stroke } => Part::Shape { path: to * path, fill, stroke: stroke.map(|k| Pen { width: k.width * s, ..k }) },
            Part::Text { text, set, ink, at, anchor } => Part::Text { text, set: Type { size: set.size * s, ..set }, ink, at: to * at, anchor },
        })
        .collect()
}

/// Diagram `d` drawn in a box `w` × `h`, as large as fits, in its middle.
pub(crate) fn draw(d: &Diagram, w: f64, h: f64, measure: Measure) -> Vec<Part> {
    let (parts, (nw, nh)) = natural(d, measure);
    let s = (w / nw).min(h / nh).clamp(0.02, 50.0);
    moved(parts, s, ((w - nw * s) / 2.0 + PAD * s, (h - nh * s) / 2.0 + PAD * s))
}

/// The diagram layer `id` is.
pub fn diagram_of(doc: &Document, id: NodeId) -> Option<&Diagram> {
    match doc.node(id)?.board.as_ref()? {
        BoardItem::Diagram(d) => Some(d),
        _ => None,
    }
}

/// A board with nothing on it but an example of kind `kind`, for a picture of the kind.
pub fn preview(kind: &str) -> Option<(Document, NodeId)> {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).ok()?;
    let made = s.execute("board.diagram", &json!({"kind": kind, "x": 0, "y": 0})).ok()?;
    Some((s.doc().ok()?.clone(), id(&made, "id")?))
}

fn change(cmd: &str, p: &Value, d: &mut Diagram) -> Result<&'static str> {
    if let Some(v) = get(p, "source").filter(|v| !v.is_null()) {
        d.source = v.as_str().ok_or_else(|| bad(cmd, "`source` is text"))?.trim_end().to_string();
    }
    if get(p, "color").is_some_and(|v| !v.is_null()) {
        let color = num(p, "color").filter(|v| v.fract() == 0.0 && (0.0..crate::board_chart::draw::COLORS as f64).contains(v));
        d.color = color.map(|v| v as u8).ok_or_else(|| bad(cmd, "`color` is a number from 0 to 7"))?;
    }
    check(&d.source).map_err(|why| bad(cmd, why))
}

/// How large `d` is drawn on page `page` at its own size.
fn size_on(doc: &Document, page: NodeId, d: &Diagram) -> (f64, f64) {
    crate::board_chart::measured(doc, page, |measure| natural(d, measure).1)
}

fn diagram_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.diagram";
    require(s, cmd)?;
    let parent = parent_of(cmd, s, p)?;
    let wanted = string(p, "kind").unwrap_or_else(|| "flowchart".into());
    let example = KINDS.iter().find(|k| k.0 == wanted);
    let mut d = Diagram::default();
    if get(p, "source").is_none_or(Value::is_null) {
        let known = || KINDS.map(|k| k.0).join("|");
        d.source = example.map(|k| k.2.to_string()).ok_or_else(|| bad(cmd, format!("no example of `{wanted}` ({})", known())))?;
    }
    let kind = change(cmd, p, &mut d)?;
    let page = s.page()?;
    let own = size_on(s.doc()?, page, &d);
    let given = |key: &str| match get(p, key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => {
            num(p, key).filter(|v| (80.0..=20_000.0).contains(v)).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a size from 80 to 20000")))
        }
    };
    // One side given, the other follows.
    let (w, h) = match (given("width")?, given("height")?) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, own.1 * w / own.0),
        (None, Some(h)) => (own.0 * h / own.1, h),
        (None, None) => own,
    };
    let (w, h) = (w.round().max(1.0), h.round().max(1.0));
    let spot = crate::board_chart::free_spot(s, parent, (w, h))?;
    let (x, y) = (coord(cmd, p, "x", spot.x)?, coord(cmd, p, "y", spot.y)?);
    let doc = s.doc_mut()?;
    let id = doc.alloc_id();
    let mut n = Node::new(id, NodeKind::Frame, label(kind), w, h);
    n.transform = Affine::translate((x, y));
    n.fills = vec![Paint::solid(Color::WHITE)];
    n.strokes = vec![Paint::solid(TABLE_GRID)];
    n.stroke.weight = 1.0;
    n.stroke.align = StrokeAlign::Inside;
    n.corners.radii = [8.0; 4];
    n.clip = false;
    n.board = Some(BoardItem::Diagram(d));
    doc.insert(n, parent, None)?;
    s.set_selection(vec![id]);
    if boolean(p, "edit") == Some(true) {
        s.request_ui("board.diagramEditor", json!({"id": id}));
    }
    Ok(json!({"id": id, "kind": kind, "width": w, "height": h}))
}

/// What a diagram of `kind` is called.
pub fn label(kind: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("Diagram", |k| k.1)
}

/// What the diagram `source` writes is called.
pub fn kind_label(source: &str) -> &'static str {
    check(source).map_or("Diagram", label)
}

fn target(cmd: &str, s: &Session, p: &Value) -> Result<(NodeId, Diagram)> {
    let doc = s.doc()?;
    let at = id(p, "id").or_else(|| s.selection().first().copied());
    let found = at.and_then(|i| std::iter::once(i).chain(doc.ancestors(i)).find_map(|i| Some((i, diagram_of(doc, i)?.clone()))));
    found.ok_or_else(|| bad(cmd, "select a diagram"))
}

fn edit_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.diagramEdit";
    require(s, cmd)?;
    let (id, now) = target(cmd, s, p)?;
    let mut next = now.clone();
    let kind = change(cmd, p, &mut next)?;
    let doc = s.doc()?;
    let (page, n) = (doc.page_of(id).ok_or_else(|| bad(cmd, "the diagram is on no page"))?, doc.get(id)?);
    let mut size = (n.width, n.height);
    if next != now {
        let (was, own) = (size_on(doc, page, &now), size_on(doc, page, &next));
        // At the scale it has: as large as fits its card.
        let k = (size.0 / was.0).min(size.1 / was.1);
        if was != own {
            size = ((own.0 * k).round().max(1.0), (own.1 * k).round().max(1.0));
        }
        let renamed = check(&now.source).is_ok_and(|k| n.name == label(k));
        let n = s.doc_mut()?.get_mut(id)?;
        if renamed {
            n.name = label(kind).into();
        }
        (n.width, n.height) = size;
        n.board = Some(BoardItem::Diagram(next));
    }
    Ok(json!({"id": id, "kind": kind, "width": size.0, "height": size.1}))
}

fn data_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, d) = target("board.diagramData", s, p)?;
    Ok(json!({"id": id, "kind": check(&d.source).ok(), "source": d.source, "color": d.color}))
}

fn check_cmd(_: &mut Session, p: &Value) -> Result<Value> {
    let source = string(p, "source").ok_or_else(|| bad("board.diagramCheck", "`source` is required"))?;
    Ok(match check(&source) {
        Ok(kind) => json!({"kind": kind}),
        Err(why) => json!({"error": why}),
    })
}
