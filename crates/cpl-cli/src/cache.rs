//! Std's answers kept on disk between runs (std-artifact.md section 9): loaded before the
//! files are checked, and written after the report when they were not loaded. A cache never
//! changes an answer: a missing, stale or damaged file loads nothing and std is made from source.
use cpl_api::Workspace;
use cpl_build_id::BUILD_ID;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How many std files a cache keeps: one per build and std still in use, give or take.
const KEPT: usize = 4;

/// A temp file this old is a writer that died.
const ABANDONED: Duration = Duration::from_secs(3600);

/// Where std's answers for this build and this std are cached, and whether they loaded.
pub struct Cache {
    path: Option<PathBuf>,
    loaded: bool,
}

/// `$XDG_CACHE_HOME/cpl`, or `~/.cache/cpl`; none with neither set.
#[cfg(not(test))]
fn dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d).join("cpl"));
    }
    Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache/cpl"))
}

// Nextest runs each unit test in a separate process. Share this binary's
// std cache across them without reading or pruning the user's cache.
#[cfg(test)]
fn dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_extension("std-cache"))
}

impl Cache {
    /// No cache: for a command that makes no std answers.
    pub fn none() -> Cache {
        Cache {
            path: None,
            loaded: false,
        }
    }

    /// Loads std's cached answers into `ws`, which has set std and nothing else.
    pub fn load(ws: &Workspace) -> Cache {
        let name = format!(
            "std-{}-{:016x}.bin",
            cpl_build_id::hex(),
            ws.std_text_hash()
        );
        let path = dir().map(|d| d.join(name));
        let bytes = path.as_ref().and_then(|p| std::fs::read(p).ok());
        let loaded = bytes.is_some_and(|b| ws.preload_std(BUILD_ID, &b).is_ok());
        Cache { path, loaded }
    }

    /// Whether std's answers came from the cache.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    // Libtest threads share the process's temporary filename. Only the first
    // command with a cache miss needs to populate it.
    #[cfg(test)]
    pub(super) fn store_once(&self, ws: &Workspace) {
        static WRITE: std::sync::Once = std::sync::Once::new();
        if self.path.is_some() && !self.loaded {
            WRITE.call_once(|| self.store(ws));
        }
    }

    /// Writes std's answers from `ws` unless they were loaded: to a temp file of this process,
    /// renamed into place so a reader never sees half of one; then keeps the newest std files and
    /// removes abandoned temp files. Every IO error is ignored: a cache is never a failure.
    pub fn store(&self, ws: &Workspace) {
        let Some(path) = self.path.as_ref().filter(|_| !self.loaded) else {
            return;
        };
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            return;
        };
        let Some(bytes) = ws.std_artifact(BUILD_ID) else {
            return;
        };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let tmp = dir.join(format!(
            ".{}.{}.tmp",
            name.to_string_lossy(),
            std::process::id()
        ));
        if std::fs::write(&tmp, &bytes).is_err() || std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        prune(dir);
    }
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut stds = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let modified = e.metadata().and_then(|m| m.modified()).ok();
        if name.ends_with(".tmp") {
            let age = modified.and_then(|m| m.elapsed().ok());
            if age.is_some_and(|a| a > ABANDONED) {
                let _ = std::fs::remove_file(e.path());
            }
        } else if name.starts_with("std-") && name.ends_with(".bin") {
            stds.push((modified, e.path()));
        }
    }
    stds.sort();
    for (_, p) in stds.iter().rev().skip(KEPT) {
        let _ = std::fs::remove_file(p);
    }
}
