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
    let mut cases = Vec::new();
    for &(entry, marked, new) in EXPRESSIONS {
        let (before, marked) = marked.split_once('|').unwrap();
        let (old, after) = marked.split_once('|').unwrap();
        for &(context, template) in CONTEXTS {
            let (left, right) = template.split_once('$').unwrap();
            let at = PRELUDE.len() + left.len() + before.len();
            let good = format!("{PRELUDE}{left}{before}{old}{after}{right}\n");
            cases.push(Case::new(format!("{entry}/{context}"), &good, at, old, new));
        }
    }
    cases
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
