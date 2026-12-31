/* acc_button_confirm.js - AccModelStatusButton completion confirmation flow (prototype methods).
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
import {completionCommand, completionErrorMessage} from './acc_completion.js';
import {print} from './acc_trace.js';

    /** Arm an above-instance confirmation containing the task's colored details.
     * Parameters: this - status button; cell - selected instance actor; agent - selected task;
     * provider - task provider; codexInstanceCount - registered account count.
     * Returns: undefined; unregistered tasks do not open a confirmation.
     */
AccModelStatusButton.prototype._showTaskConfirmation = function (cell, agent, provider, codexInstanceCount) {
        print(`this=${this} cell=${cell} agent=${agent} provider=${provider} codexInstanceCount=${codexInstanceCount}`);
        if (!completionCommand(agent)) {
            print(undefined);
            return;
        }
        this._hideTaskConfirmation();
        this._hideTaskHover();
        const content = new St.BoxLayout({vertical: true, reactive: true,
            style_class: 'ams-task-hover-content'});
        const details = this._agentMenuItem(agent, provider, codexInstanceCount, false);
        details.reactive = false;
        details.can_focus = false;
        content.add_child(details);
        content.add_child(new St.Label({text: 'Close this task and mark Done?', reactive: false}));
        content.add_child(new St.Label({text: 'Enter to confirm · Esc to cancel', reactive: false}));
        const actions = new St.BoxLayout({style_class: 'ams-task-confirmation-actions', x_align: Clutter.ActorAlign.END});
        const cancel = new St.Button({label: 'Cancel', style_class: 'button', can_focus: true});
        const confirm = new St.Button({label: 'Close and mark Done', style_class: 'button', can_focus: true});
        cancel.connect('clicked', () => this._hideTaskConfirmation());
        confirm.connect('clicked', () => this._confirmTaskCompletion());
        actions.add_child(cancel);
        actions.add_child(confirm);
        content.add_child(actions);
        const popup = new BoxPointer.BoxPointer(St.Side.BOTTOM, {reactive: true});
        popup.reactive = true;
        popup.add_style_class_name('popup-menu-boxpointer');
        popup.add_style_class_name('ams-task-hover');
        popup.bin.set_child(content);
        this._taskConfirmation = {cell, agent, popup};
        this._taskConfirmationSignal = global.stage.connect('captured-event', (_stage, event) => {
            if (event.type() === Clutter.EventType.KEY_PRESS) {
                const key = event.get_key_symbol();
                if (key === Clutter.KEY_Escape) {
                    this._hideTaskConfirmation();
                    return Clutter.EVENT_STOP;
                }
                if (key === Clutter.KEY_Return || key === Clutter.KEY_KP_Enter) {
                    this._confirmTaskCompletion();
                    return Clutter.EVENT_STOP;
                }
            } else if (event.type() === Clutter.EventType.BUTTON_PRESS) {
                const target = _stage.get_event_actor(event);
                if (!target || (target !== popup && !popup.contains(target)))
                    this._hideTaskConfirmation();
            }
            return Clutter.EVENT_PROPAGATE;
        });
        Main.layoutManager.addChrome(popup);
        popup.setPosition(cell, 0.5);
        popup.open(BoxPointer.PopupAnimation.NONE);
        // Give the popup keyboard input and recognize clicks outside it.
        this._taskConfirmationGrab = Main.pushModal(global.stage, {actionMode: Shell.ActionMode.NORMAL});
        confirm.grab_key_focus();
        // The modal stage receives every press. Drop the parallel X11 stream so
        // a delayed copy of the press cannot dismiss recovery after confirmation.
        this._stopRecoveryX11Clicks();
        print(undefined);
};

    /** Dismiss an armed confirmation, release its input grab and refresh the panel.
     * Parameters: this - status button owning the confirmation.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._hideTaskConfirmation = function () {
        print(`this=${this}`);
        if (this._taskConfirmationSignal) {
            global.stage.disconnect(this._taskConfirmationSignal);
            this._taskConfirmationSignal = null;
        }
        if (this._taskConfirmationGrab) {
            Main.popModal(this._taskConfirmationGrab);
            this._taskConfirmationGrab = null;
        }
        const pending = this._taskConfirmation;
        this._taskConfirmation = null;
        pending?.popup.destroy();
        if (pending && this._recoveryClickId && !Meta.is_wayland_compositor())
            this._watchRecoveryX11Clicks();
        if (pending)
            this._queueRefresh();
        print(undefined);
};

    /** Consume the selected task confirmation once, preserving its recovery popup.
     * Parameters: this - status button owning the confirmation.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._confirmTaskCompletion = function () {
        print(`this=${this}`);
        const pending = this._taskConfirmation;
        if (pending && this._panelRecoveryPopup?.contains(pending.cell))
            this._keepEmptyRecovery = true;
        this._hideTaskConfirmation();
        if (pending)
            this._completeAgent(pending.agent);
        print(undefined);
};

    /** Delegate the selected session to pa's authoritative ownership and completion service.
     * Parameters: this - status button; agent - confirmed task with its stable published session id.
     * Returns: undefined after scheduling completion, showing native failures without reporting success.
     */
AccModelStatusButton.prototype._completeAgent = function (agent) {
        try {
            const argv = completionCommand(agent);
            if (!argv)
                throw new Error('Selected window has no registered session id');
            const process = Gio.Subprocess.new(argv,
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE);
            process.communicate_utf8_async(null, null, (child, result) => {
                try {
                    const [ok, _output, stderr] = child.communicate_utf8_finish(result);
                    if (!ok || !child.get_successful()) {
                        const message = completionErrorMessage(stderr);
                        log(`acc-model-status: confirmed-close failed: ${message}`);
                        Main.notifyError('Could not mark task Done', message);
                    } else {
                        this._queueRefresh();
                    }
                } catch (error) {
                    log(`acc-model-status: confirmed-close failed: ${error.message}`);
                    Main.notifyError('Could not mark task Done', error.message);
                }
            });
        } catch (error) {
            log(`acc-model-status: confirmed-close rejected: ${error.message}`);
            Main.notifyError('Could not mark task Done', error.message);
        }
};

