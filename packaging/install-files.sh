#!/usr/bin/env bash
# Puts the built program into a package tree: install-files.sh <root>.
# Shared by the RPM spec and build-deb.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

ROOT=$1
APP=io.github.evilx.GoWeather
UUID=goweather@leonid.nasedkin
SHARE=$ROOT/usr/share
EXTENSION=$SHARE/gnome-shell/extensions/$UUID

install -Dm0755 -t "$ROOT/usr/bin" target/release/goweather target/release/goweatherd
install -d "$SHARE/applications" "$SHARE/dbus-1/services"
sed 's|@BIN@|/usr/bin|' "data/$APP.desktop" > "$SHARE/applications/$APP.desktop"
sed 's|@BIN@|/usr/bin|' "data/$APP.Service.service" > "$SHARE/dbus-1/services/$APP.Service.service"
chmod 0644 "$SHARE/applications/$APP.desktop" "$SHARE/dbus-1/services/$APP.Service.service"
install -Dm0644 -t "$SHARE/metainfo" "data/$APP.metainfo.xml"
install -Dm0644 -t "$SHARE/icons/hicolor/scalable/apps" "data/icons/scalable/apps/$APP.svg"
install -Dm0644 -t "$EXTENSION" "extension/$UUID"/*
install -Dm0644 -t "$EXTENSION/icons" data/icons/scalable/status/*.svg

desktop-file-validate "$SHARE/applications/$APP.desktop"
appstreamcli validate --no-net "$SHARE/metainfo/$APP.metainfo.xml"
