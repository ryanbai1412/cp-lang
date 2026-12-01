//! `cargo xtask land`: rebase on origin/main, check the allowlist didn't grow, push.
//! A push that loses a race rebases and tries again (handbook/design/v2/09).
use std::path::Path;

pub fn main(root: &Path, _args: &[String]) -> bool {
    for attempt in 1..=3 {
        if !crate::run(root, "git", &["fetch", "-q", "origin", "main"]) {
            eprintln!("land: fetch failed");
            return false;
        }
        if !crate::run(root, "git", &["rebase", "-q", "origin/main"]) {
            let _ = crate::run(root, "git", &["rebase", "--abort"]);
            eprintln!("land: the rebase on origin/main conflicts; resolve it and land again");
            return false;
        }
        if !crate::arch::check(root, Some("origin/main"), false, false) {
            eprintln!("land: arch failed; nothing pushed");
            return false;
        }
        if crate::run(root, "git", &["push", "-q", "origin", "HEAD:main"]) {
            eprintln!("land: pushed");
            return true;
        }
        eprintln!("land: push rejected (attempt {attempt}); rebasing again");
    }
    false
}
