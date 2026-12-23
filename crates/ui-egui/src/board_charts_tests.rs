//! Charts in the UI: the toolbar's picker, the bar over one, and the window its data is typed in.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use figcraft_doc::{Chart, ChartKind, NodeId};
use figcraft_engine::Session;
use figcraft_engine::board_chart::chart_of;
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::live_tests::{flat, has_text, text_center};

fn click(u: &mut Ui, p: Pos2) {
    for pressed in [true, false] {
        u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }
    u.frame(vec![]);
}

fn key(u: &mut Ui, key: Key) {
    for pressed in [true, false] {
        u.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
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

fn chart(u: &Ui) -> (NodeId, Chart) {
    let doc = u.app.session.doc().unwrap();
    let id = doc.nodes().find(|n| chart_of(doc, n.id).is_some()).expect("a chart").id;
    (id, chart_of(doc, id).unwrap().clone())
}

fn focus(u: &mut Ui, row: usize, col: usize) {
    // From the selected cell's field, by the sizes the grid draws at.
    u.frame(vec![]);
    let at = grid_at(u, row, col);
    click(u, at);
    u.frame(vec![]);
    assert_eq!(u.app.ui.chart_data.as_ref().map(crate::chart_data::ChartData::cursor), Some((row, col)));
}

/// The middle of a cell.
fn grid_at(u: &Ui, row: usize, col: usize) -> Pos2 {
    u.app.ui.chart_data.as_ref().and_then(|d| crate::chart_data::cell_rect(&u.ctx, d, (row, col))).expect("the grid shows").center()
}

fn held(u: &mut Ui, k: Key, modifiers: Modifiers) {
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers }]);
    u.frame(vec![]);
}

fn with_data(cells: serde_json::Value) -> Ui {
    let mut u = board();
    u.app.session.execute("board.chart", &json!({"cells": cells, "edit": true})).unwrap();
    u.app.handle_ui_requests();
    u.frame(vec![]);
    u.frame(vec![]);
    u
}

#[test]
fn the_picker_places_every_kind_and_opens_its_data() {
    let mut u = board();
    let p = crate::toolbar::bar_rect(&u.app, &u.ctx);
    // Left of the templates', the themes' and the Design panel's buttons.
    let at = pos2(p.max.x - 8.0 - 3.0 * (32.0 + 8.0) - 16.0, p.center().y);
    click(&mut u, at);
    assert_eq!(u.app.ui.tool_flyout, Some("board_charts"));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    for kind in ChartKind::ALL {
        assert!(has_text(&shapes, kind.label()), "{} in the picker", kind.id());
    }
    let pictures = shapes.iter().filter(|s| matches!(s, egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default())).count();
    assert!(pictures >= ChartKind::ALL.len(), "each has its picture ({pictures})");
    click(&mut u, text_center(&shapes, "Timeline"));
    assert_eq!(u.app.ui.tool_flyout, None);
    assert_eq!(chart(&u).1.kind, ChartKind::Timeline);
    assert_eq!(u.app.ui.chart_data.as_ref().map(|d| d.id), Some(chart(&u).0), "its data is open");
    let shapes = flat(&u.frame_output(vec![]).shapes);
    assert!(has_text(&shapes, "Chart data") && has_text(&shapes, "Kickoff"));
}

#[test]
fn what_is_typed_or_pasted_in_the_data_is_drawn() {
    // The first value is selected: typing takes its place at once.
    let mut u = with_data(json!([["", "Sales"], ["Q1", 3], ["Q2", 4]]));
    u.frame(vec![Event::Text("12".into())]);
    assert_eq!(chart(&u).1.cell(0, 0), "3", "not while it is being typed");
    key(&mut u, Key::Enter);
    assert_eq!(chart(&u).1.cell(0, 0), "12");
    // Enter went to the next one; an arrow leaves a cell too.
    u.frame(vec![Event::Text("5".into())]);
    key(&mut u, Key::ArrowDown);
    assert_eq!(chart(&u).1.cell(1, 0), "5");
    // The row after the last is there to type in, and a change is one step to undo.
    focus(&mut u, 3, 0);
    u.frame(vec![Event::Text("Q3".into())]);
    key(&mut u, Key::Tab);
    assert_eq!((chart(&u).1.rows(), chart(&u).1.row_name(2)), (3, "Q3"));
    held(&mut u, Key::Z, Modifiers::COMMAND);
    u.frame(vec![]);
    assert_eq!(chart(&u).1.rows(), 2);
    held(&mut u, Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(chart(&u).1.rows(), 3);
    held(&mut u, Key::Z, Modifiers::COMMAND);
    u.frame(vec![]);
    // Cells from a spreadsheet fill it from the cell they are pasted in.
    focus(&mut u, 0, 1);
    u.frame(vec![Event::Paste("2025\t2026\r\n10\t$20\r\n30\t40\r\n".into())]);
    u.frame(vec![]);
    let c = chart(&u).1;
    assert_eq!((c.series(), c.series_name(1), c.cell(0, 1), c.cell(1, 0), c.row_name(0)), (2, "2026", "$20", "30", "Q1"));
    assert_eq!(u.app.session.doc().unwrap().nodes().filter(|n| matches!(n.board, Some(figcraft_doc::BoardItem::Table))).count(), 0);
    // Escape gives up what is being typed, and then closes the window.
    focus(&mut u, 1, 0);
    u.frame(vec![Event::Text("First".into())]);
    key(&mut u, Key::Escape);
    assert!(u.app.ui.chart_data.is_some());
    assert_eq!(chart(&u).1.row_name(0), "Q1");
    key(&mut u, Key::Escape);
    assert!(u.app.ui.chart_data.is_none());
}

#[test]
fn quick_typing_goes_to_the_cells_it_was_meant_for() {
    let mut u = with_data(json!([["", "Sales"], ["Q1", 3], ["Q2", 4]]));
    let press = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    // All in one frame, as a slow one gets it.
    let text = |t: &str| Event::Text(t.into());
    u.frame(vec![text("5"), text("5"), press(Key::Enter), text("8"), text("0"), press(Key::Tab), text("x"), press(Key::Enter)]);
    for _ in 0..8 {
        u.frame(vec![]);
    }
    let c = chart(&u).1;
    assert_eq!((c.cell(0, 0), c.cell(1, 0), c.row_name(2)), ("55", "80", "x"));
}

#[test]
fn cells_are_selected_copied_cleared_and_edited_in_place() {
    let mut u = with_data(json!([["", "a", "b"], ["x", 1, 2], ["y", 3, 4], ["z", 5, 6]]));
    // A drag selects a range.
    let (from, to) = (grid_at(&u, 1, 1), grid_at(&u, 2, 2));
    let press = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    u.frame(vec![Event::PointerMoved(from), press(from, true)]);
    u.frame(vec![Event::PointerMoved(from.lerp(to, 0.5))]);
    u.frame(vec![Event::PointerMoved(to)]);
    u.frame(vec![press(to, false)]);
    u.frame(vec![]);
    let out = u.frame_output(vec![Event::Copy]);
    let copied = out.platform_output.commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None });
    assert_eq!(copied.as_deref(), Some("1\t2\n3\t4"));
    key(&mut u, Key::Delete);
    let c = chart(&u).1;
    assert_eq!((c.cell(0, 0), c.cell(1, 1), c.cell(2, 0)), ("", "", "5"));
    assert!(chart_of(u.app.session.doc().unwrap(), chart(&u).0).is_some(), "the chart itself stays");
    // A double-click puts the caret at the end of what is there.
    let at = grid_at(&u, 3, 1);
    click(&mut u, at);
    click(&mut u, at);
    u.frame(vec![Event::Text("7".into())]);
    key(&mut u, Key::Enter);
    assert_eq!(chart(&u).1.cell(2, 0), "57");
    // A right click opens the menu for the row.
    let at = grid_at(&u, 2, 1);
    for pressed in [true, false] {
        u.frame(vec![
            Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE },
        ]);
    }
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    click(&mut u, text_center(&shapes, "Remove row"));
    let c = chart(&u).1;
    assert_eq!((c.rows(), c.row_name(1)), (2, "z"));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    click(&mut u, text_center(&shapes, "Swap rows and columns"));
    assert_eq!((chart(&u).1.rows(), chart(&u).1.series_name(1)), (2, "z"));
}

#[test]
fn someone_elses_cells_stay_when_mine_are_put_in() {
    let mut u = with_data(json!([["", "a"], ["x", 1], ["y", 2]]));
    focus(&mut u, 1, 1);
    u.frame(vec![Event::Text("9".into())]);
    u.app.session.execute("board.chartEdit", &json!({"cells": [["", "a"], ["x", 1], ["y", 7]]})).unwrap();
    key(&mut u, Key::Enter);
    let c = chart(&u).1;
    assert_eq!((c.cell(0, 0), c.cell(1, 0)), ("9", "7"));
}

#[test]
fn the_bar_changes_the_kind_and_a_double_click_opens_the_data() {
    let mut u = board();
    let made = u.app.session.execute("board.chart", &json!({"width": 300, "height": 200})).unwrap();
    u.frame(vec![]);
    u.frame(vec![]);
    // In the bar: the layer has the same name.
    let bar = u.ctx.memory(|m| m.area_rect(egui::Id::unique("board_bar"))).expect("the bar shows for a chart");
    click(&mut u, pos2(bar.min.x + 8.0 + crate::board_bar::COLOR_PART_W + 40.0, bar.center().y));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    click(&mut u, text_center(&shapes, "    Donut chart"));
    assert_eq!(chart(&u).1.kind, ChartKind::Donut);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    click(&mut u, text_center(&shapes, "Edit data"));
    assert!(u.app.ui.chart_data.is_some());
    key(&mut u, Key::Escape);
    assert!(u.app.ui.chart_data.is_none());
    // Enter on a selected chart does too.
    u.app.run("select.set", json!({"ids": [made["id"]]}));
    u.frame(vec![]);
    key(&mut u, Key::Enter);
    assert!(u.app.ui.chart_data.is_some());
    // And a double-click.
    u.app.ui.chart_data = None;
    let doc = u.app.session.doc().unwrap();
    let c = doc.world_bounds(chart(&u).0).unwrap().center();
    let at = u.app.to_screen(c.x, c.y);
    click(&mut u, at);
    click(&mut u, at);
    assert!(u.app.ui.chart_data.is_some());
}

#[test]
fn what_the_host_offers_is_in_the_picker_and_asks_the_host() {
    let mut u = board();
    let p = crate::toolbar::bar_rect(&u.app, &u.ctx);
    let at = pos2(p.max.x - 8.0 - 3.0 * (32.0 + 8.0) - 16.0, p.center().y);
    click(&mut u, at);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    assert!(!has_text(&shapes, "Street map") && !has_text(&shapes, "Chart from analysis"), "no host offers them");
    u.app.ui.host_offers = crate::HostOffer::ALL.to_vec();
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    assert!(has_text(&shapes, "Chart from analysis"));
    let layers = u.app.session.doc().unwrap().nodes().count();
    click(&mut u, text_center(&shapes, "Street map"));
    assert_eq!((u.app.ui.host_pick, u.app.ui.tool_flyout), (Some(crate::HostOffer::StreetMap), None));
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers, "the host places it");
}
