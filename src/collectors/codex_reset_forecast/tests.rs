//! Unit tests for the Codex reset forecast collector.

mod fakes;
mod misc;
mod reference;
mod parsers;
mod consensus;
mod sites;
mod models;

#[allow(unused_imports)]
use fakes::{FakeOpener, all_sites_opener, monitor_html};
use misc::{};
use reference::{failed_reference_keeps_one_stale_marker, parses_whenreset_banked_reset_without_implying_immediate_refill, reference_sites_publish_live_context_without_changing_consensus};
use parsers::{falls_back_to_the_monitor_aria_label, parses_the_monitor_probability_rings, rejects_monitor_html_without_a_ring};
use consensus::{a_configured_interval_can_only_slow_a_site_down, failed_sites_carry_their_last_values_links_and_errors, honors_the_configured_horizon, merges_every_site_into_one_consensus, reports_an_error_when_every_site_is_disabled, reports_an_error_when_no_site_publishes_the_horizon, republishes_carried_values_inside_the_throttle_window, skips_sites_disabled_in_config, throttles_each_site_against_its_own_floor};
use sites::{every_registry_entry_is_a_public_https_endpoint};
use models::{median_handles_both_sample_parities, percentages_are_clamped_and_finite};
