/* acc_payload.js - Published-document and state IO: payload parse/validate, unread states, rate history, hidden-task persistence, panel keys.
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
import {PANEL_SLOT_PREFIX, PAYLOAD_FILENAME, RATE_WINDOW_MS, STATE_DIR_ENV, STATE_DIR_NAME} from './acc_constants.js';
import {print} from './acc_trace.js';

/**
 * Resolve the published payload path.
 *
 * Honors ACC_TRACKER_STATE_DIR so a test or a relocated tracker state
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
        log(`acc-model-status: could not read hidden taskbar instances: ${error.message}`);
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
        log(`acc-model-status: could not save hidden taskbar instances: ${error.message}`);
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



export {payloadFile, readPayload, readUnreadStates, saveUnreadStates, readRateHistory, saveRateHistory, recordRateSamples, peakWindowAverage, hslHex, rateChipColor, isPersistentPanelTaskKey, readHiddenPanelTasks, saveHiddenPanelTasks, panelEntryKey, hiddenStartupSessionId, findWindowBySequence, panelTaskWindowSequence};
