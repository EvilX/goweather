//! Sidebar for finding, choosing, ordering and removing locations.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use chrono::Utc;
use goweather::api;
use goweather::i18n::Lang;
use goweather::model::Location;
use goweather::state::{Place, State};
use goweather::store::MAX_LOCATIONS;
use gtk::{gdk, gio, glib, pango};

use crate::client::Client;
use crate::geolocate::{self, Failure};

pub struct Locations {
    pub widget: adw::ToolbarView,
    client: Rc<Client>,
    title: adw::WindowTitle,
    locate: gtk::Button,
    entry: gtk::SearchEntry,
    note: gtk::Label,
    results: gtk::ListBox,
    list: gtk::ListBox,
    /// Rows of `results`.
    found: RefCell<Vec<Location>>,
    /// Ids of the rows of `list`.
    ids: RefCell<Vec<String>>,
    /// Number of the latest request; replies to older ones are ignored.
    request: Cell<u32>,
    open: Box<dyn Fn(&str)>,
}

fn text(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(classes.to_vec())
        .build()
}

/// Name and area; the caller appends what goes to the right of them.
fn location_box(location: &Location, note: Option<&str>) -> gtk::Box {
    let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
    names.set_hexpand(true);
    names.set_valign(gtk::Align::Center);
    names.append(&text(&location.name, &["heading"]));
    let area = location.area();
    for line in [Some(area.as_str()), note].into_iter().flatten().filter(|l| !l.is_empty()) {
        names.append(&text(line, &["caption", "dimmed"]));
    }
    let view = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    view.set_margin_top(6);
    view.set_margin_bottom(6);
    view.set_tooltip_text(Some(&location.name));
    view.append(&names);
    view
}

impl Locations {
    /// `open` is called with the id of the location the user picked.
    pub fn new(client: &Rc<Client>, open: impl Fn(&str) + 'static) -> Rc<Locations> {
        let title = adw::WindowTitle::new("", "");
        let locate = gtk::Button::from_icon_name("find-location-symbolic");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        header.pack_end(&locate);

        let entry = gtk::SearchEntry::builder()
            .search_delay(350)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(12)
            .margin_end(12)
            .build();
        let note = gtk::Label::builder()
            .css_classes(["dimmed"])
            .wrap(true)
            .visible(false)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(12)
            .margin_end(12)
            .build();
        let list_box = |mode| {
            gtk::ListBox::builder()
                .selection_mode(mode)
                .css_classes(["navigation-sidebar"])
                .visible(false)
                .build()
        };
        let results = list_box(gtk::SelectionMode::None);
        let list = list_box(gtk::SelectionMode::Single);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&note);
        content.append(&results);
        content.append(&list);

        let widget = adw::ToolbarView::new();
        widget.add_top_bar(&header);
        widget.add_top_bar(&entry);
        widget.set_content(Some(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&content)
                .build(),
        ));

        let this = Rc::new(Locations {
            widget,
            client: client.clone(),
            title,
            locate,
            entry,
            note,
            results,
            list,
            found: RefCell::default(),
            ids: RefCell::default(),
            request: Cell::new(0),
            open: Box::new(open),
        });
        let weak = Rc::downgrade(&this);
        this.entry.connect_search_changed(move |entry| {
            if let Some(this) = weak.upgrade() {
                this.find(entry.text().trim());
            }
        });
        let weak = Rc::downgrade(&this);
        this.entry.connect_stop_search(move |entry| {
            entry.set_text("");
            if let Some(this) = weak.upgrade() {
                this.reset();
            }
        });
        let weak = Rc::downgrade(&this);
        this.locate.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.find_me();
            }
        });
        let weak = Rc::downgrade(&this);
        this.list.connect_row_activated(move |_, row| {
            if let Some(this) = weak.upgrade() {
                let id = this.ids.borrow().get(row.index() as usize).cloned();
                if let Some(id) = id {
                    this.pick(&id);
                }
            }
        });
        let weak = Rc::downgrade(&this);
        this.results.connect_row_activated(move |_, row| {
            if let Some(this) = weak.upgrade() {
                let location = this.found.borrow().get(row.index() as usize).cloned();
                if let Some(location) = location {
                    if !this.ids.borrow().contains(&location.id) {
                        this.client.add(&location);
                    }
                    this.pick(&location.id);
                }
            }
        });
        this
    }

    pub fn focus_search(&self) {
        self.entry.grab_focus();
    }

    fn lang(&self) -> Lang {
        self.client.state().map_or(Lang::En, |s| s.prefs.lang)
    }

    fn set_note(&self, text: Option<&str>) {
        self.note.set_visible(text.is_some());
        self.note.set_label(text.unwrap_or_default());
    }

    /// Search results take the place of the list while there is something to search for.
    fn show_list(&self) {
        let searching = self.entry.text().trim().chars().count() >= 2;
        self.list.set_visible(!searching && !self.ids.borrow().is_empty());
    }

    /// Forgets the request in progress and its results.
    fn reset(&self) -> u32 {
        let number = self.request.get() + 1;
        self.request.set(number);
        self.results.set_visible(false);
        self.set_note(None);
        self.show_list();
        number
    }

    fn pick(&self, id: &str) {
        self.entry.set_text("");
        self.reset();
        (self.open)(id);
    }

    fn find(self: &Rc<Self>, query: &str) {
        let number = self.reset();
        if query.chars().count() < 2 {
            return;
        }
        let query = query.to_string();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || api::search(&query))
                .await
                .unwrap_or_else(|_| Err("search crashed".into()));
            if this.request.get() != number {
                return;
            }
            let l = this.lang();
            match found {
                Err(e) => {
                    eprintln!("search failed: {e}");
                    this.set_note(Some(l.t("Search failed. Check the internet connection.")));
                }
                Ok(f) if f.is_empty() => this.set_note(Some(l.t("Nothing found"))),
                Ok(f) => this.show_results(f),
            }
        });
    }

    fn find_me(self: &Rc<Self>) {
        self.entry.set_text("");
        let number = self.reset();
        let l = self.lang();
        self.set_note(Some(l.t("Finding your location…")));
        let this = self.clone();
        glib::spawn_future_local(async move {
            let point = geolocate::locate().await;
            if this.request.get() != number {
                return;
            }
            let found = match point {
                Ok((latitude, longitude)) => {
                    gio::spawn_blocking(move || api::locate(latitude, longitude, l))
                        .await
                        .map_err(|_| Failure::Unavailable("naming crashed".into()))
                }
                Err(e) => Err(e),
            };
            if this.request.get() != number {
                return;
            }
            match found {
                Ok(location) => {
                    this.set_note(None);
                    this.show_results(vec![location]);
                }
                Err(Failure::Denied) => this.set_note(Some(l.t(
                    "Access to your location is off. Allow it in the system settings, under Privacy.",
                ))),
                Err(Failure::NotResponding) => {
                    eprintln!("cannot find the location: GeoClue does not respond");
                    this.set_note(Some(l.t(
                        "The location service does not respond. Restart it, or log out and back in.",
                    )));
                }
                Err(Failure::Unavailable(e)) => {
                    eprintln!("cannot find the location: {e}");
                    this.set_note(Some(
                        l.t("Could not find your location. Try searching by name."),
                    ));
                }
            }
        });
    }

    fn show_results(&self, found: Vec<Location>) {
        self.results.remove_all();
        self.results.set_visible(true);
        for location in &found {
            let view = location_box(location, None);
            let known = self.ids.borrow().contains(&location.id);
            let icon = if known { "object-select-symbolic" } else { "list-add-symbolic" };
            view.append(&gtk::Image::from_icon_name(icon));
            self.results.append(&view);
        }
        self.found.replace(found);
    }

    pub fn render(self: &Rc<Self>, state: &State, shown: Option<&str>) {
        let l = state.prefs.lang;
        let full = state.places.len() >= MAX_LOCATIONS;
        self.title.set_title(l.t("Locations"));
        self.locate.set_tooltip_text(Some(l.t("Find my location")));
        self.locate.set_sensitive(!full);
        self.entry.set_sensitive(!full);
        self.entry.set_placeholder_text(Some(if full {
            l.t("The limit of 12 locations is reached")
        } else {
            l.t("Find a location")
        }));

        // The rows are drawn anew, so give the keyboard focus back.
        let focused = self.list.focus_child().is_some();
        self.list.remove_all();
        self.ids.replace(state.places.iter().map(|p| p.location.id.clone()).collect());
        for (index, place) in state.places.iter().enumerate() {
            let row = self.place_row(place, index as u32, l);
            self.list.append(&row);
            if Some(place.location.id.as_str()) == shown {
                self.list.select_row(Some(&row));
                if focused {
                    row.grab_focus();
                }
            }
        }
        if full {
            self.results.set_visible(false);
        }
        self.show_list();
    }

    fn place_row(self: &Rc<Self>, place: &Place, index: u32, l: Lang) -> gtk::ListBoxRow {
        let id = place.location.id.clone();
        let view = location_box(&place.location, (index == 0).then(|| l.t("Default")));
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(l.t("Remove"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "remove"])
            .build();
        let (client, id_) = (self.client.clone(), id.clone());
        remove.connect_clicked(move |_| client.remove(&id_));
        view.append(&remove);
        if let Some(warning) = place.warnings.first() {
            let image = gtk::Image::from_icon_name("dialog-warning-symbolic");
            image.add_css_class("warning-mark");
            image.add_css_class(&warning.class);
            image.set_tooltip_text(Some(&format!("{}, {}", warning.title, warning.period)));
            view.append(&image);
        }
        if let Some(panel) = &place.panel {
            let image = gtk::Image::from_icon_name(&panel.icon);
            let condition = place.weather.as_ref().map(|w| w.now_at(Utc::now()).condition);
            image.set_tooltip_text(condition.map(|c| c.describe(l)));
            view.append(&image);
            let temperature = text(&panel.temperature, &["numeric", "side-temperature"]);
            temperature.set_xalign(1.0);
            view.append(&temperature);
        }
        let row = gtk::ListBoxRow::builder().child(&view).css_classes(["location"]).build();

        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .content(&gdk::ContentProvider::for_value(&id.to_value()))
            .build();
        let row_ = row.downgrade();
        drag.connect_drag_begin(move |drag, _| {
            if let Some(row) = row_.upgrade() {
                drag.set_icon(Some(&gtk::WidgetPaintable::new(Some(&row))), 0, 0);
            }
        });
        row.add_controller(drag);
        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let client = self.client.clone();
        drop.connect_drop(move |_, value, _, _| {
            let Ok(dragged) = value.get::<String>() else {
                return false;
            };
            if dragged != id {
                client.move_to(&dragged, index);
            }
            true
        });
        row.add_controller(drop);
        row
    }
}
