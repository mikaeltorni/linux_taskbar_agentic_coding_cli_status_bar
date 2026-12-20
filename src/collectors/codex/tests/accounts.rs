//! Tests: accounts.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex::*;
use crate::test_support::{
    codex_token_count_event, codex_token_count_event_at, write_codex_auth, write_codex_rollout,
    Sandbox,
};
use serde_json::json;

    #[test]
    pub fn missing_registry_collects_only_default_home() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(57.0, 43.0)],
        );
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), None);
        assert!(result.get("instances").is_none());
        assert_eq!(result["selected"], json!(1));
        assert_eq!(result["windows"][0]["used_percent"], json!(57.0));
    }

    #[test]
    pub fn tracker_state_dir_prefers_codex_agent_tracker_state_dir() {
        let sandbox = Sandbox::new();
        let custom = sandbox.home.join("custom-tracker");
        unsafe {
            std::env::set_var("CODEX_AGENT_TRACKER_STATE_DIR", &custom);
        }
        assert_eq!(tracker_state_dir(&sandbox.home), custom);
    }

    #[test]
    pub fn tracker_state_dir_falls_back_to_agent_command_center_state_dir() {
        let sandbox = Sandbox::new();
        let custom = sandbox.home.join("acc-state");
        unsafe {
            std::env::set_var("AGENT_COMMAND_CENTER_STATE_DIR", &custom);
        }
        assert_eq!(tracker_state_dir(&sandbox.home), custom);
    }

    #[test]
    pub fn two_registered_homes_are_collected_independently() {
        let sandbox = Sandbox::new();
        let primary = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-2");
        write_rollout_at(
            &primary,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(57.0, 43.0)],
        );
        write_rollout_at(
            &extra,
            "2026/07/03",
            "rollout-b.jsonl",
            &[json!({
                "timestamp": "2026-07-03T10:41:25.148Z",
                "payload": {
                    "rate_limits": {
                        "primary": {
                            "used_percent": 12.0,
                            "window_minutes": 43200,
                            "resets_at": 1784998206_i64,
                        },
                        "plan_type": "free",
                    }
                }
            })],
        );
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": primary.to_string_lossy(), "label": "", "builtin": true},
                {"id": 2, "home": extra.to_string_lossy(), "label": "trial", "builtin": false},
            ]),
            2,
        );
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), None);
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
        assert_eq!(result["windows"][0]["label"], json!("month"));
        assert_eq!(result["plan"], json!("free"));
        assert_eq!(result["selected"], json!(2));
        let instances = result["instances"].as_array().unwrap();
        assert_eq!(instances.len(), 2);
        assert_eq!(instances[0]["id"], json!(1));
        assert_eq!(instances[0]["selected"], json!(false));
        assert_eq!(instances[0]["windows"][0]["used_percent"], json!(57.0));
        assert_eq!(instances[1]["id"], json!(2));
        assert_eq!(instances[1]["selected"], json!(true));
        assert_eq!(instances[1]["label"], json!("trial"));
        assert_eq!(instances[1]["plan"], json!("free"));
        assert_eq!(instances[1]["windows"][0]["label"], json!("month"));
        assert_eq!(instances[1]["windows"][0]["used_percent"], json!(12.0));
        assert_eq!(selected_codex_home(&sandbox.home), extra);
    }

    #[test]
    pub fn shared_rollout_cannot_replace_an_accounts_own_limits() {
        let sandbox = Sandbox::new();
        let first = sandbox.home.join(".codex");
        let third = sandbox.home.join(".codex-account-3");
        write_rollout_at(
            &first,
            "2026/07/03",
            "rollout-first.jsonl",
            &[codex_token_count_event(70.0, 80.0)],
        );
        let shared = write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-shared.jsonl",
            &[codex_token_count_event(3.0, 96.0)],
        );
        let target = third.join("sessions/2026/07/03/rollout-shared.jsonl");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::hard_link(shared, target).unwrap();
        write_rollout_at(
            &third,
            "2026/07/03",
            "rollout-third.jsonl",
            &[codex_token_count_event(4.0, 95.0)],
        );
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": first.to_string_lossy()},
                {"id": 3, "home": third.to_string_lossy()}
            ]),
            3,
        );
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), None);
        assert_eq!(
            result["instances"][0]["windows"][0]["used_percent"],
            json!(70.0)
        );
        assert_eq!(
            result["instances"][1]["windows"][0]["used_percent"],
            json!(4.0)
        );
    }

    #[test]
    pub fn newer_console_weekly_reset_is_kept_for_its_own_account() {
        let sandbox = Sandbox::new();
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_rollout_at(
            &first,
            "2026/07/03",
            "rollout-first.jsonl",
            &[codex_token_count_event(1.0, 2.0)],
        );
        write_rollout_at(
            &second,
            "2026/07/03",
            "rollout-second.jsonl",
            &[codex_token_count_event(3.0, 12.0)],
        );
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": first.to_string_lossy()},
                {"id": 2, "home": second.to_string_lossy()}
            ]),
            1,
        );
        let previous = json!({"instances": [
            {"id": 1, "observed_at": FIXTURE_NOW + 20.0, "source": "codex_pane", "windows": [{"label": "week", "used_percent": 50.0, "resets_at": 1783577400_i64}]},
            {"id": 2, "observed_at": FIXTURE_NOW + 20.0, "source": "codex_pane", "windows": [{"label": "week", "used_percent": 100.0, "resets_at": 1783577400_i64}]}
        ]});
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), Some(&previous));
        assert_eq!(
            result["instances"][0]["windows"][0]["used_percent"],
            json!(50.0)
        );
        assert_eq!(
            result["instances"][1]["windows"][0]["used_percent"],
            json!(100.0)
        );
        assert_eq!(
            result["instances"][1]["windows"][0]["resets_at"],
            json!(1783577400_i64)
        );
    }

    #[test]
    pub fn extra_instance_keeps_its_own_carried_reading() {
        let sandbox = Sandbox::new();
        let primary = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-2");
        write_rollout_at(
            &primary,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(10.0, 5.0)],
        );
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": primary.to_string_lossy(), "label": ""},
                {"id": 2, "home": extra.to_string_lossy(), "label": "trial"},
            ]),
            1,
        );
        let last = json!({
            "instances": [
                {"id": 1, "windows": [{"label": "5h", "used_percent": 1.0}]},
                {
                    "id": 2,
                    "plan": "free",
                    "windows": [{"label": "month", "used_percent": 33.0, "resets_at": 1}],
                    "observed_at": 99.0,
                },
            ]
        });
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), Some(&last));
        assert_eq!(
            result["instances"][1]["windows"][0]["used_percent"],
            json!(33.0)
        );
        assert_eq!(result["instances"][1]["plan"], json!("free"));
        assert_eq!(
            result["instances"][0]["windows"][0]["used_percent"],
            json!(10.0)
        );
    }

    #[test]
    pub fn each_instance_keeps_its_own_reset_count_when_rollouts_have_windows() {
        let sandbox = Sandbox::new();
        let primary = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-2");
        write_rollout_at(
            &primary,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(10.0, 5.0)],
        );
        write_rollout_at(
            &extra,
            "2026/07/03",
            "rollout-b.jsonl",
            &[codex_token_count_event(20.0, 8.0)],
        );
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": primary.to_string_lossy(), "label": ""},
                {"id": 2, "home": extra.to_string_lossy(), "label": "main"},
            ]),
            1,
        );
        let last = json!({
            "instances": [
                {
                    "id": 1,
                    "resets_available": 2,
                    "resets_checked_at": 50.0,
                    "windows": [{"label": "5h", "used_percent": 10.0}]
                },
                {
                    "id": 2,
                    "resets_available": 1,
                    "resets_checked_at": 50.0,
                    "windows": [{"label": "5h", "used_percent": 20.0}]
                },
            ]
        });
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), Some(&last));
        assert_eq!(result["instances"][0]["resets_available"], json!(2));
        assert_eq!(result["instances"][1]["resets_available"], json!(1));
        assert_eq!(result["resets_available"], json!(2));
    }

    #[test]
    pub fn transiently_missing_registry_keeps_every_previous_instance() {
        let sandbox = Sandbox::new();
        let primary = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-2");
        let third = sandbox.home.join(".codex-account-3");
        write_rollout_at(
            &primary,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(10.0, 5.0)],
        );
        write_rollout_at(
            &extra,
            "2026/07/03",
            "rollout-b.jsonl",
            &[codex_token_count_event(20.0, 15.0)],
        );
        write_rollout_at(
            &third,
            "2026/07/03",
            "rollout-c.jsonl",
            &[codex_token_count_event(30.0, 25.0)],
        );
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": primary.to_string_lossy(), "label": ""},
                {"id": 2, "home": extra.to_string_lossy(), "label": "trial"},
                {"id": 3, "home": third.to_string_lossy(), "label": "spare"},
            ]),
            3,
        );
        let previous = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), None);
        std::fs::remove_file(tracker_state_dir(&sandbox.home).join(CODEX_INSTANCES_FILE)).unwrap();

        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), Some(&previous));

        assert_eq!(result["selected"], json!(3));
        assert_eq!(result["instances"].as_array().unwrap().len(), 3);
        assert_eq!(result["instances"][0]["id"], json!(1));
        assert_eq!(result["instances"][1]["id"], json!(2));
        assert_eq!(result["instances"][2]["id"], json!(3));
    }

    #[test]
    pub fn authentication_is_the_auth_json_file() {
        let sandbox = Sandbox::new();
        let home = sandbox.home.join(".codex-account-3");
        assert!(!codex_home_authenticated(&home));
        write_codex_auth(&home);
        assert!(codex_home_authenticated(&home));
    }
