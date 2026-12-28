//! Background service: downloads the weather and shares it over D-Bus.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use chrono::Utc;
use gio::prelude::*;
use glib::Variant;
use goweather::model::Location;
use goweather::store::Store;
use goweather::units::Prefs;
use goweather::{SERVICE_NAME, SERVICE_PATH, api, state};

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
}

impl Service {
    fn state(&self) -> Variant {
        let state = state::build(&self.store.borrow(), self.system, Utc::now());
        (serde_json::to_string(&state).expect("state is serializable"),).to_variant()
    }

    /// Emits one signal for all changes made in this main loop turn.
    fn changed(self: &Rc<Self>) {
        if self.announced.replace(true) {
            return;
        }
        let this = self.clone();
        glib::idle_add_local_once(move || {
            this.announced.set(false);
            let sent = this.connection.emit_signal(
                None,
                SERVICE_PATH,
                SERVICE_NAME,
                "StateChanged",
                Some(&this.state()),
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
                this.changed();
            });
        }
    }

    fn load_due(self: &Rc<Self>) {
        let due = self.store.borrow_mut().take_due(Utc::now());
        self.load(due);
    }

    fn call(self: &Rc<Self>, method: &str, args: &Variant) -> Result<Option<Variant>, String> {
        let bad = || "wrong arguments".to_string();
        match method {
            "GetState" => return Ok(Some(self.state())),
            "AddLocation" => {
                let (json,) = args.get::<(String,)>().ok_or_else(bad)?;
                let location: Location = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                self.store.borrow_mut().add(location.clone())?;
                self.load(vec![location]);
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
