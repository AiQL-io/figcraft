//! Maps on a board: what a [`crate::BoardItem::Map`] keeps. Pure data: the engine draws it. The
//! map's own shapes (land, water, streets) are layers inside it, each a
//! [`crate::BoardItem::MapLayer`], so what is on the map changes without touching them.

use serde::{Deserialize, Serialize};

/// The most places, and names of the map's own, a map keeps.
pub const MAP_MAX_PLACES: usize = 300;
pub const MAP_MAX_NAMES: usize = 80;
/// How wide a map is in the units its layers are drawn in.
pub const MAP_UNITS: f64 = 1000.0;
const MAX_TEXT: usize = 200;

/// A piece of the world, in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapArea {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Default for MapArea {
    /// The world without its poles.
    fn default() -> Self {
        Self { west: -180.0, south: -57.0, east: 180.0, north: 80.0 }
    }
}

/// How far up a Web Mercator map `lat` is, in radians.
fn up(lat: f64) -> f64 {
    lat.to_radians().tan().asinh()
}

impl MapArea {
    /// The area when it can be drawn: in the map's reach, and neither empty nor turned around.
    pub fn checked(self) -> Option<Self> {
        let ok = self.west >= -180.0 && self.east <= 180.0 && self.south >= -85.0 && self.north <= 85.0;
        (ok && self.east - self.west >= 1e-4 && self.north - self.south >= 1e-4).then_some(self)
    }

    /// How tall it is in [`MAP_UNITS`].
    pub fn height(&self) -> f64 {
        (up(self.north) - up(self.south)) / (self.east - self.west).to_radians() * MAP_UNITS
    }

    /// Where a place is on it, in [`MAP_UNITS`] from its top left.
    pub fn at(&self, lat: f64, lon: f64) -> (f64, f64) {
        let k = MAP_UNITS / (self.east - self.west);
        ((lon - self.west) * k, (up(self.north) - up(lat.clamp(-89.0, 89.0))) * k.to_degrees())
    }

    pub fn holds(&self, lat: f64, lon: f64) -> bool {
        (self.west..=self.east).contains(&lon) && (self.south..=self.north).contains(&lat)
    }
}

/// How a map shows its places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MapShow {
    #[default]
    Pins,
    /// Circles as large as their values.
    Bubbles,
    /// Countries coloured by their values.
    Countries,
}

impl MapShow {
    pub const ALL: [MapShow; 3] = [MapShow::Pins, MapShow::Bubbles, MapShow::Countries];

    pub fn id(self) -> &'static str {
        match self {
            MapShow::Pins => "pins",
            MapShow::Bubbles => "bubbles",
            MapShow::Countries => "countries",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// The name menus show (an English catalog key).
    pub fn label(self) -> &'static str {
        match self {
            MapShow::Pins => "Map with pins",
            MapShow::Bubbles => "Map with bubbles",
            MapShow::Countries => "Countries by value",
        }
    }
}

/// A place on a map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MapPlace {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Its value as it was written ("$1,200").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
    /// The two-letter code of the country it is, when it is one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub country: String,
}

/// A name the map itself has: a country's, a district's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MapName {
    pub text: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(skip_serializing_if = "crate::node::is_default")]
    pub water: bool,
}

/// A map: the area it shows, the places on it, and how they are shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardMap {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    pub area: MapArea,
    /// The area was chosen; else it follows the places.
    #[serde(skip_serializing_if = "crate::node::is_default")]
    pub fixed: bool,
    /// Its layers are streets handed in with it, not the countries the engine knows.
    #[serde(skip_serializing_if = "crate::node::is_default")]
    pub streets: bool,
    pub show: MapShow,
    pub places: Vec<MapPlace>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<MapName>,
    /// Whose map data it is, written on it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub credit: String,
    #[serde(skip_serializing_if = "crate::node::is_default")]
    pub color: u8,
}

/// `s` in one line, no longer than it may be.
fn short(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect::<String>().trim().to_string()
}

impl BoardMap {
    /// The map with no more than it may hold and nothing off the earth.
    pub fn tidied(mut self) -> Self {
        let on_earth = |lat: f64, lon: f64| (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        self.title = short(&self.title);
        self.credit = short(&self.credit);
        self.area = self.area.checked().unwrap_or_default();
        self.places.retain(|p| on_earth(p.lat, p.lon));
        self.places.truncate(MAP_MAX_PLACES);
        for p in &mut self.places {
            (p.name, p.value, p.country) = (short(&p.name), short(&p.value), short(&p.country));
        }
        self.names.retain(|n| on_earth(n.lat, n.lon));
        self.names.truncate(MAP_MAX_NAMES);
        for n in &mut self.names {
            n.text = short(&n.text);
        }
        self
    }
}
