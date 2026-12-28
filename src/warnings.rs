//! Official warnings of European weather services, published by MeteoAlarm.

use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};

use crate::i18n::Lang;
use crate::regions::{Area, Point, contains};

const FEET_PER_METRE: f64 = 3.280_839_9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Yellow,
    Orange,
    Red,
}

impl Level {
    /// CSS class in the window and in the top bar.
    pub fn class(self) -> &'static str {
        match self {
            Level::Yellow => "level-yellow",
            Level::Orange => "level-orange",
            Level::Red => "level-red",
        }
    }

    fn describe(self, lang: Lang) -> &'static str {
        match self {
            Level::Yellow => lang.t("Yellow level"),
            Level::Orange => lang.t("Orange level"),
            Level::Red => lang.t("Red level"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Wind,
    SnowIce,
    Thunderstorm,
    Fog,
    Heat,
    Frost,
    Coast,
    ForestFire,
    Avalanches,
    Rain,
    Flood,
    RainFlood,
    Marine,
    Drought,
    Other,
}

impl Kind {
    /// Numbers of the CAP profile of MeteoAlarm.
    fn from_number(number: u8) -> Kind {
        match number {
            1 => Kind::Wind,
            2 => Kind::SnowIce,
            3 => Kind::Thunderstorm,
            4 => Kind::Fog,
            5 => Kind::Heat,
            6 => Kind::Frost,
            7 => Kind::Coast,
            8 => Kind::ForestFire,
            9 => Kind::Avalanches,
            10 => Kind::Rain,
            12 => Kind::Flood,
            13 => Kind::RainFlood,
            14 => Kind::Marine,
            15 => Kind::Drought,
            _ => Kind::Other,
        }
    }

    fn describe(self, lang: Lang) -> &'static str {
        match self {
            Kind::Wind => lang.t("wind"),
            Kind::SnowIce => lang.t("snow and ice"),
            Kind::Thunderstorm => lang.t("thunderstorm"),
            Kind::Fog => lang.t("fog"),
            Kind::Heat => lang.t("high temperature"),
            Kind::Frost => lang.t("low temperature"),
            Kind::Coast => lang.t("danger on the coast"),
            Kind::ForestFire => lang.t("forest fire danger"),
            Kind::Avalanches => lang.t("avalanches"),
            Kind::Rain => lang.t("rain"),
            Kind::Flood => lang.t("flood"),
            Kind::RainFlood => lang.t("rain and flood"),
            Kind::Marine => lang.t("danger at sea"),
            Kind::Drought => lang.t("drought"),
            Kind::Other => lang.t("dangerous weather"),
        }
    }
}

/// The words of the weather service, which must be shown unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub language: String,
    pub sender: String,
    pub headline: String,
    pub description: String,
    pub instruction: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    /// Address of the full text; an updated warning gets a new one.
    pub url: String,
    pub level: Level,
    pub kind: Kind,
    pub sent: DateTime<Utc>,
    pub onset: DateTime<Utc>,
    pub expires: DateTime<Utc>,
    /// Heights the warning is about, in metres.
    pub lowest: Option<f64>,
    pub highest: Option<f64>,
    pub texts: Vec<Text>,
}

impl Warning {
    /// Not over yet and about the height of this place.
    pub fn concerns(&self, now: DateTime<Utc>, elevation: Option<f64>) -> bool {
        self.expires > now
            && elevation.is_none_or(|e| {
                // The sea level is the lowest one, even for places below it.
                let e = e.max(0.0);
                self.lowest.is_none_or(|l| e >= l) && self.highest.is_none_or(|h| e <= h)
            })
    }

    /// "Orange level: wind"
    pub fn title(&self, lang: Lang) -> String {
        format!("{}: {}", self.level.describe(lang), self.kind.describe(lang))
    }

    /// "until 23:00", or "from 29 Dec, 06:00 until 18:00" before it begins.
    pub fn period(&self, lang: Lang, utc_offset: i64, now: DateTime<Utc>) -> String {
        let local = |t: DateTime<Utc>| t.naive_utc() + TimeDelta::seconds(utc_offset);
        let text = |t: NaiveDateTime, near: NaiveDateTime| {
            let time = t.format("%H:%M");
            if t.date() == near.date() {
                time.to_string()
            } else {
                format!("{}, {time}", lang.day_month(t.date()))
            }
        };
        let (now, onset, expires) = (local(now), local(self.onset), local(self.expires));
        if onset <= now {
            return format!("{} {}", lang.t("until"), text(expires, now));
        }
        let (from, until) = (text(onset, now), text(expires, onset));
        format!("{} {from} {} {until}", lang.t("from"), lang.t("until"))
    }

    /// In the language of the user, else in English, else as the service wrote it.
    pub fn text(&self, lang: Lang) -> Text {
        let find = |code: &str| self.texts.iter().find(|t| t.language.starts_with(code));
        find(lang.code())
            .or_else(|| find(Lang::En.code()))
            .or(self.texts.first())
            .cloned()
            .unwrap_or_default()
    }
}

/// The most dangerous first, then the earliest.
pub fn sort(warnings: &mut [Warning]) {
    warnings.sort_by_key(|w| (std::cmp::Reverse(w.level), w.onset, w.expires));
}

/// A line of a country's feed: one warning in one area.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub url: String,
    pub expires: DateTime<Utc>,
    code: Option<String>,
    outline: Vec<Point>,
}

impl Entry {
    pub fn covers(&self, area: &Area, point: Point) -> bool {
        match &self.code {
            Some(code) => area.codes.as_ref().is_some_and(|c| c.contains(code)),
            None => contains(&self.outline, point),
        }
    }
}

/// Children with this name in any namespace.
fn children<'a, 'i>(node: Node<'a, 'i>, name: &str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |n| n.tag_name().name() == name)
}

fn text(node: Node, name: &str) -> Option<String> {
    children(node, name).next()?.text().map(|t| t.trim().to_string())
}

/// Lists of named values, such as `<parameter>`.
fn pairs(node: Node, name: &str) -> Vec<(String, String)> {
    children(node, name).filter_map(|n| Some((text(n, "valueName")?, text(n, "value")?))).collect()
}

fn time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text).ok().map(|t| t.to_utc())
}

/// "latitude,longitude latitude,longitude …"
fn outline(text: &str) -> Vec<Point> {
    let pair = |p: &str| {
        let (latitude, longitude) = p.split_once(',')?;
        Some((longitude.parse().ok()?, latitude.parse().ok()?))
    };
    text.split_whitespace().filter_map(pair).collect()
}

/// When the feed was last changed. It stands before the first entry, so the beginning
/// of the feed is enough.
pub fn feed_updated(beginning: &str) -> Option<&str> {
    let head = beginning.split("<entry>").next()?;
    Some(head.split_once("<updated>")?.1.split_once("</updated>")?.0)
}

pub fn parse_feed(xml: &str) -> Result<Vec<Entry>, String> {
    let document = Document::parse(xml).map_err(|e| e.to_string())?;
    let entry = |node: Node| {
        let links = || children(node, "link");
        let url = links().find(|l| l.attribute("type") == Some("application/cap+xml"))?;
        // Some services name areas differently, the link always has the code of MeteoAlarm.
        let code = links().find_map(|l| l.attribute("href")?.split_once("geocode=EMMA_ID:"));
        Some(Entry {
            url: url.attribute("href")?.to_string(),
            expires: time(&text(node, "expires")?)?,
            code: code.map(|(_, c)| c.split('&').next().unwrap_or(c).to_string()),
            outline: text(node, "polygon").map(|p| outline(&p)).unwrap_or_default(),
        })
    };
    Ok(children(document.root_element(), "entry").filter_map(entry).collect())
}

/// The full text of a warning; `None` if it is cancelled, only a test or of the green level.
pub fn parse_cap(
    url: &str,
    xml: &str,
    area: &Area,
    point: Point,
) -> Result<Option<Warning>, String> {
    let document = Document::parse(xml).map_err(|e| e.to_string())?;
    let alert = document.root_element();
    if text(alert, "status").as_deref() != Some("Actual")
        || !matches!(text(alert, "msgType").as_deref(), Some("Alert" | "Update"))
    {
        return Ok(None);
    }
    let infos: Vec<Node> = children(alert, "info").collect();
    let info = *infos.first().ok_or("no information")?;
    if text(info, "responseType").as_deref() == Some("AllClear") {
        return Ok(None);
    }
    let parameters = pairs(info, "parameter");
    // "3; orange; Severe"
    let number = |name: &str| {
        let (_, value) = parameters.iter().find(|(n, _)| n == name)?;
        value.split(';').next()?.trim().parse::<u8>().ok()
    };
    let level = match number("awareness_level") {
        Some(2) => Level::Yellow,
        Some(3) => Level::Orange,
        Some(4) => Level::Red,
        _ => return Ok(None),
    };
    let sent = text(alert, "sent").and_then(|t| time(&t)).ok_or("no time of issue")?;
    let expires = text(info, "expires").and_then(|t| time(&t)).ok_or("no end")?;
    let onset = text(info, "onset").or_else(|| text(info, "effective"));

    // The same area may be listed several times with different heights.
    let mut heights = Vec::new();
    for node in children(info, "area") {
        let named = pairs(node, "geocode").iter().any(|(name, value)| {
            name == "EMMA_ID" && area.codes.as_ref().is_some_and(|c| c.contains(value))
        });
        let mut outlines = children(node, "polygon").filter_map(|n| n.text());
        if named || outlines.any(|p| contains(&outline(p), point)) {
            let metres = |name| {
                text(node, name)
                    .and_then(|t| t.parse::<f64>().ok())
                    .map(|feet| feet / FEET_PER_METRE)
            };
            heights.push((metres("altitude"), metres("ceiling")));
        }
    }
    let lowest = heights.iter().map(|h| h.0).reduce(|a, b| Some(a?.min(b?))).flatten();
    let highest = heights.iter().map(|h| h.1).reduce(|a, b| Some(a?.max(b?))).flatten();

    let mut texts: Vec<Text> = Vec::new();
    for (i, node) in infos.iter().enumerate() {
        let language = text(*node, "language").unwrap_or_default().to_lowercase();
        // The others would never be shown.
        if i > 0 && !Lang::ALL.iter().any(|l| language.starts_with(l.code())) {
            continue;
        }
        let part = |name| text(*node, name).unwrap_or_default();
        let headline = text(*node, "headline").unwrap_or_else(|| part("event"));
        texts.push(Text {
            language,
            sender: part("senderName"),
            headline,
            description: part("description"),
            instruction: part("instruction"),
        });
    }
    Ok(Some(Warning {
        url: url.to_string(),
        level,
        kind: Kind::from_number(number("awareness_type").unwrap_or(0)),
        sent,
        onset: onset.and_then(|t| time(&t)).unwrap_or(sent),
        expires,
        lowest,
        highest,
        texts,
    }))
}

/// A warning the user already knows about. Services often replace a warning with a
/// slightly changed one, so it is remembered by its meaning, not by its address.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notified {
    kind: Kind,
    level: Level,
    onset: DateTime<Utc>,
    expires: DateTime<Utc>,
}

/// Returns the warnings to tell about and remembers them. A continued warning is not
/// new, one that became more dangerous is.
pub fn take_new(
    known: &mut Vec<Notified>,
    warnings: &[Warning],
    now: DateTime<Utc>,
) -> Vec<Warning> {
    // A replacement may come a bit later than the end of the old one.
    let pause = TimeDelta::hours(1);
    known.retain(|n| n.expires + pause > now);
    let mut new = Vec::new();
    for w in warnings {
        let continues = |n: &&mut Notified| {
            n.kind == w.kind
                && n.level >= w.level
                && w.onset <= n.expires + pause
                && n.onset <= w.expires + pause
        };
        match known.iter_mut().find(continues) {
            Some(n) => {
                n.onset = n.onset.min(w.onset);
                n.expires = n.expires.max(w.expires);
            }
            None => {
                known.push(Notified {
                    kind: w.kind,
                    level: w.level,
                    onset: w.onset,
                    expires: w.expires,
                });
                new.push(w.clone());
            }
        }
    }
    new
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const FEED: &str = include_str!("../tests/fixtures/meteoalarm-feed.xml");
    const CAP: &str = include_str!("../tests/fixtures/meteoalarm-cap.xml");

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn area(code: &str) -> Area {
        Area { country: "DE".into(), codes: Some(vec![code.into()]) }
    }

    pub fn warning(level: Level, kind: Kind, onset: &str, expires: &str) -> Warning {
        Warning {
            url: format!("https://example.org/{onset}/{expires}"),
            level,
            kind,
            sent: at(onset),
            onset: at(onset),
            expires: at(expires),
            lowest: None,
            highest: None,
            texts: vec![Text {
                language: "en-gb".into(),
                headline: "Text".into(),
                ..Text::default()
            }],
        }
    }

    #[test]
    fn feed_entries() {
        assert_eq!(feed_updated(FEED), Some("2026-12-28T19:05:28.404742Z"));
        assert_eq!(feed_updated(&FEED[..200]), None);
        let entries = parse_feed(FEED).unwrap();
        assert_eq!(entries.len(), 3);
        let covering = |a: &Area, p| entries.iter().filter(|e| e.covers(a, p)).count();
        assert_eq!(covering(&area("DE281"), (0.0, 0.0)), 1);
        // Hungary names the area HU31, but the link has the code.
        assert_eq!(covering(&area("HU007"), (0.0, 0.0)), 1);
        // Norway sends outlines: latitude goes first there.
        assert_eq!(covering(&Area::default(), (10.0, 60.0)), 0);
        assert_eq!(covering(&Area::default(), (6.2, 62.75)), 1);
        assert!(parse_feed(&FEED[..FEED.len() / 2]).is_err());
    }

    #[test]
    fn full_text() {
        let parse = |xml: &str| parse_cap("u", xml, &area("DE343"), (8.2, 47.6)).unwrap();
        let w = parse(CAP).unwrap();
        assert_eq!((w.level, w.kind), (Level::Orange, Kind::Wind));
        assert_eq!(w.sent, at("2026-12-28T10:21:00Z"));
        assert_eq!((w.onset, w.expires), (at("2026-12-28T23:00:00Z"), at("2026-12-30T09:00:00Z")));
        // German, which is the first, English and Russian.
        assert_eq!(w.texts.len(), 3);
        assert_eq!(w.text(Lang::Ru).language, "ru");
        assert_eq!(w.text(Lang::En).sender, "Deutscher Wetterdienst");
        // Greek, as in Greece and Cyprus.
        let greek = parse(&CAP.replace(">fr<", ">el-GR<")).unwrap();
        assert_eq!(greek.text(Lang::El).language, "el-gr");
        assert_eq!(w.text(Lang::El).language, "en");
        // Only higher than a kilometre.
        let now = at("2026-12-28T12:00:00Z");
        assert!(!w.concerns(now, Some(340.0)));
        assert!(w.concerns(now, Some(1200.0)));
        assert!(w.concerns(now, None));
        assert!(!w.concerns(at("2026-12-30T09:00:00Z"), Some(1200.0)));

        assert_eq!(parse(&CAP.replace(">Prepare<", ">AllClear<")), None);
        assert_eq!(parse(&CAP.replace("<msgType>Alert", "<msgType>Cancel")), None);
        assert_eq!(parse(&CAP.replace("3; orange; Severe", "1; green; Minor")), None);
        assert_eq!(parse(&CAP.replace("<status>Actual", "<status>Test")), None);
        assert!(parse_cap("u", "<html>", &area("DE281"), (0.0, 0.0)).is_err());
    }

    #[test]
    fn words() {
        let w = warning(Level::Orange, Kind::Wind, "2026-12-28T05:00:00Z", "2026-12-28T22:00:00Z");
        assert_eq!(w.title(Lang::Ru), "Оранжевый уровень: ветер");
        let period = |now| w.period(Lang::Ru, 3600, at(now));
        assert_eq!(period("2026-12-28T12:00:00Z"), "до 23:00");
        assert_eq!(period("2026-12-28T01:00:00Z"), "с 06:00 до 23:00");
        assert_eq!(period("2026-12-27T12:00:00Z"), "с 28 дек, 06:00 до 23:00");
        let w = Warning { expires: at("2026-12-29T05:00:00Z"), ..w };
        assert_eq!(w.period(Lang::Ru, 3600, at("2026-12-28T12:00:00Z")), "до 29 дек, 06:00");
    }

    #[test]
    fn notified_once() {
        let mut known = Vec::new();
        let now = at("2026-12-28T12:00:00Z");
        let mut new = |level, kind, onset, expires| {
            take_new(&mut known, &[warning(level, kind, onset, expires)], now).len()
        };
        use {Kind::*, Level::*};
        assert_eq!(new(Yellow, Wind, "2026-12-28T10:00:00Z", "2026-12-28T18:00:00Z"), 1);
        assert_eq!(new(Yellow, Wind, "2026-12-28T10:00:00Z", "2026-12-28T18:00:00Z"), 0);
        // The replacement lasts longer, and another one continues it.
        assert_eq!(new(Yellow, Wind, "2026-12-28T11:00:00Z", "2026-12-28T22:00:00Z"), 0);
        assert_eq!(new(Yellow, Wind, "2026-12-28T22:00:00Z", "2026-12-29T06:00:00Z"), 0);
        assert_eq!(new(Orange, Wind, "2026-12-28T11:00:00Z", "2026-12-28T22:00:00Z"), 1);
        // Weaker again.
        assert_eq!(new(Yellow, Wind, "2026-12-28T11:00:00Z", "2026-12-28T22:00:00Z"), 0);
        assert_eq!(new(Yellow, Fog, "2026-12-28T11:00:00Z", "2026-12-28T22:00:00Z"), 1);
        // The next storm is another warning, and so is one between the two.
        assert_eq!(new(Yellow, Wind, "2026-12-30T10:00:00Z", "2026-12-30T18:00:00Z"), 1);
        assert_eq!(new(Yellow, Wind, "2026-12-29T12:00:00Z", "2026-12-29T18:00:00Z"), 1);
        let later = at("2027-01-05T00:00:00Z");
        take_new(&mut known, &[], later);
        assert!(known.is_empty());
    }
}
