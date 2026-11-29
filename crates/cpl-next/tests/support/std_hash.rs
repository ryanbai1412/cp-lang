//! Whether a cpl-next binary embeds this checkout's `std/` (coordinator 07:17 11-29).

use std::path::Path;
use std::process::Command;

/// Panics unless `bin` carries this checkout's `std/`: a shared CARGO_TARGET_DIR can keep a
/// cpl-next built from another checkout's std (coordinator 07:17), and a run measured with it
/// would be that checkout's. The hash is `cpl-next --std-hash`'s (scripts/next_std_hash.py).
pub fn same_std(bin: &str) {
    static CHECKED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    CHECKED.get_or_init(|| {
        let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
        let out = Command::new(bin)
            .arg("--std-hash")
            .output()
            .expect("cpl-next runs");
        let built = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let tree = tree_std_hash(&std);
        assert_eq!(
            built, tree,
            "{bin} carries std {built}, but this checkout's std/ is {tree}: it was built from \
             another checkout's std; rebuild it here or use a per-checkout CARGO_TARGET_DIR"
        );
    });
}

/// FNV-1a 64 over each module's name (`std.geo.hull`) and text, each ended by a NUL, in name
/// order, as `cpl_next_decls::modules::built_std_hash` hashes the std it embeds.
fn tree_std_hash(std: &Path) -> String {
    fn walk(dir: &Path, module: &str, out: &mut Vec<(String, std::path::PathBuf)>) {
        for e in std::fs::read_dir(dir).expect("a readable std/").flatten() {
            let path = e.path();
            let stem = path
                .file_stem()
                .map_or(String::new(), |s| s.to_string_lossy().into_owned());
            if path.is_dir() {
                walk(&path, &format!("{module}.{stem}"), out);
            } else if path.extension().is_some_and(|x| x == "cp") {
                out.push((format!("{module}.{stem}"), path));
            }
        }
    }
    let mut mods = Vec::new();
    walk(std, "std", &mut mods);
    mods.sort();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (m, path) in mods {
        let text = std::fs::read(&path).expect("a readable std module");
        for b in m.bytes().chain([0]).chain(text).chain([0]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}
