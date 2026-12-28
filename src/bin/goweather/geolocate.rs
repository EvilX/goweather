//! One-time request to the system location service, GeoClue.

use std::time::Duration;

use goweather::APP_ID;
use gtk::glib::Variant;
use gtk::prelude::*;
use gtk::{gio, glib};

const SERVICE: &str = "org.freedesktop.GeoClue2";
const MANAGER: &str = "org.freedesktop.GeoClue2.Manager";
const CLIENT: &str = "org.freedesktop.GeoClue2.Client";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// GCLUE_ACCURACY_LEVEL_NEIGHBORHOOD: enough for weather.
const ACCURACY: u32 = 5;
const TIMEOUT: Duration = Duration::from_secs(30);
/// GeoClue answers the first request at once, unless it waits for a desktop that is not
/// connected to it. The question to the user comes later, so it is not cut short.
const FIRST_ANSWER: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub enum Failure {
    /// Turned off in the system settings or refused by the user.
    Denied,
    /// The service is stuck: it does not even start to look.
    NotResponding,
    Unavailable(String),
}

impl From<glib::Error> for Failure {
    fn from(error: glib::Error) -> Failure {
        if error.matches(gio::DBusError::AccessDenied) {
            Failure::Denied
        } else {
            Failure::Unavailable(error.to_string())
        }
    }
}

/// Stops the client even when the request is dropped on timeout.
struct Client {
    bus: gio::DBusConnection,
    path: String,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.bus.call(
            Some(SERVICE),
            &self.path,
            CLIENT,
            "Stop",
            None,
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            -1,
            gio::Cancellable::NONE,
            |_| {},
        );
    }
}

async fn call(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<Variant>,
) -> Result<Variant, glib::Error> {
    let flags = gio::DBusCallFlags::NONE;
    let timeout = TIMEOUT.as_millis() as i32;
    bus.call_future(Some(SERVICE), path, interface, method, args.as_ref(), None, flags, timeout)
        .await
}

async fn property(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    name: &str,
) -> Result<Variant, Failure> {
    let reply = call(bus, path, PROPERTIES, "Get", Some((interface, name).to_variant())).await?;
    reply
        .try_child_value(0)
        .and_then(|v| v.as_variant())
        .ok_or_else(|| Failure::Unavailable(format!("no value of {name}")))
}

async fn request() -> Result<(f64, f64), Failure> {
    let bus = gio::bus_get_future(gio::BusType::System).await?;
    let first = call(&bus, "/org/freedesktop/GeoClue2/Manager", MANAGER, "GetClient", None);
    let reply = glib::future_with_timeout(FIRST_ANSWER, first)
        .await
        .map_err(|_| Failure::NotResponding)??;
    let path = reply
        .try_child_value(0)
        .and_then(|v| v.str().map(str::to_string))
        .ok_or_else(|| Failure::Unavailable("no client".into()))?;
    let client = Client { bus: bus.clone(), path };
    for (name, value) in
        [("DesktopId", APP_ID.to_variant()), ("RequestedAccuracyLevel", ACCURACY.to_variant())]
    {
        call(&bus, &client.path, PROPERTIES, "Set", Some((CLIENT, name, value).to_variant()))
            .await?;
    }
    call(&bus, &client.path, CLIENT, "Start", None).await?;
    loop {
        let location = property(&bus, &client.path, CLIENT, "Location").await?;
        // "/" until the first fix.
        if let Some(path) = location.str().filter(|p| *p != "/") {
            let interface = "org.freedesktop.GeoClue2.Location";
            let latitude = property(&bus, path, interface, "Latitude").await?.get::<f64>();
            let longitude = property(&bus, path, interface, "Longitude").await?.get::<f64>();
            return latitude
                .zip(longitude)
                .ok_or_else(|| Failure::Unavailable("no coordinates".into()));
        }
        glib::timeout_future(POLL).await;
    }
}

/// Latitude and longitude of the computer.
pub async fn locate() -> Result<(f64, f64), Failure> {
    glib::future_with_timeout(TIMEOUT, request())
        .await
        .unwrap_or_else(|_| Err(Failure::Unavailable("timed out".into())))
}
