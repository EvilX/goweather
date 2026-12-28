//! Downloads warnings from MeteoAlarm.

use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};

use crate::api;
use crate::regions::{self, Area, Point};
use crate::warnings::{self, Entry, Warning, feed_updated, parse_cap, parse_feed};

const FEED_URL: &str = "https://feeds.meteoalarm.org/feeds/meteoalarm-legacy-atom-";
/// Borders of the areas, 31 MB. Their licence does not let us put them into the package.
/// The address names a commit, so the file never changes.
const BORDERS_URL: &str = "https://gitlab.com/meteoalarm-pm-group/documents/-/raw/\
    b3c9e19227f53f27608d3c25ac69246ef9f0580c/MeteoAlarm_Geocodes_2026_11_13.json";
/// The terms of MeteoAlarm allow a delay of less than five minutes on average.
const POLL: TimeDelta = TimeDelta::minutes(5);
/// Timers are not exact, see the same in store.rs.
const TOLERANCE: TimeDelta = TimeDelta::seconds(10);
/// More than enough to see when the feed was changed.
const HEAD: usize = 4096;
const LARGEST_FEED: u64 = 50_000_000;

/// What the last download of a country's feed gave.
#[derive(Clone, Debug, Default)]
pub struct Feed {
    pub tried: Option<DateTime<Utc>>,
    updated: String,
    entries: Vec<Entry>,
}

impl Feed {
    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        // A time in the future means the clock was set back.
        self.tried.is_none_or(|t| now - t >= POLL - TOLERANCE || now < t)
    }
}

/// A location whose warnings are wanted.
#[derive(Clone, Debug)]
pub struct Place {
    pub id: String,
    pub point: Point,
    pub area: Area,
    /// Already downloaded.
    pub known: Vec<Warning>,
}

/// Most of the time nothing has changed since the last look, then only the beginning is read.
fn download(name: &str, last: &Feed) -> Result<Option<(String, Vec<Entry>)>, String> {
    let mut response = api::agent(Duration::from_secs(60))
        .get(format!("{FEED_URL}{name}"))
        .call()
        .map_err(|e| e.to_string())?;
    let mut reader = response.body_mut().as_reader().take(LARGEST_FEED);
    let mut body = Vec::new();
    reader.by_ref().take(HEAD as u64).read_to_end(&mut body).map_err(|e| e.to_string())?;
    let head = String::from_utf8_lossy(&body);
    let updated = feed_updated(&head).unwrap_or_default().to_string();
    if !updated.is_empty() && updated == last.updated {
        return Ok(None);
    }
    reader.read_to_end(&mut body).map_err(|e| e.to_string())?;
    let xml = String::from_utf8(body).map_err(|e| e.to_string())?;
    Ok(Some((updated, parse_feed(&xml)?)))
}

/// Current warnings for each of the places, which are in the same country.
pub fn update(
    country: &str,
    feed: &mut Feed,
    places: &[Place],
    now: DateTime<Utc>,
) -> Result<HashMap<String, Vec<Warning>>, String> {
    let name = regions::feed(country).ok_or("not in MeteoAlarm")?;
    if let Some((updated, entries)) = download(name, feed)? {
        (feed.updated, feed.entries) = (updated, entries);
    }
    let mut texts: HashMap<&str, String> = HashMap::new();
    let mut result = HashMap::new();
    for place in places {
        let mut urls: Vec<&str> = Vec::new();
        for entry in &feed.entries {
            if entry.expires > now
                && !urls.contains(&entry.url.as_str())
                && entry.covers(&place.area, place.point)
            {
                urls.push(&entry.url);
            }
        }
        let mut found = Vec::new();
        for url in urls {
            if let Some(known) = place.known.iter().find(|w| w.url == url) {
                found.push(known.clone());
                continue;
            }
            if !texts.contains_key(url) {
                match api::get(url, &[]) {
                    Ok(xml) => texts.insert(url, xml),
                    Err(e) => {
                        // The next look tries again.
                        eprintln!("cannot load the warning {url}: {e}");
                        continue;
                    }
                };
            }
            match parse_cap(url, &texts[url], &place.area, place.point) {
                Ok(warning) => found.extend(warning),
                Err(e) => eprintln!("cannot read the warning {url}: {e}"),
            }
        }
        warnings::sort(&mut found);
        result.insert(place.id.clone(), found);
    }
    Ok(result)
}

/// Codes of the areas for each country and point.
pub fn find_areas(places: &[(String, Point)]) -> Result<Vec<Vec<String>>, String> {
    let mut response = api::agent(Duration::from_secs(15 * 60))
        .get(BORDERS_URL)
        .call()
        .map_err(|e| e.to_string())?;
    regions::find(response.body_mut().as_reader(), places)
}
