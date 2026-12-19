// valerie's agents as a row of dots in the top bar. Follows each server's
// /agents event stream (the build host's hub, and this machine's own server) and only
// touches actors when a state changes; nothing runs while nothing changes.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Soup from 'gi://Soup';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

// Match the desktop's per-user endpoints. An explicit test server is isolated.
function endpoints() {
    const override = GLib.getenv('VALERIE_SERVER');
    const path = GLib.getenv('VALERIE_HOSTS') ??
        GLib.build_filenamev([GLib.get_user_config_dir(), 'valerie', 'hosts.json']);
    const file = Gio.File.new_for_path(path);
    let desktop = {};
    if (override === null && (GLib.getenv('VALERIE_HOSTS') !== null || file.query_exists(null))) {
        const [, bytes] = file.load_contents(null);
        desktop = JSON.parse(new TextDecoder().decode(bytes)).desktop ?? {};
    }
    const hub = override ?? desktop.hub ?? 'http://127.0.0.1:7900';
    const local = GLib.getenv('VALERIE_LOCAL') ?? desktop.local;
    return [...new Set([hub, local].filter(Boolean).map(url => {
        if (!/^https?:\/\/(?:[a-z0-9._-]+|\[[a-f0-9:]+\]):[0-9]+\/?$/i.test(url))
            throw new Error('Invalid Valerie server origin');
        return url.replace(/\/$/, '');
    }))];
}
// Seconds before following a stream again once it ended or failed.
const RETRY = 15;
const LABELS = {busy: 'Working', waiting: 'Needs you', idle: 'Idle'};
const tone = status => (status in LABELS ? status : 'idle');

// Activities, these dots, the Qbing companion, then everything else. The
// window title's width changes with every window switch, and anything after it
// slides under a resting pointer and leaves a stale hover highlight. The
// companion extension enforces the same order, so either may run first.
function pinOrder() {
    const left = Main.panel._leftBox;
    ['activities', 'agent-dots@local', 'cstimer-companion@local']
        .map(name => Main.panel.statusArea[name]?.container)
        .filter(actor => actor?.get_parent() === left)
        .forEach((actor, i) => {
            if (left.get_child_at_index(i) !== actor) left.set_child_at_index(actor, i);
        });
}

export default class AgentDots extends Extension {
    enable() {
        this._lists = new Map();
        this._timers = new Set();
        this._agents = [];
        this._signature = null;
        this._session = new Soup.Session();
        this._cancel = new Gio.Cancellable();
        this._button = new PanelMenu.Button(0.0, 'Agent dots', false);
        this._dots = new St.BoxLayout({style_class: 'agent-dots', y_align: Clutter.ActorAlign.CENTER});
        this._button.add_child(this._dots);
        this._button.visible = false;
        // The agent list is built only when the menu opens.
        this._list = new PopupMenu.PopupMenuSection();
        this._button.menu.addMenuItem(this._list);
        this._button.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this._button.menu.addAction('Open valerie', () => Gio.DesktopAppInfo.new('valerie.desktop')?.launch([], null));
        this._button.menu.connect('open-state-changed', (_menu, open) => { if (open) this._fillMenu(); });
        Main.panel.addToStatusArea(this.uuid, this._button, 0, 'left');
        pinOrder();
        // Unite adds its window title at index 1 whenever it enables, which
        // can be after us; restore the order once the addition settles.
        this._leftSignal = Main.panel._leftBox.connect('child-added', () => {
            this._pinIdle ||= GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
                this._pinIdle = 0;
                pinOrder();
                return GLib.SOURCE_REMOVE;
            });
        });
        this._endpoints = endpoints();
        for (const base of this._endpoints) this._follow(base);
    }

    disable() {
        this._cancel.cancel();
        this._timers.forEach(id => GLib.source_remove(id));
        Main.panel._leftBox.disconnect(this._leftSignal);
        if (this._pinIdle) GLib.source_remove(this._pinIdle);
        this._leftSignal = this._pinIdle = 0;
        this._session.abort();
        this._button.destroy();
        this._button = this._dots = this._list = this._session = this._cancel = null;
        this._lists = this._timers = this._agents = null;
    }

    // One server's agents, as its stream sends them; again after RETRY once it ends.
    _follow(base) {
        const message = Soup.Message.new('GET', `${base}/agents`);
        this._session.send_async(message, GLib.PRIORITY_LOW, this._cancel, (session, result) => {
            let stream = null;
            try {
                stream = session.send_finish(result);
            } catch (_error) {}
            if (stream && message.get_status() === Soup.Status.OK)
                this._read(base, new Gio.DataInputStream({base_stream: stream}));
            else
                this._lost(base);
        });
    }

    _read(base, lines) {
        lines.read_line_async(GLib.PRIORITY_LOW, this._cancel, (input, result) => {
            let line = null;
            try {
                [line] = input.read_line_finish_utf8(result);
            } catch (_error) {}
            if (line === null) {
                this._lost(base);
                return;
            }
            if (line.startsWith('data: ')) {
                try {
                    const event = JSON.parse(line.slice(6));
                    if (event.type === 'agents') this._set(base, event.data);
                } catch (_error) {}
            }
            this._read(base, lines);
        });
    }

    _lost(base) {
        if (this._cancel.is_cancelled()) return;
        this._set(base, []);
        const id = GLib.timeout_add_seconds(GLib.PRIORITY_LOW, RETRY, () => {
            this._timers.delete(id);
            this._follow(base);
            return GLib.SOURCE_REMOVE;
        });
        this._timers.add(id);
    }

    // The hub's agents then this machine's, each agent once.
    _set(base, agents) {
        this._lists.set(base, agents);
        const seen = new Set();
        const all = this._endpoints.flatMap(b => this._lists.get(b) ?? []).filter(agent => {
            const id = `${agent.host}/${agent.pid}`;
            return !seen.has(id) && seen.add(id);
        });
        this._render(all);
    }

    _render(agents) {
        this._agents = agents;
        const signature = agents.map(agent => tone(agent.status)).join(' ');
        if (signature === this._signature) return;
        this._signature = signature;
        const dots = this._dots.get_children();
        while (dots.length > agents.length) dots.pop().destroy();
        agents.forEach((agent, i) => {
            let dot = dots[i];
            if (!dot) {
                dot = new St.Widget({y_align: Clutter.ActorAlign.CENTER});
                this._dots.add_child(dot);
            }
            dot.style_class = `agent-dot ${tone(agent.status)}`;
        });
        this._button.visible = agents.length > 0;
    }

    _fillMenu() {
        const menu = this._list;
        menu.removeAll();
        const hosts = new Set(this._agents.map(agent => agent.host)).size > 1;
        for (const agent of this._agents) {
            const item = new PopupMenu.PopupBaseMenuItem({reactive: false, style_class: 'agent-dots-item'});
            item.add_child(new St.Widget({style_class: `agent-dot ${tone(agent.status)}`, y_align: Clutter.ActorAlign.CENTER}));
            item.add_child(new St.Label({text: agent.name, x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
            const detail = `${LABELS[tone(agent.status)]}${hosts ? ` · ${agent.host}` : ''}`;
            item.add_child(new St.Label({text: detail, style_class: 'agent-dots-host', y_align: Clutter.ActorAlign.CENTER}));
            menu.addMenuItem(item);
        }
    }
}
