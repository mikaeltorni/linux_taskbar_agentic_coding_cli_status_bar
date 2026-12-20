//! Tests: resets.
#![allow(unused_imports)]
use super::*;
use crate::collectors::pane::*;
use chrono::Local;

    #[test]
    pub fn reads_available_resets_from_usage() {
        let pane = "5h limit: 61% used\nWeekly limit: 22% used\n1 reset available\n";
        let result = parse_pane("codex", pane, Some(1000.0));
        assert_eq!(result["resets_available"], json!(1));
    }

    #[test]
    pub fn reads_no_available_resets_from_usage_menu() {
        let result = parse_pane(
            "codex",
            "Usage\n› 1. Show usage\n  Redeem usage limit reset  No usage limit resets available.\n",
            Some(1000.0),
        );
        assert_eq!(result["resets_available"], json!(0));
    }

    #[test]
    pub fn heatmap_without_reset_count_is_not_authoritative() {
        let result = parse_pane(
            "codex",
            "Token activity   last 12 months\n5h limit: 61% used\nWeekly limit: 22% used\n",
            Some(1000.0),
        );
        assert!(result.get("resets_available").is_none());
    }

    #[test]
    pub fn reads_reset_count_even_when_usage_breakdown_is_missing() {
        let result = parse_pane(
            "codex",
            "You have 2 usage limit resets available.\n",
            Some(1000.0),
        );
        assert_eq!(result["windows"], json!([]));
        assert_eq!(result["resets_available"], json!(2));
    }

    #[test]
    pub fn team_usage_menu_count_survives_concatenation_with_status() {
        let text = concat!(
            "Usage\n",
            "› 1. Show usage\n",
            "  2. Redeem usage limit reset\n",
            "You have 2 usage limit resets available.\n",
            "5h limit: 99% left (resets 20:12)\n",
            "Weekly limit: 9% left\n",
        );
        let result = parse_pane("codex", text, Some(1000.0));
        assert_eq!(result["resets_available"], json!(2));
        assert_eq!(
            percents(&result),
            vec![("5h".into(), 1.0), ("week".into(), 91.0)]
        );
    }

    #[test]
    pub fn personal_usage_menu_count_survives_concatenation_with_status() {
        let text = concat!(
            "You have 1 usage limit reset available.\n",
            "5h limit: 40% used (resets 14:30)\n",
            "Weekly limit: 22% used (resets Mon)\n",
        );
        let result = parse_pane("codex", text, Some(1000.0));
        assert_eq!(result["resets_available"], json!(1));
        assert_eq!(
            percents(&result),
            vec![("5h".into(), 40.0), ("week".into(), 22.0)]
        );
    }

    #[test]
    pub fn later_status_box_wins_over_leftover_exhausted_weekly() {
        let text = concat!(
            "│  5h limit:             [████████████████████] 100% left (resets 05:11) │\n",
            "│  Weekly limit:         [░░░░░░░░░░░░░░░░░░░░] 0% left                  │\n",
            "• Unrecognized command '/usagestatus'.\n",
            "│  5h limit:             [████████░░░░░░░░░░░░] 84% left (resets 05:11) │\n",
            "│  Weekly limit:         [███████████████████░] 97% left                 │\n",
        );
        let result = parse_pane("codex", text, Some(1000.0));
        assert_eq!(
            percents(&result),
            vec![("5h".into(), 16.0), ("week".into(), 3.0)]
        );
    }

    #[test]
    pub fn later_reset_count_wins_over_a_stale_hint() {
        let text = concat!(
            "You have 1 usage limit reset available.\n",
            "5h limit: 100% used\n",
            "You have 0 usage limit resets available.\n",
        );
        let result = parse_pane("codex", text, Some(1000.0));
        assert_eq!(result["resets_available"], json!(0));
    }

    #[test]
    pub fn failed_usagestatus_send_is_detected() {
        assert!(codex_status_send_failed(
            "Weekly limit: 0% left\n› /usagestatus\n  gpt-6-astra high\n"
        ));
        assert!(!codex_status_send_failed(
            "Weekly limit: 97% left\n› /status\n"
        ));
    }

    #[test]
    pub fn usage_daily_heatmap_without_count_does_not_invent_resets_available() {
        let text = concat!(
            "/usage daily\n",
            " Token activity   last 12 months\n",
            "   daily · weekly · cumulative\n",
            "5h limit: 99% left (resets 20:12)\n",
            "Weekly limit: 9% left\n",
        );
        let result = parse_pane("codex", text, Some(1000.0));
        assert!(result.get("resets_available").is_none());
        assert_eq!(
            percents(&result),
            vec![("5h".into(), 1.0), ("week".into(), 91.0)]
        );
    }
