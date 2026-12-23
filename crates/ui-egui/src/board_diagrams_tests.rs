//! Diagrams in the UI: the toolbar's picker and the window their text is typed in.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use figcraft_engine::board_diagram::{KINDS, diagram_of};
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::live_tests::{flat, has_text, text_center};

fn click(u: &mut Ui, p: Pos2) {
    for pressed in [true, false] {
        u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }
    u.frame(vec![]);
}

fn key(u: &mut Ui, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        u.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
    }
    u.frame(vec![]);
}

fn board() -> Ui {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    let mut u = Ui::new(s);
    u.frame(vec![]);
    u
}

fn diagram(u: &Ui) -> (NodeId, String) {
    let doc = u.app.session.doc().unwrap();
    doc.nodes().find_map(|n| Some((n.id, diagram_of(doc, n.id)?.source.clone()))).expect("a diagram")
}

fn opened() -> Ui {
    let mut u = board();
    u.app.session.execute("board.diagram", &json!({"source": "flowchart TD\n  A --> B", "edit": true})).unwrap();
    u.app.handle_ui_requests();
    u.frame(vec![]);
    u.frame(vec![]);
    u
}

/// Everything in the field gives way to `text`.
fn write(u: &mut Ui, text: &str) {
    key(u, Key::A, Modifiers::COMMAND);
    u.frame(vec![Event::Paste(text.into())]);
    u.frame(vec![]);
}

#[test]
fn the_picker_offers_every_kind_of_diagram_and_opens_its_text() {
    let mut u = board();
    u.app.session.execute("node.create", &json!({"type": "rectangle", "x": -3000, "y": -3000, "width": 6000, "height": 6000})).unwrap();
    u.frame(vec![]);
    let p = crate::toolbar::bar_rect(&u.app, &u.ctx);
    click(&mut u, pos2(p.max.x - 8.0 - 3.0 * (32.0 + 8.0) - 16.0, p.center().y));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    for (_, label, _) in KINDS {
        assert!(has_text(&shapes, label), "{label} in the picker");
    }
    for show in figcraft_doc::MapShow::ALL {
        assert!(has_text(&shapes, show.label()), "{show:?} in the picker");
    }
    click(&mut u, text_center(&shapes, "State diagram"));
    assert_eq!(u.app.ui.tool_flyout, None);
    assert!(diagram(&u).1.starts_with("stateDiagram"));
    // What fills the view leaves only places out of it: the view goes there.
    let b = u.app.session.doc().unwrap().world_bounds(diagram(&u).0).unwrap();
    let canvas = u.app.canvas.rect;
    assert!(canvas.contains(u.app.to_screen(b.x0, b.y0)) && canvas.contains(u.app.to_screen(b.x1, b.y1)));
    assert_eq!(u.app.ui.diagram_text.as_ref().map(|d| d.id), Some(diagram(&u).0), "its text is open");
}

#[test]
fn what_is_typed_is_drawn_and_what_cannot_be_says_why() {
    let mut u = opened();
    write(&mut u, "flowchart TD\n  A -->");
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let why = u.app.ui.diagram_text.as_ref().and_then(|d| d.wrong.clone()).expect("it says why");
    assert!(why.contains('2') && has_text(&shapes, &why), "{why}");
    key(&mut u, Key::Escape, Modifiers::NONE);
    assert!(u.app.ui.diagram_text.is_none());
    assert_eq!(diagram(&u).1, "flowchart TD\n  A --> B", "the board keeps what could be drawn");

    let mut u = opened();
    write(&mut u, "flowchart TD\n  A --> C");
    key(&mut u, Key::Escape, Modifiers::NONE);
    assert_eq!(diagram(&u).1, "flowchart TD\n  A --> C", "closing keeps what was typed");
    u.app.session.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(diagram(&u).1, "flowchart TD\n  A --> B");
}

#[test]
fn an_open_window_follows_a_change_made_elsewhere_and_goes_with_its_diagram() {
    let mut u = opened();
    let id = diagram(&u).0;
    u.app.session.execute("board.diagramEdit", &json!({"id": id, "source": "flowchart TD\n  X --> Y"})).unwrap();
    u.frame(vec![]);
    assert!(u.app.ui.diagram_text.as_ref().unwrap().text.contains('X'));
    u.app.session.execute("edit.delete", &json!({"ids": [id]})).unwrap();
    u.frame(vec![]);
    assert!(u.app.ui.diagram_text.is_none());
}
