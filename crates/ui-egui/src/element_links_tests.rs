//! The circles of links on board elements, driven through egui headless: a click, two, a drag, the
//! card, the window, and what someone who may only look can do.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use figcraft_doc::{LinkTo, NodeId, link_of};
use figcraft_engine::Session;
use figcraft_engine::element_link::spot;
use serde_json::json;

use crate::element_links::{search, typed_address};
use crate::layers_drag_tests::Ui;
use crate::live_tests::{flat, has_text};

const URL: &str = "https://example.com/plan";

/// A board with two notes; the first links to the second when `url` is none.
fn board(url: Option<&str>) -> (Ui, NodeId, NodeId) {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    let mut note = |x: i32, text: &str| {
        let made = s.execute("board.sticky", &json!({"x": x, "y": 0, "text": text})).unwrap();
        figcraft_engine::params::id_of(&made["id"]).unwrap()
    };
    let (a, b) = (note(0, "Plan"), note(9000, "Budget"));
    let to = url.map_or_else(|| json!({"id": a, "to": b}), |u| json!({"id": a, "url": u}));
    s.execute("board.elementLink", &to).unwrap();
    s.set_selection(vec![]);
    let mut u = Ui::new(s);
    let view = &mut u.app.session.ds_mut().unwrap().view;
    (view.cx, view.cy, view.zoom) = (100.0, 100.0, 1.0);
    u.frame(vec![]);
    (u, a, b)
}

/// The middle of the circle on `id`.
fn circle(u: &Ui, id: NodeId) -> Pos2 {
    let doc = u.app.session.doc().unwrap();
    let s = spot(doc, id, link_of(doc.node(id).unwrap()).unwrap().at).unwrap();
    u.app.to_screen(s.at.x, s.at.y) + vec2(s.off.x as f32, s.off.y as f32) * 6.0
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn click(u: &mut Ui, at: Pos2) {
    u.frame(vec![Event::PointerMoved(at)]);
    u.frame(vec![button(at, true)]);
    u.frame(vec![button(at, false)]);
}

fn rest(u: &mut Ui) {
    for _ in 0..40 {
        u.frame(vec![]);
    }
}

fn shows(u: &mut Ui, text: &str) -> bool {
    has_text(&flat(&u.frame_output(vec![]).shapes), text)
}

fn view(u: &Ui) -> (f64, f64) {
    let v = &u.app.session.ds().unwrap().view;
    (v.cx, v.cy)
}

#[test]
fn one_click_opens_the_card_once_it_cannot_be_two() {
    let (mut u, a, _) = board(None);
    let at = circle(&u, a);
    let was = view(&u);
    click(&mut u, at);
    assert_eq!(u.app.ui.links.open_card(), None, "it may still be the first of two");
    rest(&mut u);
    assert_eq!(u.app.ui.links.open_card(), Some(a));
    assert!(shows(&mut u, "Budget") && shows(&mut u, "On this page") && shows(&mut u, "Go to element"));
    assert_eq!(view(&u), was);
    assert!(u.app.session.selection().is_empty(), "the note under it stays unselected");
    // A click outside closes it, and so does Escape.
    click(&mut u, at + vec2(-400.0, 250.0));
    assert_eq!(u.app.ui.links.open_card(), None);
    click(&mut u, at);
    rest(&mut u);
    u.frame(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    u.frame(vec![]);
    assert_eq!(u.app.ui.links.open_card(), None);
}

#[test]
fn two_quick_clicks_follow_the_link_and_no_card_opens() {
    let (mut u, a, b) = board(None);
    let at = circle(&u, a);
    click(&mut u, at);
    click(&mut u, at);
    assert_eq!(u.app.ui.links.open_card(), None);
    // The view glides there: on its way a moment later, then there to stay.
    let c = u.app.session.doc().unwrap().world_bounds(b).unwrap().center();
    let from = view(&u).0;
    for _ in 0..15 {
        u.frame(vec![]);
    }
    let between = view(&u).0;
    assert!(from < between && between < c.x, "{from} {between} {}", c.x);
    rest(&mut u);
    assert_eq!(view(&u), (c.x, c.y));
    assert_eq!(u.app.ui.links.open_card(), None);
}

#[test]
fn a_press_or_a_scroll_on_the_way_stops_the_view_there() {
    for scroll in [false, true] {
        let (mut u, a, b) = board(None);
        let at = circle(&u, a);
        click(&mut u, at);
        click(&mut u, at);
        for _ in 0..10 {
            u.frame(vec![]);
        }
        if scroll {
            u.app.session.ds_mut().unwrap().view.cy += 40.0;
        } else {
            u.frame(vec![button(at, true)]);
            u.frame(vec![button(at, false)]);
        }
        u.frame(vec![]);
        let stopped = view(&u);
        rest(&mut u);
        assert_eq!(view(&u), stopped);
        assert!(stopped.0 < u.app.session.doc().unwrap().world_bounds(b).unwrap().center().x);
    }
}

#[test]
fn a_drag_moves_the_circle_and_opens_nothing() {
    let (mut u, a, _) = board(None);
    let at = circle(&u, a);
    let to = at + vec2(-80.0, 90.0);
    u.frame(vec![Event::PointerMoved(at)]);
    u.frame(vec![button(at, true)]);
    u.frame(vec![Event::PointerMoved(at + vec2(-20.0, 20.0))]);
    u.frame(vec![Event::PointerMoved(to)]);
    u.frame(vec![button(to, false)]);
    rest(&mut u);
    assert!(circle(&u, a).distance(to) < 1.0);
    assert_eq!(u.app.ui.links.open_card(), None);
    // One step to undo, and the note itself never moved.
    let x = u.app.session.doc().unwrap().node(a).unwrap().transform.translation().x;
    assert_eq!(x, 0.0);
    u.app.session.execute("edit.undo", &json!({})).unwrap();
    assert!(circle(&u, a).distance(at) < 1.0);
}

#[test]
fn a_finger_that_lifts_still_clicks() {
    let (mut u, a, _) = board(None);
    let at = circle(&u, a);
    let touch = |phase| Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos: at, force: None };
    u.frame(vec![touch(egui::TouchPhase::Start), Event::PointerMoved(at), button(at, true)]);
    u.frame(vec![touch(egui::TouchPhase::End), button(at, false), Event::PointerGone]);
    rest(&mut u);
    assert_eq!(u.app.ui.links.open_card(), Some(a));
}

#[test]
fn a_web_address_shows_where_it_goes() {
    let (mut u, a, _) = board(Some("https://google.com@example.com/plan"));
    let at = circle(&u, a);
    click(&mut u, at);
    rest(&mut u);
    assert!(shows(&mut u, "example.com") && shows(&mut u, "Open in new window") && !shows(&mut u, "Loading preview…"));
}

#[test]
fn a_deleted_target_is_said_and_can_be_changed_or_removed() {
    let (mut u, a, b) = board(None);
    u.app.session.execute("edit.delete", &json!({"ids": [b]})).unwrap();
    let at = circle(&u, a);
    click(&mut u, at);
    click(&mut u, at);
    rest(&mut u);
    for label in ["What this link goes to was deleted", "Change", "Remove"] {
        assert!(shows(&mut u, label), "{label}");
    }
}

#[test]
fn someone_who_may_only_look_follows_but_changes_nothing() {
    let (mut h, _) = crate::live_tests::Harness::new();
    h.app.session.execute("file.newBoard", &json!({})).unwrap();
    let mut note = |x: i32| {
        let made = h.app.session.execute("board.sticky", &json!({"x": x, "y": 0})).unwrap();
        figcraft_engine::params::id_of(&made["id"]).unwrap()
    };
    let (a, b) = (note(0), note(9000));
    h.app.session.execute("board.elementLink", &json!({"id": a, "to": b})).unwrap();
    crate::live_server_tests::joined(&mut h, figcraft_engine::live::Access::View);
    let look = |h: &mut crate::live_tests::Harness| {
        let view = &mut h.app.session.ds_mut().unwrap().view;
        (view.cx, view.cy, view.zoom) = (100.0, 100.0, 1.0);
        h.frames(2);
        let doc = h.app.session.doc().unwrap();
        let s = spot(doc, a, link_of(doc.node(a).unwrap()).unwrap().at).unwrap();
        h.app.to_screen(s.at.x, s.at.y) + vec2(s.off.x as f32, s.off.y as f32) * 6.0
    };
    let at = look(&mut h);
    let away = at + vec2(-60.0, 60.0);
    h.frame(vec![Event::PointerMoved(at)]);
    h.frame(vec![button(at, true)]);
    h.frame(vec![Event::PointerMoved(away)]);
    h.frame(vec![button(away, false)]);
    assert_eq!(look(&mut h), at, "it stays");
    h.click(at);
    let shapes = h.frames(40);
    assert_eq!(h.app.ui.links.open_card(), Some(a));
    assert!(has_text(&shapes, "Go to element") && !has_text(&shapes, "Remove"));
    h.click(at);
    h.click(at);
    h.frames(60);
    let c = h.app.session.doc().unwrap().world_bounds(b).unwrap().center();
    let view = &h.app.session.ds().unwrap().view;
    assert_eq!((view.cx, view.cy), (c.x, c.y));
}

#[test]
fn the_window_takes_an_address_or_an_element() {
    let (mut u, a, b) = board(None);
    let open = |u: &mut Ui, id: NodeId| {
        u.app.session.execute("board.elementLinkEdit", &json!({"id": id})).unwrap();
        u.app.handle_ui_requests();
        rest(u);
    };
    let enter = |u: &mut Ui| {
        u.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        u.frame(vec![]);
    };
    let to = |u: &Ui, id: NodeId| link_of(u.app.session.doc().unwrap().node(id).unwrap()).map(|l| l.to);
    open(&mut u, b);
    assert!(shows(&mut u, "Add link"));
    u.frame(vec![Event::Text("example.com/plan".into())]);
    enter(&mut u);
    assert_eq!(to(&u, b), Some(LinkTo::Url(URL.into())));
    assert!(u.app.ui.links.editor.is_none());
    open(&mut u, b);
    u.frame(vec![Event::Text("pla".into())]);
    enter(&mut u);
    assert_eq!(to(&u, b), Some(LinkTo::Node(a)));
    // Picked on the board: the note under the pointer.
    u.app.session.execute("board.elementLinkRemove", &json!({"id": b})).unwrap();
    open(&mut u, b);
    if let Some(e) = &mut u.app.ui.links.editor {
        e.picking = true;
    }
    u.frame(vec![]);
    let middle = u.app.to_screen(60.0, 60.0);
    click(&mut u, middle);
    assert_eq!(to(&u, b), Some(LinkTo::Node(a)));
    assert!(u.app.session.selection().is_empty());
}

#[test]
fn the_bar_of_one_selected_element_offers_a_link() {
    let (mut u, _, b) = board(None);
    u.app.session.set_selection(vec![b]);
    assert_eq!(crate::element_links::on_selection(&u.app), Some(false));
    u.app.session.set_selection(vec![]);
    assert_eq!(crate::element_links::on_selection(&u.app), None);
    u.frame(vec![]);
}

#[test]
fn typed_addresses_and_words_are_told_apart() {
    assert_eq!(typed_address(" example.com/a ").as_deref(), Some("https://example.com/a"));
    assert_eq!(typed_address("mailto:ann@example.com").as_deref(), Some("mailto:ann@example.com"));
    for words in ["Budget", "v1.2", "javascript:alert(1)", "e.g. this", "ann@example.com", ""] {
        assert_eq!(typed_address(words), None, "{words}");
    }
    let (u, a, b) = board(None);
    let ds = u.app.session.ds().unwrap();
    let names = |q: &str| search(&ds.doc, ds.page, a, q).into_iter().map(|f| f.id).collect::<Vec<_>>();
    assert_eq!(names(""), [ds.page]);
    assert_eq!(names("bud"), [b]);
    assert!(names("plan").is_empty(), "not the element the link is on");
}

/// How large the dot in the middle of `at` is drawn.
fn size(u: &mut Ui, at: Pos2) -> f32 {
    let dots = flat(&u.frame_output(vec![]).shapes).into_iter().filter_map(|s| match s {
        egui::Shape::Circle(c) if c.center.distance(at) < 0.5 && c.fill.is_opaque() => Some(c.radius),
        _ => None,
    });
    dots.fold(0.0, f32::max)
}

#[test]
fn a_dot_grows_under_the_pointer_and_shrinks_again_little_by_little() {
    let (mut u, a, _) = board(None);
    let at = circle(&u, a);
    u.frame(vec![Event::PointerMoved(at + vec2(200.0, 200.0))]);
    rest(&mut u);
    let small = size(&mut u, at);
    u.frame(vec![Event::PointerMoved(at)]);
    u.frame(vec![]);
    let between = size(&mut u, at);
    rest(&mut u);
    let large = size(&mut u, at);
    assert!(small < between && between < large, "{small} {between} {large}");
    u.frame(vec![Event::PointerMoved(at + vec2(200.0, 200.0))]);
    u.frame(vec![]);
    let back = size(&mut u, at);
    assert!(small < back && back < large, "{small} {back} {large}");
    rest(&mut u);
    assert_eq!(size(&mut u, at), small);
}

/// A page the editor is in, which can say what an address is.
struct Host;

impl crate::services::Services for Host {
    fn link_preview(&mut self, _url: &str) -> bool {
        true
    }
}

fn png(w: u32, h: u32) -> String {
    use base64::Engine as _;
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    base64::engine::general_purpose::STANDARD.encode(out.into_inner())
}

#[test]
fn the_card_shows_what_the_page_says_and_its_pictures() {
    let (mut u, a, _) = board(Some(URL));
    u.app.services = Box::new(Host);
    let at = circle(&u, a);
    click(&mut u, at);
    rest(&mut u);
    assert!(shows(&mut u, "example.com") && shows(&mut u, "Loading preview…"));
    // Another app's texture than the text's: a picture.
    let pictures = |u: &mut Ui| {
        let drawn = flat(&u.frame_output(vec![]).shapes);
        drawn
            .iter()
            .filter(|s| matches!(s, egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b| b.fill_texture_id != egui::TextureId::default())))
            .count()
    };
    assert_eq!(pictures(&mut u), 0);
    let mut say = |u: &mut Ui, icon: &str, picture: &str| {
        let about = json!({"url": URL, "title": "The plan", "text": "What we ship", "site": "Example", "icon": icon, "picture": picture});
        u.app.run("board.elementLinkAbout", about);
        u.app.handle_ui_requests();
        rest(u);
    };
    say(&mut u, "", "");
    assert!(shows(&mut u, "The plan") && shows(&mut u, "What we ship") && shows(&mut u, "Example") && shows(&mut u, URL));
    assert_eq!(pictures(&mut u), 0);
    say(&mut u, &png(32, 32), &png(600, 315));
    assert_eq!(pictures(&mut u), 2);
    // What is no picture, or is far too large a one, is left out and the words stay.
    say(&mut u, "bm90IGEgcGljdHVyZQ==", &png(3000, 10));
    assert_eq!(pictures(&mut u), 0);
    assert!(shows(&mut u, "The plan"));
}
