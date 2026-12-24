/* acc_format.js - Pure text/color formatting: phase badges, identity labels, tok/s rate lines.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import {INSTANCE_TAG_FIRST_RGB, INSTANCE_TAG_LAST_RGB, PHASE_COLORS} from './acc_constants.js';
import {readPayload} from './acc_payload.js';
import {taskMarkedDone} from './acc_progress.js';
import {print} from './acc_trace.js';

/**
 * Color for one agent phase.
 *
 * @param {string} phase - phase key from the payload (any case).
 * @returns {string} CSS color; unknown phases render in the muted grey the
 *     notes menu uses for UNKNOWN.
 */
function phaseColor(phase) {
    const key = String(phase || '').trim().toUpperCase();
    return PHASE_COLORS[key] || PHASE_COLORS.UNKNOWN;
}


/**
 * Compact ACC run clock: ``M:SS`` below one hour, else ``H:MM:SS``.
 *
 * Same helper the top-right ActivityAgeBanner uses (``format_run_timer``), so
 * the click-menu badge and the terminal frame never disagree on elapsed text.
 *
 * @param {number} seconds - elapsed seconds since ``run_started_at``.
 * @returns {string} compact clock text.
 */
function formatRunTimer(seconds) {
    const elapsed = Math.max(Math.floor(Number(seconds) || 0), 0);
    const hours = Math.floor(elapsed / 3600);
    const minutes = Math.floor((elapsed % 3600) / 60);
    const secs = elapsed % 60;
    if (hours)
        return `${hours}:${String(minutes).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
    return `${minutes}:${String(secs).padStart(2, '0')}`;
}


/**
 * Visible badge text for one click-menu agent row.
 *
 * A queued auto-continue shows a negative reset clock; a live run with a known
 * start shows the elapsed clock. Measured workflow counts precede the clock
 * in brackets without a phase name. Other phases keep their phase word.
 *
 * @param {object} agent - payload agent row.
 * @param {number} [nowMs] - clock override in milliseconds (tests).
 * @returns {string} clock text or uppercase phase word.
 */
/**
 * Use DONE for finished work. RATE stays only on instances still waiting to start.
 * Parameters: agent - published row.
 * Returns: the phase word shown on the taskbar.
 */
function displayedPhase(agent) {
    let phase = String(agent && agent.phase || 'UNKNOWN').trim().toUpperCase();
    if (phase === 'RATE' && taskMarkedDone(agent))
        phase = 'DONE';
    return phase;
}


/** Read the accumulated elapsed time of a task held by model capacity.
 * Parameters: agent - published task row.
 * Returns: known paused elapsed seconds, or null when unavailable.
 */
function modelCapacityElapsed(agent) {
    print(`agent=${agent}`);
    const elapsed = agent?.paused_elapsed_seconds;
    const result = agent?.model_at_capacity === true && Number.isInteger(elapsed) && elapsed >= 0
        ? elapsed : null;
    print(result);
    return result;
}


/** Format the task's running, paused or retry clock and measured counts.
 * Parameters: agent - scoped payload row; nowMs - optional clock epoch.
 * Returns: task clock and phase.
 */
function agentPhaseBadgeText(agent, nowMs) {
    print(`agent=${agent} nowMs=${nowMs}`);
    const phase = displayedPhase(agent);
    const completed = agent?.workflow?.phase_completed;
    const total = agent?.workflow?.phase_total;
    const showProgress = phase !== 'DONE' && !agent?.unread_completion &&
        Number.isInteger(completed) && Number.isInteger(total) && total > 0 && completed >= 0 && completed <= total;
    const prefix = showProgress ? `[${completed}/${total}] ` : '';
    const now = Number.isFinite(nowMs) ? nowMs : Date.now();
    const resetAt = Date.parse(agent?.queued_reset_at || '');
    const started = Date.parse(agent?.run_started_at || '');
    const paused = modelCapacityElapsed(agent);
    let result = `${prefix}${phase}`;
    if (phase !== 'DONE' && resetAt > now)
        result = `${prefix}-${formatRunTimer(Math.ceil((resetAt - now) / 1000))}`;
    else if (paused !== null)
        result = `${prefix}${phase} · ${formatRunTimer(paused)}`;
    else if (phase === 'RUNNING' && agent?.run_active && !Number.isNaN(started))
        result = `${prefix}${formatRunTimer((now - started) / 1000)}`;
    print(result);
    return result;
}


/**
 * Color for one click-menu badge, retaining interruption red over retry clocks.
 * Parameters: agent - payload row; nowMs - optional reference clock.
 * Returns: CSS color from the phase palette.
 */
function agentPhaseBadgeColor(agent, nowMs) {
    print(`agent=${agent} nowMs=${nowMs}`);
    const now = Number.isFinite(nowMs) ? nowMs : Date.now();
    const phase = displayedPhase(agent);
    let result = phaseColor(phase);
    if (phase !== 'INTERRUPTED' && phase !== 'DONE') {
        if (agent && agent.queued_reset_at && Date.parse(agent.queued_reset_at) > now)
            result = PHASE_COLORS.QUEUED_RESET;
        else if (phase === 'RUNNING' && agent && agent.goal_active && agent.run_active &&
            !Number.isNaN(Date.parse(agent.run_started_at || '')))
            result = PHASE_COLORS.GOAL;
    }
    if (agent?.workflow?.interaction?.mode === 'question')
        result = PHASE_COLORS[agent.workflow.interaction.state === 'complete' ? 'ANSWERED' : 'QUESTION'];
    print(result);
    return result;
}


/** Return the same blue-to-purple CX identity color as the rate-limit bar. */
function instanceTagColor(id, count) {
    const n = Math.max(1, Number(count) || 1);
    const index = Math.max(1, Number(id) || 1);
    const t = n <= 1 ? 0 : Math.min(1, (index - 1) / (n - 1));
    const hex = INSTANCE_TAG_FIRST_RGB.map((start, i) => {
        const channel = Math.round(start + (INSTANCE_TAG_LAST_RGB[i] - start) * t);
        return channel.toString(16).padStart(2, '0');
    }).join('');
    return `#${hex}`;
}


/** Return a numbered menu identity label and color when the agent kind is known.
 * Parameters: agent - task with provider and account or session identity; count - registered Codex account count.
 * Returns: label and color pair, or null when the identity is unknown.
 */
function codexInstanceLabel(agent, count) {
    print(`agent=${agent} count=${count}`);
    const kind = String(agent?.kind || '').toLowerCase();
    const tags = {
        api: 'AP',
        claude: 'CC',
        cline: 'CL',
        codex: 'CX',
        grok: 'GK',
        nvidia: 'NA',
        opencode: 'OC',
        openrouter: 'OA',
        qwen: 'QA',
        vibe: 'VA',
    };
    const prefix = tags[kind] || '';
    if (!prefix) {
        print(null);
        return null;
    }
    const isVibe = kind === 'vibe';
    const publishedId = isVibe ? agent.instance : agent?.codex_instance;
    let id = Number(publishedId);
    if (!Number.isSafeInteger(id) || id < 1 || (isVibe && typeof publishedId === 'boolean')) {
        if (kind === 'codex' || isVibe) {
            print(null);
            return null;
        }
        id = 1;
    }
    const result = [`${prefix}${id}`, instanceTagColor(id, isVibe ? 1 : count)];
    print(result);
    return result;
}


/**
 * Format one harness rate row. Missing counters render as ``n/a``.
 *
 * @param {object} row - published harness_rates entry.
 * @returns {string} one menu line, e.g. ``Codex 12/s  80/min  900/h``.
 */
function formatCompactTokens(value) {
    if (value === null || value === undefined)
        return 'n/a';
    const number = Number(value);
    if (!Number.isFinite(number) || number < 0)
        return 'n/a';
    const amount = Math.trunc(number);
    if (amount < 1000)
        return String(amount);
    const suffixes = ['k', 'M', 'B', 'T'];
    let scaled = amount;
    let index = -1;
    while (scaled >= 1000 && index < suffixes.length - 1) {
        scaled /= 1000;
        index += 1;
    }
    const text = index === 0 || scaled >= 10 ? scaled.toFixed(0) : scaled.toFixed(1).replace(/\.0$/, '');
    return `${text}${suffixes[index]}`;
}


function formatHarnessRateText(row) {
    const label = String(row?.label || row?.kind || '?');
    if (row?.tokens_per_second === null || row?.tokens_per_second === undefined)
        return `${label} n/a`;
    return `${label} ${formatCompactTokens(row.tokens_per_second)}/s  ${formatCompactTokens(row.tokens_per_minute)}/min  ${formatCompactTokens(row.tokens_per_hour)}/h`;
}


/**
 * True when the harness reported tokens in the last minute.
 *
 * @param {object} row - published harness_rates entry.
 * @returns {boolean} whether the menu should list this harness.
 */
function harnessHasMinuteActivity(row) {
    const value = Number(row?.tokens_per_minute);
    return Number.isFinite(value) && value > 0;
}


/**
 * Return menu lines for harnesses with tokens-per-minute activity.
 *
 * Idle 0 tok/s rows and missing counters are omitted. A harness that
 * finished a turn in the last minute still appears (tok/s may be 0).
 *
 * @param {object} payload - normalized payload from {@link readPayload}.
 * @returns {string[]} one line per active harness, in payload order.
 */
function harnessRateLines(payload) {
    const rows = Array.isArray(payload?.harnessRates) ? payload.harnessRates : [];
    return rows.filter(harnessHasMinuteActivity).map(formatHarnessRateText);
}


/**
 * Sum the tok/s and tok/min counters over the minute-active harness rows.
 *
 * @param {object[]} rows - minute-active published ``harness_rates`` entries.
 * @returns {{perSecond: number, perMinute: number}} unified totals; missing,
 *     non-finite, or negative counters count as 0.
 */
function unifiedPanelRateTotals(rows) {
    print(`rows=${rows?.length}`);
    let perSecond = 0;
    let perMinute = 0;
    for (const row of rows || []) {
        const second = Number(row?.tokens_per_second);
        const minute = Number(row?.tokens_per_minute);
        if (Number.isFinite(second) && second > 0)
            perSecond += second;
        if (Number.isFinite(minute) && minute > 0)
            perMinute += minute;
    }
    const result = {perSecond, perMinute};
    print(JSON.stringify(result));
    return result;
}


/**
 * Compact panel text for the single unified token counter: the summed live
 * tok/s across all active harnesses, or the summed last-minute average when
 * the 1s window is 0.
 *
 * @param {object[]} rows - minute-active published ``harness_rates`` entries.
 * @returns {string} ``90/s``, or ``''`` when every harness is idle.
 */
function formatUnifiedPanelRateText(rows) {
    print(`rows=${rows?.length}`);
    const {perSecond, perMinute} = unifiedPanelRateTotals(rows);
    let result;
    if (perSecond > 0)
        result = `${formatCompactTokens(perSecond)}/s`;
    else if (perMinute > 0)
        result = `${formatCompactTokens(Math.max(1, Math.round(perMinute / 60)))}/s`;
    else
        result = '';
    print(result);
    return result;
}


/**
 * Merge the persisted per-harness sample series into one combined tok/s
 * series for the unified chip. Samples recorded in the same refresh share a
 * timestamp, so summing rates per timestamp yields the total rate over time.
 *
 * @param {Map<string, Array<{t: number, rate: number}>>} history - sample store by harness kind.
 * @param {object[]} rows - minute-active published ``harness_rates`` entries.
 * @returns {Array<{t: number, rate: number}>} combined samples sorted by time.
 */
function combinedRateSamples(history, rows) {
    print(`rows=${rows?.length}`);
    const byTime = new Map();
    for (const row of rows || []) {
        const kind = String(row?.kind || '');
        for (const sample of history.get(kind) || []) {
            if (!Number.isFinite(sample.t) || !Number.isFinite(sample.rate))
                continue;
            byTime.set(sample.t, (byTime.get(sample.t) || 0) + sample.rate);
        }
    }
    const result = [...byTime.entries()]
        .map(([t, rate]) => ({t, rate}))
        .sort((left, right) => left.t - right.t);
    print(result.length);
    return result;
}


/**
 * Return minute-active harness rows in payload order.
 *
 * @param {object} payload - normalized payload from {@link readPayload}.
 * @returns {object[]} published rate rows with tokens in the last minute.
 */
function panelHarnessRateRows(payload) {
    const rows = Array.isArray(payload?.harnessRates) ? payload.harnessRates : [];
    return rows.filter(harnessHasMinuteActivity);
}



export {phaseColor, formatRunTimer, displayedPhase, modelCapacityElapsed, agentPhaseBadgeText, agentPhaseBadgeColor, instanceTagColor, codexInstanceLabel, formatCompactTokens, formatHarnessRateText, harnessHasMinuteActivity, harnessRateLines, unifiedPanelRateTotals, formatUnifiedPanelRateText, combinedRateSamples, panelHarnessRateRows};
