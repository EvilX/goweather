//! Locations, settings and the last known weather, kept on disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::model::{Location, Settings, Weather};

pub const MAX_LOCATIONS: usize = 12;
/// Manual refreshes ask again only for weather older than this, unless loading failed.
const FRESH: TimeDelta = TimeDelta::minutes(1);
const REFRESH_MINUTES: i64 = 15;
/// Updates of different locations are a minute apart.
const SPACING: TimeDelta = TimeDelta::minutes(1);
/// Timers are not exact: without this an update would slip to the next minute.
const TOLERANCE: TimeDelta = TimeDelta::seconds(10);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    locations: Vec<Location>,
    settings: Settings,
}

pub struct Store {
    config: Config,
    weather: HashMap<String, Weather>,
    errors: HashMap<String, String>,
    /// When updates were last started, successful or not.
    attempts: HashMap<String, DateTime<Utc>>,
    last_update: Option<DateTime<Utc>>,
    config_file: PathBuf,
    cache_file: PathBuf,
}

/// Writes through a temporary file so a crash cannot leave half a file behind.
fn save<T: Serialize>(path: &Path, value: &T) {
    let write = || -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        fs::rename(&tmp, path)
    };
    if let Err(e) = write() {
        eprintln!("cannot save {}: {e}", path.display());
    }
}

/// Received less than a minute ago.
pub fn is_fresh(weather: &Weather, now: DateTime<Utc>) -> bool {
    // A negative age means the clock was set back.
    (TimeDelta::zero()..FRESH).contains(&(now - weather.fetched))
}

impl Store {
    pub fn load(config_dir: &Path, cache_dir: &Path) -> Store {
        let config_file = config_dir.join("config.json");
        let cache_file = cache_dir.join("weather.json");
        let config = match fs::read(&config_file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                let backup = config_file.with_extension("json.bak");
                eprintln!(
                    "{} is broken ({e}), kept as {}",
                    config_file.display(),
                    backup.display()
                );
                let _ = fs::rename(&config_file, &backup);
                Config::default()
            }),
            Err(_) => Config::default(),
        };
        let weather = fs::read(&cache_file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Store {
            config,
            weather,
            errors: HashMap::new(),
            attempts: HashMap::new(),
            last_update: None,
            config_file,
            cache_file,
        }
    }

    pub fn locations(&self) -> &[Location] {
        &self.config.locations
    }

    pub fn settings(&self) -> Settings {
        self.config.settings
    }

    pub fn weather(&self, id: &str) -> Option<&Weather> {
        self.weather.get(id)
    }

    pub fn error(&self, id: &str) -> Option<&str> {
        self.errors.get(id).map(String::as_str)
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.config.locations.iter().position(|l| l.id == id)
    }

    pub fn add(&mut self, location: Location) -> Result<(), &'static str> {
        if self.position(&location.id).is_some() {
            return Err("already added");
        }
        if self.config.locations.len() >= MAX_LOCATIONS {
            return Err("too many locations");
        }
        self.config.locations.push(location);
        save(&self.config_file, &self.config);
        Ok(())
    }

    pub fn remove(&mut self, id: &str) {
        self.config.locations.retain(|l| l.id != id);
        self.weather.remove(id);
        self.errors.remove(id);
        self.attempts.remove(id);
        save(&self.config_file, &self.config);
        save(&self.cache_file, &self.weather);
    }

    pub fn move_to(&mut self, id: &str, index: usize) {
        if let Some(from) = self.position(id) {
            let location = self.config.locations.remove(from);
            let index = index.min(self.config.locations.len());
            self.config.locations.insert(index, location);
            save(&self.config_file, &self.config);
        }
    }

    pub fn set_settings(&mut self, settings: Settings) {
        self.config.settings = settings;
        save(&self.config_file, &self.config);
    }

    /// Records a finished download. A failure keeps the previous weather.
    pub fn apply_result(&mut self, id: &str, result: Result<Weather, String>) {
        if self.position(id).is_none() {
            return; // removed while loading
        }
        match result {
            Ok(weather) => {
                self.weather.insert(id.to_string(), weather);
                self.errors.remove(id);
                save(&self.cache_file, &self.weather);
            }
            Err(error) => {
                self.errors.insert(id.to_string(), error);
            }
        }
    }

    /// What a manual refresh downloads: everything but the weather received without
    /// errors less than a minute ago.
    pub fn refreshable(&self, now: DateTime<Utc>) -> Vec<Location> {
        let fresh = |l: &Location| {
            !self.errors.contains_key(&l.id)
                && self.weather.get(&l.id).is_some_and(|w| is_fresh(w, now))
        };
        self.config.locations.iter().filter(|l| !fresh(l)).cloned().collect()
    }

    /// What to download now: every location without weather, as the user waits for it,
    /// and at most one whose weather is old. Old ones take turns a minute apart.
    pub fn take_due(&mut self, now: DateTime<Utc>) -> Vec<Location> {
        // A negative time means the clock was set back.
        let passed =
            |since: DateTime<Utc>, wait: TimeDelta| now - since >= wait - TOLERANCE || now < since;
        let interval = TimeDelta::minutes(REFRESH_MINUTES);
        let locations = &self.config.locations;
        let mut due: Vec<Location> =
            locations.iter().filter(|l| !self.weather.contains_key(&l.id)).cloned().collect();
        if self.last_update.is_none_or(|t| passed(t, SPACING)) {
            let old = locations
                .iter()
                .enumerate()
                .filter_map(|(i, l)| Some((i, l, self.weather.get(&l.id)?.fetched)))
                .filter(|(_, _, fetched)| passed(*fetched, interval))
                .min_by_key(|(i, l, fetched)| {
                    // The latest attempt decides, so a failing location does not hold up the
                    // rest. After sleep the default one, seen in the top bar, goes first.
                    let tried = self.attempts.get(&l.id).map_or(*fetched, |t| *t.max(fetched));
                    (*i != 0 || !passed(tried, interval), tried)
                })
                .map(|(_, l, _)| l.clone());
            if let Some(location) = old {
                self.last_update = Some(now);
                self.attempts.insert(location.id.clone(), now);
                due.push(location);
            }
        }
        due
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::api::{parse_forecast, tests::FORECAST};

    pub fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("goweather-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn location(id: usize) -> Location {
        Location {
            id: id.to_string(),
            name: format!("Location {id}"),
            region: String::new(),
            country: String::new(),
            latitude: 0.0,
            longitude: 0.0,
        }
    }

    fn ids(s: &Store) -> Vec<&str> {
        s.locations().iter().map(|l| l.id.as_str()).collect()
    }

    #[test]
    fn limit_duplicates_order_and_persistence() {
        let dir = temp_dir("order");
        let mut s = Store::load(&dir, &dir);
        for i in 0..12 {
            s.add(location(i)).unwrap();
        }
        assert!(s.add(location(12)).is_err());
        s.remove("5");
        assert!(s.add(location(1)).is_err());
        s.move_to("3", 0);
        s.move_to("0", 99);
        let s = Store::load(&dir, &dir);
        assert_eq!(ids(&s), ["3", "1", "2", "4", "6", "7", "8", "9", "10", "11", "0"]);
    }

    #[test]
    fn failure_keeps_old_weather() {
        let dir = temp_dir("failure");
        let mut s = Store::load(&dir, &dir);
        s.add(location(1)).unwrap();
        let weather = parse_forecast(FORECAST).unwrap();
        s.apply_result("1", Ok(weather.clone()));
        s.apply_result("1", Err("offline".into()));
        assert_eq!(s.error("1"), Some("offline"));
        assert_eq!(s.weather("1"), Some(&weather));
        assert_eq!(Store::load(&dir, &dir).weather("1"), Some(&weather));
        s.apply_result("404", Ok(weather));
        assert!(s.weather("404").is_none());
    }

    /// Ids taken at each of the given minutes after `start`.
    fn taken(s: &mut Store, start: DateTime<Utc>, minutes: &[i64]) -> Vec<String> {
        let ids = |due: Vec<Location>| due.into_iter().map(|l| l.id).collect::<Vec<_>>().join(",");
        minutes.iter().map(|m| ids(s.take_due(start + TimeDelta::minutes(*m)))).collect()
    }

    fn loaded(name: &str, count: usize) -> (Store, Weather) {
        let dir = temp_dir(name);
        let mut s = Store::load(&dir, &dir);
        let weather = parse_forecast(FORECAST).unwrap();
        for i in 1..=count {
            s.add(location(i)).unwrap();
            s.apply_result(&i.to_string(), Ok(weather.clone()));
        }
        (s, weather)
    }

    #[test]
    fn new_locations_load_at_once() {
        let dir = temp_dir("new");
        let mut s = Store::load(&dir, &dir);
        s.add(location(1)).unwrap();
        s.add(location(2)).unwrap();
        assert_eq!(taken(&mut s, Utc::now(), &[0]), ["1,2"]);
    }

    #[test]
    fn old_weather_updates_one_location_a_minute() {
        let (mut s, weather) = loaded("turns", 3);
        let t = weather.fetched;
        assert_eq!(taken(&mut s, t, &[14, 15]), ["", "1"]);
        // Other reasons to look, such as the network, do not break the spacing.
        assert!(s.take_due(t + TimeDelta::seconds(15 * 60 + 20)).is_empty());
        let mut fresh = weather.clone();
        fresh.fetched = t + TimeDelta::minutes(15) + TimeDelta::seconds(2);
        s.apply_result("1", Ok(fresh));
        assert_eq!(taken(&mut s, t, &[16, 17]), ["2", "3"]);
        // Two seconds of download do not move the next update to minute 31.
        s.apply_result("2", Ok(Weather { fetched: t + TimeDelta::minutes(16), ..weather.clone() }));
        s.apply_result("3", Ok(Weather { fetched: t + TimeDelta::minutes(17), ..weather }));
        assert_eq!(taken(&mut s, t, &[29, 30, 31, 32]), ["", "1", "2", "3"]);
    }

    #[test]
    fn manual_refresh_once_a_minute_unless_failed() {
        let (mut s, weather) = loaded("refresh", 2);
        let t = weather.fetched;
        let ids = |s: &Store, seconds| {
            let due = s.refreshable(t + TimeDelta::seconds(seconds));
            due.into_iter().map(|l| l.id).collect::<Vec<_>>()
        };
        assert!(ids(&s, 59).is_empty());
        assert_eq!(ids(&s, 60), ["1", "2"]);
        assert_eq!(ids(&s, -5), ["1", "2"]);
        s.apply_result("2", Err("offline".into()));
        assert_eq!(ids(&s, 10), ["2"]);
        s.add(location(3)).unwrap();
        assert_eq!(ids(&s, 10), ["2", "3"]);
    }

    #[test]
    fn failing_location_does_not_hold_up_the_rest() {
        let (mut s, weather) = loaded("turn-failure", 3);
        assert_eq!(taken(&mut s, weather.fetched, &[15, 16, 17, 18]), ["1", "2", "3", "1"]);
    }

    #[test]
    fn default_location_goes_first_after_sleep() {
        let (mut s, weather) = loaded("sleep", 3);
        let t = weather.fetched;
        s.apply_result("1", Ok(Weather { fetched: t + TimeDelta::minutes(5), ..weather }));
        assert_eq!(taken(&mut s, t, &[600, 601, 602]), ["1", "2", "3"]);
        // The clock was set back.
        assert_eq!(taken(&mut s, t, &[-60]).len(), 1);
        assert!(!s.take_due(t - TimeDelta::minutes(120)).is_empty());
    }

    #[test]
    fn broken_config_is_backed_up() {
        let dir = temp_dir("broken");
        fs::write(dir.join("config.json"), "{oops").unwrap();
        assert!(Store::load(&dir, &dir).locations().is_empty());
        assert_eq!(fs::read_to_string(dir.join("config.json.bak")).unwrap(), "{oops");
    }
}
