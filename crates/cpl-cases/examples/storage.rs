//! Run readable generated C++ with per-line raw buffer accounting on stderr.
use std::process::Command;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [file] = args.as_slice() else {
        return Err("usage: storage GENERATED.cpp < INPUT".into());
    };
    let cpp = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let bin = cpl_cases::run::storage::build(&cpp)?;
    let status = Command::new(bin).status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("instrumented program failed with {status}"));
    }
    Ok(())
}
