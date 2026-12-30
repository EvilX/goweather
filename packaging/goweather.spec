# Rust release build without debug info: the debuginfo package would be empty.
%global debug_package %{nil}
%global app_id io.github.evilx.GoWeather
%global uuid goweather@leonid.nasedkin

Name:           goweather
Version:        1.2.0
Release:        1%{?dist}
Summary:        Weather of your locations in the GNOME top bar
# The drizzle and sleet icons contain the cloud of the Adwaita icon theme.
License:        Apache-2.0 AND (LGPL-3.0-only OR CC-BY-SA-3.0)
URL:            https://github.com/EvilX/goweather
Source0:        %{name}-%{version}.tar.gz
# Cargo dependencies (cargo vendor), to build without network access.
Source1:        %{name}-%{version}-vendor.tar.xz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4) >= 4.20
BuildRequires:  pkgconfig(libadwaita-1) >= 1.8
BuildRequires:  desktop-file-utils
BuildRequires:  appstream
Requires:       hicolor-icon-theme
Requires:       adwaita-icon-theme
Recommends:     geoclue2

%description
GoWeather shows the temperature in the GNOME top bar, a menu with up to 12
locations and a window with the weather now, the next 24 hours, 14 days and the
times of the sun and the moon. The forecast comes from Open-Meteo.
Official warnings for Europe come from MeteoAlarm.

%prep
%autosetup -n %{name}-%{version} -a 1
cat >> .cargo/config.toml <<'CFG'

[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CFG

%build
cargo build --release --offline --locked

%install
packaging/install-files.sh %{buildroot}

%check
cargo test --release --offline --locked

%files
%license LICENSE
%doc README.md README.ru.md
%{_bindir}/goweather
%{_bindir}/goweatherd
%{_datadir}/applications/%{app_id}.desktop
%{_datadir}/dbus-1/services/%{app_id}.Service.service
%{_metainfodir}/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%dir %{_datadir}/gnome-shell
%dir %{_datadir}/gnome-shell/extensions
%{_datadir}/gnome-shell/extensions/%{uuid}/

%changelog
* Wed Dec 30 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.2.0-1
- A button in the header opens the weather map of the location

* Wed Dec 30 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.1.1-1
- The extension is called GoWeather in the list of extensions
- New screenshots on the project page

* Wed Dec 30 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.1.0-1
- Weather icons and temperatures in the sidebar are aligned in columns

* Wed Dec 30 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.8-1
- Forecast for 5 hours in the top bar menu
- Weather icons and temperatures of the menu are aligned in columns

* Tue Dec 29 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.7-1
- The picture of the weather fills the whole window, under a frosted sidebar

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.6-1
- Choice of how often the weather is updated, every 30 minutes by default

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.5-1
- Greek translation

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.4-1
- Forecast for 14 days

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.3-1
- Official warnings for Europe from MeteoAlarm, with notifications
- Hints about dangerous weather from the forecast

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.2-1
- Say at once when the location service does not respond

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.1-1
- Package repositories for dnf and apt
- The details of a day stand out from the list
- License text in the About dialog

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 0.3.0-1
- Backgrounds that show the weather

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 0.2.0-1
- Locations in a sidebar, search through the location service, details of a day

* Mon Dec 28 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 0.1.0-1
- First release
