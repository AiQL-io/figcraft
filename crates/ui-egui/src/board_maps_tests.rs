//! Maps in the UI: the picker's, and the window their places are typed in.

use egui::{Event, Key, Modifiers};
use figcraft_doc::{BoardMap, MapShow, NodeId};
use figcraft_engine::Session;
use figcraft_engine::board_map::map_of;
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::live_tests::{flat, has_text};

fn opened(show: MapShow) -> Ui {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    let mut u = Ui::new(s);
    u.frame(vec![]);
    u.app.session.execute("board.map", &json!({"show": show.id(), "edit": true})).unwrap();
    u.app.handle_ui_requests();
    u.frame(vec![]);
    u.frame(vec![]);
    u
}

fn map(u: &Ui) -> (NodeId, BoardMap) {
    let doc = u.app.session.doc().unwrap();
    doc.nodes().find_map(|n| Some((n.id, map_of(doc, n.id)?.clone()))).expect("a map")
}

fn write(u: &mut Ui, text: &str) {
    for pressed in [true, false] {
        u.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed, repeat: false, modifiers: Modifiers::COMMAND }]);
    }
    u.frame(vec![Event::Paste(text.into())]);
    u.frame(vec![]);
}

#[test]
fn the_places_typed_are_on_the_map_and_an_unknown_one_says_so() {
    let mut u = opened(MapShow::Countries);
    write(&mut u, "UK: 5\nNowhereland");
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let why = u.app.ui.diagram_text.as_ref().and_then(|d| d.wrong.clone()).expect("it says why");
    assert!(why.contains('2') && has_text(&shapes, &why), "{why}");
    write(&mut u, "UK: 5");
    // Drawn while the window stays open: what was typed isn't rewritten the map's way.
    for _ in 0..60 {
        u.frame(vec![]);
    }
    assert_eq!(u.app.ui.diagram_text.as_ref().map(|d| d.text.as_str()), Some("UK: 5"));
    let ctx = u.ctx.clone();
    crate::diagram_text::close(&mut u.app, &ctx);
    let m = map(&u).1;
    assert_eq!(m.places.iter().map(|p| (p.country.as_str(), p.value.as_str())).collect::<Vec<_>>(), [("GB", "5")]);
}

#[test]
fn the_bar_over_a_map_offers_its_places() {
    let mut u = opened(MapShow::Pins);
    let ctx = u.ctx.clone();
    crate::diagram_text::close(&mut u.app, &ctx);
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    for label in ["Map with pins", "Area", "Edit places"] {
        assert!(has_text(&shapes, label), "{label}");
    }
}

#[test]
fn the_streets_of_a_map_are_changed_where_the_host_has_others() {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    let mut u = Ui::new(s);
    u.frame(vec![]);
    let base = json!({"credit": "Us", "layers": [{"name": "major", "paths": [[0, 3000, 9000, 0]]}]});
    let area = json!({"west": 20.0, "south": 10.0, "east": 20.1, "north": 10.06});
    u.app.session.execute("board.map", &json!({"places": [], "area": area, "base": base})).unwrap();
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    assert!(has_text(&shapes, "Edit places") && !has_text(&shapes, "Change area"));
    u.app.ui.host_offers = vec![crate::HostOffer::StreetMap];
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let at = crate::live_tests::text_center(&shapes, "Change area");
    for pressed in [true, false] {
        u.frame(vec![
            Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE },
        ]);
    }
    assert_eq!(u.app.ui.host_pick, Some(crate::HostOffer::StreetMap));
}
