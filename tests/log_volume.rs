//! Production status updates must not flood the system journal.

/// Execute the real extension helpers with isolated actors and an observed print sink.
/// Parameters: none.
/// Returns: None.
#[test]
fn routine_updates_do_not_log_payloads_or_describe_actors() {
    println!("parameters=none");
    let root = env!("CARGO_MANIFEST_DIR");
    let output = std::process::Command::new("gjs")
        .args(["tests/log_volume.js", root])
        .current_dir(root)
        .output()
        .expect("gjs is required for extension regression checks");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    println!("{}", String::from_utf8_lossy(&output.stdout));
    println!("None");
}

/// Extension directories paired with the module that owns their routine traces.
const TRACE_MODULES: [(&str, &str); 2] = [
    ("acc-model-status@local", "acc_trace.js"),
    ("agentic-cli-status@local", "acs_trace.js"),
];

/// Check that routine traces reach the journal only with `ACS_DEBUG=1`.
/// Parameters: none.
/// Returns: None.
#[test]
fn routine_traces_need_debug_mode() {
    println!("Parameters=none");
    let root = env!("CARGO_MANIFEST_DIR");
    for (extension, module) in TRACE_MODULES {
        for (debug, expected) in [(None, ""), (Some("0"), ""), (Some("1"), "routine trace\n")] {
            let mut command = std::process::Command::new("gjs");
            command
                .args(["-m", "tests/trace_switch.js"])
                .arg(format!("{root}/{extension}/{module}"))
                .current_dir(root)
                .env_remove("ACS_DEBUG");
            if let Some(value) = debug {
                command.env("ACS_DEBUG", value);
            }
            let output = command
                .output()
                .expect("gjs is required for extension checks");
            assert!(
                output.status.success(),
                "{module} ACS_DEBUG={debug:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected,
                "{module} ACS_DEBUG={debug:?}"
            );
        }
    }
    println!("None");
}

/// Check that every extension module prints through its trace module.
/// Parameters: none.
/// Returns: None.
#[test]
fn extension_modules_use_the_trace_switch() {
    println!("Parameters=none");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut direct = Vec::new();
    for (extension, module) in TRACE_MODULES {
        let import = format!("import {{print}} from './{module}';");
        for entry in std::fs::read_dir(root.join(extension)).expect("extension directory") {
            let path = entry.expect("extension file").path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".js") || name == module {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("extension source");
            let prints = source
                .lines()
                .any(|line| line.trim_start().starts_with("print("));
            if prints && !source.lines().any(|line| line == import) {
                direct.push(format!("{extension}/{name}"));
            }
        }
    }
    direct.sort();
    assert!(
        direct.is_empty(),
        "modules print straight to the journal: {direct:?}"
    );
    println!("None");
}

/// Check that no trace asks GNOME Shell to describe an actor.
///
/// The Shell replaces `Object.prototype.toString` and logs a deprecation
/// warning with a full stack for every button passed to it, even when the
/// resulting trace is not printed.
/// Parameters: none.
/// Returns: None.
#[test]
fn extension_traces_do_not_trigger_shell_warnings() {
    println!("Parameters=none");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut callers = Vec::new();
    for (extension, _) in TRACE_MODULES {
        for entry in std::fs::read_dir(root.join(extension)).expect("extension directory") {
            let path = entry.expect("extension file").path();
            if path.extension().is_none_or(|kind| kind != "js") {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("extension source");
            for (index, line) in source.lines().enumerate() {
                if line.contains("Object.prototype.toString.call(") {
                    let name = path.file_name().unwrap().to_string_lossy();
                    callers.push(format!("{extension}/{name}:{}", index + 1));
                }
            }
        }
    }
    callers.sort();
    assert!(
        callers.is_empty(),
        "traces trigger Shell warnings: {callers:?}"
    );
    println!("None");
}
