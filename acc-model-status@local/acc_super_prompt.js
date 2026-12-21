/* acc_super_prompt.js - Show the first/latest prompt card over the focused CLI window while Super is held.
 *
 * Sibling module of extension.js (acc-model-status@local). Reuses ACC's
 * prompt-history command and the taskbar hover card styling.
 */

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Pango from 'gi://Pango';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {STATE_DIR_ENV} from './acc_constants.js';
import {guideAgent} from './acc_guide.js';
import {taskPromptExcerpt} from './acc_progress.js';

// Short delay so quick Super taps and Super+key shortcuts do not flash the card.
const SUPER_PROMPT_DELAY_MS = 250;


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


/** Build the scrollable prompt card.
 * Parameters: excerpt - first/latest prompts and skipped count; area - monitor work area.
 * Returns: St.ScrollView card.
 */
function buildPromptCard(excerpt, area) {
    const body = new St.BoxLayout({vertical: true});
    const addPrompt = text => {
        const label = new St.Label({text});
        label.clutter_text.line_wrap = true;
        label.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        label.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        body.add_child(label);
    };
    addPrompt(excerpt.first);
    if (excerpt.latest !== null) {
        body.add_child(new St.Label({
            text: excerpt.skipped ? `... ${excerpt.skipped} ...` : '...',
            style_class: 'ams-task-hover-prompt-separator',
        }));
        addPrompt(excerpt.latest);
    }
    const card = new St.ScrollView({
        style_class: 'ams-task-hover-content ams-task-hover-prompt',
        hscrollbar_policy: St.PolicyType.NEVER,
        vscrollbar_policy: St.PolicyType.AUTOMATIC,
        width: Math.min(780, Math.floor(area.width * 0.8)),
        style: `max-height: ${Math.floor(area.height * 0.6)}px;`,
        reactive: false,
    });
    card.set_child(body);
    return card;
}


/** Watches Super and shows the focused agent window's prompt history while held. */
class SuperPromptPreview {
    /** Parameters: button - AccModelStatusButton (payload owner); executable - acc-popup-clicks path. */
    constructor(button, executable) {
        this._button = button;
        this._state = null;
        this._held = false;
        this._poll = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 50, () => {
            const [, , mods] = global.get_pointer();
            const held = (mods & (Clutter.ModifierType.MOD4_MASK | Clutter.ModifierType.SUPER_MASK)) !== 0;
            if (held !== this._held) {
                this._held = held;
                this._setHeld(held);
            }
            return GLib.SOURCE_CONTINUE;
        });
    }

    /** Start or stop a preview for the focused window.
     * Parameters: held - current Super state.
     * Returns: undefined.
     */
    _setHeld(held) {
        if (!held) {
            this._clear();
            return;
        }
        if (this._state)
            return;
        const state = {card: null, timer: 0};
        this._state = state;
        state.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SUPER_PROMPT_DELAY_MS, () => {
            state.timer = 0;
            if (this._state === state && !Main.overview.visible)
                this._load(state);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Read the focused session's prompt history and show the card.
     * Parameters: state - active hold state.
     * Returns: undefined.
     */
    _load(state) {
        const actor = focusedWindowActor();
        const sessionId = guideAgent(this._button, actor)?.session_id;
        if (!actor || !sessionId)
            return;
        try {
            const acc = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'agent-command-center']);
            const launcher = new Gio.SubprocessLauncher({
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            });
            launcher.setenv(STATE_DIR_ENV, this._button._file.get_parent().get_path(), true);
            const child = launcher.spawnv([acc, 'prompt-history', '--session-id', String(sessionId), '--json']);
            child.communicate_utf8_async(null, null, (process, result) => {
                try {
                    const [, stdout] = process.communicate_utf8_finish(result);
                    if (this._state !== state || !process.get_successful())
                        return;
                    const excerpt = taskPromptExcerpt(JSON.parse(stdout).prompts);
                    if (excerpt)
                        this._show(state, actor, excerpt);
                } catch (e) {
                    // Missing history or older ACC: show nothing.
                }
            });
        } catch {
            // ACC not installed.
        }
    }

    /** Place the card centered near the top of the focused window.
     * Parameters: state - hold state; actor - window actor; excerpt - prompt excerpt.
     * Returns: undefined.
     */
    _show(state, actor, excerpt) {
        const win = actor.meta_window;
        const monitorIndex = win.get_monitor();
        const area = Main.layoutManager.getWorkAreaForMonitor(monitorIndex);
        const card = buildPromptCard(excerpt, area);
        state.card = card;
        Main.layoutManager.addTopChrome(card, {affectsInputRegion: false});
        const frame = win.get_frame_rect();
        const [, natHeight] = card.get_preferred_height(card.width);
        const height = Math.min(natHeight, Math.floor(area.height * 0.6));
        const x = Math.round(frame.x + (frame.width - card.width) / 2);
        const y = Math.round(frame.y + Math.max(24, (frame.height - height) / 4));
        card.set_position(
            Math.max(area.x, Math.min(x, area.x + area.width - card.width)),
            Math.max(area.y, Math.min(y, area.y + area.height - height)));
    }

    /** Remove the card and pending timer. */
    _clear() {
        const state = this._state;
        this._state = null;
        if (!state)
            return;
        if (state.timer)
            GLib.source_remove(state.timer);
        state.card?.destroy();
    }

    /** Stop the watcher and drop the card. */
    destroy() {
        this._clear();
        if (this._poll)
            GLib.source_remove(this._poll);
        this._poll = 0;
    }
}

export {SuperPromptPreview, focusedWindowActor, buildPromptCard};
