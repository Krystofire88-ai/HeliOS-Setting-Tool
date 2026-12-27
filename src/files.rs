//! Reading and writing files without ever leaving a half-written one behind.

use crate::problem::{Result, problem};
use std::fs;
use std::path::Path;

pub fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| {
        problem(
            "a file can't be read",
            path.display().to_string(),
            e.to_string(),
            "check that it exists and belongs to you",
        )
    })
}

/// Writes a new file beside the old one and then swaps them, so a crash leaves
/// either the old or the new content. Links and file rights are kept.
pub fn write(path: &Path, text: &str) -> Result<()> {
    let attempt = || -> std::io::Result<()> {
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(folder) = real.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut name = real.file_name().unwrap_or_default().to_os_string();
        name.push(".helios-new");
        let new = real.with_file_name(name);
        fs::write(&new, text)?;
        if let Ok(old) = fs::metadata(&real) {
            fs::set_permissions(&new, old.permissions())?;
        }
        fs::rename(&new, &real)
    };
    attempt().map_err(|e| {
        problem(
            "a file can't be written",
            path.display().to_string(),
            e.to_string(),
            "check that it belongs to you and that the disk isn't full",
        )
    })
}
