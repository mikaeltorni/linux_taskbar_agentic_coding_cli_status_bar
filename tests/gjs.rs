//! Extract GNOME extension helpers and run them under `gjs`.
//!
//! `extension.js` files import `gi://…`, so they cannot be loaded by a test
//! process. Pure helpers can still be lifted out with brace counting and
//! executed under gjs, matching the former Python `js_probe.py`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Concatenate every extension module in sorted order: extension.js is a thin
/// entry importing its sibling modules, so source extraction and substring
/// contracts must search all of them (harbor.js stays separately loadable).
/// Parameters: uuid_dir - extension directory name, e.g. "acc-model-status@local".
/// Returns: the joined module sources.
/// Concatenate every shipped lib/*.sh module: lib/status_setup.sh is a thin
/// entry sourcing its focused siblings, so installer contracts search them all.
/// Parameters: none.
/// Returns: the joined lib module sources.
fn lib_sources() -> String {
    println!("parameters=none");
    let lib = repo_root().join("lib");
    let mut names: Vec<String> = fs::read_dir(&lib)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".sh"))
        .collect();
    names.sort();
    let joined = names
        .iter()
        .map(|name| fs::read_to_string(lib.join(name)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    println!("{}", joined.len());
    joined
}

fn extension_source(uuid_dir: &str) -> String {
    println!("uuid_dir={uuid_dir}");
    let dir = repo_root().join(uuid_dir);
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".js") && name.as_str() != "harbor.js")
        .collect();
    names.sort();
    let joined = names
        .iter()
        .map(|name| fs::read_to_string(dir.join(name)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    println!("{}", joined.len());
    joined
}

fn extract_function(source: &str, name: &str) -> String {
    let needle = format!("function {name}(");
    let start = source
        .find(&format!("\n{needle}"))
        .map(|i| i + 1)
        .or_else(|| source.starts_with(&needle).then_some(0))
        .unwrap_or_else(|| panic!("function {name} not found"));
    let mut depth = 0i32;
    for (offset, ch) in source[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return source[start..=start + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces extracting {name}");
}

fn extract_method(source: &str, name: &str) -> String {
    let needle = format!("\n    {name}(");
    let start = source
        .find(&needle)
        .map(|i| i + 1)
        .unwrap_or_else(|| panic!("method {name} not found"));
    let mut depth = 0i32;
    for (offset, ch) in source[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return source[start..=start + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces extracting method {name}");
}

/// Style-class tokens of `segment.add_child(...)` widgets, in source order.
fn segment_add_child_classes(body: &str) -> Vec<String> {
    let mut classes = Vec::new();
    let mut rest = body;
    while let Some(idx) = rest.find("segment.add_child(") {
        rest = &rest[idx + "segment.add_child(".len()..];
        let Some(cls_idx) = rest.find("style_class:") else {
            continue;
        };
        let after = rest[cls_idx + "style_class:".len()..].trim_start();
        let Some(quote) = after
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"' | '`'))
        else {
            continue;
        };
        let inner = &after[1..];
        let Some(end) = inner.find(quote) else {
            continue;
        };
        let token = inner[..end]
            .split_whitespace()
            .next()
            .unwrap_or(&inner[..end]);
        classes.push(token.to_string());
    }
    classes
}

fn extract_constant(source: &str, name: &str) -> String {
    for line in source.lines() {
        if line.starts_with(&format!("const {name} = ")) && line.ends_with(';') {
            return line.to_string();
        }
    }
    panic!("const {name} not found");
}

fn extract_const_block(source: &str, name: &str) -> String {
    let needle = format!("const {name} = ");
    let start = source
        .find(&needle)
        .unwrap_or_else(|| panic!("const {name} not found"));
    let rest = &source[start..];
    if !rest.contains('{') {
        return extract_constant(source, name);
    }
    let mut depth = 0i32;
    for (offset, ch) in rest.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let mut end = offset + 1;
                    if rest[end..].starts_with(';') {
                        end += 1;
                    }
                    return rest[..end].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces extracting const {name}");
}

/// Run extracted helpers and read the final JSON line after function traces.
/// Parameters: snippets - JavaScript helpers; probe - fixture program.
/// Returns: Parsed JSON probe results.
fn run_gjs(snippets: &[String], probe: &str) -> Value {
    println!("snippets={snippets:?}, probe={probe}");
    let gjs = which("gjs").unwrap_or_else(|| {
        panic!("skip: gjs not installed");
    });
    let script = format!("{}\n{probe}", snippets.join("\n"));
    let output = Command::new(gjs)
        .args(["-c", &script])
        .env("TZ", "UTC")
        .output()
        .expect("spawn gjs");
    assert!(
        output.status.success(),
        "gjs failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("gjs UTF-8 output");
    let result =
        serde_json::from_str(stdout.lines().last().expect("gjs output")).expect("gjs JSON");
    println!("{result}");
    result
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).find_map(|dir| {
            let candidate = dir.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

fn gjs_available() -> bool {
    which("gjs").is_some()
}

fn lerp_color(left: f64) -> String {
    let full = (0x8F, 0xF0, 0xA4);
    let mid = (0xF8, 0xE4, 0x5C);
    let low = (0xFF, 0x7B, 0x63);
    let midpoint = (1.0 + 100.0) / 2.0;
    let (start, end, t) = if left <= midpoint {
        (low, mid, (left - 1.0) / (midpoint - 1.0))
    } else {
        (mid, full, (left - midpoint) / (100.0 - midpoint))
    };
    let channels = [
        (start.0 as f64 + (end.0 as f64 - start.0 as f64) * t).round() as i32,
        (start.1 as f64 + (end.1 as f64 - start.1 as f64) * t).round() as i32,
        (start.2 as f64 + (end.2 as f64 - start.2 as f64) * t).round() as i32,
    ];
    format!("#{:02x}{:02x}{:02x}", channels[0], channels[1], channels[2])
}

/// Execute the agentic extension rendering helpers with public snapshot fixtures.
/// Parameters: none.
/// Returns: JSON probe results, or None when GJS is unavailable.
fn agentic_results() -> Option<Value> {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return None;
    }
    let source = extension_source("agentic-cli-status@local");
    let constants = [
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
    ];
    let functions = [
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
    ];
    let mut snippets: Vec<String> = constants
        .iter()
        .map(|name| extract_constant(&source, name))
        .collect();
    snippets.extend(functions.iter().map(|name| extract_function(&source, name)));
    let (_, tags) = source.split_once("const CLI_TAGS = [").unwrap();
    let (tags, _) = tags.split_once("\n];").unwrap();
    snippets.push(format!("const CLI_TAGS = [{tags}\n];"));
    let probe = include_str!("extension_color_probe.js");
    let result = Some(run_gjs(&snippets, probe));
    println!("{result:?}");
    result
}

/// Verify panel usage, source rows, colors, and safe links.
/// Parameters: none.
/// Returns: None after successful assertions.
#[test]
fn gradient_and_segments() {
    println!("parameters=none");
    let Some(js) = agentic_results() else {
        println!("None");
        return;
    };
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
    let segment = js["segment"].as_str().unwrap();
    assert!(segment.starts_with("<span foreground=\"#8ff0a4\">CC "));
    assert!(segment.contains(">100<") && segment.contains("#8ff0a4"));
    assert!(segment.contains("<span foreground=\"#ff7b63\">1</span>"));
    assert!(segment.contains("<span foreground=\"#ff0000\">0</span>"));
    assert!(segment.contains("<span foreground=\"#9a9996\">·</span>"));
    assert!(!segment.contains('%'));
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
    let grok_reset = js["grok_details_reset"].as_str().unwrap();
    assert!(grok_reset.starts_with(" — resets "));
    assert_eq!(js["rounded_reset_clock"], "Sun 14:00");
    assert_eq!(js["rounded_details_reset"], " — resets Sun 14:00");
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
    assert_eq!(js["instance_tag_first"], "#7ec8ff");
    assert_eq!(js["instance_tag_last"], "#a856e8");
    assert_eq!(js["instance_tag_only"], "#7ec8ff");
    assert_eq!(js["instance_tag_mid"], "#938ff4");
    assert!(two.contains("#7ec8ff"));
    assert!(two.contains("#a856e8"));
    assert_eq!(js["second_codex_title"], "Codex [2] trial *");
    assert_eq!(js["primary_codex_title"], "Codex [1]");
    let or_seg = js["openrouter_segment"].as_str().unwrap();
    assert!(or_seg.contains(">58<"));
    let og = js["opencode_go_segment"].as_str().unwrap();
    assert!(og.starts_with("<span foreground=\"#8ff0a4\">OG "));
    assert!(og.contains("<span foreground=\"#8ff0a4\">100</span>"));
    let month = js["opencode_go_month_exhausted"].as_str().unwrap();
    assert!(month.contains("<span foreground=\"#ff0000\">3 Aug</span>"));
    assert_eq!(js["monthly_reset_date"], "3 Aug");
    assert_eq!(js["monthly_details_reset"], " — resets 3 Aug");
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

/// Verify the Alt+click / Shift+Alt+click Codex failover tile rendering and routing.
/// Parameters: none.
/// Returns: None after every failover-click assertion passes.
#[test]
fn codex_failover_click_tiles() {
    println!("parameters=none");
    let Some(js) = agentic_results() else {
        println!("None");
        return;
    };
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
    let flash = js["flash_chunk_brightens_idle_full"].as_str().unwrap();
    assert!(
        flash.contains("<span foreground=\"#ffffff\">100</span>"),
        "idle full window must flash white: {flash}"
    );
    assert_eq!(js["mod1_mask_const"], serde_json::json!(8));
    assert_eq!(js["failover_subcommand_const"], "codex-failover-click");
    assert_eq!(js["poller_bin_const"], "agentic-cli-status");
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
    println!("None");
}

/// Verify only the saved CX account is underlined by the real tile renderer.
/// Parameters: none.
/// Returns: None after the renderer and stylesheet assertions pass.
#[test]
fn cx_priority_tile_rendering() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _renderCodexTiles(", "\n    _renderCodexTiles("),
        "_renderCodexTiles",
    );
    let panel_divider = extract_constant(&source, "PANEL_DIVIDER");
    let clutter_prefix = extract_constant(&source, "CLUTTER_MARKUP_PREFIX");
    let helpers = ["resetPassed", "percentLeft", "fiveHourExhaustedWindow", "fiveHourFailsafeWindow"]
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
fn five_hour_strike_marks_any_low_5h_instance() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let method = extract_method(
        &source.replace("\n  _renderCodexTiles(", "\n    _renderCodexTiles("),
        "_renderCodexTiles",
    );
    let panel_divider = extract_constant(&source, "PANEL_DIVIDER");
    let clutter_prefix = extract_constant(&source, "CLUTTER_MARKUP_PREFIX");
    let helpers = ["resetPassed", "percentLeft", "fiveHourExhaustedWindow", "fiveHourFailsafeWindow"]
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
    let result = run_gjs(&helpers, &probe);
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
    println!("None");
}


/// Verify that a Codex failover target at its 5h failover limit is struck through
/// and automatically redirected to another available instance when possible.
/// Parameters: none.
/// Returns: None after all tile markup and resolution assertions pass.
#[test]
fn five_hour_limited_failover_target_is_struck_and_redirected() {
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
    let result = run_gjs(&helpers, &probe);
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
    println!("None");
}


/// Render the screenshot's visible tiles and compare their compact dividers.
/// Parameters: none.
/// Returns: None after the visible panel sequences match.
#[test]
fn usage_panel_separates_visible_forecast_accounts_and_providers() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let render = extract_method(&source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment",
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
    let probe = format!(
        r#"
        const NEUTRAL_COLOR = '#999';
        {panel_divider}
        {clutter_prefix}
        const CLI_TAGS = [['codex', 'CX'], ['claude_code', 'CC'], ['vibe', 'VB']];
        const Clutter = {{ActorAlign: {{CENTER: 1}}}};
        const GLib = {{get_real_time: () => 2000000000}};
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
        ]}}));
        "#
    );
    let result = run_gjs(&[], &probe);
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
            "CC 50 | \u{200a}VB 84"
        ])
    );
    println!("None");
}


/// Exercise the stage-level click handler with mocked stage, event and tiles.
/// Parameters: none.
/// Returns: None after every routing assertion passes.
#[test]
fn codex_failover_panel_click_routing() {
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
    let probe = format!(
        r#"
        {constants}
        {helpers}
        const Clutter = {{EventType: {{BUTTON_PRESS: 1}}, EVENT_STOP: 1, EVENT_PROPAGATE: 0}};
        class Button {{ {method} }}
        const child = {{get_parent: () => null}};
        const button = new Button();
        button._segments = new Map([['codex', {{visible: true}}]]);
        button._codexStatus = {{clis: {{codex: {{selected: 2}}}}}};
        button.get_transformed_position = () => [1200, 4290];
        button.get_width = () => 400;
        button.get_height = () => 48;
        const tile1 = {{get_transformed_position: () => [1200, 4290], get_width: () => 120}};
        const tile2 = {{get_transformed_position: () => [1330, 4290], get_width: () => 110}};
        button._codexTiles = new Map([['1', tile1], ['2', tile2]]);
        button.menu = {{toggles: 0, toggle() {{ this.toggles++; }}}};
        const priority = [];
        button._runCodexPriorityClick = id => priority.push(id);
        const calls = [];
        button._runCodexFailoverClick = (id, crossProvider, on5h) => calls.push([id, crossProvider, on5h]);
        const mkEvent = (button_, state, x) => ({{
          type: () => 1, get_button: () => button_, get_state: () => state, get_coords: () => [x, 4298],
        }});
        globalThis.global = {{stage: {{get_event_actor: () => child}}}};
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
        const vibe = {{visible: true, reactive: true, _failoverTag: 'VB1',
          get_transformed_position: () => [1460, 4290], get_width: () => 55}};
        const ag = {{visible: true, reactive: true, _failoverTag: 'AG1',
          get_transformed_position: () => [1520, 4290], get_width: () => 75}};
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
        function assertEq(a, b, msg) {{ if (a !== b) throw Error(msg + ': ' + a + ' != ' + b); }}
        print(JSON.stringify({{calls, priority, toggles: button.menu.toggles}}));
    "#
    );
    let result = run_gjs(&[], &probe);
    assert_eq!(
        result["calls"],
        serde_json::json!([["2", false, false], ["2", false, true], ["1", true, false], ["1", true, true], ["2", true, true], ["2", true, false], ["VB1", true, false], ["AG1", true, false], ["2", false, false]])
    );
    assert_eq!(result["priority"], serde_json::json!(["1", "2", "1", "2"]));
    assert_eq!(result["toggles"], serde_json::json!(2));
    println!("None");
}

#[test]
fn credit_state_is_visible_on_the_bar_and_in_the_menu() {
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

/// Check retained workspace and monitor ordering.
/// Parameters: none.
/// Returns: None after successful assertions.
#[test]
fn model_status_entries_sort_workspaces_and_monitor_rows() {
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
fn model_status_menu_shortcut_binding_is_reserved_and_restored() {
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
fn model_status_agent_search_filter_matches_title_provider_and_identity() {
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
fn model_status_agent_search_matches_corner_window_id() {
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
fn taskbar_permanent_window_ids_join_rows_by_identity() {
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
fn model_status_omits_session_worktree_mark() {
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

#[test]
fn panel_shows_only_rate_chips_and_merged_total() {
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

/// Measure tok/s over time: persisted samples, spike-diluting peak, red-to-green color.
/// Parameters: none.
/// Returns: None after running the real helpers under gjs.
#[test]
fn rate_history_peak_average_colors_chips() {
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
fn workspace_attention_badges() {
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

#[test]
/// Verify completion detection and the updated panel rendering contract.
/// Parameters: none.
/// Returns: None after assertions.
fn finished_agent_glows_until_its_terminal_is_focused() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        println!("None");
        return;
    }
    let source =
        extension_source("acc-model-status@local");
    let js = run_gjs(
        &[
            extract_function(&source, "unreadCompletionCount"),
            extract_function(&source, "workspaceAttentionCounts"),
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

    let css =
        fs::read_to_string(repo_root().join("acc-model-status@local/stylesheet.css")).unwrap();
    assert!(source.contains("'notify::focus-window'"));
    assert!(source.contains("focused: match.focused"));
    assert!(!source.contains("ams-unread-glow"));
    assert!(!css.contains(".ams-unread-glow {"));
    assert!(!css.contains(".ams-unread-flow-0 {"));
    println!("None");
}

#[test]
fn confirmed_completions_do_not_rearm_after_redraw_or_state_loss() {
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source =
        extension_source("acc-model-status@local");
    let js = run_gjs(
        &[extract_function(&source, "unreadCompletionCount")],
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
fn unread_completion_acknowledgement_survives_shell_reload() {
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
fn live_agent_badge_is_elapsed_clock_not_running() {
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
fn harness_rate_strip_formats_counts_and_na() {
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source = extension_source("acc-model-status@local");
    let snippets = vec![
        extract_function(&source, "formatCompactTokens"),
        extract_function(&source, "formatHarnessRateText"),
        extract_function(&source, "harnessHasMinuteActivity"),
        extract_function(&source, "harnessRateLines"),
        extract_function(&source, "formatUnifiedPanelRateText"),
        extract_function(&source, "unifiedPanelRateTotals"),
        extract_function(&source, "combinedRateSamples"),
        extract_function(&source, "panelHarnessRateRows"),
    ];
    let js = run_gjs(
        &snippets,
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

fn code_only(text: &str) -> String {
    let no_block = regex::Regex::new(r"(?s)/\*.*?\*/")
        .unwrap()
        .replace_all(text, "");
    regex::Regex::new(r"(?m)^\s*//.*$")
        .unwrap()
        .replace_all(&no_block, "")
        .into_owned()
}

/// Verify the extension package and live window activation contract.
/// Parameters: none.
/// Returns: None.
#[test]
fn model_status_extension_contract() {
    println!("parameters=none");
    let root = repo_root();
    let ext = root.join("acc-model-status@local");
    let js = extension_source("acc-model-status@local");
    let code = code_only(&js);
    assert!(code.contains("model_status_bar.json"));
    assert!(code.contains("CODEX_AGENT_TRACKER_STATE_DIR"));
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
fn model_status_codex_instance_label_matches_taskbar_identity_colors() {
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
fn model_status_menu_keeps_click_targets_until_closed() {
    println!("parameters=none");
    let model =
        extension_source("acc-model-status@local");
    let methods = ["_init", "_refresh", "_queueRefresh", "_hideTaskHover"]
        .map(|name| extract_method(&model, name))
        .join("\n");
    let stubs = format!(
        "{}\n{}",
        extract_function(&model, "setStatusMenuActionMode"),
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
    let result = run_gjs(
        &[stubs, button],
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
    assert_eq!(
        result,
        serde_json::json!([
            {"reads": 11, "removals": 1, "sameTarget": true, "sameClocks": true, "actionMode": 3},
            {"reads": 12, "removals": 2, "queued": 1, "actionMode": 2},
            {"reads": 22, "removals": 2, "sameTarget": true, "sameClocks": true, "actionMode": 3},
            {"reads": 23, "removals": 3, "queued": 1, "actionMode": 2},
        ])
    );
    println!("None");
}

/// Preserve session focus actions and show live model details in hover and menu rows.
/// Parameters: none.
/// Returns: None.
#[test]
fn model_status_menu_rows_focus_their_displayed_windows() {
    println!("parameters=none");
    let model =
        extension_source("acc-model-status@local");
    let menu = extract_method(&model, "_agentMenuItem");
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
    assert_eq!(
        result,
        serde_json::json!({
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

    println!("None");
}

/// Show the CLI window's permanent numeric id in popup menu rows instead of the
/// lettered instance badge, falling back to the badge without a published id.
/// Parameters: none.
/// Returns: None after the tag text assertions.
#[test]
fn model_status_menu_rows_show_permanent_window_id() {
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
/// Keep opt-in CLI taskbar segments hidden until selected.
///
/// Parameters: none.
/// Returns: None.
fn opt_in_clis_stay_off_the_bar_until_enabled() {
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
fn systemd_unit_starts_the_rust_binary() {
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
fn installer_delegates_readonly_routing() {
    let text = fs::read_to_string(repo_root().join("install.sh")).unwrap();
    assert!(text.contains("isc_route_readonly_args"));
    assert!(!text.contains("--list-components|--export-selection|--detect"));
}

#[test]
fn model_status_task_progress_validates_payload() {
    let source =
        extension_source("acc-model-status@local");
    let js = run_gjs(
        &[extract_function(&source, "taskProgressValue")],
        r#"
const inputs = [
    {}, {workflow: null}, {workflow: {fraction: NaN}}, {workflow: {fraction: '0.5'}},
    {workflow: {fraction: -1}}, {workflow: {fraction: 2}}, {workflow: {fraction: 0}},
    {workflow: {fraction: .25}}, {workflow: {fraction: .5}, unread_completion: true},
    {workflow: {fraction: .5}, phase: 'DONE', ready_completed_at: '2026-10-07T01:00:00Z'},
    {workflow: {fraction: .5}, phase: 'DONE', ready_completed_at: ''}];
print(JSON.stringify(inputs.map(taskProgressValue)));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!([null, null, null, null, 0, 1, 0, 0.25, null, null, 0.5])
    );
}

/// Extract the _agentMenuItem row-builder helpers called from the method body.
/// Parameters: source - concatenated extension sources.
/// Returns: the joined helper declarations.
fn agent_menu_helpers(source: &str) -> String {
    println!("parameters=none");
    let joined = ["newAgentMenuItem", "appendAgentOrigin", "appendAgentEstimate", "finishAgentMenuRow"]
        .iter()
        .map(|name| extract_function(source, name))
        .collect::<Vec<_>>()
        .join("\n");
    println!("{}", joined.len());
    joined
}

fn task_progress_stubs() -> String {
    r#"
class Actor {
    constructor(options = {}) {
        Object.assign(this, options); this.children = []; this.handlers = {};
        this.styles = []; this.visible = true; this.width = options.width ?? 400; this.height = 32; this.clutter_text = {};
    }
    add_child(child) { this.children.push(child); }
    connect(name, callback) { this.handlers[name] = callback; }
    get_stage = () => ({});
    get_width() { return this.width; }
    get_height() { return this.height; }
    set_size(width, height) { this.width = width; this.height = height; }
    set_position(x, y) { this.x = x; this.y = y; }
    set_style(style) { this.style = style; }
    destroy() { this.destroyed = true; }
    add_style_class_name(style) { if (!this.styles.includes(style)) this.styles.push(style); }
    remove_style_class_name(style) { this.styles = this.styles.filter(s => s !== style); }
}
const St = {Widget: Actor};
const Pango = {EllipsizeMode: {END: 3}};
const Clutter = {BinLayout: class {}, FixedLayout: class {}};
function agentPhaseBadgeText(agent) { return agent.phase || ''; }
function agentPhaseBadgeColor() { return '#fff'; }
"#.to_string()
}

#[test]
fn model_status_task_progress_layer_updates_in_place() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const text = new Actor(), badge = new Actor();
const agent = {phase: 'RUNNING', title: 'First task', workflow: {fraction: .25, label: 'Write code 1 out of 4'}};
const widgets = buildTaskProgressLayer(item, text, badge, agent);
const otherItem = new Actor(); otherItem.actor = otherItem;
const other = buildTaskProgressLayer(otherItem, new Actor(), new Actor(),
    {phase: 'RUNNING', workflow: {fraction: .75}});
const before = {behind: item.children[0].children[0] === widgets.track &&
    item.children[0].children[1] === text,
    firstWidth: widgets.fill.width, otherWidth: other.fill.width,
    caption: item.accessible_name};
widgets.track.width = 200;
widgets.track.handlers['notify::allocation']();
const resized = widgets.fill.width;
updateTaskProgress(widgets, {phase: 'DONE', unread_completion: true, ready_completed_at: 'finish', workflow: {fraction: 1}});
const done = {hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread')};
updateTaskProgress(widgets, {phase: 'DONE', unread_completion: false, ready_completed_at: 'finish', workflow: {fraction: 1}});
const read = {hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread')};
updateTaskProgress(widgets, {phase: 'RUNNING', workflow: {fraction: .5}});
const resumed = {shown: widgets.track.visible, width: widgets.fill.width, glow: item.styles.includes('ams-agent-unread')};
updateTaskProgress(widgets, {phase: 'RUNNING'});
print(JSON.stringify({before, resized, done, read, resumed, missingHidden: !widgets.track.visible}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({
            "before": {"behind": true, "firstWidth": 100, "otherWidth": 300, "caption": "First task · Write code 1 out of 4"},
            "resized": 50,
            "done": {"hidden": true, "glow": true}, "read": {"hidden": true, "glow": false},
            "resumed": {"shown": true, "width": 100, "glow": false}, "missingHidden": true
        })
    );
}

#[test]
fn model_status_open_menu_progress_refresh_keeps_actor_identity() {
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

#[test]
/// Render measured investigation and the remaining taskbar workflow phases.
/// Parameters: none.
/// Returns: unit after asserting segment colors, gaps and bounds.
fn model_status_segmented_task_background() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let js = run_gjs(
        &[extract_function(&source, "taskProgressRectangles")],
        r#"
const agent = {workflow: {segments: [
    {phase: 'Investigate', status: 'complete'},
    {phase: 'Plan', status: 'complete'}, {phase: 'Establish worktree', status: 'complete'},
    {phase: 'Write code', status: 'complete'}, {phase: 'Write code', status: 'complete'},
    {phase: 'Write code', status: 'in_progress'}, {phase: 'Write code', status: 'pending'},
    {phase: 'Write documentation', status: 'pending'}]}};
const rects = taskProgressRectangles(agent, 280);
const gaps = rects.slice(1).map((r, i) => r.x - rects[i].x - rects[i].width);
const bounded = [0, 1, 20, 120, 280].every(width => {
    const rs = taskProgressRectangles(agent, width);
    return rs.every((r, i) => r.x >= 0 && r.width > 0 && r.x + r.width <= width &&
        (!i || rs[i - 1].x + rs[i - 1].width <= r.x));
});
const skipped = taskProgressRectangles({workflow: {segments: [{phase: 'Plan', status: 'skipped'}]}}, 1)[0].color;
const many = taskProgressRectangles({workflow: {segments: Array.from({length: 100}, () => ({phase: 'Write code', status: 'pending'}))}}, 20);
const invalid = [{}, {workflow: {segments: 'bad'}},
    {workflow: {segments: [null]}}, {workflow: {segments: [{phase: 'unknown', status: 'complete'}]}},
    {workflow: {segments: [{phase: 'Plan', status: 'bad'}]}}];
print(JSON.stringify({colors: rects.map(r => r.color), alphas: rects.map(r => r.alpha),
    active: rects.map(r => r.active), gaps, bounded,
    edge: rects.at(-1)?.x + rects.at(-1)?.width, skipped, many: many.length, invalid: invalid.map(a => taskProgressRectangles(a, 280))}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"colors": ["151, 196, 111", "92, 168, 255", "174, 129, 255", "55, 211, 190", "55, 211, 190", "55, 211, 190", "55, 211, 190", "238, 171, 87"],
        "alphas": [0.24, 0.24, 0.24, 0.24, 0.24, 0.24, 0.12, 0.12],
        "active": [false, false, false, false, false, true, false, false],
        "gaps": [7,7,7,2,2,2,7], "bounded": true, "edge": 280, "skipped": "92, 168, 255", "many": 20, "invalid": [[],[],[],[],[]]})
    );
    println!("{:?}", ());
}

#[test]
fn model_status_segmented_actors_resize_and_retain_click_target() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const row = new Actor(), badge = new Actor();
const agent = {phase: 'RUNNING', workflow: {fraction: .5, segments: [
    {phase: 'Plan', status: 'complete'}, {phase: 'Write code', status: 'in_progress'}]}};
const widgets = buildTaskProgressLayer(item, row, badge, agent);
const first = widgets.blocks[0];
const initial = {count: widgets.blocks.length, fillHidden: !widgets.fill.visible,
    firstColor: first.style, activeColor: widgets.blocks[1].style, activeFlag: widgets.blocks[1]._amsActive,
    behind: item.children[0].children[0] === widgets.track && item.children[0].children[1] === row,
    inert: widgets.blocks.every(b => b.reactive === false)};
widgets.track.width = 100; widgets.track.height = 24;
widgets.track.handlers['notify::allocation']();
const resize = {edge: widgets.blocks[1].x + widgets.blocks[1].width, height: first.height,
    sameBlock: first === widgets.blocks[0]};
agent.workflow.segments[1].status = 'complete'; updateTaskProgress(widgets, agent);
const changed = {style: widgets.blocks[1].style, activeFlag: widgets.blocks[1]._amsActive};
agent.workflow.segments.pop(); updateTaskProgress(widgets, agent);
const shrunk = widgets.blocks.length;
updateTaskProgress(widgets, {phase: 'DONE', ready_completed_at: 'finish', unread_completion: true});
print(JSON.stringify({initial, resize, changed, shrunk,
    done: {hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread')},
    sameItem: widgets.item === item}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"initial": {"count": 2, "fillHidden": true,
        "firstColor": "background-color: rgba(92, 168, 255, 0.24);", "activeColor": "background-color: rgba(55, 211, 190, 0.24);", "activeFlag": true, "behind": true, "inert": true},
        "resize": {"edge": 100, "height": 24, "sameBlock": true},
        "changed": {"style": "background-color: rgba(55, 211, 190, 0.24);", "activeFlag": false}, "shrunk": 1,
        "done": {"hidden": true, "glow": true}, "sameItem": true})
    );
}

#[test]
fn model_status_active_segment_flashes_white_and_keeps_phase_hue() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "panelProgressWave"),
        extract_function(&source, "taskSegmentFlashStyle"),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        format!("const updater = {{ {}, {} }};",
            extract_method(&source, "_liveTaskProgressLayers"),
            extract_method(&source, "_applyPanelProgressPulse")),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const row = new Actor(), badge = new Actor();
const agent = {phase: 'RUNNING', workflow: {fraction: .5, segments: [
    {phase: 'Plan', status: 'complete'}, {phase: 'Write code', status: 'in_progress'}]}};
const widgets = buildTaskProgressLayer(item, row, badge, agent);
widgets.track.width = 200; widgets.track.height = 20;
widgets.track.handlers['notify::allocation']();
const active = widgets.blocks[1];
const base = active.style;
const button = Object.assign({_taskRows: new Map([['s', widgets]]), _panelProgressBars: new Map()}, updater);
button._applyPanelProgressPulse(1500);
const flash = active.style;
button._applyPanelProgressPulse(0);
const rest = active.style;
agent.workflow.segments[1].status = 'complete'; updateTaskProgress(widgets, agent);
const cleared = {style: active.style, flashing: active._amsFlashing};
print(JSON.stringify({base, flash, rest, cleared,
    direct: taskSegmentFlashStyle('55, 211, 190', 0.24, 1500)}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({
            "base": "background-color: rgba(55, 211, 190, 0.24);",
            "flash": "background-color: rgba(225, 248, 245, 0.66);",
            "rest": "background-color: rgba(55, 211, 190, 0.24);",
            "cleared": {"style": "background-color: rgba(55, 211, 190, 0.24);", "flashing": false},
            "direct": "background-color: rgba(225, 248, 245, 0.66);"
        })
    );
}

#[test]
fn model_status_compact_workflow_count_precedes_timer() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = [
        extract_function(&source, "formatRunTimer"),
        extract_function(&source, "modelCapacityElapsed"),
        extract_function(&source, "taskMarkedDone"),
        extract_function(&source, "displayedPhase"),
        extract_function(&source, "agentPhaseBadgeText"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const now = Date.parse('2026-10-07T12:02:05Z');
const agent = {phase: 'RUNNING', run_active: true, run_started_at: '2026-10-07T12:00:00Z',
    workflow: {phase_completed: 1, phase_total: 4, label: 'Establish worktree'}};
const text = agentPhaseBadgeText(agent, now);
const tick = agentPhaseBadgeText(agent, now + 1000);
const invalid = [{}, {phase_completed: -1, phase_total: 4}, {phase_completed: 1.5, phase_total: 4},
    {phase_completed: 1, phase_total: 0}, {phase_completed: 5, phase_total: 4},
    {phase_completed: '1', phase_total: 4}, {phase_completed: 1, phase_total: NaN}];
const bad = invalid.map(workflow => agentPhaseBadgeText({...agent, workflow}, now));
const zero = agentPhaseBadgeText({...agent, workflow: {phase_completed: 0, phase_total: 4}}, now);
const full = agentPhaseBadgeText({...agent, workflow: {phase_completed: 4, phase_total: 4}}, now);
const queued = agentPhaseBadgeText({...agent, phase: 'WAITING', queued_reset_at: '2026-10-07T12:03:05Z'}, now);
const waiting = agentPhaseBadgeText({...agent, phase: 'WAITING', run_active: false}, now);
const done = agentPhaseBadgeText({...agent, phase: 'DONE', ready_completed_at: 'finished'}, now);
const unread = agentPhaseBadgeText({...agent, phase: 'DONE', unread_completion: true}, now);
const finishedRate = agentPhaseBadgeText({phase: 'RATE', workflow: {phase_completed: 6, phase_total: 6},
    queued_reset_at: '2026-10-07T18:00:00Z'}, now);
const waitingRate = agentPhaseBadgeText({phase: 'RATE', workflow: {phase_completed: 1, phase_total: 6}}, now);
print(JSON.stringify({text, tick, bad, zero, full, queued, waiting, done, unread, finishedRate, waitingRate}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"text": "[1/4] 2:05", "tick": "[1/4] 2:06",
        "bad": ["2:05", "2:05", "2:05", "2:05", "2:05", "2:05", "2:05"],
        "zero": "[0/4] 2:05", "full": "[4/4] 2:05", "queued": "[1/4] -1:00",
        "waiting": "[1/4] WAITING", "done": "DONE", "unread": "DONE",
        "finishedRate": "DONE", "waitingRate": "[1/6] RATE"})
    );
}

/// Keep the estimate aligned and refreshable in the session row.
/// Parameters: none.
/// Returns: None.
#[test]
fn model_status_estimate_is_right_of_summary_and_refreshes_in_place() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let menu = format!(
        "const builder = {{ {} }};",
        extract_method(&source, "_agentMenuItem")
    );
    let stubs = r#"
const PopupMenu = {PopupBaseMenuItem: class extends Actor {
    constructor(options) { super(options); this.actor = this; }
}};
St.BoxLayout = Actor; St.Icon = Actor; St.Label = Actor;
Clutter.ActorAlign = {CENTER: 0, END: 1};
function codexInstanceLabel() { return null; }
"#
    .to_string();
    let snippets = vec![
        task_progress_stubs(),
        stubs,
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "sessionContextPresentation"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        agent_menu_helpers(&source),
        menu,
    ];
    let js = run_gjs(
        &snippets,
        r#"
const extension = Object.assign({_runClockActors: [], _taskRows: new Map(), _icon() { return {}; }, _providerIcon() { return {}; }}, builder);
const agent = {session_id: 'task', note_id: 'note', project_tag: 'ACC', project: 'agent_command_center',
    title: 'AI summary', branch: 'feat/example', phase: 'RUNNING', run_active: true,
    task_time_estimate: {status: 'estimated', label: '~9m left'}};
const item = extension._agentMenuItem(agent, {}, 0);
const widgets = extension._taskRows.get('task');
const row = item.children[0].children[1].children[0];
const initial = {last: row.children.at(-1).text, title: row.children.find(c => c.style_class === 'ams-agent-title').text,
    origin: row.children.find(c => c.style_class === 'ams-agent-origin').text,
    tag: row.children[0].text, aligned: row.children.at(-1).x_align === 1, expands: row.children.at(-1).x_expand};
const actor = widgets.estimateLabel;
updateTaskProgress(widgets, {...agent, task_time_estimate: {status: 'estimated', label: '~4m left'}});
const refreshed = actor.text;
updateTaskProgress(widgets, {...agent, phase: 'DONE', run_active: false});
const idle = actor.text;
const states = [null, [], {label: 123}, {status: 'complete', label: '~9m left'},
    {status: 'learning', label: 'learning time estimates'}, {status: 'overrun', label: 'past estimate'}]
    .map(task_time_estimate => taskEstimateText({...agent, task_time_estimate}));
const waiting = taskEstimateText({...agent, phase: 'STOPPED', run_active: false,
    queued_reset_at: '2099-01-01T00:00:00Z'});
print(JSON.stringify({initial, refreshed, idle, states, waiting, same: actor === widgets.estimateLabel && item === widgets.item}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"initial": {"last": "~9m left", "title": "AI summary", "tag": "ACC", "origin": "(feat/example)", "aligned": true, "expands": true},
        "refreshed": "~4m left", "idle": "", "states": ["", "", "", "", "learning time estimates", "past estimate"],
        "waiting": "~9m left", "same": true})
    );
    println!("None");
}

/// Verify refresh never appends a trailing estimate while retaining menu targets.
/// Parameters: none.
/// Returns: None after all rendered panel assertions pass.
#[test]
fn panel_refresh_has_no_trailing_estimate() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let estimate_method = if source.contains("\n    _updatePanelTaskEstimate(") {
        format!(", {}", extract_method(&source, "_updatePanelTaskEstimate"))
    } else {
        String::new()
    };
    let snippets = vec![
        format!("const methods = {{ {}{} }};", extract_method(&source, "_refresh"), estimate_method),
        r#"
const emit = print; print = value => {};
let published = {updatedAt: 'fresh', providers: [{kind: 'codex', agents: [
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'estimated', label: '~2m left'}}]}]};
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
    let result = run_gjs(
        &snippets,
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
    assert_eq!(
        result,
        serde_json::json!({"initial": ["ams-rate", "ams-count"], "open": ["ams-rate", "ams-count"],
        "missing": ["ams-rate", "ams-count"], "empty": [], "sameTarget": true})
    );
    println!("None");
}

/// Check per-workspace badge numbers precede global CLI IDs and monitor indexes.
/// Parameters: none.
/// Returns: None; assertions fail on incorrect ordering or invalid index acceptance.
#[test]
fn taskbar_window_position_ids_order_rows() {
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
fn taskbar_monitor_separators_are_workspace_local() {
    println!("parameters=none");
    assert!(gjs_available(), "gjs is required for taskbar render checks");
    let source =
        extension_source("acc-model-status@local");
    let names = [
        "monitorSortValue",
        "workspaceSortValue",
        "windowDisplaySortValue",
        "compareWorkspaceEntries",
        "groupWorkspaceEntries",
    ];
    let mut snippets: Vec<String> = names
        .iter()
        .map(|name| extract_function(&source, name))
        .collect();
    snippets.push(extract_function(&source, "paintMonitorSeparator"));
    snippets.push(extract_function(&source, "buildMonitorSeparator"));
    snippets.push(format!(
        "const button = {{ {} }};",
        extract_method(&source, "_renderMenu")
    ));
    let result = run_gjs(
        &snippets,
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
    let css =
        fs::read_to_string(repo_root().join("acc-model-status@local/stylesheet.css")).unwrap();
    assert!(css.contains(".ams-monitor-separator"));
    assert!(css.contains("background-color: transparent;"));
    assert!(css.contains("padding-top: 2px;"));
    assert!(css.contains("padding-bottom: 2px;"));
    assert!(!css.contains(".ams-monitor-separator-label"));
    println!("None");
}

/// Verify the status menu lets normal Shell shortcuts through while open.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn status_menu_hotkeys_remain_available_when_open() {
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

/// Check the actual paint callback spans arbitrary allocated widths with gaps.
/// Parameters: none.
/// Returns: None after width, dash pattern, colour and context disposal assertions.
#[test]
fn taskbar_dashed_separator_paints_full_allocated_width() {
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
fn codex_full_window_flashes_only_for_advancing_reset() {
    println!("parameters=none");
    assert!(gjs_available(), "gjs is required");
    let source =
        extension_source("agentic-cli-status@local");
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
    .map(|name| extract_constant(&source, name))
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
    let result = run_gjs(
        &snippets,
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
fn codex_flash_timer_starts_refreshes_and_stops() {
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
fn codex_flash_is_connected_to_status_rendering() {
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
fn codex_status_button_initializes_with_native_gobject() {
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

/// Render only providers that have successfully reported usable usage windows.
/// Parameters: none.
/// Returns: None.
#[test]
fn status_panel_hides_providers_without_verified_usage() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let render = extract_method(&source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment",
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
    let panel_divider = extract_constant(&source, "PANEL_DIVIDER");
    let probe = format!(
        r#"
        {availability}
        const CLUTTER_MARKUP_PREFIX = '';
        const NEUTRAL_COLOR = '#999';
        {panel_divider}
        const GLib = {{get_real_time: () => 2000000000}};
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
    let result = run_gjs(&[], &probe);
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
    println!("None");
}

/// Keep verified Codex accounts visible even if another account cannot report usage.
/// Parameters: none.
/// Returns: None.
#[test]
fn status_panel_filters_codex_accounts_independently() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
    let render = extract_method(&source, "render");
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment",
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
        button._syncCodexFlash = () => {{}}; button._appendForecastSection = () => {{}};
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

/// Keep the idle warning through transient snapshots and recognize precise metadata promptly.
/// Parameters: none.
/// Returns: None.
#[test]
fn codex_idle_flash_survives_boot_snapshot_reordering() {
    println!("parameters=none");
    let source =
        extension_source("agentic-cli-status@local");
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
    .map(|name| extract_constant(&source, name))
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
    let result = run_gjs(
        &snippets,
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

/// Exercise session context in the real menu and hover row builder.
/// Parameters: none.
/// Returns: None.
#[test]
fn model_status_active_context_appears_below_menu_row_and_fills_hover() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let menu = format!(
        "const builder = {{ {}, {} }};",
        extract_method(&source, "_agentMenuItem"),
        extract_method(&source, "_updateTaskRows")
    );
    let stubs = r#"
const PopupMenu = {PopupBaseMenuItem: class extends Actor { constructor(options) { super(options); this.actor = this; } }};
St.BoxLayout = Actor; St.Icon = Actor; St.Label = Actor;
Clutter.ActorAlign = {CENTER: 0, END: 1};
function codexInstanceLabel() { return null; }
"#.to_string();
    let snippets = vec![
        task_progress_stubs(),
        stubs,
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "sessionContextPresentation"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        agent_menu_helpers(&source),
        menu,
    ];
    let result = run_gjs(
        &snippets,
        r#"
const extension = Object.assign({_runClockActors: [], _taskRows: new Map(), _icon() { return {}; }, _providerIcon() { return {}; }}, builder);
const goal = {session_id: 'x', phase: 'RUNNING', session_context: {kind: 'goal', text: 'Create a useful feature for this session and then verify it carefully'}};
const item = extension._agentMenuItem(goal, {}, 0);
const container = item.children[0].children[1];
const label = container.children[1];
const initial = {below: container.children[0].style_class === 'ams-agent-row', text: label.text, style: label.style, visible: label.visible};
const widgets = extension._taskRows.get('x');
updateTaskProgress(widgets, {...goal, session_context: {kind:'prompt', text:'Latest human request'}});
const prompt = {text:label.text, style:label.style, visible:label.visible};
updateTaskProgress(widgets, {...goal, phase:'DONE'});
const inactive = label.visible;
updateTaskProgress(widgets, goal);
extension._updateTaskRows({providers: []});
const missing = label.visible;
const hoverLabel = extension._agentMenuItem(goal, {}, 0, false).children[0].children[1].children[1];
const hover = {text: hoverLabel.text, width: hoverLabel.width, ellipsize: hoverLabel.clutter_text?.ellipsize};
print(JSON.stringify({initial, prompt, inactive, missing, hover}));
"#,
    );
    assert_eq!(result["initial"]["below"], true);
    assert_eq!(result["initial"]["visible"], true);
    assert!(result["initial"]["text"]
        .as_str()
        .unwrap()
        .contains("Create a useful feature"));
    assert!(result["initial"]["style"]
        .as_str()
        .unwrap()
        .contains("#c59af4"));
    assert_eq!(result["prompt"]["text"], "Latest human request");
    assert!(result["prompt"]["style"]
        .as_str()
        .unwrap()
        .contains("#a9bac8"));
    assert_eq!(result["inactive"], false);
    assert_eq!(result["missing"], false);
    assert_eq!(
        result["hover"]["text"],
        "Create a useful feature for this session and then verify it carefully"
    );
    assert_eq!(result["hover"]["width"], 0);
    assert_eq!(result["hover"]["ellipsize"], 3);
    println!("None");
}

/// Omit projected exhaustion suffixes from Codex instance popup rows.
/// Parameters: none.
/// Returns: None.
#[test]
fn codex_menu_omits_exhaustion_projections() {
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
fn status_panel_routes_each_codex_account_to_its_menu() {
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
    let render_helpers = ["blockedCodexAccountSet", "hideAllSegments", "renderNonCodexSegment",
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
      const PopupMenu={{PopupSeparatorMenuItem:class {{}}}}, updateCodexWindowTracking=()=>{{}},
        flashingCodexBarMarkup=()=>'', codexInstanceTitle=x=>`Codex ${{x.id}}`;
      {render_helpers}
        {render_helpers}
      class Button {{ {render} }}
      const b=new Button(), sections=[];
      b._segments=new Map([['codex',{{visible:true}}]]); b._codexTracking=new Map(); b._codexTiles=new Map();
      b._renderCodexTiles=()=>{{}};
      b._syncCodexFlash=()=>{{}}; b._appendForecastSection=()=>{{}};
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
fn status_panel_schedules_restriction_and_poll_refresh() {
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
fn antigravity_menu_matches_codex_limit_format() {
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
    let ag_3p_5h = result["antigravity"][2].as_str().unwrap();
    let ag_3p_week = result["antigravity"][3].as_str().unwrap();
    assert_eq!(ag_5h, codex_5h);
    assert_eq!(ag_week, codex_week);
    assert_eq!(ag_3p_5h, codex_5h.replacen("5h:", "Claude/GPT 5h:", 1));
    assert_eq!(ag_3p_week, codex_week.replacen("week:", "Claude/GPT week:", 1));
    for line in [codex_5h, codex_week, ag_5h, ag_week, ag_3p_5h, ag_3p_week] {
        assert!(line.contains(" — resets "), "expected reset clock in {line}");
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
fn opencode_free_segment_shows_estimate_and_reset_time() {
    println!("parameters=none");
    if !gjs_available() {
        eprintln!("gjs not installed; skipping");
        return;
    }
    let source =
        extension_source("agentic-cli-status@local");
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
    .map(|name| extract_constant(&source, name));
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
        snippets.push(extract_function(&source, name));
    }
    // Newer bases route grouped windows through this helper inside segmentMarkup.
    if source.contains("function windowGroupPrefix(") {
        snippets.push(extract_function(&source, "windowGroupPrefix"));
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
    let result = run_gjs(&snippets, probe);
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
    println!("None");
}

/// The details menu lists the window kind and extra detail lines for OpenCode Free.
/// Parameters: none.
/// Returns: None after the gjs probe assertions pass.
#[test]
fn opencode_free_menu_lists_window_kind_and_detail_lines() {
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
