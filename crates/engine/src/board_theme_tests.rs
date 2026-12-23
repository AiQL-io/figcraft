//! Board themes: a board is untouched until one is chosen, then everything with the board's own
//! look follows it (in every way it is edited), and what was coloured by hand stays.

use figcraft_color::Color;
use figcraft_doc::{BOARD_COLORS, BOARD_PAGE, Document, NodeId, NodeKind, SECTION_COLORS};
use serde_json::json;

use crate::Session;
use crate::board::{INK, text_of};
use crate::board_tests::{board, id, node};
use crate::board_theme::{BoardTheme, THEMES, current, swatches};
use crate::collab_live_tests::Room;

fn theme(name: &str) -> &'static BoardTheme {
    THEMES.iter().find(|t| t.id == name).unwrap()
}

fn choose(s: &mut Session, name: &str) {
    s.execute("board.theme", &json!({"name": name})).unwrap();
}

fn hex(c: Option<Color>) -> String {
    c.map(|c| c.to_css_hex()).unwrap_or_default()
}

fn fill(doc: &Document, id: NodeId) -> String {
    hex(doc.node(id).unwrap().fills.first().and_then(|p| p.solid_color()))
}

fn stroke(doc: &Document, id: NodeId) -> String {
    hex(doc.node(id).unwrap().strokes.first().and_then(|p| p.solid_color()))
}

fn page_color(doc: &Document) -> String {
    match doc.node(doc.first_page().unwrap()).unwrap().kind {
        NodeKind::Page { background, .. } => background.to_css_hex(),
        _ => String::new(),
    }
}

fn family(s: &Session, text: NodeId) -> String {
    node(s, text).kind.text().unwrap().style.font_family.clone()
}

fn sticky(s: &mut Session, p: serde_json::Value) -> (NodeId, NodeId) {
    let made = s.execute("board.sticky", &p).unwrap();
    (id(&made, "id"), id(&made, "text"))
}

fn css(c: Color) -> String {
    c.to_css_hex()
}

/// A board with one of everything a theme restyles.
fn full() -> (Session, Vec<NodeId>) {
    let mut s = board();
    let (a, _) = sticky(&mut s, json!({"x": 0, "y": 0, "text": "Plan", "color": "blue", "author": "Ann"}));
    let b = id(&s.execute("board.shape", &json!({"x": 400, "y": 0, "text": "Go", "color": "green"})).unwrap(), "id");
    let c = id(&s.execute("board.connector", &json!({"from": a, "to": b, "label": "then"})).unwrap(), "id");
    let t = id(&s.execute("board.table", &json!({"x": 0, "y": 400})).unwrap(), "id");
    let sec = id(&s.execute("node.create", &json!({"type": "section", "x": 800, "y": 0, "width": 400, "height": 300})).unwrap(), "id");
    let txt = id(&s.execute("node.create", &json!({"type": "text", "x": 0, "y": -100, "text": "Title", "props": {"fontSize": 40}})).unwrap(), "id");
    s.execute("board.mindMap", &json!({"x": 0, "y": 900})).unwrap();
    (s, vec![a, b, c, t, sec, txt])
}

#[test]
fn a_board_without_a_theme_is_left_as_it_is() {
    let (mut s, ids) = full();
    let doc = s.doc().unwrap();
    assert!(doc.variables.collections.is_empty() && doc.nodes().all(|n| n.bound.is_empty() && n.var_modes.is_empty()));
    let before = doc.clone();
    let undo = s.undo_depth().0;
    choose(&mut s, "none");
    assert_eq!(*s.doc().unwrap(), before, "no theme on a board that has none adds nothing");
    assert_eq!(s.undo_depth().0, undo);
    assert!(s.execute("board.theme", &json!({"name": "nope"})).is_err());
    // A theme, then none again: it looks as it did.
    choose(&mut s, "harbor");
    choose(&mut s, "none");
    let doc = s.doc().unwrap();
    assert_eq!(page_color(doc), css(BOARD_PAGE));
    for i in before.nodes().map(|n| n.id) {
        let (a, b) = (before.node(i).unwrap(), doc.node(i).unwrap());
        assert_eq!((&a.fills, &a.strokes, &a.corners), (&b.fills, &b.strokes, &b.corners), "{}", a.name);
        assert_eq!((a.width, a.height, a.transform), (b.width, b.height, b.transform), "{}", a.name);
    }
    assert!(doc.contains(ids[0]));
}

#[test]
fn a_theme_restyles_everything_with_the_boards_own_look_in_one_step() {
    let (mut s, ids) = full();
    let [a, b, c, t, sec, txt] = ids[..] else { panic!() };
    let undo = s.undo_depth().0;
    let was = s.doc().unwrap().clone();
    choose(&mut s, "nocturne");
    assert_eq!(s.undo_depth().0, undo + 1);
    let n = theme("nocturne");
    let doc = s.doc().unwrap().clone();
    assert_eq!(current(&doc, doc.first_page().unwrap()).map(|t| t.id), Some("nocturne"));
    assert_eq!(page_color(&doc), css(n.page()));
    // Blue is the 6th board colour, green the 7th.
    assert_eq!(fill(&doc, a), css(n.color(5)));
    assert_eq!(fill(&doc, text_of(&doc, a).unwrap()), css(n.ink(5)));
    let outline = doc.node(b).unwrap().children[0];
    assert_eq!(fill(&doc, outline), css(n.color(6)));
    assert_eq!(fill(&doc, text_of(&doc, b).unwrap()), css(n.ink(6)));
    assert_ne!(stroke(&doc, c), stroke(&was, c));
    assert_eq!(fill(&doc, t), css(n.surface()));
    assert_eq!(fill(&doc, sec), css(n.surface()));
    assert_eq!(fill(&doc, txt), css(n.text()));
    choose(&mut s, "ember");
    assert_eq!(family(&s, txt), "Montserrat", "big text takes the heading font");
    assert_eq!(family(&s, text_of(&doc, a).unwrap()), "Lato");
    assert_eq!(node(&s, a).corners.radii, [0.0; 4]);
    choose(&mut s, "coralReef");
    assert_eq!(node(&s, a).corners.radii, [16.0; 4]);
    for _ in 0..3 {
        s.undo().unwrap();
    }
    assert_eq!(*s.doc().unwrap(), was, "undo takes the theme away again");
}

#[test]
fn nothing_dark_is_left_on_a_dark_page() {
    let (mut s, _) = full();
    choose(&mut s, "nocturne");
    let doc = s.doc().unwrap();
    for n in doc.nodes().filter(|n| matches!(n.kind, NodeKind::Text(_))) {
        let c = n.fills[0].solid_color().unwrap();
        assert_ne!(c, INK, "{}", n.name);
    }
}

#[test]
fn every_template_takes_the_theme_and_gives_it_back() {
    let sections = |s: &Session| -> Vec<Color> {
        let all = s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Section { .. }));
        all.filter_map(|n| n.fills.first()?.solid_color()).collect()
    };
    for t in crate::board_templates::TEMPLATES {
        let mut s = board();
        s.execute("board.template", &json!({"name": t.id, "x": 0, "y": 0})).unwrap();
        let before = sections(&s);
        choose(&mut s, "nocturne");
        assert!(sections(&s).iter().all(|c| c.luminance() < 0.2), "{}: a light section on a dark page", t.id);
        choose(&mut s, "none");
        assert_eq!(sections(&s), before, "{}", t.id);
    }
}

#[test]
fn what_is_made_later_takes_the_theme_and_edits_keep_it() {
    let mut s = board();
    choose(&mut s, "slate");
    let t = theme("slate");
    let (a, text) = sticky(&mut s, json!({"x": 0, "y": 0, "text": "New", "color": "red"}));
    assert_eq!(fill(s.doc().unwrap(), a), css(t.color(2)));
    s.execute("node.set", &json!({"ids": [text], "props": {"characters": "Longer now"}})).unwrap();
    let (next, _) = {
        let made = s.execute("board.nextSticky", &json!({"id": a})).unwrap();
        (id(&made, "id"), id(&made, "text"))
    };
    let table = id(&s.execute("board.table", &json!({"x": 0, "y": 400})).unwrap(), "id");
    s.execute("board.tableEdit", &json!({"id": table, "action": "addRow"})).unwrap();
    s.execute("board.tableEdit", &json!({"id": table, "action": "addColumn"})).unwrap();
    choose(&mut s, "harbor");
    let t = theme("harbor");
    let doc = s.doc().unwrap();
    for i in [a, next] {
        assert_eq!(fill(doc, i), css(t.color(2)));
        assert_eq!(fill(doc, text_of(doc, i).unwrap()), css(t.ink(2)));
    }
    let stock: Vec<String> = [figcraft_doc::TABLE_GRID, figcraft_doc::TABLE_HEADER].map(css).to_vec();
    for l in doc.subtree(table) {
        let n = doc.node(l).unwrap();
        for p in n.fills.iter().chain(&n.strokes) {
            assert!(!stock.contains(&hex(p.solid_color())), "{} keeps the plain table's colour", n.name);
        }
    }
    // Rows have lines under all but the last: the theme brings none back.
    let rows: Vec<NodeId> = doc.node(table).unwrap().children.iter().copied().filter(|c| !doc.node(*c).unwrap().child_layout.absolute).collect();
    assert!(doc.node(*rows.last().unwrap()).unwrap().strokes.is_empty());
    assert!(rows.iter().skip(1).all(|r| doc.node(*r).unwrap().fills.is_empty()));
}

#[test]
fn a_board_colour_names_the_themes_and_a_hand_picked_one_stays() {
    let mut s = board();
    let (a, _) = sticky(&mut s, json!({"x": 0, "y": 0, "text": "Mine", "color": "#123456"}));
    let (b, _) = sticky(&mut s, json!({"x": 300, "y": 0, "text": "Later"}));
    choose(&mut s, "meadow");
    let m = theme("meadow");
    assert_eq!(fill(s.doc().unwrap(), a), "#123456", "coloured by hand before");
    // A swatch, on both: the theme's colour.
    s.execute("board.setColor", &json!({"ids": [a, b], "color": "violet"})).unwrap();
    for i in [a, b] {
        let doc = s.doc().unwrap();
        assert_eq!(fill(doc, i), css(m.color(4)));
        assert_eq!(fill(doc, text_of(doc, i).unwrap()), css(m.ink(4)));
    }
    assert_eq!(swatches(&s)[4], m.color(4));
    // Any colour, by either command: it stays, its text as on a board with no theme.
    s.execute("board.setColor", &json!({"ids": [a], "color": "#FEDCBA"})).unwrap();
    s.execute("node.set", &json!({"ids": [b], "props": {"fill": "#ABCDEF"}})).unwrap();
    for name in ["nocturne", "slate"] {
        choose(&mut s, name);
        let doc = s.doc().unwrap();
        assert_eq!((fill(doc, a), fill(doc, b)), ("#fedcba".to_uppercase(), "#abcdef".to_uppercase()));
        assert_eq!(fill(doc, text_of(doc, a).unwrap()), css(INK));
    }
    // A font and a corner given by hand stay as well.
    let text = text_of(s.doc().unwrap(), a).unwrap();
    s.execute("node.set", &json!({"ids": [text], "props": {"fontFamily": "Archivo"}})).unwrap();
    s.execute("node.set", &json!({"ids": [a], "props": {"cornerRadius": 33}})).unwrap();
    choose(&mut s, "coralReef");
    assert_eq!(family(&s, text), "Archivo");
    assert_eq!(node(&s, a).corners.radii, [33.0; 4]);
}

#[test]
fn a_theme_survives_the_file_and_an_unthemed_copy() {
    let (mut s, ids) = full();
    choose(&mut s, "paper");
    let doc = s.doc().unwrap().clone();
    let back: Document = serde_json::from_value(serde_json::to_value(&doc).unwrap()).unwrap();
    assert_eq!(fill(&back, ids[0]), css(theme("paper").color(5)));
    assert_eq!(current(&back, back.first_page().unwrap()).map(|t| t.id), Some("paper"));
}

#[test]
fn people_who_choose_themes_at_once_end_up_with_one() {
    let (s, ids) = full();
    let mut room = Room::new(s.doc().unwrap().clone(), 2, 11);
    choose(room.s(0), "harbor");
    choose(room.s(1), "nocturne");
    let (made, _) = sticky(room.s(0), json!({"x": 900, "y": 900, "text": "While they chose", "color": "blue"}));
    room.settle();
    room.check();
    let doc = room.server.document().clone();
    let t = current(&doc, doc.first_page().unwrap()).unwrap();
    assert_eq!(doc.variables.collections.len(), 1);
    // The next edit settles what the merge left in the other theme.
    choose(room.s(1), t.id);
    room.settle();
    room.check();
    let doc = room.server.document();
    for i in [ids[0], made] {
        assert_eq!(fill(doc, i), css(t.color(5)), "{}", t.id);
    }
    assert_eq!(page_color(doc), css(t.page()));
}

#[test]
fn every_theme_reads() {
    for t in THEMES {
        assert!(t.text().contrast(t.page()) >= 4.5 && t.text().contrast(t.surface()) >= 4.5, "{}", t.id);
        for i in 0..BOARD_COLORS.len() {
            let c = t.ink(i).contrast(t.color(i));
            assert!(c >= 4.5, "{} {i}: {c}", t.id);
            for j in 0..i {
                assert_ne!(t.color(i), t.color(j), "{} {i} {j}", t.id);
            }
        }
    }
    let mut s = board();
    choose(&mut s, "nocturne");
    let doc = s.doc().unwrap();
    let modes = doc.modes_for(doc.first_page().unwrap());
    let color = |id: &str| match doc.variables.resolve(id, &modes) {
        Some(figcraft_doc::VariableValue::Color(c)) => c,
        other => panic!("{id}: {other:?}"),
    };
    for i in 1..SECTION_COLORS.len() {
        assert!(color(&format!("board-theme:section/{}", i + 1)).contrast(color("board-theme:text")) >= 4.5);
    }
    for i in 1..=8 {
        assert!(color(&format!("board-theme:line/{i}")).contrast(color("board-theme:page")) >= 3.0);
    }
}
