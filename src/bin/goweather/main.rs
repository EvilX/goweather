mod client;
mod forecast;
mod geolocate;
mod locations;
mod moon;
mod settings;
mod sky;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use goweather::APP_ID;
use gtk::{gio, glib};

use client::Client;
use window::Window;

fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{} {}", env!("CARGO_BIN_NAME"), env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    gio::resources_register_include!("goweather.gresource").expect("resources are built in");
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.set_accels_for_action("win.refresh", &["<Ctrl>r", "F5"]);
    app.set_accels_for_action("win.preferences", &["<Ctrl>comma"]);
    app.set_accels_for_action("window.close", &["<Ctrl>w", "<Ctrl>q"]);

    // The one window, created on first use.
    let window: Rc<RefCell<Option<Rc<Window>>>> = Rc::default();
    let get = move |app: &adw::Application| -> Option<Rc<Window>> {
        if window.borrow().is_none() {
            match Client::new() {
                Ok(client) => {
                    window.replace(Some(Window::new(app, &client)));
                }
                Err(e) => eprintln!("cannot connect to D-Bus: {e}"),
            }
        }
        window.borrow().clone()
    };
    let get_ = get.clone();
    app.connect_activate(move |app| {
        if let Some(window) = get_(app) {
            window.present();
        }
    });
    app.connect_open(move |app, files, _| {
        if let Some(window) = get(app) {
            if let Some(file) = files.first() {
                window.open_uri(&file.uri());
            }
            window.present();
        }
    });
    app.run()
}
