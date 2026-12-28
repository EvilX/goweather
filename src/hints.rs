//! What the forecast itself warns about. These are not official warnings, so they have
//! no levels or colours.

use chrono::{DateTime, Utc};

use crate::conditions::Condition;
use crate::model::{Hour, Weather};
use crate::units::{Prefs, WindUnit};
use crate::warnings::Kind;

const HOURS: usize = 24;
const GUST: f64 = 17.0;
const RAIN_MM: f64 = 30.0;
const SNOW_CM: f64 = 10.0;
const HEAT: f64 = 35.0;
const FROST: f64 = -25.0;

/// Hints for the next 24 hours, except those that repeat an official warning.
pub fn hints(
    weather: &Weather,
    prefs: &Prefs,
    now: DateTime<Utc>,
    official: &[Kind],
) -> Vec<String> {
    use Kind::*;
    let l = prefs.lang;
    let hours = weather.next_hours(weather.local_now(now), HOURS);
    let max = |value: fn(&Hour) -> Option<f64>| hours.iter().filter_map(value).reduce(f64::max);
    let sum = |value: fn(&Hour) -> Option<f64>| hours.iter().filter_map(value).sum::<f64>();
    let known = |kinds: &[Kind]| kinds.iter().any(|k| official.contains(k));
    let mut found = Vec::new();

    let when = |condition: Condition| {
        let i = hours.iter().position(|h| h.condition == condition)?;
        Some(match i {
            0 => l.t("now").to_string(),
            _ => format!("{} {}", l.t("after"), hours[i].time.format("%H:%M")),
        })
    };
    if !known(&[Thunderstorm])
        && let Some(when) = when(Condition::Thunderstorm)
    {
        found.push(format!("{} {when}", l.t("Thunderstorm")));
    }
    if !known(&[SnowIce])
        && let Some(when) = when(Condition::FreezingRain)
    {
        found.push(format!("{} {when}", l.t("Freezing rain")));
    }
    if !known(&[Wind])
        && let Some(gust) = max(|h| h.gust).filter(|g| *g >= GUST)
    {
        found.push(format!("{} {}", l.t("Strong wind, gusts up to"), prefs.wind(gust)));
    }
    let inches = prefs.wind == WindUnit::Mph;
    let rain = sum(|h| h.rain);
    if !known(&[Rain, Flood, RainFlood]) && rain >= RAIN_MM {
        let amount = if inches {
            format!("{:.1} {}", rain / 25.4, l.t("in"))
        } else {
            format!("{rain:.0} {}", l.t("mm"))
        };
        found.push(format!("{} {amount}", l.t("Heavy rain, in 24 hours up to")));
    }
    let snow = sum(|h| h.snow);
    if !known(&[SnowIce]) && snow >= SNOW_CM {
        let amount = if inches {
            format!("{:.0} {}", snow / 2.54, l.t("in"))
        } else {
            format!("{snow:.0} {}", l.t("cm"))
        };
        found.push(format!("{} {amount}", l.t("Heavy snow, in 24 hours up to")));
    }
    if !known(&[Heat])
        && let Some(t) = max(|h| Some(h.temperature)).filter(|t| *t >= HEAT)
    {
        found.push(format!("{} {}", l.t("Extreme heat, up to"), prefs.temp(t)));
    }
    if !known(&[Frost])
        && let Some(t) = max(|h| Some(-h.temperature)).filter(|t| -*t <= FROST)
    {
        found.push(format!("{} {}", l.t("Severe frost, down to"), prefs.temp(-t)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{parse_forecast, tests::FORECAST};

    /// Hints at 12:00 of a calm day changed by `change`, which gets the hours from then on.
    fn at_noon(change: fn(&mut [Hour]), official: &[Kind]) -> Vec<String> {
        let mut w = parse_forecast(FORECAST).unwrap();
        for h in &mut w.hours {
            h.condition = Condition::Overcast;
            h.temperature = 5.0;
            (h.gust, h.rain, h.snow) = (Some(5.0), Some(0.0), None);
        }
        change(&mut w.hours[12..]);
        let now = (w.hours[12].time - chrono::TimeDelta::seconds(w.utc_offset)).and_utc();
        hints(&w, &Prefs::from_locales("ru_RU", "ru_RU"), now, official)
    }

    #[test]
    fn thresholds() {
        assert!(at_noon(|_| {}, &[]).is_empty());
        assert!(at_noon(|h| h[3].gust = Some(16.9), &[]).is_empty());
        assert_eq!(at_noon(|h| h[3].gust = Some(22.0), &[]), ["Сильный ветер, порывы до 22 м/с"]);
        // Later than in 24 hours.
        assert!(at_noon(|h| h[24].gust = Some(30.0), &[]).is_empty());
        let rain = |h: &mut [Hour]| h[..10].iter_mut().for_each(|h| h.rain = Some(3.4));
        assert_eq!(at_noon(rain, &[]), ["Сильный дождь, за 24 часа до 34 мм"]);
        let snow = |h: &mut [Hour]| h[..10].iter_mut().for_each(|h| h.snow = Some(1.2));
        assert_eq!(at_noon(snow, &[]), ["Сильный снег, за 24 часа до 12 см"]);
        assert_eq!(at_noon(|h| h[1].temperature = 36.0, &[]), ["Сильная жара, до 36°"]);
        assert_eq!(at_noon(|h| h[1].temperature = -25.0, &[]), ["Сильный мороз, до −25°"]);
        let storm = |h: &mut [Hour]| {
            h[0].condition = Condition::FreezingRain;
            h[6].condition = Condition::Thunderstorm;
        };
        assert_eq!(at_noon(storm, &[]), ["Гроза после 18:00", "Ледяной дождь сейчас"]);
    }

    #[test]
    fn official_warning_replaces_a_hint() {
        let wind = |h: &mut [Hour]| h[3].gust = Some(22.0);
        assert!(at_noon(wind, &[Kind::Wind]).is_empty());
        assert_eq!(at_noon(wind, &[Kind::Rain]).len(), 1);
    }
}
