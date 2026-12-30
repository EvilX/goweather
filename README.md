# <img src="data/icons/scalable/apps/io.github.evilx.GoWeather.svg" width="48" height="48" align="center" alt=""> GoWeather

[Русский](README.ru.md) | **English**

[![Latest release](https://img.shields.io/github/v/release/EvilX/goweather)](https://github.com/EvilX/goweather/releases/latest)
[![Sponsor](https://img.shields.io/github/sponsors/EvilX?label=Sponsor&logo=GitHub)](https://github.com/sponsors/EvilX)

Weather of your locations in the GNOME top bar.

- The top bar shows the temperature in your default location. Its menu lists up to 12 locations, with
  a forecast for 5 hours for the default one.
- A click on a location opens a window with the weather now, the next 24 hours, 14 days, the times of
  the sun and the moon and the phase of the moon. A click on a day unfolds its details.
- Official warnings about dangerous weather in Europe, with a notification, and hints from the
  forecast everywhere.
- The background of the window shows the weather. It moves while the window is active, unless
  animations are turned off in the system or there is no graphics acceleration. Without OpenGL there
  is a plain gradient.

## Install

Needs GNOME 50 or 51. New versions arrive with regular system updates.

Fedora 45 (x86_64 and aarch64):

```sh
sudo dnf config-manager addrepo --from-repofile=https://evilx.github.io/goweather/goweather.repo
sudo dnf install goweather
```

Ubuntu 26.04 (amd64 and arm64):

```sh
sudo install -d /etc/apt/keyrings
curl -fsSL https://evilx.github.io/goweather/key.gpg | sudo tee /etc/apt/keyrings/goweather.gpg > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/goweather.gpg] https://evilx.github.io/goweather/deb $(. /etc/os-release && echo $VERSION_CODENAME) main" \
  | sudo tee /etc/apt/sources.list.d/goweather.list
sudo apt update && sudo apt install goweather
```

The packages are also in the [latest release](https://github.com/EvilX/goweather/releases/latest).

The packages put the GoWeather extension into the system folder, `/usr/share/gnome-shell/extensions`,
so it is available to all users. Each of them logs out and back in, and turns it on in the
Extensions app or with a command:

```sh
gnome-extensions enable goweather@leonid.nasedkin
```

If you installed GoWeather with `./install.sh` before, run `./uninstall.sh` first: the copy in your
home folder takes precedence over the package.

## Locations

The sidebar of the window lists your locations. In a narrow window, the button on the left of the
header opens it. Type a name to find and add a location, and drag locations to reorder them. The
first one is the default, shown in the top bar.

The button at the top of the sidebar finds where you are through the system location service
(GeoClue). It works only when pressed, and GNOME may ask for permission. The coordinates are rounded
to about a kilometre and sent to [Nominatim](https://nominatim.openstreetmap.org/) to get the name of
the place. The forecast of every location is requested from Open-Meteo by its coordinates.

The weather is updated every 30 minutes and after sleep, one location a minute. **Refresh** in the
menu updates all at once, except those loaded without errors less than a minute ago. Without a network, GoWeather keeps showing
the last data and says when they were received.

The globe button in the header opens the precipitation around the location on
[maps.open-meteo.com](https://maps.open-meteo.com/) in the browser. Wind and other layers can be chosen
there. The address of the page contains the coordinates of the location.

## Warnings

In Europe, GoWeather shows the official warnings of the national weather services, collected by
[MeteoAlarm](https://meteoalarm.org/): a strip of the level's colour (yellow, orange or red) over the
forecast, and a mark in the sidebar and in the top bar. A click on the strip unfolds the text of the
weather service, in your language or English if there is one. A new warning brings one notification, and
another one only if its level rises.

- The [feeds](https://feeds.meteoalarm.org/) of the countries of your locations are checked every 5
  minutes. MeteoAlarm covers 39 countries, Israel and Ukraine among them, but not Russia or Turkey.
- To tell which area a location is in, the service finds out its country from Open-Meteo or Nominatim
  and downloads the [borders of the areas](https://gitlab.com/meteoalarm-pm-group/documents) once
  (31 MB, not over a metered connection).
- The borders have no areas on land for Latvia, Luxembourg and Switzerland, so warnings there may be
  missing.

Time delays between GoWeather and [www.meteoalarm.org](https://meteoalarm.org/) are possible. For the
most up-to-date information, please refer to that site.

Everywhere in the world, GoWeather also gives hints from the forecast for the next 24 hours: gusts
from 17 m/s, 30 mm of rain, 10 cm of snow, thunderstorms, freezing rain, heat from 35 °C and frost
from −25 °C. These are not official warnings, so they have no colour and no notifications.

## Settings

Units and language follow the system. To choose °C or °F, m/s, km/h or mph, English, Russian or Greek, open
**Preferences** in the menu of the window. The weather can be updated every 15 minutes, 30 minutes or
hour there, too.

Locations and settings are stored in `~/.config/goweather/config.json`:

```json
{
  "locations": [
    {
      "id": "2950159",
      "name": "Berlin",
      "region": "State of Berlin",
      "country": "Germany",
      "latitude": 52.52437,
      "longitude": 13.41053
    }
  ],
  "settings": {
    "temperature": "celsius",
    "wind": "ms",
    "lang": "en",
    "update_minutes": 30
  }
}
```

`null` instead of a unit or language means "as in the system". The file is read when the service
starts.

## How it works

- `goweatherd` downloads the forecasts and shares them over D-Bus, which also starts it.
- `goweather` is the window. `goweather goweather://location/<id>` opens a location.
- The GNOME Shell extension draws the top bar menu. It does not use the network.

## Build from source

Needs Rust 1.92 or newer, GTK 4.20+ and libadwaita 1.8+ with their development packages:
`gtk4-devel libadwaita-devel` on Fedora, `libgtk-4-dev libadwaita-1-dev` on Ubuntu. The packages
also need `rpm-build desktop-file-utils appstream` on Fedora and `build-essential pkg-config
dpkg-dev desktop-file-utils appstream` on Ubuntu.

```sh
./install.sh              # builds and installs into ~/.local
./uninstall.sh            # removes it and keeps your locations and settings
./packaging/build-rpm.sh  # RPM in target/rpmbuild/RPMS
./packaging/build-deb.sh  # deb in target/deb, for the Ubuntu it runs on
```

`cargo test` runs the tests. Texts are written in English in the code, and the translations are in
`src/ru.rs` and `src/el.rs`; a test fails if a translation is missing.

For a new version, change it in `Cargo.toml` and `packaging/goweather.spec`, and add it to the spec's
`%changelog` and to `data/io.github.evilx.GoWeather.metainfo.xml`. A `v*` tag publishes the
release and the dnf and apt repositories.

## License

Copyright 2026 Leonid Nasedkin.

Licensed under [Apache 2.0](LICENSE).

Weather data by [Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0). Official warnings: EUMETNET –
[MeteoAlarm](https://meteoalarm.org/) ([terms](https://meteoalarm.org/en/live/page/terms-and-conditions),
equivalent to CC BY 4.0 with additional requirements). Names of the places found by
the location service © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors. The drizzle and sleet icons
contain the cloud from the [Adwaita icon theme](https://gitlab.gnome.org/GNOME/adwaita-icon-theme)
(CC BY-SA 3.0 or LGPL 3).
