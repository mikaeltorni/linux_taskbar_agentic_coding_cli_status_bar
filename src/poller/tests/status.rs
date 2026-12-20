//! Tests: status.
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

    /// Aggregate enabled collectors, including Grok when explicitly selected.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn aggregates_enabled_clis_and_writes_status() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let mut config = load_config(None);
        config["clis"]["grok"]["enabled"] = json!(true);
        save_config(&config, None).unwrap();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(57.0, 43.0)],
        );
        write_grok_log(&sandbox.home, "grok.log", &[grok_billing_record(88.0)]);
        let status = poll_once(
            Some(&sandbox.home),
            None,
            Some(NOW),
            None,
            None,
            &PollHooks::default(),
        );
        assert_eq!(status["generated_at"], json!(NOW));
        assert_eq!(status["poll_interval_seconds"], json!(5));
        let codex = &status["clis"]["codex"];
        assert_eq!(codex["enabled"], json!(true));
        assert_eq!(status["clis"]["grok"]["available"], json!(true));
        assert_eq!(codex["stale"], json!(false));
        assert_eq!(codex["windows"][0]["used_percent"], json!(57.0));
        assert!(codex.get("resets_available").is_none());
        assert_eq!(
            status["clis"]["grok"]["windows"][0]["used_percent"],
            json!(88.0)
        );
        assert_eq!(status["clis"]["claude_code"]["enabled"], json!(false));
        assert_eq!(status["clis"]["cursor"]["enabled"], json!(false));
        let on_disk: Value =
            serde_json::from_str(&fs::read_to_string(status_path(Some(&sandbox.home))).unwrap())
                .unwrap();
        assert_eq!(
            on_disk["clis"]["codex"]["windows"][0]["used_percent"],
            json!(57.0)
        );
        println!("()");
    }

    #[test]
    pub fn previous_status_survives_daemon_restart() {
        let sandbox = Sandbox::new();
        let target = status_path(Some(&sandbox.home));
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(
            &target,
            json!({
                "generated_at": NOW,
                "poll_interval_seconds": 5,
                "clis": {"codex": {"resets_available": 1}},
            })
            .to_string(),
        )
        .unwrap();
        let previous = load_previous_status(&sandbox.home).unwrap();
        assert_eq!(previous["clis"]["codex"]["resets_available"], json!(1));
    }

    #[test]
    pub fn disabled_cli_is_skipped() {
        let sandbox = Sandbox::new();
        let mut cfg = load_config(None);
        cfg["tmux"]["enabled"] = json!(false);
        cfg["clis"]["codex"]["enabled"] = json!(false);
        save_config(&cfg, None).unwrap();
        let status = poll_once(
            Some(&sandbox.home),
            None,
            Some(NOW),
            None,
            None,
            &PollHooks::default(),
        );
        assert_eq!(status["clis"]["codex"], json!({"enabled": false}));
    }

    #[test]
    pub fn codex_reset_forecast_is_skipped_when_codex_is_disabled() {
        let sandbox = Sandbox::new();
        let mut cfg = load_config(None);
        cfg["tmux"]["enabled"] = json!(false);
        cfg["clis"]["codex"]["enabled"] = json!(false);
        cfg["codex_reset_forecast"]["enabled"] = json!(true);
        save_config(&cfg, None).unwrap();

        struct UnexpectedHttp;
        impl crate::http::HttpOpener for UnexpectedHttp {
            fn open(&self, request: &crate::http::HttpRequest) -> Result<HttpResponse, HttpError> {
                panic!("forecast HTTP must be skipped: {}", request.url);
            }
        }
        let hooks = PollHooks {
            http: Some(Arc::new(UnexpectedHttp)),
            ..PollHooks::default()
        };
        let status = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks);

        assert_eq!(status["codex_reset_forecast"], json!({"enabled": false}));
    }

    #[test]
    pub fn old_usage_pane_cannot_restore_a_redeemed_reset() {
        let snapshot = json!({
            "source": "codex_sessions",
            "observed_at": 99.0,
            "windows": [{"label": "week", "used_percent": 90.0, "resets_at": 200}],
            "resets_available": 0,
            "resets_checked_at": 100.0,
            "reset_probe_at": 100.0
        });
        let merged = merge_cli_pane(
            snapshot,
            "codex",
            "You have 1 usage limit reset available.\nWeekly limit: 10% left\n",
            101.0,
            "tmux",
            1800,
            None,
            101.0,
        );
        assert_eq!(merged["resets_available"], json!(0));
        assert_eq!(merged["resets_checked_at"], json!(100.0));
        assert_eq!(merged["reset_probe_at"], json!(100.0));
    }

    #[test]
    pub fn deadline_is_measured_from_tick_start() {
        assert_eq!(next_tick_delay(0.0, 5, 1.5), 3.5);
        assert_eq!(next_tick_delay(0.0, 5, 5.0), 0.0);
        assert_eq!(next_tick_delay(0.0, 5, 6.0), 0.0);
    }

    #[test]
    pub fn fills_missing_reset_from_first_fallback() {
        let snapshot = json!({
            "windows": [{"label": "week", "used_percent": 10.0, "resets_at": null}],
        });
        let fallback = json!({
            "windows": [{"label": "week", "used_percent": 10.0, "resets_at": 99}],
        });
        let filled = carry_window_resets(snapshot, &[&fallback]);
        assert_eq!(filled["windows"][0]["resets_at"], json!(99));
    }

    #[test]
    pub fn own_reset_wins_and_earlier_fallback_is_preferred() {
        let snapshot = json!({
            "windows": [{"label": "week", "used_percent": 10.0, "resets_at": 1}],
        });
        let fallback = json!({
            "windows": [{"label": "week", "used_percent": 10.0, "resets_at": 99}],
        });
        let filled = carry_window_resets(snapshot.clone(), &[&fallback]);
        assert_eq!(filled["windows"][0]["resets_at"], json!(1));
    }

    #[test]
    pub fn console_plan_waits_for_auth_json() {
        let sandbox = Sandbox::new();
        let first = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-3");
        write_codex_auth(&first);
        fs::create_dir_all(&extra).unwrap();
        write_instance_registry(&sandbox.home, &[(1, first), (3, extra)], 1);
        let plan = codex_console_plan(&sandbox.home);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].window, "codex");
        assert_eq!(plan[0].instance_id, Some(1));
    }

    /// Reject unverified snapshots and accept a real zero-percent usage window.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn availability_requires_valid_current_usage() {
        println!("parameters=none");
        let good = json!({"observed_at": 1000, "windows": [{"used_percent": 0}]});
        assert!(has_verified_usage(&good));
        for patch in [json!({"error":"not signed in"}), json!({"stale":true}), json!({"authenticated":false}), json!({"enabled":false}), json!({"observed_at":null}), json!({"windows":[]}), json!({"windows":[{"used_percent":101}]})] {
            let mut reading = good.clone();
            for (key, value) in patch.as_object().unwrap() { reading[key] = value.clone(); }
            assert!(!has_verified_usage(&reading), "{patch}");
        }
        println!("None");
    }
