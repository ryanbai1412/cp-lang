//! Check arch.std-rename: renaming a std module, and every use of it, leaves every case's
//! verdict (each form's exit code and stdout, and whether it compiled) as it was. A compiler
//! that found std items by module name rather than by role (R11.6.1) splits here.

use crate::determinism::{case_dir, compare, pass, Split};
use std::path::{Path, PathBuf};

/// What `module` is renamed to.
pub fn renamed(module: &str) -> String {
    format!("{module}_renamed")
}

/// `text` with every `std.MODULE` path renamed; a bare `use std.MODULE` keeps its name with
/// `as MODULE`, so the module's uses in the file stay as written.
pub fn rewrite(text: &str, module: &str) -> String {
    let from = format!("std.{module}");
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let mut rest = line;
        while let Some(at) = rest.find(&from) {
            let (before, after) = (&rest[..at], &rest[at + from.len()..]);
            let whole = !before.ends_with(ident) && !after.starts_with(ident);
            out += before;
            out += &match whole {
                true if before.trim() == "use" && after.trim().is_empty() => {
                    format!("std.{} as {module}", renamed(module))
                }
                true => format!("std.{}", renamed(module)),
                false => from.clone(),
            };
            rest = after;
        }
        out += rest;
    }
    out
}

/// Copies `std` into `to` with `module` renamed; false when there is no such module.
fn renamed_std(std: &Path, to: &Path, module: &str) -> bool {
    let _ = std::fs::remove_dir_all(to);
    let Ok(entries) = std::fs::read_dir(std) else {
        return false;
    };
    let mut found = false;
    for path in entries.flatten().map(|e| e.path()) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let name = match name == format!("{module}.cp") {
            true => {
                found = true;
                format!("{}.cp", renamed(module))
            }
            false => name,
        };
        let target = to.join(&name);
        if path.is_dir() {
            if !renamed_std(&path, &target, "") {
                let _ = std::fs::create_dir_all(&target);
            }
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            let _ = std::fs::create_dir_all(to);
            let _ = crate::artifact::write(target, rewrite(&text, module));
        }
    }
    found
}

/// Runs `cases` against `root`'s std and against a copy with `module` renamed (cases that use
/// it rewritten into `out`), and returns the cases whose verdict moved and how many a run did
/// not finish. A case with files beside it is not rewritten. None if std has no such module.
pub fn check(
    cases: &[(String, PathBuf)],
    root: &Path,
    out: &Path,
    module: &str,
    workers: usize,
) -> Option<(Vec<Split>, usize)> {
    let std = out.join("std");
    if !renamed_std(&root.join("std"), &std, module) {
        return None;
    }
    let mut paths_b = Vec::new();
    for (id, path) in cases {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let new = rewrite(&text, module);
        if new == text || text.contains("// file:") {
            paths_b.push(path.clone());
            continue;
        }
        let copy = case_dir(&out.join("cases"), id).join(path.file_name().unwrap_or_default());
        let _ = std::fs::create_dir_all(copy.parent().unwrap_or(out));
        let _ = crate::artifact::write(&copy, new);
        paths_b.push(copy);
    }
    let order: Vec<usize> = (0..cases.len()).collect();
    let a_paths: Vec<&Path> = cases.iter().map(|(_, p)| p.as_path()).collect();
    let b_paths: Vec<&Path> = paths_b.iter().map(PathBuf::as_path).collect();
    let flags = ["--std".to_string(), std.display().to_string()];
    let a = pass(cases, &a_paths, &order, &out.join("a"), &[], workers);
    let b = pass(cases, &b_paths, &order, &out.join("b"), &flags, workers);
    let verdict = |n: &str| n.ends_with(".code") || (n.ends_with(".out") && n != "compiled.out");
    Some(compare(cases, out, (&a, &b), verdict))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_renames_whole_paths_and_keeps_a_bare_imports_name() {
        let text = "use std.math\nuse std.math.{gcd}\nuse std.mathx\nlet a = std.math.gcd(1, 2)\n";
        assert_eq!(
            rewrite(text, "math"),
            "use std.math_renamed as math\nuse std.math_renamed.{gcd}\nuse std.mathx\n\
             let a = std.math_renamed.gcd(1, 2)\n"
        );
        assert_eq!(
            rewrite("use std.math as m\n", "math"),
            "use std.math_renamed as m\n"
        );
    }
}
