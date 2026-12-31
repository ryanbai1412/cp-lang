//! Hashes `BUILD_ID` (std-artifact.md §8): the sources of `cpl-driver`'s crate closure but
//! `std/`, `Cargo.lock`, the workspace's `[profile.*]` tables, the profile cargo builds this
//! crate under, `rustc -vV`, `rust-toolchain.toml` and `.cargo/config*`.
// Only `files`, `dirs` and `feed` hash BUILD_ID; the runner uses the rest.
#[allow(dead_code)]
#[path = "src/tree.rs"]
mod tree;

use cpl_base::ids::StableHasher;
use std::hash::Hasher;
use std::path::{Path, PathBuf};

/// The crate whose closure computes every answer.
const COMPILER: &str = "cpl-driver";
/// What cargo says about the profile, as build-script variables.
const PROFILE_VARS: [&str; 4] = ["PROFILE", "OPT_LEVEL", "DEBUG", "CARGO_ENCODED_RUSTFLAGS"];

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let root = (manifest.join("../..").canonicalize()).expect("the checkout's root");
    let config = root.join(".cargo");
    let checkout = ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"].map(|f| root.join(f));
    for p in tree::dirs(&root, COMPILER, tree::Std::Without)
        .iter()
        .chain(&checkout)
        .chain([&config])
    {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    for v in PROFILE_VARS.iter().chain(&["RUSTC"]) {
        println!("cargo:rerun-if-env-changed={v}");
    }
    let mut h = StableHasher::new(0);
    tree::feed(
        &root,
        &tree::files(&root, COMPILER, &[], tree::Std::Without),
        &mut h,
    );
    let mut files = vec![root.join("Cargo.lock"), root.join("rust-toolchain.toml")];
    files.extend(cargo_configs(&config));
    tree::feed(&root, &files, &mut h);
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    labelled(&mut h, "[profile.*]", &profiles(&manifest));
    for v in PROFILE_VARS {
        labelled(&mut h, v, &std::env::var(v).unwrap_or_default());
    }
    labelled(&mut h, "rustc -vV", &rustc_version());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));
    let build = h.finish();
    let version = public_version(build);
    let id = format!(
        "/// The compiler build's identity: see the crate's docs.\npub const BUILD_ID: u64 = {build:#018x};\n\
         /// Public compiler version shared by the CLI, editor and submission header.\npub const VERSION: &str = {version:?};\n"
    );
    std::fs::write(out.join("build_id.rs"), id).expect("OUT_DIR is writable");
}

/// Only publishers choose a release channel. Local builds use the compiler fingerprint
/// even outside a Git checkout or with uncommitted edits.
fn public_version(build: u64) -> String {
    use cpl_env::{CHANNEL, COMMIT};
    for var in [CHANNEL, COMMIT] {
        println!("cargo:rerun-if-env-changed={}", var.name());
    }
    let package = env!("CARGO_PKG_VERSION");
    match CHANNEL.text().as_deref() {
        None | Some("dev") => format!("{package}-dev+{build:016x}"),
        Some("stable") => package.to_owned(),
        Some("edge") => {
            let sha = COMMIT.text().unwrap_or_default();
            assert!(
                sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
                "edge builds require the full Git SHA in CPL_COMMIT"
            );
            format!("{package}-edge+{}", &sha[..12])
        }
        Some(other) => panic!("unknown CPL_CHANNEL {other}, expected dev, stable or edge"),
    }
}

fn labelled(h: &mut StableHasher, label: &str, value: &str) {
    for part in [label, value] {
        h.write(part.as_bytes());
        h.write(&[0]);
    }
}

/// `.cargo/config` and `.cargo/config.toml`, the files cargo reads there, sorted.
fn cargo_configs(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = ["config", "config.toml"]
        .iter()
        .map(|f| dir.join(f))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found
}

/// The `[profile.*]` tables of a workspace manifest, in order, other tables left out.
fn profiles(manifest: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in manifest.lines() {
        if line.trim_start().starts_with('[') {
            inside = line.trim_start().starts_with("[profile.");
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn rustc_version() -> String {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = std::process::Command::new(rustc).arg("-vV").output();
    let out = out.expect("cargo's rustc runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}
