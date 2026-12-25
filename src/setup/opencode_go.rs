//! OpenCode Go plugin registration and workspace credentials.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::context::{environment, read_secret_file, Context};
use super::prompt::{ask, choose, edit_until, interactive};
use super::report::{complain, say};
use super::{monitors, Failed, Outcome};
use crate::installer_ops;

const MONITOR: &str = "opencode_go";
const WORKSPACE: &str = "ACS_OPENCODE_GO_WORKSPACE_ID";
const COOKIE: &str = "ACS_OPENCODE_GO_AUTH_COOKIE";
const PLACEHOLDER: &str = "PASTE_YOUR_AUTH_COOKIE_HERE";
const THREE_CHOICES: [&str; 3] = ["1", "2", "3"];
const CHOICE_HINT: &str = "Enter 1, 2, or 3.";

/// Locate the credentials file shared with the opencode-go-usage plugin.
/// Parameters: context - install locations.
/// Returns: the file path.
fn credentials_path(context: &Context) -> PathBuf {
    eprintln!("home={}", context.home.display());
    let path = context.home.join(".config/opencode/opencode-go-usage.json");
    eprintln!("{}", path.display());
    path
}

/// Tell whether both credentials are in the environment.
/// Parameters: none.
/// Returns: true when neither is missing.
fn from_environment() -> bool {
    eprintln!("parameters=none");
    let found = environment(WORKSPACE).is_some() && environment(COOKIE).is_some();
    eprintln!("{found}");
    found
}

/// Describe where the credentials come from.
/// Parameters: context - install locations.
/// Returns: a short phrase for the menu.
fn credential_status(context: &Context) -> &'static str {
    eprintln!("monitor={MONITOR}");
    let status = if from_environment() {
        "creds from env"
    } else if installer_ops::opencode_creds_valid(&credentials_path(context)) == 0 {
        "creds in file"
    } else {
        "creds missing (press →)"
    };
    eprintln!("{status}");
    status
}

/// Enable monitoring, register the plugin and ask for missing credentials.
/// Parameters: context - install locations.
/// Returns: whether monitoring was enabled and requested updates were saved.
pub fn install(context: &Context) -> Outcome {
    eprintln!("monitor={MONITOR}");
    monitors::enable(MONITOR)?;
    let plugins = context.home.join(".config/opencode/opencode.json");
    if installer_ops::register_opencode_plugin(&plugins) != 0 {
        eprintln!("Failed");
        return Err(Failed);
    }
    say(&format!(
        "Registered opencode-go-usage in {} (OpenCode installs it on next startup).",
        plugins.display()
    ));
    if from_environment() {
        eprintln!("Ok");
        return Ok(());
    }
    let status = credential_status(context);
    let saved = installer_ops::opencode_creds_valid(&credentials_path(context)) == 0;
    if !saved {
        say(&format!(
            "OpenCode Go needs a workspace ID and auth cookie ({status})."
        ));
        if !interactive() {
            say(&format!("Non-interactive install: set {WORKSPACE}/{COOKIE} or run: bash install.sh --configure-component opencode_go_monitor"));
        } else if configure_credentials(context).is_err() {
            say("Skipped credential setup; select opencode_go_monitor and press → in the installer menu.");
        }
    } else if interactive() {
        say(&format!("OpenCode Go credentials: {status}."));
        if ask("Update credentials now? [y/N]: ").is_ok_and(|answer| answer.starts_with(['y', 'Y']))
        {
            configure_credentials(context)?;
        }
    }
    eprintln!("Ok");
    Ok(())
}

/// Ask what to change, then change it.
/// Parameters: context - install locations.
/// Returns: whether everything chosen was saved.
pub fn configure(context: &Context) -> Outcome {
    eprintln!("monitor={MONITOR}");
    if !interactive() {
        return monitors::configure(MONITOR);
    }
    for line in [
        "OpenCode Go configure — in the installer menu, highlight opencode_go_monitor and:",
        "  • press → (right arrow) to open this screen anytime",
        "  • or press space on an installed [✓] row, then Enter to re-run install",
        "",
        "What to configure?",
        "  [1] Credentials only (workspace ID + auth cookie)",
        "  [2] Monitoring options only (source + staleness)",
        "  [3] Both",
    ] {
        say(line);
    }
    let choice = choose(
        "Choice [1/2/3] (default 1): ",
        "1",
        &THREE_CHOICES,
        CHOICE_HINT,
    )?;
    if choice != "1" {
        monitors::configure(MONITOR)?;
    }
    if choice != "2" {
        configure_credentials(context)?;
    }
    eprintln!("Ok");
    Ok(())
}

/// Summarize options and credential state.
/// Parameters: context - install locations.
/// Returns: the one-line summary.
pub fn status(context: &Context) -> String {
    eprintln!("monitor={MONITOR}");
    let summary = format!(
        "{}, {}",
        monitors::status(MONITOR),
        credential_status(context)
    );
    eprintln!("{summary}");
    summary
}

/// Ask for the workspace and cookie, and save them.
/// Parameters: context - install locations.
/// Returns: whether usable credentials were saved.
fn configure_credentials(context: &Context) -> Outcome {
    eprintln!("monitor={MONITOR}");
    let path = credentials_path(context);
    let workspace = ask_workspace(&saved_workspace(&path))?;
    match ask_cookie_source()?.as_str() {
        "1" => paste_cookie(&path, &workspace)?,
        "2" => edit_cookie(&path, &workspace)?,
        _ => {
            let file = ask("Path to file containing the auth cookie: ")?;
            read_cookie(&path, &workspace, Path::new(&file))?;
        }
    }
    say(&format!(
        "OpenCode Go credentials saved to {} (mode 600).",
        path.display()
    ));
    eprintln!("Ok");
    Ok(())
}

/// Read the workspace ID already saved.
/// Parameters: path - credentials file.
/// Returns: the ID, empty when there is none.
fn saved_workspace(path: &Path) -> String {
    eprintln!("path={}", path.display());
    let workspace = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|data| data["workspaceId"].as_str().map(str::to_string))
        .unwrap_or_default();
    eprintln!("{workspace}");
    workspace
}

/// Tell whether text is a workspace ID such as `wrk_abc123`.
/// Parameters: text - candidate.
/// Returns: true for `wrk_` followed by letters and digits.
fn is_workspace(text: &str) -> bool {
    eprintln!("text={text}");
    let valid = text.strip_prefix("wrk_").is_some_and(|rest| {
        !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
    });
    eprintln!("{valid}");
    valid
}

/// Ask for the workspace ID.
/// Parameters: current - prefilled ID.
/// Returns: a valid ID, or a failure when the terminal is closed.
fn ask_workspace(current: &str) -> Result<String, Failed> {
    eprintln!("current={current}");
    say("Workspace ID: copy wrk_… from your browser URL:");
    say("  https://opencode.ai/workspace/WORKSPACE_ID/go");
    let workspace = edit_until(
        "OpenCode Go workspace ID: ",
        current,
        "Enter a workspace ID like wrk_abc123 from your OpenCode workspace URL.",
        is_workspace,
    )?;
    eprintln!("{workspace}");
    Ok(workspace)
}

/// Explain where the cookie is found and ask how it will be given.
/// Parameters: none.
/// Returns: the choice, or a failure when the terminal is closed.
fn ask_cookie_source() -> Result<String, Failed> {
    eprintln!("parameters=none");
    for line in [
        "OpenCode Go auth cookie — how to find it in Chrome or Firefox:",
        "  1. Log in at https://opencode.ai (open your workspace /go page).",
        "  2. Open DevTools: F12 or Ctrl+Shift+I.",
        "  3. Open the Application tab (Chrome) or Storage tab (Firefox).",
        "  4. Left sidebar: Cookies → https://opencode.ai",
        "  5. In the table, find the row named auth (not in Elements or Styles).",
        "  6. Double-click the Value column and copy the full string (Fe26.2…).",
        "Searching the page HTML for fe26 will not work — use Application → Cookies.",
        "Auth cookie input — pick one:",
        "  [1] Paste here (visible — recommended if your terminal accepts paste)",
        "  [2] Edit config file (recommended for long cookies)",
        "  [3] Read cookie from a text file (one line, no quotes)",
    ] {
        say(line);
    }
    let choice = choose(
        "Choice [1/2/3] (default 2): ",
        "2",
        &THREE_CHOICES,
        CHOICE_HINT,
    )?;
    eprintln!("{choice}");
    Ok(choice)
}

/// Save both credentials in the shared file.
/// Parameters: path - credentials file; workspace - ID; cookie - secret, never printed.
/// Returns: whether they were saved.
fn save(path: &Path, workspace: &str, cookie: &str) -> Outcome {
    eprintln!("path={} cookie=<redacted>", path.display());
    let status = installer_ops::write_opencode_creds(path, workspace, cookie);
    eprintln!("{status}");
    if status == 0 {
        Ok(())
    } else {
        Err(Failed)
    }
}

/// Ask for the cookie itself and save it.
/// Parameters: path - credentials file; workspace - ID.
/// Returns: whether it was saved.
fn paste_cookie(path: &Path, workspace: &str) -> Outcome {
    eprintln!("path={}", path.display());
    say("Paste the full auth cookie value (input is visible, not hidden):");
    let cookie = ask("auth cookie: ")?;
    if cookie.is_empty() {
        complain("Auth cookie cannot be empty.");
        eprintln!("Failed");
        return Err(Failed);
    }
    save(path, workspace, &cookie)
}

/// Write a template, let the user edit it and check the result.
/// Parameters: path - credentials file; workspace - ID.
/// Returns: whether the edited file holds a usable cookie.
fn edit_cookie(path: &Path, workspace: &str) -> Outcome {
    eprintln!("path={}", path.display());
    save(path, workspace, PLACEHOLDER)?;
    say(&format!("Config template written to {}", path.display()));
    say("  1. Open that file in your editor.");
    say(&format!(
        "  2. Replace {PLACEHOLDER} with the auth cookie Value."
    ));
    say("  3. Save the file and return here.");
    let editor = environment("EDITOR")
        .or_else(|| environment("VISUAL"))
        .unwrap_or_else(|| "nano".into());
    if ["", "y", "Y"].contains(&ask(&format!("Open in {editor} now? [Y/n]: "))?.as_str()) {
        if let Ok(terminal) = fs::File::open("/dev/tty") {
            let _ = Command::new(&editor).arg(path).stdin(terminal).status();
        }
    }
    if ask("Press Enter when authCookie is saved (or type skip): ")? == "skip" {
        complain(&format!(
            "Skipped auth cookie; edit {} later.",
            path.display()
        ));
        eprintln!("Failed");
        return Err(Failed);
    }
    if installer_ops::opencode_creds_valid(path) != 0 {
        complain(&format!(
            "authCookie still missing or invalid in {}.",
            path.display()
        ));
        eprintln!("Failed");
        return Err(Failed);
    }
    let result = fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|_| Failed);
    eprintln!("{result:?}");
    result
}

/// Copy the cookie from a one-line text file.
/// Parameters: path - credentials file; workspace - ID; file - text file.
/// Returns: whether it was saved.
fn read_cookie(path: &Path, workspace: &str, file: &Path) -> Outcome {
    eprintln!("file={}", file.display());
    match read_secret_file(file) {
        None => complain(&format!("File not found: {}", file.display())),
        Some(cookie) if cookie.is_empty() => complain("Cookie file is empty."),
        Some(cookie) => return save(path, workspace, &cookie),
    }
    eprintln!("Failed");
    Err(Failed)
}

#[cfg(test)]
mod tests {
    use super::is_workspace;

    /// Accept only `wrk_` identifiers.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn workspace_ids_need_the_prefix_and_plain_characters() {
        println!("parameters=none");
        for (text, expected) in [
            ("wrk_abc123", true),
            ("wrk_", false),
            ("wrk_a-b", false),
            ("abc123", false),
            ("", false),
        ] {
            assert_eq!(is_workspace(text), expected, "{text}");
        }
        println!("None");
    }
}
