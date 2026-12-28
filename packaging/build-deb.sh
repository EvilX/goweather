#!/usr/bin/env bash
# Builds the deb for the Ubuntu release it runs on (26.04 or newer).
# Result: target/deb. Library dependencies come from dpkg-shlibdeps.
# Needs: cargo 1.92+, build-essential, pkg-config, libgtk-4-dev,
# libadwaita-1-dev, dpkg-dev, desktop-file-utils, appstream.
set -euo pipefail
cd "$(dirname "$0")/.."

NAME=goweather
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The Ubuntu release is part of the version, so that a system upgrade replaces
# the package with the one built for the new release.
# A subshell, because os-release has a NAME of its own.
DISTRO=$(. /etc/os-release && echo "$ID$VERSION_ID")
DEB_VERSION="$VERSION-1~$DISTRO"
ARCH=$(dpkg --print-architecture)
OUT=$PWD/target/deb
ROOT=$OUT/root

if ! pkg-config --atleast-version=1.8 libadwaita-1; then
    echo "GoWeather needs libadwaita 1.8 or newer: Ubuntu 26.04 or later" >&2
    exit 1
fi

# Drop packages of earlier versions.
rm -rf "$ROOT" "$OUT"/*.deb
mkdir -p "$ROOT/DEBIAN"

cargo build --release --locked
cargo test --release --locked

packaging/install-files.sh "$ROOT"
install -Dm0644 LICENSE "$ROOT/usr/share/doc/$NAME/copyright"
install -Dm0644 -t "$ROOT/usr/share/doc/$NAME" README.md README.ru.md

# dpkg-shlibdeps insists on a debian/control in the current directory.
SHLIBS_TMP=$(mktemp -d)
trap 'rm -rf "$SHLIBS_TMP"' EXIT
mkdir -p "$SHLIBS_TMP/debian"
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$NAME" "$NAME" > "$SHLIBS_TMP/debian/control"
DEPENDS=$(cd "$SHLIBS_TMP" && dpkg-shlibdeps -O "$ROOT/usr/bin/goweather" "$ROOT/usr/bin/goweatherd" \
    | sed -n 's/^shlibs:Depends=//p')

SIZE=$(du -sk --exclude=DEBIAN "$ROOT" | cut -f1)
cat > "$ROOT/DEBIAN/control" <<END
Package: $NAME
Version: $DEB_VERSION
Architecture: $ARCH
Maintainer: Leonid Nasedkin <leonidnasedkin@gmail.com>
Installed-Size: $SIZE
Depends: $DEPENDS, hicolor-icon-theme, adwaita-icon-theme
Recommends: geoclue-2.0
Suggests: gnome-shell
Section: gnome
Priority: optional
Homepage: https://github.com/EvilX/goweather
Description: Weather of your locations in the GNOME top bar
 GoWeather shows the temperature in the GNOME top bar, a menu with up to 12
 locations and a window with the weather now, the next 24 hours, 10 days and the
 times of the sun and the moon. The forecast comes from Open-Meteo.
 Official warnings for Europe come from MeteoAlarm.
END

DEB=$OUT/${NAME}_${DEB_VERSION}_${ARCH}.deb
dpkg-deb --build --root-owner-group "$ROOT" "$DEB" > /dev/null
dpkg-deb --info "$DEB" | sed -n '/Package:/,$p'
echo "$DEB"
