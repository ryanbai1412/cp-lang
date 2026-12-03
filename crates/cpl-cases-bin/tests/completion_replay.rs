//! Completion replay (`corpus.completion-replay`, editor/features/complete.md §6): a sample of
//! corpus solutions, each cut just before a name it reads, as if typed up to there; completion at
//! the cut must offer the name the author wrote next, near the top.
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

/// Replays the sample with `typed` chars of each name written: the tallies for bare names and
/// members.
fn replay(typed: usize) -> (Tally, Tally) {
    let (mut bare, mut member) = (Tally::default(), Tally::default());
    let mut ws = Workspace::closed();
    let file = FileId::new("replay.cp");
    for (path, src) in solutions() {
        for s in sites(&src) {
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
            let tally = if s.member { &mut member } else { &mut bare };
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
    (bare, member)
}

/// What a replay must keep reaching: a ratchet that only goes up, toward complete.md §6's target.
struct Floor {
    offered: f64,
    top5: f64,
    median: usize,
}

/// Members, asked right after the `.` that triggers completion.
const MEMBER: Floor = Floor {
    offered: 0.79,
    top5: 0.12,
    median: 69,
};
/// Bare names, asked at their first keystroke. With nothing typed a bare name is asked only on
/// demand, from a list cut at `MAX_ITEMS`, so that is not measured.
const BARE: Floor = Floor {
    offered: 0.95,
    top5: 0.87,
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
    let member = meets(&replay(0).1, "member, after `.`", &MEMBER);
    let bare = meets(&replay(1).0, "bare, 1 char typed", &BARE);
    assert!(member && bare, "completion replay fell below its floor");
}
