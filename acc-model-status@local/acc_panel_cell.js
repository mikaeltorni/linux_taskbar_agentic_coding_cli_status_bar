/* acc_panel_cell.js - Clickable taskbar cell: shell, provider logo, footer labels and click routing.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Public names are exported
 * at the bottom.
 */

import Clutter from 'gi://Clutter';
import Pango from 'gi://Pango';
import St from 'gi://St';
import {buildPanelDraftIndicator, buildPanelTaskProgress} from './acc_progress.js';
import {print} from './acc_trace.js';

/**
 * Construct the clickable cell shell widget.
 * Parameters: inRecovery - whether the cell is a compact recovery tile;
 * reactive - whether the cell accepts pointer input; actionable - whether it
 * can take keyboard focus. Returns: the configured St.Widget.
 */
function buildPanelCellShell(inRecovery, reactive, actionable) {
    return new St.Widget({
        style_class: 'ams-panel-task-cell',
        layout_manager: new Clutter.BinLayout(),
        width: inRecovery ? 58 : 52,
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
        clip_to_allocation: true,
        reactive,
        can_focus: actionable,
        track_hover: actionable,
    });
}

/** Construct the hidden provider watermark logo.
 * Parameters: width - cell width used as the icon size. Returns: the St.Icon.
 */
function buildPanelTaskLogo(width) {
    return new St.Icon({
        style_class: 'ams-panel-task-logo',
        icon_size: width,
        x_expand: true,
        y_expand: true,
        x_align: Clutter.ActorAlign.CENTER,
        y_align: Clutter.ActorAlign.CENTER,
        reactive: false,
        visible: false,
    });
}

/**
 * Construct the footer row labels and the selection overlay.
 * Parameters: none.
 * Returns: {footer, instance, estimate, runtime, selection} actors.
 */
function buildPanelTaskFooter() {
    const footer = new St.BoxLayout({
        style_class: 'ams-panel-task-footer',
        x_expand: true,
        y_expand: true,
        x_align: Clutter.ActorAlign.FILL,
        y_align: Clutter.ActorAlign.END,
        reactive: false,
    });
    const instance = new St.Label({
        style_class: 'ams-panel-agent-instance',
        text: '',
        visible: false,
        x_align: Clutter.ActorAlign.START,
        y_align: Clutter.ActorAlign.END,
        reactive: false,
    });
    const estimate = new St.Label({
        style_class: 'ams-panel-agent-estimate',
        text: '',
        visible: false,
        x_expand: true,
        x_align: Clutter.ActorAlign.END,
        y_align: Clutter.ActorAlign.END,
        reactive: false,
    });
    estimate.clutter_text.ellipsize = Pango.EllipsizeMode.END;
    const runtime = new St.Label({
        style_class: 'ams-panel-agent-runtime',
        text: '',
        visible: false,
        x_expand: true,
        y_expand: true,
        x_align: Clutter.ActorAlign.CENTER,
        y_align: Clutter.ActorAlign.START,
        reactive: false,
    });
    const draftIndicator = buildPanelDraftIndicator();
    const selection = new St.Widget({
        style_class: 'ams-panel-task-selection',
        x_expand: true,
        y_expand: true,
        x_align: Clutter.ActorAlign.FILL,
        y_align: Clutter.ActorAlign.FILL,
        reactive: false,
        visible: false,
    });
    return {footer, instance, estimate, runtime, draftIndicator, selection};
}

/**
 * Wire the cell's left-click routing: Ctrl toggles hidden, Alt requests
 * completion, Shift marks unread completions read without focusing, plain click
 * focuses the agent's window.
 * Parameters: cell - cell widget; bar - progress bar actor holding the agent;
 * focusAgent - focus callback; toggleHidden - hidden-toggle callback;
 * requestCompletion - completion-request callback; markRead - mark-as-read callback.
 * Returns: undefined.
 */
function connectPanelCellClick(cell, bar, focusAgent, toggleHidden, requestCompletion, markRead = null) {
    print(`cell=${cell} bar=${bar} focusAgent=${focusAgent} toggleHidden=${toggleHidden} requestCompletion=${requestCompletion} markRead=${markRead}`);
    cell.connect('button-press-event', (_cell, event) => {
        if (event.get_button() !== 1)
            return Clutter.EVENT_PROPAGATE;
        const modifiers = event.get_state?.() ?? 0;
        const otherModifiers = (Clutter.ModifierType.CONTROL_MASK || 0) |
            (Clutter.ModifierType.MOD1_MASK || 0) |
            (Clutter.ModifierType.SUPER_MASK || 0) |
            (Clutter.ModifierType.MOD4_MASK || 0);
        if ((modifiers & Clutter.ModifierType.SHIFT_MASK) && !(modifiers & otherModifiers)) {
            if (markRead)
                markRead(bar._amsAgent);
            return Clutter.EVENT_STOP;
        }
        if ((modifiers & Clutter.ModifierType.CONTROL_MASK) && toggleHidden) {
            toggleHidden();
            return Clutter.EVENT_STOP;
        }
        if ((modifiers & Clutter.ModifierType.MOD1_MASK) && requestCompletion) {
            requestCompletion(cell, bar._amsAgent, bar._amsProvider, bar._amsInstanceCount);
            return Clutter.EVENT_STOP;
        }
        const sequence = bar._amsAgent.windowSequence;
        if (Number.isInteger(sequence) && focusAgent)
            focusAgent(sequence);
        return Clutter.EVENT_STOP;
    });
    print(undefined);
}

/**
 * Attach the bar, labels and selection overlay to the cell in paint order.
 * Parameters: cell - cell widget; logo - watermark logo; bar - progress bar;
 * parts - actors from buildPanelTaskFooter. Returns: undefined.
 */
function assemblePanelTaskCell(cell, logo, bar, parts) {
    cell._amsBar = bar;
    cell._amsSelection = parts.selection;
    bar._amsLogo = logo;
    bar._amsInstanceLabel = parts.instance;
    bar._amsEstimateLabel = parts.estimate;
    bar._amsRuntimeLabel = parts.runtime;
    bar._amsDraftIndicator = parts.draftIndicator;
    // Keep the watermark below the fill and both rows of labels.
    cell.add_child(logo);
    cell.add_child(bar);
    parts.footer.add_child(parts.instance);
    parts.footer.add_child(parts.estimate);
    cell.add_child(parts.footer);
    cell.add_child(parts.runtime);
    cell.add_child(parts.draftIndicator);
    cell.add_child(parts.selection);
}

/**
 * Stack runtime, branded progress and the instance and forecast footer in the panel height.
 * Parameters: agent - scoped open-window agent whose bar and timing are displayed;
 * focusAgent - callback activating the scoped window sequence, or null for noninteractive rendering;
 * toggleHidden - callback changing panel visibility, or null for an inert cell;
 * inRecovery - whether to use the larger task cell and logo in the recovery popup;
 * requestCompletion - callback for the selected cell and its current task details;
 * markRead - callback marking an unread completion read without focusing the window.
 * Returns: a fixed-width task tile with retained progress, labels and a selection outline.
 */
function buildPanelTaskCell(agent, focusAgent = null, toggleHidden = null, inRecovery = false, requestCompletion = null, markRead = null) {
    print(`agent=${agent} focusAgent=${focusAgent} toggleHidden=${toggleHidden} inRecovery=${inRecovery} requestCompletion=${requestCompletion} markRead=${markRead}`);
    const actionable = Boolean(focusAgent && Number.isInteger(agent.windowSequence));
    const cell = buildPanelCellShell(inRecovery, Boolean(toggleHidden || requestCompletion || markRead || actionable), actionable);
    const logo = buildPanelTaskLogo(cell.width);
    const bar = buildPanelTaskProgress(agent);
    bar.x_align = Clutter.ActorAlign.CENTER;
    const parts = buildPanelTaskFooter();
    connectPanelCellClick(cell, bar, focusAgent, toggleHidden, requestCompletion, markRead);
    assemblePanelTaskCell(cell, logo, bar, parts);
    print(cell);
    return cell;
}

export {buildPanelCellShell, buildPanelTaskLogo, buildPanelTaskFooter, connectPanelCellClick, assemblePanelTaskCell, buildPanelTaskCell};
