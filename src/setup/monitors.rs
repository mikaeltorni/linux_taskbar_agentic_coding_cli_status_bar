//! Per-CLI monitoring switches and options.

use super::prompt::edit_until;
use super::report::say;
use super::settings::{get, set, whole_number};
use super::Outcome;

/// Hint shown after a rejected staleness value.
const STALE_HINT: &str = "Enter a whole number of seconds, 60 or more.";

/// Turn on monitoring for one CLI.
/// Parameters: monitor - config identifier.
/// Returns: whether the config was saved.
pub fn enable(monitor: &str) -> Outcome {
    eprintln!("monitor={monitor}");
    set(&format!("clis.{monitor}.enabled"), true)?;
    say(&format!("Enabled {monitor} rate-limit monitoring."));
    eprintln!("Ok");
    Ok(())
}

/// Turn off monitoring for one CLI.
/// Parameters: monitor - config identifier.
/// Returns: whether the config was saved.
pub fn disable(monitor: &str) -> Outcome {
    eprintln!("monitor={monitor}");
    set(&format!("clis.{monitor}.enabled"), false)?;
    say(&format!("Disabled {monitor} rate-limit monitoring."));
    eprintln!("Ok");
    Ok(())
}

/// Ask for a staleness threshold.
/// Parameters: monitor - config identifier.
/// Returns: the threshold in seconds, or a failure when the terminal is closed.
pub fn ask_staleness(monitor: &str) -> Result<u64, super::Failed> {
    eprintln!("monitor={monitor}");
    let answer = edit_until(
        &format!("{monitor} staleness threshold in seconds (>=60): "),
        &get(&format!("clis.{monitor}.stale_after_seconds")),
        STALE_HINT,
        |text| whole_number(text, 60..=u64::MAX).is_some(),
    )?;
    let seconds = whole_number(&answer, 60..=u64::MAX).ok_or(super::Failed)?;
    eprintln!("{seconds}");
    Ok(seconds)
}

/// Ask for the data source and staleness threshold of one CLI.
/// Parameters: monitor - config identifier.
/// Returns: whether both were saved.
pub fn configure(monitor: &str) -> Outcome {
    eprintln!("monitor={monitor}");
    let source = edit_until(
        &format!("{monitor} data source [auto|headless|tmux]: "),
        &get(&format!("clis.{monitor}.source")),
        "Enter auto, headless, or tmux.",
        |text| ["auto", "headless", "tmux"].contains(&text),
    )?;
    let stale = ask_staleness(monitor)?;
    set(&format!("clis.{monitor}.source"), source.as_str())?;
    set(&format!("clis.{monitor}.stale_after_seconds"), stale)?;
    say(&format!(
        "{monitor} monitoring reconfigured: source={source} stale_after={stale}s."
    ));
    eprintln!("Ok");
    Ok(())
}

/// Ask for the Claude options, including its usage-endpoint interval. The
/// endpoint allows few calls and locks out for minutes when polled too often.
/// Parameters: none.
/// Returns: whether the options were saved.
pub fn configure_claude_code() -> Outcome {
    eprintln!("parameters=none");
    let key = "clis.claude_code.endpoint_min_interval_seconds";
    configure("claude_code")?;
    let answer = edit_until(
        "Claude usage-endpoint check interval in SECONDS (60-3600, default 180; lower risks 429 lockouts): ",
        &get(key),
        "Enter a whole number of seconds from 60 to 3600.",
        |text| whole_number(text, 60..=3600).is_some(),
    )?;
    let seconds = whole_number(&answer, 60..=3600).ok_or(super::Failed)?;
    set(key, seconds)?;
    say(&format!(
        "Claude endpoint interval saved: every {seconds}s (applies on the next tick)."
    ));
    eprintln!("Ok");
    Ok(())
}

/// Summarize one CLI's options.
/// Parameters: monitor - config identifier.
/// Returns: enabled state, source and staleness.
pub fn status(monitor: &str) -> String {
    eprintln!("monitor={monitor}");
    let summary = format!(
        "{}, {}, stale {}s",
        get(&format!("clis.{monitor}.enabled")),
        get(&format!("clis.{monitor}.source")),
        get(&format!("clis.{monitor}.stale_after_seconds"))
    );
    eprintln!("{summary}");
    summary
}

/// Summarize the Claude options with the endpoint interval.
/// Parameters: none.
/// Returns: the one-line summary.
pub fn claude_code_status() -> String {
    eprintln!("parameters=none");
    let summary = format!(
        "{}, endpoint {}s",
        status("claude_code"),
        get("clis.claude_code.endpoint_min_interval_seconds")
    );
    eprintln!("{summary}");
    summary
}
