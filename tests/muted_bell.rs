//! Exercise the announcements toggle now that the panel bell is removed.
use std::{fs, process::Command};

/// Extract a real extension method for an isolated actor simulation.
/// Parameters: source - extension text; name - method name.
/// Returns: complete method source.
fn method(source: &str, name: &str) -> String {
    eprintln!("source={source} name={name}");
    let needle = format!("\n    {name}(");
    let start = source.find(&needle).or_else(|| source.find(&format!("\nfunction {name}("))).expect("requested method exists") + 1;
    let mut depth = 0;
    for (offset, ch) in source[start..].char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' {
            depth -= 1;
            if depth == 0 {
                let result = source[start..=start + offset].to_string();
                eprintln!("{result}");
                return result;
            }
        }
    }
    panic!("unclosed method");
}

/// Check the panel bar dropped the bell but the drop-down keeps the mute toggle.
/// Parameters: none.
/// Returns: None.
#[test]
fn panel_bar_has_no_bell_and_menu_keeps_announcements_toggle() {
    eprintln!("parameters=none");
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/acc-model-status@local/extension.js")).unwrap();
    assert!(!source.contains("_syncMuteIndicator"), "the panel bar must not render the bell indicator");
    assert!(!source.contains("_muteButton"), "no mute button actor may remain in the panel box");
    assert!(!source.contains("ams-mute-button"), "no bell button style may remain");
    assert!(source.contains("announcementsMuted: parsed.announcements_muted === true"),
        "payload mute state stays parsed for the menu toggle");
    let refresh = method(&source, "_refresh");
    assert!(!refresh.contains("_muteButton"), "refresh no longer preserves a bell actor");
    let render_menu = method(&source, "_renderMenu");
    assert!(render_menu.contains("Mute ACC announcements") && render_menu.contains("Unmute ACC announcements"),
        "the drop-down menu keeps the announcements toggle in both states");
    assert!(render_menu.contains("this._toggleAnnouncements()"),
        "the menu toggle dispatches the shared silent toggle");
    let toggle = method(&source, "_toggleAnnouncements");
    let script = format!(r#"
const emit = print; print = () => {{}};
const calls = []; const errors = []; let failed = false; let exitFailed = false;
const GLib = {{get_home_dir: () => '/test', build_filenamev: parts => parts.join('/')}};
const Gio = {{SubprocessFlags: {{NONE: 0}}, Subprocess: {{new: (argv, flags) => {{
    if (failed) throw new Error('unavailable');
    calls.push(argv);
    return {{wait_check_async: (_cancel, callback) => callback({{wait_check_finish: () => {{ if (exitFailed) throw new Error('exit 1'); return true; }}}}, null)}};
}} }} }};
const logError = (error, message) => errors.push(message);
const button = {{ {toggle} }};
button._toggleAnnouncements();
exitFailed = true; button._toggleAnnouncements();
failed = true; button._toggleAnnouncements();
emit(JSON.stringify({{calls, errors}}) + '\n');
"#);
    let result = Command::new("gjs").args(["-c", &script]).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let observed: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(observed, serde_json::json!({"calls": [["/test/.local/bin/agent-command-center", "silent", "toggle"], ["/test/.local/bin/agent-command-center", "silent", "toggle"]], "errors": ["acc-model-status: could not toggle announcements", "acc-model-status: could not toggle announcements"]}));
    let css = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/acc-model-status@local/stylesheet.css")).unwrap();
    assert!(!css.contains(".ams-mute-button"), "bell button styles are removed with the indicator");
    assert!(css.contains(".ams-count"), "the merged total count style stays");
    eprintln!("None");
}
