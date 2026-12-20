//! Tests: credits.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex::*;
use crate::test_support::{
    codex_token_count_event, codex_token_count_event_at, write_codex_auth, write_codex_rollout,
    Sandbox,
};
use serde_json::json;

    #[test]
    pub fn reset_credit_reads_replace_stale_counts_for_each_account() {
        let sandbox = Sandbox::new();
        let one = sandbox.home.join("one");
        let three = sandbox.home.join("three");
        for (home, account) in [(&one, "account-one"), (&three, "account-three")] {
            std::fs::create_dir_all(home).unwrap();
            std::fs::write(
                home.join("auth.json"),
                json!({"tokens": {"account_id": account}}).to_string(),
            )
            .unwrap();
        }
        let first = json!({"id": 1, "home": one, "resets_available": 2, "resets_checked_at": 10.0});
        let third =
            json!({"id": 3, "home": three, "resets_available": 1, "resets_checked_at": 10.0});
        let snapshot = json!({"selected": 3, "instances": [first, third], "resets_available": 1});
        let calls = std::cell::RefCell::new(Vec::new());
        let read = |home: &Path, id: &str| {
            calls
                .borrow_mut()
                .push((home.to_path_buf(), id.to_string()));
            Ok(if home.ends_with("one") { 1 } else { 0 })
        };
        let fresh = refresh_codex_reset_counts(snapshot, &sandbox.home, 1000.0, &read);
        assert_eq!(fresh["instances"][0]["resets_available"], json!(1));
        assert_eq!(fresh["instances"][1]["resets_available"], json!(0));
        assert_eq!(fresh["resets_available"], json!(0));
        assert_eq!(fresh["instances"][0]["resets_checked_at"], json!(1000.0));
        assert_eq!(calls.borrow().len(), 2);
        assert_eq!(calls.borrow()[0].1, "account-one");
        assert_eq!(calls.borrow()[1].1, "account-three");
        let held = refresh_codex_reset_counts(fresh, &sandbox.home, 1030.0, &read);
        assert_eq!(calls.borrow().len(), 2);
        assert_eq!(held["instances"][1]["resets_available"], json!(0));
    }

    #[test]
    pub fn failed_reset_read_hides_stale_allowance_until_retry() {
        let sandbox = Sandbox::new();
        let one = sandbox.home.join("one");
        std::fs::create_dir_all(&one).unwrap();
        std::fs::write(
            one.join("auth.json"),
            json!({"tokens": {"account_id": "account-one"}}).to_string(),
        )
        .unwrap();
        let snapshot = json!({"selected": 1, "instances": [{"id": 1, "home": one, "resets_available": 2, "resets_checked_at": 10.0}]});
        let failed = refresh_codex_reset_counts(snapshot, &sandbox.home, 1000.0, &|_, _| {
            Err("offline".into())
        });
        assert!(failed["instances"][0]["resets_available"].is_null());
        assert!(failed["resets_available"].is_null());
        assert_eq!(failed["instances"][0]["reset_probe_at"], json!(1000.0));
    }

    #[test]
    pub fn windows_whose_reset_already_passed_report_as_reset() {
        // The reboot case: an idle account's newest rollout is older than its
        // own reset moment, so both windows rolled over while the machine was
        // off. The instance must report a reset window, not the pre-reboot
        // percentage with a countdown that already elapsed.
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-before-reboot.jsonl",
            &[codex_token_count_event(57.0, 43.0)],
        );
        // Well past both fixture resets (1783080635 and 1783577400).
        let result = collect_codex(&sandbox.home, Some(1_783_600_000.0));
        let windows = result["windows"].as_array().unwrap();
        for window in windows {
            assert_eq!(window["used_percent"], json!(0.0), "{window}");
            assert!(window["resets_at"].is_null(), "{window}");
        }
    }

    #[test]
    pub fn reads_last_rate_limits_event_of_newest_rollout() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/02",
            "rollout-old.jsonl",
            &[codex_token_count_event(10.0, 5.0)],
        );
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-new.jsonl",
            &[
                codex_token_count_event(20.0, 15.0),
                codex_token_count_event(57.0, 43.0),
            ],
        );
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert!(result.get("error").unwrap().is_null());
        assert_eq!(result["plan"], json!("plus"));
        assert!(result.get("resets_available").is_none());
        let windows = result["windows"].as_array().unwrap();
        assert_eq!(windows[0]["used_percent"], json!(57.0));
        assert_eq!(windows[1]["used_percent"], json!(43.0));
        assert_eq!(
            windows[0],
            json!({"label": "5h", "used_percent": 57.0, "resets_at": 1783080635_i64})
        );
        let observed = result["observed_at"].as_f64().unwrap();
        assert!((observed - 1_783_075_285.0).abs() < 2.0);
    }

    #[test]
    pub fn newest_observation_wins_when_an_old_rollout_was_touched_later() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-recent.jsonl",
            &[codex_token_count_event_at(
                80.0,
                90.0,
                "2026-07-03T10:41:25Z",
                "plus",
            )],
        );
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-touched.jsonl",
            &[codex_token_count_event_at(
                10.0,
                20.0,
                "2026-07-03T09:41:25Z",
                "plus",
            )],
        );
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(result["windows"][0]["used_percent"], json!(80.0));
        assert_eq!(result["windows"][1]["used_percent"], json!(90.0));
    }

    #[test]
    pub fn prefers_the_resumed_session_still_being_written_over_a_newer_named_one() {
        // A `ca1` console started on 07/02 and is still appending; a short
        // session started on 07/03 finished long ago. Name ordering picks the
        // dead one and freezes the account at 0%.
        let sandbox = Sandbox::new();
        let live = write_codex_rollout(
            &sandbox.home,
            "2026/07/02",
            "rollout-2026-07-02T09-00-00-live.jsonl",
            &[codex_token_count_event(100.0, 16.0)],
        );
        let dead = write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-2026-07-03T10-32-59-dead.jsonl",
            &[codex_token_count_event(0.0, 0.0)],
        );
        let base =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_783_000_000);
        std::fs::File::options()
            .write(true)
            .open(&dead)
            .unwrap()
            .set_modified(base)
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(&live)
            .unwrap()
            .set_modified(base + std::time::Duration::from_secs(3_600))
            .unwrap();

        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        let windows = result["windows"].as_array().unwrap();
        assert_eq!(windows[0]["used_percent"], json!(100.0));
        assert_eq!(windows[1]["used_percent"], json!(16.0));
    }

    #[test]
    pub fn team_without_credit_facility_keeps_personal_usage_display() {
        // A team login emits a premium depletion event after the included
        // window runs out, even though it has no credit facility.
        let sandbox = Sandbox::new();
        let events = vec![
            json!({
                "timestamp": "2026-07-03T10:40:00Z",
                "type": "event_msg",
                "payload": {
                    "rate_limits": {
                        "limit_id": "codex",
                        "primary": {"used_percent": 100.0, "window_minutes": 300, "resets_at": 1783085000_i64},
                        "secondary": {"used_percent": 16.0, "window_minutes": 10080, "resets_at": 1783579000_i64},
                        "credits": {"has_credits": false, "unlimited": false, "balance": null},
                        "plan_type": "team",
                        "rate_limit_reached_type": null,
                    }
                },
            }),
            json!({
                "timestamp": "2026-07-03T10:41:00Z",
                "type": "event_msg",
                "payload": {
                    "rate_limits": {
                        "limit_id": "premium",
                        "primary": null,
                        "secondary": null,
                        "credits": {"has_credits": false, "unlimited": false, "balance": null},
                        "plan_type": "team",
                        "rate_limit_reached_type": "workspace_member_credits_depleted",
                    }
                },
            }),
        ];
        write_codex_rollout(&sandbox.home, "2026/07/03", "rollout-a.jsonl", &events);
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        // plan_type now survives even though it arrived on a windowless event.
        assert_eq!(result["plan"], json!("team"));
        assert_eq!(result["credits"]["reached_type"], Value::Null);
        assert_eq!(result["credits"]["blocked"], json!(false));
        assert_eq!(result["windows"][1]["used_percent"], json!(16.0));
        assert_eq!(result["windows"][0]["resets_at"], json!(1783085000_i64));
        assert_eq!(result["credits"]["has_credits"], json!(false));
        assert_eq!(result["windows"][0]["used_percent"], json!(100.0));
    }

    #[test]
    pub fn actual_credit_facility_still_reports_depletion() {
        let limits = json!({
            "credits": {"has_credits": true, "balance": "0"},
            "rate_limit_reached_type": "workspace_member_credits_depleted"
        });
        let state = credit_state(limits.as_object().unwrap(), FIXTURE_NOW).unwrap();
        assert_eq!(state["blocked"], true);
        assert_eq!(state["reached_type"], "workspace_member_credits_depleted");
    }

    #[test]
    pub fn reports_credit_balance_without_a_block_for_an_unblocked_login() {
        let sandbox = Sandbox::new();
        let events = vec![json!({
            "timestamp": "2026-07-03T10:40:00Z",
            "type": "event_msg",
            "payload": {
                "rate_limits": {
                    "limit_id": "codex",
                    "primary": {"used_percent": 12.0, "window_minutes": 300, "resets_at": 1783085000_i64},
                    "credits": {"has_credits": false, "unlimited": false, "balance": "0"},
                    "plan_type": "plus",
                    "rate_limit_reached_type": null,
                }
            },
        })];
        write_codex_rollout(&sandbox.home, "2026/07/03", "rollout-b.jsonl", &events);
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(result["credits"]["balance"], json!("0"));
        assert_eq!(result["credits"]["reached_type"], json!(null));
        assert_eq!(result["credits"]["blocked"], json!(false));
    }

    #[test]
    pub fn credit_block_phrase_names_the_plan_that_ran_out() {
        assert_eq!(
            credit_block_phrase("workspace_member_credits_depleted").as_deref(),
            Some("team credits out")
        );
        assert_eq!(
            credit_block_phrase("user_credits_depleted").as_deref(),
            Some("credits out")
        );
        assert_eq!(credit_block_phrase("usage_limit_reached"), None);
        assert_eq!(credit_block_phrase(""), None);
    }

    #[test]
    pub fn reports_most_depleted_window_when_concurrent_5h_windows_interleave() {
        let sandbox = Sandbox::new();
        let events = vec![
            codex_token_count_event_at(25.0, 4.0, "2026-07-03T10:40:00Z", "plus"),
            json!({
                "timestamp": "2026-07-03T10:45:00Z",
                "type": "event_msg",
                "payload": {
                    "type": "token_count",
                    "info": {"total_token_usage": {"total_tokens": 1}},
                    "rate_limits": {
                        "limit_id": "codex",
                        "primary": {
                            "used_percent": 3.0,
                            "window_minutes": 300,
                            "resets_at": 1783085000_i64,
                        },
                        "secondary": {
                            "used_percent": 1.0,
                            "window_minutes": 10080,
                            "resets_at": 1783579000_i64,
                        },
                        "plan_type": "plus",
                    },
                },
            }),
        ];
        write_codex_rollout(&sandbox.home, "2026/07/03", "rollout-x.jsonl", &events);
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        let by_label: std::collections::HashMap<_, _> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| (w["label"].as_str().unwrap().to_string(), w.clone()))
            .collect();
        assert_eq!(by_label["5h"]["used_percent"], json!(25.0));
        assert_eq!(by_label["week"]["used_percent"], json!(4.0));
    }

    #[test]
    pub fn uses_newest_snapshot_when_reset_epochs_describe_same_window() {
        let sandbox = Sandbox::new();
        let events = vec![
            json!({
                "timestamp": "2026-07-09T23:24:02Z",
                "type": "event_msg",
                "payload": {
                    "rate_limits": {
                        "primary": {"used_percent": 100.0, "resets_at": 1783653454_i64},
                        "secondary": {"used_percent": 16.0, "resets_at": 1784240254_i64},
                        "plan_type": "plus",
                    }
                },
            }),
            json!({
                "timestamp": "2026-07-09T23:24:20Z",
                "type": "event_msg",
                "payload": {
                    "rate_limits": {
                        "primary": {"used_percent": 6.0, "resets_at": 1783653479_i64},
                        "secondary": {"used_percent": 1.0, "resets_at": 1784240279_i64},
                        "plan_type": "plus",
                    }
                },
            }),
        ];
        write_codex_rollout(&sandbox.home, "2026/07/10", "rollout-x.jsonl", &events);
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        let by_label: std::collections::HashMap<_, _> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| (w["label"].as_str().unwrap().to_string(), w.clone()))
            .collect();
        assert_eq!(
            by_label["5h"],
            json!({"label": "5h", "used_percent": 6.0, "resets_at": 1783653479_i64})
        );
        assert_eq!(
            by_label["week"],
            json!({"label": "week", "used_percent": 1.0, "resets_at": 1784240279_i64})
        );
        let observed = result["observed_at"].as_f64().unwrap();
        assert!((observed - 1_783_639_460.0).abs() < 2.0);
    }

    #[test]
    pub fn ignores_exhausted_window_after_its_reset_has_passed() {
        let sandbox = Sandbox::new();
        let events = vec![
            json!({
                "timestamp": "1970-01-01T00:15:00Z",
                "type": "event_msg",
                "payload": {
                    "rate_limits": {
                        "primary": {"used_percent": 100.0, "resets_at": 950},
                        "secondary": {"used_percent": 48.0, "resets_at": 3000},
                        "plan_type": "plus",
                    }
                },
            }),
            json!({
                "timestamp": "1970-01-01T00:16:40Z",
                "type": "event_msg",
                "payload": {
                    "rate_limits": {
                        "primary": {"used_percent": 8.0, "resets_at": 2000},
                        "secondary": {"used_percent": 49.0, "resets_at": 3000},
                        "plan_type": "plus",
                    }
                },
            }),
        ];
        write_codex_rollout(&sandbox.home, "1970/01/01", "rollout-x.jsonl", &events);
        let result = collect_codex(&sandbox.home, Some(1000.0));
        assert_eq!(
            result["windows"],
            json!([
                {"label": "5h", "used_percent": 8.0, "resets_at": 2000},
                {"label": "week", "used_percent": 49.0, "resets_at": 3000},
            ])
        );
    }

    #[test]
    pub fn skips_window_missing_used_percent() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-a.jsonl",
            &[json!({
                "timestamp": "2026-07-03T10:41:25Z",
                "payload": {"rate_limits": {"primary": {"window_minutes": 300, "resets_at": 1}}},
            })],
        );
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(result["error"], json!("no rate_limits events found"));
    }

    #[test]
    pub fn skips_rollouts_without_rate_limits() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-empty.jsonl",
            &[json!({"timestamp": "2026-07-03T10:41:25Z", "payload": {"type": "other"}})],
        );
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-good.jsonl",
            &[codex_token_count_event(11.0, 22.0)],
        );
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(result["windows"][0]["used_percent"], json!(11.0));
    }

    #[test]
    pub fn missing_sessions_dir_reports_error() {
        let sandbox = Sandbox::new();
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert!(result["error"]
            .as_str()
            .unwrap()
            .contains("sessions directory"));
    }

    #[test]
    pub fn malformed_lines_are_ignored() {
        let sandbox = Sandbox::new();
        let day_dir = sandbox
            .home
            .join(".codex")
            .join("sessions")
            .join("2026/07/03");
        std::fs::create_dir_all(&day_dir).unwrap();
        std::fs::write(
            day_dir.join("rollout-a.jsonl"),
            format!(
                "not json\n{}\n",
                serde_json::to_string(&codex_token_count_event(57.0, 43.0)).unwrap()
            ),
        )
        .unwrap();
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(result["windows"][0]["used_percent"], json!(57.0));
    }
