//! Cursor spending-page cookie and scrape interval.

use std::path::PathBuf;

use super::context::{environment, Context};
use super::prompt::{ask, edit_until, interactive};
use super::report::{complain, say};
use super::settings::{get, set, whole_number};
use super::{monitors, poller, Failed, Outcome};
use crate::installer_ops;

const COOKIE: &str = "ACS_CRS_AUTH_COOKIE";
const INTERVAL: &str = "ACS_CRS_FETCH_INTERVAL_SECONDS";
const INTERVAL_KEY: &str = "clis.cursor.fetch_min_interval_seconds";

/// Locate the saved cookie file.
/// Parameters: context - install locations.
/// Returns: the file path.
fn cookie_path(context: &Context) -> PathBuf {
    eprintln!("home={}", context.home.display());
    let path = context
        .home
        .join(".config/agentic-cli-status/cursor-spending.json");
    eprintln!("{}", path.display());
    path
}

/// Save the spending cookie.
/// Parameters: context - install locations; cookie - secret, never printed.
/// Returns: whether it was saved.
fn save_cookie(context: &Context, cookie: &str) -> Outcome {
    eprintln!("cookie=<redacted>");
    let saved = if cookie.is_empty() {
        complain("Cursor auth cookie cannot be empty.");
        false
    } else {
        installer_ops::write_cursor_creds(&cookie_path(context), cookie) == 0
    };
    eprintln!("{saved}");
    if saved {
        Ok(())
    } else {
        Err(Failed)
    }
}

/// Save the scrape interval given in the environment, if any.
/// Parameters: none.
/// Returns: whether the environment held no invalid interval.
fn apply_interval() -> Outcome {
    eprintln!("parameters=none");
    if let Some(text) = environment(INTERVAL) {
        let Some(seconds) = whole_number(&text, 5..=3600) else {
            complain(&format!(
                "{INTERVAL} must be a whole number from 5 to 3600."
            ));
            eprintln!("Failed");
            return Err(Failed);
        };
        set(INTERVAL_KEY, seconds)?;
        say(&format!(
            "Cursor spending scrape interval: every {seconds} seconds."
        ));
    }
    eprintln!("Ok");
    Ok(())
}

/// Enable Cursor monitoring with whatever the environment provides.
/// Parameters: context - install locations.
/// Returns: whether monitoring was enabled.
pub fn install(context: &Context) -> Outcome {
    eprintln!("monitor=cursor");
    monitors::enable("cursor")?;
    set("clis.cursor.source", "headless")?;
    let _ = apply_interval();
    if let Some(cookie) = environment(COOKIE) {
        let _ = save_cookie(context, &cookie);
    } else if installer_ops::cursor_creds_valid(&cookie_path(context)) == 0 {
        say("Cursor spending cookie already present.");
    } else if interactive() {
        say(&format!(
            "Cursor spending scrape needs {COOKIE} (WorkosCursorSessionToken)."
        ));
        say(&format!("Or run: {COOKIE}=… [{INTERVAL}=30] crs setup"));
    } else {
        say(&format!(
            "Non-interactive Cursor setup: {COOKIE}=… [{INTERVAL}=30] crs setup"
        ));
    }
    poller::restart_service(context);
    eprintln!("Ok");
    Ok(())
}

/// Replace the cookie and scrape interval, from the environment or by asking.
/// Parameters: context - install locations.
/// Returns: whether both were saved.
pub fn configure(context: &Context) -> Outcome {
    eprintln!("monitor=cursor");
    set("clis.cursor.source", "headless")?;
    if let Some(cookie) = environment(COOKIE) {
        save_cookie(context, &cookie)?;
    } else if interactive() {
        say("Paste WorkosCursorSessionToken from https://cursor.com/dashboard/spending");
        say("  DevTools → Application → Cookies → cursor.com → WorkosCursorSessionToken");
        save_cookie(context, &ask("auth cookie: ")?)?;
    } else {
        complain(&format!(
            "Cursor configure requires {COOKIE} or an interactive terminal."
        ));
        eprintln!("Failed");
        return Err(Failed);
    }
    if environment(INTERVAL).is_some() {
        apply_interval()?;
    } else if interactive() {
        let answer = edit_until(
            "Spending-page scrape interval in SECONDS (5-3600, default 30): ",
            &get(INTERVAL_KEY),
            "Enter a whole number of seconds from 5 to 3600.",
            |text| whole_number(text, 5..=3600).is_some(),
        )?;
        set(INTERVAL_KEY, whole_number(&answer, 5..=3600).ok_or(Failed)?)?;
    }
    poller::restart_service(context);
    say("Cursor spending scrape reconfigured.");
    eprintln!("Ok");
    Ok(())
}

/// Summarize Cursor options and where the cookie comes from.
/// Parameters: context - install locations.
/// Returns: the one-line summary.
pub fn status(context: &Context) -> String {
    eprintln!("monitor=cursor");
    let cookie = if environment(COOKIE).is_some() {
        "cookie from env"
    } else if installer_ops::cursor_creds_valid(&cookie_path(context)) == 0 {
        "cookie in file"
    } else {
        "cookie missing (crs setup)"
    };
    let summary = format!(
        "{}, scrape {}s, {cookie}",
        monitors::status("cursor"),
        get(INTERVAL_KEY)
    );
    eprintln!("{summary}");
    summary
}
