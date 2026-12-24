/* extension.js - Thin GNOME Shell entry wiring the sibling modules into AgenticCliStatusExtension.
 *
 * Sibling module of extension.js (agentic-cli-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import {AgenticCliStatusButton} from './acs_button.js';
import {log, readCodexWeeklyRestrictions, statusFilePath} from './acs_config.js';
import {DEFAULT_REFRESH_SECONDS, MAX_REFRESH_SECONDS, MIN_REFRESH_SECONDS} from './acs_constants.js';
import {keepPanelOrder} from './acs_panel_order.js';

import St from 'gi://St';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import GLib from 'gi://GLib';
import Clutter from 'gi://Clutter';
import Pango from 'gi://Pango';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {print} from './acs_trace.js';

// Sibling modules own the constants, config IO, markup formatting and the
// panel button; this entry only wires them into the GNOME Shell extension.
export default class AgenticCliStatusExtension extends Extension {
  /** Connect the panel and start observing status changes.
   * Parameters: self - extension instance.
   * Returns: None.
   */
  enable() {
    print(`self=${this}`);
    log('info', 'enabling');
    const mistralIcon = new Gio.FileIcon({file: this.dir.get_child('mistral.svg')});
    this._button = new AgenticCliStatusButton(mistralIcon);
    Main.panel.addToStatusArea('agentic-cli-status', this._button);
    this._stopPanelOrder = keepPanelOrder();
    // Click routing listens at stage capture level: it fires before the
    // button's own event handler, so right-click opens the details menu and
    // left-click failover cycles never trigger the native left-click menu.
    this._stageClickSignal = global.stage.connect('captured-event', (_stage, event) => {
      if (this._button?.handlePanelClick(event))
        return Clutter.EVENT_STOP;
      return Clutter.EVENT_PROPAGATE;
    });
    this._statusFile = Gio.File.new_for_path(statusFilePath());
    try {
      this._monitor = this._statusFile.monitor_file(Gio.FileMonitorFlags.NONE, null);
      this._monitorId = this._monitor.connect('changed', () => this._refresh());
    } catch (error) {
      log('warn', `file monitor unavailable, timer only: ${error}`);
      this._monitor = null;
    }
    this._timerId = null;
    this._timerSeconds = 0;
    this._activityTimer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 1, () => {
      this._button.refreshActivity();
      return GLib.SOURCE_CONTINUE;
    });
    this._refresh();
    print(null);
  }

  /** Disable the extension and release its resources.
   * Parameters: self - extension instance.
   * Returns: None.
   */
  disable() {
    print(`self=${this}`);
    this._stopPanelOrder?.();
    this._stopPanelOrder = null;
    log('info', 'disabling');
    if (this._activityTimer) {
      GLib.source_remove(this._activityTimer);
      this._activityTimer = 0;
    }
    this._button?.stopSessionFlash();
    if (this._stageClickSignal) {
      global.stage.disconnect(this._stageClickSignal);
      this._stageClickSignal = 0;
    }
    if (this._timerId) {
      GLib.source_remove(this._timerId);
      this._timerId = null;
    }
    if (this._monitor) {
      this._monitor.disconnect(this._monitorId);
      this._monitor.cancel();
      this._monitor = null;
    }
    this._statusFile = null;
    this._button?.destroy();
    this._button = null;
    print(null);
  }

  /**
   * Read status.json, re-render the indicator, and re-arm the fallback
   * timer at the poller's configured rate (best-effort).
   *
   * Parameters: self - extension instance.
   * Returns: None.
   */
  _refresh() {
    print(`self=${this}`);
    let status = null;
    try {
      const [ok, bytes] = this._statusFile.load_contents(null);
      if (ok)
        status = JSON.parse(new TextDecoder().decode(bytes));
    } catch (error) {
      log('debug', `status file unreadable: ${error}`);
    }
    try {
      this._button.render(status, readCodexWeeklyRestrictions());
    } catch (error) {
      log('error', `render failed: ${error}`);
    }
    this._scheduleRefresh(status);
    print(null);
  }

  /** Refresh on the configured interval or when a weekly restriction expires.
   *
   * Parameters: self - extension instance; status - current poller snapshot or null.
   * Returns: None.
   */
  _scheduleRefresh(status) {
    print(`self=${this}, status=${JSON.stringify(status)}`);
    const configured = Number(status?.poll_interval_seconds);
    const seconds = Number.isFinite(configured)
      ? Math.min(MAX_REFRESH_SECONDS,
        Math.max(MIN_REFRESH_SECONDS, Math.round(configured)))
      : DEFAULT_REFRESH_SECONDS;
    if (seconds !== this._timerSeconds) {
      log('info', `fallback refresh timer set to ${seconds}s`);
      this._timerSeconds = seconds;
    }
    let delay = seconds * 1000;
    const now = GLib.get_real_time() / 1000000;
    for (const reset of Object.values(this._button?._codexWeeklyRestrictions ?? {})) {
      if (Number.isFinite(reset) && reset > now)
        delay = Math.min(delay, Math.ceil((reset - now) * 1000));
    }
    if (this._timerId)
      GLib.source_remove(this._timerId);
    this._timerId = GLib.timeout_add(
      GLib.PRIORITY_DEFAULT, delay, () => {
        this._timerId = null;
        this._refresh();
        return GLib.SOURCE_REMOVE;
      });
    print(null);
  }
}
