//! Editor replays: a sample of corpus solutions, each cut as if typed up to a point.
//!
//! Completion (`corpus.completion-replay`, editor/features/complete.md §6): cut just before a name
//! it reads, completion must offer the name the author wrote next, near the top.
//!
//! Signature help (`corpus.signature-replay`, editor/features/signature.md §3): cut just after a
//! call's `(` or `,`, it must show the signature the finished program's call shows.
use cpl_api::{Change, FileId, Workspace};
use cpl_syntax::{NodeKind, TokenKind};
use std::path::{Path, PathBuf};

/// Solutions in the sample, spread over the corpus by path.
const SOLUTIONS: usize = 12;
/// Sites per solution, spread over it.
const SITES: usize = 80;
/// Where a missed name ranks.
const MISSED: usize = cpl_api::MAX_ITEMS;

/// A name a solution reads: where it starts, and whether it is a member after `recv.`.
struct Site {
    at: usize,
    name: String,
    member: bool,
}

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

/// The names `src` reads: a bare name, a member, a written type's first name.
fn sites(src: &str) -> Vec<Site> {
    let file = cpl_syntax::parse(src);
    let reads = |t: &cpl_syntax::SyntaxToken| {
        let p = t.parent();
        let first = p.tokens().find(|f| !f.kind().is_trivia()).map(|f| f.span());
        matches!(p.kind(), NodeKind::NameRef | NodeKind::FieldExpr)
            || (p.kind() == NodeKind::PathType && first == Some(t.span()))
    };
    let all: Vec<Site> = (file.root.tokens())
        .filter(|t| t.kind() == TokenKind::Ident && reads(t))
        .map(|t| Site {
            at: t.span().start as usize,
            name: t.text().to_string(),
            member: t.parent().kind() == NodeKind::FieldExpr,
        })
        .collect();
    let step = all.len().div_ceil(SITES).max(1);
    all.into_iter().step_by(step).collect()
}

#[derive(Default)]
struct Tally {
    ranks: Vec<usize>,
    misses: Vec<String>,
}

impl Tally {
    fn rate(&self, within: usize) -> f64 {
        let hits = self.ranks.iter().filter(|&&r| r < within).count();
        hits as f64 / self.ranks.len().max(1) as f64
    }

    fn median(&self) -> usize {
        let mut r = self.ranks.clone();
        r.sort();
        r.get(r.len() / 2).copied().unwrap_or(MISSED)
    }

    fn line(&self, what: &str) -> String {
        format!(
            "{what}: {} sites, offered {:.1}%, top-1 {:.1}%, top-5 {:.1}%, median rank {}",
            self.ranks.len(),
            100.0 * self.rate(MISSED),
            100.0 * self.rate(1),
            100.0 * self.rate(5),
            self.median() + 1
        )
    }
}

/// Replays the sample's members (else its bare names) with `typed` chars of each name written.
fn replay(typed: usize, member: bool) -> Tally {
    let mut tally = Tally::default();
    let mut ws = Workspace::closed();
    let file = FileId::new("replay.cp");
    for (path, src) in solutions() {
        for s in sites(&src).into_iter().filter(|s| s.member == member) {
            let written = s
                .name
                .char_indices()
                .nth(typed)
                .map_or(s.name.len(), |(i, _)| i);
            let cut = s.at + written;
            ws.apply(vec![Change::SetText {
                file: file.clone(),
                text: src[..cut].into(),
            }]);
            let snapshot = ws.snapshot();
            let items = (snapshot.file(&file).unwrap().complete(cut as u32))
                .expect("not cancelled")
                .items;
            let rank = items.iter().position(|c| c.label == s.name);
            tally.ranks.push(rank.unwrap_or(MISSED));
            if rank.is_none() {
                let line = src[..s.at].matches('\n').count() + 1;
                let start = src[..s.at].rfind('\n').map_or(0, |i| i + 1);
                let top: Vec<_> = items.iter().take(5).map(|c| c.label.as_str()).collect();
                tally.misses.push(format!(
                    "{}:{line}: `{}` in `{}‸`; offered {top:?}",
                    path.parent()
                        .unwrap()
                        .file_name()
                        .unwrap()
                        .to_string_lossy(),
                    s.name,
                    src[start..cut].trim_start()
                ));
            }
        }
    }
    tally
}

/// What a replay must keep reaching: a ratchet that only goes up, toward complete.md §6's target.
struct Floor {
    offered: f64,
    top5: f64,
    median: usize,
}

/// Members, asked right after the `.` that triggers completion.
const MEMBER: Floor = Floor {
    offered: 0.97,
    top5: 0.44,
    median: 8,
};
/// Bare names, asked at their first keystroke. With nothing typed a bare name is asked only on
/// demand, from a list cut at `MAX_ITEMS`, so that is not measured.
const BARE: Floor = Floor {
    offered: 0.97,
    top5: 0.89,
    median: 1,
};

fn meets(t: &Tally, what: &str, floor: &Floor) -> bool {
    eprintln!("{}", t.line(what));
    let ok =
        t.rate(MISSED) >= floor.offered && t.rate(5) >= floor.top5 && t.median() < floor.median;
    if !ok {
        for m in t.misses.iter().take(60) {
            eprintln!("  {m}");
        }
    }
    ok
}

#[test]
fn slow_completion_offers_the_name_written_next() {
    let member = meets(&replay(0, true), "member, after `.`", &MEMBER);
    let bare = meets(&replay(1, false), "bare, 1 char typed", &BARE);
    assert!(member && bare, "completion replay fell below its floor");
}

/// A call's `(` or `,` in `src`: where it ends, the cut signature help is asked at.
fn call_sites(src: &str) -> Vec<usize> {
    let file = cpl_syntax::parse(src);
    let in_call = |t: &cpl_syntax::SyntaxToken| {
        let p = t.parent();
        p.kind() == NodeKind::ArgList && p.parent().is_some_and(|c| c.kind() == NodeKind::CallExpr)
    };
    let all: Vec<usize> = (file.root.tokens())
        .filter(|t| matches!(t.kind(), TokenKind::LParen | TokenKind::Comma) && in_call(t))
        .map(|t| t.span().end as usize)
        .collect();
    let step = all.len().div_ceil(SITES).max(1);
    all.into_iter().step_by(step).collect()
}

/// The signatures `file` shows at `at`, the active one first.
fn signatures(ws: &Workspace, file: &FileId, at: usize) -> Vec<String> {
    let help = (ws.snapshot().file(file).unwrap().signature_at(at as u32)).expect("not cancelled");
    let mut labels: Vec<String> = help.map_or(Vec::new(), |h| {
        let mut s = h.signatures;
        s.rotate_left(h.active_signature as usize);
        s.into_iter().map(|s| s.label).collect()
    });
    labels.dedup();
    labels
}

/// Of the calls the finished program shows a signature for, the share that shows it, among the
/// overloads of its name, when cut there: a ratchet that only goes up.
const SIGNATURE_FLOOR: f64 = 0.99;
/// Of those, the share whose active signature is the finished call's: a ratchet that only goes
/// up, toward check api.signature-active's 98% (signature.md §3). An overload told apart only
/// by an argument not yet typed is what it misses.
const ACTIVE_FLOOR: f64 = 0.959;

#[test]
fn slow_signature_help_shows_the_finished_calls_signature() {
    let mut ws = Workspace::closed();
    let file = FileId::new("replay.cp");
    let (mut calls, mut shown, mut active, mut misses) = (0, Vec::new(), Vec::new(), Vec::new());
    for (path, src) in solutions() {
        let set = |ws: &mut Workspace, text: &str| {
            ws.apply(vec![Change::SetText {
                file: file.clone(),
                text: text.into(),
            }])
        };
        set(&mut ws, &src);
        let sites = call_sites(&src);
        calls += sites.len();
        let finished: Vec<_> = (sites.iter())
            .map(|&at| signatures(&ws, &file, at))
            .collect();
        for (at, want) in sites.into_iter().zip(finished) {
            let Some(want) = want.into_iter().next() else {
                continue;
            };
            set(&mut ws, &src[..at]);
            let got = signatures(&ws, &file, at);
            shown.push(got.contains(&want));
            active.push(got.first() == Some(&want));
            if got.first() != Some(&want) {
                let line = src[..at].matches('\n').count() + 1;
                let name = path
                    .parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy();
                misses.push(format!("{name}:{line}: want `{want}`, got {got:?}"));
            }
        }
    }
    let share = |of: &[bool]| of.iter().filter(|&&s| s).count() as f64 / of.len().max(1) as f64;
    let (rate, active) = (share(&shown), share(&active));
    eprintln!(
        "signature: {calls} call sites, {} answered when finished, {:.1}% of those when cut, {:.1}% active",
        shown.len(),
        100.0 * rate,
        100.0 * active
    );
    for m in misses.iter().take(60) {
        eprintln!("  {m}");
    }
    assert!(
        rate >= SIGNATURE_FLOOR && active >= ACTIVE_FLOOR,
        "signature replay fell below its floor"
    );
}

/// Declarations renamed per solution, spread over it.
const RENAMES: usize = 8;
/// The least share renamed and back (navigation.md §5). Only goes up.
const RENAME_FLOOR: f64 = 1.0;
/// A name no solution writes, in the case its declaration's kind is written in: a type
/// renamed to a lower-case name would read as `<` and `>` in `Dsu<v>()`, which rename refuses.
fn fresh(old: &str) -> &'static str {
    match old.starts_with(|c: char| c.is_ascii_uppercase()) {
        true => "RenamedHere",
        false => "renamed_here",
    }
}

/// `edits` written over `text`.
fn applied(text: &str, edits: &[cpl_api::Edit]) -> String {
    let mut out = text.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.start as usize..e.range.end as usize, &e.text);
    }
    out
}

/// Rename (`corpus.rename`, editor/features/navigation.md §4): a declaration renamed to a fresh
/// name and back gives the solution again.
#[test]
fn slow_rename_and_back_gives_the_solution_again() {
    let mut ws = Workspace::closed();
    let file = FileId::new("replay.cp");
    let set = |ws: &mut Workspace, text: &str| {
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: text.into(),
        }])
    };
    let (mut tried, mut misses) = (0, Vec::new());
    for (path, src) in solutions() {
        assert!(!src.contains("renamed_here") && !src.contains("RenamedHere"));
        set(&mut ws, &src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let declares = |at: u32| {
            let decl = api.declaration_at(at).expect("not cancelled");
            decl.and_then(|d| d.at).is_some_and(|(_, s)| s.start == at)
        };
        let names = cpl_syntax::parse(&src).root.tokens();
        let declared: Vec<(usize, String)> = (names.filter(|t| t.kind() == TokenKind::Ident))
            .filter(|t| declares(t.span().start))
            .map(|t| (t.span().start as usize, t.text().to_string()))
            .collect();
        let step = declared.len().div_ceil(RENAMES).max(1);
        let name = path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy();
        for (at, old) in declared.into_iter().step_by(step) {
            tried += 1;
            let line = src[..at].matches('\n').count() + 1;
            let mut miss = |what: String| misses.push(format!("{name}:{line}: `{old}` {what}"));
            set(&mut ws, &src);
            let snapshot = ws.snapshot();
            let api = snapshot.file(&file).unwrap();
            let decl = api.declaration_at(at as u32).unwrap().unwrap();
            let fresh = fresh(&old);
            let edits = match api.rename(&decl, fresh).expect("not cancelled") {
                Ok(edits) => edits,
                Err(e) => {
                    miss(format!("refused: {e:?}"));
                    continue;
                }
            };
            let renamed = applied(&src, &edits);
            let before = edits.iter().filter(|e| e.range.end as usize <= at).count();
            set(&mut ws, &renamed);
            let snapshot = ws.snapshot();
            let api = snapshot.file(&file).unwrap();
            let moved = at + (fresh.len() - old.len()) * before;
            let decl = api.declaration_at(moved as u32).unwrap().unwrap();
            match api.rename(&decl, &old).expect("not cancelled") {
                Ok(back) if applied(&renamed, &back) == src => {}
                Ok(_) => miss("renamed back differs".into()),
                Err(e) => miss(format!("back refused: {e:?}")),
            }
        }
    }
    eprintln!(
        "rename: {} of {tried} renamed and back",
        tried - misses.len()
    );
    for m in &misses {
        eprintln!("  {m}");
    }
    let done = (tried - misses.len()) as f64 / tried.max(1) as f64;
    assert!(
        done >= RENAME_FLOOR,
        "{done:.3} renamed and back, under {RENAME_FLOOR}"
    );
}
