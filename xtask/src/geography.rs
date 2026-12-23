//! `cargo xtask geography <countries.geojson> <cities.geojson>`: packs Natural Earth's countries
//! (1:50m `admin_0_countries`) and cities (1:10m `populated_places_simple`) into the file board maps
//! are drawn from. `figcraft_engine::board_map::world` reads it and says what is in it.

use std::io::Write as _;
use std::path::Path;

use serde_json::Value;

struct Out(Vec<u8>);

impl Out {
    fn uint(&mut self, mut v: u64) {
        while v > 127 {
            self.0.push((v & 127) as u8 | 128);
            v >>= 7;
        }
        self.0.push(v as u8);
    }

    fn int(&mut self, v: i64) {
        self.uint(((v << 1) ^ (v >> 63)) as u64);
    }

    fn text(&mut self, s: &str) {
        self.uint(s.len() as u64);
        self.0.extend(s.as_bytes());
    }
}

/// Hundredths of a degree.
fn grid(v: &Value) -> i64 {
    (v.as_f64().unwrap_or(0.0) * 100.0).round() as i64
}

fn features(path: &str) -> Option<Vec<Value>> {
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    v["features"].as_array().cloned()
}

pub fn pack(root: &Path, countries: &str, cities: &str) -> bool {
    let (Some(countries), Some(cities)) = (features(countries), features(cities)) else {
        eprintln!("geography: can't read the GeoJSON files");
        return false;
    };
    let mut out = Out(Vec::new());
    out.uint(countries.len() as u64);
    for c in &countries {
        let p = &c["properties"];
        let s = |k: &str| p[k].as_str().filter(|s| *s != "-99").unwrap_or("");
        out.text(s("ISO_A2_EH"));
        out.text(s("NAME_EN"));
        let mut also: Vec<&str> = ["NAME", "NAME_LONG", "ADMIN", "FORMAL_EN", "ISO_A3_EH"].map(s).into_iter().filter(|n| !n.is_empty()).collect();
        also.dedup();
        out.text(&also.join("|"));
        out.text(s("CONTINENT"));
        out.int(grid(&p["LABEL_X"]));
        out.int(grid(&p["LABEL_Y"]));
        let g = &c["geometry"];
        let polygons = if g["type"] == "Polygon" { vec![g["coordinates"].clone()] } else { g["coordinates"].as_array().cloned().unwrap_or_default() };
        let mut rings: Vec<Vec<(i64, i64)>> = Vec::new();
        for ring in polygons.iter().filter_map(Value::as_array).flatten().filter_map(Value::as_array) {
            let mut points: Vec<(i64, i64)> = ring.iter().map(|p| (grid(&p[0]), grid(&p[1]))).collect();
            points.dedup();
            // It ends where it starts.
            points.pop();
            if points.len() > 2 {
                rings.push(points);
            }
        }
        out.uint(rings.len() as u64);
        for ring in rings {
            out.uint(ring.len() as u64);
            let mut last = (0, 0);
            for (x, y) in ring {
                out.int(x - last.0);
                out.int(y - last.1);
                last = (x, y);
            }
        }
    }
    out.uint(cities.len() as u64);
    for c in &cities {
        let (p, at) = (&c["properties"], &c["geometry"]["coordinates"]);
        let s = |k: &str| p[k].as_str().filter(|s| *s != "-99").unwrap_or("");
        out.text(s("name"));
        out.text(&if s("nameascii") == s("name") { s("namealt").to_string() } else { format!("{}|{}", s("nameascii"), s("namealt")) });
        out.text(s("iso_a2"));
        out.text(s("adm1name"));
        out.int(grid(&at[0]));
        out.int(grid(&at[1]));
        out.uint(p["pop_max"].as_f64().unwrap_or(0.0).max(0.0) as u64 / 1000);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let packed = z.write_all(&out.0).and_then(|()| z.finish());
    let path = root.join("assets/geography/world.bin");
    let done = packed.and_then(|b| std::fs::create_dir_all(path.with_file_name("")).and_then(|()| std::fs::write(&path, &b)).map(|()| b.len()));
    match done {
        Ok(n) => eprintln!("geography: {} countries, {} cities, {n} bytes", countries.len(), cities.len()),
        Err(e) => eprintln!("geography: {e}"),
    }
    path.is_file()
}
