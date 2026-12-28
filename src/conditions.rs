use serde::{Deserialize, Serialize};

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Clear,
    MostlyClear,
    PartlyCloudy,
    Overcast,
    Fog,
    Drizzle,
    FreezingRain,
    Rain,
    Showers,
    Snow,
    Thunderstorm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation {
    Rain,
    Snow,
    Storm,
}

use Condition::*;

impl Condition {
    /// WMO weather interpretation codes as used by Open-Meteo.
    pub fn from_wmo(code: u8) -> Condition {
        match code {
            0 => Clear,
            1 => MostlyClear,
            2 => PartlyCloudy,
            45 | 48 => Fog,
            51..=55 => Drizzle,
            56 | 57 | 66 | 67 => FreezingRain,
            61..=65 => Rain,
            71..=77 | 85 | 86 => Snow,
            80..=82 => Showers,
            95..=99 => Thunderstorm,
            _ => Overcast,
        }
    }

    pub fn precipitation(self) -> Option<Precipitation> {
        match self {
            Drizzle | FreezingRain | Rain | Showers => Some(Precipitation::Rain),
            Snow => Some(Precipitation::Snow),
            Thunderstorm => Some(Precipitation::Storm),
            _ => None,
        }
    }

    pub fn icon(self, is_day: bool) -> &'static str {
        match (self, is_day) {
            (Clear, true) => "weather-clear-symbolic",
            (Clear, false) => "weather-clear-night-symbolic",
            (MostlyClear | PartlyCloudy, true) => "weather-few-clouds-symbolic",
            (MostlyClear | PartlyCloudy, false) => "weather-few-clouds-night-symbolic",
            (Overcast, _) => "weather-overcast-symbolic",
            (Fog, _) => "weather-fog-symbolic",
            (Drizzle, _) => "goweather-drizzle-symbolic",
            (FreezingRain, _) => "goweather-sleet-symbolic",
            (Rain, _) => "weather-showers-symbolic",
            (Showers, _) => "weather-showers-scattered-symbolic",
            (Snow, _) => "weather-snow-symbolic",
            (Thunderstorm, _) => "weather-storm-symbolic",
        }
    }

    /// CSS class of the window's background gradient.
    pub fn sky(self, is_day: bool) -> &'static str {
        match (self, is_day) {
            (Clear | MostlyClear, true) => "sky-clear",
            (Clear | MostlyClear, false) => "sky-night",
            (PartlyCloudy, true) => "sky-partly",
            (PartlyCloudy, false) => "sky-night-cloudy",
            (Overcast, _) => "sky-overcast",
            (Fog, _) => "sky-fog",
            (Drizzle | FreezingRain | Rain | Showers, _) => "sky-rain",
            (Snow, _) => "sky-snow",
            (Thunderstorm, _) => "sky-storm",
        }
    }

    pub const SKIES: [&str; 9] = [
        "sky-clear", "sky-night", "sky-partly", "sky-night-cloudy", "sky-overcast", "sky-fog",
        "sky-rain", "sky-snow", "sky-storm",
    ];

    pub fn describe(self, lang: Lang) -> &'static str {
        match self {
            Clear => lang.t("Clear"),
            MostlyClear => lang.t("Mostly clear"),
            PartlyCloudy => lang.t("Partly cloudy"),
            Overcast => lang.t("Overcast"),
            Fog => lang.t("Fog"),
            Drizzle => lang.t("Drizzle"),
            FreezingRain => lang.t("Freezing rain"),
            Rain => lang.t("Rain"),
            Showers => lang.t("Showers"),
            Snow => lang.t("Snow"),
            Thunderstorm => lang.t("Thunderstorm"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documented_wmo_codes() {
        let table: [(&[u8], Condition); 11] = [
            (&[0], Clear),
            (&[1], MostlyClear),
            (&[2], PartlyCloudy),
            (&[3], Overcast),
            (&[45, 48], Fog),
            (&[51, 53, 55], Drizzle),
            (&[56, 57, 66, 67], FreezingRain),
            (&[61, 63, 65], Rain),
            (&[80, 81, 82], Showers),
            (&[71, 73, 75, 77, 85, 86], Snow),
            (&[95, 96, 99], Thunderstorm),
        ];
        for (codes, expected) in table {
            for code in codes {
                assert_eq!(Condition::from_wmo(*code), expected, "code {code}");
                for day in [true, false] {
                    assert!(Condition::SKIES.contains(&expected.sky(day)));
                }
            }
        }
    }
}
