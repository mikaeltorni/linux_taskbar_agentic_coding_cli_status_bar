//! Tests: clis.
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

    #[test]
    pub fn poll_once_publishes_antigravity_quota() {
        // Read account quota through the managed CLI and publish both Gemini windows.
        // Parameters: none.
        // Returns: () after checking the public snapshot.
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new();
        configure(false);
        let path = sandbox.home.join(".local/share/linux_codex_claude_code_setup/antigravity/agy");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"#!/bin/sh
[ "$*" = "usage --json" ] || exit 1
printf '%s\n' '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-5h","remaining_fraction":0.75,"reset_time":"2026-12-09T03:24:06Z"},{"id":"gemini-weekly","remaining_fraction":0.5}]}]}}}'
"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let registry = crate::collectors::codex::tracker_state_dir(&sandbox.home)
            .join(crate::failover_click::REGISTRY_REL);
        fs::create_dir_all(registry.parent().unwrap()).unwrap();
        fs::write(&registry, json!({"sessions": {
            "ag": {"kind":"antigravity","tmux_name":"acc-ag","cli_failover_target":"CX1","cli_failover_on_5h":true}
        }}).to_string()).unwrap();
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        let provider = &status["clis"]["antigravity"];
        assert_eq!(provider["failover_target"], json!("CX1"));
        assert_eq!(provider["failover_on_5h"], true);
        assert_eq!(provider["windows"][0]["used_percent"], json!(25.0));
        assert_eq!(provider["windows"][1]["label"], json!("week"));
        assert_eq!(provider["windows"][1]["used_percent"], json!(50.0));
        println!("()");
    }

    /// Publish the ACC-written free-tier reading and yield the Go segment to it.
    /// Parameters: none.
    /// Returns: () after checking both CLI entries in the status document.
    #[test]
    pub fn poll_once_publishes_opencode_free_and_suppresses_opencode_go_when_free_tier() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let mut config = load_config(None);
        config["clis"]["opencode_go"]["enabled"] = json!(true);
        save_config(&config, None).unwrap();
        let dir = crate::config::state_dir(Some(&sandbox.home));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("opencode_free.json"),
            json!({
                "free_tier": true,
                "checked_at": NOW,
                "window_kind": "daily-24h",
                "requests_cap": 200,
                "requests_used": 150,
                "resets_at": (NOW + 3600.0) as i64,
                "tokens_today": 2_800_000,
                "tokens_yesterday": 1_300_000,
                "tokens_left_estimate": 520_000,
                "models": ["deepseek-v4.1-flash-free"],
                "detail_lines": ["window: 24h daily (free tier), not the 5h rolling Go window"]
            })
            .to_string(),
        )
        .unwrap();
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        let free = &status["clis"]["opencode_free"];
        assert_eq!(free["enabled"], json!(true));
        assert_eq!(free["available"], json!(true));
        assert_eq!(free["free_tier"], json!(true));
        assert_eq!(free["windows"][0]["label"], json!("24h"));
        assert_eq!(free["windows"][0]["used_percent"], json!(75.0));
        assert_eq!(free["windows"][0]["estimated"], json!(true));
        assert_eq!(free["windows"][0]["resets_at"], json!((NOW + 3600.0) as i64));
        assert!(
            free.get("window_kind").is_none(),
            "status must omit window_kind: {free}"
        );
        assert!(
            free.get("detail_lines").is_none(),
            "status must omit detail_lines: {free}"
        );
        for key in [
            "requests_used",
            "requests_cap",
            "tokens_today",
            "tokens_yesterday",
            "tokens_left_estimate",
            "models",
        ] {
            assert!(
                free["windows"][0].get(key).is_none(),
                "status window must omit {key}: {free}"
            );
        }
        assert_eq!(
            status["clis"]["opencode_go"]["available"],
            json!(false)
        );
        assert_eq!(
            status["clis"]["opencode_go"]["superseded_by"],
            json!("opencode_free")
        );
        println!("()");
    }

    /// A paid (non-free) reading must not suppress the subscription Go segment.
    /// Parameters: none.
    /// Returns: () after checking that no supersede marker is published.
    #[test]
    pub fn poll_once_keeps_opencode_go_when_not_free_tier() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let mut config = load_config(None);
        config["clis"]["opencode_go"]["enabled"] = json!(true);
        save_config(&config, None).unwrap();
        let dir = crate::config::state_dir(Some(&sandbox.home));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("opencode_free.json"),
            json!({"free_tier": false, "checked_at": NOW}).to_string(),
        )
        .unwrap();
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        assert_eq!(status["clis"]["opencode_free"]["free_tier"], json!(false));
        assert_eq!(status["clis"]["opencode_free"]["available"], json!(false));
        assert!(status["clis"]["opencode_go"].get("superseded_by").is_none());
        println!("()");
    }

    /// Recover from an unavailable first login read without waiting a full minute.
    /// Parameters: none.
    /// Returns: () after checking the published quota and attempt cadence.
    #[test]
    pub fn poll_once_retries_antigravity_quota_after_startup_failure() {
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new();
        configure(false);
        let binary = sandbox.home.join(".local/share/linux_codex_claude_code_setup/antigravity/agy");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::write(&binary, r#"#!/bin/sh
[ "$*" = "usage --json" ] || exit 2
[ -f "$HOME/quota-ready" ] || exit 1
printf '%s\n' '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-5h","remaining_fraction":0.75}]}]}}}'
"#).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        let hooks = PollHooks::default();
        let first = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks);
        assert_eq!(first["clis"]["antigravity"]["available"], json!(false));
        fs::write(sandbox.home.join("quota-ready"), "").unwrap();
        let waiting = poll_once(Some(&sandbox.home), Some(&first), Some(NOW + 5.0), None, None, &hooks);
        assert_eq!(waiting["clis"]["antigravity"]["attempted_at"], json!(NOW));
        assert_eq!(waiting["clis"]["antigravity"]["available"], json!(false));
        let recovered = poll_once(Some(&sandbox.home), Some(&waiting), Some(NOW + 10.0), None, None, &hooks);
        let quota = &recovered["clis"]["antigravity"];
        assert_eq!(quota["available"], json!(true));
        assert_eq!(quota["windows"][0]["used_percent"], json!(25.0));
        fs::remove_file(sandbox.home.join("quota-ready")).unwrap();
        let cached = poll_once(Some(&sandbox.home), Some(&recovered), Some(NOW + 69.0), None, None, &hooks);
        assert_eq!(cached["clis"]["antigravity"]["attempted_at"], json!(NOW + 10.0));
        assert_eq!(cached["clis"]["antigravity"]["available"], json!(true));
        let refreshed = poll_once(Some(&sandbox.home), Some(&cached), Some(NOW + 70.0), None, None, &hooks);
        assert_eq!(refreshed["clis"]["antigravity"]["attempted_at"], json!(NOW + 70.0));
        assert_eq!(refreshed["clis"]["antigravity"]["available"], json!(false));
        println!("()");
    }

    #[test]
    pub fn poll_once_publishes_vibe_monthly_usage_from_prompt_free_rpc() {
        // Publish the monthly balance through the regular status producer.
        // Parameters: none.
        // Returns: () after the assertions pass.
        println!("parameters=none");
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new();
        configure(false);
        let mut cfg = load_config(None);
        cfg["clis"]["vibe"]["enabled"] = json!(true);
        save_config(&cfg, None).unwrap();
        let path = sandbox.home.join(".local/bin/vibe-app-server");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"#!/usr/bin/env python3
import json, sys
steps = ["initialize", "initialized", "session/start", "account/read"]
for method, line in zip(steps, sys.stdin, strict=True):
    req = json.loads(line)
    assert req["method"] == method, req["method"]
    params = req["params"]
    if method == "initialize":
        # Vibe ignores the stored browser sign-in unless a CLI entrypoint is declared.
        assert params["clientInfo"]["entrypoint"] == "programmatic"
    if method == "session/start":
        assert params["kind"] == "ephemeral" and "firstTurn" not in params
    if method == "account/read":
        assert params["sessionId"] == "ephemeral-id"
    results = {
        "initialize": {},
        "session/start": {"state": {"session": {"id": "ephemeral-id"}}},
        "account/read": {"account": {"budget": {"usagePercentage": 17.5, "resetAt": "2026-12-01T00:00:00Z", "paygEnabled": True}}},
    }
    if "id" in req:
        print(json.dumps({"id": req["id"], "result": results[method]}), flush=True)
"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        let vibe = &status["clis"]["vibe"];
        assert_eq!(vibe["windows"][0]["label"], json!("month"));
        assert_eq!(vibe["windows"][0]["resets_at"], json!(1796083200));
        assert_eq!(vibe["windows"][0]["used_percent"], json!(17.5));
        assert_eq!(vibe["payg_enabled"], json!(true));
        fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
        let missing = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &PollHooks::default());
        assert_eq!(missing["clis"]["vibe"]["windows"], json!([]));
        println!("()");
    }

    #[test]
    pub fn poll_once_writes_cursor_included_pools_from_spending_page() {
        let sandbox = Sandbox::new();
        configure(false);
        write_cursor_credentials(&sandbox.home);
        let mut cfg = load_config(None);
        cfg["clis"]["cursor"]["enabled"] = json!(true);
        cfg["codex_reset_forecast"]["enabled"] = json!(false);
        save_config(&cfg, None).unwrap();
        struct SpendingOpener;
        impl crate::http::HttpOpener for SpendingOpener {
            fn open(&self, request: &crate::http::HttpRequest) -> Result<HttpResponse, HttpError> {
                let body = if request.url.contains("/api/usage-summary") {
                    CURSOR_USAGE_SUMMARY_FIXTURE.as_bytes().to_vec()
                } else if request.url.contains("/api/dashboard/get-sand-usage-status") {
                    CURSOR_SAND_USAGE_FIXTURE.as_bytes().to_vec()
                } else {
                    panic!("unexpected cursor URL {}", request.url);
                };
                Ok(HttpResponse {
                    status: 200,
                    body,
                    headers: std::collections::HashMap::new(),
                })
            }
        }
        let hooks = PollHooks {
            http: Some(Arc::new(SpendingOpener)),
            ..PollHooks::default()
        };
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks);
        let cursor = &status["clis"]["cursor"];
        assert_eq!(cursor["enabled"], json!(true));
        assert_eq!(cursor["windows"][0]["label"], json!("cursor_models"));
        assert_eq!(cursor["windows"][0]["used_percent"], json!(23.1));
        assert_eq!(cursor["windows"][1]["used_percent"], json!(45.0));
        assert_eq!(cursor["windows"][2]["used_percent"], json!(12.0));
        assert_eq!(
            cursor["usage_limit_reset"],
            json!(CURSOR_SPENDING_RESET_EPOCH)
        );
        let blob = cursor.to_string().to_ascii_lowercase();
        assert!(!blob.contains("99.9"), "{blob}");
        assert!(!blob.contains("ondemand"), "{blob}");
    }

    /// Publish account login and freshness independently with each usage reading.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn poll_once_publishes_codex_login_and_freshness_per_account() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_codex_auth(&first);
        let original = write_codex_rollout(&sandbox.home, "2026/07/03", "rollout-a.jsonl", &[codex_token_count_event(57.0, 43.0)]);
        let other = second.join("sessions/2026/07/03/rollout-b.jsonl");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::copy(original, other).unwrap();
        write_instance_registry(&sandbox.home, &[(1, first), (2, second)], 1);
        let hooks = PollHooks { codex_reset_reader: Some(Arc::new(|_, _| Err("test".into()))), ..PollHooks::default() };
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks);
        let rows = status["clis"]["codex"]["instances"].as_array().unwrap();
        assert_eq!(rows[0]["authenticated"], true);
        assert_eq!(rows[0]["available"], true);
        assert_eq!(rows[0]["stale"], false);
        assert_eq!(rows[1]["authenticated"], false);
        assert_eq!(rows[1]["available"], false);
        assert_eq!(rows[1]["stale"], false);
        let later = poll_once(Some(&sandbox.home), Some(&status), Some(NOW + 2000.0), None, None, &hooks);
        assert_eq!(later["clis"]["codex"]["instances"][0]["stale"], true);
        assert_eq!(later["clis"]["codex"]["available"], false);
        println!("None");
    }

    #[test]
    pub fn grok_billing_authoritative_over_live_pane() {
        let billing = json!({
            "source": "grok_logs",
            "observed_at": 10.0,
            "plan": "SuperGrok",
            "windows": [{"label": "week", "used_percent": 88.0, "resets_at": null}],
            "error": null,
        });
        let result = resolve_grok_snapshot(
            &billing,
            Some("Weekly limit left: 45%\n"),
            None,
            None,
            None,
            "auto",
            true,
            20.0,
            1800,
            false,
        );
        assert_eq!(result["windows"][0]["used_percent"], json!(88.0));
        assert_eq!(result["source"], json!("grok_logs"));
    }
