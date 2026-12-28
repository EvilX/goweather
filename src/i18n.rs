use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Ru,
    En,
    El,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Ru, Lang::El];

    /// Translates an English source text. Untranslated texts stay in English.
    pub fn t(self, text: &'static str) -> &'static str {
        match self {
            Lang::En => text,
            Lang::Ru => crate::ru::translate(text).unwrap_or(text),
            Lang::El => crate::el::translate(text).unwrap_or(text),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::El => "el",
        }
    }

    pub fn from_locale(locale: &str) -> Lang {
        match locale.get(..2) {
            Some("ru") => Lang::Ru,
            Some("el") => Lang::El,
            _ => Lang::En,
        }
    }

    pub fn weekday(self, date: NaiveDate) -> &'static str {
        let names = match self {
            Lang::Ru => ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
            Lang::El => ["Δευ", "Τρί", "Τετ", "Πέμ", "Παρ", "Σάβ", "Κυρ"],
            Lang::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        };
        names[date.weekday().num_days_from_monday() as usize]
    }

    pub fn day_month(self, date: NaiveDate) -> String {
        let names = match self {
            Lang::Ru => {
                ["янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"]
            }
            Lang::El => [
                "Ιαν", "Φεβ", "Μαρ", "Απρ", "Μαΐ", "Ιουν", "Ιουλ", "Αυγ", "Σεπ", "Οκτ", "Νοε",
                "Δεκ",
            ],
            Lang::En => {
                ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            }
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
    fn every_text_is_translated() {
        let mut found = Vec::new();
        texts(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.len() > 20);
        for (name, translate) in [
            ("Russian", crate::ru::translate as fn(&str) -> Option<&'static str>),
            ("Greek", crate::el::translate),
        ] {
            let missing: Vec<_> = found.iter().filter(|t| translate(t).is_none()).collect();
            assert!(missing.is_empty(), "no {name} for {missing:?}");
        }
    }
}
