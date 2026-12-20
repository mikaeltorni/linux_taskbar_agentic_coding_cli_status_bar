//! Unit tests for the Cursor spending collector.

mod fakes;
mod misc;
mod parse;
mod collect;
mod fetch;

#[allow(unused_imports)]
use fakes::{DashboardOpener, HtmlOpener, window_pairs};
use misc::{};
use parse::{parse_dashboard_payloads_reads_included_pools_and_skips_on_demand, parse_spending_page_html_only_fixture, parse_spending_page_reads_included_pools_and_reset, snapshot_has_on_demand};
use collect::{collect_cursor_uses_dashboard_json_not_spending_html};
use fetch::{cookie_percent_encoding_is_decoded_before_the_request, custom_spending_url_still_scrapes_html, env_interval_overrides_config_floor, failed_fetch_keeps_last_reading, missing_credentials_reports_error, throttles_errors_so_redirect_loops_are_not_hammered, throttles_within_fetch_interval};
