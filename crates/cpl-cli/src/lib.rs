//! The `cpl` command, release 1 (plan/next/design/cli.md 10). Each command is a module turning
//! parsed [`Args`] and an api [`Snapshot`] into a [`Report`]; [`read`] does the IO before it and
//! `invoke.rs` writes the report.
mod args;
mod build;
pub mod cache;
mod check;
mod doc;
mod fmt;
mod help;
mod input;
mod invoke;
pub mod lsp;
mod report;
mod run;
mod stress;

pub use args::{Args, Command, Invocation, Usage};
pub use input::read;
pub use invoke::invoke;
pub use report::{Exit, Report};

use cpl_api::Snapshot;

/// An answer of the snapshot `cpl` asks: it applies every change before it asks and none
/// while it does, so no answer is cancelled.
pub(crate) fn now<T>(answer: cpl_api::Answer<T>) -> T {
    answer.unwrap_or_else(|cpl_api::Cancelled| unreachable!("cpl applies no change while it asks"))
}

/// The report of `args`'s command on the files [`read`] put in `snapshot`.
pub fn report(args: &Args, snapshot: &Snapshot) -> Report {
    match args.command {
        Command::Check | Command::Lint | Command::Fix | Command::Migrate => {
            check::report(args, snapshot)
        }
        Command::Build => build::report(args, snapshot),
        Command::Run => run::report(args, snapshot),
        Command::Stress => stress::report(args, snapshot),
        Command::Judge => run::judge(args, snapshot),
        Command::Fmt => fmt::report(args, snapshot),
        Command::Doc => doc::report(args, snapshot),
        Command::Help => help::report(args),
        Command::Version => help::version(),
    }
}

#[cfg(test)]
mod tests;
