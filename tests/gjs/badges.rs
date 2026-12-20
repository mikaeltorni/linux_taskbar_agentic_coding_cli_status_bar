//! Agent badges, completion acknowledgements, and rate strips.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

#[test]
/// Verify completion detection and the updated panel rendering contract.
/// Parameters: none.
/// Returns: None after assertions.
pub fn finished_agent_glows_until_its_terminal_is_focused() {



    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return;
    }
    let source =
        extension_source("acc-model-status@local");
    let js = run_finished_agent_probe(&source);
    assert_finished_agent_counts(&js);
    assert_finished_agent_source_and_css(&source);
    println!("None");
}

/// Run the gjs finished-agent glow probe and return its result map.
///
/// Parameters: source - extension JS source text.
/// Returns: the probe result value.
fn run_finished_agent_probe(source: &str) -> serde_json::Value {
    let js = run_gjs(
        &[
            extract_function(source, "unreadCompletionCount"),
            extract_function(source, "workspaceAttentionCounts"),
        ],
        r#"
const states = new Map();
const agent = {session_id: 'session-1', phase: 'RUNNING', focused: false,
    workspace: 3, current_workspace: false,
    last_activity_at: '2026-09-27T10:00:00Z',
    last_worked_at: '2026-09-27T10:00:00Z'};
const payload = {providers: [{agents: [agent]}]};
const count = () => unreadCompletionCount(payload, states);
const running = count();
agent.phase = 'DONE';
const finished = count();
const marked = workspaceAttentionCounts(payload).map(entry => entry.label);
const repeated = count();
agent.focused = true;
const opened = count();
const cleared = workspaceAttentionCounts(payload).map(entry => entry.label);
agent.focused = false;
const stillRead = count();
agent.last_activity_at = '2026-09-27T10:01:00Z';
const afterActivity = count();
const afterReload = unreadCompletionCount({providers: [{agents: [agent]}]},
    new Map(JSON.parse(JSON.stringify([...states]))));
agent.last_worked_at = '2026-09-27T10:03:00Z';
const missedRunning = count();
agent.focused = true;
count();
agent.focused = false;
agent.phase = 'RUNNING';
count();
agent.phase = 'DONE';
agent.last_worked_at = '2026-09-27T10:05:00Z';
agent.last_activity_at = '2026-09-27T10:05:00Z';
const nextTurn = count();
agent.focused = true;
const nextTurnOpened = count();
agent.phase = 'RUNNING';
count();
agent.phase = 'DONE';
const finishedWhileFocused = count();
agent.focused = false;
const remainsRead = count();
print(JSON.stringify({running, finished, marked, repeated, opened, cleared,
    stillRead, afterActivity, afterReload, missedRunning,
    nextTurn, nextTurnOpened, finishedWhileFocused, remainsRead}));
"#,
    );
    js
}

/// Assert the unread/completion counts from the probe result.
///
/// Parameters: js - probe result value.
/// Returns: none.
fn assert_finished_agent_counts(js: &serde_json::Value) {
    assert_eq!(js["running"], 0);
    assert_eq!(js["finished"], 1);
    assert_eq!(js["marked"][0], "W3:1");
    assert_eq!(js["repeated"], 1);
    assert_eq!(js["opened"], 0);
    assert_eq!(js["cleared"].as_array().unwrap().len(), 0);
    assert_eq!(js["stillRead"], 0);
    assert_eq!(js["afterActivity"], 0);
    assert_eq!(js["afterReload"], 0);
    assert_eq!(js["missedRunning"], 1);
    assert_eq!(js["nextTurn"], 1);
    assert_eq!(js["nextTurnOpened"], 0);
    assert_eq!(js["finishedWhileFocused"], 0);
    assert_eq!(js["remainsRead"], 0);
}

/// Assert the extension source and stylesheet carry no unread glow styling.
///
/// Parameters: source - extension JS source text.
/// Returns: none.
fn assert_finished_agent_source_and_css(source: &str) {
    let css =
        fs::read_to_string(repo_root().join("acc-model-status@local/stylesheet.css")).unwrap();
    assert!(source.contains("'notify::focus-window'"));
    assert!(source.contains("focused: match.focused"));
    assert!(!source.contains("ams-unread-glow"));
    assert!(!css.contains(".ams-unread-glow {"));
    assert!(!css.contains(".ams-unread-flow-0 {"));
}








#[test]
pub fn confirmed_completions_do_not_rearm_after_redraw_or_state_loss() {

    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source =
        extension_source("acc-model-status@local");
    let js = run_confirmed_completion_probe(&source);
    assert_confirmed_completion_counts(&js);
    println!("None");
}

/// Run the gjs confirmed-completion probe and return its result map.
///
/// Parameters: source - extension JS source text.
/// Returns: the probe result value.
fn run_confirmed_completion_probe(source: &str) -> serde_json::Value {
    let js = run_gjs(
        &[extract_function(source, "unreadCompletionCount")],
        r#"
const now = Date.parse('2026-09-29T12:00:00Z');
const old = '2026-09-25T10:00:00Z';
const recent = '2026-09-29T11:59:55Z';
const agent = {session_id: 'session-1', phase: 'DONE', focused: false,
    last_worked_at: old, ready_completed_at: ''};
const payload = {providers: [{agents: [agent]}]};
let states = new Map([['session-1', {phase: 'DONE', unread: true, completedAt: old}]]);
const count = () => unreadCompletionCount(payload, states, now);
const unconfirmed = count();
agent.ready_completed_at = old;
const historical = count();
states = new Map();
const lostStateOld = count();
agent.ready_completed_at = recent;
const fresh = count();
const repeated = count();
states = new Map(JSON.parse(JSON.stringify([...states])));
const reloadUnread = unreadCompletionCount(payload, states, now + 300000);
agent.focused = true;
const opened = count();
agent.focused = false;
agent.phase = 'RUNNING';
agent.ready_completed_at = '';
count();
states = new Map(JSON.parse(JSON.stringify([...states])));
agent.phase = 'DONE';
agent.ready_completed_at = recent;
agent.last_worked_at = '2026-09-29T12:00:00Z';
const redraw = count();
agent.last_worked_at = '2026-09-29T12:01:00Z';
const changedHistory = count();
agent.ready_completed_at = old;
const olderPayload = count();
agent.ready_completed_at = recent;
const restoredPayload = count();
agent.ready_completed_at = '2026-09-29T12:00:00Z';
const newCompletion = count();
agent.focused = true;
count();
agent.ready_completed_at = '2026-09-29T12:00:01Z';
const finishedFocused = count();
agent.focused = false;
const noReplay = count();
agent.ready_completed_at = 'invalid';
const invalid = count();
agent.ready_completed_at = '2026-09-30T12:00:00Z';
states = new Map();
const future = count();
print(JSON.stringify({unconfirmed, historical, lostStateOld, fresh, repeated,
    reloadUnread, opened, redraw, changedHistory, olderPayload, restoredPayload, newCompletion,
    finishedFocused, noReplay, invalid, future}));
"#,
    );
    js
}

/// Assert the rearm counts per probe field.
///
/// Parameters: js - probe result value.
/// Returns: none.
fn assert_confirmed_completion_counts(js: &serde_json::Value) {
    for field in [
        "unconfirmed",
        "historical",
        "lostStateOld",
        "opened",
        "redraw",
        "changedHistory",
        "olderPayload",
        "restoredPayload",
        "finishedFocused",
        "noReplay",
        "invalid",
        "future",
    ] {
        assert_eq!(js[field], 0, "{field}");
    }
    for field in ["fresh", "repeated", "reloadUnread", "newCompletion"] {
        assert_eq!(js[field], 1, "{field}");
    }
}


#[test]
pub fn unread_completion_acknowledgement_survives_shell_reload() {
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source =
        extension_source("acc-model-status@local");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model-status-unread.json");
    let path_json = serde_json::to_string(&path.to_string_lossy().to_string()).unwrap();
    let probe = format!(
        r#"
const file = Gio.File.new_for_path({path_json});
const states = new Map([['session-1', {{phase: 'DONE', unread: false,
    completionAt: '2026-09-27T10:00:00Z'}}]]);
saveUnreadStates(file, states);
const loaded = readUnreadStates(file);
const mode = file.query_info('unix::mode', Gio.FileQueryInfoFlags.NONE, null)
    .get_attribute_uint32('unix::mode') & 0o777;
GLib.file_set_contents(file.get_path(), '{{');
const corrupt = readUnreadStates(file);
print(JSON.stringify({{loaded: [...loaded], corrupt: [...corrupt], mode}}));
"#
    );
    let js = run_gjs(
        &[
            "const Gio = imports.gi.Gio; const GLib = imports.gi.GLib;".into(),
            extract_function(&source, "saveUnreadStates"),
            extract_function(&source, "readUnreadStates"),
        ],
        &probe,
    );
    assert_eq!(js["loaded"][0][0], "session-1");
    assert_eq!(js["loaded"][0][1]["unread"], false);
    assert_eq!(js["corrupt"].as_array().unwrap().len(), 0);
    assert_eq!(js["mode"], 0o600);
}

#[test]
pub fn live_agent_badge_is_elapsed_clock_not_running() {
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = vec![
        extract_const_block(&source, "PHASE_COLORS"),
        extract_function(&source, "phaseColor"),
        extract_function(&source, "formatRunTimer"),
        extract_function(&source, "modelCapacityElapsed"),
        extract_function(&source, "taskMarkedDone"),
        extract_function(&source, "displayedPhase"),
        extract_function(&source, "agentPhaseBadgeText"),
        extract_function(&source, "agentPhaseBadgeColor"),
    ];
    let now_ms: i64 = 1_724_000_000_000;
    let started_ms = now_ms - (12 * 60 + 34) * 1000;
    let probe = format!(
        r#"
const live = {{
    phase: 'RUNNING',
    run_active: true,
    run_started_at: new Date({started_ms}).toISOString(),
}};
const goal = {{...live, goal_active: true}};
const pausedGoal = {{...live, goal_active: false}};
const done = {{
    phase: 'DONE',
    run_active: false,
    run_started_at: new Date({started_ms}).toISOString(),
}};
const attn = {{phase: 'ATTN'}};
const queued = {{phase: 'STOPPED', queued_reset_at: new Date({now_ms} + 82_000).toISOString()}};
print(JSON.stringify({{
    live_text: agentPhaseBadgeText(live, {now_ms}),
    live_color: agentPhaseBadgeColor(live),
    goal_color: agentPhaseBadgeColor(goal),
    paused_goal_color: agentPhaseBadgeColor(pausedGoal),
    done_text: agentPhaseBadgeText(done, {now_ms}),
    done_color: agentPhaseBadgeColor(done),
    attn_text: agentPhaseBadgeText(attn, {now_ms}),
    queued_text: agentPhaseBadgeText(queued, {now_ms}),
    queued_color: agentPhaseBadgeColor(queued, {now_ms}),
    clock: formatRunTimer(754),
    hour_clock: formatRunTimer(7509),
}}));
"#
    );
    let js = run_gjs(&snippets, &probe);
    assert_eq!(js["clock"], "12:34");
    assert_eq!(js["hour_clock"], "2:05:09");
    assert_eq!(js["live_text"], "12:34");
    assert_eq!(js["live_color"], "#e6c200");
    assert_eq!(js["goal_color"], "#a855f7");
    assert_eq!(js["paused_goal_color"], "#e6c200");
    assert_ne!(js["live_text"], "RUNNING");
    assert_eq!(js["done_text"], "DONE");
    assert_eq!(js["done_color"], "#22c55e");
    assert_eq!(js["attn_text"], "ATTN");
    assert_eq!(js["queued_text"], "-1:22");
    assert_eq!(js["queued_color"], "#b5d747");
    assert!(source.contains("agentPhaseBadgeText(agent)"));
    assert!(source.contains("agentPhaseBadgeColor(agent)"));
}

#[test]
pub fn harness_rate_strip_formats_counts_and_na() {

    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = harness_rate_snippets(&source);
    let js = run_harness_rate_probe(&snippets);
    assert_harness_rate_results(&js, &source);
    println!("None");
}

/// Collect the JS snippets for the harness rate strip probe.
///
/// Parameters: source - extension JS source text.
/// Returns: the snippet list to feed the probe.
fn harness_rate_snippets(source: &str) -> Vec<String> {
    let snippets = vec![
        extract_function(source, "formatCompactTokens"),
        extract_function(source, "formatHarnessRateText"),
        extract_function(source, "harnessHasMinuteActivity"),
        extract_function(source, "harnessRateLines"),
        extract_function(source, "formatUnifiedPanelRateText"),
        extract_function(source, "unifiedPanelRateTotals"),
        extract_function(source, "combinedRateSamples"),
        extract_function(source, "panelHarnessRateRows"),
    ];
    snippets
}

/// Run the gjs harness rate strip probe and return its result map.
///
/// Parameters: snippets - JS snippets to evaluate.
/// Returns: the probe result value.
fn run_harness_rate_probe(snippets: &[String]) -> serde_json::Value {
    let js = run_gjs(
        snippets,
        r#"
print(JSON.stringify({
    na: formatHarnessRateText({kind: 'grok', label: 'Grok', tokens_per_second: null}),
    compact: {
        small: formatCompactTokens(12),
        fractional_k: formatCompactTokens(1500),
        k: formatCompactTokens(130681),
        m: formatCompactTokens(6758015),
    },
    huge: formatHarnessRateText({
        label: 'Codex',
        tokens_per_second: 130681,
        tokens_per_minute: 945695,
        tokens_per_hour: 6758015,
    }),
    counts: formatHarnessRateText({
        label: 'Codex',
        tokens_per_second: 12,
        tokens_per_minute: 80,
        tokens_per_hour: 900,
    }),
    active: harnessHasMinuteActivity({tokens_per_second: 0, tokens_per_minute: 10}),
    idle: harnessHasMinuteActivity({tokens_per_second: 0, tokens_per_minute: 0, tokens_per_hour: 50}),
    missing: harnessHasMinuteActivity({tokens_per_second: null}),
    unifiedLive: formatUnifiedPanelRateText([
        {tokens_per_second: 12, tokens_per_minute: 80},
        {tokens_per_second: 3, tokens_per_minute: 20},
    ]),
    unifiedMinute: formatUnifiedPanelRateText([{tokens_per_second: 0, tokens_per_minute: 10}]),
    unifiedIdle: formatUnifiedPanelRateText([
        {tokens_per_second: 0, tokens_per_minute: 0},
        {tokens_per_second: null, tokens_per_minute: null},
    ]),
    totals: unifiedPanelRateTotals([
        {tokens_per_second: 12.5, tokens_per_minute: 80},
        {tokens_per_second: null, tokens_per_minute: 20},
    ]),
    combined: combinedRateSamples(new Map([
        ['api', [{t: 1, rate: 10}, {t: 2, rate: 5}]],
        ['codex', [{t: 2, rate: 7}, {t: 3, rate: 1}]],
    ]), [{kind: 'api'}, {kind: 'codex'}]),
    lines: harnessRateLines({harnessRates: [
        {label: 'Claude', tokens_per_second: 0, tokens_per_minute: 10, tokens_per_hour: 10},
        {label: 'Grok', tokens_per_second: null},
        {label: 'Qwen', tokens_per_second: 0, tokens_per_minute: 0, tokens_per_hour: 50},
        {label: 'Codex', tokens_per_second: 12, tokens_per_minute: 80, tokens_per_hour: 900},
    ]}),
    panelRows: panelHarnessRateRows({harnessRates: [
        {kind: 'claude', tokens_per_second: 0, tokens_per_minute: 10},
        {kind: 'grok', tokens_per_second: null},
        {kind: 'codex', tokens_per_second: 12, tokens_per_minute: 80},
    ]}).map(row => row.kind),
}));
"#,
    );
    js
}

/// Assert the formatted rate strip values from the probe result.
///
/// Parameters: js - probe result value; source - extension JS source text.
/// Returns: none.
fn assert_harness_rate_results(js: &serde_json::Value, source: &str) {
    assert_eq!(js["na"], "Grok n/a");
    assert_eq!(js["compact"]["small"], "12");
    assert_eq!(js["compact"]["fractional_k"], "2k");
    assert_eq!(js["compact"]["k"], "131k");
    assert_eq!(js["compact"]["m"], "6.8M");
    assert_eq!(js["huge"], "Codex 131k/s  946k/min  6.8M/h");
    assert_eq!(js["counts"], "Codex 12/s  80/min  900/h");
    assert_eq!(js["active"], true);
    assert_eq!(js["idle"], false);
    assert_eq!(js["missing"], false);
    assert_eq!(js["unifiedLive"], "15/s", "panel chip sums tok/s across harnesses (12+3)");
    assert_eq!(js["unifiedMinute"], "1/s", "minute fallback uses the summed tok/min");
    assert_eq!(js["unifiedIdle"], "", "no chip when every harness is idle");
    assert_eq!(js["totals"], serde_json::json!({"perSecond": 12.5, "perMinute": 100}));
    assert_eq!(js["combined"], serde_json::json!([
        {"t": 1, "rate": 10},
        {"t": 2, "rate": 12},
        {"t": 3, "rate": 1},
    ]), "per-harness samples merge into one time-sorted series");
    let lines = js["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "Claude 0/s  10/min  10/h");
    assert_eq!(lines[1], "Codex 12/s  80/min  900/h");
    let kinds: Vec<_> = js["panelRows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["claude", "codex"]);
    let rate_pos = source.find("this._renderHarnessRates(payload)").unwrap();
    let workspace_pos = source
        .find("groupWorkspaceEntries(workspaceEntries)")
        .unwrap();
    assert!(
        rate_pos < workspace_pos,
        "harness rates must render above workspaces"
    );
    assert!(source.contains("ams-harness-rates"));
    assert!(source.contains("this._renderPanelHarnessRates(payload"));
    assert!(source.contains("style_class: 'ams-rate'"));
    assert!(source.contains("Workspace ${workspace}"));
}


pub fn code_only(text: &str) -> String {
    let no_block = regex::Regex::new(r"(?s)/\*.*?\*/")
        .unwrap()
        .replace_all(text, "");
    regex::Regex::new(r"(?m)^\s*//.*$")
        .unwrap()
        .replace_all(&no_block, "")
        .into_owned()
}
