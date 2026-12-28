#!/usr/bin/env bash
# Builds GoWeather and installs it for the current user.
set -euo pipefail
cd "$(dirname "$0")"
. ./common.sh

cargo build --release

install -Dm755 -t "$BIN" target/release/goweather target/release/goweatherd
mkdir -p "$DATA/applications" "$DATA/dbus-1/services"
sed "s|@BIN@|$BIN|" "data/$APP.desktop" > "$DATA/applications/$APP.desktop"
sed "s|@BIN@|$BIN|" "data/$APP.Service.service" > "$DATA/dbus-1/services/$APP.Service.service"
install -Dm644 -t "$DATA/icons/hicolor/scalable/apps" "data/icons/scalable/apps/$APP.svg"
install -Dm644 -t "$DATA/gnome-shell/extensions/$UUID" "extension/$UUID"/*
install -Dm644 -t "$DATA/gnome-shell/extensions/$UUID/icons" data/icons/scalable/status/*.svg

bus ReloadConfig >/dev/null || true
stop_service || true

if gnome-extensions enable "$UUID" 2>/dev/null; then
    echo "Installed. After an update, log out and back in to load the new top bar code."
else
    echo "Installed. Log out and back in, then run: gnome-extensions enable $UUID"
fi
