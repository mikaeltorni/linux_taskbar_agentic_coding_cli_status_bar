//! Taskbar failover tile and click-target rendering tests.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

/// Verify the Alt+click / Shift+Alt+click Codex failover tile rendering and routing.
/// Parameters: none.
/// Returns: None after every failover-click assertion passes.
#[test]
pub fn codex_failover_click_tiles() {

    println!("parameters=none");
    let Some(js) = agentic_results() else {
        println!("None");
        return;
    };
    assert_failover_tile_markup(&js);
    assert_failover_flash_and_consts(&js);
    assert_panel_click_source();
    println!("None");
}

/// Assert failover arrows, tile tags, and headings from the probe results.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_failover_tile_markup(js: &serde_json::Value) {

    assert_failover_arrow_values(js);
    assert_failover_tile_values(js);
    println!("None");
}

/// Assert the failover arrow span values from the probe results.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_failover_arrow_values(js: &serde_json::Value) {
    assert_eq!(
        js["failover_arrow_set"],
        "<span foreground=\"#9a9996\">→CX1</span>"
    );
    assert_eq!(js["failover_arrow_off"], "");
    assert_eq!(js["failover_arrow_null"], "");
    assert_eq!(
        js["failover_arrow_string"],
        "<span foreground=\"#9a9996\">→CX2</span>"
    );
}

/// Assert the tile markup, click argv, and menu suffix values.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_failover_tile_values(js: &serde_json::Value) {
    let tile = js["tile_with_failover"].as_str().unwrap();
    assert!(tile.contains(">CX2 "), "tile tag missing: {tile}");
    assert!(tile.contains("→CX1"), "failover arrow missing: {tile}");
    assert!(tile.contains(">43<"), "remaining percent missing: {tile}");
    assert!(
        !tile.contains(">5h<"),
        "tile must hide the 5h marker even on an armed route: {tile}"
    );
    let plain = js["tile_without_failover"].as_str().unwrap();
    assert!(plain.contains(">CX1 "), "{plain}");
    assert!(!plain.contains("→"), "unexpected failover arrow: {plain}");
    let blockedTile = js["tile_blocked_hides_failover"].as_str().unwrap();
    assert!(blockedTile.contains(">CX2 "), "blocked tile tag missing: {blockedTile}");
    assert!(
        !blockedTile.contains("→"),
        "red (blocked) tile must hide the failover arrow: {blockedTile}"
    );
    let unblockedTile = js["tile_unblocked_keeps_failover"].as_str().unwrap();
    assert!(
        unblockedTile.contains("→CX1"),
        "unblocked tile must keep the failover arrow: {unblockedTile}"
    );
    let combined = js["combined_bar_with_failover"].as_str().unwrap();
    assert!(
        combined.contains(">CX2 ") && combined.contains("→CX1"),
        "{combined}"
    );
    assert_eq!(js["click_hit_second_tile"], "2");
    assert_eq!(js["click_argv_low"][2], "account-5h");
    assert_eq!(js["menu_suffix_5h"], " — 5h failover");
    assert_eq!(js["menu_suffix_weekly_only"], "");
    assert_eq!(js["menu_suffix_self_target"], "");
    assert_eq!(js["menu_suffix_no_target"], "");
    assert_eq!(
        js["heading_5h_failover"],
        "Codex [2] main * → CX1 — 5h failover (team) — 2 resets available"
    );
    assert_eq!(
        js["heading_weekly_only"],
        "Codex [2] main * → CX1 (team) — 2 resets available"
    );
    assert_eq!(js["click_hit_first_tile_edge"], "1");
    assert!(js["click_miss_outside_tiles"].is_null());
    assert_eq!(
        js["click_argv_account"],
        serde_json::json!([
            "/home/x/.local/bin/agentic-cli-status",
            "codex-failover-click",
            "account",
            "2"
        ])
    );
    assert_eq!(
        js["click_argv_provider"],
        serde_json::json!([
            "/home/x/.local/bin/agentic-cli-status",
            "codex-failover-click",
            "provider", "2"
        ])
    );
    assert_eq!(js["records_apply_tag"], "VB1");
    assert!(js["records_apply_off"].is_null());
    assert_eq!(js["records_apply_int"], 2);
    assert_eq!(js["records_ignore_garbage"], 2);
    assert_eq!(js["records_apply_single_account"], "VB1");
    assert!(js["forecast_prefix_on"].as_str().unwrap().contains(">26%<"));
    assert_eq!(js["forecast_prefix_off"], "");
    assert_eq!(js["forecast_prefix_empty"], "");
    assert_eq!(js["instance_title_failover"], "Codex [2] main * → CX1");
    assert_eq!(js["failover_tag_text_int"], "CX2");
    assert_eq!(js["failover_tag_text_cx_string"], "CX3");
    assert_eq!(js["failover_tag_text_vibe"], "VB1");
    assert_eq!(js["failover_tag_text_off"], "");
    assert_eq!(
        js["failover_arrow_tag"],
        "<span foreground=\"#9a9996\">→VB1</span>"
    );
    assert_eq!(js["instance_title_failover_tag"], "Codex [2] main * → VB1");
}


/// Assert the static idle marker and the recorded constants from the probe results.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_failover_flash_and_consts(js: &serde_json::Value) {
    println!("js={js}");
    let flash = js["flash_chunk_brightens_idle_full"].as_str().unwrap();
    assert!(
        flash.contains("<u><span foreground=\"#8ff0a4\">100</span></u>"),
        "idle full window must keep its color and underline: {flash}"
    );
    assert_eq!(js["mod1_mask_const"], serde_json::json!(8));
    assert_eq!(js["failover_subcommand_const"], "codex-failover-click");
    assert_eq!(js["poller_bin_const"], "agentic-cli-status");
    println!("None");
}

/// Assert the extension source wires panel clicks to the failover subcommand.
///
/// Returns: none.
fn assert_panel_click_source() {
    let source = extension_source("agentic-cli-status@local");
    assert!(source.contains("handlePanelClick(event)"));
    assert!(source.contains("global.stage.connect('captured-event'"));
    assert!(source.contains("global.stage.get_event_actor(event)"));
    assert!(source.contains("this.get_transformed_position()"));
    assert!(source.contains("state & MOD1_MASK"));
    assert!(source.contains("this.menu.toggle()"));
    assert!(source.contains("codexInstanceIdAtX(tiles, x)"));
    assert!(source.contains("track_hover = false"));
    assert!(source.contains("acs-tile"));
    assert!(source.contains("Gio.Subprocess.new(argv"));
    assert!(source.contains(
        "Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE"
    ));
    assert!(source.contains("proc.communicate_utf8_async("));
    assert!(source.contains("applyFailoverRecords("));
    assert!(source.contains("this.render(this._codexStatus)"));
}


/// Verify only the saved CX account is underlined by the real tile renderer.
/// Parameters: none.
/// Returns: None after the renderer and stylesheet assertions pass.
#[test]
pub fn cx_priority_tile_rendering() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _renderCodexTiles(", "\n    _renderCodexTiles("),
        "_renderCodexTiles",
    );
    let panel_divider = extract_constant(&source, "PANEL_DIVIDER");
    let clutter_prefix = extract_constant(&source, "CLUTTER_MARKUP_PREFIX");
    let helpers = ["resetPassed", "percentLeft", "fiveHourExhaustedWindow", "fiveHourFailsafeWindow", "setTileMarkup"]
        .iter()
        .map(|name| extract_function(&source, name))
        .collect::<Vec<_>>();
    let probe = format!(
        r#"
        const NEUTRAL_COLOR = '#999';
        {panel_divider}
        {clutter_prefix}
        const Clutter = {{ActorAlign: {{CENTER: 1, FILL: 2}}, BinLayout: class {{}}}};
        const St = {{Widget: class {{
          children = [];
          constructor(options) {{ Object.assign(this, options); }}
          add_child = item => this.children.push(item);
        }}, Label: class {{
          constructor(options) {{ Object.assign(this, options); }}
          connect() {{}}
          clutter_text = {{set_markup() {{}}, get_layout: () => ({{get_pixel_extents: () => [{{height: 10}}]}})}};
        }}}};
        const codexForecastPrefixMarkup = () => '';
        const codexInstanceTileMarkup = () => '';
        let savedPriority = '2';
        const readCodexPriority = () => savedPriority;
        class Button {{ {method} }}
        const button = new Button();
        let painted = [];
        button._segments = new Map([['codex', {{remove_all_children: () => painted = [],
          add_child: actor => painted.push(actor)}}]]);
        button._codexTiles = new Map();
        const snapshot = {{selected: 1, instances: [{{id: 1}}, {{id: 2}}]}};
        button._renderCodexTiles(snapshot, null, 0, false);
        const first = [...button._codexTiles.values()].map(tile => tile.style_class);
        savedPriority = '1';
        button._renderCodexTiles(snapshot, null, 0, false);
        const second = [...button._codexTiles.values()].map(tile => tile.style_class);
        savedPriority = '';
        button._renderCodexTiles(snapshot, null, 0, false);
        const cleared = [...button._codexTiles.values()].map(tile => tile.style_class);
        button._blockedCodexAccounts = new Set(['2']);
        savedPriority = '2';
        button._renderCodexTiles(snapshot, null, 0, false);
        const line = painted.at(-1).children?.[1]?.style_class ?? null;
        const selectable = button._codexTiles.get('2').reactive;
        print(JSON.stringify({{first, second, cleared, line, selectable}}));
    "#
    );
    let result = run_gjs(&helpers, &probe);
    assert_eq!(result["first"], serde_json::json!(["acs-segment acs-tile", "acs-segment acs-tile acs-cx-priority"]));
    assert_eq!(result["second"], serde_json::json!(["acs-segment acs-tile acs-cx-priority", "acs-segment acs-tile"]));
    assert_eq!(result["cleared"], serde_json::json!(["acs-segment acs-tile", "acs-segment acs-tile"]));
    assert_eq!(result["line"], "acs-cx-weekly-strike");
    assert_eq!(result["selectable"], false);
    let css =
        fs::read_to_string(repo_root().join("agentic-cli-status@local/stylesheet.css")).unwrap();
    assert!(css.contains(".acs-tile.acs-cx-priority {\n  box-shadow: inset 0 -2px 0 #38d6c6;"));
    assert!(css.contains("rgba(255, 60, 60, 0.4)"));
    println!("None");
}

/// Verify the red strike covers any CX tile below 5% left on 5h (even without failover_on_5h).
/// Parameters: none.
/// Returns: None after the tile renderer assertions pass.
#[test]
pub fn five_hour_strike_marks_any_low_5h_instance() {

    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _renderCodexTiles(", "\n    _renderCodexTiles("),
        "_renderCodexTiles",
    );
    let panel_divider = extract_constant(&source, "PANEL_DIVIDER");
    let clutter_prefix = extract_constant(&source, "CLUTTER_MARKUP_PREFIX");
    let helpers = ["resetPassed", "percentLeft", "fiveHourExhaustedWindow", "fiveHourFailsafeWindow", "setTileMarkup"]
        .iter()
        .map(|name| extract_function(&source, name))
        .collect::<Vec<_>>();
    let probe = five_hour_strike_probe(&panel_divider, &clutter_prefix, &method);
    let result = run_five_hour_strike_probe(&helpers, &probe);
    assert_five_hour_strike_results(&result);
    println!("None");
}

/// Build the JS probe text for the 5h strike tile render.
///
/// Parameters: panel_divider, clutter_prefix - extracted constants; method - extracted tile method.
/// Returns: the probe JS text.
fn five_hour_strike_probe(panel_divider: &str, clutter_prefix: &str, method: &str) -> String {
    let probe = format!(
        r#"
        const NEUTRAL_COLOR = '#999';
        {panel_divider}
        {clutter_prefix}
        const Clutter = {{ActorAlign: {{CENTER: 1, FILL: 2}}, BinLayout: class {{}}}};
        const St = {{Widget: class {{
          children = [];
          constructor(options) {{ Object.assign(this, options); }}
          add_child = item => this.children.push(item);
        }}, Label: class {{
          constructor(options) {{ Object.assign(this, options); }}
          connect() {{}}
          clutter_text = {{set_markup() {{}}, get_layout: () => ({{get_pixel_extents: () => [{{height: 10}}]}})}};
        }}}};
        const codexForecastPrefixMarkup = () => '';
        const codexInstanceTileMarkup = () => '';
        const readCodexPriority = () => '';
        class Button {{ {method} }}
        const button = new Button();
        let painted = [];
        button._segments = new Map([['codex', {{remove_all_children: () => painted = [],
          add_child: actor => painted.push(actor)}}]]);
        button._codexTiles = new Map();
        const NOW = 1000000;
        const snapshot = {{selected: 1, instances: [
          {{id: 1, windows: [{{label: '5h', used_percent: 100, resets_at: NOW + 3600}}]}},
          {{id: 2, failover_on_5h: true, windows: [{{label: '5h', used_percent: 100, resets_at: NOW + 3600}}]}},
          {{id: 3, failover_on_5h: true, windows: [{{label: '5h', used_percent: 40, resets_at: NOW + 3600}}]}},
          {{id: 4, failover_on_5h: true, windows: [{{label: '5h', used_percent: 100, resets_at: NOW - 60}}]}},
          {{id: 5, failover_on_5h: true, windows: [{{label: '5h', used_percent: 97, resets_at: NOW + 3600}}]}},
          {{id: 6, failover_on_5h: true, windows: [{{label: '5h', used_percent: 95, resets_at: NOW + 3600}}]}},
          {{id: 7, failover_on_5h: true, windows: [{{label: '5h', used_percent: 96, resets_at: NOW - 60}}]}},
          {{id: 8, failover_on_5h: false, windows: [{{label: '5h', used_percent: 97, resets_at: NOW + 3600}}]}},
        ]}};
        const strikeOf = label => {{
          const tile = painted.find(actor => actor.children?.[0] === label);
          return tile?.children?.[1]?.style_class === 'acs-cx-weekly-strike';
        }};
        button._blockedCodexAccounts = new Set();
        button._renderCodexTiles(snapshot, null, NOW, false);
        const struck = [...button._codexTiles.entries()].map(([id, label]) => [id, strikeOf(label)]);
        const reactive = [...button._codexTiles.entries()].map(([id, label]) => [id, label.reactive]);
        button._blockedCodexAccounts = new Set(['3']);
        button._renderCodexTiles(snapshot, null, NOW, false);
        const weekly = [...button._codexTiles.entries()].map(([id, label]) => [id, strikeOf(label)]);
        const weeklyReactive = [...button._codexTiles.entries()].map(([id, label]) => [id, label.reactive]);
        print(JSON.stringify({{struck, reactive, weekly, weeklyReactive}}));
    "#
    );
    probe
}

/// Run the gjs 5h strike probe and return its result map.
///
/// Parameters: helpers - JS helper snippets; probe - probe JS text.
/// Returns: the probe result value.
fn run_five_hour_strike_probe(helpers: &[String], probe: &str) -> serde_json::Value {
    run_gjs(helpers, probe)
}

/// Assert the struck and reactive tile maps from the probe result.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_five_hour_strike_results(result: &serde_json::Value) {
    // CX1 (5h exhausted without failover_on_5h), CX2 (5h exhausted), CX5 (3% left
    // with failover_on_5h), and CX8 (3% left without failover_on_5h) are struck;
    // CX3 still has 5h budget, CX4/CX7 resets already passed, CX6 sits at 5% left.
    assert_eq!(
        result["struck"],
        serde_json::json!([["1", true], ["2", true], ["3", false], ["4", false],
                          ["5", true], ["6", false], ["7", false], ["8", true]])
    );
    // A 5h strike marks the account as limited but keeps the tile clickable.
    assert_eq!(
        result["reactive"],
        serde_json::json!([["1", true], ["2", true], ["3", true], ["4", true],
                           ["5", true], ["6", true], ["7", true], ["8", true]])
    );
    // Weekly-blocked CX3 is struck on top of the low-5h accounts, and becomes unclickable.
    assert_eq!(
        result["weekly"],
        serde_json::json!([["1", true], ["2", true], ["3", true], ["4", false],
                           ["5", true], ["6", false], ["7", false], ["8", true]])
    );
    assert_eq!(
        result["weeklyReactive"],
        serde_json::json!([["1", true], ["2", true], ["3", false], ["4", true],
                           ["5", true], ["6", true], ["7", true], ["8", true]])
    );
}


/// Verify that a Codex failover target at its 5h failover limit is struck through
/// and automatically redirected to another available instance when possible.
/// Parameters: none.
/// Returns: None after all tile markup and resolution assertions pass.
#[test]
pub fn five_hour_limited_failover_target_is_struck_and_redirected() {

    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let helpers = [
        "resetPassed",
        "percentLeft",
        "creditBlocked",
        "fiveHourExhaustedWindow",
        "fiveHourFailsafeWindow",
        "percentColor",
        "instanceTagColor",
        "failoverTagText",
        "failoverTargetMarkup",
        "resolveCodexFailoverTarget",
        "lunaReserveWindow",
        "codexLunaReserveWindow",
        "lunaReserveMarkup",
        "windowGroupPrefix",
        "segmentMarkup",
        "exhaustedWindowGroups",
        "segmentWindowPart",
        "codexInstanceTileMarkup",
    ]
    .iter()
    .map(|name| extract_function(&source, name))
    .collect::<Vec<_>>();
    let constants = [
        "GRADIENT_FULL_RGB",
        "GRADIENT_MID_RGB",
        "GRADIENT_LOW_RGB",
        "EMPTY_COLOR",
        "NEUTRAL_COLOR",
        "INSTANCE_TAG_FIRST_RGB",
        "INSTANCE_TAG_LAST_RGB",
    ]
    .iter()
    .map(|name| extract_constant(&source, name))
    .chain(std::iter::once(extract_const_block(
        &source,
        "FAILOVER_PROVIDER_COLORS",
    )))
    .collect::<Vec<_>>()
    .join("\n");
    let probe = five_hour_strike_redirect_probe(&constants);
    let result = run_five_hour_strike_redirect_probe(&helpers, &probe);
    assert_five_hour_strike_redirect_results(&result);
    println!("None");
}

/// Build the JS probe text for the struck-and-redirected tile render.
///
/// Parameters: constants - extracted JS constant block.
/// Returns: the probe JS text.
fn five_hour_strike_redirect_probe(constants: &str) -> String {
    let probe = format!(
        r#"
        {constants}
        const NOW = 1000000;
        const snapshot = {{
          selected: 3,
          instances: [
            {{id: 1, failover_target: 2, failover_on_5h: false,
              windows: [{{label: '5h', used_percent: 81, resets_at: NOW + 3600}},
                        {{label: 'week', used_percent: 83, resets_at: NOW + 86400}}]}},
            {{id: 2, failover_target: 1, failover_on_5h: true,
              windows: [{{label: '5h', used_percent: 97, resets_at: NOW + 3600}},
                        {{label: 'week', used_percent: 76, resets_at: NOW + 86400}}]}},
            {{id: 3, failover_target: 2, failover_on_5h: false,
              windows: [{{label: '5h', used_percent: 83, resets_at: NOW + 3600}},
                        {{label: 'week', used_percent: 13, resets_at: NOW + 86400}}]}},
          ],
        }};
        const blocked = new Set();
        const cx1Tile = codexInstanceTileMarkup(snapshot.instances[0], snapshot, 3, NOW, false, blocked, '3');
        const cx2Tile = codexInstanceTileMarkup(snapshot.instances[1], snapshot, 3, NOW, false, blocked, '3');
        const cx3Tile = codexInstanceTileMarkup(snapshot.instances[2], snapshot, 3, NOW, false, blocked, '3');
        // No other instance available (CX3 is also 5h-limited): strike CX2 with no redirect.
        const noPeerSnapshot = {{
          selected: 1,
          instances: [
            snapshot.instances[0],
            snapshot.instances[1],
            {{id: 3, failover_target: 1, failover_on_5h: true,
              windows: [{{label: '5h', used_percent: 96, resets_at: NOW + 3600}},
                        {{label: 'week', used_percent: 13, resets_at: NOW + 86400}}]}},
          ],
        }};
        const cx1NoPeer = codexInstanceTileMarkup(noPeerSnapshot.instances[0], noPeerSnapshot, 3, NOW, false, blocked, '3');
        // After CX2 resets, CX1 goes back to normal ->CX2 without strikethrough or redirect.
        const recoveredSnapshot = {{
          selected: 3,
          instances: [
            snapshot.instances[0],
            {{id: 2, failover_target: 1, failover_on_5h: true,
              windows: [{{label: '5h', used_percent: 97, resets_at: NOW - 60}},
                        {{label: 'week', used_percent: 76, resets_at: NOW + 86400}}]}},
            snapshot.instances[2],
          ],
        }};
        const cx1Recovered = codexInstanceTileMarkup(recoveredSnapshot.instances[0], recoveredSnapshot, 3, NOW, false, blocked, '3');
        print(JSON.stringify({{cx1Tile, cx2Tile, cx3Tile, cx1NoPeer, cx1Recovered}}));
        "#
    );
    probe
}

/// Run the gjs struck-redirect probe and return its result map.
///
/// Parameters: helpers - JS helper snippets; probe - probe JS text.
/// Returns: the probe result value.
fn run_five_hour_strike_redirect_probe(helpers: &[String], probe: &str) -> serde_json::Value {
    run_gjs(helpers, probe)
}

/// Assert the strike and redirect markers on each rendered tile.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_five_hour_strike_redirect_results(result: &serde_json::Value) {
    let cx1_tile = result["cx1Tile"].as_str().unwrap();
    let cx2_tile = result["cx2Tile"].as_str().unwrap();
    let cx3_tile = result["cx3Tile"].as_str().unwrap();
    let cx1_no_peer = result["cx1NoPeer"].as_str().unwrap();
    let cx1_recovered = result["cx1Recovered"].as_str().unwrap();

    assert!(cx1_tile.contains("strikethrough=\"true\"") && cx1_tile.contains("→CX2"),
        "CX1 tile must strike through 5h-limited CX2: {cx1_tile}");
    assert!(cx1_tile.contains("→CX3"),
        "CX1 tile must redirect to available CX3: {cx1_tile}");
    assert!(!cx2_tile.contains("strikethrough=\"true\"") && cx2_tile.contains("→CX1"),
        "CX2 tile targeting healthy CX1 must not strike through: {cx2_tile}");
    assert!(cx3_tile.contains("strikethrough=\"true\"") && cx3_tile.contains("→CX2") && cx3_tile.contains("→CX1"),
        "CX3 tile targeting 5h-limited CX2 must strike through CX2 and redirect to CX1: {cx3_tile}");
    assert!(cx1_no_peer.contains("strikethrough=\"true\"") && cx1_no_peer.contains("→CX2"),
        "CX1 tile with no available peer must strike through CX2: {cx1_no_peer}");
    assert!(!cx1_no_peer.contains("→CX3"),
        "CX1 tile with no available peer must not redirect: {cx1_no_peer}");
    assert!(!cx1_recovered.contains("strikethrough=\"true\"") && cx1_recovered.contains("→CX2") && !cx1_recovered.contains("→CX3"),
        "CX1 tile after CX2 reset must restore normal ->CX2: {cx1_recovered}");
}


/// Render the screenshot's visible tiles and compare their compact dividers.
/// Parameters: none.
/// Returns: None after the visible panel sequences match.
#[test]
pub fn usage_panel_separates_visible_forecast_accounts_and_providers() {

    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let render = extract_method(&source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment", "setTileMarkup", "needsSignIn",
        "appendCodexInstanceMenuSections", "cliMenuTitle"]
        .iter()
        .map(|name| extract_function(&source, name))
        .collect::<Vec<_>>()
        .join("\n");
    let render_tiles = extract_method(
        &source.replace("\n  _renderCodexTiles(", "\n    _renderCodexTiles("),
        "_renderCodexTiles",
    );
    let panel_divider = extract_constant(&source, "PANEL_DIVIDER");
    let clutter_prefix = extract_constant(&source, "CLUTTER_MARKUP_PREFIX");
    let probe = usage_panel_probe(&render, &render_helpers, &render_tiles, &panel_divider, &clutter_prefix);
    let result = run_usage_panel_probe(&probe);
    assert_usage_panel_results(&result);
    println!("None");
}

/// Build the JS probe text for the usage panel separation render.
///
/// Parameters: render - extracted render method; render_helpers, render_tiles - helper snippets; panel_divider, clutter_prefix - extracted constants.
/// Returns: the probe JS text.
fn usage_panel_probe(render: &str, render_helpers: &str, render_tiles: &str, panel_divider: &str, clutter_prefix: &str) -> String {
    let probe = format!(
        r#"
        const NEUTRAL_COLOR = '#999';
        {panel_divider}
        {clutter_prefix}
        const CLI_TAGS = [['codex', 'CX'], ['claude_code', 'CC'], ['vibe', 'VB']];
        const Clutter = {{ActorAlign: {{CENTER: 1}}}};
        const GLib = {{get_real_time: () => 2000000000}};
        const readActiveAgentSessions = () => new Set();
        const Label = class {{
          constructor(options) {{ Object.assign(this, options); }}
          connect() {{}}
          clutter_text = {{set_markup: value => {{ this.markup = value; }}}};
        }};
        const St = {{Label}};
        const codexForecastPrefixMarkup = forecast => forecast?.enabled ? '22%-40%' : '';
        const colors = ['#7ec8ff', '#9390f4', '#a856e8'];
        const codexInstanceTileMarkup = instance =>
          `<span foreground="${{colors[instance.id - 1]}}">CX${{instance.id}}</span>`;
        const flashCodexInstanceChunk = markup => markup;
        const codexInstanceTitle = instance => 'Codex ' + instance.id;
        const readCodexPriority = () => '';
        const statusIsCurrent = status => !!status;
        const hasVerifiedUsage = snapshot => snapshot?.available;
        const verifiedCodexSnapshot = snapshot => hasVerifiedUsage(snapshot) ? snapshot : null;
        const updateCodexWindowTracking = () => {{}};
        const segmentMarkup = (tag, snapshot) => tag + ' ' + snapshot.left;
        {render_helpers}
        class Button {{ {render} {render_tiles} }}
        const button = new Button();
        button._codexTracking = new Map();
        button._codexTiles = new Map();
        button._syncCodexFlash = () => {{}};
        button._syncSessionFlash = () => {{}};
        button._appendForecastSection = () => {{}};
        button._appendMenuSection = () => {{}};
        button.menu = {{removeAll: () => {{}}, isEmpty: () => true}};
        const children = [];
        button._segments = new Map([
          ['codex', {{remove_all_children: () => {{children.length = 0;}}, add_child: x => children.push(x)}}],
          ['claude_code', new Label()], ['vibe', new Label()],
        ]);
        for (const id of ['claude_code', 'vibe'])
          button._segments.get(id)._divider = {{markup: PANEL_DIVIDER}};
        const accounts = {{available: true, instances: [{{id: 1}}, {{id: 2}}, {{id: 3}}]}};
        const status = (codex, forecast, claude, vibe) => ({{
          codex_reset_forecast: {{enabled: forecast}},
          clis: {{codex, claude_code: {{available: claude, left: 50}}, vibe: {{available: vibe, left: 84}}}},
        }});
        const draw = value => {{
          button.render(value);
          return [...button._segments.entries()].flatMap(([id, actor]) =>
            !actor.visible ? [] : id === 'codex' ? children.map(tile => tile.markup) : [actor._divider.visible ? actor._divider.markup : '', actor.markup])
            .join('').replace(/<[^>]*>/g, '').trim();
        }};
        const forecastAndAccounts = draw(status(accounts, true, false, true));
        const accountMarkup = [...button._codexTiles.values()].map(tile => tile.markup);
        print(JSON.stringify({{accountMarkup, lines: [
          forecastAndAccounts,
          draw(status(accounts, false, false, false)),
          draw(status(null, true, false, true)),
          draw(status(null, false, true, true)),
          draw({{clis: {{vibe: {{enabled: true, available: false, authenticated: false, left: '–'}}}}}}),
          draw({{clis: {{vibe: {{enabled: false, available: false, authenticated: false, left: '–'}}}}}}),
        ]}}));
        "#
    );
    probe
}

/// Run the gjs usage panel probe and return its result map.
///
/// Parameters: probe - probe JS text.
/// Returns: the probe result value.
fn run_usage_panel_probe(probe: &str) -> serde_json::Value {
    run_gjs(&[], probe)
}

/// Assert the account markup and panel lines from the probe result.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_usage_panel_results(result: &serde_json::Value) {
    assert_eq!(
        result["accountMarkup"],
        serde_json::json!([
            "\u{200a}<span foreground=\"#7ec8ff\">CX1</span>",
            "\u{200a}<span foreground=\"#9390f4\">CX2</span>",
            "\u{200a}<span foreground=\"#a856e8\">CX3</span>"
        ])
    );
    assert_eq!(
        result["lines"],
        serde_json::json!([
            "22%-40% | \u{200a}CX1 | \u{200a}CX2 | \u{200a}CX3 | \u{200a}VB 84",
            "CX1 | \u{200a}CX2 | \u{200a}CX3",
            "VB 84",
            "CC 50 | \u{200a}VB 84",
            "VB –",
            ""
        ])
    );
}


/// Exercise the stage-level click handler with mocked stage, event and tiles.
/// Parameters: none.
/// Returns: None after every routing assertion passes.
#[test]
pub fn codex_failover_panel_click_routing() {

    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(&source, "handlePanelClick");
    let helpers = ["codexInstanceIdAtX"]
        .iter()
        .map(|name| extract_function(&source, name))
        .collect::<Vec<_>>()
        .join("\n");
    let constants = ["MOD1_MASK", "SUPER_MASK", "SHIFT_MASK", "CONTROL_MASK"]
        .iter()
        .map(|name| extract_constant(&source, name))
        .collect::<Vec<_>>()
        .join("\n");
    let probe = panel_click_routing_probe(&method, &helpers, &constants);
    let result = run_panel_click_routing_probe(&probe);
    assert_panel_click_routing_results(&result);
    println!("None");
}

/// Build the JS probe text for the stage-level panel click routing.
///
/// Parameters: method - extracted click handler method; helpers, constants - extracted JS snippets.
/// Returns: the probe JS text.
fn panel_click_routing_probe(method: &str, helpers: &str, constants: &str) -> String {    format!(
        r#"
        {constants}
        {helpers}
        const Clutter = {{EventType: {{BUTTON_PRESS: 1}}, EVENT_STOP: 1, EVENT_PROPAGATE: 0}};
        class Button {{ {method} }}
    "#
    )
    + PANEL_CLICK_ROUTING_PROBE_TAIL
}

/// Tail of the panel click routing probe JS (no format captures).
/// Parameters: none.
/// Returns: the raw JS text.
const PANEL_CLICK_ROUTING_PROBE_TAIL: &str = r#"
        const child = {get_parent: () => null};
        const button = new Button();
        button._segments = new Map([['codex', {visible: true}]]);
        button._codexStatus = {clis: {codex: {selected: 2}}};
        button.get_transformed_position = () => [1200, 4290];
        button.get_width = () => 400;
        button.get_height = () => 48;
        const tile1 = {get_transformed_position: () => [1200, 4290], get_width: () => 120};
        const tile2 = {get_transformed_position: () => [1330, 4290], get_width: () => 110};
        button._codexTiles = new Map([['1', tile1], ['2', tile2]]);
        button.menu = {toggles: 0, toggle() { this.toggles++; }};
        const priority = [];
        button._runCodexPriorityClick = id => priority.push(id);
        const calls = [];
        button._runCodexFailoverClick = (id, crossProvider, on5h) => calls.push([id, crossProvider, on5h]);
        const mkEvent = (button_, state, x) => ({
          type: () => 1, get_button: () => button_, get_state: () => state, get_coords: () => [x, 4298],
        });
        globalThis.global = {stage: {get_event_actor: () => child}};
        child.get_parent = () => button;
        // Plain left-click on the second tile -> single cycle of instance 2.
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1350)), true, 'plain click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 5, 1350)), true, "Ctrl Shift consumed");
        // Alt+left-click on the first tile -> cross-provider mode.
        assertEq(button.handlePanelClick(mkEvent(1, 8, 1210)), true, 'alt click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 1, 1210)), true, 'shift first tile consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 1, 1350)), true, 'shift second tile consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 1, 1325)), true, 'shift separator consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 4, 1210)), true, 'Ctrl first tile consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 4, 1350)), true, 'Ctrl second tile consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 4, 1325)), true, 'Ctrl separator consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 72, 1210)), true, 'Mod4+Alt click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 67108872, 1350)), true, 'Super+Alt click consumed');
        // Shift+Alt+left-click on the second tile -> still cross-provider mode.
        assertEq(button.handlePanelClick(mkEvent(1, 9, 1350)), true, 'shift+alt click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1325)), true, 'separator consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 8, 1325)), true, 'Alt separator consumed');
        // Provider labels use their own badge identities, even with no Codex segment.
        const vibe = {visible: true, reactive: true, _failoverTag: 'VB1',
          get_transformed_position: () => [1460, 4290], get_width: () => 55};
        const ag = {visible: true, reactive: true, _failoverTag: 'AG1',
          get_transformed_position: () => [1520, 4290], get_width: () => 75};
        button._segments.set('vibe', vibe);
        button._segments.set('antigravity', ag);
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1480)), true, 'Vibe click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1530)), true, 'AG click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 8, 1480)), true, 'Vibe Alt-click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 8, 1530)), true, 'AG Alt-click consumed');
        assertEq(button.handlePanelClick(mkEvent(1, 4, 1480)), true, 'Vibe Ctrl-click consumed');
        button._segments.get('codex').visible = false;
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1530)), true, 'AG without Codex consumed');
        button._segments.get('codex').visible = true;
        // Right-click toggles the details menu instead of any left-click.
        assertEq(button.handlePanelClick(mkEvent(3, 0, 1350)), true, 'right click consumed');
        assertEq(button.menu.toggles, 1, 'right click opened the menu');
        // Middle click is not consumed.
        assertEq(button.handlePanelClick(mkEvent(2, 0, 1350)), false, 'middle click propagates');
        // Click on another actor outside the button box is not consumed...
        child.get_parent = () => null;
        assertEq(button.handlePanelClick(mkEvent(1, 0, 5000)), false, 'foreign actor outside the box propagates');
        assertEq(button.handlePanelClick(mkEvent(3, 0, 5000)), false, 'foreign right click propagates');
        // ...but without a reported actor the button's own box still counts.
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1350)), true, 'box fallback consumes');
        child.get_parent = () => button;
        // Codex hidden -> left-click is still consumed (no native menu) but
        // cycles nothing; right-click still opens the menu.
        button._segments.get('codex').visible = false;
        const before = calls.length;
        assertEq(button.handlePanelClick(mkEvent(1, 0, 1350)), true, 'hidden codex left click consumed');
        assertEq(calls.length, before, 'hidden codex left click cycles nothing');
        assertEq(button.handlePanelClick(mkEvent(3, 0, 1350)), true, 'hidden codex right click consumed');
        assertEq(button.menu.toggles, 2, 'right click still opens the menu');
        function assertEq(a, b, msg) { if (a !== b) throw Error(msg + ': ' + a + ' != ' + b); }
        print(JSON.stringify({calls, priority, toggles: button.menu.toggles}));
"#;


/// Run the gjs click-routing probe and return its result map.
///
/// Parameters: probe - probe JS text.
/// Returns: the probe result value.
fn run_panel_click_routing_probe(probe: &str) -> serde_json::Value {
    run_gjs(&[], probe)
}

/// Assert the routed calls, priority order, and menu toggles.
///
/// Parameters: result - probe result value.
/// Returns: none.
fn assert_panel_click_routing_results(result: &serde_json::Value) {
    assert_eq!(
        result["calls"],
        serde_json::json!([["2", false, false], ["2", false, true], ["1", true, false], ["1", true, true], ["2", true, true], ["2", true, false], ["VB1", true, false], ["AG1", true, false], ["2", false, false]])
    );
    assert_eq!(result["priority"], serde_json::json!(["1", "2", "1", "2"]));
    assert_eq!(result["toggles"], serde_json::json!(2));
}

