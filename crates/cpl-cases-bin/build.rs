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
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let version = (std::process::Command::new(rustc).arg("-V").output())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=CPL_BUILD_RUSTC={version}");
    println!("cargo:rustc-env=CPL_BUILD_ROOT={}", root.display());
    let profile = std::env::var("PROFILE").unwrap_or_default();
    println!("cargo:rustc-env=CPL_BUILD_PROFILE={profile}");
    println!(
        "cargo:rustc-env=CPL_BUILD_ID={}",
        build_id::of(&root, "cpl-cases-bin")
    );
}
