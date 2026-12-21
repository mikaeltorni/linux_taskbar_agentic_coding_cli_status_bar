/* extension.js - Thin GNOME Shell entry wiring the sibling modules into AccModelStatusExtension.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import {AccModelStatusButton} from './acc_button.js';
import {MENU_ACCELERATOR_BACKUP_FILENAME, SWITCH_GROUP_KEY, SWITCH_GROUP_SCHEMA} from './acc_constants.js';
import {focusedKittyWindow, guideAgent, guideWindow, isKittyWindow, shortcutGuide, taskShortcuts, renderGuideLabel, pickGuideTarget} from './acc_guide.js';
import {payloadFile, readPayload} from './acc_payload.js';
import {agentStatusMenuShortcutBindings, deleteMenuShortcutBackup, readMenuShortcutBackup, restoreAgentStatusMenuShortcuts, saveMenuShortcutBackup, withoutAgentStatusMenuShortcuts} from './acc_shortcuts.js';
import {SuperPromptPreview} from './acc_super_prompt.js';
import './acc_button_confirm.js';
import './acc_button_hover.js';
import './acc_button_panel.js';
import './acc_button_progress.js';
import './acc_button_rename.js';
import './acc_button_search.js';
import './acc_button_watch.js';

/* extension.js — acc-model-status@local
 *
 * GNOME Shell taskbar indicator for Agent Command Center and independent Harbor runs. It renders
 * one compact tok/s counter unified across all active harnesses (the drop-down keeps the
 * per-harness breakdown) — color-coded from red at
 * 0 to green at the peak of its persisted 15s moving average — and, on its right,
 * a single merged total of currently running agents (omitted when none run).
 * A clickable announcement bell at the far left mirrors the published
 * `announcements_muted` state and toggles ACC's TTS announcements on click.
 *
 * Separation of concerns (same contract as agentic-cli-status@local):
 *   - Agent Command Center's monitor OWNS the data: it publishes the document
 *     `model_status_bar.json` into the tracker state directory.
 *   - This extension joins that document to GNOME Shell's live window metadata
 *     so only agents with an open terminal window are rendered, across every
 *     workspace. It never scans tmux or talks to the network; it watches the
 *     file and Shell window/workspace signals directly. Activating an agent
 *     row focuses the exact live window bound to that row.
 *
 * Components:
 *   AccModelStatusButton  panel button: segment box + agent list menu
 *   payloadFile()         resolves the published document's path
 *   readPayload()         parses/validates the document, tolerating partial writes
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

// Sibling modules own the helpers, rendering and button behaviour;
// this entry only wires them together for GNOME Shell.
export default class AccModelStatusExtension extends Extension {
    /** Observe the right key even when focus belongs to an application.
     * Parameters: this - enabled status extension.
     * Returns: undefined.
     */
    _watchRightControl() {
        print(`this=${this}`);
        if (Meta.is_wayland_compositor()) {
            this._controlSignal = global.stage.connect('captured-event', (_stage, event) => {
                const type = event.type();
                if ((type === Clutter.EventType.KEY_PRESS || type === Clutter.EventType.KEY_RELEASE) &&
                    event.get_key_symbol() === Clutter.KEY_Control_R)
                    this._setGuideHeld(type === Clutter.EventType.KEY_PRESS);
                return Clutter.EVENT_PROPAGATE;
            });
        } else {
            try {
                const path = this.dir.get_child('acc-popup-clicks').get_path();
                const process = Gio.Subprocess.new([path, '--right-control'],
                    Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE);
                this._controlProcess = process;
                const stream = new Gio.DataInputStream({base_stream: process.get_stdout_pipe()});
                const read = (_, result) => {
                    if (this._controlProcess !== process)
                        return;
                    const [line] = stream.read_line_finish_utf8(result);
                    this._setGuideHeld(line === '1');
                    if (line !== null)
                        stream.read_line_async(GLib.PRIORITY_DEFAULT, null, read);
                };
                stream.read_line_async(GLib.PRIORITY_DEFAULT, null, read);
            } catch (error) {
                logError(error, 'acc-model-status: Right Ctrl guide unavailable');
            }
        }
        print(undefined);
    }

    /** Query ACC asynchronously for a Kitty launcher tooltip for one Kitty PID.
     * Parameters: this - owning extension; pid - Kitty process id; onResult - callback receiving trimmed tooltip text.
     * Returns: opaque request token for cancellation checks.
     */
    _loadKittyGuide(pid, onResult) {
        print(`this=${this} pid=${pid} onResult=${typeof onResult}`);
        const request = {};
        this._kittyGuideRequest = request;
        try {
            const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
            const launcher = new Gio.SubprocessLauncher({
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            });
            const child = launcher.spawnv([acc, 'kitty-guide', '--pid', String(pid)]);
            child.communicate_utf8_async(null, null, (process, result) => {
                if (this._kittyGuideRequest !== request || !this._shortcutLabel)
                    return;
                try {
                    const [, stdout] = process.communicate_utf8_finish(result);
                    onResult(process.get_successful() ? (stdout || '').trim() : '');
                } catch {
                    onResult('');
                }
            });
        } catch {
            if (this._kittyGuideRequest === request)
                onResult('');
        }
        print(request);
        return request;
    }

    /** Track the hovered object only during a hold, without grabbing input.
     * Parameters: this - owning extension; held - current Right Ctrl state.
     * Returns: undefined.
     */
    _setGuideHeld(held) {
        print(`this=${this} held=${held}`);
        if (!held) {
            if (this._guideTimer)
                GLib.source_remove(this._guideTimer);
            this._guideTimer = null;
            this._kittyGuideRequest = null;
            this._shortcutLabel?.destroy();
            this._shortcutLabel = null;
        } else if (!this._guideTimer) {
            const label = new St.Label({
                reactive: false, visible: false,
                style: 'background-color: #18212b; color: #f1f5f9; border: 1px solid #536478; ' +
                    'border-radius: 9px; padding: 8px 12px; font-size: 13px; font-weight: normal;',
            });
            this._shortcutLabel = label;
            Main.layoutManager.addTopChrome(label, {affectsInputRegion: false});
            const state = {target: null, lastPick: null, lastAgent: null, lastKittyKey: null};
            const update = () => {
                const [x, y] = global.get_pointer();
                pickGuideTarget(this, x, y, state, label);
                renderGuideLabel(label, this._button, state.target, x, y);
                return GLib.SOURCE_CONTINUE;
            };
            this._guideTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 40, update);
            update();
        }
        print(undefined);
    }

    /** Add agent and independent Harbor indicators to the panel.
     * Parameters: this - owning extension.
     * Returns: undefined.
     */
    enable() {
        print(`this=${this}`);
        this._button = new AccModelStatusButton(this);
        Main.panel.addToStatusArea('acc-model-status', this._button, 0, 'right');
        this._watchRightControl();
        if (!Meta.is_wayland_compositor())
            this._superPrompt = new SuperPromptPreview(this._button, this.dir.get_child('acc-popup-clicks').get_path());
        this._harborStop = attachHarborStatus(this._button);
        this._jobsClickId = global.stage.connect('captured-event', (stage, event) =>
            event.type() === Clutter.EventType.BUTTON_PRESS
                ? this._button._captureQueuedReview(stage, event)
                : Clutter.EVENT_PROPAGATE);
        try {
            this._switchGroupSettings = new Gio.Settings({schema_id: SWITCH_GROUP_SCHEMA});
            this._shortcutBackupFile = Gio.File.new_for_path(GLib.build_filenamev([
                GLib.get_user_state_dir(), 'acc-model-status', MENU_ACCELERATOR_BACKUP_FILENAME,
            ]));
        } catch (error) {
            logError(error, 'acc-model-status: could not access GNOME keybindings');
            print(undefined);
            return;
        }
        if (!this._reserveMenuAccelerator()) {
            print(undefined);
            return;
        }

        try {
            this._menuAcceleratorSettings = this.getSettings();
            this._button._guideSearchKey = this._menuAcceleratorSettings.get_strv('search-accelerator')
                .map(key => key.replace(/<([^>]+)>/g, '$1+').replace(/([a-z])$/, c => c.toUpperCase()))
                .join(' / ');
            Main.wm.addKeybinding(
                'menu-accelerator',
                this._menuAcceleratorSettings,
                Meta.KeyBindingFlags.NONE,
                Shell.ActionMode.ALL,
                () => {
                    if (this._button) {
                        this._button.menu.toggle();
                        log('acc-model-status: toggled menu with Alt+§');
                    }
                },
            );
            this._menuAcceleratorRegistered = true;
            log('acc-model-status: registered Alt+§ menu shortcut');
        } catch (error) {
            logError(error, 'acc-model-status: could not register Alt+§ menu shortcut');
            this._restoreMenuAccelerator();
        }

        try {
            Main.wm.addKeybinding(
                'search-accelerator',
                this.getSettings(),
                Meta.KeyBindingFlags.NONE,
                Shell.ActionMode.ALL,
                () => {
                    if (this._button) {
                        this._button._toggleSearch();
                        log('acc-model-status: toggled agent search bar');
                    }
                },
            );
            this._searchAcceleratorRegistered = true;
            log('acc-model-status: registered agent search shortcut');
        } catch (error) {
            logError(error, 'acc-model-status: could not register agent search shortcut');
        }
        print(undefined);
    }

    /** Remove both indicators and every resource they own.
     * Parameters: this - owning extension.
     * Returns: undefined.
     */
    disable() {
        print(`this=${this}`);
        this._setGuideHeld(false);
        this._superPrompt?.destroy();
        this._superPrompt = null;
        if (this._controlSignal)
            global.stage.disconnect(this._controlSignal);
        this._controlSignal = null;
        this._controlProcess?.force_exit();
        this._controlProcess = null;
        if (this._jobsClickId) {
            global.stage.disconnect(this._jobsClickId);
            this._jobsClickId = null;
        }
        this._harborStop?.();
        this._harborStop = null;
        if (this._menuAcceleratorRegistered) {
            Main.wm.removeKeybinding('menu-accelerator');
            this._menuAcceleratorRegistered = false;
        }
        if (this._searchAcceleratorRegistered) {
            Main.wm.removeKeybinding('search-accelerator');
            this._searchAcceleratorRegistered = false;
        }
        this._menuAcceleratorSettings = null;
        this._restoreMenuAccelerator();
        this._button?.destroy();
        this._button = null;
        print(undefined);
    }

    /** Reserve the accelerator and keep a restart-safe backup of displaced settings. */
    _reserveMenuAccelerator() {
        const backup = readMenuShortcutBackup(this._shortcutBackupFile);
        if (backup === null)
            return false;
        const current = this._switchGroupSettings.get_strv(SWITCH_GROUP_KEY);
        const collisions = agentStatusMenuShortcutBindings(current);
        const saved = restoreAgentStatusMenuShortcuts(backup, collisions);
        if (saved.length > 0 && !saveMenuShortcutBackup(this._shortcutBackupFile, saved))
            return false;

        const reserved = withoutAgentStatusMenuShortcuts(current);
        if (reserved.length !== current.length &&
            !this._switchGroupSettings.set_strv(SWITCH_GROUP_KEY, reserved)) {
            log('acc-model-status: unable to reserve Alt+§ in GNOME keybindings');
            return false;
        }
        if (reserved.length !== current.length)
            log('acc-model-status: reserved Alt+§ for the agent status menu');
        return true;
    }

    /** Restore displaced GNOME shortcuts when the menu extension is disabled. */
    _restoreMenuAccelerator() {
        if (!this._switchGroupSettings || !this._shortcutBackupFile)
            return;
        const backup = readMenuShortcutBackup(this._shortcutBackupFile);
        if (backup === null || backup.length === 0)
            return;
        const current = this._switchGroupSettings.get_strv(SWITCH_GROUP_KEY);
        const restored = restoreAgentStatusMenuShortcuts(current, backup);
        if (restored.length !== current.length &&
            !this._switchGroupSettings.set_strv(SWITCH_GROUP_KEY, restored)) {
            log('acc-model-status: unable to restore GNOME group-switch shortcuts');
            return;
        }
        deleteMenuShortcutBackup(this._shortcutBackupFile);
        if (restored.length !== current.length)
            log('acc-model-status: restored GNOME group-switch shortcuts');
    }
}
