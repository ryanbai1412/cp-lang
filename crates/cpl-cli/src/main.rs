//! `cpl`: parses argv, reads the files, and writes the command's report (cli.md 10.3).
use cpl_cli::{Args, Exit, Invocation};
use std::io::{ErrorKind, Write};
use std::process::ExitCode;

/// The checker allocates many small, short-lived values (decisions.md 249).
#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let analysis = std::thread::Builder::new().stack_size(cpl_api::ANALYSIS_STACK);
    let exit = analysis
        .spawn(move || std::panic::catch_unwind(|| run(&argv)).unwrap_or(Exit::Internal))
        .and_then(|t| t.join().map_err(|_| std::io::ErrorKind::Other.into()))
        .unwrap_or(Exit::Internal);
    ExitCode::from(exit.code())
}

fn run(argv: &[String]) -> Exit {
    let mut args = match Args::parse(argv) {
        Ok(Invocation::Report(args)) => args,
        Ok(Invocation::Lsp) => {
            let input = std::io::BufReader::new(std::io::stdin());
            return cpl_cli::lsp::serve(input, &mut std::io::stdout());
        }
        Err(usage) => {
            eprint!("{usage}");
            return Exit::Usage;
        }
    };
    let (ws, cache) = cpl_cli::read(&mut args, &mut std::io::stdin().lock());
    let report = cpl_cli::report(&args, &ws.snapshot());
    for (path, text) in report.writes() {
        if let Err(e) = std::fs::write(path, text) {
            eprintln!("cpl: {path}: {e}");
            return Exit::Errors;
        }
    }
    let (out, err) = match args.json {
        true => (
            format!("{}\n", cpl_json::to_string(report.json())).into_bytes(),
            &[][..],
        ),
        false => (report.text().to_vec(), report.stderr()),
    };
    let mut stdout = std::io::stdout().lock();
    if let Err(e) = stdout.write_all(&out).and_then(|()| stdout.flush()) {
        return match e.kind() {
            ErrorKind::BrokenPipe => Exit::ClosedPipe,
            _ => Exit::Internal,
        };
    }
    let _ = std::io::stderr().write_all(err);
    cache.store(&ws);
    // The process ends here: freeing every answer the database holds would cost a sixth of a
    // check that loaded std, for memory the exit frees anyway.
    std::mem::forget(ws);
    report.exit()
}
