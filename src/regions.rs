//! Which warning area of MeteoAlarm a location belongs to.

use std::fmt;
use std::io::Read;

use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

/// Longitude and latitude, as in GeoJSON.
pub type Point = (f64, f64);

/// Borders in the file are coarse, so a town on the coast may lie outside of them.
const NEAR_KM: f64 = 10.0;

/// Where to look for the warnings of a location.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Area {
    /// Two letters, in upper case.
    pub country: String,
    /// `None` until the borders are downloaded.
    pub codes: Option<Vec<String>>,
}

/// Name of the country in the addresses of feeds; `None` if it takes no part in MeteoAlarm.
pub fn feed(country: &str) -> Option<&'static str> {
    Some(match country {
        "AD" => "andorra",
        "AT" => "austria",
        "BE" => "belgium",
        "BA" => "bosnia-herzegovina",
        "BG" => "bulgaria",
        "HR" => "croatia",
        "CY" => "cyprus",
        "CZ" => "czechia",
        "DK" => "denmark",
        "EE" => "estonia",
        "FI" => "finland",
        "FR" => "france",
        "DE" => "germany",
        "GR" => "greece",
        "HU" => "hungary",
        "IS" => "iceland",
        "IE" => "ireland",
        "IL" => "israel",
        "IT" => "italy",
        "LV" => "latvia",
        "LT" => "lithuania",
        "LU" => "luxembourg",
        "MT" => "malta",
        "MD" => "moldova",
        "ME" => "montenegro",
        "NL" => "netherlands",
        "NO" => "norway",
        "PL" => "poland",
        "PT" => "portugal",
        "MK" => "republic-of-north-macedonia",
        "RO" => "romania",
        "RS" => "serbia",
        "SK" => "slovakia",
        "SI" => "slovenia",
        "ES" => "spain",
        "SE" => "sweden",
        "CH" => "switzerland",
        "UA" => "ukraine",
        "GB" => "united-kingdom",
        _ => return None,
    })
}

/// These countries send the outline of the area with each warning, or are not in the
/// file of borders.
pub fn has_borders(country: &str) -> bool {
    feed(country).is_some()
        && !["AD", "CH", "EE", "GB", "IL", "LU", "NO", "SE", "UA"].contains(&country)
}

pub fn contains(ring: &[Point], (x, y): Point) -> bool {
    let mut inside = false;
    let mut previous = ring.last().copied().unwrap_or_default();
    for &(ax, ay) in ring {
        let (bx, by) = previous;
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            inside = !inside;
        }
        previous = (ax, ay);
    }
    inside
}

fn distance_km(ring: &[Point], (x, y): Point) -> f64 {
    const KM_PER_DEGREE: f64 = 111.2;
    let scale = y.to_radians().cos();
    let local = |p: Point| ((p.0 - x) * scale * KM_PER_DEGREE, (p.1 - y) * KM_PER_DEGREE);
    ring.windows(2)
        .map(|pair| {
            let ((ax, ay), (bx, by)) = (local(pair[0]), local(pair[1]));
            let (dx, dy) = (bx - ax, by - ay);
            let length = dx * dx + dy * dy;
            let t =
                if length > 0.0 { (-(ax * dx + ay * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
            (ax + t * dx).hypot(ay + t * dy)
        })
        .fold(f64::INFINITY, f64::min)
}

#[derive(Deserialize)]
struct Feature {
    geometry: Geometry,
    properties: Properties,
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "coordinates")]
enum Geometry {
    Polygon(Vec<Vec<Point>>),
    MultiPolygon(Vec<Vec<Vec<Point>>>),
}

#[derive(Deserialize)]
struct Properties {
    code: String,
    country: String,
}

/// Areas at sea have numbers from 801.
fn is_marine(code: &str) -> bool {
    code.len() == 5 && code.as_bytes()[2] == b'8'
}

/// Looks for the areas of several points while the file is being read.
struct Finder<'a> {
    places: &'a [(String, Point)],
    inside: Vec<Vec<String>>,
    nearest: Vec<Option<(f64, String)>>,
}

impl Finder<'_> {
    fn look(&mut self, feature: Feature) {
        let Properties { code, country } = feature.properties;
        if is_marine(&code) || !self.places.iter().any(|(c, _)| *c == country) {
            return;
        }
        let polygons = match feature.geometry {
            Geometry::Polygon(p) => vec![p],
            Geometry::MultiPolygon(p) => p,
        };
        for (i, (wanted, point)) in self.places.iter().enumerate() {
            if *wanted != country {
                continue;
            }
            // The first ring is the outline, the rest are holes.
            let hit = |rings: &Vec<Vec<Point>>| {
                rings.split_first().is_some_and(|(outline, holes)| {
                    contains(outline, *point) && !holes.iter().any(|h| contains(h, *point))
                })
            };
            if polygons.iter().any(hit) {
                self.inside[i].push(code.clone());
                continue;
            }
            let distance = polygons
                .iter()
                .flatten()
                .map(|ring| distance_km(ring, *point))
                .fold(f64::INFINITY, f64::min);
            if distance <= NEAR_KM && self.nearest[i].as_ref().is_none_or(|(d, _)| distance < *d) {
                self.nearest[i] = Some((distance, code.clone()));
            }
        }
    }
}

impl<'de> Visitor<'de> for &mut Finder<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a GeoJSON collection of features")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if key == "features" {
                map.next_value_seed(&mut *self)?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(feature) = seq.next_element()? {
            self.look(feature);
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for &mut Finder<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

/// Codes of the areas for each country and point. The file is large, so it is never
/// held in memory as a whole.
pub fn find(file: impl Read, places: &[(String, Point)]) -> Result<Vec<Vec<String>>, String> {
    let mut finder = Finder {
        places,
        inside: vec![Vec::new(); places.len()],
        nearest: vec![None; places.len()],
    };
    let mut json = serde_json::Deserializer::from_reader(std::io::BufReader::new(file));
    json.deserialize_map(&mut finder).map_err(|e| e.to_string())?;
    let near = finder.nearest.into_iter();
    Ok(finder
        .inside
        .into_iter()
        .zip(near)
        .map(|(inside, near)| {
            if inside.is_empty() {
                near.map(|(_, code)| code).into_iter().collect()
            } else {
                inside
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(code: &str, x: f64) -> String {
        format!(
            r#"{{"geometry":{{"coordinates":[[[{x},50.0],[{0},50.0],[{0},51.0],[{x},51.0],[{x},50.0]]],
            "type":"Polygon"}},"properties":{{"code":"{code}","country":"{1}","name":"","type":"EMMA_ID"}},"type":"Feature"}}"#,
            x + 1.0,
            &code[..2]
        )
    }

    #[test]
    fn inside_near_and_far() {
        let features = [feature("DE001", 10.0), feature("DE801", 11.0), feature("PL001", 12.0)];
        let file = format!(
            r#"{{"crs":{{"type":"name"}},"features":[{}],"type":"FeatureCollection"}}"#,
            features.join(",")
        );
        let places = [
            ("DE".to_string(), (10.5, 50.5)),
            ("DE".to_string(), (11.1, 50.5)), // at sea by the file, 7 km from the land
            ("DE".to_string(), (11.5, 50.5)),
            ("PL".to_string(), (10.5, 50.5)), // the border of another country
        ];
        let found = find(file.as_bytes(), &places).unwrap();
        assert_eq!(found, [vec!["DE001".to_string()], vec!["DE001".into()], vec![], vec![]]);
        assert!(find(&file.as_bytes()[..file.len() / 2], &places).is_err());
    }

    #[test]
    fn countries() {
        assert_eq!(feed("DE"), Some("germany"));
        assert_eq!(feed("US"), None);
        assert!(has_borders("DE") && !has_borders("NO") && !has_borders("US"));
    }
}
