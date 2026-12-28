# Paths shared by install.sh and uninstall.sh.
APP=io.github.evilx.GoWeather
UUID=goweather@leonid.nasedkin
BIN="$HOME/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"

bus() {
    gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
        --method "org.freedesktop.DBus.$1" "${@:2}" 2>/dev/null
}

# Ends the running service, if any. It starts again when somebody asks for the weather.
stop_service() {
    local reply
    if reply=$(bus GetConnectionUnixProcessID "$APP.Service"); then
        kill "$(sed 's/uint32//' <<<"$reply" | tr -dc 0-9)"
    fi
}
