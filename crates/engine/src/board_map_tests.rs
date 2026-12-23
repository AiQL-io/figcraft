//! Maps on boards: finding places, what each kind draws, streets handed in, and what stays as it
//! was when something else changes.

use figcraft_doc::{BoardItem, BoardMap, MapShow, NodeId, NodeKind};
use figcraft_geom::{Affine, Point};
use serde_json::{Value, json};

use crate::Session;
use crate::board_map::map_of;

fn board() -> Session {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    s
}

fn map(s: &mut Session, p: Value) -> NodeId {
    let made = s.execute("board.map", &p).unwrap();
    crate::params::id_of(&made["id"]).unwrap()
}

fn of(s: &Session, id: NodeId) -> BoardMap {
    map_of(s.doc().unwrap(), id).unwrap().clone()
}

/// The map's own shapes: layer, id, transform and first paint.
fn shapes(s: &Session, id: NodeId) -> Vec<(String, NodeId, Affine, String)> {
    let doc = s.doc().unwrap();
    let kids = doc.node(id).unwrap().children.iter().filter_map(|c| doc.node(*c));
    kids.filter_map(|n| match n.board.as_ref()? {
        BoardItem::MapLayer { layer } => Some((layer.clone(), n.id, n.transform, format!("{:?} {:?}", n.fills, n.strokes))),
        _ => None,
    })
    .collect()
}

/// Where the text `said` is on the card.
fn text_at(s: &Session, id: NodeId, said: &str) -> Option<Point> {
    let doc = s.doc().unwrap();
    let n =
        doc.node(id).unwrap().children.iter().filter_map(|c| doc.node(*c)).find(|n| matches!(&n.kind, NodeKind::Text(t) if t.characters == said))?;
    Some(n.transform * Point::new(n.width / 2.0, n.height / 2.0))
}

fn streets() -> Value {
    json!({
        "layers": [
            {"name": "major", "paths": [[0, 3000, 5000, 0, 5000, 100]]},
            {"name": "ground", "paths": [[0, 0, 10000, 0, 0, 6000, -10000, 0]]},
            {"name": "water", "paths": [[1000, 1000, 2000, 0, 0, 1500]]},
        ],
        "names": [{"text": "Old Town", "lat": 10.02, "lon": 20.08}],
        "credit": "Our own survey",
    })
}

fn town() -> Value {
    json!({"west": 20.0, "south": 10.0, "east": 20.1, "north": 10.06})
}

#[test]
fn places_go_where_they_are_and_the_map_shows_them_all() {
    let mut s = board();
    let id =
        map(&mut s, json!({"places": ["Berlin", {"name": "Paris", "value": 12}, {"name": "Depot", "lat": 41.9, "lon": 12.5}], "title": "Offices"}));
    let at = |t: &str| text_at(&s, id, t).unwrap_or_else(|| panic!("{t} is written"));
    assert!(at("Paris").x < at("Berlin").x && at("Berlin").y < at("Depot").y);
    assert!(at("Offices").y < at("Berlin").y && text_at(&s, id, "12").is_some());
    let m = of(&s, id);
    assert!(m.places.iter().all(|p| m.area.holds(p.lat, p.lon)));
    assert_eq!(crate::board_map::text_of(&m), "Berlin\nParis: 12\nDepot (41.9, 12.5)");
    // The card keeps its size while its places change, so it never grows over its neighbours.
    let size = |s: &Session| s.doc().unwrap().node(id).map(|n| (n.width, n.height)).unwrap();
    let was = size(&s);
    for text in ["Vienna\nZagreb", "Lisbon\nHelsinki\nAthens", "Oslo\nCairo"] {
        s.execute("board.mapEdit", &json!({"id": id, "text": text})).unwrap();
        let m = of(&s, id);
        assert!(size(&s) == was && m.places.iter().all(|p| m.area.holds(p.lat, p.lon)), "{text}");
    }
    // A place far away makes the map take it in; an area asked for stays, and says what it leaves out.
    s.execute("board.mapEdit", &json!({"id": id, "text": "Berlin\nTokyo"})).unwrap();
    assert!(of(&s, id).area.holds(35.7, 139.7));
    let said = s.execute("board.mapEdit", &json!({"id": id, "area": "Europe"})).unwrap();
    assert_eq!(said["outside"], json!(["Tokyo"]));
}

#[test]
fn a_new_place_a_size_and_a_theme_keep_the_shapes() {
    let mut s = board();
    let id = map(&mut s, json!({"places": ["Berlin", "Madrid"], "area": "Europe"}));
    let was = shapes(&s, id);
    assert!(was.iter().any(|l| l.0 == "land"));
    s.execute("board.mapEdit", &json!({"id": id, "text": "Berlin\nMadrid\nRome"})).unwrap();
    assert_eq!(shapes(&s, id), was, "a place touches no shape");
    let ids = |l: &[(String, NodeId, Affine, String)]| l.iter().map(|l| l.1).collect::<Vec<_>>();
    s.execute("node.set", &json!({"ids": [id], "props": {"width": 1400, "height": 1000}})).unwrap();
    let sized = shapes(&s, id);
    assert_eq!(ids(&sized), ids(&was));
    assert!(sized.iter().zip(&was).all(|(a, b)| a.2.determinant() > b.2.determinant() && a.3 == b.3), "the shapes grow with the card");
    s.execute("board.theme", &json!({"name": "nocturne"})).unwrap();
    let dark = shapes(&s, id);
    assert_eq!(ids(&dark), ids(&was));
    assert!(dark.iter().zip(&sized).all(|(a, b)| a.2 == b.2 && a.3 != b.3), "and take the theme's colours");
}

#[test]
fn countries_are_shaded_by_their_values() {
    let mut s = board();
    let id = map(&mut s, json!({"show": "countries", "text": "Germany: 80\nPoland: 40\nCzechia: 10"}));
    let layers = |s: &Session| shapes(s, id).into_iter().map(|l| l.0).filter(|l| l.starts_with("shade")).collect::<Vec<_>>();
    let was = layers(&s);
    assert_eq!(was.len(), 3, "each value its own shade: {was:?}");
    s.execute("board.mapEdit", &json!({"id": id, "text": "Germany: 80\nPoland: 80\nCzechia: 10"})).unwrap();
    assert_eq!(layers(&s).len(), 2);
    let e = s.execute("board.mapEdit", &json!({"id": id, "text": "Berlin: 3"})).unwrap_err().to_string();
    assert!(e.contains("Berlin"), "{e}");
}

#[test]
fn streets_are_drawn_from_what_is_handed_in_and_keep_their_credit() {
    let mut s = board();
    let places = json!([{"name": "Shop", "lat": 10.03, "lon": 20.05}]);
    let id = map(&mut s, json!({"places": places, "area": town(), "base": streets()}));
    assert_eq!(shapes(&s, id).iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["ground", "water", "major"], "roads over water over ground");
    assert!(text_at(&s, id, "Our own survey").is_some() && text_at(&s, id, "Old Town").is_some() && text_at(&s, id, "Shop").is_some());
    s.execute("board.mapEdit", &json!({"id": id, "places": [{"name": "Far", "lat": 50, "lon": 20}]})).unwrap();
    assert!(of(&s, id).streets, "places alone leave the streets");
    assert!(s.execute("board.mapEdit", &json!({"id": id, "show": "countries", "places": ["France"]})).is_err());
    s.execute("board.mapEdit", &json!({"id": id, "area": "Europe"})).unwrap();
    assert!(!of(&s, id).streets && shapes(&s, id).iter().any(|l| l.0 == "land"));
    assert!(text_at(&s, id, "Our own survey").is_none());
}

#[test]
fn what_cannot_be_drawn_is_refused_and_changes_nothing() {
    let mut s = board();
    let id = map(&mut s, json!({}));
    let was = of(&s, id);
    let many: Vec<i32> = std::iter::repeat_n(1, 2 * crate::board_map::MAX_POINTS + 4).collect();
    for (p, said) in [
        (json!({"text": "Berlin\nAtlantis"}), "line 2"),
        (json!({"text": "Berlin: lots"}), "lots"),
        (json!({"places": [{"name": "X", "lat": 99, "lon": 0}]}), "latitude"),
        (json!({"area": {"west": 5, "south": 5, "east": 4, "north": 9}}), "area"),
        (json!({"area": "Middle-earth"}), "Middle-earth"),
        (json!({"base": streets()}), "area"),
        (json!({"area": town(), "base": {"layers": [], "credit": ""}}), "credit"),
        (json!({"area": town(), "base": {"layers": [{"name": "lava", "paths": []}], "credit": "c"}}), "lava"),
        (json!({"area": town(), "base": {"layers": [{"name": "water", "paths": [many]}], "credit": "c"}}), "points"),
        (json!({"area": town(), "base": {"layers": [{"name": "water", "paths": [[1, 2, 3]]}], "credit": "c"}}), "pairs"),
    ] {
        let mut p = p;
        p["id"] = json!(id);
        let e = s.execute("board.mapEdit", &p).unwrap_err().to_string();
        assert!(e.contains(said), "{said}: {e}");
        assert_eq!(of(&s, id), was, "{said}");
    }
    let near = s.execute("board.mapCheck", &json!({"text": "Berlni"})).unwrap()["error"].to_string();
    assert!(near.contains("Berlin"), "it says what may have been meant: {near}");
}

#[test]
fn a_map_is_one_step_and_survives_saving() {
    let mut s = board();
    let id = map(&mut s, json!({"show": "bubbles", "places": [{"name": "Oslo", "value": "1 200"}], "color": 3}));
    let (was, drawn) = (of(&s, id), shapes(&s, id).len());
    let bytes = figcraft_format::save_bytes(s.doc().unwrap(), None).unwrap();
    let back = figcraft_format::load_bytes(&bytes).unwrap().0;
    assert_eq!(map_of(&back, id), Some(&was));
    let layers = back.node(id).unwrap().children.iter().filter(|c| matches!(back.node(**c).unwrap().board, Some(BoardItem::MapLayer { .. })));
    assert_eq!(layers.count(), drawn);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(s.doc().unwrap().node(id).is_none());
}

#[test]
fn every_example_can_be_drawn_with_its_places_named() {
    for show in MapShow::ALL {
        let (doc, id) = crate::board_map::preview(show).unwrap();
        let m = map_of(&doc, id).unwrap();
        assert!(m.places.len() >= 5 && m.places.iter().all(|p| m.area.holds(p.lat, p.lon)), "{show:?}");
    }
    let (doc, id) = crate::board_map::preview_streets().unwrap();
    assert!(map_of(&doc, id).unwrap().streets);
}

#[test]
fn a_hostile_map_from_a_file_never_breaks_the_board() {
    let mut s = board();
    let id = map(&mut s, json!({}));
    let big = "W".repeat(5000);
    for area in [
        json!({"west": 0, "south": 0, "east": 0, "north": 0}),
        json!({"west": 1e300, "south": -1e300, "east": -1e300, "north": 1e300}),
        json!({"west": 5, "south": 5, "east": 5.0000001, "north": 80}),
        json!({"west": -180, "south": -90, "east": 180, "north": 90}),
    ] {
        for show in MapShow::ALL {
            let places: Vec<Value> = (0..1000).map(|i| json!({"name": big, "lat": i, "lon": -1e30, "value": "1e308", "country": "ZZ"})).collect();
            let m = json!({"show": show.id(), "area": area, "places": places, "title": big, "credit": big, "color": 200, "names": [{"text": big, "lat": 1e300, "lon": 0}]});
            let Ok(m) = serde_json::from_value::<BoardMap>(m) else { continue };
            s.doc_mut().unwrap().node_mut(id).unwrap().board = Some(BoardItem::Map(Box::new(m.tidied())));
            s.execute("node.set", &json!({"ids": [id], "props": {"width": 300, "height": 90}})).unwrap();
            let doc = s.doc().unwrap();
            assert!(shapes(&s, id).iter().all(|l| l.2.as_coeffs().iter().all(|v| v.is_finite())), "{area} {show:?}");
            assert!(doc.node(id).unwrap().children.len() < 5000);
        }
    }
}
