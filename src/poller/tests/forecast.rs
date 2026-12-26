//! Tests: forecast.
#![allow(unused_imports)]
use super::*;
use crate::poller::*;
use crate::config::save_config;
use crate::http::{HttpError, HttpResponse};
use crate::test_support::{
    codex_token_count_event, grok_billing_record, write_codex_auth, write_codex_rollout,
    write_cursor_credentials, write_grok_log, Sandbox, CURSOR_SAND_USAGE_FIXTURE,
    CURSOR_SPENDING_RESET_EPOCH, CURSOR_USAGE_SUMMARY_FIXTURE, NOW,
};

    /// Estimate Vibe monthly exhaustion from successive account reads while a Vibe session runs.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_forecasts_vibe_monthly_exhaustion() {
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new();
        configure(false);
        let mut cfg = load_config(None);
        cfg["clis"]["vibe"]["enabled"] = json!(true);
        save_config(&cfg, None).unwrap();
        let path = sandbox.home.join(".local/bin/vibe-app-server");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let server = |usage: f64| {
            fs::write(&path, format!(r#"#!/usr/bin/env python3
import json, sys
steps = ["initialize", "initialized", "session/start", "account/read"]
for method, line in zip(steps, sys.stdin, strict=True):
    req = json.loads(line)
    results = {{
        "initialize": {{}},
        "session/start": {{"state": {{"session": {{"id": "ephemeral-id"}}}}}},
        "account/read": {{"account": {{"budget": {{"usagePercentage": {usage}, "resetAt": "2026-12-01T00:00:00Z", "paygEnabled": False}}}}}},
    }}
    if "id" in req:
        print(json.dumps({{"id": req["id"], "result": results[method]}}), flush=True)
"#)).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let running = |started: f64| json!([{
            "kind": "vibe", "phase": "RUNNING", "run_active": true,
            "run_started_at": chrono::DateTime::from_timestamp(started as i64, 0).unwrap().to_rfc3339()
        }]);
        let window = |status: Value| status["clis"]["vibe"]["windows"][0].clone();

        server(10.0);
        write_forecast_activity(&sandbox.home, NOW, running(NOW - 10.0));
        let first = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        assert_eq!(window(first.clone())["exhaustion_state"], "estimating");
        assert!(window(first.clone())["exhaustion_at"].is_null());

        server(20.0);
        write_forecast_activity(&sandbox.home, NOW + 300.0, running(NOW - 10.0));
        let second = poll_once(Some(&sandbox.home), Some(&first), Some(NOW + 300.0), None, None, &PollHooks::default());
        let second_window = window(second.clone());
        assert_eq!(second_window["exhaustion_state"], "active");
        // 10 points in 300s: the remaining 80 points need 2400s.
        assert_eq!(second_window["exhaustion_at"], json!(NOW + 2700.0));
        assert_eq!(second_window["exhaustion_seconds"], json!(2400.0));

        write_forecast_activity(&sandbox.home, NOW + 310.0, json!([
            {"kind":"vibe", "phase":"DONE", "run_active":false}
        ]));
        let idle = poll_once(Some(&sandbox.home), Some(&second), Some(NOW + 310.0), None, None, &PollHooks::default());
        assert_eq!(window(idle.clone())["exhaustion_state"], "idle");
        assert!(window(idle)["exhaustion_at"].is_null());
        println!("None");
    }

    /// Estimate Antigravity window exhaustion from successive quota reads while an Antigravity session runs.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_forecasts_antigravity_exhaustion() {
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new();
        configure(false);
        let path = sandbox.home.join(".local/share/linux_codex_claude_code_setup/antigravity/agy");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let stub = r#"#!/bin/sh
[ "$*" = "usage --json" ] || exit 1
printf '%s\n' '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-5h","remaining_fraction":REMAINING,"reset_time":"2026-12-09T03:24:06Z"}]}]}}}'
"#;
        let server = |remaining: f64| {
            fs::write(&path, stub.replace("REMAINING", &remaining.to_string())).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let running = |started: f64| json!([{
            "kind": "antigravity", "phase": "RUNNING", "run_active": true,
            "run_started_at": chrono::DateTime::from_timestamp(started as i64, 0).unwrap().to_rfc3339()
        }]);
        let window = |status: Value| status["clis"]["antigravity"]["windows"][0].clone();

        server(0.9);
        write_forecast_activity(&sandbox.home, NOW, running(NOW - 10.0));
        let first = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        assert_eq!(window(first.clone())["exhaustion_state"], "estimating");
        assert!(window(first.clone())["exhaustion_at"].is_null());

        server(0.8);
        write_forecast_activity(&sandbox.home, NOW + 300.0, running(NOW - 10.0));
        let second = poll_once(Some(&sandbox.home), Some(&first), Some(NOW + 300.0), None, None, &PollHooks::default());
        let second_window = window(second.clone());
        assert_eq!(second_window["exhaustion_state"], "active");
        // 10 points in 300s: the remaining 80 points need 2400s.
        assert_eq!(second_window["exhaustion_at"], json!(NOW + 2700.0));
        assert_eq!(second_window["exhaustion_seconds"], json!(2400.0));

        write_forecast_activity(&sandbox.home, NOW + 310.0, json!([
            {"kind":"antigravity", "phase":"DONE", "run_active":false}
        ]));
        let idle = poll_once(Some(&sandbox.home), Some(&second), Some(NOW + 310.0), None, None, &PollHooks::default());
        assert_eq!(window(idle.clone())["exhaustion_state"], "idle");
        assert!(window(idle)["exhaustion_at"].is_null());
        println!("None");
    }

    /// Keep measuring quota exhaustion through a plateau and reset the estimate with a new window.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_forecasts_account_exhaustion() {

        println!("parameters=none");
    let (sandbox, first_hooks, second_hooks) = forecast_exhaustion_setup();
    let running = |started: f64| json!([{
            "kind": "codex", "codex_instance": "1", "phase": "RUNNING", "run_active": true,
            "run_started_at": chrono::DateTime::from_timestamp(started as i64, 0).unwrap().to_rfc3339()
        }]);
    let window = |status: Value| status["clis"]["codex"]["instances"][0]["windows"][0].clone();
    forecast_exhaustion_run(&sandbox.home, &first_hooks, &second_hooks, &running, &window);
    println!("None");
}

/// Create the sandbox with the codex account registry, auth, and poll hooks.
///
/// Returns: none.
fn forecast_exhaustion_setup() -> (Sandbox, PollHooks, PollHooks) {
        let sandbox = Sandbox::new();
        configure(false);
        let account_home = sandbox.home.join(".codex");
        write_instance_registry(&sandbox.home, &[(1, account_home.clone())], 1);
        fs::create_dir_all(&account_home).unwrap();
        fs::write(account_home.join("auth.json"), json!({"tokens":{"account_id":"account-one"}}).to_string()).unwrap();
        let first_hooks = PollHooks { codex_metadata_reader: Some(Arc::new(|_, _| Ok(json!({"resets_available": 1, "timer_windows": [{"label":"5h", "used_percent":10, "resets_at": NOW + 1000.0}, {"label":"week", "used_percent":50, "resets_at": NOW + 1000.0}]})))), ..PollHooks::default() };
        let second_hooks = PollHooks { codex_metadata_reader: Some(Arc::new(|_, _| Ok(json!({"resets_available": 1, "timer_windows": [{"label":"5h", "used_percent":20, "resets_at": NOW + 1000.0}, {"label":"week", "used_percent":51, "resets_at": NOW + 1000.0}]})))), ..PollHooks::default() };
        (sandbox, first_hooks, second_hooks)
}

/// Drive the forecast polls and assert exhaustion states across plateau, reset, and idle phases.
///
/// Returns: none.
fn forecast_exhaustion_run(home: &std::path::Path, first_hooks: &PollHooks, second_hooks: &PollHooks, running: &dyn Fn(f64) -> Value, window: &dyn Fn(Value) -> Value) {
        write_forecast_activity(home, NOW, running(NOW - 10.0));
        let first = poll_once(Some(home), None, Some(NOW), None, None, first_hooks);
        let first_window = window(first.clone());
        assert_eq!(first_window["exhaustion_state"], "estimating");
        assert!(first_window["exhaustion_seconds"].is_null());

        write_forecast_activity(home, NOW + 60.0, running(NOW - 10.0));
        let second = poll_once(Some(home), Some(&first), Some(NOW + 60.0), None, None, second_hooks);
        assert_eq!(window(second.clone())["exhaustion_seconds"], json!(480.0));

        let third = poll_once(Some(home), Some(&second), Some(NOW + 70.0), None, None, second_hooks);
        assert_eq!(window(third)["exhaustion_seconds"], json!(470.0));
        write_forecast_activity(home, NOW + 71.0, json!([
            {"kind":"codex", "codex_instance":"1", "phase":"DONE", "run_active":false}
        ]));
        let idle = poll_once(Some(home), Some(&second), Some(NOW + 71.0), None, None, second_hooks);
        assert!(window(idle)["exhaustion_seconds"].is_null());
        assert_eq!(window(second.clone())["exhaustion_at"], json!(NOW + 540.0));
        let weekly = &second["clis"]["codex"]["instances"][0]["windows"][1];
        assert_eq!(weekly["exhaustion_state"], "after_reset");
        assert_eq!(weekly["exhaustion_at"], json!(NOW + 3000.0));
        assert!(weekly["exhaustion_seconds"].is_null());
        assert_eq!(weekly["exhaustion_valid_until"], json!(NOW + 180.0));

        write_forecast_activity(home, NOW + 120.0, running(NOW - 10.0));
        let flat = poll_once(Some(home), Some(&second), Some(NOW + 120.0), None, None, second_hooks);
        let flat_window = window(flat.clone());
        // Spread the measured burn over the rising minute and the following flat minute.
        assert_eq!(flat_window["usage_rate"], json!(10.0 / 120.0));
        assert_eq!(flat_window["exhaustion_state"], "after_reset");
        assert_eq!(flat_window["exhaustion_valid_until"], json!(NOW + 240.0));
        assert_eq!(flat_window["exhaustion_at"], json!(NOW + 1080.0));
        assert!(flat_window["exhaustion_seconds"].is_null());

        let repeated = poll_once(Some(home), Some(&flat), Some(NOW + 125.0), None, None, second_hooks);
        assert_eq!(window(repeated)["exhaustion_at"], json!(NOW + 1080.0));

        let expired = poll_once(Some(home), Some(&flat), Some(NOW + 240.0), None, None, second_hooks);
        assert_eq!(window(expired)["exhaustion_state"], "idle");

        write_forecast_activity(home, NOW + 155.0, running(NOW + 155.0));
        let resumed = poll_once(Some(home), Some(&flat), Some(NOW + 155.0), None, None, second_hooks);
        assert_eq!(window(resumed)["exhaustion_state"], "after_reset");

        write_forecast_activity(home, NOW + 180.0, running(NOW - 10.0));
        let plateau = poll_once(Some(home), Some(&flat), Some(NOW + 180.0), None, None, second_hooks);
        let plateau_window = window(plateau.clone());
        assert_eq!(plateau_window["usage_history"].as_array().unwrap().len(), 3);
        assert_eq!(plateau_window["usage_rate"], json!(10.0 / 180.0));
        assert_eq!(plateau_window["exhaustion_at"], json!(NOW + 1620.0));

        let rising_hooks = PollHooks { codex_metadata_reader: Some(Arc::new(|_, _| Ok(json!({
            "resets_available": 1,
            "timer_windows": [{"label": "5h", "used_percent": 30, "resets_at": NOW + 1000.0}]
        })))), ..PollHooks::default() };
        write_forecast_activity(home, NOW + 240.0, running(NOW - 10.0));
        let rising = poll_once(Some(home), Some(&plateau), Some(NOW + 240.0), None, None, &rising_hooks);
        let rising_window = window(rising);
        assert!(rising_window["usage_rate"].as_f64().unwrap() > 10.0 / 180.0);
        assert!(rising_window["exhaustion_at"].as_f64().unwrap() < NOW + 1620.0);

        let reset_hooks = PollHooks { codex_metadata_reader: Some(Arc::new(|_, _| Ok(json!({"resets_available": 1, "timer_windows": [{"label":"5h", "used_percent":2, "resets_at": NOW + 5000.0}]})))), ..PollHooks::default() };
        write_forecast_activity(home, NOW + 300.0, running(NOW - 10.0));
        let reset = poll_once(Some(home), Some(&flat), Some(NOW + 300.0), None, None, &reset_hooks);
        assert_eq!(window(reset)["exhaustion_state"], "active");

        // Without any measured rise there is nothing to project yet.
        let unmeasured = poll_once(Some(home), None, Some(NOW + 300.0), None, None, &reset_hooks);
        assert_eq!(window(unmeasured.clone())["exhaustion_state"], "estimating");
        write_forecast_activity(home, NOW + 360.0, running(NOW - 10.0));
        let still_flat = poll_once(Some(home), Some(&unmeasured), Some(NOW + 360.0), None, None, &reset_hooks);
        let still_flat_window = window(still_flat);
        assert_eq!(still_flat_window["usage_rate"], json!(0.0));
        assert_eq!(still_flat_window["exhaustion_state"], "flat");
        assert!(still_flat_window["exhaustion_at"].is_null());
}


    /// Keep forecast history isolated between accounts and unchanged windows.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_forecasts_each_account_independently() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_instance_registry(&sandbox.home, &[(1, first.clone()), (2, second.clone())], 1);
        for (path, id) in [(&first, "one"), (&second, "two")] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("auth.json"), json!({"tokens":{"account_id":id}}).to_string()).unwrap();
        }
        let earlier = PollHooks { codex_metadata_reader: Some(Arc::new(|_, account| Ok(json!({"resets_available":1, "timer_windows":[{"label":"5h", "used_percent":if account == "one" {10} else {40}, "resets_at":NOW + 10000.0}]})))), ..PollHooks::default() };
        let later = PollHooks { codex_metadata_reader: Some(Arc::new(|_, account| Ok(json!({"resets_available":1, "timer_windows":[{"label":"5h", "used_percent":if account == "one" {20} else {50}, "resets_at":NOW + 10000.0}]})))), ..PollHooks::default() };
        let started = chrono::DateTime::from_timestamp(NOW as i64 - 10, 0).unwrap().to_rfc3339();
        let entries = json!([
            {"kind":"codex", "codex_instance":"1","phase":"RUNNING","run_active":true,"run_started_at":started},
            {"kind":"codex", "codex_instance":"2","phase":"RATE_LIMITED","run_active":true,"run_started_at":started},
            {"kind":"grok", "codex_instance":"2","phase":"RUNNING","run_active":true,"run_started_at":started}
        ]);
        write_forecast_activity(&sandbox.home, NOW, entries.clone());
        let first_poll = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &earlier);
        write_forecast_activity(&sandbox.home, NOW - 60.0, entries.clone());
        let stale = poll_once(Some(&sandbox.home), Some(&first_poll), Some(NOW + 60.0), None, None, &later);
        assert!(stale["clis"]["codex"]["instances"][0]["windows"][0]["exhaustion_seconds"].is_null());
        write_forecast_activity(&sandbox.home, NOW + 60.0, entries);
        let next = poll_once(Some(&sandbox.home), Some(&first_poll), Some(NOW + 60.0), None, None, &later);
        assert_eq!(next["clis"]["codex"]["instances"][0]["windows"][0]["exhaustion_seconds"], json!(480.0));
        assert!(next["clis"]["codex"]["instances"][1]["windows"][0]["exhaustion_seconds"].is_null());
        println!("None");
    }

    /// Keep a rolling per-window history, detect a sudden burn-rate spike and adapt the projection over time.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_forecast_adapts_to_sudden_rate_changes() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let account_home = sandbox.home.join(".codex");
        write_instance_registry(&sandbox.home, &[(1, account_home.clone())], 1);
        fs::create_dir_all(&account_home).unwrap();
        fs::write(account_home.join("auth.json"), json!({"tokens":{"account_id":"account-one"}}).to_string()).unwrap();
        let hooks_at = |used: f64| PollHooks { codex_metadata_reader: Some(Arc::new(move |_, _| Ok(json!({"resets_available": 1, "timer_windows": [{"label":"5h", "used_percent": used, "resets_at": NOW + 100_000.0}]})))), ..PollHooks::default() };
        let running = |started: f64| json!([{
            "kind": "codex", "codex_instance": "1", "phase": "RUNNING", "run_active": true,
            "run_started_at": chrono::DateTime::from_timestamp(started as i64, 0).unwrap().to_rfc3339()
        }]);
        let window = |status: Value| status["clis"]["codex"]["instances"][0]["windows"][0].clone();
        let history_len = |status: Value| window(status)["usage_history"].as_array().map(|rows| rows.len()).unwrap_or(0);

        write_forecast_activity(&sandbox.home, NOW, running(NOW - 10.0));
        let first = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks_at(10.0));
        assert_eq!(window(first.clone())["exhaustion_state"], "estimating");
        assert_eq!(history_len(first.clone()), 1);

        write_forecast_activity(&sandbox.home, NOW + 60.0, running(NOW - 10.0));
        let second = poll_once(Some(&sandbox.home), Some(&first), Some(NOW + 60.0), None, None, &hooks_at(20.0));
        // 10 points in 60s: the remaining 80 points need exactly 480s.
        assert_eq!(window(second.clone())["exhaustion_seconds"], json!(480.0));
        assert_eq!(window(second.clone())["usage_rate_change"], json!(false));
        assert_eq!(history_len(second.clone()), 2);

        write_forecast_activity(&sandbox.home, NOW + 120.0, running(NOW - 10.0));
        let third = poll_once(Some(&sandbox.home), Some(&second), Some(NOW + 120.0), None, None, &hooks_at(30.0));
        // Stable rate: the projection keeps the same deadline, now 420s away.
        let third_seconds = window(third.clone())["exhaustion_seconds"].as_f64().unwrap();
        assert!((third_seconds - 420.0).abs() < 1e-6, "third_seconds={third_seconds}");
        assert_eq!(window(third.clone())["usage_rate_change"], json!(false));
        assert_eq!(history_len(third.clone()), 3);

        write_forecast_activity(&sandbox.home, NOW + 180.0, running(NOW - 10.0));
        let fourth = poll_once(Some(&sandbox.home), Some(&third), Some(NOW + 180.0), None, None, &hooks_at(60.0));
        // Sudden spike (30 points in 60s): detected, and the projection blends toward the spike
        // instead of trusting the last interval alone (which would give exactly 80s).
        let fourth_window = window(fourth.clone());
        assert_eq!(fourth_window["exhaustion_state"], "active");
        assert_eq!(fourth_window["usage_rate_change"], json!(true));
        let fourth_seconds = fourth_window["exhaustion_seconds"].as_f64().unwrap();
        assert!((fourth_seconds - 88.8149).abs() < 0.01, "fourth_seconds={fourth_seconds}");
        assert!(fourth_seconds > 80.0, "fourth_seconds={fourth_seconds}");
        assert_eq!(history_len(fourth.clone()), 4);

        write_forecast_activity(&sandbox.home, NOW + 240.0, running(NOW - 10.0));
        let fifth = poll_once(Some(&sandbox.home), Some(&fourth), Some(NOW + 240.0), None, None, &hooks_at(90.0));
        // The spike persists: the established rate has adapted, so no new change is reported and
        // the projection tightens further toward the new regime.
        let fifth_window = window(fifth.clone());
        assert_eq!(fifth_window["usage_rate_change"], json!(false));
        let fifth_seconds = fifth_window["exhaustion_seconds"].as_f64().unwrap();
        assert!((fifth_seconds - 26.5475).abs() < 0.01, "fifth_seconds={fifth_seconds}");
        assert!(fifth_seconds < fourth_seconds, "fifth_seconds={fifth_seconds}");
        assert_eq!(history_len(fifth.clone()), 5);
        println!("None");
    }

    /// Preserve observed-rate history across transient idle dips, small reset-time jitter and source switches, while carrying it into new runs and real resets.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_preserves_observed_rate_across_transient_gaps() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let account_home = sandbox.home.join(".codex");
        write_instance_registry(&sandbox.home, &[(1, account_home.clone())], 1);
        fs::create_dir_all(&account_home).unwrap();
        fs::write(account_home.join("auth.json"), json!({"tokens":{"account_id":"account-one"}}).to_string()).unwrap();
        let hooks_with = |used: f64, reset: f64| PollHooks {
            codex_metadata_reader: Some(Arc::new(move |_, _| Ok(json!({
                "resets_available": 1,
                "timer_windows": [{"label": "5h", "used_percent": used, "resets_at": reset}]
            })))),
            ..PollHooks::default()
        };
        let running = |started: f64| json!([{
            "kind": "codex", "codex_instance": "1", "phase": "RUNNING", "run_active": true,
            "run_started_at": chrono::DateTime::from_timestamp(started as i64, 0).unwrap().to_rfc3339()
        }]);
        let window = |status: &Value| status["clis"]["codex"]["instances"][0]["windows"][0].clone();
        let history_len = |status: &Value| window(status)["usage_history"].as_array().map(|rows| rows.len()).unwrap_or(0);

        write_forecast_activity(&sandbox.home, NOW, running(NOW - 10.0));
        let first = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks_with(10.0, NOW + 10_000.0));
        assert_eq!(window(&first)["exhaustion_state"], "estimating");

        write_forecast_activity(&sandbox.home, NOW + 60.0, running(NOW - 10.0));
        let second = poll_once(Some(&sandbox.home), Some(&first), Some(NOW + 60.0), None, None, &hooks_with(20.0, NOW + 10_000.0));
        assert_eq!(window(&second)["exhaustion_state"], "active");
        assert_eq!(window(&second)["exhaustion_seconds"], json!(480.0));
        assert_eq!(history_len(&second), 2);

        // Brief inactive dip between turns must report idle without wiping the run's retained history.
        write_forecast_activity(&sandbox.home, NOW + 65.0, json!([
            {"kind": "codex", "codex_instance": "1", "phase": "DONE", "run_active": false}
        ]));
        let dipped = poll_once(Some(&sandbox.home), Some(&second), Some(NOW + 65.0), None, None, &hooks_with(20.0, NOW + 10_000.0));
        assert_eq!(window(&dipped)["exhaustion_state"], "idle");
        assert!(window(&dipped)["exhaustion_at"].is_null());
        assert_eq!(history_len(&dipped), 2);

        // Same run back on the next tick immediately restores the active projection.
        write_forecast_activity(&sandbox.home, NOW + 70.0, running(NOW - 10.0));
        let recovered = poll_once(Some(&sandbox.home), Some(&dipped), Some(NOW + 70.0), None, None, &hooks_with(20.0, NOW + 10_000.0));
        assert_eq!(window(&recovered)["exhaustion_state"], "active");
        assert_eq!(window(&recovered)["exhaustion_seconds"], json!(470.0));
        assert_eq!(history_len(&recovered), 2);

        // Small resets_at jitter (e.g. 13s) and a prior source difference (tmux_pane -> codex_metadata) keep history intact.
        let mut prior_pane = recovered.clone();
        prior_pane["clis"]["codex"]["instances"][0]["source"] = json!("tmux_pane");
        prior_pane["clis"]["codex"]["instances"][0]["windows"][0]["resets_at"] = json!(NOW + 10_000.0);
        write_forecast_activity(&sandbox.home, NOW + 120.0, running(NOW - 10.0));
        let jittered = poll_once(Some(&sandbox.home), Some(&prior_pane), Some(NOW + 120.0), None, None, &hooks_with(30.0, NOW + 10_013.0));
        assert_eq!(window(&jittered)["exhaustion_state"], "active");
        assert_eq!(history_len(&jittered), 3);

        // The oldest turn ending must not discard the rate measured while it ran.
        write_forecast_activity(&sandbox.home, NOW + 180.0, running(NOW + 150.0));
        let new_run = poll_once(Some(&sandbox.home), Some(&jittered), Some(NOW + 180.0), None, None, &hooks_with(40.0, NOW + 10_013.0));
        assert_eq!(window(&new_run)["exhaustion_state"], "active");
        assert_eq!(history_len(&new_run), 4);

        // A real window rollover (resets_at jumping by hours) keeps the measured rate.
        write_forecast_activity(&sandbox.home, NOW + 240.0, running(NOW - 10.0));
        let rolled = poll_once(Some(&sandbox.home), Some(&jittered), Some(NOW + 240.0), None, None, &hooks_with(5.0, NOW + 28_000.0));
        assert_eq!(window(&rolled)["exhaustion_state"], "active");
        assert!((window(&rolled)["usage_rate"].as_f64().unwrap() - 1.0 / 6.0).abs() < 1e-9);
        println!("None");
    }

    /// Prune, dedupe, cap and restart the retained usage history on backwards readings.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn usage_history_retention_prunes_and_restarts() {
        println!("parameters=none");
        let retained = retain_usage_history(vec![(100.0, 10.0), (200.0, 20.0)], (300.0, 30.0), 0.0, 120.0);
        assert_eq!(retained, vec![(100.0, 10.0), (200.0, 20.0), (300.0, 30.0)]);
        let deduped = retain_usage_history(vec![(200.0, 20.0)], (200.0, 25.0), 0.0, 120.0);
        assert_eq!(deduped, vec![(200.0, 25.0)]);
        // An out-of-order reading adds nothing.
        let older = retain_usage_history(vec![(200.0, 20.0)], (150.0, 19.0), 0.0, 120.0);
        assert_eq!(older, vec![(200.0, 20.0)]);
        // Rounding differences between sources count as flat usage, not as a reset or a rise.
        let dipped = retain_usage_history(vec![(100.0, 58.0), (160.0, 59.0)], (220.0, 58.0), 0.0, 120.0);
        assert_eq!(dipped, vec![(100.0, 58.0), (160.0, 59.0), (220.0, 59.0)]);
        // A reset joins the earlier samples onto the new reading, keeping their pace.
        let reset = retain_usage_history(vec![(100.0, 40.0), (160.0, 50.0)], (220.0, 2.0), 0.0, 120.0);
        assert_eq!(reset, vec![(160.0, -8.0), (220.0, 2.0)]);
        // An idle hour is cut out instead of diluting the measured pace.
        let resumed = retain_usage_history(vec![(100.0, 40.0), (160.0, 50.0)], (3760.0, 55.0), 3700.0, 120.0);
        assert_eq!(resumed, vec![(3700.0, 45.0), (3760.0, 55.0)]);
        let aged: Vec<(f64, f64)> = (0..=72).map(|i| (i as f64 * 300.0, i as f64)).collect();
        let pruned = retain_usage_history(aged, (FORECAST_HISTORY_MAX_AGE + 60.0, 80.0), 0.0, 120.0);
        assert_eq!(pruned.first(), Some(&(300.0, 1.0)));
        // A long plateau keeps the last rise, so the measured rate never falls to zero.
        let mut plateau = vec![(0.0, 10.0), (60.0, 11.0)];
        for minute in 2..=600 {
            let at = minute as f64 * 60.0;
            plateau = retain_usage_history(plateau, (at, 11.0), 0.0, 120.0);
        }
        assert_eq!(plateau, vec![(0.0, 10.0), (60.0, 11.0), (36_000.0, 11.0)]);
        assert!((adaptive_burn_rate(&plateau).0.unwrap() - 1.0 / 36_000.0).abs() < 1e-12);
        let many: Vec<(f64, f64)> = (0..300).map(|i| (i as f64, i as f64)).collect();
        let capped = retain_usage_history(many, (300.0, 300.0), 0.0, 120.0);
        assert_eq!(capped.len(), FORECAST_HISTORY_MAX_SAMPLES);
        assert_eq!(capped.last(), Some(&(300.0, 300.0)));
        println!("None");
    }

    /// Classify stable, spiking and flat burn rates through the adaptive estimator.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn adaptive_burn_rate_detects_sudden_changes() {
        println!("parameters=none");
        let stable = vec![(0.0, 10.0), (60.0, 20.0), (120.0, 30.0)];
        let (rate, changed) = adaptive_burn_rate(&stable);
        assert_eq!(changed, false);
        assert!((rate.unwrap() - 1.0 / 6.0).abs() < 1e-12, "rate={rate:?}");
        let spiked = vec![(0.0, 10.0), (60.0, 20.0), (120.0, 30.0), (180.0, 60.0)];
        let (rate, changed) = adaptive_burn_rate(&spiked);
        assert_eq!(changed, true);
        let rate = rate.unwrap();
        assert!(rate > 1.0 / 6.0 && rate < 0.5, "rate={rate}");
        let flat = vec![(0.0, 10.0), (60.0, 20.0), (120.0, 20.0)];
        let (rate, changed) = adaptive_burn_rate(&flat);
        assert_eq!(changed, true);
        assert!(rate.unwrap() < 1.0 / 6.0, "rate={rate:?}");
        // Whole-percent weekly readings: one point per 15 minutes is the pace, not one point per minute.
        let mut weekly: Vec<(f64, f64)> = (0..=60).map(|minute| (minute as f64 * 60.0, (minute / 15) as f64)).collect();
        let (rate, changed) = adaptive_burn_rate(&weekly);
        assert_eq!(changed, false);
        assert!((rate.unwrap() - 1.0 / 900.0).abs() < 1e-12, "rate={rate:?}");
        weekly.push((3660.0, 4.0));
        assert!((adaptive_burn_rate(&weekly).0.unwrap() - 1.0 / 900.0).abs() < 1e-4);
        println!("None");
    }

    /// Scope Antigravity forecasts to the running model pool so Gemini runs never activate Claude/GPT windows and vice versa.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_scopes_antigravity_forecast_by_model_pool() {
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new();
        configure(false);
        let path = sandbox.home.join(".local/share/linux_codex_claude_code_setup/antigravity/agy");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let write_usage = |g5: f64, gw: f64, c5: f64, cw: f64| {
            let payload = json!({
                "status": "SUCCESS",
                "command": {
                    "name": "usage",
                    "data": {
                        "groups": [{
                            "buckets": [
                                {"id": "gemini-5h", "remaining_fraction": g5, "reset_time": "2026-12-09T03:24:06Z"},
                                {"id": "gemini-weekly", "remaining_fraction": gw, "reset_time": "2026-12-15T03:24:06Z"},
                                {"id": "3p-5h", "remaining_fraction": c5, "reset_time": "2026-12-09T03:24:06Z"},
                                {"id": "3p-weekly", "remaining_fraction": cw, "reset_time": "2026-12-15T03:24:06Z"}
                            ]
                        }]
                    }
                }
            });
            fs::write(&path, format!("#!/bin/sh\n[ \"$*\" = \"usage --json\" ] || exit 1\nprintf '%s\\n' '{payload}'\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let window_by_label = |status: &Value, label: &str| {
            status["clis"]["antigravity"]["windows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["label"] == label)
                .unwrap()
                .clone()
        };
        let started = chrono::DateTime::from_timestamp(NOW as i64 - 10, 0).unwrap().to_rfc3339();

        // Running Gemini session via task_time_estimate.model only forecasts Gemini windows.
        let gemini_running = json!([{
            "kind": "antigravity",
            "phase": "RUNNING",
            "run_active": true,
            "run_started_at": started,
            "task_time_estimate": {"model": "gemini-4-neon-high"}
        }]);
        write_usage(0.90, 0.95, 0.90, 0.95);
        write_forecast_activity(&sandbox.home, NOW, gemini_running.clone());
        let first_gemini = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        write_usage(0.80, 0.90, 0.80, 0.90);
        write_forecast_activity(&sandbox.home, NOW + 60.0, gemini_running);
        let second_gemini = poll_once(Some(&sandbox.home), Some(&first_gemini), Some(NOW + 60.0), None, None, &PollHooks::default());

        assert_eq!(window_by_label(&second_gemini, "5h")["exhaustion_state"], "active");
        assert_eq!(window_by_label(&second_gemini, "week")["exhaustion_state"], "active");
        assert_eq!(window_by_label(&second_gemini, "Claude/GPT 5h")["exhaustion_state"], "idle");
        assert!(window_by_label(&second_gemini, "Claude/GPT 5h")["exhaustion_at"].is_null());
        assert_eq!(window_by_label(&second_gemini, "Claude/GPT week")["exhaustion_state"], "idle");
        assert!(window_by_label(&second_gemini, "Claude/GPT week")["exhaustion_at"].is_null());

        // Running Claude/GPT session via top-level model only forecasts Claude/GPT windows.
        let claude_running = json!([{
            "kind": "antigravity",
            "phase": "RUNNING",
            "run_active": true,
            "run_started_at": started,
            "model": "claude-sonnet-5-5"
        }]);
        write_usage(0.90, 0.95, 0.90, 0.95);
        write_forecast_activity(&sandbox.home, NOW, claude_running.clone());
        let first_claude = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        write_usage(0.80, 0.90, 0.80, 0.90);
        write_forecast_activity(&sandbox.home, NOW + 60.0, claude_running);
        let second_claude = poll_once(Some(&sandbox.home), Some(&first_claude), Some(NOW + 60.0), None, None, &PollHooks::default());

        assert_eq!(window_by_label(&second_claude, "Claude/GPT 5h")["exhaustion_state"], "active");
        assert_eq!(window_by_label(&second_claude, "Claude/GPT week")["exhaustion_state"], "active");
        assert_eq!(window_by_label(&second_claude, "5h")["exhaustion_state"], "idle");
        assert!(window_by_label(&second_claude, "5h")["exhaustion_at"].is_null());
        assert_eq!(window_by_label(&second_claude, "week")["exhaustion_state"], "idle");
        assert!(window_by_label(&second_claude, "week")["exhaustion_at"].is_null());
        println!("None");
    }

    /// Ignore sub-noise fractional percentage jitter so flat readings do not produce multi-decade deadlines.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_forecast_ignores_sub_noise_fractional_jitter() {
        println!("parameters=none");
        let first_account = json!({
            "observed_at": NOW,
            "stale": false,
            "windows": [{
                "label": "Claude/GPT 5h",
                "used_percent": 0.3168165683746449,
                "resets_at": NOW + 18_000.0
            }]
        });
        let second_account = json!({
            "observed_at": NOW + 13_275.0,
            "stale": false,
            "windows": [{
                "label": "Claude/GPT 5h",
                "used_percent": 0.31721591949464,
                "resets_at": NOW + 18_000.0
            }]
        });
        let first = forecast_account_limits(first_account, None, Some(NOW - 10.0), NOW + 120.0, NOW, 20_000.0);
        let second = forecast_account_limits(second_account, Some(&first), Some(NOW - 10.0), NOW + 13_395.0, NOW + 13_275.0, 20_000.0);
        let window = &second["windows"][0];
        assert_eq!(window["exhaustion_state"], "flat");
        assert_eq!(window["usage_rate"], json!(0.0));
        assert!(window["exhaustion_at"].is_null());
        assert!(window["exhaustion_seconds"].is_null());
        println!("None");
    }

    /// Cap projected exhaustion at a 365-day horizon so tiny rates report flat instead of century-scale dates.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_forecast_caps_exhaustion_horizon_at_one_year() {
        println!("parameters=none");
        let over_horizon_rate = 100.0 / (366.0 * 86_400.0);
        let within_horizon_rate = 100.0 / (365.0 * 86_400.0);
        assert!(crate::poller::forecast::project_exhaustion((NOW, 0.0), Some(over_horizon_rate), None, NOW).is_none());
        assert!(crate::poller::forecast::project_exhaustion((NOW, 0.0), Some(within_horizon_rate), None, NOW).is_some());

        // A real measurable rise (>= 0.01%) over 3 hours implies ~625 days to exhaustion -> flat.
        let first_account = json!({
            "observed_at": NOW,
            "stale": false,
            "windows": [{
                "label": "Claude/GPT 5h",
                "used_percent": 0.0,
                "resets_at": NOW + 18_000.0
            }]
        });
        let second_account = json!({
            "observed_at": NOW + 10_800.0,
            "stale": false,
            "windows": [{
                "label": "Claude/GPT 5h",
                "used_percent": 0.02,
                "resets_at": NOW + 18_000.0
            }]
        });
        let first = forecast_account_limits(first_account, None, Some(NOW - 10.0), NOW + 120.0, NOW, 20_000.0);
        let second = forecast_account_limits(second_account, Some(&first), Some(NOW - 10.0), NOW + 10_920.0, NOW + 10_800.0, 20_000.0);
        let window = &second["windows"][0];
        assert_eq!(window["exhaustion_state"], "flat");
        assert!(window["exhaustion_at"].is_null());
        assert!(window["exhaustion_seconds"].is_null());
        println!("None");
    }
