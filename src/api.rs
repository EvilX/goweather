//! Open-Meteo client.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{NaiveDate, NaiveDateTime, Utc};
use serde::Deserialize;

use crate::conditions::Condition;
use crate::i18n::Lang;
use crate::model::{Current, Day, Hour, LOCATED_PREFIX, Location, Sun, Weather};

const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
const SEARCH_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const PLACE_URL: &str = "https://geocoding-api.open-meteo.com/v1/get";
const REVERSE_URL: &str = "https://nominatim.openstreetmap.org/reverse";
const FORECAST_DAYS: &str = "14";

pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        // Nominatim refuses clients that do not name themselves.
        .user_agent(concat!("GoWeather/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub(crate) fn get(url: &str, query: &[(&str, &str)]) -> Result<String, String> {
    agent(Duration::from_secs(15))
        .get(url)
        .query_pairs(query.iter().copied())
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| e.to_string())
}

pub fn fetch(location: &Location) -> Result<Weather, String> {
    let body = get(
        FORECAST_URL,
        &[
            ("latitude", &location.latitude.to_string()),
            ("longitude", &location.longitude.to_string()),
            (
                "current",
                "temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m",
            ),
            (
                "hourly",
                "temperature_2m,weather_code,precipitation_probability,is_day,\
                 wind_gusts_10m,rain,showers,snowfall",
            ),
            (
                "daily",
                "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,\
                 precipitation_sum,wind_speed_10m_max,sunrise,sunset,daylight_duration,moonrise,moonset,moon_phase",
            ),
            ("wind_speed_unit", "ms"),
            ("timezone", "auto"),
            ("forecast_days", FORECAST_DAYS),
        ],
    )?;
    parse_forecast(&body)
}

/// Finds locations by name. Open-Meteo only matches names in the requested language,
/// so the language of the alphabet goes first and the others are the fallback.
pub fn search(query: &str) -> Result<Vec<Location>, String> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    for lang in search_order(query) {
        let body = get(SEARCH_URL, &[("name", query), ("count", "10"), ("language", lang.code())])?;
        let found = parse_search(&body)?;
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(Vec::new())
}

fn search_order(query: &str) -> [Lang; 3] {
    let has = |letters: std::ops::RangeInclusive<char>| query.chars().any(|c| letters.contains(&c));
    let first = if has('\u{400}'..='\u{4ff}') {
        Lang::Ru
    } else if has('\u{370}'..='\u{3ff}') || has('\u{1f00}'..='\u{1fff}') {
        Lang::El
    } else {
        Lang::En
    };
    let mut order = Lang::ALL;
    order.sort_by_key(|l| *l != first);
    order
}

/// Describes the point found by the location service. Only coordinates rounded to
/// about a kilometre leave the computer. Without a name it is "My location".
pub fn locate(latitude: f64, longitude: f64, lang: Lang) -> Location {
    let mut location = located(latitude, longitude, lang);
    let body = get(
        REVERSE_URL,
        &[
            ("lat", &location.latitude.to_string()),
            ("lon", &location.longitude.to_string()),
            ("format", "jsonv2"),
            ("zoom", "13"),
            ("accept-language", lang.code()),
        ],
    );
    match body.and_then(|b| parse_reverse(&b)) {
        Ok((name, region, country)) => {
            (location.name, location.region, location.country) = (name, region, country);
        }
        Err(e) => eprintln!("cannot name the location: {e}"),
    }
    location
}

fn located(latitude: f64, longitude: f64, lang: Lang) -> Location {
    // Adding zero turns -0 into 0.
    let round = |degrees: f64| (degrees * 100.0).round() / 100.0 + 0.0;
    let (latitude, longitude) = (round(latitude), round(longitude));
    Location {
        id: format!("{LOCATED_PREFIX}{latitude:.2}_{longitude:.2}"),
        name: lang.t("My location").into(),
        region: String::new(),
        country: String::new(),
        latitude,
        longitude,
    }
}

#[derive(Deserialize)]
struct RawReverse {
    #[serde(default)]
    address: HashMap<String, String>,
}

/// Name, region and country.
fn parse_reverse(body: &str) -> Result<(String, String, String), String> {
    let raw: RawReverse = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let first = |keys: &[&str]| keys.iter().find_map(|k| raw.address.get(*k)).cloned();
    let name = first(&["village", "town", "city", "hamlet", "municipality", "county", "state"])
        .ok_or("no settlement here")?;
    let part = |keys: &[&str]| first(keys).unwrap_or_default();
    Ok((name, part(&["state", "region", "county"]), part(&["country"])))
}

/// Two letters of the country, in upper case.
pub fn country(location: &Location) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Found {
        country_code: Option<String>,
        #[serde(default)]
        address: HashMap<String, String>,
    }
    let body = if location.is_located() {
        let (latitude, longitude) = (location.latitude.to_string(), location.longitude.to_string());
        let place = [("lat", latitude.as_str()), ("lon", &longitude)];
        get(REVERSE_URL, &[&place[..], &[("format", "jsonv2"), ("zoom", "3")]].concat())?
    } else {
        get(PLACE_URL, &[("id", &location.id)])?
    };
    let found: Found = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    // Places outside of countries, such as Antarctica, have no code.
    let code = found.country_code.or_else(|| found.address.get("country_code").cloned());
    Ok(code.unwrap_or_default().to_uppercase())
}

#[derive(Deserialize)]
struct RawForecast {
    utc_offset_seconds: i64,
    elevation: Option<f64>,
    current: RawCurrent,
    hourly: RawHourly,
    daily: RawDaily,
}

#[derive(Deserialize)]
struct RawCurrent {
    temperature_2m: f64,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<f64>,
    is_day: u8,
    weather_code: u8,
    wind_speed_10m: Option<f64>,
}

#[derive(Deserialize)]
struct RawHourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<u8>>,
    precipitation_probability: Vec<Option<f64>>,
    is_day: Vec<Option<u8>>,
    #[serde(default)]
    wind_gusts_10m: Vec<Option<f64>>,
    #[serde(default)]
    rain: Vec<Option<f64>>,
    #[serde(default)]
    showers: Vec<Option<f64>>,
    #[serde(default)]
    snowfall: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct RawDaily {
    time: Vec<NaiveDate>,
    weather_code: Vec<Option<u8>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    precipitation_probability_max: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_sum: Vec<Option<f64>>,
    #[serde(default)]
    wind_speed_10m_max: Vec<Option<f64>>,
    sunrise: Vec<Option<String>>,
    sunset: Vec<Option<String>>,
    daylight_duration: Vec<Option<f64>>,
    moonrise: Vec<Option<String>>,
    moonset: Vec<Option<String>>,
    moon_phase: Vec<Option<f64>>,
}

fn at<T: Clone>(values: &[Option<T>], i: usize) -> Option<T> {
    values.get(i).cloned().flatten()
}

fn time(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M").ok()
}

fn time_at(values: &[Option<String>], i: usize) -> Option<NaiveDateTime> {
    at(values, i).and_then(|t| time(&t))
}

/// The API reports midnight for days without a sunrise or sunset, so the length
/// of the day decides.
fn sun(raw: &RawDaily, i: usize) -> Sun {
    match at(&raw.daylight_duration, i) {
        Some(d) if d <= 0.0 => Sun::PolarNight,
        Some(d) if d >= 86_400.0 => Sun::PolarDay,
        _ => match (time_at(&raw.sunrise, i), time_at(&raw.sunset, i)) {
            (Some(rise), Some(set)) => Sun::Normal { rise, set },
            _ => Sun::Unknown,
        },
    }
}

pub fn parse_forecast(body: &str) -> Result<Weather, String> {
    let raw: RawForecast = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let c = &raw.current;
    let current = Current {
        temperature: c.temperature_2m,
        feels_like: c.apparent_temperature.unwrap_or(c.temperature_2m),
        humidity: c.relative_humidity_2m,
        wind: c.wind_speed_10m,
        condition: Condition::from_wmo(c.weather_code),
        is_day: c.is_day == 1,
    };
    let h = &raw.hourly;
    let hours = (0..h.time.len())
        .filter_map(|i| {
            Some(Hour {
                time: time(&h.time[i])?,
                temperature: at(&h.temperature_2m, i)?,
                condition: Condition::from_wmo(at(&h.weather_code, i)?),
                precipitation: at(&h.precipitation_probability, i),
                is_day: at(&h.is_day, i) != Some(0),
                gust: at(&h.wind_gusts_10m, i),
                rain: match (at(&h.rain, i), at(&h.showers, i)) {
                    (None, None) => None,
                    (rain, showers) => Some(rain.unwrap_or(0.0) + showers.unwrap_or(0.0)),
                },
                snow: at(&h.snowfall, i),
            })
        })
        .collect();
    let d = &raw.daily;
    let days = (0..d.time.len())
        .filter_map(|i| {
            Some(Day {
                date: d.time[i],
                condition: Condition::from_wmo(at(&d.weather_code, i)?),
                max: at(&d.temperature_2m_max, i)?,
                min: at(&d.temperature_2m_min, i)?,
                precipitation: at(&d.precipitation_probability_max, i),
                precipitation_sum: at(&d.precipitation_sum, i),
                wind: at(&d.wind_speed_10m_max, i),
                sun: sun(d, i),
                moonrise: time_at(&d.moonrise, i),
                moonset: time_at(&d.moonset, i),
                moon_phase: at(&d.moon_phase, i),
            })
        })
        .collect();
    Ok(Weather {
        fetched: Utc::now(),
        utc_offset: raw.utc_offset_seconds,
        elevation: raw.elevation,
        current,
        hours,
        days,
    })
}

#[derive(Deserialize)]
struct RawSearch {
    #[serde(default)]
    results: Vec<RawPlace>,
}

#[derive(Deserialize)]
struct RawPlace {
    id: u64,
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    country: String,
}

pub fn parse_search(body: &str) -> Result<Vec<Location>, String> {
    let raw: RawSearch = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(raw
        .results
        .into_iter()
        .map(|p| Location {
            id: p.id.to_string(),
            name: p.name,
            region: p.admin1,
            country: p.country,
            latitude: p.latitude,
            longitude: p.longitude,
        })
        .collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::TimeDelta;
    use serde_json::{Value, json};

    pub const FORECAST: &str = include_str!("../tests/fixtures/forecast.json");

    fn dt(text: &str) -> NaiveDateTime {
        time(text).unwrap()
    }

    #[test]
    fn reverse_names() {
        let parse = |address: Value| parse_reverse(&json!({ "address": address }).to_string());
        assert_eq!(
            parse(json!({"suburb": "Mitte", "city": "Berlin", "country": "Germany"})),
            Ok(("Berlin".into(), "".into(), "Germany".into()))
        );
        assert_eq!(
            parse(
                json!({"village": "Oia", "city": "Ia Municipal Unit", "state": "Aegean", "country": "Greece"})
            ),
            Ok(("Oia".into(), "Aegean".into(), "Greece".into()))
        );
        assert!(parse_reverse(r#"{"error":"Unable to geocode"}"#).is_err());
        assert!(parse_reverse("<html>").is_err());
    }

    #[test]
    fn alphabet_chooses_the_first_language() {
        assert_eq!(search_order("Berlin"), [Lang::En, Lang::Ru, Lang::El]);
        assert_eq!(search_order("Берлин"), [Lang::Ru, Lang::En, Lang::El]);
        assert_eq!(search_order("Αθήνα"), [Lang::El, Lang::En, Lang::Ru]);
    }

    #[test]
    fn located_id() {
        let l = located(-33.86785, 151.20732, Lang::En);
        assert_eq!((l.id.as_str(), l.latitude, l.longitude), ("geo--33.87_151.21", -33.87, 151.21));
        assert_eq!(located(-0.001, 0.001, Lang::En).id, "geo-0.00_0.00");
        assert_eq!(located(1.0, 1.0, Lang::Ru).name, "Моё местоположение");
    }

    #[test]
    fn real_forecast() {
        let w = parse_forecast(FORECAST).unwrap();
        assert_eq!(w.utc_offset, 3600);
        assert_eq!((w.hours.len(), w.days.len()), (240, 10));
        assert!(matches!(w.days[0].sun, Sun::Normal { .. }));
        assert_eq!(w.next_hours(dt("2026-12-28T13:40"), 24).len(), 24);
        assert_eq!(w.next_hours(dt("2026-12-28T13:40"), 24)[0].time, dt("2026-12-28T13:00"));
        // Past the end of the forecast.
        assert!(w.next_hours(dt("2027-03-01T00:00"), 24).is_empty());
        assert!(w.today(dt("2027-03-01T00:00")).is_none());
    }

    #[test]
    fn polar_and_missing_moon() {
        let mut v: Value = serde_json::from_str(FORECAST).unwrap();
        v["daily"]["daylight_duration"][0] = json!(0.0);
        v["daily"]["daylight_duration"][1] = json!(86400.0);
        v["daily"]["moonrise"][0] = Value::Null;
        let w = parse_forecast(&v.to_string()).unwrap();
        assert_eq!(w.days[0].sun, Sun::PolarNight);
        assert_eq!(w.days[1].sun, Sun::PolarDay);
        assert_eq!(w.days[0].moonrise, None);
    }

    #[test]
    fn missing_hour_is_skipped() {
        let mut v: Value = serde_json::from_str(FORECAST).unwrap();
        v["hourly"]["temperature_2m"][5] = Value::Null;
        assert_eq!(parse_forecast(&v.to_string()).unwrap().hours.len(), 239);
    }

    #[test]
    fn stale_cache_uses_hourly() {
        let mut w = parse_forecast(FORECAST).unwrap();
        w.current.temperature = 99.0;
        let fetched = dt("2026-12-28T12:00").and_utc();
        w.fetched = fetched;
        assert_eq!(w.now_at(fetched + TimeDelta::minutes(30)).temperature, 99.0);
        let later = fetched + TimeDelta::hours(26);
        let local = w.local_now(later);
        assert_eq!(local, dt("2026-12-29T15:00"));
        assert_eq!(w.now_at(later).temperature, w.hours[24 + 15].temperature);
        assert_eq!(w.today(local).unwrap().date, local.date());
    }

    #[test]
    fn errors_and_empty_search() {
        assert!(parse_forecast(r#"{"error":true,"reason":"limit"}"#).is_err());
        assert!(parse_search(r#"{"generationtime_ms":0.08}"#).unwrap().is_empty());
        let found = parse_search(
            r#"{"results":[{"id":2950159,"name":"Берлин","latitude":52.5,"longitude":13.4,"country":"Германия","admin1":"Берлин"}]}"#,
        )
        .unwrap();
        assert_eq!((found[0].id.as_str(), found[0].area().as_str()), ("2950159", "Германия"));
    }
}
