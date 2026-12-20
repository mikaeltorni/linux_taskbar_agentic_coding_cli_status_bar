//! Grok CLI pane snapshot and tmux collection helpers.
#![allow(unused_imports)]
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use crate::collectors::codex::refresh_codex_reset_counts;
use crate::collectors::codex_reset_credits::read_codex_rate_limit_metadata;
use crate::collectors::openrouter::OpenRouterFetch;
use crate::collectors::{
    codex_home_authenticated, codex_status_send_failed, collect_claude, collect_codex_accounts,
    collect_codex_reset_forecast, collect_cursor, collect_grok, collect_opencode_go,
    collect_antigravity, collect_opencode_free, collect_openrouter, collect_vibe, load_codex_account_registry, parse_pane, selected_codex_home,
};
use crate::config::{
    load_config, slash_command, state_dir, CLI_IDS, CODEX_RESET_FORECAST_STALE_AFTER_SECONDS,
};
use crate::http::HttpOpener;
use crate::logging;
use crate::snapshot::{carry_last_reading, carry_reset_metadata};
use crate::tmux::{
    codex_console_window, console_codex_home, ensure_console, real_sleep, refresh_and_capture,
    resolve_cli_binary, take_codex_console_refresh, tmux_available, tmux_console_cli_ids,
    CodexConsole, RealTmux, TmuxRunner,
};
use super::super::*;
use super::*;

/// Parse a grok pane capture into a snapshot, attaching the billing plan.
///
/// Parameters: plan - billing plan value; text - captured pane text;
///   observed_at - capture timestamp; now - current time used for parsing.
/// Returns: the merged pane snapshot, or None when the pane has no windows.
pub fn grok_pane_snapshot(plan: &Option<Value>, text: &str, observed_at: f64, now: f64) -> Option<Value> {
    let pane = parse_pane("grok", text, Some(now));
    if pane
        .get("windows")
        .and_then(Value::as_array)
        .map(|a| a.is_empty())
        .unwrap_or(true)
    {
        return None;
    }
    let mut merged = pane;
    merged["plan"] = if plan.as_ref().map(|p| !p.is_null()).unwrap_or(false) {
        plan.clone().unwrap()
    } else {
        merged.get("plan").cloned().unwrap_or(Value::Null)
    };
    merged["observed_at"] = json!(observed_at);
    Some(merged)
}

/// Carry a previous tmux-pane grok reading onto the billing snapshot.
///
/// Parameters: billing - headless billing snapshot; last - previous snapshot;
///   plan - billing plan value.
/// Returns: the carried snapshot.
pub fn carry_grok_pane_reading(billing: &Value, last: &Value, plan: &Option<Value>) -> Value {
    let mut carried = billing.clone();
    for key in ["source", "observed_at", "windows", "error"] {
        if let Some(value) = last.get(key) {
            carried[key] = value.clone();
        }
    }
    if carried.get("plan").map(|p| p.is_null()).unwrap_or(true) {
        carried["plan"] = last
            .get("plan")
            .cloned()
            .filter(|p| !p.is_null())
            .unwrap_or_else(|| plan.clone().unwrap_or(Value::Null));
    }
    carried
}

/// Merge Grok billing and console readings with a fixed priority.
pub fn resolve_grok_snapshot(
    billing: &Value,
    live_text: Option<&str>,
    saved_text: Option<&str>,
    saved_at: Option<f64>,
    last: Option<&Value>,
    source_mode: &str,
    tmux_enabled: bool,
    now: f64,
    stale_after: i64,
    tmux_throttled: bool,
) -> Value {
    let plan = billing.get("plan").cloned();
    if source_mode == "headless"
        || !tmux_enabled
        || billing
            .get("windows")
            .and_then(Value::as_array)
            .map(|a| !a.is_empty())
            .unwrap_or(false)
    {
        return billing.clone();
    }
    if let Some(live_text) = live_text {
        if let Some(live_snap) = grok_pane_snapshot(&plan, live_text, now, now) {
            return live_snap;
        }
    }
    if let (Some(saved_text), Some(saved_at)) = (saved_text, saved_at) {
        if now - saved_at <= stale_after as f64 {
            if let Some(saved_snap) = grok_pane_snapshot(&plan, saved_text, saved_at, now) {
                return saved_snap;
            }
        }
    }
    if tmux_throttled {
        if let Some(last) = last {
            if last.get("source").and_then(Value::as_str) == Some("tmux_pane")
                && last
                    .get("windows")
                    .and_then(Value::as_array)
                    .map(|a| !a.is_empty())
                    .unwrap_or(false)
                && !is_stale(last, stale_after, now)
            {
                return carry_grok_pane_reading(billing, last, &plan);
            }
        }
    }
    billing.clone()
}

/// Decide whether a live tmux refresh is wanted for the grok CLI.
///
/// Parameters: source_mode - configured source; tmux_enabled - tmux toggle;
///   billing - headless billing snapshot; stale_after - freshness interval;
///   now - current time; last_tmux_attempt - previous attempt timestamp.
/// Returns: true when a live console refresh should run this tick.
pub fn grok_tmux_wanted(
    source_mode: &str,
    tmux_enabled: bool,
    billing: &Value,
    stale_after: i64,
    now: f64,
    last_tmux_attempt: Option<f64>,
) -> bool {
    tmux_enabled
        && (source_mode == "auto" || source_mode == "tmux")
        && (source_mode == "tmux" || is_stale(billing, stale_after, now) || source_mode == "auto")
        && last_tmux_attempt
            .map(|prev| now - prev >= TMUX_REFRESH_MIN_INTERVAL_SECONDS)
            .unwrap_or(true)
}

/// Persist a captured pane text when it parses to non-empty windows.
///
/// Parameters: home - account home; key - pane capture key; text - captured
///   text; now - current time used for parsing.
/// Returns: none.
pub fn save_grok_pane_if_windows(home: &Path, text: &str, now: f64) {
    if parse_pane("grok", text, Some(now))
        .get("windows")
        .and_then(Value::as_array)
        .map(|a| !a.is_empty())
        .unwrap_or(false)
    {
        save_pane_capture(home, "grok", text);
    }
}

pub fn collect_grok_cli(
    cli_config: &Value,
    tmux_config: &Value,
    home: &Path,
    last: Option<&Value>,
    now: f64,
    tmux_refresh_request: Option<&dyn Fn(&str, &str, &str) -> bool>,
    hooks: &PollHooks,
) -> Value {
    let source_mode = cli_config
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    let stale_after = cli_config
        .get("stale_after_seconds")
        .and_then(Value::as_i64)
        .unwrap_or(1800);
    let tmux_enabled = tmux_config
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let billing = collect_grok(home);
    let mut last_tmux_attempt = last.and_then(|l| l.get("tmux_attempt_at").and_then(Value::as_f64));
    let tmux_wanted = grok_tmux_wanted(source_mode, tmux_enabled, &billing, stale_after, now, last_tmux_attempt);
    let mut live_text = None;
    if tmux_wanted {
        let session = tmux_session(tmux_config);
        if let Some(request) = tmux_refresh_request {
            if request(session, "grok", "grok") {
                last_tmux_attempt = Some(now);
            }
        } else {
            last_tmux_attempt = Some(now);
            live_text = do_refresh_and_capture(session, "grok", "grok", hooks);
        }
    }
    let (saved_text, saved_at) = if (source_mode == "auto" || source_mode == "tmux") && tmux_enabled {
        load_pane_capture(home, "grok")
    } else {
        (None, None)
    };
    let mut snapshot = resolve_grok_snapshot(
        &billing,
        live_text.as_deref(),
        saved_text.as_deref(),
        saved_at,
        last,
        source_mode,
        tmux_enabled,
        now,
        stale_after,
        !tmux_wanted,
    );
    snapshot = carry_window_resets(snapshot, &[&billing]);
    snapshot = carry_last_reading(snapshot, last);
    if let Some(live_text) = live_text.as_deref() {
        save_grok_pane_if_windows(home, live_text, now);
    }
    if let Some(attempt) = last_tmux_attempt {
        snapshot["tmux_attempt_at"] = json!(attempt);
    }
    snapshot["stale"] = json!(is_stale(&snapshot, stale_after, now));
    snapshot
}
