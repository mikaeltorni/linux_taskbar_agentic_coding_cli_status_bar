//! Tests: forecast.
#![allow(unused_imports)]
use super::*;
use crate::config::*;
use crate::test_support::Sandbox;

    #[test]
    pub fn codex_reset_forecast_defaults_cover_every_registry_site() {
        let _sandbox = Sandbox::new();
        let forecast = load_config(None)["codex_reset_forecast"].clone();
        assert_eq!(forecast["enabled"], json!(true));
        assert_eq!(forecast["horizon"], json!("24h"));
        assert_eq!(forecast["fetch_min_interval_seconds"], json!(30));
        let sites = forecast["sites"].as_object().unwrap();
        assert_eq!(
            sites.len(),
            FORECAST_SITES.len() + RESET_REFERENCE_SITES.len()
        );
        for id in FORECAST_SITES
            .iter()
            .map(|site| site.id)
            .chain(RESET_REFERENCE_SITES.iter().map(|site| site.id))
        {
            assert_eq!(sites[id]["enabled"], json!(true), "{id}");
        }
    }

    #[test]
    pub fn codex_reset_forecast_clamps_a_too_fast_fetch_interval() {
        let _sandbox = Sandbox::new();
        let forecast = load_with(json!({"fetch_min_interval_seconds": 1}));
        assert_eq!(forecast["fetch_min_interval_seconds"], json!(30));
    }

    #[test]
    pub fn codex_reset_forecast_keeps_a_slower_fetch_interval() {
        let _sandbox = Sandbox::new();
        let forecast = load_with(json!({"fetch_min_interval_seconds": 600}));
        assert_eq!(forecast["fetch_min_interval_seconds"], json!(600));
    }

    #[test]
    pub fn codex_reset_forecast_rejects_an_unknown_horizon() {
        let _sandbox = Sandbox::new();
        assert_eq!(
            load_with(json!({"horizon": "72h"}))["horizon"],
            json!("24h")
        );
        assert_eq!(
            load_with(json!({"horizon": "48h"}))["horizon"],
            json!("48h")
        );
    }

    #[test]
    /// Verify stale site settings are discarded and retained defaults are filled.
    /// Parameters: none.
    /// Returns: None.
    pub fn codex_reset_forecast_drops_unknown_sites_and_fills_missing_ones() {
        println!("parameters=none");
        let _sandbox = Sandbox::new();
        let forecast = load_with(json!({
            "sites": {
                "polymarket": {"enabled": true},
                "codex_reset_monitor": {"enabled": false},
                "nextreset": {"enabled": true},
                "codex_observatory": {"enabled": true},
                "codex_resets": {"enabled": true},
                "some_removed_site": {"enabled": true}
            }
        }));
        let sites = forecast["sites"].as_object().unwrap();
        assert_eq!(
            sites.len(),
            FORECAST_SITES.len() + RESET_REFERENCE_SITES.len()
        );
        assert!(!sites.contains_key("some_removed_site"));
        assert!(!sites.contains_key("nextreset"));
        assert!(!sites.contains_key("codex_observatory"));
        assert!(!sites.contains_key("codex_resets"));
        // An explicit opt-out survives; unlisted sites default to on.
        assert_eq!(sites["polymarket"]["enabled"], json!(true));
        assert_eq!(sites["codex_reset_monitor"]["enabled"], json!(false));
        assert_eq!(sites["whenreset"]["enabled"], json!(true));
        println!("None");
    }

    #[test]
    pub fn codex_reset_forecast_survives_a_malformed_section() {
        let _sandbox = Sandbox::new();
        let forecast = load_with(json!("not an object"));
        assert_eq!(forecast["enabled"], json!(true));
        assert_eq!(forecast["horizon"], json!("24h"));
        assert_eq!(
            forecast["sites"].as_object().unwrap().len(),
            FORECAST_SITES.len() + RESET_REFERENCE_SITES.len()
        );
    }
