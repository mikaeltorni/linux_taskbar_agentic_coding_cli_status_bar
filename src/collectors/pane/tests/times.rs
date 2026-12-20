//! Tests: times.
#![allow(unused_imports)]
use super::*;
use crate::collectors::pane::*;
use chrono::Local;

    #[test]
    pub fn codex_pane_parses_reset_times_into_epochs() {
        let now = local_ts(2026, 7, 4, 17, 25);
        let text = concat!(
            "│  5h limit:      [████████████████████] 99% left (resets 20:12) │\n",
            "│  Weekly limit:  [██████████░░░░░░░░░░] 49% left                │\n",
            "│                 (resets 09:10 on 9 Jul)                        │\n",
        );
        let result = parse_pane("codex", text, Some(now));
        let by_label: std::collections::HashMap<_, _> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["label"].as_str().unwrap().to_string(),
                    w["resets_at"].as_i64(),
                )
            })
            .collect();
        assert_eq!(by_label["5h"], Some(local_ts_hms(2026, 7, 4, 20, 12, 0)));
        assert_eq!(by_label["week"], Some(local_ts_hms(2026, 7, 9, 9, 10, 0)));
    }

    #[test]
    pub fn codex_pane_clock_already_past_rolls_to_tomorrow() {
        // A weekly window is long enough for tomorrow to be a plausible reset.
        let now = local_ts(2026, 7, 4, 21, 0);
        let text = "  Weekly limit: [####      ] 43% used (resets 20:12)\n";
        let result = parse_pane("codex", text, Some(now));
        assert_eq!(
            result["windows"][0]["resets_at"],
            json!(local_ts_hms(2026, 7, 5, 20, 12, 0))
        );
    }

    #[test]
    pub fn codex_pane_respects_am_and_pm_in_dated_reset_times() {
        let now = local_ts(2026, 7, 3, 20, 0);
        for (clock, hour) in [("12:16 AM", 0), ("12:16 PM", 12), ("1:16 PM", 13)] {
            let text = format!("Weekly limit: 0% left (resets {clock} on 4 Jul)\n");
            let result = parse_pane("codex", &text, Some(now));
            assert_eq!(
                result["windows"][0]["resets_at"],
                json!(local_ts_hms(2026, 7, 4, hour, 16, 0)),
                "{clock}"
            );
        }
    }

    #[test]
    pub fn codex_pane_five_hour_reset_never_rolls_a_full_day() {
        // Reproduces the 24h countdown: a stale 5h pane whose reset already
        // passed must not be pushed to tomorrow, because a 5h window cannot
        // reset ~23h from now. It reads as already reset instead.
        let now = local_ts(2026, 7, 4, 21, 0);
        let text = "  5h limit: [########  ] 57% used (resets 20:12)\n";
        let result = parse_pane("codex", text, Some(now));
        let resets_at = result["windows"][0]["resets_at"].as_i64().unwrap();
        assert_eq!(resets_at, local_ts_hms(2026, 7, 4, 20, 12, 0));
        assert!(resets_at - now as i64 <= 5 * 3600 + RESET_HORIZON_SLACK_SECONDS);
    }

    #[test]
    pub fn codex_pane_five_hour_reset_still_rolls_within_the_window() {
        // 23:40 now, reset 01:15 -> tomorrow, and that is only ~1.5h out, so
        // the rollover is legitimate and must be kept.
        let now = local_ts(2026, 7, 4, 23, 40);
        let text = "  5h limit: [##        ] 20% used (resets 01:15)\n";
        let result = parse_pane("codex", text, Some(now));
        assert_eq!(
            result["windows"][0]["resets_at"],
            json!(local_ts_hms(2026, 7, 5, 1, 15, 0))
        );
    }

    #[test]
    pub fn codex_pane_day_only_reset_stays_null() {
        let now = local_ts(2026, 7, 4, 17, 25);
        let text = "  Weekly limit: [####      ] 43% used (resets Mon)\n";
        let result = parse_pane("codex", text, Some(now));
        assert!(result["windows"][0]["resets_at"].is_null());
    }
