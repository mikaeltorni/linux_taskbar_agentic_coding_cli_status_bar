/* acc_button_hover.js - AccModelStatusButton task-hover popup and prompt preview (prototype methods).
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
import {STATE_DIR_ENV, TASK_HOVER_LEAVE_DELAY_MS, TASK_HOVER_TARGET_REFRESH_US} from './acc_constants.js';
import {failedJobs, queuedReview} from './acc_guide.js';
import {taskPromptExcerpt} from './acc_task_layer.js';
import {buildPromptBody} from './acc_prompt_images.js';
import {buildPromptCard, positionPromptCard, primaryPreviewBounds, promptPreviewHeld, promptPreviewExpanded} from './acc_super_prompt.js';
import {print} from './acc_trace.js';

/** Load a tracker document without blocking the Shell on disk access.
 * Parameters: file - tracker file; consume - callback for a decoded document or null.
 * Returns: undefined.
 */
function readHoverDocument(file, consume) {
    print(`file=${file} consume=<callback>`);
    file.load_contents_async(null, (source, result) => {
        let data;
        try {
            const [ok, bytes] = source.load_contents_finish(result);
            if (ok)
                data = JSON.parse(new TextDecoder().decode(bytes));
        } catch {
            // The tracker can be absent or restarting.
            data = null;
        }
        consume(data ?? null);
    });
    print(undefined);
}

/** Show positive outgoing counts, pending reviews and their line totals for the exact terminal while its detail row is current.
 * Parameters: button - hover owner; item - displayed row; name - ACC tmux name.
 * Returns: undefined.
 */
function showHoverStats(button, item, name) {
    print(`button=${button} item=${item} name=${name}`);
    const popup = button._taskHoverPopup;
    const previous = popup._amsStatsName === name ? popup._amsStatsText : '';
    let label;
    const display = text => {
        if (!label && text) {
            label = new St.Label({style_class: 'ams-agent-origin', text});
            item._amsTitle.get_parent().get_parent().add_child(label);
        } else if (label && label.text !== text) {
            label.text = text;
            label.visible = Boolean(text);
        }
    };
    display(previous);

    // Rebuilding the detail row must not shrink the popup between file reads.
    const parts = [];
    const publish = () => {
        if (button._taskHoverItem !== item)
            return;
        const text = parts.join(' · ');
        popup._amsStatsName = name;
        popup._amsStatsText = text;
        display(text);
    };
    const directory = button._file.get_parent();
    readHoverDocument(directory.get_child('agent_status_snapshot.json'), snapshot => {
        if (button._taskHoverItem !== item)
            return;
        const row = snapshot?.by_tmux?.[name];
        if (Number.isSafeInteger(row?.worktree_unpushed) && row.worktree_unpushed > 0)
            parts.push(`↑${row.worktree_unpushed}`);
        const paths = row?.review_worktrees;
        if (!Array.isArray(paths) || !paths.length) {
            publish();
            return;
        }
        readHoverDocument(directory.get_child('session_review_stats.json'), summaries => {
            const stats = summaries?.[name];
            if (Number.isSafeInteger(stats?.commits) && Array.isArray(stats.paths) &&
                paths.length === stats.paths.length && paths.every((path, index) => path === stats.paths[index])) {
                parts.push(`${stats.commits} unreviewed commit${stats.commits === 1 ? '' : 's'}`);
                if (Number.isSafeInteger(stats.additions) && Number.isSafeInteger(stats.deletions))
                    parts.push(`+${stats.additions} -${stats.deletions}`);
            }
            publish();
        });
    });
    print(undefined);
}

    /** Show the task preview or bind the inline recovery row as the rename target.
     * Parameters: this - status button; cell - hovered task actor; agent - current task;
     * provider - task provider; codexInstanceCount - account count for the instance color.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._syncTaskHover = function (cell, agent, provider, codexInstanceCount) {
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
            if (agent.tmux_name && item._amsTitle)
                showHoverStats(this, item, agent.tmux_name);
        }
        if (!keepBinding && sessionId)
            this._watchTaskPrompt(cell, sessionId);
        print(undefined);
};

    /** Anchor clickable hover content to its instance tile and watch system clicks.
     * Clicks on the box itself or its tile keep it open; any other click dismisses it.
     * Parameters: this - status button; cell - anchor tile; content - popup child.
     * Returns: the opened popup.
     */
AccModelStatusButton.prototype._openTaskHoverPopup = function (cell, content) {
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
};

    /** Dismiss the hover box on any button press outside it, keeping the press itself live.
     * Parameters: this - status button; stage - global stage; event - captured input event.
     * Returns: EVENT_PROPAGATE so the click still reaches the rest of the system.
     */
AccModelStatusButton.prototype._onTaskHoverStageEvent = function (stage, event) {
        print(`this=${this} event=${event}`);
        let result = Clutter.EVENT_PROPAGATE;
        if (event.type() === Clutter.EventType.BUTTON_PRESS && !this._taskRename) {
            const popup = this._taskHoverPopup || this._taskPromptPreview?.popup;
            const overlay = this._taskPromptPreview?.overlay;
            if (popup || overlay) {
                const target = stage.get_event_actor(event);
                const cell = this._taskHoverCell;
                const inside = target && (target === popup || Boolean(popup?.contains?.(target)) ||
                    target === overlay || Boolean(overlay?.contains?.(target)) ||
                    target === cell || Boolean(cell?.contains?.(target)));
                if (!inside)
                    this._hideTaskHover();
            }
        }
        print(result);
        return result;
};

    /** Whether the pointer still rests on the hovered tile or inside its preview box.
     * Parameters: this - status button owning the current hover.
     * Returns: true while either the tile or the box is hovered.
     */
AccModelStatusButton.prototype._taskHoverPointerActive = function () {
        const result = Boolean(this._taskHoverCell?.hover || this._taskHoverPopup?.hover ||
            this._taskPromptPreview?.popup?.hover || this._taskPromptPreview?.overlay?.hover);
        print(`this=${this} result=${result}`);
        return result;
};

    /** Defer the hover dismissal so a pointer crossing into the box can cancel it.
     * Parameters: this - status button owning the current hover.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._scheduleTaskHoverLeave = function () {
        print(`this=${this}`);
        if (this._taskHoverLeaveId)
            GLib.source_remove(this._taskHoverLeaveId);
        this._taskHoverLeaveId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, TASK_HOVER_LEAVE_DELAY_MS, () => {
            this._taskHoverLeaveId = null;
            if (!this._taskHoverPointerActive() && !this.menu.isOpen)
                this._hideTaskHover();
            return GLib.SOURCE_REMOVE;
        });
        print(undefined);
};

    /** Cancel a pending hover dismissal because the pointer is back on tile or box.
     * Parameters: this - status button owning the current hover.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._cancelTaskHoverLeave = function () {
        print(`this=${this}`);
        if (this._taskHoverLeaveId) {
            GLib.source_remove(this._taskHoverLeaveId);
            this._taskHoverLeaveId = null;
        }
        print(undefined);
};

    /** Observe Super while this registered tile owns the hover.
     * Parameters: this - status button; cell - hovered tile; sessionId - exact ACC session.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._watchTaskPrompt = function (cell, sessionId) {
        print(`this=${this} cell=${cell} sessionId=${sessionId}`);
        const preview = {cell, sessionId, held: false, expanded: false, excerpt: null};
        this._taskPromptPreview = preview;
        const tick = () => {
            const now = GLib.get_monotonic_time();
            if (now >= (preview.nextTargetRefresh ?? 0)) {
                preview.nextTargetRefresh = now + TASK_HOVER_TARGET_REFRESH_US;
                this._publishTaskHotkeyTarget();
            }
            const [, , modifiers] = global.get_pointer();
            const held = this._taskHoverPointerActive() && !this.menu.isOpen && promptPreviewHeld(modifiers);
            const expanded = held && promptPreviewExpanded(modifiers);
            if (preview.held !== held || preview.expanded !== expanded)
                this._syncTaskPrompt(preview, held, expanded);
            return GLib.SOURCE_CONTINUE;
        };
        tick();
        preview.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, tick);
        preview.scrollSignal = cell.connect('scroll-event', (_cell, event) =>
            this._scrollTaskPrompt(preview, event));
        print(undefined);
};

    /** Update the prompt preview when Super, Ctrl or Shift changes.
     * Parameters: this - status button; preview - current hover's prompt state; held - whether Super is down without Shift; expanded - whether Ctrl is also down.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._syncTaskPrompt = function (preview, held, expanded = false) {
        print(`this=${this} preview=${preview} held=${held} expanded=${expanded}`);
        const wasHeld = preview.held;
        preview.held = held;
        preview.expanded = expanded;
        if (!held) {
            preview.excerpt = null;
            this._clearTaskPrompt(preview);
        } else if (!wasHeld) {
            this._clearTaskPrompt(preview);
            this._loadTaskPrompt(preview);
        } else if (preview.excerpt) {
            this._clearTaskPromptView(preview);
            this._showTaskPrompt(preview, preview.excerpt);
        }
        print(undefined);
};

    /** Read the first and latest human prompts through ACC's console-history command.
     * Parameters: this - status button; preview - current hover's prompt state.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._loadTaskPrompt = function (preview) {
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
                        const history = JSON.parse(stdout);
                        const excerpt = taskPromptExcerpt(history.prompts, history.prompt_images);
                        if (excerpt) {
                            preview.excerpt = excerpt;
                            this._showTaskPrompt(preview, excerpt);
                        }
                    }
                } catch {
                    // History can be missing or an older ACC installation can lack this command.
                }
            });
        } catch {
            // Keep the ordinary hover details available.
        }
        print(undefined);
};

    /** Put both full prompts and their separator inside the scrollable hover card.
     * Parameters: this - status button; preview - active hover state; excerpt - selected prompts and skipped count.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._showTaskPrompt = function (preview, excerpt) {
        // Prompt content is private history. Keep it out of the Shell journal.
        print(`this=${this} preview=${preview} skipped=${excerpt.skipped} expanded=${Boolean(preview.expanded)}`);
        const monitor = Main.layoutManager.findMonitorForActor(preview.cell) || Main.layoutManager.primaryMonitor;
        const area = Main.layoutManager.getWorkAreaForMonitor(monitor.index);
        if (preview.expanded) {
            const bounds = primaryPreviewBounds(area);
            const overlay = buildPromptCard(excerpt, area, {expanded: true, reactive: true, trackHover: true});
            Main.layoutManager.addTopChrome(overlay, {affectsInputRegion: true});
            positionPromptCard(overlay, bounds.area, null, bounds.maxHeight, true);
            overlay.connect('notify::hover', () => {
                if (overlay.hover)
                    this._cancelTaskHoverLeave();
                else
                    this._scheduleTaskHoverLeave();
            });
            preview.overlay = overlay;
            preview.scroll = overlay;
            print(undefined);
            return;
        }
        const width = Math.min(780, Math.floor(area.width * 0.8));
        const scroll = new St.ScrollView({
            style_class: 'ams-task-hover-content ams-task-hover-prompt',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.AUTOMATIC,
            width,
            style: `max-height: ${Math.floor(area.height * 0.6)}px;`,
        });
        scroll.set_child(buildPromptBody(excerpt, width));
        preview.scroll = scroll;
        if (this._taskHoverPopup)
            this._taskHoverPopup.bin.get_child().insert_child_at_index(scroll, 0);
        else
            preview.popup = this._openTaskHoverPopup(preview.cell, scroll);
        print(undefined);
};

    /** Scroll a long prompt with the wheel over the instance anchor.
     * Parameters: this - status button; preview - active hover state; event - wheel event.
     * Returns: whether the wheel event was consumed.
     */
AccModelStatusButton.prototype._scrollTaskPrompt = function (preview, event) {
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
};

    /** Destroy only the rendered prompt actors while keeping any cached excerpt or pending request.
     * Parameters: this - status button; preview - hover prompt state to clear visually.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._clearTaskPromptView = function (preview) {
        print(`this=${this} preview=${preview}`);
        if (preview.overlay)
            preview.overlay.destroy();
        if (preview.popup)
            preview.popup.destroy();
        else if (preview.scroll && preview.scroll !== preview.overlay)
            preview.scroll.destroy();
        preview.overlay = null;
        preview.popup = null;
        preview.scroll = null;
        print(undefined);
};

    /** Discard displayed prompt text and invalidate any pending history response.
     * Parameters: this - status button; preview - hover prompt state to clear.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._clearTaskPrompt = function (preview) {
        print(`this=${this} preview=${preview}`);
        preview.request = null;
        this._clearTaskPromptView(preview);
        print(undefined);
};

    /** Publish the exact live hover identity to Phrase Automation's input loop.
     * Parameters: this - status button owning the hover and current task.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._publishTaskHotkeyTarget = function () {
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
};

    /** Route queued review and failed-job clear clicks on the jobs indicator before its menu toggles.
     * Parameters: this - status button; stage - Shell stage; event - pointer press.
     * Returns: stop propagation for a handled jobs gesture, otherwise propagate.
     */
AccModelStatusButton.prototype._captureQueuedReview = function (stage, event) {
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
};

    /** Send a local input message to Phrase Automation's existing review socket.
     * Parameters: this - status button; message - hover, session action or queued review request.
     * Returns: undefined.
     */
AccModelStatusButton.prototype._sendTaskbarInput = function (message) {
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
};

