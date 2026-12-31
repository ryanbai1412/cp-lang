//! Editor answers at every name of accepted corpus solutions (editor/testing.md):
//! `api.def-uses-roundtrip` holds at every name; `api.highlight-total` and
//! `api.hover-every-token` are ratcheted toward every name. A directive's name and `_` name
//! nothing, so they are not counted. Readers on many threads answer as one does
//! (`api.parallel-agree`).
use cpl_api::{Change, Depth, FileId, Severity, Workspace};
use cpl_syntax::{LiteralWord, NodeKind, SyntaxToken, TokenKind};
use std::path::{Path, PathBuf};

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Solutions in the sample, spread over the corpus by path.
const SOLUTIONS: usize = 96;
/// The least share of names with a highlight, and with a hover; they only go up.
const HIGHLIGHTED: f64 = 0.9995;
const HOVERED: f64 = 0.9995;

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
    let mut ws = Workspace::closed_warm();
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

/// Each read the editor names agrees with the binder scope alone says it meets, where scope
/// alone decides (check.md §6.5, K7a): the oracle that `resolve(item)` replays.
#[test]
fn slow_every_read_names_the_binder_its_scope_meets() {
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("sweep.cp");
    let (mut differ, mut reads) = (Vec::new(), 0);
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
        let case = path.parent().unwrap().file_name().unwrap();
        let case = case.to_string_lossy();
        let line = |at: u32| src[..at as usize].matches('\n').count() + 1;
        for m in cpl_syntax::scope::meets(&cpl_syntax::parse(&src).root) {
            reads += 1;
            let (read, binder) = (m.read.span(), m.binder.span());
            let named = api.name_at(read.start).expect("not cancelled");
            let got = named
                .as_ref()
                .and_then(|(_, d)| d.at.as_ref())
                .map(|(_, s)| *s);
            if got != Some(binder) {
                differ.push(format!(
                    "{case}:{} `{}` meets line {}, names {:?}",
                    line(read.start),
                    m.read.text(),
                    line(binder.start),
                    got.map(|s| line(s.start)),
                ));
            }
        }
    }
    eprintln!("scope: {reads} reads, {} differ", differ.len());
    assert!(differ.is_empty(), "{}", differ.join("\n"));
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

/// Every answer `snapshot` gives for `file` at `names`, each asked in `order`, listed by name.
fn answers(
    snapshot: &cpl_api::Snapshot,
    file: &FileId,
    names: &[u32],
    order: &[usize],
) -> Vec<String> {
    let api = snapshot.file(file).unwrap();
    let now = "not cancelled";
    let mut out = vec![String::new(); names.len()];
    for &i in order {
        let at = names[i];
        out[i] = format!(
            "{:?} {:?} {:?} {:?}",
            api.hover(at).expect(now),
            api.name_at(at).expect(now),
            api.declaration_at(at).expect(now),
            api.signature_at(at).expect(now),
        );
    }
    out.push(format!(
        "{:?}\n{:?}\n{:?}\n{:?}",
        api.diagnostics(Depth::Full).expect(now),
        api.highlights().expect(now),
        api.outline().expect(now),
        api.folds().expect(now),
    ));
    out
}

/// Readers on many threads answer as one reader does (check api.parallel-agree, core.md 6): on
/// the sample, a fresh snapshot asked by `THREADS` threads at once, each in its own order so
/// they meet on the same queries, gives every thread the answers of a serial run.
/// The sample's solutions the parallel check takes: every `PARALLEL_EVERY`-th.
const PARALLEL_EVERY: usize = 8;

#[test]
fn slow_concurrent_readers_answer_as_one_does() {
    const THREADS: usize = 4;
    let file = FileId::new("sweep.cp");
    let mut differ = Vec::new();
    for (path, src) in solutions().into_iter().step_by(PARALLEL_EVERY) {
        let names: Vec<u32> = (cpl_syntax::parse(&src).root.tokens())
            .filter(names_something)
            .map(|t| t.span().start)
            .collect();
        let fresh = || {
            let mut ws = Workspace::closed_warm();
            ws.apply(vec![Change::SetText {
                file: file.clone(),
                text: src.as_str().into(),
            }]);
            ws
        };
        let forward: Vec<usize> = (0..names.len()).collect();
        let serial = answers(&fresh().snapshot(), &file, &names, &forward);
        let ws = fresh();
        let snapshot = ws.snapshot();
        let got: Vec<Vec<String>> = std::thread::scope(|sc| {
            let jobs: Vec<_> = (0..THREADS)
                .map(|k| {
                    let (snapshot, names, file) = (snapshot.clone(), &names, &file);
                    let mut order: Vec<usize> = (0..names.len()).collect();
                    order.rotate_left(k * names.len() / THREADS);
                    if k % 2 == 1 {
                        order.reverse();
                    }
                    sc.spawn(move || answers(&snapshot, file, names, &order))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let case = path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy();
        for (k, answers) in got.iter().enumerate() {
            if let Some(i) = (0..serial.len()).find(|&i| answers[i] != serial[i]) {
                let at = names
                    .get(i)
                    .map_or("the file".into(), |n| format!("offset {n}"));
                differ.push(format!(
                    "{case}: thread {k} at {at}:\n  {}\n  serial: {}",
                    answers[i], serial[i]
                ));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// Every corpus solution, dealt to `HOVER_SHARDS` tests nextest runs side by side.
const HOVER_SHARDS: usize = 4;

/// No hover names an internal id: over every name of every corpus solution, no title or type
/// shows a key's `@` place or a `u32::MAX` sentinel (a domain once showed as
/// `program@4294967295.0#0`).
fn no_hover_shows_an_internal_id(shard: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/problems");
    let mut all: Vec<PathBuf> = (std::fs::read_dir(&root).unwrap())
        .map(|e| e.unwrap().path().join("port.cp"))
        .filter(|p| p.exists())
        .collect();
    all.sort();
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("hover.cp");
    let (mut hovers, mut bad) = (0, Vec::new());
    for path in all.into_iter().skip(shard).step_by(HOVER_SHARDS) {
        let Ok(src) = std::fs::read_to_string(&path) else {
            continue;
        };
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: src.as_str().into(),
        }]);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let case = path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy();
        for t in cpl_syntax::parse(&src)
            .root
            .tokens()
            .filter(names_something)
        {
            let Some(h) = api.hover(t.span().start).expect("not cancelled") else {
                continue;
            };
            hovers += 1;
            let shown = format!("{} {}", h.title, h.ty.as_deref().unwrap_or(""));
            if shown.contains("4294967295") || h.ty.as_deref().is_some_and(|ty| ty.contains('@')) {
                bad.push(format!("{case} at {}: {shown}", t.span().start));
            }
        }
    }
    assert!(hovers > 0, "no hover");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn slow_no_hover_shows_an_internal_id_0() {
    no_hover_shows_an_internal_id(0);
}

#[test]
fn slow_no_hover_shows_an_internal_id_1() {
    no_hover_shows_an_internal_id(1);
}

#[test]
fn slow_no_hover_shows_an_internal_id_2() {
    no_hover_shows_an_internal_id(2);
}

#[test]
fn slow_no_hover_shows_an_internal_id_3() {
    no_hover_shows_an_internal_id(3);
}
