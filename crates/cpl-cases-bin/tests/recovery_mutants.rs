//! Broken code never breaks the editor (check recover.no-internal, editor/testing.md §1a, §3):
//! each damage of the longest corpus solutions answers diagnostics, outline, folds, format
//! edits and fixes with no panic and no E9999, every span in its file on char boundaries, every
//! named item in the outline (check api.outline-broken), the
//! same answer twice, and the same answer in a workspace that saw every earlier damage as in
//! a file it never saw before. A fix applied adds no syntax error. Every new diagnostic stays
//! by its cause (check recover.cause-local): in the damaged statement, its block and header (a
//! parse error anywhere in the damaged item); naming a word written there excuses nothing.
//!
//! The mutant set is a function of `tests/mutations.toml` (plan/next/design/testing.md): the
//! frozen corpus files and their hash, the generator's version and its seed. The commit gate
//! runs a sample stratified by damage kind, `PER_KIND` of each, drawn with the commit hash as
//! seed, and fails on any finding but a cause-local one. The nightly (`CPL_RECOVER_ALL`) runs
//! the full set, fails on a panic, lists every other finding, and ratchets the cause-local count
//! (check recover.far) per shard against `recover.far.N` in `tests/metrics.toml`. The files are
//! dealt to `SHARDS` tests, so nextest runs them side by side and the nightly runs each in its
//! own job.

use cpl_api::{Change, Depth, FileId, Snapshot, Workspace};
use cpl_base::tool::OutlineItem;
use cpl_diag::{codes, Diagnostic, Span};
use std::collections::BTreeSet;
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

/// The generator's description, frozen with the corpus it damages.
const FROZEN: &str = "tests/mutations.toml";
/// Bumped by any change to what the generator makes from a file and a seed.
const GENERATOR: u32 = 2;
/// Solutions a refreeze takes, longest first.
const LONGEST: usize = 200;
/// Mutants of each damage kind in the commit gate's sample.
const PER_KIND: usize = 8;
const SHARDS: usize = 8;
/// The checks whose findings the gate leaves to the nightly's ratchet, each counted per shard
/// as `CHECK.N` in `tests/metrics.toml`.
const CAUSE_LOCAL: &str = "recover.cause-local";
const STABLE_BEFORE: &str = "recover.stable-before";
const STABLE_CROSS: &str = "recover.stable-cross-item";
const MISSING_TYPED: &str = "recover.missing-typed";
const RATCHETED: [&str; 4] = [CAUSE_LOCAL, STABLE_BEFORE, STABLE_CROSS, MISSING_TYPED];
/// Places each damage kind is tried at in one solution, spread through it.
const PLACES: usize = 4;
/// The finding of a damage that panicked the editor.
const PANICKED: &str = "panicked";

/// One way to damage a solution: its name and the damaged texts it makes.
struct Kind {
    name: &'static str,
    damage: fn(&str, &mut Rng) -> Vec<String>,
}

fn kinds() -> Vec<Kind> {
    vec![
        Kind {
            name: "token deleted",
            damage: |s, r| at_tokens(s, r, |s, t| cut(s, t.clone(), "")),
        },
        Kind {
            name: "opener only",
            damage: |s, r| at_chars(s, r, "([{", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "closer only",
            damage: |s, r| at_chars(s, r, ")]}", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "colon deleted",
            damage: |s, r| at_text(s, r, ":\n", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "arrow broken",
            damage: |s, r| at_text(s, r, "->", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "fat arrow broken",
            damage: |s, r| at_text(s, r, "=>", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "indent deleted",
            damage: |s, r| at_text(s, r, "\n    ", |s, i| cut(s, i + 1..i + 5, "")),
        },
        Kind {
            name: "indent added",
            damage: |s, r| at_text(s, r, "\n", |s, i| cut(s, i + 1..i + 1, "    ")),
        },
        Kind {
            name: "newline deleted",
            damage: |s, r| at_text(s, r, "\n", |s, i| cut(s, i..i + 1, " ")),
        },
        Kind {
            name: "keyword deleted",
            damage: |s, r| at_words(s, r, KEYWORDS, |s, w| cut(s, w, "")),
        },
        Kind {
            name: "keyword prefix",
            damage: |s, r| at_words(s, r, KEYWORDS, |s, w| cut(s, w.end - 1..w.end, "")),
        },
        Kind {
            name: "stray dot",
            damage: |s, r| at_tokens(s, r, |s, t| cut(s, t.end..t.end, ".")),
        },
        Kind {
            name: "stray paren",
            damage: |s, r| at_tokens(s, r, |s, t| cut(s, t.end..t.end, "(")),
        },
        Kind {
            name: "stray comma",
            damage: |s, r| at_tokens(s, r, |s, t| cut(s, t.end..t.end, ",")),
        },
        Kind {
            name: "stray equals",
            damage: |s, r| at_tokens(s, r, |s, t| cut(s, t.end..t.end, "=")),
        },
        Kind {
            name: "tab",
            damage: |s, r| at_text(s, r, "\n    ", |s, i| cut(s, i + 1..i + 1, "\t")),
        },
        Kind {
            name: "lone cr",
            damage: |s, r| at_text(s, r, "\n", |s, i| cut(s, i..i + 1, "\r")),
        },
        Kind {
            name: "non-ascii",
            damage: |s, r| at_tokens(s, r, |s, t| cut(s, t.end..t.end, "é")),
        },
        Kind {
            name: "line doubled",
            damage: |s, r| {
                at_text(s, r, "\n", |s, i| {
                    let end = s[i + 1..].find('\n').map_or(s.len(), |e| i + 1 + e);
                    cut(s, end..end, &format!("\n{}", &s[i + 1..end]))
                })
            },
        },
        Kind {
            name: "= for ==",
            damage: |s, r| at_text(s, r, "==", |s, i| cut(s, i..i + 2, "=")),
        },
        Kind {
            name: "== for =",
            damage: |s, r| at_text(s, r, " = ", |s, i| cut(s, i + 1..i + 2, "==")),
        },
        Kind {
            name: "= for :",
            damage: |s, r| at_text(s, r, ": ", |s, i| cut(s, i..i + 1, " =")),
        },
        Kind {
            name: "cut mid-signature",
            damage: |s, r| at_text(s, r, "fn ", |s, i| cut(s, mid_line(s, i)..s.len(), "")),
        },
        Kind {
            name: "cut mid-type-arguments",
            damage: |s, r| at_text(s, r, "<", |s, i| cut(s, i + 1..s.len(), "")),
        },
        Kind {
            name: "cut mid-decorator",
            damage: |s, r| at_text(s, r, "@", |s, i| cut(s, i + 2..s.len(), "")),
        },
        Kind {
            name: "cut mid-use",
            damage: |s, r| at_text(s, r, "use ", |s, i| cut(s, mid_line(s, i)..s.len(), "")),
        },
        Kind {
            name: "cut mid-string",
            damage: |s, r| at_text(s, r, "\"", |s, i| cut(s, i + 1..s.len(), "")),
        },
    ]
}

const KEYWORDS: &[&str] = &[
    "fn", "let", "var", "return", "if", "else", "for", "while", "match", "use", "struct",
];

fn cut(s: &str, at: std::ops::Range<usize>, with: &str) -> String {
    let at = at.start.min(s.len())..at.end.min(s.len());
    [&s[..at.start], with, &s[at.end..]].concat()
}

/// The middle of the line `at` starts on: a cut there leaves the line half written.
fn mid_line(s: &str, at: usize) -> usize {
    let end = s[at..].find('\n').map_or(s.len(), |e| at + e);
    let mid = at + (end - at) / 2;
    (mid..=end).find(|&i| s.is_char_boundary(i)).unwrap_or(end)
}

/// splitmix64: the generator's only randomness, so a seed gives the same mutants anywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// `k` distinct indices below `n`, in order.
    fn pick(&mut self, n: usize, k: usize) -> Vec<usize> {
        let mut all: Vec<usize> = (0..n).collect();
        for i in 0..k.min(n) {
            let j = i + (self.next() % (n - i) as u64) as usize;
            all.swap(i, j);
        }
        all.truncate(k.min(n));
        all.sort_unstable();
        all
    }
}

/// FNV-1a over `parts`, each closed by a zero byte: the generator's stable hash.
fn fnv(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &b in part.iter().chain(&[0]) {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

/// `PLACES` of `all`, picked by `r`.
fn spread<T: Clone>(all: &[T], r: &mut Rng) -> Vec<T> {
    r.pick(all.len(), PLACES)
        .into_iter()
        .map(|i| all[i].clone())
        .collect()
}

fn at_text(s: &str, r: &mut Rng, what: &str, f: fn(&str, usize) -> String) -> Vec<String> {
    let all: Vec<usize> = s.match_indices(what).map(|(i, _)| i).collect();
    spread(&all, r).into_iter().map(|i| f(s, i)).collect()
}

fn at_chars(s: &str, r: &mut Rng, which: &str, f: fn(&str, usize) -> String) -> Vec<String> {
    let all: Vec<usize> = (s.char_indices())
        .filter(|(_, c)| which.contains(*c))
        .map(|(i, _)| i)
        .collect();
    spread(&all, r).into_iter().map(|i| f(s, i)).collect()
}

/// Each run of word chars, or one other non-space char: a token, near enough for damage.
fn tokens(s: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut end = i + c.len_utf8();
        if c.is_alphanumeric() || c == '_' {
            while let Some(&(j, d)) = chars.peek() {
                if !(d.is_alphanumeric() || d == '_') {
                    break;
                }
                end = j + d.len_utf8();
                chars.next();
            }
        }
        out.push(i..end);
    }
    out
}

fn at_tokens(s: &str, r: &mut Rng, f: fn(&str, &std::ops::Range<usize>) -> String) -> Vec<String> {
    spread(&tokens(s), r).iter().map(|t| f(s, t)).collect()
}

fn at_words(
    s: &str,
    r: &mut Rng,
    words: &[&str],
    f: fn(&str, std::ops::Range<usize>) -> String,
) -> Vec<String> {
    let all: Vec<_> = (tokens(s).into_iter())
        .filter(|t| words.contains(&&s[t.clone()]))
        .collect();
    spread(&all, r).into_iter().map(|w| f(s, w)).collect()
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `tests/mutations.toml`: what the mutant set is a function of.
struct Frozen {
    generator: u32,
    seed: u64,
    hash: String,
    files: Vec<String>,
}

impl Frozen {
    fn read() -> Frozen {
        let text = std::fs::read_to_string(repo().join(FROZEN))
            .unwrap_or_else(|e| panic!("{FROZEN}: {e}"));
        Frozen::parse(&text)
    }

    fn parse(text: &str) -> Frozen {
        let value = |key: &str| -> String {
            (text.lines())
                .find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('='))
                .map(|v| v.trim().trim_matches('"').to_string())
                .unwrap_or_else(|| panic!("{FROZEN}: no `{key} =`"))
        };
        let number = |key: &str| -> u64 {
            (value(key).parse()).unwrap_or_else(|e| panic!("{FROZEN}: `{key}`: {e}"))
        };
        Frozen {
            generator: number("generator") as u32,
            seed: number("seed"),
            hash: value("hash"),
            files: (text.lines())
                .filter_map(|l| l.trim().strip_prefix('"')?.strip_suffix("\","))
                .map(str::to_string)
                .collect(),
        }
    }

    fn render(&self) -> String {
        let files: String = (self.files.iter())
            .map(|f| format!("  \"{f}\",\n"))
            .collect();
        format!(
            "# The recovery mutant generator, frozen (plan/next/design/testing.md,\n\
             # crates/cpl-cases-bin/tests/recovery_mutants.rs). The mutant set is a function of\n\
             # this file: the generator's version, its seed, and the corpus files with their hash.\n\
             # `CPL_RECOVER_FREEZE=1 cargo test -p cpl-cases-bin --test recovery_mutants frozen`\n\
             # rewrites it, keeping the seed and the list while each file in it is there; with\n\
             # `CPL_RECOVER_FREEZE=repick` it lists the longest solutions afresh. An edited\n\
             # solution changes the set, so a refreeze records the nightly's ratchets afresh.\n\
             generator = {}\nseed = {}\nhash = \"{}\"\nfiles = [\n{files}]\n",
            self.generator, self.seed, self.hash
        )
    }

    /// Each frozen file's path and text.
    fn corpus(&self) -> Vec<(String, String)> {
        (self.files.iter())
            .map(|f| {
                let text = std::fs::read_to_string(repo().join(f))
                    .unwrap_or_else(|e| panic!("{FROZEN} lists {f}: {e}"));
                (f.clone(), text)
            })
            .collect()
    }

    /// The mutants of one kind of damage to one file.
    fn mutants(&self, path: &str, src: &str, kind: &Kind) -> Vec<String> {
        let seed = self.seed.to_le_bytes();
        let mut r = Rng(fnv(&[&seed, path.as_bytes(), kind.name.as_bytes()]));
        (kind.damage)(src, &mut r)
    }
}

fn corpus_hash(corpus: &[(String, String)]) -> String {
    let parts: Vec<&[u8]> = (corpus.iter())
        .flat_map(|(p, t)| [p.as_bytes(), t.as_bytes()])
        .collect();
    format!("{:016x}", fnv(&parts))
}

/// Writes `tests/mutations.toml` from the corpus as it is, keeping the seed.
fn freeze() {
    let path = repo().join(FROZEN);
    let old = (std::fs::read_to_string(&path).ok()).map(|t| Frozen::parse(&t));
    let repick = cpl_env::RECOVER_FREEZE.text().as_deref() == Some("repick");
    let mut frozen = Frozen {
        generator: GENERATOR,
        seed: old.as_ref().map_or(1, |f| f.seed),
        hash: String::new(),
        files: frozen_files(old.map(|f| f.files).filter(|_| !repick)),
    };
    frozen.hash = corpus_hash(&frozen.corpus());
    std::fs::write(&path, frozen.render()).unwrap();
    eprintln!("wrote {}", path.display());
}

/// The files a freeze lists: the `kept` list while every file in it is there, so an edit to one
/// solution moves no other between shards, or else the `LONGEST` longest solutions.
fn frozen_files(kept: Option<Vec<String>>) -> Vec<String> {
    if let Some(kept) = kept.filter(|k| k.iter().all(|f| repo().join(f).is_file())) {
        return kept;
    }
    let root = repo().join("corpus/problems");
    let mut all: Vec<(String, usize)> = (std::fs::read_dir(&root).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .map(|d| format!("corpus/problems/{d}/port.cp"))
        .filter_map(|f| {
            Some((
                f.clone(),
                std::fs::read_to_string(repo().join(&f)).ok()?.len(),
            ))
        })
        .collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.truncate(LONGEST);
    all.into_iter().map(|(f, _)| f).collect()
}

/// The per-commit sample's seed: the commit hash, or `CPL_RECOVER_SEED` to replay one.
fn commit_seed() -> u64 {
    let hex = cpl_env::RECOVER_SEED.text().unwrap_or_else(|| {
        let out = (std::process::Command::new("git"))
            .args(["rev-parse", "HEAD"])
            .current_dir(repo())
            .output()
            .expect("git rev-parse HEAD");
        String::from_utf8(out.stdout).unwrap()
    });
    let hex = hex.trim();
    u64::from_str_radix(hex.get(..16).unwrap_or(hex), 16)
        .unwrap_or_else(|e| panic!("sample seed `{hex}`: {e}"))
}

/// The gate's sample, `(file, kind, place)`: `PER_KIND` mutants of each kind of damage, drawn
/// by `seed` from that kind's mutants over every frozen file.
fn sample(
    frozen: &Frozen,
    corpus: &[(String, String)],
    kinds: &[Kind],
    seed: u64,
) -> std::collections::BTreeSet<(usize, usize, usize)> {
    let mut chosen = std::collections::BTreeSet::new();
    for (ki, kind) in kinds.iter().enumerate() {
        let all: Vec<(usize, usize)> = (corpus.iter().enumerate())
            .flat_map(|(i, (path, src))| {
                (0..frozen.mutants(path, src, kind).len()).map(move |k| (i, k))
            })
            .collect();
        let mut r = Rng(seed ^ fnv(&[kind.name.as_bytes()]));
        let picks = r.pick(all.len(), PER_KIND).into_iter();
        chosen.extend(picks.map(|j| (all[j].0, ki, all[j].1)));
    }
    chosen
}

/// Fails when `name`'s count rose above its number in `tests/metrics.toml` and no
/// `tests/debt.toml` row owes it.
fn ratchet(name: &str, count: usize) -> Option<String> {
    let read = |f: &str| std::fs::read_to_string(repo().join(f)).unwrap_or_default();
    let recorded = read("tests/metrics.toml").lines().find_map(|l| {
        let v = l.strip_prefix(name)?.trim_start().strip_prefix('=')?;
        v.split("value =")
            .nth(1)?
            .split(',')
            .next()?
            .trim()
            .parse::<usize>()
            .ok()
    });
    let owed = read("tests/debt.toml").contains(&format!("\"metric: {name}\""));
    match recorded {
        None => {
            eprintln!("{name} has no baseline: record `{name} = {{ value = {count}, direction = \"down\" }}` in tests/metrics.toml");
            None
        }
        Some(r) if count > r && !owed => Some(format!(
            "{name} rose from {r} to {count}: fix the cause, or add a tests/debt.toml row `metric: {name}`"
        )),
        Some(r) => {
            if count < r {
                eprintln!("{name} fell from {r} to {count}: record it in tests/metrics.toml");
            }
            None
        }
    }
}

#[test]
fn the_generator_is_frozen() {
    if cpl_env::RECOVER_FREEZE.is_set() {
        return freeze();
    }
    let frozen = Frozen::read();
    let refreeze = "refreeze with `CPL_RECOVER_FREEZE=1 cargo test -p cpl-cases-bin --test recovery_mutants frozen`";
    assert_eq!(
        frozen.generator, GENERATOR,
        "{FROZEN} freezes generator {} but the code is generator {GENERATOR}; {refreeze}",
        frozen.generator
    );
    assert_eq!(
        corpus_hash(&frozen.corpus()),
        frozen.hash,
        "a file {FROZEN} lists changed; {refreeze}"
    );
    assert_eq!(Frozen::parse(&frozen.render()).files, frozen.files);
}

#[test]
fn a_seed_makes_the_same_mutants_and_the_sample_takes_each_kind() {
    let frozen = Frozen::read();
    let corpus = frozen.corpus();
    let (kinds, (path, src)) = (kinds(), &corpus[0]);
    let other = Frozen {
        seed: frozen.seed + 1,
        ..Frozen::parse(&frozen.render())
    };
    let set = |f: &Frozen| -> Vec<Vec<String>> {
        kinds.iter().map(|k| f.mutants(path, src, k)).collect()
    };
    assert_eq!(set(&frozen), set(&frozen));
    assert_ne!(set(&frozen), set(&other), "the seed picks no place");
    let chosen = sample(&frozen, &corpus, &kinds, 7);
    assert_eq!(chosen, sample(&frozen, &corpus, &kinds, 7));
    assert_ne!(chosen, sample(&frozen, &corpus, &kinds, 8));
    for (ki, kind) in kinds.iter().enumerate() {
        let n = chosen.iter().filter(|c| c.1 == ki).count();
        assert_eq!(n, PER_KIND, "the sample has {n} of `{}`", kind.name);
    }
}

#[test]
fn a_refreeze_keeps_the_list_while_its_files_are_there() {
    let listed = Frozen::read().files;
    let kept = vec![listed[3].clone(), listed[0].clone()];
    assert_eq!(frozen_files(Some(kept.clone())), kept);
    let gone = vec![
        listed[0].clone(),
        "corpus/problems/gone/port.cp".to_string(),
    ];
    assert_eq!(frozen_files(Some(gone)).len(), LONGEST);
    assert_eq!(frozen_files(None).len(), LONGEST);
}

/// What breaks in one answer: each finding, said in one line.
fn spans_in(
    text: &str,
    what: &str,
    spans: impl IntoIterator<Item = (u32, u32)>,
    out: &mut Vec<String>,
) {
    for (start, end) in spans {
        let ok = start <= end
            && (end as usize) <= text.len()
            && text.is_char_boundary(start as usize)
            && text.is_char_boundary(end as usize);
        if !ok {
            out.push(format!(
                "{what} span {start}..{end} outside the text or off a char boundary"
            ));
        }
    }
}

fn diag_spans(d: &Diagnostic) -> Vec<(u32, u32)> {
    let s = |s: &Span| (s.start, s.end);
    let mut all = vec![s(&d.span)];
    all.extend(d.labels.iter().map(|l| s(&l.span)));
    all.extend(
        d.fixes
            .iter()
            .flat_map(|f| f.edits.iter().map(|(sp, _)| s(sp))),
    );
    all
}

fn edited(text: &str, edits: &[(Span, String)]) -> String {
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
    let mut out = text.to_string();
    for (s, new) in sorted {
        out.replace_range(s.start as usize..s.end as usize, &new);
    }
    out
}

/// What `snapshot` answers for `file`, as one comparable text, and every invariant it breaks.
fn answers(snapshot: &Snapshot, file: &FileId, out: &mut Vec<String>) -> String {
    let f = snapshot.file(file).expect("the file is in the workspace");
    let text = f.text().to_string();
    let full = f.diagnostics(Depth::Full).expect("not cancelled");
    let syntax = f.diagnostics(Depth::Syntax).expect("not cancelled");
    for d in full.iter().chain(&syntax) {
        if d.code == codes::INTERNAL {
            out.push(format!("E9999: {}", d.message));
        }
        spans_in(&text, "diagnostic", diag_spans(d), out);
    }
    fn outline(items: &[cpl_base::tool::OutlineItem], text: &str, out: &mut Vec<String>) {
        for i in items {
            spans_in(
                text,
                "outline",
                [
                    (i.range.start, i.range.end),
                    (i.name_range.start, i.name_range.end),
                ],
                out,
            );
            outline(&i.children, text, out);
        }
    }
    let items = f.outline().expect("not cancelled");
    outline(items, &text, out);
    out.extend(unlisted(&text, items));
    let lines = f.line_index().line_count();
    let folds = f.folds().expect("not cancelled");
    for fold in folds {
        if fold.start_line > fold.end_line || fold.end_line > lines {
            out.push(format!(
                "fold {}..{} outside the file",
                fold.start_line, fold.end_line
            ));
        }
    }
    if let Some(edits) = f.format_edits().expect("not cancelled") {
        spans_in(
            &text,
            "format edit",
            edits.iter().map(|(s, _)| (s.start, s.end)),
            out,
        );
        match f.format() {
            Ok(formatted) if edited(&text, &edits) != formatted => {
                out.push("format edits do not give the formatted text".into())
            }
            Err(_) => out.push("format edits for a file format refuses".into()),
            Ok(_) => {}
        }
    }
    format!("{full:?}\n{syntax:?}\n{items:?}\n{folds:?}")
}

/// Each item of `text`'s parse that has a name its outline does not list (check
/// api.outline-broken): a damaged item still shows by its name.
fn unlisted(text: &str, items: &[cpl_base::tool::OutlineItem]) -> Vec<String> {
    use cpl_syntax::ast::{self, AstNode};
    fn named(items: impl Iterator<Item = ast::Item>, out: &mut Vec<String>) {
        for it in items {
            out.extend(it.name().map(|n| n.text().to_string()));
            if let Some(ast::Decl::Mod(m)) = it.decl() {
                named(m.items(), out);
            }
        }
    }
    fn listed<'a>(items: &'a [cpl_base::tool::OutlineItem], out: &mut Vec<&'a str>) {
        for i in items {
            out.push(&i.name);
            listed(&i.children, out);
        }
    }
    let (mut want, mut have) = (Vec::new(), Vec::new());
    let root = cpl_syntax::parse(text).root;
    named(root.children().filter_map(ast::Item::cast), &mut want);
    listed(items, &mut have);
    (want.into_iter())
        .filter(|n| !have.contains(&n.as_str()))
        .map(|n| format!("outline lists no item `{n}`"))
        .collect()
}

/// Every invariant one damaged text breaks, in `warm` (which saw every earlier damage) and in
/// a file `fresh` never saw before.
fn check(
    warm: &mut Workspace,
    fresh: &mut Workspace,
    n: usize,
    text: &str,
    src: &str,
    intact: &Intact,
) -> (Vec<String>, Tally) {
    let mut out = Vec::new();
    let (file, new) = (
        FileId::new("program.cp"),
        FileId::new(&format!("fresh/{n}.cp")),
    );
    let set = |file: &FileId, text: &str| Change::SetText {
        file: file.clone(),
        text: text.into(),
    };
    warm.apply(vec![set(&file, text)]);
    fresh.apply(vec![set(&new, text)]);
    let s = warm.snapshot();
    let first = answers(&s, &file, &mut out);
    if answers(&s, &file, &mut Vec::new()) != first {
        out.push("asked twice, answers differ".into());
    }
    if answers(&fresh.snapshot(), &new, &mut Vec::new()) != first {
        out.push("a fresh file answers otherwise than the warm workspace".into());
    }
    fresh.apply(vec![Change::Remove { file: new }]);
    let f = s.file(&file).unwrap();
    let (far, added) = nonlocal(
        src,
        &intact.diags,
        text,
        &f.diagnostics(Depth::Full).unwrap(),
        &f.diagnostics(Depth::Syntax).unwrap(),
    );
    out.extend(far);
    let answer = |at: usize| -> Fact {
        let h = f.hover(at as u32).unwrap()?;
        Some((h.title, h.ty))
    };
    let [before, cross] = unstable(src, text, intact, answer);
    for (check, (changed, asked, first)) in [(STABLE_BEFORE, &before), (STABLE_CROSS, &cross)] {
        if let Some(first) = first {
            out.push(format!(
                "{check}: {changed} of {asked} names answer otherwise; {first}"
            ));
        }
    }
    let missing = untyped(&s, &file, src, text);
    if let Some(first) = &missing.2 {
        out.push(format!(
            "{MISSING_TYPED}: {} of {} missing expressions at the damage have no type; {first}",
            missing.0, missing.1
        ));
    }
    let tally = Tally {
        added,
        before: (before.0, before.1),
        cross: (cross.0, cross.1),
        missing: (missing.0, missing.1),
    };
    let syntax = f.diagnostics(Depth::Syntax).unwrap().len();
    let fixes: Vec<_> = (f.diagnostics(Depth::Full).unwrap().into_iter())
        .flat_map(|d| d.fixes)
        .take(2)
        .collect();
    for fix in fixes {
        if fix
            .edits
            .iter()
            .any(|(s, _)| s.end as usize > text.len() || s.start > s.end)
        {
            continue;
        }
        let p = FileId::new(&format!("fresh/{n}-fixed.cp"));
        fresh.apply(vec![set(&p, &edited(text, &fix.edits))]);
        let after = (fresh.snapshot().file(&p).unwrap())
            .diagnostics(Depth::Syntax)
            .unwrap()
            .len();
        fresh.apply(vec![Change::Remove { file: p }]);
        if after > syntax {
            out.push(format!("fix `{}` adds a syntax error", fix.title));
        }
    }
    (out, tally)
}

/// What hover answers of one name: its title and type.
type Fact = Option<(String, Option<String>)>;

/// The intact file's answers: its diagnostics, and per name its fact and where its declaration
/// is written in the file.
struct Intact {
    diags: Vec<Diagnostic>,
    names: Vec<Range<usize>>,
    facts: Vec<Fact>,
    decls: Vec<Option<Span>>,
    outline: Vec<OutlineItem>,
}

impl Intact {
    fn of(fresh: &mut Workspace, src: &str) -> Intact {
        // The mutant's own name: an unnamed item shows as a number its file's name changes.
        let id = FileId::new("program.cp");
        fresh.apply(vec![Change::SetText {
            file: id.clone(),
            text: src.into(),
        }]);
        let snapshot = fresh.snapshot();
        let f = snapshot.file(&id).unwrap();
        let names = idents(src);
        let (mut facts, mut decls) = (Vec::new(), Vec::new());
        for n in &names {
            let h = f.hover(n.start as u32).unwrap();
            let decl = (h.as_ref()).and_then(|h| h.decl.as_ref()?.at.clone());
            decls.push(decl.filter(|(file, _)| *file == id).map(|(_, s)| s));
            facts.push(h.map(|h| (h.title, h.ty)));
        }
        let intact = Intact {
            diags: f.diagnostics(Depth::Full).unwrap(),
            names,
            facts,
            decls,
            outline: f.outline().unwrap().to_vec(),
        };
        fresh.apply(vec![Change::Remove { file: id }]);
        intact
    }
}

/// Per mutant: diagnostics the intact file lacks, and per stability check the names whose
/// answer changed and the names asked.
#[derive(Default)]
struct Tally {
    added: usize,
    before: (usize, usize),
    cross: (usize, usize),
    missing: (usize, usize),
}

/// The parser's missing expressions in `text`'s damaged lines, in the fn bodies the checker
/// answers alone, as `(without a type, asked, the first said)`: each should be a node whose
/// type is not `<error>` (check.md 4.3, 4.4). The top level's wait for K1's `spans(item)`.
fn untyped(s: &Snapshot, file: &FileId, src: &str, text: &str) -> (usize, usize, Option<String>) {
    let lines = damaged_lines(src, text);
    let checked = s.check_only(file).unwrap();
    let mut out = (0, 0, None);
    for b in &checked.bodies {
        for m in b
            .missing
            .iter()
            .filter(|m| lines.contains(&(m.start as usize)))
        {
            out.1 += 1;
            let ty = (b.types.iter())
                .find(|(at, _)| at == m)
                .map(|(_, t)| t.as_str());
            if ty.is_none_or(|t| t == "<error>") {
                out.0 += 1;
                let line = text[..m.start as usize].matches('\n').count() + 1;
                (out.2)
                    .get_or_insert_with(|| format!("first at line {line} in `{}`: {ty:?}", b.name));
            }
        }
    }
    out
}

fn idents(s: &str) -> Vec<Range<usize>> {
    let ident =
        |t: &Range<usize>| s[t.clone()].starts_with(|c: char| c.is_alphabetic() || c == '_');
    tokens(s).into_iter().filter(ident).collect()
}

fn words(s: &str) -> BTreeSet<&str> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect()
}

/// The names the outline declares inside `within`.
fn declared<'a>(outline: &'a [OutlineItem], within: &Range<usize>, out: &mut BTreeSet<&'a str>) {
    for o in outline {
        if within.contains(&(o.name_range.start as usize)) {
            out.insert(&o.name);
        }
        declared(&o.children, within, out);
    }
}

/// The file's items: each top-level declaration the outline lists, and each top-level
/// statement, from a line starting in column 0 to the next; a declaration is `true`.
fn items(src: &str, outline: &[OutlineItem]) -> Vec<(Range<usize>, bool)> {
    let mut decls: Vec<Range<usize>> = (outline.iter())
        .map(|o| o.range.start as usize..o.range.end as usize)
        .collect();
    decls.sort_by_key(|d| d.start);
    let mut out: Vec<(Range<usize>, bool)> = Vec::new();
    let statement = |r: Range<usize>, out: &mut Vec<(Range<usize>, bool)>| {
        let mut at = r.start;
        for line in src[r.clone()].split_inclusive('\n') {
            let starts = !line.trim().is_empty() && !line.starts_with([' ', '\t', '/', '}', ')']);
            match out.last_mut() {
                Some((last, false)) if !starts && last.end == at => last.end = at + line.len(),
                _ if starts => out.push((at..at + line.len(), false)),
                _ => {}
            }
            at += line.len();
        }
    };
    let mut at = 0;
    for d in decls {
        if d.start > at {
            statement(at..d.start, &mut out);
        }
        at = at.max(d.end);
        out.push((d, true));
    }
    statement(at..src.len(), &mut out);
    out
}

/// Names whose answer the damage changed though they read nothing damaged, as
/// `(changed, asked, the first change said)`, asking each name the intact file answers: for
/// recover.stable-before, the names of the damaged item before the damage that read none of its
/// own bindings; for recover.stable-cross-item, the names of every item that names nothing a
/// damaged item declares, nor anything an item that does declares, and so on (the signature
/// dependencies, over-approximated by the words written). A declaration declares what the
/// outline lists in it; a statement, the bindings it makes.
fn unstable(
    src: &str,
    text: &str,
    intact: &Intact,
    answer: impl Fn(usize) -> Fact,
) -> [(usize, usize, Option<String>); 2] {
    let lines = damaged_lines(src, text);
    let delta = text.len() as i64 - src.len() as i64;
    let src_end = ((lines.end as i64 - delta) as usize).max(lines.start + 1);
    let all = items(src, &intact.outline);
    let declares: Vec<BTreeSet<&str>> = (all.iter())
        .map(|(r, decl)| {
            let mut out = BTreeSet::new();
            if *decl {
                declared(&intact.outline, r, &mut out);
            } else {
                for (k, n) in intact.names.iter().enumerate() {
                    if intact.decls[k].is_some_and(|d| r.contains(&(d.start as usize))) {
                        out.insert(&src[n.clone()]);
                    }
                }
            }
            out
        })
        .collect();
    let damaged: Vec<bool> = (all.iter())
        .map(|(r, _)| r.start < src_end && lines.start < r.end)
        .collect();
    let mut dependent = damaged.clone();
    let mut defined: BTreeSet<&str> = BTreeSet::new();
    for i in (0..all.len()).filter(|&i| dependent[i]) {
        defined.extend(&declares[i]);
    }
    while let Some(i) = (0..all.len())
        .find(|&i| !dependent[i] && !words(&src[all[i].0.clone()]).is_disjoint(&defined))
    {
        dependent[i] = true;
        defined.extend(&declares[i]);
    }
    let within =
        |at: usize, of: &[bool]| (all.iter().zip(of)).any(|((r, _), &d)| d && r.contains(&at));
    let stable: Vec<bool> = dependent.iter().map(|d| !d).collect();
    // A name in the expression the damage is inside reads it: `max(` resolves by its arguments.
    let cut = enclosing(src, lines.start).map_or(lines.start, |open| {
        src[..open].rfind('\n').map_or(0, |i| i + 1)
    });
    let mut out = [(0, 0, None), (0, 0, None)];
    for (k, n) in intact.names.iter().enumerate() {
        if intact.facts[k].is_none() {
            continue;
        }
        let reads_damaged = intact.decls[k].is_some_and(|d| within(d.start as usize, &damaged));
        let check = if n.end <= cut && within(n.start, &damaged) && !reads_damaged {
            0
        } else if within(n.start, &stable) {
            1
        } else {
            continue;
        };
        let at = if n.end <= lines.start {
            n.start
        } else if n.start >= src_end {
            (n.start as i64 + delta) as usize
        } else {
            continue;
        };
        let now = answer(at);
        let o = &mut out[check];
        o.1 += 1;
        if now != intact.facts[k] {
            o.0 += 1;
            let line = src[..n.start].matches('\n').count() + 1;
            o.2.get_or_insert_with(|| {
                format!(
                    "first `{}` at line {line}: {:?}, intact {:?}",
                    &src[n.clone()],
                    now,
                    intact.facts[k]
                )
            });
        }
    }
    out
}

/// Where the outermost bracket still open at `at` opens, reading past comments and strings.
fn enclosing(src: &str, at: usize) -> Option<usize> {
    let (mut open, mut chars) = (Vec::new(), src[..at].char_indices().peekable());
    while let Some((i, c)) = chars.next() {
        match c {
            '(' | '[' | '{' => open.push(i),
            ')' | ']' | '}' => {
                open.pop();
            }
            '/' if chars.peek().is_some_and(|&(_, d)| d == '/') => {
                while chars.next_if(|&(_, d)| d != '\n').is_some() {}
            }
            '"' => {
                while let Some((_, d)) = chars.next() {
                    match d {
                        '\\' => {
                            chars.next();
                        }
                        '"' | '\n' => break,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    open.first().copied()
}

/// The damaged byte range of `text`, which differs from `src` there only, widened to whole lines.
fn damaged_lines(src: &str, text: &str) -> std::ops::Range<usize> {
    let (a, b) = (src.as_bytes(), text.as_bytes());
    let mut pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let most = a.len().min(b.len()) - pre;
    let suf = (a.iter().rev().zip(b.iter().rev()))
        .take(most)
        .take_while(|(x, y)| x == y)
        .count();
    let mut end = b.len() - suf;
    while !text.is_char_boundary(pre) {
        pre -= 1;
    }
    while !text.is_char_boundary(end) {
        end += 1;
    }
    let mut start = text[..pre].rfind('\n').map_or(0, |i| i + 1);
    let mut end = text[end..].find('\n').map_or(text.len(), |i| end + i);
    // A statement's block is part of it: the lines after it indented deeper.
    let indent = |l: &str| l.len() - l.trim_start().len();
    // The damage may have changed the line's own indent; the intact line's counts too.
    let was = indent(src[start..].lines().next().unwrap_or(""));
    let (head, up) = (
        indent(&text[start..end]).min(was),
        indent(&text[start..end]).max(was),
    );
    // So is the header that owns a damaged line: the nearest line above indented less.
    while up > 0 && start > 0 {
        let above = text[..start - 1].rfind('\n').map_or(0, |i| i + 1);
        let line = &text[above..start - 1];
        start = above;
        if !line.trim().is_empty() && indent(line) < up {
            break;
        }
    }
    while end < text.len() {
        let next = text[end + 1..]
            .find('\n')
            .map_or(text.len(), |i| end + 1 + i);
        let line = &text[end + 1..next];
        if !line.trim().is_empty() && indent(line) <= head {
            break;
        }
        end = next;
    }
    start..end
}

/// The top-level item holding `lines`, through the line that starts the next one.
fn item_of(text: &str, lines: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let top = |l: &str| !l.trim().is_empty() && !l.starts_with([' ', '\t']);
    let mut start = lines.start;
    while start > 0 && !top(text[start..].lines().next().unwrap_or("")) {
        start = text[..start - 1].rfind('\n').map_or(0, |i| i + 1);
    }
    let mut end = lines.end;
    while end < text.len() {
        end = text[end + 1..]
            .find('\n')
            .map_or(text.len(), |i| end + 1 + i);
        if top(text[..end].rsplit('\n').next().unwrap_or("")) {
            break;
        }
    }
    start..end
}

/// Diagnostics of `text` that neither the intact `src` has nor the damage explains, each lying
/// outside the damaged lines, and the count of every diagnostic `src` lacks.
fn nonlocal(
    src: &str,
    intact: &[Diagnostic],
    text: &str,
    damaged: &[Diagnostic],
    syntax: &[Diagnostic],
) -> (Vec<String>, usize) {
    let lines = damaged_lines(src, text);
    let delta = text.len() as i64 - src.len() as i64;
    let src_end = (lines.end as i64 - delta) as usize;
    let shifted = |s: Span| -> Option<(u32, u32)> {
        if (s.end as usize) <= lines.start {
            Some((s.start, s.end))
        } else if (s.start as usize) >= src_end {
            Some((
                (s.start as i64 + delta) as u32,
                (s.end as i64 + delta) as u32,
            ))
        } else {
            None
        }
    };
    let old: Vec<_> = (intact.iter())
        .filter_map(|d| Some((d.code, shifted(d.span)?)))
        .collect();
    let item = item_of(text, lines.clone());
    let (mut out, mut added) = (Vec::new(), 0);
    for d in damaged {
        if old.contains(&(d.code, (d.span.start, d.span.end))) {
            continue;
        }
        added += 1;
        let (s, e) = (d.span.start as usize, d.span.end as usize);
        // The parser says what it misses where it notices: anywhere in the damaged item.
        let parsed = (syntax.iter()).any(|x| x.code == d.code && x.span == d.span);
        let near = if parsed { &item } else { &lines };
        let touches = s <= near.end && e >= near.start;
        if touches {
            continue;
        }
        let said = text.get(s..e).unwrap_or("");
        let line = text[..s].matches('\n').count() + 1;
        out.push(format!(
            "recover.cause-local: {} at line {line} `{said}`: {}, away from damage at lines {}..{}",
            d.code.0,
            d.message,
            text[..lines.start].matches('\n').count() + 1,
            text[..lines.end].matches('\n').count() + 1
        ));
    }
    (out, added)
}

#[test]
fn the_stability_checks_cut_items_and_expressions_where_written() {
    let src =
        "fn add(a: Int, b: Int) -> Int:\n    a + b\n\nlet n = add(\n    1, 2)\n// (\nprint(n)\n";
    let intact = Intact::of(&mut Workspace::closed(), src);
    let all: Vec<(&str, bool)> = (items(src, &intact.outline).into_iter())
        .map(|(r, decl)| (src[r].trim(), decl))
        .collect();
    let want = [
        ("fn add(a: Int, b: Int) -> Int:\n    a + b", true),
        ("let n = add(\n    1, 2)\n// (", false),
        ("print(n)", false),
    ];
    assert_eq!(all, want);
    let at = src.find("1, 2").unwrap();
    assert_eq!(enclosing(src, at), src.find("add(\n").map(|i| i + 3));
    assert_eq!(enclosing(src, src.find("print").unwrap()), None);
    assert_eq!(enclosing("\"(\" x", 5), None);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_0() {
    no_damage_breaks_an_editor_answer(0);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_1() {
    no_damage_breaks_an_editor_answer(1);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_2() {
    no_damage_breaks_an_editor_answer(2);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_3() {
    no_damage_breaks_an_editor_answer(3);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_4() {
    no_damage_breaks_an_editor_answer(4);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_5() {
    no_damage_breaks_an_editor_answer(5);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_6() {
    no_damage_breaks_an_editor_answer(6);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_7() {
    no_damage_breaks_an_editor_answer(7);
}

fn no_damage_breaks_an_editor_answer(shard: usize) {
    let frozen = Frozen::read();
    let (corpus, kinds) = (frozen.corpus(), kinds());
    let full = cpl_env::RECOVER_ALL.is_set();
    let chosen = (!full).then(|| {
        let seed = commit_seed();
        eprintln!("sample seed {seed:016x}; replay with CPL_RECOVER_SEED={seed:016x}");
        sample(&frozen, &corpus, &kinds, seed)
    });
    let (mut warm, mut fresh) = (Workspace::closed(), Workspace::closed());
    let (mut broken, mut mutants, mut total) = (Vec::new(), 0, Tally::default());
    let started = std::time::Instant::now();
    let mine = (corpus.iter().enumerate()).filter(|(i, _)| i % SHARDS == shard);
    for (i, (path, src)) in mine {
        let mut intact = None;
        for (ki, kind) in kinds.iter().enumerate() {
            for (k, text) in frozen.mutants(path, src, kind).into_iter().enumerate() {
                if chosen.as_ref().is_some_and(|c| !c.contains(&(i, ki, k))) {
                    continue;
                }
                let intact: &Intact = intact.get_or_insert_with(|| {
                    eprintln!(
                        "{:>6.1}s {mutants} mutants, {} findings; {path}",
                        started.elapsed().as_secs_f64(),
                        broken.len(),
                    );
                    Intact::of(&mut fresh, src)
                });
                mutants += 1;
                let (found, tally) = catch_unwind(AssertUnwindSafe(|| {
                    check(&mut warm, &mut fresh, mutants, &text, src, intact)
                }))
                .unwrap_or_else(|_| {
                    (warm, fresh) = (Workspace::closed(), Workspace::closed());
                    (vec![PANICKED.into()], Tally::default())
                });
                total.added += tally.added;
                total.before.0 += tally.before.0;
                total.before.1 += tally.before.1;
                total.cross.0 += tally.cross.0;
                total.cross.1 += tally.cross.1;
                total.missing.0 += tally.missing.0;
                total.missing.1 += tally.missing.1;
                if !found.is_empty() {
                    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("recovery-mutants");
                    std::fs::create_dir_all(&dir).unwrap();
                    let kept = dir.join(format!("{shard}-{mutants}.cp"));
                    std::fs::write(&kept, &text).unwrap();
                    eprintln!("  mutant kept in {}", kept.display());
                }
                for f in found {
                    eprintln!("  [{}] {f}", kind.name);
                    broken.push(format!("{path} [{}]: {f}", kind.name));
                }
            }
        }
    }
    let of = |f: &str, check: &str| f.contains(&format!("]: {check}:"));
    let far = broken.iter().filter(|f| of(f, CAUSE_LOCAL)).count();
    let (added, before, cross, missing) = (total.added, total.before, total.cross, total.missing);
    eprintln!("{mutants} mutants, {} findings", broken.len());
    eprintln!("recover.far: {far}; metric.diag-cascade baseline: {far} of {added} new diagnostics away from their damage");
    eprintln!(
        "{STABLE_BEFORE}: {} of {} names answer otherwise",
        before.0, before.1
    );
    eprintln!(
        "{STABLE_CROSS}: {} of {} names answer otherwise",
        cross.0, cross.1
    );
    eprintln!(
        "{MISSING_TYPED}: {} of {} missing expressions at the damage have no type",
        missing.0, missing.1
    );
    // The gate leaves the ratcheted checks' findings to the nightly; the full set fails on a
    // panic and a risen ratchet, and lists its other findings for triage.
    let failed: Vec<String> = if full {
        let panics = broken.into_iter().filter(|f| f.ends_with(PANICKED));
        let counts = [
            ("recover.far", far),
            (STABLE_BEFORE, before.0),
            (STABLE_CROSS, cross.0),
            (MISSING_TYPED, missing.0),
        ];
        let risen = counts
            .into_iter()
            .filter_map(|(m, n)| ratchet(&format!("{m}.{shard}"), n));
        panics.chain(risen).collect()
    } else {
        let ratcheted = |f: &String| RATCHETED.iter().any(|c| of(f, c));
        broken.into_iter().filter(|f| !ratcheted(f)).collect()
    };
    assert!(
        failed.is_empty(),
        "{} findings over {mutants} mutants:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
