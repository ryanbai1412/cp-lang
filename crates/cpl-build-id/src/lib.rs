//! The compiler build's identity (std-artifact.md §8): a `StableHasher` u64 over every input
//! that can change an answer but library text, which hosts pass to the driver as data, so no
//! stage reads `env!` and an edit relinks hosts without rebuilding a stage.
pub mod tree;

include!(concat!(env!("OUT_DIR"), "/build_id.rs"));

/// [`BUILD_ID`] as a host shows it: 16 hex digits.
pub fn hex() -> String {
    format!("{BUILD_ID:016x}")
}

#[cfg(test)]
mod tests {
    use super::tree::{self, Std};
    use std::path::Path;

    #[test]
    fn build_id_hashes_the_compilers_sources_and_includes_but_not_std() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = tree::files(&root, "cpl-driver", &[], Std::Without);
        let has = |f: &str| files.contains(&root.join(f));
        assert!(has("crates/cpl-driver/src/lib.rs") && has("crates/cpl-base/src/ids.rs"));
        assert!(has("spec/lib/inventory.md"));
        assert!(!files.iter().any(|f| f.starts_with(root.join("std"))));
        assert!(
            !has("crates/cpl-lsp/src/lib.rs"),
            "a host is not in the compiler's closure"
        );
    }
}
