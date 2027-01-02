//! Compare both link paths, then execute the canonical and optimized bodies.
//! Use the cases already exercised by the canonical runner, including traps.
use super::*;
use crate::tests::{program, warm};
use crate::{Checks, Outcome, Trap};
use cpl_cases::{run, status};
use cpl_ir::prog::CTy;
use cpl_ir::session::{Backend, Ran};
use std::path::Path;

fn interpret(id: &str, c: &Compiled, fs: &[ir::Func<CTy>], input: &str) -> Outcome {
    let interp = cpl_interp::Interp::new(&c.prog, fs);
    let mut execution = interp.start(c.input(input));
    // A broken optimization may loop forever. Both runs must finish independently.
    assert_eq!(execution.step(10_000_000), Ran::Ended, "{id}");
    execution.outcome()
}

fn opt_preserves(id: &str, c: &Compiled, input: &str) {
    let before = interpret(id, c, &c.canon, input);
    let after = interpret(id, c, &c.opt, input);
    assert_eq!(before.output, after.output, "{id}: output");
    assert_eq!(before.err, after.err, "{id}: debug output");
    let trap = |t: Trap| (t.fault, t.origin, t.msg, t.calls);
    assert_eq!(before.trap.map(trap), after.trap.map(trap), "{id}: trap");
}

/// Feed the same linked instances to both paths. Enabling trace to force
/// the whole-program path would add show calls and hidden arguments.
fn paths_agree(id: &str, link: &Linkage, c: &Compiled) {
    let mut p = link.prog.clone();
    let compare = |stage: &str, whole: &[ir::Func<CTy>], keyed: &[ir::Func<CTy>]| {
        assert_eq!(whole.len(), keyed.len(), "{id}: {stage} instance count");
        for (i, (a, b)) in whole.iter().zip(keyed).enumerate() {
            assert_eq!(a, b, "{id}: {stage} instance {i}");
        }
    };
    cpl_own::lower(&mut p);
    compare("owned", &p.insts, &c.prog.insts);
    let items = &*link.found.d;
    let canon = canonical(items, items, &mut p, false).unwrap_or_else(|e| panic!("{id}: {e:?}"));
    compare("canonical", &canon, &c.canon);
    assert_eq!(p.shares, c.prog.shares, "{id}: shared representations");
    let (opt, proofs, faults) = cpl_opt::optimize(
        &canon,
        &p,
        cpl_base::log::Log::OFF,
        &|i| canon[i].shown.clone(),
        None,
    );
    assert!(faults.is_empty(), "{id}: {faults:?}");
    compare("optimized", &opt, &c.opt);
    assert_eq!(proofs, c.proved, "{id}: proofs");
}

fn check_program(db: &Db, file: &FileId, id: &str, input: &str) -> Result<(), Vec<Diag>> {
    let build = Build::program(None, Checks::CHECKED);
    let linked = link(db, file, false, &build)?;
    let canon = canonicalized(db, &owned(db, Arc::new(linked)), false)?;
    let c = optimized(db, &canon, &build, None)?;
    paths_agree(id, &canon.link, &c);
    opt_preserves(id, &c, input);
    Ok(())
}

// Split like front_equal so each worker keeps a bounded set of query answers.
const PARTS: usize = 4;

fn check_cases(part: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cases = status::read(&root.join("tests/status.tsv"));
    let focused = run::focused(&root).unwrap();
    let db = warm();
    let executable = run::all_cases(&root).into_iter().filter(|(id, _)| {
        (id.starts_with("next/") || focused.contains(id))
            && cases.contains_key(&status::Key::new(id, "run", "canonical"))
    });
    let programs = executable.filter_map(|(id, path)| {
        let src = std::fs::read_to_string(&path).unwrap();
        // Tool cases can require a different build mode or an interactive peer.
        cpl_cases::header_values(&src, "tool:")
            .is_empty()
            .then_some((id, path, src))
    });
    let mut checked = 0;
    for (id, path, src) in programs.skip(part).step_by(PARTS) {
        let input = String::from_utf8(cpl_cases::header_input(&src)).unwrap();
        run::with_files_in(&root, &path, &src, |at| {
            let roots = crate::front::host::roots_from(at.parent().unwrap());
            let file = program(&db, &src, &roots);
            check_program(&db, &file, &id, &input).unwrap_or_else(|ds| panic!("{id}: {ds:?}"));
        })
        .unwrap();
        checked += 1;
    }
    assert!(checked >= 756 / PARTS, "only {checked} executable cases");
}

#[test]
fn slow_paths_agree_and_opt_preserves_execution_0() {
    check_cases(0);
}

#[test]
fn slow_paths_agree_and_opt_preserves_execution_1() {
    check_cases(1);
}

#[test]
fn slow_paths_agree_and_opt_preserves_execution_2() {
    check_cases(2);
}

#[test]
fn slow_paths_agree_and_opt_preserves_execution_3() {
    check_cases(3);
}
