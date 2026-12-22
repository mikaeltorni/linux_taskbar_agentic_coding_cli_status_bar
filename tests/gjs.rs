//! Extract GNOME extension helpers and run them under `gjs`.
//!
//! `extension.js` files import `gi://…`, so they cannot be loaded by a test
//! process. Pure helpers can still be lifted out with brace counting and
//! executed under gjs, matching the former Python `js_probe.py`.
#![allow(unused_imports)]

#[path = "gjs/helpers.rs"]
mod helpers;
#[path = "gjs/bar.rs"]
mod bar;
#[path = "gjs/tiles.rs"]
mod tiles;
#[path = "gjs/menu.rs"]
mod menu;
#[path = "gjs/panel.rs"]
mod panel;
#[path = "gjs/badges.rs"]
mod badges;
#[path = "gjs/progress.rs"]
mod progress;
#[path = "gjs/taskbar.rs"]
mod taskbar;

use helpers::{extension_source, extract_const_block, extract_constant, extract_function, extract_method, gjs_available, lerp_color, lib_sources, repo_root, run_gjs, segment_add_child_classes, which};
use bar::{agentic_results, credit_state_is_visible_on_the_bar_and_in_the_menu, gradient_and_segments, rate_history_peak_average_colors_chips, workspace_attention_badges};
use tiles::{codex_failover_click_tiles, codex_failover_panel_click_routing, cx_priority_tile_rendering, five_hour_limited_failover_target_is_struck_and_redirected, five_hour_strike_marks_any_low_5h_instance, usage_panel_separates_visible_forecast_accounts_and_providers};
use menu::{model_status_agent_search_filter_matches_title_provider_and_identity, model_status_agent_search_matches_corner_window_id, model_status_codex_instance_label_matches_taskbar_identity_colors, model_status_entries_sort_workspaces_and_monitor_rows, model_status_extension_contract, model_status_menu_keeps_click_targets_until_closed, model_status_menu_rows_focus_their_displayed_windows, model_status_menu_rows_show_permanent_window_id, model_status_menu_shortcut_binding_is_reserved_and_restored, model_status_omits_session_worktree_mark, model_status_open_menu_progress_refresh_keeps_actor_identity, taskbar_permanent_window_ids_join_rows_by_identity};
use panel::{antigravity_menu_matches_codex_limit_format, codex_menu_omits_exhaustion_projections, installer_delegates_readonly_routing, opencode_free_menu_lists_window_kind_and_detail_lines, opencode_free_segment_shows_estimate_and_reset_time, opt_in_clis_stay_off_the_bar_until_enabled, panel_refresh_has_no_trailing_estimate, panel_shows_only_rate_chips_and_merged_total, status_menu_hotkeys_remain_available_when_open, status_panel_filters_codex_accounts_independently, status_panel_hides_providers_without_verified_usage, status_panel_routes_each_codex_account_to_its_menu, status_panel_schedules_restriction_and_poll_refresh, systemd_unit_starts_the_rust_binary};
use badges::{code_only, confirmed_completions_do_not_rearm_after_redraw_or_state_loss, finished_agent_glows_until_its_terminal_is_focused, harness_rate_strip_formats_counts_and_na, live_agent_badge_is_elapsed_clock_not_running, unread_completion_acknowledgement_survives_shell_reload};
use progress::{agent_menu_helpers, model_status_active_context_appears_below_menu_row_and_fills_hover, model_status_active_segment_flashes_white_and_keeps_phase_hue, model_status_code_steps_split_task_background, model_status_compact_workflow_count_precedes_timer, model_status_estimate_is_right_of_summary_and_refreshes_in_place, model_status_segmented_actors_resize_and_retain_click_target, model_status_segmented_task_background, model_status_task_progress_layer_updates_in_place, model_status_task_progress_validates_payload, task_progress_stubs};
use taskbar::{codex_flash_is_connected_to_status_rendering, codex_flash_timer_starts_refreshes_and_stops, codex_full_window_flashes_only_for_advancing_reset, codex_idle_flash_survives_boot_snapshot_reordering, codex_status_button_initializes_with_native_gobject, session_flash_pulses_active_tiles_smoothly, taskbar_dashed_separator_paints_full_allocated_width, taskbar_monitor_separators_are_workspace_local, taskbar_window_position_ids_order_rows};

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
