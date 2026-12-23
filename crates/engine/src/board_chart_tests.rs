//! Charts: drawn as layers that follow the table, the size, the theme and everyone's edits.

use figcraft_doc::{BoardItem, ChartKind, Document, NodeId, NodeKind};
use serde_json::{Value, json};

use crate::Session;
use crate::board_chart::chart_of;
use crate::board_tests::{board, id, node};
use crate::board_theme::THEMES;
use crate::collab_live_tests::Room;

fn chart(s: &mut Session, p: Value) -> NodeId {
    id(&s.execute("board.chart", &p).unwrap(), "id")
}

fn texts(doc: &Document, chart: NodeId) -> Vec<String> {
    let all = doc.node(chart).unwrap().children.iter();
    all.filter_map(|c| doc.node(*c)?.kind.text().map(|t| t.characters.clone())).collect()
}

fn shapes(doc: &Document, chart: NodeId) -> usize {
    doc.node(chart).unwrap().children.iter().filter(|c| matches!(doc.node(**c).unwrap().kind, NodeKind::Vector { .. })).count()
}

fn sales() -> Value {
    json!([["", "2025", "2026"], ["North", "$1,200", 1500], ["South", "$900", -300], ["West", "", 700]])
}

/// Everything in it is a finite box on its card (text may stand out a little).
fn assert_inside(doc: &Document, chart: NodeId, what: &str) {
    let n = doc.node(chart).unwrap();
    assert!(!n.children.is_empty(), "{what}: nothing drawn");
    for c in &n.children {
        let c = doc.node(*c).unwrap();
        let at = c.transform.translation();
        let ok = at.x > -2.0 && at.y > -2.0 && at.x + c.width < n.width + 2.0 && at.y + c.height < n.height + 2.0;
        assert!(ok, "{what}: {} at {at:?}, {} × {} on {} × {}", c.name, c.width, c.height, n.width, n.height);
    }
}

#[test]
fn every_kind_draws_inside_its_card_at_any_size_and_theme() {
    let wide = json!([
        ["", "a", "b", "c", "d", "e", "f", "g", "h"],
        ["One with a very long name indeed", 1, 2, 3, 4, 5, 6, 7, 8],
        ["2", 9e9, -5, 0, 0, 0, 1, 1, 1]
    ]);
    let many: Vec<Value> = (0..=200).map(|i| json!([format!("Row {i}"), i * 7 % 31])).collect();
    let mut s = board();
    for kind in ChartKind::ALL {
        for cells in [Value::Null, sales(), wide.clone(), json!(many), json!([["", ""], ["", ""]]), json!([["x", "y"], ["a", "b"]])] {
            for (stacked, size) in [(false, (480, 320)), (true, (900, 200)), (false, (120, 400))] {
                let p = json!({"kind": kind.id(), "cells": cells, "title": "Title", "stacked": stacked, "x": 0, "y": 0, "width": size.0, "height": size.1});
                let c = chart(&mut s, p);
                assert_inside(s.doc().unwrap(), c, &format!("{} {size:?} {}", kind.id(), cells.to_string().chars().take(40).collect::<String>()));
                s.execute("edit.delete", &json!({"ids": [c]})).unwrap();
            }
        }
    }
    let all: Vec<NodeId> = ChartKind::ALL.iter().map(|k| chart(&mut s, json!({"kind": k.id(), "x": 0, "y": 0}))).collect();
    for t in THEMES {
        s.execute("board.theme", &json!({"name": t.id})).unwrap();
        all.iter().for_each(|c| assert_inside(s.doc().unwrap(), *c, t.id));
    }
}

#[test]
fn a_chart_follows_its_table_and_its_size() {
    let mut s = board();
    let c = chart(&mut s, json!({"cells": sales(), "title": "Sales"}));
    let said = texts(s.doc().unwrap(), c);
    for t in ["Sales", "2025", "2026", "North", "$1,200", "$1,500", "\u{2212}$300"] {
        assert!(said.iter().any(|x| x == t), "{t} in {said:?}");
    }
    // A big table is still a few layers of marks.
    assert!(shapes(s.doc().unwrap(), c) <= 6);

    s.execute("board.chartEdit", &json!({"cells": [["", "Plan"], ["East", "3"]], "kind": "bar"})).unwrap();
    let said = texts(s.doc().unwrap(), c);
    assert!(said.contains(&"East".to_string()) && !said.contains(&"North".to_string()), "{said:?}");
    assert_eq!(node(&s, c).name, "Bar chart");

    // Larger, its letters are larger; and undo takes it all back.
    let title =
        |s: &Session| node(s, *node(s, c).children.iter().find(|i| node(s, **i).name == "Sales").unwrap()).kind.text().unwrap().style.font_size;
    let was = (s.doc().unwrap().clone(), title(&s));
    s.execute("node.set", &json!({"ids": [c], "props": {"width": 960, "height": 640}})).unwrap();
    assert_eq!(title(&s), was.1 * 2.0);
    s.undo().unwrap();
    assert_eq!(*s.doc().unwrap(), was.0);
}

#[test]
fn a_chart_drawn_already_is_left_alone_and_its_drawing_is_its_own() {
    let mut s = board();
    let c = chart(&mut s, json!({"cells": sales()}));
    let was = s.doc().unwrap().clone();
    let mut doc = was.clone();
    doc.mark_dirty([c]);
    crate::normalize(&mut doc, &was);
    assert_eq!(doc, was);
    // A layer of it deleted, moved or painted comes back as it was.
    let part = node(&s, c).children[0];
    s.execute("node.set", &json!({"ids": [part], "props": {"fills": ["#123456"], "x": 77}})).unwrap();
    assert_eq!(node(&s, part).transform, was.node(part).unwrap().transform);
    assert_eq!(node(&s, part).fills, was.node(part).unwrap().fills);
    s.execute("edit.delete", &json!({"ids": [part]})).unwrap();
    assert_eq!(node(&s, c).children.len(), was.node(c).unwrap().children.len());
}

#[test]
fn a_theme_colours_charts_made_before_and_after_it_alike() {
    let mut s = board();
    let a = chart(&mut s, json!({"kind": "line", "x": 0, "y": 0}));
    s.execute("board.theme", &json!({"name": "nocturne"})).unwrap();
    let b = chart(&mut s, json!({"kind": "line", "x": 0, "y": 900}));
    let look = |s: &Session, c: NodeId| {
        let of = |i: &NodeId| {
            let n = node(s, *i);
            let font = n.kind.text().map(|t| t.style.font_family.clone());
            (n.name.clone(), n.fills.clone(), n.strokes.clone(), n.bound.clone(), font, n.transform)
        };
        let n = node(s, c);
        (n.fills.clone(), n.corners.radii, n.children.iter().map(of).collect::<Vec<_>>())
    };
    assert_eq!(look(&s, a), look(&s, b));
    let theme = THEMES.iter().find(|t| t.id == "nocturne").unwrap();
    assert_eq!(node(&s, a).fills[0].solid_color(), Some(theme.surface()));
    // The swatches name the chart's colours.
    s.execute("board.setColor", &json!({"ids": [a], "color": "red"})).unwrap();
    assert_eq!(chart_of(s.doc().unwrap(), a).unwrap().color, 2);
    s.execute("board.theme", &json!({"name": "none"})).unwrap();
    s.execute("board.setColor", &json!({"ids": [a], "color": "red"})).unwrap();
    assert_eq!(chart_of(s.doc().unwrap(), a).unwrap().color, 6);
    assert!(s.execute("board.setColor", &json!({"ids": [a], "color": "#123456"})).is_err());
}

#[test]
fn people_editing_a_chart_at_once_end_up_with_one_drawing() {
    let mut s = board();
    let c = chart(&mut s, json!({"cells": sales()}));
    for seed in 0..12 {
        let mut room = Room::new(s.doc().unwrap().clone(), 2, seed);
        room.s(0).execute("board.chartEdit", &json!({"id": c, "kind": "pie", "cells": [["", "n"], ["a", 1], ["b", 2], ["c", 3], ["d", 4]]})).unwrap();
        room.s(1).execute("board.chartEdit", &json!({"id": c, "title": "Together", "kind": "line"})).unwrap();
        room.s(1).execute("board.theme", &json!({"name": "ember"})).unwrap();
        room.settle();
        let doc = room.s(0).doc().unwrap().clone();
        assert_eq!(doc.node(c), room.s(1).doc().unwrap().node(c), "both see one chart");
        // And it is the drawing of the table that won, with nothing left over.
        let mut again = doc.clone();
        again.mark_dirty([c]);
        crate::normalize(&mut again, &doc);
        assert_eq!(again.node(c), doc.node(c), "seed {seed}");
        assert_eq!(
            again.node(c).unwrap().children.iter().map(|i| again.node(*i)).collect::<Vec<_>>(),
            doc.node(c).unwrap().children.iter().map(|i| doc.node(*i)).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_chart_survives_the_file_and_refuses_what_it_cannot_hold() {
    let mut s = board();
    let c = chart(&mut s, json!({"kind": "donut", "title": "Mix", "labels": false, "legend": true, "color": 3}));
    let doc = s.doc().unwrap();
    let back: Document = serde_json::from_value(serde_json::to_value(doc).unwrap()).unwrap();
    assert_eq!(back.node(c), doc.node(c));
    assert!(matches!(&back.node(c).unwrap().board, Some(BoardItem::Chart(x)) if x.kind == ChartKind::Donut && x.color == 3));
    let data = s.execute("board.chartData", &json!({"id": c})).unwrap();
    assert_eq!((&data["kind"], &data["labels"], &data["cells"][1][0]), (&json!("donut"), &json!(false), &json!("Product")));
    s.execute("board.chartEdit", &json!({"labels": null})).unwrap();
    assert_eq!(chart_of(s.doc().unwrap(), c).unwrap().labels, None);
    for p in [
        json!({"kind": "gauge"}),
        json!({"cells": [["a"]]}),
        json!({"cells": "x"}),
        json!({"color": 8}),
        json!({"width": 5}),
        json!({"labels": "yes please"}),
    ] {
        assert!(s.execute("board.chart", &p).is_err(), "{p}");
    }
}

/// A timeline or steps in the box other charts have uses it: neither tiny nor in a corner.
#[test]
fn moments_and_steps_fill_an_ordinary_box() {
    let mut s = board();
    for kind in ["timeline", "steps"] {
        for rows in 2..=6 {
            let mut cells = vec![json!(["When", "What", "Note"])];
            cells.extend((0..rows).map(|i| json!([format!("Part {i}"), "What happens then", "And a word on it"])));
            let id = chart(&mut s, json!({"kind": kind, "cells": cells, "title": "A title", "width": 480, "height": 320}));
            let doc = s.doc().unwrap();
            let sizes: Vec<f64> = doc.node(id).unwrap().children.iter().filter_map(|n| Some(doc.node(*n)?.kind.text()?.style.font_size)).collect();
            let least = sizes.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(least >= if rows > 4 { 6.5 } else { 9.0 }, "{kind} with {rows}: {sizes:?}");
        }
    }
}

#[test]
fn the_charts_of_a_page_are_listed_from_the_top_left() {
    let mut s = board();
    let made = [("pie", 600, 0, ""), ("bar", 0, 500, "from there"), ("line", 0, 0, "")]
        .map(|(kind, x, y, source)| (chart(&mut s, json!({"kind": kind, "x": x, "y": y, "title": kind})), source));
    s.execute("board.chartEdit", &json!({"id": made[1].0, "source": made[1].1})).unwrap();
    let list = s.execute("board.charts", &json!({})).unwrap();
    let said: Vec<_> = list["charts"].as_array().unwrap().iter().map(|c| (c["title"].as_str().unwrap(), c["source"].as_str().unwrap())).collect();
    assert_eq!(said, [("line", ""), ("pie", ""), ("bar", "from there")]);
}
