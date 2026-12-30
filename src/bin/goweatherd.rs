//! Background service: downloads the weather and shares it over D-Bus.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use chrono::Utc;
use gio::prelude::*;
use glib::Variant;
use goweather::meteoalarm::{self, Feed};
use goweather::model::Location;
use goweather::regions::{self, Area};
use goweather::state::{Place, State};
use goweather::store::Store;
use goweather::units::Prefs;
use goweather::{APP_ID, LOCATION_URI, SERVICE_NAME, SERVICE_PATH, api, state};

const INTERFACE: &str = r#"
<node>
  <interface name="io.github.evilx.GoWeather.Service">
    <method name="GetState"><arg type="s" direction="out" name="state"/></method>
    <method name="AddLocation"><arg type="s" direction="in" name="location"/></method>
    <method name="RemoveLocation"><arg type="s" direction="in" name="id"/></method>
    <method name="MoveLocation">
      <arg type="s" direction="in" name="id"/>
      <arg type="u" direction="in" name="index"/>
    </method>
    <method name="SetSettings"><arg type="s" direction="in" name="settings"/></method>
    <method name="Refresh"/>
    <signal name="StateChanged"><arg type="s" name="state"/></signal>
  </interface>
</node>"#;

struct Service {
    connection: gio::DBusConnection,
    store: RefCell<Store>,
    system: Prefs,
    loading: RefCell<HashSet<String>>,
    announced: Cell<bool>,
    /// Warnings of each country.
    feeds: RefCell<HashMap<String, Feed>>,
    /// Something about the areas is being downloaded.
    searching: Cell<bool>,
    /// Warnings, hints and the hours of the menu in the last state sent, to notice that
    /// some are over.
    shown: RefCell<Vec<String>>,
    /// Ids of the notifications and of their locations.
    notifications: RefCell<HashMap<u32, String>>,
    /// Lets the window opened from a notification take the focus.
    token: RefCell<Option<String>>,
}

/// Everything that depends on the time and is not updated with the weather.
fn time_dependent(places: &[Place]) -> Vec<String> {
    // The menu shows the hours of the default location only.
    let panel = places.first().and_then(|p| p.panel.as_ref());
    let hours = panel
        .into_iter()
        .flat_map(|p| p.hours.iter().map(|h| h.time.clone()));
    places
        .iter()
        .flat_map(|p| {
            let warnings =
                p.warnings.iter().map(|w| format!("{} {} {}", p.location.id, w.id, w.period));
            warnings.chain(p.hints.iter().map(|h| format!("{} {h}", p.location.id)))
        })
        .chain(hours)
        .collect()
}

impl Service {
    fn build(&self) -> State {
        state::build(&self.store.borrow(), self.system, Utc::now())
    }

    fn message(state: &State) -> Variant {
        (serde_json::to_string(state).expect("state is serializable"),).to_variant()
    }

    /// Emits one signal for all changes made in this main loop turn.
    fn changed(self: &Rc<Self>) {
        if self.announced.replace(true) {
            return;
        }
        let this = self.clone();
        glib::idle_add_local_once(move || {
            this.announced.set(false);
            let state = this.build();
            this.shown.replace(time_dependent(&state.places));
            let sent = this.connection.emit_signal(
                None,
                SERVICE_PATH,
                SERVICE_NAME,
                "StateChanged",
                Some(&Service::message(&state)),
            );
            if let Err(e) = sent {
                eprintln!("cannot send the state: {e}");
            }
        });
    }

    fn load(self: &Rc<Self>, locations: Vec<Location>) {
        for location in locations {
            if !self.loading.borrow_mut().insert(location.id.clone()) {
                continue;
            }
            let this = self.clone();
            glib::spawn_future_local(async move {
                let id = location.id.clone();
                let result = gio::spawn_blocking(move || api::fetch(&location))
                    .await
                    .unwrap_or_else(|_| Err("download crashed".into()));
                if let Err(e) = &result {
                    eprintln!("cannot load the weather for {id}: {e}");
                }
                this.loading.borrow_mut().remove(&id);
                this.store.borrow_mut().apply_result(&id, result);
                this.notify();
                this.changed();
            });
        }
    }

    fn load_due(self: &Rc<Self>) {
        let due = self.store.borrow_mut().take_due(Utc::now());
        self.load(due);
        self.find_areas();
        self.load_warnings();
        if time_dependent(&self.build().places) != *self.shown.borrow() {
            self.changed();
        }
    }

    /// Finds the country and the warning area of new locations.
    fn find_areas(self: &Rc<Self>) {
        let (unknown, no_codes) = {
            let store = self.store.borrow();
            let locations = store.locations().iter();
            let unknown: Vec<Location> =
                locations.clone().filter(|l| store.area(&l.id).is_none()).cloned().collect();
            let no_codes: Vec<(String, (String, regions::Point))> = locations
                .filter_map(|l| {
                    let area = store.area(&l.id)?;
                    let wanted = area.codes.is_none() && regions::has_borders(&area.country);
                    wanted
                        .then(|| (l.id.clone(), (area.country.clone(), (l.longitude, l.latitude))))
                })
                .collect();
            (unknown, no_codes)
        };
        // The file is large: it waits for a connection that is not paid by traffic.
        let no_codes =
            if gio::NetworkMonitor::default().is_network_metered() { Vec::new() } else { no_codes };
        if unknown.is_empty() && no_codes.is_empty() || self.searching.replace(true) {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || -> Result<Vec<(String, Area)>, String> {
                if !unknown.is_empty() {
                    let area = |l: &Location| {
                        Ok((l.id.clone(), Area { country: api::country(l)?, codes: None }))
                    };
                    return unknown.iter().map(area).collect();
                }
                let (ids, places): (Vec<_>, Vec<_>) = no_codes.into_iter().unzip();
                let codes = meteoalarm::find_areas(&places)?;
                let areas = places.into_iter().zip(codes);
                let areas = areas.map(|((country, _), c)| Area { country, codes: Some(c) });
                Ok(ids.into_iter().zip(areas).collect())
            })
            .await
            .unwrap_or_else(|_| Err("search crashed".into()));
            this.searching.set(false);
            match found {
                Ok(areas) => {
                    for (id, area) in areas {
                        // The feed may already be here, look into it again.
                        this.feeds.borrow_mut().remove(&area.country);
                        this.store.borrow_mut().set_area(&id, area);
                    }
                    this.find_areas();
                    this.load_warnings();
                }
                // The next minute tries again.
                Err(e) => eprintln!("cannot find the warning areas: {e}"),
            }
        });
    }

    fn load_warnings(self: &Rc<Self>) {
        let now = Utc::now();
        for (country, places) in self.store.borrow().watched() {
            let mut feed = {
                let mut feeds = self.feeds.borrow_mut();
                let feed = feeds.entry(country.clone()).or_default();
                if !feed.is_due(now) {
                    continue;
                }
                feed.tried = Some(now);
                feed.clone()
            };
            let this = self.clone();
            glib::spawn_future_local(async move {
                let country_ = country.clone();
                let result = gio::spawn_blocking(move || {
                    let found = meteoalarm::update(&country_, &mut feed, &places, now)?;
                    Ok((feed, found))
                })
                .await
                .unwrap_or_else(|_| Err("download crashed".to_string()));
                match result {
                    Ok((feed, found)) => {
                        // Forgotten meanwhile means that an area was found, so another
                        // download follows.
                        if let Some(current) = this.feeds.borrow_mut().get_mut(&country)
                            && current.tried == feed.tried
                        {
                            *current = feed;
                        }
                        this.store.borrow_mut().set_warnings(found);
                        this.notify();
                        this.changed();
                    }
                    Err(e) => eprintln!("cannot load the warnings for {country}: {e}"),
                }
            });
        }
    }

    /// Tells about new official warnings.
    fn notify(self: &Rc<Self>) {
        let now = Utc::now();
        let new = self.store.borrow_mut().take_notifications(now);
        for (location, warnings) in new {
            let (title, body, urgent) = {
                let store = self.store.borrow();
                let lang = store.settings().resolve(self.system).lang;
                let offset = store.weather(&location.id).map_or(0, |w| w.utc_offset);
                let line = |w: &goweather::warnings::Warning| {
                    format!("{}, {}", w.title(lang), w.period(lang, offset, now))
                };
                let body = warnings.iter().map(line).collect::<Vec<_>>().join("\n");
                let urgent = warnings.iter().any(|w| w.level == goweather::warnings::Level::Red);
                (location.name.clone(), body, urgent)
            };
            let hints = glib::VariantDict::new(None);
            hints.insert("desktop-entry", APP_ID);
            // A critical one stays on the screen until it is closed.
            hints.insert("urgency", if urgent { 2u8 } else { 1u8 });
            let arguments = glib::Variant::tuple_from_iter([
                "GoWeather".to_variant(),
                0u32.to_variant(),
                "dialog-warning-symbolic".to_variant(),
                title.to_variant(),
                body.to_variant(),
                ["default", ""].to_variant(),
                hints.end(),
                (-1i32).to_variant(),
            ]);
            let this = self.clone();
            let call = self.connection.call_future(
                Some(NOTIFICATIONS),
                NOTIFICATIONS_PATH,
                NOTIFICATIONS,
                "Notify",
                Some(&arguments),
                None,
                gio::DBusCallFlags::NONE,
                -1,
            );
            glib::spawn_future_local(async move {
                match call.await {
                    Ok(reply) => {
                        if let Some((id,)) = reply.get::<(u32,)>() {
                            this.notifications.borrow_mut().insert(id, location.id);
                        }
                    }
                    Err(e) => {
                        eprintln!("cannot show a notification: {e}");
                        this.store.borrow_mut().forget_notifications(&location.id);
                    }
                }
            });
        }
    }

    fn notification_signal(&self, name: &str, arguments: &Variant) {
        match name {
            "ActivationToken" => {
                self.token.replace(arguments.get::<(u32, String)>().map(|(_, token)| token));
            }
            "ActionInvoked" => {
                let Some((id, _)) = arguments.get::<(u32, String)>() else { return };
                let location = self.notifications.borrow_mut().remove(&id);
                if let Some(location) = location {
                    open_window(&location, self.token.take());
                }
            }
            "NotificationClosed" => {
                if let Some((id, _)) = arguments.get::<(u32, u32)>() {
                    self.notifications.borrow_mut().remove(&id);
                }
            }
            _ => {}
        }
    }

    fn call(self: &Rc<Self>, method: &str, args: &Variant) -> Result<Option<Variant>, String> {
        let bad = || "wrong arguments".to_string();
        match method {
            "GetState" => return Ok(Some(Service::message(&self.build()))),
            "AddLocation" => {
                let (json,) = args.get::<(String,)>().ok_or_else(bad)?;
                let location: Location = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                self.store.borrow_mut().add(location.clone())?;
                self.load(vec![location]);
                self.find_areas();
            }
            "RemoveLocation" => {
                let (id,) = args.get::<(String,)>().ok_or_else(bad)?;
                self.store.borrow_mut().remove(&id);
            }
            "MoveLocation" => {
                let (id, index) = args.get::<(String, u32)>().ok_or_else(bad)?;
                self.store.borrow_mut().move_to(&id, index as usize);
            }
            "SetSettings" => {
                let (json,) = args.get::<(String,)>().ok_or_else(bad)?;
                let settings = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                self.store.borrow_mut().set_settings(settings);
            }
            "Refresh" => {
                let old = self.store.borrow().refreshable(Utc::now());
                self.load(old);
                return Ok(None);
            }
            _ => return Err(format!("unknown method {method}")),
        }
        self.changed();
        Ok(None)
    }
}

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";

/// The window gets a scope of its own: otherwise systemd would close it with the service.
fn open_window(location: &str, token: Option<String>) {
    let program = std::env::current_exe().map(|p| p.with_file_name("goweather"));
    let program = program.unwrap_or_else(|_| "goweather".into());
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
    if let Some(token) = token {
        launcher.setenv("XDG_ACTIVATION_TOKEN", token, true);
    }
    let direct = launcher.clone();
    let uri = format!("{LOCATION_URI}{location}");
    let arguments: [&std::ffi::OsStr; 8] = [
        "systemd-run".as_ref(),
        "--user".as_ref(),
        "--scope".as_ref(),
        "--quiet".as_ref(),
        "--collect".as_ref(),
        "--".as_ref(),
        program.as_os_str(),
        uri.as_ref(),
    ];
    let scope = launcher.spawn(&arguments);
    glib::spawn_future_local(async move {
        let opened = match scope {
            Ok(process) => process.wait_check_future().await,
            Err(e) => Err(e),
        };
        // There may be no systemd in the session.
        if opened.is_err()
            && let Err(e) = direct.spawn(&[program.as_os_str(), uri.as_ref()])
        {
            eprintln!("cannot open the window: {e}");
        }
    });
}

/// `gio::bus_own_name_on_connection` panics when the bus goes away at logout, so the
/// name is requested directly. GIO ends the process when the session bus closes.
fn own_name(connection: &gio::DBusConnection) -> Result<bool, glib::Error> {
    const DO_NOT_QUEUE: u32 = 4;
    const PRIMARY_OWNER: u32 = 1;
    let reply = connection.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(SERVICE_NAME, DO_NOT_QUEUE).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
    )?;
    Ok(reply.get::<(u32,)>() == Some((PRIMARY_OWNER,)))
}

fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{} {}", env!("CARGO_BIN_NAME"), env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    let connection = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("no session bus: {e}");
            return glib::ExitCode::FAILURE;
        }
    };
    let service = Rc::new(Service {
        store: RefCell::new(Store::load(
            &glib::user_config_dir().join("goweather"),
            &glib::user_cache_dir().join("goweather"),
        )),
        system: Prefs::from_system(),
        loading: RefCell::default(),
        announced: Cell::new(false),
        feeds: RefCell::default(),
        searching: Cell::new(false),
        shown: RefCell::default(),
        notifications: RefCell::default(),
        token: RefCell::default(),
        connection: connection.clone(),
    });

    let node = gio::DBusNodeInfo::for_xml(INTERFACE).expect("valid interface");
    let interface = node.lookup_interface(SERVICE_NAME).expect("interface is declared");
    let this = service.clone();
    connection
        .register_object(SERVICE_PATH, &interface)
        .method_call(move |_, _, _, _, method, args, invocation| match this.call(method, &args) {
            Ok(value) => invocation.return_value(value.as_ref()),
            Err(e) => invocation.return_dbus_error("io.github.evilx.GoWeather.Error", &e),
        })
        .build()
        .expect("object path is free");

    match own_name(&connection) {
        Ok(true) => {}
        Ok(false) => return glib::ExitCode::SUCCESS, // another copy is already running
        Err(e) => {
            eprintln!("cannot take the name {SERVICE_NAME}: {e}");
            return glib::ExitCode::FAILURE;
        }
    }

    let this = service.clone();
    let _notifications = connection.subscribe_to_signal(
        Some(NOTIFICATIONS),
        Some(NOTIFICATIONS),
        None,
        Some(NOTIFICATIONS_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| this.notification_signal(signal.signal_name, signal.parameters),
    );

    service.load_due();
    // Ages are compared by wall clock, so a tick after sleep notices old data.
    let this = service.clone();
    glib::timeout_add_seconds_local(60, move || {
        this.load_due();
        glib::ControlFlow::Continue
    });
    let this = service.clone();
    gio::NetworkMonitor::default().connect_network_changed(move |_, available| {
        if available {
            this.load_due();
        }
    });
    let system_bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok();
    let this = service.clone();
    let _sleep = system_bus.as_ref().map(|bus| {
        bus.subscribe_to_signal(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                if signal.parameters.get::<(bool,)>() == Some((false,)) {
                    // Give the network a moment to come back.
                    let this = this.clone();
                    glib::timeout_add_local_once(Duration::from_secs(5), move || this.load_due());
                }
            },
        )
    });
    glib::MainLoop::new(None, false).run();
    glib::ExitCode::SUCCESS
}
