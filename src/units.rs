use serde::{Deserialize, Serialize};

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindUnit {
    Ms,
    Kmh,
    Mph,
}

/// Units and language in effect, with system defaults already applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    pub temperature: TempUnit,
    pub wind: WindUnit,
    pub lang: Lang,
}

impl Prefs {
    pub fn from_system() -> Prefs {
        let var = |names: [&str; 3]| {
            names
                .iter()
                .find_map(|n| std::env::var(n).ok().filter(|v| !v.is_empty()))
                .unwrap_or_default()
        };
        Prefs::from_locales(
            &var(["LC_ALL", "LC_MESSAGES", "LANG"]),
            &var(["LC_ALL", "LC_MEASUREMENT", "LANG"]),
        )
    }

    /// Units follow the region (LC_MEASUREMENT), which often differs from the language.
    pub fn from_locales(messages: &str, measurement: &str) -> Prefs {
        let region = measurement
            .split(['.', '@'])
            .next()
            .and_then(|l| l.split_once('_'))
            .map_or("", |(_, r)| r);
        let (temperature, wind) = match region {
            "US" | "LR" => (TempUnit::Fahrenheit, WindUnit::Mph),
            "GB" => (TempUnit::Celsius, WindUnit::Mph),
            "RU" | "BY" | "KZ" | "UA" | "FI" | "SE" | "NO" | "DK" => {
                (TempUnit::Celsius, WindUnit::Ms)
            }
            _ => (TempUnit::Celsius, WindUnit::Kmh),
        };
        Prefs { temperature, wind, lang: Lang::from_locale(messages) }
    }

    pub fn temp(&self, celsius: f64) -> String {
        let value = match self.temperature {
            TempUnit::Celsius => celsius,
            TempUnit::Fahrenheit => celsius * 9.0 / 5.0 + 32.0,
        }
        .round() as i64;
        if value < 0 { format!("−{}°", -value) } else { format!("{value}°") }
    }

    pub fn wind(&self, ms: f64) -> String {
        let (value, unit) = match self.wind {
            WindUnit::Ms => (ms, self.lang.t("m/s")),
            WindUnit::Kmh => (ms * 3.6, self.lang.t("km/h")),
            WindUnit::Mph => (ms * 2.236_936, self.lang.t("mph")),
        };
        format!("{value:.0} {unit}")
    }

    /// Amount of precipitation. Inches go together with miles per hour.
    pub fn precipitation(&self, mm: f64) -> String {
        let text = match self.wind {
            WindUnit::Mph => format!("{:.2} {}", mm / 25.4, self.lang.t("in")),
            WindUnit::Ms | WindUnit::Kmh => format!("{mm:.1} {}", self.lang.t("mm")),
        };
        match self.lang {
            Lang::Ru | Lang::El => text.replacen('.', ",", 1),
            Lang::En => text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs(temperature: TempUnit, wind: WindUnit) -> Prefs {
        Prefs { temperature, wind, lang: Lang::En }
    }

    #[test]
    fn temperature_rounding_has_no_negative_zero() {
        let c = prefs(TempUnit::Celsius, WindUnit::Ms);
        assert_eq!(c.temp(-0.4), "0°");
        assert_eq!(c.temp(-2.6), "−3°");
        assert_eq!(prefs(TempUnit::Fahrenheit, WindUnit::Ms).temp(10.0), "50°");
    }

    #[test]
    fn wind_units() {
        assert_eq!(prefs(TempUnit::Celsius, WindUnit::Ms).wind(10.0), "10 m/s");
        assert_eq!(prefs(TempUnit::Celsius, WindUnit::Kmh).wind(10.0), "36 km/h");
        assert_eq!(prefs(TempUnit::Celsius, WindUnit::Mph).wind(10.0), "22 mph");
    }

    #[test]
    fn precipitation_units() {
        let mut p = prefs(TempUnit::Celsius, WindUnit::Ms);
        assert_eq!(p.precipitation(4.2), "4.2 mm");
        p.lang = Lang::Ru;
        assert_eq!(p.precipitation(4.2), "4,2 мм");
        p.lang = Lang::El;
        assert_eq!(p.precipitation(4.2), "4,2 χιλ.");
        assert_eq!(prefs(TempUnit::Celsius, WindUnit::Mph).precipitation(25.4), "1.00 in");
    }

    #[test]
    fn units_follow_region_not_language() {
        let p = Prefs::from_locales("en_US.UTF-8", "en_GB.UTF-8");
        assert_eq!((p.temperature, p.wind, p.lang), (TempUnit::Celsius, WindUnit::Mph, Lang::En));
        let p = Prefs::from_locales("ru_RU.UTF-8", "ru_RU.UTF-8");
        assert_eq!((p.temperature, p.wind, p.lang), (TempUnit::Celsius, WindUnit::Ms, Lang::Ru));
        let p = Prefs::from_locales("el_GR.UTF-8", "el_GR.UTF-8");
        assert_eq!((p.temperature, p.wind, p.lang), (TempUnit::Celsius, WindUnit::Kmh, Lang::El));
        assert_eq!(Prefs::from_locales("C", "C").temperature, TempUnit::Celsius);
    }
}
