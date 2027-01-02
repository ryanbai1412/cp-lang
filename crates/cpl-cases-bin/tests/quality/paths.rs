//! One trace per distinct sequence of (buffer, cursor), not per keystroke.
//! These are bulk edits. The linear typing test covers character granularity.
use super::*;
use cpl_cases::shard::{hashed, shard_spec};
use cpl_syntax::TokenKind;
use std::fs;
use std::io::Write;
use std::time::Instant;

struct Path {
    kind: &'static str,
    frames: Vec<(String, usize)>,
    mistakes: Vec<Range<usize>>,
}

fn paths(src: &str) -> Vec<Path> {
    let tokens = cpl_syntax::lex(src).tokens;
    let names: Vec<_> = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Ident)
        .collect();
    let Some(name) = names.get(names.len() / 2) else {
        return Vec::new();
    };
    let start = name.span.start as usize;
    let end = name.span.end as usize;
    let line = src[..start].rfind('\n').map_or(0, |i| i + 1);
    let next = src[end..].find('\n').map_or(src.len(), |i| end + i + 1);
    let whole = (src.to_string(), start);
    let empty = (String::new(), 0);
    let mut paths = Vec::new();
    let mut add = |kind, mut frames: Vec<(String, usize)>, mistakes| {
        frames.push(whole.clone());
        frames.dedup();
        if frames.len() > 1 {
            paths.push(Path {
                kind,
                frames,
                mistakes,
            });
        }
    };
    add(
        "forward",
        vec![
            empty.clone(),
            (src[..start].into(), start),
            (src[..next].into(), next),
        ],
        vec![],
    );
    let replace = |range: Range<usize>, text: &str| {
        let mut edited = src.to_owned();
        let cursor = range.start + text.len();
        edited.replace_range(range, text);
        (edited, cursor)
    };
    let gap = replace(line..next, "");
    add(
        "outside-in",
        vec![empty, (src[next..].into(), 0), gap.clone()],
        vec![],
    );
    let doubled = replace(next..next, &src[line..next]);
    add(
        "paste-undo-redo",
        vec![whole.clone(), doubled.clone(), whole.clone(), doubled],
        vec![],
    );
    let last = src[..end].char_indices().next_back().unwrap().0;
    add(
        "backspace",
        vec![
            whole.clone(),
            (src.into(), end),
            replace(last..end, ""),
            replace(start..end, ""),
        ],
        vec![],
    );
    add(
        "wrong-name",
        vec![
            whole.clone(),
            replace(start..end, "misspelled_name"),
            replace(start..end, ""),
        ],
        vec![],
    );
    let mut suffix = String::new();
    let mut mistakes = Vec::new();
    for (n, kind) in ["damage-1", "damage-2", "damage-3"].into_iter().enumerate() {
        suffix.push_str(&format!("\nfn replay_probe_{n}() -> Int:\n    "));
        let at = src.len() + suffix.len();
        suffix.push_str("false\n");
        mistakes.push(at..at + 5);
        let damaged = (format!("{src}{suffix}"), start);
        add(
            kind,
            vec![
                whole.clone(),
                damaged.clone(),
                (format!("{}{suffix}", gap.0), line),
                damaged,
            ],
            mistakes.clone(),
        );
    }
    paths
}

fn corpus() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(repo().join("corpus/problems")).unwrap() {
        let dir = entry.unwrap().path();
        let path = dir.join("port.cp");
        if path.is_file() {
            let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
            files.push((name, fs::read_to_string(path).unwrap()));
        }
    }
    files.sort();
    files
}

fn fingerprint(path: &Path) -> u64 {
    let mut bytes = Vec::new();
    for (text, cursor) in &path.frames {
        assert!(text.is_char_boundary(*cursor));
        bytes.extend((text.len() as u64).to_le_bytes());
        bytes.extend(text.as_bytes());
        bytes.extend((*cursor as u64).to_le_bytes());
    }
    fnv(&[&bytes])
}

#[test]
fn distinct_corpus_paths() {
    let mut unique = BTreeSet::new();
    let mut kinds = BTreeMap::new();
    let mut states = 0;
    let files = corpus();
    let dir = repo().join("target/quality");
    fs::create_dir_all(&dir).unwrap();
    let mut manifest = fs::File::create(dir.join("path-manifest.tsv")).unwrap();
    writeln!(manifest, "id\tfingerprint\tframes").unwrap();
    for (name, src) in &files {
        let plans = paths(src);
        assert_eq!(plans.len(), 8, "{name}");
        for path in plans {
            let hash = fingerprint(&path);
            assert!(unique.insert(hash), "duplicate {name}/{}", path.kind);
            assert_eq!(&path.frames.last().unwrap().0, src);
            writeln!(
                manifest,
                "{name}/{}\t{hash:016x}\t{}",
                path.kind,
                path.frames.len()
            )
            .unwrap();
            *kinds.entry(path.kind).or_insert(0) += 1;
            states += path.frames.len();
        }
    }
    eprintln!(
        "generated {} distinct paths, {states} states from {} ports: {kinds:?}",
        unique.len(),
        files.len()
    );
    assert!(unique.len() >= 6000);
}

fn replay(id: &str, path: &Path, expected: &State) -> Vec<u128> {
    let mut ws = Workspace::closed_warm();
    let mut earlier = BTreeMap::new();
    let mut times = Vec::new();
    for (index, frame) in path.frames.iter().enumerate() {
        let (src, at) = frame;
        let now = Instant::now();
        let state = observe(&mut ws, src, *at);
        times.push(now.elapsed().as_micros());
        if frame == path.frames.last().unwrap() {
            assert_eq!(state, *expected, "fresh open: {id}");
        } else if !earlier.contains_key(frame) {
            assert_eq!(
                state,
                observe(&mut Workspace::closed_warm(), src, *at),
                "fresh open: {id} at frame {index}"
            );
        }
        if index == 1 && clean(expected) {
            for target in &path.mistakes {
                assert!(
                    has_mismatch_at(&state, target),
                    "{id}: missed independent error at {target:?}: {state:?}"
                );
            }
        }
        if let Some(first) = earlier.insert(frame, state) {
            assert_eq!(first, earlier[frame], "{id} revisiting frame {index}");
        }
    }
    times
}

#[test]
fn corpus_edit_sessions() {
    let only = cpl_env::NEXT_ONLY.text();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s));
    let full = cpl_env::RECOVER_ALL.is_set();
    let slice = shard.map_or("all".into(), |(i, n)| format!("{i}-of-{n}"));
    let label = if only.is_some() {
        "one"
    } else if full {
        "full"
    } else {
        "sample"
    };
    let dir = repo().join("target/quality");
    fs::create_dir_all(&dir).unwrap();
    let mut log = fs::File::create(dir.join(format!("paths-{label}-{slice}.tsv"))).unwrap();
    writeln!(log, "id\tfingerprint\tlines\tcontrol\twall_us\tframe_us").unwrap();
    let mut total = 0;
    let mut times = Vec::new();
    let mut invalid = Vec::new();
    let sample = [
        "ccc20s1/forward",
        "atcoder_dp_e/outside-in",
        "cf1984e/paste-undo-redo",
        "cco19p1/backspace",
        "cf2135e1/wrong-name",
        "cf2229f/damage-1",
        "egoi23p4/damage-2",
        "noi02p6/damage-3",
    ];
    for (name, src) in corpus() {
        if shard.is_some_and(|(i, n)| hashed(&name, n) != i) {
            continue;
        }
        let mut reference = None;
        for path in paths(&src) {
            let id = format!("{name}/{}", path.kind);
            if !only
                .as_ref()
                .map_or_else(|| full || sample.contains(&id.as_str()), |s| *s == id)
            {
                continue;
            }
            let start = Instant::now();
            let expected = reference.get_or_insert_with(|| {
                let state = observe(
                    &mut Workspace::closed_warm(),
                    &src,
                    path.frames.last().unwrap().1,
                );
                if !clean(&state) {
                    invalid.push(name.clone());
                }
                state
            });
            let elapsed = replay(&id, &path, expected);
            let wall = start.elapsed().as_micros();
            let control = if clean(expected) { "clean" } else { "broken" };
            let raw = elapsed
                .iter()
                .map(u128::to_string)
                .collect::<Vec<_>>()
                .join(",");
            writeln!(
                log,
                "{id}\t{:016x}\t{}\t{control}\t{wall}\t{raw}",
                fingerprint(&path),
                src.lines().count()
            )
            .unwrap();
            total += 1;
            times.extend(elapsed);
        }
    }
    assert!(total > 0, "no paths selected");
    times.sort_unstable();
    eprintln!(
        "{total} paths, {} observations; p95 {} us, max {} us; {} broken controls: {invalid:?}",
        times.len(),
        times[(times.len() * 95).div_ceil(100) - 1],
        times.last().unwrap(),
        invalid.len()
    );
    if !full && only.is_none() && shard.is_none() {
        assert_eq!(total, sample.len());
        assert!(invalid.is_empty(), "invalid sample controls: {invalid:?}");
    }
}
