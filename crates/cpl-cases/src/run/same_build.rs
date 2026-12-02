//! Whether a `cpl-harness` was built from this checkout's sources: a binary copied for a
//! background run, or built in a shared target from another checkout, judges other sources.
use std::path::Path;
use std::process::Command;

/// `Ok` when `bin --build-id` is the hash of `root`'s sources (`crate::build_id::of`).
pub fn same_build(bin: &Path, root: &Path) -> Result<(), String> {
    let out = Command::new(bin).arg("--build-id").output();
    let out = out.map_err(|e| format!("{}: {e}", bin.display()))?;
    let built = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let tree = crate::build_id::of(root, crate::HARNESS);
    match built == tree {
        true => Ok(()),
        false => Err(format!(
            "{} was built from other sources ({built}) than this checkout's ({tree}); \
             `cargo xtask cases` builds and freezes a matching one",
            bin.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_binary_built_from_other_sources_is_refused() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let why = super::same_build(Path::new("/bin/echo"), &root).unwrap_err();
        assert!(why.contains("other sources"), "{why}");
    }
}
