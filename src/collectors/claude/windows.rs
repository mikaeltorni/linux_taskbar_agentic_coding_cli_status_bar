//! Usage-window fetching and the public collect entrypoint.
#![allow(unused_imports)]
use std::fs::{self, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use regex::Regex;
use serde_json::{json, Value};
use super::super::util::{now_epoch, to_epoch, to_percent};
use crate::config::CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS;
use crate::http::{header_ci, HttpError, HttpOpener, HttpRequest, UreqOpener};
use crate::logging;
use crate::snapshot::{carry_last_reading, snapshot, Window};
use super::*;

pub fn claude_windows(payload: &Value) -> Vec<Window> {
    let labels = [
        ("five_hour", "5h"),
        ("seven_day", "week"),
        ("seven_day_opus", "opus"),
    ];
    let mut windows = Vec::new();
    for (key, label) in labels {
        let Some(window) = payload.get(key).filter(|v| v.is_object()) else {
            continue;
        };
        let used_value = if window
            .get("utilization")
            .map(|v| !v.is_null())
            .unwrap_or(false)
        {
            window.get("utilization")
        } else {
            window.get("used_percentage")
        };
        let Some(used) = used_value.and_then(to_percent) else {
            continue;
        };
        windows.push(Window {
            label: label.into(),
            used_percent: used,
            resets_at: window.get("resets_at").and_then(to_epoch),
        });
    }
    let mut existing: std::collections::HashSet<String> =
        windows.iter().map(|w| w.label.clone()).collect();
    if let Some(limits) = payload.get("limits").and_then(Value::as_array) {
        for limit in limits {
            if !limit.is_object()
                || limit.get("kind").and_then(Value::as_str) != Some("weekly_scoped")
            {
                continue;
            }
            let display_name = limit
                .pointer("/scope/model/display_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(display_name) = display_name else {
                continue;
            };
            let label = display_name.to_lowercase();
            let Some(used) = limit.get("percent").and_then(to_percent) else {
                continue;
            };
            if existing.contains(&label) {
                continue;
            }
            windows.push(Window {
                label: label.clone(),
                used_percent: used,
                resets_at: limit.get("resets_at").and_then(to_epoch),
            });
            existing.insert(label);
        }
    }
    windows
}

/// Collect Claude Code rate limits from the OAuth usage endpoint.
pub fn collect_claude(
    home: &Path,
    last_result: Option<&Value>,
    now: Option<f64>,
    min_interval: Option<f64>,
    opener: Option<&dyn HttpOpener>,
    refresh_opener: Option<&dyn HttpOpener>,
    is_running: Option<&dyn Fn() -> bool>,
) -> Value {
    let now = now.unwrap_or_else(now_epoch);
    let min_interval = min_interval.unwrap_or(CLAUDE_ENDPOINT_MIN_INTERVAL_SECONDS as f64);
    if throttle_skip(last_result, now, min_interval) {
        return last_result.unwrap().clone();
    }
    let (mut token, mut subscription, mut error) = claude_access_token(home);
    if token.is_none() {
        let (sub, tok, err) = maybe_refresh_token(home, now, refresh_opener, is_running, &error);
        {
            if let Some(sub) = sub {
                subscription = Some(sub);
            }
            if let Some(tok) = tok {
                token = Some(tok);
                error = None;
            } else if let Some(err) = &err {
                logging::info(format!(
                    "claude oauth refresh not attempted: {err}"
                ));
            }
        }
        if token.is_none() {
            return no_token_snapshot(subscription, error, now, last_result);
        }
    }
    let request = usage_request(home, token.unwrap());
    let default_opener = UreqOpener;
    let opener: &dyn HttpOpener = opener.unwrap_or(&default_opener);
    match opener.open(&request) {
        Ok(response) => handle_usage_payload(&response.text(), subscription, now, last_result),
        Err(exc) => handle_usage_error(&exc, subscription, now, min_interval, last_result),
    }
}

/// Return whether the previous reading is still fresh enough to reuse.
///
/// Parameters: last_result - previous snapshot; now - current time; min_interval -
///   minimum seconds between endpoint calls.
/// Returns: true when the cached snapshot should be returned unchanged.
fn throttle_skip(last_result: Option<&Value>, now: f64, min_interval: f64) -> bool {
    if let Some(last) = last_result {
        if let Some(checked) = last.get("checked_at").and_then(Value::as_f64) {
            let retry_until = last
                .get("retry_after_until")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            if now - checked < min_interval || now < retry_until {
                return true;
            }
        }
    }
    false
}

/// Attempt an oauth token refresh when the stored token expired.
///
/// Parameters: home - account home; now - current time; refresh_opener - HTTP
///   opener for the refresh call; is_running - is-running predicate; error -
///   current error state.
/// Returns: (subscription, token, refresh error) from the refresh attempt.
fn maybe_refresh_token(
    home: &Path,
    now: f64,
    refresh_opener: Option<&dyn HttpOpener>,
    is_running: Option<&dyn Fn() -> bool>,
    error: &Option<String>,
) -> (Option<Value>, Option<String>, Option<String>) {
    if error.as_deref() != Some("access token expired") {
        return (None, None, None);
    }
    let (refreshed, sub, refresh_error) =
        claude_refresh_oauth_token(home, Some(now), refresh_opener, is_running, None);
    (sub, refreshed, refresh_error)
}

/// Build the no-token snapshot carried over the last reading.
///
/// Parameters: subscription - subscription type; error - current error;
///   now - current time; last_result - previous snapshot.
/// Returns: the snapshot to publish without a token.
fn no_token_snapshot(
    subscription: Option<Value>,
    error: Option<String>,
    now: f64,
    last_result: Option<&Value>,
) -> Value {
    let mut snap = snapshot(
        "claude_oauth_endpoint",
        None,
        subscription,
        Vec::new(),
        error.clone(),
    );
    snap["checked_at"] = json!(now);
    snap = carry_last_reading(snap, last_result);
    if error.as_deref() == Some("access token expired")
        && snap
            .get("windows")
            .and_then(Value::as_array)
            .map(|a| !a.is_empty())
            .unwrap_or(false)
    {
        snap["error"] = Value::Null;
    }
    snap
}

/// Build the usage-endpoint GET request.
///
/// Parameters: home - account home; token - access token.
/// Returns: the authenticated usage request.
fn usage_request(home: &Path, token: String) -> HttpRequest {
    HttpRequest {
        url: CLAUDE_USAGE_URL.into(),
        method: "GET".into(),
        headers: vec![
            ("Authorization".into(), format!("Bearer {}", token)),
            ("anthropic-beta".into(), CLAUDE_OAUTH_BETA.into()),
            ("User-Agent".into(), claude_user_agent(home)),
            ("Content-Type".into(), "application/json".into()),
        ],
        body: None,
        timeout: Duration::from_secs(20),
    }
}

/// Turn a successful usage-endpoint payload into a snapshot.
///
/// Parameters: text - response body; subscription - subscription type; now -
///   current time; last_result - previous snapshot.
/// Returns: the published snapshot.
fn handle_usage_payload(
    text: &str,
    subscription: Option<Value>,
    now: f64,
    last_result: Option<&Value>,
) -> Value {
    match serde_json::from_str::<Value>(text) {
        Ok(payload) => {
            let windows = claude_windows(&payload);
            if windows.is_empty() {
                let mut snap = snapshot(
                    "claude_oauth_endpoint",
                    None,
                    subscription,
                    Vec::new(),
                    Some("no rate-limit windows in endpoint response".into()),
                );
                snap["checked_at"] = json!(now);
                carry_last_reading(snap, last_result)
            } else {
                let mut snap = snapshot(
                    "claude_oauth_endpoint",
                    Some(now),
                    subscription,
                    windows,
                    None,
                );
                snap["checked_at"] = json!(now);
                snap
            }
        }
        Err(exc) => {
            logging::error(format!("claude usage endpoint failed: {exc}"));
            let mut snap = snapshot(
                "claude_oauth_endpoint",
                None,
                subscription,
                Vec::new(),
                Some(exc.to_string()),
            );
            snap["checked_at"] = json!(now);
            carry_last_reading(snap, last_result)
        }
    }
}

/// Turn a failed usage-endpoint call into a snapshot.
///
/// Parameters: exc - HTTP error; subscription - subscription type; now - current
///   time; min_interval - minimum seconds between calls; last_result - previous
///   snapshot.
/// Returns: the published snapshot.
fn handle_usage_error(
    exc: &HttpError,
    subscription: Option<Value>,
    now: f64,
    min_interval: f64,
    last_result: Option<&Value>,
) -> Value {
    if let Some(status) = exc.status {
        logging::error(format!("claude usage endpoint HTTP {status}"));
        let mut snap = snapshot(
            "claude_oauth_endpoint",
            None,
            subscription,
            Vec::new(),
            Some(format!("HTTP {status}")),
        );
        snap["checked_at"] = json!(now);
        if status == 429 {
            let retry_after = retry_after_seconds(exc, min_interval);
            snap["retry_after_until"] = json!(now + retry_after);
            logging::warn(format!(
                "claude usage endpoint locked out; retrying after {retry_after:.0} s"
            ));
        }
        carry_last_reading(snap, last_result)
    } else {
        logging::error(format!("claude usage endpoint failed: {exc}"));
        let mut snap = snapshot(
            "claude_oauth_endpoint",
            None,
            subscription,
            Vec::new(),
            Some(exc.to_string()),
        );
        snap["checked_at"] = json!(now);
        carry_last_reading(snap, last_result)
    }
}

