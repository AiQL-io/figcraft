//! Boards in the UI: the toolbar's theme gallery, swatches in the theme's colours, and sections
//! drawn light on a light page whatever the interface.

use egui::{Event, Modifiers, PointerButton, Pos2, pos2};
use figcraft_doc::{NodeId, NodeKind};
use figcraft_engine::Session;
use figcraft_engine::board_theme::{THEMES, current};
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::live_tests::{flat, has_text, text_center};

fn click(u: &mut Ui, p: Pos2) {
    for pressed in [true, false] {
        u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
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

fn theme(u: &Ui) -> Option<&'static str> {
    current(u.app.session.doc().unwrap(), u.app.session.page().unwrap()).map(|t| t.id)
}

#[test]
fn the_gallery_gives_the_board_a_theme_and_stays_open() {
    let mut u = board();
    let bar = crate::toolbar::bar_rect(&u.app, &u.ctx);
    // Between the templates' and the Design panel's buttons.
    let at = pos2(bar.max.x - 8.0 - 32.0 - 8.0 - 16.0, bar.center().y);
    click(&mut u, at);
    assert_eq!(u.app.ui.tool_flyout, Some("board_themes"));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    for name in THEMES.iter().map(|t| t.name).chain(["No theme"]) {
        assert!(has_text(&shapes, name), "{name} in the gallery");
    }
    for name in ["Nocturne", "Coral Reef"] {
        click(&mut u, text_center(&shapes, name));
        assert_eq!(u.app.ui.tool_flyout, Some("board_themes"), "still open, to try another");
    }
    assert_eq!(theme(&u), Some("coralReef"));
    click(&mut u, text_center(&shapes, "No theme"));
    assert_eq!(theme(&u), None);
    u.frame(vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert_eq!(u.app.ui.tool_flyout, None);
}

#[test]
fn swatches_show_the_themes_colours() {
    use crate::board_bar::{Mark, choices};
    use crate::toolbar::Options;
    let mut u = board();
    let shown = |u: &Ui| {
        let swatches = figcraft_engine::board_theme::swatches(&u.app.session);
        choices(Options::Colors, &u.app.session.tool.board, u.app.session.tool.tool, &swatches)
    };
    assert_eq!(shown(&u)[0].label, "Yellow");
    u.app.run("board.theme", json!({"name": "slate"}));
    let slate = THEMES.iter().find(|t| t.id == "slate").unwrap();
    let first = &shown(&u)[0];
    assert!(matches!(first.mark, Mark::Color(c) if c == slate.color(0)));
    assert_eq!((first.label, &first.params), ("Theme color 1", &json!({"color": "yellow"})));
}

#[test]
fn sections_go_dark_with_the_interface_only_on_a_dark_page() {
    let mut u = board();
    let dark = |u: &Ui| crate::canvas::render::dark_page(u.app.session.doc().unwrap(), u.app.session.page().unwrap());
    let page: NodeId = u.app.session.page().unwrap();
    assert!(!dark(&u), "a board's page is light in a dark interface too");
    u.app.run("board.theme", json!({"name": "nocturne"}));
    assert!(dark(&u));
    assert!(matches!(u.app.session.doc().unwrap().node(page).unwrap().kind, NodeKind::Page { .. }));
}
