//! Tests: sites.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex_reset_forecast::*;
use std::sync::{Arc, Mutex};
use crate::http::{HttpError, HttpResponse};

    #[test]
    /// Verify every registry entry is a public https endpoint.
    /// Parameters: none.
    /// Returns: None.
    pub fn every_registry_entry_is_a_public_https_endpoint() {
        println!("parameters=none");
        assert_eq!(FORECAST_SITES.len(), 2);
        for site in FORECAST_SITES {
            assert!(site.endpoint.starts_with("https://"), "{}", site.id);
            assert!(site.url.starts_with("https://"), "{}", site.id);
            assert!(!site.name.is_empty(), "{}", site.id);
            assert!(
                site.min_interval_seconds >= FORECAST_FETCH_MIN_INTERVAL_SECONDS,
                "{}",
                site.id
            );
            assert!(forecast_site(site.id).is_some());
        }
        for site in RESET_REFERENCE_SITES {
            assert!(site.url.starts_with("https://"), "{}", site.id);
            assert!(site.endpoint.starts_with("https://"), "{}", site.id);
            assert!(!site.name.is_empty(), "{}", site.id);
            assert!(site.min_interval_seconds >= FORECAST_FETCH_MIN_INTERVAL_SECONDS);
            assert!(forecast_site(site.id).is_none(), "{}", site.id);
        }
        println!("None");
    }
