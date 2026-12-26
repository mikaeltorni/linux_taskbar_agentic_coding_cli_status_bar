//! Usage-history burn-rate forecasting and account limit projection.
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
use super::*;

/// Maximum age of the tracker's running-state evidence. A loaded machine can
/// publish over a minute late, and that must not read as an idle account.
pub const FORECAST_ACTIVITY_MAX_AGE: f64 = 120.0;

/// Allow for the minute cadence of the read-only Codex metadata collector.
pub const FORECAST_SAMPLE_MAX_AGE: f64 = 120.0;

/// Allow for the five-minute cadence of the read-only Vibe account read.
pub const VIBE_FORECAST_SAMPLE_MAX_AGE: f64 = 700.0;

/// Allow for a delayed read after Claude's configured endpoint interval.
pub const CLAUDE_FORECAST_READ_GRACE: f64 = 60.0;

/// Tolerance in seconds when matching the same reset window across sources or API jitter.
pub const FORECAST_RESET_MATCH_TOLERANCE: f64 = 90.0;

/// Minimum intervals before the newest one is compared against the established rate for change detection.
pub const FORECAST_MIN_RECENT_INTERVALS: usize = 2;

/// Newest-interval to established-rate ratio outside this band is a sudden change.
pub const FORECAST_CHANGE_RATIO: f64 = 1.75;

/// EWMA weight on the newest interval rate while the burn rate looks stable.
pub const FORECAST_EWMA_ALPHA_CALM: f64 = 0.3;

/// EWMA weight on the newest interval rate right after a detected sudden change.
pub const FORECAST_EWMA_ALPHA_CHANGE: f64 = 0.85;

/// Minimum percentage-point rise counted as real quota consumption rather than floating-point jitter.
pub const FORECAST_MIN_MEASURABLE_RISE: f64 = 0.01;

/// Maximum meaningful exhaustion projection horizon (365 days in seconds).
pub const FORECAST_MAX_HORIZON_SECONDS: f64 = 365.0 * 86_400.0;

const ANTIGRAVITY_POOL_GEMINI: &str = "gemini";
const ANTIGRAVITY_POOL_CLAUDE_GPT: &str = "claude_gpt";

/// Map a running Antigravity tracker entry to the quota pools its model consumes.
/// Parameters: row - tracker snapshot entry for a running Antigravity session.
/// Returns: pool keys activated by the entry's model, or both pools when the model is absent.
fn antigravity_entry_pools(row: &Value) -> &'static [&'static str] {
    println!("row={row}");
    let model = row["model"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .or_else(|| {
            row["task_time_estimate"]["model"]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
        });
    let result: &'static [&'static str] = match model {
        Some(text) => {
            let lower = text.to_ascii_lowercase();
            if lower.starts_with("claude") || lower.starts_with("gpt") {
                &[ANTIGRAVITY_POOL_CLAUDE_GPT]
            } else {
                &[ANTIGRAVITY_POOL_GEMINI]
            }
        }
        None => &[ANTIGRAVITY_POOL_GEMINI, ANTIGRAVITY_POOL_CLAUDE_GPT],
    };
    println!("{result:?}");
    result
}

/// Map an Antigravity quota window label to its owning model pool.
/// Parameters: label - Antigravity quota window label.
/// Returns: "claude_gpt" for Claude/GPT windows and "gemini" for Gemini windows.
fn antigravity_window_pool(label: &str) -> &'static str {
    println!("label={label}");
    let result = if label.starts_with("Claude/GPT ") {
        ANTIGRAVITY_POOL_CLAUDE_GPT
    } else {
        ANTIGRAVITY_POOL_GEMINI
    };
    println!("{result}");
    result
}

/// Load the earliest current run for each tracked session of one harness kind.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds; kind - session kind to match.
/// Returns: per-key earliest start epochs (Codex keys are instance ids, Antigravity keys are pool names, other kinds key on the kind itself), with the publication expiry epoch.
pub fn forecast_activity(home: &Path, now: f64, kind: &str) -> (HashMap<String, f64>, f64) {
    println!("home={home:?}, now={now}, kind={kind}");
    let path = crate::collectors::codex::tracker_state_dir(home).join("agent_status_snapshot.json");
    let payload: Value = fs::read(path).ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null);
    let timestamp = |value: &Value| {
        chrono::DateTime::parse_from_rfc3339(value.as_str()?).ok()
            .map(|time| time.timestamp_micros() as f64 / 1_000_000.0)
    };
    let updated = timestamp(&payload["updated_at"]).unwrap_or(0.0);
    let expires = updated + FORECAST_ACTIVITY_MAX_AGE;
    let mut running = HashMap::<String, f64>::new();
    if updated > 0.0 && now < expires && updated <= now + 5.0 {
        for row in payload["entries"].as_array().into_iter().flatten() {
            if row["kind"] != kind || row["phase"] != "RUNNING" || row["run_active"] != true {
                continue;
            }
            let started = timestamp(&row["run_started_at"]).filter(|time| *time <= now.min(updated));
            let Some(started) = started else {
                continue;
            };
            if kind == "antigravity" {
                for pool in antigravity_entry_pools(row) {
                    running.entry((*pool).to_string())
                        .and_modify(|first| *first = first.min(started))
                        .or_insert(started);
                }
                continue;
            }
            let key = if kind == "codex" {
                row["codex_instance"].as_i64()
                    .filter(|id| *id > 0)
                    .map(|id| id.to_string())
                    .or_else(|| row["codex_instance"].as_str()
                        .and_then(|text| text.parse::<i64>().ok())
                        .filter(|id| *id > 0)
                        .map(|id| id.to_string()))
            } else {
                Some(kind.to_string())
            };
            if let Some(key) = key {
                running.entry(key).and_modify(|first| *first = first.min(started)).or_insert(started);
            }
        }
    }
    let result = (running, expires);
    println!("{result:?}");
    result
}

/// Load the earliest current run for each tracked Codex instance.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: running instances and their start epochs, with the publication expiry epoch.
pub fn codex_forecast_activity(home: &Path, now: f64) -> (HashMap<i64, f64>, f64) {
    println!("home={home:?}, now={now}");
    let (running, expires) = forecast_activity(home, now, "codex");
    let instances = running.into_iter()
        .filter_map(|(key, started)| key.parse::<i64>().ok().map(|id| (id, started)))
        .collect();
    let result = (instances, expires);
    println!("{result:?}");
    result
}

/// Load the earliest current run for Mistral Vibe sessions.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: the earliest Vibe run start, with the publication expiry epoch.
pub fn vibe_forecast_activity(home: &Path, now: f64) -> (Option<f64>, f64) {
    println!("home={home:?}, now={now}");
    let (running, expires) = forecast_activity(home, now, "vibe");
    let result = (running.get("vibe").copied(), expires);
    println!("{result:?}");
    result
}

/// Load the earliest current run for each Antigravity quota pool.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: per-pool earliest Antigravity run starts, with the publication expiry epoch.
pub fn antigravity_forecast_activity(home: &Path, now: f64) -> (HashMap<String, f64>, f64) {
    println!("home={home:?}, now={now}");
    let result = forecast_activity(home, now, "antigravity");
    println!("{result:?}");
    result
}

/// Load the earliest current run for Claude Code sessions.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: the earliest Claude run start, with the publication expiry epoch.
pub fn claude_forecast_activity(home: &Path, now: f64) -> (Option<f64>, f64) {
    println!("home={home:?}, now={now}");
    let (running, expires) = forecast_activity(home, now, "claude");
    let result = (running.get("claude").copied(), expires);
    println!("{result:?}");
    result
}

/// Burn rates between measured rises at or above FORECAST_MIN_MEASURABLE_RISE, so sub-noise jitter is ignored.
/// Parameters: history - retained samples in time order.
/// Returns: (end epoch, percentage points per second) for each measurable rise since the previous rise or the first sample.
pub fn interval_rates(history: &[(f64, f64)]) -> Vec<(f64, f64)> {
    println!("history={history:?}");
    let mut result = Vec::new();
    let mut base = history.first().copied();
    for (at, used) in history.iter().copied() {
        if let Some((from, before)) = base.filter(|(from, before)| at > *from && used - *before >= FORECAST_MIN_MEASURABLE_RISE) {
            result.push((at, (used - before) / (at - from)));
            base = Some((at, used));
        }
    }
    println!("{result:?}");
    result
}

/// Measure the average burn rate over a span of the history.
/// Parameters: history - retained samples in time order; since - only samples at or after this epoch count.
/// Returns: percentage points per second over the whole span, or None when fewer than two samples qualify.
pub fn span_rate(history: &[(f64, f64)], since: f64) -> Option<f64> {
    println!("history={history:?}, since={since}");
    let first = history.iter().find(|(at, _)| *at >= since);
    let last = history.iter().rev().find(|(at, _)| *at >= since);
    let result = first.zip(last)
        .and_then(|(first, last)| {
            let elapsed = last.0 - first.0;
            let increase = last.1 - first.1;
            (elapsed > 0.0 && increase >= 0.0).then_some(increase / elapsed)
        });
    println!("{result:?}");
    result
}

/// Estimate the current burn rate and spread measured consumption over trailing flat time.
/// Parameters: history - retained samples in time order.
/// Returns: adaptive percentage points per second (Some(0.0) when no rise reached FORECAST_MIN_MEASURABLE_RISE, None without a usable interval) and whether the rate shifted sharply.
pub fn adaptive_burn_rate(history: &[(f64, f64)]) -> (Option<f64>, bool) {
    println!("history={history:?}");
    let moving_intervals = interval_rates(history);
    if moving_intervals.is_empty() {
        let result = (span_rate(history, f64::NEG_INFINITY).map(|_| 0.0), false);
        println!("{result:?}");
        return result;
    }
    let plateau = history.last().zip(moving_intervals.last())
        .filter(|((last, _), (last_rise, _))| last > last_rise);
    let measured_history = plateau.map_or(history, |(_, (last_rise, _))| {
        &history[..history.partition_point(|(at, _)| at <= last_rise)]
    });

    let long_rate = span_rate(measured_history, f64::NEG_INFINITY);
    let mut established = long_rate;
    for (_, rate) in moving_intervals.iter().take(moving_intervals.len().saturating_sub(1)) {
        established = Some(match established {
            Some(current) => FORECAST_EWMA_ALPHA_CALM * rate + (1.0 - FORECAST_EWMA_ALPHA_CALM) * current,
            None => *rate,
        });
    }
    let mut changed = match (established, moving_intervals.last()) {
        (Some(base), Some((_, latest))) if moving_intervals.len() >= FORECAST_MIN_RECENT_INTERVALS && base > 0.0 => {
            *latest > base * FORECAST_CHANGE_RATIO || *latest < base / FORECAST_CHANGE_RATIO
        }
        _ => false,
    };
    let alpha = if changed { FORECAST_EWMA_ALPHA_CHANGE } else { FORECAST_EWMA_ALPHA_CALM };
    let mut ewma = long_rate;
    for (_, rate) in &moving_intervals {
        ewma = Some(match ewma {
            Some(current) => alpha * rate + (1.0 - alpha) * current,
            None => *rate,
        });
    }
    if let Some(((last, _), (last_rise, _))) = plateau {
        let first = history[0].0;
        let fraction = (last_rise - first) / (last - first);
        ewma = ewma.map(|rate| rate * fraction);
        changed = fraction < 1.0 / FORECAST_CHANGE_RATIO;
    }
    let result = (ewma.filter(|rate| rate.is_finite()), changed);
    println!("{result:?}");
    result
}

/// Check whether a prior window snapshot belongs to the same rate-limit window.
/// Parameters: prior - previous window JSON; label - current window label; reset - current reset epoch seconds.
/// Returns: true when the label matches and the reset instant is within the jitter tolerance.
pub fn same_reset_window(prior: &Value, label: &Value, reset: f64) -> bool {
    println!("prior={prior}, label={label}, reset={reset}");
    let result = prior["label"] == *label
        && prior["resets_at"].as_f64().is_some_and(|prior_reset| (prior_reset - reset).abs() <= FORECAST_RESET_MATCH_TOLERANCE);
    println!("{result}");
    result
}

/// Project when a running account exhausts one window at its retained rate within FORECAST_MAX_HORIZON_SECONDS.
/// Parameters: reading - latest (observed_at, used_percent); rate - percentage points per second; reset - known reset epoch; now - current epoch seconds.
/// Returns: exhaustion epoch, or None without a positive rate or when exhaustion exceeds FORECAST_MAX_HORIZON_SECONDS; a reset since the reading starts from an empty window.
pub fn project_exhaustion(reading: (f64, f64), rate: Option<f64>, reset: Option<f64>, now: f64) -> Option<f64> {
    println!("reading={reading:?}, rate={rate:?}, reset={reset:?}, now={now}");
    let (from, used) = reset.filter(|reset| *reset > reading.0 && *reset <= now)
        .map_or(reading, |reset| (reset, 0.0));
    let result = rate.filter(|value| *value > 0.0)
        .and_then(|value| {
            let remaining_seconds = (100.0 - used) / value;
            (remaining_seconds.is_finite() && remaining_seconds <= FORECAST_MAX_HORIZON_SECONDS)
                .then_some(from + remaining_seconds)
        })
        .filter(|at| at.is_finite());
    println!("{result:?}");
    result
}

/// Track usage and estimate exhaustion independently for each account window using a per-window activity selector.
/// Parameters: account - current account snapshot; previous - previous account with the same identity; active_for_window - closure returning earliest running turn epoch for a window label; activity_expires - tracker publication expiry; now - current epoch seconds; sample_max_age - maximum normal gap between usage observations for this CLI.
/// Returns: account snapshot whose windows keep the measured rate, with a projection while a matching turn runs.
fn forecast_account_limits_with_activity(
    mut account: Value,
    previous: Option<&Value>,
    active_for_window: impl Fn(&str) -> Option<f64>,
    activity_expires: f64,
    now: f64,
    sample_max_age: f64,
) -> Value {
    println!("account={account}, previous={previous:?}, active_for_window=<fn>, activity_expires={activity_expires}, now={now}, sample_max_age={sample_max_age}");
    let observed = account["observed_at"].as_f64().filter(|at| *at <= now);
    let stale = account["stale"] == true;
    let prior_windows = previous.and_then(|row| row["windows"].as_array());
    if let Some(windows) = account.get_mut("windows").and_then(Value::as_array_mut) {
        for window in windows {
            let active_since = window["label"].as_str().and_then(&active_for_window);
            let reset = window["resets_at"].as_f64();
            let reading = observed.zip(window["used_percent"].as_f64())
                .filter(|(_, used)| (0.0..100.0).contains(used));
            let prior = prior_windows.and_then(|rows| rows.iter().find(|row| row["label"] == window["label"]));
            let mut history = prior.map(parse_usage_history).unwrap_or_default();
            let sample = reading.filter(|(at, _)| !stale && now - at < sample_max_age);
            if let (Some(started), Some(sample)) = (active_since, sample) {
                let rolled = prior.zip(reset).is_some_and(|(prior, reset)| {
                    prior["resets_at"].is_number() && !same_reset_window(prior, &window["label"], reset)
                });
                if rolled {
                    history = join_usage_history(history, sample);
                }
                history = retain_usage_history(history, sample, started, sample_max_age);
            }
            let (rate, changed) = adaptive_burn_rate(&history);
            let running_reading = reading.filter(|_| active_since.is_some() && !stale);
            let deadline = running_reading.and_then(|reading| project_exhaustion(reading, rate, reset, now));
            let flat = running_reading.is_some() && rate.is_some() && deadline.is_none();
            let state = match deadline {
                Some(at) if reset.is_some_and(|reset| reset > now && at > reset) => "after_reset",
                Some(_) => "active",
                None if active_since.is_none() => "idle",
                None if stale => "stale",
                None if flat => "flat",
                None => "estimating",
            };
            let as_sample = |(at, used): (f64, f64)| json!({"observed_at": at, "used_percent": used});
            let measured = flat || deadline.is_some();
            window["usage_sample"] = sample.filter(|_| active_since.is_some()).map_or(Value::Null, as_sample);
            window["usage_baseline"] = history.first().copied().filter(|_| measured).map_or(Value::Null, as_sample);
            window["usage_history"] = history.iter().copied().map(as_sample).collect();
            window["usage_rate"] = json!(rate);
            window["usage_rate_change"] = json!(changed);
            window["exhaustion_at"] = json!(deadline);
            window["exhaustion_valid_until"] = json!(measured.then_some(activity_expires));
            window["exhaustion_seconds"] = json!(deadline.filter(|_| state == "active").map(|at| (at - now).max(0.0)));
            window["exhaustion_state"] = json!(state);
        }
    }
    println!("{account}");
    account
}

/// Track usage and estimate exhaustion independently for each account window.
/// Parameters: account - current account snapshot; previous - previous account with the same identity; active_since - earliest currently running turn for this account; activity_expires - tracker publication expiry; now - current epoch seconds; sample_max_age - maximum normal gap between usage observations for this CLI.
/// Returns: account snapshot whose windows keep the measured rate, with a projection while a turn runs.
pub fn forecast_account_limits(
    account: Value,
    previous: Option<&Value>,
    active_since: Option<f64>,
    activity_expires: f64,
    now: f64,
    sample_max_age: f64,
) -> Value {
    println!("account={account}, previous={previous:?}, active_since={active_since:?}, activity_expires={activity_expires}, now={now}, sample_max_age={sample_max_age}");
    let result = forecast_account_limits_with_activity(
        account,
        previous,
        |_| active_since,
        activity_expires,
        now,
        sample_max_age,
    );
    println!("{result}");
    result
}

/// Attach account-scoped usage forecasts to the Codex snapshot.
/// Parameters: snapshot - current Codex snapshot; previous - previous Codex snapshot; home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: snapshot with per-window forecast data.
pub fn forecast_codex_limits(mut snapshot: Value, previous: Option<&Value>, home: &Path, now: f64) -> Value {
    println!("snapshot={snapshot}, previous={previous:?}, home={home:?}, now={now}");
    let (running, expires) = codex_forecast_activity(home, now);
    if let Some(rows) = snapshot.get_mut("instances").and_then(Value::as_array_mut) {
        for row in rows {
            let prior = previous.and_then(|p| p["instances"].as_array())
                .and_then(|items| items.iter().find(|item| item["id"] == row["id"] && item["home"] == row["home"]));
            let active_since = row["id"].as_i64().and_then(|id| running.get(&id)).copied();
            *row = forecast_account_limits(row.clone(), prior, active_since, expires, now, FORECAST_SAMPLE_MAX_AGE);
        }
        let selected = snapshot["selected"].as_i64();
        if let Some(row) = snapshot["instances"].as_array().and_then(|rows| rows.iter().find(|row| row["id"].as_i64() == selected)).cloned() {
            snapshot["windows"] = row["windows"].clone();
        }
    } else {
        let selected = snapshot["selected"].as_i64().unwrap_or(1);
        let prior = previous.filter(|row| row["selected"].as_i64().unwrap_or(1) == selected);
        snapshot = forecast_account_limits(snapshot, prior, running.get(&selected).copied(), expires, now, FORECAST_SAMPLE_MAX_AGE);
    }
    println!("{snapshot}");
    snapshot
}

/// Attach a usage forecast to the Vibe monthly snapshot.
/// Parameters: snapshot - current Vibe snapshot; previous - previous Vibe snapshot; home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: snapshot with per-window forecast data.
pub fn forecast_vibe_limits(snapshot: Value, previous: Option<&Value>, home: &Path, now: f64) -> Value {
    println!("snapshot={snapshot}, previous={previous:?}, home={home:?}, now={now}");
    let (active_since, expires) = vibe_forecast_activity(home, now);
    let result = forecast_account_limits(snapshot, previous, active_since, expires, now, VIBE_FORECAST_SAMPLE_MAX_AGE);
    println!("{result}");
    result
}

/// Attach pool-scoped usage forecasts to the Antigravity snapshot.
/// Parameters: snapshot - current Antigravity snapshot; previous - previous Antigravity snapshot; home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: snapshot with per-window forecast data.
pub fn forecast_antigravity_limits(snapshot: Value, previous: Option<&Value>, home: &Path, now: f64) -> Value {
    println!("snapshot={snapshot}, previous={previous:?}, home={home:?}, now={now}");
    let (running, expires) = antigravity_forecast_activity(home, now);
    // The managed agy CLI is read at most once per minute, so the Codex
    // 120-second sample window covers every fresh observation.
    let result = forecast_account_limits_with_activity(
        snapshot,
        previous,
        |label| running.get(antigravity_window_pool(label)).copied(),
        expires,
        now,
        FORECAST_SAMPLE_MAX_AGE,
    );
    println!("{result}");
    result
}

/// Attach usage forecasts to the Claude Code snapshot.
/// Parameters: snapshot - current Claude snapshot; previous - previous Claude snapshot; home - user home for resolving tracker state; now - current epoch seconds; read_interval - configured seconds between endpoint reads.
/// Returns: snapshot with per-window forecast data.
pub fn forecast_claude_limits(snapshot: Value, previous: Option<&Value>, home: &Path, now: f64, read_interval: f64) -> Value {
    println!("snapshot={snapshot}, previous={previous:?}, home={home:?}, now={now}, read_interval={read_interval}");
    let (active_since, expires) = claude_forecast_activity(home, now);
    // The read interval is configurable, so a fixed age would drop the
    // projection between reads whenever the interval is longer.
    let sample_max_age = read_interval + CLAUDE_FORECAST_READ_GRACE;
    let result = forecast_account_limits(snapshot, previous, active_since, expires, now, sample_max_age);
    println!("{result}");
    result
}

/// Refresh the Codex reset forecast for this tick.
///
/// The fetch itself runs on the shared background worker, so a slow or hanging
/// third-party site can never stall the poll loop; the tick publishes whatever
/// reading is already in hand. That is what makes the bar percentage move at
/// the bar's tick rate while the sites are only contacted on their own cadence.
pub fn poll_codex_reset_forecast(
    config: &Value,
    previous: Option<&Value>,
    home: &Path,
    now: f64,
    headless_refresh_worker: Option<&HeadlessRefreshWorker>,
    hooks: &PollHooks,
) -> Value {
    let forecast_config = &config["codex_reset_forecast"];
    let codex_enabled = config["clis"]["codex"]
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !codex_enabled
        || !forecast_config
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return json!({"enabled": false});
    }
    let last = previous.and_then(|p| p.get("codex_reset_forecast"));
    let last = last.filter(|value| value.get("sites").is_some());

    let mut snapshot = match headless_refresh_worker {
        Some(worker) => {
            let carried = worker
                .take_result(CODEX_RESET_FORECAST_JOB_ID)
                .or_else(|| last.cloned());
            worker.request(
                CODEX_RESET_FORECAST_JOB_ID,
                home,
                carried.clone(),
                forecast_config.clone(),
                now,
                hooks,
            );
            // Before the very first background fetch lands there is nothing to
            // publish yet; report that rather than inventing a number.
            carried.unwrap_or_else(|| json!({"sites": [], "consensus_percent": Value::Null}))
        }
        // Single-shot callers (`status --once`, tests) collect inline.
        None => collect_headless(
            CODEX_RESET_FORECAST_JOB_ID,
            home,
            last,
            forecast_config,
            now,
            hooks,
        ),
    };

    snapshot["enabled"] = json!(true);
    let stale_after = config_seconds(forecast_config, "stale_after_seconds")
        .unwrap_or(CODEX_RESET_FORECAST_STALE_AFTER_SECONDS as f64);
    let observed_at = snapshot
        .get("observed_at")
        .and_then(Value::as_f64)
        .or_else(|| snapshot.get("checked_at").and_then(Value::as_f64));
    let has_consensus = snapshot
        .get("consensus_percent")
        .map(|value| value.is_number())
        .unwrap_or(false);
    snapshot["stale"] =
        json!(!has_consensus || observed_at.map(|at| now - at > stale_after).unwrap_or(true));

    if let Some(error) = snapshot.get("error").and_then(Value::as_str) {
        let previous_error = last
            .and_then(|value| value.get("error"))
            .and_then(Value::as_str);
        if previous_error != Some(error) {
            logging::warn(format!("codex reset forecast: {error}"));
        }
    }
    snapshot
}
