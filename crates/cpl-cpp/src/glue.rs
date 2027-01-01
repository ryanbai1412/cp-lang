//! The runtime on demand (architecture.md, Size: "runtime helpers only when used"). The
//! runtime is a table of pieces, each with the names it defines (`runtime::pieces`). A piece is
//! printed when the program, or a piece printed, names one of them; a piece that defines
//! nothing (the headers, a hook the toolchain calls) is always printed. A name is an identifier
//! token, so a word in a string or a comment never pulls a piece in.
use crate::tokens::{lex, Tok, C};
use std::collections::{BTreeMap, BTreeSet};

/// A piece of the runtime: its C++, and the names it defines.
pub(crate) struct Piece {
    pub defines: Vec<String>,
    pub text: String,
}

impl Piece {
    pub(crate) fn new(defines: &[&str], text: impl Into<String>) -> Piece {
        let defines = defines.iter().map(|d| d.to_string()).collect();
        Piece {
            defines,
            text: text.into(),
        }
    }
}

/// The identifiers `toks` names, in a macro's line too.
pub(crate) fn names(toks: &[Tok]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for t in toks {
        match t {
            Tok::Word(w) => {
                out.insert(w.clone());
            }
            Tok::Pre(p) => out.extend(names(&lex(&p[1..]))),
            Tok::Name(_) | Tok::Punct(_) | Tok::Lit(_) | Tok::Nl | Tok::Comment(_) => {}
        }
    }
    out
}

/// Only an emitted event needs buffered tracing. A trap or a normal
/// exit can call the empty flush even when the program emits no events.
pub(crate) fn runtime(
    limits: &cpl_ir::run::Limits,
    program: &[&C],
    stack: crate::assemble::HostStack,
) -> C {
    let trace = program
        .iter()
        .flat_map(|part| &part.0)
        .any(|t| matches!(t, Tok::Word(w) if w == "cpl_tput"));
    used(&crate::runtime::pieces(limits, trace, stack), program)
}

/// The pieces `program` reaches, in the table's order, as tokens.
fn used(pieces: &[Piece], program: &[&C]) -> C {
    let toks: Vec<C> = pieces.iter().map(|p| C::from(p.text.as_str())).collect();
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() {
        for d in &p.defines {
            by_name.entry(d).or_default().push(i);
        }
    }
    let mut keep = vec![false; pieces.len()];
    let mut todo: Vec<String> = program.iter().flat_map(|c| names(&c.0)).collect();
    for (i, p) in pieces.iter().enumerate() {
        if p.defines.is_empty() {
            keep[i] = true;
            todo.extend(names(&toks[i].0));
        }
    }
    let mut seen = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !seen.insert(n.clone()) {
            continue;
        }
        for &i in by_name.get(n.as_str()).into_iter().flatten() {
            if !std::mem::replace(&mut keep[i], true) {
                todo.extend(names(&toks[i].0));
            }
        }
    }
    let mut out = C::default();
    for (t, k) in toks.into_iter().zip(keep) {
        if k {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{print, Spelling, Style};
    use cpl_ir::run::Limits;

    /// Each piece defines what it says, so a name the program says finds the piece it needs.
    #[test]
    fn every_piece_defines_the_names_it_claims() {
        for p in crate::runtime::pieces(&Limits::default(), true, Default::default()) {
            let said = names(&lex(&p.text));
            for d in &p.defines {
                assert!(said.contains(d), "{d} is not in: {}", p.text);
            }
        }
    }

    #[test]
    fn only_event_writers_need_a_trace_buffer() {
        let flush = C::from("puts(\"cpl_tput\"); cpl_tflush(); cpl_guard_stack(0);");
        let event = C::from("cpl_tput(\"x\", 1);");
        let emitted =
            |parts: &[&C]| names(&runtime(&Limits::default(), parts, Default::default()).0);
        let plain = emitted(&[&flush]);
        assert!(plain.contains("cpl_tflush") && plain.contains("write"));
        assert!(!plain.contains("cpl_tb"));
        assert!(emitted(&[&flush, &event]).contains("cpl_tb"));
    }

    /// A helper the program names comes with what it names; one it does not is left out.
    #[test]
    fn only_what_the_program_names_is_printed() {
        let pieces = crate::runtime::pieces(&Limits::default(), true, Default::default());
        let run = |program: &str| {
            let c = used(&pieces, &[&C::from(program)]);
            print(&c, Style::Readable, &Spelling::default(), &mut 0)
        };
        let none = run("int main() { return 0; }");
        let fail = run("int main() { cpl_add(1, 2); }");
        assert!(!none.contains("cpl_add") && !none.contains("cpl_trap"));
        let power = run("int main() { return cpl_pow(2, 3); }");
        assert!(
            power.contains(cpl_ir::ops::Fault::NegativePower.message())
                && power.contains("cpl_mul")
        );
        assert!(!power.contains("cpl_k_"));
        for n in [
            "cpl_trap",
            "integer overflow",
            "cpl_tflush",
            "cpl_int_overflow",
        ] {
            assert!(fail.contains(n), "{n}");
        }
        assert!(!fail.contains("cpl_pow"));
        assert!(!fail.contains(cpl_ir::ops::Fault::NegativePower.message()));
        let quoted = run("int main() { puts(\"cpl_trap\"); }");
        assert!(
            !quoted.contains("static void cpl_trap"),
            "a string names nothing"
        );
    }
}
