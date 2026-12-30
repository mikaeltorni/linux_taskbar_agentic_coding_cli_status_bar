/* acc_guide.js - Right-Ctrl shortcut guide: kitty window helpers and the guide popup content.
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
import {completionCommand} from './acc_completion.js';
import {print} from './acc_trace.js';

const queuedReview = indicator => indicator?.id === 'phrase-automation-jobs' && /\b\d+ queued\b/.test(indicator.label);

const failedJobs = indicator => indicator?.id === 'phrase-automation-jobs' && /\b\d+ failed\b/.test(indicator.label);

const quotaActor = label => label._failoverTile ?? label;

const panelDetails = 'Right-click or Alt+§   Details';

const taskNavigation = searchKey => [
    'Super+§   Cycle unread completions',
    ...(searchKey ? [searchKey + '   Search tasks'] : []),
];


const taskShortcuts = (cell, agent, searchKey) => {
    const lines = [];
    if (Number.isInteger(agent.windowSequence))
        lines.push(cell._amsVisibility === 'Restore' ? 'Click   Focus / minimize' : 'Click   Focus terminal');
    if (agent.unread_completion)
        lines.push('Shift+Click   Mark as read');
    if (cell._amsVisibility)
        lines.push('Ctrl+Click   ' + cell._amsVisibility);
    const registered = completionCommand(agent);
    if (registered)
        lines.push('Alt+Click   Review & finish');
    if (registered && Number.isInteger(agent.windowSequence)) {
        lines.push('Hovered session', 'Super / Ctrl+Super   Preview prompts  ·  Wheel   Scroll',
            'F2   Rename  ·  Shift+F2   Blank title');
        if (agent.note_id || agent.tmux_name)
            lines.push('F3   Review commits');
        lines.push('F4   Review / finish  ·  F5   Copy handoff',
            'F6   Transfer  ·  F7   Batch: all stopped Codex',
            'F8   History  ·  F9   Codex account',
            'F10   Bind directory to phrase',
            'F11   Archive note  ·  F12   Delete note',
            'F2–F12 also work with Super',
            '',
            'Focused terminal (Kitty help)',
            'Ctrl+F1   Commands  ·  Alt+F1   Active harness',
            'Ctrl+Super+← ↑ ↓ →   Focus adjacent terminal',
            '',
            'ACC desktop shortcuts (defaults)',
            'Ctrl+Super+1…0   Focus badge 1–10',
            'Shift+Ctrl+Super+1…0   Focus badge 11–20',
            ...taskNavigation(searchKey),
            'Super+S   Sessions  ·  Super+F   AFK dashboard',
            'Rate-limited terminals: §   Hide  ·  Super+´   Restore');
    }
    if (!cell._amsRecoveryDetail && !cell._amsQuestion)
        lines.push(panelDetails);
    return lines.join('\n');
};


const quotaShortcuts = (quota, actor) => {
    const lines = ['Right-click   Usage details'];
    let provider = false;
    for (const [id, label] of quota._codexTiles) {
        if (quotaActor(label) !== actor || quota._blockedCodexAccounts?.has(id))
            continue;
        if ([...quota._codexTiles.keys()].some(key => key !== id && !quota._blockedCodexAccounts?.has(key)))
            lines.unshift('Click   Cycle account / clear');
        lines.push('Ctrl+Click / Shift+Click   Toggle priority');
        provider = true;
        break;
    }
    if (provider || [...quota._segments.values()].some(label =>
        quotaActor(label) === actor && label.reactive && label._failoverTag))
        lines.push('Alt+Click   Cycle provider (weekly)', 'Super+Alt+Click   Include 5h limits');
    return lines.join('\n');
};


// X11 may pick the stage instead of the client surface. Stop at the first
// visible frame, even when it is an unrelated window covering a terminal.
const guideWindow = (picked, x, y) => {
    for (let actor = picked; actor; actor = actor.get_parent?.()) {
        if (actor.meta_window)
            return actor;
        if (actor === global.stage || actor === global.window_group)
            break;
        if (actor === Main.uiGroup || actor._amsBar || actor === Main.panel)
            return null;
    }
    return global.get_window_actors().reverse().find(actor => {
        const win = actor.meta_window;
        if (!actor.mapped || !win?.showing_on_its_workspace())
            return false;
        const frame = win.get_frame_rect();
        return x >= frame.x && x < frame.x + frame.width &&
            y >= frame.y && y < frame.y + frame.height;
    });
};


const guideAgent = (button, windowActor) => {
    const sequence = windowActor?.meta_window.get_stable_sequence();
    if (!Number.isInteger(sequence))
        return null;
    for (const provider of button._panelProgressPayload?.providers || []) {
        const agent = provider.agents?.find(item => item.windowSequence === sequence);
        if (agent)
            return agent;
    }
    return null;
};


/** Check whether a Shell window actor belongs to Kitty.
 * Parameters: windowActor - possible Meta.WindowActor.
 * Returns: true when the window WM class or instance is kitty.
 */
function isKittyWindow(windowActor) {
    print(`windowActor=${windowActor}`);
    const win = windowActor?.meta_window;
    const wmClass = (win?.get_wm_class?.() ?? '').toLowerCase();
    const wmInstance = (win?.get_wm_class_instance?.() ?? '').toLowerCase();
    const result = wmClass === 'kitty' || wmInstance === 'kitty';
    print(result);
    return result;
}


/** Find the mapped window actor for the currently focused Kitty window.
 * Parameters: none.
 * Returns: focused Kitty Meta.WindowActor, or null when focus is elsewhere.
 */
function focusedKittyWindow() {
    print('parameters=none');
    const focused = global.display?.focus_window;
    const actor = focused
        ? global.get_window_actors().find(item => item.mapped && item.meta_window === focused)
        : null;
    const result = actor && isKittyWindow(actor) ? actor : null;
    print(result);
    return result;
}


// Walk from the picked child to its actual control, including icons inside quota tiles.
const shortcutGuide = (button, quota, picked) => {
    for (let actor = picked; actor; actor = actor.get_parent?.()) {
        if (actor._amsBar) {
            const text = taskShortcuts(actor, actor._amsBar._amsAgent, button._guideSearchKey);
            return [actor, button._searchPopup ? text + '\n↑ ↓   Select  ·  Enter   Focus  ·  Esc   Close' : text];
        }
        if (actor === button._muteButton)
            return [actor, 'Click   ' + actor.accessible_name + '\n' + panelDetails];
        if (actor.has_style_class_name?.('ams-panel-workspace-target'))
            return [actor, 'Click   Toggle hidden tasks\n' + panelDetails];
        if (actor._indicator?.id === 'phrase-automation-jobs') {
            const lines = ['Click   Job details'];
            if (queuedReview(actor._indicator))
                lines.push('Right-click   Review queue');
            if (failedJobs(actor._indicator))
                lines.push('Alt+Right-click   Clear failed');
            return [actor, lines.join('\n')];
        }
        if (actor === button)
            return [actor, [panelDetails, ...taskNavigation(button._guideSearchKey)].join('\n')];
        if (quota?._codexTiles && (actor === quota || [...quota._codexTiles.values(),
            ...quota._segments.values()].some(label => quotaActor(label) === actor)))
            return [actor, quotaShortcuts(quota, actor)];
    }
    return null;
};




/**
 * Render the shortcut-guide label next to its anchor target.
 * Parameters: label - guide label actor; button - status button; target -
 * [anchor, text] pair or null; x - pointer x; y - pointer y.
 * Returns: undefined.
 */
function renderGuideLabel(label, button, target, x, y) {
    if (!target?.[1] || !target[0].mapped || button._taskRename || button._taskConfirmation ||
        button.menu.isOpen || Main.panel.statusArea['agentic-cli-status']?.menu?.isOpen) {
        label.hide();
        return;
    }
    const [anchor, text] = target;
    const content = text + '\n\nRelease RCtrl for plain shortcuts';
    if (label.text !== content)
        label.text = content;
    label.show();
    const [left, top] = anchor.get_transformed_position();
    const [width, height] = anchor.get_transformed_size();
    const monitor = Main.layoutManager.monitors?.find(m =>
        x >= m.x && x < m.x + m.width && y >= m.y && y < m.y + m.height) ??
        Main.layoutManager.findMonitorForActor(anchor);
    const [, w] = label.get_preferred_width(-1);
    const [, h] = label.get_preferred_height(w);
    const above = top - h - 6;
    const center = (Math.max(top, monitor.y) +
        Math.min(top + height, monitor.y + monitor.height) - h) / 2;
    const yPos = anchor?.meta_window ? center : above >= monitor.y ? above : top + height + 6;
    label.set_position(Math.round(Math.max(monitor.x, Math.min(left + (width - w) / 2,
        monitor.x + monitor.width - w))), Math.round(
        Math.max(monitor.y, Math.min(yPos, monitor.y + monitor.height - h))));
    if (Main.uiGroup.get_last_child() !== label)
        Main.uiGroup.set_child_above_sibling(label, null);
}

/**
 * Pick the guide target under the pointer: a panel shortcut, a taskbar agent,
 * or a Kitty window (whose launcher text loads asynchronously).
 * Parameters: extension - status extension; x - pointer x; y - pointer y;
 * state - mutable {target, lastPick, lastAgent, lastKittyKey} guide state;
 * label - guide label actor (for the async kitty render).
 * Returns: undefined; mutates state.
 */
function pickGuideTarget(extension, x, y, state, label) {
    const picked = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
    const button = extension._button;
    const windowActor = guideWindow(picked, x, y);
    const agent = picked?._amsBar?._amsAgent ?? guideAgent(button, windowActor);
    const quota = Main.panel.statusArea['agentic-cli-status'];
    const panelTarget = shortcutGuide(button, quota, picked);
    if (panelTarget) {
        extension._kittyGuideRequest = null;
        state.lastKittyKey = null;
        state.target = panelTarget;
        state.lastPick = picked;
        state.lastAgent = agent;
    } else if (windowActor && agent?.session_id) {
        extension._kittyGuideRequest = null;
        state.lastKittyKey = null;
        if (picked !== state.lastPick || agent !== state.lastAgent || state.target?.[0] !== windowActor) {
            const text = taskShortcuts({}, agent, button._guideSearchKey);
            state.target = [windowActor, 'On the taskbar tile\n' + text];
        }
        state.lastPick = picked;
        state.lastAgent = agent;
    } else {
        const candidateKitty = isKittyWindow(windowActor) ? windowActor : focusedKittyWindow();
        const kittyActor = candidateKitty && !guideAgent(button, candidateKitty)?.session_id
            ? candidateKitty : null;
        const kittyPid = kittyActor?.meta_window?.get_pid?.();
        if (kittyActor && Number.isInteger(kittyPid) && kittyPid > 0) {
            const kittyKey = `${kittyActor.meta_window.get_stable_sequence?.() ?? ''}:${kittyPid}`;
            if (kittyKey !== state.lastKittyKey) {
                state.lastKittyKey = kittyKey;
                state.target = null;
                extension._loadKittyGuide(kittyPid, text => {
                    if (state.lastKittyKey !== kittyKey)
                        return;
                    state.target = text ? [kittyActor, text] : null;
                    renderGuideLabel(label, extension._button, state.target, x, y);
                });
            }
        } else {
            extension._kittyGuideRequest = null;
            state.lastKittyKey = null;
            state.target = null;
        }
        state.lastPick = picked;
        state.lastAgent = agent;
    }
}

export {renderGuideLabel, pickGuideTarget, queuedReview, failedJobs, quotaActor, panelDetails, taskNavigation, taskShortcuts, quotaShortcuts, guideWindow, guideAgent, isKittyWindow, focusedKittyWindow, shortcutGuide};
