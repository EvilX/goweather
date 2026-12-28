use chrono::NaiveDateTime;

use crate::conditions::{Condition, Precipitation};
use crate::i18n::Lang;
use crate::model::Weather;

fn name(kind: Precipitation, lang: Lang) -> &'static str {
    match kind {
        Precipitation::Rain => lang.t("Rain"),
        Precipitation::Snow => lang.t("Snow"),
        Precipitation::Storm => lang.t("Thunderstorm"),
    }
}

/// One line about precipitation for the rest of the local day.
pub fn today(weather: &Weather, now: Condition, local: NaiveDateTime, lang: Lang) -> String {
    let mut rest =
        weather.hours.iter().filter(|h| h.time > local && h.time.date() == local.date());
    match now.precipitation() {
        None => match rest.find_map(|h| h.condition.precipitation().map(|p| (p, h.time))) {
            Some((kind, time)) => {
                format!("{} {} {}", name(kind, lang), lang.t("after"), time.format("%H:%M"))
            }
            None => lang.t("No precipitation").to_string(),
        },
        Some(kind) => match rest.find(|h| h.condition.precipitation().is_none()) {
            Some(h) => {
                format!("{} {} {}", name(kind, lang), lang.t("until"), h.time.format("%H:%M"))
            }
            None => {
                format!("{} {}", name(kind, lang), lang.t("for the rest of the day"))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{parse_forecast, tests::FORECAST};

    /// Every hour is overcast except those from `from` to `to`.
    fn line(now: Condition, wet: Condition, from: usize, to: usize) -> String {
        let mut w = parse_forecast(FORECAST).unwrap();
        for (i, h) in w.hours.iter_mut().enumerate() {
            h.condition = if (from..to).contains(&i) { wet } else { Condition::Overcast };
        }
        let local = w.hours[12].time + chrono::TimeDelta::minutes(20);
        today(&w, now, local, Lang::Ru)
    }

    #[test]
    fn precipitation_line() {
        use Condition::*;
        assert_eq!(line(Overcast, Snow, 18, 22), "Снег после 18:00");
        assert_eq!(line(Rain, Rain, 10, 15), "Дождь до 15:00");
        assert_eq!(line(Rain, Rain, 10, 40), "Дождь до конца дня");
        assert_eq!(line(Clear, Rain, 5, 8), "Без осадков");
        // Tomorrow's rain does not count.
        assert_eq!(line(Clear, Rain, 25, 30), "Без осадков");
    }
}
