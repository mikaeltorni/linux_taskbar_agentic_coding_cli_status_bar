//! Taskbar window order, separators, and reset-flash tests.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

/// Check per-workspace badge numbers precede global CLI IDs and monitor indexes.
/// Parameters: none.
/// Returns: None; assertions fail on incorrect ordering or invalid index acceptance.
#[test]
pub fn taskbar_window_position_ids_order_rows() {
    println!("parameters=none");
    assert!(
        gjs_available(),
        "gjs is required for taskbar window ordering checks"
    );
    let source =
        extension_source("acc-model-status@local");
    let names = [
        "readWindowDisplayIds",
        "windowDisplayIndexEntry",
        "windowDisplaySortValue",
        "withWindowDisplayIds",
        "monitorSortValue",
        "workspaceSortValue",
        "compareWorkspaceEntries",
        "groupWorkspaceEntries",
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
 {note_id: 'note-10', number: 10, display_id: 0, desktop: 0},
 {note_id: 'note-1', number: 1, display_id: 9, desktop: 0},
 {note_id: 'note-2', number: '2', display_id: 8, desktop: 0},
 {note_id: 'negative', number: -1}, {note_id: 'fraction', number: 1.5},
 {note_id: 'zero', number: 0}, {note_id: 'null', number: null},
 {note_id: 'empty', number: ''}, {note_id: 'boolean', number: true},
 {note_id: 'missing'}, {number: 4}
]})]};
const ids = readWindowDisplayIds(file);
if (ids.size !== 3) throw Error('invalid index rows accepted');
const entries = [
 {provider: {label: 'A'}, agent: {title: 'A', session_id: 'note-10', monitor: 0, workspace: 1}},
 {provider: {label: 'Z'}, agent: {title: 'Z', note_id: 'note-1', session_id: 'different-runtime-id', monitor: 1, workspace: 1}},
 {provider: {label: 'B'}, agent: {title: 'B', session_id: 'note-2', monitor: 2, workspace: 1}},
 {provider: {label: 'A'}, agent: {title: 'unknown', session_id: 'unmapped', monitor: 0, workspace: 1}}
];
const payload = {providers: entries.map(entry => ({...entry.provider, agents: [entry.agent]}))};
const joined = withWindowDisplayIds(payload, ids);
const rows = joined.providers.map(provider => ({provider, agent: provider.agents[0]}));
const sorted = groupWorkspaceEntries(rows)[0].entries.map(entry => entry.agent.window_display_id);
if (JSON.stringify(sorted) !== '[1,2,10,null]') throw Error('wrong badge order: ' + JSON.stringify(sorted));
if ('window_display_id' in payload.providers[0].agents[0]) throw Error('input mutated');
payload.providers.reverse();
for (const provider of payload.providers) provider.agents[0].title = 'Changed title';
const refreshed = withWindowDisplayIds(payload, ids);
const refreshedRows = refreshed.providers.map(provider => ({provider, agent: provider.agents[0]}));
const refreshedOrder = groupWorkspaceEntries(refreshedRows)[0].entries.map(entry => entry.agent.window_display_id);
if (JSON.stringify(refreshedOrder) !== '[1,2,10,null]') throw Error('refresh reordered badges');
const moved = withWindowDisplayIds({providers: [{agents: [{session_id: 'note-1', workspace: 2}]}]}, ids);
if (moved.providers[0].agents[0].window_display_id !== null) throw Error('stale desktop joined');
for (const input of ['{', '{}', '{"windows":null}']) {
 if (readWindowDisplayIds({load_contents: () => [true, input]}).size) throw Error('invalid file accepted');
}
if (readWindowDisplayIds({load_contents: () => {throw Error('missing');}}).size) throw Error('missing file accepted');
emit(JSON.stringify({passed: true}));
"#,
    );
    assert_eq!(result["passed"], true);
    let refresh = extract_method(&source, "_refresh");
    assert!(refresh.contains("get_child('outline_window_index.json')"));
    assert!(refresh.contains("cli_window_ids.json"));
    println!("None");
}

/// Check rendered monitor boundaries independently for every workspace.
/// Parameters: none.
/// Returns: None after assertions on rows, separators, and muted line styling.
#[test]
pub fn taskbar_monitor_separators_are_workspace_local() {


    println!("parameters=none");
    assert!(gjs_available(), "gjs is required for taskbar render checks");
    let source =
        extension_source("acc-model-status@local");
    
    let snippets = taskbar_separator_snippets(&source);
    let result = run_taskbar_separator_probe(&snippets);
    assert_taskbar_separator_results(&result);
    assert_taskbar_separator_css();
    println!("None");
}

/// Collect the JS snippets exercised by the workspace-local separator check.
///
/// Parameters: source - extension JS source text.
/// Returns: the snippet list to feed the probe.
fn taskbar_separator_snippets(source: &str) -> Vec<String> {
let names = [
        "monitorSortValue",
        "workspaceSortValue",
        "windowDisplaySortValue",
        "compareWorkspaceEntries",
        "groupWorkspaceEntries",
    ];
    let mut snippets: Vec<String> = names
        .iter()
        .map(|name| extract_function(source, name))
        .collect();
    snippets.push(extract_function(source, "paintMonitorSeparator"));
    snippets.push(extract_function(source, "buildMonitorSeparator"));
    snippets.push(format!(
        "const button = {{ {} }};",
        extract_method(source, "_renderMenu")
    ));
    snippets
}

/// Run the gjs probe over the separator snippets and return its result map.
///
/// Parameters: snippets - JS snippets to evaluate.
/// Returns: the probe result map.
fn run_taskbar_separator_probe(snippets: &[String]) -> serde_json::Value {
    let result = run_gjs(
        snippets,
        r#"
const emit = print; print = value => {};
let removedRules = 0; const drawings = [];
/** Build a headless menu actor. Parameters: text - heading, or null. Returns: a menu item. */
function MenuItem(text) {
 print(`text=${text}`);
 const result = {text, children: [], actor: {add_style_class_name: name => {}},
   label: {add_style_class_name: name => {}}, get_children: () => [],
   connect: (signal, callback) => { result.signal = signal; result.handler = callback; },
   add_child: child => {result.drawing = child; drawings.push(child);}, addMenuItem: item => result.children.push(item)};
 print(result); return result;
}
/** Build a headless separator. Parameters: none. Returns: a separator menu item. */
function Separator() {
 print('parameters=none');
 const result = new MenuItem('separator');
 result.get_children = () => [{has_style_class_name: name => name === 'popup-separator-menu-item-separator',
   destroy: () => {removedRules++;}}];
 print(result); return result;
}
const Clutter = {ActorAlign: {CENTER: 0}};
const St = {DrawingArea: class {
 /** Create a headless area. Parameters: props - drawing properties. Returns: a new area. */
 constructor(props) {print(`props=${props}`); Object.assign(this, props); print(undefined);}
 /** Capture repaint hookup. Parameters: signal - signal name; callback - paint handler. Returns: undefined. */
 connect(signal, callback) {print(`signal=${signal} callback=${callback}`); this.callback = callback; print(undefined);}
}};
const PopupMenu = {PopupMenuItem: MenuItem, PopupMenuSection: MenuItem, PopupSeparatorMenuItem: Separator};
button.menu = new MenuItem('root');
button._agentMenuItem = (agent, provider, count) => new MenuItem('id-' + agent.window_display_id);
const agents = [
 {workspace: 5, monitor: 2, window_display_id: 8},
 {workspace: 5, monitor: 2, window_display_id: 5},
 {workspace: 5, monitor: 2, window_display_id: 7},
 {workspace: 5, monitor: 2, window_display_id: 6},
 {workspace: 5, monitor: 0, window_display_id: 4},
 {workspace: 5, monitor: 0, window_display_id: 2},
 {workspace: 5, monitor: 0, window_display_id: 3},
 {workspace: 5, monitor: 0, window_display_id: 1},
 {workspace: 6, monitor: 2, window_display_id: 4},
 {workspace: 6, monitor: 0, window_display_id: 3},
 {workspace: 6, monitor: 0, window_display_id: 1},
 {workspace: 6, monitor: 0, window_display_id: 2},
 {workspace: 3, monitor: 0, window_display_id: 13},
 {workspace: 4, monitor: null, window_display_id: null},
 {workspace: 4, monitor: -1, window_display_id: null},
];
button._renderMenu({providers: [{label: 'Codex', agents}], totalRunning: 0, totalLive: 15}, false, []);
const groups = button.menu.children.filter(item => item.children.length).map(item => item.children.map(row => row.text));
emit(JSON.stringify({groups, removedRules, expands: drawings.map(area => area.x_expand),
 paints: drawings.every(area => area.callback === paintMonitorSeparator)}));
"#,
    );
    result
}

/// Assert the grouped rows, removed rules, expands, and paints from the probe result.
///
/// Parameters: result - probe result map.
/// Returns: none.
fn assert_taskbar_separator_results(result: &serde_json::Value) {
    assert_eq!(
        result["groups"],
        serde_json::json!([
            ["Workspace 3", "id-13"],
            ["Workspace 4", "id-null", "id-null"],
            [
                "Workspace 5",
                "id-1",
                "id-2",
                "id-3",
                "id-4",
                "separator",
                "id-5",
                "id-6",
                "id-7",
                "id-8"
            ],
            ["Workspace 6", "id-1", "id-2", "id-3", "separator", "id-4"]
        ])
    );
    assert_eq!(result["removedRules"], 2);
    assert_eq!(result["expands"], serde_json::json!([true, true]));
    assert_eq!(result["paints"], true);
    
}

/// Assert the stylesheet styles monitor separators as transparent rules.
///
/// Returns: none.
fn assert_taskbar_separator_css() {
let css =
        fs::read_to_string(repo_root().join("acc-model-status@local/stylesheet.css")).unwrap();
    assert!(css.contains(".ams-monitor-separator"));
    assert!(css.contains("background-color: transparent;"));
    assert!(css.contains("padding-top: 2px;"));
    assert!(css.contains("padding-bottom: 2px;"));
    assert!(!css.contains(".ams-monitor-separator-label"));
}





/// Check the actual paint callback spans arbitrary allocated widths with gaps.
/// Parameters: none.
/// Returns: None after width, dash pattern, colour and context disposal assertions.
#[test]
pub fn taskbar_dashed_separator_paints_full_allocated_width() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let result = run_gjs(
        &[extract_function(&source, "paintMonitorSeparator")],
        r#"
const emit = print; print = value => {};
const samples = [];
for (const width of [200, 460, 780]) {
 const calls = [];
 const context = {
  setSourceRGBA: (...args) => calls.push(['color', ...args]),
  setLineWidth: value => calls.push(['thickness', value]),
  setDash: (pattern, offset) => calls.push(['dash', pattern, offset]),
  moveTo: (x, y) => calls.push(['start', x, y]),
  lineTo: (x, y) => calls.push(['end', x, y]),
  stroke: () => calls.push(['stroke']), $dispose: () => calls.push(['dispose'])
 };
 paintMonitorSeparator({get_surface_size: () => [width, 1], get_context: () => context});
 samples.push(calls);
}
emit(JSON.stringify(samples));
"#,
    );
    for (sample, width) in result.as_array().unwrap().iter().zip([200, 460, 780]) {
        assert_eq!(
            sample,
            &serde_json::json!([
                ["color", 0.63, 0.63, 0.63, 0.55],
                ["thickness", 1],
                ["dash", [6, 4], 0],
                ["start", 0, 0.5],
                ["end", width, 0.5],
                ["stroke"],
                ["dispose"]
            ])
        );
    }
    println!("None");
}

/// Exercise the compact Codex indicator with independent timer observations.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn codex_full_window_flashes_only_for_advancing_reset() {

    println!("parameters=none");
    assert!(gjs_available(), "gjs is required");
    let source =
        extension_source("agentic-cli-status@local");
    
    let snippets = codex_flash_snippets(&source);
    let result = run_codex_flash_probe(&snippets);
    assert_codex_flash_results(&result);
    println!("None");
}

/// Collect the JS snippets for the codex full-window flash probe.
///
/// Parameters: source - extension JS source text.
/// Returns: the snippet list to feed the probe.
fn codex_flash_snippets(source: &str) -> Vec<String> {
let mut snippets: Vec<String> = [
        "GRADIENT_FULL_RGB",
        "GRADIENT_MID_RGB",
        "GRADIENT_LOW_RGB",
        "EMPTY_COLOR",
        "NEUTRAL_COLOR",
        "CLUTTER_MARKUP_PREFIX",
        "INSTANCE_TAG_FIRST_RGB",
        "INSTANCE_TAG_LAST_RGB",
    ]
    .iter()
    .map(|name| extract_constant(source, name))
    .collect();
    snippets.extend(
        [
            "resetPassed",
            "percentLeft",
            "fiveHourExhaustedWindow",
            "percentColor",
            "instanceTagColor",
            "resetClock",
            "resetDate",
            "resetCountdown",
            "creditBlocked",
            "windowGroupPrefix",
            "segmentMarkup",
            "exhaustedWindowGroups",
            "segmentWindowPart",
            "lunaReserveWindow",
            "codexLunaReserveWindow",
            "lunaReserveMarkup",
            "updateCodexWindowTracking",
            "codexWindowCandidates",
            "applyCodexWindowCandidate",
            "pruneCodexTracking",
            "codexBarMarkup",
            "codexInstanceTileMarkup",
            "failoverTagText",
            "failoverTargetMarkup",
            "codexForecastPrefixMarkup",
            "flashCodexInstanceChunk",
            "forecastPercentMarkup",
            "codexBarWithForecastMarkup",
            "flashingCodexBarMarkup",
        ]
        .iter()
        .map(|name| extract_function(&source, name)),
    );
    
    snippets
}

/// Run the gjs codex flash probe and return its result value.
///
/// Parameters: snippets - JS snippets to evaluate.
/// Returns: the probe result value.
fn run_codex_flash_probe(snippets: &[String]) -> serde_json::Value {
let result = run_gjs(
        snippets,
        r#"
        const GLib = imports.gi.GLib;
        let tracking = new Map();
        let snapshot = {instances: [
          {id: 1, observed_at: 1000, windows: [{label:'5h', used_percent:0, resets_at:19000}, {label:'week', used_percent:0, resets_at:605800}]},
          {id: 2, observed_at: 1000, windows: [{label:'5h', used_percent:0, resets_at:19000}, {label:'week', used_percent:0, resets_at:605800}]}
        ]};
        updateCodexWindowTracking(tracking, snapshot, 1000);
        let initial = flashingCodexBarMarkup(null, 'CX', snapshot, 1000, tracking, true);
        let metadataTracking = new Map();
        let metadataSnapshot = {instances:[{id:3, home:'/three', timer_home:'/three', timer_observed_at:1000,
          windows:[{label:'5h', used_percent:0, resets_at:19000}],
          timer_windows:[{label:'5h', used_percent:0, resets_at:null}]}]};
        updateCodexWindowTracking(metadataTracking, metadataSnapshot, 1000);
        let explicitIdle = flashingCodexBarMarkup(null, 'CX', metadataSnapshot, 1000, metadataTracking, true);
        metadataSnapshot.instances[0].timer_home = '/other';
        updateCodexWindowTracking(metadataTracking, metadataSnapshot, 1000);
        let wrongAccount = flashingCodexBarMarkup(null, 'CX', metadataSnapshot, 1000, metadataTracking, true);
        snapshot.instances[0].observed_at = 1190;
        snapshot.instances[0].windows[0].resets_at += 190;
        snapshot.instances[1].observed_at = 1190;
        snapshot.instances[1].windows[1].resets_at += 190;
        updateCodexWindowTracking(tracking, snapshot, 1190);
        let bright = flashingCodexBarMarkup(null, 'CX', snapshot, 1190, tracking, true);
        const frozenTracking = new Map([...tracking].map(([key, value]) => [key, {...value}]));
        const frozenSnapshot = JSON.parse(JSON.stringify(snapshot));
        frozenSnapshot.instances[0].observed_at = 1250;
        updateCodexWindowTracking(frozenTracking, frozenSnapshot, 1250);
        let immediatelyFixed = flashingCodexBarMarkup(null, 'CX', frozenSnapshot, 1250, frozenTracking, true);
        const usedTracking = new Map();
        const usedSnapshot = {instances:[{id:4, home:'/four', timer_home:'/four', timer_observed_at:1000,
          windows:[{label:'5h', used_percent:0, resets_at:19000}],
          timer_windows:[{label:'5h', used_percent:0, resets_at:19000}]}]};
        updateCodexWindowTracking(usedTracking, usedSnapshot, 1000);
        usedSnapshot.instances[0].timer_observed_at = 1190;
        usedSnapshot.instances[0].timer_windows[0].resets_at += 190;
        updateCodexWindowTracking(usedTracking, usedSnapshot, 1190);
        usedSnapshot.instances[0].timer_observed_at = 1250;
        usedSnapshot.instances[0].timer_windows[0].used_percent = 1;
        updateCodexWindowTracking(usedTracking, usedSnapshot, 1250);
        let immediatelyUsed = flashingCodexBarMarkup(null, 'CX', usedSnapshot, 1250, usedTracking, true);
        let dim = flashingCodexBarMarkup(null, 'CX', snapshot, 1190, tracking, false);
        snapshot.error = 'selected account unavailable';
        snapshot.instances[0].error = 'selected account unavailable';
        let otherAccount = flashingCodexBarMarkup(null, 'CX', snapshot, 1190, tracking, true);
        delete snapshot.error;
        delete snapshot.instances[0].error;
        snapshot.instances[0].windows.push({label:'luna_reserve', used_percent:0});
        let withForecast = flashingCodexBarMarkup({enabled:true, consensus_percent:100}, 'CX', snapshot, 1190, tracking, true);
        snapshot.instances[0].windows.pop();
        snapshot.instances[0].observed_at = 1380;
        updateCodexWindowTracking(tracking, snapshot, 1380);
        let stoppedSliding = flashingCodexBarMarkup(null, 'CX', snapshot, 1380, tracking, true);
        snapshot.instances[1].error = 'unavailable';
        let error = flashingCodexBarMarkup(null, 'CX', snapshot, 1380, tracking, true);
        delete snapshot.instances[1].error;
        snapshot.instances[1].windows[1].used_percent = 0.1;
        let rounded = flashingCodexBarMarkup(null, 'CX', snapshot, 1380, tracking, true);
        updateCodexWindowTracking(tracking, snapshot, 2000);
        let stale = flashingCodexBarMarkup(null, 'CX', snapshot, 2000, tracking, true);
        print(JSON.stringify({initial, explicitIdle, wrongAccount, bright, immediatelyFixed, immediatelyUsed, dim, otherAccount, withForecast, stoppedSliding, error, rounded, stale}));
    "#,
    );
    result
}

/// Assert the codex flash probe outcomes for each sample width.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_codex_flash_results(result: &serde_json::Value) {

    assert_codex_flash_idle_readings(result);
    assert_codex_flash_fixed_and_used(result);
    assert_codex_flash_tail_readings(result);
    println!("None");
}

/// Assert the idle, wrong-account, and bright flash readings.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_codex_flash_idle_readings(result: &serde_json::Value) {
    println!("result={result}");
    assert!(
        !result["initial"].as_str().unwrap().contains("#ffffff"),
        "one reading cannot prove an idle timer"
    );
    assert_eq!(
        result["explicitIdle"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        1,
        "explicit idle metadata flashes immediately"
    );
    assert!(
        !result["wrongAccount"].as_str().unwrap().contains("#ffffff"),
        "another account's metadata must not flash"
    );
    assert_eq!(
        result["bright"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        2,
        "only the independently advancing 5h and week digits flash"
    );
    println!("None");
}

/// Assert the fixed-timer, fresh-usage, dim, and other-account readings.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_codex_flash_fixed_and_used(result: &serde_json::Value) {
    println!("result={result}");
    assert_eq!(
        result["immediatelyFixed"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        1,
        "a freshly fixed timer stops flashing without waiting three minutes"
    );
    assert!(
        !result["immediatelyUsed"]
            .as_str()
            .unwrap()
            .contains("#ffffff"),
        "fresh usage stops flashing despite a stale rendered percentage"
    );
    assert!(
        !result["dim"].as_str().unwrap().contains("#ffffff"),
        "flash has a normal phase"
    );
    assert_eq!(
        result["otherAccount"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        1,
        "one account's error must not suppress another idle account"
    );
    println!("None");
}

/// Assert the forecast, stopped, error, rounded, and stale readings.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_codex_flash_tail_readings(result: &serde_json::Value) {
    println!("result={result}");
    assert_eq!(
        result["withForecast"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        2,
        "forecast and Luna percentages must not flash"
    );
    assert_eq!(
        result["stoppedSliding"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        1,
        "fixed reset stops flashing its own digit"
    );
    assert!(
        !result["error"].as_str().unwrap().contains("#ffffff"),
        "errored snapshots cannot flash"
    );
    assert!(
        !result["rounded"].as_str().unwrap().contains("#ffffff"),
        "a rounded 100 with nonzero usage does not flash"
    );
    assert!(
        !result["stale"].as_str().unwrap().contains("#ffffff"),
        "old observations cannot prove a sliding reset"
    );
    println!("None");
}






/// Exercise the live indicator's animation timer without opening a desktop.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn codex_flash_timer_starts_refreshes_and_stops() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let methods = [
        extract_method(&source, "_syncCodexFlash"),
        extract_method(&source, "stopCodexFlash"),
    ]
    .join("\n");
    let probe = format!(
        r#"
        const timers = new Map();
        let next = 1;
        let clock = 1120;
        const GLib = {{PRIORITY_DEFAULT: 0, SOURCE_REMOVE: false, SOURCE_CONTINUE: true,
          timeout_add_seconds: (_p, _s, cb) => {{ const id = next++; timers.set(id, cb); return id; }},
          source_remove: id => timers.delete(id), get_real_time: () => clock * 1000000}};
        function updateCodexWindowTracking(tracking, snapshot, nowEpoch, maxAge) {{
          print(`tracking=${{tracking}}, snapshot=${{snapshot}}, nowEpoch=${{nowEpoch}}, maxAge=${{maxAge}}`);
          print(tracking);
          return tracking;
        }}
        class Button {{ {methods} }}
        const button = new Button();
        button._codexTracking = new Map([['1::5h', {{idle:true, latest:1120}}]]);
        button._codexFlashId = 0;
        button._codexStatus = {{clis: {{codex: {{windows: []}}}}}};
        const values = [];
        button._segments = new Map([['codex', {{visible: true}}]]);
        button._codexTiles = new Map();
        button._renderCodexTiles = (snapshot, forecast, now, bright) => values.push(bright ? 'bright' : 'normal');
        button._syncCodexFlash(); button._syncCodexFlash();
        const one = timers.size;
        const currentStatus = button._codexStatus;
        button._codexStatus = null;
        button._syncCodexFlash();
        const hidden = timers.size;
        button._codexStatus = currentStatus;
        button._syncCodexFlash();
        const restored = timers.size;
        const id = button._codexFlashId;
        const continued = timers.get(id)();
        clock = 1500;
        const removed = timers.get(id)();
        timers.delete(id);
        const repaint = values.at(-1);
        button._codexTracking.set('1::week', {{idle:true, latest:1500}});
        button._syncCodexFlash(); button.stopCodexFlash();
        print(JSON.stringify({{one, hidden, restored, continued, removed, repaint, after:timers.size, id:button._codexFlashId}}));
    "#
    );
    let result = run_gjs(&[], &probe);
    assert_eq!(result["one"], 1);
    assert_eq!(result["hidden"], 0);
    assert_eq!(result["restored"], 1);
    assert_eq!(result["continued"], true);
    assert_eq!(result["removed"], false);
    assert_eq!(result["repaint"], "normal");
    assert_eq!(result["after"], 0);
    assert_eq!(result["id"], 0);
    println!("None");
}

/// Verify a status update routes the current tracking state into the visible Codex label.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn codex_flash_is_connected_to_status_rendering() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = format!(
        "{}\nclass Button {{ {} }}",
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            extract_function(&source, "hasVerifiedUsage"),
            extract_function(&source, "verifiedCodexSnapshot"),
            extract_function(&source, "statusIsCurrent"),
            extract_function(&source, "blockedCodexAccountSet"),
            extract_function(&source, "hideAllSegments"),
            extract_function(&source, "renderNonCodexSegment"),
            extract_function(&source, "appendCodexInstanceMenuSections"),
            extract_function(&source, "cliMenuTitle")
        ),
        extract_method(&source, "render")
    );
    let probe = format!(
        r#"
        const GLib = {{get_real_time: () => 1120000000}};
        const readActiveAgentSessions = () => new Set();
        const CLI_TAGS = [['codex', 'CX']];
        const PopupMenu = {{PopupSeparatorMenuItem: class {{}}}};
        let routed = false, synchronized = false, painted = '';
        const updateCodexWindowTracking = (tracking, snapshot, now) => {{ tracking.set('observed', snapshot.observed_at); return tracking; }};
        {method}
        const button = new Button();
        button._codexTracking = new Map();
        button._codexTiles = new Map();
        button._segments = new Map([['codex', {{visible: true}}]]);
        button._renderCodexTiles = (snapshot, forecast, now, bright) => {{
          routed = button._codexTracking.get('observed') === 1120 && bright; painted = 'codex-markup';
        }};
        button.menu = {{removeAll: () => {{}}, isEmpty: () => true, addMenuItem: () => {{}}}};
        button._syncCodexFlash = () => synchronized = true;
        button._syncSessionFlash = () => {{}};
        button._appendForecastSection = () => {{}};
        button._appendMenuSection = () => {{}};
        Date.now = () => 2000;
        button.render({{generated_at:1120, clis: {{codex: {{available:true, observed_at:1120, windows:[{{used_percent:0}}]}}}}}});
        print(JSON.stringify({{routed, synchronized, painted}}));
    "#
    );
    let result = run_gjs(&[], &probe);
    assert_eq!(result["routed"], true);
    assert_eq!(result["synchronized"], true);
    assert_eq!(result["painted"], "codex-markup");
    println!("None");
}

/// Verify the status button initializes through the real native GObject lifecycle.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn codex_status_button_initializes_with_native_gobject() {
    println!("parameters=none");
    let output = Command::new("gjs")
        .args([
            "tests/codex_status_native_init.js",
            env!("CARGO_MANIFEST_DIR"),
        ])
        .current_dir(repo_root())
        .output()
        .expect("gjs is required");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    println!("None");
}

/// Keep the idle warning through transient snapshots and recognize precise metadata promptly.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn codex_idle_flash_survives_boot_snapshot_reordering() {

    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    
    let snippets = codex_idle_flash_snippets(&source);
    let result = run_codex_idle_flash_probe(&snippets);
    assert_codex_idle_flash_results(&result);
    println!("None");
}

/// Collect the JS snippets for the codex idle-flash boot-reordering probe.
///
/// Parameters: source - extension JS source text.
/// Returns: the snippet list to feed the probe.
fn codex_idle_flash_snippets(source: &str) -> Vec<String> {
let mut snippets: Vec<String> = [
        "GRADIENT_FULL_RGB",
        "GRADIENT_MID_RGB",
        "GRADIENT_LOW_RGB",
        "EMPTY_COLOR",
        "NEUTRAL_COLOR",
        "CLUTTER_MARKUP_PREFIX",
        "INSTANCE_TAG_FIRST_RGB",
        "INSTANCE_TAG_LAST_RGB",
    ]
    .iter()
    .map(|name| extract_constant(source, name))
    .collect();
    snippets.extend(
        [
            "resetPassed",
            "percentLeft",
            "fiveHourExhaustedWindow",
            "percentColor",
            "instanceTagColor",
            "resetClock",
            "resetDate",
            "resetCountdown",
            "creditBlocked",
            "windowGroupPrefix",
            "segmentMarkup",
            "exhaustedWindowGroups",
            "segmentWindowPart",
            "lunaReserveWindow",
            "codexLunaReserveWindow",
            "lunaReserveMarkup",
            "updateCodexWindowTracking",
            "codexWindowCandidates",
            "applyCodexWindowCandidate",
            "pruneCodexTracking",
            "codexBarMarkup",
            "codexInstanceTileMarkup",
            "failoverTagText",
            "failoverTargetMarkup",
            "codexForecastPrefixMarkup",
            "flashCodexInstanceChunk",
            "forecastPercentMarkup",
            "codexBarWithForecastMarkup",
            "flashingCodexBarMarkup",
        ]
        .iter()
        .map(|name| extract_function(&source, name)),
    );
    
    snippets
}

/// Run the gjs codex idle-flash probe and return its result value.
///
/// Parameters: snippets - JS snippets to evaluate.
/// Returns: the probe result value.
fn run_codex_idle_flash_probe(snippets: &[String]) -> serde_json::Value {
let result = run_gjs(
        snippets,
        r#"
        const GLib = imports.gi.GLib;
        const tracking = new Map();
        const account = {id:1, home:'/one', timer_home:'/one', timer_observed_at:1794086068.236,
            windows:[{label:'5h', used_percent:0, resets_at:1794104087}],
            timer_windows:[{label:'5h', used_percent:0, resets_at:1794104087}]};
        const other = {id:2, home:'/two', timer_home:'/two', timer_observed_at:1794086068.236,
            windows:[{label:'5h', used_percent:0, resets_at:1794104088}],
            timer_windows:[{label:'5h', used_percent:0, resets_at:1794104088}]};
        const snapshot = {instances:[account, other]};
        updateCodexWindowTracking(tracking, snapshot, 1794086089);
        updateCodexWindowTracking(tracking, null, 1794086094);
        account.timer_observed_at = 1794086118.280;
        account.timer_windows[0].resets_at = 1794104120;
        other.timer_observed_at = 1794086118.280;
        other.timer_windows[0].resets_at = 1794104090;
        updateCodexWindowTracking(tracking, snapshot, 1794086120);
        const prompt = flashingCodexBarMarkup(null, 'CX', snapshot, 1794086120, tracking, true);
        account.timer_observed_at = 1794086068.236;
        account.timer_windows[0].resets_at = 1794104087;
        updateCodexWindowTracking(tracking, snapshot, 1794086121);
        const reordered = flashingCodexBarMarkup(null, 'CX', snapshot, 1794086121, tracking, true);
        const timewarpTracking = new Map([...tracking].map(([key, value]) => [key, {...value}]));
        const timewarp = JSON.parse(JSON.stringify(snapshot));
        timewarp.instances[0].timer_observed_at = 1794085000;
        timewarp.instances[1].timer_observed_at = 1794085000;
        updateCodexWindowTracking(timewarpTracking, timewarp, 1794085000);
        const clockMoved = flashingCodexBarMarkup(null, 'CX', timewarp, 1794085000, timewarpTracking, true);
        account.timer_observed_at = 1794085000;
        updateCodexWindowTracking(tracking, snapshot, 1794086121);
        const staleReordered = flashingCodexBarMarkup(null, 'CX', snapshot, 1794086121, tracking, true);
        const paneSnapshot = JSON.parse(JSON.stringify(snapshot));
        delete paneSnapshot.instances[0].timer_windows;
        paneSnapshot.instances[0].source = 'tmux_pane';
        paneSnapshot.instances[0].observed_at = 1794086122;
        updateCodexWindowTracking(tracking, paneSnapshot, 1794086122);
        const paneFallback = flashingCodexBarMarkup(null, 'CX', paneSnapshot, 1794086122, tracking, true);
        account.timer_observed_at = 1794086178.280;
        account.timer_windows[0].resets_at = 1794104120;
        updateCodexWindowTracking(tracking, snapshot, 1794086179);
        const rolling = flashingCodexBarMarkup(null, 'CX', snapshot, 1794086179, tracking, true);
        print(JSON.stringify({prompt, reordered, clockMoved, staleReordered, paneFallback, rolling}));
    "#,
    );
    result
}

/// Assert the idle flash survives boot snapshot reordering.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_codex_idle_flash_results(result: &serde_json::Value) {
    println!("result={result}");
    assert_eq!(
        result["prompt"]
            .as_str()
            .unwrap()
            .matches("#ffffff")
            .count(),
        1,
        "moving reset flashes; fixed reset with two-second jitter remains steady"
    );
    assert!(
        result["reordered"].as_str().unwrap().contains("#ffffff"),
        "older snapshots do not erase confirmed history"
    );
    assert!(
        !result["clockMoved"].as_str().unwrap().contains("#ffffff"),
        "a clock correction cannot retain future idle evidence"
    );
    assert!(
        result["staleReordered"]
            .as_str()
            .unwrap()
            .contains("#ffffff"),
        "very old snapshots cannot erase fresher history"
    );
    assert!(
        result["paneFallback"].as_str().unwrap().contains("#ffffff"),
        "a temporary pane-only reading does not erase fresh metadata history"
    );
    assert!(
        !result["rolling"].as_str().unwrap().contains("#ffffff"),
        "a fresh fixed reset stops the idle flash"
    );
    println!("None");
}



/// Verify the active-session flash pulses smoothly, lightening only active tiles toward white.
///
/// Parameters: none.
/// Returns: None.
#[test]
pub fn session_flash_pulses_active_tiles_smoothly() {
    println!("parameters=none");
    assert!(gjs_available(), "gjs is required for session flash checks");
    let source = extension_source("agentic-cli-status@local");
    let snippets = [
        extract_constant(&source, "ACTIVE_SESSION_MAX_AGE_SECONDS"),
        extract_constant(&source, "SESSION_FLASH_WHITE_MIX"),
        extract_constant(&source, "SESSION_FLASH_PERIOD_MS"),
        extract_constant(&source, "SESSION_FLASH_TICK_MS"),
        extract_constant(&source, "CLUTTER_MARKUP_PREFIX"),
        extract_function(&source, "readActiveAgentSessions"),
        extract_function(&source, "cliActivityKey"),
        extract_function(&source, "setTileMarkup"),
        extract_function(&source, "sessionFlashMix"),
        extract_function(&source, "lightenFlashMarkup"),
    ]
    .join("\n");
    let methods = [
        extract_method(&source, "_hasActiveSessionTile"),
        extract_method(&source, "_applySessionFlash"),
        extract_method(&source, "_syncSessionFlash"),
        extract_method(&source, "stopSessionFlash"),
    ]
    .join("\n");
    let render = extract_method(&source, "render");
    assert!(
        render.contains("readActiveAgentSessions(") && render.contains("_syncSessionFlash("),
        "render must read active sessions and sync the text flash"
    );
    assert!(
        source.contains("this._button?.stopSessionFlash();"),
        "disable must stop the session flash timer"
    );
    let probe = format!(
        r##"
        const timers = new Map();
        let next = 1;
        let clock = 1120;
        Date.now = () => clock * 1000;
        const GLib = {{PRIORITY_DEFAULT: 0, SOURCE_REMOVE: false, SOURCE_CONTINUE: true,
          timeout_add: (_p, _ms, cb) => {{ const id = next++; timers.set(id, {{cb, ms: _ms}}); return id; }},
          timeout_add_seconds: (_p, _s, cb) => {{ const id = next++; timers.set(id, {{cb, ms: _s * 1000}}); return id; }},
          source_remove: id => timers.delete(id),
          get_real_time: () => clock * 1000000,
          getenv: () => null,
          get_home_dir: () => '/home/tester',
          build_filenamev: parts => parts.join('/')}};
        const snapshotText = JSON.stringify({{updated_at: new Date(clock * 1000).toISOString(), entries: [
          {{kind: 'codex', codex_instance: 1, phase: 'RUNNING', run_active: true}},
          {{kind: 'codex', codex_instance: 2, phase: 'DONE', run_active: false}},
          {{kind: 'vibe', phase: 'RUNNING', run_active: true}},
          {{kind: 'antigravity', phase: 'RUNNING', run_active: true}},
          {{kind: 'opencode', phase: 'RUNNING', run_active: true}},
          {{kind: 'grok', phase: 'DRAFT', run_active: false}}
        ]}});
        const Gio = {{File: {{new_for_path: () => ({{load_contents: () => [true, snapshotText]}})}}}};
        const TextDecoder = class {{ decode(value) {{ return value; }} }};
        class Button {{ {methods} }}
        const button = new Button();
        const label = () => ({{visible: true, clutter_text: {{markup: '', set_markup(m) {{ this.markup = m; }}}}}});
        button._segments = new Map([['codex', {{visible: true}}],
          ['vibe', label()], ['antigravity', label()], ['opencode_free', label()], ['grok', label()]]);
        button._codexTiles = new Map([['1', label()], ['2', label()]]);
        const base = '<span foreground="#8ff0a4">TAG</span> <span foreground="#9a9996">43</span>';
        for (const [, l] of button._segments) if (l.clutter_text) setTileMarkup(l, base);
        for (const [, l] of button._codexTiles) setTileMarkup(l, base);
        button._activeSessions = readActiveAgentSessions(clock);
        const keys = [...button._activeSessions].sort().join(',');
        button._sessionFlashId = 0;
        button._syncSessionFlash();
        const timerCount = timers.size;
        const tickMs = timers.get(button._sessionFlashId).ms;
        const activeTile = () => button._codexTiles.get('1');
        const inactiveTile = () => button._codexTiles.get('2');
        const mixes = [activeTile()._acsFlashMix];
        const conts = [];
        let peakMarkup = '';
        for (const delta of [500, 500, 500, 500]) {{
          clock += delta / 1000;
          conts.push(timers.get(button._sessionFlashId).cb());
          mixes.push(activeTile()._acsFlashMix);
          if (activeTile()._acsFlashMix === 0.35) peakMarkup = activeTile().clutter_text.markup;
        }}
        const inactiveMix = inactiveTile()._acsFlashMix;
        const inactiveMarkup = inactiveTile().clutter_text.markup;
        const flashTags = peakMarkup.match(/foreground="#[0-9a-fA-F]{{6}}"/g) || [];
        const baseTags = base.match(/foreground="#[0-9a-fA-F]{{6}}"/g) || [];
        const nonePureWhite = !flashTags.includes('foreground="#ffffff"');
        const lighter = (a, b) => {{
          for (let o = 0; o < 6; o += 2) {{
            if (parseInt(a.slice(o, o + 2), 16) <= parseInt(b.slice(o, o + 2), 16)) return false;
          }}
          return true;
        }};
        const allLighter = flashTags.length === baseTags.length &&
          flashTags.every((tag, i) => lighter(tag.slice(13, 19), baseTags[i].slice(13, 19)));
        const peakChanged = peakMarkup !== CLUTTER_MARKUP_PREFIX + base;
        const restoredMarkup = activeTile().clutter_text.markup;
        button._activeSessions = new Set();
        button._syncSessionFlash();
        const stopped = timers.size;
        button.stopSessionFlash();
        clock = 1120 + 3600;
        const staleKeys = [...readActiveAgentSessions(clock)].join(',');
        print(JSON.stringify({{keys, timerCount, tickMs, mixes, conts, inactiveMix, inactiveMarkup,
          nonePureWhite, allLighter, peakChanged, restoredMarkup, stopped, staleKeys,
          flashId: button._sessionFlashId, peak: SESSION_FLASH_WHITE_MIX, period: SESSION_FLASH_PERIOD_MS}}));
    "##
    );
    let result = run_gjs(&[snippets], &probe);
    assert_eq!(result["keys"], "antigravity,codex:1,opencode,vibe");
    assert_eq!(result["timerCount"], 1);
    assert_eq!(result["tickMs"], 50, "the pulse repaints every 50 ms, not once per second");
    let mixes: Vec<f64> = result["mixes"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let expected = [0.0, 0.175, 0.35, 0.175, 0.0];
    assert_eq!(mixes.len(), expected.len());
    for (got, want) in mixes.iter().zip(expected.iter()) {
        assert!((got - want).abs() < 1e-9, "smooth cosine pulse expected {expected:?}, got {mixes:?}");
    }
    assert_eq!(result["conts"], serde_json::json!([true, true, true, true]));
    assert_eq!(result["peak"], 0.35);
    assert_eq!(result["period"], 2000);
    assert_eq!(result["nonePureWhite"], true, "the crest must not go pure white");
    assert_eq!(result["allLighter"], true, "every channel lightens at the crest: {}", result["whiteMarkup"]);
    assert_eq!(result["peakChanged"], true);
    assert_eq!(result["inactiveMix"], 0.0, "inactive tiles never lighten");
    let inactive = result["inactiveMarkup"].as_str().unwrap();
    assert!(
        inactive.ends_with("43</span>") && !inactive.contains("#ffffff"),
        "inactive tile keeps its exact base colors: {inactive}"
    );
    assert!(
        result["restoredMarkup"].as_str().unwrap().ends_with("43</span>") &&
            !result["restoredMarkup"].as_str().unwrap().contains("#ffffff"),
        "the pulse returns to the base markup at the wave trough"
    );
    assert_eq!(result["stopped"], 0);
    assert_eq!(result["staleKeys"], "");
    assert_eq!(result["flashId"], 0);
    println!("None");
}
