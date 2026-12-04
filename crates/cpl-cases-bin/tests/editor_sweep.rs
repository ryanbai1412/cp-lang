//! Editor answers at every name of accepted corpus solutions (editor/testing.md):
//! `api.def-uses-roundtrip` holds at every name; `api.highlight-total` and
//! `api.hover-every-token` are ratcheted toward every name. A directive's name and `_` name
//! nothing, so they are not counted.
use cpl_api::{Change, Depth, FileId, Severity, Workspace};
use cpl_syntax::{LiteralWord, NodeKind, SyntaxToken, TokenKind};
use std::path::{Path, PathBuf};

/// Solutions in the sample, spread over the corpus by path.
const SOLUTIONS: usize = 96;
/// The least share of names with a highlight, and with a hover; they only go up.
const HIGHLIGHTED: f64 = 0.999;
const HOVERED: f64 = 0.999;

fn solutions() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/problems");
    let mut all: Vec<PathBuf> = (std::fs::read_dir(&root).unwrap())
        .map(|e| e.unwrap().path().join("port.cp"))
        .filter(|p| p.exists())
        .collect();
    all.sort();
    let step = all.len().div_ceil(SOLUTIONS).max(1);
    let read = |p: PathBuf| Some((p.clone(), std::fs::read_to_string(&p).ok()?));
    all.into_iter().step_by(step).filter_map(read).collect()
}

/// A name token, not `None`: that is a literal word, which editors color as `true` is.
fn names_something(t: &SyntaxToken) -> bool {
    t.kind() == TokenKind::Ident
        && LiteralWord::of(t.text()).is_none()
        && !matches!(
            t.parent().kind(),
            NodeKind::Directive | NodeKind::WildcardPat
        )
}

#[test]
fn slow_every_name_of_an_accepted_file_answers() {
    let mut ws = Workspace::closed();
    let file = FileId::new("sweep.cp");
    let (mut unlit, mut unhovered, mut broken) = (Vec::new(), Vec::new(), Vec::new());
    let (mut files, mut names) = (0, 0);
    for (path, src) in solutions() {
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: src.as_str().into(),
        }]);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let diags = api.diagnostics(Depth::Full).expect("not cancelled");
        if diags.iter().any(|d| d.severity == Severity::Error) {
            continue;
        }
        files += 1;
        let case = path.parent().unwrap().file_name().unwrap();
        let case = case.to_string_lossy();
        let lights = api.highlights().expect("not cancelled");
        for w in lights.windows(2) {
            let (a, b) = (w[0].range, w[1].range);
            if a.end > b.start {
                broken.push(format!("{case}: highlights {a:?} and {b:?} overlap"));
            }
        }
        for t in cpl_syntax::parse(&src)
            .root
            .tokens()
            .filter(names_something)
        {
            names += 1;
            let span = t.span();
            let line = src[..span.start as usize].matches('\n').count() + 1;
            let kind = format!("{:?}", t.parent().kind());
            let at = format!("{case}:{line} `{}` ({kind})", t.text());
            if !lights.iter().any(|h| h.range == span) {
                unlit.push((kind.clone(), at.clone()));
            }
            match api.hover(span.start).expect("not cancelled") {
                Some(h) if !h.title.is_empty() => {}
                Some(_) | None => unhovered.push((kind.clone(), at.clone())),
            }
            if let Some((named, decl)) = api.name_at(span.start).expect("not cancelled") {
                let uses = api.uses(&decl).expect("not cancelled");
                if !decl.std && !uses.iter().any(|u| u.range == named) {
                    broken.push(format!("{at}: not among its declaration's uses"));
                }
            }
        }
    }
    let share = |missed: &[(String, String)]| 1.0 - missed.len() as f64 / names.max(1) as f64;
    let (lit, hovered) = (share(&unlit), share(&unhovered));
    eprintln!(
        "sweep: {files} accepted files, {names} names, highlighted {:.1}%, hovered {:.1}%",
        100.0 * lit,
        100.0 * hovered
    );
    tally("no highlight", &unlit);
    tally("no hover", &unhovered);
    assert!(broken.is_empty(), "{}", broken.join("\n"));
    assert!(lit >= HIGHLIGHTED, "highlighted share fell below its floor");
    assert!(hovered >= HOVERED, "hovered share fell below its floor");
}

/// The misses by the syntax node holding the name, most first, each with its first example;
/// with `CPL_SWEEP_ALL` set, every miss too.
fn tally(what: &str, missed: &[(String, String)]) {
    if std::env::var_os("CPL_SWEEP_ALL").is_some() {
        for (_, at) in missed {
            eprintln!("{what}: {at}");
        }
    }
    let mut by: std::collections::BTreeMap<&str, (usize, &str)> = Default::default();
    for (kind, at) in missed {
        by.entry(kind).or_insert((0, at)).0 += 1;
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    for (kind, (n, first)) in by {
        eprintln!("{what}: {n} in {kind}, first {first}");
    }
}
