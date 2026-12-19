//! OpenCode free tier: local reading published by Agent Command Center.
//!
//! When no OpenCode Go subscription is active, OpenCode falls back to free
//! models (providerID `opencode`, model ids ending in `-free`) which carry a
//! DAILY (24-hour) request limit — not the paid Go 5-hour rolling window
//! (20% of the monthly allowance per 5h, 50% weekly, 100% monthly). The TUI
//! says "You've used today's free messages. They reset at …"; the reset epoch
//! is stored locally on every `provider.free-limit` error as `retryAfterMs`
//! added to the message time. Agent Command Center reads
//! `~/.local/share/opencode/opencode.db` and writes the computed reading to
//! `<poller state dir>/opencode_free.json`. This collector only reads that
//! file, so polling never touches the network or the database and can never
//! consume plan quota.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::config::{state_dir, OPENCODE_FREE_READ_MIN_INTERVAL_SECONDS};
use crate::snapshot::carry_last_reading;

/// File name of the ACC-published reading inside the poller state dir.
pub const OPENCODE_FREE_READING_FILE: &str = "opencode_free.json";
/// Snapshot `source` tag for this collector.
pub const OPENCODE_FREE_SOURCE: &str = "opencode_free_local";
/// Window label used for the free tier's daily window.
pub const OPENCODE_FREE_WINDOW_LABEL: &str = "24h";

/// Resolve the ACC-published reading path for a home directory.
/// Parameters: home - user home used when XDG_STATE_HOME is unset.
/// Returns: absolute path of `opencode_free.json` in the poller state dir.
fn reading_path(home: &Path) -> PathBuf {
    println!("home={home:?}");
    let result = state_dir(Some(home)).join(OPENCODE_FREE_READING_FILE);
    println!("{result:?}");
    result
}

/// Clamp a usage share to the 0-100 percent range the bar renders.
/// Parameters: used - consumed units; cap - configured cap; fallback - reading-provided percent.
/// Returns: used percent clamped to [0, 100], or fallback when no cap is known.
fn used_percent(used: f64, cap: f64, fallback: Option<f64>) -> f64 {
    println!("used={used}, cap={cap}, fallback={fallback:?}");
    let result = if cap > 0.0 {
        (used / cap * 100.0).clamp(0.0, 100.0)
    } else {
        fallback.unwrap_or(0.0).clamp(0.0, 100.0)
    };
    println!("{result}");
    result
}

/// Build the poller snapshot from one ACC reading document.
/// Parameters: reading - parsed `opencode_free.json`; now - current epoch seconds.
/// Returns: snapshot with the daily window and its estimate fields, or an empty
///     window set when the account is not on the free tier.
fn snapshot_from_reading(reading: &Value, now: f64) -> Value {
    println!("reading={reading}, now={now}");
    let free_tier = reading.get("free_tier").and_then(Value::as_bool).unwrap_or(false);
    let observed_at = reading
        .get("checked_at")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(now);
    let mut snap = if free_tier {
        let label = reading
            .get("window_label")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .unwrap_or(OPENCODE_FREE_WINDOW_LABEL)
            .to_string();
        let window_kind = reading
            .get("window_kind")
            .and_then(Value::as_str)
            .unwrap_or("daily-24h")
            .to_string();
        let requests_used = reading
            .get("requests_used")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let requests_cap = reading
            .get("requests_cap")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let used = used_percent(
            requests_used,
            requests_cap,
            reading.get("used_percent").and_then(Value::as_f64),
        );
        let resets_at = reading
            .get("resets_at")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)));
        let mut window = json!({
            "label": label,
            "used_percent": used,
            "resets_at": resets_at,
            "estimated": true,
            "window_kind": window_kind,
            "requests_used": requests_used,
            "requests_cap": requests_cap,
            "tokens_today": reading.get("tokens_today").cloned().unwrap_or(Value::Null),
            "tokens_yesterday": reading.get("tokens_yesterday").cloned().unwrap_or(Value::Null),
            "tokens_left_estimate": reading.get("tokens_left_estimate").cloned().unwrap_or(Value::Null),
        });
        if let Some(models) = reading.get("models") {
            window["models"] = models.clone();
        }
        let mut snap = crate::snapshot::snapshot(
            OPENCODE_FREE_SOURCE,
            Some(observed_at),
            Some(json!("free")),
            Vec::new(),
            None,
        );
        snap["windows"] = json!([window]);
        snap["free_tier"] = json!(true);
        snap["window_kind"] = json!(window_kind);
        if let Some(lines) = reading.get("detail_lines") {
            snap["detail_lines"] = lines.clone();
        }
        snap
    } else {
        let mut snap = crate::snapshot::snapshot(OPENCODE_FREE_SOURCE, Some(observed_at), None, Vec::new(), None);
        snap["free_tier"] = json!(false);
        snap
    };
    snap["checked_at"] = json!(now);
    println!("{snap}");
    snap
}

/// Collect the OpenCode free-tier reading from the ACC-published file.
/// Parameters: home - user home; last_result - previous snapshot for throttling;
///     now - optional current epoch seconds; min_interval - optional throttle seconds.
/// Returns: the snapshot for `clis.opencode_free`.
pub fn collect_opencode_free(
    home: &Path,
    last_result: Option<&Value>,
    now: Option<f64>,
    min_interval: Option<f64>,
) -> Value {
    let now = now.unwrap_or_else(crate::collectors::util::now_epoch);
    let min_interval = min_interval.unwrap_or(OPENCODE_FREE_READ_MIN_INTERVAL_SECONDS as f64);
    println!("home={home:?}, has_last={}, now={now}, min_interval={min_interval}", last_result.is_some());
    if let Some(last) = last_result {
        if let Some(checked) = last.get("checked_at").and_then(Value::as_f64) {
            let fresh_enough = last.get("error").map(|e| e.is_null()).unwrap_or(true)
                && (last["free_tier"] == true
                    && last
                        .get("windows")
                        .and_then(Value::as_array)
                        .map(|a| !a.is_empty())
                        .unwrap_or(false)
                    || last["free_tier"] == false);
            if now - checked < min_interval && fresh_enough {
                return last.clone();
            }
        }
    }
    let path = reading_path(home);
    let result = match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(reading) if reading.is_object() => snapshot_from_reading(&reading, now),
            Ok(_) => {
                let mut snap = crate::snapshot::snapshot(
                    OPENCODE_FREE_SOURCE,
                    None,
                    None,
                    Vec::new(),
                    Some("opencode free reading is not a JSON object".into()),
                );
                snap["checked_at"] = json!(now);
                carry_last_reading(snap, last_result)
            }
            Err(exc) => {
                let mut snap = crate::snapshot::snapshot(
                    OPENCODE_FREE_SOURCE,
                    None,
                    None,
                    Vec::new(),
                    Some(format!("opencode free reading unreadable: {exc}")),
                );
                snap["checked_at"] = json!(now);
                carry_last_reading(snap, last_result)
            }
        },
        Err(_) => {
            let mut snap = crate::snapshot::snapshot(
                OPENCODE_FREE_SOURCE,
                None,
                None,
                Vec::new(),
                Some("opencode free reading unavailable (Agent Command Center publishes it)".into()),
            );
            snap["checked_at"] = json!(now);
            carry_last_reading(snap, last_result)
        }
    };
    println!("{result}");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Sandbox;
    use serde_json::json;

    fn write_reading(sandbox: &Sandbox, reading: &Value) -> PathBuf {
        let dir = state_dir(Some(&sandbox.home));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(OPENCODE_FREE_READING_FILE);
        std::fs::write(&path, serde_json::to_string(reading).unwrap()).unwrap();
        path
    }

    #[test]
    fn builds_free_window_with_estimate_fields() {
        let sandbox = Sandbox::new();
        write_reading(
            &sandbox,
            &json!({
                "source": "opencode_free_local",
                "checked_at": 2000.0,
                "free_tier": true,
                "window_kind": "daily-24h",
                "window_label": "24h",
                "requests_cap": 200,
                "requests_used": 150,
                "tokens_today": 2_800_000,
                "tokens_yesterday": 1_300_000,
                "tokens_left_estimate": 520_000,
                "resets_at": 2000 + 3600,
                "detail_lines": ["window: 24h daily (free tier), not the 5h rolling Go window"]
            }),
        );
        let result = collect_opencode_free(&sandbox.home, None, Some(2100.0), None);
        assert!(result.get("error").unwrap().is_null());
        assert_eq!(result["free_tier"], json!(true));
        assert_eq!(result["plan"], json!("free"));
        assert_eq!(result["window_kind"], json!("daily-24h"));
        let window = &result["windows"][0];
        assert_eq!(window["label"], json!("24h"));
        assert_eq!(window["used_percent"], json!(75.0));
        assert_eq!(window["resets_at"], json!(5600));
        assert_eq!(window["estimated"], json!(true));
        assert_eq!(window["requests_used"], json!(150.0));
        assert_eq!(window["tokens_left_estimate"], json!(520_000));
        assert_eq!(result["detail_lines"][0], json!("window: 24h daily (free tier), not the 5h rolling Go window"));
        assert_eq!(result["observed_at"], json!(2000.0));
    }

    #[test]
    fn clamps_used_percent_at_cap() {
        let sandbox = Sandbox::new();
        write_reading(
            &sandbox,
            &json!({"free_tier": true, "requests_cap": 200, "requests_used": 564, "resets_at": 9999}),
        );
        let result = collect_opencode_free(&sandbox.home, None, Some(100.0), None);
        assert_eq!(result["windows"][0]["used_percent"], json!(100.0));
        assert_eq!(result["windows"][0]["label"], json!("24h"));
    }

    #[test]
    fn non_free_tier_yields_hidden_snapshot() {
        let sandbox = Sandbox::new();
        write_reading(&sandbox, &json!({"free_tier": false, "checked_at": 500.0}));
        let result = collect_opencode_free(&sandbox.home, None, Some(600.0), None);
        assert!(result.get("error").unwrap().is_null());
        assert_eq!(result["free_tier"], json!(false));
        assert!(result["windows"].as_array().unwrap().is_empty());
        assert!(result["plan"].is_null());
    }

    #[test]
    fn missing_reading_reports_error_and_carries_last() {
        let sandbox = Sandbox::new();
        let last = json!({
            "source": "opencode_free_local",
            "observed_at": 900.0,
            "windows": [{"label": "24h", "used_percent": 42.0, "resets_at": 5000}],
            "error": null,
            "free_tier": true,
            "checked_at": 900.0,
        });
        let result = collect_opencode_free(&sandbox.home, Some(&last), Some(1000.0), Some(1.0));
        assert!(result["error"].as_str().unwrap().contains("unavailable"));
        assert_eq!(result["windows"][0]["used_percent"], json!(42.0));
    }

    #[test]
    fn throttles_within_min_interval() {
        let sandbox = Sandbox::new();
        let path = write_reading(
            &sandbox,
            &json!({"free_tier": true, "requests_cap": 200, "requests_used": 10, "checked_at": 2000.0}),
        );
        let first = collect_opencode_free(&sandbox.home, None, Some(2000.0), None);
        assert_eq!(first["windows"][0]["used_percent"], json!(5.0));
        // Rewrite the file; the throttled read must still return the first snapshot.
        std::fs::write(&path, serde_json::to_string(&json!({
            "free_tier": true, "requests_cap": 200, "requests_used": 180, "checked_at": 2001.0
        })).unwrap()).unwrap();
        let second = collect_opencode_free(&sandbox.home, Some(&first), Some(2002.0), None);
        assert_eq!(second["windows"][0]["used_percent"], json!(5.0));
        let third = collect_opencode_free(&sandbox.home, Some(&first), Some(2000.0 + OPENCODE_FREE_READ_MIN_INTERVAL_SECONDS as f64 + 1.0), None);
        assert_eq!(third["windows"][0]["used_percent"], json!(90.0));
    }
}
