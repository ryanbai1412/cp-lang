//! `cpl-dev check FILE`: FILE checked and no further (check.md 8, K0): each diagnostic, then each
//! fn body's node types and the names it resolved, by line and column. Nothing is lowered, linked
//! or ownership-checked; the time, std's loading included, goes to stderr.
use crate::cli;
use cpl_base::tool::World;
use std::time::Instant;

pub fn main(args: &[String]) {
    let Some(path) = cli::file(args) else {
        eprintln!("usage: cpl-dev check FILE");
        crate::log::exit(2);
    };
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        crate::log::exit(2);
    });
    let (snapshot, file) = cli::one_file(cli::workspace(World::Disk, args), path, &src);
    let start = Instant::now();
    let checked = cli::now(snapshot.check_only(&file));
    let ms = start.elapsed().as_millis();
    print!("{}", checked.printed(&src));
    eprintln!("checked in {ms} ms");
}
