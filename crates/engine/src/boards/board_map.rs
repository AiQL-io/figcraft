//! Maps on a board: a card ([`BoardItem::Map`]) with places on a map of the world, a part of it, or
//! the streets of a town.
//!
//! The map's own shapes are layers in the card ([`BoardItem::MapLayer`]) in units of their own,
//! made once: a new size only turns their transform, a theme only their paint, and a new place
//! touches none of them, so a map of thousands of points stays quick to edit together. Countries
//! come from the data the editor has ([`world`]); streets are handed in with the map (`base`), so
//! drawing one never needs a network. The places are drawn over them as a chart's marks are
//! ([`crate::board_chart::settle`]).

use figcraft_color::{Color, Paint};
use figcraft_doc::{
    BoardItem, BoardMap, Document, MAP_MAX_NAMES, MAP_UNITS, MapArea, MapName, MapPlace, MapShow, Node, NodeId, NodeKind, StrokeAlign, StrokeJoin,
    TABLE_GRID, VectorNetwork,
};
use figcraft_geom::kurbo::Shape as _;
use figcraft_geom::{Affine, BezPath, Rect};
use serde_json::{Value, json};

use crate::board::{coord, parent_of, require};
use crate::board_chart::draw::{COLORS, Ink, Measure, Part};
use crate::board_theme::{Look, Slot};
use crate::cmd::CommandSpec;
use crate::params::{boolean, get, id, num, string};
use crate::{Result, Session, bad, spec};

mod draw;
mod text;
mod world;

/// The most points the shapes of a map handed in may have: past it, sharing one gets slow.
pub const MAX_POINTS: usize = 30_000;
const CREDIT: &str = "Made with Natural Earth";

/// The layers a map can have, from the bottom up: how each is filled, and its line with its width
/// in map units.
type Look1 = (&'static str, &'static str, Option<(Tint, f32)>, Option<(Tint, f32, f64)>);

#[derive(Clone, Copy)]
enum Tint {
    Is(Slot),
    /// The map's own colour.
    Own,
    /// The board colour that is most like water, or like grass.
    Water,
    Grass,
}

const LAYERS: [Look1; 17] = [
    ("sea", "Sea", Some((Tint::Water, 0.32)), None),
    ("ground", "Ground", Some((Tint::Is(Slot::Card), 1.0)), None),
    ("land", "Land", Some((Tint::Is(Slot::Card), 1.0)), Some((Tint::Is(Slot::Edge), 1.0, 0.8))),
    ("shade0", "Shade 1", Some((Tint::Own, 0.2)), Some((Tint::Is(Slot::Card), 1.0, 1.0))),
    ("shade1", "Shade 2", Some((Tint::Own, 0.38)), Some((Tint::Is(Slot::Card), 1.0, 1.0))),
    ("shade2", "Shade 3", Some((Tint::Own, 0.56)), Some((Tint::Is(Slot::Card), 1.0, 1.0))),
    ("shade3", "Shade 4", Some((Tint::Own, 0.76)), Some((Tint::Is(Slot::Card), 1.0, 1.0))),
    ("shade4", "Shade 5", Some((Tint::Own, 1.0)), Some((Tint::Is(Slot::Card), 1.0, 1.0))),
    ("green", "Parks", Some((Tint::Grass, 0.28)), None),
    ("water", "Water", Some((Tint::Water, 0.42)), None),
    ("river", "Rivers", None, Some((Tint::Water, 0.42, 2.0))),
    ("building", "Buildings", Some((Tint::Is(Slot::Edge), 0.45)), None),
    ("minor", "Lanes", None, Some((Tint::Is(Slot::Weak), 0.22, 1.2))),
    ("rail", "Railways", None, Some((Tint::Is(Slot::Weak), 0.35, 0.8))),
    ("mid", "Streets", None, Some((Tint::Is(Slot::Weak), 0.32, 2.2))),
    ("major", "Main roads", None, Some((Tint::Is(Slot::Weak), 0.5, 3.4))),
    ("border", "Borders", None, Some((Tint::Is(Slot::Weak), 0.6, 1.2))),
];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "board.map",
            "Map",
            "{show? (pins|bubbles|countries; default pins. Bubbles are as large as their values; countries are coloured by theirs), places? ([{name, lat?, lon?, value?}] or names; a country, or one of 7,000 cities (`Portland, Maine` says which), needs no lat and lon), text? (the places instead as lines like `Berlin: 120` or `Office (52.52, 13.40): 12`), title?, area? (a part of the world, a country or a city by name, or {west, south, east, north} in degrees; default what the places need), base? (streets to draw instead of countries, for the `area` given: {layers: [{name: ground|green|water|river|building|minor|rail|mid|major|border, paths: [[x, y, dx, dy, …]]}], names?: [{text, lat, lon, water?}], credit}, in whole tenths of a unit from the area's top left, the area 1000 units wide, each point after the first from the one before), color? (0–7), x?, y? (its top-left in the parent; default the free place nearest the middle of the view), width?, height?, parent?, edit? (open its places; default false)} → {id, places, outside, width, height}  `outside` names places the area leaves out",
            true,
            map_cmd
        ),
        spec!(
            "board.mapEdit",
            "Edit map",
            "{id? (default the selected map), show?, places?, text?, title?, area? (null: what the places need), base? (null: countries again), color?} → {id, places, outside, width, height}",
            true,
            edit_cmd
        ),
        spec!(
            "board.mapData",
            "Map data",
            "{id? (default the selected map)} → {id, show, title, area, streets, places, text, color, credit}",
            false,
            data_cmd
        ),
        spec!(
            "board.mapPlaces",
            "Find a place",
            "{query} → {places: [{name, lat, lon, country?}]}  up to 10 the editor knows whose names start so",
            false,
            places_cmd
        ),
        spec!(
            "board.mapCheck",
            "Check map places",
            "{text, id?, show?} → {places} when they can be read, else {error: the line and the reason}  changes nothing",
            false,
            check_cmd
        ),
    ]
}

/// The places new maps of each kind come with.
pub fn example(show: MapShow) -> &'static str {
    match show {
        MapShow::Pins => "Berlin\nParis\nMadrid\nRome\nWarsaw",
        MapShow::Bubbles => "New York: 420\nLondon: 380\nSão Paulo: 210\nLagos: 160\nMumbai: 340\nTokyo: 300\nSydney: 120",
        MapShow::Countries => "Germany: 84\nFrance: 68\nItaly: 59\nSpain: 48\nPoland: 37\nSweden: 11\nPortugal: 10\nAustria: 9",
    }
}

/// The map layer `id` is.
pub fn map_of(doc: &Document, id: NodeId) -> Option<&BoardMap> {
    match doc.node(id)?.board.as_ref()? {
        BoardItem::Map(m) => Some(m),
        _ => None,
    }
}

/// The places of `m`, a line each.
pub fn text_of(m: &BoardMap) -> String {
    text::write(m)
}

/// Whether `text` can be read as the places of `m`; else the line and the reason.
pub fn check(text: &str, m: &BoardMap) -> std::result::Result<usize, String> {
    text::read(text, &m.places, m.show).map(|p| p.len())
}

/// The areas a menu offers.
pub fn areas() -> impl Iterator<Item = &'static str> {
    world::PARTS.iter().map(|p| p.0)
}

/// A board with nothing on it but an example of a map showing `show`, for its picture.
pub fn preview(show: MapShow) -> Option<(Document, NodeId)> {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).ok()?;
    let made = s.execute("board.map", &json!({"show": show.id(), "x": 0, "y": 0})).ok()?;
    Some((s.doc().ok()?.clone(), id(&made, "id")?))
}

/// The same with an example of a map of streets, those of a town made up for it.
pub fn preview_streets() -> Option<(Document, NodeId)> {
    let base = json!({
        "credit": "FigCraft",
        "layers": [
            {"name": "ground", "paths": [[0, 0, 10000, 0, 0, 6400, -10000, 0]]},
            {"name": "green", "paths": [[600, 500, 2300, 200, -300, 1500, -2100, -100], [6700, 4300, 2500, -300, 200, 1700, -2500, 100]]},
            {"name": "water", "paths": [[0, 4300, 1800, -500, 1700, -900, 1500, -1500, 1300, -1400, 1000, 0, -1200, 1700, -1600, 1700, -1900, 1000, -2600, 800]]},
            {"name": "minor", "paths": [
                [3300, 0, -300, 2900], [4600, 0, -200, 1700], [0, 2500, 3300, 200], [7600, 0, 300, 3900], [8900, 0, 200, 3800],
                [6400, 1000, 3600, 200], [5900, 2300, 4100, 200], [1300, 4700, 200, 1700], [2700, 4100, 300, 2300], [4300, 3500, 200, 2900],
                [900, 5600, 5400, -300], [5700, 2700, 300, 3700]
            ]},
            {"name": "mid", "paths": [[0, 5300, 4000, -700, 6000, -900], [6300, 1200, 400, 5200]]},
            {"name": "major", "paths": [[1900, 0, 1500, 2600, 1500, 1600, 1100, 2200], [0, 1600, 3000, 200, 4000, 1400, 3000, 200]]},
        ],
    });
    let area = json!({"west": 0.0, "south": 0.0, "east": 0.1, "north": 0.064});
    let places = json!([{"name": "", "lat": 0.045, "lon": 0.027}, {"name": "", "lat": 0.03, "lon": 0.07}]);
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).ok()?;
    let made = s.execute("board.map", &json!({"places": places, "area": area, "base": base, "x": 0, "y": 0})).ok()?;
    Some((s.doc().ok()?.clone(), id(&made, "id")?))
}

/// What is drawn over the map's shapes on a card `w` × `h`.
pub(crate) fn draw(m: &BoardMap, w: f64, h: f64, measure: Measure) -> Vec<Part> {
    draw::draw(m, w, h, measure)
}

/// The map's own layers of card `id`, in the look and place they have on it.
pub(crate) fn settle_layers(doc: &mut Document, id: NodeId, m: &BoardMap, size: (f64, f64), look: &Look) -> Vec<NodeId> {
    let own: Vec<(NodeId, String)> = doc
        .node(id)
        .map(|n| n.children.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|c| match doc.node(*c)?.board.as_ref()? {
            BoardItem::MapLayer { layer } => Some((*c, layer.clone())),
            _ => None,
        })
        .collect();
    let to = draw::frame(m, size.0, size.1);
    for (c, layer) in &own {
        // One a later version made: it stays, unseen.
        let known = LAYERS.iter().find(|l| l.0 == layer);
        let mut want = Node::new(*c, NodeKind::Rectangle, "", 1.0, 1.0);
        if let Some((_, _, fill, line)) = known {
            painted(&mut want, look, m, *fill, *line);
        } else {
            (want.fills, want.strokes) = (Vec::new(), Vec::new());
        }
        let Some(n) = doc.node(*c) else { continue };
        let same = n.transform == to && n.fills == want.fills && n.strokes == want.strokes && n.stroke == want.stroke && n.bound == want.bound;
        if !same && let Some(n) = doc.node_mut(*c) {
            (n.transform, n.fills, n.strokes, n.stroke, n.bound) = (to, want.fills, want.strokes, want.stroke, want.bound);
        }
    }
    own.into_iter().map(|c| c.0).collect()
}

fn painted(n: &mut Node, look: &Look, m: &BoardMap, fill: Option<(Tint, f32)>, line: Option<(Tint, f32, f64)>) {
    let slot = |t: Tint| match t {
        Tint::Is(s) => s,
        Tint::Water => like(look, 215.0).unwrap_or(Slot::Edge),
        Tint::Grass => like(look, 125.0).unwrap_or(Slot::Edge),
        Tint::Own => crate::board_chart::slot(Ink::Series(usize::from(m.color) % COLORS)),
    };
    (n.fills, n.strokes) = (Vec::new(), Vec::new());
    n.stroke.align = StrokeAlign::Center;
    n.stroke.join = StrokeJoin::Round;
    if let Some((tint, alpha)) = fill {
        crate::board_chart::paint_slot(n, look, slot(tint), alpha, true);
    }
    if let Some((tint, alpha, width)) = line {
        crate::board_chart::paint_slot(n, look, slot(tint), alpha, false);
        n.stroke.weight = width;
    }
}

/// The liveliest board colour of `look` near `hue`, in degrees; `None` in a theme with nothing like
/// it.
fn like(look: &Look, hue: f64) -> Option<Slot> {
    let off = |i: usize| {
        let [r, g, b, _] = look.color(Slot::Note(i)).to_rgba8().map(f64::from);
        // How far from grey, and where on the wheel.
        let (x, y) = (r - (g + b) / 2.0, (g - b) * 3f64.sqrt() / 2.0);
        let away = (y.atan2(x).to_degrees() - hue).rem_euclid(360.0);
        let (lively, away) = (x.hypot(y), away.min(360.0 - away));
        (lively > 30.0 && away < 60.0).then_some(away - lively / 2.0)
    };
    let near = (0..figcraft_doc::BOARD_COLORS.len()).filter_map(|i| Some((off(i)?, i))).min_by(|a, b| a.0.total_cmp(&b.0));
    near.map(|n| Slot::Note(n.1))
}

/// Shapes for the layers of a map, by their names.
type Shapes = Vec<(&'static str, BezPath)>;

/// The countries of the map's area, each in the layer of its shade.
fn countries(m: &BoardMap) -> Shapes {
    let shades = ["shade0", "shade1", "shade2", "shade3", "shade4"];
    let shaded = m.show == MapShow::Countries;
    let of = |code: &str| draw::shade(m, code).filter(|_| shaded).map_or(0, |i| i + 1);
    let mut all = world::shapes(m.area, shades.len() + 1, of).into_iter();
    let sea = Rect::new(-20.0, -20.0, MAP_UNITS + 20.0, m.area.height() + 20.0).to_path(0.1);
    let land = all.next().unwrap_or_default();
    [("sea", sea), ("land", land)].into_iter().chain(shades.into_iter().zip(all)).filter(|s| !s.1.elements().is_empty()).collect()
}

/// Puts `shapes` in card `id` in place of the ones it has, under everything else.
fn replace_layers(doc: &mut Document, id: NodeId, shapes: Shapes, height: f64) -> Result<()> {
    let old: Vec<NodeId> = doc
        .get(id)?
        .children
        .iter()
        .copied()
        .filter(|c| matches!(doc.node(*c).and_then(|n| n.board.as_ref()), Some(BoardItem::MapLayer { .. })))
        .collect();
    for c in old {
        doc.remove(c)?;
    }
    for (i, (layer, path)) in shapes.into_iter().enumerate() {
        let name = LAYERS.iter().find(|l| l.0 == layer).map_or(layer, |l| l.1);
        let new = doc.alloc_id();
        let network = VectorNetwork::from_path(&path);
        let mut n = Node::new(new, NodeKind::Vector { network: network.into() }, name, MAP_UNITS, height);
        n.board = Some(BoardItem::MapLayer { layer: layer.to_string() });
        doc.insert(n, id, Some(i))?;
    }
    Ok(())
}

/// The streets handed in as `base`: their shapes, names and credit.
fn streets(cmd: &str, base: &Value) -> Result<(Shapes, Vec<MapName>, String)> {
    let credit = string(base, "credit").filter(|c| !c.trim().is_empty()).ok_or_else(|| bad(cmd, "`base.credit` says whose map data it is"))?;
    let layers = get(base, "layers").and_then(Value::as_array).ok_or_else(|| bad(cmd, "`base.layers` is a list of layers"))?;
    let (mut out, mut points): (Shapes, usize) = (Vec::new(), 0);
    for l in layers {
        let name = string(l, "name").unwrap_or_default();
        let Some(known) = LAYERS.iter().find(|k| k.0 == name) else { return Err(bad(cmd, format!("a map has no layer `{name}`"))) };
        let closed = known.2.is_some();
        let mut path = BezPath::new();
        for p in get(l, "paths").and_then(Value::as_array).into_iter().flatten() {
            let steps: Vec<f64> = p.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            points += steps.len() / 2;
            if points > MAX_POINTS {
                return Err(bad(cmd, format!("the streets have more than {MAX_POINTS} points")));
            }
            if steps.len() % 2 == 1 || steps.len() < 4 || steps.iter().any(|v| v.abs() > 1e6) {
                return Err(bad(cmd, format!("a path of `{name}` isn't pairs of numbers")));
            }
            let mut at = (0.0, 0.0);
            for (i, d) in steps.chunks_exact(2).enumerate() {
                at = (at.0 + d[0], at.1 + d[1]);
                let to = (at.0 / 10.0, at.1 / 10.0);
                if i == 0 { path.move_to(to) } else { path.line_to(to) }
            }
            if closed {
                path.close_path();
            }
        }
        match out.iter_mut().find(|o| o.0 == known.0) {
            Some(o) => o.1.extend(path),
            None => out.push((known.0, path)),
        }
    }
    out.retain(|l| !l.1.elements().is_empty());
    out.sort_by_key(|l| LAYERS.iter().position(|k| k.0 == l.0));
    let names = get(base, "names").and_then(Value::as_array).into_iter().flatten().take(MAP_MAX_NAMES);
    let names = names.filter_map(|n| serde_json::from_value::<MapName>(n.clone()).ok()).collect();
    Ok((out, names, credit))
}

/// `places` as they are given: names, or objects.
fn listed(cmd: &str, list: &Value, m: &BoardMap) -> Result<Vec<MapPlace>> {
    let list = list.as_array().ok_or_else(|| bad(cmd, "`places` is a list"))?;
    let one = |p: &Value| {
        let name = p.as_str().map(str::to_string).or_else(|| string(p, "name")).unwrap_or_default();
        let at = num(p, "lat").zip(num(p, "lon"));
        let value = match get(p, "value") {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        if !value.is_empty() && figcraft_doc::figure(&value).is_none() {
            return Err(format!("`{value}` isn't a number"));
        }
        text::place(name.trim(), at, &value, &m.places, m.show)
    };
    list.iter().map(|p| one(p).map_err(|why| bad(cmd, why))).collect()
}

/// The area that shows every place, not nearer than a small country.
fn fitted(m: &BoardMap, shape: Shape) -> MapArea {
    let around = |p: &MapPlace| {
        let whole = Some(&p.country).filter(|c| !c.is_empty()).and_then(|c| world::extent(world::country(c)?));
        whole.unwrap_or(MapArea { west: p.lon, south: p.lat, east: p.lon, north: p.lat })
    };
    let Some(a) = m.places.iter().map(around).reduce(world::joined) else { return shaped(MapArea::default(), shape) };
    let a = world::grown(a, 0.12);
    let room = |lo: f64, hi: f64, least: f64| {
        let more = ((least - (hi - lo)) / 2.0).max(0.0);
        (lo - more, hi + more)
    };
    let ((west, east), (south, north)) = (room(a.west, a.east, 10.0), room(a.south, a.north, 6.0));
    let a = MapArea { west, south, east, north };
    shaped(if east - west > 200.0 { MapArea::default() } else { a }, shape)
}

/// How tall a map may be for its width: a new one within what looks usual, one there is as it is.
type Shape = (f64, f64);
const USUAL: Shape = (0.5, 0.72);

/// `a`, wider or taller, so it makes a card of that shape inside the earth.
fn shaped(a: MapArea, (low, high): Shape) -> MapArea {
    let mut a = MapArea { west: a.west.max(-180.0), south: a.south.max(-60.0), east: a.east.min(180.0), north: a.north.min(82.0) };
    // A degree further north is taller than one here, so not at once.
    for _ in 0..6 {
        let tall = a.height() / MAP_UNITS;
        if tall > high {
            let more = (a.east - a.west) * (tall / high - 1.0) / 2.0;
            (a.west, a.east) = ((a.west - more).max(-180.0), (a.east + more).min(180.0));
        } else if tall < low {
            let more = (a.north - a.south) * (low / tall.max(0.01) - 1.0) / 2.0;
            (a.south, a.north) = ((a.south - more).max(-60.0), (a.north + more).min(82.0));
        }
    }
    a
}

fn area(cmd: &str, v: &Value, shape: Shape) -> Result<MapArea> {
    if let Some(name) = v.as_str() {
        return world::area(name).map(|a| shaped(a, shape)).ok_or_else(|| bad(cmd, format!("no area is called `{name}`")));
    }
    let side = |k: &str| num(v, k).ok_or_else(|| bad(cmd, "`area` is a name or {west, south, east, north}"));
    MapArea { west: side("west")?, south: side("south")?, east: side("east")?, north: side("north")? }
        .checked()
        .ok_or_else(|| bad(cmd, "`area` is no piece of the map (degrees, west before east, south before north, 85 at most)"))
}

/// The fields of `p` put into `m`: the shapes to draw from now on, when they are others.
fn change(cmd: &str, p: &Value, m: &mut BoardMap, shape: Shape) -> Result<Option<Shapes>> {
    let was = m.clone();
    let given = |key: &str| get(p, key).filter(|v| !v.is_null());
    let cleared = |key: &str| get(p, key).is_some_and(Value::is_null);
    if let Some(v) = given("show") {
        let known = || MapShow::ALL.map(MapShow::id).join("|");
        m.show = v.as_str().and_then(MapShow::from_id).ok_or_else(|| bad(cmd, format!("`show` is one of {}", known())))?;
    }
    if let Some(v) = given("title") {
        m.title = v.as_str().ok_or_else(|| bad(cmd, "`title` is text"))?.to_string();
    }
    if given("color").is_some() {
        let color = num(p, "color").filter(|v| v.fract() == 0.0 && (0.0..COLORS as f64).contains(v));
        m.color = color.map(|v| v as u8).ok_or_else(|| bad(cmd, "`color` is a number from 0 to 7"))?;
    }
    if let Some(v) = given("text") {
        let t = v.as_str().ok_or_else(|| bad(cmd, "`text` is lines of places"))?;
        m.places = text::read(t, &m.places, m.show).map_err(|why| bad(cmd, why))?;
    } else if let Some(v) = given("places") {
        m.places = listed(cmd, v, m)?;
    } else if m.show == MapShow::Countries && was.show != m.show {
        m.places = text::read(&text::write(m), &[], m.show).map_err(|why| bad(cmd, format!("only countries can be coloured: {why}")))?;
    }
    if m.places.len() > figcraft_doc::MAP_MAX_PLACES {
        return Err(bad(cmd, format!("a map holds {} places", figcraft_doc::MAP_MAX_PLACES)));
    }
    if let Some(v) = given("area") {
        (m.area, m.fixed) = (area(cmd, v, shape)?, true);
    } else if cleared("area") {
        m.fixed = false;
    }
    let mut shapes = None;
    if let Some(base) = given("base") {
        if given("area").is_none() {
            return Err(bad(cmd, "`base` needs the `area` it was made for"));
        }
        let (s, names, credit) = streets(cmd, base)?;
        (m.streets, m.names, m.credit) = (true, names, credit);
        shapes = Some(s);
    } else if cleared("base") || (given("area").is_some() && *m != was) {
        // Streets are only of the area they came with.
        m.streets = false;
    }
    if m.streets && m.show == MapShow::Countries {
        return Err(bad(cmd, "a map of streets shows pins or bubbles; `base: null` goes back to countries"));
    }
    if !m.streets {
        if !m.fixed {
            m.area = fitted(m, shape);
        }
        m.names = world::names(m.area);
        m.credit = CREDIT.into();
        let shades = |m: &BoardMap| (m.show == MapShow::Countries).then(|| m.places.clone());
        if shapes.is_none() && (was.streets || was.area != m.area || was.credit.is_empty() || shades(&was) != shades(m)) {
            shapes = Some(countries(m));
        }
    }
    *m = std::mem::take(m).tidied();
    Ok(shapes)
}

/// What a command answers about map `m`.
fn answer(id: NodeId, m: &BoardMap, (w, h): (f64, f64)) -> Value {
    let outside: Vec<&str> = m.places.iter().filter(|p| !m.area.holds(p.lat, p.lon)).map(|p| p.name.as_str()).collect();
    json!({"id": id, "places": m.places.len(), "outside": outside, "width": w, "height": h})
}

fn map_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.map";
    require(s, cmd)?;
    let parent = parent_of(cmd, s, p)?;
    let mut m = BoardMap::default();
    let mut p = p.clone();
    let none = |key: &str| get(&p, key).is_none_or(Value::is_null);
    if none("places") && none("text") && none("base") && none("area") {
        let show = string(&p, "show").and_then(|s| MapShow::from_id(&s)).unwrap_or_default();
        if let Some(p) = p.as_object_mut() {
            p.insert("text".into(), json!(example(show)));
        }
    }
    let p = &p;
    let shapes = change(cmd, p, &mut m, USUAL)?.unwrap_or_default();
    let given = |key: &str| match get(p, key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => {
            num(p, key).filter(|v| (80.0..=20_000.0).contains(v)).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is a size from 80 to 20000")))
        }
    };
    let w = given("width")?.unwrap_or(draw::WIDTH).round();
    let h = given("height")?.unwrap_or_else(|| draw::height(&m, w)).round().max(1.0);
    let spot = crate::board_chart::free_spot(s, parent, (w, h))?;
    let (x, y) = (coord(cmd, p, "x", spot.x)?, coord(cmd, p, "y", spot.y)?);
    let doc = s.doc_mut()?;
    let id = doc.alloc_id();
    let mut n = Node::new(id, NodeKind::Frame, "Map", w, h);
    n.transform = Affine::translate((x, y));
    n.fills = vec![Paint::solid(Color::WHITE)];
    n.strokes = vec![Paint::solid(TABLE_GRID)];
    n.stroke.weight = 1.0;
    n.stroke.align = StrokeAlign::Inside;
    n.corners.radii = [8.0; 4];
    n.clip = true;
    let said = answer(id, &m, (w, h));
    let tall = m.area.height();
    n.board = Some(BoardItem::Map(Box::new(m)));
    doc.insert(n, parent, None)?;
    replace_layers(doc, id, shapes, tall)?;
    s.set_selection(vec![id]);
    if boolean(p, "edit") == Some(true) {
        s.request_ui("board.mapEditor", json!({"id": id}));
    }
    Ok(said)
}

fn target(cmd: &str, s: &Session, p: &Value) -> Result<(NodeId, BoardMap)> {
    let doc = s.doc()?;
    let at = id(p, "id").or_else(|| s.selection().first().copied());
    let found = at.and_then(|i| std::iter::once(i).chain(doc.ancestors(i)).find_map(|i| Some((i, map_of(doc, i)?.clone()))));
    found.ok_or_else(|| bad(cmd, "select a map"))
}

fn edit_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.mapEdit";
    require(s, cmd)?;
    let (id, now) = target(cmd, s, p)?;
    let n = s.doc()?.get(id)?;
    let mut size = (n.width, n.height);
    let mut next = now.clone();
    // The card keeps its size, and the map takes its shape.
    let k = draw::shape(&now, size.0, size.1);
    let shapes = change(cmd, p, &mut next, (k, k))?;
    if next != now || shapes.is_some() {
        // Where the earth ends, or for an area given in degrees, the card follows.
        let tall = next.area.height() / MAP_UNITS;
        if next.area != now.area && (tall / k - 1.0).abs() > 0.02 {
            size.1 = draw::height(&next, size.0).round().max(1.0);
        }
        let tall = next.area.height();
        let doc = s.doc_mut()?;
        let n = doc.get_mut(id)?;
        (n.width, n.height) = size;
        n.board = Some(BoardItem::Map(Box::new(next.clone())));
        if let Some(shapes) = shapes {
            replace_layers(doc, id, shapes, tall)?;
        }
    }
    Ok(answer(id, &next, size))
}

fn data_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let (id, m) = target("board.mapData", s, p)?;
    Ok(
        json!({"id": id, "show": m.show.id(), "title": m.title, "area": m.area, "streets": m.streets, "places": m.places, "text": text::write(&m), "color": m.color, "credit": m.credit}),
    )
}

fn places_cmd(_: &mut Session, p: &Value) -> Result<Value> {
    let query = string(p, "query").ok_or_else(|| bad("board.mapPlaces", "`query` is required"))?;
    let one = |f: world::Found| {
        if f.country.is_empty() {
            json!({"name": f.name, "lat": f.lat, "lon": f.lon})
        } else {
            json!({"name": f.name, "lat": f.lat, "lon": f.lon, "country": f.country})
        }
    };
    Ok(json!({"places": world::search(&query, 10).into_iter().map(one).collect::<Vec<_>>()}))
}

fn check_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.mapCheck";
    let t = string(p, "text").ok_or_else(|| bad(cmd, "`text` is required"))?;
    let mut m = if id(p, "id").is_some() { target(cmd, s, p)?.1 } else { BoardMap::default() };
    if let Some(show) = string(p, "show").and_then(|v| MapShow::from_id(&v)) {
        m.show = show;
    }
    Ok(match check(&t, &m) {
        Ok(n) => json!({"places": n}),
        Err(why) => json!({"error": why}),
    })
}
