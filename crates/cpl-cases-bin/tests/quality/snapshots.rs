//! Render candidates outside the checkout's expectations. A change to either
//! the source or the answer invalidates the reader's verdict.
use super::*;
use std::fmt::Write;
use std::fs;

#[path = "reports.rs"]
mod feedback;
#[path = "rubric.rs"]
mod rubric;
use rubric::Rubric;

fn reports() -> Vec<Case> {
    let mut cases = feedback::examples();
    for table in TABLES {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/seeded/{}.cp", table.name));
        let good = fs::read_to_string(path).unwrap();
        for seed in table.seeds {
            let mut case = Case::new(
                format!("{}/{}", table.name, seed.name),
                &good,
                good.find(seed.old).unwrap(),
                seed.old,
                seed.new,
            );
            case.change = seed.target(&case.broken);
            cases.push(case);
        }
    }
    for (id, src, old, new) in [
        (
            "inference/none",
            "var x: ?Int = None\ndebug(x)\n",
            "x: ?Int",
            "x",
        ),
        (
            "optional-drop/debug",
            "let a: ?Int = None\ndebug(a?.abs ?? 0)\n",
            "a?.abs ?? 0",
            "a?.abs",
        ),
        ("trait/show", "let b = true\nprint(yes(b))\n", "yes(b)", "b"),
        (
            "domain/index",
            "domain I = 0..3\ndomain J = 0..3\nlet xs: [I]Int = read()\nprint(xs[I(1)])\n",
            "I(1)",
            "J(1)",
        ),
        ("syntax/true", "if true:\n    print(1)\n", "true", "True"),
    ] {
        cases.push(Case::new(id.into(), src, src.find(old).unwrap(), old, new));
    }
    cases
}

fn warnings(ws: &mut Workspace, file: &FileId, rubric: &mut Rubric) -> Vec<(String, String)> {
    let mut score = Score::default();
    let mut rows = Vec::new();
    for (kind, good, old, new, target) in [
        (
            "append",
            "var ans = \"\"\nfor c in \"abc\":\n    ans.push(c)\nprint(ans)\n",
            "ans.push(c)",
            "ans += c",
            "ans += c",
        ),
        (
            "read-order",
            "@!multitest\nvar n = 0\nvar k = 0\nn = read()\nk = read()\nprint(n + k)\n",
            "n = read()\nk = read()\nprint(n + k)",
            "print(n + k)\nn = read()\nk = read()",
            "n + k",
        ),
    ] {
        let id = format!("warning/{kind}");
        let broken = good.replacen(old, new, 1);
        let start = broken.find(target).unwrap();
        let at = start..start + target.len();
        let before = check(ws, file, good);
        let after = check(ws, file, &broken);
        assert!(
            before
                .iter()
                .chain(&after)
                .all(|d| d.severity != Severity::Error),
            "{id}: {before:?} {after:?}"
        );
        let warning = |d: &Diagnostic| d.severity == Severity::Warning;
        assert!(!before.iter().any(warning), "{id}: {before:?}");
        let hit = after.iter().any(|d| warning(d) && intersects(d.span, &at));
        score.record("warning-on-target", &id, hit, || format!("{after:?}"));
        rubric.record(&id, None, &[("warning-on-target", Some(hit))]);
        let shown = cpl_api::render_diagnostics(&after, "case.cp", &broken);
        let text = format!(
            "cell: {id}\nfrom: feedback (candidate warning, not a spec violation)\n--- program ---\n{broken}--- shown ---\n{shown}--- control ---\n{good}--- gates ---\nwarning-on-target: {hit}\n"
        );
        rows.push((id, text));
    }
    score.finish("warnings");
    rows
}

fn runtime(ws: &mut Workspace, file: &FileId, rubric: &mut Rubric) -> Vec<(String, String)> {
    use cpl_api::{Cancel, Limits, RunEnd, RunInput};
    let mut rows = Vec::new();
    for info in cpl_diag::registry::REGISTRY
        .iter()
        .filter(|i| i.mode == "run")
    {
        let mut run = |source: &str| {
            let diags = check(ws, file, source);
            assert!(
                !diags.iter().any(|d| d.severity == Severity::Error),
                "{diags:?}"
            );
            let program = ws.snapshot().program(file).unwrap().unwrap();
            let input = RunInput {
                stdin: info.input.as_bytes().to_vec(),
                limits: Limits {
                    steps: 100_000_000,
                    output: 1 << 20,
                },
            };
            program.run(input, &Cancel::default()).end
        };
        let RunEnd::Trap { code, message, at } = run(info.trigger) else {
            panic!("{} did not trap", info.code.0);
        };
        assert_eq!(code, info.code.0);
        assert!(
            !message.trim().is_empty() && !message.contains("<error>"),
            "{message}"
        );
        assert!(
            matches!(run(info.fix), RunEnd::Exit(0)),
            "{code}: broken control"
        );
        let (source, s) = at.unwrap_or_else(|| panic!("{code}: missing trap location"));
        let located = &source == file
            && s.start < s.end
            && info.trigger.get(s.start as usize..s.end as usize).is_some();
        assert!(located, "{code}: {source:?} {s:?}");
        let target = format!("{}..{}", s.start, s.end);
        let id = format!("runtime/{code}");
        rubric.record(
            &id,
            None,
            &[
                ("trap-code", Some(code == info.code.0)),
                ("trap-location", Some(located)),
            ],
        );
        let text = format!(
            "cell: {id}\nfrom: registry\n--- program ---\n{}--- input ---\n{}--- trap message ---\n{message}\n--- intended ---\n{}--- gates ---\ncode: {code}\nlocation: {target}\ncontrol exits: true\n",
            info.trigger, info.input, info.fix
        );
        rows.push((id, text));
    }
    assert!(!rows.is_empty());
    rows
}

// The editor only returns errors in its own file. Ask the compiler as well:
// a diagnostic on a library default can otherwise disappear from review.
fn build_locations(
    ws: &Workspace,
    file: &FileId,
    case: &Case,
    shown: &[Diagnostic],
    score: &mut Score,
) {
    let build = ws.snapshot().build(file, &Build::default()).unwrap();
    let errors = build.err().unwrap_or_default();
    let mut built = Vec::new();
    for d in errors.iter() {
        let Some(at) = &d.at else {
            panic!("{}: no location for {}", case.id, d.message);
        };
        let span = at.span;
        assert_eq!(at.file, "program", "{}: {}", case.id, d.message);
        assert!(
            case.broken
                .get(span.start as usize..span.end as usize)
                .is_some(),
            "{}: {at:?}",
            case.id
        );
        built.push((span.start, span.end, d.diagnostic().code));
    }
    let mut visible: Vec<_> = shown
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.span.start, d.span.end, d.code))
        .collect();
    built.sort();
    visible.sort();
    score.record(
        "build-locations",
        &case.id,
        !built.is_empty() && built == visible,
        || format!("build: {built:?}, shown: {visible:?}"),
    );
}

fn render(
    ws: &mut Workspace,
    file: &FileId,
    case: &Case,
    score: &mut Score,
    rubric: &mut Rubric,
) -> String {
    let before = check(ws, file, &case.good);
    assert!(
        !before.iter().any(|d| d.severity == Severity::Error),
        "{}: {before:?}",
        case.id
    );
    let diags = check(ws, file, &case.broken);
    build_locations(ws, file, case, &diags, score);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let shown = cpl_api::render_diagnostics(&diags, "case.cp", &case.broken);
    let cpl_cli::Invocation::Report(mut args) =
        cpl_cli::Args::parse(&["check".into(), "case.cp".into()]).unwrap()
    else {
        unreachable!()
    };
    // `read` normally fills this after loading the file into the snapshot.
    args.files = vec![("case.cp".into(), Ok(()))];
    let report = cpl_cli::report(&args, &ws.snapshot());
    let exit = if errors.is_empty() {
        cpl_cli::Exit::Ok
    } else {
        cpl_cli::Exit::Errors
    };
    assert_eq!(report.exit(), exit, "{}", case.id);
    assert_eq!(report.stderr(), shown.as_bytes(), "{}", case.id);
    assert_eq!(
        report.json().at(&["view", "panel"]).as_str(),
        Some(shown.as_str()),
        "{}",
        case.id
    );
    let mut out = format!(
        "cell: {}\ntarget: {}..{} (bytes)\n--- program ---\n{}--- shown ---\n{shown}--- intended ---\n{}--- fixes ---\n",
        case.id, case.change.start, case.change.end, case.broken, case.good
    );
    let mut offered = 0;
    let mut restored = false;
    let mut all_clean = true;
    let mut all_restored = true;
    for (i, d) in errors.iter().enumerate() {
        for (j, fix) in d.fixes.iter().enumerate() {
            offered += 1;
            let mut one = (*d).clone();
            one.fixes = vec![fix.clone()];
            let (after, n) = cpl_diag::splice_fixes(&case.broken, &[one]);
            assert_eq!(n, 1, "{}", case.id);
            let clean = !check(ws, file, &after)
                .iter()
                .any(|d| d.severity == Severity::Error);
            let id = format!("{}/{i}/{j}", case.id);
            restored |= after == case.good;
            all_clean &= clean;
            all_restored &= after == case.good;
            score.record("fix-checks", &id, clean, || fix.title.clone());
            score.record("fix-restores", &id, after == case.good, || {
                fix.title.clone()
            });
            writeln!(
                out,
                "{}: {} (restores: {}, checks: {clean})",
                d.code.0,
                fix.title,
                after == case.good
            )
            .unwrap();
            if after != case.good {
                writeln!(out, "{}", after.trim_end_matches('\n')).unwrap();
            }
        }
    }
    if offered == 0 {
        out.push_str("none\n");
    }
    if feedback::requires_repair(&case.id) {
        score.record("repair-offered", &case.id, restored, || {
            format!("{offered} fixes")
        });
    }
    let located = errors
        .first()
        .is_some_and(|d| intersects(d.span, &case.change));
    let details = || {
        format!(
            "target {:?}, errors: {:?}",
            case.change,
            errors.iter().map(|d| d.span).collect::<Vec<_>>()
        )
    };
    score.record("reported", &case.id, !errors.is_empty(), details);
    score.record("first-on-change", &case.id, located, details);
    score.record("only-error", &case.id, errors.len() == 1, details);
    writeln!(
        out,
        "--- gates ---\nreported: {}\nfirst-on-change: {located}\nonly-error: {}",
        !errors.is_empty(),
        errors.len() == 1
    )
    .unwrap();
    let output = Output {
        family: Family::Typed,
        seed: case.id.split_once('/').unwrap().0.to_owned(),
        id: case.id.clone(),
        text: case.broken.clone(),
        diags,
        // build_locations has required every diagnostic to belong to this file.
        elsewhere: Vec::new(),
    };
    rubric.record(
        &case.id,
        Some(&output),
        &[
            ("first-on-change", Some(located)),
            ("fix-checks", (offered > 0).then_some(all_clean)),
            ("fix-restores", (offered > 0).then_some(all_restored)),
        ],
    );
    out
}

fn verdict(row: &str, expected: &str) -> Result<&'static str, &'static str> {
    let parts: Vec<_> = row.split('\t').collect();
    let [fingerprint, status, reviewer, date, reason] = parts.as_slice() else {
        return Err("expected fingerprint, status, reviewer, date, reason");
    };
    if *fingerprint != expected {
        return Err("output or card changed; remove stale verdict and review again");
    }
    if reviewer.trim().is_empty() || reason.trim().is_empty() || date.trim().is_empty() {
        return Err("reviewer, date and reason required");
    }
    match *status {
        "approved" => Ok("approved"),
        "rejected" => Ok("rejected"),
        _ => Err("expected approved or rejected"),
    }
}

#[test]
fn verdicts_belong_to_the_exact_text_read() {
    let rubric = Rubric::parse("a\tx\tHelp\tNo cascade\tfirst-on-change");
    let changed = Rubric::parse("a\tx\tName the value\tNo cascade\tfirst-on-change");
    let original = rubric.kinds["x"].fingerprint("original");
    assert_eq!(original, "a4e8945731f682a8"); // shared with test_reader_batch.py
    for status in ["approved", "rejected"] {
        let row = format!("{original}\t{status}\treader\t2027-01-02\twhy");
        assert_eq!(verdict(&row, &original), Ok(status));
        assert!(verdict(&row, &rubric.kinds["x"].fingerprint("changed")).is_err());
        assert!(verdict(&row, &changed.kinds["x"].fingerprint("original")).is_err());
        assert!(verdict(row.trim_end_matches("why"), &original).is_err());
        assert!(verdict(&row.replace(status, "maybe"), &original).is_err());
    }
}

#[test]
fn exact_diagnostic_snapshots() {
    let root = repo().join("tests/quality");
    let dir = root.join("snapshots");
    let out = repo().join("target/quality/snapshots");
    fs::create_dir_all(&out).unwrap();
    let reviews = fs::read_to_string(root.join("reviews.tsv")).unwrap();
    let mut pending = BTreeMap::new();
    for line in reviews.lines().filter(|l| !l.starts_with('#')) {
        let (id, review) = line
            .split_once('\t')
            .expect("review must start with case id");
        assert!(
            pending.insert(id, review).is_none(),
            "duplicate review {id}"
        );
    }
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("case.cp");
    let mut expected = BTreeSet::new();
    let mut changed = Vec::new();
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut index = String::new();
    let cards = fs::read_to_string(root.join("cards.tsv")).unwrap();
    let mut rubric = Rubric::parse(&cards);
    let mut reached = BTreeSet::new();
    let mut approved = BTreeSet::new();
    let probes = warnings(&mut ws, &file, &mut rubric);
    let traps = runtime(&mut ws, &file, &mut rubric);
    let mut score = Score::default();
    let named = reports();
    feedback::subtraction(&mut ws, &file, &named, &mut score);
    feedback::reroot(&mut ws, &file, &mut score);
    let diagnostics: Vec<_> = catalogue::matrix()
        .into_iter()
        .chain(named)
        .map(|case| {
            let text = render(&mut ws, &file, &case, &mut score, &mut rubric);
            (case.id, text)
        })
        .collect();
    for (id, candidate) in diagnostics.into_iter().chain(traps).chain(probes) {
        let name = format!("{}.snap", id.replace('/', "--"));
        let kind = id.split_once('/').unwrap().0;
        let card = &rubric.kinds[kind];
        let family = card.family;
        let stamp = card.fingerprint(&candidate);
        reached.insert(kind.to_owned());
        assert!(expected.insert(name.clone()), "duplicate {name}");
        fs::write(out.join(&name), &candidate).unwrap();
        let status = pending.remove(id.as_str()).map_or("unreviewed", |r| {
            verdict(r, &stamp).unwrap_or_else(|e| panic!("{id}: {e}"))
        });
        *counts.entry(status).or_default() += 1;
        if status == "approved" {
            approved.insert(family);
        }
        writeln!(index, "{id}\t{stamp}\t{status}\t{family}").unwrap();
        if fs::read_to_string(dir.join(&name)).ok().as_ref() != Some(&candidate) {
            changed.push(name);
        }
    }
    fs::write(out.with_file_name("review.tsv"), index).unwrap();
    score.finish("reader");
    assert_eq!(
        reached,
        rubric.kinds.keys().map(|k| k.to_string()).collect(),
        "card without a snapshot"
    );
    eprintln!(
        "rubric: {}/{} families have an approved example",
        approved.len(),
        rubric
            .kinds
            .values()
            .map(|c| c.family)
            .collect::<BTreeSet<_>>()
            .len()
    );
    rubric.finish();
    assert!(
        pending.is_empty(),
        "reviews for removed cases: {:?}",
        pending.keys()
    );
    if dir.exists() {
        for entry in fs::read_dir(dir).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(expected.contains(&name), "orphan snapshot {name}");
        }
    }
    eprintln!(
        "snapshots: {}/{} unchanged, {counts:?}",
        expected.len() - changed.len(),
        expected.len()
    );
    assert!(
        changed.is_empty(),
        "inspect target/quality/snapshots vs tests/quality/snapshots: {:?}",
        changed.iter().take(12).collect::<Vec<_>>()
    );
}
