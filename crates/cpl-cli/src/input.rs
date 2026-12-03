//! The IO a report needs, done before it (cli.md 10.3): the files into a workspace, `run`'s
//! input, and `fmt`'s styles. A file that cannot be read is recorded, never read lossily.
use crate::{Args, Command};
use cpl_api::{Change, FileId, Style, Workspace};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// A workspace on disk holding every file `args` names, `args.files` saying which were read.
pub fn read(args: &mut Args, stdin: &mut dyn Read) -> Workspace {
    let mut paths = Vec::new();
    for p in &args.paths {
        match args.command {
            Command::Fmt if Path::new(p).is_dir() => sources(Path::new(p), &mut paths),
            _ => paths.push(p.clone()),
        }
    }
    let mut changes = Vec::new();
    for path in paths {
        let read = text(&path, stdin).map(|text| {
            changes.push(Change::SetText {
                file: FileId::new(&path),
                text: Arc::from(text),
            });
        });
        if read.is_ok() && args.command == Command::Fmt {
            args.styles.insert(path.clone(), style(&path));
        }
        args.files.push((path, read));
    }
    if args.command == Command::Run {
        let input = match &args.input {
            Some(p) => bytes(p, stdin).map_err(|why| (p.clone(), why)),
            None => bytes("-", stdin).map_err(|why| ("stdin".to_string(), why)),
        };
        match input {
            Ok(b) => args.stdin = b,
            Err((p, why)) => args.files.push((p, Err(why))),
        }
    }
    let mut ws = Workspace::disk();
    ws.apply(changes);
    ws
}

fn text(path: &str, stdin: &mut dyn Read) -> Result<String, String> {
    String::from_utf8(bytes(path, stdin)?)
        .map_err(|e| format!("not UTF-8 text (byte {})", e.utf8_error().valid_up_to()))
}

fn bytes(path: &str, stdin: &mut dyn Read) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let read = match path {
        "-" => stdin.read_to_end(&mut out).map(|_| out),
        _ if Path::new(path).is_dir() => return Err("is a folder, not a file".into()),
        _ => std::fs::read(path),
    };
    read.map_err(|e| {
        let why = e.to_string();
        match why.find(" (os error") {
            Some(i) => why[..i].to_lowercase(),
            None => why,
        }
    })
}

/// The `.cp` files under `dir`, sorted, skipping hidden folders.
fn sources(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        out.push(dir.display().to_string());
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let hidden = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if p.is_dir() && !hidden {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "cp") {
            out.push(p.display().to_string());
        }
    }
}

/// The style of the `cp.toml` nearest `path`; stdin's is the working folder's.
fn style(path: &str) -> Style {
    let at = if path == "-" {
        Path::new("stdin.cp")
    } else {
        Path::new(path)
    };
    Style::discover(at).0
}
