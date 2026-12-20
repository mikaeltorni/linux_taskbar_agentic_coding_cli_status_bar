//! Console window refresh and live pane capture helpers.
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

/// Refresh every console window of a CLI and merge the captured panes.
///
/// Parameters: snapshot - current snapshot; cli_id - provider; home - account
///   home; session - tmux session; source_mode - configured source; tmux_enabled -
///   tmux toggle; tmux_wanted - live refresh wanted; request - injected refresh
///   hook; stale_after - freshness interval; last - previous snapshot; now -
///   current time; hooks - test/production hooks.
/// Returns: the merged snapshot and the last tmux attempt timestamp, if any.
#[allow(clippy::too_many_arguments)]
pub fn refresh_all_consoles(
    mut snapshot: Value,
    cli_id: &str,
    home: &Path,
    session: &str,
    source_mode: &str,
    tmux_enabled: bool,
    tmux_wanted: bool,
    tmux_refresh_request: Option<&dyn Fn(&str, &str, &str) -> bool>,
    stale_after: i64,
    last: Option<&Value>,
    now: f64,
    hooks: &PollHooks,
) -> (Value, Option<f64>) {
    let mut last_tmux_attempt = None;
    // Every CLI owns one console window, and Codex owns one per ACC account,
    // so an idle login keeps reporting its own limits instead of waiting for
    // the selected account's window to be pointed at it.
    for console in console_targets(cli_id, &snapshot, home) {
        let (merged, attempt) = refresh_console_pane(
            snapshot,
            cli_id,
            &console,
            session,
            source_mode,
            tmux_enabled,
            tmux_wanted,
            tmux_refresh_request,
            stale_after,
            last,
            now,
            hooks,
            home,
        );
        snapshot = merged;
        if attempt.is_some() {
            last_tmux_attempt = attempt;
        }
    }
    (snapshot, last_tmux_attempt)
}

/// Plan the console refresh: drop recreated-console captures and decide tmux use.
///
/// Parameters: cli_id - provider; home - account home; tmux_config - tmux config;
///   snapshot - carried snapshot; source_mode - configured source; stale_after -
///   freshness interval; now - current time; last_tmux_attempt - previous attempt.
/// Returns: true when a live console refresh should run this tick.
pub fn console_tmux_plan(
    cli_id: &str,
    home: &Path,
    tmux_config: &Value,
    snapshot: &Value,
    source_mode: &str,
    stale_after: i64,
    now: f64,
    last_tmux_attempt: Option<f64>,
) -> bool {
    // Windows rebuilt for a different login this tick: their saved pane text
    // still shows the old account, so it is dropped and captured again now.
    let recreated_consoles = if cli_id == "codex" {
        take_codex_console_refresh()
    } else {
        HashSet::new()
    };
    let force_codex_refresh = !recreated_consoles.is_empty();
    drop_recreated_console_pane_captures(home, &recreated_consoles);
    cli_tmux_wanted(
        cli_id,
        source_mode,
        tmux_config,
        snapshot,
        stale_after,
        now,
        force_codex_refresh,
        last_tmux_attempt,
    )
}

/// Drop saved pane captures of consoles recreated for a new login this tick.
///
/// Parameters: home - account home; recreated - recreated console window names.
/// Returns: none.
pub fn drop_recreated_console_pane_captures(home: &Path, recreated: &HashSet<String>) {
    for window in recreated {
        let stale_pane = state_dir(Some(home))
            .join(PANE_DIR_NAME)
            .join(format!("{window}.txt"));
        if stale_pane.is_file() {
            let _ = fs::remove_file(&stale_pane);
            logging::info(format!(
                "dropped stale Codex pane capture for {window} after console login change"
            ));
        }
    }
}

/// Decide whether a live tmux refresh is wanted for this CLI this tick.
///
/// Parameters: cli_id - provider; source_mode - configured source; tmux_config -
///   tmux config; snapshot - headless snapshot; stale_after - freshness interval;
///   now - current time; force_codex_refresh - a console was recreated;
///   last_tmux_attempt - previous attempt timestamp.
/// Returns: true when a live console refresh should run this tick.
pub fn cli_tmux_wanted(
    cli_id: &str,
    source_mode: &str,
    tmux_config: &Value,
    snapshot: &Value,
    stale_after: i64,
    now: f64,
    force_codex_refresh: bool,
    last_tmux_attempt: Option<f64>,
) -> bool {
    slash_command(cli_id).is_some()
        && tmux_config
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        && (source_mode == "auto" || source_mode == "tmux")
        && (source_mode == "tmux"
            || is_stale(snapshot, stale_after, now)
            || (cli_id == "codex" && source_mode == "auto"))
        && (force_codex_refresh
            || last_tmux_attempt
                .map(|prev| now - prev >= TMUX_REFRESH_MIN_INTERVAL_SECONDS)
                .unwrap_or(true))
}

/// Copy the endpoint throttling marks out of a snapshot.
///
/// Parameters: snapshot - headless snapshot.
/// Returns: an object with the checked_at/retry_after_until keys present.
pub fn collect_endpoint_marks(snapshot: &Value) -> Value {
    let mut endpoint_marks = json!({});
    for key in ["checked_at", "retry_after_until"] {
        if let Some(value) = snapshot.get(key) {
            endpoint_marks[key] = value.clone();
        }
    }
    endpoint_marks
}

/// Run a live console refresh, capturing and persisting the pane text.
///
/// Parameters: session - tmux session; cli_id - provider; window - console
///   window; request - injected refresh hook; hooks - test/production hooks;
///   home - account home; now - current time.
/// Returns: the captured text, its observation time, and the attempt stamp.
pub fn request_live_pane(
    session: &str,
    cli_id: &str,
    window: &str,
    tmux_refresh_request: Option<&dyn Fn(&str, &str, &str) -> bool>,
    hooks: &PollHooks,
    home: &Path,
    now: f64,
) -> (Option<String>, Option<f64>, Option<f64>) {
    if let Some(request) = tmux_refresh_request {
        if request(session, cli_id, window) {
            return (None, None, Some(now));
        }
        return (None, None, None);
    }
    let text = do_refresh_and_capture(session, cli_id, window, hooks);
    if let Some(text) = text.as_deref() {
        save_pane_capture(home, window, text);
    }
    (text, Some(now), Some(now))
}

/// Reuse a fresh saved pane capture for a console when allowed.
///
/// Parameters: home - account home; console - target console; source_mode -
///   configured source; tmux_enabled - tmux toggle; refresh_injected - refresh
///   hook was injected; stale_after - freshness interval; last - previous
///   snapshot; now - current time; console_owns_account - the console window is
///   dedicated to its account.
/// Returns: the saved text and its observation time, when reusable.
#[allow(clippy::too_many_arguments)]
pub fn reuse_saved_pane(
    home: &Path,
    console: &ConsoleTarget,
    source_mode: &str,
    tmux_enabled: bool,
    refresh_injected: bool,
    stale_after: i64,
    last: Option<&Value>,
    now: f64,
    console_owns_account: bool,
) -> (Option<String>, Option<f64>) {
    if !(refresh_injected && tmux_enabled && (source_mode == "auto" || source_mode == "tmux")) {
        return (None, None);
    }
    let (saved_text, saved_at) = load_pane_capture(home, &console.window);
    if let (Some(saved_text), Some(saved_at)) = (saved_text, saved_at) {
        let last_checked = console_pane_checked_at(last, console.instance_id);
        let pane_fresh = now - saved_at <= stale_after as f64;
        if pane_fresh && (saved_at > last_checked || console_owns_account) {
            return (Some(saved_text), Some(saved_at));
        }
    }
    (None, None)
}

/// Refresh one console window and merge its captured pane into the snapshot.
///
/// Parameters: snapshot - current snapshot; cli_id - provider; console - target
///   console window; session - tmux session; source_mode - configured source;
///   tmux_enabled - tmux toggle; tmux_wanted - live refresh wanted; request -
///   injected refresh request hook; stale_after - freshness interval; last -
///   previous snapshot; now - current time; hooks - test/production hooks; home -
///   account home.
/// Returns: the merged snapshot and the last tmux attempt timestamp, if any.
#[allow(clippy::too_many_arguments)]
pub fn refresh_console_pane(
    mut snapshot: Value,
    cli_id: &str,
    console: &ConsoleTarget,
    session: &str,
    source_mode: &str,
    tmux_enabled: bool,
    tmux_wanted: bool,
    tmux_refresh_request: Option<&dyn Fn(&str, &str, &str) -> bool>,
    stale_after: i64,
    last: Option<&Value>,
    now: f64,
    hooks: &PollHooks,
    home: &Path,
) -> (Value, Option<f64>) {
    let mut last_tmux_attempt = None;
    let mut pane_text: Option<String> = None;
    let mut pane_observed_at: Option<f64> = None;
    // Identity of the login this console is running, read from the pane
    // process environment. Every `/status` capture belongs to that account
    // and to no other, which is what keeps two ChatGPT logins from sharing
    // one reading.
    let console_home: Option<String> = if cli_id == "codex" && tmux_enabled {
        console_home_of(hooks, session, &console.window)
    } else {
        None
    };
    // A window dedicated to one account stays authoritative for it, so its
    // capture is re-applied even when the pane text has not changed.
    let console_owns_account = console
        .home
        .as_deref()
        .zip(console_home.as_deref())
        .is_some_and(|(want, got)| Path::new(got) == want);
    if tmux_wanted {
        let (text, observed_at, attempt) = request_live_pane(
            session,
            cli_id,
            &console.window,
            tmux_refresh_request,
            hooks,
            home,
            now,
        );
        pane_text = text;
        pane_observed_at = observed_at;
        last_tmux_attempt = attempt;
    }
    let (saved_text, saved_observed_at) = reuse_saved_pane(
        home,
        console,
        source_mode,
        tmux_enabled,
        tmux_refresh_request.is_some(),
        stale_after,
        last,
        now,
        console_owns_account,
    );
    if saved_text.is_some() {
        pane_text = saved_text;
        pane_observed_at = saved_observed_at;
    }
    if let (Some(text), Some(observed_at)) = (pane_text.as_deref(), pane_observed_at) {
        snapshot = merge_console_pane(
            snapshot,
            cli_id,
            text,
            observed_at,
            source_mode,
            stale_after,
            last,
            now,
            console_home.as_deref(),
        );
    }
    (snapshot, last_tmux_attempt)
}

/// Merge a captured console pane into the snapshot, codex-aware.
///
/// Parameters: snapshot - current snapshot; cli_id - provider; text - captured
///   pane text; observed_at - capture time; source_mode - configured source;
///   stale_after - freshness interval; last - previous snapshot; now - current
///   time; console_home - login identity of the console window.
/// Returns: the merged snapshot.
#[allow(clippy::too_many_arguments)]
pub fn merge_console_pane(
    snapshot: Value,
    cli_id: &str,
    text: &str,
    observed_at: f64,
    source_mode: &str,
    stale_after: i64,
    last: Option<&Value>,
    now: f64,
    console_home: Option<&str>,
) -> Value {
    if cli_id == "codex" && snapshot.get("instances").is_some() {
        apply_codex_live_pane(
            snapshot,
            text,
            observed_at,
            source_mode,
            stale_after,
            last,
            now,
            console_home,
        )
    } else {
        merge_cli_pane(
            snapshot,
            cli_id,
            text,
            observed_at,
            source_mode,
            stale_after,
            last,
            now,
        )
    }
}
