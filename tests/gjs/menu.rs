//! Model-status menu rows, search, and identity tests.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

/// Check retained workspace and monitor ordering.
/// Parameters: none.
/// Returns: None after successful assertions.
#[test]
pub fn model_status_entries_sort_workspaces_and_monitor_rows() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = vec![
        extract_function(&source, "monitorSortValue"),
        extract_function(&source, "workspaceSortValue"),
        extract_function(&source, "windowDisplaySortValue"),
        extract_function(&source, "compareWorkspaceEntries"),
        extract_function(&source, "groupWorkspaceEntries"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const emit = print; print = value => {};
const entries = [
  {provider: {label: 'Codex'}, agent: {title: 'monitor 2 workspace 1', monitor: 1, workspace: 1}},
  {provider: {label: 'Claude'}, agent: {title: 'monitor 1 workspace 2', monitor: 0, workspace: 2}},
  {provider: {label: 'Codex'}, agent: {title: 'monitor 1 workspace 1', monitor: 0, workspace: 1}},
  {provider: {label: 'Codex'}, agent: {title: 'monitor 3 workspace 2', monitor: 2, workspace: 2}},
  {provider: {label: 'Codex'}, agent: {title: 'monitor 2 workspace 3', monitor: 1, workspace: 3}},
  {provider: {label: 'Codex'}, agent: {title: 'monitor 1 workspace 4', monitor: 0, workspace: 4}},
  {provider: {label: 'Codex'}, agent: {title: 'unknown monitor', monitor: -1, workspace: 1}},
];
const groups = groupWorkspaceEntries(entries);
emit(JSON.stringify({
  workspaces: groups.map(group => group.workspace),
  titles: groups.map(group => group.entries.map(entry => entry.agent.title)),
}));
"#,
    );
    assert_eq!(js["workspaces"], serde_json::json!([1, 2, 3, 4]));
    assert_eq!(
        js["titles"],
        serde_json::json!([
            [
                "monitor 1 workspace 1",
                "monitor 2 workspace 1",
                "unknown monitor"
            ],
            ["monitor 1 workspace 2", "monitor 3 workspace 2"],
            ["monitor 2 workspace 3"],
            ["monitor 1 workspace 4"]
        ])
    );
    println!("None");
}

#[test]
pub fn model_status_menu_shortcut_binding_is_reserved_and_restored() {
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = vec![
        extract_constant(&source, "AGENT_STATUS_MENU_ACCELERATORS"),
        extract_function(&source, "agentStatusMenuShortcutBindings"),
        extract_function(&source, "withoutAgentStatusMenuShortcuts"),
        extract_function(&source, "restoreAgentStatusMenuShortcuts"),
        extract_function(&source, "readMenuShortcutBackup"),
        extract_function(&source, "saveMenuShortcutBackup"),
        extract_function(&source, "deleteMenuShortcutBackup"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const original = ['<Alt>Above_Tab', '<Alt>F2', '<Alt>section', '<Alt>grave'];
const reserved = agentStatusMenuShortcutBindings(original);
const cleared = withoutAgentStatusMenuShortcuts(original);
const restored = restoreAgentStatusMenuShortcuts([...cleared, '<Super>F12'], reserved);
const {Gio, GLib} = imports.gi;
const parent = GLib.build_filenamev([GLib.get_tmp_dir(), `acc-menu-shortcut-${GLib.get_monotonic_time()}`]);
const file = Gio.File.new_for_path(GLib.build_filenamev([parent, 'backup.json']));
const backupSaved = saveMenuShortcutBackup(file, reserved);
const backupRead = readMenuShortcutBackup(file);
deleteMenuShortcutBackup(file);
const backupDeleted = !file.query_exists(null);
GLib.rmdir(parent);
print(JSON.stringify({reserved, cleared, restored, backupSaved, backupRead, backupDeleted}));
"#,
    );
    assert_eq!(
        js["reserved"],
        serde_json::json!(["<Alt>Above_Tab", "<Alt>section", "<Alt>grave"])
    );
    assert_eq!(js["cleared"], serde_json::json!(["<Alt>F2"]));
    assert_eq!(
        js["restored"],
        serde_json::json!([
            "<Alt>F2",
            "<Super>F12",
            "<Alt>Above_Tab",
            "<Alt>section",
            "<Alt>grave"
        ])
    );
    assert_eq!(js["backupSaved"], true);
    assert_eq!(js["backupRead"], js["reserved"]);
    assert_eq!(js["backupDeleted"], true);
}

/// Verify search parsing and matches through the taskbar query helpers.
/// Parameters: none.
/// Returns: None after title, provider, identity and term matching assertions.
#[test]
pub fn model_status_agent_search_filter_matches_title_provider_and_identity() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = vec![
        extract_function(&source, "agentSearchHaystack"),
        extract_function(&source, "parseAgentSearchQuery"),
        extract_function(&source, "filterAgentEntriesForQuery"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const emit = print; print = value => {};
const entries = [
  {provider: {kind: 'codex', label: 'Codex'}, agent: {title: 'Fix login bug', session_id: 'abc-1', tmux_name: 'acc-a', workspace: 2, kind: 'codex'}},
  {provider: {kind: 'claude_code', label: 'Claude Code'}, agent: {title: 'Refactor parser', project_tag: 'webapp', session_id: 'def-2', workspace: 1, kind: 'claude_code'}},
  {provider: {kind: 'grok', label: 'Grok CLI'}, agent: {title: 'Investigate crash', session_id: 'ghi-3', workspace: 3, kind: 'grok'}},
];
const search = query => filterAgentEntriesForQuery(entries, parseAgentSearchQuery(query));
const all = search('');
const blank = search('   ');
const byTitle = search('fix');
const byProvider = search('CODEX');
const bySession = search('def-2');
const multi = search('codex fix');
const multiNone = search('codex crash');
const byWorkspace = search('w3');
const none = search('nonexistent');
const haystack = agentSearchHaystack(entries[1]);
emit(JSON.stringify({
  all: all.length, blank: blank.length,
  byTitle: byTitle.map(e => e.agent.session_id),
  byProvider: byProvider.map(e => e.agent.session_id),
  bySession: bySession.map(e => e.agent.session_id),
  multi: multi.map(e => e.agent.session_id),
  multiNone: multiNone.length,
  byWorkspace: byWorkspace.map(e => e.agent.session_id),
  none: none.length,
  haystackIncludesProject: haystack.includes('webapp'),
}));
"#,
    );
    assert_eq!(js["all"], 3);
    assert_eq!(js["blank"], 3);
    assert_eq!(js["byTitle"], serde_json::json!(["abc-1"]));
    assert_eq!(js["byProvider"], serde_json::json!(["abc-1"]));
    assert_eq!(js["bySession"], serde_json::json!(["def-2"]));
    assert_eq!(js["multi"], serde_json::json!(["abc-1"]));
    assert_eq!(js["multiNone"], 0);
    assert_eq!(js["byWorkspace"], serde_json::json!(["ghi-3"]));
    assert_eq!(js["none"], 0);
    assert_eq!(js["haystackIncludesProject"], true);
    println!("None");
}

/// Verify the search haystack carries the CLI window's corner badge and permanent ID.
/// Parameters: none.
/// Returns: None after corner-badge and permanent-ID token matching assertions.
#[test]
pub fn model_status_agent_search_matches_corner_window_id() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = vec![
        extract_function(&source, "agentSearchHaystack"),
        extract_function(&source, "parseAgentSearchQuery"),
        extract_function(&source, "filterAgentEntriesForQuery"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const emit = print; print = value => {};
const entries = [
  {provider: {kind: 'codex', label: 'Codex'}, agent: {title: 'Fix login bug', session_id: 'abc-1', tmux_name: 'acc-a', workspace: 2, kind: 'codex', window_display_id: 7, window_permanent_id: 376}},
  {provider: {kind: 'claude_code', label: 'Claude Code'}, agent: {title: 'Refactor parser', project_tag: 'webapp', session_id: 'def-2', workspace: 1, kind: 'claude_code', window_display_id: 4, window_permanent_id: 42}},
  {provider: {kind: 'grok', label: 'Grok CLI'}, agent: {title: 'Investigate crash', session_id: 'ghi-3', workspace: 3, kind: 'grok'}},
];
const search = query => filterAgentEntriesForQuery(entries, parseAgentSearchQuery(query));
const byCornerToken = search('#7');
const byCornerDigit = search('7');
const byWorkspaceAndCorner = search('w2 #7');
const byWrongWorkspaceCorner = search('w1 #7');
const byMissingCorner = search('#9');
const byPermanentId = search('376');
const byOtherPermanentId = search('42');
const byMissingPermanentId = search('999');
const haystack = agentSearchHaystack(entries[0]);
const noIdHaystack = agentSearchHaystack(entries[2]);
emit(JSON.stringify({
  byCornerToken: byCornerToken.map(e => e.agent.session_id),
  byCornerDigit: byCornerDigit.map(e => e.agent.session_id),
  byWorkspaceAndCorner: byWorkspaceAndCorner.map(e => e.agent.session_id),
  byWrongWorkspaceCorner: byWrongWorkspaceCorner.length,
  byMissingCorner: byMissingCorner.length,
  byPermanentId: byPermanentId.map(e => e.agent.session_id),
  byOtherPermanentId: byOtherPermanentId.map(e => e.agent.session_id),
  byMissingPermanentId: byMissingPermanentId.length,
  haystackIncludesCorner: haystack.includes('#7'),
  haystackIncludesPermanent: haystack.includes('376'),
  noIdHaystackOmitsCorner: !noIdHaystack.includes('#'),
  noIdHaystackOmitsPermanent: !noIdHaystack.includes('376'),
}));
"#,
    );
    assert_eq!(js["byCornerToken"], serde_json::json!(["abc-1"]));
    assert_eq!(js["byCornerDigit"], serde_json::json!(["abc-1"]));
    assert_eq!(js["byWorkspaceAndCorner"], serde_json::json!(["abc-1"]));
    assert_eq!(js["byWrongWorkspaceCorner"], 0);
    assert_eq!(js["byMissingCorner"], 0);
    assert_eq!(js["byPermanentId"], serde_json::json!(["abc-1"]));
    assert_eq!(js["byOtherPermanentId"], serde_json::json!(["def-2"]));
    assert_eq!(js["byMissingPermanentId"], 0);
    assert_eq!(js["haystackIncludesCorner"], true);
    assert_eq!(js["haystackIncludesPermanent"], true);
    assert_eq!(js["noIdHaystackOmitsCorner"], true);
    assert_eq!(js["noIdHaystackOmitsPermanent"], true);
    println!("None");
}

/// Verify the permanent CLI window ID reader and joiner accept only valid ledger rows.
/// Parameters: none.
/// Returns: None after permanent-ID parsing, joining and rejection assertions.
#[test]
pub fn taskbar_permanent_window_ids_join_rows_by_identity() {
    println!("parameters=none");
    assert!(
        gjs_available(),
        "gjs is required for taskbar permanent window id checks"
    );
    let source =
        extension_source("acc-model-status@local");
    let names = [
        "readPermanentWindowIds",
        "windowDisplayIndexEntry",
        "withPermanentWindowIds",
    ];
    let snippets: Vec<String> = names
        .iter()
        .map(|name| extract_function(&source, name))
        .collect();
    let result = run_gjs(
        &snippets,
        r#"
const emit = print; print = value => {};
const TextDecoder = class {
 /** Decode headless file content. Parameters: value - saved JSON text. Returns: the same text. */
 decode(value) {print(`value=${value}`); print(value); return value;}
};
const file = {load_contents: () => [true, JSON.stringify({windows: [
 {note_id: 'note-376', instance_id: 'note-376', display_id: 376, desktop: 4},
 {note_id: 'note-b', instance_id: 'inst-b', display_id: '42', desktop: 0},
 {note_id: 'zero', display_id: 0, desktop: 1},
 {note_id: 'negative', display_id: -3, desktop: 1},
 {note_id: 'fraction', display_id: 1.5, desktop: 1},
 {note_id: 'text', display_id: 'abc', desktop: 1},
 {display_id: 9},
]})]};
const ids = readPermanentWindowIds(file);
if (ids.size !== 3) throw Error('unexpected map size: ' + ids.size);
if (ids.get('note-376')?.id !== 376 || ids.get('note-376')?.desktop !== 4)
    throw Error('note identity not mapped');
if (ids.get('inst-b')?.id !== 42) throw Error('instance identity not mapped');
const payload = {providers: [{agents: [
 {note_id: 'note-376', workspace: 5, session_id: 's-376'},
 {session_id: 'inst-b', workspace: 1, title: 'by instance id'},
 {note_id: 'note-376', workspace: 2, title: 'stale desktop'},
 {note_id: 'unknown', workspace: 5},
]}]};
const joined = withPermanentWindowIds(payload, ids);
const ids2 = joined.providers[0].agents.map(agent => agent.window_permanent_id);
if (JSON.stringify(ids2) !== '[376,42,null,null]') throw Error('wrong join: ' + JSON.stringify(ids2));
if ('window_permanent_id' in payload.providers[0].agents[0]) throw Error('input mutated');
for (const input of ['{', '{}', '{"windows":null}']) {
 if (readPermanentWindowIds({load_contents: () => [true, input]}).size) throw Error('invalid file accepted');
}
if (readPermanentWindowIds({load_contents: () => {throw Error('missing');}}).size) throw Error('missing file accepted');
emit(JSON.stringify({passed: true}));
"#,
    );
    assert_eq!(result["passed"], true);
    let refresh = extract_method(&source, "_refresh");
    assert!(refresh.contains("get_child('cli_window_ids.json')"));
    println!("None");
}

#[test]
pub fn model_status_omits_session_worktree_mark() {
    let source =
        extension_source("acc-model-status@local");
    assert!(
        !source.contains("worktree_mark"),
        "agent status taskbar must not render the session worktree mark"
    );
    assert!(
        !source.contains("agentWorktreeMark"),
        "agent status taskbar must not format ·N"
    );
    assert!(
        !source.contains("providerCountText"),
        "panel count must stay the running-agent integer"
    );
}

/// Verify the extension package and live window activation contract.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn model_status_extension_contract() {
    println!("parameters=none");
    let root = repo_root();
    let ext = root.join("acc-model-status@local");
    let js = extension_source("acc-model-status@local");
    let code = code_only(&js);
    assert!(code.contains("model_status_bar.json"));
    assert!(code.contains("ACC_TRACKER_STATE_DIR"));
    for forbidden in ["GLib.spawn", "Soup", "subprocess"] {
        assert!(!code.contains(forbidden), "{forbidden}");
    }
    assert!(code.contains("Gio.Subprocess.new"));
    assert!(code.contains("this._focusAgent(sequence)"));
    assert!(code.contains("Main.activateWindow(window)"));
    let metadata: Value =
        serde_json::from_str(&fs::read_to_string(ext.join("metadata.json")).unwrap()).unwrap();
    assert_eq!(metadata["uuid"], "acc-model-status@local");
    let install = fs::read_to_string(root.join("install.sh")).unwrap();
    assert!(install.contains("MODEL_STATUS_UUID=\"acc-model-status@local\""));
    let setup = lib_sources();
    assert!(setup.contains("ACS_MODEL_STATUS_FILES"));
    let components = fs::read_to_string(root.join("installer").join("components.sh")).unwrap();
    assert!(components.contains("model_status_bar|"));
    assert!(components.contains("|off|acs_install_model_status_bar"));
    println!("None");
}

#[test]
pub fn model_status_codex_instance_label_matches_taskbar_identity_colors() {
    let model =
        extension_source("acc-model-status@local");
    let taskbar =
        extension_source("agentic-cli-status@local");
    for name in ["INSTANCE_TAG_FIRST_RGB", "INSTANCE_TAG_LAST_RGB"] {
        assert_eq!(
            extract_constant(&model, name),
            extract_constant(&taskbar, name)
        );
    }
    let label = extract_function(&model, "codexInstanceLabel");
    let color = extract_function(&model, "instanceTagColor");
    let result = run_gjs(&[
        extract_constant(&model, "INSTANCE_TAG_FIRST_RGB"),
        extract_constant(&model, "INSTANCE_TAG_LAST_RGB"),
        color,
        label,
    ], "print(JSON.stringify([codexInstanceLabel({kind: 'codex', codex_instance: 1}, 3), codexInstanceLabel({kind: 'codex', codex_instance: 2}, 3), codexInstanceLabel({kind: 'codex', codex_instance: 3}, 3), codexInstanceLabel({kind: 'grok'}, 3), codexInstanceLabel({kind: 'claude', codex_instance: 1}, 3), codexInstanceLabel({kind: 'qwen'}, 3), codexInstanceLabel({kind: 'openrouter'}, 3), codexInstanceLabel({kind: 'nvidia'}, 3), codexInstanceLabel({kind: 'opencode'}, 3), codexInstanceLabel({kind: 'cline'}, 3), codexInstanceLabel({kind: 'api'}, 3)]))");
    assert_eq!(
        result,
        serde_json::json!([
            ["CX1", "#7ec8ff"],
            ["CX2", "#938ff4"],
            ["CX3", "#a856e8"],
            ["GK1", "#7ec8ff"],
            ["CC1", "#7ec8ff"],
            ["QA1", "#7ec8ff"],
            ["OA1", "#7ec8ff"],
            ["NA1", "#7ec8ff"],
            ["OC1", "#7ec8ff"],
            ["CL1", "#7ec8ff"],
            ["AP1", "#7ec8ff"]
        ])
    );

    let menu = extract_method(&model, "_agentMenuItem");
    assert!(menu.find("ams-menu-provider-icon").unwrap() < menu.find("ams-instance-tag").unwrap());
}

/// Preserve menu click targets while recurring refreshes update panel estimates.
/// Parameters: none.
/// Returns: None; asserts stable menu and clock actors through open/close cycles.
#[test]
pub fn model_status_menu_keeps_click_targets_until_closed() {

    println!("parameters=none");
    let model =
        extension_source("acc-model-status@local");
    let snippets = menu_click_target_snippets(&model);
    let result = run_menu_click_target_probe(&snippets);
    assert_menu_click_target_results(&result);
    println!("None");
}

/// Collect the JS stub and button snippets for the menu click-target probe.
///
/// Parameters: model - extension JS source text.
/// Returns: the snippet list to feed the probe.
fn menu_click_target_snippets(model: &str) -> Vec<String> {
    let methods = ["_init", "_refresh", "_queueRefresh", "_hideTaskHover"]
        .map(|name| extract_method(model, name))
        .join("\n");
    let stubs = format!(
        "{}\n{}",
        extract_function(model, "setStatusMenuActionMode"),
        r#"
const emit = print; print = value => {};
const Shell = {ActionMode: {NORMAL: 1, POPUP: 2}};
const Main = {panel: {menuManager: {_grabParams: {actionMode: Shell.ActionMode.POPUP}}}};
const activeTaskEstimates = payload => [];
const longestTaskEstimate = estimates => ({status: 'inactive'});
const formatPanelTaskEstimate = estimate => '';
let reads = 0;
let removals = 0;
const callbacks = [];
const GLib = {PRIORITY_DEFAULT: 0, SOURCE_REMOVE: false,
    timeout_add(_priority, _delay, callback) { callbacks.push(callback); return callbacks.length; }};
const St = {BoxLayout: class {destroy_all_children() {}}};
const UNREAD_FILENAME = 'unread.json';
const RATE_HISTORY_FILENAME = 'rate-history.json';
function payloadFile() { return {get_parent() { return {get_child() { return {}; }}; }}; }
function readUnreadStates() { return new Map(); }
function readRateHistory() { return new Map(); }
function recordRateSamples() { return false; }
function saveRateHistory() {}
function recoverStalledLayout() { return false; }
function readPayload() { reads++; return null; }
function log() {}
function panelHarnessRateRows() { return []; }
class Base {
    _init() {
        this.menu = {isOpen: false, handlers: {}, rows: [{}],
            connect(name, callback) { this.handlers[name] = callback; },
            removeAll() { removals++; this.rows = []; }};
    }
    add_child() {}
    _startWatching() {}
    _startWindowWatching() {}
    _openWindowDescriptors() { return []; }
    _renderEmpty() { this.menu.rows = [{}]; }
    _syncGlowTimer() {}
    _updateTaskRows() {}
    _syncRunClockTimer() {}
    // The panel bell itself is covered by tests/muted_bell.rs.
    _syncMuteIndicator() {}
}
"#
    );
    let stubs =
        format!("{stubs}\nBase.prototype._updatePanelTaskEstimate = (text, stale) => {{}}; Base.prototype._renderPanelHarnessRates = (payload, stale) => 0; Base.prototype._renderTotalCount = (payload, stale) => null; Base.prototype._updatePanelProgress = (payload, stale) => {{}};");
    let button = format!("class Button extends Base {{ {methods} }}");
    vec![stubs, button]
}

/// Run the gjs menu click-target probe and return its result value.
///
/// Parameters: snippets - JS snippets to evaluate.
/// Returns: the probe result value.
fn run_menu_click_target_probe(snippets: &[String]) -> serde_json::Value {
    let result = run_gjs(
        snippets,
        r#"
const button = new Button();
button._init({dir: {get_child() { return {}; }}});
const snapshots = [];
for (let cycle = 0; cycle < 2; cycle++) {
    button.menu.isOpen = true;
    button.menu.handlers['open-state-changed']?.(button.menu, true);
    const target = button.menu.rows[0];
    const clocks = button._runClockActors;
    for (let tick = 0; tick < 5; tick++) {
        button._queueRefresh();
        callbacks.shift()();
        button._refresh();
    }
    snapshots.push({reads, removals, sameTarget: target === button.menu.rows[0],
        sameClocks: clocks === button._runClockActors,
        actionMode: Main.panel.menuManager._grabParams.actionMode});
    button.menu.isOpen = false;
    button.menu.handlers['open-state-changed']?.(button.menu, false);
    const queued = callbacks.length;
    callbacks.shift()?.();
    snapshots.push({reads, removals, queued,
        actionMode: Main.panel.menuManager._grabParams.actionMode});
}
emit(JSON.stringify(snapshots));
"#,
    );
    result
}

/// Assert the snapshot rows keep the same click target while the menu is open.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_menu_click_target_results(result: &serde_json::Value) {
    assert_eq!(
        result,
        &serde_json::json!([
            {"reads": 11, "removals": 1, "sameTarget": true, "sameClocks": true, "actionMode": 3},
            {"reads": 12, "removals": 2, "queued": 1, "actionMode": 2},
            {"reads": 22, "removals": 2, "sameTarget": true, "sameClocks": true, "actionMode": 3},
            {"reads": 23, "removals": 3, "queued": 1, "actionMode": 2},
        ])
    );
}


/// Preserve session focus actions and show live model details in hover and menu rows.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn model_status_menu_rows_focus_their_displayed_windows() {

    println!("parameters=none");
    let model =
        extension_source("acc-model-status@local");
    let (stubs, extension) = menu_row_focus_setup(&model);
    let result = run_menu_row_focus_probe(&model, &stubs, &extension);
    assert_menu_row_focus_results(&result);
    println!("None");
}

/// Build the stubs and extension snippets for the menu row focus probe.
///
/// Parameters: model - extension JS source text.
/// Returns: the stubs and extension snippet pair.
fn menu_row_focus_setup(model: &str) -> (String, String) {
    let menu = extract_method(model, "_agentMenuItem");
    let item = format!("const menuBuilder = {{ {} }};", menu);
    let stubs = r#"
const focused = [];
const PopupMenu = {
    PopupBaseMenuItem: class extends Actor {
        constructor(options) { super(options); this.options = options; this.actor = this; }
    },
};
St.BoxLayout = Actor;
St.Icon = Actor;
St.Label = Actor;
Clutter.ActorAlign = {CENTER: 0};
function codexInstanceLabel() { return null; }
function agentPhaseBadgeText() { return 'DONE'; }
function agentPhaseBadgeColor() { return '#fff'; }
"#
    .to_string();
    let extension = format!(
        "{}\nconst extension = Object.assign({{_runClockActors: [], _taskRows: new Map(), _icon() {{ return {{}}; }}, _providerIcon() {{ return {{}}; }}, _focusAgent(sequence) {{ focused.push(sequence); }} }}, menuBuilder);",
        item
    );
    (stubs, extension)
}

/// Run the gjs menu row focus probe and return its result value.
///
/// Parameters: model - extension JS source text; stubs, extension - built snippets.
/// Returns: the probe result value.
fn run_menu_row_focus_probe(model: &str, stubs: &str, extension: &str) -> serde_json::Value {
    let result = run_gjs(
        &[
            task_progress_stubs(),
            stubs.to_string(),
            extract_function(model, "taskProgressValue"),
            extract_function(model, "taskProgressRectangles"),
            extract_function(model, "taskEstimateText"),
            extract_function(model, "sessionContextPresentation"),
            extract_function(model, "updateTaskProgress"),
            extract_function(model, "buildTaskProgressLayer"),
            agent_menu_helpers(model),
            extension.to_string(),
        ],
        r#"
const unread = extension._agentMenuItem({windowSequence: 11, note_id: 'same-note', unread_completion: true}, {}, 0);
const read = extension._agentMenuItem({windowSequence: 12, note_id: 'same-note', unread_completion: false}, {}, 0);
const running = extension._agentMenuItem({windowSequence: 13, phase: 'RUNNING', unread_completion: false}, {}, 0);
const waiting = extension._agentMenuItem({windowSequence: 14, phase: 'WAITING', unread_completion: false}, {}, 0);
const stopped = extension._agentMenuItem({windowSequence: 15, phase: 'STOPPED', unread_completion: false}, {}, 0);
const missing = extension._agentMenuItem({note_id: 'detached-note', unread_completion: true}, {}, 0);
const model = {windowSequence: 16, session_id: 'model-test', title: 'Review', branch: 'master',
    model: 'gpt-6.2-sol', reasoning_effort: 'high'};
const hover = extension._agentMenuItem(model, {}, 0, false);
extension._agentMenuItem(model, {}, 0);
const retained = extension._taskRows.get('model-test');
const metadata = [
    hover._amsTaskProgress?.modelLabel?.text ?? null,
    retained.modelLabel?.text ?? null,
    missing._amsTaskProgress?.modelLabel?.visible ?? false,
];
updateTaskProgress(retained, {...model, model: 'gpt-6.2-astra', reasoning_effort: ''});
metadata.push(retained.modelLabel?.text ?? null);
updateTaskProgress(retained, {...model, model: ' ', reasoning_effort: 'low'});
metadata.push(retained.modelLabel?.text ?? null);
updateTaskProgress(retained, {title: 'Review'});
metadata.push(retained.modelLabel?.visible ?? null);
const rows = [unread, read, running, waiting, stopped, missing];
for (const row of rows) row.handlers.activate?.();
print(JSON.stringify({
    options: rows.map(row => row.options),
    highlighted: rows.map(row => row.styles.includes('ams-agent-unread')),
    focused, metadata,
}));
"#,
    );
    result
}

/// Assert the row options, highlight, focus, and metadata from the probe result.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_menu_row_focus_results(result: &serde_json::Value) {
    assert_eq!(
        result,
        &serde_json::json!({
            "options": [
                {"reactive": true, "can_focus": true},
                {"reactive": true, "can_focus": true},
                {"reactive": true, "can_focus": true},
                {"reactive": true, "can_focus": true},
                {"reactive": true, "can_focus": true},
                {"reactive": false, "can_focus": false},
            ],
            "highlighted": [true, false, false, false, false, true],
            "focused": [11, 12, 13, 14, 15],
            "metadata": ["gpt-6.2-sol · high", "gpt-6.2-sol · high", false, "gpt-6.2-astra", "low", false],
        })
    );

}


/// Show the CLI window's permanent numeric id in popup menu rows instead of the
/// lettered instance badge, falling back to the badge without a published id.
/// Parameters: none.
/// Returns: None after the tag text assertions.
#[test]
pub fn model_status_menu_rows_show_permanent_window_id() {
    println!("parameters=none");
    let model =
        extension_source("acc-model-status@local");
    let menu = extract_method(&model, "_agentMenuItem");
    let item = format!("const menuBuilder = {{ {} }};", menu);
    let stubs = r#"
const PopupMenu = {
    PopupBaseMenuItem: class extends Actor {
        constructor(options) { super(options); this.options = options; this.actor = this; }
    },
};
St.BoxLayout = Actor;
St.Icon = Actor;
St.Label = Actor;
Clutter.ActorAlign = {CENTER: 0};
function codexInstanceLabel(agent) { return agent.kind === 'codex' ? ['CX' + (agent.codex_instance || 1), '#7ec8ff'] : null; }
function agentPhaseBadgeText() { return 'RUNNING'; }
function agentPhaseBadgeColor() { return '#fff'; }
"#
    .to_string();
    let extension = format!(
        "{}\nconst extension = Object.assign({{_runClockActors: [], _taskRows: new Map(), _icon() {{ return {{}}; }}, _providerIcon() {{ return {{}}; }}, _focusAgent() {{}} }}, menuBuilder);",
        item
    );
    let result = run_gjs(
        &[
            task_progress_stubs(),
            stubs,
            extract_function(&model, "taskProgressValue"),
            extract_function(&model, "taskProgressRectangles"),
            extract_function(&model, "taskEstimateText"),
            extract_function(&model, "sessionContextPresentation"),
            extract_function(&model, "updateTaskProgress"),
            extract_function(&model, "buildTaskProgressLayer"),
            agent_menu_helpers(&model),
            extension,
        ],
        r#"
const findTag = actor => {
    if (!actor || typeof actor !== 'object') return null;
    if (actor.style_class === 'ams-instance-tag') return actor;
    for (const child of actor.children || []) {
        const found = findTag(child);
        if (found) return found;
    }
    return null;
};
const withId = extension._agentMenuItem({windowSequence: 21, kind: 'codex', codex_instance: 2, window_permanent_id: 390, phase: 'RUNNING'}, {}, 3);
const withoutId = extension._agentMenuItem({windowSequence: 22, kind: 'codex', codex_instance: 2, phase: 'RUNNING'}, {}, 3);
const vibeId = extension._agentMenuItem({windowSequence: 23, kind: 'vibe', window_permanent_id: 391, phase: 'RUNNING'}, {}, 3);
const badId = extension._agentMenuItem({windowSequence: 24, kind: 'vibe', window_permanent_id: 0, phase: 'RUNNING'}, {}, 3);
print(JSON.stringify([findTag(withId)?.text ?? null, findTag(withoutId)?.text ?? null,
    findTag(vibeId)?.text ?? null, findTag(badId)?.text ?? null]));
"#,
    );
    assert_eq!(result, serde_json::json!(["390", "CX2", "391", null]));
    println!("None");
}

#[test]
pub fn model_status_open_menu_progress_refresh_keeps_actor_identity() {
    let source =
        extension_source("acc-model-status@local");
    let method = extract_method(&source, "_updateTaskRows");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        format!("const updater = {{ {method} }};"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const row = new Actor(), badge = new Actor();
const widgets = buildTaskProgressLayer(item, row, badge, {phase: 'RUNNING', workflow: {fraction: .25}});
const button = Object.assign({_taskRows: new Map([['session', widgets]])}, updater);
const update = agent => button._updateTaskRows({providers: [{agents: [{session_id: 'session', ...agent}]}]});
update({phase: 'RUNNING', workflow: {fraction: .75}});
const width = widgets.fill.width;
update({phase: 'DONE', unread_completion: true, ready_completed_at: 'finish'});
print(JSON.stringify({width, hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread'),
    sameItem: widgets.item === item, sameText: item.children[0].children[1] === row,
    badge: badge.text}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"width":300,"hidden":true,"glow":true,"sameItem":true,"sameText":true,"badge":"DONE"})
    );
}
