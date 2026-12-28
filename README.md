# <img src="data/icons/scalable/apps/io.github.evilx.GoWeather.svg" width="48" height="48" align="center" alt=""> GoWeather

[Русский](README.ru.md) | **English**

Weather of your locations in the GNOME top bar.

- The top bar shows the temperature in your default location, and its menu lists up to 12 of them.
- A click on a location opens a window with the weather now, the next 24 hours, 10 days, the times of
  the sun and the moon and the phase of the moon. A click on a day unfolds its details.
- The background of the window shows the weather. It moves while the window is active, unless
  animations are turned off in the system or there is no graphics acceleration. Without OpenGL there
  is a plain gradient.

## Install

Needs GNOME 50 or 51: Fedora 45 or Ubuntu 26.04. Build the package as described
[below](#build-from-source), then install it.

Fedora:

```sh
sudo dnf install ./target/rpmbuild/RPMS/*/goweather-*.rpm
```

Ubuntu:

```sh
sudo apt install ./target/deb/goweather_*.deb
```

The packages put the GOWeather extension into the system folder, `/usr/share/gnome-shell/extensions`,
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

The weather is updated every 15 minutes and after sleep, one location a minute. **Refresh** in the
menu updates all at once, except those loaded without errors less than a minute ago. Without a network, GoWeather keeps showing
the last data and says when they were received.

## Settings

Units and language follow the system. To choose °C or °F, m/s, km/h or mph, English or Russian, open
**Preferences** in the menu of the window.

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
    "lang": "en"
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

`cargo test` runs the tests. Texts are written in English in the code, and the Russian ones are in
`src/ru.rs`; a test fails if a translation is missing.

For a new version, change it in `Cargo.toml` and `packaging/goweather.spec`, and add it to the spec's
`%changelog` and to `data/io.github.evilx.GoWeather.metainfo.xml`.

## License

Copyright 2026 Leonid Nasedkin.

Licensed under [Apache 2.0](LICENSE).

Weather data by [Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0). Names of the places found by
the location service © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors. The drizzle and sleet icons
contain the cloud from the [Adwaita icon theme](https://gitlab.gnome.org/GNOME/adwaita-icon-theme)
(CC BY-SA 3.0 or LGPL 3).
