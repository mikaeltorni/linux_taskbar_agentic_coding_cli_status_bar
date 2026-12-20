//! Unit tests for the Claude Code collector.

mod fakes;
mod agent;
mod windows;
mod throttle;
mod collect;
mod refresh;
mod running;

#[allow(unused_imports)]
use fakes::{JsonOpener, usage_payload};
use agent::{user_agent_follows_installed_claude_symlink_version};
use windows::{fetches_fable_scoped_weekly_limit, fetches_windows_from_endpoint, used_percentage_field_variant};
use throttle::{endpoint_throttled_by_min_interval, error_preserves_previous_windows, honors_429_retry_after};
use collect::{expired_token_keeps_last_reading_without_alarming, missing_credentials_reports_error};
use refresh::{keeps_valid_token_while_claude_is_running, refreshes_expired_token_then_fetches_usage, refreshes_expired_token_while_claude_is_running};
use running::{is_running_detects_claude_binary, is_running_detects_node_launched_claude_code, is_running_false_when_no_claude};
