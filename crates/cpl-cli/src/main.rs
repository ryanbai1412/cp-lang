//! `cpl`: parses argv, reads the files, and writes the command's report (cli.md 10.3).
use std::process::ExitCode;

/// The checker allocates many small, short-lived values (decisions.md 249).
#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    cpl_cli::invoke(argv)
}
