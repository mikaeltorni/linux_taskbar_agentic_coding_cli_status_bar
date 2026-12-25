//! The checkout an installer action deploys from and the home it deploys to.

use std::path::{Path, PathBuf};

/// Locations shared by every installer action.
pub struct Context {
    /// Checkout holding the extension and systemd sources.
    pub repo: PathBuf,
    /// Home directory of the user being set up.
    pub home: PathBuf,
}

impl Context {
    /// Build the context for the current user.
    /// Parameters: repo - checkout to deploy from.
    /// Returns: the context, using HOME as the target.
    pub fn new(repo: PathBuf) -> Self {
        eprintln!("repo={}", repo.display());
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        eprintln!("{}", home.display());
        Self { repo, home }
    }

    /// Locate the installed directory of a GNOME Shell extension.
    /// Parameters: self; uuid - extension identifier.
    /// Returns: the directory path.
    pub fn extension_dir(&self, uuid: &str) -> PathBuf {
        eprintln!("uuid={uuid}");
        let dir = self
            .home
            .join(".local/share/gnome-shell/extensions")
            .join(uuid);
        eprintln!("{}", dir.display());
        dir
    }

    /// Locate an installed systemd user unit.
    /// Parameters: self; name - unit file name.
    /// Returns: the unit path.
    pub fn unit_path(&self, name: &str) -> PathBuf {
        eprintln!("name={name}");
        let path = self.home.join(".config/systemd/user").join(name);
        eprintln!("{}", path.display());
        path
    }

    /// Locate an installed command.
    /// Parameters: self; name - program file name.
    /// Returns: the program path.
    pub fn command_path(&self, name: &str) -> PathBuf {
        eprintln!("name={name}");
        let path = self.home.join(".local/bin").join(name);
        eprintln!("{}", path.display());
        path
    }
}

/// Read a non-empty environment variable.
/// Parameters: name - variable name.
/// Returns: its value, or none when unset or empty. The value is not printed.
pub fn environment(name: &str) -> Option<String> {
    eprintln!("name={name}");
    let value = std::env::var(name).ok().filter(|value| !value.is_empty());
    eprintln!("found={}", value.is_some());
    value
}

/// Read a one-line secret from a text file.
/// Parameters: path - file to read.
/// Returns: the text without line breaks, or none when unreadable. It is not printed.
pub fn read_secret_file(path: &Path) -> Option<String> {
    eprintln!("path={}", path.display());
    let secret = std::fs::read_to_string(path)
        .ok()
        .map(|text| text.replace(['\r', '\n'], ""));
    eprintln!("found={}", secret.is_some());
    secret
}
