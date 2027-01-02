//! Incremental answers vs a fresh open, not just crash tests. Always query
//! answers before undo: otherwise a lazy implementation never sees the damage.
use super::*;
use cpl_api::{Completions, Highlight, Hover, SignatureHelp};

#[path = "paths.rs"]
mod paths;

#[derive(PartialEq, Eq)]
struct State {
    diagnostics: Vec<Diagnostic>,
    completions: Completions,
    hover: Option<Hover>,
    signature: Option<SignatureHelp>,
    highlights: Vec<Highlight>,
}

fn observe(ws: &mut Workspace, src: &str, at: usize) -> State {
    assert!(src.is_char_boundary(at));
    let file = FileId::new("session.cp");
    let diagnostics = check(ws, &file, src);
    let snap = ws.snapshot();
    let api = snap.file(&file).unwrap();
    let at = at as u32;
    let mut hover = api.hover(at).unwrap();
    if let Some(decl) = hover.as_mut().and_then(|h| h.decl.as_mut()) {
        assert_eq!(decl.revision, snap.revision());
        decl.revision = 0; // identity across snapshots excludes the freshness stamp
    }
    State {
        diagnostics,
        completions: api.complete(at).unwrap(),
        hover,
        signature: api.signature_at(at).unwrap(),
        highlights: api.highlights().unwrap(),
    }
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let labels: Vec<_> = self
            .completions
            .items
            .iter()
            .take(5)
            .map(|c| &c.label)
            .collect();
        f.debug_struct("State")
            .field("diagnostics", &self.diagnostics)
            .field("top five", &labels)
            .field("hover", &self.hover.as_ref().map(|h| &h.title))
            .field("signature", &self.signature)
            .field("highlights", &self.highlights.len())
            .finish()
    }
}

/// Indicators, not suppression policy: a later keystroke can change the
/// meaning of an earlier name. Count the two directions independently.
#[test]
fn typing_contest_solutions() {
    let mut score = Score::default();
    let mut times = Vec::new();
    for name in ["ccc20s1", "atcoder_dp_e", "cf1984e"] {
        let path = repo().join(format!("corpus/problems/{name}/port.cp"));
        let file = std::fs::read_to_string(path).unwrap();
        let src = file
            .lines()
            .skip_while(|l| l.starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let mut ws = Workspace::closed_warm();
        let expected = observe(&mut Workspace::closed_warm(), &src, src.len());
        assert!(clean(&expected), "{name}: {expected:?}");
        for (pos, ch) in src.char_indices() {
            let end = pos + ch.len_utf8();
            let prefix = &src[..end];
            let start = std::time::Instant::now();
            let diagnostics = if end == src.len()
                || cpl_env::RECOVER_ALL.is_set()
                || matches!(ch, '(' | ',' | '.' | '\n')
            {
                let state = observe(&mut ws, prefix, end);
                if end == src.len() {
                    assert_eq!(expected, state, "{name}");
                }
                state.diagnostics
            } else {
                check(&mut ws, &FileId::new("session.cp"), prefix)
            };
            times.push(start.elapsed());
            let id = format!("{name}:{end}");
            let line = prefix.rfind('\n').map_or(0, |i| i + 1);
            let errors: Vec<_> = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            let why = || format!("{:?}", errors.first().map(|d| (d.code.0, &d.message)));
            if ch == '\n' {
                score.record("finished-line", &id, errors.is_empty(), why);
            } else {
                let local = errors
                    .iter()
                    .filter(|d| d.span.start as usize >= line)
                    .count();
                score.record("away", &id, local == errors.len(), why);
                score.record("local-cascade", &id, local <= 1, why);
            }
        }
    }
    times.sort();
    eprintln!(
        "{} typing states; p95 {:?}, max {:?}",
        times.len(),
        times[times.len() * 95 / 100],
        times.last()
    );
    score.finish("typing");
}

fn clean(state: &State) -> bool {
    !state
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
}

#[test]
fn editing_elsewhere_never_hides_a_real_error() {
    let mut ws = Workspace::closed_warm();
    let mut score = Score::default();
    for c in catalogue::matrix()
        .into_iter()
        .filter(|c| c.id.ends_with("/assignment"))
    {
        let saved = observe(&mut ws, &c.broken, c.change.start);
        let original = saved
            .diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
            .unwrap();
        let mut text = c.broken.clone();
        for (i, add) in ["\nfn other(", "n: Int) -> Int:\n", "    n + ", "1\n"]
            .iter()
            .enumerate()
        {
            text.push_str(add);
            let edited = observe(&mut ws, &text, text.len());
            let first = edited
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Error);
            score.record(
                "real-error-first",
                &format!("{}/{i}", c.id),
                Some(original) == first,
                || format!("{first:?}"),
            );
        }
        assert_eq!(
            saved,
            observe(&mut ws, &c.broken, c.change.start),
            "undo {}",
            c.id
        );
        let repaired = observe(&mut ws, &c.good, c.change.start);
        assert!(clean(&repaired), "{}", c.id);
        assert_eq!(
            repaired,
            observe(&mut Workspace::closed_warm(), &c.good, c.change.start),
            "repair {}",
            c.id
        );
    }
    score.finish("editing");
}

#[test]
fn local_answers_survive_up_to_three_broken_bodies() {
    let mut ws = Workspace::closed_warm();
    let mut score = Score::default();
    let cases = [
        ("chain", "print(xs.‸.sum())", "map"),
        ("prefix", "print(xs.ma‸.sum())", "map"),
        ("field", "print(xs.‸)", "len"),
        ("signature", "print(abs(‸1))", ""),
        ("hover", "print(‸xs.len)", ""),
        ("lambda", "print(xs.map(i => ‸).sum())", "i"),
    ];
    for (name, marked, want) in cases {
        let source = format!("let xs = [1, 2, 3]\n{marked}\n");
        let at = source.find('‸').unwrap();
        let source = source.replace('‸', "");
        let background = |count: usize| {
            (0..3)
                .map(|i| {
                    let value = if i < count { "false" } else { "1" };
                    format!("fn damage{i}() -> Int:\n    {value}\n")
                })
                .collect::<String>()
        };
        let intact = format!("{source}{}", background(0));
        let reference = observe(&mut ws, &intact, at);
        if name == "signature" {
            assert!(reference.signature.is_some());
        }
        if name == "hover" {
            assert!(reference.hover.is_some());
        }
        for n in 0..=3 {
            let text = format!("{source}{}", background(n));
            let current = observe(&mut ws, &text, at);
            let id = format!("{name}/{n}");
            if !want.is_empty() {
                let rank = current
                    .completions
                    .items
                    .iter()
                    .position(|c| c.label == want);
                score.record("top-five", &id, rank.is_some_and(|r| r < 5), || {
                    format!("{want}: {rank:?}")
                });
                if let Some(item) = rank.map(|r| &current.completions.items[r]) {
                    let ((a, b), replacement) = (
                        (item.insert.0.start as usize, item.insert.0.end as usize),
                        &item.insert.1,
                    );
                    assert!(a <= at && at <= b && text.get(a..b).is_some(), "{id}");
                    let mut accepted = text.clone();
                    accepted.replace_range(a..b, replacement);
                    let token = if name == "prefix" { at - 2 } else { at };
                    let intended = format!("{}{want}{}", &text[..token], &text[at..]);
                    score.record(
                        "accept",
                        &id,
                        accepted == intended && item.edits.is_empty(),
                        || accepted,
                    );
                }
            }
            score.record(
                "completion-stable",
                &id,
                current.completions == reference.completions,
                || "different list".into(),
            );
            score.record(
                "signature-stable",
                &id,
                current.signature == reference.signature,
                || "different signature".into(),
            );
            score.record(
                "hover-stable",
                &id,
                current.hover == reference.hover,
                || "different hover".into(),
            );
            let local = |s: &State| {
                s.highlights
                    .iter()
                    .filter(|h| h.range.start < source.len() as u32)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            score.record(
                "highlight-stable",
                &id,
                local(&current) == local(&reference),
                || "different highlights".into(),
            );
            let errors = current
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error);
            let (here, away): (Vec<_>, Vec<_>) =
                errors.partition(|d| d.span.start < source.len() as u32);
            score.record("background-count", &id, away.len() == n, || {
                format!("{away:?}")
            });
            score.record("at-most-one-local", &id, here.len() <= 1, || {
                format!("{here:?}")
            });
        }
        assert_eq!(reference, observe(&mut ws, &intact, at), "undo {name}");
    }
    score.finish("damage");
}

#[test]
fn undo_hostile_edits_restores_every_surface() {
    let mut ws = Workspace::closed_warm();
    let mut breaks = vec![
        String::new(),
        " \t\n".into(),
        "\r\n".into(),
        "\r".into(),
        "(".repeat(128),
        format!("let {} = 0", "x".repeat(2000)),
        "\"unterminated".into(),
        "/*\n".into(),
        "// e\u{301} λ\r\n".into(),
        "a.b()..c()".into(),
        "let x = 1\nlet x = 1\n".into(),
        "fn f(x: ?Int".into(),
    ];
    for table in TABLES {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/seeded/{}.cp", table.name));
        let good = std::fs::read_to_string(path).unwrap();
        let at = good.find("print(").unwrap() + 6;
        let fresh = observe(&mut Workspace::closed_warm(), &good, at);
        assert!(clean(&fresh));
        for seed in table.seeds {
            breaks.push(good.replacen(seed.old, seed.new, 1));
        }
        for damaged in &breaks {
            let mid = damaged
                .char_indices()
                .nth(damaged.chars().count() / 2)
                .map_or(0, |p| p.0);
            for cursor in [0, mid, damaged.len()] {
                assert_eq!(fresh, observe(&mut ws, &good, at));
                let _ = observe(&mut ws, damaged, cursor);
                assert_eq!(
                    fresh,
                    observe(&mut ws, &good, at),
                    "undo {damaged:?} at {cursor}"
                );
            }
        }
        breaks.truncate(breaks.len() - table.seeds.len());
    }
}
