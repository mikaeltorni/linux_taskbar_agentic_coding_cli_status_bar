//! Installer progress messages, mirrored to the installer log.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Append one timestamped line to the installer log; failures are ignored.
/// Parameters: level - severity name; text - message.
/// Returns: None.
pub fn log(level: &str, text: &str) {
    if let Some(path) = std::env::var_os("ACS_INSTALL_LOG").map(PathBuf::from) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let stamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%z");
            let _ = writeln!(file, "{stamp} [{level}] {text}");
        }
    }
}

/// Show a progress message on stdout and log it.
/// Parameters: text - message.
/// Returns: None.
pub fn say(text: &str) {
    println!("\n==> {text}");
    log("INFO", text);
}

/// Show a problem on stderr and log it.
/// Parameters: text - message.
/// Returns: None.
pub fn complain(text: &str) {
    eprintln!("\n==> {text}");
    log("INFO", text);
}
