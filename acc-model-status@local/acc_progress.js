/* acc_progress.js - Task progress bars and menu cell text: fractions, colors, pulse/flash opacities, and panel bar painting.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import {harborCountText, formatHarborEstimate} from './harbor.js';
import Clutter from 'gi://Clutter';
import St from 'gi://St';
import {taskProgressRectangles} from './acc_workflow.js';
import {PHASE_COLORS} from './acc_constants.js';
import {displayedPhase, modelCapacityElapsed, phaseColor} from './acc_format.js';
import {print} from './acc_trace.js';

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
 * Identify a published agent holding an unsent typed draft.
 * Parameters: agent - published agent row or null.
 * Returns: true when the session is in DRAFT or reports has_draft.
 */
function panelAgentHasDraft(agent) {
    print(`agent=${agent}`);
    const result = agent?.has_draft === true || String(agent?.phase || '').trim().toUpperCase() === 'DRAFT';
    print(result);
    return result;
}


/**
 * Sample staggered bounce lift and brightness for three messaging-style typing dots.
 * Parameters: now - epoch milliseconds.
 * Returns: array of three {lift, alpha} objects in [0, 1] from left to right.
 */
function draftTypingDots(now) {
    print(`now=${now}`);
    const period = 1200;
    const stagger = 200;
    const dots = [];
    for (let index = 0; index < 3; index++) {
        const shifted = ((now + 150 - index * stagger) % period + period) % period;
        const phase = shifted / period;
        const wave = phase < 0.55 ? (1 - Math.cos(2 * Math.PI * (phase / 0.55))) / 2 : 0;
        dots.push({
            lift: Math.round(wave * 1000) / 1000,
            alpha: Math.round((0.38 + 0.62 * wave) * 1000) / 1000,
        });
    }
    print(dots);
    return dots;
}


/**
 * Paint three animated typing dots centered just above the taskbar progress bar.
 * Parameters: area - DrawingArea carrying its current pulse timestamp.
 * Returns: undefined after releasing the Cairo drawing context.
 */
function paintPanelDraftIndicator(area) {
    print(`area=${area}`);
    const [width, height] = area.get_surface_size();
    const context = area.get_context();
    const dots = draftTypingDots(area._amsPulseAt ?? Date.now());
    const radius = 1.6;
    const spacing = 6;
    const startX = width / 2 - spacing;
    const baseY = Math.max(radius + 2.5, height - radius - 0.5);
    for (let index = 0; index < dots.length; index++) {
        const dot = dots[index];
        context.setSourceRGBA(0.91, 0.93, 0.96, dot.alpha);
        context.arc(startX + index * spacing, baseY - 2.5 * dot.lift, radius, 0, 2 * Math.PI);
        context.fill();
    }
    context.$dispose();
    print(undefined);
}


/**
 * Build the compact three-dot typing indicator positioned above a tile's progress bar.
 * Parameters: none.
 * Returns: a hidden DrawingArea ready to animate when drafting starts.
 */
function buildPanelDraftIndicator() {
    print('parameters=none');
    const area = new St.DrawingArea({
        style_class: 'ams-panel-draft-indicator',
        width: 24,
        height: 8,
        reactive: false,
        visible: false,
        x_align: Clutter.ActorAlign.CENTER,
        y_align: Clutter.ActorAlign.CENTER,
    });
    area.connect('repaint', paintPanelDraftIndicator);
    print(area);
    return area;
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
 * Match provider waits and interrupted fills to the shared badge palette.
 * Parameters: agent - published agent state, or null for ordinary progress.
 * Returns: state RGB bytes, or null to retain the measured progress gradient.
 */
function panelProgressStateColor(agent) {
    print(`agent=${agent}`);
    const phase = displayedPhase(agent);
    const hex = panelAgentAwaitingAnswer(agent) ? PHASE_COLORS.ATTN : agent?.workflow?.interaction?.mode === 'question'
        ? PHASE_COLORS[agent.workflow.interaction.state === 'complete' ? 'ANSWERED' : 'QUESTION']
        : ['RATE', 'INTERRUPTED'].includes(phase) ? PHASE_COLORS[phase] : null;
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
 * Keep progress bars steady at full opacity when fresh and dimmed when stale.
 * Parameters: underway - whether the turn is active; now - epoch milliseconds;
 * stale - whether the snapshot is out of date; ready - unopened completion.
 * Returns: compositor opacity byte, 255 when fresh and 128 when stale.
 */
function panelProgressOpacity(underway, now, stale, ready = false) {
    print(`underway=${underway} now=${now} stale=${stale} ready=${ready}`);
    const result = stale ? 128 : 255;
    print(result);
    return result;
}


/**
 * Keep the progress bar host steady while the background logo carries the flash.
 * Parameters: agent - published agent; now - animation time; stale - old data;
 * ready - unread completion flag.
 * Returns: compositor opacity byte, 255 when fresh and 128 when stale.
 */
function panelProgressHostOpacity(agent, now, stale, ready) {
    print(`agent=${agent} now=${now} stale=${stale} ready=${ready}`);
    const result = panelProgressOpacity(false, now, stale, ready);
    print(result);
    return result;
}


/**
 * Flash the background logo on the three-second wave while keeping the progress bar steady.
 * Parameters: agent - published agent; baseOpacity - the logo's subdued base opacity (tinted 104, neutral 62); now - animation epoch milliseconds; stale - old data; ready - unread completion flag.
 * Returns: compositor opacity byte, pulsing softly above baseOpacity while active, brightening to 255 for unread completion, baseOpacity when idle, and half when stale.
 */
function panelLogoFlashOpacity(agent, baseOpacity, now, stale, ready) {
    print(`agent=${agent} baseOpacity=${baseOpacity} now=${now} stale=${stale} ready=${ready}`);
    const asking = panelAgentAwaitingAnswer(agent);
    const underway = asking || panelProgressUnderway(agent);
    let result;
    if (stale)
        result = baseOpacity / 2;
    else if (ready && !asking)
        result = Math.round(baseOpacity + (255 - baseOpacity) * panelProgressWave(now));
    else if (underway)
        result = Math.round(baseOpacity + (255 - baseOpacity) * 0.35 * panelProgressWave(now));
    else
        result = baseOpacity;
    print(result);
    return result;
}


/**
 * Paint the measured progress track and fill, flashing unread completions toward white.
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
    const color = panelProgressColor(fraction, ready, area._amsPulseAt ?? Date.now(), area._amsAgent)
        .map(channel => channel / 255);
    context.setSourceRGBA(...color, fraction === null ? 0.45 : 0.22);
    context.rectangle(1, 1, fillWidth, fillHeight);
    context.fill();
    if (fraction !== null && fraction > 0) {
        context.setSourceRGBA(...color, fraction === 1 ? 1 : 0.72);
        context.rectangle(1, 1, fillWidth * fraction, fillHeight);
        context.fill();
    }
    const steps = fraction === null || ready ? [] : taskProgressRectangles(area._amsAgent, fillWidth);
    area._amsOwned = steps.some(step => step.owner);
    for (const step of steps) {
        if (!step.owner || step.width < 1)
            continue;
        const wave = area._amsStale ? 0 : panelProgressWave(area._amsPulseAt ?? Date.now());
        const x = step.x + 1;
        context.setSourceRGBA(0.06, 0.09, 0.14, 0.95);
        const span = Math.min(step.width, step.owner.length * 5 + 2);
        context.rectangle(x + (step.width - span) / 2, 1, span, fillHeight);
        context.fill();
        context.selectFontFace('monospace', 0, 1);
        context.setFontSize(Math.min(fillHeight, step.width / (0.7 * step.owner.length)));
        const bounds = context.textExtents(step.owner);
        const rgb = step.color.split(',').map(channel => Number(channel) / 255);
        context.setSourceRGBA(...rgb.map(channel => channel + (1 - channel) * wave), 1);
        context.moveTo(x + (step.width - bounds.width) / 2 - bounds.xBearing, fillHeight);
        context.showText(step.owner);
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

export {taskProgressValue, panelTaskProgressValue, panelAgentAwaitingAnswer, panelAgentHasDraft, draftTypingDots, paintPanelDraftIndicator, buildPanelDraftIndicator, panelProgressColor, panelProgressStateColor, panelProgressWave, taskSegmentFlashStyle, panelProgressUnderway, panelProgressGoalActive, panelProgressOpacity, panelProgressHostOpacity, panelLogoFlashOpacity, paintPanelTaskProgress, buildPanelTaskProgress, panelResetRemainingSeconds, taskMarkedDone, panelLaunchWaitSeconds, panelAgentEstimateText, formatPanelRunDuration, panelAgentRuntimeText, panelCompletionAgeText, panelAgentIdleAge, panelAgentRuntimeColor, panelInstanceNumbers, readPanelQuotaSnapshot, exhaustedCodexAccounts, panelWorkspaceColor, taskEstimateText};
