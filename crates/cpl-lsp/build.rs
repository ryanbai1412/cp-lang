//! The names of the `std/` modules, for `use std.` completion: the
//! loader can read a module it is asked for but cannot list them. Also embeds the build's
//! identity (`CPL_BUILD_ID`), which `initialize` reports so a client can tell a stale server.

use std::path::PathBuf;

#[path = "../cpl-cases/src/build_id.rs"]
mod build_id;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let root = manifest
        .join("../..")
        .canonicalize()
        .expect("the checkout's root");
    for d in build_id::dirs(&root, "cpl-lsp") {
        println!("cargo:rerun-if-changed={}", d.display());
    }
    println!(
        "cargo:rustc-env=CPL_BUILD_ID={}",
        build_id::of(&root, "cpl-lsp")
    );
    let stdlib = manifest.join("../cpl-check/frozen/std");
    println!("cargo:rerun-if-changed={}", stdlib.display());
    let mut names: Vec<String> = std::fs::read_dir(&stdlib)
        .map(|dir| {
            dir.filter_map(|entry| {
                let path = entry.ok()?.path();
                let stem = path.file_stem()?.to_str()?.to_string();
                (path.extension()? == "cp" && stem != "prelude").then_some(stem)
            })
            .collect()
        })
        .unwrap_or_default();
    names.sort();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));
    std::fs::write(out.join("std_modules.rs"), format!("&{names:?}\n"))
        .expect("a writable OUT_DIR");
}
