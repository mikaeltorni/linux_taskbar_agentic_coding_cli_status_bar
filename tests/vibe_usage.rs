//! Exercise the published Vibe quota through the poller's read-only RPC.

use std::{fs, os::unix::fs::PermissionsExt};

use agentic_cli_status::poller::{poll_once, status_path, PollHooks};
use serde_json::{json, Value};

/// Recover from a failed usage read before the normal cache expires.
/// Parameters: none.
/// Returns: None.
#[test]
fn vibe_recovers_from_missing_billing_metadata() {

    println!("parameters=none");
    let (_sandbox, home, budget) = vibe_usage_sandbox();
    vibe_usage_run_ticks(&home, &budget);
    vibe_sign_in_expiry_recovers(&home, &budget);
    vibe_slow_renewal_is_not_interrupted(&home, &budget);
    println!("None");
}

/// Create the sandboxed home with config, env vars, and the fake vibe-app-server.
///
/// Parameters: none.
/// Returns: the tempdir, home path, and budget path.
fn vibe_usage_sandbox() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let sandbox = tempfile::tempdir().unwrap();
    let home = sandbox.path();
    let config = home.join("config/agentic-cli-status");
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("config.json"),
        r#"{"tmux":{"enabled":false},"clis":{"codex":{"enabled":false},"vibe":{"enabled":true}}}"#,
    )
    .unwrap();
    // This integration test has its own process and never reads live state.
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    std::env::set_var("ACC_TRACKER_STATE_DIR", home.join("tracker"));
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let server = bin.join("vibe-app-server");
    fs::write(
        &server,
        r#"#!/bin/sh
read -r request
case "$request" in *'"method":"initialize"'*) ;; *) exit 1 ;; esac
printf '%s\n' '{"id":1,"result":{}}'
read -r request
case "$request" in *'"method":"initialized"'*) ;; *) exit 1 ;; esac
read -r request
case "$request" in *'"method":"session/start"'*'"kind":"ephemeral"'*) ;; *) exit 1 ;; esac
if [ -f "$HOME/signed-out" ]; then
  printf '%s\n' '{"id":2,"error":{"code":"unauthorized","message":"Your Mistral sign-in has expired."}}'
  while read -r request; do exit 1; done
  exit 0
fi
printf '%s\n' '{"id":2,"result":{"state":{"session":{"id":"test-session"}}}}'
read -r request
case "$request" in *'"method":"account/read"'*'"sessionId":"test-session"'*) ;; *) exit 1 ;; esac
printf '%s\n' fetch >> "$HOME/vibe-requests"
[ ! -f "$HOME/slow-renewal" ] || { slow=1; sleep 11; }
printf '{"id":3,"result":{"account":{"budget":%s}}}\n' "$(cat "$HOME/budget.json")"
while read -r request; do exit 1; done
[ -z "$slow" ] || { sleep 2; : > "$HOME/renewed-login"; }
"#,
    )
    .unwrap();
    fs::set_permissions(&server, fs::Permissions::from_mode(0o755)).unwrap();

    let budget = home.join("budget.json");
    let home_owned = home.to_path_buf();
    (sandbox, home_owned, budget)
}

/// Report an expired sign-in, then recover after the retry interval.
///
/// Parameters: home - sandboxed home path; budget - budget.json path.
/// Returns: none.
fn vibe_sign_in_expiry_recovers(home: &std::path::Path, budget: &std::path::Path) {
    println!("home={home:?}, budget={budget:?}");
    let marker = home.join("signed-out");
    fs::write(&marker, "").unwrap();
    fs::write(
        budget,
        json!({"usagePercentage": 5.0, "resetAt": 9000}).to_string(),
    )
    .unwrap();
    let poll = |previous: Option<&Value>, now: f64| {
        poll_once(
            Some(home),
            previous,
            Some(now),
            None,
            None,
            &PollHooks::default(),
        )
    };
    let expired = poll(None, 5000.0);
    let vibe = &expired["clis"]["vibe"];
    assert_eq!(vibe["enabled"], true);
    assert_eq!(vibe["available"], false);
    assert_eq!(vibe["authenticated"], false);
    assert_eq!(
        vibe["error"],
        "Mistral sign-in expired - run `vibe --setup` to sign in again"
    );
    fs::remove_file(marker).unwrap();
    let recovered = poll(Some(&expired), 5031.0);
    let vibe = &recovered["clis"]["vibe"];
    assert_eq!(vibe["available"], true);
    assert_ne!(vibe["authenticated"], false);
    assert_eq!(vibe["windows"][0]["used_percent"], 5.0);
    println!("None");
}

/// Let a slow login renewal answer and save before Vibe is stopped.
///
/// Parameters: home - sandboxed home directory; budget - budget.json path.
/// Returns: none.
fn vibe_slow_renewal_is_not_interrupted(home: &std::path::Path, budget: &std::path::Path) {
    println!("home={home:?}, budget={budget:?}");
    fs::write(budget, json!({"usagePercentage": 6.0, "resetAt": 9900}).to_string()).unwrap();
    fs::write(home.join("slow-renewal"), "").unwrap();
    let status = poll_once(
        Some(home),
        None,
        Some(6000.0),
        None,
        None,
        &PollHooks::default(),
    );
    fs::remove_file(home.join("slow-renewal")).unwrap();
    assert!(
        home.join("renewed-login").exists(),
        "Vibe was stopped before it saved its renewed login"
    );
    assert_eq!(status["clis"]["vibe"]["windows"][0]["used_percent"], 6.0);
    println!("None");
}

/// Drive the poll ticks and assert the published vibe quota fields.
///
/// Parameters: home - sandboxed home path; budget - budget.json path.
/// Returns: none.
fn vibe_usage_run_ticks(home: &std::path::Path, budget: &std::path::Path) {
    let mut previous = None;
    for (now, reply, fetches, observed_at, used_percent, reset_at) in vibe_usage_ticks() {
        fs::write(budget, reply.to_string()).unwrap();
        let status = poll_once(
            Some(home),
            previous.as_ref(),
            Some(f64::from(now)),
            None,
            None,
            &PollHooks::default(),
        );
        let published: Value =
            serde_json::from_slice(&fs::read(status_path(Some(home))).unwrap()).unwrap();
        let vibe = &published["clis"]["vibe"];
        assert_eq!(vibe["enabled"], true, "tick {now}");
        assert_eq!(vibe["available"], observed_at.is_some(), "tick {now}");
        assert_eq!(vibe["source"], "vibe_account_read", "tick {now}");
        assert_eq!(
            vibe["observed_at"].as_f64(),
            observed_at.map(f64::from),
            "tick {now}"
        );
        if let (Some(used_percent), Some(reset_at)) = (used_percent, reset_at) {
            assert_eq!(vibe["windows"][0]["label"], "month", "tick {now}");
            assert_eq!(
                vibe["windows"][0]["used_percent"], used_percent,
                "tick {now}"
            );
            assert_eq!(vibe["windows"][0]["resets_at"], reset_at, "tick {now}");
            assert!(vibe["error"].is_null(), "tick {now}");
        } else {
            assert_eq!(vibe["windows"], json!([]), "tick {now}");
            assert_eq!(
                vibe["error"], "Vibe monthly allowance unavailable",
                "tick {now}"
            );
        }
        assert_eq!(
            fs::read_to_string(home.join("vibe-requests"))
                .unwrap()
                .lines()
                .count(),
            fetches,
            "tick {now}"
        );
        previous = Some(status);
    }
}


/// The vibe poll tick table: now, budget reply, fetch count, observed_at, used_percent, reset_at.
/// Parameters: none.
/// Returns: the tick table.
fn vibe_usage_ticks() -> [(i32, Value, usize, Option<i32>, Option<f64>, Option<i32>); 8] {
    [
        (1000, json!(null), 1, None, None, None),
        (
            1029,
            json!({"usagePercentage": 4.25, "resetAt": 1200}),
            1,
            None,
            None,
            None,
        ),
        (
            1030,
            json!({"usagePercentage": 4.25, "resetAt": 1200}),
            2,
            Some(1030),
            Some(4.25),
            Some(1200),
        ),
        (
            1199,
            json!({"usagePercentage": 8.0, "resetAt": 1200}),
            2,
            Some(1030),
            Some(4.25),
            Some(1200),
        ),
        (1200, json!(null), 3, None, None, None),
        (
            1230,
            json!({"usagePercentage": 0.0, "resetAt": 2200}),
            4,
            Some(1230),
            Some(0.0),
            Some(2200),
        ),
        (
            1529,
            json!({"usagePercentage": 1.0, "resetAt": 2200}),
            4,
            Some(1230),
            Some(0.0),
            Some(2200),
        ),
        (
            1530,
            json!({"usagePercentage": 1.0, "resetAt": 2200}),
            5,
            Some(1530),
            Some(1.0),
            Some(2200),
        ),
    ]
}
