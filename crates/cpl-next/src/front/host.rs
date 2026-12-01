//! What the driver reads from the host: a std directory a host names and the libraries a
//! `cp.toml` lists. The compiler's layers read no files; these answers become inputs.

use cpl_next_decls::modules::{SOURCE_EXT, STD};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Std's texts by module name, sorted, each the `Source` of its `std_file`: those in the
/// directory `dir` a host names, read now, or with none, the ones this binary carries.
pub fn std_texts(dir: Option<&Path>) -> Vec<(String, Arc<str>)> {
    let Some(dir) = dir else {
        return (cpl_std::TEXTS.iter())
            .map(|(m, t)| (m.to_string(), Arc::from(*t)))
            .collect();
    };
    let mut files = read_dir_modules(dir);
    files.sort();
    files.into_iter().map(|(m, t)| (m, Arc::from(t))).collect()
}

/// The modules of a std directory, by module name (`std/graph.cp` is `std.graph`).
fn read_dir_modules(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut dirs = vec![(root.to_path_buf(), STD.to_string())];
    while let Some((dir, module)) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let stem =
                (path.file_stem()).map_or(String::new(), |s| s.to_string_lossy().into_owned());
            if path.is_dir() {
                dirs.push((path, format!("{module}.{stem}")));
            } else if path.extension().is_some_and(|e| e == SOURCE_EXT) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    files.push((format!("{module}.{stem}"), text));
                }
            }
        }
    }
    files
}

/// The libraries the `cp.toml` files at or above `dir` name under `[libs]` (R11.2.1), nearest
/// first; a nearer file wins a name.
pub fn libs(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let read = &mut |f: &Path| std::fs::read_to_string(f).ok();
    cpl_config::find_map(&dir, read, |at, config| {
        for line in cpl_config::table(config, "libs") {
            let Some((name, value)) = line.pair else {
                continue;
            };
            let path = value.strip_prefix('"').and_then(|v| v.split('"').next());
            if let Some(path) = path {
                if !found.iter().any(|(n, _)| n == name) {
                    found.push((name.to_string(), at.join(path)));
                }
            }
        }
        None::<()>
    });
    found
}

/// `std` and the libraries a `cp.toml` at or above `dir` names.
#[cfg(test)]
pub fn roots_from(dir: &Path) -> cpl_next_decls::modules::Roots {
    cpl_next_decls::modules::Roots::std().with(libs(dir))
}
