/* acc_super_prompt.js - Show the first/latest prompt card over the focused CLI window while Super is held.
 *
 * Sibling module of extension.js (acc-model-status@local). Reuses ACC's
 * prompt-history command and the taskbar hover card styling.
 */

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {STATE_DIR_ENV} from './acc_constants.js';
import {guideAgent} from './acc_guide.js';
import {taskPromptExcerpt} from './acc_task_layer.js';
import {buildPromptBody} from './acc_prompt_images.js';
import {liveTimer} from './acc_timers.js';
import {print} from './acc_trace.js';

// Short delay so quick Super taps and Super+key shortcuts do not flash the card.
const SUPER_PROMPT_DELAY_MS = 150;
const SUPER_PROMPT_POLL_MS = 40;
const PROMPT_EXPANDED_RATIO = 0.9;
const PROMPT_EXPANDED_IMAGE_INSET = 80;


/** Decide whether the modifiers ask for prompt history: Super down, Shift up.
 * Quiet because both prompt views poll it several times per second.
 * Parameters: modifiers - Clutter modifier mask from the pointer state.
 * Returns: true when the prompt preview may show.
 */
function promptPreviewHeld(modifiers) {
    const {MOD4_MASK, SUPER_MASK, SHIFT_MASK} = Clutter.ModifierType;
    return (modifiers & (MOD4_MASK | SUPER_MASK)) !== 0 && (modifiers & SHIFT_MASK) === 0;
}


/** Decide whether Ctrl+Super asks for the expanded ~90% primary-monitor preview.
 * Quiet because both prompt views poll it several times per second.
 * Parameters: modifiers - Clutter modifier mask from the pointer state.
 * Returns: true when Super and Ctrl are held without Shift.
 */
function promptPreviewExpanded(modifiers) {
    const controlMask = Clutter.ModifierType.CONTROL_MASK ?? 4;
    return promptPreviewHeld(modifiers) && (modifiers & controlMask) !== 0;
}


/** Compute the 90% preview dimensions and work area on the primary monitor.
 * Parameters: fallbackArea - monitor geometry used when primaryMonitor is unavailable.
 * Returns: object with area, width and maxHeight.
 */
function primaryPreviewBounds(fallbackArea) {
    print(`fallbackArea=${JSON.stringify(fallbackArea)}`);
    const monitor = Main.layoutManager.primaryMonitor ?? fallbackArea;
    const primaryIndex = Number.isInteger(Main.layoutManager.primaryIndex)
        ? Main.layoutManager.primaryIndex
        : monitor?.index;
    const workArea = Number.isInteger(primaryIndex)
        ? Main.layoutManager.getWorkAreaForMonitor(primaryIndex)
        : monitor;
    const area = workArea ?? monitor;
    const width = Math.min(area.width, Math.floor(monitor.width * PROMPT_EXPANDED_RATIO));
    const maxHeight = Math.min(area.height, Math.floor(monitor.height * PROMPT_EXPANDED_RATIO));
    const result = {area, width, maxHeight};
    print(`width=${width} maxHeight=${maxHeight}`);
    return result;
}

/** Find the mapped actor of the focused window.
 * Parameters: none.
 * Returns: Meta.WindowActor or null.
 */
function focusedWindowActor() {
    const focused = global.display?.focus_window;
    return focused
        ? global.get_window_actors().find(actor => actor.mapped && actor.meta_window === focused) ?? null
        : null;
}


/** Decide whether a card has images to click.
 * Parameters: excerpt - prompt excerpt.
 * Returns: true when any prompt, including a skipped one, has images.
 */
function excerptHasImages(excerpt) {
    print('excerpt=[redacted]');
    const result = excerpt.firstImages.length + excerpt.skippedImages.length + excerpt.latestImages.length > 0;
    print(result);
    return result;
}


/** Build the scrollable prompt card.
 * Parameters: excerpt - first/latest prompts and skipped count; area - monitor work area; options - optional {expanded, reactive, trackHover}.
 * Returns: St.ScrollView card.
 */
function buildPromptCard(excerpt, area, options = {}) {
    print(`excerpt=[redacted] area=${JSON.stringify(area)} expanded=${Boolean(options?.expanded)}`);
    const expanded = Boolean(options?.expanded);
    const bounds = expanded ? primaryPreviewBounds(area) : null;
    const width = expanded ? bounds.width : Math.min(780, Math.floor(area.width * 0.8));
    const maxHeight = expanded ? bounds.maxHeight : Math.floor(area.height * 0.6);
    const reactive = options?.reactive ?? excerptHasImages(excerpt);
    const props = {
        style_class: 'ams-task-hover-content ams-task-hover-prompt',
        hscrollbar_policy: St.PolicyType.NEVER,
        vscrollbar_policy: St.PolicyType.AUTOMATIC,
        width,
        style: `max-height: ${maxHeight}px;`,
        reactive,
    };
    if (options?.trackHover)
        props.track_hover = true;
    const card = new St.ScrollView(props);
    const bodyOptions = expanded
        ? {expanded: true, maxHeight: Math.max(200, maxHeight - PROMPT_EXPANDED_IMAGE_INSET)}
        : {};
    card.set_child(buildPromptBody(excerpt, width, bodyOptions));
    print(`card=${card}`);
    return card;
}


/** Position a prompt card either centered on the primary monitor (expanded) or over a window frame.
 * Parameters: card - St.ScrollView card; area - clamping work area; frame - optional window rect; maxHeight - card height cap; expanded - whether to center on area.
 * Returns: undefined.
 */
function positionPromptCard(card, area, frame, maxHeight, expanded) {
    print(`card=${card} maxHeight=${maxHeight} expanded=${expanded}`);
    const [, natHeight] = card.get_preferred_height(card.width);
    const height = Math.min(natHeight, maxHeight);
    const x = expanded || !frame
        ? Math.round(area.x + (area.width - card.width) / 2)
        : Math.round(frame.x + (frame.width - card.width) / 2);
    const y = expanded || !frame
        ? Math.round(area.y + (area.height - height) / 2)
        : Math.round(frame.y + Math.max(24, (frame.height - height) / 4));
    card.set_position(
        Math.max(area.x, Math.min(x, area.x + area.width - card.width)),
        Math.max(area.y, Math.min(y, area.y + area.height - height)));
    print(undefined);
}


/** Shows the focused agent window's prompt history for exactly as long as Super is held.
 * The history command takes about half a second, longer than many holds, so the
 * excerpt is loaded when a window gains focus and refreshed on each press.
 */
class SuperPromptPreview {
    /** Start watching Super and the focused window.
     * Parameters: button - AccModelStatusButton (payload owner).
     * Returns: undefined.
     */
    constructor(button) {
        print(`button=${button}`);
        this._button = button;
        this._heldSince = 0;
        this._sessionId = null;
        this._excerpts = new Map();
        this._loading = new Set();
        this._card = null;
        this._shown = null;
        this._shownExpanded = false;
        this._lastError = null;
        this._poll = 0;
        this._keepPolling = () => {
            this._poll = liveTimer(this._poll) || GLib.timeout_add(GLib.PRIORITY_DEFAULT, SUPER_PROMPT_POLL_MS, () => {
            this._pollOnce();
            return GLib.SOURCE_CONTINUE;
        });
        };
        this._keepers = button._timerKeepers ??= [];
        this._keepers.push(this._keepPolling);
        this._keepPolling();
        print(undefined);
    }

    /** Run one poll and survive its errors: GLib drops a timer whose callback throws.
     * Quiet because it runs every poll; a repeating error is logged only once.
     * Parameters: none.
     * Returns: undefined.
     */
    _pollOnce() {
        try {
            this._sync();
            this._lastError = null;
        } catch (error) {
            const message = String(error);
            if (message !== this._lastError)
                logError(error, 'ACC Super prompt preview poll failed');
            this._lastError = message;
        }
    }

    /** Match the card to the live key and focus state; runs every poll, so it logs only changes.
     * Parameters: none.
     * Returns: undefined.
     */
    _sync() {
        const [, , mods] = global.get_pointer();
        const held = promptPreviewHeld(mods);
        const now = GLib.get_monotonic_time();
        const pressed = held && !this._heldSince;
        this._heldSince = held ? this._heldSince || now : 0;

        const actor = focusedWindowActor();
        const sessionId = guideAgent(this._button, actor)?.session_id ?? null;
        const focusChanged = sessionId !== this._sessionId;
        this._sessionId = sessionId;
        if (sessionId && (pressed || focusChanged))
            this._load(String(sessionId));

        const due = held && now - this._heldSince >= SUPER_PROMPT_DELAY_MS * 1000;
        const expanded = promptPreviewExpanded(mods);
        const tileHoverActive = Boolean(this._button._taskHoverPointerActive?.());
        const excerpt = due && !Main.overview.visible && !tileHoverActive && sessionId
            ? this._excerpts.get(String(sessionId)) ?? null : null;
        if (excerpt === this._shown && expanded === this._shownExpanded && !(focusChanged && excerpt))
            return;
        this._clear();
        if (excerpt)
            this._show(actor, excerpt, expanded);
    }

    /** Refresh one session's cached excerpt; the next poll displays it if still wanted.
     * Parameters: sessionId - exact ACC session.
     * Returns: undefined.
     */
    _load(sessionId) {
        print(`sessionId=${sessionId}`);
        if (this._loading.has(sessionId)) {
            print(undefined);
            return;
        }
        this._loading.add(sessionId);
        try {
            const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
            const launcher = new Gio.SubprocessLauncher({
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            });
            launcher.setenv(STATE_DIR_ENV, this._button._file.get_parent().get_path(), true);
            const child = launcher.spawnv([acc, 'prompt-history', '--session-id', sessionId, '--json']);
            child.communicate_utf8_async(null, null, (process, result) => {
                this._loading.delete(sessionId);
                try {
                    const [, stdout] = process.communicate_utf8_finish(result);
                    if (!process.get_successful())
                        return;
                    const history = JSON.parse(stdout);
                    const excerpt = taskPromptExcerpt(history.prompts, history.prompt_images);
                    // Keep the object when unchanged so a visible card is not rebuilt.
                    if (excerpt && JSON.stringify(excerpt) !== JSON.stringify(this._excerpts.get(sessionId)))
                        this._excerpts.set(sessionId, excerpt);
                } catch {
                    // Missing history or an older ACC: keep any earlier excerpt.
                }
            });
        } catch {
            // ACC is not installed.
            this._loading.delete(sessionId);
        }
        print(undefined);
    }

    /** Place the card centered on the primary monitor (expanded) or near the top of the focused window.
     * Parameters: actor - window actor; excerpt - prompt excerpt; expanded - whether Ctrl+Super 90% mode is active.
     * Returns: undefined.
     */
    _show(actor, excerpt, expanded = false) {
        print(`actor=${actor} excerpt=[redacted] expanded=${expanded}`);
        const win = actor.meta_window;
        const winArea = Main.layoutManager.getWorkAreaForMonitor(win.get_monitor());
        const bounds = expanded ? primaryPreviewBounds(winArea) : null;
        const area = expanded ? bounds.area : winArea;
        const maxHeight = expanded ? bounds.maxHeight : Math.floor(winArea.height * 0.6);
        const card = buildPromptCard(excerpt, winArea, {expanded});
        this._card = card;
        this._shown = excerpt;
        this._shownExpanded = expanded;
        // Text-only cards let clicks through; image cards must receive them.
        Main.layoutManager.addTopChrome(card, {affectsInputRegion: excerptHasImages(excerpt)});
        positionPromptCard(card, area, win.get_frame_rect(), maxHeight, expanded);
        print(undefined);
    }

    /** Remove the visible card, if any.
     * Parameters: none.
     * Returns: undefined.
     */
    _clear() {
        print('parameters=none');
        this._card?.destroy();
        this._card = null;
        this._shown = null;
        this._shownExpanded = false;
        print(undefined);
    }

    /** Stop the watcher and drop the card.
     * Parameters: none.
     * Returns: undefined.
     */
    destroy() {
        print('parameters=none');
        this._keepers.splice(this._keepers.indexOf(this._keepPolling), 1);
        if (liveTimer(this._poll))
            GLib.source_remove(this._poll);
        this._poll = 0;
        this._clear();
        print(undefined);
    }
}

export {SuperPromptPreview, focusedWindowActor, buildPromptCard, positionPromptCard, primaryPreviewBounds, promptPreviewHeld, promptPreviewExpanded};
