use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Timelike, Utc};
use serde::{Deserialize, Serialize};

use crate::conditions::Condition;
use crate::i18n::Lang;
use crate::units::{Prefs, TempUnit, WindUnit};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Starts the ids of locations found by the location service.
pub const LOCATED_PREFIX: &str = "geo-";

impl Location {
    /// Found by the location service and named by OpenStreetMap.
    pub fn is_located(&self) -> bool {
        self.id.starts_with(LOCATED_PREFIX)
    }

    /// "Region, Country" without empty or repeated parts.
    pub fn area(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for part in [self.region.as_str(), self.country.as_str()] {
            if !part.is_empty() && part != self.name && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts.join(", ")
    }

    /// The map of precipitation on the site of Open-Meteo. The parameters mark the
    /// location, the fragment sets the zoom to see the weather around it.
    pub fn map_url(&self) -> String {
        let (lat, lon) = (self.latitude, self.longitude);
        format!(
            "https://maps.open-meteo.com/?domain=ecmwf_ifs&variable=precipitation\
             &lat={lat}&lon={lon}#6/{lat}/{lon}"
        )
    }
}

/// How often the weather is downloaded, in minutes.
pub const UPDATE_MINUTES: [u32; 3] = [15, 30, 60];

/// `None` means "as in the system".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub temperature: Option<TempUnit>,
    pub wind: Option<WindUnit>,
    pub lang: Option<Lang>,
    /// One of `UPDATE_MINUTES`.
    pub update_minutes: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { temperature: None, wind: None, lang: None, update_minutes: 30 }
    }
}

impl Settings {
    /// Time between updates. The file of settings may be edited by hand, so another
    /// number gives the nearest longer choice.
    pub fn update_interval(&self) -> TimeDelta {
        let [.., longest] = UPDATE_MINUTES;
        let minutes = UPDATE_MINUTES.into_iter().find(|m| *m >= self.update_minutes);
        TimeDelta::minutes(minutes.unwrap_or(longest).into())
    }

    pub fn resolve(&self, system: Prefs) -> Prefs {
        Prefs {
            temperature: self.temperature.unwrap_or(system.temperature),
            wind: self.wind.unwrap_or(system.wind),
            lang: self.lang.unwrap_or(system.lang),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Current {
    pub temperature: f64,
    pub feels_like: f64,
    pub humidity: Option<f64>,
    pub wind: Option<f64>,
    pub condition: Condition,
    pub is_day: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hour {
    pub time: NaiveDateTime,
    pub temperature: f64,
    pub condition: Condition,
    pub precipitation: Option<f64>,
    pub is_day: bool,
    /// Strongest gust, m/s.
    #[serde(default)]
    pub gust: Option<f64>,
    /// Millimetres.
    #[serde(default)]
    pub rain: Option<f64>,
    /// Centimetres.
    #[serde(default)]
    pub snow: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sun {
    Normal { rise: NaiveDateTime, set: NaiveDateTime },
    PolarDay,
    PolarNight,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub date: NaiveDate,
    pub condition: Condition,
    pub max: f64,
    pub min: f64,
    pub precipitation: Option<f64>,
    pub sun: Sun,
    pub moonrise: Option<NaiveDateTime>,
    pub moonset: Option<NaiveDateTime>,
    /// Millimetres in the whole day.
    pub precipitation_sum: Option<f64>,
    /// Strongest wind of the day, m/s.
    pub wind: Option<f64>,
    /// 0 is a new moon, 0.5 a full moon.
    pub moon_phase: Option<f64>,
}

/// Forecast of one location. All times are local to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub fetched: DateTime<Utc>,
    pub utc_offset: i64,
    /// Metres above the sea.
    #[serde(default)]
    pub elevation: Option<f64>,
    pub current: Current,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

impl Weather {
    pub fn local_now(&self, now: DateTime<Utc>) -> NaiveDateTime {
        now.naive_utc() + TimeDelta::seconds(self.utc_offset)
    }

    /// Current conditions. Once the measurement is much over an hour old, the forecast
    /// for this hour is closer to the truth than the measurement.
    pub fn now_at(&self, now: DateTime<Utc>) -> Current {
        // Updates may be an hour apart, and locations take turns.
        if now - self.fetched < TimeDelta::minutes(75) {
            return self.current;
        }
        match self.next_hours(self.local_now(now), 1).first() {
            Some(h) => Current {
                temperature: h.temperature,
                feels_like: h.temperature,
                humidity: None,
                wind: None,
                condition: h.condition,
                is_day: h.is_day,
            },
            None => self.current,
        }
    }

    /// Hours from the current one onwards.
    pub fn next_hours(&self, local: NaiveDateTime, count: usize) -> &[Hour] {
        let start = local.date().and_hms_opt(local.hour(), 0, 0).unwrap_or(local);
        let from = self.hours.partition_point(|h| h.time < start);
        &self.hours[from..(from + count).min(self.hours.len())]
    }

    /// Hours of one day; for today only those from the current hour onwards.
    pub fn day_hours(&self, date: NaiveDate, local: NaiveDateTime) -> &[Hour] {
        let rest = self.next_hours(local, self.hours.len());
        let from = rest.partition_point(|h| h.time.date() < date);
        let to = rest.partition_point(|h| h.time.date() <= date);
        &rest[from..to]
    }

    /// Days from today onwards.
    pub fn next_days(&self, local: NaiveDateTime) -> &[Day] {
        &self.days[self.days.partition_point(|d| d.date < local.date())..]
    }

    pub fn today(&self, local: NaiveDateTime) -> Option<&Day> {
        self.next_days(local).first().filter(|d| d.date == local.date())
    }
}

/// Illuminated part of the moon's disc, in percent.
pub fn moon_illumination(phase: f64) -> u8 {
    ((1.0 - (phase * std::f64::consts::TAU).cos()) * 50.0).round() as u8
}

pub fn moon_name(phase: f64, lang: Lang) -> &'static str {
    match (phase * 8.0).round() as u8 % 8 {
        0 => lang.t("New moon"),
        1 => lang.t("Waxing crescent"),
        2 => lang.t("First quarter"),
        3 => lang.t("Waxing gibbous"),
        4 => lang.t("Full moon"),
        5 => lang.t("Waning gibbous"),
        6 => lang.t("Last quarter"),
        _ => lang.t("Waning crescent"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_of_a_location() {
        let location = Location {
            id: "1".into(),
            name: "Santiago".into(),
            region: String::new(),
            country: String::new(),
            latitude: -33.45,
            longitude: -70.5,
        };
        assert_eq!(
            location.map_url(),
            "https://maps.open-meteo.com/?domain=ecmwf_ifs&variable=precipitation\
             &lat=-33.45&lon=-70.5#6/-33.45/-70.5"
        );
    }

    #[test]
    fn hours_of_a_day() {
        let w = crate::api::parse_forecast(crate::api::tests::FORECAST).unwrap();
        let at = |text: &str| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M").unwrap();
        let day = |text: &str| at(&format!("{text}T00:00")).date();
        let now = at("2026-12-28T13:40");
        let today = w.day_hours(day("2026-12-28"), now);
        assert_eq!((today.len(), today[0].time), (11, at("2026-12-28T13:00")));
        assert_eq!(w.day_hours(day("2026-12-29"), now).len(), 24);
        assert_eq!(w.day_hours(w.days[9].date, now).len(), 24);
        assert_eq!(w.day_hours(day("2026-12-28"), at("2026-12-28T23:59")).len(), 1);
        // A stale cache: the day is over.
        assert!(w.day_hours(day("2026-12-28"), at("2026-12-29T10:00")).is_empty());
    }

    #[test]
    fn update_interval() {
        let minutes = |json: &str| {
            serde_json::from_str::<Settings>(json).unwrap().update_interval().num_minutes()
        };
        // Settings of older versions have no interval.
        assert_eq!(minutes(r#"{"lang":"ru"}"#), 30);
        assert_eq!(minutes(r#"{"update_minutes":15}"#), 15);
        assert_eq!(minutes(r#"{"update_minutes":60}"#), 60);
        assert_eq!(minutes(r#"{"update_minutes":0}"#), 15);
        assert_eq!(minutes(r#"{"update_minutes":1000}"#), 60);
    }

    #[test]
    fn old_cache_without_day_details() {
        let w = crate::api::parse_forecast(crate::api::tests::FORECAST).unwrap();
        let mut json = serde_json::to_value(w.days[0]).unwrap();
        json.as_object_mut().unwrap().retain(|k, _| k != "wind" && k != "precipitation_sum");
        let day: Day = serde_json::from_value(json).unwrap();
        assert_eq!((day.wind, day.precipitation_sum), (None, None));
    }

    #[test]
    fn illumination() {
        assert_eq!(moon_illumination(0.0), 0);
        assert_eq!(moon_illumination(0.25), 50);
        assert_eq!(moon_illumination(0.5), 100);
        assert_eq!(moon_illumination(0.75), 50);
        assert_eq!(moon_name(0.99, Lang::En), "New moon");
        assert_eq!(moon_name(0.669, Lang::En), "Waning gibbous");
    }
}
