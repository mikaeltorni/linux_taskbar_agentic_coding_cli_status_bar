//! Tests: codex_pane.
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
    pub fn pane_status_does_not_copy_onto_the_other_codex_account() {
        // Reproduces the 13:47 glitch: the debug console /status is the
        // primary team account (0% / 43% left) while ca2 / CX2 is plus.
        let snapshot = json!({
            "selected": 2,
            "windows": [
                {"label": "5h", "used_percent": 29.0},
                {"label": "week", "used_percent": 4.0}
            ],
            "plan": "plus",
            "observed_at": 50.0,
            "instances": [
                {
                    "id": 1,
                    "plan": "team",
                    "windows": [
                        {"label": "5h", "used_percent": 100.0},
                        {"label": "week", "used_percent": 57.0}
                    ]
                },
                {
                    "id": 2,
                    "plan": "plus",
                    "windows": [
                        {"label": "5h", "used_percent": 29.0},
                        {"label": "week", "used_percent": 4.0}
                    ]
                },
            ]
        });
        let pane = concat!(
            "│  5h limit:             [░░░░░░░░░░░░░░░░░░░░] 0% left (resets 17:05) │\n",
            "│  Weekly limit:         [█████████░░░░░░░░░░░] 43% left               │\n",
        );
        let applied = apply_codex_live_pane(snapshot, pane, 80.0, "auto", 1800, None, 80.0, None);
        assert_eq!(applied["selected"], json!(2));
        assert_eq!(applied["plan"], json!("plus"));
        assert_eq!(applied["windows"][0]["used_percent"], json!(29.0));
        assert_eq!(applied["windows"][1]["used_percent"], json!(4.0));
        assert_eq!(
            applied["instances"][0]["windows"][0]["used_percent"],
            json!(100.0)
        );
        assert_eq!(
            applied["instances"][0]["windows"][1]["used_percent"],
            json!(57.0)
        );
        assert_eq!(
            applied["instances"][1]["windows"][0]["used_percent"],
            json!(29.0)
        );
        assert_eq!(applied["instances"][1]["plan"], json!("plus"));
    }

    #[test]
    pub fn pane_status_updates_selected_account_when_console_follows_its_home() {
        // Hitting 0 remaining jumps used-percent by more than the 15-point
        // identity window. The console process CODEX_HOME is the selected
        // login, so /status must still replace the stale 6-85 reading.
        let snapshot = json!({
            "selected": 2,
            "windows": [
                {"label": "5h", "used_percent": 94.0},
                {"label": "week", "used_percent": 15.0}
            ],
            "plan": "plus",
            "observed_at": 50.0,
            "instances": [
                {
                    "id": 1,
                    "home": "/home/u/.codex",
                    "plan": "team",
                    "windows": [
                        {"label": "5h", "used_percent": 100.0},
                        {"label": "week", "used_percent": 57.0}
                    ]
                },
                {
                    "id": 2,
                    "home": "/home/u/.codex-account-2",
                    "plan": "plus",
                    "windows": [
                        {"label": "5h", "used_percent": 94.0},
                        {"label": "week", "used_percent": 15.0}
                    ]
                },
            ]
        });
        let pane = concat!(
            "│  5h limit:             [░░░░░░░░░░░░░░░░░░░░] 0% left (resets 18:34) │\n",
            "│  Weekly limit:         [█████████████████░░░] 86% left               │\n",
        );
        let applied = apply_codex_live_pane(
            snapshot,
            pane,
            80.0,
            "auto",
            1800,
            None,
            80.0,
            Some("/home/u/.codex-account-2"),
        );
        assert_eq!(applied["windows"][0]["used_percent"], json!(100.0));
        assert_eq!(applied["windows"][1]["used_percent"], json!(14.0));
        assert_eq!(
            applied["instances"][1]["windows"][0]["used_percent"],
            json!(100.0)
        );
        assert_eq!(
            applied["instances"][0]["windows"][0]["used_percent"],
            json!(100.0)
        );
    }

    #[test]
    pub fn console_home_owns_the_pane_when_both_accounts_sit_at_the_same_usage() {
        // Two exhausted logins read identically, so usage matching cannot tell
        // them apart. The console CODEX_HOME can, and must.
        let snapshot = json!({
            "selected": 1,
            "windows": [
                {"label": "5h", "used_percent": 100.0},
                {"label": "week", "used_percent": 16.0}
            ],
            "plan": "team",
            "observed_at": 50.0,
            "instances": [
                {
                    "id": 1,
                    "home": "/home/u/.codex",
                    "plan": "team",
                    "windows": [
                        {"label": "5h", "used_percent": 100.0},
                        {"label": "week", "used_percent": 16.0}
                    ]
                },
                {
                    "id": 2,
                    "home": "/home/u/.codex-account-2",
                    "plan": "plus",
                    "windows": [
                        {"label": "5h", "used_percent": 100.0},
                        {"label": "week", "used_percent": 16.0}
                    ]
                },
            ]
        });
        let pane = concat!(
            "│  5h limit:             [████████████████████] 70% left (resets 17:05) │\n",
            "│  Weekly limit:         [████████████████████] 90% left               │\n",
        );
        let applied = apply_codex_live_pane(
            snapshot,
            pane,
            80.0,
            "auto",
            1800,
            None,
            80.0,
            Some("/home/u/.codex-account-2"),
        );
        // Instance 2 took the fresh console reading; instance 1 kept its own.
        assert_eq!(
            applied["instances"][1]["windows"][0]["used_percent"],
            json!(30.0)
        );
        assert_eq!(
            applied["instances"][0]["windows"][0]["used_percent"],
            json!(100.0)
        );
        // Selected is still 1, so the compact bar keeps showing account 1.
        assert_eq!(applied["windows"][0]["used_percent"], json!(100.0));
    }

    #[test]
    pub fn selection_change_does_not_carry_the_previous_account_forward() {
        let fresh = json!({
            "selected": 2,
            "observed_at": 100.0,
            "windows": [{"label": "5h", "used_percent": 3.0}],
            "instances": [{"id": 2, "home": "/home/u/.codex-account-2"}],
        });
        let previous = json!({
            "selected": 1,
            "observed_at": 900.0,
            "windows": [{"label": "5h", "used_percent": 100.0}],
        });
        assert!(codex_same_account_last("codex", &fresh, Some(&previous)).is_none());

        let same_account = json!({
            "selected": 2,
            "observed_at": 900.0,
            "windows": [{"label": "5h", "used_percent": 100.0}],
        });
        assert!(codex_same_account_last("codex", &fresh, Some(&same_account)).is_some());
        assert!(codex_same_account_last("claude_code", &fresh, Some(&previous)).is_some());
    }

    /// Verify a live account plan replaces only its own stale rollout plan.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn current_codex_status_plan_replaces_stale_rollout_plan_for_its_account() {
        print!("parameters=none");
        let snapshot = json!({
            "selected": 2,
            "instances": [
                {"id": 1, "home": "/a", "plan": "team", "windows": [{"label": "5h", "used_percent": 28.0}]},
                {"id": 2, "home": "/b", "plan": "plus", "windows": [{"label": "week", "used_percent": 1.0}]},
                {"id": 3, "home": "/c", "plan": "plus", "observed_at": 50.0, "windows": [{"label": "month", "used_percent": 96.0}]}
            ]
        });
        let pane = "Account: Free\nMonthly limit: 4% left (resets 21 Nov)\n";
        let result =
            apply_codex_live_pane(snapshot, pane, 80.0, "auto", 1800, None, 80.0, Some("/c"));
        assert_eq!(result["instances"][0]["plan"], "team");
        assert_eq!(result["instances"][1]["plan"], "plus");
        assert_eq!(result["instances"][2]["plan"], "free");
        assert_eq!(result["instances"][2]["windows"][0]["used_percent"], 96.0);
        print!("None");
    }

    #[test]
    pub fn pane_status_updates_the_account_it_matches() {
        let snapshot = json!({
            "selected": 2,
            "windows": [
                {"label": "5h", "used_percent": 29.0},
                {"label": "week", "used_percent": 4.0}
            ],
            "plan": "plus",
            "observed_at": 50.0,
            "instances": [
                {
                    "id": 1,
                    "plan": "team",
                    "windows": [
                        {"label": "5h", "used_percent": 100.0},
                        {"label": "week", "used_percent": 57.0}
                    ]
                },
                {
                    "id": 2,
                    "plan": "plus",
                    "windows": [
                        {"label": "5h", "used_percent": 29.0},
                        {"label": "week", "used_percent": 4.0}
                    ]
                },
            ]
        });
        let pane = concat!(
            "│  5h limit:             [████████████████████] 65% left (resets 17:05) │\n",
            "│  Weekly limit:         [████████████████████] 94% left               │\n",
        );
        let applied = apply_codex_live_pane(snapshot, pane, 80.0, "auto", 1800, None, 80.0, None);
        assert_eq!(applied["windows"][0]["used_percent"], json!(35.0));
        assert_eq!(applied["windows"][1]["used_percent"], json!(6.0));
        assert_eq!(
            applied["instances"][1]["windows"][0]["used_percent"],
            json!(35.0)
        );
        assert_eq!(
            applied["instances"][0]["windows"][0]["used_percent"],
            json!(100.0)
        );
    }

    pub fn heatmap_status_pane() -> &'static str {
        concat!(
            "/usage daily\n",
            " Token activity   last 12 months\n",
            "   daily · weekly · cumulative\n",
            "│  5h limit:             [████████████████████] 100% left (resets 20:12) │\n",
            "│  Weekly limit:         [██████████░░░░░░░░░░] 62% left               │\n",
        )
    }
