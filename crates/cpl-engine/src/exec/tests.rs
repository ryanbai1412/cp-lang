use crate::compile::Op;

/// Ops that only move words, jump, reach the heap or mark the output an event keeps; every other op computes a value or
/// decides a trap, and takes that from `ops`, so the engine never writes an operation the
/// reference interpreter and the C++ read from there.
fn plumbing(op: &Op) -> bool {
    matches!(
        op,
        Op::GetG { .. }
            | Op::PutG { .. }
            | Op::Retain { .. }
            | Op::Zero { .. }
            | Op::Restore { .. }
            | Op::Take { .. }
            | Op::Put { .. }
            | Op::Imm { .. }
            | Op::Addr { .. }
            | Op::Move { .. }
            | Op::Load { .. }
            | Op::Peek { .. }
            | Op::Drop { .. }
            | Op::Text { .. }
            | Op::At { .. }
            | Op::Enter { .. }
            | Op::Fits { .. }
            | Op::Call { .. }
            | Op::Region { .. }
            | Op::Yield { .. }
            | Op::LendOut { .. }
            | Op::Jump { .. }
            | Op::JumpUnless { .. }
            | Op::JumpIf { .. }
            | Op::Switch { .. }
            | Op::Leave { .. }
            | Op::Check { .. }
            | Op::Out { .. }
            | Op::AssertFail { .. }
            | Op::Showing { .. }
            | Op::Capture
            | Op::Event { .. }
            | Op::RawEmpty { .. }
    )
}
/// Not an operation: the IR broke its contract.
fn not_an_op(op: &Op) -> bool {
    matches!(op, Op::Fail { .. })
}
/// The variants a `matches!` of fn `f` in this file names.
fn named(f: &str) -> Vec<String> {
    let src = include_str!("tests.rs");
    let at = src.find(&format!("fn {f}(op: &Op)")).unwrap_or(0);
    let body = &src[at..];
    let body = &body[..body.find("\n}\n").unwrap_or(body.len())];
    body.split("Op::")
        .skip(1)
        .map(|v| v.chars().take_while(char::is_ascii_alphanumeric).collect())
        .collect()
}

fn variants() -> Vec<String> {
    let src = include_str!("../compile/op.rs");
    let start = src.find("pub(crate) enum Op {").unwrap_or(0);
    let body = &src[start..];
    let body = &body[..body.find("\n}\n").unwrap_or(body.len())];
    body.lines()
        .filter_map(|l| {
            let name = l.strip_prefix("    ")?;
            let end = name.find(|c: char| !c.is_ascii_alphanumeric())?;
            (name.starts_with(|c: char| c.is_ascii_uppercase())).then(|| name[..end].to_string())
        })
        .collect()
}

#[test]
fn every_op_that_computes_takes_its_meaning_from_ops() {
    let src = include_str!("../exec.rs");
    let start = src.find("fn run_block(").unwrap_or(0);
    let end = src.find("\n#[cfg(test)]").unwrap_or(src.len());
    let body = &src[start..end];
    let arm_start = "                Op::";
    let mut arms = std::collections::HashMap::new();
    let mut name = String::new();
    for l in body.lines() {
        if let Some(rest) = l.strip_prefix(arm_start) {
            let n = rest
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            name = rest[..n].to_string();
        }
        if !name.is_empty() {
            arms.entry(name.clone())
                .or_insert_with(String::new)
                .push_str(l);
        }
    }
    let _typed: [fn(&Op) -> bool; 2] = [plumbing, not_an_op];
    let (plumbing, fail) = (named("plumbing"), named("not_an_op"));
    assert_eq!((plumbing.len(), fail.len()), (33, 1), "read the matches");
    let variants = variants();
    assert!(variants.len() > 30, "found the Op enum: {variants:?}");
    for v in &variants {
        if plumbing.contains(v) || fail.contains(v) {
            continue;
        }
        let arm = arms.get(v).map_or("", String::as_str);
        assert!(
            arm.contains("ops::"),
            "Op::{v} computes without `ops`: {arm}"
        );
    }
    for word in [
        "checked_",
        "wrapping_",
        "parse",
        "to_string",
        " as u8",
        "format!(\"{",
    ] {
        assert!(
            !body.contains(word),
            "exec.rs writes an operation itself: `{word}`"
        );
    }
}
