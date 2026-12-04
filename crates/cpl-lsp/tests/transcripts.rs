//! The LSP transcripts of `tests/transcripts/` (its README gives their form) played natively
//! through the server core as the browser's worker plays it: `messages::handle` on each line,
//! `messages::tick` until idle at each block's end. Each record must equal its `.out` byte for
//! byte (checks test.lsp-protocol and lsp.wasm-agree, whose other half,
//! `crates/cpl-wasm/tests/transcripts.mjs`, plays them under wasm). `CPL_BLESS=1` rewrites
//! the records.
use cpl_lsp::{messages, Server, ANALYSIS_STACK};
use std::path::{Path, PathBuf};

const VERSION_AT: &str = r#""serverInfo":{"name":"cpl","version":""#;

/// `out` with the build's version read `VERSION`: the one part of a record that names the build,
/// so changes with every commit.
fn unversioned(out: &str) -> String {
    let Some(at) = out.find(VERSION_AT) else {
        return out.to_string();
    };
    let from = at + VERSION_AT.len();
    let to = from + out[from..].find('"').expect("a closed string");
    format!("{}VERSION{}", &out[..from], &out[to..])
}

fn drain(s: &mut Server, out: &mut String) {
    while !s.idle() {
        out.push_str(&format!("< {}\n", unversioned(&messages::tick(s))));
    }
}

/// The record of the session `text`, played to a run worker when `runs`, else a language worker.
fn record(text: &str, runs: bool) -> String {
    let mut s = Server::default();
    if runs {
        s.allow_runs();
    }
    let mut out = String::new();
    for line in text.lines() {
        if line.is_empty() {
            drain(&mut s, &mut out);
        } else if !line.starts_with("//") {
            let answer = unversioned(&messages::handle(&mut s, line));
            out.push_str(&format!("> {line}\n< {answer}\n"));
        }
    }
    drain(&mut s, &mut out);
    out
}

fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    found.sort();
    found
}

#[test]
fn every_transcript_gives_its_record() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/transcripts");
    let bless = std::env::var_os("CPL_BLESS").is_some();
    let play = move || {
        let (mut played, mut failed) = (0, Vec::new());
        for (worker, runs) in [("language", false), ("run", true)] {
            let dir = root.join(worker);
            for out in files(&dir, "out") {
                assert!(
                    out.with_extension("jsonl").exists(),
                    "{}: a record with no transcript",
                    out.display()
                );
            }
            for path in files(&dir, "jsonl") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains('\r'), "{}: lines end in \\n", path.display());
                let got = record(&text, runs);
                let out = path.with_extension("out");
                played += 1;
                if bless {
                    std::fs::write(&out, &got).unwrap();
                    continue;
                }
                let want = std::fs::read_to_string(&out).unwrap_or_default();
                if got != want {
                    let at = (got.lines().zip(want.lines())).position(|(g, w)| g != w);
                    let at = at.unwrap_or(got.lines().count().min(want.lines().count()));
                    failed.push(format!(
                        "{} line {}:\n  got  {}\n  want {}",
                        out.display(),
                        at + 1,
                        got.lines().nth(at).unwrap_or("(end)"),
                        want.lines().nth(at).unwrap_or("(end)")
                    ));
                }
            }
        }
        assert!(played >= 7, "only {played} transcripts");
        assert!(
            failed.is_empty(),
            "{}\nCPL_BLESS=1 rewrites the records",
            failed.join("\n")
        );
    };
    let player = std::thread::Builder::new().stack_size(ANALYSIS_STACK);
    player.spawn(play).unwrap().join().unwrap();
}
