/* acc_button_progress.js - AccModelStatusButton progress pulse timers, menu rendering and the panel progress updater (prototype methods).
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
import {FALLBACK_ICON, HIDDEN_PANEL_FILENAME} from './acc_constants.js';
import {agentPhaseBadgeText, harnessRateLines} from './acc_format.js';
import {panelEntryKey, readHiddenPanelTasks} from './acc_payload.js';
import {exhaustedCodexAccounts, panelAgentAwaitingAnswer, panelAgentEstimateText, panelAgentHasDraft, panelAgentRuntimeColor, panelAgentRuntimeText, panelInstanceNumbers, panelLaunchWaitSeconds, panelLogoFlashOpacity, panelProgressHostOpacity, panelProgressUnderway, panelWorkspaceColor, readPanelQuotaSnapshot} from './acc_progress.js';
import {updateTaskProgress} from './acc_task_layer.js';
import {buildPanelMonitorSeparator, buildPanelWorkspaceSeparator} from './acc_separators.js';
import {filterAgentEntriesForQuery, groupWorkspaceEntries, monitorSortValue, workspaceSortValue} from './acc_windows.js';
import {liveTimer} from './acc_timers.js';
import {print} from './acc_trace.js';

    /**
     * Share one source for animation and completion ages.
     * Parameters: this - status button owning the bar actors and GLib source.
     * Returns: undefined.
     */
/**
 * Flatten the payload providers into panel entries keyed by session identity.
 * Parameters: payload - scoped agent snapshot or null; harborEntries -
 * independent Harbor entries. Returns: the combined entry list.
 */
function collectPanelEntries(payload, harborEntries) {
    return (payload?.providers || []).flatMap(provider =>
        (provider.agents || []).map((agent, index) => ({provider, agent,
            key: panelEntryKey(provider, agent, index)}))).concat(harborEntries || []);
}

/**
 * Count hidden sessions per workspace group.
 * Parameters: groups - workspace groups; hidden - hidden entry-key set.
 * Returns: map of workspace to hidden count.
 */
function hiddenWorkspaceCounts(groups, hidden) {
    const hiddenCounts = new Map();
    for (const group of groups) {
        const count = group.entries.filter(entry => hidden.has(entry.key)).length;
        if (count > 0)
            hiddenCounts.set(group.workspace, count);
    }
    return hiddenCounts;
}

/**
 * Build the "Awaiting answers" question row for entries waiting on the user.
 * Parameters: button - status button; questions - awaiting-answer entries;
 * searching - whether a search filter is active.
 * Returns: the question row actor, or null when there are no questions.
 */
function buildPanelQuestionRow(button, questions, searching) {
    if (!questions.length)
        return null;
    const questionRow = new St.BoxLayout({
        style_class: 'popup-menu-content ams-panel-recovery ams-panel-questions',
        height: 68,
    });
    questionRow.add_child(new St.Label({
        style_class: 'ams-panel-question-heading',
        text: 'Awaiting answers',
        y_align: Clutter.ActorAlign.CENTER,
        reactive: false,
    }));
    for (const entry of questions)
        questionRow.add_child(button._buildPanelEntryCell(entry, false, searching, true));
    return questionRow;
}

/**
 * Build one workspace group actor: task cells, monitor separators, the
 * recovery box and the workspace label (with hidden-count target when any).
 * Parameters: button - status button; group - workspace group; ctx -
 * {recoveryWorkspace, hidden, hiddenCounts, searching, questionRow, payload}.
 * Returns: {groupActor, recoveryBox, label}.
 */
function buildPanelGroupActor(button, group, ctx) {
    const groupActor = new St.BoxLayout({
        style_class: 'ams-panel-workspace-group',
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
        reactive: false,
    });
    groupActor._amsWorkspace = group.workspace;
    const box = new St.BoxLayout({style_class: 'ams-panel-workspace',
        y_expand: true, y_align: Clutter.ActorAlign.FILL});
    const recoveryBox = ctx.recoveryWorkspace === group.workspace
        ? new St.BoxLayout({
            style_class: 'popup-menu-content ams-panel-recovery',
            vertical: true,
        }) : null;
    if (recoveryBox && ctx.questionRow)
        recoveryBox.add_child(ctx.questionRow);
    if (recoveryBox && !ctx.hiddenCounts.has(group.workspace))
        recoveryBox.add_child(new St.Label({text: 'No hidden tasks', reactive: false}));
    addPanelGroupEntries(button, group, ctx, recoveryBox, box);
    const hiddenCount = ctx.hiddenCounts.get(group.workspace);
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
            button._togglePanelRecovery(group.workspace);
            return Clutter.EVENT_STOP;
        });
        groupActor.add_child(labelTarget);
    } else {
        groupActor.add_child(label);
    }
    groupActor.add_child(box);
    return {groupActor, recoveryBox, label};
}

/**
 * Compute the exhausted Codex accounts for the instance-number coloring.
 * Parameters: button - status button; entries - panel entries; payload -
 * scoped agent snapshot. Returns: {showCodexAccounts, exhaustedAccounts}.
 */
function panelExhaustedCodexAccounts(button, entries, payload) {
    const showCodexAccounts = payload?.codexInstanceCount > 1;
    let exhaustedAccounts = new Set();
    if (showCodexAccounts && entries.some(({agent, provider}) => (agent.kind || provider.kind) === 'codex')) {
        button._codexLimitFile ??= Gio.File.new_for_path(
            GLib.build_filenamev([GLib.get_user_state_dir(), 'agentic-cli-status', 'status.json']));
        exhaustedAccounts = exhaustedCodexAccounts(readPanelQuotaSnapshot(button._codexLimitFile), Date.now() / 1000);
    }
    return {showCodexAccounts, exhaustedAccounts};
}

/**
 * Update one existing progress bar/cell from its entry: selection and
 * minimized styling, recovery detail, provider logo, estimate/instance/
 * runtime labels and the progress pulse state.
 * Parameters: button - status button; entry - panel entry; bar - progress
 * bar actor; opts - {stale, selectedSearchKey, instanceNumbers,
 * showCodexAccounts, exhaustedAccounts, payload}.
 * Returns: undefined.
 */
function updatePanelEntryBar(button, entry, bar, opts) {
    const entryStale = entry.agent.harbor ? false : opts.stale;
    bar._amsAgent = entry.agent;
    bar._amsProvider = entry.provider;
    bar._amsInstanceCount = opts.payload?.codexInstanceCount;
    const cell = bar.get_parent();
    if (entry.key === opts.selectedSearchKey)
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
        bar._amsLogo.gicon = button._icon(icon);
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
    const instanceNumber = opts.instanceNumbers.get(entry.key);
    instance.text = String(instanceNumber ?? '');
    instance.style = opts.showCodexAccounts && kind === 'codex' && opts.exhaustedAccounts.has(instanceNumber)
        ? 'color: #ef4444;' : null;
    instance.visible = Boolean(instance.text);
    instance.opacity = estimate.opacity;
    const now = Date.now();
    const publishedAt = Date.parse(opts.payload?.updatedAt || '');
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
    bar._amsDrafting = panelAgentHasDraft(entry.agent);
    bar._amsReady = entry.agent.unread_completion === true;
    bar._amsStale = entryStale;
    bar._amsPulseAt = now;
    const draftIndicator = bar._amsDraftIndicator;
    if (draftIndicator) {
        draftIndicator._amsPulseAt = now;
        draftIndicator.visible = bar._amsDrafting;
        draftIndicator.opacity = entryStale ? 128 : 255;
        if (bar._amsDrafting)
            draftIndicator.queue_repaint();
    }
    bar.opacity = panelProgressHostOpacity(entry.agent, bar._amsPulseAt, entryStale, bar._amsReady);
    bar._amsLogo.opacity = panelLogoFlashOpacity(entry.agent, logoOpacity,
        bar._amsPulseAt, entryStale, bar._amsReady);
    bar.queue_repaint();
    if (cell.hover)
        button._syncTaskHover(cell, entry.agent, entry.provider, opts.payload?.codexInstanceCount);
}

/**
 * Resolve which workspace keeps its recovery popup anchor: cleared when no
 * hidden tasks remain, kept (and re-sorted) when its last task closed.
 * Parameters: button - status button; searching - search filter active;
 * groups - workspace groups; hiddenCounts - hidden counts per workspace.
 * Returns: the recovery workspace number or null.
 */
function resolveRecoveryWorkspace(button, searching, groups, hiddenCounts) {
    if (!searching && !button._keepEmptyRecovery && !hiddenCounts.has(button._recoveryWorkspace))
        button._recoveryWorkspace = null;
    const recoveryWorkspace = searching ? null : button._recoveryWorkspace;
    if (recoveryWorkspace != null && !groups.some(group => group.workspace === recoveryWorkspace)) {
        // Keep the workspace label as the popup's anchor after its last task closes.
        groups.push({workspace: recoveryWorkspace, entries: []});
        groups.sort((left, right) => workspaceSortValue(left.workspace) - workspaceSortValue(right.workspace));
    }
    return recoveryWorkspace;
}

/**
 * Refresh the search match list and the empty-search status label.
 * Parameters: button - status button; displayedEntries - filtered entries;
 * hidden - hidden entry-key set; searching - search filter active.
 * Returns: undefined; mutates button search state.
 */
function syncSearchMatches(button, displayedEntries, hidden, searching) {
    if (!button._searchStatus)
        return;
    button._searchMatches = groupWorkspaceEntries(displayedEntries).flatMap(group => group.entries)
        .filter(entry => !hidden.has(entry.key) && Number.isInteger(entry.agent.windowSequence));
    button._searchIndex = Math.min(button._searchIndex, button._searchMatches.length - 1);
    button._searchStatus.visible = searching && displayedEntries.length === 0;
}

/**
 * Compute the stable panel-layout identity key.
 * Parameters: recoveryWorkspace - recovery anchor workspace or null;
 * searching - search filter active; questionsKey - serialized question keys;
 * groups - workspace groups; hidden - hidden entry-key set.
 * Returns: the JSON layout key string.
 */
function panelLayoutKey(recoveryWorkspace, searching, questionsKey, groups, hidden) {
    return JSON.stringify([recoveryWorkspace, searching, questionsKey, groups.map(group => [group.workspace,
        group.entries.map(entry => [entry.key, entry.agent.windowSequence, monitorSortValue(entry.agent.monitor),
            hidden.has(entry.key)])])]);
}

/**
 * Create the panel progress strip on first use and keep it attached to the
 * button box without ever restacking the pointer target above it.
 * Parameters: button - status button. Returns: undefined.
 */
function ensurePanelProgressBox(button) {
    if (!button._panelProgress) {
        button._hiddenPanelFile = button._file?.get_parent().get_child(HIDDEN_PANEL_FILENAME);
        button._hiddenPanelTasks = readHiddenPanelTasks(button._hiddenPanelFile);
        button._panelProgress = new St.BoxLayout({style_class: 'ams-panel-progress'});
        button._panelProgress.connect('destroy', () => button._destroyPanelRecoveryPopup());
        button._panelProgressBars = new Map();
        button._panelProgressKey = '';
    }
    if (button._panelProgress.get_parent() !== button._box)
        button._box.add_child(button._panelProgress);
    else if (button._box.get_children().at(-1) !== button._panelProgress) {
        // Move inert summaries around the pointer target, never restack it.
        for (const child of button._box.get_children()) {
            if (child !== button._panelProgress)
                button._box.set_child_below_sibling(child, button._panelProgress);
        }
    }
}

/**
 * Add one group's entries to the visible box or the recovery box, inserting
 * monitor separators between monitor changes and recovery detail rows for
 * hidden tasks.
 * Parameters: button - status button; group - workspace group; ctx -
 * {hidden, searching, payload}; recoveryBox - recovery actor or null; box -
 * visible workspace box. Returns: undefined.
 */
function addPanelGroupEntries(button, group, ctx, recoveryBox, box) {
    let previousMonitor = null;
    for (const entry of group.entries) {
        const hiddenTask = ctx.hidden.has(entry.key);
        const target = hiddenTask ? recoveryBox : box;
        if (!target)
            continue;
        if (target === box) {
            const monitor = monitorSortValue(entry.agent.monitor);
            if (previousMonitor !== null && monitor !== previousMonitor)
                box.add_child(buildPanelMonitorSeparator());
            previousMonitor = monitor;
        }
        const cell = button._buildPanelEntryCell(entry, hiddenTask, ctx.searching, false);
        if (target === recoveryBox) {
            const row = new St.BoxLayout({style_class: 'ams-panel-recovery-row'});
            const detail = button._agentMenuItem(entry.agent, entry.provider, ctx.payload?.codexInstanceCount, false);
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
}

AccModelStatusButton.prototype._syncPanelPulseTimer = function () {
        print(`this=${this}`);
        this._panelPulseId = liveTimer(this._panelPulseId);
        const fresh = [...this._panelProgressBars.values()].filter(bar => !bar._amsStale);
        const animated = fresh.some(bar => bar._amsUnderway || bar._amsReady || bar._amsResetCountdown || bar._amsAsking || bar._amsDrafting) ||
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
};

    /**
     * Tick live-run clocks once a second while any click-menu badge needs it.
     *
     * The payload carries ``run_started_at``; elapsed text is computed locally
     * from that instant so the menu matches ACC's top-right timer.
     */
AccModelStatusButton.prototype._syncRunClockTimer = function () {
        this._runClockId = liveTimer(this._runClockId);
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
};

    /** Recompute elapsed clock text on every live-run badge. */
AccModelStatusButton.prototype._applyRunClocks = function () {
        for (const badge of this._runClockActors) {
            if (badge._amsAgent)
                badge.text = agentPhaseBadgeText(badge._amsAgent);
        }
};

    /**
     * Render per-harness tok/s, tok/min, and tok/hour above workspace groups.
     *
     * @param {object} payload - normalized payload with ``harnessRates``.
     */
AccModelStatusButton.prototype._renderHarnessRates = function (payload) {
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
};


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
    ensurePanelProgressBox(this);
    const entries = collectPanelEntries(payload, this._harborEntries);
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
    const hiddenCounts = hiddenWorkspaceCounts(groups, hidden);
    const recoveryWorkspace = resolveRecoveryWorkspace(this, searching, groups, hiddenCounts);
    syncSearchMatches(this, displayedEntries, hidden, searching);
    const selectedSearchKey = this._searchMatches?.[this._searchIndex]?.key;
    const questionsKey = JSON.stringify(questions.map(({key, agent}) => [key, agent.windowSequence]));
    const questionsChanged = this._panelQuestionsKey !== questionsKey;
    const key = panelLayoutKey(recoveryWorkspace, searching, questionsKey, groups, hidden);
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
        const questionRow = buildPanelQuestionRow(this, questions, searching);
        for (const [index, group] of groups.entries()) {
            if (index > 0)
                this._panelProgress.add_child(buildPanelWorkspaceSeparator());
            const {groupActor, recoveryBox, label} = buildPanelGroupActor(this, group,
                {recoveryWorkspace, hidden, hiddenCounts, searching, questionRow, payload});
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
    const {showCodexAccounts, exhaustedAccounts} = panelExhaustedCodexAccounts(this, entries, payload);
    for (const entry of entries) {
        const bar = this._panelProgressBars.get(entry.key);
        if (!bar || (this._panelLayoutDeferred && bar._amsAgent.windowSequence !== entry.agent.windowSequence))
            continue;
        updatePanelEntryBar(this, entry, bar, {stale, selectedSearchKey, instanceNumbers,
            showCodexAccounts, exhaustedAccounts, payload});
    }
    this._panelProgress.visible = groups.length > 0;
    this._syncPanelPulseTimer();
    print(undefined);
};
