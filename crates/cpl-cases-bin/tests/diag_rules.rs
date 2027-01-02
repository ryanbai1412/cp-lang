//! The rules every diagnostic meets (handbook/guidelines/errors-checklist.md), run over every
//! diagnostic the seeded mistakes give: the recovery mutants, the habit programs and the
//! catalogue's triggers. One table of rules, one collector of outputs. A rule is one row: its
//! name, the checklist rule it checks, the outputs it holds over and a function from one output
//! to the causes it breaks the rule by. The run prints the score (outputs that break no rule of
//! those that show a diagnostic) and each rule's failures grouped by cause, largest first, so the
//! largest group is the next fix. Each rule's count is a ratchet in `tests/metrics.toml`
//! (`diag-rule.NAME`): it may only go down. `tests/quality/rules.tsv` also pins which
//! programs fail each rule, so an improvement elsewhere cannot mask a regression.
//!
//! The mutants are a sample drawn by the frozen seed of `tests/mutations.toml`, not by the
//! commit, so a count moves only when a diagnostic does; `CPL_RECOVER_ALL` runs every mutant and
//! ratchets nothing.
//!
//! `seeded_tables_give_one_error_per_change` runs the hand-made tables under `tests/seeded/`: a
//! working program and named changes, every subset of which is a cell with its intended errors.

use cpl_api::dev::Build;
use cpl_api::{Change, Depth, Diagnostic, FileId, LineIndex, Severity, Workspace};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

mod mutants;
mod quality;
use mutants::{fnv, kinds, ratchet, repo, Frozen, Rng};

#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Mutants of each damage kind in the sample.
const PER_KIND: usize = 40;

/// Where an output is from. A rule names the families it holds over; the editor's cards (hover,
/// completion detail, signature) join here as families of their own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Family {
    /// A corpus solution with one structured damage.
    Mutant,
    /// A habit program: one spelling from another language.
    Habit,
    /// A registered code's trigger.
    Trigger,
    Typed,
}

const ALL: &[Family] = &[
    Family::Mutant,
    Family::Habit,
    Family::Trigger,
    Family::Typed,
];
/// The families whose program holds exactly one mistake.
const ONE_MISTAKE: &[Family] = &[Family::Mutant, Family::Habit, Family::Typed];

/// Everything one broken program shows.
struct Output {
    family: Family,
    /// What was seeded: the damage kind, the habit's key, the code triggered.
    seed: String,
    /// Which program: enough to run it again.
    id: String,
    text: String,
    /// The file's diagnostics, as the editor shows them.
    diags: Vec<Diagnostic>,
    /// Diagnostics the build of the program places outside its file: `CODE in FILE`.
    elsewhere: Vec<String>,
}

impl Output {
    fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diags.iter().filter(|d| d.severity == Severity::Error)
    }
}

struct Rule {
    name: &'static str,
    /// The checklist rule it checks.
    cites: &'static str,
    outputs: &'static [Family],
    /// The causes `Output` breaks the rule by; none when it meets it.
    check: fn(&Output) -> Vec<String>,
}

const RULES: &[Rule] = &[
    Rule {
        name: "identical-mismatch",
        cites: "R6",
        outputs: ALL,
        check: |o| {
            each(o, |_, d| {
                let (expected, found) = quality::slots::pair(&d.message)?;
                (found == expected).then(|| found.to_owned())
            })
        },
    },
    Rule {
        name: "verbose-mismatch",
        cites: "R6",
        outputs: ALL,
        check: |o| {
            each(o, |_, d| {
                quality::slots::verbose_mismatch(&d.message).then(|| d.message.clone())
            })
        },
    },
    Rule {
        name: "invalid-range",
        cites: "R2",
        outputs: ALL,
        check: |o| {
            each(o, |o, d| {
                std::iter::once(d.span)
                    .chain(d.labels.iter().map(|l| l.span))
                    .chain(d.fixes.iter().flat_map(|f| f.edits.iter().map(|e| e.0)))
                    .find(|s| o.text.get(s.start as usize..s.end as usize).is_none())
                    .map(|s| format!("{}..{}", s.start, s.end))
            })
        },
    },
    Rule {
        name: "shows-error-type",
        cites: "R6",
        outputs: ALL,
        check: |o| {
            each(o, |_, d| {
                said(d).any(|t| t.contains("<error>")).then(String::new)
            })
        },
    },
    Rule {
        name: "shows-type-variable",
        cites: "R6",
        outputs: ALL,
        check: |o| {
            each(o, |o, d| {
                let var = |w: &str| {
                    w.len() > 1 && w.starts_with('T') && w[1..].bytes().all(|b| b.is_ascii_digit())
                };
                not_written(o, d).find(|w| var(w)).map(str::to_string)
            })
        },
    },
    Rule {
        name: "shows-placeholder",
        cites: "R6",
        outputs: ALL,
        // A `match`'s missing patterns are written with `_` (E0314).
        check: |o| {
            each(o, |o, d| {
                (d.code.0 != "E0314" && not_written(o, d).any(|w| w == "_")).then(String::new)
            })
        },
    },
    Rule {
        name: "shows-internal-name",
        cites: "R7",
        outputs: ALL,
        check: |o| {
            each(o, |o, d| {
                // A type variable is `shows-type-variable`'s.
                let named = |w: &str| {
                    w.len() > 1
                        && w.starts_with(|c: char| c.is_ascii_uppercase())
                        && !w[1..].bytes().all(|b| b.is_ascii_digit())
                };
                (not_written(o, d).find(|w| named(w) && !public().contains(*w))).map(str::to_string)
            })
        },
    },
    Rule {
        name: "shows-internal-code",
        cites: "R13",
        outputs: ALL,
        check: |o| each(o, |_, d| (d.code.0 == "E9999").then(String::new)),
    },
    Rule {
        name: "first-error-no-help",
        cites: "R8",
        outputs: ALL,
        check: |o| {
            (o.errors().next().filter(|d| d.help_line().is_none()))
                .map(|d| d.code.0.to_string())
                .into_iter()
                .collect()
        },
    },
    Rule {
        name: "advises-todo",
        cites: "R7",
        outputs: ALL,
        check: |o| {
            each(o, |_, d| {
                let advice = (d.help.iter().map(String::as_str))
                    .chain(d.fixes.iter().map(|f| f.title.as_str()));
                advice
                    .into_iter()
                    .any(|t| t.contains("= todo"))
                    .then(String::new)
            })
        },
    },
    Rule {
        name: "several-errors-one-line",
        cites: "R1",
        outputs: ALL,
        check: |o| {
            let lines = LineIndex::new(o.text.as_str());
            let mut by_line: BTreeMap<u32, BTreeSet<&str>> = BTreeMap::new();
            let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
            for d in o.errors() {
                let line = lines.line_of(d.span.start);
                by_line.entry(line).or_default().insert(d.code.0);
                *counts.entry(line).or_default() += 1;
            }
            (by_line.iter())
                .filter(|(line, _)| counts[*line] > 1)
                .map(|(_, codes)| codes.iter().copied().collect::<Vec<_>>().join("+"))
                .collect()
        },
    },
    Rule {
        name: "several-errors-one-mistake",
        cites: "R1",
        outputs: ONE_MISTAKE,
        check: |o| {
            let codes: BTreeSet<&str> = o.errors().map(|d| d.code.0).collect();
            (o.errors().count() > 1)
                .then(|| codes.into_iter().collect::<Vec<_>>().join("+"))
                .into_iter()
                .collect()
        },
    },
    Rule {
        name: "error-outside-the-file",
        cites: "R3",
        outputs: ALL,
        check: |o| o.elsewhere.clone(),
    },
];

/// The causes of each diagnostic `f` faults, as `CODE` or `CODE what`.
fn each(o: &Output, f: fn(&Output, &Diagnostic) -> Option<String>) -> Vec<String> {
    (o.diags.iter())
        .filter_map(|d| {
            let what = f(o, d)?;
            let sep = if what.is_empty() { "" } else { " " };
            Some(format!("{}{sep}{what}", d.code.0))
        })
        .collect()
}

/// Every text `d` shows.
fn said(d: &Diagnostic) -> impl Iterator<Item = &str> {
    std::iter::once(d.message.as_str())
        .chain(d.notes.iter().map(String::as_str))
        .chain(d.help.iter().map(String::as_str))
        .chain(d.labels.iter().map(|l| l.message.as_str()))
        .chain(d.fixes.iter().map(|f| f.title.as_str()))
}

/// The words of the code `d` quotes (between backticks) that the program does not hold: what
/// the compiler wrote, not the user.
fn not_written<'a>(o: &'a Output, d: &'a Diagnostic) -> impl Iterator<Item = &'a str> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let written: BTreeSet<&str> = o.text.split(|c| !word(c)).collect();
    said(d)
        .flat_map(|t| t.split('`').skip(1).step_by(2))
        .filter(|quote| !o.text.contains(quote))
        // A string in the quoted code is text, not a name.
        .flat_map(|quote| quote.split('"').step_by(2))
        .flat_map(move |code| code.split(move |c| !word(c)))
        .filter(move |w| !w.is_empty() && !written.contains(w))
}

/// The names a message may show: what std documents, and the language's own.
fn public() -> &'static BTreeSet<String> {
    static NAMES: OnceLock<BTreeSet<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let docs = Workspace::closed().snapshot().std_docs();
        let docs = docs.expect("not cancelled").expect("std documents");
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut names: BTreeSet<String> = (docs.iter())
            .flat_map(|m| m.items.iter())
            .flat_map(|i| [i.name.as_str(), i.signature.as_str(), i.doc.as_str()])
            .flat_map(|t| t.split(move |c| !word(c)))
            .map(str::to_string)
            .collect();
        names.extend(cpl_syntax::KEYWORDS.iter().map(|k| k.to_string()));
        names
    })
}

/// What `text` shows as `file`.
fn shown(ws: &mut Workspace, file: &FileId, text: &str) -> (Vec<Diagnostic>, Vec<String>) {
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: text.into(),
    }]);
    let snapshot = ws.snapshot();
    let api = snapshot.file(file).expect("the file is in the workspace");
    let diags = api.diagnostics(Depth::Full).expect("not cancelled");
    let mut elsewhere = Vec::new();
    if diags.iter().any(|d| d.severity == Severity::Error) {
        if let Ok(Err(built)) = snapshot.build(file, &Build::default()) {
            for d in built.iter() {
                let code = d.code().unwrap_or("a refusal");
                let stage = format!("{:?}", d.stage).to_lowercase();
                match &d.at {
                    Some(at) if at.file == "program" => {}
                    Some(at) => elsewhere.push(format!("{code} in {}", at.file)),
                    None => elsewhere.push(format!("{code} of {stage} with no place")),
                }
            }
        }
    }
    (diags, elsewhere)
}

/// The broken programs: `(family, seed, id, text)`.
fn programs() -> Vec<(Family, String, String, String)> {
    let mut out = Vec::new();
    let frozen = Frozen::read();
    let (corpus, kinds) = (frozen.corpus(), kinds());
    let full = cpl_env::RECOVER_ALL.is_set();
    for kind in &kinds {
        let all: Vec<(usize, usize, String)> = (corpus.iter().enumerate())
            .flat_map(|(i, (path, src))| {
                let texts = frozen.mutants(path, src, kind).into_iter().enumerate();
                texts.map(move |(k, text)| (i, k, text))
            })
            .collect();
        let picks: BTreeSet<usize> = if full {
            (0..all.len()).collect()
        } else {
            let mut r = Rng(frozen.seed ^ fnv(&[kind.name.as_bytes()]));
            r.pick(all.len(), PER_KIND).into_iter().collect()
        };
        for (j, (i, k, text)) in all.into_iter().enumerate() {
            if picks.contains(&j) {
                let id = format!("{} #{k} of {}", kind.name, corpus[i].0);
                out.push((Family::Mutant, kind.name.to_string(), id, text));
            }
        }
    }
    let habits = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/habits");
    for row in cpl_diag::habits::all() {
        let path = habits.join(format!("{}.cp", row.key));
        if let Ok(text) = std::fs::read_to_string(&path) {
            let id = format!("tests/habits/{}.cp", row.key);
            out.push((Family::Habit, row.key.to_string(), id, text));
        }
    }
    for info in cpl_diag::registry::REGISTRY {
        if !info.trigger.is_empty() {
            let id = format!("the trigger of {}", info.code.0);
            let seed = info.code.0.to_string();
            out.push((Family::Trigger, seed, id, info.trigger.to_string()));
        }
    }
    out
}

fn outputs() -> Vec<Output> {
    let programs = programs();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = AtomicUsize::new(0);
    let mut outputs: Vec<(usize, Output)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads)
            .map(|t| {
                let (programs, next) = (&programs, &next);
                sc.spawn(move || {
                    let mut ws = Workspace::closed();
                    let file = FileId::new(&format!("/diag-rules/{t}.cp"));
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some((family, seed, id, text)) = programs.get(i) else {
                            break out;
                        };
                        let (diags, elsewhere) = shown(&mut ws, &file, text);
                        out.push((
                            i,
                            Output {
                                family: *family,
                                seed: seed.clone(),
                                id: id.clone(),
                                text: text.clone(),
                                diags,
                                elsewhere,
                            },
                        ));
                    }
                })
            })
            .collect();
        (jobs.into_iter())
            .flat_map(|j| j.join().expect("a worker panicked"))
            .collect()
    });
    outputs.sort_by_key(|(i, _)| *i);
    outputs.into_iter().map(|(_, o)| o).collect()
}

#[test]
fn every_diagnostic_meets_the_rules() {
    let started = std::time::Instant::now();
    let outputs = outputs();
    let judged: Vec<&Output> = outputs.iter().filter(|o| !o.diags.is_empty()).collect();
    let mut failing = BTreeSet::new();
    let mut failures = BTreeSet::new();
    let full = cpl_env::RECOVER_ALL.is_set();
    let mut report = String::new();
    let mut risen = Vec::new();
    for rule in RULES {
        // cause -> the outputs that break the rule by it.
        let mut groups: BTreeMap<String, Vec<&Output>> = BTreeMap::new();
        let (mut held, mut broke) = (0, 0);
        for (n, o) in judged.iter().enumerate() {
            if !rule.outputs.contains(&o.family) {
                continue;
            }
            held += 1;
            let causes: BTreeSet<String> = (rule.check)(o).into_iter().collect();
            if !causes.is_empty() {
                broke += 1;
                failing.insert(n);
                if !full {
                    let key = format!("{}\t{}", rule.name, o.id);
                    assert!(failures.insert(key.clone()), "duplicate failure: {key}");
                }
            }
            for cause in causes {
                groups.entry(cause).or_default().push(o);
            }
        }
        report += &format!(
            "{} ({}): {broke} of {held} outputs\n",
            rule.name, rule.cites
        );
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by_key(|(cause, os)| (std::cmp::Reverse(os.len()), cause.clone()));
        for (cause, os) in &groups {
            let seeds: BTreeSet<&str> = os.iter().map(|o| o.seed.as_str()).collect();
            let seeds: Vec<&str> = seeds.into_iter().take(3).collect();
            report += &format!(
                "  {:>4}  {cause}  [{}]  e.g. {}\n",
                os.len(),
                seeds.join(", "),
                os[0].id
            );
        }
        if !full {
            risen.extend(ratchet(&format!("diag-rule.{}", rule.name), broke));
        }
    }
    let by_family = |f: Family| judged.iter().filter(|o| o.family == f).count();
    let head = format!(
        "diag rules: {} of {} outputs meet every rule ({} mutants, {} habits, {} triggers show a diagnostic; {} programs run) in {:.1}s\n",
        judged.len() - failing.len(),
        judged.len(),
        by_family(Family::Mutant),
        by_family(Family::Habit),
        by_family(Family::Trigger),
        outputs.len(),
        started.elapsed().as_secs_f64()
    );
    let report = head + &quality::slots::template_report(&judged, &failing) + &report;
    let brief: Vec<&str> = (report.lines())
        .scan(0, |shown, l| {
            *shown = if l.starts_with("  ") { *shown + 1 } else { 0 };
            Some((*shown, l))
        })
        .filter(|(shown, _)| *shown <= 5)
        .map(|(_, l)| l)
        .collect();
    eprintln!("{}", brief.join("\n"));
    let path = repo().join("target/diag-rules.txt");
    if std::fs::write(&path, &report).is_ok() {
        eprintln!("every group: {}", path.display());
    }
    if !full {
        let out = repo().join("target/quality");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("rules.tsv"), quality::table(&failures)).unwrap();
        quality::check_failures("rules.tsv", &failures);
    }
    assert!(risen.is_empty(), "{}", risen.join("\n"));
}

/// One change to a working program and the one error it should give.
struct Seed {
    name: &'static str,
    old: &'static str,
    new: &'static str,
    /// The text of the changed program the error's primary span touches: the token to edit.
    at: &'static str,
}

impl Seed {
    fn target(&self, text: &str) -> std::ops::Range<usize> {
        // Anchor inside the replacement: an earlier `..` can be a legitimate range.
        let start = if let Some(offset) = self.new.find(self.at) {
            assert_eq!(text.matches(self.new).count(), 1, "ambiguous {}", self.name);
            text.find(self.new).unwrap() + offset
        } else {
            assert_eq!(text.matches(self.at).count(), 1, "ambiguous {}", self.name);
            text.find(self.at).unwrap()
        };
        start..start + self.at.len()
    }
}

#[test]
fn target_is_the_damaged_chain_not_the_domain() {
    let text = "domain I = 1..=n\narr.inverse()..adjacent";
    assert_eq!(
        TABLES[1].seeds[0].target(text).start,
        text.rfind("..").unwrap()
    );
}

/// A working program and the changes seeded into it, one at a time and together.
struct Table {
    /// `tests/seeded/NAME.cp`.
    name: &'static str,
    seeds: &'static [Seed],
}

const TABLES: &[Table] = &[
    // cp-lang.org/r/2Ht7qrQMa2: the comma is the mistake, and the error was on the next arm.
    Table {
        name: "match-arm-comma",
        seeds: &[
            Seed {
                name: "comma",
                old: "'L' | 'R' => 0\n",
                new: "'L' | 'R' => 0,\n",
                at: "0,",
            },
            Seed {
                name: "no-fallback",
                old: "            _ => 2\n",
                new: "",
                at: "match c",
            },
        ],
    },
    // cp-lang.org/r/cSQUr8XWhQ: a step being typed into a chain reads as a range.
    Table {
        name: "chain-range",
        seeds: &[Seed {
            name: "second-dot",
            old: "inverse().adjacent",
            new: "inverse()..adjacent",
            at: "..",
        }],
    },
];

/// The cells that fail today, `TABLE/SEED+SEED`: the `diag-seeded` row of tests/debt.toml.
fn owed() -> BTreeSet<String> {
    let debt = std::fs::read_to_string(repo().join("tests/debt.toml")).unwrap();
    (debt.lines())
        .filter_map(|l| l.strip_prefix("item = \"diag-seeded: "))
        .flat_map(|l| l.trim_end_matches('"').split(", "))
        .map(str::to_string)
        .collect()
}

/// Why the cell of `table` with the seeds `on` is wrong, if it is.
fn cell(
    ws: &mut Workspace,
    file: &FileId,
    base: &str,
    table: &Table,
    on: &[&Seed],
) -> Option<String> {
    let mut text = base.to_string();
    for seed in on {
        assert!(text.contains(seed.old), "{}: no `{}`", table.name, seed.old);
        text = text.replacen(seed.old, seed.new, 1);
    }
    let (diags, _) = shown(ws, file, &text);
    let errors: Vec<&Diagnostic> = (diags.iter())
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let lines = LineIndex::new(text.as_str());
    let touches = |d: &Diagnostic, seed: &Seed| quality::intersects(d.span, &seed.target(&text));
    let ok = errors.len() == on.len() && errors.iter().zip(on).all(|(d, s)| touches(d, s));
    (!ok).then(|| {
        let said: Vec<String> = (errors.iter())
            .map(|d| {
                let line = lines.line_of(d.span.start) + 1;
                format!("{}@{line} {}", d.code.0, d.message)
            })
            .collect();
        let want: Vec<&str> = on.iter().map(|s| s.at).collect();
        format!(
            "want one error at each of {want:?}; got: {}",
            said.join("; ")
        )
    })
}

#[test]
fn seeded_tables_give_one_error_per_change() {
    let mut ws = Workspace::closed();
    let file = FileId::new("/diag-rules/seeded.cp");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/seeded");
    let (mut wrong, mut cells) = (Vec::new(), BTreeSet::new());
    let owed = owed();
    for table in TABLES {
        let path = dir.join(format!("{}.cp", table.name));
        let base = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        for mask in 0..1usize << table.seeds.len() {
            let on: Vec<&Seed> = (table.seeds.iter().enumerate())
                .filter(|(i, _)| mask >> i & 1 == 1)
                .map(|(_, s)| s)
                .collect();
            let names: Vec<&str> = on.iter().map(|s| s.name).collect();
            let id = format!("{}/{}", table.name, names.join("+"));
            let found = cell(&mut ws, &file, &base, table, &on);
            match (found, owed.contains(&id)) {
                (Some(why), false) => wrong.push(format!("{id}: {why}")),
                (None, true) => wrong.push(format!("{id} passes: drop it from tests/debt.toml")),
                (Some(why), true) => eprintln!("owed {id}: {why}"),
                (None, false) => {}
            }
            cells.insert(id);
        }
    }
    for owed in &owed {
        assert!(
            cells.contains(owed),
            "tests/debt.toml owes `{owed}`, which is no cell"
        );
    }
    eprintln!(
        "seeded tables: {} of {} cells pass",
        cells.len() - owed.len(),
        cells.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A rule that cannot fail measures nothing: each row of the table faults an output made to
/// break it, and none faults an output that breaks no rule.
#[test]
fn every_rule_faults_the_output_made_to_break_it() {
    use cpl_diag::{Code, Span};
    let at = |start: u32| Span {
        start,
        end: start + 1,
    };
    let error = |code: &'static str, start, message: &str| {
        Diagnostic::error(Code(code), at(start), message).with_help("write `x`")
    };
    let output = |family, diags: Vec<Diagnostic>, elsewhere: &[&str]| Output {
        family,
        seed: String::new(),
        id: String::new(),
        text: "let x = 1\nlet y = x\n".to_string(),
        diags,
        elsewhere: elsewhere.iter().map(|e| e.to_string()).collect(),
    };
    let one = |d: Diagnostic| output(Family::Mutant, vec![d], &[]);
    let no_help = Diagnostic::error(Code("E0302"), at(0), "`x` is not a range");
    let broken: &[(&str, Output)] = &[
        (
            "identical-mismatch",
            one(error("E0302", 0, "expected `x`, found `x`")),
        ),
        ("invalid-range", one(error("E0302", 40, "out of bounds"))),
        (
            "verbose-mismatch",
            one(error(
                "E0302",
                0,
                "expected `Int`, found `List<List<List<Int>>>`",
            )),
        ),
        (
            "shows-error-type",
            one(error("E0302", 0, "`Monoid<<error>>` is not a range")),
        ),
        (
            "shows-type-variable",
            one(error("E0302", 0, "expected `T0`")),
        ),
        (
            "shows-placeholder",
            one(error("E0302", 0, "`(_) -> _` takes 1")),
        ),
        (
            "shows-internal-name",
            one(error("E0302", 0, "expected `Zqx9Cursor`")),
        ),
        (
            "shows-internal-code",
            one(error("E9999", 0, "the compiler failed")),
        ),
        ("first-error-no-help", one(no_help)),
        (
            "advises-todo",
            one(error("E0201", 0, "no `z`").with_help("declare it: `let z = todo`")),
        ),
        (
            "several-errors-one-line",
            output(
                Family::Trigger,
                vec![error("E0302", 0, "a"), error("E0303", 4, "b")],
                &[],
            ),
        ),
        (
            "several-errors-one-mistake",
            output(
                Family::Habit,
                vec![error("E0302", 0, "a"), error("E0303", 12, "b")],
                &[],
            ),
        ),
        (
            "error-outside-the-file",
            output(
                Family::Mutant,
                vec![error("E0302", 0, "a")],
                &["E0603 in std.tree"],
            ),
        ),
    ];
    let fine = one(error("E0302", 0, "`x` is an `Int`, not a range"));
    for rule in RULES {
        assert!(
            (rule.check)(&fine).is_empty(),
            "{} faults a fine output",
            rule.name
        );
        let made: Vec<_> = broken
            .iter()
            .filter(|(name, _)| *name == rule.name)
            .collect();
        assert!(!made.is_empty(), "no output is made to break {}", rule.name);
        for (_, o) in made {
            assert!(
                !(rule.check)(o).is_empty(),
                "{} passes what breaks it",
                rule.name
            );
        }
    }
    // Each made output breaks its own rule only, but for the two that count errors together.
    for (name, o) in broken {
        let others: Vec<&str> = (RULES.iter())
            .filter(|r| r.name != *name && r.outputs.contains(&o.family))
            .filter(|r| !(r.check)(o).is_empty())
            .map(|r| r.name)
            .collect();
        let together = ["several-errors-one-line", "several-errors-one-mistake"];
        let others: Vec<&str> = (others.into_iter())
            .filter(|r| !(together.contains(name) && together.contains(r)))
            .collect();
        assert!(
            others.is_empty(),
            "the output made for {name} also breaks {others:?}"
        );
    }
}
