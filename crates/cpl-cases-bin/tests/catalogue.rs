//! The diagnostics registry against the compiler (spec/diagnostics.md, the /errors pages): each
//! code's trigger reports exactly that code and its fix reports nothing. A code whose trigger is
//! right per spec but the compiler is not is owed by a `tests/debt.toml` item `registry: <code>`,
//! and must still fail, so the item goes once the compiler catches up.
use cpl_api::{Cancel, Change, Depth, FileId, Limits, RunEnd, RunInput, Severity, Workspace};
use cpl_diag::registry::{unbuilt, CodeInfo, REGISTRY};
use std::collections::BTreeSet;
use std::path::Path;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Codes no single file can raise: E0611 names a module file the trigger would need beside it.
const MULTI_FILE: [&str; 1] = ["E0611"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

/// Codes spec/diagnostics.md marks as not emitted by this compiler.
fn unemitted() -> BTreeSet<String> {
    let spec = std::fs::read_to_string(root().join("spec/diagnostics.md")).unwrap();
    (spec.lines())
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            let code = cells.get(1)?.trim_matches('`');
            let marked = ["*(0.3)*", "*(retired)*", "*(reserved)*"];
            (marked
                .iter()
                .any(|m| cells.get(2).is_some_and(|c| c.contains(m))))
            .then(|| code.to_string())
        })
        .collect()
}

fn owed() -> BTreeSet<String> {
    let debt = std::fs::read_to_string(root().join("tests/debt.toml")).unwrap();
    (debt.lines())
        .filter_map(|l| l.strip_prefix("item = \"registry: "))
        .flat_map(|l| l.trim_end_matches('"').split(", "))
        .map(str::to_string)
        .collect()
}

fn file(info: &CodeInfo, part: &str) -> FileId {
    FileId::new(&format!("/registry/{}_{part}.cp", info.code.0))
}

fn codes(snapshot: &cpl_api::Snapshot, info: &CodeInfo, part: &str) -> Vec<String> {
    let id = file(info, part);
    let file = snapshot.file(&id).unwrap();
    let diags = file.diagnostics(Depth::Full).unwrap();
    let mut out: Vec<String> = (diags.iter())
        .filter(|d| matches!(d.severity, Severity::Error | Severity::Warning))
        .map(|d| d.code.0.to_string())
        .collect();
    if out.is_empty() && info.mode == "run" {
        let program = snapshot.program(&id).unwrap();
        if let Ok(program) = program {
            let input = RunInput {
                stdin: info.input.as_bytes().to_vec(),
                limits: Limits {
                    steps: 100_000_000,
                    output: 1 << 20,
                },
            };
            if let RunEnd::Trap { code, .. } = program.run(input, &Cancel::default()).end {
                out.push(code.to_string());
            }
        }
    }
    out
}

#[test]
fn every_emitted_code_has_an_exact_trigger_and_a_clean_fix() {
    check_examples(false);
}

#[test]
fn registry_debt_and_unbuilt_examples() {
    check_examples(true);
}

fn check_examples(focused: bool) {
    let owed = owed();
    // Lint codes come back with `cpl lint` in release 2 (tests/debt.toml: /lints).
    let entries: Vec<&CodeInfo> = REGISTRY
        .iter()
        .filter(|i| !i.code.0.starts_with('L'))
        // Implementing a feature can retire its "not built yet" example.
        // Check these with the debt examples on every front-end edit.
        .filter(|i| (owed.contains(i.code.0) || unbuilt(i.code)) == focused)
        .collect();
    let mut changes = Vec::new();
    for info in &entries {
        for (part, text) in [("trigger", info.trigger), ("fix", info.fix)] {
            changes.push(Change::SetText {
                file: file(info, part),
                text: text.into(),
            });
        }
    }
    let mut ws = Workspace::disk();
    ws.apply(changes);
    let snapshot = ws.snapshot();
    let unemitted = unemitted();
    let mut wrong = Vec::new();
    for info in &entries {
        let code = info.code.0;
        let in_debt = owed.contains(code);
        let fix = if info.fix.is_empty() {
            Vec::new()
        } else {
            codes(&snapshot, info, "fix")
        };
        let silent = matches!(info.mode, "reserved" | "internal")
            || unemitted.contains(code)
            || MULTI_FILE.contains(&code);
        let ok = if silent {
            fix.is_empty()
        } else {
            let trigger = codes(&snapshot, info, "trigger");
            let ok = trigger == [code] && fix.is_empty();
            if !ok && !in_debt {
                wrong.push(format!(
                    "{code}: trigger gives {trigger:?}, fix gives {fix:?}"
                ));
            }
            ok
        };
        if silent && !ok {
            wrong.push(format!("{code}: fix gives {fix:?}"));
        }
        if ok && in_debt {
            wrong.push(format!(
                "{code} passes now: drop it from its tests/debt.toml item"
            ));
        }
    }
    if focused {
        for code in &owed {
            if !entries.iter().any(|i| i.code.0 == code) {
                wrong.push(format!(
                    "tests/debt.toml owes {code}, which the registry lacks"
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "registry examples off:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn lint_settings_recognize_every_published_name_and_group() {
    use cpl_diag::lint::{BUILT, GROUPS, NAMES};
    let mut names = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for dir in ["spec/lints", "spec/checker-lints"] {
        for entry in std::fs::read_dir(root().join(dir)).unwrap() {
            let dir = entry.unwrap().path();
            let manifest = dir.join("lint.toml");
            if !manifest.is_file() {
                continue;
            }
            let text = std::fs::read_to_string(manifest).unwrap();
            let name = dir.file_name().unwrap().to_str().unwrap();
            let group = text
                .lines()
                .find_map(|line| line.strip_prefix("group = "))
                .unwrap()
                .trim_matches('"');
            names.insert(name.to_string());
            groups.insert(group.to_string());
            if let Some(rule) = BUILT.iter().find(|r| r.name == name) {
                assert_eq!(rule.group, group);
                assert!(text
                    .lines()
                    .any(|line| line == format!("code = {:?}", rule.code.0)));
            }
        }
    }
    assert_eq!(names.into_iter().collect::<Vec<_>>(), NAMES);
    assert_eq!(groups.into_iter().collect::<Vec<_>>(), GROUPS);
    assert!(BUILT.iter().all(|r| NAMES.contains(&r.name)));
}
