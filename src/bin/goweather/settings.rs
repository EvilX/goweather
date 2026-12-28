use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use goweather::i18n::Lang;
use goweather::model::Settings;
use goweather::units::{TempUnit, WindUnit};

use crate::client::Client;

/// A row where the first choice is "as in the system" and the rest are `values`.
fn choice<T: Copy + PartialEq + 'static>(
    title: &str,
    names: &[&str],
    values: &'static [T],
    selected: Option<T>,
    changed: impl Fn(Option<T>) + 'static,
) -> adw::ComboRow {
    let position = selected.and_then(|s| values.iter().position(|v| *v == s)).map_or(0, |i| i + 1);
    let row = adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(names))
        .selected(position as u32)
        .build();
    row.connect_selected_notify(move |row| {
        changed((row.selected() as usize).checked_sub(1).and_then(|i| values.get(i).copied()));
    });
    row
}

pub fn show(parent: &impl IsA<gtk::Widget>, client: &Rc<Client>) {
    let Some(state) = client.state() else { return };
    let l = state.prefs.lang;
    let system = l.t("System default");
    let settings = Rc::new(Cell::new(state.settings));

    let group = adw::PreferencesGroup::new();
    let (client_, settings_) = (client.clone(), settings.clone());
    group.add(&choice(
        l.t("Temperature"),
        &[system, "°C", "°F"],
        &[TempUnit::Celsius, TempUnit::Fahrenheit],
        state.settings.temperature,
        move |temperature| {
            settings_.set(Settings { temperature, ..settings_.get() });
            client_.set_settings(&settings_.get());
        },
    ));
    let (client_, settings_) = (client.clone(), settings.clone());
    group.add(&choice(
        l.t("Wind"),
        &[system, l.t("m/s"), l.t("km/h"), l.t("mph")],
        &[WindUnit::Ms, WindUnit::Kmh, WindUnit::Mph],
        state.settings.wind,
        move |wind| {
            settings_.set(Settings { wind, ..settings_.get() });
            client_.set_settings(&settings_.get());
        },
    ));
    let (client_, settings_) = (client.clone(), settings);
    group.add(&choice(
        l.t("Language"),
        &[system, "English", "Русский", "Ελληνικά"],
        &Lang::ALL,
        state.settings.lang,
        move |lang| {
            settings_.set(Settings { lang, ..settings_.get() });
            client_.set_settings(&settings_.get());
        },
    ));

    let page = adw::PreferencesPage::new();
    page.add(&group);
    let dialog = adw::PreferencesDialog::builder().title(l.t("Preferences")).build();
    dialog.add(&page);
    dialog.present(Some(parent));
}
