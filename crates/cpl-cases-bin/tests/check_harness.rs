//! The isolated check harness (check.md 8, K0): each case under `tests/check/` is checked and no
//! further, and its caret markers are its expectations. A marker is a comment line under a code
//! line (or under that line's other markers), its carets under the text they name:
//!
//! ```text
//!     let m = add(total, 1)
//! //          ^^^ resolves fn add
//! //  ^^^^^^^^^^^^^^^^^^^^^ E0403
//! //              ^^^^^ Int
//! ```
//!
//! `^^^ T`: the node whose span equals the carets has type `T`; when desugared nodes share the
//! span, the outermost. `^^^ resolves K N`: the name token there resolves to `K N` (`fn add`,
//! `local total`, `field Point.x`). `^^^ E0302`: a diagnostic with that code has exactly that span
//! (an empty span, at the first caret). Types, resolutions and diagnostics are read anywhere: in fn
//! bodies and at the top level, whose nodes `spans(item)` places (check.md K1). Every diagnostic
//! must be marked, so a case says how many diagnostics it gives, and a case without diagnostics
//! has no node typed `<error>`, and every node a body or a top-level item reports lies in its
//! item's text, and each name token holds one entry (resolution.md R1), so a probe that kept its
//! facts is a miss.
//!
//! A case whose required outcome is owed by a later step says so in its first lines:
//! `// owed: K4 (4.3 drops at parse damage)`. It must miss a marker, so the step that meets it
//! deletes the line; a case that panics fails, owed or not. Each case's time, the check alone on
//! a warm database, is printed.

use cpl_api::dev::CheckOnly;
use cpl_api::{Change, FileId, Workspace};
use cpl_diag::Span;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::time::Instant;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// What a marker expects of the span its carets cover.
#[derive(Debug, PartialEq)]
enum Want {
    Type(String),
    Resolves(String),
    Diag(String),
}

#[derive(Debug, PartialEq)]
struct Marker {
    line: usize,
    span: Span,
    want: Want,
}

/// The carets of a marker line: their start column and count, and the text after them.
fn carets(line: &str) -> Option<(usize, usize, &str)> {
    let rest = line.strip_prefix("//")?;
    let start = 2 + rest.len() - rest.trim_start_matches(' ').len();
    let after = &line[start..];
    let n = after.len() - after.trim_start_matches('^').len();
    (n > 0).then(|| (start, n, after[n..].trim()))
}

fn is_code(word: &str) -> bool {
    let mut cs = word.chars();
    cs.next().is_some_and(|c| c.is_ascii_uppercase())
        && word.len() == 5
        && cs.all(|c| c.is_ascii_digit())
}

/// The markers of `src`, or why one is malformed.
fn markers(src: &str) -> Result<Vec<Marker>, String> {
    let mut starts = vec![0];
    starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out = Vec::new();
    let mut code: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        let Some((col, n, text)) = carets(line) else {
            code = Some(i);
            continue;
        };
        let Some(c) = code else {
            return Err(format!(
                "line {}: a marker with no code line above it",
                i + 1
            ));
        };
        // One caret just past the end marks the end of the line, where a "found the end" sits.
        let at_end = n == 1 && col == lines[c].len();
        if !at_end && (col + n > lines[c].len() || !lines[c].is_char_boundary(col + n)) {
            return Err(format!(
                "line {}: carets past the end of line {}",
                i + 1,
                c + 1
            ));
        }
        let want = match text.strip_prefix("resolves ") {
            Some(r) => Want::Resolves(r.trim().to_string()),
            None if is_code(text) => Want::Diag(text.to_string()),
            None if text.is_empty() => {
                return Err(format!("line {}: carets naming nothing", i + 1))
            }
            None => Want::Type(text.to_string()),
        };
        let at = (starts[c] + col) as u32;
        out.push(Marker {
            line: i + 1,
            span: Span::new(at, at + n as u32),
            want,
        });
    }
    Ok(out)
}

/// Each way `checked` misses the markers of `src`, the case's text.
fn misses(src: &str, checked: &CheckOnly) -> Result<Vec<String>, String> {
    let marks = markers(src)?;
    let mut out = Vec::new();
    let mut claimed = vec![false; checked.diagnostics.len()];
    for m in &marks {
        let here = |s: Span| s == m.span;
        let shown = || &src[m.span.start as usize..m.span.end as usize];
        let line = m.line;
        match &m.want {
            Want::Diag(code) => {
                let hit = checked
                    .diagnostics
                    .iter()
                    .enumerate()
                    .position(|(i, (_, d))| {
                        let empty_here = d.span.start == d.span.end && d.span.start == m.span.start;
                        !claimed[i] && d.code.0 == code && (here(d.span) || empty_here)
                    });
                match hit {
                    Some(i) => claimed[i] = true,
                    None => out.push(format!("line {line}: no {code} at `{}`", shown())),
                }
            }
            Want::Type(_) | Want::Resolves(_) => {
                let body = checked
                    .bodies
                    .iter()
                    .find(|b| b.span.start <= m.span.start && m.span.end <= b.span.end);
                let Some(body) = body else {
                    out.push(format!("line {line}: no checked item holds `{}`", shown()));
                    continue;
                };
                let (found, what) = match &m.want {
                    Want::Type(t) => (body.types.iter().find(|(s, _)| here(*s)).map(|n| &n.1), t),
                    Want::Resolves(r) => (
                        body.resolved.iter().find(|(s, _)| here(*s)).map(|n| &n.1),
                        r,
                    ),
                    Want::Diag(_) => unreachable!(),
                };
                match found {
                    Some(f) if f == what => {}
                    Some(f) => out.push(format!("line {line}: `{}` is {f}, not {what}", shown())),
                    None => out.push(format!("line {line}: nothing spans exactly `{}`", shown())),
                }
            }
        }
    }
    for (i, (_, d)) in checked.diagnostics.iter().enumerate() {
        if !claimed[i] {
            let at = src[..d.span.start as usize].matches('\n').count() + 1;
            out.push(format!("line {at}: unmarked {} {}", d.code.0, d.message));
        }
    }
    for b in &checked.bodies {
        let inside = |s: &Span| b.span.start <= s.start && s.end <= b.span.end;
        for (s, what) in b
            .types
            .iter()
            .chain(&b.resolved)
            .filter(|(s, _)| !inside(s))
        {
            out.push(format!(
                "{}: a node at {}..{} ({what}) lies outside it",
                b.name, s.start, s.end
            ));
        }
    }
    for b in &checked.bodies {
        let mut spans: Vec<Span> = b.resolved.iter().map(|(s, _)| *s).collect();
        spans.sort_by_key(|s| (s.start, s.end));
        for w in spans.windows(2).filter(|w| w[0] == w[1]) {
            let at = src
                .get(w[0].start as usize..w[0].end as usize)
                .unwrap_or("?");
            out.push(format!("{}: `{at}` holds more than one name entry", b.name));
        }
    }
    if checked.diagnostics.is_empty() {
        for b in &checked.bodies {
            for (s, t) in b.types.iter().filter(|(_, t)| t.contains("<error>")) {
                let w = src.get(s.start as usize..s.end as usize).unwrap_or("?");
                out.push(format!("{}: `{w}` is {t} with no diagnostic", b.name));
            }
        }
    }
    Ok(out)
}

/// The step a case says owes its outcome.
fn owed(src: &str) -> Option<&str> {
    src.lines()
        .take_while(|l| l.starts_with("//"))
        .find_map(|l| l.strip_prefix("// owed: "))
}

fn cases(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        match p.is_dir() {
            true => cases(&p, out),
            false if p.extension().is_some_and(|e| e == "cp") => out.push(p),
            false => {}
        }
    }
}

fn check(ws: &mut Workspace, src: &str) -> CheckOnly {
    try_check(ws, src).unwrap_or_else(|e| panic!("{e}"))
}

/// `src` checked, or the panic it met; after a panic `ws` starts afresh.
fn try_check(ws: &mut Workspace, src: &str) -> Result<CheckOnly, String> {
    let file = FileId::new("program.cp");
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: src.into(),
    }]);
    let snapshot = ws.snapshot();
    match std::panic::catch_unwind(AssertUnwindSafe(|| snapshot.check_only(&file).unwrap())) {
        Ok(checked) => Ok(checked),
        Err(p) => {
            *ws = Workspace::closed_warm();
            let why = (p.downcast_ref::<String>().cloned())
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
            Err(format!("panicked: {}", why.unwrap_or_default()))
        }
    }
}

#[test]
fn every_case_meets_its_markers() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/check");
    let mut paths = Vec::new();
    cases(&dir, &mut paths);
    assert!(!paths.is_empty(), "no cases under {}", dir.display());
    let mut ws = Workspace::closed_warm();
    check(&mut ws, "print(1)\n");
    let mut failed = Vec::new();
    for p in &paths {
        let name = p.strip_prefix(&dir).unwrap().display().to_string();
        let src = std::fs::read_to_string(p).unwrap();
        let start = Instant::now();
        let checked = try_check(&mut ws, &src);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let missed = match &checked {
            Ok(c) => misses(&src, c).unwrap_or_else(|e| vec![e]),
            Err(e) => vec![e.clone()],
        };
        // A panic is never owed: no step's case may stand on one (check.md K0.5).
        let owed_step = owed(&src).filter(|_| checked.is_ok());
        let verdict = match (owed_step, missed.is_empty()) {
            (None, true) => "ok".to_string(),
            (Some(step), false) => format!("owed: {step}"),
            (None, false) => {
                let printed = checked
                    .as_ref()
                    .map(|c| c.printed(&src))
                    .unwrap_or_default();
                failed.push(format!("{name}:\n  {}\n{printed}", missed.join("\n  ")));
                "FAILED".to_string()
            }
            (Some(step), true) => {
                failed.push(format!("{name}: meets its markers; delete `owed: {step}`"));
                "FAILED".to_string()
            }
        };
        eprintln!("{ms:8.1} ms  {name}  {verdict}");
        if owed(&src).is_some() {
            missed.iter().for_each(|m| eprintln!("               {m}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The harness itself: a wrong type, a wrong resolution, a missing and an unmarked diagnostic
/// are each a miss, and a malformed marker is refused.
#[test]
fn the_harness_reports_each_kind_of_miss() {
    let mut ws = Workspace::closed_warm();
    let src = "fn add(a: Int, b: Int) -> Int:
    return a + b
//         ^ Bool
//             ^ resolves param a
//         ^^^^^ E0302
fn f():
    let x: Int = true
f()
";
    let checked = check(&mut ws, src);
    let missed = misses(src, &checked).unwrap();
    let has = |s: &str| missed.iter().any(|m| m.contains(s));
    assert!(has("`a` is Int, not Bool"), "{missed:?}");
    assert!(has("`b` is param b, not param a"), "{missed:?}");
    assert!(has("no E0302 at `a + b`"), "{missed:?}");
    assert!(has("unmarked"), "{missed:?}");
    assert!(markers("//  ^^^ Int\n").is_err());
    assert!(markers("x\n//  ^^^\n").is_err());
    assert!(markers("x\n//   ^^^ Int\n").is_err());
}

/// A name token resolved twice, as by a probe that kept its facts, is a miss (R1).
#[test]
fn a_token_resolved_twice_is_a_miss() {
    let src = "fn f(a: Int):\n    print(a)\nf(1)\n";
    let a = src.find("(a)").unwrap() as u32 + 1;
    let entry = (Span::new(a, a + 1), "param a".to_string());
    let body = |resolved| cpl_api::dev::CheckedBody {
        name: "fn f".to_string(),
        span: Span::new(0, src.find("f(1)").unwrap() as u32),
        types: Vec::new(),
        resolved,
        missing: Vec::new(),
    };
    let checked = |resolved| CheckOnly {
        diagnostics: Vec::new(),
        bodies: vec![body(resolved)],
    };
    let once = misses(src, &checked(vec![entry.clone()])).unwrap();
    assert!(once.is_empty(), "{once:?}");
    let twice = misses(src, &checked(vec![entry.clone(), entry])).unwrap();
    assert_eq!(twice, ["fn f: `a` holds more than one name entry"]);
}

/// S20 (check.md 0.3): parens nested 1000 deep give one "nested too deep" diagnostic and no
/// abort. A stack overflow aborts the process, so the case runs in `cpl-dev check`.
#[test]
fn s20_deep_nesting_does_not_abort() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/check/scenarios/s00-base.cp");
    let base = std::fs::read_to_string(base).unwrap();
    let deep = format!("add(total, {}1{})", "(".repeat(1000), ")".repeat(1000));
    assert!(base.contains("add(total, 1)"));
    let src = base.replace("add(total, 1)", &deep);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("s20");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("program.cp");
    std::fs::write(&file, src).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cpl-dev"))
        .args(["check", file.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let diags = stdout
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()));
    assert!(out.status.success(), "exit {:?}: {stdout}", out.status);
    assert_eq!(diags.count(), 1, "{stdout}");
    assert!(stdout.contains("too deep"), "{stdout}");
}
