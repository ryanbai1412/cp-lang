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
use cpl_diag::{codes, Diagnostic, Span};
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
/// The finding prefix the gate leaves to the nightly's ratchet.
const CAUSE_LOCAL: &str = "recover.cause-local";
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
             # rewrites it, keeping the seed. A refreeze changes the set, so it records the\n\
             # nightly's `recover.far.N` in tests/metrics.toml afresh in the same commit.\n\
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
    let seed = (std::fs::read_to_string(&path).ok()).map_or(1, |t| Frozen::parse(&t).seed);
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
    let mut frozen = Frozen {
        generator: GENERATOR,
        seed,
        hash: String::new(),
        files: all.into_iter().map(|(f, _)| f).collect(),
    };
    frozen.hash = corpus_hash(&frozen.corpus());
    std::fs::write(&path, frozen.render()).unwrap();
    eprintln!("wrote {}", path.display());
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

/// Fails when the shard's cause-local count rose above `recover.far.N` in `tests/metrics.toml`
/// and no `tests/debt.toml` row owes it; prints the count, and the K0 baseline of
/// metric.diag-cascade (its count of every new diagnostic), either way.
fn ratchet(shard: usize, far: usize, added: usize) -> Option<String> {
    let name = format!("recover.far.{shard}");
    let read = |f: &str| std::fs::read_to_string(repo().join(f)).unwrap_or_default();
    let recorded = read("tests/metrics.toml").lines().find_map(|l| {
        let v = l.strip_prefix(&name)?.trim_start().strip_prefix('=')?;
        v.split("value =")
            .nth(1)?
            .split(',')
            .next()?
            .trim()
            .parse::<usize>()
            .ok()
    });
    eprintln!("{name}: {far} of {added} new diagnostics away from their damage");
    let owed = read("tests/debt.toml").contains(&format!("\"metric: {name}\""));
    match recorded {
        None => {
            eprintln!("{name} has no baseline: record `{name} = {{ value = {far}, direction = \"down\" }}` in tests/metrics.toml");
            None
        }
        Some(r) if far > r && !owed => Some(format!(
            "{name} rose from {r} to {far}: fix the cause, or add a tests/debt.toml row `metric: {name}`"
        )),
        Some(r) => {
            if far < r {
                eprintln!("{name} fell from {r} to {far}: record it in tests/metrics.toml");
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
    intact: &[Diagnostic],
) -> (Vec<String>, usize) {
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
        intact,
        text,
        &f.diagnostics(Depth::Full).unwrap(),
        &f.diagnostics(Depth::Syntax).unwrap(),
    );
    out.extend(far);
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
    (out, added)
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
    let (mut broken, mut mutants, mut added) = (Vec::new(), 0, 0);
    let started = std::time::Instant::now();
    let mine = (corpus.iter().enumerate()).filter(|(i, _)| i % SHARDS == shard);
    for (i, (path, src)) in mine {
        let mut intact = None;
        for (ki, kind) in kinds.iter().enumerate() {
            for (k, text) in frozen.mutants(path, src, kind).into_iter().enumerate() {
                if chosen.as_ref().is_some_and(|c| !c.contains(&(i, ki, k))) {
                    continue;
                }
                let intact: &Vec<Diagnostic> = intact.get_or_insert_with(|| {
                    eprintln!(
                        "{:>6.1}s {mutants} mutants, {} findings; {path}",
                        started.elapsed().as_secs_f64(),
                        broken.len(),
                    );
                    let id = FileId::new("intact.cp");
                    fresh.apply(vec![Change::SetText {
                        file: id.clone(),
                        text: src.clone().into(),
                    }]);
                    let snapshot = fresh.snapshot();
                    let d = (snapshot.file(&id).unwrap().diagnostics(Depth::Full)).unwrap();
                    fresh.apply(vec![Change::Remove { file: id }]);
                    d
                });
                mutants += 1;
                let (found, new) = catch_unwind(AssertUnwindSafe(|| {
                    check(&mut warm, &mut fresh, mutants, &text, src, intact)
                }))
                .unwrap_or_else(|_| {
                    (warm, fresh) = (Workspace::closed(), Workspace::closed());
                    (vec![PANICKED.into()], 0)
                });
                added += new;
                if !found.is_empty() {
                    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("recovery-mutants");
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(dir.join(format!("{mutants}.cp")), &text).unwrap();
                    eprintln!("  mutant {mutants} kept in {}", dir.display());
                }
                for f in found {
                    eprintln!("  [{}] {f}", kind.name);
                    broken.push(format!("{path} [{}]: {f}", kind.name));
                }
            }
        }
    }
    let local = |f: &String| !f.contains(&format!("]: {CAUSE_LOCAL}:"));
    let far = broken.iter().filter(|f| !local(f)).count();
    eprintln!(
        "{mutants} mutants, {} findings, {far} of them cause-local",
        broken.len()
    );
    // The gate leaves cause-local findings to the nightly's ratchet (recover.far); the full set
    // fails on a panic and a risen ratchet, and lists its other findings for triage.
    let failed: Vec<String> = if full {
        let panics = broken.into_iter().filter(|f| f.ends_with(PANICKED));
        panics.chain(ratchet(shard, far, added)).collect()
    } else {
        broken.into_iter().filter(local).collect()
    };
    assert!(
        failed.is_empty(),
        "{} findings over {mutants} mutants:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
