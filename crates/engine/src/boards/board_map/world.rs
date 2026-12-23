//! The countries and cities the editor knows, from Natural Earth (`assets/geography/world.bin`,
//! packed by `cargo xtask geography`): where a name is, and the shapes of the countries in an area.
//!
//! The file, deflated: the countries (code, name, other names split by `|`, continent, where its
//! name goes, its rings), then the cities (name, other names, country code, region, where it is,
//! thousands of people). Numbers are varints, places hundredths of a degree, a ring's points each
//! from the one before.

use std::io::Read as _;
use std::sync::LazyLock;

use figcraft_doc::{MAP_UNITS, MapArea, MapName};
use figcraft_geom::BezPath;

static PACKED: &[u8] = include_bytes!("../../../../../assets/geography/world.bin");
/// How far past the area's edge shapes reach, and the grid their points lie on, in map units.
const PAST: f64 = 12.0;
const GRID: f64 = 0.5;

pub(super) struct Country {
    pub code: String,
    pub name: String,
    also: Vec<String>,
    /// Where its name goes (longitude, latitude).
    at: (f64, f64),
    rings: Vec<Vec<(f64, f64)>>,
}

struct City {
    name: String,
    also: Vec<String>,
    code: String,
    region: String,
    at: (f64, f64),
    people: u64,
}

struct World {
    countries: Vec<Country>,
    cities: Vec<City>,
}

static WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut bytes = Vec::new();
    let read = flate2::read::ZlibDecoder::new(PACKED).read_to_end(&mut bytes);
    read.ok().and_then(|_| unpack(&mut In(&bytes))).unwrap_or(World { countries: Vec::new(), cities: Vec::new() })
});

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn uint(&mut self) -> Option<u64> {
        let (mut v, mut shift) = (0, 0);
        loop {
            let (b, rest) = self.0.split_first()?;
            self.0 = rest;
            v |= u64::from(b & 127).checked_shl(shift)?;
            shift += 7;
            if *b < 128 {
                return Some(v);
            }
        }
    }

    fn int(&mut self) -> Option<i64> {
        let v = self.uint()?;
        Some((v >> 1) as i64 ^ -((v & 1) as i64))
    }

    fn text(&mut self) -> Option<String> {
        let len = usize::try_from(self.uint()?).ok()?;
        let (s, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        String::from_utf8(s.to_vec()).ok()
    }

    fn at(&mut self) -> Option<(f64, f64)> {
        Some((self.int()? as f64 / 100.0, self.int()? as f64 / 100.0))
    }
}

fn unpack(f: &mut In) -> Option<World> {
    let names = |s: String| s.split('|').map(fold).filter(|n| !n.is_empty()).collect::<Vec<_>>();
    let mut countries = Vec::new();
    for _ in 0..f.uint()? {
        let (code, name) = (f.text()?, f.text()?);
        let also = names(format!("{name}|{}", f.text()?));
        let _continent = f.text()?;
        let at = f.at()?;
        let mut rings = Vec::new();
        for _ in 0..f.uint()? {
            let (mut ring, mut last) = (Vec::new(), (0, 0));
            for _ in 0..f.uint()? {
                last = (last.0 + f.int()?, last.1 + f.int()?);
                ring.push((last.0 as f64 / 100.0, last.1 as f64 / 100.0));
            }
            rings.push(ring);
        }
        countries.push(Country { code, name, also, at, rings });
    }
    let mut cities = Vec::new();
    for _ in 0..f.uint()? {
        let name = f.text()?;
        let also = names(format!("{name}|{}", f.text()?));
        cities.push(City { name, also, code: f.text()?, region: f.text()?, at: f.at()?, people: f.uint()? });
    }
    // The largest first: it is the one a name alone means.
    cities.sort_by_key(|c| std::cmp::Reverse(c.people));
    Some(World { countries, cities })
}

/// A name as it is compared: its letters without accents, case, spaces or marks.
fn fold(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'č' => out.push('c'),
            'ð' | 'ď' | 'đ' => out.push('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ğ' | 'ģ' => out.push('g'),
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => out.push('i'),
            'ķ' => out.push('k'),
            'ł' | 'ļ' | 'ľ' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => out.push('o'),
            'ŕ' | 'ř' => out.push('r'),
            'ś' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ţ' | 'ť' | 'ț' => out.push('t'),
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

/// Names people use that the data doesn't have.
const ALIASES: [(&str, &str); 12] = [
    ("uk", "GB"),
    ("greatbritain", "GB"),
    ("america", "US"),
    ("holland", "NL"),
    ("czechrepublic", "CZ"),
    ("burma", "MM"),
    ("ivorycoast", "CI"),
    ("uae", "AE"),
    ("turkey", "TR"),
    ("swaziland", "SZ"),
    ("macedonia", "MK"),
    ("capeverde", "CV"),
];
const CITY_ALIASES: [(&str, &str); 26] = [
    ("kiev", "kyiv"),
    ("bangalore", "bengaluru"),
    ("newyorkcity", "newyork"),
    ("nyc", "newyork"),
    ("calcutta", "kolkata"),
    ("bombay", "mumbai"),
    ("munchen", "munich"),
    ("koln", "cologne"),
    ("wien", "vienna"),
    ("praha", "prague"),
    ("warszawa", "warsaw"),
    ("roma", "rome"),
    ("milano", "milan"),
    ("firenze", "florence"),
    ("venezia", "venice"),
    ("napoli", "naples"),
    ("torino", "turin"),
    ("lisboa", "lisbon"),
    ("geneve", "geneva"),
    ("copenhagen", "kobenhavn"),
    ("gothenburg", "goteborg"),
    ("bruxelles", "brussels"),
    ("moskva", "moscow"),
    ("bucuresti", "bucharest"),
    ("sevilla", "seville"),
    ("athina", "athens"),
];

/// The country `name` names, by any of its names or codes.
pub(super) fn country(name: &str) -> Option<&'static Country> {
    let wanted = fold(name);
    let code = ALIASES.iter().find(|a| a.0 == wanted).map_or(name.trim(), |a| a.1);
    let all = &WORLD.countries;
    let by_code = || all.iter().find(|c| code.len() == 2 && c.code == code);
    all.iter().find(|c| !wanted.is_empty() && c.also.contains(&wanted)).or_else(by_code)
}

/// A place by its name: what it is called, its latitude and longitude, and its code when it is a
/// country.
pub(super) struct Found {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub country: String,
}

impl Found {
    fn country(c: &Country) -> Self {
        Self { name: c.name.clone(), lat: c.at.1, lon: c.at.0, country: c.code.clone() }
    }
}

fn city(name: &str) -> Option<&'static City> {
    // "Portland, Maine": a region or a country says which.
    let (name, within) = name.split_once(',').map_or((name, None), |(a, b)| (a, Some(b)));
    let wanted = fold(name);
    let wanted = CITY_ALIASES.iter().find(|a| a.0 == wanted).map_or(wanted, |a| a.1.to_string());
    let code = within.and_then(country).map(|c| c.code.as_str());
    let region = within.map(fold);
    let inside = |c: &City| region.as_ref().is_none_or(|r| Some(c.code.as_str()) == code || fold(&c.region) == *r);
    let all = || WORLD.cities.iter().filter(|c| inside(c));
    if wanted.is_empty() {
        return None;
    }
    all().find(|c| fold(&c.name) == wanted).or_else(|| all().find(|c| c.also.contains(&wanted)))
}

pub(super) fn find(name: &str) -> Option<Found> {
    if let Some(c) = country(name) {
        return Some(Found::country(c));
    }
    city(name).map(|c| Found { name: c.name.clone(), lat: c.at.1, lon: c.at.0, country: String::new() })
}

/// Up to `most` places whose names start with `text`, countries first, then the largest cities.
pub(super) fn search(text: &str, most: usize) -> Vec<Found> {
    let wanted = fold(text);
    let starts = |names: &[String]| names.iter().any(|n| n.starts_with(&wanted));
    let countries = WORLD.countries.iter().filter(|c| starts(&c.also)).map(Found::country);
    let cities = WORLD.cities.iter().filter(|c| starts(&c.also)).map(|c| {
        let of = WORLD.countries.iter().find(|k| k.code == c.code).map_or("", |k| k.name.as_str());
        Found { name: if of.is_empty() { c.name.clone() } else { format!("{}, {of}", c.name) }, lat: c.at.1, lon: c.at.0, country: String::new() }
    });
    if wanted.is_empty() { Vec::new() } else { countries.chain(cities).take(most).collect() }
}

/// The parts of the world with an area of their own.
pub(super) const PARTS: [(&str, [f64; 4]); 9] = [
    ("World", [-180.0, -57.0, 180.0, 80.0]),
    ("Europe", [-13.0, 34.0, 42.0, 71.0]),
    ("Africa", [-20.0, -36.0, 54.0, 38.5]),
    ("Asia", [25.0, -12.0, 150.0, 60.0]),
    ("Middle East", [24.0, 11.0, 65.0, 43.0]),
    ("Southeast Asia", [90.0, -12.0, 142.0, 29.0]),
    ("North America", [-169.0, 7.0, -51.0, 73.0]),
    ("South America", [-84.0, -56.0, -33.0, 14.0]),
    ("Oceania", [110.0, -48.0, 180.0, 2.0]),
];

/// The area `name` names: a part of the world, a country, or the land around a city.
pub(super) fn area(name: &str) -> Option<MapArea> {
    let wanted = fold(name);
    if let Some((_, [west, south, east, north])) = PARTS.iter().find(|p| fold(p.0) == wanted) {
        return Some(MapArea { west: *west, south: *south, east: *east, north: *north });
    }
    if let Some(c) = country(name) {
        return extent(c).map(|a| grown(a, 0.06));
    }
    city(name).map(|c| MapArea { west: c.at.0 - 4.0, south: c.at.1 - 2.5, east: c.at.0 + 4.0, north: c.at.1 + 2.5 })
}

/// The extent of a country's largest piece.
pub(super) fn extent(c: &Country) -> Option<MapArea> {
    let size = |r: &[(f64, f64)]| {
        let next = r.iter().skip(1).chain(r.first());
        r.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>().abs()
    };
    let main = c.rings.iter().max_by(|a, b| size(a).total_cmp(&size(b)))?;
    main.iter().map(|p| MapArea { west: p.0, south: p.1, east: p.0, north: p.1 }).reduce(joined)
}

pub(super) fn joined(a: MapArea, b: MapArea) -> MapArea {
    MapArea { west: a.west.min(b.west), south: a.south.min(b.south), east: a.east.max(b.east), north: a.north.max(b.north) }
}

/// `a` with `by` of its size more on each side.
pub(super) fn grown(a: MapArea, by: f64) -> MapArea {
    let (w, h) = ((a.east - a.west) * by, (a.north - a.south) * by);
    MapArea { west: a.west - w, south: a.south - h, east: a.east + w, north: a.north + h }
}

/// `ring` cut to the box from (`x0`, `y0`) to (`x1`, `y1`).
fn cut(ring: Vec<(f64, f64)>, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> Vec<(f64, f64)> {
    let sides: [(bool, f64, bool); 4] = [(true, x0, true), (true, x1, false), (false, y0, true), (false, y1, false)];
    let mut ring = ring;
    for (across, edge, above) in sides {
        let v = |p: (f64, f64)| if across { p.0 } else { p.1 };
        let inside = |p: (f64, f64)| if above { v(p) >= edge } else { v(p) <= edge };
        let mut out = Vec::with_capacity(ring.len());
        for (i, b) in ring.iter().copied().enumerate() {
            let a = ring[if i == 0 { ring.len() - 1 } else { i - 1 }];
            if inside(a) != inside(b) {
                let t = (edge - v(a)) / (v(b) - v(a));
                out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
            if inside(b) {
                out.push(b);
            }
        }
        ring = out;
    }
    ring
}

/// The countries' shapes in `area`, in map units: `of` names the layer each one is in. Points lie
/// on one grid, so neighbours keep one border.
pub(super) fn shapes(area: MapArea, layers: usize, of: impl Fn(&str) -> usize) -> Vec<BezPath> {
    let mut out = vec![BezPath::new(); layers];
    let around = (-PAST, -PAST, MAP_UNITS + PAST, area.height() + PAST);
    let snap = |v: f64| (v / GRID).round() * GRID;
    for c in &WORLD.countries {
        let Some(path) = out.get_mut(of(&c.code)) else { continue };
        for ring in &c.rings {
            let points: Vec<(f64, f64)> = ring.iter().map(|p| area.at(p.1, p.0)).collect();
            let mut points: Vec<(f64, f64)> = cut(points, around).into_iter().map(|p| (snap(p.0), snap(p.1))).collect();
            points.dedup();
            if points.len() < 3 {
                continue;
            }
            for (i, p) in points.into_iter().enumerate() {
                if i == 0 { path.move_to(p) } else { path.line_to(p) }
            }
            path.close_path();
        }
    }
    out
}

/// The names of the countries in `area` that have room for theirs, the widest first.
pub(super) fn names(area: MapArea) -> Vec<MapName> {
    let mut all: Vec<(f64, MapName)> = WORLD
        .countries
        .iter()
        .filter(|c| area.holds(c.at.1, c.at.0))
        .filter_map(|c| {
            let e = extent(c)?;
            let wide = (e.east - e.west) / (area.east - area.west) * MAP_UNITS;
            let room = wide / (c.name.chars().count() as f64 * 8.5);
            (room >= 1.0).then(|| (wide, MapName { text: c.name.clone(), lat: c.at.1, lon: c.at.0, water: false }))
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|n| n.1).take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_by_the_names_people_use() {
        for (name, lat, lon) in [
            ("Berlin", 52.5, 13.4),
            ("münchen", 48.1, 11.6),
            ("São Paulo", -23.5, -46.6),
            ("New York", 40.7, -74.0),
            ("Kiev", 50.4, 30.5),
            ("Zürich", 47.4, 8.5),
        ] {
            let f = find(name).unwrap_or_else(|| panic!("{name}"));
            assert!((f.lat - lat).abs() < 0.6 && (f.lon - lon).abs() < 0.6, "{name}: {}, {}", f.lat, f.lon);
        }
        assert!(
            find("Birmingham, Alabama").unwrap().lon < -80.0 && find("Birmingham").unwrap().lon > -5.0 && find("Paris, France").unwrap().lon > 0.0
        );
        for (name, code) in
            [("US", "US"), ("usa", "US"), ("UK", "GB"), ("Deutschland", ""), ("France", "FR"), ("South Korea", "KR"), ("Czech Republic", "CZ")]
        {
            assert_eq!(country(name).map_or("", |c| &c.code), code, "{name}");
        }
        assert!(find("Atlantis").is_none() && find("").is_none());
        assert!(search("berl", 5).iter().any(|f| f.name == "Berlin, Germany"));
    }
}
