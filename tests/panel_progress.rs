//! Run the public taskbar bar rendering probe with isolated GNOME actors.
use std::process::Command;

/// Verify public bar rendering and real native GObject initialization.
/// Parameters: none.
/// Returns: None after all public rendering assertions pass.
#[test]
fn panel_progress_rendering() {
    println!("parameters=none");
    let root = env!("CARGO_MANIFEST_DIR");
    for script in ["tests/panel_progress.js", "tests/native_panel_init.js"] {
        let output = Command::new("gjs")
            .args([script, root])
            .current_dir(root)
            .output()
            .expect("gjs is required for extension rendering checks");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    println!("None");
}

/// Verify that tiles left without a layout recover on the next refresh.
/// Parameters: none.
/// Returns: None after the shipped repair restarts a stalled layout.
#[test]
fn stalled_tile_layout_recovers() {
    println!("parameters=none");
    let output = Command::new("gjs")
        .args(["-m", "tests/layout_recovery.js"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("gjs is required for extension layout checks");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    println!("None");
}

/// Verify that a panel timer dropped by GNOME Shell is started again.
/// Parameters: none.
/// Returns: None after the shipped refresh recovers.
#[test]
fn dropped_panel_timer_restarts() {
    println!("parameters=none");
    let output = Command::new("gjs")
        .args(["-m", "tests/timer_recovery.js"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("gjs is required for extension layout checks");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    println!("None");
}
