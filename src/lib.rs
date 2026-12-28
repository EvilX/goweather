pub mod api;
pub mod conditions;
pub mod el;
pub mod hints;
pub mod i18n;
pub mod meteoalarm;
pub mod model;
pub mod regions;
pub mod ru;
pub mod state;
pub mod store;
pub mod summary;
pub mod units;
pub mod warnings;

pub const APP_ID: &str = "io.github.evilx.GoWeather";
pub const SERVICE_NAME: &str = "io.github.evilx.GoWeather.Service";
pub const SERVICE_PATH: &str = "/io/github/evilx/GoWeather/Service";
/// The window opens on a location through `goweather://location/<id>`.
pub const LOCATION_URI: &str = "goweather://location/";
