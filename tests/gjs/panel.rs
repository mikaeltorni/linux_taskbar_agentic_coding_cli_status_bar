//! Status panel/menu provider visibility and routing tests.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

#[test]
pub fn panel_shows_only_rate_chips_and_merged_total() {
    let source =
        extension_source("acc-model-status@local");
    let empty = extract_method(&source, "_renderEmpty");
    let rates = extract_method(&source, "_renderPanelHarnessRates");
    let total = extract_method(&source, "_renderTotalCount");
    assert!(
        !source.contains("_renderProvider"),
        "provider logo segments are gone from the panel bar"
    );
    assert!(
        segment_add_child_classes(&empty).is_empty() && !empty.contains("this._box.add_child"),
        "empty state draws nothing in the bar, only the menu note"
    );
    assert!(
        rates.contains("style_class: 'ams-rate'") && !rates.contains("St.Icon"),
        "rate chips are text-only, no provider icon"
    );
    assert!(
        rates.contains("rateChipColor") && rates.contains("segment.set_style"),
        "rate chip segment is colored inline from the measured peak (hex)"
    );
    assert!(
        rates.contains("formatUnifiedPanelRateText") && rates.contains("combinedRateSamples")
            && !source.contains("formatHarnessPanelRateText"),
        "the panel draws one chip summed across all harnesses, not one chip per harness"
    );
    assert!(
        total.contains("segment.set_style") && total.contains("CHIP_TOTAL_COLOR"),
        "merged total chip segment is colored inline in the accent color"
    );
    assert!(
        !rates.contains("ams-idle") && !total.contains("ams-idle"),
        "chips are not rendered in the grey idle color anymore"
    );
    assert!(
        total.contains("ams-count") && total.contains("!(total > 0)"),
        "merged total uses the count style and is omitted when nothing runs"
    );
    assert!(
        total.contains("totalRunning"),
        "merged total prefers the published payload total"
    );
    assert!(
        source.contains("RATE_HISTORY_FILENAME") && source.contains("saveRateHistory")
            && source.contains("readRateHistory"),
        "tok/s samples persist to the program's state data"
    );
    let refresh = extract_method(&source, "_refresh");
    let rates_at = refresh.find("this._renderPanelHarnessRates(payload, stale)").unwrap();
    let total_at = refresh.find("this._renderTotalCount(payload, stale)").unwrap();
    assert!(
        rates_at < total_at,
        "token counters render on the left, the merged total on their right"
    );
    assert!(
        refresh.contains("recordRateSamples(this._rateHistory, payload, Date.now())"),
        "every refresh measures tok/s into the persisted sample history"
    );
    assert!(
        source.contains("_syncMuteIndicator") && source.contains("_muteButton"),
        "the panel bar keeps the clickable bell indicator left of the counters"
    );
}

#[test]
/// Keep opt-in CLI taskbar segments hidden until selected.
///
/// Parameters: none.
/// Returns: None.
pub fn opt_in_clis_stay_off_the_bar_until_enabled() {
    println!("parameters=none");
    let Some(js) = agentic_results() else {
        println!("()");
        return;
    };
    // Cold start (no config file yet) must mirror the poller defaults: the
    // opt-in Claude Code, OpenRouter, and OpenCode Go segments are not drawn at
    // all.
    assert_eq!(js["cold_start_defaults"]["openrouter"], false);
    assert_eq!(js["cold_start_defaults"]["opencode_go"], false);
    assert_eq!(js["cold_start_defaults"]["cursor"], false);
    assert_eq!(js["cold_start_defaults"]["codex"], true);
    assert_eq!(js["cold_start_defaults"]["claude_code"], false);
    assert_eq!(js["cold_start_defaults"]["grok"], false);
    // An explicit opt-in brings the segment back, and an opt-out removes a
    // default-on one.
    assert_eq!(js["cold_start_opt_in"]["openrouter"], true);
    assert_eq!(js["cold_start_opt_in"]["opencode_go"], true);
    assert_eq!(js["cold_start_opt_in"]["cursor"], true);
    assert_eq!(js["cold_start_opt_in"]["claude_code"], true);
    assert_eq!(js["cold_start_opt_in"]["grok"], true);
    assert_eq!(js["cold_start_opt_out"]["grok"], false);
    let retained = &js["cursor_codex_with_grok_off"];
    assert_eq!(retained["enabled"]["codex"], true);
    assert_eq!(retained["enabled"]["cursor"], true);
    assert_eq!(retained["enabled"]["grok"], false);
    let codex_markup = retained["codex_markup"].as_str().unwrap();
    assert!(codex_markup.contains("CX1"), "{codex_markup}");
    assert!(codex_markup.contains("CX2"), "{codex_markup}");
    let cursor_markup = retained["cursor_markup"].as_str().unwrap();
    assert!(cursor_markup.contains("CRS"), "{cursor_markup}");
    assert!(cursor_markup.contains(">77<"), "{cursor_markup}");
    assert!(cursor_markup.contains(">55<"), "{cursor_markup}");
    // A non-boolean value is not an opt-in.
    assert_eq!(js["cold_start_garbage"]["openrouter"], false);

    let source = extension_source("agentic-cli-status@local");
    let code = code_only(&source);
    // The waiting-for-poller branch consults the config instead of painting a
    // placeholder for every known CLI.
    assert!(code.contains("hasVerifiedUsage(snapshot)"));
    assert!(code.contains("openrouter: false"));
    assert!(code.contains("opencode_go: false"));
    assert!(code.contains("cursor: false"));
    println!("()");
}

#[test]
pub fn systemd_unit_starts_the_rust_binary() {
    let unit = fs::read_to_string(
        repo_root()
            .join("systemd")
            .join("agentic-cli-status.service"),
    )
    .unwrap();
    assert!(unit.contains("agentic-cli-status --daemon"));
    assert!(unit.contains("EnvironmentFile=-%h/.config/agentic-cli-status/.env"));
    assert!(unit.contains("WantedBy=default.target"));
    assert!(unit.contains("StandardError=journal"));
    assert!(!unit.contains("python3"));
    assert!(!unit.contains("PYTHONPATH"));
}

#[test]
pub fn installer_delegates_readonly_routing() {
    let text = fs::read_to_string(repo_root().join("install.sh")).unwrap();
    assert!(text.contains("isc_route_readonly_args"));
    assert!(!text.contains("--list-components|--export-selection|--detect"));
}

/// Verify refresh never appends a trailing estimate while retaining menu targets.
/// Parameters: none.
/// Returns: None after all rendered panel assertions pass.
#[test]
pub fn panel_refresh_has_no_trailing_estimate() {

    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let snippets = panel_refresh_snippets(&source);
    let result = run_panel_refresh_probe(&snippets);
    assert_panel_refresh_results(&result);
    println!("None");
}

/// Collect the JS snippets for the panel refresh probe.
///
/// Parameters: source - extension JS source text.
/// Returns: the snippet list to feed the probe.
fn panel_refresh_snippets(source: &str) -> Vec<String> {
    let estimate_method = if source.contains("\n    _updatePanelTaskEstimate(") {
        format!(", {}", extract_method(source, "_updatePanelTaskEstimate"))
    } else {
        String::new()
    };
    let snippets = vec![
        format!("const methods = {{ {}{} }};", extract_method(source, "_refresh"), estimate_method),
        r#"
const emit = print; print = value => {};
let published = {updatedAt: 'fresh', providers: [{kind: 'codex', agents: [
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'estimated', label: '~2m left'}}]}]};
const recoverStalledLayout = () => false;
const readPayload = () => published;
const readWindowDisplayIds = () => new Map();
const withWindowDisplayIds = payload => payload;
const readPermanentWindowIds = () => new Map();
const withPermanentWindowIds = payload => payload;
const scopePayloadToWindows = payload => payload;
const activeTaskEstimates = () => [];
const longestTaskEstimate = () => ({});
const formatPanelTaskEstimate = () => '~2m left';
const unreadCompletionCount = () => 0;
const saveUnreadStates = () => {};
const log = () => {};
const ageSeconds = () => 0;
const STALE_SECONDS = 30;
const workspaceAttentionCounts = () => [];
const panelHarnessRateRows = () => [];
const recordRateSamples = () => false;
const saveRateHistory = () => {};
const St = {Label: class {
    /** Construct an isolated estimate label.
     * Parameters: this - actor receiver; options - label properties.
     * Returns: undefined.
     */
    constructor(options) {
        print(`this=${this}, options=${JSON.stringify(options)}`);
        Object.assign(this, options);
        print(undefined);
    }
    add_style_class_name = () => {};
    remove_style_class_name = () => {};
}};
const Clutter = {ActorAlign: {CENTER: 0}};
"#.into(),
    ];
    snippets
}

/// Run the gjs panel refresh probe and return its result value.
///
/// Parameters: snippets - JS snippets to evaluate.
/// Returns: the probe result value.
fn run_panel_refresh_probe(snippets: &[String]) -> serde_json::Value {
    let result = run_gjs(
        snippets,
        r#"
const box = {children: [], add_child: child => box.children.push(child), destroy_all_children: () => {box.children = [];}};
const menu = {isOpen: false, target: {}, removeAll: () => {menu.target = {};}};
const button = Object.assign({_file: {get_parent: () => ({get_child: () => ({})})}, _box: box, menu,
    _taskRows: new Map(), _unreadStates: new Map(), _unreadCount: 0,
    _openWindowDescriptors: () => [], _renderHarnessRates: () => {},
    _renderPanelHarnessRates: payload => { if (payload?.providers?.length) box.add_child({style_class: 'ams-rate'}); },
    _renderMenu: () => {}, _renderEmpty: () => {},
    _syncRunClockTimer: () => {}, _updateTaskRows: () => {},
    // The panel bell itself is covered by tests/muted_bell.rs; keep box indexes stable here.
    _syncMuteIndicator: () => {},
    _renderTotalCount: payload => { if (payload?.providers?.length) box.add_child({style_class: 'ams-count'}); },
    _updatePanelProgress: () => {}}, methods);
button._refresh();
const initial = box.children.map(child => child.style_class);
menu.isOpen = true;
const target = menu.target;
button._refresh();
const sameTarget = menu.target === target;
const open = box.children.map(child => child.style_class);
published = null;
button._refresh();
const missing = box.children.map(child => child.style_class);
menu.isOpen = false;
published = {providers: []};
button._refresh();
const empty = box.children.map(child => child.style_class);
emit(JSON.stringify({initial, open, missing, empty, sameTarget}));
"#,
    );
    result
}

/// Assert the box children across refresh states from the probe result.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_panel_refresh_results(result: &serde_json::Value) {
    assert_eq!(
        result,
        &serde_json::json!({"initial": ["ams-rate", "ams-count"], "open": ["ams-rate", "ams-count"],
        "missing": ["ams-rate", "ams-count"], "empty": [], "sameTarget": true})
    );
}


/// Verify the status menu lets normal Shell shortcuts through while open.
///
/// Parameters: none.
/// Returns: None.
#[test]
pub fn status_menu_hotkeys_remain_available_when_open() {
    println!("parameters=none");
    let source = extension_source("acc-model-status@local");
    let helper = extract_function(&source, "setStatusMenuActionMode");
    let result = run_gjs(
        &[helper],
        r#"
const traces = [];
const print = (...values) => traces.push(values);
const Shell = {ActionMode: {NORMAL: 1, POPUP: 2}};
const manager = {_grabParams: {actionMode: Shell.ActionMode.POPUP}};
setStatusMenuActionMode(manager, true, Shell.ActionMode.POPUP);
const openMode = manager._grabParams.actionMode;
setStatusMenuActionMode(manager, false, Shell.ActionMode.POPUP);
globalThis.print(JSON.stringify({openMode, closedMode: manager._grabParams.actionMode, traces}));
"#,
    );
    assert_eq!(result["openMode"], 3);
    assert_eq!(result["closedMode"], 2);
    assert!(
        source.contains("setStatusMenuActionMode(menuManager, isOpen, this._statusMenuActionMode)")
    );
    assert!(
        source
            .find("this.menu.connect('open-state-changed'")
            .unwrap()
            < source
                .find("Main.panel.addToStatusArea('acc-model-status'")
                .unwrap()
    );
    println!("{:?}", ());
}

/// Render only providers that have successfully reported usable usage windows.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn status_panel_hides_providers_without_verified_usage() {

    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let probe = status_panel_probe(&source);
    let result = run_status_panel_probe(&probe);
    assert_status_panel_results(&result);
    println!("None");
}

/// Build the JS probe text for the status panel visibility render.
///
/// Parameters: source - extension JS source text.
/// Returns: the probe JS text.
fn status_panel_probe(source: &str) -> String {
    let render = extract_method(source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment", "setTileMarkup", "needsSignIn",
        "appendCodexInstanceMenuSections", "cliMenuTitle"]
        .iter()
        .map(|name| extract_function(source, name))
        .collect::<Vec<_>>()
        .join("\n");
    let availability = format!(
        "{}\n{}\n{}",
        extract_function(source, "hasVerifiedUsage"),
        extract_function(source, "verifiedCodexSnapshot"),
        extract_function(source, "statusIsCurrent")
    );
    let panel_divider = extract_constant(source, "PANEL_DIVIDER");
    let probe = format!(
        r#"
        {availability}
        const CLUTTER_MARKUP_PREFIX = '';
        const NEUTRAL_COLOR = '#999';
        {panel_divider}
        const GLib = {{get_real_time: () => 2000000000}};
        const readActiveAgentSessions = () => new Set();
        const CLI_TAGS = [['codex', 'CX'], ['claude_code', 'CC'], ['grok', 'G']];
        const DEFAULT_CLI_ENABLED = {{codex: true, claude_code: true, grok: true}};
        const readPollerConfig = () => ({{}});
        const cliEnabledFromConfig = () => DEFAULT_CLI_ENABLED;
        const PopupMenu = {{PopupMenuItem: class {{}}, PopupSeparatorMenuItem: class {{}}}};
        const updateCodexWindowTracking = () => {{}};
        const segmentMarkup = () => 'provider';
        {render_helpers}
        {render_helpers}
      class Button {{ {render} }}
        const button = new Button();
        button._codexTracking = new Map();
        button._codexTiles = new Map();
        button._renderCodexTiles = () => {{}};
        button._segments = new Map(CLI_TAGS.map(([id]) => [id, {{visible:true, clutter_text:{{set_markup:() => {{}}}}}}]));
        let sections = [];
        button.menu = {{removeAll: () => {{sections=[]}}, isEmpty: () => true, addMenuItem: () => {{}}}};
        button._syncCodexFlash = () => {{}};
        button._syncSessionFlash = () => {{}};
        button._appendForecastSection = () => {{}};
        button._appendMenuSection = name => sections.push(name);
        const read = () => Object.fromEntries([...button._segments].map(([id, label]) => [id, label.visible]));
        button.render(null); const absent = read();
        button.render({{generated_at:2000, clis: {{codex: {{available:true}}, claude_code: {{available:false}}, grok: {{available:true}}}}}});
        const present = read(), validSections = sections;
        button.render({{generated_at:2000, clis: {{codex: {{available:false}}, claude_code: {{available:false}}, grok: {{available:false}}}}}});
        const invalid = read();
        button.render({{generated_at:1, clis: {{codex: {{available:true}}}}}});
        const stale = read();
        button.render({{generated_at:2050, clis: {{codex: {{available:true}}}}}});
        const future = read();
        button.render({{generated_at:2000, clis: {{codex: {{available:true}}}}}});
        print(JSON.stringify({{absent, present, sections:validSections, invalid, stale, future, recovered:read()}}));
    "#
    );
    probe
}

/// Run the gjs status panel probe and return its result map.
///
/// Parameters: probe - probe JS text.
/// Returns: the probe result value.
fn run_status_panel_probe(probe: &str) -> serde_json::Value {
    run_gjs(&[], probe)
}

/// Assert the visible sections and panel lines from the probe result.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_status_panel_results(result: &serde_json::Value) {
    assert_eq!(
        result["absent"],
        serde_json::json!({"codex":false,"claude_code":false,"grok":false})
    );
    assert_eq!(
        result["present"],
        serde_json::json!({"codex":true,"claude_code":false,"grok":true})
    );
    assert_eq!(result["sections"], serde_json::json!(["Codex", "Grok CLI"]));
    assert_eq!(
        result["invalid"],
        serde_json::json!({"codex":false,"claude_code":false,"grok":false})
    );
    assert_eq!(
        result["stale"],
        serde_json::json!({"codex":false,"claude_code":false,"grok":false})
    );
    assert_eq!(
        result["future"],
        serde_json::json!({"codex":false,"claude_code":false,"grok":false})
    );
    assert_eq!(
        result["recovered"],
        serde_json::json!({"codex":true,"claude_code":false,"grok":false})
    );
}


/// Keep verified Codex accounts visible even if another account cannot report usage.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn status_panel_filters_codex_accounts_independently() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let render = extract_method(&source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment", "setTileMarkup",
        "appendCodexInstanceMenuSections", "cliMenuTitle"]
        .iter()
        .map(|name| extract_function(&source, name))
        .collect::<Vec<_>>()
        .join("\n");
    let availability = format!(
        "{}\n{}\n{}",
        extract_function(&source, "hasVerifiedUsage"),
        extract_function(&source, "verifiedCodexSnapshot"),
        extract_function(&source, "statusIsCurrent")
    );
    let probe = format!(
        r#"
        {availability}
        let now = 2000;
        const GLib = {{get_real_time: () => now * 1000000}};
        const readActiveAgentSessions = () => new Set();
        const CLI_TAGS = [['codex', 'CX']];
        const PopupMenu = {{PopupSeparatorMenuItem: class {{}}}};
        const updateCodexWindowTracking = () => {{}};
        const codexInstanceTitle = x => `CX${{x.id}}`;
        {render_helpers}
        {render_helpers}
      class Button {{ {render} }}
        const button = new Button();
        let painted = '', sections = [];
        const label = {{visible:false}};
        button._segments = new Map([['codex',label]]); button._codexTracking = new Map();
        button._codexTiles = new Map();
        button._renderCodexTiles = s => {{ painted = s.instances.map(x => x.id).join(','); }};
        button._syncCodexFlash = () => {{}}; button._syncSessionFlash = () => {{}}; button._appendForecastSection = () => {{}};
        button._appendMenuSection = name => sections.push(name);
        button.menu = {{removeAll:()=>{{}}, isEmpty:()=>true, addMenuItem:()=>{{}}}};
        const good = id => ({{id, available:true, observed_at:1999, windows:[{{used_percent:0}}]}});
        const snapshot = {{generated_at:2000, clis:{{codex:{{enabled:true, error:'unavailable', instances:[good(1),good(2),{{id:3,error:'login required',windows:[]}},{{...good(4),available:false,authenticated:false}},{{...good(5),available:false,stale:true}}]}}}}}};
        button.render(snapshot, {{2: 2010}});
        const beforeReset = sections;
        sections = [];
        now = 2010;
        button.render(snapshot);
        print(JSON.stringify({{visible:label.visible, painted, beforeReset, sections}}));
    "#
    );
    let result = run_gjs(&[], &probe);
    assert_eq!(result["visible"], true);
    assert_eq!(result["painted"], "1,2");
    assert_eq!(result["beforeReset"], serde_json::json!(["CX1"]));
    assert_eq!(result["sections"], serde_json::json!(["CX1", "CX2"]));
    println!("None");
}

/// Omit projected exhaustion suffixes from Codex instance popup rows.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn codex_menu_omits_exhaustion_projections() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _appendMenuSection(", "\n    _appendMenuSection("),
        "_appendMenuSection",
    );
    let mut helpers = Vec::new();
    if source.contains("function exhaustionText(") {
        helpers.push(extract_function(&source, "exhaustionText"));
    }
    let probe = format!(
        r#"
        const GLib = {{ get_real_time:()=>2000000000, markup_escape_text:s=>s }};
        const PopupMenu = {{PopupMenuItem: class {{ constructor() {{ this.label={{clutter_text:{{set_markup:s=>lines.push(s)}}}}; }} }} }};
        const cliSectionHeading = n=>n, creditDetailText = ()=>'', percentLeft = ()=>80,
          resetPassed = ()=>false, resetsText = ()=>' — resets later', codexWindowTitle = ()=>'5h',
          percentColor = ()=>'green';
        let lines=[]; class Button {{ {method} }}
        const button=new Button(); button.menu={{addMenuItem:()=>{{}}}};
        const active={{exhaustion_state:'active', exhaustion_at:2480, exhaustion_seconds:480, exhaustion_valid_until:2020}};
        const variants={{active, idle:{{exhaustion_state:'idle'}}, expired:{{...active, exhaustion_valid_until:2000}},
          flat:{{exhaustion_state:'estimating'}}, legacy:{{exhaustion_state:'active', exhaustion_seconds:480}},
          afterReset:{{...active, exhaustion_state:'after_reset', exhaustion_seconds:null}}}};
        for (const [name, window] of Object.entries(variants)) {{
          button._appendMenuSection('Codex [1]',{{windows:[{{label:'5h', ...window}}]}});
          variants[name]=lines.pop();
        }}
        print(JSON.stringify(variants));
    "#
    );
    let result = run_gjs(&helpers, &probe);
    for key in ["active", "idle", "expired", "flat", "legacy", "afterReset"] {
        let line = result[key].as_str().unwrap();
        assert!(
            !line.contains("limit in") && !line.contains("not expected before reset"),
            "{key} should omit exhaustion suffix: {line}"
        );
        assert_eq!(
            line,
            "   5h: <span foreground=\"green\">80% left</span> — resets later",
            "{key}: {result}"
        );
    }
    assert!(
        !source.contains("function exhaustionText("),
        "extension.js should not retain unused exhaustionText helper"
    );
    println!("None");
}

/// Route each account's projection into its own displayed menu section.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn status_panel_routes_each_codex_account_to_its_menu() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let helpers = [
        "hasVerifiedUsage",
        "verifiedCodexSnapshot",
        "statusIsCurrent",
    ]
    .iter()
    .map(|name| extract_function(&source, name))
    .collect::<Vec<_>>()
    .join("\n");
    let render = extract_method(&source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment", "setTileMarkup",
        "appendCodexInstanceMenuSections", "cliMenuTitle"]
        .iter()
        .map(|name| extract_function(&source, name))
        .collect::<Vec<_>>()
        .join("\n");
    let probe = format!(
        r#"
      {helpers}
      const now=Date.parse('2026-01-01T00:00:00Z')/1000;
      const GLib={{get_real_time:()=>now*1000000}}, CLI_TAGS=[['codex','CX']];
      const readActiveAgentSessions=()=>new Set();
      const PopupMenu={{PopupSeparatorMenuItem:class {{}}}}, updateCodexWindowTracking=()=>{{}},
        flashingCodexBarMarkup=()=>'', codexInstanceTitle=x=>`Codex ${{x.id}}`;
      {render_helpers}
        {render_helpers}
      class Button {{ {render} }}
      const b=new Button(), sections=[];
      b._segments=new Map([['codex',{{visible:true}}]]); b._codexTracking=new Map(); b._codexTiles=new Map();
      b._renderCodexTiles=()=>{{}};
      b._syncCodexFlash=()=>{{}}; b._syncSessionFlash=()=>{{}}; b._appendForecastSection=()=>{{}};
      b._appendMenuSection=(name, snapshot)=>sections.push([name,snapshot.windows[0].exhaustion_state]);
      b.menu={{removeAll:()=>{{}},isEmpty:()=>true,addMenuItem:()=>{{}}}};
      const account=id=>({{id,available:true,observed_at:now,windows:[{{used_percent:20,exhaustion_state:id===1?'idle':'active'}}]}});
      b.render({{generated_at:now,clis:{{codex:{{instances:[account(1),account(2)]}}}}}});
      print(JSON.stringify(sections));
    "#
    );
    assert_eq!(
        run_gjs(&[], &probe),
        serde_json::json!([["Codex 1", "idle"], ["Codex 2", "active"]])
    );
    println!("None");
}

/// Schedule fallback refreshes on restriction deadlines and poll intervals without projection wakeups.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn status_panel_schedules_restriction_and_poll_refresh() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _scheduleRefresh(", "\n    _scheduleRefresh("),
        "_scheduleRefresh",
    );
    let probe = format!(
        r#"
      let now = 2000;
      const timers = [];
      const GLib = {{
        PRIORITY_DEFAULT: 0,
        get_real_time: () => now * 1000000,
        timeout_add_seconds: (_, seconds) => timers.push(seconds * 1000),
        timeout_add: (_, milliseconds) => timers.push(milliseconds),
        source_remove: () => {{}},
      }};
      const MIN_REFRESH_SECONDS=5, DEFAULT_REFRESH_SECONDS=5, MAX_REFRESH_SECONDS=3600;
      const log=()=>{{}};
      class Extension {{ {method} }}
      const extension = new Extension();
      extension._button = {{_codexWeeklyRestrictions: {{2: 2015}}}};
      const status = {{poll_interval_seconds:600,clis:{{codex:{{instances:[
        {{windows:[{{exhaustion_valid_until:2030}}]}},
        {{windows:[{{exhaustion_valid_until:2010}}]}},
      ]}}}}}};
      extension._scheduleRefresh(status);
      now=2015;
      extension._scheduleRefresh(status);
      extension._scheduleRefresh({{clis:{{codex:{{instances:{{length:1}}, windows:{{}}}}}}}});
      print(JSON.stringify(timers));
    "#
    );
    assert_eq!(
        run_gjs(&[], &probe),
        serde_json::json!([15000, 600000, 5000])
    );
    println!("None");
}

/// Render Google Antigravity popup limit rows in the exact same format as Codex instances.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn antigravity_menu_matches_codex_limit_format() {
    println!("parameters=none");
    let source = extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _appendMenuSection(", "\n    _appendMenuSection("),
        "_appendMenuSection",
    );
    let probe = format!(r#"
        const {{ GLib: native }} = imports.gi;
        let now = 1796772600;
        const GLib = {{ get_real_time:()=>now*1000000, markup_escape_text:s=>s, DateTime:native.DateTime }};
        const PopupMenu = {{PopupMenuItem: class {{ constructor() {{ this.label={{clutter_text:{{set_markup:s=>lines.push(s)}}}}; }} }} }};
        const cliSectionHeading = n=>n, creditDetailText = ()=>'';
        let lines=[]; class Button {{ {method} }}
        const button=new Button(); button.menu={{addMenuItem:()=>{{}}}};
        const codexWindows = [
          {{label:'5h', used_percent:20, resets_at:now+7200, exhaustion_state:'active', exhaustion_at:now+480, exhaustion_valid_until:now+20}},
          {{label:'week', used_percent:35, resets_at:1797386400, exhaustion_state:'after_reset', exhaustion_at:1797390000, exhaustion_valid_until:now+20}},
        ];
        const antigravityWindows = [
          {{label:'5h', used_percent:20, resets_at:now+7200}},
          {{label:'week', used_percent:35, resets_at:1797386400}},
          {{label:'Claude/GPT 5h', used_percent:20, resets_at:now+7200}},
          {{label:'Claude/GPT week', used_percent:35, resets_at:1797386400}},
        ];
        button._appendMenuSection('Codex [1]', {{windows: codexWindows}});
        const codex = lines.splice(0);
        button._appendMenuSection('Google Antigravity', {{windows: antigravityWindows}});
        const antigravity = lines.splice(0);
        now += 7200;
        button._appendMenuSection('Google Antigravity', {{windows: antigravityWindows}});
        const rolled = lines.splice(0);
        print(JSON.stringify({{codex, antigravity, rolled}}));
    "#);
    let constants = ["GRADIENT_FULL_RGB", "GRADIENT_MID_RGB", "GRADIENT_LOW_RGB", "EMPTY_COLOR"]
        .map(|name| extract_constant(&source, name));
    let mut snippets: Vec<String> = constants.into();
    for name in [
        "resetPassed",
        "percentLeft",
        "creditBlocked",
        "fiveHourExhaustedWindow",
        "percentColor",
        "resetClock",
        "resetDate",
        "resetCountdown",
        "resetsText",
        "codexWindowTitle",
    ] {
        snippets.push(extract_function(&source, name));
    }
    if source.contains("function exhaustionText(") {
        snippets.push(extract_function(&source, "exhaustionText"));
    }
    let result = run_gjs(&snippets, &probe);
    let codex_5h = result["codex"][0].as_str().unwrap();
    let codex_week = result["codex"][1].as_str().unwrap();
    let ag_5h = result["antigravity"][0].as_str().unwrap();
    let ag_week = result["antigravity"][1].as_str().unwrap();
    assert!(
        codex_5h.contains(" — 2h0m · resets "),
        "5h menu row should include AFK-style countdown: {codex_5h}"
    );
    assert!(
        codex_week.contains(" — 7d2h · resets "),
        "week menu row should include AFK-style countdown: {codex_week}"
    );
    assert!(
        ag_5h.contains(" — 2h0m · resets "),
        "Antigravity 5h menu row should include AFK-style countdown: {ag_5h}"
    );
    assert!(
        ag_week.contains(" — 7d2h · resets "),
        "Antigravity week menu row should include AFK-style countdown: {ag_week}"
    );
    let ag_3p_5h = result["antigravity"][2].as_str().unwrap();
    let ag_3p_week = result["antigravity"][3].as_str().unwrap();
    assert_eq!(ag_5h, codex_5h);
    assert_eq!(ag_week, codex_week);
    assert_eq!(ag_3p_5h, codex_5h.replacen("5h:", "Claude/GPT 5h:", 1));
    assert_eq!(ag_3p_week, codex_week.replacen("week:", "Claude/GPT week:", 1));
    for line in [codex_5h, codex_week, ag_5h, ag_week, ag_3p_5h, ag_3p_week] {
        assert!(line.contains(" · resets "), "expected reset clock in {line}");
        assert!(!line.contains("resets in"), "unexpected live countdown in {line}");
        assert!(!line.contains("limit in"), "unexpected limit projection in {line}");
        assert!(!line.contains("not expected before reset"), "unexpected projection text in {line}");
    }
    for index in [0, 2] {
        let rolled = result["rolled"][index].as_str().unwrap();
        assert!(rolled.contains("100% left"), "rolled window should replenish: {rolled}");
        assert!(!rolled.contains("resets"), "rolled window should drop old reset: {rolled}");
    }
    println!("None");
}

/// Render the OpenCode Free segment: estimate marker, reset clock, exhaustion countdown.
/// Parameters: none.
/// Returns: None after the gjs probe assertions pass.
#[test]
pub fn opencode_free_segment_shows_estimate_and_reset_time() {

    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source =
        extension_source("agentic-cli-status@local");
    let (snippets, probe) = opencode_free_probe_setup(&source);
    let result = run_opencode_free_probe(&snippets, &probe);
    assert_opencode_free_results(&result);
    println!("None");
}

/// Build the snippets and probe text for the opencode free segment render.
///
/// Parameters: source - extension JS source text.
/// Returns: the snippets and probe JS text pair.
fn opencode_free_probe_setup(source: &str) -> (Vec<String>, String) {
    let (_, tags) = source.split_once("const CLI_TAGS = [").unwrap();
    let (tags, _) = tags.split_once("\n];").unwrap();
    assert!(tags.contains("['opencode_free', 'OC']"), "CLI_TAGS missing opencode_free OC entry");
    let constants = [
        "GRADIENT_FULL_RGB",
        "GRADIENT_MID_RGB",
        "GRADIENT_LOW_RGB",
        "EMPTY_COLOR",
        "NEUTRAL_COLOR",
    ]
    .map(|name| extract_constant(source, name));
    let mut snippets: Vec<String> = constants.into();
    for name in [
        "resetPassed",
        "percentLeft",
        "creditBlocked",
        "fiveHourExhaustedWindow",
        "percentColor",
        "creditBlocked",
        "resetClock",
        "resetDate",
        "resetCountdown",
        "segmentMarkup",
        "exhaustedWindowGroups",
        "segmentWindowPart",
        "opencodeFreeBarMarkup",
    ] {
        snippets.push(extract_function(source, name));
    }
    // Newer bases route grouped windows through this helper inside segmentMarkup.
    if source.contains("function windowGroupPrefix(") {
        snippets.push(extract_function(source, "windowGroupPrefix"));
    }
    let probe = r#"
        const GLib = {
          get_real_time: () => 2000 * 1000000,
          DateTime: { new_from_unix_local: () => ({ format: f => f === '%a %H:%M' ? 'Sat 14:40' : '19 Dec' }) },
        };
        const now = 2000;
        const healthy = opencodeFreeBarMarkup('OC', {
          windows: [{ label: '24h', used_percent: 25, resets_at: now + 3600, estimated: true, window_kind: 'daily-24h' }],
          free_tier: true,
        }, now);
        const exhausted = opencodeFreeBarMarkup('OC', {
          windows: [{ label: '24h', used_percent: 100, resets_at: now + 3600, estimated: true }],
        }, now);
        const generic = segmentMarkup('OC', {
          windows: [{ label: '24h', used_percent: 25, resets_at: now + 3600, estimated: true }],
        }, now);
        const genericExhausted = segmentMarkup('OC', {
          windows: [{ label: '24h', used_percent: 100, resets_at: now + 3600, estimated: true }],
        }, now);
        const noEstimate = segmentMarkup('OC', {
          windows: [{ label: 'week', used_percent: 25, resets_at: now + 3600 }],
        }, now);
        print(JSON.stringify({ healthy, exhausted, generic, genericExhausted, noEstimate }));
    "#;
    (snippets, probe.to_string())
}

/// Run the gjs opencode free segment probe and return its result map.
///
/// Parameters: snippets - JS snippets to evaluate; probe - probe JS text.
/// Returns: the probe result value.
fn run_opencode_free_probe(snippets: &[String], probe: &str) -> serde_json::Value {
    run_gjs(snippets, probe)
}

/// Assert the healthy and exhausted segment markup from the probe result.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_opencode_free_results(result: &serde_json::Value) {
    let healthy = result["healthy"].as_str().unwrap();
    assert!(healthy.contains("OC"), "tag missing: {healthy}");
    assert!(healthy.contains("~75"), "estimate marker or percent left missing: {healthy}");
    assert!(healthy.contains("Sat 14:40"), "reset clock missing: {healthy}");
    let exhausted = result["exhausted"].as_str().unwrap();
    assert!(exhausted.contains("~1h00m"), "exhausted segment should show the estimated reset countdown: {exhausted}");
    assert!(!exhausted.contains("~0"), "exhausted segment shows countdown instead of ~0: {exhausted}");
    let generic = result["generic"].as_str().unwrap();
    assert!(generic.contains("~75"), "generic segmentMarkup should mark estimates: {generic}");
    let genericExhausted = result["genericExhausted"].as_str().unwrap();
    assert!(genericExhausted.contains("~"), "estimated exhausted window keeps ~ on its reset clock: {genericExhausted}");
    assert!(genericExhausted.contains("Sat 14:40"), "exhausted non-weekly window shows reset clock: {genericExhausted}");
    let noEstimate = result["noEstimate"].as_str().unwrap();
    assert!(!noEstimate.contains("~"), "non-estimated window must not get ~: {noEstimate}");
}


/// The details menu lists the window kind and extra detail lines for OpenCode Free.
/// Parameters: none.
/// Returns: None after the gjs probe assertions pass.
#[test]
pub fn opencode_free_menu_lists_window_kind_and_detail_lines() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _appendMenuSection(", "\n    _appendMenuSection("),
        "_appendMenuSection",
    );
    let probe = r#"
        const GLib = { get_real_time: () => 2000 * 1000000, markup_escape_text: s => s };
        const PopupMenu = { PopupMenuItem: class { constructor() { this.label = { clutter_text: { set_markup: s => lines.push(s) } }; } } };
        const cliSectionHeading = n => n, creditDetailText = () => '', percentLeft = () => 75,
          resetPassed = () => false, resetsText = (e, l) => ` — resets ${l}`, codexWindowTitle = w => w.label,
          percentColor = () => 'green';
        let lines = [];
        class Button { METHOD_PLACEHOLDER }
        const button = new Button();
        button.menu = { addMenuItem: () => {} };
        button._appendMenuSection('OpenCode Free', {
          windows: [{ label: '24h', used_percent: 25, resets_at: 2003600, estimated: true }],
          window_kind: 'daily-24h',
          detail_lines: [
            'window: 24h daily (free tier) — the 5h rolling window belongs to paid OpenCode Go',
            'requests: 150/200 used in the current window',
            '~520k tokens left (estimated from yesterday: 1.3M tokens / 173 requests)',
          ],
        });
        print(JSON.stringify(lines));
    "#
    .replace("METHOD_PLACEHOLDER", &method);
    let result = run_gjs(&[], &probe);
    let lines: Vec<&str> = result.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(lines[0], "   24h: <span foreground=\"green\">~75% left</span> — resets 24h");
    assert_eq!(lines[1], "   window: daily-24h");
    assert_eq!(lines[2], "   window: 24h daily (free tier) — the 5h rolling window belongs to paid OpenCode Go");
    assert_eq!(lines[3], "   requests: 150/200 used in the current window");
    assert_eq!(lines[4], "   ~520k tokens left (estimated from yesterday: 1.3M tokens / 173 requests)");
    println!("None");
}
