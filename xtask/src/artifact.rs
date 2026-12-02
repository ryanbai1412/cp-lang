//! The one way xtask writes a file (check signals.artifact; clippy bans `fs::write` and
//! `File::create` elsewhere). `derived.rs` finds committed files a tool writes by scanning for
//! `artifact::write`, so that scan cannot miss a writer. The case runner has the same module.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes `bytes` to `path` whole or not at all: to a sibling temp file, then renamed over it,
/// so a killed run or a concurrent reader never sees half a file.
pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let path = path.as_ref();
    let tmp = sibling(path);
    #[allow(clippy::disallowed_methods)]
    let wrote = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if wrote.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    wrote
}

/// A file written as it goes (a log or a lock), so not atomic.
pub fn open(path: impl AsRef<Path>) -> std::io::Result<std::fs::File> {
    #[allow(clippy::disallowed_methods)]
    std::fs::File::create(path)
}

fn sibling(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .map_or("out".into(), |n| n.to_string_lossy());
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn write_replaces_whole_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("artifact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.tsv");
        super::write(&f, "old\n").unwrap();
        super::write(&f, "new\n").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "new\n");
        assert!(super::write(dir.join("no/such/dir"), "x").is_err());
        let names: Vec<_> = (crate::ws::listed(&dir).iter())
            .filter_map(|p| p.file_name())
            .map(|n| n.to_owned())
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, ["a.tsv"]);
    }
}
