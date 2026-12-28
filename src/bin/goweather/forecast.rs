//! Widgets that show the forecast of one location.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use goweather::model::{Current, Day, Hour, Location, Sun, Weather, moon_illumination, moon_name};
use goweather::state::{Notice, Place, outlook, today_line};
use goweather::units::Prefs;
use gtk::prelude::*;

use crate::moon::moon;

const HOURS: usize = 24;
/// Later days show the trend rather than the weather.
const RELIABLE_DAYS: usize = 10;

/// The day whose details are unfolded.
pub type OpenDay = Rc<Cell<Option<NaiveDate>>>;

/// Ids of the warnings whose details are unfolded.
pub type OpenNotices = Rc<RefCell<HashSet<String>>>;

/// Returns the page and its strip of hours, whose position the window keeps.
pub fn view(
    place: &Place,
    weather: &Weather,
    prefs: &Prefs,
    now: DateTime<Utc>,
    open: &OpenDay,
    open_notices: &OpenNotices,
) -> (gtk::Box, gtk::ScrolledWindow) {
    let location = &place.location;
    let local = weather.local_now(now);
    let current = weather.now_at(now);
    let page = column(18);
    if !place.warnings.is_empty() {
        let warnings = column(6);
        for warning in &place.warnings {
            warnings.append(&notice(warning, prefs, open_notices));
        }
        page.append(&warnings);
    }
    if !place.hints.is_empty() {
        page.append(&hints(&place.hints, prefs));
    }
    page.append(&summary(weather, &current, prefs, now));
    if let Some(day) = weather.today(local) {
        let panel = sky(location, day, prefs);
        panel.add_css_class("panel");
        page.append(&panel);
    }
    let hours = hourly(weather, weather.next_hours(local, HOURS), local, prefs);
    hours.add_css_class("panel");
    page.append(&hours);
    page.append(&daily(location, weather, local, prefs, open));
    page.append(&sources(location, prefs));
    (page, hours)
}

/// An official warning: a coloured strip that unfolds the words of the weather service.
fn notice(warning: &Notice, prefs: &Prefs, open: &OpenNotices) -> gtk::Box {
    let l = prefs.lang;
    let is_open = open.borrow().contains(&warning.id);
    let strip = row(12);
    strip.append(&icon("dialog-warning-symbolic", 24));
    let texts = column(2);
    texts.set_hexpand(true);
    for (text, class) in [(&warning.title, "heading"), (&warning.period, "caption")] {
        let label = left(text, &[class]);
        texts.append(&label);
    }
    strip.append(&texts);
    let arrow_name = |open| if open { "pan-up-symbolic" } else { "pan-down-symbolic" };
    let arrow = icon(arrow_name(is_open), 16);
    strip.append(&arrow);
    let button = gtk::Button::builder()
        .child(&strip)
        .tooltip_text(l.t("Show the details"))
        .css_classes(["flat"])
        .build();

    let details = column(8);
    details.add_css_class("details");
    if !warning.headline.is_empty() {
        details.append(&left(&warning.headline, &["heading"]));
    }
    if !warning.text.is_empty() {
        let text = left(&warning.text, &[]);
        text.set_selectable(true);
        details.append(&text);
    }
    let source = left("", &["caption"]);
    // The terms of MeteoAlarm demand the source, the time of issue, the link and these
    // very words about delays.
    source.set_markup(&format!(
        "{}: EUMETNET – MeteoAlarm, {}\n\
         Time delays between this website and the \
         <a href=\"https://meteoalarm.org/\">www.meteoalarm.org</a> website are possible. For the \
         most up-to-date awareness information as published by the participating National \
         Meteorological and Hydrological Services, please refer to \
         <a href=\"https://meteoalarm.org/\">www.meteoalarm.org</a>.",
        l.t("Source"),
        glib::markup_escape_text(&warning.source)
    ));
    details.append(&source);
    let revealer = gtk::Revealer::builder().child(&details).reveal_child(is_open).build();
    let (id, open_, revealer_) = (warning.id.clone(), open.clone(), revealer.clone());
    button.connect_clicked(move |_| {
        let open = !revealer_.reveals_child();
        revealer_.set_reveal_child(open);
        arrow.set_icon_name(Some(arrow_name(open)));
        if open {
            open_.borrow_mut().insert(id.clone());
        } else {
            open_.borrow_mut().remove(&id);
        }
    });

    let view = column(0);
    view.set_css_classes(&["notice", &warning.class]);
    view.set_overflow(gtk::Overflow::Hidden);
    view.append(&button);
    view.append(&revealer);
    view
}

/// Hints have no colour of a level, for nobody to take them for official warnings.
fn hints(texts: &[String], prefs: &Prefs) -> gtk::Box {
    let view = row(12);
    view.set_css_classes(&["panel", "hints"]);
    view.append(&icon("dialog-information-symbolic", 24));
    let lines = column(2);
    for text in texts {
        lines.append(&left(text, &["heading"]));
    }
    lines.append(&left(prefs.lang.t("By the forecast for 24 hours"), &["caption", "dimmed"]));
    view.append(&lines);
    view
}

/// The terms of the data providers ask to name them next to the data.
fn sources(location: &Location, prefs: &Prefs) -> gtk::Label {
    let l = prefs.lang;
    let mut text = format!(
        "{} <a href=\"https://open-meteo.com/\">Open-Meteo.com</a> \
         (<a href=\"https://creativecommons.org/licenses/by/4.0/\">CC BY 4.0</a>)",
        l.t("Weather data by")
    );
    if location.is_located() {
        text += &format!(
            "\n{} <a href=\"https://www.openstreetmap.org/copyright\">OpenStreetMap</a>",
            l.t("Location name ©")
        );
    }
    let label = wrapped("", &["caption", "dimmed"]);
    label.set_markup(&text);
    label
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

fn row(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes(classes.to_vec()).build()
}

fn icon(name: &str, size: i32) -> gtk::Image {
    gtk::Image::builder().icon_name(name).pixel_size(size).build()
}

fn wrapped(text: &str, classes: &[&str]) -> gtk::Label {
    let label = label(text, classes);
    label.set_wrap(true);
    label.set_justify(gtk::Justification::Center);
    label
}

fn left(text: &str, classes: &[&str]) -> gtk::Label {
    let label = label(text, classes);
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

fn summary(weather: &Weather, current: &Current, prefs: &Prefs, now: DateTime<Utc>) -> gtk::Box {
    let l = prefs.lang;
    let view = column(6);
    view.set_margin_bottom(6);
    let top = row(18);
    top.set_halign(gtk::Align::Center);
    let image = icon(current.condition.icon(current.is_day), 80);
    image.set_tooltip_text(Some(current.condition.describe(l)));
    top.append(&image);
    top.append(&label(&prefs.temp(current.temperature), &["temperature"]));
    view.append(&top);
    view.append(&wrapped(&today_line(weather, prefs, now), &["condition"]));
    view.append(&wrapped(&outlook(weather, prefs, now), &[]));

    let mut details = Vec::new();
    // Measured values are absent when the data is old and only the forecast is left.
    if let Some(wind) = current.wind {
        details.push(format!("{} {}", l.t("Feels like"), prefs.temp(current.feels_like)));
        details.push(format!("{} {}", l.t("Wind"), prefs.wind(wind)));
    }
    if let Some(humidity) = current.humidity {
        details.push(format!("{} {humidity:.0}%", l.t("Humidity")));
    }
    if !details.is_empty() {
        view.append(&wrapped(&details.join(" · "), &["caption"]));
    }
    view
}

fn sky(location: &Location, day: &Day, prefs: &Prefs) -> gtk::Box {
    let l = prefs.lang;
    let clock = |time: Option<NaiveDateTime>| {
        time.map_or("—".to_string(), |t| t.format("%H:%M").to_string())
    };
    let event = |icon_name: &str, title: &str, value: &str| {
        let view = row(6);
        view.set_hexpand(true);
        view.append(&icon(icon_name, 24));
        let text = column(0);
        text.append(
            &gtk::Label::builder().label(title).xalign(0.0).css_classes(["caption"]).build(),
        );
        text.append(
            &gtk::Label::builder()
                .label(value)
                .xalign(0.0)
                .css_classes(["heading", "numeric"])
                .build(),
        );
        view.append(&text);
        view
    };

    let grid = gtk::Grid::builder()
        .row_spacing(14)
        .column_spacing(8)
        .column_homogeneous(true)
        .hexpand(true)
        .build();
    match day.sun {
        Sun::PolarDay => {
            let text = l.t("The sun does not set");
            grid.attach(&event("daytime-sunrise-symbolic", l.t("Polar day"), text), 0, 0, 2, 1);
        }
        Sun::PolarNight => {
            let text = l.t("The sun does not rise");
            grid.attach(&event("daytime-sunset-symbolic", l.t("Polar night"), text), 0, 0, 2, 1);
        }
        Sun::Normal { .. } | Sun::Unknown => {
            let (rise, set) = match day.sun {
                Sun::Normal { rise, set } => (Some(rise), Some(set)),
                _ => (None, None),
            };
            grid.attach(
                &event("daytime-sunrise-symbolic", l.t("Sunrise"), &clock(rise)),
                0,
                0,
                1,
                1,
            );
            grid.attach(&event("daytime-sunset-symbolic", l.t("Sunset"), &clock(set)), 1, 0, 1, 1);
        }
    }
    let rise = event("goweather-moonrise-symbolic", l.t("Moonrise"), &clock(day.moonrise));
    let set = event("goweather-moonset-symbolic", l.t("Moonset"), &clock(day.moonset));
    grid.attach(&rise, 0, 1, 1, 1);
    grid.attach(&set, 1, 1, 1, 1);

    let panel = row(12);
    let content = row(6);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&grid);
    if let Some(phase) = day.moon_phase {
        let view = column(4);
        view.set_valign(gtk::Align::Center);
        view.set_width_request(72);
        view.append(&moon(phase, location.latitude, 52));
        view.append(&wrapped(moon_name(phase, l), &["caption"]));
        view.append(&label(&format!("{}%", moon_illumination(phase)), &["heading", "numeric"]));
        view.set_tooltip_text(Some(l.t("Illuminated part of the moon")));
        content.append(&view);
    }
    panel.append(&content);
    panel
}

fn hourly(
    weather: &Weather,
    hours: &[Hour],
    local: NaiveDateTime,
    prefs: &Prefs,
) -> gtk::ScrolledWindow {
    let current = weather.next_hours(local, 1).first().map(|h| h.time);
    let strip = row(2);
    strip.set_margin_top(6);
    strip.set_margin_bottom(12);
    strip.set_margin_start(6);
    strip.set_margin_end(6);
    for hour in hours {
        let is_now = Some(hour.time) == current;
        let view = column(8);
        view.add_css_class("hour");
        let time = if is_now {
            view.add_css_class("now");
            prefs.lang.t("Now").to_string()
        } else {
            hour.time.format("%H:%M").to_string()
        };
        let temperature = if is_now {
            weather
                .now_at(local.and_utc() - chrono::TimeDelta::seconds(weather.utc_offset))
                .temperature
        } else {
            hour.temperature
        };
        view.append(&label(&time, &["caption", "numeric"]));
        let image = icon(hour.condition.icon(hour.is_day), 24);
        image.set_tooltip_text(Some(hour.condition.describe(prefs.lang)));
        view.append(&image);
        view.append(&label(&prefs.temp(temperature), &["heading", "numeric"]));
        view.append(&label(&chance(hour.precipitation), &["caption", "numeric", "dimmed"]));
        strip.append(&view);
    }
    gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).child(&strip).build()
}

/// Precipitation chance; small values are left out to keep the view calm.
fn chance(percent: Option<f64>) -> String {
    percent.filter(|p| *p >= 10.0).map_or(String::new(), |p| format!("{p:.0}%"))
}

/// What unfolds under a day.
fn details(
    location: &Location,
    weather: &Weather,
    day: &Day,
    local: NaiveDateTime,
    prefs: &Prefs,
) -> gtk::Box {
    let l = prefs.lang;
    let view = column(0);
    // Keeps the text off the shadows at the edges.
    view.set_margin_top(12);
    view.set_margin_bottom(6);
    let mut facts = vec![day.condition.describe(l).to_string()];
    if let Some(amount) = day.precipitation_sum {
        facts.push(if amount > 0.0 {
            format!("{} {}", l.t("Precipitation"), prefs.precipitation(amount))
        } else {
            l.t("No precipitation").to_string()
        });
    }
    if let Some(wind) = day.wind {
        facts.push(format!("{} {}", l.t("Wind up to"), prefs.wind(wind)));
    }
    let facts = gtk::Label::builder()
        .label(facts.join(" · "))
        .wrap(true)
        .xalign(0.0)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(6)
        .build();
    view.append(&facts);
    let hours = weather.day_hours(day.date, local);
    if !hours.is_empty() {
        view.append(&hourly(weather, hours, local, prefs));
    }
    view.append(&sky(location, day, prefs));
    view
}

/// A day takes two rows of the list: the day itself and its details, hidden until
/// the day is activated. They are filled in then, as most days are never opened.
struct DayRows {
    date: NaiveDate,
    day: gtk::ListBoxRow,
    arrow: gtk::Image,
    details: gtk::ListBoxRow,
    revealer: gtk::Revealer,
    fill: Box<dyn Fn() -> gtk::Box>,
}

impl DayRows {
    fn unfold(&self, open: bool) {
        if open {
            if self.revealer.child().is_none() {
                self.revealer.set_child(Some(&(self.fill)()));
            }
            self.details.set_visible(true);
        }
        self.revealer.set_reveal_child(open);
        self.arrow.set_icon_name(Some(if open { "pan-up-symbolic" } else { "pan-down-symbolic" }));
        self.day.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
    }
}

fn daily(
    location: &Location,
    weather: &Weather,
    local: NaiveDateTime,
    prefs: &Prefs,
    open: &OpenDay,
) -> gtk::ListBox {
    let l = prefs.lang;
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["panel"])
        .build();
    let shared = Rc::new((location.clone(), weather.clone(), *prefs));
    let mut days = Vec::new();
    for (i, day) in weather.next_days(local).iter().enumerate() {
        if i == RELIABLE_DAYS {
            let note =
                label(l.t("Further on, the forecast is approximate"), &["caption", "dimmed"]);
            note.set_margin_top(8);
            note.set_margin_bottom(8);
            let row = gtk::ListBoxRow::builder().activatable(false).focusable(false).child(&note);
            list.append(&row.build());
        }
        let view = row(6);
        view.set_margin_top(10);
        view.set_margin_bottom(10);
        view.set_margin_start(12);
        view.set_margin_end(12);
        let name = if day.date == local.date() { l.t("Today") } else { l.weekday(day.date) };
        let title = label(name, &["heading"]);
        title.set_xalign(0.0);
        title.set_width_chars(7);
        let date = label(&l.day_month(day.date), &["dimmed", "numeric"]);
        date.set_xalign(0.0);
        date.set_hexpand(true);
        let rain = label(&chance(day.precipitation), &["caption", "numeric", "dimmed"]);
        rain.set_width_chars(4);
        rain.set_xalign(1.0);
        let image = icon(day.condition.icon(true), 24);
        image.set_tooltip_text(Some(day.condition.describe(l)));
        let max = label(&prefs.temp(day.max), &["heading", "numeric"]);
        let min = label(&prefs.temp(day.min), &["dimmed", "numeric"]);
        for value in [&max, &min] {
            value.set_width_chars(4);
            value.set_xalign(1.0);
        }
        view.append(&title);
        view.append(&date);
        view.append(&rain);
        view.append(&image);
        view.append(&max);
        view.append(&min);
        let arrow = gtk::Image::from_icon_name("pan-down-symbolic");
        view.append(&arrow);
        let row = gtk::ListBoxRow::builder().child(&view).build();
        list.append(&row);

        let revealer = gtk::Revealer::new();
        let details_row = gtk::ListBoxRow::builder()
            .css_classes(["details"])
            .activatable(false)
            .focusable(false)
            .visible(false)
            .child(&revealer)
            .build();
        let hidden = details_row.downgrade();
        revealer.connect_child_revealed_notify(move |revealer| {
            if let Some(row) = hidden.upgrade()
                && !revealer.reveals_child()
            {
                row.set_visible(false);
            }
        });
        list.append(&details_row);
        let (shared, day) = (shared.clone(), *day);
        days.push(DayRows {
            date: day.date,
            day: row,
            arrow,
            details: details_row,
            revealer,
            fill: Box::new(move || {
                let (location, weather, prefs) = &*shared;
                details(location, weather, &day, local, prefs)
            }),
        });
    }
    for rows in days.iter().filter(|d| Some(d.date) == open.get()) {
        rows.unfold(true);
    }
    let open = open.clone();
    list.connect_row_activated(move |_, row| {
        let Some(pressed) = days.iter().find(|d| d.day == *row) else {
            return;
        };
        let previous = open.get();
        for rows in days.iter().filter(|d| Some(d.date) == previous) {
            rows.unfold(false);
        }
        let now = (previous != Some(pressed.date)).then_some(pressed.date);
        open.set(now);
        if now.is_some() {
            pressed.unfold(true);
        }
    });
    list
}
