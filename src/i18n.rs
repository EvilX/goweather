use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    /// Translates an English source text. Untranslated texts stay in English.
    pub fn t(self, text: &'static str) -> &'static str {
        match self {
            Lang::En => text,
            Lang::Ru => crate::ru::translate(text).unwrap_or(text),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    pub fn other(self) -> Lang {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }

    pub fn from_locale(locale: &str) -> Lang {
        if locale.starts_with("ru") { Lang::Ru } else { Lang::En }
    }

    pub fn weekday(self, date: NaiveDate) -> &'static str {
        let names = match self {
            Lang::Ru => ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
            Lang::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        };
        names[date.weekday().num_days_from_monday() as usize]
    }

    pub fn day_month(self, date: NaiveDate) -> String {
        let names = match self {
            Lang::Ru => [
                "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
            ],
            Lang::En => [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ],
        };
        format!("{} {}", date.day(), names[date.month0() as usize])
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Collects the argument of every `.t("…")` call under `dir`.
    fn texts(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                texts(&path, found);
            } else if !path.ends_with("i18n.rs") {
                let code = std::fs::read_to_string(&path).unwrap();
                for part in code.split(".t(").skip(1) {
                    if let Some(rest) = part.trim_start().strip_prefix('"') {
                        found.push(rest.split('"').next().unwrap().to_string());
                    }
                }
            }
        }
    }

    #[test]
    fn every_text_has_a_russian_translation() {
        let mut found = Vec::new();
        texts(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.len() > 20);
        let missing: Vec<_> =
            found.iter().filter(|t| crate::ru::translate(t).is_none()).collect();
        assert!(missing.is_empty(), "no Russian for {missing:?}");
    }
}
