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

/// Retained usage samples per window for the adaptive forecast history.
pub const FORECAST_HISTORY_MAX_SAMPLES: usize = 240;

/// Maximum age of retained usage history within the current run.
pub const FORECAST_HISTORY_MAX_AGE: f64 = 6.0 * 3600.0;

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

/// Load the earliest current run for each tracked session of one harness kind.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds; kind - session kind to match.
/// Returns: per-key earliest start epochs (Codex keys are instance ids, other kinds key on the kind itself), with the publication expiry epoch.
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
            let started = timestamp(&row["run_started_at"]).filter(|time| *time <= now.min(updated));
            if let (Some(key), Some(started)) = (key, started) {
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

/// Load the earliest current run for Antigravity sessions.
/// Parameters: home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: the earliest Antigravity run start, with the publication expiry epoch.
pub fn antigravity_forecast_activity(home: &Path, now: f64) -> (Option<f64>, f64) {
    println!("home={home:?}, now={now}");
    let (running, expires) = forecast_activity(home, now, "antigravity");
    let result = (running.get("antigravity").copied(), expires);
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

/// Read the retained usage history of a prior window snapshot.
/// Parameters: window - previous tick's window with the same label and reset.
/// Returns: retained (observed_at, used_percent) samples in time order.
pub fn parse_usage_history(window: &Value) -> Vec<(f64, f64)> {
    println!("window={window}");
    let mut result: Vec<(f64, f64)> = window["usage_history"].as_array().into_iter().flatten()
        .filter_map(|row| row["observed_at"].as_f64().zip(row["used_percent"].as_f64()))
        .filter(|(at, used)| at.is_finite() && used.is_finite())
        .collect();
    result.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    println!("{result:?}");
    result
}

/// Fold a fresh sample into the retained history of the current run.
/// Parameters: history - prior retained samples; sample - current (observed_at, used_percent) reading; started - running activity floor; now - current epoch seconds.
/// Returns: pruned history capped at FORECAST_HISTORY_MAX_SAMPLES; usage dropping inside one reset window restarts the history.
pub fn retain_usage_history(mut history: Vec<(f64, f64)>, sample: (f64, f64), started: f64, now: f64) -> Vec<(f64, f64)> {
    println!("history={history:?}, sample={sample:?}, started={started}, now={now}");
    if history.last().is_some_and(|(_, used)| sample.1 < *used) {
        history.clear();
    }
    history.retain(|(at, _)| *at >= started && *at <= now && now - *at <= FORECAST_HISTORY_MAX_AGE);
    history.retain(|(at, _)| *at != sample.0);
    history.push(sample);
    history.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if history.len() > FORECAST_HISTORY_MAX_SAMPLES {
        history.drain(..history.len() - FORECAST_HISTORY_MAX_SAMPLES);
    }
    println!("{history:?}");
    history
}

/// Per-interval burn rates between consecutive retained samples.
/// Parameters: history - retained samples in time order.
/// Returns: (end epoch, percentage points per second) for each interval with positive elapsed time and nonnegative increase.
pub fn interval_rates(history: &[(f64, f64)]) -> Vec<(f64, f64)> {
    println!("history={history:?}");
    let result: Vec<(f64, f64)> = history.windows(2)
        .filter_map(|pair| {
            let elapsed = pair[1].0 - pair[0].0;
            let increase = pair[1].1 - pair[0].1;
            (elapsed > 0.0 && increase >= 0.0).then_some((pair[1].0, increase / elapsed))
        })
        .collect();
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
/// Returns: adaptive percentage points per second (None without a usable interval) and whether the rate shifted sharply.
pub fn adaptive_burn_rate(history: &[(f64, f64)]) -> (Option<f64>, bool) {
    println!("history={history:?}");
    let intervals = interval_rates(history);
    let moving_intervals = intervals.iter().rposition(|(_, rate)| *rate > 0.0)
        .map_or(intervals.as_slice(), |end| &intervals[..=end]);
    let plateau = intervals.last().zip(moving_intervals.last())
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
    for (_, rate) in moving_intervals {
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

/// Classify recent usage and estimate exhaustion independently for each account window.
/// Parameters: account - current account snapshot; previous - previous account with the same identity; active_since - earliest currently running turn for this account; activity_expires - tracker publication expiry; now - current epoch seconds; sample_max_age - maximum usable gap between usage observations for this CLI.
/// Returns: account snapshot with expiring flat-rate or forecast metadata when measured.
pub fn forecast_account_limits(
    mut account: Value,
    previous: Option<&Value>,
    active_since: Option<f64>,
    activity_expires: f64,
    now: f64,
    sample_max_age: f64,
) -> Value {
    println!("account={account}, previous={previous:?}, active_since={active_since:?}, activity_expires={activity_expires}, now={now}, sample_max_age={sample_max_age}");
    let observed = account["observed_at"].as_f64().unwrap_or(0.0);
    let stale = account["stale"] == true;
    let prior_windows = previous.and_then(|row| row["windows"].as_array());
    let sample_start = active_since.filter(|started| {
        !stale && observed >= *started && observed <= now && now - observed < sample_max_age
    });
    if let Some(windows) = account.get_mut("windows").and_then(Value::as_array_mut) {
        for window in windows {
            let reset = window["resets_at"].as_f64().filter(|reset| *reset > now);
            let used = window["used_percent"].as_f64().filter(|value| (0.0..100.0).contains(value));
            let mut sample = Value::Null;
            let mut baseline = Value::Null;
            let prior = reset.and_then(|reset| {
                prior_windows.and_then(|rows| rows.iter().find(|row| same_reset_window(row, &window["label"], reset)))
            });
            let mut history: Vec<(f64, f64)> = prior.map(parse_usage_history).unwrap_or_default();
            history.retain(|(at, _)| *at <= now && now - *at <= FORECAST_HISTORY_MAX_AGE);
            let mut deadline = None;
            let mut valid_until = None;
            let mut rate = None;
            let mut changed = false;
            let mut state = if active_since.is_none() { "idle" } else if stale { "stale" } else { "estimating" };
            if let (Some(started), Some(reset), Some(used)) = (sample_start, reset, used) {
                sample = json!({"used_percent": used, "observed_at": observed});
                history = retain_usage_history(history, (observed, used), started, now);
                (rate, changed) = adaptive_burn_rate(&history);
                deadline = rate.filter(|value| *value > 0.0).and_then(|value| {
                    let at = observed + (100.0 - used) / value;
                    (at.is_finite() && at > now).then_some(at)
                });
                if rate == Some(0.0) || deadline.is_some() {
                    baseline = history.first()
                        .map(|(at, used)| json!({"observed_at": at, "used_percent": used}))
                        .unwrap_or(Value::Null);
                    valid_until = Some(activity_expires.min(observed + sample_max_age)
                        .min(reset).min(deadline.unwrap_or(reset)));
                    state = match deadline {
                        Some(at) if at > reset => "after_reset",
                        Some(_) => "active",
                        None => "flat",
                    };
                }
            }
            window["usage_sample"] = sample;
            window["usage_baseline"] = baseline;
            window["usage_history"] = json!(history.iter()
                .map(|(at, used)| json!({"observed_at": at, "used_percent": used}))
                .collect::<Vec<_>>());
            window["usage_rate"] = json!(rate);
            window["usage_rate_change"] = json!(changed);
            window["exhaustion_at"] = json!(deadline);
            window["exhaustion_valid_until"] = json!(valid_until);
            window["exhaustion_seconds"] = json!(deadline.filter(|_| state == "active").map(|at| at - now));
            window["exhaustion_state"] = json!(state);
        }
    }
    println!("{account}");
    account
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

/// Attach usage forecasts to the Antigravity snapshot.
/// Parameters: snapshot - current Antigravity snapshot; previous - previous Antigravity snapshot; home - user home for resolving tracker state; now - current epoch seconds.
/// Returns: snapshot with per-window forecast data.
pub fn forecast_antigravity_limits(snapshot: Value, previous: Option<&Value>, home: &Path, now: f64) -> Value {
    println!("snapshot={snapshot}, previous={previous:?}, home={home:?}, now={now}");
    let (active_since, expires) = antigravity_forecast_activity(home, now);
    // The managed agy CLI is read at most once per minute, so the Codex
    // 120-second sample window covers every fresh observation.
    let result = forecast_account_limits(snapshot, previous, active_since, expires, now, FORECAST_SAMPLE_MAX_AGE);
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
