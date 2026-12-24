/* acc_windows.js - Live-window scoping, display ordering, workspace grouping and the agent search filter.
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
import {ATTENTION_PHASES, RUNNING_PHASES} from './acc_constants.js';
import {print} from './acc_trace.js';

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
/**
 * Collect every (provider, agent) candidate pair of the payload.
 * Parameters: payload - normalized ACC document.
 * Returns: flat candidate list.
 */
function scopeWindowCandidates(payload) {
    const candidates = [];
    for (const provider of payload.providers) {
        const agents = Array.isArray(provider.agents) ? provider.agents : [];
        for (const agent of agents)
            candidates.push({provider, agent});
    }
    return candidates;
}

/**
 * Match startup windows by the exact identity supplied by ACC at launch.
 * Parameters: candidates - candidate pairs; windows - live Shell windows;
 * selected - agent-to-window map being built; reservedWindows - windows
 * already reserved. Returns: undefined; mutates selected/reservedWindows.
 */
function selectStartupWindowMatches(candidates, windows, selected, reservedWindows) {
    for (const window of windows) {
        if (!window.startupSessionId)
            continue;
        reservedWindows.add(window);
        const agent = candidates.find(candidate => candidate.agent.session_id === window.startupSessionId)?.agent;
        if (agent && !selected.has(agent))
            selected.set(agent, window);
    }
}

/**
 * Reserve renamed windows before title matches: title notifications and the
 * tracker snapshot can arrive in either order.
 * Parameters: candidates - candidate pairs; windows - live Shell windows;
 * renames - pending session-to-window associations; selected - agent-to-window
 * map; reservedWindows - reserved windows. Returns: undefined; mutates all maps.
 */
function selectRenameMatches(candidates, windows, renames, selected, reservedWindows) {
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
}

/**
 * Resolve indexed windows first so equal titles cannot swap sessions as
 * windows are restacked; the title must still fit to reject a stale XID.
 * Parameters: candidates - candidate pairs; windows - live Shell windows;
 * outline - published window index with exact X11 identities; selected -
 * agent-to-window map; reservedWindows - reserved windows.
 * Returns: undefined; mutates selected/reservedWindows.
 */
function selectOutlineMatches(candidates, windows, outline, selected, reservedWindows) {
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
}

/**
 * Assign each remaining window to the best-scoring unmatched candidate.
 * Parameters: candidates - candidate pairs; windows - live Shell windows;
 * selected - agent-to-window map; reservedWindows - reserved windows.
 * Returns: undefined; mutates selected.
 */
function selectBestTitleMatches(candidates, windows, selected, reservedWindows) {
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
}

/**
 * Rebuild provider rows from the selected agent-to-window matches.
 * Parameters: payload - normalized ACC document; selected - agent-to-window
 * map. Returns: providers with live/running counts plus the totals.
 */
function scopedProviderRows(payload, selected) {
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
    return {providers, totalLive, totalRunning};
}

function scopePayloadToWindows(payload, windows, renames, outline = new Map()) {
    print(`payload=${payload} windows=${windows} renames=${renames} outline=${outline}`);
    const candidates = scopeWindowCandidates(payload);
    const selected = new Map();
    const reservedWindows = new Set();
    selectStartupWindowMatches(candidates, windows, selected, reservedWindows);
    // Window title notifications can precede the matching tracker snapshot, or
    // vice versa. Reserve the same open window before trying title matches.
    selectRenameMatches(candidates, windows, renames, selected, reservedWindows);
    selectOutlineMatches(candidates, windows, outline, selected, reservedWindows);
    selectBestTitleMatches(candidates, windows, selected, reservedWindows);
    const {providers, totalLive, totalRunning} = scopedProviderRows(payload, selected);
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



export {scopeWindowCandidates, selectStartupWindowMatches, selectRenameMatches, selectOutlineMatches, selectBestTitleMatches, scopedProviderRows, ageSeconds, normalizedIdentity, agentWindowMatchScore, monitorSortValue, workspaceSortValue, readWindowDisplayIds, readPermanentWindowIds, windowDisplaySortValue, windowDisplayIndexEntry, withWindowDisplayIds, withPermanentWindowIds, compareWorkspaceEntries, groupWorkspaceEntries, agentSearchHaystack, parseAgentSearchQuery, filterAgentEntriesForQuery, scopePayloadToWindows, unreadCompletionCount, workspaceAttentionCounts};
