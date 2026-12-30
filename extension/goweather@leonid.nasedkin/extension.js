import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const APP_ID = 'io.github.evilx.GoWeather';
const SERVICE_NAME = `${APP_ID}.Service`;
const SERVICE_PATH = '/io/github/evilx/GoWeather/Service';
const RESTART_DELAY_SECONDS = 3;
const RETRY_DELAY_SECONDS = 30;

const ServiceProxy = Gio.DBusProxy.makeProxyWrapper(`
<node>
  <interface name="${SERVICE_NAME}">
    <method name="GetState"><arg type="s" direction="out"/></method>
    <signal name="StateChanged"><arg type="s"/></signal>
  </interface>
</node>`);

// All texts come ready from the service; this file only draws them.
export default class GoWeatherExtension extends Extension {
    enable() {
        this._cancellable = new Gio.Cancellable();
        this._indicator = new PanelMenu.Button(0.5, 'GOWeather');
        this._indicator.menu.box.add_style_class_name('goweather-menu');

        const box = new St.BoxLayout({style_class: 'panel-status-indicators-box'});
        this._icon = new St.Icon({
            icon_name: 'weather-few-clouds-symbolic',
            style_class: 'system-status-icon',
        });
        this._label = new St.Label({y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._warning = new St.Icon({
            icon_name: 'dialog-warning-symbolic',
            style_class: 'system-status-icon',
            visible: false,
        });
        box.add_child(this._icon);
        box.add_child(this._label);
        box.add_child(this._warning);
        this._indicator.add_child(box);
        Main.panel.addToStatusArea(this.uuid, this._indicator);

        this._connectService();
    }

    disable() {
        this._cancellable.cancel();
        this._cancellable = null;
        if (this._restartId)
            GLib.source_remove(this._restartId);
        this._restartId = 0;
        if (this._proxy) {
            this._proxy.disconnectSignal(this._signalId);
            this._proxy.disconnect(this._ownerId);
        }
        this._proxy = null;
        this._indicator.destroy();
        this._indicator = null;
        this._icon = null;
        this._label = null;
        this._warning = null;
    }

    _connectService() {
        const cancellable = this._cancellable;
        new ServiceProxy(Gio.DBus.session, SERVICE_NAME, SERVICE_PATH, (proxy, error) => {
            if (cancellable.is_cancelled())
                return;
            if (error) {
                console.error(`GOWeather: ${error.message}`);
                return;
            }
            this._proxy = proxy;
            this._signalId = proxy.connectSignal('StateChanged',
                (_proxy, _sender, [json]) => this._update(json));
            // When the service stops, asking for the state starts it again.
            this._ownerId = proxy.connect('notify::g-name-owner', () => {
                if (proxy.g_name_owner)
                    this._requestState();
                else
                    this._requestStateLater(RESTART_DELAY_SECONDS);
            });
            this._requestState();
        }, cancellable);
    }

    _requestStateLater(seconds) {
        if (this._restartId)
            return;
        this._restartId = GLib.timeout_add_seconds(
            GLib.PRIORITY_DEFAULT, seconds, () => {
                this._restartId = 0;
                this._requestState();
                return GLib.SOURCE_REMOVE;
            });
    }

    async _requestState() {
        const cancellable = this._cancellable;
        try {
            const [json] = await this._proxy.GetStateAsync(cancellable);
            if (!cancellable.is_cancelled())
                this._update(json);
        } catch (e) {
            if (cancellable.is_cancelled())
                return;
            console.error(`GOWeather: ${e.message}`);
            this._requestStateLater(RETRY_DELAY_SECONDS);
        }
    }

    _update(json) {
        const {places, labels} = JSON.parse(json);
        const main = places[0]?.panel;
        this._icon.gicon = this._weatherIcon(main?.icon ?? 'weather-few-clouds-symbolic');
        this._label.text = main?.temperature ?? '';
        this._label.visible = Boolean(main);
        const warning = places[0]?.warnings?.[0];
        this._warning.visible = Boolean(warning);
        this._warning.style_class = `system-status-icon goweather-${warning?.class ?? ''}`;

        const {menu} = this._indicator;
        menu.removeAll();
        if (places.length === 0) {
            menu.addAction(labels.add_location, () => this._open(null), 'list-add-symbolic');
            return;
        }
        places.forEach((place, index) => {
            const item = index === 0
                ? this._defaultCard(place, labels)
                : this._locationCard(place, labels);
            item.connect('activate', () => this._open(place.location.id));
            menu.addMenuItem(item);
        });
    }

    _weatherIcon(name) {
        return name.startsWith('goweather-')
            ? Gio.icon_new_for_string(`${this.path}/icons/${name}.svg`)
            : new Gio.ThemedIcon({name});
    }

    _text(text, styleClass, params = {}) {
        const label = new St.Label({text, style_class: styleClass, ...params});
        label.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        return label;
    }

    _card(name, styleClass) {
        const item = new PopupMenu.PopupBaseMenuItem({style_class: styleClass});
        item.accessible_name = name;
        return item;
    }

    _warningIcon(warning) {
        return new St.Icon({
            icon_name: 'dialog-warning-symbolic',
            style_class: `popup-menu-icon goweather-${warning.class}`,
        });
    }

    _placeholder(place, labels) {
        return place.failed ? labels.no_data : labels.loading;
    }

    _defaultCard(place, labels) {
        const {panel, location} = place;
        const item = this._card(location.name, 'goweather-card goweather-main');
        const text = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'goweather-text',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        text.add_child(this._text(location.name, 'goweather-title'));
        for (const warning of place.warnings ?? []) {
            const line = new St.BoxLayout({style_class: 'goweather-side'});
            line.add_child(this._warningIcon(warning));
            line.add_child(this._text(`${warning.title}, ${warning.period}`, '', {
                x_expand: true,
                y_align: Clutter.ActorAlign.CENTER,
            }));
            text.add_child(line);
        }
        if (panel) {
            text.add_child(this._text(panel.today, ''));
            text.add_child(this._text(panel.outlook, ''));
            if (panel.stale)
                text.add_child(this._text(panel.stale, 'goweather-note'));
        } else {
            text.add_child(this._text(this._placeholder(place, labels), ''));
        }
        const top = new St.BoxLayout({style_class: 'goweather-top'});
        top.add_child(text);
        if (panel) {
            top.add_child(new St.Icon({
                gicon: this._weatherIcon(panel.icon),
                icon_size: 32,
                y_align: Clutter.ActorAlign.CENTER,
            }));
            top.add_child(this._text(panel.temperature, 'goweather-temperature', {
                y_align: Clutter.ActorAlign.CENTER,
            }));
        }
        const content = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            style_class: 'goweather-content',
            x_expand: true,
        });
        content.add_child(top);
        // Absent in the state of an older service that still runs after an update.
        if (panel?.hours?.length)
            content.add_child(this._hours(panel.hours));
        item.add_child(content);
        return item;
    }

    _hours(hours) {
        const strip = new St.BoxLayout({x_expand: true});
        strip.layout_manager.homogeneous = true;
        for (const hour of hours) {
            const column = new St.BoxLayout({
                orientation: Clutter.Orientation.VERTICAL,
                style_class: 'goweather-hour',
                x_expand: true,
            });
            const center = {x_align: Clutter.ActorAlign.CENTER};
            column.add_child(this._text(hour.time, 'goweather-note', center));
            column.add_child(new St.Icon({
                gicon: this._weatherIcon(hour.icon),
                icon_size: 20,
                ...center,
            }));
            column.add_child(this._text(hour.temperature, '', center));
            strip.add_child(column);
        }
        return strip;
    }

    _locationCard(place, labels) {
        const {panel, location} = place;
        const item = this._card(location.name, 'goweather-card');
        item.add_child(this._text(location.name, '', {
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        }));
        const side = new St.BoxLayout({style_class: 'goweather-side'});
        const warning = place.warnings?.[0];
        if (warning) {
            side.add_child(this._warningIcon(warning));
            item.accessible_name = `${location.name}, ${warning.title}, ${warning.period}`;
        }
        if (panel) {
            side.add_child(new St.Icon({
                gicon: this._weatherIcon(panel.icon),
                style_class: 'popup-menu-icon',
            }));
        }
        // Of the same width in all cards, so that the icons are in one line.
        const temperature = new St.Bin({
            style_class: 'goweather-side-temperature',
            y_align: Clutter.ActorAlign.CENTER,
        });
        temperature.child = this._text(
            panel?.temperature ?? this._placeholder(place, labels), '', {
                x_align: Clutter.ActorAlign.END,
                x_expand: true,
            });
        side.add_child(temperature);
        item.add_child(side);
        return item;
    }

    _open(id) {
        const app = Shell.AppSystem.get_default().lookup_app(`${APP_ID}.desktop`);
        if (!app) {
            Main.notifyError('GOWeather', 'The GoWeather application is not installed.');
            return;
        }
        const uris = id ? [`goweather://location/${id}`] : [];
        try {
            app.app_info.launch_uris(uris, global.create_app_launch_context(0, -1));
        } catch (e) {
            Main.notifyError('GOWeather', e.message);
        }
    }
}
