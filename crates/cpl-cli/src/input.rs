//! The IO a report needs, done before it (cli.md 10.3): the files into a workspace, `run`'s
//! input. A file that cannot be read is recorded, never read lossily.
use crate::{Args, Command};
use cpl_api::{Change, FileId, Workspace};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// A workspace on disk holding every file `args` names, `args.files` saying which were read,
/// and std's answers loaded from the cache if it holds them.
pub fn read(args: &mut Args, stdin: &mut dyn Read) -> (Workspace, crate::cache::Cache) {
    let mut paths = Vec::new();
    let sources_to_read = if args.command == Command::Judge {
        &args.paths[..1]
    } else {
        &args.paths
    };
    for p in sources_to_read {
        match args.command {
            Command::Fmt | Command::Migrate if Path::new(p).is_dir() => {
                sources(Path::new(p), &mut paths)
            }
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
        args.files.push((path, read));
    }
    if let (Some(output), [(path, read)]) = (&args.output, args.files.as_mut_slice()) {
        if output != "-" && read.is_ok() && same_file(path, output) {
            *read = Err("output would overwrite the source".into());
        }
    }
    if args.command == Command::Judge {
        let path = &args.paths[2];
        match bytes(path, stdin) {
            Ok(data) => args.candidate = data.into_boxed_slice(),
            Err(why) => args.files.push((path.clone(), Err(why))),
        }
    }
    if let (Command::Stress, Some(path)) = (args.command, args.paths.first()) {
        args.saved = saved_cases(path);
    }
    if matches!(args.command, Command::Run | Command::Judge) {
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
    let cache = match args.command {
        Command::Check
        | Command::Lint
        | Command::Fix
        | Command::Migrate
        | Command::Build
        | Command::Stress
        | Command::Judge
        | Command::Run => crate::cache::Cache::load(&ws),
        Command::Fmt | Command::Doc | Command::Help | Command::Version => {
            crate::cache::Cache::none()
        }
    };
    ws.apply(changes);
    (ws, cache)
}

/// The `stress-<seed>.in` files saved beside `path`, ordered by seed.
fn saved_cases(path: &str) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(crate::stress::saved_dir(path)) else {
        return Vec::new();
    };
    let mut saved: Vec<(u64, String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let seed = name
                .strip_prefix("stress-")?
                .strip_suffix(".in")?
                .parse()
                .ok()?;
            let at = e.path().display().to_string();
            let text = std::fs::read_to_string(&at).ok()?;
            Some((seed, at, text))
        })
        .collect();
    saved.sort();
    saved.into_iter().map(|(_, at, text)| (at, text)).collect()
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
        if p.is_symlink() {
            continue;
        }
        if p.is_dir() && !hidden {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "cp") {
            out.push(p.display().to_string());
        }
    }
}

/// Resolve aliases before opening an existing output for writing.
fn same_file(source: &str, output: &str) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(source), std::fs::metadata(output)) {
            return (a.dev(), a.ino()) == (b.dev(), b.ino());
        }
        false
    }
    #[cfg(not(unix))]
    {
        matches!((std::fs::canonicalize(source), std::fs::canonicalize(output)), (Ok(a), Ok(b)) if a == b)
    }
}
