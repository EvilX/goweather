use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use chrono::Utc;
use goweather::conditions::Condition;
use goweather::i18n::Lang;
use goweather::state::{Place, State, stale_note};
use goweather::{APP_ID, LOCATION_URI};
use gtk::{gio, glib};

use crate::client::Client;
use crate::forecast::{self, OpenDay, OpenNotices};
use crate::locations::Locations;
use crate::settings;
use crate::sky::{Sky, View};

pub struct Window {
    window: adw::ApplicationWindow,
    client: Rc<Client>,
    title: adw::WindowTitle,
    split: adw::OverlaySplitView,
    sky: Rc<Sky>,
    sidebar_button: gtk::ToggleButton,
    menu_button: gtk::MenuButton,
    map_button: gtk::Button,
    banner: adw::Banner,
    toasts: adw::ToastOverlay,
    scroller: gtk::ScrolledWindow,
    /// Location whose forecast is drawn and its strip of hours.
    hours: RefCell<Option<(String, gtk::ScrolledWindow)>>,
    /// Location on screen; empty means the default one.
    selected: RefCell<String>,
    open_day: OpenDay,
    open_notices: OpenNotices,
    locations: Rc<Locations>,
    /// The welcome page is shown.
    welcome: Cell<bool>,
    lang: Cell<Option<Lang>>,
}

impl Window {
    pub fn new(app: &adw::Application, client: &Rc<Client>) -> Rc<Window> {
        let title = adw::WindowTitle::new("GoWeather", "");
        let sidebar_button =
            gtk::ToggleButton::builder().icon_name("mark-location-symbolic").build();
        let menu_button =
            gtk::MenuButton::builder().icon_name("open-menu-symbolic").primary(true).build();
        let map_button = gtk::Button::builder()
            .icon_name("goweather-globe-symbolic")
            .action_name("win.map")
            .visible(false)
            .build();
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        header.pack_start(&sidebar_button);
        header.pack_end(&menu_button);
        header.pack_end(&map_button);
        let banner = adw::Banner::new("");
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&scroller));
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.add_top_bar(&banner);
        toolbar.set_content(Some(&toasts));
        let split = adw::OverlaySplitView::builder()
            .content(&toolbar)
            .min_sidebar_width(260.0)
            .max_sidebar_width(320.0)
            .sidebar_width_fraction(0.33)
            .build();
        let sky = Sky::new(&split, &toolbar);
        // The button is only needed while the sidebar does not fit next to the forecast.
        split.bind_property("collapsed", &sidebar_button, "visible").sync_create().build();
        split
            .bind_property("show-sidebar", &sidebar_button, "active")
            .sync_create()
            .bidirectional()
            .build();
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("GoWeather")
            .icon_name(APP_ID)
            .default_width(860)
            .default_height(800)
            .width_request(360)
            .height_request(320)
            .content(&sky.widget)
            .build();
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            700.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        window.add_breakpoint(narrow);
        sky.follow(&window);

        let this = Rc::new_cyclic(|weak: &std::rc::Weak<Window>| {
            let weak = weak.clone();
            let locations = Locations::new(client, move |id| {
                if let Some(this) = weak.upgrade() {
                    this.select(id);
                    if this.split.is_collapsed() {
                        this.split.set_show_sidebar(false);
                    }
                }
            });
            split.set_sidebar(Some(&locations.widget));
            Window {
                window,
                client: client.clone(),
                title,
                split,
                sky,
                sidebar_button,
                menu_button,
                map_button,
                banner,
                toasts,
                scroller,
                hours: RefCell::default(),
                selected: RefCell::default(),
                open_day: OpenDay::default(),
                open_notices: OpenNotices::default(),
                locations,
                welcome: Cell::new(false),
                lang: Cell::new(None),
            }
        });
        this.show_spinner();
        this.add_actions();
        let (changed, failed) = (Rc::downgrade(&this), Rc::downgrade(&this));
        client.connect(
            move |state| {
                if let Some(window) = changed.upgrade() {
                    window.render(state);
                }
            },
            move |message| {
                if let Some(window) = failed.upgrade() {
                    window.toasts.add_toast(adw::Toast::new(&glib::markup_escape_text(message)));
                }
            },
        );
        match client.state() {
            Some(state) => this.render(&state),
            None => client.request_state(),
        }
        this
    }

    fn add_actions(self: &Rc<Self>) {
        let action = |name: &str, run: fn(&Rc<Window>)| {
            let this = Rc::downgrade(self);
            gio::ActionEntry::builder(name)
                .activate(move |_: &adw::ApplicationWindow, _, _| {
                    if let Some(this) = this.upgrade() {
                        run(&this);
                    }
                })
                .build()
        };
        self.window.add_action_entries([
            action("locations", |w| {
                w.split.set_show_sidebar(true);
                w.locations.focus_search();
            }),
            action("refresh", Window::refresh),
            action("map", Window::open_map),
            action("preferences", |w| settings::show(&w.window, &w.client)),
            action("about", Window::show_about),
        ]);
    }

    fn refresh(self: &Rc<Self>) {
        if let Some(state) = self.client.state()
            && !state.places.is_empty()
            && state.is_fresh(Utc::now())
        {
            self.toasts.add_toast(adw::Toast::new(state.prefs.lang.t("The weather is up to date")));
            return;
        }
        self.client.refresh();
    }

    /// Opens the map around the location on screen in the browser.
    fn open_map(self: &Rc<Self>) {
        let Some(state) = self.client.state() else { return };
        let Some(place) = shown(&state, &self.selected.borrow()) else { return };
        let l = state.prefs.lang;
        let this = Rc::downgrade(self);
        gtk::UriLauncher::new(&place.location.map_url()).launch(
            Some(&self.window),
            gio::Cancellable::NONE,
            move |result| {
                if let Err(error) = result
                    && !error.matches(gtk::DialogError::Dismissed)
                    && let Some(this) = this.upgrade()
                {
                    this.toasts.add_toast(adw::Toast::new(l.t("Could not open the map")));
                }
            },
        );
    }

    pub fn present(&self) {
        self.window.present();
    }

    /// Switches to the location from a `goweather://location/<id>` address.
    pub fn open_uri(&self, uri: &str) {
        if let Some(id) = uri.strip_prefix(LOCATION_URI) {
            self.select(id.trim_end_matches('/'));
        }
    }

    fn select(&self, id: &str) {
        self.selected.replace(id.to_string());
        if let Some(state) = self.client.state() {
            self.render(&state);
        }
        self.scroller.vadjustment().set_value(0.0);
    }

    fn show_about(self: &Rc<Self>) {
        let l = self.lang.get().unwrap_or(Lang::En);
        let dialog = adw::AboutDialog::builder()
            .application_name("GoWeather")
            .application_icon(APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .developer_name("Leonid Nasedkin")
            .copyright("© 2026 Leonid Nasedkin")
            .comments(l.t("Weather of your locations in the GNOME top bar"))
            .website("https://evilx.github.io/goweather/")
            .license_type(gtk::License::Custom)
            .license(glib::markup_escape_text(&unwrapped(include_str!("../../../LICENSE"))))
            .build();
        dialog.add_link(l.t("Weather data by Open-Meteo.com"), "https://open-meteo.com/");
        dialog
            .add_link(l.t("Official warnings by EUMETNET – MeteoAlarm"), "https://meteoalarm.org/");
        dialog.present(Some(&self.window));
    }

    fn set_language(&self, l: Lang) {
        if self.lang.replace(Some(l)) == Some(l) {
            return;
        }
        self.sidebar_button.set_tooltip_text(Some(l.t("Locations")));
        self.menu_button.set_tooltip_text(Some(l.t("Main menu")));
        self.map_button.set_tooltip_text(Some(l.t("Weather map")));
        let menu = gio::Menu::new();
        menu.append(Some(l.t("Refresh")), Some("win.refresh"));
        menu.append(Some(l.t("Preferences")), Some("win.preferences"));
        menu.append(Some(l.t("About GoWeather")), Some("win.about"));
        self.menu_button.set_menu_model(Some(&menu));
    }

    fn show_spinner(&self) {
        let spinner = adw::Spinner::builder().width_request(48).height_request(48).build();
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        self.scroller.set_child(Some(&spinner));
    }

    /// The gradient of the window is seen where OpenGL does not work.
    fn set_sky(&self, view: Option<View>) {
        let sky = view.map(|v| v.condition.sky(v.is_day));
        for class in Condition::SKIES {
            if Some(class) != sky {
                self.window.remove_css_class(class);
            }
        }
        if let Some(sky) = sky {
            self.window.add_css_class(sky);
        }
        self.sky.show(view);
    }

    fn render(&self, state: &State) {
        self.set_language(state.prefs.lang);
        let selected = self.selected.borrow();
        let place = shown(state, &selected);
        self.map_button.set_visible(place.is_some());
        self.locations.render(state, place.map(|p| p.location.id.as_str()));
        // Without locations the first thing to do is to find one.
        if !self.welcome.replace(place.is_none()) && place.is_none() {
            self.split.set_show_sidebar(true);
        }
        match place {
            Some(place) => self.show_place(place, state),
            None => self.show_welcome(state.prefs.lang),
        }
    }

    fn show_place(&self, place: &Place, state: &State) {
        let l = state.prefs.lang;
        let same = self.hours.borrow().as_ref().is_some_and(|(id, _)| *id == place.location.id);
        if !same {
            self.open_day.set(None);
        }
        self.title.set_title(&place.location.name);
        self.title.set_subtitle(&place.location.area());
        self.window.set_title(Some(&place.location.name));
        let now = Utc::now();
        let Some(weather) = &place.weather else {
            self.banner.set_revealed(false);
            self.set_sky(None);
            if place.failed {
                let page = status(
                    "network-offline-symbolic",
                    l.t("No data"),
                    l.t("Could not load the weather. The next attempt is in a minute."),
                    l.t("Refresh"),
                    "win.refresh",
                );
                self.scroller.set_child(Some(&page));
            } else {
                self.show_spinner();
            }
            return;
        };
        let stale = stale_note(weather, &state.prefs, now, state.settings.update_interval());
        self.banner.set_revealed(stale.is_some());
        if let Some(text) = stale {
            self.banner.set_title(&text);
        }
        let current = weather.now_at(now);
        self.set_sky(Some(View {
            condition: current.condition,
            is_day: current.is_day,
            moon_phase: weather
                .today(weather.local_now(now))
                .and_then(|day| day.moon_phase)
                .unwrap_or(0.5),
            latitude: place.location.latitude,
        }));

        let (page, hours) =
            forecast::view(place, weather, &state.prefs, now, &self.open_day, &self.open_notices);
        let clamp = adw::Clamp::builder()
            .maximum_size(640)
            .margin_top(6)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .child(&page)
            .build();
        // An update keeps the place on the page, another location starts from the top.
        let position = if same { self.scroller.vadjustment().value() } else { 0.0 };
        self.scroller.set_child(Some(&clamp));
        let id = place.location.id.clone();
        let strip = hours.hadjustment();
        let previous = self.hours.replace(Some((id.clone(), hours)));
        let strip_position = previous
            .filter(|(shown, _)| *shown == id)
            .map_or(0.0, |(_, h)| h.hadjustment().value());
        let adjustment = self.scroller.vadjustment();
        glib::idle_add_local_once(move || {
            adjustment.set_value(position);
            strip.set_value(strip_position);
        });
    }

    fn show_welcome(&self, l: Lang) {
        self.title.set_title("GoWeather");
        self.title.set_subtitle("");
        self.window.set_title(Some("GoWeather"));
        self.banner.set_revealed(false);
        self.set_sky(None);
        let page = status(
            "weather-few-clouds-symbolic",
            l.t("No locations yet"),
            l.t("Add a location to see its weather here and in the top bar."),
            l.t("Add a location"),
            "win.locations",
        );
        self.scroller.set_child(Some(&page));
    }
}

/// The selected location, or the default one.
fn shown<'a>(state: &'a State, selected: &str) -> Option<&'a Place> {
    state.places.iter().find(|p| p.location.id == selected).or(state.places.first())
}

fn status(icon: &str, title: &str, text: &str, button: &str, action: &str) -> adw::StatusPage {
    let button = gtk::Button::builder()
        .label(button)
        .action_name(action)
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    adw::StatusPage::builder().icon_name(icon).title(title).description(text).child(&button).build()
}

/// Joins the lines of each paragraph, for the text to wrap at the width of the dialog.
/// The heading keeps its lines.
fn unwrapped(text: &str) -> String {
    let (heading, body) = text.split_once("\n\n").unwrap_or(("", text));
    let lines = |part: &str, separator| {
        part.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(separator)
    };
    let mut paragraphs = vec![lines(heading, "\n")];
    paragraphs.extend(body.split("\n\n").map(|p| lines(p, " ")).filter(|p| !p.is_empty()));
    paragraphs.join("\n\n")
}
