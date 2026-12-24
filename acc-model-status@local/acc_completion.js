/* acc_completion.js - Completion command helpers for marking an agent done.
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
import {print} from './acc_trace.js';

/**
 * Include regular Shell shortcuts in the ACC menu's modal popup grab.
 *
 * Parameters: manager - panel popup manager; isOpen - whether the menu is opening; originalActionMode - the manager's original mode.
 * Returns: undefined after updating the popup action mode.
 */
function setStatusMenuActionMode(manager, isOpen, originalActionMode) {
    manager._grabParams.actionMode = isOpen
        ? originalActionMode | Shell.ActionMode.NORMAL
        : originalActionMode;
    return undefined;
}


/** Build the native completion command from the selected published session identity.
 * Parameters: agent - confirmed panel task with its stable registered session id.
 * Returns: public session-only pa completion argv, or null when the session id is absent.
 */
function completionCommand(agent) {
    print(`agent=${agent}`);
    const sessionId = typeof agent?.session_id === 'string' ? agent.session_id.trim() : '';
    const result = sessionId ? ['pa', 'mark-in-progress-done', '--close-session', sessionId] : null;
    print(result);
    return result;
}


/** Extract the native completion rejection after its diagnostic lines.
 * Parameters: stderr - captured native command error output, or empty text.
 * Returns: its final nonblank message or a useful generic native-failure reason.
 */
function completionErrorMessage(stderr) {
    const result = String(stderr || '').trim().split('\n').at(-1) || 'Native task completion failed';
    return result;
}



export {setStatusMenuActionMode, completionCommand, completionErrorMessage};
