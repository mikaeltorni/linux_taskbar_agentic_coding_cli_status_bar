/* extension.js — acc-model-status@local
 *
 * GNOME Shell taskbar indicator for Agent Command Center and independent Harbor runs. It renders
 * one compact tok/s counter unified across all active harnesses (the drop-down keeps the
 * per-harness breakdown) — color-coded from red at
 * 0 to green at the peak of its persisted 15s moving average — and, on its right,
 * a single merged total of currently running agents (omitted when none run).
 * A clickable announcement bell at the far left mirrors the published
 * `announcements_muted` state and toggles ACC's TTS announcements on click.
 *
 * Separation of concerns (same contract as agentic-cli-status@local):
 *   - Agent Command Center's monitor OWNS the data: it publishes the document
 *     `model_status_bar.json` into the tracker state directory.
 *   - This extension joins that document to GNOME Shell's live window metadata
 *     so only agents with an open terminal window are rendered, across every
 *     workspace. It never scans tmux or talks to the network; it watches the
 *     file and Shell window/workspace signals directly. Activating an agent
 *     row focuses the exact live window bound to that row.
 *
 * Components:
 *   AccModelStatusButton  panel button: segment box + agent list menu
 *   payloadFile()         resolves the published document's path
 *   readPayload()         parses/validates the document, tolerating partial writes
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

/** Document published by the Agent Command Center monitor. */
const PAYLOAD_FILENAME = 'model_status_bar.json';
/** Local acknowledgement state for finished turns. */
const UNREAD_FILENAME = 'model-status-unread.json';
/** Persisted tok/s samples per harness, kept next to the published payload. */
const RATE_HISTORY_FILENAME = 'model-status-rate-history.json';
/** Sliding window over which the tok/s peak average is measured. */
const RATE_WINDOW_MS = 15_000;
/** Panel accent color for the merged running total (matches ``.ams-box``). */
const CHIP_TOTAL_COLOR = '#ffb454';
/** Saved taskbar visibility choices for tracked instances. */
const HIDDEN_PANEL_FILENAME = 'model-status-hidden-instances.json';
const PANEL_SLOT_PREFIX = 'panel-slot:';
/** Refresh Phrase Automation's live hover while the tile stays under the pointer. */
const TASK_HOVER_TARGET_REFRESH_US = 500_000;
/** Grace period before a pointer that left the tile but not the box dismisses the hover. */
const TASK_HOVER_LEAVE_DELAY_MS = 250;
/** Tracker state directory relative to the user's state home. */
const STATE_DIR_NAME = 'codex-agent-tracker';
/** Environment override honored by the tracker (and therefore by us). */
const STATE_DIR_ENV = 'CODEX_AGENT_TRACKER_STATE_DIR';
/** Mutter key names that can alias the physical key above Tab. */
const AGENT_STATUS_MENU_ACCELERATORS = new Set(['<alt>above_tab', '<alt>section', '<alt>grave', '<alt>0x31']);
/** Preserve the user's group-switch accelerators while this extension is active. */
const SWITCH_GROUP_SCHEMA = 'org.gnome.desktop.wm.keybindings';
const SWITCH_GROUP_KEY = 'switch-group';
const MENU_ACCELERATOR_BACKUP_FILENAME = 'model-status-menu-keybinding-backup.json';
/** Safety-net re-read interval (seconds); the file monitor does the real work. */
const POLL_SECONDS = 15;
// Bridge two safety polls if the window title and tracker snapshot update separately.
const RENAME_MATCH_TIMEOUT_MS = 2 * POLL_SECONDS * 1000;
// Mirrors TASK_COLORS in linux_agent_command_center scripts/agent_activity_age.py:
// this order defines the Alt+1..Alt+9 hotkeys in the rename editor below.
const TASK_CATEGORIES = [
    {name: 'feature', color: '#4ade80'},
    {name: 'bugfix', color: '#f87171'},
    {name: 'docs', color: '#60a5fa'},
    {name: 'query', color: '#22d3ee'},
    {name: 'config', color: '#fbbf24'},
    {name: 'refactor', color: '#c084fc'},
    {name: 'test', color: '#f472b6'},
    {name: 'prompt', color: '#2dd4bf'},
    {name: 'other', color: '#cbd5e1'},
];
// Mirrors CATEGORY_AI_HINT in scripts/task_category.py.
const CATEGORY_AI_HINT = "No Alt+number: AI picks the category from the new title and this session's context";
/** How long the chosen-category notice stays at the popup's top-left corner. */
const CATEGORY_NOTICE_MS = 2600;
/** Payload older than this is rendered dimmed — the monitor is not publishing. */
const STALE_SECONDS = 180;
/** Fallback icon for providers this extension ships no artwork for. */
const FALLBACK_ICON = 'acc-provider-generic-symbolic';
/** Phases contributing to the scoped provider counters. */
const RUNNING_PHASES = new Set(['RUNNING']);
const ATTENTION_PHASES = new Set(['WAITING', 'INTERRUPTED']);
/** Keep the CX identity endpoints in sync with agentic-cli-status@local. */
const INSTANCE_TAG_FIRST_RGB = [0x7e, 0xc8, 0xff];
const INSTANCE_TAG_LAST_RGB = [0xa8, 0x56, 0xe8];
/**
 * Agent phase palette — the SAME colors the phrase automation notes menu uses
 * for its agent badges (AGENT_PHASE_BADGE_COLORS in
 * src/overlay/notes_display.py). Keep the two in sync: a status looks the same
 * whether you read it in the notes overlay or in this panel menu.
 */
const PHASE_COLORS = {
    RUNNING: '#e6c200',
    GOAL: '#a855f7',
    QUESTION: '#c084fc',
    ANSWERED: '#5ca8ff',
    RATE: '#f472b6',
    ATTN: '#ffb454',
    WAITING: '#ffb454',
    DONE: '#22c55e',
    DRAFT: '#84c32f',
    QUEUED_RESET: '#b5d747',
    STOPPED: '#ef4444',
    INTERRUPTED: '#ef4444',
    TRANSFERRED: '#c45c5c',
    UNKNOWN: '#7f8ea3',
};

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

/**
 * Resolve the published payload path.
 *
 * Honors CODEX_AGENT_TRACKER_STATE_DIR so a test or a relocated tracker state
 * directory is picked up without editing the extension.
 *
 * @returns {Gio.File} the model_status_bar.json location (may not exist yet).
 */
function payloadFile() {
    const override = GLib.getenv(STATE_DIR_ENV);
    const dir = override && override.length > 0
        ? override
        : GLib.build_filenamev([GLib.get_user_state_dir(), STATE_DIR_NAME]);
    return Gio.File.new_for_path(GLib.build_filenamev([dir, PAYLOAD_FILENAME]));
}

/**
 * Read and validate the published document.
 *
 * Parameters: file - payload location.
 * Returns: normalized payload, or null when absent/unreadable/
 *     mid-write (the monitor writes atomically, but a truncated read still
 *     must never throw into the Shell).
 */
function readPayload(file) {
    let bytes;
    try {
        const [ok, contents] = file.load_contents(null);
        if (!ok) {
            return null;
        }
        bytes = contents;
    } catch (_error) {
        // Missing file is the normal "ACC not running yet" case.
        return null;
    }

    let parsed;
    try {
        parsed = JSON.parse(new TextDecoder().decode(bytes));
    } catch (error) {
        logError(error, 'acc-model-status: unparsable payload');
        return null;
    }
    if (!parsed || typeof parsed !== 'object') {
        return null;
    }

    const providers = Array.isArray(parsed.providers) ? parsed.providers : [];
    const harnessRates = Array.isArray(parsed.harness_rates) ? parsed.harness_rates : [];
    const result = {
        providers: providers.filter(entry => entry && typeof entry === 'object'),
        harnessRates: harnessRates.filter(entry => entry && typeof entry === 'object'),
        totalLive: Number(parsed.total_live) || 0,
        totalRunning: Number(parsed.total_running) || 0,
        codexInstanceCount: Math.max(1, Number(parsed.codex_instance_count) || 1),
        announcementsMuted: parsed.announcements_muted === true,
        updatedAt: typeof parsed.updated_at === 'string' ? parsed.updated_at : '',
    };
    return result;
}

/**
 * Load unread completion decisions from the tracker state directory.
 *
 * @param {Gio.File} file - local state file next to the published payload.
 * @returns {Map<string, object>} prior phase and acknowledgement by session.
 */
function readUnreadStates(file) {
    try {
        if (!file.query_exists(null))
            return new Map();
        const [ok, bytes] = file.load_contents(null);
        if (!ok)
            return new Map();
        const rows = JSON.parse(new TextDecoder().decode(bytes));
        if (!Array.isArray(rows))
            return new Map();
        return new Map(rows.filter(row => Array.isArray(row) && row.length === 2 &&
            typeof row[0] === 'string' && row[1] && typeof row[1] === 'object'));
    } catch (error) {
        logError(error, 'acc-model-status: unread completion state unavailable');
        return new Map();
    }
}

/**
 * Save completion decisions only when a phase or acknowledgement changes.
 *
 * @param {Gio.File} file - local state file next to the published payload.
 * @param {Map<string, object>} states - current decisions by session.
 */
function saveUnreadStates(file, states) {
    try {
        GLib.mkdir_with_parents(file.get_parent().get_path(), 0o700);
        GLib.file_set_contents(file.get_path(), JSON.stringify([...states]));
        GLib.chmod(file.get_path(), 0o600);
    } catch (error) {
        logError(error, 'acc-model-status: could not save unread completion state');
    }
}

/**
 * Load persisted tok/s samples per harness from the tracker state directory.
 *
 * @param {Gio.File} file - local rate-history file next to the published payload.
 * @returns {Map<string, Array<{t: number, rate: number}>>} samples by harness kind.
 */
function readRateHistory(file) {
    print(`file=${file}`);
    try {
        if (!file.query_exists(null))
            return new Map();
        const [ok, bytes] = file.load_contents(null);
        if (!ok)
            return new Map();
        const rows = JSON.parse(new TextDecoder().decode(bytes));
        if (!Array.isArray(rows))
            return new Map();
        const history = new Map();
        for (const row of rows) {
            if (!Array.isArray(row) || row.length !== 2 || typeof row[0] !== 'string' || !Array.isArray(row[1]))
                continue;
            const samples = row[1]
                .filter(sample => sample && Number.isFinite(Number(sample.t)) && Number.isFinite(Number(sample.rate)))
                .map(sample => ({t: Number(sample.t), rate: Number(sample.rate)}));
            if (samples.length > 0)
                history.set(row[0], samples);
        }
        print([...history.keys()]);
        return history;
    } catch (error) {
        logError(error, 'acc-model-status: rate history unavailable');
        return new Map();
    }
}

/**
 * Persist tok/s samples per harness so the peak measurement survives reloads.
 *
 * @param {Gio.File} file - local rate-history file next to the published payload.
 * @param {Map<string, Array<{t: number, rate: number}>>} history - samples by harness kind.
 */
function saveRateHistory(file, history) {
    try {
        GLib.mkdir_with_parents(file.get_parent().get_path(), 0o700);
        GLib.file_set_contents(file.get_path(), JSON.stringify([...history].map(([kind, samples]) =>
            [kind, samples.map(sample => ({t: sample.t, rate: sample.rate}))])));
        GLib.chmod(file.get_path(), 0o600);
    } catch (error) {
        logError(error, 'acc-model-status: could not save rate history');
    }
}

/**
 * Record one tok/s sample per published harness (including 0 rates, so the
 * time series covers idle stretches) and prune samples older than the window.
 *
 * @param {Map<string, Array<{t: number, rate: number}>>} history - sample store by kind.
 * @param {object} payload - normalized payload with ``harnessRates``.
 * @param {number} now - sample timestamp in milliseconds.
 * @returns {boolean} whether any sample was added and the store should be saved.
 */
function recordRateSamples(history, payload, now) {
    print(`now=${now}`);
    let changed = false;
    const rows = Array.isArray(payload?.harnessRates) ? payload.harnessRates : [];
    for (const row of rows) {
        const kind = String(row?.kind || '');
        const rate = Number(row?.tokens_per_second);
        if (!kind || !Number.isFinite(rate) || rate < 0)
            continue;
        const samples = history.get(kind) || [];
        samples.push({t: now, rate});
        history.set(kind, samples);
        changed = true;
    }
    for (const [kind, samples] of history) {
        const before = samples.length;
        while (samples.length > 0 && samples[0].t < now - RATE_WINDOW_MS)
            samples.shift();
        if (samples.length !== before)
            changed = true;
        if (samples.length === 0)
            history.delete(kind);
    }
    print(changed);
    return changed;
}

/**
 * Peak of the trailing-window moving average; a lone spike is diluted by the
 * window, so unusual peaks do not dominate the reference.
 *
 * For every sample, take the mean of the samples within ``RATE_WINDOW_MS``
 * ending at that sample, then return the maximum of those means.
 *
 * @param {Array<{t: number, rate: number}>} samples - pruned samples for one harness.
 * @returns {number} the peak moving average, or 0 when there are no samples.
 */
function peakWindowAverage(samples) {
    print(`samples=${samples?.length}`);
    let peak = 0;
    for (let i = 0; i < samples.length; i++) {
        let sum = 0;
        let count = 0;
        for (let j = i; j >= 0 && samples[j].t >= samples[i].t - RATE_WINDOW_MS; j--) {
            sum += samples[j].rate;
            count += 1;
        }
        if (count > 0)
            peak = Math.max(peak, sum / count);
    }
    print(peak);
    return peak;
}

/**
 * Convert an hsl() color to the ``#rrggbb`` form Pango markup accepts
 * (``foreground`` rejects ``hsl(...)`` and the chip would stay white).
 *
 * @param {number} h - hue in degrees (0-360).
 * @param {number} s - saturation percent (0-100).
 * @param {number} l - lightness percent (0-100).
 * @returns {string} hex color like ``#3df53d``.
 */
function hslHex(h, s, l) {
    print(`h=${h} s=${s} l=${l}`);
    const c = (1 - Math.abs(2 * l / 100 - 1)) * s / 100;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = l / 100 - c / 2;
    let rgb;
    if (h < 60) rgb = [c, x, 0];
    else if (h < 120) rgb = [x, c, 0];
    else if (h < 180) rgb = [0, c, x];
    else if (h < 240) rgb = [0, x, c];
    else if (h < 300) rgb = [x, 0, c];
    else rgb = [c, 0, x];
    const channel = v => Math.round((v + m) * 255).toString(16).padStart(2, '0');
    const hex = `#${channel(rgb[0])}${channel(rgb[1])}${channel(rgb[2])}`;
    print(hex);
    return hex;
}

/**
 * Color for one tok/s chip: red when the rate is 0, green when the moving
 * average reaches its 15s peak, and a gradient in between.
 *
 * @param {number} rate - current tokens per second.
 * @param {Array<{t: number, rate: number}>} samples - pruned samples for the harness.
 * @returns {string} a ``#rrggbb`` color from red (hue 0) to green (hue 120).
 */
function rateChipColor(rate, samples) {
    print(`rate=${rate} samples=${samples?.length}`);
    const peak = peakWindowAverage(samples);
    let fraction;
    if (!(rate > 0))
        fraction = 0;
    else if (!(peak > 0))
        fraction = 1;
    else {
        const now = samples.at(-1)?.t ?? 0;
        let sum = 0;
        let count = 0;
        for (const sample of samples) {
            if (sample.t >= now - RATE_WINDOW_MS) {
                sum += sample.rate;
                count += 1;
            }
        }
        const moving = count > 0 ? sum / count : rate;
        fraction = Math.min(1, Math.max(0, moving / peak));
    }
    const color = hslHex(Math.round(fraction * 120), 90, 60);
    print(color);
    return color;
}



/** Identify panel keys that are safe to remember after a restart.
 * Parameters: key - a published task identity or a generated panel slot.
 * Returns: whether the key identifies a task rather than an anonymous slot.
 */
function isPersistentPanelTaskKey(key) {
    print(`key=${key}`);
    const result = typeof key === 'string' && key.trim().length > 0 && !key.startsWith(PANEL_SLOT_PREFIX);
    print(result);
    return result;
}

/** Read saved task identities on the first panel refresh.
 * Parameters: file - per-user hidden task state document.
 * Returns: a set of saved keys, empty if the document is absent or unreadable.
 */
function readHiddenPanelTasks(file) {
    print(`file=${file}`);
    const hidden = new Set();
    try {
        if (file?.query_exists(null)) {
            const [ok, bytes] = file.load_contents(null);
            const keys = ok ? JSON.parse(new TextDecoder().decode(bytes)) : null;
            if (Array.isArray(keys)) {
                for (const key of keys.filter(isPersistentPanelTaskKey))
                    hidden.add(key);
            }
        }
    } catch (error) {
        print(`acc-model-status: could not read hidden taskbar instances: ${error.message}`);
    }
    print([...hidden]);
    return hidden;
}

/** Atomically save and flush hidden task identities to disk.
 * Parameters: file - per-user hidden task state document; hidden - proposed visibility set.
 * Returns: whether the persistent write succeeded.
 */
function saveHiddenPanelTasks(file, hidden) {
    print(`file=${file} hidden=${JSON.stringify([...hidden])}`);
    let saved = false;
    try {
        GLib.mkdir_with_parents(file.get_parent().get_path(), 0o700);
        const contents = JSON.stringify([...hidden].filter(isPersistentPanelTaskKey));
        saved = GLib.file_set_contents_full(file.get_path(), new TextEncoder().encode(contents),
            GLib.FileSetContentsFlags.CONSISTENT | GLib.FileSetContentsFlags.DURABLE, 0o600);
    } catch (error) {
        print(`acc-model-status: could not save hidden taskbar instances: ${error.message}`);
    }
    print(saved);
    return saved;
}

/**
 * Compute the panel identity of one task row.
 * Parameters: provider - owning provider record; agent - one task row; index - its position in the provider.
 * Returns: the stable panel key used for hidden-task state and bar lookups.
 */
function panelEntryKey(provider, agent, index) {
    print(`provider=${provider} agent=${agent} index=${index}`);
    const result = String(agent.session_id || agent.tmux_name || agent.key ||
        `${PANEL_SLOT_PREFIX}${provider.kind}:${index}`);
    print(result);
    return result;
}

/**
 * Read the exact ACC session identity carried by a hidden login terminal.
 * Parameters: window - possible Meta.Window.
 * Returns: the ACC identity, or an empty string for other windows.
 */
function hiddenStartupSessionId(window) {
    print(`window=${window}`);
    const prefix = 'acc-hidden-startup:';
    const instance = window?.get_wm_class_instance?.() ?? '';
    const result = instance.startsWith(prefix) ? instance.slice(prefix.length) : '';
    print(result);
    return result;
}

/**
 * Find the live Shell window bound to a stable sequence.
 * Parameters: sequence - stable Shell window sequence of a task row.
 * Returns: the matching Meta.Window, or null when no live window matches.
 */
function findWindowBySequence(sequence) {
    print(`sequence=${sequence}`);
    const actor = Number.isInteger(sequence)
        ? global.get_window_actors().find(item => item.meta_window &&
            item.meta_window.get_stable_sequence() === sequence)
        : null;
    const result = actor ? actor.meta_window : null;
    print(result);
    return result;
}

/**
 * Find the live window sequence published for one panel task key.
 * Parameters: payload - latest scoped agent snapshot; key - panel task identity.
 * Returns: the integer stable window sequence, or null when the task has no live window.
 */
function panelTaskWindowSequence(payload, key) {
    print(`payload=${payload} key=${key}`);
    let result = null;
    for (const provider of payload?.providers || []) {
        (provider.agents || []).forEach((agent, index) => {
            if (result === null && panelEntryKey(provider, agent, index) === key &&
                Number.isInteger(agent.windowSequence))
                result = agent.windowSequence;
        });
    }
    print(result);
    return result;
}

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

/**
 * Age of an ISO-8601 timestamp in seconds.
 *
 * @param {string} iso - timestamp from the payload.
 * @returns {number} seconds since publication, or 0 when unparsable (an
 *     unreadable timestamp must not make a fresh payload look stale).
 */
function ageSeconds(iso) {
    if (!iso)
        return 0;
    const stamp = Date.parse(iso);
    if (Number.isNaN(stamp))
        return 0;
    return Math.max(0, (Date.now() - stamp) / 1000);
}

/**
 * Normalize user-visible identity text for stable title matching.
 *
 * @param {*} value - payload field or Shell window title.
 * @returns {string} case-folded text with whitespace collapsed.
 */
function normalizedIdentity(value) {
    return String(value || '').trim().replace(/\s+/g, ' ').toLocaleLowerCase();
}

/**
 * Return how strongly one ACC agent row matches one terminal window title.
 *
 * ACC owns Kitty titles in the form ``description - project - worktree``.
 * The payload carries that same summarized description, plus session/tmux
 * identities. Exact identity markers win; the normal title prefix is the
 * fallback. Placeholder rows such as ``(codex)`` intentionally do not match.
 *
 * @param {object} agent - agent metadata from the ACC payload.
 * @param {string} title - title read from Meta.Window.
 * @returns {number} positive match score, or zero for no match.
 */
function agentWindowMatchScore(agent, title) {
    const windowTitle = normalizedIdentity(title);
    if (!windowTitle)
        return 0;

    const sessionId = normalizedIdentity(agent.session_id);
    if (sessionId && windowTitle.includes(sessionId))
        return 30000 + sessionId.length;
    const tmuxName = normalizedIdentity(agent.tmux_name);
    if (tmuxName && windowTitle.includes(tmuxName))
        return 20000 + tmuxName.length;

    const agentTitle = normalizedIdentity(agent.title);
    if (!agentTitle || /^\([^)]+\)$/.test(agentTitle))
        return 0;
    if (windowTitle !== agentTitle && !windowTitle.startsWith(`${agentTitle} - `))
        return 0;

    let score = 10000 + agentTitle.length;
    const worktree = String(agent.worktree || '').replace(/\/+$/, '');
    const projectSlug = normalizedIdentity(worktree.split('/').pop());
    if (projectSlug && windowTitle.includes(` - ${projectSlug} - `))
        score += 1000;
    return score;
}

/** Return a numeric monitor sort key, placing unknown monitors last. */
function monitorSortValue(monitor) {
    if (monitor === null || monitor === undefined)
        return Number.MAX_SAFE_INTEGER;
    const number = Number(monitor);
    return Number.isInteger(number) && number >= 0
        ? number
        : Number.MAX_SAFE_INTEGER;
}

/** Return a numeric workspace sort key, placing unknown workspaces last. */
function workspaceSortValue(workspace) {
    const number = Number(workspace) || 0;
    return number > 0 ? number : Number.MAX_SAFE_INTEGER;
}

/**
 * Read the corner badge IDs published by ACC's outline helper.
 * Parameters: file - outline_window_index.json beside the task payload.
 * Returns: a map from note identity to its workspace badge, desktop and optional X11 window ID.
 */
function readWindowDisplayIds(file) {
    print(`file=${file}`);
    const ids = new Map();
    try {
        const [ok, bytes] = file.load_contents(null);
        const parsed = ok ? JSON.parse(new TextDecoder().decode(bytes)) : null;
        for (const row of Array.isArray(parsed?.windows) ? parsed.windows : []) {
            const identity = row?.note_id;
            const id = row?.number;
            if (identity && (typeof id === 'number' || typeof id === 'string') &&
                Number.isInteger(Number(id)) && Number(id) > 0) {
                const x11Id = Number.isSafeInteger(row.x11_id) && row.x11_id > 0 ? row.x11_id : null;
                ids.set(String(identity), {id: Number(id), desktop: row.desktop, x11Id});
            }
        }
    } catch (_error) {
        // Missing or corrupt numbering must not hide open task rows.
    }
    print(ids);
    return ids;
}

/**
 * Read the permanent CLI window IDs published by ACC's outline helper.
 *
 * The white digits in a terminal's top-left corner are a durable per-window
 * number (cli_window_ids.json display_id), unlike the per-workspace badge.
 * Both the note identity and the instance identity key the map, because task
 * rows may carry either.
 *
 * Parameters: file - cli_window_ids.json beside the task payload.
 * Returns: a map from note/instance identity to its permanent ID and desktop.
 */
function readPermanentWindowIds(file) {
    print(`file=${file}`);
    const ids = new Map();
    try {
        const [ok, bytes] = file.load_contents(null);
        const parsed = ok ? JSON.parse(new TextDecoder().decode(bytes)) : null;
        for (const row of Array.isArray(parsed?.windows) ? parsed.windows : []) {
            const id = row?.display_id;
            if ((typeof id !== 'number' && typeof id !== 'string') ||
                !Number.isInteger(Number(id)) || Number(id) <= 0)
                continue;
            const entry = {id: Number(id), desktop: row.desktop};
            for (const identity of [row?.note_id, row?.instance_id]) {
                if (identity)
                    ids.set(String(identity), entry);
            }
        }
    } catch (_error) {
        // Missing or corrupt ledger must not hide open task rows.
    }
    print(ids);
    return ids;
}

/**
 * Normalize the published display ID, keeping unknown IDs last.
 * Parameters: agent - one task row, optionally joined to its corner badge.
 * Returns: the numeric display ID, or a final-position sentinel.
 */
function windowDisplaySortValue(agent) {
    const id = agent.window_display_id;
    const result = id !== null && id !== undefined &&
        Number.isInteger(Number(id)) && Number(id) >= 0
        ? Number(id) : Number.MAX_SAFE_INTEGER;
    return result;
}

/**
 * Look up the outline entry for a published task.
 * Parameters: agent - task with its stable identities; ids - outline entries by published identity.
 * Returns: the most specific available outline entry, or undefined.
 */
function windowDisplayIndexEntry(agent, ids) {
    print(`agent=${agent} ids=${ids}`);
    const result = [agent.note_id, agent.tmux_name, agent.session_id, agent.key]
        .map(identity => ids.get(String(identity || ''))).find(Boolean);
    print(result);
    return result;
}

/**
 * Join the outline helper's IDs to scoped task rows without changing identity.
 * Parameters: payload - task rows scoped to live windows; ids - published ID map.
 * Returns: a copied payload with corner display IDs on matching desktops.
 */
function withWindowDisplayIds(payload, ids) {
    print(`payload=${payload} ids=${ids}`);
    const providers = payload.providers.map(provider => ({...provider,
        agents: (provider.agents || []).map(agent => {
            const indexed = windowDisplayIndexEntry(agent, ids);
            const matches = indexed && Number.isInteger(indexed.desktop) &&
                indexed.desktop + 1 === Number(agent.workspace) &&
                (!indexed.x11Id || !agent.windowX11Id || indexed.x11Id === agent.windowX11Id);
            return {...agent, window_display_id: matches ? indexed.id : null};
        }),
    }));
    const result = {...payload, providers};
    print(result);
    return result;
}

/**
 * Join the permanent CLI window IDs to scoped task rows without changing identity.
 * Parameters: payload - task rows scoped to live windows; ids - published permanent ID map.
 * Returns: a copied payload with permanent window IDs on matching desktops.
 */
function withPermanentWindowIds(payload, ids) {
    print(`payload=${payload} ids=${ids}`);
    const providers = payload.providers.map(provider => ({...provider,
        agents: (provider.agents || []).map(agent => {
            const indexed = windowDisplayIndexEntry(agent, ids);
            const matches = indexed && Number.isInteger(indexed.desktop) &&
                indexed.desktop + 1 === Number(agent.workspace);
            return {...agent, window_permanent_id: matches ? indexed.id : null};
        }),
    }));
    const result = {...payload, providers};
    print(result);
    return result;
}

/**
 * Sort workspace rows by numeric corner IDs before monitor fallbacks.
 * Parameters: left - first task/provider pair; right - second task/provider pair.
 * Returns: negative, zero, or positive ordering comparison.
 */
function compareWorkspaceEntries(left, right) {
    const result = workspaceSortValue(left.agent.workspace) - workspaceSortValue(right.agent.workspace) ||
        windowDisplaySortValue(left.agent) - windowDisplaySortValue(right.agent) ||
        monitorSortValue(left.agent.monitor) - monitorSortValue(right.agent.monitor) ||
        String(left.provider.label || '').localeCompare(String(right.provider.label || '')) ||
        String(left.agent.title || '').localeCompare(String(right.agent.title || ''));
    return result;
}

/**
 * Group once per workspace with numeric ID ordering inside each section.
 * Parameters: entries - task/provider pairs from all workspaces.
 * Returns: workspace groups sorted by workspace and numeric corner ID.
 */
function groupWorkspaceEntries(entries) {
    const groups = new Map();
    for (const entry of entries) {
        const workspace = Number(entry.agent.workspace) || 0;
        let group = groups.get(workspace);
        if (!group) {
            group = {workspace, entries: []};
            groups.set(workspace, group);
        }
        group.entries.push(entry);
    }

    const orderedGroups = Array.from(groups.values());
    for (const group of orderedGroups)
        group.entries.sort(compareWorkspaceEntries);
    orderedGroups.sort((left, right) => workspaceSortValue(left.workspace) -
        workspaceSortValue(right.workspace));
    return orderedGroups;
}

/**
 * Build the lowercase search haystack for one agent entry.
 *
 * Joins every human-meaningful field of the row (title, project tag, session
 * and tmux identity, provider label/kind, phase, workspace tag, the CLI
 * window's top-left corner badge as `#<n>`, and the permanent window ID painted
 * as white digits beside it as a bare number) so one substring match can hit
 * any of them.
 *
 * Parameters: entry - one {provider, agent} pair from the scoped payload.
 * Returns: the single-space-joined lowercase haystack string.
 */
function agentSearchHaystack(entry) {
    print(`entry=${entry}`);
    const agent = entry?.agent || {};
    const provider = entry?.provider || {};
    const cornerId = Number(agent.window_display_id);
    const permanentId = Number(agent.window_permanent_id);
    const parts = [
        agent.title,
        agent.project_tag,
        agent.session_id,
        agent.tmux_name,
        agent.model,
        agent.kind,
        provider.label,
        provider.kind,
        agent.phase,
        agent.workspace ? `w${agent.workspace}` : '',
        Number.isInteger(cornerId) && cornerId > 0 ? `#${cornerId}` : '',
        Number.isInteger(permanentId) && permanentId > 0 ? `${permanentId}` : '',
    ];
    const result = parts
        .filter(part => part !== null && part !== undefined && part !== '')
        .map(part => String(part).toLowerCase())
        .join(' ');
    print(result);
    return result;
}

/**
 * Parse the text field into case-insensitive search terms.
 * Parameters: query - text entered into the search bar.
 * Returns: lowercase words with whitespace discarded.
 */
function parseAgentSearchQuery(query) {
    print(`query=${query}`);
    const tokens = query.toLowerCase().split(/\s+/).filter(Boolean);
    print(tokens);
    return tokens;
}

/**
 * Keep agent entries whose search text contains every query token.
 * Parameters: entries - {provider, agent} entries to search; tokens - normalized query terms.
 * Returns: the matching entries, preserving the original order.
 */
function filterAgentEntriesForQuery(entries, tokens) {
    print(`entries=${entries} tokens=${tokens}`);
    const result = tokens.length === 0 ? entries.slice() : entries.filter(entry => {
        const haystack = agentSearchHaystack(entry);
        return tokens.every(token => haystack.includes(token));
    });
    print(result);
    return result;
}

/**
 * Paint a dashed grey line across the separator's allocated content width.
 * Parameters: area - DrawingArea being repainted at the current menu width.
 * Returns: undefined after releasing its Cairo context.
 */
function paintMonitorSeparator(area) {
    const [width] = area.get_surface_size();
    const context = area.get_context();
    context.setSourceRGBA(0.63, 0.63, 0.63, 0.55);
    context.setLineWidth(1);
    context.setDash([6, 4], 0);
    context.moveTo(0, 0.5);
    context.lineTo(width, 0.5);
    context.stroke();
    context.$dispose();
}

/**
 * Build a compact dashed separator with the standard line's side margins.
 * Parameters: none.
 * Returns: a noninteractive native separator with a full-width dashed drawing.
 */
function buildMonitorSeparator() {
    const separator = new PopupMenu.PopupSeparatorMenuItem();
    separator.actor.add_style_class_name('ams-monitor-separator');
    for (const child of separator.get_children()) {
        if (child.has_style_class_name('popup-separator-menu-item-separator'))
            child.destroy();
    }
    const area = new St.DrawingArea({
        style_class: 'popup-separator-menu-item-separator ams-monitor-dashes',
        x_expand: true,
        y_align: Clutter.ActorAlign.CENTER,
    });
    area.connect('repaint', paintMonitorSeparator);
    separator.add_child(area);
    return separator;
}

/**
 * Match the ACC payload to every open agent window, preserving real workspace.
 *
 * Matching is one-to-one: a single terminal window can select at most one
 * payload row. This matters when historical sessions share the same summary;
 * one open window must never resurrect every matching detached session.
 * Provider and footer counts are recomputed from the selected rows.
 *
 * Parameters: payload - normalized ACC document; windows - live Shell window descriptors;
 * renames - temporary session-to-window associations awaiting the renamed title;
 * outline - published window index with exact X11 identities when available.
 * Returns: payload containing only agents backed by open windows.
 */
function scopePayloadToWindows(payload, windows, renames, outline = new Map()) {
    print(`payload=${payload} windows=${windows} renames=${renames} outline=${outline}`);
    const candidates = [];
    for (const provider of payload.providers) {
        const agents = Array.isArray(provider.agents) ? provider.agents : [];
        for (const agent of agents)
            candidates.push({provider, agent});
    }

    const selected = new Map();
    const reservedWindows = new Set();
    // Match startup windows by the exact identity supplied by ACC at launch.
    for (const window of windows) {
        if (!window.startupSessionId)
            continue;
        reservedWindows.add(window);
        const agent = candidates.find(candidate => candidate.agent.session_id === window.startupSessionId)?.agent;
        if (agent && !selected.has(agent))
            selected.set(agent, window);
    }
    // Window title notifications can precede the matching tracker snapshot, or
    // vice versa. Reserve the same open window before trying title matches.
    for (const [sessionId, rename] of renames ?? []) {
        const window = windows.find(current => current.sequence === rename.sequence);
        const agent = candidates.find(candidate => candidate.agent.session_id === sessionId)?.agent;
        if (!window || !agent || reservedWindows.has(window) || selected.has(agent) || rename.expiresAt <= Date.now()) {
            renames.delete(sessionId);
            continue;
        }
        selected.set(agent, window);
        reservedWindows.add(window);
        if (agent.title !== rename.previousTitle &&
            agentWindowMatchScore(agent, window.title))
            renames.delete(sessionId);
    }
    // Resolve indexed windows first so equal titles cannot swap sessions as
    // windows are restacked. Confirm the title still fits to reject a stale XID.
    const windowsByX11Id = new Map(windows.filter(window => window.x11Id)
        .map(window => [window.x11Id, window]));
    if (windowsByX11Id.size && outline.size) {
        for (const {agent} of candidates) {
            if (selected.has(agent))
                continue;
            const window = windowsByX11Id.get(windowDisplayIndexEntry(agent, outline)?.x11Id);
            if (window && !reservedWindows.has(window) && agentWindowMatchScore(agent, window.title)) {
                selected.set(agent, window);
                reservedWindows.add(window);
            }
        }
    }
    for (const window of windows) {
        if (reservedWindows.has(window))
            continue;
        let best = null;
        let bestScore = 0;
        for (const candidate of candidates) {
            if (selected.has(candidate.agent))
                continue;
            const score = agentWindowMatchScore(candidate.agent, window.title);
            if (score > bestScore) {
                best = candidate;
                bestScore = score;
            }
        }
        if (best)
            selected.set(best.agent, window);
    }

    const providers = [];
    let totalLive = 0;
    let totalRunning = 0;
    for (const provider of payload.providers) {
        const sourceAgents = Array.isArray(provider.agents) ? provider.agents : [];
        const agents = sourceAgents
            .filter(agent => selected.has(agent))
            .map(agent => {
                const match = selected.get(agent);
                return {
                    ...agent,
                    monitor: match.monitor,
                    workspace: match.workspace,
                    current_workspace: match.current,
                    focused: match.focused,
                    minimized: match.minimized === true,
                    windowSequence: match.sequence,
                    windowX11Id: match.x11Id,
                };
            })
            .sort((left, right) => compareWorkspaceEntries(
                {provider, agent: left}, {provider, agent: right}));
        if (agents.length === 0)
            continue;
        const running = agents.filter(agent =>
            RUNNING_PHASES.has(String(agent.phase || '').trim().toUpperCase())).length;
        const attention = agents.filter(agent =>
            ATTENTION_PHASES.has(String(agent.phase || '').trim().toUpperCase())).length;
        providers.push({...provider, agents, live: agents.length, running, attention});
        totalLive += agents.length;
        totalRunning += running;
    }
    const result = {...payload, providers, totalLive, totalRunning};
    print(result);
    return result;
}

/**
 * Count completed turns whose terminal has not received focus since finishing.
 *
 * Confirmed ready identities survive phase redraws and work-history updates.
 * Missing state baselines old completions as read; only a finish within 30
 * seconds can arm on first observation. Saved unread decisions remain valid
 * without an age limit. Legacy payloads retain their phase-based contract.
 * Keep the state by session identity so sorting and workspace moves cannot
 * transfer an unread mark to another terminal.
 *
 * @param {object} payload - agent rows scoped to open windows.
 * @param {Map<string, object>} states - prior phase and unread state by session.
 * @param {number} nowMillis - current time used to reject historical baselines.
 * @returns {number} completed turns still waiting to be opened.
 */
function unreadCompletionCount(payload, states, nowMillis = Date.now()) {
    let count = 0;
    for (const provider of payload.providers || []) {
        for (const agent of provider.agents || []) {
            const key = String(agent.session_id || agent.tmux_name || agent.key || '');
            if (!key) {
                agent.unread_completion = false;
                continue;
            }
            const phase = String(agent.phase || '').trim().toUpperCase();
            const previous = states.get(key);
            if (Object.prototype.hasOwnProperty.call(agent, 'ready_completed_at')) {
                const rawCompletion = String(agent.ready_completed_at || '');
                const completionMillis = Date.parse(rawCompletion);
                const confirmed = previous?.confirmed === true;
                const previousMillis = Date.parse(previous?.completedAt || '');
                const valid = Number.isFinite(completionMillis) &&
                    completionMillis <= nowMillis + 1000 &&
                    (!confirmed || !Number.isFinite(previousMillis) ||
                        completionMillis >= previousMillis);
                const completedAt = valid ? rawCompletion : '';
                const sameCompletion = completedAt &&
                    previous?.completedAt === completedAt;
                let unread = confirmed ? Boolean(previous.unread) : false;
                if (completedAt) {
                    if (sameCompletion && (confirmed || previous.unread === false)) {
                        unread = Boolean(previous.unread);
                    } else if (confirmed && previous.completedAt) {
                        // Only a later confirmed finish creates new attention.
                        unread = completionMillis > Date.parse(previous.completedAt);
                    } else {
                        // Migration and lost state must not rearm old DONE rows.
                        unread = nowMillis - completionMillis <= 30000;
                    }
                }
                if (agent.focused)
                    unread = false;
                agent.unread_completion = phase === 'DONE' && valid && unread;
                // Preserve identity through temporary RUNNING/empty-marker ticks.
                states.set(key, {phase, unread, confirmed: true,
                    completedAt: completedAt || (confirmed ? previous.completedAt : '')});
                if (agent.unread_completion)
                    count += 1;
                continue;
            }
            const completedAt = String(agent.last_worked_at || '');
            const sameCompletion = previous?.phase === 'DONE' &&
                (!completedAt || !previous.completedAt ||
                    previous.completedAt === completedAt);
            const unread = phase === 'DONE' && !agent.focused &&
                (sameCompletion ? previous.unread : true);
            agent.unread_completion = unread;
            states.set(key, {phase, unread, completedAt});
            if (unread)
                count += 1;
        }
    }
    return count;
}

/**
 * Count finished, unopened agents by workspace.
 *
 * Drives steady green `W<n>:<count>` badges in the panel and matching menu
 * headings. A finished turn disappears from both as soon as its terminal gets
 * focus; waiting, stopped, and already opened turns do not raise a marker.
 *
 * @param {object} payload - payload already scoped to live windows, so every
 *     agent carries the `workspace`/`current_workspace` of its own window.
 * @returns {Array<{workspace: number, count: number, current: boolean,
 *     label: string}>} one entry per workspace with at least one unread
 *     agent, in ascending workspace order. Agents whose window could not be
 *     resolved (workspace 0) are skipped — there is nowhere to switch to.
 */
function workspaceAttentionCounts(payload) {
    const providers = Array.isArray(payload?.providers) ? payload.providers : [];
    const byWorkspace = new Map();
    for (const provider of providers) {
        const agents = Array.isArray(provider.agents) ? provider.agents : [];
        for (const agent of agents) {
            if (!agent.unread_completion ||
                String(agent.phase || '').trim().toUpperCase() !== 'DONE')
                continue;
            const workspace = Number(agent.workspace) || 0;
            if (workspace <= 0)
                continue;
            const entry = byWorkspace.get(workspace) ||
                {workspace, count: 0, current: false, label: ''};
            entry.count += 1;
            entry.current = entry.current || Boolean(agent.current_workspace);
            byWorkspace.set(workspace, entry);
        }
    }
    const entries = [...byWorkspace.values()]
        .sort((left, right) => left.workspace - right.workspace);
    for (const entry of entries)
        entry.label = `W${entry.workspace}:${entry.count}`;
    return entries;
}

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
function buildPanelTaskCell(agent, focusAgent = null, toggleHidden = null, inRecovery = false, requestCompletion = null) {
    print(`agent=${agent} focusAgent=${focusAgent} toggleHidden=${toggleHidden} inRecovery=${inRecovery} requestCompletion=${requestCompletion}`);
    const actionable = Boolean(focusAgent && Number.isInteger(agent.windowSequence));
    const cell = new St.Widget({
        style_class: 'ams-panel-task-cell',
        layout_manager: new Clutter.BinLayout(),
        width: inRecovery ? 58 : 52,
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
        clip_to_allocation: true,
        reactive: Boolean(toggleHidden || requestCompletion || actionable),
        can_focus: actionable,
        track_hover: actionable,
    });
    const logo = new St.Icon({
        style_class: 'ams-panel-task-logo',
        icon_size: cell.width,
        x_expand: true,
        y_expand: true,
        x_align: Clutter.ActorAlign.CENTER,
        y_align: Clutter.ActorAlign.CENTER,
        reactive: false,
        visible: false,
    });
    const bar = buildPanelTaskProgress(agent);
    bar.x_align = Clutter.ActorAlign.CENTER;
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
    cell._amsBar = bar;
    cell._amsSelection = selection;
    bar._amsLogo = logo;
    bar._amsInstanceLabel = instance;
    bar._amsEstimateLabel = estimate;
    bar._amsRuntimeLabel = runtime;
    // Keep the watermark below the fill and both rows of labels.
    cell.add_child(logo);
    cell.add_child(bar);
    footer.add_child(instance);
    footer.add_child(estimate);
    cell.add_child(footer);
    cell.add_child(runtime);
    cell.add_child(selection);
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
 * Draw larger round grey workspace dots through the full allocated panel height.
 * Parameters: area - divider DrawingArea with its current allocated size.
 * Returns: undefined after releasing the Cairo drawing context.
 */
function paintPanelWorkspaceSeparator(area) {
    const [width, height] = area.get_surface_size();
    const context = area.get_context();
    context.setSourceRGBA(0.63, 0.63, 0.63, 0.55);
    context.setLineWidth(2);
    context.setLineCap(Cairo.LineCap.ROUND);
    // GJS requires positive dash lengths; round caps turn this tiny dash into a dot.
    context.setDash([0.01, 5.99], 0);
    context.moveTo(width / 2, 0);
    context.lineTo(width / 2, height);
    context.stroke();
    context.$dispose();
}

/**
 * Build an inert full-height dotted separator between workspace progress groups.
 * Parameters: none.
 * Returns: a full-height DrawingArea with no label or added interaction.
 */
function buildPanelWorkspaceSeparator() {
    const area = new St.DrawingArea({
        style_class: 'ams-panel-workspace-divider',
        width: 6,
        reactive: false,
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
    });
    area.connect('repaint', paintPanelWorkspaceSeparator);
    return area;
}

/**
 * Paint a solid one-pixel teal line through the centered half of the monitor boundary.
 * Parameters: area - monitor divider with its current allocated panel size.
 * Returns: undefined after releasing the Cairo context.
 */
function paintPanelMonitorSeparator(area) {
    const [width, height] = area.get_surface_size();
    const context = area.get_context();
    context.setSourceRGBA(0, 1, 230 / 255, 0.8);
    context.setLineWidth(1);
    context.moveTo(width / 2, height / 4);
    context.lineTo(width / 2, height * 3 / 4);
    context.stroke();
    context.$dispose();
}

/**
 * Build a centered half-height teal monitor boundary with twice the normal bar gap.
 * Parameters: none.
 * Returns: an inert DrawingArea stretching through the allocated panel height.
 */
function buildPanelMonitorSeparator() {
    const area = new St.DrawingArea({
        style_class: 'ams-panel-monitor-divider',
        // The two adjacent six-pixel gaps double the spacing around this line.
        width: 1,
        reactive: false,
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
    });
    area.connect('repaint', paintPanelMonitorSeparator);
    return area;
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
    const segments = agent.workflow?.segments;
    if (!Array.isArray(segments) || !segments.length || !Number.isFinite(width) || width <= 0 ||
        segments.some(s => !s || !phases.includes(s.phase) ||
            !['complete', 'in_progress', 'pending', 'skipped'].includes(s.status))) {
        print([]);
        return [];
    }
    width = Math.floor(width);
    let gaps = segments.slice(1).map((s, i) => s.phase === segments[i].phase ? 2 : 7);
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
        const active = segment.status === 'in_progress';
        const alpha = active || segment.status === 'complete' ? 0.24 : 0.12;
        if (right > x)
            rects.push({x, width: right - x, color, alpha, active});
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
 * Parameters: prompts - oldest-first user prompts from ACC console history.
 * Returns: first prompt, optional latest prompt and skipped count, or null without history.
 */
function taskPromptExcerpt(prompts) {
    print(`promptCount=${Array.isArray(prompts) ? prompts.length : 0}`);
    let result = null;
    if (Array.isArray(prompts) && prompts.length && prompts.every(prompt => typeof prompt === 'string')) {
        const first = prompts[0];
        const latest = prompts.length > 1 ? prompts.at(-1) : null;
        if (first.trim() || latest?.trim())
            result = {first, latest, skipped: Math.max(0, prompts.length - 2)};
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

const AccModelStatusButton = GObject.registerClass(
class AccModelStatusButton extends PanelMenu.Button {
    /**
     * Build the panel button and identify the loaded completion routing.
     *
     * Parameters: this - button instance; extension - owning extension for the icon directory.
     * Returns: undefined after initialization.
     */
    _init(extension) {
        print(`this=${typeof this} extension=${extension}`);
        super._init(0.5, 'ACC Model Status');
        print('acc-model-status: confirmed-close native session routing loaded');
        this.track_hover = false;
        // Native panel hover and open-menu styles must not paint every instance.
        this.style = 'background-color: transparent; box-shadow: none;';
        this._iconsDir = extension.dir.get_child('icons');
        this._file = payloadFile();
        this._unreadFile = this._file.get_parent().get_child(UNREAD_FILENAME);
        this._rateHistoryFile = this._file.get_parent().get_child(RATE_HISTORY_FILENAME);
        this._rateHistory = readRateHistory(this._rateHistoryFile);
        this._monitor = null;
        this._pollId = 0;
        this._refreshId = 0;
        this._runClockId = 0;
        this._panelPulseId = 0;
        this._unreadStates = readUnreadStates(this._unreadFile);
        this._unreadCount = 0;
        this._runClockActors = [];
        this._taskRows = new Map();
        this._shellSignals = [];
        this._windowSignals = new Map();
        this._taskHoverClickId = null;
        this._taskHoverLeaveId = null;
        this._recoveryClickId = null;
        this._panelQuestionsKey = null;

        this._box = new St.BoxLayout({style_class: 'ams-box panel-status-menu-box'});
        this.add_child(this._box);

        const menuManager = Main.panel.menuManager;
        this._statusMenuActionMode = menuManager._grabParams.actionMode;
        // Run before addToStatusArea registers the manager's open callback.
        this.menu.connect('open-state-changed', (_menu, isOpen) => {
            setStatusMenuActionMode(menuManager, isOpen, this._statusMenuActionMode);
            if (isOpen)
                this._hideTaskHover();
            else
                this._queueRefresh();
        });

        this._startWatching();
        this._startWindowWatching();
        this._refresh();
        print(undefined);
    }

    /**
     * Open the detailed agent menu only on a secondary pointer press.
     * Parameters: this - model-status button; event - incoming Clutter input event.
     * Returns: EVENT_STOP for panel pointer presses, otherwise EVENT_PROPAGATE.
     */
    vfunc_event(event) {
        const type = event.type();
        let result = Clutter.EVENT_PROPAGATE;
        if (type === Clutter.EventType.BUTTON_PRESS) {
            if (event.get_button() === 3)
                this.menu?.toggle();
            result = Clutter.EVENT_STOP;
        } else if (type === Clutter.EventType.TOUCH_BEGIN) {
            result = Clutter.EVENT_STOP;
        } else if (type === Clutter.EventType.LEAVE) {
            this._queueRefresh();
        }
        return result;
    }

    /**
     * Watch the payload file and start the safety-net poll.
     *
     * The Gio monitor gives near-instant updates; the timer covers monitors
     * that miss events on some filesystems and the not-yet-created case.
     */
    _startWatching() {
        try {
            this._monitor = this._file.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this._monitor.connect('changed', () => this._queueRefresh());
        } catch (error) {
            logError(error, 'acc-model-status: file monitor unavailable, polling only');
            this._monitor = null;
        }
        this._pollId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, POLL_SECONDS, () => {
            this._refresh();
            return GLib.SOURCE_CONTINUE;
        });
    }

    /** Connect one Shell signal and retain it for deterministic teardown. */
    _connectShell(object, signal, callback) {
        this._shellSignals.push([object, object.connect(signal, callback)]);
    }

    /** Watch active-workspace changes and the lifecycle of every Shell window. */
    _startWindowWatching() {
        this._connectShell(global.display, 'notify::focus-window', () =>
            this._queueRefresh());
        this._connectShell(global.workspace_manager, 'active-workspace-changed', () =>
            this._queueRefresh());
        this._connectShell(global.display, 'window-created', (_display, win) => {
            this._trackWindow(win);
            this._queueRefresh();
        });
        for (const actor of global.get_window_actors()) {
            if (actor.meta_window)
                this._trackWindow(actor.meta_window);
        }
    }

    /**
     * Track identity, workspace, position, and minimized changes until a
     * window is unmanaged.
     *
     * @param {Meta.Window} win - live Shell window.
     */
    _trackWindow(win) {
        if (!win || this._windowSignals.has(win))
            return;
        const ids = [
            win.connect('workspace-changed', () => this._queueRefresh()),
            win.connect('position-changed', () => this._queueRefresh()),
            win.connect('notify::title', () => this._queueRefresh()),
            win.connect('notify::minimized', () => this._queueRefresh()),
            win.connect('unmanaged', () => {
                const stored = this._windowSignals.get(win) || [];
                for (const id of stored)
                    win.disconnect(id);
                this._windowSignals.delete(win);
                this._queueRefresh();
            }),
        ];
        this._windowSignals.set(win, ids);
    }

    /**
     * Return every open window's title, monitor, actual workspace, minimized state, and marker.
     *
     * GNOME monitor and workspace indexes are zero-based; workspace menu
     * headings are one-based. Sorting by monitor index puts monitor 1 first.
     * A sticky window is considered part of the current workspace because
     * that is where it is presently visible.
     * Parameters: this - button observing the Shell window state.
     * Returns: live window descriptors for matching agent rows.
     */
    _openWindowDescriptors() {
        print(`this=${Object.prototype.toString.call(this)}`);
        const activeWorkspace = global.workspace_manager.get_active_workspace();
        const activeWorkspaceNumber = activeWorkspace.index() + 1;
        const focusedWindow = global.display.focus_window;
        const windows = [];
        for (const actor of global.get_window_actors()) {
            const win = actor.meta_window;
            if (!win)
                continue;
            const title = win.get_title();
            if (!title)
                continue;
            const workspaceObject = win.get_workspace();
            let workspace = workspaceObject ? workspaceObject.index() + 1 : 0;
            const monitor = win.get_monitor();
            const current = win.located_on_workspace(activeWorkspace);
            if (current && typeof win.is_on_all_workspaces === 'function' &&
                win.is_on_all_workspaces())
                workspace = activeWorkspaceNumber;
            const description = win.get_description();
            const x11Id = /^0x[0-9a-f]+$/i.test(description) ? Number(description) : null;
            windows.push({title, monitor, workspace, current, minimized: win.minimized === true, x11Id,
                startupSessionId: hiddenStartupSessionId(win),
                focused: win === focusedWindow, sequence: win.get_stable_sequence()});
        }
        print(windows);
        return windows;
    }

    /** Coalesce monitor event bursts (create/write/close) into one redraw. */
    _queueRefresh() {
        if (this._refreshId)
            return;
        this._refreshId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 120, () => {
            this._refreshId = 0;
            this._refresh();
            return GLib.SOURCE_REMOVE;
        });
    }

    /**
     * Resolve a provider icon shipped with the extension.
     *
     * @param {string} name - icon name from the payload.
     * @returns {Gio.Icon} file icon, falling back to the generic mark.
     */
    _icon(name) {
        const safe = typeof name === 'string' && /^acc-provider-[a-z0-9_-]+-symbolic$/.test(name)
            ? name
            : FALLBACK_ICON;
        let child = this._iconsDir.get_child(`${safe}.svg`);
        if (!child.query_exists(null))
            child = this._iconsDir.get_child(`${FALLBACK_ICON}.svg`);
        return new Gio.FileIcon({file: child});
    }

    /** Resolve a provider's branded icon, using color marks for Vibe and Antigravity.
     * Parameters: this - indicator button; kind - provider kind from the payload; name - published symbolic icon name.
     * Returns: Gio.Icon using mistral.svg for vibe, antigravity.svg for antigravity, otherwise the named symbolic mark.
     */
    _providerIcon(kind, name) {
        print(`this=${this} kind=${kind} name=${name}`);
        let result;
        if (kind === 'vibe')
            result = new Gio.FileIcon({file: this._iconsDir.get_child('mistral.svg')});
        else if (kind === 'antigravity')
            result = new Gio.FileIcon({file: this._iconsDir.get_child('antigravity.svg')});
        else
            result = this._icon(name);
        print(result);
        return result;
    }

    /** Refresh task widgets while the menu stays open and clickable.
     * Parameters: this - status button; payload - current visible sessions.
     * Returns: undefined.
     */
    _updateTaskRows(payload) {
        print(`this=${this} payload=${payload}`);
        const agents = new Map();
        for (const provider of payload?.providers || []) {
            for (const agent of provider.agents || []) {
                const key = String(agent.session_id || agent.tmux_name || agent.key || '');
                agents.set(key, agent);
            }
        }
        for (const [key, widgets] of this._taskRows) {
            const agent = agents.get(key) || {...widgets.agent, workflow: null, unread_completion: false, session_context: null};
            updateTaskProgress(widgets, agent);
        }
        print(undefined);
    }

    /**
     * Update tasks and menus while preserving the panel allocation during hover and confirmation.
     * Parameters: this - model-status button whose panel and menu are refreshed.
     * Returns: undefined.
     */
    _refresh() {
        print(`this=${Object.prototype.toString.call(this)}`);
        const published = readPayload(this._file);
        const windows = this._openWindowDescriptors();
        const outline = published
            ? readWindowDisplayIds(this._file.get_parent().get_child('outline_window_index.json'))
            : new Map();
        const permanent = published
            ? readPermanentWindowIds(this._file.get_parent().get_child('cli_window_ids.json'))
            : new Map();
        const payload = published
            ? withPermanentWindowIds(withWindowDisplayIds(scopePayloadToWindows(published, windows, this._taskRenameWindows, outline), outline), permanent)
            : null;
        const stale = published ? ageSeconds(published.updatedAt) > STALE_SECONDS : false;
        if (payload && recordRateSamples(this._rateHistory, payload, Date.now()))
            saveRateHistory(this._rateHistoryFile, this._rateHistory);
        const previousUnreadState = JSON.stringify([...this._unreadStates]);
        const previousUnreadCount = this._unreadCount;
        this._unreadCount = payload
            ? unreadCompletionCount(payload, this._unreadStates)
            : 0;
        if (previousUnreadState !== JSON.stringify([...this._unreadStates]))
            saveUnreadStates(this._unreadFile, this._unreadStates);
        if (previousUnreadCount !== this._unreadCount)
            log(`acc-model-status: unread completions ${previousUnreadCount} -> ${this._unreadCount}`);
        if (this.menu.isOpen) {
            this._syncMuteIndicator(Boolean(payload?.announcementsMuted));
            // Preserve row identities while refreshing progress and glow together.
            this._updateTaskRows(payload);
            this._updatePanelProgress(payload, stale);
            print(undefined);
            return;
        }
        const retainPanel = Boolean(this._taskConfirmation) || (Boolean(payload?.providers.length) &&
            [...(this._panelProgressBars?.values() || [])].some(bar => bar.get_parent().hover));
        this._taskRows.clear();
        if (!retainPanel) {
            if (this._panelProgress) {
                // Detaching a hovered subtree clears its highlight, even if reattached.
                for (const child of this._box.get_children()) {
                    if (child !== this._panelProgress && child !== this._muteButton)
                        child.destroy();
                }
            } else {
                this._box.destroy_all_children();
                this._muteIcon = null;
            }
        }
        this._syncMuteIndicator(Boolean(payload?.announcementsMuted));
        this.menu.removeAll();
        // Run clocks are re-collected on every repaint; never keep stale ones.
        this._runClockActors = [];

        if (payload)
            this._renderHarnessRates(payload);

        if (!payload || payload.providers.length === 0) {
            if (!retainPanel) {
                this._renderPanelHarnessRates(payload, stale);
                this._renderTotalCount(payload, stale);
            }
            this._renderEmpty(payload);
            this._syncRunClockTimer();
            this._updatePanelProgress(payload, stale);
            print(undefined);
            return;
        }

        // Completion counts belong to workspace headings in the drop-down.
        const attention = workspaceAttentionCounts(payload);
        if (!retainPanel) {
            // Unified token counter first, merged running total on its right.
            this._renderPanelHarnessRates(payload, stale);
            this._renderTotalCount(payload, stale);
        }
        this._updatePanelProgress(payload, stale);
        this._renderMenu(payload, stale, attention);
        this._syncRunClockTimer();
        print(undefined);
    }

    /** Show the task preview or bind the inline recovery row as the rename target.
     * Parameters: this - status button; cell - hovered task actor; agent - current task;
     * provider - task provider; codexInstanceCount - account count for the instance color.
     * Returns: undefined.
     */
    _syncTaskHover(cell, agent, provider, codexInstanceCount) {
        print(`this=${this} cell=${cell} agent=${agent} provider=${provider} codexInstanceCount=${codexInstanceCount}`);
        if (this._taskConfirmation || this._taskRename) {
            print(undefined);
            return;
        }
        if (this.menu.isOpen) {
            if (this._taskHoverCell === cell)
                this._hideTaskHover();
            print(undefined);
            return;
        }
        if (!cell.hover) {
            // The pointer may be crossing into the preview box; defer so its hover cancels.
            if (this._taskHoverCell === cell)
                this._scheduleTaskHoverLeave();
            print(undefined);
            return;
        }
        this._cancelTaskHoverLeave();
        const sessionId = String(agent.session_id || '').trim();
        const keepBinding = this._taskHoverCell === cell && this._taskHoverSessionId === sessionId;
        if (!keepBinding) {
            this._hideTaskHover();
            this._taskHoverCell = cell;
            this._taskHoverSessionId = sessionId;
        }
        this._taskHoverAgent = agent;
        const inlineDetail = cell._amsRecoveryDetail;
        if (inlineDetail) {
            if (!keepBinding && sessionId && inlineDetail._amsTitle)
                this._watchTaskKeys(inlineDetail._amsTitle, agent, sessionId);
        } else {
            const item = this._agentMenuItem(agent, provider, codexInstanceCount, false);
            item.add_style_class_name('ams-task-hover-content');
            item.reactive = false;
            item.can_focus = false;
            if (keepBinding) {
                this._taskHoverItem.destroy();
                this._taskHoverPopup.bin.get_child().add_child(item);
                if (this._taskRenameBinding)
                    Object.assign(this._taskRenameBinding, {label: item._amsTitle, sequence: agent.windowSequence});
            } else {
                const content = new St.BoxLayout({vertical: true});
                content.add_child(item);
                this._taskHoverPopup = this._openTaskHoverPopup(cell, content);
                if (sessionId && item._amsTitle)
                    this._watchTaskKeys(item._amsTitle, agent, sessionId);
            }
            this._taskHoverItem = item;
        }
        if (!keepBinding && sessionId)
            this._watchTaskPrompt(cell, sessionId);
        print(undefined);
    }

    /** Anchor clickable hover content to its instance tile and watch system clicks.
     * Clicks on the box itself or its tile keep it open; any other click dismisses it.
     * Parameters: this - status button; cell - anchor tile; content - popup child.
     * Returns: the opened popup.
     */
    _openTaskHoverPopup(cell, content) {
        print(`this=${this} cell=${cell} content=${content}`);
        const popup = new BoxPointer.BoxPointer(St.Side.BOTTOM, {reactive: true, track_hover: true});
        // BoxPointer's constructor params land on its bin; set the actor itself explicitly.
        popup.reactive = true;
        popup.track_hover = true;
        popup.add_style_class_name('popup-menu-boxpointer');
        popup.add_style_class_name('ams-task-hover');
        popup.bin.set_child(content);
        Main.layoutManager.addChrome(popup);
        popup.setPosition(cell, 0.5);
        popup.open(BoxPointer.PopupAnimation.NONE);
        popup.connect('notify::hover', () => {
            if (popup.hover)
                this._cancelTaskHoverLeave();
            else
                this._scheduleTaskHoverLeave();
        });
        if (this._taskHoverClickId)
            global.stage.disconnect(this._taskHoverClickId);
        this._taskHoverClickId = global.stage.connect('captured-event', (_stage, event) =>
            this._onTaskHoverStageEvent(_stage, event));
        print(popup);
        return popup;
    }

    /** Dismiss the hover box on any button press outside it, keeping the press itself live.
     * Parameters: this - status button; stage - global stage; event - captured input event.
     * Returns: EVENT_PROPAGATE so the click still reaches the rest of the system.
     */
    _onTaskHoverStageEvent(stage, event) {
        print(`this=${this} event=${event}`);
        let result = Clutter.EVENT_PROPAGATE;
        if (event.type() === Clutter.EventType.BUTTON_PRESS && !this._taskRename) {
            const popup = this._taskHoverPopup || this._taskPromptPreview?.popup;
            if (popup) {
                const target = stage.get_event_actor(event);
                const cell = this._taskHoverCell;
                const inside = target && (target === popup || popup.contains(target) ||
                    target === cell || Boolean(cell?.contains?.(target)));
                if (!inside)
                    this._hideTaskHover();
            }
        }
        print(result);
        return result;
    }

    /** Whether the pointer still rests on the hovered tile or inside its preview box.
     * Parameters: this - status button owning the current hover.
     * Returns: true while either the tile or the box is hovered.
     */
    _taskHoverPointerActive() {
        const result = Boolean(this._taskHoverCell?.hover || this._taskHoverPopup?.hover ||
            this._taskPromptPreview?.popup?.hover);
        print(`this=${this} result=${result}`);
        return result;
    }

    /** Defer the hover dismissal so a pointer crossing into the box can cancel it.
     * Parameters: this - status button owning the current hover.
     * Returns: undefined.
     */
    _scheduleTaskHoverLeave() {
        print(`this=${this}`);
        if (this._taskHoverLeaveId)
            GLib.source_remove(this._taskHoverLeaveId);
        this._taskHoverLeaveId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, TASK_HOVER_LEAVE_DELAY_MS, () => {
            this._taskHoverLeaveId = null;
            if (!this._taskHoverCell?.hover && !this._taskHoverPopup?.hover && !this.menu.isOpen)
                this._hideTaskHover();
            return GLib.SOURCE_REMOVE;
        });
        print(undefined);
    }

    /** Cancel a pending hover dismissal because the pointer is back on tile or box.
     * Parameters: this - status button owning the current hover.
     * Returns: undefined.
     */
    _cancelTaskHoverLeave() {
        print(`this=${this}`);
        if (this._taskHoverLeaveId) {
            GLib.source_remove(this._taskHoverLeaveId);
            this._taskHoverLeaveId = null;
        }
        print(undefined);
    }

    /** Observe Super while this registered tile owns the hover.
     * Parameters: this - status button; cell - hovered tile; sessionId - exact ACC session.
     * Returns: undefined.
     */
    _watchTaskPrompt(cell, sessionId) {
        print(`this=${this} cell=${cell} sessionId=${sessionId}`);
        const preview = {cell, sessionId, held: false};
        this._taskPromptPreview = preview;
        const tick = () => {
            const now = GLib.get_monotonic_time();
            if (now >= (preview.nextTargetRefresh ?? 0)) {
                preview.nextTargetRefresh = now + TASK_HOVER_TARGET_REFRESH_US;
                this._publishTaskHotkeyTarget();
            }
            const [, , modifiers] = global.get_pointer();
            const superMask = Clutter.ModifierType.MOD4_MASK | Clutter.ModifierType.SUPER_MASK;
            const held = this._taskHoverPointerActive() && !this.menu.isOpen && Boolean(modifiers & superMask);
            if (preview.held !== held)
                this._syncTaskPrompt(preview, held);
            return GLib.SOURCE_CONTINUE;
        };
        tick();
        preview.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, tick);
        preview.scrollSignal = cell.connect('scroll-event', (_cell, event) =>
            this._scrollTaskPrompt(preview, event));
        print(undefined);
    }

    /** Update the prompt preview when Super is pressed or released.
     * Parameters: this - status button; preview - current hover's prompt state; held - whether Super is down.
     * Returns: undefined.
     */
    _syncTaskPrompt(preview, held) {
        print(`this=${this} preview=${preview} held=${held}`);
        preview.held = held;
        this._clearTaskPrompt(preview);
        if (held)
            this._loadTaskPrompt(preview);
        print(undefined);
    }

    /** Read the first and latest human prompts through ACC's console-history command.
     * Parameters: this - status button; preview - current hover's prompt state.
     * Returns: undefined.
     */
    _loadTaskPrompt(preview) {
        print(`this=${this} preview=${preview}`);
        const request = {};
        preview.request = request;
        try {
            const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
            const launcher = new Gio.SubprocessLauncher({
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            });
            launcher.setenv(STATE_DIR_ENV, this._file.get_parent().get_path(), true);
            const child = launcher.spawnv([acc, 'prompt-history', '--session-id', preview.sessionId, '--json']);
            child.communicate_utf8_async(null, null, (process, result) => {
                try {
                    const [, stdout] = process.communicate_utf8_finish(result);
                    if (process.get_successful() && this._taskPromptPreview === preview &&
                        preview.request === request && this._taskHoverPointerActive()) {
                        const excerpt = taskPromptExcerpt(JSON.parse(stdout).prompts);
                        if (excerpt)
                            this._showTaskPrompt(preview, excerpt);
                    }
                } catch {
                    // History can be missing or an older ACC installation can lack this command.
                }
            });
        } catch {
            // Keep the ordinary hover details available.
        }
        print(undefined);
    }

    /** Put both full prompts and their separator inside the scrollable hover card.
     * Parameters: this - status button; preview - active hover state; excerpt - selected prompts and skipped count.
     * Returns: undefined.
     */
    _showTaskPrompt(preview, excerpt) {
        // Prompt content is private history. Keep it out of the Shell journal.
        print(`this=${this} preview=${preview} skipped=${excerpt.skipped}`);
        const promptBody = new St.BoxLayout({vertical: true});
        const addPrompt = text => {
            const label = new St.Label({text});
            label.clutter_text.line_wrap = true;
            label.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
            label.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
            promptBody.add_child(label);
        };
        addPrompt(excerpt.first);
        if (excerpt.latest !== null) {
            promptBody.add_child(new St.Label({
                text: excerpt.skipped ? `... ${excerpt.skipped} ...` : '...',
                style_class: 'ams-task-hover-prompt-separator',
            }));
            addPrompt(excerpt.latest);
        }
        const monitor = Main.layoutManager.findMonitorForActor(preview.cell) || Main.layoutManager.primaryMonitor;
        const area = Main.layoutManager.getWorkAreaForMonitor(monitor.index);
        const scroll = new St.ScrollView({
            style_class: 'ams-task-hover-content ams-task-hover-prompt',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            width: Math.min(780, Math.floor(area.width * 0.8)),
            style: `max-height: ${Math.floor(area.height * 0.6)}px;`,
        });
        scroll.set_child(promptBody);
        preview.scroll = scroll;
        if (this._taskHoverPopup)
            this._taskHoverPopup.bin.get_child().insert_child_at_index(scroll, 0);
        else
            preview.popup = this._openTaskHoverPopup(preview.cell, scroll);
        print(undefined);
    }

    /** Scroll a long prompt with the wheel over the instance anchor.
     * Parameters: this - status button; preview - active hover state; event - wheel event.
     * Returns: whether the wheel event was consumed.
     */
    _scrollTaskPrompt(preview, event) {
        print(`this=${this} preview=${preview} event=${event}`);
        let result = Clutter.EVENT_PROPAGATE;
        if (preview.scroll) {
            const direction = event.get_scroll_direction();
            const step = direction === Clutter.ScrollDirection.SMOOTH ? event.get_scroll_delta()[1] :
                direction === Clutter.ScrollDirection.UP ? -1 : direction === Clutter.ScrollDirection.DOWN ? 1 : 0;
            if (step) {
                const adjustment = preview.scroll.vadjustment;
                adjustment.set_value(adjustment.get_value() + step * 48);
                result = Clutter.EVENT_STOP;
            }
        }
        print(result);
        return result;
    }

    /** Discard displayed prompt text and invalidate any pending history response.
     * Parameters: this - status button; preview - hover prompt state to clear.
     * Returns: undefined.
     */
    _clearTaskPrompt(preview) {
        print(`this=${this} preview=${preview}`);
        preview.request = null;
        if (preview.popup)
            preview.popup.destroy();
        else
            preview.scroll?.destroy();
        preview.popup = null;
        preview.scroll = null;
        print(undefined);
    }

    /** Publish the exact live hover identity to Phrase Automation's input loop.
     * Parameters: this - status button owning the hover and current task.
     * Returns: undefined.
     */
    _publishTaskHotkeyTarget() {
        print(`this=${this}`);
        const agent = this._taskHoverAgent;
        const active = this._taskHoverPointerActive() && !this._taskRename &&
            !this._taskConfirmation && !this.menu.isOpen && this._taskHoverSessionId;
        const target = active && agent?.tmux_name ? {
            session_id: this._taskHoverSessionId,
            tmux_name: agent.tmux_name,
            title: agent.title || '',
            kind: agent.kind || '',
            worktree: agent.worktree || '',
        } : null;
        if (target || this._taskHoverTargetSent) {
            this._taskHoverTargetSent = Boolean(target);
            this._sendTaskbarInput(`hover\n${JSON.stringify(target)}`);
        }
        print(undefined);
    }

    /** Route queued review and failed-job clear clicks on the jobs indicator before its menu toggles.
     * Parameters: this - status button; stage - Shell stage; event - pointer press.
     * Returns: stop propagation for a handled jobs gesture, otherwise propagate.
     */
    _captureQueuedReview(stage, event) {
        print(`this=${this} stage=${stage} event=${event}`);
        const button = event.get_button();
        const state = event.get_state?.() ?? 0;
        const mod1 = Clutter.ModifierType?.MOD1_MASK ?? 8;
        const mod5 = Clutter.ModifierType?.MOD5_MASK ?? 128;
        const altHeld = (state & (mod1 | mod5)) !== 0;
        const rightAltHeld = (state & mod5) !== 0;
        const clearGesture = (altHeld && button === Clutter.BUTTON_SECONDARY) ||
            (rightAltHeld && button === (Clutter.BUTTON_PRIMARY ?? 1));
        const reviewGesture = !altHeld && button === Clutter.BUTTON_SECONDARY;
        if (clearGesture || reviewGesture) {
            for (let actor = stage.get_event_actor(event); actor; actor = actor.get_parent?.()) {
                const indicator = actor._indicator;
                if (clearGesture && failedJobs(indicator)) {
                    this._sendTaskbarInput('clear-failed-jobs');
                    print(Clutter.EVENT_STOP);
                    return Clutter.EVENT_STOP;
                }
                if (reviewGesture && queuedReview(indicator)) {
                    this._sendTaskbarInput('review-queue');
                    print(Clutter.EVENT_STOP);
                    return Clutter.EVENT_STOP;
                }
            }
        }
        print(Clutter.EVENT_PROPAGATE);
        return Clutter.EVENT_PROPAGATE;
    }

    /** Send a local input message to Phrase Automation's existing review socket.
     * Parameters: this - status button; message - hover, session action or queued review request.
     * Returns: undefined.
     */
    _sendTaskbarInput(message) {
        print(`this=${this} message=${message}`);
        let socket;
        try {
            const runtime = GLib.get_user_runtime_dir();
            const suffix = GLib.compute_checksum_for_string(GLib.ChecksumType.SHA256, runtime, -1);
            const bytes = new TextEncoder();
            const address = Gio.UnixSocketAddress.new_with_type(bytes.encode(`acc-terminal-review-${suffix}`),
                Gio.UnixSocketAddressType.ABSTRACT);
            socket = Gio.Socket.new(Gio.SocketFamily.UNIX, Gio.SocketType.DATAGRAM, Gio.SocketProtocol.DEFAULT);
            socket.set_blocking(false);
            socket.send_to(address, bytes.encode(message), null);
        } catch {
            // Phrase Automation can be disabled or recovering its input devices.
        } finally {
            socket?.close();
        }
        print(undefined);
    }

    /** Remove the anchored preview and release its keyboard and pointer handlers.
     * Parameters: this - status button owning the optional preview.
     * Returns: undefined.
     */
    _hideTaskHover() {
        // Cleanup stays print-free: the journal must not stringify off-stage actors.
        if (this._taskHoverLeaveId) {
            GLib.source_remove(this._taskHoverLeaveId);
            this._taskHoverLeaveId = null;
        }
        if (this._taskHoverClickId) {
            global.stage.disconnect(this._taskHoverClickId);
            this._taskHoverClickId = null;
        }
        if (this._taskPromptPreview) {
            const preview = this._taskPromptPreview;
            this._taskPromptPreview = null;
            GLib.source_remove(preview.timer);
            preview.cell.disconnect(preview.scrollSignal);
            this._clearTaskPrompt(preview);
        }
        if (this._taskRename || this._taskRenameBinding)
            this._releaseTaskRename();
        this._taskHoverPopup?.destroy();
        this._taskHoverPopup = null;
        this._taskHoverItem = null;
        this._taskHoverCell = null;
        this._taskHoverSessionId = null;
        this._taskHoverAgent = null;
        if (this._taskHoverTargetSent)
            this._publishTaskHotkeyTarget();
    }

    /** Release an active rename shortcut and any modal focus it acquired.
     * Parameters: this - status button owning the input handlers.
     * Returns: undefined.
     */
    _releaseTaskRename() {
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
    }

    /** Restore the title label in place and release modal keyboard focus.
     * Parameters: this - status button owning the editor.
     * Returns: undefined.
     */
    _endTaskRename() {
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
    }

    /** Bind Shell-owned console shortcuts for the currently hovered tile.
     * Parameters: this - status button; label - preview title actor; agent - hovered task;
     * sessionId - stable ACC session id.
     * Returns: undefined.
     */
    _watchTaskKeys(label, agent, sessionId) {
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
    }

    /** Replace the title label with a focused entry in the existing hover row.
     * Below the entry a category row shows Alt+1..Alt+9 picks; pressing one
     * selects the category without editing the draft. When none is picked,
     * ACC's rename command lets the AI classify the new title with the
     * session's prompt history.
     * Parameters: this - status button; label - current title actor; sessionId - stable ACC session id;
     * clear - whether to open with an empty draft.
     * Returns: undefined.
     */
    _beginTaskRename(label, sessionId, clear) {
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
        const categoryBox = new St.BoxLayout({vertical: true, style_class: 'ams-task-category-box'});
        const categoryRow = new St.BoxLayout({style_class: 'ams-task-category-row'});
        const categoryItems = TASK_CATEGORIES.map((item, index) => {
            const tag = new St.Label({
                text: `Alt+${index + 1} ${item.name}`,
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
        const content = row.get_parent();
        const siblings = content.get_children();
        content.insert_child_at_index(categoryBox, Math.max(0, siblings.indexOf(row) + 1));
        const signal = global.stage.connect('captured-event', (_stage, event) => {
            if (event.type() === Clutter.EventType.KEY_PRESS) {
                const key = event.get_key_symbol();
                if (key === Clutter.KEY_Return || key === Clutter.KEY_KP_Enter) {
                    this._finishTaskRename(sessionId, entry.get_text(), editor.category || null);
                    return Clutter.EVENT_STOP;
                }
                if (key === Clutter.KEY_Escape) {
                    this._finishTaskRename(sessionId, '', null);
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
                    this._hideTaskHover();
                    return Clutter.EVENT_STOP;
                }
            }
            return Clutter.EVENT_PROPAGATE;
        });
        Object.assign(editor, {grab, signal, entry, label, popup, wasReactive, categoryBox, categoryItems, category: null});
        entry.clutter_text.grab_key_focus();
        entry.clutter_text.set_selection(0, -1);
        print(undefined);
    }

    /** Restore the hover title and send any draft to ACC with its live window association.
     * Parameters: this - status button; sessionId - stable ACC id; draft - submitted title or empty on cancel;
     * category - category picked with Alt+1..Alt+9, or null to let the AI classify the draft.
     * Returns: undefined.
     */
    _finishTaskRename(sessionId, draft, category = null) {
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
    }

    /** Run ACC's public session rename command and report failures.
     * The resolved category is read back from stdout so the hover popup can
     * flash it at its top-left corner, whether it was picked with Alt+number
     * or chosen by the AI.
     * Parameters: this - status button; sessionId - stable ACC id; draft - submitted title;
     * category - picked category or null for the AI classification.
     * Returns: undefined.
     */
    _renameTask(sessionId, draft, category = null) {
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
    }

    /** Flash the chosen category briefly at the top-left of the hover popup.
     * Parameters: this - status button; category - resolved category, possibly empty;
     * manual - the category picked with Alt+number, or null when none was picked;
     * source - the rename command's category_source (manual, title, ai or fallback).
     * Returns: undefined.
     */
    _showTaskCategoryNotice(category, manual, source = '') {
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
    }

    /** Arm an above-instance confirmation containing the task's colored details.
     * Parameters: this - status button; cell - selected instance actor; agent - selected task;
     * provider - task provider; codexInstanceCount - registered account count.
     * Returns: undefined; unregistered tasks do not open a confirmation.
     */
    _showTaskConfirmation(cell, agent, provider, codexInstanceCount) {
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
        // The modal stage receives every press. Drop the parallel X11 stream so
        // a delayed copy of the press cannot dismiss recovery after confirmation.
        this._stopRecoveryX11Clicks();
        print(undefined);
    }

    /** Dismiss an armed confirmation, release its input grab and refresh the panel.
     * Parameters: this - status button owning the confirmation.
     * Returns: undefined.
     */
    _hideTaskConfirmation() {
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
    }

    /** Consume the selected task confirmation once, preserving its recovery popup.
     * Parameters: this - status button owning the confirmation.
     * Returns: undefined.
     */
    _confirmTaskCompletion() {
        print(`this=${this}`);
        const pending = this._taskConfirmation;
        if (pending && this._panelRecoveryPopup?.contains(pending.cell))
            this._keepEmptyRecovery = true;
        this._hideTaskConfirmation();
        if (pending)
            this._completeAgent(pending.agent);
        print(undefined);
    }

    /** Delegate the selected session to pa's authoritative ownership and completion service.
     * Parameters: this - status button; agent - confirmed task with its stable published session id.
     * Returns: undefined after scheduling completion, showing native failures without reporting success.
     */
    _completeAgent(agent) {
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
                        print(`acc-model-status: confirmed-close failed: ${message}`);
                        Main.notifyError('Could not mark task Done', message);
                    } else {
                        this._queueRefresh();
                    }
                } catch (error) {
                    print(`acc-model-status: confirmed-close failed: ${error.message}`);
                    Main.notifyError('Could not mark task Done', error.message);
                }
            });
        } catch (error) {
            print(`acc-model-status: confirmed-close rejected: ${error.message}`);
            Main.notifyError('Could not mark task Done', error.message);
        }
    }

    /**
     * Collect every live task progress layer: open-menu rows and panel hover details.
     * Parameters: this - status button owning the task rows and panel bars.
     * Returns: array of retained progress widget groups with their segment blocks.
     */
    _liveTaskProgressLayers() {
        print(`this=${this}`);
        const result = [...(this._taskRows?.values() ?? [])];
        for (const bar of this._panelProgressBars?.values() ?? []) {
            const detail = bar.get_parent()?._amsRecoveryDetail;
            if (detail?._amsTaskProgress)
                result.push(detail._amsTaskProgress);
        }
        print(result);
        return result;
    }

    /**
     * Share one source for animation and completion ages.
     * Parameters: this - status button owning the bar actors and GLib source.
     * Returns: undefined.
     */
    _syncPanelPulseTimer() {
        print(`this=${this}`);
        const fresh = [...this._panelProgressBars.values()].filter(bar => !bar._amsStale);
        const animated = fresh.some(bar => bar._amsUnderway || bar._amsReady || bar._amsResetCountdown || bar._amsAsking) ||
            this._liveTaskProgressLayers().some(widgets => (widgets.blocks || []).some(block => block._amsActive));
        const interval = animated ? 33 : fresh.some(bar => bar._amsCompletionAge) ? 1000 : 0;
        if (this._panelPulseId && interval !== this._panelPulseInterval) {
            GLib.source_remove(this._panelPulseId);
            this._panelPulseId = 0;
        }
        if (interval && !this._panelPulseId) {
            this._panelPulseInterval = interval;
            let lastAgeSecond;
            this._panelPulseId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, interval, () => {
                const now = Date.now();
                if (animated)
                    this._applyPanelProgressPulse(now);
                const second = Math.floor(now / 1000);
                if (second !== lastAgeSecond) {
                    for (const bar of this._panelProgressBars.values()) {
                        if (bar._amsCompletionAge && !bar._amsReady && !bar._amsStale)
                            bar._amsRuntimeLabel.text = panelAgentRuntimeText(bar._amsRuntimeAgent, now);
                    }
                    lastAgeSecond = second;
                }
                return GLib.SOURCE_CONTINUE;
            });
        }
        print(undefined);
    }

    /**
     * Update live clocks, question pulses and unread completion ages.
     * Parameters: this - status button; now - optional epoch milliseconds.
     * Returns: undefined.
     */
    _applyPanelProgressPulse(now = Date.now()) {
        print(`this=${this} now=${now}`);
        for (const bar of this._panelProgressBars.values()) {
            if (bar._amsRuntimeLabel && (bar._amsUnderway || bar._amsReady || bar._amsResetCountdown) && !bar._amsStale) {
                bar._amsRuntimeLabel.text = panelAgentRuntimeText(bar._amsRuntimeAgent, now);
                bar._amsRuntimeLabel.visible = Boolean(bar._amsRuntimeLabel.text);
                bar._amsRuntimeLabel.style = `color: ${panelAgentRuntimeColor(bar._amsAgent, now)};`;
            }
            if ((bar._amsUnderway || bar._amsReady || bar._amsAsking) && !bar._amsStale) {
                bar.opacity = panelProgressHostOpacity(bar._amsAgent, now, false, bar._amsReady);
                bar._amsLogo.opacity = panelLogoFlashOpacity(bar._amsAgent,
                    bar._amsLogoBaseOpacity ?? 62, now, false, bar._amsReady);
                if (bar._amsReady || panelProgressGoalActive(bar._amsAgent)) {
                    bar._amsPulseAt = now;
                    bar.queue_repaint();
                }
            }
        }
        // Active workflow steps keep their phase color and only flash toward white.
        for (const widgets of this._liveTaskProgressLayers()) {
            for (const block of widgets.blocks || []) {
                if (block._amsActive) {
                    block._amsFlashing = true;
                    block.set_style(taskSegmentFlashStyle(block._amsColor, block._amsAlpha, now));
                } else if (block._amsFlashing) {
                    block._amsFlashing = false;
                    block.set_style(`background-color: rgba(${block._amsColor}, ${block._amsAlpha});`);
                }
            }
        }
        print(undefined);
    }

    /**
     * Keep a clickable announcement bell before the counters in either mute state.
     * Parameters: this - status button; muted - effective published speech mute.
     * Returns: undefined.
     */
    _syncMuteIndicator(muted) {
        print(`this=${Object.prototype.toString.call(this)} muted=${muted}`);
        const iconName = muted
            ? 'notifications-disabled-symbolic' : 'preferences-system-notifications-symbolic';
        if (!this._muteIcon) {
            this._muteIcon = new St.Icon({
                icon_name: iconName,
                style_class: 'ams-icon',
                y_align: Clutter.ActorAlign.CENTER,
            });
            this._muteButton = new St.Button({
                style_class: 'ams-mute-button',
                can_focus: true,
                reactive: true,
                track_hover: true,
                y_align: Clutter.ActorAlign.CENTER,
            });
            this._muteButton.set_child(this._muteIcon);
            this._muteButton.connect('clicked', () => this._toggleAnnouncements());
            this._box.insert_child_at_index(this._muteButton, 0);
        }
        this._muteIcon.icon_name = iconName;
        this._muteIcon.style_class = muted ? 'ams-icon ams-muted' : 'ams-icon';
        this._muteButton.accessible_name = muted
            ? 'Unmute ACC announcements' : 'Mute ACC announcements';
        this._muteIcon.visible = true;
        this._muteButton.visible = true;
        print(undefined);
    }

    /**
     * Toggle shared announcement silence through the installed ACC dispatcher.
     * Parameters: this - status button requesting the toggle.
     * Returns: undefined.
     */
    _toggleAnnouncements() {
        const dispatcher = GLib.build_filenamev([
            GLib.get_home_dir(), '.local', 'bin', 'agent-command-center',
        ]);
        try {
            const process = Gio.Subprocess.new(
                [dispatcher, 'silent', 'toggle'], Gio.SubprocessFlags.NONE);
            process.wait_check_async(null, (child, result) => {
                try {
                    child.wait_check_finish(result);
                } catch (error) {
                    logError(error, 'acc-model-status: could not toggle announcements');
                }
            });
        } catch (error) {
            logError(error, 'acc-model-status: could not toggle announcements');
        }
    }

    /**
     * Tick live-run clocks once a second while any click-menu badge needs it.
     *
     * The payload carries ``run_started_at``; elapsed text is computed locally
     * from that instant so the menu matches ACC's top-right timer.
     */
    _syncRunClockTimer() {
        if (this._runClockActors.length === 0) {
            if (this._runClockId) {
                GLib.source_remove(this._runClockId);
                this._runClockId = 0;
            }
            return;
        }
        this._applyRunClocks();
        if (this._runClockId)
            return;
        this._runClockId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, () => {
            this._applyRunClocks();
            return GLib.SOURCE_CONTINUE;
        });
    }

    /** Recompute elapsed clock text on every live-run badge. */
    _applyRunClocks() {
        for (const badge of this._runClockActors) {
            if (badge._amsAgent)
                badge.text = agentPhaseBadgeText(badge._amsAgent);
        }
    }

    /** Add the "no agent terminals" menu note; the bar itself stays empty then.
     * Parameters: this - status button; payload - absent or provider-less payload.
     * Returns: undefined.
     */
    _renderEmpty(payload) {
        print(`payload=${payload}`);
        this.menu.addMenuItem(new PopupMenu.PopupMenuItem(
            payload ? 'No open agent terminals' : 'Agent Command Center not publishing',
            {reactive: false}));
        print(undefined);
    }

    /**
     * Render the panel token counter: ONE text-only chip whose tok/s is
     * unified across every harness with activity in the last minute (the
     * drop-down menu keeps the per-harness breakdown). No provider logos are
     * drawn.
     *
     * @param {object} payload - normalized payload with ``harnessRates``.
     * @param {boolean} stale - whether the payload is stale.
     * @returns {number} 1 when the unified chip was drawn, else 0.
     */
    _renderPanelHarnessRates(payload, stale) {
        print(`stale=${stale}`);
        const rows = panelHarnessRateRows(payload);
        const rateText = formatUnifiedPanelRateText(rows);
        if (!rateText) {
            print(0);
            return 0;
        }
        const {perSecond} = unifiedPanelRateTotals(rows);
        const samples = combinedRateSamples(this._rateHistory, rows);
        // Color the segment itself: panel labels follow the segment's CSS
        // color, which is the mechanism that renders in this panel button.
        const segment = new St.BoxLayout({
            style_class: `ams-segment${stale ? ' ams-stale' : ''}`,
        });
        segment.set_style(`color: ${rateChipColor(perSecond, samples)};`);
        segment.add_child(new St.Label({
            text: rateText,
            style_class: 'ams-rate',
            y_align: Clutter.ActorAlign.CENTER,
        }));
        this._box.add_child(segment);
        print(1);
        return 1;
    }

    /**
     * Render the merged running-agent total as the last bar item, on the
     * right of the token counters. Nothing is drawn when no agent is
     * running right now.
     *
     * @param {object} payload - normalized payload with ``totalRunning``.
     * @param {boolean} stale - whether the payload is stale.
     * @returns {object|null} the label showing the merged total, or null when
     *     the total is 0.
     */
    _renderTotalCount(payload, stale) {
        print(`stale=${stale}`);
        const providers = Array.isArray(payload?.providers) ? payload.providers : [];
        const published = Number(payload?.totalRunning);
        const total = Number.isFinite(published)
            ? published
            : providers.reduce((sum, provider) => sum + (Number(provider.running) || 0), 0);
        if (!(total > 0)) {
            print(null);
            return null;
        }
        const segment = new St.BoxLayout({
            style_class: `ams-segment${stale ? ' ams-stale' : ''}`,
        });
        segment.set_style(`color: ${CHIP_TOTAL_COLOR};`);
        const label = new St.Label({
            text: `${total}`,
            style_class: 'ams-count',
            y_align: Clutter.ActorAlign.CENTER,
        });
        segment.add_child(label);
        this._box.add_child(segment);
        print(total);
        return label;
    }

    /**
     * Render per-harness tok/s, tok/min, and tok/hour above workspace groups.
     *
     * @param {object} payload - normalized payload with ``harnessRates``.
     */
    _renderHarnessRates(payload) {
        const lines = harnessRateLines(payload);
        if (lines.length === 0)
            return;
        const section = new PopupMenu.PopupMenuSection();
        section.actor.add_style_class_name('ams-harness-rates');
        const heading = new PopupMenu.PopupMenuItem('Harness token rates', {reactive: false});
        heading.label.add_style_class_name('ams-menu-heading');
        section.addMenuItem(heading);
        for (const line of lines) {
            const item = new PopupMenu.PopupMenuItem(line, {reactive: false});
            item.label.add_style_class_name('ams-harness-rate');
            section.addMenuItem(item);
        }
        this.menu.addMenuItem(section);
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    }

    /**
     * Build workspace sections with ID-ordered rows and monitor separators.
     * Parameters: this - model-status button; payload - normalized task rows;
     *     stale - whether data is stale; attention - workspace waiting counts.
     * Returns: undefined.
     *
     * @param {object} payload - normalized payload.
     * @param {boolean} stale - whether the payload is stale.
     * @param {Array<object>} attention - per-workspace waiting counts from
     *     {@link workspaceAttentionCounts}, repeated as badges in the headings.
     */
    _renderMenu(payload, stale, attention) {
        const workspaceEntries = [];
        for (const provider of payload.providers) {
            const agents = Array.isArray(provider.agents) ? provider.agents : [];
            for (const agent of agents)
                workspaceEntries.push({provider, agent});
        }
        const workspaceGroups = groupWorkspaceEntries(workspaceEntries);
        // Unread counts keyed for the workspace headings in the drop-down.
        const attentionByWorkspace = new Map(
            (attention || []).map(entry => [entry.workspace, entry]));

        let workspaceSection = null;
        for (let groupIndex = 0; groupIndex < workspaceGroups.length; groupIndex++) {
            const group = workspaceGroups[groupIndex];
            const workspace = group.workspace;
            if (groupIndex > 0)
                this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
            const current = group.entries.some(entry =>
                Boolean(entry.agent.current_workspace));
            const headingText = workspace > 0
                ? `Workspace ${workspace}${current ? ' — current' : ''}`
                : 'Workspace unknown';
            const heading = new PopupMenu.PopupMenuItem(headingText, {reactive: false});
            heading.label.add_style_class_name('ams-menu-heading');
            const waiting = attentionByWorkspace.get(workspace);
            if (waiting) {
                // Show unread workspace counts only inside the drop-down.
                const badge = new St.Label({
                    text: waiting.label,
                    style_class: 'ams-ws-attn',
                    y_align: Clutter.ActorAlign.CENTER,
                });
                heading.add_child(badge);
            }
            workspaceSection = new PopupMenu.PopupMenuSection();
            workspaceSection.actor.add_style_class_name('ams-workspace-block');
            if (current)
                heading.actor.add_style_class_name('ams-current-workspace-block');
            workspaceSection.addMenuItem(heading);
            this.menu.addMenuItem(workspaceSection);
            let previousMonitor = null;
            for (const entry of group.entries) {
                const monitor = monitorSortValue(entry.agent.monitor);
                if (previousMonitor !== null && monitor !== previousMonitor) {
                    workspaceSection.addMenuItem(buildMonitorSeparator());
                }
                workspaceSection.addMenuItem(this._agentMenuItem(entry.agent, entry.provider, payload.codexInstanceCount));
                previousMonitor = monitor;
            }
        }

        // The panel bar no longer carries a bell; keep the announcements
        // toggle reachable from the drop-down instead.
        const muted = Boolean(payload.announcementsMuted);
        const announcements = new PopupMenu.PopupMenuItem(
            muted ? 'Unmute ACC announcements' : 'Mute ACC announcements');
        announcements.connect('activate', () => this._toggleAnnouncements());
        this.menu.addMenuItem(announcements);

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        const footer = stale
            ? `Stale — last update ${payload.updatedAt || 'unknown'}`
            : `${payload.totalRunning} running / ${payload.totalLive} live`;
        this.menu.addMenuItem(new PopupMenu.PopupMenuItem(footer, {reactive: false}));
    }

    /** Build the colored detail row for the menu or a noninteractive hover preview.
     * Parameters: this - status button; agent - window-scoped task; provider - owning provider;
     * codexInstanceCount - registered accounts; track - whether to register menu clocks and progress.
     * Returns: the task menu item with its colored detail row.
     */
    _agentMenuItem(agent, provider, codexInstanceCount, track = true) {
        print(`this=${this} agent=${agent} provider=${provider} codexInstanceCount=${codexInstanceCount} track=${track}`);
        const sequence = agent.windowSequence;
        const actionable = track && Number.isInteger(sequence);
        const item = new PopupMenu.PopupBaseMenuItem({
            reactive: actionable,
            can_focus: actionable,
        });
        if (actionable)
            item.connect('activate', () => this._focusAgent(sequence));
        const row = new St.BoxLayout({style_class: 'ams-agent-row'});

        const projectTag = String(agent.project_tag || '').trim();
        if (projectTag) {
            row.add_child(new St.Label({
                text: projectTag,
                style_class: 'ams-project-tag',
                y_align: Clutter.ActorAlign.CENTER,
            }));
        }

        const icon = this._providerIcon(agent.kind || provider.kind, provider.icon);
        row.add_child(new St.Icon({
            gicon: icon,
            style_class: 'ams-menu-provider-icon system-status-icon',
            accessible_name: `${provider.label || provider.kind || 'Agent'}`,
            y_align: Clutter.ActorAlign.CENTER,
        }));

        // The popup row leads with the CLI window's permanent numeric id (the
        // white digits at the terminal's top-left corner, cli_window_ids.json
        // display_id) instead of the lettered CX/VA/AG badge; the lettered tag
        // remains only as the fallback when no window id is published.
        const permanentId = Number(agent.window_permanent_id);
        const hasWindowId = Number.isInteger(permanentId) && permanentId > 0;
        const instanceLabel = codexInstanceLabel(agent, codexInstanceCount);
        if (hasWindowId || instanceLabel) {
            const tag = new St.Label({
                text: hasWindowId ? String(permanentId) : instanceLabel[0],
                style_class: 'ams-instance-tag',
                y_align: Clutter.ActorAlign.CENTER,
            });
            tag.set_style(`color: ${instanceLabel ? instanceLabel[1] : '#9ebfec'};`);
            row.add_child(tag);
        }

        const badge = new St.Label({
            text: agentPhaseBadgeText(agent),
            style_class: 'ams-phase',
            y_align: Clutter.ActorAlign.CENTER,
        });
        badge.set_style(`color: ${agentPhaseBadgeColor(agent)};`);
        if (track && ((agent.run_active && String(agent.phase || '').trim().toUpperCase() === 'RUNNING') ||
            agent.queued_reset_at)) {
            badge._amsAgent = agent;
            this._runClockActors.push(badge);
        }
        row.add_child(badge);

        if (agent.title || (!track && agent.session_id)) {
            item._amsTitle = new St.Label({
                text: String(agent.title || ''),
                style_class: 'ams-agent-title',
                y_align: Clutter.ActorAlign.CENTER,
            });
            row.add_child(item._amsTitle);
        }

        const origin = [];
        if (agent.branch)
            origin.push(`(${agent.branch})`);
        if (origin.length > 0) {
            row.add_child(new St.Label({
                text: origin.join(' '),
                style_class: 'ams-agent-origin',
                y_align: Clutter.ActorAlign.CENTER,
            }));
        }

        const estimateLabel = new St.Label({
            text: taskEstimateText(agent),
            style_class: 'ams-agent-estimate',
            x_expand: true,
            x_align: Clutter.ActorAlign.END,
            y_align: Clutter.ActorAlign.CENTER,
        });
        estimateLabel.visible = Boolean(estimateLabel.text);
        row.add_child(estimateLabel);
        const content = new St.BoxLayout({vertical: true, x_expand: true});
        const contextLabel = new St.Label({text: '', visible: false,
            style_class: 'ams-agent-context', x_expand: true, width: 0});
        contextLabel.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        const modelLabel = new St.Label({text: '', visible: false,
            style_class: 'ams-agent-origin'});
        content.add_child(row);
        content.add_child(contextLabel);
        content.add_child(modelLabel);
        const widgets = buildTaskProgressLayer(item, content, badge, agent);
        widgets.estimateLabel = estimateLabel;
        widgets.contextLabel = contextLabel;
        widgets.modelLabel = modelLabel;
        widgets.compactContext = !track;
        updateTaskProgress(widgets, agent);
        const key = String(agent.session_id || agent.tmux_name || agent.key || '');
        if (track && key)
            this._taskRows.set(key, widgets);
        else
            item._amsTaskProgress = widgets;
        print(item);
        return item;
    }

    /** Save an explicit taskbar hide or restore and apply it to the terminal.
     * Parameters: this - status button; key - selected task key; hidden - whether the task belongs in recovery.
     * Returns: undefined.
     */
    _setPanelTaskHidden(key, hidden) {
        print(`this=${this} key=${key} hidden=${hidden}`);
        const nextHidden = new Set(this._hiddenPanelTasks);
        if (hidden)
            nextHidden.add(key);
        else
            nextHidden.delete(key);
        if (!this._hiddenPanelFile || !isPersistentPanelTaskKey(key) ||
            saveHiddenPanelTasks(this._hiddenPanelFile, nextHidden)) {
            this._hiddenPanelTasks = nextHidden;
            const sequence = panelTaskWindowSequence(this._panelProgressPayload, key) ??
                this._panelProgressBars.get(key)?._amsAgent.windowSequence;
            const window = findWindowBySequence(sequence);
            if (window) {
                window._accTaskbarHidden = hidden;
                if (!hidden)
                    window.unminimize();
                else if (!window.minimized)
                    window.minimize();
            }
            this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        }
        print(undefined);
    }

    /** Keep automatic tiling exclusion in sync, including login windows awaiting task rows.
     * Parameters: this - status button; entries - current panel entries; hidden - saved hidden keys.
     * Returns: undefined after syncing window protection.
     */
    _syncHiddenTaskWindows(entries, hidden) {
        print(`this=${this} entries=${JSON.stringify(entries.map(entry => entry.key))} hidden=${JSON.stringify([...hidden])}`);
        const hiddenSequences = new Set(entries.filter(entry => hidden.has(entry.key))
            .map(entry => entry.agent?.windowSequence).filter(Number.isInteger));
        for (const {meta_window: window} of global.get_window_actors()) {
            if (!window)
                continue;
            const startupId = hiddenStartupSessionId(window);
            if (startupId)
                window._accTaskbarHidden = hidden.has(startupId);
            else if (hiddenSequences.has(window.get_stable_sequence()))
                window._accTaskbarHidden = true;
        }
        print(undefined);
    }

    /** Toggle the workspace's hidden-task popup, replacing any other workspace.
     * Parameters: this - status button; workspace - clicked workspace number.
     * Returns: undefined.
     */
    _togglePanelRecovery(workspace) {
        print(`this=${this} workspace=${workspace}`);
        this._keepEmptyRecovery = false;
        this._recoveryWorkspace = this._recoveryWorkspace === workspace ? null : workspace;
        this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        print(undefined);
    }

    /** Bind a task to its terminal, hover controls and progress updates.
     * Parameters: this - status button; entry - provider and terminal; hiddenTask - recovery item;
     * searching - search is active; asking - pinned question.
     * Returns: the registered task cell.
     */
    _buildPanelEntryCell(entry, hiddenTask, searching, asking) {
        print(`this=${this} entry=${entry.key} hiddenTask=${hiddenTask} searching=${searching} asking=${asking}`);
        const visibility = asking || searching ? null : hiddenTask ? 'Restore' : 'Hide';
        const cell = buildPanelTaskCell(entry.agent, sequence => {
            if (this._searchPopup)
                this._closeSearch();
            this._focusAgent(sequence, hiddenTask);
        }, visibility ? () => this._setPanelTaskHidden(entry.key, !hiddenTask) : null, asking || hiddenTask,
            (targetCell, agent, provider, count) => this._showTaskConfirmation(targetCell, agent, provider, count));
        const bar = cell._amsBar;
        cell._amsVisibility = visibility;
        cell._amsQuestion = asking;
        cell.connect('notify::hover', () => {
            if (!cell.hover && this._panelLayoutDeferred)
                this._queueRefresh();
            this._syncTaskHover(cell, bar._amsAgent, bar._amsProvider, bar._amsInstanceCount);
        });
        cell.connect('destroy', () => {
            if (this._taskHoverCell === cell)
                this._hideTaskHover();
            if (this._taskConfirmation?.cell === cell)
                this._hideTaskConfirmation();
        });
        this._panelProgressBars.set(entry.key, bar);
        print(cell);
        return cell;
    }

    /** Place a row of task cells above the taskbar using native Shell chrome.
     * Parameters: this - status button; group - full-height workspace actor; label - workspace label;
     * content - task cells and row heading; questions - whether this is the question row.
     * Returns: undefined.
     */
    _showPanelRecovery(group, label, content, questions = false) {
        print(`this=${this} group=${group} label=${label} content=${content} questions=${questions}`);
        const popup = new BoxPointer.BoxPointer(St.Side.BOTTOM, {reactive: true});
        // BoxPointer's constructor params land on its bin; set the actor itself explicitly.
        popup.reactive = true;
        popup.add_style_class_name('popup-menu-boxpointer');
        popup.bin.set_child(content);
        Main.layoutManager.addChrome(popup);
        popup.setPosition(group, 0.1);
        popup.setSourceAlignment(0);
        popup.setArrowActor(label);
        if (questions)
            this._panelQuestionPopup = popup;
        else
            this._panelRecoveryPopup = popup;
        popup.open(BoxPointer.PopupAnimation.NONE);
        // Only a manually opened workspace has outside-click dismissal.
        if (questions) {
            print(undefined);
            return;
        }
        if (this._recoveryClickId)
            global.stage.disconnect(this._recoveryClickId);
        this._recoveryClickId = global.stage.connect('captured-event', (_stage, event) =>
            this._onRecoveryStageEvent(_stage, event));
        if (!this._taskConfirmation && !Meta.is_wayland_compositor())
            this._watchRecoveryX11Clicks();
        print(undefined);
    }

    /** Observe clicks that X11 sends straight to application windows.
     * Parameters: this - status button with a recovery popup.
     * Returns: undefined after starting the passive listener.
     */
    _watchRecoveryX11Clicks() {
        print(`this=${this}`);
        const executable = this._iconsDir.get_parent().get_child('acc-popup-clicks').get_path();
        let process;
        try {
            process = Gio.Subprocess.new([executable], Gio.SubprocessFlags.STDIN_PIPE |
                Gio.SubprocessFlags.STDOUT_PIPE);
        } catch (error) {
            logError(error, 'acc-model-status: could not watch X11 button presses');
            print(undefined);
            return;
        }
        this._recoveryX11Clicks = process;
        const stream = new Gio.DataInputStream({base_stream: process.get_stdout_pipe()});
        const readClick = (_stream, result) => {
            if (this._recoveryX11Clicks !== process)
                return;
            const [line] = stream.read_line_finish_utf8(result);
            if (line === null)
                return;
            const [x, y] = line.split(' ').map(Number);
            this._dismissRecoveryOutside(global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y));
            if (this._recoveryX11Clicks === process)
                stream.read_line_async(GLib.PRIORITY_DEFAULT, null, readClick);
        };
        stream.read_line_async(GLib.PRIORITY_DEFAULT, null, readClick);
        print(undefined);
    }

    /** Stop the passive X11 click listener and invalidate its queued reads.
     * Parameters: this - status button owning the listener.
     * Returns: undefined.
     */
    _stopRecoveryX11Clicks() {
        print(`this=${this}`);
        const process = this._recoveryX11Clicks;
        this._recoveryX11Clicks = null;
        process?.force_exit();
        print(undefined);
    }

    /** Dismiss the workspace recovery box on any click outside it, keeping the click live.
     * Clicks inside the box or on the taskbar itself (labels toggle, cells act) keep it open.
     * Parameters: this - status button; stage - global stage; event - captured input event.
     * Returns: EVENT_PROPAGATE so the press still reaches the rest of the system.
     */
    _onRecoveryStageEvent(stage, event) {
        print(`this=${this} stage=${stage} event=${event}`);
        if (event.type() === Clutter.EventType.BUTTON_PRESS)
            this._dismissRecoveryOutside(stage.get_event_actor(event));
        print(Clutter.EVENT_PROPAGATE);
        return Clutter.EVENT_PROPAGATE;
    }

    /** Dismiss recovery when a click lands outside the popup, taskbar and confirmation.
     * Parameters: this - status button; target - actor under the pointer, if any.
     * Returns: undefined.
     */
    _dismissRecoveryOutside(target) {
        print(`this=${this} target=${target}`);
        const popup = this._panelRecoveryPopup;
        const confirmation = this._taskConfirmation?.popup;
        const inside = target && (popup?.contains(target) || this._panelProgress?.contains(target) ||
            target === confirmation || confirmation?.contains(target));
        if (popup && !inside) {
            this._keepEmptyRecovery = false;
            this._recoveryWorkspace = null;
            // Rebuild so the popup's tracked cells are released with it.
            this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        }
        print(undefined);
    }

    /** Release external task rows before rebuilding or disabling the bar.
     * Parameters: this - status button.
     * Returns: undefined.
     */
    _destroyPanelRecoveryPopup() {
        print(`this=${this}`);
        this._stopRecoveryX11Clicks();
        if (this._recoveryClickId) {
            global.stage.disconnect(this._recoveryClickId);
            this._recoveryClickId = null;
        }
        this._panelRecoveryPopup?.destroy();
        this._panelRecoveryPopup = null;
        this._panelQuestionPopup?.destroy();
        this._panelQuestionPopup = null;
        print(undefined);
    }

    /** Focus the selected window or minimize it when clicked again in the hidden tasks menu.
     * Parameters: this - status button; sequence - stable Shell sequence of the selected window;
     * toggleMinimized - whether a focused window should minimize on this click.
     * Returns: undefined after handling the matching live window, if available.
     */
    _focusAgent(sequence, toggleMinimized = false) {
        print(`this=${this} sequence=${sequence} toggleMinimized=${toggleMinimized}`);
        const window = findWindowBySequence(sequence);
        if (window?.get_workspace()) {
            this.menu.close();
            if (toggleMinimized && !window.minimized && window === global.display.focus_window) {
                window.minimize();
            } else {
                Main.activateWindow(window);
                const {x, y, width, height} = window.get_frame_rect();
                if (width > 0 && height > 0)
                    Clutter.get_default_backend().get_default_seat()?.warp_pointer(
                        x + Math.floor(width / 2), y + Math.floor(height / 2));
            }
        }
        print(undefined);
    }

    /** Open the search bar when closed, close it when already open.
     * Parameters: this - status button owning the search overlay.
     * Returns: undefined.
     */
    _toggleSearch() {
        print(`this=${this}`);
        if (this._searchPopup)
            this._closeSearch();
        else
            this._openSearch();
        print(undefined);
    }

    /** Open and focus a compact search bar centered on the taskbar monitor.
     * Parameters: this - status button owning the search bar.
     * Returns: undefined after opening, or unchanged if no monitor or grab is available.
     */
    _openSearch() {
        print(`this=${this}`);
        const monitor = Main.layoutManager.findMonitorForActor(this);
        if (!monitor) {
            print(undefined);
            return;
        }

        this.menu.close();
        const width = Math.min(380, monitor.width - 16);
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
        Main.layoutManager.addTopChrome(popup);
        const [, panelY] = this.get_transformed_position();
        const panelHeight = this.get_height();
        const [, barHeight] = popup.get_preferred_height(width);
        const bottomPanel = panelY + panelHeight / 2 > monitor.y + monitor.height / 2;
        popup.set_position(
            Math.round(monitor.x + (monitor.width - width) / 2),
            Math.round(bottomPanel ? panelY - barHeight - 6 : panelY + panelHeight + 6),
        );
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
        entry.clutter_text.connect('text-changed', () => {
            this._searchTokens = parseAgentSearchQuery(entry.get_text());
            this._searchIndex = -1;
            this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        });
        this._searchStageSignal = global.stage.connect('captured-event', (_stage, event) => {
            if (event.type() === Clutter.EventType.KEY_PRESS) {
                const key = event.get_key_symbol();
                if (key === Clutter.KEY_Escape) {
                    this._closeSearch();
                    return Clutter.EVENT_STOP;
                }
                if (key === Clutter.KEY_Return || key === Clutter.KEY_KP_Enter) {
                    this._activateSearchSelection();
                    return Clutter.EVENT_STOP;
                }
                if (key === Clutter.KEY_Up || key === Clutter.KEY_Down) {
                    this._moveSearchSelection(key === Clutter.KEY_Up ? -1 : 1);
                    return Clutter.EVENT_STOP;
                }
            } else if (event.type() === Clutter.EventType.BUTTON_PRESS) {
                const target = global.stage.get_event_actor(event);
                if (!target || (!popup.contains(target) && !this._panelProgress?.contains(target))) {
                    this._closeSearch();
                    return Clutter.EVENT_STOP;
                }
            }
            return Clutter.EVENT_PROPAGATE;
        });
        entry.clutter_text.grab_key_focus();
        this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale, true);
        log('acc-model-status: agent search bar opened');
        print(undefined);
    }

    /** Release the search bar and restore normal taskbar visibility.
     * Parameters: this - status button owning the search bar; restorePanel - repaint the panel after closing.
     * Returns: undefined after closing, or unchanged if already closed.
     */
    _closeSearch(restorePanel = true) {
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
    }

    /** Move the keyboard highlight through the current matches.
     * Parameters: this - status button with an open search bar; delta - -1 or +1.
     * Returns: undefined.
     */
    _moveSearchSelection(delta) {
        print(`this=${this} delta=${delta}`);
        const count = this._searchMatches?.length || 0;
        if (count === 0) {
            print(undefined);
            return;
        }
        this._searchIndex = Math.min(count - 1, Math.max(0, this._searchIndex + delta));
        this._updatePanelProgress(this._panelProgressPayload, this._panelProgressStale);
        print(undefined);
    }

    /** Activate the highlighted match or the first match and close the bar.
     * Parameters: this - status button with an open search bar.
     * Returns: undefined.
     */
    _activateSearchSelection() {
        print(`this=${this}`);
        const sequence = this._searchMatches[Math.max(0, this._searchIndex)]?.agent.windowSequence;
        if (Number.isInteger(sequence)) {
            this._closeSearch();
            this._focusAgent(sequence);
        }
        print(undefined);
    }

    /** Tear down timers and the file monitor before the actor goes away.
     * Parameters: this - status button being destroyed.
     * Returns: undefined.
     */
    destroy() {
        print(`this=${this}`);
        this._closeSearch(false);
        this._hideTaskHover();
        this._hideTaskConfirmation();
        if (this._panelPulseId) {
            GLib.source_remove(this._panelPulseId);
            this._panelPulseId = 0;
        }
        if (this._refreshId) {
            GLib.source_remove(this._refreshId);
            this._refreshId = 0;
        }
        if (this._pollId) {
            GLib.source_remove(this._pollId);
            this._pollId = 0;
        }
        if (this._runClockId) {
            GLib.source_remove(this._runClockId);
            this._runClockId = 0;
        }
        this._runClockActors = [];
        this._taskRows.clear();
        if (this._monitor) {
            this._monitor.cancel();
            this._monitor = null;
        }
        for (const [object, id] of this._shellSignals)
            object.disconnect(id);
        this._shellSignals = [];
        for (const [win, ids] of this._windowSignals) {
            for (const id of ids)
                win.disconnect(id);
        }
        this._windowSignals.clear();
        super.destroy();
        print(undefined);
    }
});

// Install the callback before GObject invokes _init; class fields initialize too late.
/**
 * Refresh task progress, clocks and minimized-window tile shading, retaining the panel layout during hover and confirmation.
 * Parameters: this - status button with independent Harbor entries; payload - scoped agent snapshot or null;
 * stale - whether ACC metadata is old; fresh Harbor entries retain their own liveness;
 * forceLayout - whether an explicit visibility gesture requested an immediate rebuild.
 * Returns: undefined after refreshing all tasks in their shared workspace groups.
 */
AccModelStatusButton.prototype._updatePanelProgress = function (payload, stale, forceLayout = false) {
    print(`this=${this} payload=${payload} stale=${stale} forceLayout=${forceLayout}`);
    this._panelProgressPayload = payload;
    this._panelProgressStale = stale;
    if (!this._panelProgress) {
        this._hiddenPanelFile = this._file?.get_parent().get_child(HIDDEN_PANEL_FILENAME);
        this._hiddenPanelTasks = readHiddenPanelTasks(this._hiddenPanelFile);
        this._panelProgress = new St.BoxLayout({style_class: 'ams-panel-progress'});
        this._panelProgress.connect('destroy', () => this._destroyPanelRecoveryPopup());
        this._panelProgressBars = new Map();
        this._panelProgressKey = '';
    }
    if (this._panelProgress.get_parent() !== this._box)
        this._box.add_child(this._panelProgress);
    else if (this._box.get_children().at(-1) !== this._panelProgress) {
        // Move inert summaries around the pointer target, never restack it.
        for (const child of this._box.get_children()) {
            if (child !== this._panelProgress)
                this._box.set_child_below_sibling(child, this._panelProgress);
        }
    }
    const entries = (payload?.providers || []).flatMap(provider =>
        (provider.agents || []).map((agent, index) => ({provider, agent,
            key: panelEntryKey(provider, agent, index)}))).concat(this._harborEntries || []);
    const searching = Boolean(this._searchTokens?.length);
    // Hidden sessions can appear as ordinary search results without changing recovery state.
    const hidden = searching ? new Set() : this._hiddenPanelTasks;
    this._syncHiddenTaskWindows(entries, this._hiddenPanelTasks);
    const displayedEntries = searching
        ? filterAgentEntriesForQuery(entries, this._searchTokens)
        : entries;
    // Questions are independent of search and saved visibility. Remove them
    // before grouping so neither a workspace label nor a separator is reserved.
    const questions = entries.filter(entry => panelAgentAwaitingAnswer(entry.agent));
    const questionKeys = new Set(questions.map(entry => entry.key));
    const groups = groupWorkspaceEntries(displayedEntries.filter(entry => !questionKeys.has(entry.key)));
    const hiddenCounts = new Map();
    for (const group of groups) {
        const count = group.entries.filter(entry => hidden.has(entry.key)).length;
        if (count > 0)
            hiddenCounts.set(group.workspace, count);
    }
    if (!searching && !this._keepEmptyRecovery && !hiddenCounts.has(this._recoveryWorkspace))
        this._recoveryWorkspace = null;
    const recoveryWorkspace = searching ? null : this._recoveryWorkspace;
    if (recoveryWorkspace != null && !groups.some(group => group.workspace === recoveryWorkspace)) {
        // Keep the workspace label as the popup's anchor after its last task closes.
        groups.push({workspace: recoveryWorkspace, entries: []});
        groups.sort((left, right) => workspaceSortValue(left.workspace) - workspaceSortValue(right.workspace));
    }
    if (this._searchStatus) {
        this._searchMatches = groupWorkspaceEntries(displayedEntries).flatMap(group => group.entries)
            .filter(entry => !hidden.has(entry.key) && Number.isInteger(entry.agent.windowSequence));
        this._searchIndex = Math.min(this._searchIndex, this._searchMatches.length - 1);
        this._searchStatus.visible = searching && displayedEntries.length === 0;
    }
    const selectedSearchKey = this._searchMatches?.[this._searchIndex]?.key;
    const questionsKey = JSON.stringify(questions.map(({key, agent}) => [key, agent.windowSequence]));
    const questionsChanged = this._panelQuestionsKey !== questionsKey;
    const key = JSON.stringify([recoveryWorkspace, searching, questionsKey, groups.map(group => [group.workspace,
        group.entries.map(entry => [entry.key, entry.agent.windowSequence, monitorSortValue(entry.agent.monitor),
            hidden.has(entry.key)])])]);
    const layoutChanged = key !== this._panelProgressKey;
    // A confirmation owns its anchor even when the pointer has moved into the popup.
    // Keep it while the selected session is still present in the panel.
    const confirmation = this._taskConfirmation;
    const confirming = confirmation && displayedEntries.some(({agent}) =>
        agent.session_id === confirmation.agent.session_id);
    const hovering = displayedEntries.length > 0 && !searching &&
        [...this._panelProgressBars.values()].some(bar => bar.get_parent().hover);
    this._panelLayoutDeferred = layoutChanged && !questionsChanged && !forceLayout && (confirming || hovering);
    if (layoutChanged && !this._panelLayoutDeferred) {
        this._hideTaskHover();
        this._destroyPanelRecoveryPopup();
        this._panelProgress.destroy_all_children();
        this._panelProgressBars.clear();
        const questionRow = questions.length ? new St.BoxLayout({
            style_class: 'popup-menu-content ams-panel-recovery ams-panel-questions',
            height: 68,
        }) : null;
        if (questionRow) {
            questionRow.add_child(new St.Label({
                style_class: 'ams-panel-question-heading',
                text: 'Awaiting answers',
                y_align: Clutter.ActorAlign.CENTER,
                reactive: false,
            }));
            for (const entry of questions)
                questionRow.add_child(this._buildPanelEntryCell(entry, false, searching, true));
        }
        for (const [index, group] of groups.entries()) {
            if (index > 0)
                this._panelProgress.add_child(buildPanelWorkspaceSeparator());
            const groupActor = new St.BoxLayout({
                style_class: 'ams-panel-workspace-group',
                y_expand: true,
                y_align: Clutter.ActorAlign.FILL,
                reactive: false,
            });
            groupActor._amsWorkspace = group.workspace;
            const box = new St.BoxLayout({style_class: 'ams-panel-workspace',
                y_expand: true, y_align: Clutter.ActorAlign.FILL});
            const recoveryBox = recoveryWorkspace === group.workspace
                ? new St.BoxLayout({
                    style_class: 'popup-menu-content ams-panel-recovery',
                    vertical: true,
                }) : null;
            if (recoveryBox && questionRow)
                recoveryBox.add_child(questionRow);
            if (recoveryBox && !hiddenCounts.has(group.workspace))
                recoveryBox.add_child(new St.Label({text: 'No hidden tasks', reactive: false}));
            let previousMonitor = null;
            for (const entry of group.entries) {
                const hiddenTask = hidden.has(entry.key);
                const target = hiddenTask ? recoveryBox : box;
                if (!target)
                    continue;
                if (target === box) {
                    const monitor = monitorSortValue(entry.agent.monitor);
                    if (previousMonitor !== null && monitor !== previousMonitor)
                        box.add_child(buildPanelMonitorSeparator());
                    previousMonitor = monitor;
                }
                const cell = this._buildPanelEntryCell(entry, hiddenTask, searching, false);
                if (target === recoveryBox) {
                    const row = new St.BoxLayout({style_class: 'ams-panel-recovery-row'});
                    const detail = this._agentMenuItem(entry.agent, entry.provider, payload?.codexInstanceCount, false);
                    detail.x_expand = true;
                    cell.height = 68;
                    cell._amsRecoveryDetail = detail;
                    row.add_child(cell);
                    row.add_child(detail);
                    target.add_child(row);
                } else {
                    target.add_child(cell);
                }
            }
            const hiddenCount = hiddenCounts.get(group.workspace);
            const label = new St.Label({
                style_class: 'ams-panel-workspace-label',
                style: `color: ${panelWorkspaceColor(group.workspace)};`,
                text: group.workspace > 0 ? `W${group.workspace}` : 'W?',
                x_align: Clutter.ActorAlign.START,
                y_align: Clutter.ActorAlign.CENTER,
                reactive: false,
            });
            if (hiddenCount) {
                const labelTarget = new St.BoxLayout({
                    style_class: 'ams-panel-workspace-target',
                    vertical: true,
                    y_expand: true,
                    y_align: Clutter.ActorAlign.FILL,
                    reactive: true,
                    track_hover: true,
                });
                labelTarget.add_child(new St.Label({
                    style_class: 'ams-panel-workspace-hidden-count',
                    text: String(hiddenCount),
                    x_align: Clutter.ActorAlign.CENTER,
                    y_align: Clutter.ActorAlign.END,
                    y_expand: true,
                    reactive: false,
                }));
                label.x_align = Clutter.ActorAlign.CENTER;
                label.y_align = Clutter.ActorAlign.START;
                label.y_expand = true;
                labelTarget.add_child(label);
                labelTarget.connect('button-press-event', (_target, event) => {
                    if (event.get_button() !== 1)
                        return Clutter.EVENT_PROPAGATE;
                    this._togglePanelRecovery(group.workspace);
                    return Clutter.EVENT_STOP;
                });
                groupActor.add_child(labelTarget);
            } else {
                groupActor.add_child(label);
            }
            groupActor.add_child(box);
            this._panelProgress.add_child(groupActor);
            if (recoveryBox)
                this._showPanelRecovery(groupActor, label, recoveryBox);
        }
        if (questionRow && recoveryWorkspace === null) {
            const anchor = groups.length ? this._panelProgress : this._box;
            this._showPanelRecovery(anchor, anchor, questionRow, true);
        }
        this._panelQuestionsKey = questionsKey;
        this._panelProgressKey = key;
    }
    const instanceNumbers = panelInstanceNumbers(entries, payload?.codexInstanceCount);
    const showCodexAccounts = payload?.codexInstanceCount > 1;
    let exhaustedAccounts = new Set();
    if (showCodexAccounts && entries.some(({agent, provider}) => (agent.kind || provider.kind) === 'codex')) {
        this._codexLimitFile ??= Gio.File.new_for_path(
            GLib.build_filenamev([GLib.get_user_state_dir(), 'agentic-cli-status', 'status.json']));
        exhaustedAccounts = exhaustedCodexAccounts(readPanelQuotaSnapshot(this._codexLimitFile), Date.now() / 1000);
    }
    for (const entry of entries) {
        const entryStale = entry.agent.harbor ? false : stale;
        const bar = this._panelProgressBars.get(entry.key);
        if (!bar || (this._panelLayoutDeferred && bar._amsAgent.windowSequence !== entry.agent.windowSequence))
            continue;
        bar._amsAgent = entry.agent;
        bar._amsProvider = entry.provider;
        bar._amsInstanceCount = payload?.codexInstanceCount;
        const cell = bar.get_parent();
        if (entry.key === selectedSearchKey)
            cell.add_style_pseudo_class('search-selected');
        else
            cell.remove_style_pseudo_class('search-selected');
        cell._amsSelection.visible = entry.agent.focused === true;
        if (entry.agent.minimized === true)
            cell.add_style_class_name('ams-panel-task-minimized');
        else
            cell.remove_style_class_name('ams-panel-task-minimized');
        const detail = cell._amsRecoveryDetail;
        if (detail) {
            if (detail._amsTitle)
                detail._amsTitle.text = String(entry.agent.title || '');
            updateTaskProgress(detail._amsTaskProgress, entry.agent);
        }
        const kind = entry.agent.kind || entry.provider.kind;
        const publishedIcon = kind === entry.provider.kind ? entry.provider.icon : null;
        const validPublished = typeof publishedIcon === 'string' &&
            /^acc-provider-[a-z0-9_-]+-symbolic$/.test(publishedIcon) &&
            publishedIcon !== FALLBACK_ICON;
        const icon = validPublished ? publishedIcon :
            kind ? `acc-provider-${kind}-symbolic` : FALLBACK_ICON;
        if (bar._amsLogoName !== icon) {
            bar._amsLogo.gicon = this._icon(icon);
            bar._amsLogoName = icon;
        }
        bar._amsLogo.visible = true;
        const color = entry.agent.category_color;
        const tinted = typeof color === 'string' && /^[0-9a-f]{6}$/i.test(color);
        bar._amsLogo.style = tinted ? `color: #${color};` : null;
        const logoOpacity = tinted ? 104 : 62;
        bar._amsLogoBaseOpacity = logoOpacity;
        cell.can_focus = Number.isInteger(entry.agent.windowSequence);
        cell.track_hover = cell.can_focus;
        const estimate = bar._amsEstimateLabel;
        estimate.text = panelAgentEstimateText(entry.agent);
        estimate.visible = Boolean(estimate.text);
        estimate.opacity = entryStale ? 128 : 255;
        const instance = bar._amsInstanceLabel;
        const instanceNumber = instanceNumbers.get(entry.key);
        instance.text = String(instanceNumber ?? '');
        instance.style = showCodexAccounts && kind === 'codex' && exhaustedAccounts.has(instanceNumber)
            ? 'color: #ef4444;' : null;
        instance.visible = Boolean(instance.text);
        instance.opacity = estimate.opacity;
        const now = Date.now();
        const publishedAt = Date.parse(payload?.updatedAt || '');
        const runtimeAt = entryStale ? (Number.isFinite(publishedAt) ? publishedAt : bar._amsRuntimeAt ?? now) : now;
        bar._amsRuntimeAt = runtimeAt;
        bar._amsRuntimeAgent = entry.agent;
        bar._amsResetCountdown = panelLaunchWaitSeconds(entry.agent, runtimeAt) !== null;
        const runtime = bar._amsRuntimeLabel;
        runtime.text = panelAgentRuntimeText(entry.agent, runtimeAt);
        bar._amsCompletionAge = runtime.text.endsWith(' ago');
        runtime.style_class = bar._amsCompletionAge ? 'ams-panel-agent-runtime ams-panel-agent-age' : 'ams-panel-agent-runtime';
        runtime.style = `color: ${panelAgentRuntimeColor(entry.agent, now, entryStale)};`;
        runtime.visible = Boolean(runtime.text);
        runtime.opacity = entryStale ? 128 : 255;
        bar._amsUnderway = panelProgressUnderway(entry.agent);
        bar._amsAsking = panelAgentAwaitingAnswer(entry.agent);
        bar._amsReady = entry.agent.unread_completion === true;
        bar._amsStale = entryStale;
        bar._amsPulseAt = now;
        bar.opacity = panelProgressHostOpacity(entry.agent, bar._amsPulseAt, entryStale, bar._amsReady);
        bar._amsLogo.opacity = panelLogoFlashOpacity(entry.agent, logoOpacity,
            bar._amsPulseAt, entryStale, bar._amsReady);
        bar.queue_repaint();
        if (cell.hover)
            this._syncTaskHover(cell, entry.agent, entry.provider, payload?.codexInstanceCount);
    }
    this._panelProgress.visible = groups.length > 0;
    this._syncPanelPulseTimer();
    print(undefined);
};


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
    if (cell._amsVisibility)
        lines.push('Ctrl+Click   ' + cell._amsVisibility);
    const registered = completionCommand(agent);
    if (registered)
        lines.push('Alt+Click   Review & finish');
    if (registered && Number.isInteger(agent.windowSequence)) {
        lines.push('Hovered session', 'Super   Preview prompts  ·  Wheel   Scroll',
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

export default class AccModelStatusExtension extends Extension {
    /** Observe the right key even when focus belongs to an application.
     * Parameters: this - enabled status extension.
     * Returns: undefined.
     */
    _watchRightControl() {
        print(`this=${this}`);
        if (Meta.is_wayland_compositor()) {
            this._controlSignal = global.stage.connect('captured-event', (_stage, event) => {
                const type = event.type();
                if ((type === Clutter.EventType.KEY_PRESS || type === Clutter.EventType.KEY_RELEASE) &&
                    event.get_key_symbol() === Clutter.KEY_Control_R)
                    this._setGuideHeld(type === Clutter.EventType.KEY_PRESS);
                return Clutter.EVENT_PROPAGATE;
            });
        } else {
            try {
                const path = this.dir.get_child('acc-popup-clicks').get_path();
                const process = Gio.Subprocess.new([path, '--right-control'],
                    Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE);
                this._controlProcess = process;
                const stream = new Gio.DataInputStream({base_stream: process.get_stdout_pipe()});
                const read = (_, result) => {
                    if (this._controlProcess !== process)
                        return;
                    const [line] = stream.read_line_finish_utf8(result);
                    this._setGuideHeld(line === '1');
                    if (line !== null)
                        stream.read_line_async(GLib.PRIORITY_DEFAULT, null, read);
                };
                stream.read_line_async(GLib.PRIORITY_DEFAULT, null, read);
            } catch (error) {
                logError(error, 'acc-model-status: Right Ctrl guide unavailable');
            }
        }
        print(undefined);
    }

    /** Query ACC asynchronously for a Kitty launcher tooltip for one Kitty PID.
     * Parameters: this - owning extension; pid - Kitty process id; onResult - callback receiving trimmed tooltip text.
     * Returns: opaque request token for cancellation checks.
     */
    _loadKittyGuide(pid, onResult) {
        print(`this=${this} pid=${pid} onResult=${typeof onResult}`);
        const request = {};
        this._kittyGuideRequest = request;
        try {
            const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
            const launcher = new Gio.SubprocessLauncher({
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            });
            const child = launcher.spawnv([acc, 'kitty-guide', '--pid', String(pid)]);
            child.communicate_utf8_async(null, null, (process, result) => {
                if (this._kittyGuideRequest !== request || !this._shortcutLabel)
                    return;
                try {
                    const [, stdout] = process.communicate_utf8_finish(result);
                    onResult(process.get_successful() ? (stdout || '').trim() : '');
                } catch {
                    onResult('');
                }
            });
        } catch {
            if (this._kittyGuideRequest === request)
                onResult('');
        }
        print(request);
        return request;
    }

    /** Track the hovered object only during a hold, without grabbing input.
     * Parameters: this - owning extension; held - current Right Ctrl state.
     * Returns: undefined.
     */
    _setGuideHeld(held) {
        print(`this=${this} held=${held}`);
        if (!held) {
            if (this._guideTimer)
                GLib.source_remove(this._guideTimer);
            this._guideTimer = null;
            this._kittyGuideRequest = null;
            this._shortcutLabel?.destroy();
            this._shortcutLabel = null;
        } else if (!this._guideTimer) {
            const label = new St.Label({
                reactive: false, visible: false,
                style: 'background-color: #18212b; color: #f1f5f9; border: 1px solid #536478; ' +
                    'border-radius: 9px; padding: 8px 12px; font-size: 13px; font-weight: normal;',
            });
            this._shortcutLabel = label;
            Main.layoutManager.addTopChrome(label, {affectsInputRegion: false});
            let lastPick, lastAgent, target, lastKittyKey;
            const render = (x, y) => {
                const button = this._button;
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
            };
            const update = () => {
                const [x, y] = global.get_pointer();
                const picked = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
                const button = this._button;
                const windowActor = guideWindow(picked, x, y);
                const agent = picked?._amsBar?._amsAgent ?? guideAgent(button, windowActor);
                const quota = Main.panel.statusArea['agentic-cli-status'];
                const panelTarget = shortcutGuide(button, quota, picked);
                if (panelTarget) {
                    this._kittyGuideRequest = null;
                    lastKittyKey = null;
                    target = panelTarget;
                    lastPick = picked;
                    lastAgent = agent;
                } else if (windowActor && agent?.session_id) {
                    this._kittyGuideRequest = null;
                    lastKittyKey = null;
                    if (picked !== lastPick || agent !== lastAgent || target?.[0] !== windowActor) {
                        const text = taskShortcuts({}, agent, button._guideSearchKey);
                        target = [windowActor, 'On the taskbar tile\n' + text];
                    }
                    lastPick = picked;
                    lastAgent = agent;
                } else {
                    const candidateKitty = isKittyWindow(windowActor) ? windowActor : focusedKittyWindow();
                    const kittyActor = candidateKitty && !guideAgent(button, candidateKitty)?.session_id
                        ? candidateKitty : null;
                    const kittyPid = kittyActor?.meta_window?.get_pid?.();
                    if (kittyActor && Number.isInteger(kittyPid) && kittyPid > 0) {
                        const kittyKey = `${kittyActor.meta_window.get_stable_sequence?.() ?? ''}:${kittyPid}`;
                        if (kittyKey !== lastKittyKey) {
                            lastKittyKey = kittyKey;
                            target = null;
                            this._loadKittyGuide(kittyPid, text => {
                                if (lastKittyKey !== kittyKey)
                                    return;
                                target = text ? [kittyActor, text] : null;
                                render(x, y);
                            });
                        }
                    } else {
                        this._kittyGuideRequest = null;
                        lastKittyKey = null;
                        target = null;
                    }
                    lastPick = picked;
                    lastAgent = agent;
                }
                render(x, y);
                return GLib.SOURCE_CONTINUE;
            };
            this._guideTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 40, update);
            update();
        }
        print(undefined);
    }

    /** Add agent and independent Harbor indicators to the panel.
     * Parameters: this - owning extension.
     * Returns: undefined.
     */
    enable() {
        print(`this=${this}`);
        this._button = new AccModelStatusButton(this);
        Main.panel.addToStatusArea('acc-model-status', this._button, 0, 'right');
        this._watchRightControl();
        this._harborStop = attachHarborStatus(this._button);
        this._jobsClickId = global.stage.connect('captured-event', (stage, event) =>
            event.type() === Clutter.EventType.BUTTON_PRESS
                ? this._button._captureQueuedReview(stage, event)
                : Clutter.EVENT_PROPAGATE);
        try {
            this._switchGroupSettings = new Gio.Settings({schema_id: SWITCH_GROUP_SCHEMA});
            this._shortcutBackupFile = Gio.File.new_for_path(GLib.build_filenamev([
                GLib.get_user_state_dir(), 'acc-model-status', MENU_ACCELERATOR_BACKUP_FILENAME,
            ]));
        } catch (error) {
            logError(error, 'acc-model-status: could not access GNOME keybindings');
            print(undefined);
            return;
        }
        if (!this._reserveMenuAccelerator()) {
            print(undefined);
            return;
        }

        try {
            this._menuAcceleratorSettings = this.getSettings();
            this._button._guideSearchKey = this._menuAcceleratorSettings.get_strv('search-accelerator')
                .map(key => key.replace(/<([^>]+)>/g, '$1+').replace(/([a-z])$/, c => c.toUpperCase()))
                .join(' / ');
            Main.wm.addKeybinding(
                'menu-accelerator',
                this._menuAcceleratorSettings,
                Meta.KeyBindingFlags.NONE,
                Shell.ActionMode.ALL,
                () => {
                    if (this._button) {
                        this._button.menu.toggle();
                        log('acc-model-status: toggled menu with Alt+§');
                    }
                },
            );
            this._menuAcceleratorRegistered = true;
            log('acc-model-status: registered Alt+§ menu shortcut');
        } catch (error) {
            logError(error, 'acc-model-status: could not register Alt+§ menu shortcut');
            this._restoreMenuAccelerator();
        }

        try {
            Main.wm.addKeybinding(
                'search-accelerator',
                this.getSettings(),
                Meta.KeyBindingFlags.NONE,
                Shell.ActionMode.ALL,
                () => {
                    if (this._button) {
                        this._button._toggleSearch();
                        log('acc-model-status: toggled agent search bar');
                    }
                },
            );
            this._searchAcceleratorRegistered = true;
            log('acc-model-status: registered agent search shortcut');
        } catch (error) {
            logError(error, 'acc-model-status: could not register agent search shortcut');
        }
        print(undefined);
    }

    /** Remove both indicators and every resource they own.
     * Parameters: this - owning extension.
     * Returns: undefined.
     */
    disable() {
        print(`this=${this}`);
        this._setGuideHeld(false);
        if (this._controlSignal)
            global.stage.disconnect(this._controlSignal);
        this._controlSignal = null;
        this._controlProcess?.force_exit();
        this._controlProcess = null;
        if (this._jobsClickId) {
            global.stage.disconnect(this._jobsClickId);
            this._jobsClickId = null;
        }
        this._harborStop?.();
        this._harborStop = null;
        if (this._menuAcceleratorRegistered) {
            Main.wm.removeKeybinding('menu-accelerator');
            this._menuAcceleratorRegistered = false;
        }
        if (this._searchAcceleratorRegistered) {
            Main.wm.removeKeybinding('search-accelerator');
            this._searchAcceleratorRegistered = false;
        }
        this._menuAcceleratorSettings = null;
        this._restoreMenuAccelerator();
        this._button?.destroy();
        this._button = null;
        print(undefined);
    }

    /** Reserve the accelerator and keep a restart-safe backup of displaced settings. */
    _reserveMenuAccelerator() {
        const backup = readMenuShortcutBackup(this._shortcutBackupFile);
        if (backup === null)
            return false;
        const current = this._switchGroupSettings.get_strv(SWITCH_GROUP_KEY);
        const collisions = agentStatusMenuShortcutBindings(current);
        const saved = restoreAgentStatusMenuShortcuts(backup, collisions);
        if (saved.length > 0 && !saveMenuShortcutBackup(this._shortcutBackupFile, saved))
            return false;

        const reserved = withoutAgentStatusMenuShortcuts(current);
        if (reserved.length !== current.length &&
            !this._switchGroupSettings.set_strv(SWITCH_GROUP_KEY, reserved)) {
            log('acc-model-status: unable to reserve Alt+§ in GNOME keybindings');
            return false;
        }
        if (reserved.length !== current.length)
            log('acc-model-status: reserved Alt+§ for the agent status menu');
        return true;
    }

    /** Restore displaced GNOME shortcuts when the menu extension is disabled. */
    _restoreMenuAccelerator() {
        if (!this._switchGroupSettings || !this._shortcutBackupFile)
            return;
        const backup = readMenuShortcutBackup(this._shortcutBackupFile);
        if (backup === null || backup.length === 0)
            return;
        const current = this._switchGroupSettings.get_strv(SWITCH_GROUP_KEY);
        const restored = restoreAgentStatusMenuShortcuts(current, backup);
        if (restored.length !== current.length &&
            !this._switchGroupSettings.set_strv(SWITCH_GROUP_KEY, restored)) {
            log('acc-model-status: unable to restore GNOME group-switch shortcuts');
            return;
        }
        deleteMenuShortcutBackup(this._shortcutBackupFile);
        if (restored.length !== current.length)
            log('acc-model-status: restored GNOME group-switch shortcuts');
    }
}
