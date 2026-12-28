//! Status bar rendering: gradients, credits, rate history, badges.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

/// Execute the agentic extension rendering helpers with public snapshot fixtures.
/// Parameters: none.
/// Returns: JSON probe results, or None when GJS is unavailable.
pub fn agentic_results() -> Option<Value> {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return None;
    }
    let source = extension_source("agentic-cli-status@local");
    let snippets = agentic_result_snippets(&source);
    let probe = include_str!("../extension_color_probe.js");
    let result = Some(run_gjs(&snippets, probe));
    println!("{result:?}");
    result
}

/// Names of the JS constants extracted for the gjs color probe.
///
/// Parameters: none.
/// Returns: the constant name list.
fn agentic_constant_names() -> [&'static str; 11] {
    [
        "GRADIENT_FULL_RGB",
        "GRADIENT_MID_RGB",
        "GRADIENT_LOW_RGB",
        "EMPTY_COLOR",
        "NEUTRAL_COLOR",
        "CLUTTER_MARKUP_PREFIX",
        "INSTANCE_TAG_FIRST_RGB",
        "INSTANCE_TAG_LAST_RGB",
        "MOD1_MASK",
        "POLLER_BIN",
        "CODEX_FAILOVER_SUBCOMMAND",
    ]
}

/// Names of the JS functions extracted for the gjs color probe.
///
/// Parameters: none.
/// Returns: the function name list.
fn agentic_function_names() -> [&'static str; 46] {
    [
        "resetPassed",
        "percentLeft",
        "creditBlocked",
        "fiveHourExhaustedWindow",
        "percentColor",
        "instanceTagColor",
        "resetClock",
        "resetDate",
        "resetCountdown",
        "resetsText",
        "resetAvailabilityText",
        "creditBlocked",
        "zeroBalance",
        "creditDetailText",
        "windowGroupPrefix",
        "segmentMarkup",
        "exhaustedWindowGroups",
        "segmentWindowPart",
        "lunaReserveWindow",
        "codexLunaReserveWindow",
        "lunaReserveMarkup",
        "codexBarMarkup",
        "codexBarWithForecastMarkup",
        "codexInstanceTileMarkup",
        "failoverTagText",
        "failoverTargetMarkup",
        "failover5hMenuSuffix",
        "applyFailoverRecords",
        "codexInstanceIdAtX",
        "codexFailoverClickArgv",
        "codexForecastPrefixMarkup",
        "flashCodexInstanceChunk",
        "forecastPercentMarkup",
        "forecastMenuMarkup",
        "formatForecastPercent",
        "formatForecastVolume",
        "formatPolymarketDate",
        "codexResetForecastMenuEntries",
        "openExternalUrl",
        "cursorBarMarkup",
        "cursorExtraDetailTexts",
        "isOnDemandField",
        "codexInstanceTitle",
        "codexWindowTitle",
        "cliSectionHeading",
        "cliEnabledFromConfig",
    ]
}

/// Assemble the constant, function, and CLI-tag snippets for the probe.
///
/// Parameters: source - extension JS source.
/// Returns: the snippet list passed to run_gjs.
fn agentic_result_snippets(source: &str) -> Vec<String> {
    let mut snippets: Vec<String> = agentic_constant_names()
        .iter()
        .map(|name| extract_constant(source, name))
        .collect();
    snippets.extend(agentic_function_names().iter().map(|name| extract_function(source, name)));
    let (_, tags) = source.split_once("const CLI_TAGS = [").unwrap();
    let (tags, _) = tags.split_once("\n];").unwrap();
    snippets.push(format!("const CLI_TAGS = [{tags}\n];"));
    snippets
}

/// Verify panel usage, source rows, colors, and safe links.
/// Parameters: none.
/// Returns: None after successful assertions.
#[test]
pub fn gradient_and_segments() {
    println!("parameters=none");
    let Some(js) = agentic_results() else {
        println!("None");
        return;
    };
    assert_gradient_forecast_counts(&js);
    assert_segment_markup(&js);
    assert_exhausted_weekly_segments(&js);
    assert_countdown_and_replenished(&js);
    assert_reset_detail_strings(&js);
    assert_account_and_luna_segments(&js);
    assert_forecast_bar_segments(&js);
    assert_forecast_menu(&js);
    assert_forecast_launch_behavior(&js);
    assert_instance_tags_and_titles(&js);
    assert_other_cli_segments(&js);
    assert_extension_source_markup();
    assert_cursor_segment(&js);
    println!("None");
}

/// Assert forecast counts, volume fallbacks, and gradient colors.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_gradient_forecast_counts(js: &Value) {
    assert!(js["forecast_market_counts"][1]["text"]
        .as_str()
        .unwrap()
        .contains("0: 37% · 1: 46% · 4+: 33%"));
    assert_eq!(js["missing_forecast_volume"], "");
    assert_eq!(js["invalid_forecast_volume"], "");
    assert_eq!(js["color_100"], "#8ff0a4");
    assert_eq!(js["color_1"], "#ff7b63");
    assert_eq!(js["color_0"], "#ff0000");
    assert_eq!(js["color_99"], lerp_color(99.0));
    assert_eq!(js["color_50"], lerp_color(50.0));
    assert_eq!(js["color_2"], lerp_color(2.0));
    assert_ne!(js["color_99"], js["color_100"]);
    assert_ne!(js["color_2"], js["color_1"]);
    assert_eq!(js["left_clamped"], 0);
    assert_eq!(js["dash"], "<span foreground=\"#9a9996\">CX –</span>");
    assert_eq!(
        js["errored_stale_segment"],
        "<span foreground=\"#9a9996\">CC –?</span>"
    );
}

/// Assert the merged segment Pango markup.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_segment_markup(js: &Value) {
    let segment = js["segment"].as_str().unwrap();
    assert!(segment.starts_with("<span foreground=\"#8ff0a4\">CC "));
    assert!(segment.contains(">100<") && segment.contains("#8ff0a4"));
    assert!(segment.contains("<span foreground=\"#ff7b63\">1</span>"));
    assert!(segment.contains("<span foreground=\"#ff0000\">0</span>"));
    assert!(segment.contains("<span foreground=\"#9a9996\">·</span>"));
    assert!(!segment.contains('%'));
}

/// Assert exhausted weekly segment renderings.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_exhausted_weekly_segments(js: &Value) {
    let expected_week = concat!(
        "<span foreground=\"#ff0000\">GK </span>",
        "<span foreground=\"#ff0000\">Thu 17:10</span>"
    );
    assert_eq!(js["weekly_exhausted_grok"], expected_week);
    assert_eq!(
        js["weekly_exhausted_codex"].as_str().unwrap(),
        expected_week.replace("GK", "CX")
    );
    assert!(!js["weekly_exhausted_codex"]
        .as_str()
        .unwrap()
        .contains("5h"));
    // An exhausted named group weekly (Antigravity's external Claude/GPT
    // provider) hides that group's 5h value, keeping only its red reset
    // clock, exactly like the primary weekly exhaustion above.
    let ag_3p_week_exhausted = format!(
        concat!(
            "<span foreground=\"#8ff0a4\">AG </span>",
            "<span foreground=\"#8ff0a4\">100</span>",
            "<span foreground=\"#9a9996\">·</span>",
            "<span foreground=\"{}\">39</span>",
            "<span foreground=\"#9a9996\">·</span>",
            "<span foreground=\"#ff0000\">Thu 17:10</span>"
        ),
        lerp_color(39.0)
    );
    assert_eq!(js["ag_3p_week_exhausted"].as_str().unwrap(), ag_3p_week_exhausted);
    assert_eq!(js["ag_3p_both_exhausted"].as_str().unwrap(), ag_3p_week_exhausted);
    let ag_3p_healthy = js["ag_3p_week_healthy"].as_str().unwrap();
    assert!(ag_3p_healthy.contains(&format!(
        "<span foreground=\"{}\">80</span>", lerp_color(80.0))));
    assert!(ag_3p_healthy.contains(&format!(
        "<span foreground=\"{}\">65</span>", lerp_color(65.0))));
    assert_eq!(
        js["ag_primary_week_exhausted_with_3p"].as_str().unwrap(),
        "<span foreground=\"#8ff0a4\">AG </span><span foreground=\"#ff0000\">Thu 17:10</span>"
    );
}

/// Assert countdown and replenished-window renderings.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_countdown_and_replenished(js: &Value) {
    let red_countdown = "<span foreground=\"#ff0000\">4h59m</span>";
    let separator = "<span foreground=\"#9a9996\">-</span>";
    let weekly = "<span foreground=\"#f9d05d\">41</span>";
    assert_eq!(
        js["five_hour_exhausted_codex"].as_str().unwrap(),
        format!("<span foreground=\"#ff0000\">CX </span>{red_countdown}{separator}{weekly}")
    );
    assert_eq!(
        js["five_hour_exhausted_claude"].as_str().unwrap(),
        format!("<span foreground=\"#ff0000\">CC </span>{red_countdown}{separator}{weekly}{separator}{weekly}")
    );
    assert_eq!(js["countdown_59m"], "59m");
    assert_eq!(js["countdown_60m"], "1h00m");
    assert_eq!(js["reset_passed_left_full"], 100);
    assert_eq!(js["reset_future_left_exhausted"], 0);
    assert_eq!(js["five_hour_window_exhausted"], "5h");
    assert_eq!(js["rolling_window_exhausted"], "rolling");
    assert_eq!(js["five_hour_window_budget"], serde_json::Value::Null);
    assert_eq!(js["five_hour_window_replenished"], serde_json::Value::Null);
    assert_eq!(js["five_hour_window_luna_reserve_ignored"], serde_json::Value::Null);
    assert_eq!(
        js["boot_stale_five_hour_replenished"].as_str().unwrap(),
        concat!(
            "<span foreground=\"#8ff0a4\">CX </span>",
            "<span foreground=\"#8ff0a4\">100</span>",
            "<span foreground=\"#9a9996\">·</span>",
            "<span foreground=\"#fd9f61\">18</span>"
        )
    );
    let weekly_seg = js["boot_stale_weekly_replenished"].as_str().unwrap();
    assert!(weekly_seg.contains("<span foreground=\"#8ff0a4\">100</span>"));
    assert!(weekly_seg.contains(">60<"));
    assert!(!weekly_seg.contains("#ff0000"));
}

/// Assert reset-detail suffix strings.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_reset_detail_strings(js: &Value) {
    let grok_reset = js["grok_details_reset"].as_str().unwrap();
    assert!(grok_reset.starts_with(" — resets "));
    assert_eq!(js["rounded_reset_clock"], "Sun 14:00");
    assert_eq!(js["rounded_details_reset"], " — resets Sun 14:00");
    let sub_hour = js["details_reset_sub_hour"].as_str().unwrap();
    assert!(
        sub_hour.starts_with(" — 29:45 · resets "),
        "sub-hour details reset should use MM:SS countdown: {sub_hour}"
    );
    let hours = js["details_reset_hours"].as_str().unwrap();
    assert!(
        hours.starts_with(" — 4h25m · resets "),
        "hour-scale details reset should use HhMm countdown: {hours}"
    );
    let days = js["details_reset_days"].as_str().unwrap();
    assert!(
        days.starts_with(" — 2d5h · resets "),
        "multi-day details reset should use NdMh countdown: {days}"
    );
    assert_eq!(
        js["details_reset_month_countdown"],
        " — 29d23h · resets 3 Aug"
    );
    assert_eq!(js["one_reset_available"], " — 1 reset available");
    assert_eq!(js["multiple_resets_available"], " — 2 resets available");
    assert_eq!(js["missing_resets_available"], "");
    assert_eq!(js["zero_resets_available"], " — 0 resets available");
    assert_eq!(
        js["team_instance_heading"],
        "Codex [1] (team) — 2 resets available"
    );
    assert_eq!(
        js["personal_instance_heading"],
        "Codex [2] main (team) — 1 reset available"
    );
    assert_eq!(js["missing_instance_heading"], "Codex [1] (team)");
    assert_eq!(
        js["zero_instance_heading"],
        "Codex [1] (team) — 0 resets available"
    );
}

/// Assert multi-account and Luna reserve segments.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_account_and_luna_segments(js: &Value) {
    let two = js["two_codex_accounts"].as_str().unwrap();
    assert!(two.contains("CX1"));
    assert!(two.contains("CX2"));
    assert!(two.contains(" | "));
    let luna = js["luna_reserve_on_cx3"].as_str().unwrap();
    assert!(!luna.contains("5h-weekly-luna "));
    assert!(luna.contains(">92<"), "unexpected Luna counter: {luna}");
    assert!(
        luna.find("CX3").unwrap() < luna.find(">92<").unwrap(),
        "Luna counter should follow its CX3 account: {luna}"
    );
    let direct_luna = js["luna_reserve_direct_on_selected_cx3"].as_str().unwrap();
    assert!(
        !direct_luna.contains("5h-weekly-luna ")
            && direct_luna.find("CX3").unwrap() < direct_luna.find(">92<").unwrap(),
        "selected-account Luna counter should follow CX3: {direct_luna}"
    );
    assert_eq!(js["depleted_luna_reserve_markup"], "");
    assert_eq!(js["luna_reserve_window_title"], "Luna Reserve");
    let first = js["first_codex_account"].as_str().unwrap();
    assert!(first.contains("CX1"));
    assert!(first.contains("CX2"));
    assert!(first.contains(" | "));
}

/// Assert codex forecast bar segments.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_forecast_bar_segments(js: &Value) {
    let forecast = js["codex_with_forecast"].as_str().unwrap();
    assert!(
        forecast.contains(">64%</span>")
            && forecast.find("64%").unwrap() < forecast.find("CX1").unwrap(),
        "configured 24h forecast must precede Codex usage: {forecast}"
    );
    let stale_forecast = js["codex_with_stale_forecast"].as_str().unwrap();
    assert!(
        stale_forecast.contains(">64%</span>") && stale_forecast.contains(">?</span>"),
        "stale forecast must retain its value and marker: {stale_forecast}"
    );
    assert_eq!(js["codex_without_forecast"], js["codex_without_consensus"]);
    let codex = js["codex_without_forecast"].as_str().unwrap();
    assert!(codex.contains("CX1") && codex.contains(">57<"));
    assert!(!codex.contains('%'));
    let pango = regex::Regex::new(r"<[^>]+>").unwrap();
    let forecast_24_48 = js["codex_with_24_48_forecast"].as_str().unwrap();
    assert!(
        pango.replace_all(forecast_24_48, "").contains("26%-48%"),
        "both forecast horizons must remain visible: {forecast_24_48}"
    );
    assert!(
        forecast_24_48.find("26%").unwrap() < forecast_24_48.find("48%").unwrap(),
        "24h forecast must precede 48h: {forecast_24_48}"
    );
    let forecast_48h = js["codex_with_only_48h_forecast"].as_str().unwrap();
    let forecast_48h_plain = pango.replace_all(forecast_48h, "");
    assert!(
        forecast_48h_plain.contains("48%")
            && !forecast_48h_plain.contains("26%-")
            && !forecast_48h_plain.contains("%-48"),
        "48h-only forecast must not invent a missing 24h value: {forecast_48h}"
    );
}

/// Assert forecast menu rows, markup, and entries.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_forecast_menu(js: &Value) {

    assert_forecast_menu_rows(&js);
    assert_forecast_menu_markup(&js);
    assert_forecast_menu_entries(&js);
    assert_forecast_menu_market_states(&js);
    println!("None");
}

/// Assert forecast menu heading and site rows.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_forecast_menu_rows(js: &Value) {
    for name in [
        "forecast_menu_24_48",
        "forecast_menu_only_48h",
        "forecast_menu_entries",
        "forecast_menu_no_open_market",
    ] {
        assert_eq!(js[name][0]["text"], "Codex reset forecast");
    }
    assert_eq!(
        js["forecast_menu_24_48"][1]["text"],
        "codexreset.org — 24h: 24% · 48h: 42%"
    );
    assert_eq!(
        js["forecast_menu_24_48"][1]["url"],
        "https://codexreset.org/"
    );
    assert_eq!(
        js["forecast_menu_24_48"][2]["text"],
        "WhenReset — latest banked reset · Oct 8 18:23 UTC"
    );
    assert_eq!(
        js["forecast_menu_24_48"][2]["url"],
        "https://whenreset.dev/codex"
    );
}

/// Assert forecast menu Pango markup color usage.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_forecast_menu_markup(js: &Value) {
    let color_100 = js["color_100"].as_str().unwrap();
    let color_0 = js["color_0"].as_str().unwrap();
    let color_50 = js["color_50"].as_str().unwrap();
    assert_eq!(color_100, "#8ff0a4");
    assert_eq!(color_0, "#ff0000");
    let forecast_menu_markup = js["forecast_menu_markup"].as_str().unwrap();
    assert!(
        forecast_menu_markup.contains("Codex &amp; reset &lt;"),
        "menu text must be escaped before adding Pango spans: {forecast_menu_markup}"
    );
    assert!(
        forecast_menu_markup.contains(&format!(r#"<span foreground="{color_0}">0%</span>"#)),
        "0% reset forecast must use the red endpoint: {forecast_menu_markup}"
    );
    assert!(
        forecast_menu_markup.contains(&format!(r#"<span foreground="{color_50}">50%</span>"#)),
        "midpoint reset forecast must use percentColor: {forecast_menu_markup}"
    );
    assert!(
        forecast_menu_markup.contains(&format!(r#"<span foreground="{color_100}">100%</span>"#)),
        "100% reset forecast must use the green endpoint: {forecast_menu_markup}"
    );
}

/// Assert forecast menu entry JSON payloads.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_forecast_menu_entries(js: &Value) {
    assert_eq!(
        js["forecast_menu_entries"],
        serde_json::json!([
            {
                "kind": "heading",
                "name": "Codex reset forecast",
                "text": "Codex reset forecast",
                "url": null,
            },
            {
                "kind": "site",
                "name": "Polymarket",
                "text": "Polymarket — 23.9: 24% $1,235 · 24.9: 15% $0",
                "url": "https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt",
            },
            {
                "kind": "site",
                "name": "codex-reset.com",
                "text": "codex-reset.com — 24h: 24% · 48h: 42%",
                "url": "https://codex-reset.com/",
            },
            {
                "kind": "site",
                "name": "Will Codex Reset",
                "text": "Will Codex Reset — 24h 20% · 48h 35%",
                "url": "https://willcodexreset.org/",
            },
            {
                "kind": "site",
                "name": "codexreset.org",
                "text": "codexreset.org — unavailable",
                "url": "https://codexreset.org/",
            },
            {
                "kind": "site",
                "name": "WhenReset",
                "text": "WhenReset — latest banked reset · Sep 22 18:23 UTC",
                "url": "https://whenreset.dev/codex",
            },
        ])
    );
}

/// Assert polymarket availability states in the menu.
///
/// Parameters: js - probe result map.
/// Returns: none.
fn assert_forecast_menu_market_states(js: &Value) {
    assert_eq!(js["disabled_forecast_menu_entries"], serde_json::json!([]));
    assert_eq!(
        js["forecast_menu_weekly_questions"][1]["text"],
        "Polymarket — unavailable"
    );
    assert_eq!(
        js["forecast_menu_count_market"][1]["text"],
        "Polymarket — unavailable"
    );
    assert_eq!(
        js["forecast_menu_no_open_market"][1]["text"],
        "Polymarket — no open market"
    );
    assert_eq!(
        js["forecast_menu_stale_market"][1]["text"],
        "Polymarket — 23.9: 57% · last known"
    );
}

/// Assert forecast launch URLs and logs.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_forecast_launch_behavior(js: &Value) {
    assert_eq!(js["valid_forecast_launch"], true);
    assert_eq!(
        js["reference_forecast_launches"],
        serde_json::json!([true, true])
    );
    assert_eq!(js["rejected_forecast_launch"], false);
    assert_eq!(
        js["forecast_launch_calls"],
        serde_json::json!([
            [
                "launch",
                "https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt",
                null,
                null
            ],
            [
                "finish",
                "https://polymarket.com/event/openai-resets-codex-weekly-limit-onptptpt"
            ],
            ["launch", "https://whenreset.dev/codex", null, null],
            ["finish", "https://whenreset.dev/codex"],
            ["launch", "https://willcodexreset.org/", null, null],
            ["finish", "https://willcodexreset.org/"],
        ])
    );
    assert!(js["forecast_launch_logs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry[0] == "warn" && entry[1].as_str().unwrap().contains("Unsafe")));
}

/// Assert instance tag colors and codex titles.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_instance_tags_and_titles(js: &Value) {
    let two = js["two_codex_accounts"].as_str().unwrap();
    assert_eq!(js["instance_tag_first"], "#7ec8ff");
    assert_eq!(js["instance_tag_last"], "#a856e8");
    assert_eq!(js["instance_tag_only"], "#7ec8ff");
    assert_eq!(js["instance_tag_mid"], "#938ff4");
    assert!(two.contains("#7ec8ff"));
    assert!(two.contains("#a856e8"));
    assert_eq!(js["second_codex_title"], "Codex [2] trial *");
    assert_eq!(js["primary_codex_title"], "Codex [1]");
}

/// Assert OpenRouter/OpenCode month segments.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_other_cli_segments(js: &Value) {
    let or_seg = js["openrouter_segment"].as_str().unwrap();
    assert!(or_seg.contains(">58<"));
    let og = js["opencode_go_segment"].as_str().unwrap();
    assert!(og.starts_with("<span foreground=\"#8ff0a4\">OG "));
    assert!(og.contains("<span foreground=\"#8ff0a4\">100</span>"));
    let month = js["opencode_go_month_exhausted"].as_str().unwrap();
    assert!(month.contains("<span foreground=\"#ff0000\">3 Aug</span>"));
    assert_eq!(js["monthly_reset_date"], "3 Aug");
    assert_eq!(js["monthly_details_reset"], " — resets 3 Aug");
}

/// Assert forecast markup source wiring and stylesheet.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_extension_source_markup() {
    let source = extension_source("agentic-cli-status@local");
    let percent_markup = extract_function(&source, "forecastPercentMarkup");
    assert!(
        percent_markup.contains("percentColor("),
        "forecast digits must reuse percentColor, not a second mapper: {percent_markup}"
    );
    assert!(
        !percent_markup.contains("forecastColor") && !percent_markup.contains("GRADIENT_"),
        "forecast digits must not define a forecast-specific gradient: {percent_markup}"
    );
    let render_start = source.find("    render(").unwrap();
    let render_source = &source[render_start..];
    let forecast_menu_index = render_source
        .find("this._appendForecastSection(status.codex_reset_forecast)")
        .unwrap();
    let cli_menu_index = render_source.find("const names = {").unwrap();
    assert!(forecast_menu_index < cli_menu_index);
    assert!(source.contains("forecastMenuMarkup(entry.text)"));
    assert!(source.contains("forecastMenuMarkup(`↗ ${entry.text}`)"));
    assert!(source.contains("item.connect('activate', () =>"));
    assert!(source.contains("Gio.AppInfo.launch_default_for_uri_async"));
    assert!(source.contains("item.label.add_style_class_name('acs-forecast-site-label')"));
    let stylesheet = fs::read_to_string(
        repo_root()
            .join("agentic-cli-status@local")
            .join("stylesheet.css"),
    )
    .unwrap();
    assert!(stylesheet.contains(".acs-forecast-site-label"));
    assert!(stylesheet.contains("max-width: 34em"));
    assert!(source.contains("item.label.clutter_text.set_ellipsize(Pango.EllipsizeMode.END)"));
    let og_index = source.find("['opencode_go', 'OG', 'OC1']").unwrap();
    let or_index = source.find("['openrouter', 'OR', 'OA1']").unwrap();
    let crs_index = source.find("['cursor', 'CRS']").unwrap();
    assert!(og_index < or_index);
    assert!(or_index < crs_index);
}

/// Assert the cursor segment, hidden on-demand, and extras.
///
/// Parameters: js - probe result map
/// Returns: none.
fn assert_cursor_segment(js: &Value) {
    let source = extension_source("agentic-cli-status@local");
    let crs = js["cursor_segment"].as_str().unwrap();
    assert!(crs.contains(">CRS <") || crs.contains("CRS "), "{crs}");
    assert!(crs.contains("CRS"), "{crs}");
    assert!(
        crs.contains(">77<"),
        "cursor models remainder missing: {crs}"
    );
    assert!(
        crs.contains(">55<"),
        "other models remainder missing: {crs}"
    );
    assert!(crs.contains(">88<"), "grok bot remainder missing: {crs}");
    let crs_plain = regex::Regex::new(r"<[^>]+>").unwrap().replace_all(crs, "");
    assert!(
        !crs_plain.contains("Oct")
            && !crs_plain.contains("14 Oct")
            && !crs_plain.contains("12 Oct"),
        "compact CRS must not append usage-limit reset date: {crs}"
    );
    let crs_lower = crs.to_ascii_lowercase();
    assert!(!crs_lower.contains("ondemand"), "{crs}");
    assert!(!crs_lower.contains("on-demand"), "{crs}");
    assert!(!crs.contains("$999"), "{crs}");
    assert!(!crs.contains("99.9"), "{crs}");
    let hidden = js["cursor_on_demand_absent"].as_str().unwrap();
    let hidden_lower = hidden.to_ascii_lowercase();
    assert!(hidden.contains("CRS"), "{hidden}");
    assert!(!hidden_lower.contains("ondemand"), "{hidden}");
    assert!(!hidden_lower.contains("99.9"), "{hidden}");
    let extras = js["cursor_submenu_extras"].as_array().unwrap();
    let extra_blob = extras
        .iter()
        .map(|v| v.as_str().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();
    assert!(
        extra_blob.contains("cursor_models remaining"),
        "included extras should still list remaining: {extras:?}"
    );
    assert!(
        !extra_blob.contains("usage limit reset")
            && !extra_blob.contains("14 oct")
            && !extra_blob.contains("12 oct"),
        "CRS submenu must not include usage-limit reset: {extras:?}"
    );
    assert!(!extra_blob.contains("ondemand"), "{extras:?}");
    assert!(!source.contains("usage limit reset${"));
    println!("None");
}

#[test]
pub fn credit_state_is_visible_on_the_bar_and_in_the_menu() {
    let Some(js) = agentic_results() else {
        return;
    };
    assert_eq!(js["credit_block_team"], "credits: team credits out");
    assert_eq!(js["credit_block_generic"], "credits: credits out");
    // An account with no credit facility reports a permanent zero balance;
    // that is noise, not information, so the menu stays quiet about it.
    assert_eq!(js["credit_balance_only"], "");
    assert_eq!(js["credit_zero_formatted"], "");
    assert_eq!(js["credit_zero_with_facility"], "credits: 0 left");
    assert_eq!(js["credit_nonzero_without_facility"], "credits: 12.50 left");
    assert_eq!(js["credit_unlimited"], "credits: unlimited");
    assert_eq!(js["credit_absent"], "");
    assert_eq!(js["credit_blocked_true"], true);
    assert_eq!(js["credit_blocked_false"], false);
    // The block marker rides along even though both windows have budget left,
    // because a window reset will not lift a credit block.
    let marked = js["credit_marked_segment"].as_str().unwrap();
    assert!(
        marked.ends_with("<span foreground=\"#ff0000\">$</span>"),
        "credit block not marked: {marked}"
    );
    let unmarked = js["credit_unmarked_segment"].as_str().unwrap();
    assert!(
        !unmarked.contains('$'),
        "unexpected credit mark: {unmarked}"
    );
}

/// Measure tok/s over time: persisted samples, spike-diluting peak, red-to-green color.
/// Parameters: none.
/// Returns: None after running the real helpers under gjs.
#[test]
pub fn rate_history_peak_average_colors_chips() {
    println!("parameters=none");
    assert!(gjs_available(), "gjs is required for rate history checks");
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        extract_constant(&source, "RATE_WINDOW_MS"),
        extract_function(&source, "panelHarnessRateRows"),
        extract_function(&source, "harnessHasMinuteActivity"),
        extract_function(&source, "recordRateSamples"),
        extract_function(&source, "peakWindowAverage"),
        extract_function(&source, "rateChipColor"),
        extract_function(&source, "hslHex"),
        extract_function(&source, "readRateHistory"),
        extract_function(&source, "saveRateHistory"),
    ];
    let result = run_gjs(
        &snippets,
        r#"
const emit = print; print = value => {};
const GLib = {mkdir_with_parents: () => {}, file_set_contents: (path, text) => { saved = text; }, chmod: () => {},
    markup_escape_text: text => String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')};
let saved = null;
const file = {query_exists: () => true, load_contents: () => [true, new TextEncoder().encode(JSON.stringify([['api', [{t: 1, rate: 10}]]]))],
    get_parent: () => ({get_path: () => '/tmp'}), get_path: () => '/tmp/rate.json'};
const loaded = readRateHistory(file);
const history = new Map();
const rows = [{kind: 'api', tokens_per_second: 50, tokens_per_minute: 900}];
// Ten steady samples at 50: the moving average sits at its peak.
let now = 100_000;
for (let i = 0; i < 10; i++) recordRateSamples(history, {harnessRates: rows}, now + i * 1000);
const steadySamples = history.get('api').map(s => ({...s}));
const peakColor = rateChipColor(50, steadySamples);
const peakSteady = peakWindowAverage(steadySamples);
// Then one spike of 500 and more steady samples: the spike is diluted.
recordRateSamples(history, {harnessRates: [{kind: 'api', tokens_per_second: 500, tokens_per_minute: 900}]}, now + 10_000);
for (let i = 11; i < 15; i++) recordRateSamples(history, {harnessRates: rows}, now + i * 1000);
const samples = history.get('api');
const peak = peakWindowAverage(samples);
const belowPeakColor = rateChipColor(50, samples);
const zeroColor = rateChipColor(0, samples);
const count = samples.length;
// Idle harnesses with a 0 rate are measured too, so the series covers gaps.
recordRateSamples(history, {harnessRates: [{kind: 'codex', tokens_per_second: 0, tokens_per_minute: 0}]}, now);
const idleSamples = (history.get('codex') || []).length;
// Pruning: a sample older than the window is dropped.
recordRateSamples(history, {harnessRates: rows}, now + 40_000);
const pruned = history.get('api');
saveRateHistory(file, history);
const parsed = JSON.parse(saved);
emit(JSON.stringify({loaded: loaded.get('api'), count, peak, peakSteady,
    peakColor, belowPeakColor, zeroColor, idleSamples, pruned: pruned.length, prunedFirst: pruned[0].t,
    savedKinds: parsed.map(row => row[0]), savedSamples: parsed[0][1].length}));
"#,
    );
    assert_eq!(result["loaded"], serde_json::json!([{"t": 1, "rate": 10}]));
    assert_eq!(result["count"], 15, "15s window keeps the recent samples");
    assert_eq!(result["peakSteady"], 50.0, "steady rate: peak moving average equals the rate");
    assert_eq!(result["peakColor"], "#3df53d", "at the peak the chip is green");
    let peak = result["peak"].as_f64().unwrap();
    assert!(peak > 50.0 && peak < 500.0, "peak is the moving average, spikes diluted: {peak}");
    assert_eq!(result["zeroColor"], "#f53d3d", "rate 0 is red");
    let below = result["belowPeakColor"].as_str().unwrap().to_string();
    assert!(below.starts_with('#') && below != "#f53d3d" && below != "#3df53d",
        "below the peak the chip is a hex color between red and green: {below}");
    assert_eq!(result["idleSamples"], 1, "a 0 tok/s sample is recorded for idle harnesses");
    assert_eq!(result["pruned"], 1, "samples older than 15s are pruned");
    assert_eq!(result["prunedFirst"], 140_000);
    assert_eq!(result["savedKinds"], serde_json::json!(["api"]), "empty kinds are pruned from the saved file");
    assert_eq!(result["savedSamples"], 1, "history is persisted to the program's state file");
    println!("None");
}

#[test]
/// Verify completion detection and the updated panel rendering contract.
/// Parameters: none.
/// Returns: None after assertions.
pub fn workspace_attention_badges() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let payload = r#"
const PAYLOAD = {providers: [
  {kind: 'claude', agents: [
    {phase: 'RUNNING', workspace: 5, current_workspace: true},
    {phase: 'ATTN', workspace: 4, current_workspace: false}]},
  {kind: 'codex', agents: [
    {phase: 'DRAFT', workspace: 4, current_workspace: false},
    {phase: 'DONE', unread_completion: true, workspace: 2, current_workspace: false},
    {phase: 'done', unread_completion: false, workspace: 2, current_workspace: false},
    {phase: 'INTERRUPTED', workspace: 5, current_workspace: true},
    {phase: 'DONE', unread_completion: true, workspace: 0, current_workspace: false}]},
  {kind: 'grok', agents: [
    {phase: 'STOPPED', workspace: 5, current_workspace: true},
    {phase: 'DONE', unread_completion: true, workspace: 5, current_workspace: true}]},
]};
"#;
    let snippets = vec![
        extract_function(&source, "workspaceAttentionCounts"),
        payload.to_string(),
    ];
    let js = run_gjs(
        &snippets,
        "print(JSON.stringify({entries: workspaceAttentionCounts(PAYLOAD)}));",
    );
    let labels: Vec<_> = js["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["W2:1", "W5:1"]);
    assert!(!source.contains("this._renderWorkspaceAttention("));
    assert!(source.contains("agent.unread_completion = unread"));
    assert!(!source.contains("ams-unread-glow"));
    assert!(!source.contains("ams-ws-attn-dim"));
    assert!(!source.contains("ams-unread-glow-dim"));
    assert!(source.contains("item.actor.add_style_class_name('ams-agent-unread')"));
    let css = fs::read_to_string(
        repo_root()
            .join("acc-model-status@local")
            .join("stylesheet.css"),
    )
    .unwrap();
    for style in ["ams-ws-attn", "ams-ws-attn-current", "ams-agent-unread"] {
        assert!(css.contains(&format!(".{style} {{")), "{style}");
    }
    assert!(!css.contains(".ams-unread-flow-"));
    println!("None");
}
