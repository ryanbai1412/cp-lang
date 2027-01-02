//! Supply the expected and actual types independently. A program that swaps
//! the two slots, drops the domain, or prints an inference variable must fail
//! even if the message still parses as a pair of types.
use super::*;
use std::fmt::Write;

// Until the emitter carries a template id, group by the rendered shape.
// Keep unmatched backticks literal. A quote may itself be the token at fault.
fn shape(mut message: &str) -> String {
    let mut result = String::new();
    while let Some((prefix, rest)) = message.split_once('`') {
        let Some((_, suffix)) = rest.split_once('`') else {
            break;
        };
        result.push_str(prefix);
        result.push_str("`{}`");
        message = suffix;
    }
    result.push_str(message);
    result
}

#[test]
fn template_shapes_preserve_text_between_slots() {
    assert_eq!(
        shape("expected `Int`, found `Bool`"),
        "expected `{}`, found `{}`"
    );
    assert_ne!(shape("expected `x`"), shape("found `x`"));
    assert_eq!(shape("unexpected `"), "unexpected `");
}

// Program-level rules such as cascades cannot be attributed to an individual
// secondary diagnostic. Group by the first error the reader would act on.
pub(crate) fn template_report(outputs: &[&Output], failing: &BTreeSet<usize>) -> String {
    let mut shapes = BTreeSet::new();
    let mut groups = BTreeMap::new();
    for (index, output) in outputs.iter().enumerate() {
        for diagnostic in &output.diags {
            shapes.insert((diagnostic.code.0, shape(&diagnostic.message)));
        }
        let first = output.errors().next().unwrap_or(&output.diags[0]);
        let key = (first.code.0, shape(&first.message));
        let (total, failed, example) = groups.entry(key).or_insert((0, 0, ""));
        *total += 1;
        if failing.contains(&index) {
            *failed += 1;
            if example.is_empty() {
                *example = &output.id;
            }
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, (_, failed, _))| std::cmp::Reverse(*failed));
    let mut report = format!(
        "{} distinct diagnostic shapes; failing outputs by first diagnostic:\n",
        shapes.len()
    );
    for ((code, template), (total, failed, example)) in groups
        .into_iter()
        .filter(|(_, (_, count, _))| *count > 0)
        .take(10)
    {
        writeln!(
            report,
            "{failed}/{total} {code}: {template} (e.g. {example})"
        )
        .unwrap();
    }
    report
}

const TYPES: &[(&str, &str)] = &[
    ("scalar", "Int"),
    ("optional", "?Int"),
    ("tuple", "(Int, Str)"),
    ("list", "List<Int>"),
    ("map", "HashMap<Int, Str>"),
    ("function", "(Int, Str) -> Int"),
    ("domain", "Vertex"),
    ("indexed", "[Vertex]Int"),
    ("generic", "List<(Int, Str)>"),
    ("alias", "Point"),
    ("nested", "List<List<List<Int>>>"),
    (
        "wide",
        "(distance: Int, predecessor: Vertex, reachable: Bool)",
    ),
];

pub(crate) fn pair(message: &str) -> Option<(&str, &str)> {
    let (_, rest) = message.split_once("expected `")?;
    let (expected, rest) = rest.split_once("`, found `")?;
    let (found, _) = rest.split_once('`')?;
    Some((expected, found))
}

pub(crate) fn verbose_mismatch(message: &str) -> bool {
    message.starts_with("expected `")
        && pair(message).is_some_and(|(a, b)| !compact(a) || !compact(b))
}

fn compact(ty: &str) -> bool {
    let mut depth = 0;
    use cpl_syntax::TokenKind::*;
    for token in cpl_syntax::lex(ty).tokens {
        match token.kind {
            Lt | LParen | LBracket => depth += 1,
            Gt | RParen | RBracket => depth -= 1,
            _ => {}
        }
        if depth > 2 {
            return false;
        }
    }
    ty.chars().count() <= 40
}

#[test]
fn readable_type_boundaries() {
    assert!(compact(&"a".repeat(40)));
    assert!(!compact(&"a".repeat(41)));
    assert!(compact("List<(Int, Str)>"));
    assert!(!compact("List<(Int, List<Int>)>"));
    assert!(!compact("(Int) -> List<List<List<Int>>>"));
    assert!(!verbose_mismatch(
        "a list of lists: expected `List<List<List<Int>>>`, found `Int`"
    ));
}

#[test]
fn mismatch_slots() {
    let mut ws = Workspace::closed_warm();
    let file = FileId::new("slots.cp");
    let mut score = Score::default();
    let mut report = String::from("kind\tslot\tcontext\tcode\tmessage\n");
    for &(kind, ty) in TYPES {
        for (slot, wanted, actual) in [("expected", ty, "Bool"), ("found", "Bool", ty)] {
            let setup = format!(
                "domain Vertex = 0..3\ntype Point = (Int, Int)\nfn take(x: {wanted}) -> lends(x) {wanted} = x\nfn probe(right: {wanted}, wrong: {actual}) -> lends(right) {wanted}"
            );
            for (context, body) in [
                ("return", " = right"),
                ("argument", " = take(right)"),
                ("binding", ":\n    let result: TYPE = right\n    result"),
            ] {
                let id = format!("{kind}/{slot}/{context}");
                let good = format!("{setup}{}\n", body.replace("TYPE", wanted));
                let at = good.rfind("right").unwrap();
                let case = Case::new(id, &good, at, "right", "wrong");
                let control = check(&mut ws, &file, &good);
                assert!(
                    control.iter().all(|d| d.severity != Severity::Error),
                    "{good}\n{control:?}"
                );
                let broken = check(&mut ws, &file, &case.broken);
                let errors: Vec<_> = broken
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .collect();
                let [error] = errors.as_slice() else {
                    panic!("{}: {errors:?}", case.id);
                };
                let message = &error.message;
                writeln!(
                    report,
                    "{kind}\t{slot}\t{context}\t{}\t{message}",
                    error.code.0
                )
                .unwrap();
                let matches =
                    |got: &str, want: &str| got == want || want == "Point" && got == "(Int, Int)";
                // R04.4.27: an initializer can also be the element to repeat.
                // Verify that alternative against a real control.
                let fill = wanted == "[Vertex]Int" && context == "binding";
                if fill {
                    let mut filled = good.clone();
                    filled.replace_range(at..at + 5, "1");
                    let control = check(&mut ws, &file, &filled);
                    assert!(
                        control.iter().all(|d| d.severity != Severity::Error),
                        "{control:?}"
                    );
                }
                let correct = error.code.0 == "E0302"
                    && pair(message).is_some_and(|(a, b)| {
                        (matches(a, wanted) || fill && a == "Int") && matches(b, actual)
                    });
                score.record("truth", &case.id, correct, || message.clone());
                score.record(
                    "location",
                    &case.id,
                    intersects(error.span, &case.change),
                    || message.clone(),
                );
                let readable = !verbose_mismatch(message);
                score.record("readable", &case.id, readable, || message.clone());
            }
        }
    }
    let out = repo().join("target/quality");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("slot-matrix.tsv"), report).unwrap();
    score.finish("slots");
}
