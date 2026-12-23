//! A map's places as text, a line each: `Berlin`, `Berlin: 120`, `Portland, Maine: 3`,
//! `Head office (52.52, 13.40): 12`.

use figcraft_doc::{BoardMap, MapPlace, MapShow, figure};

use super::world;

/// The places `text` lists, or the line that can't be read and why. A name `known` already has
/// stays where it is.
pub(super) fn read(text: &str, known: &[MapPlace], show: MapShow) -> Result<Vec<MapPlace>, String> {
    let lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let all: Vec<MapPlace> = lines.map(|(i, l)| line(l, known, show).map_err(|why| format!("line {}: {why}", i + 1))).collect::<Result<_, _>>()?;
    if all.len() > figcraft_doc::MAP_MAX_PLACES {
        return Err(format!("a map holds {} places", figcraft_doc::MAP_MAX_PLACES));
    }
    Ok(all)
}

fn line(s: &str, known: &[MapPlace], show: MapShow) -> Result<MapPlace, String> {
    let s = s.trim().trim_start_matches(['-', '*', '•']).trim();
    let (name, value) = match s.rsplit_once(':') {
        Some((name, value)) => {
            let value = value.trim();
            if !value.is_empty() && figure(value).is_none() {
                return Err(format!("`{value}` isn't a number (a line is a place and its value, like `Berlin: 120`)"));
            }
            (name.trim(), value)
        }
        None => (s, ""),
    };
    let at = name.strip_suffix(')').and_then(|n| n.rsplit_once('(')).and_then(|(n, at)| {
        let (lat, lon) = at.split_once(',')?;
        Some((n.trim(), lat.trim().parse::<f64>().ok()?, lon.trim().parse::<f64>().ok()?))
    });
    place(at.map_or(name, |a| a.0), at.map(|a| (a.1, a.2)), value, known, show)
}

/// The place `name`, at `at` or where that name is.
pub(super) fn place(name: &str, at: Option<(f64, f64)>, value: &str, known: &[MapPlace], show: MapShow) -> Result<MapPlace, String> {
    let made = |name: &str, (lat, lon): (f64, f64), country: &str| MapPlace {
        name: name.to_string(),
        lat,
        lon,
        value: value.to_string(),
        country: country.to_string(),
    };
    if show == MapShow::Countries {
        let c = world::country(name).ok_or_else(|| format!("no country is called `{name}`{}", like(name)))?;
        let at = world::find(&c.name).map_or((0.0, 0.0), |f| (f.lat, f.lon));
        return Ok(made(&c.name, at, &c.code));
    }
    if let Some((lat, lon)) = at {
        let ok = (-85.0..=85.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        return if ok { Ok(made(name, (lat, lon), "")) } else { Err(format!("({lat}, {lon}) isn't a latitude and a longitude")) };
    }
    if name.is_empty() {
        return Err("the place has no name".into());
    }
    if let Some(k) = known.iter().find(|k| k.name == name) {
        return Ok(made(name, (k.lat, k.lon), &k.country));
    }
    let f = world::find(name)
        .ok_or_else(|| format!("no place called `{name}` is known{}; give its latitude and longitude, like `{name} (52.52, 13.40)`", like(name)))?;
    // Called as it was written, without the country that said which one.
    Ok(made(name.split(',').next().unwrap_or(name).trim(), (f.lat, f.lon), &f.country))
}

/// What may have been meant.
fn like(name: &str) -> String {
    let start: String = name.chars().take(4).collect();
    let near: Vec<String> = world::search(&start, 3).into_iter().map(|f| f.name).collect();
    if near.is_empty() { String::new() } else { format!(" (known: {})", near.join("; ")) }
}

pub(super) fn write(m: &BoardMap) -> String {
    let line = |p: &MapPlace| {
        let near = |f: world::Found| (f.lat - p.lat).abs() < 0.02 && (f.lon - p.lon).abs() < 0.02;
        let known = m.show == MapShow::Countries || world::find(&p.name).is_some_and(near);
        let at = if known { String::new() } else { format!(" ({}, {})", round(p.lat), round(p.lon)) };
        let value = if p.value.is_empty() { String::new() } else { format!(": {}", p.value) };
        format!("{}{at}{value}", p.name)
    };
    m.places.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn round(v: f64) -> f64 {
    (v * 1e5).round() / 1e5
}
