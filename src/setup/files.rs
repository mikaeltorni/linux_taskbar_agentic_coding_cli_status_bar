//! Copying payload files into place.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::report::complain;
use super::{Failed, Outcome};

/// Copy a file, replacing the target in one step so a running program is safe.
/// Parameters: source - file to copy; target - destination path, whose folder is
/// created; mode - permission bits, or none to keep the source's.
/// Returns: whether the copy succeeded.
pub fn install(source: &Path, target: &Path, mode: Option<u32>) -> Outcome {
    eprintln!("source={} target={}", source.display(), target.display());
    let result = copy(source, target, mode).map_err(|error| {
        complain(&format!("Could not install {}: {error}", target.display()));
        Failed
    });
    eprintln!("{result:?}");
    result
}

/// Copy through a temporary sibling and rename it over the target.
/// Parameters: source - file to copy; target - destination; mode - permission bits.
/// Returns: the first I/O error, if any.
fn copy(source: &Path, target: &Path, mode: Option<u32>) -> std::io::Result<()> {
    eprintln!("mode={mode:?}");
    let parent = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let staged = parent.join(format!(".{name}.{}.new", std::process::id()));
    let result = fs::copy(source, &staged)
        .and_then(|_| match mode {
            Some(bits) => fs::set_permissions(&staged, fs::Permissions::from_mode(bits)),
            None => Ok(()),
        })
        .and_then(|()| fs::rename(&staged, target));
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    eprintln!("ok={}", result.is_ok());
    result
}
