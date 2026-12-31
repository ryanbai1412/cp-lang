//! Golden cursor cases (check case.cursor, editor/testing.md §2): each
//! `tests/editor/<feature>/*.cp` marks its cursors with `‸` (`‸1`, `‸2` when there are
//! several) and pins the feature's answer at each in an `// expect:` line (`// expect 1:`), and
//! the file's diagnostics in `// expect-diags:`. `// expect-not:` lists labels the answer there
//! may not hold. `CPL_BLESS=1` rewrites the `expect` and `expect-diags` lines from the answers.

use cpl_api::{Change, Depth, FileId, Workspace};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The features with golden cases; each needs at least one.
const FEATURES: &[&str] = &["complete", "hover", "signature", "type"];
const CURSOR: char = '‸';
/// Labels an `expect` line shows; ` ...` ends it when more follow.
const SHOWN: usize = 6;

#[test]
fn every_golden_cursor_case_answers_as_it_expects() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/editor");
    let bless = std::env::var_os("CPL_BLESS").is_some();
    let mut failed = Vec::new();
    for feature in FEATURES {
        let mut cases: Vec<PathBuf> = (std::fs::read_dir(root.join(feature)).into_iter())
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "cp"))
            .collect();
        cases.sort();
        if cases.is_empty() {
            failed.push(format!("{feature}: no golden cases"));
        }
        for path in cases {
            let src = std::fs::read_to_string(&path).expect("a golden case reads");
            let want = expectations(&src);
            let got = answers(feature, &src, &want);
            if bless {
                std::fs::write(&path, blessed(&src, &got)).expect("a golden case writes");
                continue;
            }
            let at = path.display();
            for (key, line) in &got.lines {
                if want.get(key) != Some(line) {
                    failed.push(format!(
                        "{at}: got `// {key}: {line}`, wrote {:?}",
                        want.get(key)
                    ));
                }
            }
            let stale = (want.keys()).filter(|k| answer_key(k) && !got.lines.contains_key(*k));
            failed.extend(stale.map(|k| format!("{at}: `// {k}` has no cursor")));
            failed.extend(got.unwanted.iter().map(|w| format!("{at}: {w}")));
        }
    }
    assert!(
        failed.is_empty(),
        "{failed:#?}\nCPL_BLESS=1 rewrites the expectations"
    );
}

/// What a golden file answers: its `expect` and `expect-diags` lines, and each label an
/// `expect-not` line rules out that the answer holds.
struct Got {
    lines: BTreeMap<String, String>,
    unwanted: Vec<String>,
}

fn answers(feature: &str, src: &str, want: &BTreeMap<String, String>) -> Got {
    let (text, cursors) = cursors(&code(src));
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("golden.cp");
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: text.as_str().into(),
    }]);
    let snapshot = ws.snapshot();
    let f = snapshot.file(&file).expect("the file is in the workspace");
    let diags = f.diagnostics(Depth::Full).expect("not cancelled");
    let diags: Vec<_> = (diags.iter())
        .map(|d| format!("{}@{}..{}", d.code.0, d.span.start, d.span.end))
        .collect();
    let diags = if diags.is_empty() {
        "none".to_string()
    } else {
        diags.join(", ")
    };
    let mut lines = BTreeMap::from([("expect-diags".to_string(), diags)]);
    let mut unwanted = Vec::new();
    for (name, at) in cursors {
        let key = |k: &str| match name.is_empty() {
            true => k.to_string(),
            false => format!("{k} {name}"),
        };
        let labels: Vec<String> = match feature {
            "complete" => (f.complete(at).expect("not cancelled").items.into_iter())
                .map(|c| c.label)
                .collect(),
            "hover" => (f.hover(at).expect("not cancelled").into_iter())
                .map(|h| h.title)
                .collect(),
            "type" => (f.hover(at).expect("not cancelled").into_iter())
                .filter_map(|h| h.ty)
                .collect(),
            "signature" => signature(&f, at),
            other => panic!("no golden runner for feature `{other}`"),
        };
        let mut line = labels[..labels.len().min(SHOWN)].join(", ");
        if labels.is_empty() {
            line = "nothing".into();
        } else if labels.len() > SHOWN {
            line.push_str(" ...");
        }
        let ruled_out = want
            .get(&key("expect-not"))
            .into_iter()
            .flat_map(|v| v.split(", "));
        for not in ruled_out.filter(|n| labels.iter().any(|l| l == n)) {
            unwanted.push(format!("`{}` offers `{not}`", key("expect")));
        }
        lines.insert(key("expect"), line);
    }
    Got { lines, unwanted }
}

/// Signature help at `at`, the active signature first, each as one label: the signature, then
/// ` @ ` and its active parameter.
fn signature(f: &cpl_api::FileApi, at: u32) -> Vec<String> {
    let Some(mut help) = f.signature_at(at).expect("not cancelled") else {
        return Vec::new();
    };
    help.signatures.rotate_left(help.active_signature as usize);
    let shown = |s: &cpl_api::Signature| {
        let active = (s.active_param).and_then(|i| s.params.get(i as usize));
        let param = active.map_or("no parameter", |p| {
            &s.label[p.start as usize..p.end as usize]
        });
        format!("{} @ {param}", s.label)
    };
    help.signatures.iter().map(shown).collect()
}

/// `src` with its cursors taken out, and each cursor's name and offset in what is left.
fn cursors(src: &str) -> (String, Vec<(String, u32)>) {
    let (mut text, mut at) = (String::new(), Vec::new());
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if c != CURSOR {
            text.push(c);
            continue;
        }
        let mut name = String::new();
        while let Some(d) = chars.next_if(|d| d.is_ascii_digit()) {
            name.push(d);
        }
        at.push((name, text.len() as u32));
    }
    (text, at)
}

/// The key of a `// expect...: value` line.
fn key_of(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.trim_start().strip_prefix("// ")?.split_once(':')?;
    key.starts_with("expect").then_some((key, value.trim()))
}

/// A key the answers write, `expect`, `expect N` or `expect-diags`, not a hand-written one.
fn answer_key(key: &str) -> bool {
    key == "expect" || key == "expect-diags" || key.starts_with("expect ")
}

fn expectations(src: &str) -> BTreeMap<String, String> {
    (src.lines().filter_map(key_of))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// `src` without its answer lines: what the answers are of, so rewriting them moves no offset.
fn code(src: &str) -> String {
    let kept = src
        .lines()
        .filter(|l| !key_of(l).is_some_and(|(k, _)| answer_key(k)));
    let mut out = kept.collect::<Vec<_>>().join("\n").trim_end().to_string();
    out.push('\n');
    out
}

/// `src` with its answer lines rewritten from `got`, after the code.
fn blessed(src: &str, got: &Got) -> String {
    let mut out = code(src);
    for (key, value) in &got.lines {
        out.push_str(&format!("// {key}: {value}\n"));
    }
    out
}
