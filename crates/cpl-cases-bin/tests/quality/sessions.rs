//! Incremental answers vs a fresh open, not just crash tests. Always query
//! answers before undo: otherwise a lazy implementation never sees the damage.
use super::*;
use cpl_api::{Completions, Highlight, Hover, SignatureHelp};
use cpl_diag::registry::{cause, Cause};

#[path = "insertions.rs"]
mod insertions;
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
    let mut snap = ws.snapshot();
    if snap
        .file(&file)
        .is_none_or(|api| api.text().as_ref() != src)
    {
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: src.into(),
        }]);
        snap = ws.snapshot();
    }
    let api = snap.file(&file).unwrap();
    assert_eq!(api.text().as_ref(), src);
    let diagnostics = api.diagnostics(Depth::Full).unwrap();
    let at = at as u32;
    let mut hover = api.hover(at).unwrap();
    if let Some(decl) = hover.as_mut().and_then(|h| h.decl.as_mut()) {
        assert_eq!(decl.revision, snap.revision());
        decl.revision = 0; // identity across snapshots excludes the freshness stamp
    }
    let state = State {
        diagnostics,
        completions: api.complete(at).unwrap(),
        hover,
        signature: api.signature_at(at).unwrap(),
        highlights: api.highlights().unwrap(),
    };
    state.check_ranges(src);
    state
}

impl State {
    fn check_ranges(&self, src: &str) {
        let valid = |s: Span| {
            assert!(
                src.get(s.start as usize..s.end as usize).is_some(),
                "invalid UTF-8 range {s:?} in {src:?}"
            );
        };
        for d in &self.diagnostics {
            assert_ne!(d.code, cpl_diag::codes::INTERNAL, "{d:?}: {src:?}");
            valid(d.span);
            for label in &d.labels {
                valid(label.span);
            }
            for fix in &d.fixes {
                for (span, _) in &fix.edits {
                    valid(*span);
                }
            }
        }
        for item in &self.completions.items {
            valid(item.insert.0);
            for (span, _) in &item.edits {
                valid(*span);
            }
        }
        if let Some(h) = &self.hover {
            valid(h.range);
        }
        for h in &self.highlights {
            valid(h.range);
        }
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

#[test]
fn saving_an_indexed_update_operand_is_not_itself_a_move() {
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("update.cp");
    let mut errors = |src: &str| {
        check(&mut ws, &file, src)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| (d.code.0, d.span.start as usize))
            .collect::<Vec<_>>()
    };
    let broken = "var a = [3, 4]\na[0] min= a";
    assert_eq!(errors(broken), [("E0302", broken.len() - 1)]);
    let later = format!("{broken}\nlet saved = a\nprint(a)");
    assert_eq!(
        errors(&later),
        [
            ("E0302", broken.len() - 1),
            ("E0608", later.find("print").unwrap())
        ]
    );
    let read = "fn add_len(n: Int, xs: List<Int>) -> Int = n + xs.len
var a = [3, 4]
var b = [1, 2]
a[0] add_len= b
print(b)";
    assert!(errors(read).is_empty());
    let take = read.replace("xs:", "var xs:");
    assert_eq!(errors(&take), [("E0608", take.find("print").unwrap())]);
}

/// Indicators, not suppression policy: a later keystroke can change the
/// meaning of an earlier name. Count the two directions independently.
#[test]
fn typing_contest_solutions() {
    let mut score = Score::default();
    let mut causes = BTreeMap::new();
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
            // Count the failing frame once, even when two codes appear.
            let mut measure = |rule, relevant: &[&Diagnostic], allowed| {
                let ok = relevant.len() <= allowed;
                score.record(rule, &id, ok, || format!("{:?}", relevant[0].message));
                if !ok {
                    let codes: BTreeSet<_> = relevant.iter().map(|d| d.code).collect();
                    let absent = codes.iter().filter(|&&c| cause(c) == Cause::Absent).count();
                    let class = if absent == 0 {
                        "wrong"
                    } else if absent == codes.len() {
                        "absent"
                    } else {
                        "mixed"
                    };
                    let codes = codes.iter().map(|c| c.0).collect::<Vec<_>>().join("+");
                    let row = causes
                        .entry((rule, class, codes))
                        .or_insert((0, id.clone()));
                    row.0 += 1;
                }
            };
            if ch == '\n' {
                measure("finished-line", &errors, 0);
            } else {
                let (local, away): (Vec<_>, Vec<_>) = errors
                    .into_iter()
                    .partition(|d| d.span.start as usize >= line);
                measure("away", &away, 0);
                measure("local-cascade", &local, 1);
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
    let mut report = String::from("rule\tcause\tcodes\tframes\tfirst\n");
    for ((rule, class, codes), (count, first)) in causes {
        report += &format!("{rule}\t{class}\t{codes}\t{count}\t{first}\n");
    }
    std::fs::write(repo().join("target/quality/typing-causes.tsv"), report).unwrap();
}

fn clean(state: &State) -> bool {
    !state
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
}

fn has_mismatch_at(state: &State, target: &Range<usize>) -> bool {
    state.diagnostics.iter().any(|d| {
        d.severity == Severity::Error
            && d.code == cpl_diag::codes::TYPE_MISMATCH
            && d.span == Span::new(target.start as u32, target.end as u32)
    })
}

/// Equal byte lengths keep the untouched diagnostic, labels and edits comparable
/// even when the unfinished construct comes first.
fn aligned(broken: &str, fixed: &str) -> (String, String) {
    let width = broken.len().max(fixed.len());
    let pad = |text: &str| format!("{text}{}\n", " ".repeat(width - text.len()));
    (pad(broken), pad(fixed))
}

#[test]
fn an_unfinished_construct_does_not_hide_an_independent_mistake() {
    use cpl_diag::codes::*;
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("mixed.cp");
    let mut errors = |text: &str| {
        check(&mut ws, &file, text)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>()
    };
    for row in cpl_diag::REGISTRY
        .iter()
        .filter(|row| cause(row.code) == Cause::Absent)
    {
        let (unfinished, complete) = aligned(row.trigger, row.fix);
        for (code, mistake, correct) in [
            (
                TYPE_MISMATCH,
                "fn bad() -> Int = false",
                "fn bad() -> Int = 1",
            ),
            (UNRESOLVED_NAME, "print(no_such_name)", "print(1)"),
            (
                EXPECTED_EXPR,
                "print(1 + if true: 1 else: 0)",
                "print(1 + (if true: 1 else: 0))",
            ),
        ] {
            assert_eq!(cause(code), Cause::Wrong);
            let (mistake, correct) = aligned(mistake, correct);
            for order in ["before", "after"] {
                let id = format!("{}/{}/{order}", row.code.0, code.0);
                let join = |a: &str, b: &str| {
                    if order == "before" {
                        format!("{a}{b}")
                    } else {
                        format!("{b}{a}")
                    }
                };
                assert!(errors(&join(&complete, &correct)).is_empty(), "{id}");
                let original = errors(&join(&complete, &mistake));
                assert!(
                    matches!(&original[..], [d] if d.code == code),
                    "{id}: {original:?}"
                );
                let both = errors(&join(&unfinished, &mistake));
                let only_absent = errors(&join(&unfinished, &correct));
                assert!(
                    matches!(&only_absent[..], [d] if d.code == row.code),
                    "{id}: {only_absent:?}"
                );
                assert!(both.contains(&original[0]), "lost mistake {id}: {both:?}");
                assert!(
                    both.contains(&only_absent[0]),
                    "lost omission {id}: {both:?}"
                );
                assert_eq!(both.len(), 2, "cascade {id}: {both:?}");
                assert!(errors(&join(&complete, &correct)).is_empty(), "repair {id}");
            }
        }
    }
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
                if name != "chain" {
                    assert!(rank.is_some(), "{id} stopped offering {want}");
                }
                if let Some(item) = rank.map(|r| &current.completions.items[r]) {
                    let ((a, b), replacement) = (
                        (item.insert.0.start as usize, item.insert.0.end as usize),
                        &item.insert.1,
                    );
                    assert!(a <= at && at <= b && text.get(a..b).is_some(), "{id}");
                    let mut edits = item.edits.clone();
                    edits.push(item.insert.clone());
                    let accepted = cpl_diag::splice(&text, edits).unwrap();
                    let token = if name == "prefix" { at - 2 } else { at };
                    let intended = format!("{}{want}{}", &text[..token], &text[at..]);
                    score.record(
                        "accept",
                        &id,
                        accepted == intended && item.edits.is_empty(),
                        || accepted.clone(),
                    );
                    if item.edits.is_empty() {
                        let end = a + replacement.len();
                        assert_eq!(
                            observe(&mut ws, &accepted, end),
                            observe(&mut Workspace::closed_warm(), &intended, token + want.len()),
                            "after accepting {want} in {id}"
                        );
                        assert_eq!(current, observe(&mut ws, &text, at), "undo accept {id}");
                    }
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
            let planted: Vec<_> = text
                .match_indices("false")
                .map(|(i, s)| i..i + s.len())
                .collect();
            assert_eq!(planted.len(), n);
            score.record(
                "background-count",
                &id,
                away.len() == n && planted.iter().all(|span| has_mismatch_at(&current, span)),
                || format!("{away:?}"),
            );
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
            assert_eq!(fresh, observe(&mut ws, &good, at));
            compare_cursors(&mut ws, damaged, &[0, mid, damaged.len(), 0]);
            assert_eq!(fresh, observe(&mut ws, &good, at), "undo {damaged:?}");
        }
        breaks.truncate(breaks.len() - table.seeds.len());
    }
}

fn compare_cursors(ws: &mut Workspace, text: &str, cursors: &[usize]) {
    let mut fresh = Workspace::closed_warm();
    let mut expected = BTreeMap::new();
    for &at in cursors.iter().rev() {
        expected
            .entry(at)
            .or_insert_with(|| observe(&mut fresh, text, at));
    }
    let first = &expected[&cursors[0]];
    let mut revision = None;
    for &at in cursors {
        let current = observe(ws, text, at);
        let now = ws.snapshot().revision();
        assert_eq!(
            now,
            *revision.get_or_insert(now),
            "cursor move changed revision"
        );
        assert_eq!(expected[&at], current, "cursor {at} in {text:?}");
        assert_eq!(
            first.diagnostics, current.diagnostics,
            "cursor changed full check"
        );
        assert_eq!(
            first.highlights, current.highlights,
            "cursor changed highlights"
        );
    }
}

#[test]
fn edit_inside_tokens_then_undo_around_a_real_error() {
    let mut ws = Workspace::closed_warm();
    let prefix = "fn broken() -> Int:\n    false\n";
    for (marked, insert) in [
        ("let total = 1\nprint(to‸tal)", "t"),
        ("print(\"ca‸fe\")", "λ"),
        ("print(\"e‸\")", "\u{301}"),
        ("print(\"an‸swer\")", "\""),
        ("// com‸ment\nprint(1)", "\r\n// "),
        ("print(1)\r‸\nprint(2)", "\r"),
        ("print(abs(‸1))", "false, "),
        ("print([1, 2].ma‸p(x => x))", "."),
    ] {
        let before = format!("{prefix}{}\n", marked.replace('‸', ""));
        let start = prefix.len() + marked.find('‸').unwrap();
        let original = observe(&mut ws, &before, start);
        let errors: Vec<_> = original
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{before:?}: {errors:?}");
        assert_eq!(errors[0].code, cpl_diag::codes::TYPE_MISMATCH);
        let mut edited = before.clone();
        edited.insert_str(start, insert);
        let end = start + insert.len();
        let anchor = prefix.find("false").unwrap();
        compare_cursors(&mut ws, &edited, &[end, anchor, start, edited.len(), end]);
        let after = observe(&mut ws, &edited, end);
        assert!(
            after.diagnostics.contains(errors[0]),
            "{edited:?}: {after:?}"
        );
        assert_eq!(
            original,
            observe(&mut ws, &before, start),
            "undo {edited:?}"
        );
        assert_eq!(after, observe(&mut ws, &edited, end), "redo {edited:?}");
    }
}
