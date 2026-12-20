//! Unit tests for the failover click helper.

mod helpers;
mod cycle;
mod targets;
mod tiles;

#[allow(unused_imports)]
use helpers::{fixture_sessions, read_registry, write_state, write_status};
use cycle::{all_cycles_every_live_codex_console, cycling_twice_switches_off_after_the_last_choice, disabled_or_unverified_clis_are_not_choices, single_cycles_only_the_clicked_instance_two_to_one, single_cycles_past_codex_to_other_verified_cli_tags, usage_errors_change_nothing};
use targets::{displayed_target_ignores_rows_pointing_at_themselves, mixed_target_rows_move_together_and_none_sticks};
use tiles::{five_hour_limited_codex_instance_is_skipped_as_destination_but_stays_clickable_source, quota_tile_sources_cycle_across_cli_kinds, tile_click_modes_scope_the_source_and_destination};
