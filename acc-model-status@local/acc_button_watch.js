/* acc_button_watch.js - AccModelStatusButton window/file watching and refresh queueing (prototype methods).
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import {attachHarborStatus, harborCountText, formatHarborEstimate} from './harbor.js';
import Cairo from 'cairo';
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as BoxPointer from 'resource:///org/gnome/shell/ui/boxpointer.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import {AccModelStatusButton} from './acc_button.js';
import {FALLBACK_ICON, POLL_SECONDS} from './acc_constants.js';
import {hiddenStartupSessionId} from './acc_payload.js';
import {liveTimer} from './acc_timers.js';
import {print} from './acc_trace.js';

    /**
     * Watch the payload file and start the safety-net poll.
     *
     * The Gio monitor gives near-instant updates; the timer covers monitors
     * that miss events on some filesystems and the not-yet-created case.
     * Parameters: this - status button that owns the payload monitor and poll.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._startWatching = function () {
        print('this=AccModelStatusButton');
        try {
            this._monitor = this._file.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this._monitor.set_rate_limit(0);
            this._monitor.connect('changed', () => {
                // A question can open or close while window changes are still
                // settling. Reuse the queued redraw, but make it ready now.
                this._queueRefresh();
                GLib.MainContext.default().find_source_by_id(this._refreshId)?.set_ready_time(0);
            });
        } catch (error) {
            logError(error, 'acc-model-status: file monitor unavailable, polling only');
            this._monitor = null;
        }
        const poll = () => {
            this._pollId = liveTimer(this._pollId) || GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, POLL_SECONDS, () => {
            this._refresh();
            return GLib.SOURCE_CONTINUE;
        });
        };
        this._timerKeepers.push(poll);
        poll();
        print(undefined);
};

    /** Connect one Shell signal and retain it for deterministic teardown. */
AccModelStatusButton.prototype._connectShell = function (object, signal, callback) {
        this._shellSignals.push([object, object.connect(signal, callback)]);
};

    /** Watch active-workspace changes and the lifecycle of every Shell window. */
AccModelStatusButton.prototype._startWindowWatching = function () {
        this._connectShell(global.display, 'notify::focus-window', () =>
            this._queueRefresh());
        this._connectShell(global.workspace_manager, 'active-workspace-changed', () =>
            this._queueRefresh());
        this._connectShell(global.display, 'window-created', (_display, win) => {
            this._trackWindow(win);
            this._queueRefresh();
        });
        for (const actor of global.get_window_actors()) {
            if (actor.meta_window)
                this._trackWindow(actor.meta_window);
        }
};

    /**
     * Track identity, workspace, position, and minimized changes until a
     * window is unmanaged.
     *
     * @param {Meta.Window} win - live Shell window.
     */
AccModelStatusButton.prototype._trackWindow = function (win) {
        if (!win || this._windowSignals.has(win))
            return;
        const ids = [
            win.connect('workspace-changed', () => this._queueRefresh()),
            win.connect('position-changed', () => this._queueRefresh()),
            win.connect('notify::title', () => this._queueRefresh()),
            win.connect('notify::minimized', () => this._queueRefresh()),
            win.connect('unmanaged', () => {
                const stored = this._windowSignals.get(win) || [];
                for (const id of stored)
                    win.disconnect(id);
                this._windowSignals.delete(win);
                this._queueRefresh();
            }),
        ];
        this._windowSignals.set(win, ids);
};

    /**
     * Return every open window's title, monitor, actual workspace, minimized state, and marker.
     *
     * GNOME monitor and workspace indexes are zero-based; workspace menu
     * headings are one-based. Sorting by monitor index puts monitor 1 first.
     * A sticky window is considered part of the current workspace because
     * that is where it is presently visible.
     * Parameters: this - button observing the Shell window state.
     * Returns: live window descriptors for matching agent rows.
     */
AccModelStatusButton.prototype._openWindowDescriptors = function () {
        print(`this=AccModelStatusButton`);
        const activeWorkspace = global.workspace_manager.get_active_workspace();
        const activeWorkspaceNumber = activeWorkspace.index() + 1;
        const focusedWindow = global.display.focus_window;
        const windows = [];
        for (const actor of global.get_window_actors()) {
            const win = actor.meta_window;
            if (!win)
                continue;
            const title = win.get_title();
            if (!title)
                continue;
            const workspaceObject = win.get_workspace();
            let workspace = workspaceObject ? workspaceObject.index() + 1 : 0;
            const monitor = win.get_monitor();
            const current = win.located_on_workspace(activeWorkspace);
            if (current && typeof win.is_on_all_workspaces === 'function' &&
                win.is_on_all_workspaces())
                workspace = activeWorkspaceNumber;
            const description = win.get_description();
            const x11Id = /^0x[0-9a-f]+$/i.test(description) ? Number(description) : null;
            windows.push({title, monitor, workspace, current, minimized: win.minimized === true, x11Id,
                startupSessionId: hiddenStartupSessionId(win),
                focused: win === focusedWindow, sequence: win.get_stable_sequence()});
        }
        print(windows);
        return windows;
};

    /**
     * Resolve a provider icon shipped with the extension.
     *
     * @param {string} name - icon name from the payload.
     * @returns {Gio.Icon} file icon, falling back to the generic mark.
     */
AccModelStatusButton.prototype._icon = function (name) {
        const safe = typeof name === 'string' && /^acc-provider-[a-z0-9_-]+-symbolic$/.test(name)
            ? name
            : FALLBACK_ICON;
        let child = this._iconsDir.get_child(`${safe}.svg`);
        if (!child.query_exists(null))
            child = this._iconsDir.get_child(`${FALLBACK_ICON}.svg`);
        return new Gio.FileIcon({file: child});
};

