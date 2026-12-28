#!/usr/bin/env bash
# Removes GoWeather. Your cities stay in ~/.config/goweather.
set -euo pipefail
cd "$(dirname "$0")"
. ./common.sh

gnome-extensions disable "$UUID" 2>/dev/null || true
stop_service || true
rm -f "$BIN/goweather" "$BIN/goweatherd" "$DATA/applications/$APP.desktop" \
    "$DATA/dbus-1/services/$APP.Service.service" "$DATA/icons/hicolor/scalable/apps/$APP.svg"
rm -rf "${DATA:?}/gnome-shell/extensions/$UUID"
bus ReloadConfig >/dev/null || true
echo "Removed."
