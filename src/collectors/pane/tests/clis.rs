//! Tests: clis.
#![allow(unused_imports)]
use super::*;
use crate::collectors::pane::*;
use chrono::Local;

    #[test]
    pub fn grok_weekly_limit_left_pane() {
        let text = "╰────────────────── Weekly limit left: 0% · Composer 2.5 ─╯\n";
        let result = parse_pane("grok", text, Some(1.0));
        assert_eq!(
            result["windows"],
            json!([{"label": "week", "used_percent": 100.0, "resets_at": null}])
        );
    }

    #[test]
    pub fn claude_usage_pane() {
        let text = concat!(
            "Current session (5-hour limit)\n",
            "  12% used · resets at 3pm\n",
            "Current week (all models)\n",
            "  40% used · resets Tuesday\n",
        );
        let result = parse_pane("claude_code", text, Some(1.0));
        let pairs: Vec<_> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["label"].as_str().unwrap().to_string(),
                    w["used_percent"].as_f64().unwrap(),
                )
            })
            .collect();
        assert_eq!(pairs, vec![("5h".into(), 12.0), ("week".into(), 40.0)]);
    }

    #[test]
    pub fn claude_usage_pane_includes_fable() {
        let text = concat!(
            "Current session (5-hour limit)\n",
            "  12% used · resets at 3pm\n",
            "Current week (all models)\n",
            "  40% used · resets Tuesday\n",
            "Current week (Fable only)\n",
            "  62% used · resets Tuesday\n",
        );
        let result = parse_pane("claude_code", text, Some(1.0));
        let pairs: Vec<_> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["label"].as_str().unwrap().to_string(),
                    w["used_percent"].as_f64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("5h".into(), 12.0),
                ("week".into(), 40.0),
                ("fable".into(), 62.0)
            ]
        );
    }

    #[test]
    pub fn grok_usage_pane() {
        let now = local_ts(2026, 7, 4, 12, 0);
        let text = "Credits used this week: 100% (period ends Jul 9)\n";
        let result = parse_pane("grok", text, Some(now));
        assert_eq!(
            result["windows"],
            json!([{
                "label": "week",
                "used_percent": 100.0,
                "resets_at": local_ts_hms(2026, 7, 9, 23, 59, 59)
            }])
        );
    }

    #[test]
    pub fn grok_weekly_limit_left_with_period_ends() {
        let now = local_ts(2026, 7, 4, 12, 0);
        let text = concat!(
            "╰────────────────── Weekly limit left: 45% · Composer 2.5 ",
            "(period ends Jul 12) ─╯\n",
        );
        let result = parse_pane("grok", text, Some(now));
        assert_eq!(result["windows"][0]["used_percent"], json!(55.0));
        assert_eq!(
            result["windows"][0]["resets_at"],
            json!(local_ts_hms(2026, 7, 12, 23, 59, 59))
        );
    }

    #[test]
    pub fn grok_period_ends_in_duration() {
        let now = 1_000_000.0;
        let text = "Weekly limit left: 10% (period ends in 2d 5h)\n";
        let result = parse_pane("grok", text, Some(now));
        assert_eq!(result["windows"][0]["used_percent"], json!(90.0));
        assert_eq!(
            result["windows"][0]["resets_at"],
            json!(now as i64 + 2 * 86400 + 5 * 3600)
        );
    }

    #[test]
    pub fn unparseable_pane_reports_error() {
        let result = parse_pane("codex", "welcome to codex\n", Some(1.0));
        assert_eq!(result["windows"], json!([]));
        assert!(result["error"].as_str().unwrap().contains("no usage"));
    }

    #[test]
    pub fn opencode_go_ogc_usage_pane() {
        let text = concat!(
            "rolling  0%  resets in 4h 57m\n",
            "weekly   17% resets in 2d 17h\n",
            "monthly  8%  resets in 29d 23h\n",
        );
        let result = parse_pane("opencode_go", text, Some(1_000.0));
        let labels: Vec<_> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["label"].as_str().unwrap().to_string(),
                    w["used_percent"].as_f64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                ("rolling".into(), 0.0),
                ("week".into(), 17.0),
                ("month".into(), 8.0)
            ]
        );
    }
