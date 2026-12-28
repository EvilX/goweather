//! Connection to the background service.

use std::cell::RefCell;
use std::rc::Rc;

use glib::Variant;
use goweather::model::{Location, Settings};
use goweather::state::State;
use goweather::{SERVICE_NAME, SERVICE_PATH};
use gtk::prelude::*;
use gtk::{gio, glib};

type Listener = Box<dyn Fn(&State)>;

type ErrorHandler = Box<dyn Fn(&str)>;

pub struct Client {
    proxy: gio::DBusProxy,
    state: RefCell<Option<Rc<State>>>,
    listener: RefCell<Option<Listener>>,
    on_error: RefCell<Option<ErrorHandler>>,
}

impl Client {
    pub fn new() -> Result<Rc<Client>, glib::Error> {
        let proxy = gio::DBusProxy::for_bus_sync(
            gio::BusType::Session,
            gio::DBusProxyFlags::NONE,
            None,
            SERVICE_NAME,
            SERVICE_PATH,
            SERVICE_NAME,
            gio::Cancellable::NONE,
        )?;
        let client = Rc::new(Client {
            proxy,
            state: RefCell::default(),
            listener: RefCell::default(),
            on_error: RefCell::default(),
        });
        let weak = Rc::downgrade(&client);
        client.proxy.connect_local("g-signal", false, move |values| {
            let name = values[2].get::<String>().ok()?;
            let args = values[3].get::<Variant>().ok()?;
            if name == "StateChanged"
                && let Some(client) = weak.upgrade()
            {
                client.receive(&args);
            }
            None
        });
        // The service may restart, for example after an update.
        let weak = Rc::downgrade(&client);
        client.proxy.connect_notify_local(Some("g-name-owner"), move |proxy, _| {
            if proxy.name_owner().is_some()
                && let Some(client) = weak.upgrade()
            {
                client.request_state();
            }
        });
        Ok(client)
    }

    pub fn connect(&self, changed: impl Fn(&State) + 'static, error: impl Fn(&str) + 'static) {
        self.listener.replace(Some(Box::new(changed)));
        self.on_error.replace(Some(Box::new(error)));
    }

    pub fn state(&self) -> Option<Rc<State>> {
        self.state.borrow().clone()
    }

    fn receive(&self, args: &Variant) {
        let state = args
            .get::<(String,)>()
            .ok_or_else(|| "unexpected type".to_string())
            .and_then(|(json,)| serde_json::from_str(&json).map_err(|e| e.to_string()));
        match state {
            Ok(state) => {
                let state: Rc<State> = Rc::new(state);
                self.state.replace(Some(state.clone()));
                if let Some(listener) = &*self.listener.borrow() {
                    listener(&state);
                }
            }
            Err(e) => self.fail(&format!("bad reply from the service: {e}")),
        }
    }

    fn fail(&self, message: &str) {
        eprintln!("{message}");
        if let Some(on_error) = &*self.on_error.borrow() {
            on_error(message);
        }
    }

    fn call(self: &Rc<Self>, method: &'static str, args: Option<Variant>) {
        let client = self.clone();
        glib::spawn_future_local(async move {
            let reply = client
                .proxy
                .call_future(method, args.as_ref(), gio::DBusCallFlags::NONE, -1)
                .await;
            match reply {
                Ok(value) if method == "GetState" => client.receive(&value),
                Ok(_) => {}
                Err(e) => client.fail(e.message()),
            }
        });
    }

    pub fn request_state(self: &Rc<Self>) {
        self.call("GetState", None);
    }

    pub fn refresh(self: &Rc<Self>) {
        self.call("Refresh", None);
    }

    pub fn add(self: &Rc<Self>, location: &Location) {
        let json = serde_json::to_string(location).expect("location is serializable");
        self.call("AddLocation", Some((json,).to_variant()));
    }

    pub fn remove(self: &Rc<Self>, id: &str) {
        self.call("RemoveLocation", Some((id,).to_variant()));
    }

    pub fn move_to(self: &Rc<Self>, id: &str, index: u32) {
        self.call("MoveLocation", Some((id, index).to_variant()));
    }

    pub fn set_settings(self: &Rc<Self>, settings: &Settings) {
        let json = serde_json::to_string(settings).expect("settings are serializable");
        self.call("SetSettings", Some((json,).to_variant()));
    }
}
