//! Tests: codex_counts.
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

    /// Publish and retain independent read-only timer metadata through the public poller.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_publishes_account_scoped_timer_metadata() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_instance_registry(&sandbox.home, &[(1, first.clone()), (2, second.clone())], 2);
        for (home, account) in [(&first, "account-one"), (&second, "account-two")] {
            fs::create_dir_all(home).unwrap();
            fs::write(home.join("auth.json"), json!({"tokens":{"account_id":account}}).to_string()).unwrap();
        }
        let hooks = PollHooks {
            codex_metadata_reader: Some(Arc::new(|_, account| {
                Ok(json!({"resets_available": 1, "timer_windows": [
                    {"label":"5h", "used_percent": if account == "account-one" {0} else {12}, "resets_at": if account == "account-one" {Value::Null} else {json!(NOW + 1000.0)}}
                ]}))
            })),
            ..PollHooks::default()
        };
        let first_poll = poll_once(Some(&sandbox.home), None, Some(NOW), None, None, &hooks);
        assert_eq!(first_poll["clis"]["codex"]["instances"][0]["timer_windows"][0]["resets_at"], Value::Null);
        assert_eq!(first_poll["clis"]["codex"]["instances"][1]["timer_windows"][0]["used_percent"], json!(12));
        assert_eq!(first_poll["clis"]["codex"]["instances"][0]["windows"][0]["used_percent"], json!(0));
        assert!(first_poll["clis"]["codex"]["instances"][0]["error"].is_null());
        assert_eq!(first_poll["clis"]["codex"]["timer_observed_at"], json!(NOW));
        let next = poll_once(Some(&sandbox.home), Some(&first_poll), Some(NOW + 10.0), None, None, &hooks);
        assert_eq!(next["clis"]["codex"]["instances"][0]["timer_windows"], first_poll["clis"]["codex"]["instances"][0]["timer_windows"]);
        assert_eq!(next["clis"]["codex"]["instances"][0]["timer_observed_at"], json!(NOW));
        println!("None");
    }

    /// Read Codex at expiry, confirm the new full window once, then resume normal polling.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_confirms_rollover_without_waiting_a_minute() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let home = sandbox.home.join(".codex");
        write_instance_registry(&sandbox.home, &[(1, home.clone())], 1);
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("auth.json"), r#"{"tokens":{"account_id":"one"}}"#).unwrap();
        for (label, duration) in [("5h", 18_000.0), ("week", 604_800.0)] {
            let mut previous = None;
            for (offset, expected, used, reset) in [
                (0.0, 0.0, 7, NOW + 10.0),
                (5.0, 0.0, 7, NOW + 10.0),
                (10.0, 10.0, 0, NOW + duration + 10.0),
                (12.0, 10.0, 0, NOW + duration + 10.0),
                (15.0, 15.0, 0, NOW + duration + 15.0),
                (20.0, 15.0, 0, NOW + duration + 15.0),
                (75.0, 75.0, 1, NOW + duration + 15.0),
            ] {
                let hooks = PollHooks {
                    codex_metadata_reader: Some(Arc::new(move |_, _| Ok(json!({
                        "resets_available": 0,
                        "timer_windows": [{"label":label, "used_percent": used, "resets_at": reset}]
                    })))),
                    ..PollHooks::default()
                };
                let next = poll_once(Some(&sandbox.home), previous.as_ref(), Some(NOW + offset), None, None, &hooks);
                let row = &next["clis"]["codex"]["instances"][0];
                assert_eq!(row["timer_observed_at"], json!(NOW + expected), "{label} at {offset}s");
                assert_eq!(row["timer_windows"][0]["resets_at"], json!(reset), "{label} at {offset}s");
                previous = Some(next);
            }
        }
        println!("None");
    }

    /// Keep metadata usage stable between polls despite an older pane capture.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn public_poll_retains_metadata_usage_between_refreshes() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        configure(false);
        let home = sandbox.home.join(".codex");
        write_instance_registry(&sandbox.home, &[(1, home.clone())], 1);
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("auth.json"), json!({"tokens":{"account_id":"one"}}).to_string()).unwrap();
        let previous = json!({"clis":{"codex":{"selected":1,"instances":[{
            "id":1,"home":home,"observed_at":NOW-10.0,"source":"tmux_pane",
            "windows":[{"label":"5h","used_percent":0,"resets_at":NOW+18000.0}],
            "timer_home":home,"timer_observed_at":NOW,"reset_probe_at":NOW,
            "timer_windows":[{"label":"5h","used_percent":2,"resets_at":NOW+18000.0}]
        }]}}});
        let next = poll_once(Some(&sandbox.home), Some(&previous), Some(NOW+5.0), None, None, &PollHooks::default());
        assert_eq!(next["clis"]["codex"]["instances"][0]["windows"][0]["used_percent"],json!(2));
        assert_eq!(next["clis"]["codex"]["instances"][0]["observed_at"],json!(NOW));
        println!("None");
    }

    #[test]
    pub fn public_poll_replaces_redeemed_counts_for_both_codex_accounts() {
        let sandbox = Sandbox::new();
        configure(false);
        let first = sandbox.home.join(".codex");
        let third = sandbox.home.join(".codex-account-3");
        write_instance_registry(&sandbox.home, &[(1, first.clone()), (3, third.clone())], 3);
        for (home, account) in [(&first, "account-one"), (&third, "account-three")] {
            fs::create_dir_all(home).unwrap();
            fs::write(
                home.join("auth.json"),
                json!({"tokens": {"account_id": account}}).to_string(),
            )
            .unwrap();
        }
        let previous = json!({"clis": {"codex": {
            "selected": 3,
            "instances": [
                {"id": 1, "home": first, "resets_available": 2, "resets_checked_at": 10.0},
                {"id": 3, "home": third, "resets_available": 1, "resets_checked_at": 10.0}
            ]
        }}});
        let hooks = PollHooks {
            codex_reset_reader: Some(Arc::new(|_, account| {
                Ok(if account == "account-one" { 1 } else { 0 })
            })),
            ..PollHooks::default()
        };
        let status = poll_once(
            Some(&sandbox.home),
            Some(&previous),
            Some(NOW),
            None,
            None,
            &hooks,
        );
        let codex = &status["clis"]["codex"];
        assert_eq!(codex["instances"][0]["resets_available"], json!(1));
        assert_eq!(codex["instances"][1]["resets_available"], json!(0));
        assert_eq!(codex["resets_available"], json!(0));
        let on_disk = load_previous_status(&sandbox.home).unwrap();
        assert_eq!(
            on_disk["clis"]["codex"]["instances"][1]["resets_available"],
            json!(0)
        );
    }

    #[test]
    pub fn both_codex_logins_report_their_own_5h_limit_after_a_reboot() {
        // After a reboot no rollout is newer than boot, so the only source of
        // a 5h limit is each account's own console capture. Both must land.
        let sandbox = Sandbox::new();
        configure(true);
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_instance_registry(&sandbox.home, &[(1, first.clone()), (2, second.clone())], 1);
        save_pane_capture(
            &sandbox.home,
            "codex",
            concat!(
                "\u{2502}  5h limit:      [\u{2588}\u{2588}\u{2591}\u{2591}] 40% left (resets 17:05) \u{2502}\n",
                "\u{2502}  Weekly limit:  [\u{2588}\u{2591}\u{2591}\u{2591}] 90% left               \u{2502}\n",
            ),
        );
        save_pane_capture(
            &sandbox.home,
            "codex-2",
            concat!(
                "\u{2502}  5h limit:      [\u{2588}\u{2591}\u{2591}\u{2591}] 75% left (resets 18:20) \u{2502}\n",
                "\u{2502}  Weekly limit:  [\u{2588}\u{2591}\u{2591}\u{2591}] 95% left               \u{2502}\n",
            ),
        );
        let hooks = PollHooks {
            tmux: Some(Arc::new(PerWindowTmux {
                homes: std::collections::HashMap::from([
                    ("codex".to_string(), first.display().to_string()),
                    ("codex-2".to_string(), second.display().to_string()),
                ]),
            })),
            tmux_available: Some(true),
            ..PollHooks::default()
        };
        let never_refresh = |_: &str, _: &str, _: &str| false;
        let status = poll_once(
            Some(&sandbox.home),
            None,
            Some(NOW),
            Some(&never_refresh),
            None,
            &hooks,
        );
        let instances = status["clis"]["codex"]["instances"].as_array().unwrap();
        assert_eq!(instances.len(), 2);
        // 100 - "left" percentage, per account, from that account's console.
        assert_eq!(instances[0]["windows"][0]["used_percent"], json!(60.0));
        assert_eq!(instances[1]["windows"][0]["used_percent"], json!(25.0));
        assert_eq!(
            instances[0]["windows"][0]["used_percent"],
            status["clis"]["codex"]["windows"][0]["used_percent"],
            "the selected account is mirrored at the top level"
        );
    }

    #[test]
    pub fn leftover_failed_status_send_does_not_hide_a_headless_weekly_reset() {
        let snapshot = json!({
            "selected": 2,
            "plan": "plus",
            "observed_at": 90.0,
            "windows": [
                {"label": "5h", "used_percent": 16.0},
                {"label": "week", "used_percent": 3.0}
            ],
            "instances": [
                {
                    "id": 1,
                    "home": "/home/u/.codex",
                    "plan": "team",
                    "windows": [
                        {"label": "5h", "used_percent": 0.0},
                        {"label": "week", "used_percent": 95.0}
                    ]
                },
                {
                    "id": 2,
                    "home": "/home/u/.codex-account-2",
                    "plan": "plus",
                    "observed_at": 90.0,
                    "windows": [
                        {"label": "5h", "used_percent": 16.0},
                        {"label": "week", "used_percent": 3.0}
                    ]
                },
            ]
        });
        let pane = concat!(
            "You have 1 usage limit reset available.\n",
            "│  5h limit:             [████████████████████] 100% left (resets 05:11) │\n",
            "│  Weekly limit:         [░░░░░░░░░░░░░░░░░░░░] 0% left                  │\n",
            "• Unrecognized command '/usagestatus'. Type \"/\" for a list of supported commands.\n",
            "› /usagestatus\n",
        );
        let applied = apply_codex_live_pane(
            snapshot,
            pane,
            200.0,
            "auto",
            1800,
            None,
            200.0,
            Some("/home/u/.codex-account-2"),
        );
        assert_eq!(
            applied["instances"][1]["windows"][0]["used_percent"],
            json!(16.0)
        );
        assert_eq!(
            applied["instances"][1]["windows"][1]["used_percent"],
            json!(3.0)
        );
        assert_eq!(applied["windows"][1]["used_percent"], json!(3.0));
    }

    #[test]
    pub fn heatmap_status_capture_keeps_each_instance_reset_count() {
        let snapshot = json!({
            "selected": 1,
            "plan": "team",
            "observed_at": 50.0,
            "windows": [
                {"label": "5h", "used_percent": 0.0},
                {"label": "week", "used_percent": 38.0}
            ],
            "instances": [
                {
                    "id": 1,
                    "home": "/home/u/.codex",
                    "plan": "team",
                    "resets_available": 2,
                    "resets_checked_at": 40.0,
                    "windows": [
                        {"label": "5h", "used_percent": 0.0},
                        {"label": "week", "used_percent": 38.0}
                    ]
                },
                {
                    "id": 2,
                    "home": "/home/u/.codex-account-2",
                    "plan": "team",
                    "resets_available": 1,
                    "resets_checked_at": 40.0,
                    "windows": [
                        {"label": "5h", "used_percent": 10.0},
                        {"label": "week", "used_percent": 4.0}
                    ]
                },
            ]
        });
        let team = apply_codex_live_pane(
            snapshot,
            heatmap_status_pane(),
            80.0,
            "auto",
            1800,
            None,
            80.0,
            Some("/home/u/.codex"),
        );
        assert_eq!(team["instances"][0]["resets_available"], json!(2));
        assert_eq!(team["instances"][1]["resets_available"], json!(1));
        let personal = apply_codex_live_pane(
            team,
            heatmap_status_pane(),
            81.0,
            "auto",
            1800,
            None,
            81.0,
            Some("/home/u/.codex-account-2"),
        );
        assert_eq!(personal["instances"][0]["resets_available"], json!(2));
        assert_eq!(personal["instances"][1]["resets_available"], json!(1));
    }

    #[test]
    pub fn usage_menu_then_status_sets_independent_team_and_personal_reset_counts() {
        let snapshot = json!({
            "selected": 1,
            "plan": "team",
            "observed_at": 50.0,
            "windows": [{"label": "5h", "used_percent": 1.0}],
            "instances": [
                {
                    "id": 1,
                    "home": "/home/u/.codex",
                    "plan": "team",
                    "windows": [{"label": "5h", "used_percent": 1.0}]
                },
                {
                    "id": 2,
                    "home": "/home/u/.codex-account-2",
                    "plan": "team",
                    "windows": [{"label": "5h", "used_percent": 10.0}]
                },
            ]
        });
        let team_pane = concat!(
            "Usage\n› 1. Show usage\n  2. Redeem usage limit reset\n",
            "You have 2 usage limit resets available.\n",
            "5h limit: 99% left (resets 20:12)\n",
            "Weekly limit: 9% left\n",
        );
        let personal_pane = concat!(
            "You have 1 usage limit reset available.\n",
            "5h limit: 90% left (resets 14:30)\n",
            "Weekly limit: 80% left\n",
        );
        let after_team = apply_codex_live_pane(
            snapshot,
            team_pane,
            80.0,
            "tmux",
            1800,
            None,
            80.0,
            Some("/home/u/.codex"),
        );
        let after_both = apply_codex_live_pane(
            after_team,
            personal_pane,
            81.0,
            "tmux",
            1800,
            None,
            81.0,
            Some("/home/u/.codex-account-2"),
        );
        assert_eq!(after_both["instances"][0]["resets_available"], json!(2));
        assert_eq!(after_both["instances"][1]["resets_available"], json!(1));
        assert_eq!(after_both["resets_available"], json!(2));
        let after_redemption = apply_codex_live_pane(
            after_both,
            "Usage\nRedeem usage limit reset  No usage limit resets available.\n5h limit: 99% left\nWeekly limit: 99% left\n",
            82.0,
            "tmux",
            1800,
            None,
            82.0,
            Some("/home/u/.codex-account-2"),
        );
        assert_eq!(
            after_redemption["instances"][0]["resets_available"],
            json!(2)
        );
        assert_eq!(
            after_redemption["instances"][1]["resets_available"],
            json!(0)
        );
        assert_eq!(after_redemption["resets_available"], json!(2));
    }

    #[test]
    pub fn poll_once_keeps_team_and_personal_reset_counts_after_heatmap_tick() {
        let sandbox = Sandbox::new();
        configure(true);
        let first = sandbox.home.join(".codex");
        let second = sandbox.home.join(".codex-account-2");
        write_instance_registry(&sandbox.home, &[(1, first.clone()), (2, second.clone())], 1);
        save_pane_capture(
            &sandbox.home,
            "codex",
            concat!(
                "Usage\n› 1. Show usage\n",
                "You have 2 usage limit resets available.\n",
                "│  5h limit:      [█░░░░░░░░░░░░░░░░░░░] 90% left (resets 17:05) │\n",
                "│  Weekly limit:  [█░░░░░░░░░░░░░░░░░░░] 95% left               │\n",
            ),
        );
        save_pane_capture(
            &sandbox.home,
            "codex-2",
            concat!(
                "You have 1 usage limit reset available.\n",
                "│  5h limit:      [██░░░░░░░░░░░░░░░░░░] 80% left (resets 18:20) │\n",
                "│  Weekly limit:  [█░░░░░░░░░░░░░░░░░░░] 90% left               │\n",
            ),
        );
        let hooks = PollHooks {
            tmux: Some(Arc::new(PerWindowTmux {
                homes: std::collections::HashMap::from([
                    ("codex".to_string(), first.display().to_string()),
                    ("codex-2".to_string(), second.display().to_string()),
                ]),
            })),
            tmux_available: Some(true),
            ..PollHooks::default()
        };
        let never_refresh = |_: &str, _: &str, _: &str| false;
        let first_tick = poll_once(
            Some(&sandbox.home),
            None,
            Some(NOW),
            Some(&never_refresh),
            None,
            &hooks,
        );
        let instances = first_tick["clis"]["codex"]["instances"].as_array().unwrap();
        assert_eq!(instances[0]["resets_available"], json!(2));
        assert_eq!(instances[1]["resets_available"], json!(1));
        save_pane_capture(&sandbox.home, "codex", heatmap_status_pane());
        save_pane_capture(&sandbox.home, "codex-2", heatmap_status_pane());
        let second_tick = poll_once(
            Some(&sandbox.home),
            Some(&first_tick),
            Some(NOW + 5.0),
            Some(&never_refresh),
            None,
            &hooks,
        );
        let instances = second_tick["clis"]["codex"]["instances"]
            .as_array()
            .unwrap();
        assert_eq!(instances[0]["resets_available"], json!(2));
        assert_eq!(instances[1]["resets_available"], json!(1));
        assert_eq!(second_tick["clis"]["codex"]["resets_available"], json!(2));
    }
