/* acc_shortcuts.js - GNOME group-switch accelerator reservation and restart-safe backup for the menu hotkey.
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
import {AGENT_STATUS_MENU_ACCELERATORS} from './acc_constants.js';

/** Return existing group-switch values that collide with Alt+Above_Tab. */
function agentStatusMenuShortcutBindings(bindings) {
    return (Array.isArray(bindings) ? bindings : []).filter(binding =>
        typeof binding === 'string' && AGENT_STATUS_MENU_ACCELERATORS.has(binding.toLowerCase()));
}


/** Remove layout aliases for the accelerator from GNOME's group-switch list. */
function withoutAgentStatusMenuShortcuts(bindings) {
    return (Array.isArray(bindings) ? bindings : []).filter(binding =>
        typeof binding !== 'string' || !AGENT_STATUS_MENU_ACCELERATORS.has(binding.toLowerCase()));
}


/** Restore saved aliases without replacing unrelated group-switch changes. */
function restoreAgentStatusMenuShortcuts(bindings, shortcuts) {
    const restored = Array.isArray(bindings) ? [...bindings] : [];
    const existing = new Set(restored.map(binding => String(binding).toLowerCase()));
    for (const shortcut of agentStatusMenuShortcutBindings(shortcuts)) {
        const normalized = shortcut.toLowerCase();
        if (!existing.has(normalized)) {
            restored.push(shortcut);
            existing.add(normalized);
        }
    }
    return restored;
}


/** Read the extension's persisted list of group-switch aliases to restore. */
function readMenuShortcutBackup(file) {
    if (!file.query_exists(null))
        return [];
    try {
        const [ok, bytes] = file.load_contents(null);
        if (!ok)
            throw new Error('backup file could not be read');
        const parsed = JSON.parse(new TextDecoder().decode(bytes));
        if (!Array.isArray(parsed) || parsed.some(binding => typeof binding !== 'string'))
            throw new Error('backup file has an invalid shape');
        return agentStatusMenuShortcutBindings(parsed);
    } catch (error) {
        logError(error, 'acc-model-status: could not read menu shortcut backup');
        return null;
    }
}


/** Persist only the user's colliding accelerators so Shell restarts can recover. */
function saveMenuShortcutBackup(file, shortcuts) {
    try {
        GLib.mkdir_with_parents(file.get_parent().get_path(), 0o700);
        GLib.file_set_contents(file.get_path(), JSON.stringify(shortcuts));
        GLib.chmod(file.get_path(), 0o600);
        return true;
    } catch (error) {
        logError(error, 'acc-model-status: could not save menu shortcut backup');
        return false;
    }
}


/** Remove the persisted shortcut backup after restoring the user's setting. */
function deleteMenuShortcutBackup(file) {
    try {
        if (file.query_exists(null))
            file.delete(null);
    } catch (error) {
        logError(error, 'acc-model-status: could not remove menu shortcut backup');
    }
}



export {agentStatusMenuShortcutBindings, withoutAgentStatusMenuShortcuts, restoreAgentStatusMenuShortcuts, readMenuShortcutBackup, saveMenuShortcutBackup, deleteMenuShortcutBackup};
