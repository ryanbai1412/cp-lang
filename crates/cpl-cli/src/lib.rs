//! The `cpl` command, release 1 (plan/next/design/cli.md 10). Each command is a module turning
//! parsed [`Args`] and an api [`Snapshot`] into a [`Report`]; [`read`] does the IO before it and
//! `main.rs` writes the report.
mod args;
mod check;
mod doc;
mod fmt;
mod help;
mod input;
pub mod lsp;
mod report;
mod run;

pub use args::{Args, Command, Invocation, Usage};
pub use input::read;
pub use report::{Exit, Report};

use cpl_api::Snapshot;

/// The report of `args`'s command on the files [`read`] put in `snapshot`.
pub fn report(args: &Args, snapshot: &Snapshot) -> Report {
    match args.command {
        Command::Check => check::report(args, snapshot),
        Command::Run => run::report(args, snapshot),
        Command::Fmt => fmt::report(args, snapshot),
        Command::Doc => doc::report(args, snapshot),
        Command::Help => help::report(args),
        Command::Version => help::version(),
    }
}

#[cfg(test)]
mod tests;
