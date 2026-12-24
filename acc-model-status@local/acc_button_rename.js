/* acc_button_rename.js - AccModelStatusButton inline rename editor and category notice (prototype methods).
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
import {CATEGORY_AI_HINT, CATEGORY_NOTICE_MS, RENAME_MATCH_TIMEOUT_MS, STATE_DIR_ENV, TASK_CATEGORIES} from './acc_constants.js';
import {print} from './acc_trace.js';

    /** Release an active rename shortcut and any modal focus it acquired.
     * Parameters: this - status button owning the input handlers.
     * Returns: undefined.
     */
/**
 * Build the category picker row shown below the rename entry.
 * Parameters: none.
 * Returns: {categoryBox, categoryItems} actors.
 */
function buildTaskCategoryBox() {
    const categoryBox = new St.BoxLayout({vertical: true, style_class: 'ams-task-category-box'});
    const categoryRow = new St.BoxLayout({style_class: 'ams-task-category-row'});
    const categoryItems = TASK_CATEGORIES.map((item, index) => {
        // Only Alt+1..Alt+9 exist; later entries render as a bare name.
        const label = index < 9 ? `Alt+${index + 1} ${item.name}` : item.name;
        const tag = new St.Label({
            text: label,
            style_class: 'ams-task-category-item',
            y_align: Clutter.ActorAlign.CENTER,
        });
        tag.set_style(`color: ${item.color};`);
        categoryRow.add_child(tag);
        return tag;
    });
    const categoryHint = new St.Label({
        text: CATEGORY_AI_HINT,
        style_class: 'ams-task-category-hint',
    });
    categoryBox.add_child(categoryRow);
    categoryBox.add_child(categoryHint);
    return {categoryBox, categoryItems};
}

/**
 * Stage-captured key/click handler for an open rename editor: Enter/Escape
 * submit or cancel, Alt+1..9 toggle a category, clicks outside dismiss.
 * Parameters: button - status button; sessionId - stable ACC session id;
 * entry - the rename entry; editor - rename state object; categoryItems -
 * category tag actors; popup - owning popup actor.
 * Returns: the captured-event callback.
 */
function taskRenameEventHandler(button, sessionId, entry, editor, categoryItems, popup) {
    return (_stage, event) => {
        if (event.type() === Clutter.EventType.KEY_PRESS) {
            const key = event.get_key_symbol();
            if (key === Clutter.KEY_Return || key === Clutter.KEY_KP_Enter) {
                button._finishTaskRename(sessionId, entry.get_text(), editor.category || null);
                return Clutter.EVENT_STOP;
            }
            if (key === Clutter.KEY_Escape) {
                button._finishTaskRename(sessionId, '', null);
                return Clutter.EVENT_STOP;
            }
            if ((event.get_state() & Clutter.ModifierType.MOD1_MASK) &&
                key >= Clutter.KEY_1 && key <= Clutter.KEY_9) {
                const index = key - Clutter.KEY_1;
                if (index < TASK_CATEGORIES.length) {
                    const picked = TASK_CATEGORIES[index].name;
                    editor.category = editor.category === picked ? null : picked;
                    categoryItems.forEach((tag, tagIndex) => {
                        if (tagIndex === index && editor.category)
                            tag.add_style_class_name('ams-task-category-selected');
                        else
                            tag.remove_style_class_name('ams-task-category-selected');
                    });
                    print(`category=${editor.category}`);
                }
                return Clutter.EVENT_STOP;
            }
        } else if (event.type() === Clutter.EventType.BUTTON_PRESS) {
            const target = _stage.get_event_actor(event);
            if (target !== popup && (!target || !popup.contains(target))) {
                button._hideTaskHover();
                return Clutter.EVENT_STOP;
            }
        }
        return Clutter.EVENT_PROPAGATE;
    };
}

AccModelStatusButton.prototype._releaseTaskRename = function () {
        print(`this=${this}`);
        this._endTaskRename();
        const binding = this._taskRenameBinding;
        this._taskRenameBinding = null;
        if (binding) {
            global.display.disconnect(binding.signal);
            for (const action of binding.actions.keys()) {
                global.display.ungrab_accelerator(action);
                Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NONE);
            }
        }
        print(undefined);
};

    /** Restore the title label in place and release modal keyboard focus.
     * Parameters: this - status button owning the editor.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._endTaskRename = function () {
        print(`this=${this}`);
        const editor = this._taskRename;
        if (editor?.grab) {
            global.stage.disconnect(editor.signal);
            editor.label.visible = true;
            editor.entry.destroy();
            editor.categoryBox?.destroy();
            editor.popup.reactive = editor.wasReactive;
            Main.popModal(editor.grab);
        }
        this._taskRename = null;
        print(undefined);
};

    /** Bind Shell-owned console shortcuts for the currently hovered tile.
     * Parameters: this - status button; label - preview title actor; agent - hovered task;
     * sessionId - stable ACC session id.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._watchTaskKeys = function (label, agent, sessionId) {
        print(`this=${this} label=${label} agent=${agent} sessionId=${sessionId}`);
        const actions = new Map();
        const keys = new Map([
            ['F2', 'rename'], ['<Shift>F2', 'clear'], ['F3', 'review'],
            ['<Super>F2', 'rename'], ['<Super><Shift>F2', 'clear'], ['<Super>F3', 'review'],
        ]);
        for (const [key, operation] of keys) {
            const action = global.display.grab_accelerator(key, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
            if (action) {
                actions.set(action, operation);
                Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NORMAL);
            }
        }
        if (actions.size) {
            const signal = global.display.connect('accelerator-activated', (_display, selected) => {
                const operation = actions.get(selected);
                if (!operation || !this._taskHoverPointerActive() || this._taskRename || this._taskConfirmation)
                    return;
                if (operation === 'review') {
                    const identity = this._taskHoverAgent.note_id || this._taskHoverAgent.tmux_name;
                    if (identity)
                        this._sendTaskbarInput(identity);
                } else {
                    this._beginTaskRename(this._taskRenameBinding.label, sessionId, operation === 'clear');
                }
            });
            this._taskRenameBinding = {actions, signal, label, sessionId, sequence: agent.windowSequence};
        }
        print(undefined);
};

    /** Replace the title label with a focused entry in the existing hover row.
     * Below the entry a category row shows Alt+1..Alt+9 picks; pressing one
     * selects the category without editing the draft. When none is picked,
     * ACC's rename command lets the AI classify the new title with the
     * session's prompt history.
     * Parameters: this - status button; label - current title actor; sessionId - stable ACC session id;
     * clear - whether to open with an empty draft.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._beginTaskRename = function (label, sessionId, clear) {
        print(`this=${this} label=${label} sessionId=${sessionId} clear=${clear}`);
        const editor = this._taskRename = {};
        const grab = Main.pushModal(global.stage, {actionMode: Shell.ActionMode.POPUP});
        if (!(grab.get_seat_state() & Clutter.GrabState.KEYBOARD)) {
            Main.popModal(grab);
            this._taskRename = null;
            print(undefined);
            return;
        }

        this._publishTaskHotkeyTarget();
        const popup = this._taskHoverPopup || this._panelRecoveryPopup;
        const wasReactive = popup.reactive;
        const entry = new St.Entry({
            text: clear ? '' : label.text,
            accessible_name: 'Task title',
            style_class: 'ams-task-title-entry',
            y_align: Clutter.ActorAlign.CENTER,
            width: Math.max(120, label.width),
            can_focus: true,
        });
        const row = label.get_parent();
        row.insert_child_at_index(entry, row.get_children().indexOf(label));
        label.visible = false;
        popup.reactive = true;
        // The reconfiguring component: category hotkeys sit directly below the
        // rename entry, with the AI-fallback note under them.
        const {categoryBox, categoryItems} = buildTaskCategoryBox();
        const content = row.get_parent();
        const siblings = content.get_children();
        content.insert_child_at_index(categoryBox, Math.max(0, siblings.indexOf(row) + 1));
        const signal = global.stage.connect('captured-event',
            taskRenameEventHandler(this, sessionId, entry, editor, categoryItems, popup));
        Object.assign(editor, {grab, signal, entry, label, popup, wasReactive, categoryBox, categoryItems, category: null});
        entry.clutter_text.grab_key_focus();
        entry.clutter_text.set_selection(0, -1);
        print(undefined);
};

    /** Restore the hover title and send any draft to ACC with its live window association.
     * Parameters: this - status button; sessionId - stable ACC id; draft - submitted title or empty on cancel;
     * category - category picked with Alt+1..Alt+9, or null to let the AI classify the draft.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._finishTaskRename = function (sessionId, draft, category = null) {
        print(`this=${this} sessionId=${sessionId} draft=${draft} category=${category}`);
        const {label, sequence} = this._taskRenameBinding;
        const submit = Boolean(draft.trim());
        if (submit && sequence !== undefined) {
            this._taskRenameWindows ??= new Map();
            this._taskRenameWindows.set(sessionId, {
                sequence, previousTitle: label.text, expiresAt: Date.now() + RENAME_MATCH_TIMEOUT_MS,
            });
        }
        this._endTaskRename();
        if (!this._taskHoverPointerActive())
            this._hideTaskHover();
        else
            this._publishTaskHotkeyTarget();
        if (submit)
            this._renameTask(sessionId, draft, category);
        print(undefined);
};

    /** Run ACC's public session rename command and report failures.
     * The resolved category is read back from stdout so the hover popup can
     * flash it at its top-left corner, whether it was picked with Alt+number
     * or chosen by the AI.
     * Parameters: this - status button; sessionId - stable ACC id; draft - submitted title;
     * category - picked category or null for the AI classification.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._renameTask = function (sessionId, draft, category = null) {
        print(`this=${this} sessionId=${sessionId} draft=${draft} category=${category}`);
        const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
        const claim = this._taskRenameWindows?.get(sessionId);
        const failed = message => {
            if (claim && this._taskRenameWindows?.get(sessionId) === claim)
                this._taskRenameWindows.delete(sessionId);
            Main.notifyError('Could not rename task', message);
            this._queueRefresh();
        };
        try {
            const launcher = new Gio.SubprocessLauncher({
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
            });
            launcher.setenv(STATE_DIR_ENV, this._file.get_parent().get_path(), true);
            const argv = [acc, 'sessions', 'rename'];
            if (category)
                argv.push('--category', category);
            argv.push('--', sessionId, draft);
            const child = launcher.spawnv(argv);
            child.communicate_utf8_async(null, null, (process, result) => {
                try {
                    const [success, stdout, stderr] = process.communicate_utf8_finish(result);
                    if (!process.get_successful()) {
                        failed(String(stderr || '').trim().split('\n').at(-1) || 'ACC rename failed');
                        return;
                    }
                    const lines = String(stdout || '').split('\n');
                    const reported = (lines.find(line => line.startsWith('category=')) || '')
                        .slice('category='.length).trim();
                    const source = (lines.find(line => line.startsWith('category_source=')) || '')
                        .slice('category_source='.length).trim();
                    this._showTaskCategoryNotice(reported, category, source);
                    this._queueRefresh();
                } catch (error) {
                    failed(error.message);
                }
            });
        } catch (error) {
            failed(error.message);
        }
        print(undefined);
};

    /** Flash the chosen category briefly at the top-left of the hover popup.
     * Parameters: this - status button; category - resolved category, possibly empty;
     * manual - the category picked with Alt+number, or null when none was picked;
     * source - the rename command's category_source (manual, title, ai or fallback).
     * Returns: undefined.
     */
AccModelStatusButton.prototype._showTaskCategoryNotice = function (category, manual, source = '') {
        print(`this=${this} category=${category} manual=${manual} source=${source}`);
        const popup = this._taskHoverPopup;
        if (!popup || !category)
            return;
        const color = TASK_CATEGORIES.find(item => item.name === category)?.color || '#cbd5e1';
        const text = manual ? `Category: ${category}`
            : source === 'ai' ? `AI picked: ${category}`
            : `Category: ${category} (from the new title)`;
        const notice = new St.Label({
            text,
            style_class: 'ams-task-category-notice',
        });
        notice.set_style(`color: ${color};`);
        popup.bin.get_child().insert_child_at_index(notice, 0);
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, CATEGORY_NOTICE_MS, () => {
            notice.destroy();
            return GLib.SOURCE_REMOVE;
        });
        print(undefined);
};

