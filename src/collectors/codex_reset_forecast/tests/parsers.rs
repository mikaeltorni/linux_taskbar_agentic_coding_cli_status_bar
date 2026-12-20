//! Tests: parsers.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex_reset_forecast::*;
use std::sync::{Arc, Mutex};
use crate::http::{HttpError, HttpResponse};

    #[test]
    pub fn parses_the_monitor_probability_rings() {
        let parsed = parse_codex_reset_monitor(&monitor_html()).expect("parsed");
        assert_eq!(
            parsed.predictions,
            vec![
                Prediction {
                    label: "24h".into(),
                    percent: 24.0,
                    volume_usd: None,
                    end_at: None,
                },
                Prediction {
                    label: "48h".into(),
                    percent: 42.0,
                    volume_usd: None,
                    end_at: None,
                },
            ]
        );
        assert_eq!(parsed.detail.as_deref(), Some("78% reset hit rate"));
    }

    #[test]
    pub fn falls_back_to_the_monitor_aria_label() {
        // Same numbers, but the data-target-value attribute is gone.
        let html = r#"<div aria-label="probability of another global reset within 24 hours: 31%"
                        data-testid="probability-ring-24h"></div>"#;
        let parsed = parse_codex_reset_monitor(html).expect("parsed");
        assert_eq!(
            parsed.predictions,
            vec![Prediction {
                label: "24h".into(),
                percent: 31.0,
                volume_usd: None,
                end_at: None,
            }]
        );
    }

    #[test]
    pub fn rejects_monitor_html_without_a_ring() {
        assert!(
            parse_codex_reset_monitor("<html><body>down for maintenance</body></html>").is_err()
        );
    }
