//! `crs` — project-name shorthand for the Cursor spending-page monitor.
//!
//! `~/.local/bin/crs` is a symlink to the poller binary, which enters here when
//! it is started under that name.

use std::ffi::OsStr;
use std::path::Path;

use crate::installer_ops;

/// Command name that selects this entry point.
pub const COMMAND_NAME: &str = "crs";
const USAGE: &str = "usage: ACS_CRS_AUTH_COOKIE=… [ACS_CRS_FETCH_INTERVAL_SECONDS=30] crs setup";

/// Tell whether the program was started through the `crs` name.
/// Parameters: program - the zeroth process argument.
/// Returns: true when its file name is `crs`.
pub fn is_crs(program: &OsStr) -> bool {
    Path::new(program).file_name() == Some(OsStr::new(COMMAND_NAME))
}

/// Run the shorthand; `setup` is its only command.
/// Parameters: command - first command argument, when given.
/// Returns: the process exit status, 2 for wrong usage.
pub fn run(command: Option<&str>) -> i32 {
    eprintln!("command={command:?}");
    let status = if command == Some("setup") {
        installer_ops::crs_setup(None)
    } else {
        eprintln!("{USAGE}");
        2
    };
    eprintln!("{status}");
    status
}
