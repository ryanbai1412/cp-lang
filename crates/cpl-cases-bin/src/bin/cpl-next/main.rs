//! `cpl-next FILE [--engine] [--cpp] [--check] [--work] [--json] [--trace] [--bodies]`: run FILE on
//! stdin on the engine, print its C++, or only compile it; `--bodies` runs each `@fast` fn's body, not its op; `--json` prints a rejection's diagnostics as JSON lines. Exits 0 after a run, 3 after a trap, 1 when the program is rejected, 4 when
//! it is refused.
//!
//! `cpl-next dump-ir --stage raw|owned|canonical|optimized FILE` prints FILE's IR at that stage
//! through the facade: lowering's generic fns, the linked instances after ownership, then
//! canonical and optimized IR.
//!
//! `cpl-next --dump-own FILE` (`dump-ir --stage borrows`) prints, for each binding ownership's
//! reporting walk binds, the places a write to which conflicts with it (`frozen`) and the places
//! it lends (`lent`), even when ownership rejects the program;
//! then a `hidden copy {module}:{line}\t{fn}` row for each site where it copies a type
//! parameter's value that is a heap value in its instance (`next_hidden_generic_copies`).
//!
//! `cpl-next dump FILE [--item GLOB] [--stage S] [--diff]`: each matching fn's IR after each
//! stage as `cpl-dump/1` JSON lines (`dump.rs`).
//!
//! `cpl-next query FILE NAME[@GLOB]`: the answers query NAME holds once FILE is built, as
//! `cpl-query/1` JSON lines (`query.rs`).
//!
//! `cpl-next perf FILE [--by key]`: each query's own and total time building FILE, as
//! `cpl-perf/1` JSON lines (`perf.rs`).
//!
//! `cpl-next code FILE [--item GLOB]`: each fn's heap copies, checks, allocations and calls in
//! its optimized code, as `cpl-code/1` JSON lines (`code.rs`).
//!
//! The reference interpreter, the oracle the tests hold the engine and the C++ to, is not in
//! this binary: the tests run it through `cpl-harness`.
mod cli;
mod cmd;
mod code;
mod dump;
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
