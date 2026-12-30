//! What the service tells its clients.

use chrono::{DateTime, Local, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::hints::hints;
use crate::model::{Location, Settings, Weather};
use crate::store::{Store, is_fresh};
use crate::summary;
use crate::units::Prefs;
use crate::warnings::{Level, Warning};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub settings: Settings,
    pub prefs: Prefs,
    pub places: Vec<Place>,
    pub labels: Labels,
}

impl State {
    /// A manual refresh would download nothing.
    pub fn is_fresh(&self, now: DateTime<Utc>) -> bool {
        let fresh = |p: &Place| !p.failed && p.weather.as_ref().is_some_and(|w| is_fresh(w, now));
        self.places.iter().all(fresh)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    pub location: Location,
    pub weather: Option<Weather>,
    /// The last download failed.
    pub failed: bool,
    /// Ready texts for the top bar; absent until the first download.
    pub panel: Option<Panel>,
    /// Official warnings, the most dangerous first. This and the next one are absent in
    /// the state of an older service that still runs after an update.
    #[serde(default)]
    pub warnings: Vec<Notice>,
    /// What the forecast itself warns about.
    #[serde(default)]
    pub hints: Vec<String>,
}

/// An official warning in ready texts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub level: Level,
    /// CSS class of the level.
    pub class: String,
    /// "Orange level: wind"
    pub title: String,
    /// "until 23:00"
    pub period: String,
    pub headline: String,
    /// The words of the weather service.
    pub text: String,
    /// "Deutscher Wetterdienst, issued 28 Dec, 11:21"
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub icon: String,
    pub temperature: String,
    pub today: String,
    pub outlook: String,
    /// Shown when the data is old: "Data from 12:40".
    pub stale: Option<String>,
    /// The current hour and the next ones. Absent in the state of an older service that
    /// still runs after an update.
    #[serde(default)]
    pub hours: Vec<PanelHour>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelHour {
    /// "Now" or "14:00"
    pub time: String,
    pub icon: String,
    pub temperature: String,
}

/// Hours in the top bar menu, with the current one.
const PANEL_HOURS: usize = 5;

/// Texts of the top bar menu that do not depend on the weather.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Labels {
    /// Absent in the state of a 0.1.0 service that still runs after an update.
    #[serde(default)]
    pub add_location: String,
    pub loading: String,
    pub no_data: String,
}

/// `interval` is the time between updates.
pub fn stale_note(
    weather: &Weather,
    prefs: &Prefs,
    now: DateTime<Utc>,
    interval: TimeDelta,
) -> Option<String> {
    // The rest is for a retry and for the other locations, which update first.
    if now - weather.fetched < interval + TimeDelta::minutes(15) {
        return None;
    }
    let at = weather.fetched.with_timezone(&Local);
    let mut text = format!("{} ", prefs.lang.t("Data from"));
    if at.date_naive() != now.with_timezone(&Local).date_naive() {
        text += &format!("{}, ", prefs.lang.day_month(at.date_naive()));
    }
    Some(text + &at.format("%H:%M").to_string())
}

/// "Overcast · −4° to 1°"
pub fn today_line(weather: &Weather, prefs: &Prefs, now: DateTime<Utc>) -> String {
    let condition = weather.now_at(now).condition.describe(prefs.lang);
    match weather.today(weather.local_now(now)) {
        Some(day) => match prefs.lang {
            crate::i18n::Lang::Ru => {
                format!("{condition} · от {} до {}", prefs.temp(day.min), prefs.temp(day.max))
            }
            crate::i18n::Lang::El => {
                format!("{condition} · από {} έως {}", prefs.temp(day.min), prefs.temp(day.max))
            }
            crate::i18n::Lang::En => {
                format!("{condition} · {} to {}", prefs.temp(day.min), prefs.temp(day.max))
            }
        },
        None => condition.to_string(),
    }
}

pub fn outlook(weather: &Weather, prefs: &Prefs, now: DateTime<Utc>) -> String {
    summary::today(weather, weather.now_at(now).condition, weather.local_now(now), prefs.lang)
}

/// The current hour shows the same weather as the rest of the menu.
fn panel_hours(weather: &Weather, prefs: &Prefs, now: DateTime<Utc>) -> Vec<PanelHour> {
    let current = weather.now_at(now);
    let hours = weather
        .next_hours(weather.local_now(now), PANEL_HOURS)
        .iter()
        .enumerate();
    hours
        .map(|(i, h)| {
            let (time, condition, is_day, temperature) = if i == 0 {
                let time = prefs.lang.t("Now").to_string();
                (time, current.condition, current.is_day, current.temperature)
            } else {
                (
                    h.time.format("%H:%M").to_string(),
                    h.condition,
                    h.is_day,
                    h.temperature,
                )
            };
            PanelHour {
                time,
                icon: condition.icon(is_day).to_string(),
                temperature: prefs.temp(temperature),
            }
        })
        .collect()
}

fn notice(warning: &Warning, weather: &Weather, prefs: &Prefs, now: DateTime<Utc>) -> Notice {
    let l = prefs.lang;
    let text = warning.text(l);
    let sent = weather.local_now(warning.sent);
    let sent = format!("{} {}, {}", l.t("issued"), l.day_month(sent.date()), sent.format("%H:%M"));
    let parts = [text.description, text.instruction];
    Notice {
        id: warning.url.clone(),
        level: warning.level,
        class: warning.level.class().into(),
        title: warning.title(l),
        period: warning.period(l, weather.utc_offset, now),
        headline: text.headline,
        text: parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join("\n\n"),
        source: if text.sender.is_empty() { sent } else { format!("{}, {sent}", text.sender) },
    }
}

pub fn build(store: &Store, system: Prefs, now: DateTime<Utc>) -> State {
    let prefs = store.settings().resolve(system);
    let panel = |weather: &Weather| {
        let current = weather.now_at(now);
        Panel {
            icon: current.condition.icon(current.is_day).to_string(),
            temperature: prefs.temp(current.temperature),
            today: today_line(weather, &prefs, now),
            outlook: outlook(weather, &prefs, now),
            stale: stale_note(weather, &prefs, now, store.settings().update_interval()),
            hours: panel_hours(weather, &prefs, now),
        }
    };
    let places = store
        .locations()
        .iter()
        .map(|location| {
            let weather = store.weather(&location.id);
            let warnings = store.warnings(&location.id, now);
            let kinds: Vec<_> = warnings.iter().map(|w| w.kind).collect();
            Place {
                location: location.clone(),
                weather: weather.cloned(),
                failed: store.error(&location.id).is_some(),
                panel: weather.map(panel),
                warnings: weather
                    .map(|w| warnings.iter().map(|x| notice(x, w, &prefs, now)).collect())
                    .unwrap_or_default(),
                hints: weather.map(|w| hints(w, &prefs, now, &kinds)).unwrap_or_default(),
            }
        })
        .collect();
    let l = prefs.lang;
    State {
        settings: store.settings(),
        prefs,
        places,
        labels: Labels {
            add_location: l.t("Add a location").into(),
            loading: l.t("Loading…").into(),
            no_data: l.t("No data").into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{parse_forecast, tests::FORECAST};
    use crate::store::tests::{location, temp_dir};

    #[test]
    fn labels_of_an_old_service() {
        let old = r#"{"add_city":"Add a city","loading":"Loading…","no_data":"No data"}"#;
        assert_eq!(serde_json::from_str::<Labels>(old).unwrap().add_location, "");
    }

    #[test]
    fn hours_of_the_menu() {
        let mut weather = parse_forecast(FORECAST).unwrap();
        let prefs = Prefs::from_locales("ru_RU", "ru_RU");
        let first = weather
            .hours
            .iter()
            .position(|h| h.time.to_string().contains("22:00"))
            .unwrap();
        let now = weather.hours[first].time.and_utc() - TimeDelta::seconds(weather.utc_offset)
            + TimeDelta::minutes(40);
        weather.fetched = now;
        weather.current.temperature = -2.4;
        weather.hours[first].temperature = 7.0;
        weather.hours[first + 1].temperature = 3.0;
        let hours = panel_hours(&weather, &prefs, now);
        let times: Vec<_> = hours.iter().map(|h| h.time.as_str()).collect();
        assert_eq!(times, ["Сейчас", "23:00", "00:00", "01:00", "02:00"]);
        assert_eq!(
            (hours[0].temperature.as_str(), hours[1].temperature.as_str()),
            ("−2°", "3°")
        );
        // The next hour moves the strip without a download.
        assert_eq!(
            panel_hours(&weather, &prefs, now + TimeDelta::minutes(20))[1].time,
            "00:00"
        );
        // The forecast is over.
        assert!(panel_hours(&weather, &prefs, now + TimeDelta::days(30)).is_empty());
    }

    #[test]
    fn panel_of_an_old_service() {
        let old = r#"{"icon":"","temperature":"","today":"","outlook":"","stale":null}"#;
        assert!(serde_json::from_str::<Panel>(old).unwrap().hours.is_empty());
    }

    #[test]
    fn empty_loading_and_ready() {
        let dir = temp_dir("state");
        let mut store = Store::load(&dir, &dir);
        let system = Prefs::from_locales("ru_RU", "ru_RU");
        assert!(build(&store, system, Utc::now()).places.is_empty());

        store.add(location(1)).unwrap();
        assert!(build(&store, system, Utc::now()).places[0].panel.is_none());

        let mut weather = parse_forecast(FORECAST).unwrap();
        weather.fetched = "2026-12-28T12:00:00Z".parse().unwrap();
        weather.current.temperature = -2.4;
        weather.days[0].min = -4.0;
        weather.days[0].max = 1.0;
        let fetched = weather.fetched;
        store.apply_result("1", Ok(weather));
        let state = build(&store, system, fetched);
        let panel = state.places[0].panel.clone().unwrap();
        assert_eq!(panel.temperature, "−2°");
        assert!(panel.today.ends_with(" · от −4° до 1°"), "{}", panel.today);
        assert_eq!(panel.stale, None);
        assert!(state.is_fresh(fetched + TimeDelta::seconds(30)));
        assert!(!state.is_fresh(fetched + TimeDelta::seconds(60)));
        let on_time = build(&store, system, fetched + TimeDelta::minutes(40));
        assert_eq!(on_time.places[0].panel.clone().unwrap().stale, None);
        let old = build(&store, system, fetched + TimeDelta::minutes(50));
        assert!(old.places[0].panel.clone().unwrap().stale.unwrap().starts_with("Данные на "));

        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<State>(&json).unwrap().places.len(), 1);
    }
}
