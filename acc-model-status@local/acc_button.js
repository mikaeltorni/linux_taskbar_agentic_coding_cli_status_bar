/* acc_button.js - AccModelStatusButton GObject class core: init, event routing, refresh, panel render entry points and destroy.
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
import {setStatusMenuActionMode} from './acc_completion.js';
import {CHIP_TOTAL_COLOR, RATE_HISTORY_FILENAME, STALE_SECONDS, UNREAD_FILENAME} from './acc_constants.js';
import {agentPhaseBadgeColor, agentPhaseBadgeText, codexInstanceLabel, combinedRateSamples, formatUnifiedPanelRateText, panelHarnessRateRows, unifiedPanelRateTotals} from './acc_format.js';
import {payloadFile, rateChipColor, readPayload, readRateHistory, readUnreadStates, recordRateSamples, saveRateHistory, saveUnreadStates} from './acc_payload.js';
import {panelAgentRuntimeColor, panelAgentRuntimeText, panelLogoFlashOpacity, panelProgressHostOpacity, panelProgressWave, taskEstimateText, taskSegmentFlashStyle} from './acc_progress.js';
import {recoverStalledLayout} from './acc_layout.js';
import {liveTimer} from './acc_timers.js';
import {buildTaskProgressLayer, updateTaskProgress} from './acc_task_layer.js';
import {buildMonitorSeparator} from './acc_separators.js';
import {ageSeconds, groupWorkspaceEntries, monitorSortValue, readPermanentWindowIds, readWindowDisplayIds, scopePayloadToWindows, unreadCompletionCount, withPermanentWindowIds, withWindowDisplayIds, workspaceAttentionCounts} from './acc_windows.js';
import {print} from './acc_trace.js';

/**
 * Create the menu item shell and wire activation to the agent's window.
 * Parameters: button - status button; actionable - reactive/focusable;
 * sequence - window sequence to focus on activation.
 * Returns: the configured PopupBaseMenuItem.
 */
function newAgentMenuItem(button, actionable, sequence) {
    const item = new PopupMenu.PopupBaseMenuItem({
        reactive: actionable,
        can_focus: actionable,
    });
    if (actionable)
        item.connect('activate', () => button._focusAgent(sequence));
    return item;
}

/** Append the branch origin label when the agent has a branch.
 * Parameters: row - menu row box; agent - agent entry. Returns: undefined.
 */
function appendAgentOrigin(row, agent) {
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
}

/** Append the estimate label and return it (hidden when empty).
 * Parameters: row - menu row box; agent - agent entry. Returns: the label.
 */
function appendAgentEstimate(row, agent) {
    const estimateLabel = new St.Label({
        text: taskEstimateText(agent),
        style_class: 'ams-agent-estimate',
        x_expand: true,
        x_align: Clutter.ActorAlign.END,
        y_align: Clutter.ActorAlign.CENTER,
    });
    estimateLabel.visible = Boolean(estimateLabel.text);
    row.add_child(estimateLabel);
    return estimateLabel;
}

/**
 * Finish the menu row: title, context/model labels, progress layer and the
 * per-session task-row registration.
 * Parameters: button - status button; item - menu item; row - row box;
 * badge - phase badge actor; agent - agent entry; track - whether to track;
 * estimateLabel - the estimate label actor. Returns: undefined.
 */
function finishAgentMenuRow(button, item, row, badge, agent, track, estimateLabel) {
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
        button._taskRows.set(key, widgets);
    else
        item._amsTaskProgress = widgets;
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
        log('acc-model-status: confirmed-close native session routing loaded');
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
        // Each keeper restarts one repeating timer that GNOME Shell dropped.
        this._timerKeepers = [];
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

        // Both right-click and the shortcut call toggle(). GNOME checks isEmpty()
        // inside open(), before it emits open-state-changed.
        const open = this.menu.open;
        this.menu.open = animation => {
            if (!this.menu.isOpen)
                this._prepareMenu?.();
            return open.call(this.menu, animation);
        };
        const menuManager = Main.panel.menuManager;
        this._statusMenuActionMode = menuManager._grabParams.actionMode;
        // Run before addToStatusArea registers the manager's open callback.
        this.menu.connect('open-state-changed', (_menu, isOpen) => {
            setStatusMenuActionMode(menuManager, isOpen, this._statusMenuActionMode);
            if (isOpen) {
                this._prepareMenu = null;
                this._hideTaskHover();
            } else {
                this._queueRefresh();
            }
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

    /**
     * Update tasks and menus while preserving the panel allocation during hover and confirmation.
     * Parameters: this - model-status button whose panel and menu are refreshed.
     * Returns: undefined.
     */
    _refresh() {
        print(`this=AccModelStatusButton`);
        // Check before changing tiles: this refresh's own pending layout is not a stall.
        recoverStalledLayout(this._panelProgress);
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
        // Release the previous opening once. While closed, keep only the latest
        // snapshot instead of destroying and allocating rows on every file event.
        if (!this._prepareMenu) {
            this._taskRows.clear();
            this.menu.removeAll();
            this._runClockActors = [];
            this._syncRunClockTimer();
        }
        this._prepareMenu = () => {
            if (payload)
                this._renderHarnessRates(payload);
            if (payload?.providers.length)
                this._renderMenu(payload, stale, workspaceAttentionCounts(payload));
            else
                this._renderEmpty(payload);
            this._syncRunClockTimer();
        };

        if (!retainPanel) {
            // Unified token counter first, merged running total on its right.
            this._renderPanelHarnessRates(payload, stale);
            this._renderTotalCount(payload, stale);
        }
        this._updatePanelProgress(payload, stale);
        print(undefined);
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

    /** Build the colored detail row for the menu or a noninteractive hover preview.
     * Parameters: this - status button; agent - window-scoped task; provider - owning provider;
     * codexInstanceCount - registered accounts; track - whether to register menu clocks and progress.
     * Returns: the task menu item with its colored detail row.
     */
    _agentMenuItem(agent, provider, codexInstanceCount, track = true) {
        print(`this=${this} agent=${agent} provider=${provider} codexInstanceCount=${codexInstanceCount} track=${track}`);
        const sequence = agent.windowSequence;
        const actionable = track && Number.isInteger(sequence);
        const item = newAgentMenuItem(this, actionable, sequence);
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

        appendAgentOrigin(row, agent);
        const estimateLabel = appendAgentEstimate(row, agent);
        finishAgentMenuRow(this, item, row, badge, agent, track, estimateLabel);
        print(item);
        return item;
    }

    /** Coalesce monitor event bursts (create/write/close) into one redraw. */
    _queueRefresh() {
        for (const keep of this._timerKeepers ?? [])
            keep();
        if (liveTimer(this._refreshId))
            return;
        this._refreshId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 120, () => {
            this._refreshId = 0;
            this._refresh();
            return GLib.SOURCE_REMOVE;
        });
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
            if (bar._amsDrafting && !bar._amsStale && bar._amsDraftIndicator) {
                bar._amsDraftIndicator._amsPulseAt = now;
                bar._amsDraftIndicator.queue_repaint();
            }
            if ((bar._amsUnderway || bar._amsReady || bar._amsAsking) && !bar._amsStale) {
                bar.opacity = panelProgressHostOpacity(bar._amsAgent, now, false, bar._amsReady);
                bar._amsLogo.opacity = panelLogoFlashOpacity(bar._amsAgent,
                    bar._amsLogoBaseOpacity ?? 62, now, false, bar._amsReady);
                if (bar._amsReady) {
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
                    if (block._amsOwner)
                        block._amsOwner.opacity = Math.round(178 + 77 * panelProgressWave(now));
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

    /**
     * Keep a clickable announcement bell before the counters in either mute state.
     * Parameters: this - status button; muted - effective published speech mute.
     * Returns: undefined.
     */
    _syncMuteIndicator(muted) {
        print(`this=AccModelStatusButton muted=${muted}`);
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

});

export {AccModelStatusButton};
