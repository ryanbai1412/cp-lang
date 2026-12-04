//! Gives the WebAssembly module the analysis stack (`cpl_api::ANALYSIS_STACK`) a native
//! analysis thread gets; a test holds the two equal.

const STACK: usize = 8 << 20;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=CPL_WASM_STACK={STACK}");
    if std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|family| family.contains("wasm")) {
        // The linker's default is 1 MB.
        println!("cargo:rustc-link-arg-cdylib=-zstack-size={STACK}");
    }
}
