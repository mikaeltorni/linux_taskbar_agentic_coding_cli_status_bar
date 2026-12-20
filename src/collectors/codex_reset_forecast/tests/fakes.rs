//! Tests: fakes.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex_reset_forecast::*;
use std::sync::{Arc, Mutex};
use crate::http::{HttpError, HttpResponse};

    /// Opener that replays a canned body (or error) per endpoint and counts hits.
    pub struct FakeOpener {
        pub bodies: Vec<(String, Result<String, String>)>,
        pub calls: Arc<Mutex<Vec<String>>>,
    }

    pub fn monitor_html() -> String {
        r#"<div class="probability-ring" role="img"
             aria-label="GPT-estimated probability of another global reset within 24 hours: 24%"
             data-testid="probability-ring-24h" data-animated-value="0" data-target-value="24"></div>
           <div class="probability-ring" role="img"
             aria-label="GPT-estimated probability of another global reset within 48 hours: 42%"
             data-testid="probability-ring-48h" data-animated-value="0" data-target-value="42"></div>
           <strong data-testid="prediction-hit-rate">78% reset hit rate</strong>"#
            .to_string()
    }

    /// Replay all retained public source endpoints.
    /// Parameters: calls - shared outgoing-request recorder.
    /// Returns: the fake opener with retained source bodies.
    pub fn all_sites_opener(calls: Arc<Mutex<Vec<String>>>) -> FakeOpener {
        println!("calls={calls:?}");
        let result = FakeOpener {
            bodies: vec![
                ("codexreset.org".into(), Ok(monitor_html())),
                ("gamma-api.polymarket.com".into(), Ok(r#"{"events":[]}"#.into())),
                ("whenreset.dev".into(), Ok("<rss><channel><item><title>Tibo · Bonus reset</title><pubDate>Tue, 22 Sep 2026 18:23:37 GMT</pubDate></item></channel></rss>".into())),
            ],
            calls,
        };
        println!("bodies={:?}, calls={:?}", result.bodies, result.calls);
        result
    }
