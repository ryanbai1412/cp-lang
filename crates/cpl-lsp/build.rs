//! Embeds the build's identity (`CPL_BUILD_ID`), which `initialize` reports as
//! `serverInfo.version` so a client can tell a stale server (signals.md).
use std::path::PathBuf;

#[path = "../cpl-cases/src/build_id.rs"]
mod build_id;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let root = (manifest.join("../..").canonicalize()).expect("the checkout's root");
    for d in build_id::dirs(&root, "cpl-lsp") {
        println!("cargo:rerun-if-changed={}", d.display());
    }
    let id = build_id::of(&root, "cpl-lsp");
    println!("cargo:rustc-env=CPL_BUILD_ID={id}");
}
