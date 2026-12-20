//! Tests: consensus.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex_reset_forecast::*;
use std::sync::{Arc, Mutex};
use crate::http::{HttpError, HttpResponse};

    #[test]
    /// Verify merges every site into one consensus.
    /// Parameters: none.
    /// Returns: None.
    pub fn merges_every_site_into_one_consensus() {
        println!("parameters=none");
        let calls = Arc::new(Mutex::new(Vec::new()));
        let opener = all_sites_opener(calls.clone());
        let result =
            collect_codex_reset_forecast(None, Some(1_000.0), None, None, None, Some(&opener));

        assert_eq!(result["horizon"], json!("24h"));
        // Historical reference rows do not vote in the forecast.
        assert_eq!(result["consensus_percent"], json!(24.0));
        assert_eq!(result["consensus_percent_24h"], json!(24.0));
        assert_eq!(result["consensus_percent_48h"], json!(42.0));
        assert_eq!(result["contributing_sites"], json!(1));
        assert_eq!(result["error"], Value::Null);
        assert_eq!(result["sites"].as_array().unwrap().len(), 3);
        assert_eq!(
            result["sites"]
                .as_array()
                .unwrap()
                .iter()
                .map(|site| site["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["polymarket", "codex_reset_monitor", "whenreset"]
        );
        assert!(!result["sites"]
            .as_array()
            .unwrap()
            .iter()
            .any(|site| site["id"] == "nextreset"));
        assert_eq!(result["sites"][1]["url"], json!("https://codexreset.org/"));
        assert_eq!(calls.lock().unwrap().len(), 3);
        println!("None");
    }

    #[test]
    /// Verify honors the configured horizon.
    /// Parameters: none.
    /// Returns: None.
    pub fn honors_the_configured_horizon() {
        println!("parameters=none");
        let opener = all_sites_opener(Arc::new(Mutex::new(Vec::new())));
        let result = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            None,
            Some("48h"),
            None,
            Some(&opener),
        );
        // Both horizons stay published regardless of which is configured.
        assert_eq!(result["consensus_percent"], json!(42.0));
        assert_eq!(result["consensus_percent_24h"], json!(24.0));
        assert_eq!(result["consensus_percent_48h"], json!(42.0));
        println!("None");
    }

    #[test]
    /// Verify skips sites disabled in config.
    /// Parameters: none.
    /// Returns: None.
    pub fn skips_sites_disabled_in_config() {
        println!("parameters=none");
        let calls = Arc::new(Mutex::new(Vec::new()));
        let opener = all_sites_opener(calls.clone());
        let sites = json!({
            "codex_reset_monitor": {"enabled": true},
            "polymarket": {"enabled": false},
            "whenreset": {"enabled": false},
            "will_codex_reset": {"enabled": false}
        });
        let result = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            None,
            None,
            Some(&sites),
            Some(&opener),
        );
        assert_eq!(result["sites"].as_array().unwrap().len(), 1);
        assert_eq!(result["sites"][0]["id"], json!("codex_reset_monitor"));
        assert_eq!(result["consensus_percent"], json!(24.0));
        assert_eq!(calls.lock().unwrap().len(), 1);
        println!("None");
    }

    #[test]
    /// Verify throttles each site against its own floor.
    /// Parameters: none.
    /// Returns: None.
    pub fn throttles_each_site_against_its_own_floor() {
        println!("parameters=none");
        let calls = Arc::new(Mutex::new(Vec::new()));
        let first = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            None,
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        calls.lock().unwrap().clear();

        // Polymarket refreshes at 30 seconds; the other sources hold their 300 second floor.
        let second = collect_codex_reset_forecast(
            Some(&first),
            Some(1_060.0),
            None,
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        let fetched = calls.lock().unwrap().clone();
        assert_eq!(fetched.len(), 1);
        assert!(fetched[0].contains("gamma-api.polymarket.com"));
        assert!(fetched.iter().all(|url| !url.contains("codexreset.org")));
        // The throttled site still reports its carried value.
        assert_eq!(second["consensus_percent"], json!(24.0));
        println!("None");
    }

    #[test]
    pub fn republishes_carried_values_inside_the_throttle_window() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let first = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            None,
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        calls.lock().unwrap().clear();
        let second = collect_codex_reset_forecast(
            Some(&first),
            Some(1_005.0),
            None,
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        assert!(
            calls.lock().unwrap().is_empty(),
            "no site refetched after 5s"
        );
        assert_eq!(second["consensus_percent"], first["consensus_percent"]);
        assert_eq!(second["sites"], first["sites"]);
    }

    #[test]
    pub fn a_configured_interval_can_only_slow_a_site_down() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let first = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            Some(5.0),
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        calls.lock().unwrap().clear();
        // 10 s later: even with a 5 s config, every floor (30 s / 300 s) holds.
        collect_codex_reset_forecast(
            Some(&first),
            Some(1_010.0),
            Some(5.0),
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        assert!(calls.lock().unwrap().is_empty());

        // A larger configured interval wins over the smaller per-site floor.
        calls.lock().unwrap().clear();
        collect_codex_reset_forecast(
            Some(&first),
            Some(1_060.0),
            Some(600.0),
            None,
            None,
            Some(&all_sites_opener(calls.clone())),
        );
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    /// Verify failed sites carry their last values links and errors.
    /// Parameters: none.
    /// Returns: None.
    pub fn failed_sites_carry_their_last_values_links_and_errors() {
        println!("parameters=none");
        let good = collect_codex_reset_forecast(
            None,
            Some(1_000.0),
            None,
            None,
            None,
            Some(&all_sites_opener(Arc::new(Mutex::new(Vec::new())))),
        );
        let broken = FakeOpener {
            bodies: vec![
                ("codexreset.org".into(), Err("connection refused".into())),
                ("whenreset.dev".into(), Err("connection refused".into())),
            ],
            calls: Arc::new(Mutex::new(Vec::new())),
        };
        let result = collect_codex_reset_forecast(
            Some(&good),
            Some(2_000.0),
            None,
            None,
            None,
            Some(&broken),
        );

        let failed = &result["sites"][1];
        assert_eq!(failed["id"], json!("codex_reset_monitor"));
        assert_eq!(failed["error"], json!("connection refused"));
        assert_eq!(failed["predictions"][0]["percent"], json!(24.0));
        assert_eq!(failed["url"], json!("https://codexreset.org/"));
        assert_eq!(result["sites"][2]["id"], json!("whenreset"));
        assert_eq!(result["sites"][2]["error"], json!("connection refused"));
        assert!(result["sites"][2]["detail"]
            .as_str()
            .unwrap()
            .ends_with(" · last known"));
        // The bar keeps a consensus rather than blanking on one bad source.
        assert_eq!(result["consensus_percent"], json!(24.0));
        println!("None");
    }

    #[test]
    /// Verify a missing forecast horizon stays unavailable without fabricated estimates.
    /// Parameters: none.
    /// Returns: None.
    pub fn reports_an_error_when_no_site_publishes_the_horizon() {
        println!("parameters=none");
        let opener = FakeOpener {
            bodies: vec![(
                "codexreset.org".into(),
                Ok(
                    r#"<div data-testid="probability-ring-24h" data-target-value="24"></div>"#
                        .into(),
                ),
            )],
            calls: Arc::new(Mutex::new(Vec::new())),
        };
        let sites = json!({"whenreset": {"enabled": false}, "polymarket": {"enabled": false}});
        let result = collect_codex_reset_forecast(
            None,
            Some(1000.0),
            None,
            Some("48h"),
            Some(&sites),
            Some(&opener),
        );
        assert_eq!(result["consensus_percent"], Value::Null);
        assert_eq!(result["consensus_percent_24h"], json!(24.0));
        assert_eq!(result["consensus_percent_48h"], Value::Null);
        assert_eq!(
            result["error"],
            json!("no site published a 48h probability")
        );
        assert_eq!(
            result["sites"][0]["predictions"].as_array().unwrap().len(),
            1
        );
        println!("None");
    }

    #[test]
    pub fn reports_an_error_when_every_site_is_disabled() {
        let sites = json!({
            "codex_reset": {"enabled": false},
            "codex_reset_monitor": {"enabled": false},
            "polymarket": {"enabled": false},
            "whenreset": {"enabled": false},
            "will_codex_reset": {"enabled": false},
        });
        let result =
            collect_codex_reset_forecast(None, Some(1_000.0), None, None, Some(&sites), None);
        assert_eq!(result["error"], json!("no forecast site enabled"));
        assert_eq!(result["sites"], json!([]));
    }
