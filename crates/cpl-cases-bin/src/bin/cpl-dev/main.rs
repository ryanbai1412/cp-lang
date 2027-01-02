//! `cpl-dev FILE [--engine] [--cpp] [--check] [--work] [--json] [--trace] [--bodies]
//! [--release] [--cpp-sizes]`: run FILE on stdin on the engine, print its C++ (by part with
//! `--cpp-sizes`), or only compile it; `--release` builds it with every check off, as a judge gets it; `--bodies` runs each `@fast` fn's body, not its op; `--json` prints a rejection's diagnostics as JSON lines. Exits 0 after a run, 3 after a trap, 1 when the program is rejected, 4 when
//! it is refused.
//!
//! `cpl-dev dump-ir --stage raw|owned|canonical|optimized FILE` prints FILE's IR at that stage:
//! lowering's generic fns, the linked instances after ownership, then
//! canonical and optimized IR.
//!
//! `cpl-dev dump FILE [--item GLOB] [--stage S] [--diff]`: each matching fn's IR after each
//! stage as `cpl-dump/1` JSON lines (`dump.rs`).
//!
//! `cpl-dev query FILE NAME[@GLOB]`: the answers query NAME holds once FILE is built, as
//! `cpl-query/1` JSON lines (`query.rs`).
//!
//! `cpl-dev perf FILE [--by key]`: each query's own and total time building FILE, as
//! `cpl-perf/1` JSON lines (`perf.rs`).
//!
//! `cpl-dev emitted FILE [--events | --lowered | --coherence] | emitted --batch LIST [..] [--digest] | emitted
//! --std-bodies [--coherence]`: everything a build of FILE (or of each file LIST names, std loaded once)
//! decides, or every lowering answer, as text, for `cargo xtask same-ir` (`emitted.rs`).
//!
//! `cpl-dev code FILE [--item GLOB]`: each fn's heap copies, checks, allocations and calls in
//! its optimized code, as `cpl-code/1` JSON lines (`code.rs`).
//!
//! The reference interpreter, the oracle the tests hold the engine and the C++ to, is not in
//! this binary: the tests run it through `cpl-harness`.
mod check;
mod cli;
mod cmd;
mod code;
mod dump;
mod emitted;
mod fresh;
mod log;
mod out;
mod perf;
mod query;

fn main() {
    let shown = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !cli::broken_pipe(info.payload()) {
            shown(info)
        }
    }));
    fresh::refuse_if_stale();
    let args: Vec<String> = std::env::args().skip(1).collect();
    cli::on_run_stack(cli::limits(&args), || cmd::main(&args));
    log::exit(0)
}
