//! Embeds the build's identity (`cpl-harness --build-id`): the hash of every source it is built
//! from, which the case runner checks against the checkout before it runs a case.
#[path = "../cpl-cases/src/build_id.rs"]
mod build_id;

fn main() {
    let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest
        .join("../..")
        .canonicalize()
        .expect("the checkout's root");
    for d in build_id::dirs(&root, "cpl-cases-bin") {
        println!("cargo:rerun-if-changed={}", d.display());
    }
    for f in ["Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={}", root.join(f).display());
    }
    println!(
        "cargo:rustc-env=CPL_BUILD_ID={}",
        build_id::of(&root, "cpl-cases-bin")
    );
}
