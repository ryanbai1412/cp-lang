//! Each slot is an Int in the good program. Change only the marked fragment,
//! never a second line to make an example work in a new context.
use super::*;
use std::ops::Range;

pub(super) struct Case {
    pub id: String,
    pub good: String,
    pub broken: String,
    pub change: Range<usize>,
}

impl Case {
    pub fn new(id: String, good: &str, at: usize, old: &str, new: &str) -> Self {
        assert_ne!(old, new);
        assert_eq!(good.get(at..at + old.len()), Some(old), "{id}");
        let mut broken = good.to_owned();
        broken.replace_range(at..at + old.len(), new);
        let change = at..at + new.len();
        Self {
            id,
            good: good.into(),
            broken,
            change,
        }
    }

    pub fn statement(&self) -> Range<usize> {
        use cpl_syntax::ast::{AstNode, Stmt};
        let parsed = cpl_syntax::parse(&self.broken);
        assert!(
            parsed.diagnostics.is_empty(),
            "{}: {:?}",
            self.id,
            parsed.diagnostics
        );
        parsed
            .root
            .descendants()
            .filter(|n| n.kind() == cpl_syntax::NodeKind::Item || Stmt::cast(n.clone()).is_some())
            .map(|n| n.span().start as usize..n.span().end as usize)
            .filter(|s| s.start <= self.change.start && self.change.end <= s.end)
            .min_by_key(|s| s.len())
            .unwrap_or_else(|| panic!("{} has no enclosing statement", self.id))
    }
}

const CONTEXTS: &[(&str, &str)] = &[
    ("assignment", "let answer: Int = $\nprint(answer)"),
    ("argument", "print(abs($))"),
    ("return", "fn answer() -> Int:\n    $\nprint(answer())"),
    ("lambda", "print([1, 2].map(i => abs($)).sum())"),
    (
        "match",
        "let result: Int = match x:\n    0 => $\n    _ => 1\nprint(result)",
    ),
    ("operator", "print(1 + ($))"),
    ("nested", "if x > 0:\n    print(abs($))"),
    ("index", "print(xs[$])"),
];

// The bars delimit the diagnostic target, not the entire surrounding expression.
const EXPRESSIONS: &[(&str, &str, &str)] = &[
    ("wrong-literal", "|1|", "\"one\""),
    ("optional-value", "|maybe ?? 0|", "maybe"),
    ("unwrap-plain", "|x|", "x!"),
    ("optional-arithmetic", "|(maybe ?? 0)| + x", "maybe"),
    ("wrong-argument", "abs(|x|)", "true"),
    ("optional-argument", "abs(|x|)", "maybe"),
    ("method-as-field", "xs.|sum()|", "sum"),
    ("field-called", "xs.|len|", "len()"),
    ("guessed-method", "xs.|sum|()", "total"),
    (
        "wrong-callback-arity",
        "xs.map(|i => i|).sum()",
        "(i, j) => i + j",
    ),
    (
        "wrong-predicate",
        "xs.filter(|i => i > 0|).count()",
        "i => i",
    ),
    ("wrong-index", "xs[|x|]", "false"),
    ("wrong-receiver", "|xs|.sum()", "x"),
    ("unknown-name", "|x|", "missing"),
    ("extra-argument", "abs(|x|)", "x, x"),
    ("swapped-arguments", "choose(|x, true|)", "true, x"),
    ("wrong-branch", "(if true: x else: |x|)", "false"),
    ("wrong-tuple", "pair_sum(|(x, x)|)", "(x, true)"),
];

const PRELUDE: &str = "fn choose(n: Int, flag: Bool) -> Int:
    if flag: n else: 0
fn pair_sum(p: (Int, Int)) -> Int:
    p.0 + p.1
let x = 1
let xs = [1, 2, 3]
let maybe: ?Int = None
";

pub(super) fn matrix() -> Vec<Case> {
    generate(PRELUDE, CONTEXTS)
}

fn generate(prelude: &str, contexts: &[(&str, &str)]) -> Vec<Case> {
    let mut cases = Vec::new();
    for &(entry, marked, new) in EXPRESSIONS {
        let (before, marked) = marked.split_once('|').unwrap();
        let (old, after) = marked.split_once('|').unwrap();
        for &(context, template) in contexts {
            let (left, right) = template.split_once('$').unwrap();
            let at = prelude.len() + left.len() + before.len();
            let good = format!("{prelude}{left}{before}{old}{after}{right}\n");
            cases.push(Case::new(format!("{entry}/{context}"), &good, at, old, new));
        }
    }
    cases
}

fn execute(ws: &mut Workspace, file: &FileId, source: &str) -> cpl_api::RunResult {
    use cpl_api::{Cancel, Limits, RunInput};
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: source.into(),
    }]);
    let program = ws
        .snapshot()
        .program(file)
        .unwrap()
        .unwrap_or_else(|errors| panic!("cannot run repair fixture:\n{source}\n{errors:?}"));
    let input = RunInput {
        stdin: Vec::new(),
        limits: Limits {
            steps: 1_000_000,
            output: 1024,
        },
    };
    let result = program.run(input, &Cancel::default());
    assert!(
        !result.truncated
            && matches!(
                result.end,
                cpl_api::RunEnd::Exit(0) | cpl_api::RunEnd::Trap { .. }
            ),
        "{source}\n{result:?}"
    );
    result
}

#[test]
fn run_each_suggested_repair() {
    use cpl_api::RunEnd;
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("repair.cp");
    let mut score = Score::default();
    // Exercise the zero arm. Give the outer lookup room for xs.sum() == 6.
    let contexts: Vec<_> = CONTEXTS
        .iter()
        .map(|&(name, src)| match name {
            "match" => (
                name,
                "let result: Int = match 0:\n    0 => $\n    _ => 1\nprint(result)",
            ),
            "index" => (name, "print([0, 1, 2, 3, 4, 5, 6][$])"),
            _ => (name, src),
        })
        .collect();
    for (state, value) in [("absent", "None"), ("present", "Some(1)")] {
        let prelude = PRELUDE.replace("None", value);
        for case in generate(&prelude, &contexts) {
            if state == "present"
                && !case.broken[prelude.len()..].contains("maybe")
                && !case.good[prelude.len()..].contains("maybe")
            {
                continue;
            }
            let diags = check(&mut ws, &file, &case.broken);
            assert!(
                diags.iter().any(|d| d.severity == Severity::Error),
                "accepted mutant: {}/{state}",
                case.id
            );
            let mut control = None;
            for (i, d) in diags
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .enumerate()
            {
                for (j, fix) in d.fixes.iter().enumerate() {
                    let id = format!("{}/{state}/{i}/{j}", case.id);
                    let mut one = d.clone();
                    one.fixes = vec![fix.clone()];
                    let (after, n) = cpl_diag::splice_fixes(&case.broken, &[one]);
                    assert_eq!(n, 1, "{id}");
                    let expected =
                        control.get_or_insert_with(|| execute(&mut ws, &file, &case.good));
                    assert_eq!(expected.end, RunEnd::Exit(0), "{id}");
                    assert!(!expected.stdout.is_empty(), "silent control: {id}");
                    let actual = execute(&mut ws, &file, &after);
                    score.record("exits", &id, actual.end == RunEnd::Exit(0), || {
                        format!("{}: {:?}", fix.title, actual.end)
                    });
                    if actual.end == RunEnd::Exit(0) {
                        score.record("answer", &id, expected.stdout == actual.stdout, || {
                            format!(
                                "{}: printed {:?}, expected {:?}",
                                fix.title,
                                String::from_utf8_lossy(&actual.stdout),
                                String::from_utf8_lossy(&expected.stdout)
                            )
                        });
                    }
                }
            }
            if matches!(
                case.id.split_once('/').unwrap().0,
                "field-called" | "method-as-field" | "swapped-arguments"
            ) {
                assert!(control.is_some(), "lost repair: {}", case.id);
            }
        }
    }
    score.finish("repairs");
}

/// Only edit real member tokens, never lookalikes inside comments or strings.
pub(super) fn solutions() -> Vec<Case> {
    let frozen = Frozen::read();
    let mut candidates = BTreeMap::<&str, Vec<Case>>::new();
    let transforms = [
        ("field-called", "len", "len()"),
        ("method-as-field", "sum()", "sum"),
        ("guessed-method", "map", "transform"),
        ("optional-arithmetic", "max()!", "max() + 1"),
        ("extra-argument", "min()", "min(true)"),
    ];
    for (path, text) in frozen.corpus() {
        let tree = cpl_syntax::parse(&text);
        for t in tree
            .root
            .tokens()
            .filter(|t| t.parent().kind() == cpl_syntax::NodeKind::FieldExpr)
        {
            let at = t.span().start as usize;
            for (entry, old, new) in transforms {
                if t.text() == old.split('(').next().unwrap() && text[at..].starts_with(old) {
                    let id = format!("{entry}/{path}:{at}");
                    candidates
                        .entry(entry)
                        .or_default()
                        .push(Case::new(id, &text, at, old, new));
                }
            }
        }
    }
    let mut cases = Vec::new();
    for (entry, _, _) in transforms {
        let mut pool = candidates.remove(entry).unwrap_or_default();
        pool.sort_by_key(|c| fnv(&[c.id.as_bytes()]));
        assert!(!pool.is_empty(), "no real sites for {entry}");
        if !cpl_env::RECOVER_ALL.is_set() {
            pool.truncate(8);
        }
        cases.extend(pool);
    }
    cases
}
