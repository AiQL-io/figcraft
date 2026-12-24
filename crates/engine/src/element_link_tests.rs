//! Links on board elements: what they stick to, where they go, and what happens to them when the
//! elements at either end are moved, copied or deleted.

use figcraft_doc::{Document, ELEMENT_LINK_KEY, ElementLink, LinkTo, NodeId, link_of};
use figcraft_geom::Point;
use serde_json::{Value, json};

use crate::Session;
use crate::element_link::{owner, shown_on, spot};

const URL: &str = "https://example.com/a";

fn board() -> Session {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    s
}

fn make(s: &mut Session, cmd: &str, p: Value) -> NodeId {
    let made = s.execute(cmd, &p).unwrap();
    crate::params::id_of(&made["id"]).unwrap()
}

fn sticky(s: &mut Session, x: f64, text: &str) -> NodeId {
    make(s, "board.sticky", json!({"x": x, "y": 0, "text": text}))
}

fn link(doc: &Document, id: NodeId) -> Option<ElementLink> {
    link_of(doc.node(id).unwrap())
}

fn to(s: &Session, id: NodeId) -> Option<LinkTo> {
    link(s.doc().unwrap(), id).map(|l| l.to)
}

/// Where the circle on `id` is on the page.
fn at(s: &Session, id: NodeId) -> Point {
    let doc = s.doc().unwrap();
    spot(doc, id, link(doc, id).unwrap().at).unwrap().at
}

fn near(a: Point, b: Point) -> bool {
    (a - b).hypot() < 0.01
}

fn links(s: &mut Session) -> Vec<Value> {
    s.execute("board.elementLinks", &json!({})).unwrap()["links"].as_array().unwrap().clone()
}

#[test]
fn a_link_goes_on_any_element_and_comes_off() {
    let mut s = board();
    let note = sticky(&mut s, 0.0, "One");
    let other = sticky(&mut s, 600.0, "Two");
    let mut all = vec![note];
    all.push(make(&mut s, "board.shape", json!({"x": 0, "y": 400, "text": "Shape"})));
    all.push(make(&mut s, "board.connector", json!({"from": note, "to": other})));
    all.push(make(&mut s, "board.table", json!({"x": 0, "y": 800})));
    all.push(make(&mut s, "board.chart", json!({"x": 600, "y": 800})));
    all.push(make(&mut s, "board.map", json!({"places": ["Berlin"], "x": 1200, "y": 800})));
    for id in &all {
        s.execute("board.elementLink", &json!({"id": id, "url": URL})).unwrap();
        assert_eq!(to(&s, *id), Some(LinkTo::Url(URL.into())));
    }
    let page = s.page().unwrap();
    assert_eq!(shown_on(s.doc().unwrap(), page).len(), all.len());
    assert_eq!(links(&mut s).len(), all.len());
    s.execute("board.elementLinkRemove", &json!({"ids": all})).unwrap();
    assert!(links(&mut s).is_empty());
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(links(&mut s).len(), all.len());
}

#[test]
fn a_part_of_an_element_stands_for_the_whole() {
    let mut s = board();
    let note = sticky(&mut s, 0.0, "One");
    let text = crate::board::text_of(s.doc().unwrap(), note).unwrap();
    s.execute("board.elementLink", &json!({"id": text, "url": URL})).unwrap();
    assert!(link(s.doc().unwrap(), note).is_some() && link(s.doc().unwrap(), text).is_none());
    let table = make(&mut s, "board.table", json!({"x": 0, "y": 800}));
    let doc = s.doc().unwrap();
    assert!(doc.subtree(table).into_iter().all(|part| owner(doc, part) == table));
}

#[test]
fn only_what_may_be_followed_is_linked() {
    let mut s = board();
    let note = sticky(&mut s, 0.0, "One");
    let page = s.page().unwrap();
    for bad in [
        json!({"id": note}),
        json!({"id": note, "url": "javascript:alert(1)"}),
        json!({"id": note, "url": "example.com"}),
        json!({"id": note, "url": URL, "to": page}),
        json!({"id": note, "to": note}),
        json!({"id": note, "to": 999_999}),
        json!({"id": page, "url": URL}),
        json!({"id": note, "url": URL, "position": "middle of nowhere"}),
    ] {
        assert!(s.execute("board.elementLink", &bad).is_err(), "{bad}");
    }
    assert!(links(&mut s).is_empty());
    // Written past the command, it is no link, and following it does nothing.
    let sly = json!({"to": {"url": "javascript:alert(1)"}}).to_string();
    s.execute("node.set", &json!({"id": note, "props": {"pluginData": {ELEMENT_LINK_KEY: sly}}})).unwrap();
    assert!(links(&mut s).is_empty());
    assert!(s.execute("board.elementLinkOpen", &json!({"id": note})).is_err());
    assert!(s.ui_requests.is_empty());
}

#[test]
fn the_circle_stays_where_it_was_put_on_its_element() {
    let mut s = board();
    let note = sticky(&mut s, 0.0, "One");
    s.execute("board.elementLink", &json!({"id": note, "url": URL})).unwrap();
    let b = s.doc().unwrap().world_bounds(note).unwrap();
    // In the middle at first.
    assert!(near(at(&s, note), b.center()));
    assert_eq!(spot(s.doc().unwrap(), note, None).unwrap().off.hypot(), 0.0);
    // Put at a corner, it is off it, clear of the handle there; and it can go back.
    s.execute("board.elementLink", &json!({"id": note, "url": URL, "position": "top-right"})).unwrap();
    assert!(near(at(&s, note), Point::new(b.x1, b.y0)));
    let corner = link(s.doc().unwrap(), note).unwrap().at;
    let off = spot(s.doc().unwrap(), note, corner).unwrap().off;
    assert!(off.x > 0.0 && off.y < 0.0 && off.hypot() > 1.0);
    s.execute("board.elementLink", &json!({"id": note, "url": URL, "position": "middle"})).unwrap();
    assert!(near(at(&s, note), b.center()));

    let put = Point::new(b.x0 + b.width() * 0.25, b.y0 + b.height() * 0.5);
    s.execute("board.elementLinkMove", &json!({"id": note, "x": put.x, "y": put.y})).unwrap();
    assert!(near(at(&s, note), put));
    s.execute("node.set", &json!({"id": note, "props": {"x": 300, "y": 200}})).unwrap();
    assert!(near(at(&s, note), Point::new(300.0 + b.width() * 0.25, 200.0 + b.height() * 0.5)));
    s.execute("node.set", &json!({"id": note, "props": {"rotation": 90}})).unwrap();
    let turned = s.doc().unwrap().world_transform(note) * Point::new(b.width() * 0.25, b.height() * 0.5);
    assert!(near(at(&s, note), turned));
    // Far away, it stays near its element.
    s.execute("board.elementLinkMove", &json!({"id": note, "x": 90_000, "y": 90_000})).unwrap();
    let b = s.doc().unwrap().world_bounds(note).unwrap();
    assert!((at(&s, note) - Point::new(b.x1, b.y1)).hypot() < 100.0);
}

#[test]
fn a_circle_nobody_placed_keeps_off_the_text() {
    let mut s = board();
    let mut place = |cmd: &str, p: Value| {
        let id = make(&mut s, cmd, p);
        s.execute("board.elementLink", &json!({"id": id, "url": URL})).unwrap();
        let (b, c) = (s.doc().unwrap().world_bounds(id).unwrap(), at(&s, id));
        ((c.x - b.x0) / b.width(), (c.y - b.y0) / b.height())
    };
    let is = |(u, v): (f64, f64), (x, y): (f64, f64)| (u - x).abs() < 0.001 && (v - y).abs() < 0.001;
    let (middle, near_corner, corner) = ((0.5, 0.5), (0.9, 0.1), (1.0, 0.0));
    // A short note's text is at its top; an empty shape has none.
    assert!(is(place("board.sticky", json!({"x": 0, "y": 0, "text": "Plan"})), middle));
    assert!(is(place("board.shape", json!({"x": 400, "y": 0, "width": 220, "height": 160})), middle));
    // A shape's text is in its middle.
    let shape = json!({"x": 800, "y": 0, "width": 220, "height": 160, "text": "Website"});
    assert!(is(place("board.shape", shape), near_corner));
    // Text everywhere.
    let full = json!({"x": 1200, "y": 0, "width": 220, "height": 160, "text": "words and more words ".repeat(40)});
    assert!(is(place("board.shape", full), corner));
}

#[test]
fn on_a_connector_the_circle_stays_on_the_line() {
    let mut s = board();
    let (a, b) = (sticky(&mut s, 0.0, "One"), sticky(&mut s, 900.0, "Two"));
    let line = make(&mut s, "board.connector", json!({"from": a, "to": b, "style": "straight"}));
    s.execute("board.elementLink", &json!({"id": line, "url": URL})).unwrap();
    let bounds = |s: &Session| s.doc().unwrap().world_bounds(line).unwrap();
    let was = bounds(&s);
    s.execute("board.elementLinkMove", &json!({"id": line, "x": was.x0 + was.width() * 0.75, "y": was.y0 + 200.0})).unwrap();
    assert!((at(&s, line).x - (was.x0 + was.width() * 0.75)).abs() < 1.0 && (at(&s, line).y - was.y0).abs() < 1.0);
    s.execute("node.set", &json!({"id": b, "props": {"x": 1700}})).unwrap();
    let now = bounds(&s);
    assert!(now.width() > was.width() && (at(&s, line).x - (now.x0 + now.width() * 0.75)).abs() < 1.0);
}

#[test]
fn copies_link_to_each_other_and_the_originals_stay() {
    let mut s = board();
    let (a, b, c) = (sticky(&mut s, 0.0, "One"), sticky(&mut s, 600.0, "Two"), sticky(&mut s, 1200.0, "Three"));
    s.execute("board.elementLink", &json!({"id": a, "to": b})).unwrap();
    s.execute("board.elementLink", &json!({"id": b, "to": c})).unwrap();
    let known = |s: &Session| s.doc().unwrap().node(s.page().unwrap()).unwrap().children.clone();
    let check = |s: &Session, before: &[NodeId], how: &str| {
        let new: Vec<NodeId> = known(s).into_iter().filter(|i| !before.contains(i)).collect();
        assert_eq!(new.len(), 2, "{how}");
        assert_eq!(to(s, new[0]), Some(LinkTo::Node(new[1])), "{how}");
        // The one it goes to wasn't copied: it is still there.
        assert_eq!(to(s, new[1]), Some(LinkTo::Node(c)), "{how}");
        assert_eq!((to(s, a), to(s, b)), (Some(LinkTo::Node(b)), Some(LinkTo::Node(c))), "{how}");
    };
    let before = known(&s);
    s.execute("edit.duplicate", &json!({"ids": [a, b]})).unwrap();
    check(&s, &before, "duplicated");
    s.set_selection(vec![a, b]);
    s.execute("edit.copy", &json!({})).unwrap();
    let before = known(&s);
    s.execute("edit.paste", &json!({})).unwrap();
    check(&s, &before, "pasted");
}

#[test]
fn a_page_copied_whole_links_within_itself() {
    let mut s = board();
    let page = s.page().unwrap();
    let (a, b) = (sticky(&mut s, 0.0, "One"), sticky(&mut s, 600.0, "Two"));
    s.execute("board.elementLink", &json!({"id": a, "to": b})).unwrap();
    let copy = make(&mut s, "page.duplicate", json!({"id": page}));
    let doc = s.doc().unwrap();
    let kids = doc.node(copy).unwrap().children.clone();
    assert_eq!(link(doc, kids[0]).unwrap().to, LinkTo::Node(kids[1]));
}

#[test]
fn pasted_in_another_board_a_link_to_what_stayed_behind_is_lost() {
    let mut s = board();
    let (a, b) = (sticky(&mut s, 0.0, "One"), sticky(&mut s, 600.0, "Two"));
    s.execute("board.elementLink", &json!({"id": a, "to": b})).unwrap();
    s.set_selection(vec![a]);
    s.execute("edit.copy", &json!({})).unwrap();
    s.execute("file.newBoard", &json!({})).unwrap();
    // This board has elements with the same ids.
    sticky(&mut s, 0.0, "Else");
    sticky(&mut s, 600.0, "Else too");
    s.execute("edit.paste", &json!({})).unwrap();
    let found = links(&mut s);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["missing"], json!(true));
}

#[test]
fn a_link_outlives_what_it_goes_to_but_not_its_element() {
    let mut s = board();
    let (a, b) = (sticky(&mut s, 0.0, "One"), sticky(&mut s, 600.0, "Two"));
    s.execute("board.elementLink", &json!({"id": a, "to": b})).unwrap();
    s.execute("edit.delete", &json!({"ids": [b]})).unwrap();
    assert_eq!(links(&mut s)[0]["missing"], json!(true));
    assert!(s.execute("board.elementLinkOpen", &json!({"id": a})).is_err());
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(links(&mut s)[0]["toName"], json!("Two"));
    s.execute("edit.delete", &json!({"ids": [a]})).unwrap();
    assert!(links(&mut s).is_empty());
}

#[test]
fn following_a_link_shows_what_it_goes_to_on_its_page() {
    let mut s = board();
    let first = s.page().unwrap();
    let far = sticky(&mut s, 50_000.0, "Far");
    let second = make(&mut s, "page.add", json!({"name": "Second"}));
    s.execute("page.select", &json!({"id": second})).unwrap();
    let (a, b) = (sticky(&mut s, 0.0, "To the far one"), sticky(&mut s, 600.0, "To a page"));
    s.execute("board.elementLink", &json!({"id": a, "to": far})).unwrap();
    s.execute("board.elementLink", &json!({"id": b, "to": first})).unwrap();
    s.execute("board.elementLinkOpen", &json!({"id": a})).unwrap();
    assert_eq!(s.page().unwrap(), first);
    let view = &s.ds().unwrap().view;
    let c = s.doc().unwrap().world_bounds(far).unwrap().center();
    assert!((view.cx - c.x).abs() < 1.0 && (view.cy - c.y).abs() < 1.0);
    // Shown already, the view stays.
    let was = (view.cx, view.cy, view.zoom);
    s.ds_mut().unwrap().view.cx += 5.0;
    s.execute("board.elementLinkOpen", &json!({"id": a})).unwrap();
    assert_eq!(s.ds().unwrap().view.cx, was.0 + 5.0);
    s.execute("page.select", &json!({"id": second})).unwrap();
    s.execute("board.elementLinkOpen", &json!({"id": b})).unwrap();
    assert_eq!(s.page().unwrap(), first);
}

#[test]
fn one_batch_makes_elements_and_links_them() {
    let mut s = board();
    let steps = json!([
        {"command": "board.sticky", "params": {"x": 0, "y": 0, "text": "Plan"}, "as": "plan"},
        {"command": "board.sticky", "params": {"x": 600, "y": 0, "text": "Budget"}, "as": "budget"},
        {"command": "board.elementLink", "params": {"id": {"$ref": "plan"}, "to": {"$ref": "budget"}, "position": "bottom-left"}},
    ]);
    s.execute("command.batch", &json!({"commands": steps})).unwrap();
    let found = links(&mut s);
    assert_eq!((found[0]["name"].as_str(), found[0]["toName"].as_str()), (Some("Plan"), Some("Budget")));
}

#[test]
fn a_hidden_element_shows_no_circle() {
    let mut s = board();
    let page = s.page().unwrap();
    let a = sticky(&mut s, 0.0, "One");
    s.execute("board.elementLink", &json!({"id": a, "url": URL})).unwrap();
    s.execute("node.set", &json!({"id": a, "props": {"visible": false}})).unwrap();
    assert!(shown_on(s.doc().unwrap(), page).is_empty());
}

#[test]
fn what_a_page_says_of_itself_is_made_plain() {
    let mut s = board();
    s.execute("board.elementLinkAbout", &json!({"url": URL, "title": "A\n\u{0}title  here", "site": "x".repeat(500)})).unwrap();
    let said = s.ui_requests.pop().unwrap().data;
    assert_eq!(said["title"], json!("A title here"));
    assert!(said["site"].as_str().unwrap().len() < 100);
    assert!(s.execute("board.elementLinkAbout", &json!({"url": "javascript:x", "title": "A"})).is_err());
    // A picture too large for a card is left out.
    s.execute("board.elementLinkAbout", &json!({"url": URL, "icon": "AAAA", "picture": "A".repeat(2 * 1024 * 1024)})).unwrap();
    let said = s.ui_requests.pop().unwrap().data;
    assert_eq!((said["icon"].as_str(), said["picture"].as_str()), (Some("AAAA"), Some("")));
}
