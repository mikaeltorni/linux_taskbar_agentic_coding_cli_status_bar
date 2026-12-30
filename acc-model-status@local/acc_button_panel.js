/* acc_button_panel.js - AccModelStatusButton panel cells, recovery popup and focus actions (prototype methods).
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
import {findWindowBySequence, hiddenStartupSessionId, isPersistentPanelTaskKey, panelTaskWindowSequence, saveHiddenPanelTasks, saveUnreadStates} from './acc_payload.js';
import {buildPanelTaskCell} from './acc_panel_cell.js';
import {unreadCompletionCount} from './acc_windows.js';
import {print} from './acc_trace.js';

    /** Save an explicit taskbar hide or restore and apply it to the terminal.
     * Parameters: this - status button; key - selected task key; hidden - whether the task belongs in recovery.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._setPanelTaskHidden = function (key, hidden) {
        print(`this=${this} key=${key} hidden=${hidden}`);
        const nextHidden = new Set(this._hiddenPanelTasks);
        if (hidden)
            nextHidden.add(key);
        else
            nextHidden.delete(key);
        if (!this._hiddenPanelFile || !isPersistentPanelTaskKey(key) ||
            saveHiddenPanelTasks(this._hiddenPanelFile, nextHidden)) {
            this._hiddenPanelTasks = nextHidden;
            const sequence = panelTaskWindowSequence(this._panelProgressPayload, key) ??
                this._panelProgressBars.get(key)?._amsAgent.windowSequence;
            const window = findWindowBySequence(sequence);
            if (window) {
                window._accTaskbarHidden = hidden;
                if (!hidden)
                    window.unminimize();
                else if (!window.minimized)
                    window.minimize();
            }
            this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        }
        print(undefined);
};

    /** Keep automatic tiling exclusion in sync, including login windows awaiting task rows.
     * Parameters: this - status button; entries - current panel entries; hidden - saved hidden keys.
     * Returns: undefined after syncing window protection.
     */
AccModelStatusButton.prototype._syncHiddenTaskWindows = function (entries, hidden) {
        print(`this=${this} entries=${JSON.stringify(entries.map(entry => entry.key))} hidden=${JSON.stringify([...hidden])}`);
        const hiddenSequences = new Set(entries.filter(entry => hidden.has(entry.key))
            .map(entry => entry.agent?.windowSequence).filter(Number.isInteger));
        for (const {meta_window: window} of global.get_window_actors()) {
            if (!window)
                continue;
            const startupId = hiddenStartupSessionId(window);
            if (startupId)
                window._accTaskbarHidden = hidden.has(startupId);
            else if (hiddenSequences.has(window.get_stable_sequence()))
                window._accTaskbarHidden = true;
        }
        print(undefined);
};

    /** Toggle the workspace's hidden-task popup, replacing any other workspace.
     * Parameters: this - status button; workspace - clicked workspace number.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._togglePanelRecovery = function (workspace) {
        print(`this=${this} workspace=${workspace}`);
        this._keepEmptyRecovery = false;
        this._recoveryWorkspace = this._recoveryWorkspace === workspace ? null : workspace;
        this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        print(undefined);
};

    /** Bind a task to its terminal, hover controls and progress updates.
     * Parameters: this - status button; entry - provider and terminal; hiddenTask - recovery item;
     * searching - search is active; asking - pinned question.
     * Returns: the registered task cell.
     */
AccModelStatusButton.prototype._buildPanelEntryCell = function (entry, hiddenTask, searching, asking) {
        print(`this=${this} entry=${entry.key} hiddenTask=${hiddenTask} searching=${searching} asking=${asking}`);
        const visibility = asking || searching ? null : hiddenTask ? 'Restore' : 'Hide';
        const cell = buildPanelTaskCell(entry.agent, sequence => {
            if (this._searchPopup)
                this._closeSearch();
            this._focusAgent(sequence, hiddenTask);
        }, visibility ? () => this._setPanelTaskHidden(entry.key, !hiddenTask) : null, asking || hiddenTask,
            (targetCell, agent, provider, count) => this._showTaskConfirmation(targetCell, agent, provider, count),
            agent => this._markPanelTaskRead(agent));
        const bar = cell._amsBar;
        cell._amsVisibility = visibility;
        cell._amsQuestion = asking;
        cell.connect('notify::hover', () => {
            if (!cell.hover && this._panelLayoutDeferred)
                this._queueRefresh();
            this._syncTaskHover(cell, bar._amsAgent, bar._amsProvider, bar._amsInstanceCount);
        });
        cell.connect('destroy', () => {
            if (this._taskHoverCell === cell)
                this._hideTaskHover();
            if (this._taskConfirmation?.cell === cell)
                this._hideTaskConfirmation();
        });
        this._panelProgressBars.set(entry.key, bar);
        print(cell);
        return cell;
};

    /** Place a row of task cells above the taskbar using native Shell chrome.
     * Parameters: this - status button; group - full-height workspace actor; label - workspace label;
     * content - task cells and row heading; questions - whether this is the question row.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._showPanelRecovery = function (group, label, content, questions = false) {
        print(`this=${this} group=${group} label=${label} content=${content} questions=${questions}`);
        const popup = new BoxPointer.BoxPointer(St.Side.BOTTOM, {reactive: true});
        // BoxPointer's constructor params land on its bin; set the actor itself explicitly.
        popup.reactive = true;
        popup.add_style_class_name('popup-menu-boxpointer');
        popup.bin.set_child(content);
        Main.layoutManager.addChrome(popup);
        popup.setPosition(group, 0.1);
        popup.setSourceAlignment(0);
        popup.setArrowActor(label);
        if (questions)
            this._panelQuestionPopup = popup;
        else
            this._panelRecoveryPopup = popup;
        popup.open(BoxPointer.PopupAnimation.NONE);
        // Only a manually opened workspace has outside-click dismissal.
        if (questions) {
            print(undefined);
            return;
        }
        if (this._recoveryClickId)
            global.stage.disconnect(this._recoveryClickId);
        this._recoveryClickId = global.stage.connect('captured-event', (_stage, event) =>
            this._onRecoveryStageEvent(_stage, event));
        if (!this._taskConfirmation && !Meta.is_wayland_compositor())
            this._watchRecoveryX11Clicks();
        print(undefined);
};

    /** Observe clicks that X11 sends straight to application windows.
     * Parameters: this - status button with a recovery popup.
     * Returns: undefined after starting the passive listener.
     */
AccModelStatusButton.prototype._watchRecoveryX11Clicks = function () {
        print(`this=${this}`);
        const executable = this._iconsDir.get_parent().get_child('acc-popup-clicks').get_path();
        let process;
        try {
            process = Gio.Subprocess.new([executable], Gio.SubprocessFlags.STDIN_PIPE |
                Gio.SubprocessFlags.STDOUT_PIPE);
        } catch (error) {
            logError(error, 'acc-model-status: could not watch X11 button presses');
            print(undefined);
            return;
        }
        this._recoveryX11Clicks = process;
        const stream = new Gio.DataInputStream({base_stream: process.get_stdout_pipe()});
        const readClick = (_stream, result) => {
            if (this._recoveryX11Clicks !== process)
                return;
            const [line] = stream.read_line_finish_utf8(result);
            if (line === null)
                return;
            const [x, y] = line.split(' ').map(Number);
            this._dismissRecoveryOutside(global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y));
            if (this._recoveryX11Clicks === process)
                stream.read_line_async(GLib.PRIORITY_DEFAULT, null, readClick);
        };
        stream.read_line_async(GLib.PRIORITY_DEFAULT, null, readClick);
        print(undefined);
};

    /** Stop the passive X11 click listener and invalidate its queued reads.
     * Parameters: this - status button owning the listener.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._stopRecoveryX11Clicks = function () {
        print(`this=${this}`);
        const process = this._recoveryX11Clicks;
        this._recoveryX11Clicks = null;
        process?.force_exit();
        print(undefined);
};

    /** Dismiss the workspace recovery box on any click outside it, keeping the click live.
     * Clicks inside the box or on the taskbar itself (labels toggle, cells act) keep it open.
     * Parameters: this - status button; stage - global stage; event - captured input event.
     * Returns: EVENT_PROPAGATE so the press still reaches the rest of the system.
     */
AccModelStatusButton.prototype._onRecoveryStageEvent = function (stage, event) {
        print(`this=${this} stage=${stage} event=${event}`);
        if (event.type() === Clutter.EventType.BUTTON_PRESS)
            this._dismissRecoveryOutside(stage.get_event_actor(event));
        print(Clutter.EVENT_PROPAGATE);
        return Clutter.EVENT_PROPAGATE;
};

    /** Dismiss recovery when a click lands outside the popup, taskbar and confirmation.
     * Parameters: this - status button; target - actor under the pointer, if any.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._dismissRecoveryOutside = function (target) {
        print(`this=${this} target=${target}`);
        const popup = this._panelRecoveryPopup;
        const confirmation = this._taskConfirmation?.popup;
        const inside = target && (popup?.contains(target) || this._panelProgress?.contains(target) ||
            target === confirmation || confirmation?.contains(target));
        if (popup && !inside) {
            this._keepEmptyRecovery = false;
            this._recoveryWorkspace = null;
            // Rebuild so the popup's tracked cells are released with it.
            this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        }
        print(undefined);
};

    /** Release external task rows before rebuilding or disabling the bar.
     * Parameters: this - status button.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._destroyPanelRecoveryPopup = function () {
        print(`this=${this}`);
        this._stopRecoveryX11Clicks();
        if (this._recoveryClickId) {
            global.stage.disconnect(this._recoveryClickId);
            this._recoveryClickId = null;
        }
        this._panelRecoveryPopup?.destroy();
        this._panelRecoveryPopup = null;
        this._panelQuestionPopup?.destroy();
        this._panelQuestionPopup = null;
        print(undefined);
};

    /** Mark an unread completion as read without focusing or switching to its window.
     * Parameters: this - status button; agent - clicked task agent metadata.
     * Returns: undefined after persisting the read state and refreshing flashing indicators.
     */
AccModelStatusButton.prototype._markPanelTaskRead = function (agent) {
        print(`this=${this} agent=${agent}`);
        const key = String(agent?.session_id || agent?.tmux_name || agent?.key || '');
        if (!key) {
            print(undefined);
            return;
        }
        if (!this._unreadStates)
            this._unreadStates = new Map();
        const previous = this._unreadStates.get(key);
        const wasUnread = Boolean(agent.unread_completion || previous?.unread);
        if (!wasUnread) {
            print(undefined);
            return;
        }
        const phase = String(agent.phase || previous?.phase || '').trim().toUpperCase();
        const hasReadyMarker = Object.prototype.hasOwnProperty.call(agent, 'ready_completed_at');
        const completedAt = hasReadyMarker
            ? String(agent.ready_completed_at || previous?.completedAt || '')
            : String(agent.last_worked_at || previous?.completedAt || '');
        const nextState = hasReadyMarker || previous?.confirmed
            ? {phase, unread: false, confirmed: true, completedAt}
            : {phase, unread: false, completedAt};
        this._unreadStates.set(key, nextState);
        if (this._unreadFile)
            saveUnreadStates(this._unreadFile, this._unreadStates);
        agent.unread_completion = false;
        if (this._panelProgressPayload) {
            this._unreadCount = unreadCompletionCount(this._panelProgressPayload, this._unreadStates);
            if (this.menu?.isOpen && this._updateTaskRows)
                this._updateTaskRows(this._panelProgressPayload);
            this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        } else {
            this._unreadCount = Math.max(0, (this._unreadCount || 0) - 1);
        }
        print(undefined);
};

    /** Focus the selected window or minimize it when clicked again in the hidden tasks menu.
     * Parameters: this - status button; sequence - stable Shell sequence of the selected window;
     * toggleMinimized - whether a focused window should minimize on this click.
     * Returns: undefined after handling the matching live window, if available.
     */
AccModelStatusButton.prototype._focusAgent = function (sequence, toggleMinimized = false) {
        print(`this=${this} sequence=${sequence} toggleMinimized=${toggleMinimized}`);
        const window = findWindowBySequence(sequence);
        if (window?.get_workspace()) {
            this.menu.close();
            if (toggleMinimized && !window.minimized && window === global.display.focus_window) {
                window.minimize();
            } else {
                Main.activateWindow(window);
                const {x, y, width, height} = window.get_frame_rect();
                if (width > 0 && height > 0)
                    Clutter.get_default_backend().get_default_seat()?.warp_pointer(
                        x + Math.floor(width / 2), y + Math.floor(height / 2));
            }
        }
        print(undefined);
};

