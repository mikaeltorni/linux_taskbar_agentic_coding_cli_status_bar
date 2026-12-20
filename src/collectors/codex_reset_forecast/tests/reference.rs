//! Tests: reference.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex_reset_forecast::*;
use std::sync::{Arc, Mutex};
use crate::http::{HttpError, HttpResponse};

    #[test]
    /// Verify reference sites publish live context without changing consensus.
    /// Parameters: none.
    /// Returns: None.
    pub fn reference_sites_publish_live_context_without_changing_consensus() {
        println!("parameters=none");
        let calls = Arc::new(Mutex::new(Vec::new()));
        let result = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            None,
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        let sites = result["sites"].as_array().unwrap();
        for (id, url) in [("whenreset", "https://whenreset.dev/codex")] {
            let site = sites.iter().find(|site| site["id"] == id).expect(id);
            assert_eq!(site["url"], json!(url));
            assert_eq!(site["reference"], json!(true));
            assert_eq!(site["predictions"], json!([]));
            assert!(site["detail"]
                .as_str()
                .is_some_and(|detail| !detail.is_empty()));
        }
        assert_eq!(
            calls.lock().unwrap().len(),
            FORECAST_SITES.len() + RESET_REFERENCE_SITES.len()
        );
        assert_eq!(result["contributing_sites"], json!(1));
        println!("None");
    }

    #[test]
    pub fn parses_whenreset_banked_reset_without_implying_immediate_refill() {
        let feed = r#"<rss><channel><item><title>Tibo · Bonus reset</title><pubDate>Tue, 22 Sep 2026 18:23:37 GMT</pubDate></item></channel></rss>"#;
        let parsed = parse_whenreset_feed(feed).expect("valid feed");
        assert_eq!(
            parsed.detail.as_deref(),
            Some("latest banked reset · Sep 22 18:23 UTC")
        );
        assert!(parsed.predictions.is_empty());
        assert!(parse_whenreset_feed("<rss><channel></channel></rss>").is_err());
    }

    #[test]
    pub fn failed_reference_keeps_one_stale_marker() {
        let site = &RESET_REFERENCE_SITES[0];
        let forecast = SiteForecast {
            detail: Some("latest banked reset · Sep 22 18:23 UTC · last known".into()),
            ..SiteForecast::default()
        };
        let row = reference_site_value(site, &forecast, 1_000.0, Some("offline".into()));
        assert_eq!(
            row["detail"],
            "latest banked reset · Sep 22 18:23 UTC · last known"
        );
    }
