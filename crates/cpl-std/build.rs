//! Embeds the text of every module of the source tree's `std/` in the compiler, so no run
//! reads a std directory unless its host names one.
// A build script runs at build time, outside every stage, so stage purity doesn't bind it.
#![allow(clippy::disallowed_macros, clippy::disallowed_methods)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));
    let std = manifest
        .join("../../std")
        .canonicalize()
        .expect("std/ is beside crates/");
    println!("cargo:rerun-if-changed=build.rs");
    let mut modules = Vec::new();
    collect(&std, "std", &mut modules);
    modules.sort();
    let mut table = String::from("&[\n");
    for (name, path) in &modules {
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            table,
            "    ({name:?}, include_str!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    table.push_str("]\n");
    std::fs::write(out.join("std_texts.rs"), table).expect("OUT_DIR is writable");
}

/// Every `.cp` file under `dir`, named as a module below `module` (`std.geo.hull`), and where
/// it is; each directory is tracked, so a module added to it is embedded too.
fn collect(dir: &Path, module: &str, modules: &mut Vec<(String, PathBuf)>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    for entry in std::fs::read_dir(dir).expect("a readable std/").flatten() {
        let path = entry.path();
        let stem = path
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        if path.is_dir() {
            collect(&path, &format!("{module}.{stem}"), modules);
        } else if path.extension().is_some_and(|e| e == "cp") {
            modules.push((format!("{module}.{stem}"), path));
        }
    }
}
