/* acc_progress.js - Task progress bars and menu cell text: fractions, colors, pulse/flash opacities, paint and cell builders.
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
import {PHASE_COLORS, TASK_CATEGORIES} from './acc_constants.js';
import {agentPhaseBadgeColor, agentPhaseBadgeText, displayedPhase, modelCapacityElapsed, phaseColor} from './acc_format.js';

/** Return measured task progress independently of conversational completion.
 * Parameters: agent - scoped payload row.
 * Returns: a bounded measured fraction, or null when unavailable.
 */
function taskProgressValue(agent) {
    print(`agent=${agent}`);
    const ready = agent.workflow?.task_complete !== false && (agent.unread_completion ||
        (String(agent.phase || '').toUpperCase() === 'DONE' && agent.ready_completed_at));
    const value = agent.workflow?.fraction;
    const result = !ready && typeof value === 'number' && Number.isFinite(value)
        ? Math.max(0, Math.min(1, value)) : null;
    print(result);
    return result;
}


/**
 * Resolve measured progress for a compact panel bar, retaining confirmed finishes.
 * Parameters: agent - scoped open-window agent with published workflow data.
 * Returns: a fraction from zero to one, or null when progress is unavailable.
 */
function panelTaskProgressValue(agent) {
    print(`agent=${agent}`);
    const result = agent.workflow?.task_complete !== false && (agent.unread_completion ||
        (String(agent.phase || '').toUpperCase() === 'DONE' && agent.ready_completed_at))
        ? 1 : agent.workflow?.available === false ? null : taskProgressValue(agent);
    print(result);
    return result;
}


/**
 * Identify a published agent waiting for the user's answer.
 * Parameters: agent - published agent row or null.
 * Returns: true when the session is paused at an input question.
 */
function panelAgentAwaitingAnswer(agent) {
    print(`agent=${agent}`);
    const result = agent?.phase === 'ATTN' && agent.phase_reason === 'awaiting-user-answer';
    print(result);
    return result;
}


/**
 * Paint measured progress colors, lightening unread ready fills toward white.
 * Parameters: fraction - bounded progress or null; ready - unopened completion;
 * now - epoch milliseconds for the three-second pulse; agent - published state.
 * Returns: red, green and blue byte values for the progress color.
 */
function panelProgressColor(fraction, ready = false, now = Date.now(), agent = null) {
    print(`fraction=${fraction} ready=${ready} now=${now} agent=${agent}`);
    const interaction = agent?.workflow?.interaction?.mode === 'question';
    const red = [239, 68, 68];
    const green = [34, 197, 94];
    const interrupted = String(agent?.phase || '').trim().toUpperCase() === 'INTERRUPTED';
    const asking = panelAgentAwaitingAnswer(agent);
    const stateColor = asking || interaction || interrupted || (!ready && fraction !== null)
        ? panelProgressStateColor(agent) : null;
    const base = stateColor || (fraction === null ? [48, 52, 64] :
        red.map((channel, index) => Math.round(channel + (green[index] - channel) * fraction)));
    const wave = ready && !interrupted && !interaction && !asking ? panelProgressWave(now) : 0;
    const result = base.map(channel => Math.round(channel + (255 - channel) * wave));
    print(result);
    return result;
}


/**
 * Match provider waits, drafts and interrupted fills to the shared badge palette.
 * Parameters: agent - published agent state, or null for ordinary progress.
 * Returns: state RGB bytes, or null to retain the measured progress gradient.
 */
function panelProgressStateColor(agent) {
    print(`agent=${agent}`);
    const phase = displayedPhase(agent);
    const hex = panelAgentAwaitingAnswer(agent) ? PHASE_COLORS.ATTN : agent?.workflow?.interaction?.mode === 'question'
        ? PHASE_COLORS[agent.workflow.interaction.state === 'complete' ? 'ANSWERED' : 'QUESTION']
        : ['RATE', 'DRAFT', 'INTERRUPTED'].includes(phase) ? PHASE_COLORS[phase] : null;
    const result = hex ? [1, 3, 5].map(offset => parseInt(hex.slice(offset, offset + 2), 16)) : null;
    print(result);
    return result;
}


/**
 * Sample the shared zero-to-one-to-zero pulse over three seconds.
 * Parameters: now - epoch milliseconds.
 * Returns: the brightness wave from zero to one.
 */
function panelProgressWave(now) {
    const result = (1 - Math.cos(2 * Math.PI * (now % 3000) / 3000)) / 2;
    return result;
}


/**
 * Flash an active workflow segment toward white on the shared three-second wave.
 * Parameters: color - the segment's steady "r, g, b" phase color; alpha - its base style alpha;
 *     now - epoch milliseconds for the pulse wave.
 * Returns: a background-color style string lightened toward white while active.
 */
function taskSegmentFlashStyle(color, alpha, now) {
    print(`color=${color} alpha=${alpha} now=${now}`);
    const wave = panelProgressWave(now);
    const mixed = String(color).split(',').map(channel =>
        Math.round(Number(channel) + (255 - Number(channel)) * 0.85 * wave));
    const result = `background-color: rgba(${mixed.join(', ')}, ${alpha + (0.66 - alpha) * wave});`;
    print(result);
    return result;
}


/**
 * Classify an agent whose current turn is actively doing work.
 * Parameters: agent - published open-window agent state.
 * Returns: true only for an active running turn.
 */
function panelProgressUnderway(agent) {
    const result = agent.run_active === true && String(agent.phase || '').toUpperCase() === 'RUNNING';
    return result;
}


/**
 * Identify a goal being pursued by an active running turn.
 * Parameters: agent - published agent state, or null.
 * Returns: true when the bar needs a purple goal edge.
 */
function panelProgressGoalActive(agent) {
    const result = Boolean(agent?.goal_active && panelProgressUnderway(agent));
    return result;
}


/**
 * Dim running bars while keeping ready bars fully opaque for color pulses.
 * Parameters: underway - whether the turn is active; now - epoch milliseconds;
 * stale - whether the snapshot is out of date; ready - unopened completion.
 * Returns: compositor opacity from 0 to 255, steadily dim when stale.
 */
function panelProgressOpacity(underway, now, stale, ready = false) {
    const alpha = underway && !ready ? 1 - 0.7 * panelProgressWave(now) : 1;
    const result = stale ? 128 : Math.round(255 * alpha);
    return result;
}


/**
 * Pulse question and running hosts while goal hosts keep a steady border.
 * Parameters: agent - published agent; now - animation time; stale - old data;
 * ready - unread completion flag.
 * Returns: compositor opacity byte, preserving ordinary and stale behavior.
 */
function panelProgressHostOpacity(agent, now, stale, ready) {
    print(`agent=${agent} now=${now} stale=${stale} ready=${ready}`);
    const asking = panelAgentAwaitingAnswer(agent);
    const result = panelProgressGoalActive(agent) ? (stale ? 128 : 255) :
        panelProgressOpacity(asking || panelProgressUnderway(agent), now, stale, ready && !asking);
    print(result);
    return result;
}


/**
 * Pulse the background logo with its tile's flash, keeping the instance number steady.
 * Parameters: agent - published agent; baseOpacity - the logo's subdued base opacity (tinted 104, neutral 62); now - animation epoch milliseconds; stale - old data; ready - unread completion flag.
 * Returns: compositor opacity byte for the logo actor on the same three-second wave as its bar.
 */
function panelLogoFlashOpacity(agent, baseOpacity, now, stale, ready) {
    print(`agent=${agent} baseOpacity=${baseOpacity} now=${now} stale=${stale} ready=${ready}`);
    const asking = panelAgentAwaitingAnswer(agent);
    const underway = asking || panelProgressUnderway(agent);
    let result;
    if (stale)
        result = baseOpacity / 2;
    else if (panelProgressGoalActive(agent))
        result = baseOpacity;
    else if (underway && !ready)
        result = Math.round(baseOpacity * (1 - 0.7 * panelProgressWave(now)));
    else if (ready && !asking)
        result = Math.round(baseOpacity + (255 - baseOpacity) * panelProgressWave(now));
    else
        result = baseOpacity;
    print(result);
    return result;
}


/**
 * Paint the measured progress track and fill.
 * Parameters: area - taskbar DrawingArea carrying its current agent.
 * Returns: undefined after releasing the Cairo drawing context.
 */
function paintPanelTaskProgress(area) {
    print(`area=${area}`);
    const [width, height] = area.get_surface_size();
    const context = area.get_context();
    const fillWidth = Math.max(0, width - 2);
    const fillHeight = Math.max(0, height - 3);
    const fraction = panelTaskProgressValue(area._amsAgent);
    const ready = area._amsAgent.unread_completion === true && !area._amsStale;
    const fillAlpha = panelProgressGoalActive(area._amsAgent) && !area._amsStale ?
        panelProgressOpacity(true, area._amsPulseAt ?? Date.now(), false, ready) / 255 : 1;
    const color = panelProgressColor(fraction, ready, area._amsPulseAt ?? Date.now(), area._amsAgent)
        .map(channel => channel / 255);
    context.setSourceRGBA(...color, (fraction === null ? 0.45 : 0.22) * fillAlpha);
    context.rectangle(1, 1, fillWidth, fillHeight);
    context.fill();
    if (fraction !== null && fraction > 0) {
        context.setSourceRGBA(...color, fraction === 1 ? 1 : 0.72 * fillAlpha);
        context.rectangle(1, 1, fillWidth * fraction, fillHeight);
        context.fill();
    }
    context.$dispose();
    print(undefined);
}


/**
 * Build a 50x8 progress fill with two pixels of bottom drawing room.
 * Parameters: agent - scoped open-window agent.
 * Returns: a DrawingArea showing actual progress on its next repaint.
 */
function buildPanelTaskProgress(agent) {
    const area = new St.DrawingArea({
        style_class: 'ams-panel-progress-bar',
        width: 52, height: 11,
        reactive: false,
        y_align: Clutter.ActorAlign.CENTER,
    });
    area._amsAgent = agent;
    area.connect('repaint', paintPanelTaskProgress);
    return area;
}


/**
 * Read seconds remaining until a rate-limited instance can launch.
 * Parameters: agent - published row with optional queued_reset_at; now - reference epoch milliseconds.
 * Returns: remaining seconds, or null when no future reset is published.
 */
function panelResetRemainingSeconds(agent, now) {
    const resetAt = Date.parse(agent && agent.queued_reset_at || '');
    const result = !Number.isNaN(resetAt) && resetAt > now ? (resetAt - now) / 1000 : null;
    return result;
}


/**
 * Report work that has already finished, including a completed workflow plan.
 * Parameters: agent - published row with phase, completion, capacity and workflow counts.
 * Returns: true when the task is done and must not be presented as waiting to start.
 */
function taskMarkedDone(agent) {
    print(`agent=${agent}`);
    const phase = String(agent?.phase || '').trim().toUpperCase();
    const completed = agent?.workflow?.phase_completed;
    const total = agent?.workflow?.phase_total;
    const workflowDone = Number.isInteger(completed) && Number.isInteger(total) &&
        total > 0 && completed >= total;
    const result = agent?.model_at_capacity !== true && agent?.workflow?.task_complete !== false &&
        (phase === 'DONE' || Boolean(agent?.ready_completed_at) || workflowDone);
    print(result);
    return result;
}


/**
 * Read the launch wait only for an instance that has not started and has not finished.
 * Parameters: agent - published row; now - reference epoch milliseconds.
 * Returns: seconds until launch, or null when this row is running, done, or has no reset.
 */
function panelLaunchWaitSeconds(agent, now) {
    const remaining = panelResetRemainingSeconds(agent, now);
    const result = remaining !== null && !taskMarkedDone(agent) && !panelProgressUnderway(agent)
        ? remaining : null;
    return result;
}


/**
 * Format a common cell forecast, including retained Harbor terminal status.
 * A future launch countdown replaces this lower label, so time left stays off the bottom.
 * Parameters: agent - common panel task with an ACC estimate or independent Harbor forecast.
 * Returns: compact agent duration or Harbor forecast/status text, or empty text.
 */
const panelAgentEstimateText = (agent) => {
    if (agent.harbor)
        return formatHarborEstimate(agent.harbor);
    const label = panelLaunchWaitSeconds(agent, Date.now()) === null &&
        panelProgressUnderway(agent) && agent.task_time_estimate?.status === 'estimated'
        ? taskEstimateText(agent) : '';
    const duration = label.match(/^[~<>≤≥]?\s*(?:\d+h(?:\s*\d+m)?|\d+m)/)?.[0] || '';
    const text = duration.replace(/\s+/g, '');
    return text;
};


/**
 * Format a known nonnegative runtime in hours and whole minutes.
 * Parameters: seconds - elapsed or recorded active seconds, or an unavailable value.
 * Returns: HH:MM text without seconds, or empty text when the duration is unknown.
 */
function formatPanelRunDuration(seconds) {
    let text = '';
    if (typeof seconds === 'number' && Number.isFinite(seconds) && seconds >= 0) {
        const totalMinutes = Math.floor(seconds / 60);
        const hours = Math.floor(totalMinutes / 60);
        text = `${String(hours).padStart(2, '0')}:${String(totalMinutes % 60).padStart(2, '0')}`;
    }
    return text;
}


/**
 * Format the upper label for a Harbor job or ACC task.
 * Parameters: agent - panel task with run, finish and work timestamps or Harbor counts;
 * now - reference epoch milliseconds, defaulting to the current clock.
 * Returns: Harbor counts, pending input, active or paused runtime, launch countdown, idle age, or empty text.
 */
const panelAgentRuntimeText = (agent, now = Date.now()) => {
    print(`agent=${agent} now=${now}`);
    let text;
    if (agent.harbor)
        text = harborCountText(agent.harbor);
    else if (panelAgentAwaitingAnswer(agent))
        text = 'INPUT';
    else {
        const remaining = panelLaunchWaitSeconds(agent, now);
        const paused = modelCapacityElapsed(agent);
        if (remaining !== null)
            text = `-${formatPanelRunDuration(Math.max(remaining, 60))}`;
        else if (paused !== null)
            text = formatPanelRunDuration(paused);
        else if (panelProgressUnderway(agent)) {
            const started = Date.parse(agent.run_started_at || '');
            const seconds = Number.isFinite(started)
                ? Math.max(0, (now - started) / 1000)
                : agent.task_time_estimate?.observed_active_seconds;
            text = formatPanelRunDuration(seconds);
        } else {
            text = panelAgentIdleAge(agent, now).text;
        }
    }
    print(text);
    return text;
};


/**
 * Match the CLI's compact completion age for a confirmed Ready task.
 * Parameters: completedAt - parsed completion epoch milliseconds; now - reference epoch milliseconds;
 * ready - whether this turn finished the task.
 * Returns: compact completion age or empty text.
 */
const panelCompletionAgeText = (completedAt, now, ready) => {
    if (!ready || !Number.isFinite(completedAt) || completedAt > now)
        return '';
    const seconds = Math.floor((now - completedAt) / 1000);
    if (seconds < 60)
        return `${seconds}s ago`;
    if (seconds < 3600)
        return `${Math.floor(seconds / 60)}m ago`;
    if (seconds < 86400)
        return `${Math.floor(seconds / 3600)}h ago`;
    return `${Math.floor(seconds / 86400)}d ago`;
};


/**
 * Resolve a draft's last-worked age or a finished tile's completion or last-worked age.
 * Parameters: agent - panel task with phase, workflow and ACC timestamps;
 * now - reference epoch milliseconds.
 * Returns: age text and whether its timestamp is a confirmed finish.
 */
function panelAgentIdleAge(agent, now) {
    print(`agent=${agent} now=${now}`);
    const phase = String(agent.phase || '').trim().toUpperCase();
    const done = phase === 'DONE' && agent.workflow?.task_complete !== false;
    const finished = panelCompletionAgeText(Date.parse(agent.ready_completed_at || ''), now, done);
    const text = finished || panelCompletionAgeText(
        Date.parse(agent.last_worked_at || ''), now, done || phase === 'DRAFT');
    const result = {text, confirmed: Boolean(finished)};
    print(JSON.stringify(result));
    return result;
}


/**
 * Color the upper label, including neutral activity age and the confirmed completion wave.
 * Parameters: agent - scoped task state; now - animation epoch milliseconds;
 * stale - whether the published task state is too old to animate.
 * Returns: color for the current state, including pending input and model capacity.
 */
const panelAgentRuntimeColor = (agent, now = Date.now(), stale = false) => {
    print(`agent=${agent} now=${now} stale=${stale}`);
    let color;
    if (panelAgentAwaitingAnswer(agent))
        color = PHASE_COLORS.ATTN;
    else if (agent?.workflow?.interaction?.mode === 'question')
        color = PHASE_COLORS[agent.workflow.interaction.state === 'complete' ? 'ANSWERED' : 'QUESTION'];
    else if (agent.harbor)
        color = '#f472b6';
    else if (panelLaunchWaitSeconds(agent, now) !== null) {
        const phase = String(agent?.phase || '').trim().toUpperCase();
        color = phase === 'INTERRUPTED' ? PHASE_COLORS.INTERRUPTED : PHASE_COLORS.QUEUED_RESET;
    } else if (modelCapacityElapsed(agent) !== null) {
        color = phaseColor(displayedPhase(agent));
    } else {
        const age = panelAgentIdleAge(agent, now);
        if (age.confirmed) {
            const rgb = panelProgressColor(1, agent.unread_completion === true && !stale, now, agent);
            color = `rgb(${rgb.join(', ')})`;
        } else if (age.text) {
            color = '#7d828c';
        } else {
            color = panelProgressGoalActive(agent) ? PHASE_COLORS.GOAL : PHASE_COLORS.RUNNING;
        }
    }
    print(color);
    return color;
};


/**
 * Resolve account badges for open Codex bars when multiple logins are registered.
 * Parameters: entries - scoped agent and provider pairs; codexInstanceCount - registered Codex accounts.
 * Returns: a map from each labeled bar's key to its Codex account number.
 */
function panelInstanceNumbers(entries, codexInstanceCount) {
    print(`entries=${entries} codexInstanceCount=${codexInstanceCount}`);
    const result = new Map();
    if (codexInstanceCount > 1) {
        for (const {agent, provider, key} of entries) {
            if ((agent.kind || provider.kind) !== 'codex')
                continue;
            const accountNumber = Number(agent.codex_instance);
            if (Number.isSafeInteger(accountNumber) && accountNumber > 0)
                result.set(key, accountNumber);
        }
    }
    print(result);
    return result;
}


/**
 * Read the local usage poller's snapshot for the account badges.
 * Parameters: file - agentic-cli-status status.json.
 * Returns: the parsed snapshot, or null when unavailable.
 */
function readPanelQuotaSnapshot(file) {
    print(`file=${file}`);
    let snapshot = null;
    try {
        const [ok, bytes] = file.load_contents(null);
        if (ok)
            snapshot = JSON.parse(new TextDecoder().decode(bytes));
    } catch (_error) {
        // The optional usage poller may be absent or replacing its snapshot.
    }
    print(snapshot);
    return snapshot;
}


/**
 * Classify exhausted Codex logins from their own allowance and reset time.
 * Parameters: snapshot - parsed usage poller document; now - epoch seconds.
 * Returns: the set of exhausted account numbers.
 */
function exhaustedCodexAccounts(snapshot, now) {
    print(`snapshot=${snapshot} now=${now}`);
    const result = new Set();
    const codex = snapshot?.clis?.codex;
    if (codex?.enabled !== false && Array.isArray(codex?.instances)) {
        for (const account of codex.instances) {
            const id = account?.id;
            if (!Number.isSafeInteger(id) || id < 1 || account.error)
                continue;
            const windows = Array.isArray(account.windows) ? account.windows : [];
            if (account.credits?.blocked === true || windows.some(window =>
                ['5h', 'week', 'month'].includes(window?.label) &&
                Number.isFinite(window.used_percent) && window.used_percent >= 100 &&
                Number.isFinite(window.resets_at) && window.resets_at > now))
                result.add(id);
        }
    }
    print([...result]);
    return result;
}


/**
 * Stack runtime, branded progress and the instance and forecast footer in the panel height.
 * Parameters: agent - scoped open-window agent whose bar and timing are displayed;
 * focusAgent - callback activating the scoped window sequence, or null for noninteractive rendering;
 * toggleHidden - callback changing panel visibility, or null for an inert cell;
 * inRecovery - whether to use the larger task cell and logo in the recovery popup;
 * requestCompletion - callback for the selected cell and its current task details.
 * Returns: a fixed-width task tile with retained progress, labels and a selection outline.
 */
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
    const selection = new St.Widget({
        style_class: 'ams-panel-task-selection',
        x_expand: true,
        y_expand: true,
        x_align: Clutter.ActorAlign.FILL,
        y_align: Clutter.ActorAlign.FILL,
        reactive: false,
        visible: false,
    });
    return {footer, instance, estimate, runtime, selection};
}

/**
 * Wire the cell's left-click routing: Ctrl toggles hidden, Alt requests
 * completion, plain click focuses the agent's window.
 * Parameters: cell - cell widget; bar - progress bar actor holding the agent;
 * focusAgent - focus callback; toggleHidden - hidden-toggle callback;
 * requestCompletion - completion-request callback. Returns: undefined.
 */
function connectPanelCellClick(cell, bar, focusAgent, toggleHidden, requestCompletion) {
    cell.connect('button-press-event', (_cell, event) => {
        if (event.get_button() !== 1)
            return Clutter.EVENT_PROPAGATE;
        const modifiers = event.get_state?.() ?? 0;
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
    // Keep the watermark below the fill and both rows of labels.
    cell.add_child(logo);
    cell.add_child(bar);
    parts.footer.add_child(parts.instance);
    parts.footer.add_child(parts.estimate);
    cell.add_child(parts.footer);
    cell.add_child(parts.runtime);
    cell.add_child(parts.selection);
}

function buildPanelTaskCell(agent, focusAgent = null, toggleHidden = null, inRecovery = false, requestCompletion = null) {
    print(`agent=${agent} focusAgent=${focusAgent} toggleHidden=${toggleHidden} inRecovery=${inRecovery} requestCompletion=${requestCompletion}`);
    const actionable = Boolean(focusAgent && Number.isInteger(agent.windowSequence));
    const cell = buildPanelCellShell(inRecovery, Boolean(toggleHidden || requestCompletion || actionable), actionable);
    const logo = buildPanelTaskLogo(cell.width);
    const bar = buildPanelTaskProgress(agent);
    bar.x_align = Clutter.ActorAlign.CENTER;
    const parts = buildPanelTaskFooter();
    connectPanelCellClick(cell, bar, focusAgent, toggleHidden, requestCompletion);
    assemblePanelTaskCell(cell, logo, bar, parts);
    print(cell);
    return cell;
}


/**
 * Sample the blue-to-violet workspace-label gradient from W1 through W8.
 * Parameters: workspace - normalized numeric workspace identity, or zero if unknown.
 * Returns: a CSS hex color, neutral for unknown and capped at W8 for higher workspaces.
 */
function panelWorkspaceColor(workspace) {
    if (!Number.isInteger(workspace) || workspace < 1) {
        const result = '#9a9996';
        return result;
    }
    const fraction = Math.min(1, (workspace - 1) / 7);
    const start = [96, 165, 250];
    const end = [192, 132, 252];
    const channels = start.map((value, index) => Math.round(value + (end[index] - value) * fraction));
    const result = '#' + channels.map(value => value.toString(16).padStart(2, '0')).join('');
    return result;
}


/**
 * Lay out measured phase and action blocks with the terminal overlay's palette.
 * Parameters: agent - published agent status; width - available progress pixels.
 * Returns: positioned and colored rectangles for the workflow track.
 */
function taskProgressRectangles(agent, width) {
    print(`agent=${agent} width=${width}`);
    const phases = ['Investigate', 'Plan', 'Establish worktree', 'Write code', 'Write documentation'];
    const palette = ['151, 196, 111', '92, 168, 255', '174, 129, 255', '55, 211, 190', '238, 171, 87'];
    const statuses = ['complete', 'in_progress', 'pending', 'skipped'];
    const segments = agent?.workflow?.segments;
    if (!Array.isArray(segments) || !segments.length || !Number.isFinite(width) || width <= 0 ||
        segments.some(s => !s || !phases.includes(s.phase) ||
            !statuses.includes(s.status))) {
        print([]);
        return [];
    }
    width = Math.floor(width);
    let gaps = segments.slice(1).map((s, i) =>
        s.phase === segments[i].phase && s.feature === segments[i].feature ? 2 : 7);
    const count = segments.length;
    if (width < count * 3 + gaps.reduce((a, b) => a + b, 0))
        gaps = gaps.map(gap => Math.min(1, gap));
    if (width < count + gaps.reduce((a, b) => a + b, 0))
        gaps = gaps.map(() => 0);
    const usable = width - gaps.reduce((a, b) => a + b, 0);
    let inset = 0;
    const rects = [];
    segments.forEach((segment, i) => {
        const x = Math.floor(usable * i / count) + inset;
        const right = Math.floor(usable * (i + 1) / count) + inset;
        // Every step keeps its phase color in every status; only the active
        // step flashes toward white, never to another hue.
        const color = palette[phases.indexOf(segment.phase)];
        const size = right - x;
        // ACC consolidates a feature's 3.1/3.2/3.3 steps into one block.
        const steps = Object.keys(segment.steps || {}).sort().map(key => segment.steps[key]);
        const split = steps.length > 1 && size >= steps.length && steps.every(s => statuses.includes(s));
        const parts = split ? steps : [segment.status];
        const gap = split ? Math.min(2, Math.floor((size - parts.length) / (parts.length - 1))) : 0;
        const fill = size - gap * (parts.length - 1);
        parts.forEach((status, part) => {
            const start = Math.floor(fill * part / parts.length);
            const end = Math.floor(fill * (part + 1) / parts.length);
            const active = status === 'in_progress';
            const alpha = active || status === 'complete' ? 0.24 : 0.12;
            if (end > start)
                rects.push({x: x + start + gap * part, width: end - start, color, alpha, active});
        });
        inset += gaps[i] || 0;
    });
    print(JSON.stringify(rects));
    return rects;
}


/** Read ACC's local forecast for timed tasks; idle/completed tasks have none. */
function taskEstimateText(agent) {
    const timed = (agent?.phase === 'RUNNING' && agent?.run_active) ||
        Date.parse(agent?.queued_reset_at || '') > Date.now();
    const estimate = agent?.task_time_estimate;
    if (!timed || !['estimated', 'learning', 'overrun'].includes(estimate?.status) ||
        typeof estimate?.label !== 'string')
        return '';
    return estimate.label.trim();
}


/** Format the active session's goal or latest prompt for the menu or hover.
 * Parameters: agent - published session row; compact - whether this is a hover preview.
 * Returns: display text and its CSS color, or null when no active context exists.
 */
function sessionContextPresentation(agent, compact) {
    print(`agent=${agent} compact=${compact}`);
    const context = agent?.session_context;
    let result = null;
    if (String(agent?.phase || '').trim().toUpperCase() === 'RUNNING' &&
        typeof context?.text === 'string') {
        let text = context.text.replace(/\s+/g, ' ').trim();
        const limit = compact ? Infinity : 110;
        if (text.length > limit) {
            const prefix = text.slice(0, limit - 1);
            const boundary = prefix.lastIndexOf(' ');
            text = (boundary > limit / 2 ? prefix.slice(0, boundary) : prefix).trimEnd() + '…';
        }
        if (text)
            result = {text, color: context.kind === 'goal' ? '#c59af4' : '#a9bac8'};
    }
    print(JSON.stringify(result));
    return result;
}


/** Select the two ends of the console's user prompt history.
 * Parameters: prompts - oldest-first user prompts from ACC console history; images - image paths per prompt,
 *     absent from older ACC versions.
 * Returns: first prompt, optional latest prompt, their images and skipped count, or null without history.
 */
function taskPromptExcerpt(prompts, images = []) {
    print(`promptCount=${Array.isArray(prompts) ? prompts.length : 0} imageRows=${images?.length}`);
    let result = null;
    if (Array.isArray(prompts) && prompts.length && prompts.every(prompt => typeof prompt === 'string')) {
        const first = prompts[0];
        const latest = prompts.length > 1 ? prompts.at(-1) : null;
        if (first.trim() || latest?.trim())
            result = {
                first, latest, skipped: Math.max(0, prompts.length - 2),
                firstImages: images?.[0] ?? [],
                latestImages: latest === null ? [] : images?.[prompts.length - 1] ?? [],
            };
    }
    print(`skipped=${result?.skipped}`);
    return result;
}


/** Resolve the CSS color of a task category from the published payload.
 * Parameters: agent - published session row.
 * Returns: #rrggbb from category_color when valid, else the shared palette color, else neutral silver.
 */
function taskCategoryColor(agent) {
    print(`agent=${agent}`);
    const published = String(agent?.category_color || '');
    const palette = TASK_CATEGORIES.find(item => item.name === String(agent?.category || '').toLowerCase())?.color;
    const result = /^[0-9a-f]{6}$/i.test(published) ? `#${published}` : palette || '#cbd5e1';
    print(result);
    return result;
}


/** Build the hover model line with the category word wrapped in its task color.
 * Parameters: model - model name text; effort - reasoning effort text; category - display category text; color - CSS color for the category word.
 * Returns: Pango markup for the model label.
 */
function taskCategoryModelMarkup(model, effort, category, color) {
    print(`model=${model} effort=${effort} category=${category} color=${color}`);
    const parts = [model, effort].filter(Boolean).map(part => GLib.markup_escape_text(part, -1));
    parts.push(`<span foreground="${color}">${GLib.markup_escape_text(category, -1)}</span>`);
    const result = parts.join(' · ');
    print(result);
    return result;
}


/** Update task progress, completion glow and session details in place.
 * Parameters: widgets - retained row actors; agent - current session snapshot.
 * Returns: undefined.
 */
function updateTaskProgress(widgets, agent) {
    print(`widgets=${widgets} agent=${agent}`);
    widgets.agent = agent;
    const fraction = taskProgressValue(agent);
    widgets.fraction = fraction ?? 0;
    widgets.track.visible = fraction !== null;
    widgets.resize();
    if (agent.unread_completion)
        widgets.item.actor.add_style_class_name('ams-agent-unread');
    else
        widgets.item.actor.remove_style_class_name('ams-agent-unread');
    const model = typeof agent.model === 'string' ? agent.model.trim() : '';
    const effort = typeof agent.reasoning_effort === 'string' ? agent.reasoning_effort.trim() : '';
    const category = widgets.compactContext && ({
        __proto__: null,
        feature: 'Feature', bugfix: 'Bugfix', docs: 'Docs', config: 'Config',
        query: 'Question', refactor: 'Refactor', test: 'Testing', other: 'Other',
        performance: 'Performance',
    })[agent.category];
    const modelDetails = [model, effort, category].filter(Boolean).join(' · ');
    if (widgets.modelLabel) {
        if (category) {
            widgets.modelLabel.clutter_text.set_markup(
                taskCategoryModelMarkup(model, effort, String(category).toUpperCase(), taskCategoryColor(agent))
            );
        } else {
            widgets.modelLabel.clutter_text.use_markup = false;
            widgets.modelLabel.text = modelDetails;
        }
        widgets.modelLabel.visible = Boolean(modelDetails);
    }
    widgets.item.accessible_name = [agent.title, modelDetails, agent.workflow?.label]
        .filter(Boolean).join(' · ');
    widgets.badge.text = agentPhaseBadgeText(agent);
    widgets.badge.set_style(`color: ${agentPhaseBadgeColor(agent)};`);
    widgets.badge._amsAgent = agent;
    if (widgets.estimateLabel) {
        widgets.estimateLabel.text = taskEstimateText(agent);
        widgets.estimateLabel.visible = Boolean(widgets.estimateLabel.text);
    }
    if (widgets.contextLabel) {
        const context = sessionContextPresentation(agent, widgets.compactContext);
        widgets.contextLabel.text = context?.text || '';
        widgets.contextLabel.visible = Boolean(context);
        if (context)
            widgets.contextLabel.set_style(`color: ${context.color};`);
    }
    print(undefined);
}


/** Layer a measured fill behind task text without changing its click target.
 * Parameters: item - menu row; row - text container; badge - status label; agent - task snapshot.
 * Returns: retained progress widgets whose geometry updates only while attached to the stage.
 */
function buildTaskProgressLayer(item, row, badge, agent) {
    const stack = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true});
    const track = new St.Widget({style_class: 'ams-task-progress',
        layout_manager: new Clutter.FixedLayout(), x_expand: true, y_expand: true,
        reactive: false});
    const fill = new St.Widget({style_class: 'ams-task-progress-fill', reactive: false});
    track.add_child(fill);
    stack.add_child(track);
    row.x_expand = true;
    stack.add_child(row);
    item.add_child(stack);
    const widgets = {item, track, fill, badge, blocks: [], fraction: 0,
    /** Size attached progress actors without requesting themes during construction or teardown.
     * Parameters: this - retained progress widget group.
     * Returns: undefined.
     */
    resize() {
        if (!track.get_stage())
            return;
        const width = track.get_width(), height = track.get_height();
        const rects = taskProgressRectangles(this.agent, width);
        fill.visible = track.visible && this.fraction > 0 && !rects.length;
        fill.set_position(0, 0);
        fill.set_size(Math.floor(width * this.fraction), height);
        while (this.blocks.length > rects.length)
            this.blocks.pop().destroy();
        rects.forEach((rect, i) => {
            if (!this.blocks[i]) {
                const block = new St.Widget({style_class: 'ams-task-progress-block', reactive: false});
                track.add_child(block);
                this.blocks.push(block);
            }
            const block = this.blocks[i];
            block.set_position(rect.x, 0);
            block.set_size(rect.width, height);
            block._amsColor = rect.color;
            block._amsAlpha = rect.alpha;
            block._amsActive = rect.active === true;
            block._amsFlashing = false;
            block.set_style(`background-color: rgba(${rect.color}, ${rect.alpha});`);
        });
    }};
    track.connect('notify::allocation', () => widgets.resize());
    updateTaskProgress(widgets, agent);
    return widgets;
}



export {buildPanelCellShell, buildPanelTaskLogo, buildPanelTaskFooter, connectPanelCellClick, assemblePanelTaskCell, taskProgressValue, panelTaskProgressValue, panelAgentAwaitingAnswer, panelProgressColor, panelProgressStateColor, panelProgressWave, taskSegmentFlashStyle, panelProgressUnderway, panelProgressGoalActive, panelProgressOpacity, panelProgressHostOpacity, panelLogoFlashOpacity, paintPanelTaskProgress, buildPanelTaskProgress, panelResetRemainingSeconds, taskMarkedDone, panelLaunchWaitSeconds, panelAgentEstimateText, formatPanelRunDuration, panelAgentRuntimeText, panelCompletionAgeText, panelAgentIdleAge, panelAgentRuntimeColor, panelInstanceNumbers, readPanelQuotaSnapshot, exhaustedCodexAccounts, buildPanelTaskCell, panelWorkspaceColor, taskProgressRectangles, taskEstimateText, sessionContextPresentation, taskPromptExcerpt, taskCategoryColor, taskCategoryModelMarkup, updateTaskProgress, buildTaskProgressLayer};
