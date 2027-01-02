//! The warm std every test forks: made once per test process, from the artifact an earlier
//! process of the same binary wrote when there is one.
use super::*;

// Fork and drop each test's database with the allocator used by cpl and cpl-dev.
#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// A database with std set and a small program's std answers made once per test process; each test gets its own fork
/// (handbook/design/v2/09: a test that checks std itself is a bug). Std's answers come from the
/// artifact an earlier process of this binary wrote, when there is one.
pub(crate) fn warm() -> Db {
    static WARM: std::sync::OnceLock<Db> = std::sync::OnceLock::new();
    WARM.get_or_init(|| warmed(true)).fork()
}

/// [`warm`] with std's answers derived in this process, for a test of how std is made or written:
/// an artifact's loaded answers are not derived again, and are not written out again.
pub(crate) fn derived() -> Db {
    static DERIVED: std::sync::OnceLock<Db> = std::sync::OnceLock::new();
    DERIVED.get_or_init(|| warmed(false)).fork()
}

fn warmed(load: bool) -> Db {
    let db = Db::default();
    crate::front::set_std(&db, &crate::front::host::std_texts(None)).unwrap();
    let artifact = exe_artifact(crate::host::std_text_hash(&db).unwrap_or(0)).filter(|_| load);
    let loaded = (artifact.as_ref()).is_some_and(|(path, build)| {
        std::fs::read(path).is_ok_and(|b| crate::host::preload_std(&db, *build, &b).is_ok())
    });
    let root = program(&db, "print(1)\n", &Roots::std());
    let _ = crate::compile(
        &db,
        &root,
        false,
        &Build::program(None, Checks::CHECKED),
        None,
    );
    if let Some((path, build)) = artifact.filter(|_| !loaded) {
        if let Ok(bytes) = crate::host::std_artifact(&db, build) {
            let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
            if std::fs::write(&tmp, bytes).is_err() || std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
    db
}

/// Where this test binary keeps std's artifact, and the build it is written for: beside the
/// binary, keyed by its size and time, so each process loads std instead of deriving it
/// (std-artifact.md §9; `cpl_api::dev::exe_artifact` for the tests above this crate).
fn exe_artifact(text: u64) -> Option<(std::path::PathBuf, u64)> {
    use std::hash::{Hash, Hasher};
    let exe = std::env::current_exe().ok()?;
    let meta = std::fs::metadata(&exe).ok()?;
    let mut build = std::collections::hash_map::DefaultHasher::new();
    (meta.len(), meta.modified().ok()?).hash(&mut build);
    let name = format!("{}.std-{text:016x}.bin", exe.file_name()?.to_string_lossy());
    Some((exe.with_file_name(name), build.finish()))
}
