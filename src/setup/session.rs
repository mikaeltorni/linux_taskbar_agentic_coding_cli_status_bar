//! Commands sent to the user's systemd and GNOME sessions.

use std::process::{Command, Stdio};

use super::report::{complain, say};
use super::{Failed, Outcome};

/// Tell whether a program is on PATH.
/// Parameters: name - program name.
/// Returns: true when an entry with that name exists.
pub fn has_program(name: &str) -> bool {
    eprintln!("name={name}");
    let found = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()));
    eprintln!("{found}");
    found
}

/// Run a program with its error output hidden.
/// Parameters: program - name; arguments - its arguments.
/// Returns: true when it exits successfully.
pub fn quiet(program: &str, arguments: &[&str]) -> bool {
    eprintln!("program={program} arguments={arguments:?}");
    let ok = Command::new(program)
        .args(arguments)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    eprintln!("{ok}");
    ok
}

/// Run `systemctl --user`, tolerating containers and CI without a user session.
/// Parameters: arguments - systemctl arguments.
/// Returns: whether it succeeded; a failure is explained to the user.
pub fn systemctl(arguments: &[&str]) -> Outcome {
    eprintln!("arguments={arguments:?}");
    let ok = Command::new("systemctl")
        .arg("--user")
        .args(arguments)
        .status()
        .is_ok_and(|status| status.success());
    eprintln!("{ok}");
    if ok {
        return Ok(());
    }
    complain(&format!(
        "systemctl --user {} failed (no user session bus?); run it manually after login.",
        arguments.join(" ")
    ));
    Err(Failed)
}

/// Enable a GNOME Shell extension now, or explain that login will do it.
/// Parameters: uuid - extension identifier; label - name used in the message.
/// Returns: None.
pub fn enable_extension(uuid: &str, label: &str) {
    eprintln!("uuid={uuid}");
    if quiet("gnome-extensions", &["enable", uuid]) {
        say(&format!("{label} enabled: {uuid}"));
    } else {
        say(&format!(
            "Could not enable {uuid} now (no Shell session?); it activates on next login."
        ));
    }
    eprintln!("None");
}
