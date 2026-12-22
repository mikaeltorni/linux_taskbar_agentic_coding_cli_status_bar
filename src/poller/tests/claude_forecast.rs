//! Tests: Claude Code usage projections through the public poll.
use super::*;
use crate::poller::*;
use crate::config::save_config;
use crate::http::{HttpError, HttpOpener, HttpRequest, HttpResponse};
use crate::test_support::{write_claude_credentials, Sandbox, NOW};

/// Usage endpoint fake that reports fixed five-hour and weekly percentages.
struct UsageOpener {
    used: f64,
    week: f64,
}

impl HttpOpener for UsageOpener {
    /// Answer a usage request with the configured percentage.
    /// Parameters: self - fake with its percentage; _request - ignored usage request.
    /// Returns: a successful usage payload.
    fn open(&self, _request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        println!("used={}, week={}, request=<redacted>", self.used, self.week);
        let body = json!({
            "five_hour": {"utilization": self.used, "resets_at": NOW as i64 + 10_000},
            "seven_day": {"utilization": self.week, "resets_at": NOW as i64 + 500_000},
        });
        println!("{body}");
        Ok(HttpResponse {
            status: 200,
            headers: HashMap::new(),
            body: body.to_string().into_bytes(),
        })
    }
}

/// Build poll hooks whose usage endpoint reports one percentage.
/// Parameters: used - five-hour percentage already consumed.
/// Returns: hooks with only the HTTP opener replaced.
fn usage_hooks(used: f64) -> PollHooks {
    println!("used={used}");
    let hooks = window_hooks(used, 40.0);
    println!("hooks=<usage opener>");
    hooks
}

/// Build poll hooks whose usage endpoint reports both windows.
/// Parameters: used - five-hour percentage already consumed; week - weekly percentage already consumed.
/// Returns: hooks with only the HTTP opener replaced.
fn window_hooks(used: f64, week: f64) -> PollHooks {
    println!("used={used}, week={week}");
    let hooks = PollHooks {
        http: Some(Arc::new(UsageOpener { used, week })),
        ..PollHooks::default()
    };
    println!("hooks=<usage opener>");
    hooks
}

/// Build one tracked Claude session row.
/// Parameters: phase - tracker phase; active - whether the run is active.
/// Returns: tracker entries with that session, started just before NOW.
fn claude_session(phase: &str, active: bool) -> Value {
    println!("phase={phase}, active={active}");
    let entries = json!([{
        "kind": "claude", "phase": phase, "run_active": active,
        "run_started_at": chrono::DateTime::from_timestamp(NOW as i64 - 10, 0).unwrap().to_rfc3339(),
    }]);
    println!("{entries}");
    entries
}

/// Project Claude exhaustion at every read interval, including between reads.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn public_poll_forecasts_claude_exhaustion() {
    println!("parameters=none");
    for interval in [60.0, 180.0, 600.0] {
        let sandbox = Sandbox::new();
        configure(false);
        let mut cfg = load_config(None);
        cfg["clis"]["claude_code"]["enabled"] = json!(true);
        cfg["clis"]["claude_code"]["endpoint_min_interval_seconds"] = json!(interval as i64);
        save_config(&cfg, None).unwrap();
        write_claude_credentials(&sandbox.home, "token", 3_600_000);
        let window = |status: &Value, index: usize| status["clis"]["claude_code"]["windows"][index].clone();
        let poll = |previous: Option<&Value>, now: f64, used: f64, entries: Value| {
            write_forecast_activity(&sandbox.home, now, entries);
            poll_once(Some(&sandbox.home), previous, Some(now), None, None, &usage_hooks(used))
        };

        let first = poll(None, NOW, 10.0, claude_session("RUNNING", true));
        assert_eq!(window(&first, 0)["exhaustion_state"], "estimating", "interval={interval}");

        // 10 points per interval: the remaining 80 points need 8 intervals.
        let read_at = NOW + interval;
        let second = poll(Some(&first), read_at, 20.0, claude_session("RUNNING", true));
        assert_eq!(window(&second, 0)["exhaustion_state"], "active", "interval={interval}");
        assert_eq!(window(&second, 0)["exhaustion_seconds"], json!(8.0 * interval));
        assert_eq!(window(&second, 1)["exhaustion_state"], "flat", "interval={interval}");

        // The projection holds until the next read is due; 99% must not be fetched yet.
        let before_next = read_at + interval - 5.0;
        let held = poll(Some(&second), before_next, 99.0, claude_session("RUNNING", true));
        assert_eq!(window(&held, 0)["used_percent"], json!(20.0), "interval={interval}");
        assert_eq!(window(&held, 0)["exhaustion_state"], "active", "interval={interval}");
        assert_eq!(window(&held, 0)["exhaustion_seconds"], json!(7.0 * interval + 5.0));
        assert!(window(&held, 0)["exhaustion_valid_until"].as_f64().unwrap() > before_next);

        let idle = poll(Some(&held), before_next, 99.0, claude_session("DONE", false));
        assert_eq!(window(&idle, 0)["exhaustion_state"], "idle", "interval={interval}");
        assert!(window(&idle, 0)["exhaustion_at"].is_null(), "interval={interval}");
    }
    println!("None");
}

/// Keep the projection while a busy tracker publishes late, then expire it.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn public_poll_keeps_claude_projection_through_late_tracker_updates() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    configure(false);
    let mut cfg = load_config(None);
    cfg["clis"]["claude_code"]["enabled"] = json!(true);
    cfg["clis"]["claude_code"]["endpoint_min_interval_seconds"] = json!(60);
    save_config(&cfg, None).unwrap();
    write_claude_credentials(&sandbox.home, "token", 3_600_000);
    let poll = |previous: Option<&Value>, now: f64, used: f64| {
        poll_once(Some(&sandbox.home), previous, Some(now), None, None, &usage_hooks(used))
    };
    let state = |status: &Value| status["clis"]["claude_code"]["windows"][0]["exhaustion_state"].clone();

    // One tracker publication at NOW; every later poll sees it grow older.
    write_forecast_activity(&sandbox.home, NOW, claude_session("RUNNING", true));
    let first = poll(None, NOW, 10.0);
    let late = poll(Some(&first), NOW + 65.0, 20.0);
    assert_eq!(state(&late), "active");
    let last_valid = poll(Some(&late), NOW + 119.0, 20.0);
    assert_eq!(state(&last_valid), "active");
    let expired = poll(Some(&last_valid), NOW + 120.0, 20.0);
    assert_eq!(state(&expired), "idle");
    println!("None");
}

/// Keep the 5h and weekly rates from the first measurement until no session runs.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn public_poll_keeps_claude_rates_until_the_last_session_finishes() {
    println!("parameters=none");
    let sandbox = Sandbox::new();
    configure(false);
    let mut cfg = load_config(None);
    cfg["clis"]["claude_code"]["enabled"] = json!(true);
    cfg["clis"]["claude_code"]["endpoint_min_interval_seconds"] = json!(60);
    save_config(&cfg, None).unwrap();
    write_claude_credentials(&sandbox.home, "token", 3_600_000);
    let session = |started: f64| json!([{
        "kind": "claude", "phase": "RUNNING", "run_active": true,
        "run_started_at": chrono::DateTime::from_timestamp(started as i64, 0).unwrap().to_rfc3339(),
    }]);
    let poll = |previous: Option<&Value>, now: f64, five: f64, week: f64, entries: Value| {
        write_forecast_activity(&sandbox.home, now, entries);
        poll_once(Some(&sandbox.home), previous, Some(now), None, None, &window_hooks(five, week))
    };
    let windows = |status: &Value| status["clis"]["claude_code"]["windows"].as_array().unwrap().clone();
    let assert_projected = |status: &Value, case: &str| {
        for window in windows(status) {
            assert!(["active", "after_reset"].contains(&window["exhaustion_state"].as_str().unwrap()), "{case}: {window}");
            assert!(window["exhaustion_at"].as_f64().is_some(), "{case}: {window}");
        }
    };

    let first = poll(None, NOW, 10.0, 5.0, session(NOW - 10.0));
    let second = poll(Some(&first), NOW + 60.0, 12.0, 6.0, session(NOW - 10.0));
    assert_projected(&second, "measured");
    // The oldest turn ends and a turn younger than every reading remains.
    let handed_over = poll(Some(&second), NOW + 65.0, 12.0, 6.0, session(NOW + 63.0));
    assert_projected(&handed_over, "new turn before its first reading");
    let read_again = poll(Some(&handed_over), NOW + 120.0, 12.0, 6.0, session(NOW + 63.0));
    assert_projected(&read_again, "first reading of the new turn");

    // Nothing runs: no projection, but the measured rate survives a long break.
    let mut idle = read_again.clone();
    for hour in 1..=8 {
        idle = poll(Some(&idle), NOW + 120.0 + hour as f64 * 3600.0, 12.0, 6.0, claude_session("DONE", false));
        for window in windows(&idle) {
            assert_eq!(window["exhaustion_state"], "idle", "hour={hour}");
            assert!(window["exhaustion_at"].is_null(), "hour={hour}");
            assert!(window["usage_rate"].as_f64().unwrap() > 0.0, "hour={hour}");
        }
    }
    let resumed_at = NOW + 130.0 + 8.0 * 3600.0;
    let resumed = poll(Some(&idle), resumed_at, 12.0, 6.0, session(resumed_at - 1.0));
    assert_projected(&resumed, "resumed after a break");
    println!("None");
}
