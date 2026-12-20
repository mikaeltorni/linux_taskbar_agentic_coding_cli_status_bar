//! Tests: status.
#![allow(unused_imports)]
use super::*;
use crate::collectors::pane::*;
use chrono::Local;

    #[test]
    pub fn codex_status_pane_used_variant() {
        let text = concat!(
            "  /status\n",
            "  Token usage: 32,950 total\n",
            "  5h limit:     [########  ] 57% used (resets 14:30)\n",
            "  Weekly limit: [####      ] 43% used (resets Mon)\n",
        );
        let result = parse_pane("codex", text, Some(5.0));
        assert_eq!(result["observed_at"], json!(5.0));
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
        assert_eq!(pairs, vec![("5h".into(), 57.0), ("week".into(), 43.0)]);
    }

    #[test]
    pub fn codex_status_pane_left_variant() {
        let text = concat!(
            "│  5h limit:             [████████████████████] 99% left (resets 20:12) │\n",
            "│  Weekly limit:         [██████████░░░░░░░░░░] 49% left                │\n",
            "│                        (resets 09:10 on 9 Jul)                        │\n",
        );
        let result = parse_pane("codex", text, Some(5.0));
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
        assert_eq!(pairs, vec![("5h".into(), 1.0), ("week".into(), 51.0)]);
    }

    /// Verify supported account lines and the absence of an invented plan.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn codex_status_plan_formats() {
        println!("parameters=none");
        for (input, expected) in [
            ("Account: Free\nMonthly limit: 4% left", Some("free")),
            (
                "│ Account: user@example.com (Plus) │\n5h limit: 99% left",
                Some("plus"),
            ),
            ("Account: Team\n5h limit: 72% left", Some("team")),
            ("Account: Business\n5h limit: 72% left", Some("team")),
            ("Account: unknown\n5h limit: 72% left", None),
            ("5h limit: 72% left", None),
        ] {
            let result = parse_pane("codex", input, Some(100.0));
            assert_eq!(result["plan"].as_str(), expected, "{input}");
        }
        println!("None");
    }

    #[test]
    pub fn codex_status_pane_monthly_only_when_subscription_inactive() {
        let now = local_ts(2026, 7, 25, 10, 0);
        let text = concat!(
            " Token activity   last 12 months\n",
            " Lifetime 3.02B · Peak 287M\n",
            "│  Account:              user@example.com (Plus)                │\n",
            "│  Monthly limit:        [████████████████████] 100% left              │\n",
            "│                        (resets 10:03 on 24 Aug)                      │\n",
        );
        let result = parse_pane("codex", text, Some(now));
        assert!(result.get("error").unwrap().is_null());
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
        assert_eq!(pairs, vec![("month".into(), 0.0)]);
        assert_eq!(
            result["windows"][0]["resets_at"],
            json!(local_ts_hms(2026, 8, 24, 10, 3, 0))
        );
    }

    #[test]
    pub fn codex_status_pane_subscribed_5h_week_ignores_absent_month() {
        let text = concat!(
            "│  5h limit:             [████████████████████] 99% left (resets 20:12) │\n",
            "│  Weekly limit:         [██████████░░░░░░░░░░] 49% left                │\n",
            "│                        (resets 09:10 on 9 Jul)                        │\n",
        );
        let result = parse_pane("codex", text, Some(5.0));
        let labels: Vec<_> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["5h", "week"]);
    }

    #[test]
    pub fn codex_status_pane_skips_gpt_reserve_and_reads_zero_remaining() {
        let text = concat!(
            "│  gpt-reserve Weekly limit:   [████████████████████] 100% left (resets 14:30 on 5 Sep) │\n",
            "│  5h limit:                   [░░░░░░░░░░░░░░░░░░░░] 0% left (resets 18:34)            │\n",
            "│  Weekly limit:               [█████████████████░░░] 84% left (resets 13:34 on 5 Sep)  │\n",
        );
        let result = parse_pane("codex", text, Some(5.0));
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
        assert_eq!(pairs, vec![("5h".into(), 100.0), ("week".into(), 16.0)]);
    }

    #[test]
    pub fn codex_status_pane_keeps_luna_reserve_separate_from_weekly_limit() {
        let text = concat!(
            "│  5h limit:                  [░░░░░░░░░░░░░░░░░░░░] 0% left (resets 21:03)          │\n",
            "│  Weekly limit:              [██████████████░░░░░░] 68% left (resets 03:57 on 29 Sep)│\n",
            "│  Luna Reserve Weekly limit: [██████████████████░░] 92% left (resets 16:26 on 29 Sep)│\n",
        );
        let result = parse_pane("codex", text, Some(5.0));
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
                ("5h".into(), 100.0),
                ("week".into(), 32.0),
                ("luna_reserve".into(), 8.0),
            ]
        );
    }
