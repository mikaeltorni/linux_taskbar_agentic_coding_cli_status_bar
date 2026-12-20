//! Tests: labels.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex::*;
use crate::test_support::{
    codex_token_count_event, codex_token_count_event_at, write_codex_auth, write_codex_rollout,
    Sandbox,
};
use serde_json::json;

    #[test]
    pub fn free_plan_monthly_primary_labeled_month() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-a.jsonl",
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
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(
            result["windows"],
            json!([{"label": "month", "used_percent": 12.0, "resets_at": 1784998206_i64}])
        );
    }

    #[test]
    pub fn plus_plan_keeps_5h_and_week_labels() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-a.jsonl",
            &[codex_token_count_event(57.0, 43.0)],
        );
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        let labels: Vec<_> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["5h", "week"]);
    }

    #[test]
    pub fn primary_only_week_length_window_labeled_week() {
        let sandbox = Sandbox::new();
        write_codex_rollout(
            &sandbox.home,
            "2026/07/03",
            "rollout-a.jsonl",
            &[json!({
                "timestamp": "2026-07-03T10:41:25.148Z",
                "payload": {
                    "rate_limits": {
                        "primary": {
                            "used_percent": 93.0,
                            "window_minutes": 10080,
                            "resets_at": 1784998206_i64,
                        },
                        "plan_type": "plus",
                    }
                }
            })],
        );
        let result = collect_codex(&sandbox.home, Some(FIXTURE_NOW));
        assert_eq!(
            result["windows"],
            json!([{"label": "week", "used_percent": 93.0, "resets_at": 1784998206_i64}])
        );
    }

    #[test]
    pub fn codex_window_label_maps_known_durations() {
        assert_eq!(codex_window_label(Some(300.0), "primary"), "5h");
        assert_eq!(codex_window_label(Some(10080.0), "primary"), "week");
        assert_eq!(codex_window_label(Some(43200.0), "primary"), "month");
        assert_eq!(codex_window_label(None, "primary"), "5h");
        assert_eq!(codex_window_label(None, "secondary"), "week");
    }
