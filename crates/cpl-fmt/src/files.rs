//! The `.cp` source files a tool is pointed at.

use std::path::{Path, PathBuf};

/// Adds `path`, or every `.cp` file under it, to `files`: brutes and
/// generators in `d.tests/` too, but not hidden folders or `target`. A
/// missing `path` is an error.
pub fn collect(path: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !path.is_dir() {
        std::fs::metadata(path)?;
        files.push(path.to_path_buf());
        return Ok(());
    }
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let child = entry.path();
        let name = entry.file_name();
        if child.is_dir() {
            if !name.to_string_lossy().starts_with('.') && name != "target" {
                collect(&child, files)?;
            }
        } else if child.extension().is_some_and(|e| e == "cp") {
            files.push(child);
        }
    }
    Ok(())
}
