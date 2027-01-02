//! Check fixed populations by identity: fixing one case cannot buy a regression in another.
use super::*;
use catalogue::Case;
use cpl_diag::Span;
use std::ops::Range;

mod answers;
mod catalogue;
mod outputs;
mod sessions;
pub(super) mod slots;
mod snapshots;

fn check(ws: &mut Workspace, file: &FileId, text: &str) -> Vec<Diagnostic> {
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: text.into(),
    }]);
    ws.snapshot()
        .file(file)
        .unwrap()
        .diagnostics(Depth::Full)
        .unwrap()
}

pub(super) fn intersects(span: Span, target: &Range<usize>) -> bool {
    let (a, b) = (span.start as usize, span.end as usize);
    if a == b || target.is_empty() {
        a <= target.end && target.start <= b
    } else {
        a < target.end && target.start < b
    }
}

#[test]
fn spans_are_half_open_and_missing_tokens_are_points() {
    let target = 4..6;
    assert!(!intersects(Span::new(1, 4), &target));
    assert!(!intersects(Span::new(6, 8), &target));
    assert!(intersects(Span::new(5, 7), &target));
    assert!(intersects(Span::new(4, 4), &target));
    assert!(intersects(Span::new(4, 5), &(4..4)));
}

fn retained(errors: &[Diagnostic], at: &Range<usize>, code: &str) -> bool {
    errors
        .iter()
        .any(|d| d.severity == Severity::Error && d.code.0 == code && intersects(d.span, at))
}

#[test]
fn two_copies_of_the_first_error_are_not_recovery() {
    let first = Diagnostic::error(cpl_diag::Code("E0302"), Span::new(1, 2), "mismatch");
    let mut pair = vec![first.clone(), first];
    assert!(!retained(&pair, &(10..14), "E0302"));
    pair[1].span = Span::new(10, 13);
    assert!(!retained(&pair, &(10..14), "E0201"));
    assert!(retained(&pair, &(10..14), "E0302"));
}

#[test]
fn an_independent_error_survives_each_wrong_turn() {
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("two.cp");
    let tail = "\nfn unrelated() -> Int:\n    false\n";
    let valid = tail.replace("false", "1");
    let at = tail.find("false").unwrap();
    let alone = check(&mut ws, &file, tail);
    let code = alone
        .iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap()
        .code
        .0;
    assert!(retained(&alone, &(at..at + 5), code));
    let mut score = Score::default();
    for case in catalogue::matrix() {
        let second = case.broken.len() + at;
        let both = check(&mut ws, &file, &format!("{}{tail}", case.broken));
        let errors: Vec<_> = both
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        let detail = || {
            format!(
                "{:?}",
                errors
                    .iter()
                    .map(|d| (d.code.0, d.span))
                    .collect::<Vec<_>>()
            )
        };
        score.record(
            "second-kept",
            &case.id,
            retained(&both, &(second..second + 5), code),
            detail,
        );
        score.record(
            "two-causes",
            &case.id,
            errors.len() == 2
                && intersects(errors[0].span, &case.change)
                && intersects(errors[1].span, &(second..second + 5)),
            detail,
        );
        let after = check(&mut ws, &file, &format!("{}{valid}", case.good));
        assert!(
            !after.iter().any(|d| d.severity == Severity::Error),
            "{}: {after:?}",
            case.id
        );
    }
    score.finish("pairs");
}

#[derive(Default)]
struct Score {
    seen: BTreeSet<String>,
    bad: BTreeSet<String>,
    examples: BTreeMap<String, String>,
}

impl Score {
    fn record(&mut self, rule: &str, id: &str, ok: bool, example: impl FnOnce() -> String) {
        let key = format!("{rule}\t{id}");
        assert!(self.seen.insert(key.clone()), "duplicate {key}");
        if !ok {
            self.bad.insert(key);
            self.examples
                .entry(rule.into())
                .or_insert_with(|| format!("{id}: {}", example()));
        }
    }

    fn finish(self, name: &str) {
        assert!(!self.seen.is_empty());
        let mut rows = BTreeMap::<&str, (usize, usize)>::new();
        for key in &self.seen {
            let totals = rows.entry(key.split_once('\t').unwrap().0).or_default();
            totals.0 += usize::from(!self.bad.contains(key));
            totals.1 += 1;
        }
        let mut report = String::new();
        for (rule, (passed, total)) in rows {
            let example = self.examples.get(rule).map_or("", String::as_str);
            report += &format!("{rule}\t{passed}/{total}\t{example}\n");
        }
        eprint!("{report}");
        let out = repo().join("target/quality");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(format!("{name}.txt")), report).unwrap();
        std::fs::write(out.join(format!("{name}.seen.tsv")), table(&self.seen)).unwrap();
        let full = cpl_env::RECOVER_ALL.is_set();
        let file = format!("{name}.tsv");
        std::fs::write(out.join(&file), table(&self.bad)).unwrap();
        if full {
            return;
        }
        let feedback = std::fs::read_to_string(repo().join("tests/quality/feedback.tsv")).unwrap();
        let prefix = format!("{name}:");
        for row in feedback.lines().skip(1) {
            let (_, case) = row.rsplit_once('\t').expect("missing evidence column");
            if let Some(id) = case.strip_prefix(&prefix) {
                assert!(
                    self.seen.contains(&id.replacen(':', "\t", 1)),
                    "missing feedback case: {row}"
                );
            }
        }
        let metric = format!("diag-quality.{name}");
        let row = format!(
            "{metric} = {{ value = {}, direction = \"down\" }}",
            self.bad.len()
        );
        assert!(
            std::fs::read_to_string(repo().join("tests/metrics.toml"))
                .unwrap()
                .lines()
                .any(|s| s == row),
            "check measured debt: {row}"
        );
        check_failures(&file, &self.bad);
    }
}

pub(super) fn table(keys: &BTreeSet<String>) -> String {
    keys.iter().map(|k| format!("{k}\n")).collect()
}

pub(super) fn check_failures(file: &str, actual: &BTreeSet<String>) {
    let path = repo().join("tests/quality").join(file);
    let recorded = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let baseline: BTreeSet<_> = recorded.lines().map(str::to_string).collect();
    assert_eq!(
        recorded,
        table(&baseline),
        "{file}: unsorted or duplicate rows"
    );
    assert!(
        &baseline == actual,
        "{file}: new failures: {:?}; remove fixed: {:?}; actual at target/quality/{file}",
        actual.difference(&baseline).take(8).collect::<Vec<_>>(),
        baseline.difference(actual).take(8).collect::<Vec<_>>()
    );
}

fn gates(score: &mut Score, case: &Case, output: &Output, ws: &mut Workspace, file: &FileId) {
    let statement = case.statement();
    let first = output.errors().next();
    let example = || format!("{:?}", first.map(|d| (d.code.0, d.span, &d.message)));
    score.record("reported", &case.id, first.is_some(), example);
    score.record(
        "first-on-change",
        &case.id,
        first.is_some_and(|d| intersects(d.span, &case.change)),
        example,
    );
    score.record(
        "no-outside-statement",
        &case.id,
        output.errors().all(|d| intersects(d.span, &statement)),
        example,
    );
    for rule in RULES {
        if rule.outputs.contains(&output.family) {
            let causes = (rule.check)(output);
            score.record(rule.name, &case.id, causes.is_empty(), || causes.join(", "));
        }
    }
    for (i, d) in output.errors().enumerate() {
        for (j, fix) in d.fixes.iter().enumerate() {
            let id = format!("{}/{i}/{j}", case.id);
            let mut selected = d.clone();
            selected.fixes = vec![fix.clone()];
            let (fixed, n) = cpl_diag::splice_fixes(&case.broken, &[selected]);
            assert_eq!(n, 1, "{id}: not applicable");
            score.record("fix-restores", &id, fixed == case.good, || {
                fix.title.clone()
            });
            let after = check(ws, file, &fixed);
            score.record(
                "fix-checks",
                &id,
                !after.iter().any(|d| d.severity == Severity::Error),
                || fix.title.clone(),
            );
        }
    }
}

#[test]
fn typed_mistakes() {
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("typed.cp");
    let mut score = Score::default();
    let counter = "var counts = Counter<Int>()\ncounts.add(1, +1)\nprint(counts[1])\n";
    let diags = check(&mut ws, &file, counter);
    assert!(diags.is_empty(), "{diags:?}");
    score.record("clean", "syntax/counter", diags.is_empty(), || {
        format!("{diags:?}")
    });
    for case in catalogue::matrix()
        .into_iter()
        .chain(catalogue::solutions())
    {
        let before = check(&mut ws, &file, &case.good);
        if case.id.contains("/corpus/") {
            let clean = !before.iter().any(|d| d.severity == Severity::Error);
            score.record("valid-control", &case.id, clean, || format!("{before:?}"));
            if !clean {
                continue;
            }
        }
        assert!(
            !before.iter().any(|d| d.severity == Severity::Error),
            "{}: {:?}\n{}",
            case.id,
            before,
            case.good
        );
        let (diags, elsewhere) = shown(&mut ws, &file, &case.broken);
        let output = Output {
            family: Family::Typed,
            id: case.id.clone(),
            text: case.broken.clone(),
            seed: case.id.split('/').next().unwrap().into(),
            diags,
            elsewhere,
        };
        gates(&mut score, &case, &output, &mut ws, &file);
    }
    score.finish("typed");
}
