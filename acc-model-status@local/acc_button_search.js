/* acc_button_search.js - AccModelStatusButton agent search bar (prototype methods).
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
import {parseAgentSearchQuery} from './acc_windows.js';
import {print} from './acc_trace.js';

    /** Open the search bar when closed, close it when already open.
     * Parameters: this - status button owning the search overlay.
     * Returns: undefined.
     */
/**
 * Build the search bar popup with its entry and empty-status label.
 * Parameters: width - popup width in pixels.
 * Returns: {popup, entry, status} actors.
 */
function buildSearchBarPopup(width) {
    const popup = new St.BoxLayout({style_class: 'ams-search-bar', reactive: true, width});
    const entry = new St.Entry({
        hint_text: 'Search agents…',
        accessible_name: 'Search agents',
        can_focus: true,
        x_expand: true,
        style_class: 'ams-search-entry',
    });
    const status = new St.Label({
        text: 'No results',
        style_class: 'ams-search-empty',
        visible: false,
        y_align: Clutter.ActorAlign.CENTER,
    });
    popup.add_child(entry);
    popup.add_child(status);
    return {popup, entry, status};
}

/**
 * Place the search popup above or below the panel button.
 * Parameters: popup - search bar actor; monitor - its monitor; button -
 * status button; width - popup width. Returns: undefined.
 */
function positionSearchPopup(popup, monitor, button, width) {
    const [, panelY] = button.get_transformed_position();
    const panelHeight = button.get_height();
    const [, barHeight] = popup.get_preferred_height(width);
    const bottomPanel = panelY + panelHeight / 2 > monitor.y + monitor.height / 2;
    popup.set_position(
        Math.round(monitor.x + (monitor.width - width) / 2),
        Math.round(bottomPanel ? panelY - barHeight - 6 : panelY + panelHeight + 6),
    );
}

/**
 * Stage-captured handler while the search bar is open: Escape closes, Enter
 * activates the selection, Up/Down move it, clicks outside dismiss.
 * Parameters: button - status button; popup - search bar actor.
 * Returns: the captured-event callback.
 */
function searchStageEventHandler(button, popup) {
    return (_stage, event) => {
        if (event.type() === Clutter.EventType.KEY_PRESS) {
            const key = event.get_key_symbol();
            if (key === Clutter.KEY_Escape) {
                button._closeSearch();
                return Clutter.EVENT_STOP;
            }
            if (key === Clutter.KEY_Return || key === Clutter.KEY_KP_Enter) {
                button._activateSearchSelection();
                return Clutter.EVENT_STOP;
            }
            if (key === Clutter.KEY_Up || key === Clutter.KEY_Down) {
                button._moveSearchSelection(key === Clutter.KEY_Up ? -1 : 1);
                return Clutter.EVENT_STOP;
            }
        } else if (event.type() === Clutter.EventType.BUTTON_PRESS) {
            const target = global.stage.get_event_actor(event);
            if (!target || (!popup.contains(target) && !button._panelProgress?.contains(target))) {
                button._closeSearch();
                return Clutter.EVENT_STOP;
            }
        }
        return Clutter.EVENT_PROPAGATE;
    };
}

/**
 * Re-filter the panel rows when the search text changes.
 * Parameters: button - status button; entry - search entry actor.
 * Returns: the text-changed callback.
 */
function searchTextChangedHandler(button, entry) {
    return () => {
        button._searchTokens = parseAgentSearchQuery(entry.get_text());
        button._searchIndex = -1;
        button._updatePanelProgress(button._panelProgressPayload, button._panelProgressStale, true);
    };
}

AccModelStatusButton.prototype._toggleSearch = function () {
        print(`this=${this}`);
        if (this._searchPopup)
            this._closeSearch();
        else
            this._openSearch();
        print(undefined);
};

    /** Open and focus a compact search bar centered on the taskbar monitor.
     * Parameters: this - status button owning the search bar.
     * Returns: undefined after opening, or unchanged if no monitor or grab is available.
     */
AccModelStatusButton.prototype._openSearch = function () {
        print(`this=${this}`);
        const monitor = Main.layoutManager.findMonitorForActor(this);
        if (!monitor) {
            print(undefined);
            return;
        }

        this.menu.close();
        const width = Math.min(380, monitor.width - 16);
        const {popup, entry, status} = buildSearchBarPopup(width);
        Main.layoutManager.addTopChrome(popup);
        positionSearchPopup(popup, monitor, this, width);
        const grab = Main.pushModal(global.stage, {actionMode: Shell.ActionMode.POPUP});
        if (!(grab.get_seat_state() & Clutter.GrabState.KEYBOARD)) {
            Main.popModal(grab);
            popup.destroy();
            log('acc-model-status: search bar needs a keyboard grab; not opened');
            print(undefined);
            return;
        }

        this._searchPopup = popup;
        this._searchStatus = status;
        this._searchGrab = grab;
        this._searchTokens = [];
        this._searchIndex = -1;
        entry.clutter_text.connect('text-changed', searchTextChangedHandler(this, entry));
        this._searchStageSignal = global.stage.connect('captured-event', searchStageEventHandler(this, popup));
        entry.clutter_text.grab_key_focus();
        this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        log('acc-model-status: agent search bar opened');
        print(undefined);
};

    /** Release the search bar and restore normal taskbar visibility.
     * Parameters: this - status button owning the search bar; restorePanel - repaint the panel after closing.
     * Returns: undefined after closing, or unchanged if already closed.
     */
AccModelStatusButton.prototype._closeSearch = function (restorePanel = true) {
        print(`this=${this} restorePanel=${restorePanel}`);
        if (this._searchPopup) {
            global.stage.disconnect(this._searchStageSignal);
            Main.popModal(this._searchGrab);
            this._searchPopup.destroy();
            this._searchStageSignal = 0;
            this._searchGrab = null;
            this._searchPopup = null;
            this._searchStatus = null;
            this._searchTokens = [];
            this._searchMatches = [];
            this._searchIndex = -1;
            if (restorePanel)
                this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        }
        print(undefined);
};

    /** Move the keyboard highlight through the current matches.
     * Parameters: this - status button with an open search bar; delta - -1 or +1.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._moveSearchSelection = function (delta) {
        print(`this=${this} delta=${delta}`);
        const count = this._searchMatches?.length || 0;
        if (count === 0) {
            print(undefined);
            return;
        }
        this._searchIndex = Math.min(count - 1, Math.max(0, this._searchIndex + delta));
        this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale);
        print(undefined);
};

    /** Activate the highlighted match or the first match and close the bar.
     * Parameters: this - status button with an open search bar.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._activateSearchSelection = function () {
        print(`this=${this}`);
        const sequence = this._searchMatches[Math.max(0, this._searchIndex)]?.agent.windowSequence;
        if (Number.isInteger(sequence)) {
            this._closeSearch();
            this._focusAgent(sequence);
        }
        print(undefined);
};

