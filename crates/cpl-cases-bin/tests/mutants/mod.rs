//! The recovery mutant generator (plan/next/design/editor/testing.md §1a): structured damage of
//! the frozen corpus solutions, a function of `tests/mutations.toml` (the files at its pinned
//! commit and their hash, the generator's version, its seed). Shared by the suites that run
//! mutants: `recovery_mutants.rs` (the editor's answers) and `diag_rules.rs` (the rules every
//! diagnostic meets).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The generator's description, frozen with the corpus it damages.
pub const FROZEN: &str = "tests/mutations.toml";
/// Bumped by any change to what the generator makes from a file and a seed, the prefix family's
/// included.
pub const GENERATOR: u32 = 3;
/// Solutions a refreeze takes, longest first.
pub const LONGEST: usize = 200;
/// Mutants of each damage kind in the commit gate's sample.
pub const PER_KIND: usize = 8;
/// Solutions the prefix family cuts after every token.
pub const PREFIXED: usize = 30;
/// Places each damage kind is tried at in one solution, spread through it.
pub const PLACES: usize = 4;

/// One way to damage a solution: its name and the damaged texts it makes.
pub struct Kind {
    pub name: &'static str,
    pub damage: fn(&str, &mut Rng) -> Vec<String>,
}

pub fn kinds() -> Vec<Kind> {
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

pub const KEYWORDS: &[&str] = &[
    "fn", "let", "var", "return", "if", "else", "for", "while", "match", "use", "struct",
];

pub fn cut(s: &str, at: std::ops::Range<usize>, with: &str) -> String {
    let at = at.start.min(s.len())..at.end.min(s.len());
    [&s[..at.start], with, &s[at.end..]].concat()
}

/// The middle of the line `at` starts on: a cut there leaves the line half written.
pub fn mid_line(s: &str, at: usize) -> usize {
    let end = s[at..].find('\n').map_or(s.len(), |e| at + e);
    let mid = at + (end - at) / 2;
    (mid..=end).find(|&i| s.is_char_boundary(i)).unwrap_or(end)
}

/// splitmix64: the generator's only randomness, so a seed gives the same mutants anywhere.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// `k` distinct indices below `n`, in order.
    pub fn pick(&mut self, n: usize, k: usize) -> Vec<usize> {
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
pub fn fnv(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &b in part.iter().chain(&[0]) {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

/// `PLACES` of `all`, picked by `r`.
pub fn spread<T: Clone>(all: &[T], r: &mut Rng) -> Vec<T> {
    r.pick(all.len(), PLACES)
        .into_iter()
        .map(|i| all[i].clone())
        .collect()
}

pub fn at_text(s: &str, r: &mut Rng, what: &str, f: fn(&str, usize) -> String) -> Vec<String> {
    let all: Vec<usize> = s.match_indices(what).map(|(i, _)| i).collect();
    spread(&all, r).into_iter().map(|i| f(s, i)).collect()
}

pub fn at_chars(s: &str, r: &mut Rng, which: &str, f: fn(&str, usize) -> String) -> Vec<String> {
    let all: Vec<usize> = (s.char_indices())
        .filter(|(_, c)| which.contains(*c))
        .map(|(i, _)| i)
        .collect();
    spread(&all, r).into_iter().map(|i| f(s, i)).collect()
}

/// Each run of word chars, or one other non-space char: a token, near enough for damage.
pub fn tokens(s: &str) -> Vec<std::ops::Range<usize>> {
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

pub fn at_tokens(
    s: &str,
    r: &mut Rng,
    f: fn(&str, &std::ops::Range<usize>) -> String,
) -> Vec<String> {
    spread(&tokens(s), r).iter().map(|t| f(s, t)).collect()
}

pub fn at_words(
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

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `tests/mutations.toml`: what the mutant set is a function of.
pub struct Frozen {
    pub generator: u32,
    pub seed: u64,
    /// The commit whose tree the listed files are read from, never the working tree's.
    pub commit: String,
    pub hash: String,
    pub files: Vec<String>,
}

impl Frozen {
    pub fn read() -> Frozen {
        let text = std::fs::read_to_string(repo().join(FROZEN))
            .unwrap_or_else(|e| panic!("{FROZEN}: {e}"));
        Frozen::parse(&text)
    }

    pub fn parse(text: &str) -> Frozen {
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
            commit: value("commit"),
            hash: value("hash"),
            files: (text.lines())
                .filter_map(|l| l.trim().strip_prefix('"')?.strip_suffix("\","))
                .map(str::to_string)
                .collect(),
        }
    }

    pub fn render(&self) -> String {
        let files: String = (self.files.iter())
            .map(|f| format!("  \"{f}\",\n"))
            .collect();
        format!(
            "# The recovery mutant generator, frozen (plan/next/design/editor/testing.md,\n\
             # crates/cpl-cases-bin/tests/recovery_mutants.rs). The mutant set is a function of\n\
             # this file: the generator's version, its seed, and the listed corpus files as they\n\
             # are at `commit`; `hash` is theirs. The per-commit sample and the nightly both read\n\
             # the files at `commit`, so an edit landed after it moves no mutant. A clone without\n\
             # `commit` (CI's are shallow) fetches it alone: `git fetch --depth=1 origin <commit>`\n\
             # (.github/actions/fetch-mutations-pin); the test fails until it does.\n\
             #\n\
             # To refreeze, after a generator change or to take in edited solutions:\n\
             #   1. land the edits the set should hold, so origin/main has them;\n\
             #   2. `git fetch origin main`, then run\n\
             #      `CPL_RECOVER_FREEZE=1 cargo test -p cpl-cases-bin --test recovery_mutants frozen`.\n\
             #      It pins the newest commit HEAD shares with origin/main and keeps the seed and\n\
             #      the list while every listed file is there at that commit;\n\
             #      `CPL_RECOVER_FREEZE=repick` lists the {LONGEST} longest solutions afresh;\n\
             #   3. commit this file with the generator change, if any. The set is new, so record\n\
             #      the nightly's recover.*.N ratchets in tests/metrics.toml afresh from its next run.\n\
             generator = {}\nseed = {}\ncommit = \"{}\"\nhash = \"{}\"\nfiles = [\n{files}]\n",
            self.generator, self.seed, self.commit, self.hash
        )
    }

    /// Each frozen file's path and its text at the pinned commit.
    pub fn corpus(&self) -> Vec<(String, String)> {
        let texts = at_commit(&self.commit, &self.files);
        self.files.iter().cloned().zip(texts).collect()
    }

    /// The prefix family's solutions: indices of `PREFIXED` files spread over the frozen list.
    pub fn prefixed(&self) -> Vec<usize> {
        let n = self.files.len();
        (0..PREFIXED.min(n))
            .map(|i| i * n / PREFIXED.min(n))
            .collect()
    }

    /// The mutants of one kind of damage to one file.
    pub fn mutants(&self, path: &str, src: &str, kind: &Kind) -> Vec<String> {
        let seed = self.seed.to_le_bytes();
        let mut r = Rng(fnv(&[&seed, path.as_bytes(), kind.name.as_bytes()]));
        (kind.damage)(src, &mut r)
    }
}

pub fn corpus_hash(corpus: &[(String, String)]) -> String {
    let parts: Vec<&[u8]> = (corpus.iter())
        .flat_map(|(p, t)| [p.as_bytes(), t.as_bytes()])
        .collect();
    format!("{:016x}", fnv(&parts))
}

/// Runs git in the repo with `input` on its stdin; its stdout, or why it failed.
pub fn git(args: &[&str], input: Option<String>) -> Result<Vec<u8>, String> {
    use std::process::{Command, Stdio};
    let shown = format!("git {}", args.join(" "));
    let mut child = (Command::new("git").args(args).current_dir(repo()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{shown}: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    // A thread feeds stdin, so a large stdout never blocks git while it still reads.
    let feed = std::thread::spawn(move || {
        use std::io::Write;
        stdin.write_all(input.unwrap_or_default().as_bytes())
    });
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{shown}: {e}"))?;
    let fed = feed.join().unwrap();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{shown}: {}: {}", out.status, err.trim()));
    }
    fed.map_err(|e| format!("{shown}: stdin: {e}"))?;
    Ok(out.stdout)
}

/// Fails, saying how to fetch it, unless this clone has `commit`.
pub fn pinned(commit: &str) {
    let spec = format!("{commit}^{{commit}}");
    if let Err(e) = git(&["cat-file", "-e", &spec], None) {
        panic!(
            "{FROZEN} pins commit {commit}, which this clone cannot read ({e}); fetch it alone \
             with `git fetch --depth=1 origin {commit}`. The mutants never fall back to the \
             working tree."
        );
    }
}

/// The text of each of `files` at `commit`, read through git so the working tree plays no part.
pub fn at_commit(commit: &str, files: &[String]) -> Vec<String> {
    pinned(commit);
    let asked: String = files.iter().map(|f| format!("{commit}:{f}\n")).collect();
    let out = git(&["cat-file", "--batch"], Some(asked)).unwrap_or_else(|e| panic!("{e}"));
    let mut rest = &out[..];
    let mut texts = Vec::with_capacity(files.len());
    for f in files {
        let nl = rest.iter().position(|&b| b == b'\n').unwrap();
        let header = std::str::from_utf8(&rest[..nl]).unwrap();
        let size = match header.split(' ').collect::<Vec<_>>()[..] {
            [_, "blob", size] => size.parse::<usize>().unwrap(),
            _ => panic!("{FROZEN} lists {f}, which commit {commit} lacks: `{header}`"),
        };
        let body = &rest[nl + 1..nl + 1 + size];
        let text =
            String::from_utf8(body.to_vec()).unwrap_or_else(|e| panic!("{f} at {commit}: {e}"));
        texts.push(text);
        rest = &rest[nl + 2 + size..];
    }
    texts
}

/// The commit a refreeze pins: the newest one HEAD shares with origin/main, so a land's rebase
/// keeps it.
pub fn freeze_commit() -> String {
    let out = git(&["merge-base", "HEAD", "origin/main"], None).unwrap_or_else(|e| {
        panic!("a refreeze pins a commit on origin/main; run `git fetch origin main` ({e})")
    });
    String::from_utf8(out).unwrap().trim().to_string()
}

/// Writes `tests/mutations.toml` from the corpus at `freeze_commit()`, keeping the seed.
pub fn freeze() {
    let path = repo().join(FROZEN);
    let old = (std::fs::read_to_string(&path).ok()).map(|t| Frozen::parse(&t));
    let repick = cpl_env::RECOVER_FREEZE.text().as_deref() == Some("repick");
    let commit = freeze_commit();
    let mut frozen = Frozen {
        generator: GENERATOR,
        seed: old.as_ref().map_or(1, |f| f.seed),
        hash: String::new(),
        files: frozen_files(&commit, old.map(|f| f.files).filter(|_| !repick)),
        commit,
    };
    frozen.hash = corpus_hash(&frozen.corpus());
    std::fs::write(&path, frozen.render()).unwrap();
    eprintln!("wrote {}", path.display());
}

/// The files a freeze lists: the `kept` list while every file in it is there at `commit`, so an
/// edit to one solution moves no other between shards, or else the `LONGEST` longest solutions.
pub fn frozen_files(commit: &str, kept: Option<Vec<String>>) -> Vec<String> {
    pinned(commit);
    let tree = git(
        &["ls-tree", "-r", "-l", "-z", commit, "--", "corpus/problems"],
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // Each entry is `<mode> blob <object> <size>\t<path>`; a solution is `corpus/problems/<p>/port.cp`.
    let mut all: Vec<(String, usize)> = (tree.split(|&b| b == 0))
        .filter_map(|e| {
            let (meta, path) = std::str::from_utf8(e).ok()?.split_once('\t')?;
            let dir = path
                .strip_prefix("corpus/problems/")?
                .strip_suffix("/port.cp")?;
            let size = meta.split_whitespace().nth(3)?.parse().ok()?;
            (!dir.contains('/')).then(|| (path.to_string(), size))
        })
        .collect();
    if let Some(kept) = kept.filter(|k| k.iter().all(|f| all.iter().any(|(p, _)| p == f))) {
        return kept;
    }
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.truncate(LONGEST);
    all.into_iter().map(|(f, _)| f).collect()
}

/// `src` as typed forward: cut after each of its tokens.
pub fn prefixes(src: &str) -> Vec<String> {
    (tokens(src).into_iter())
        .map(|t| src[..t.end].to_string())
        .collect()
}

/// The per-commit sample's seed: the commit hash, or `CPL_RECOVER_SEED` to replay one.
pub fn commit_seed() -> u64 {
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
pub fn sample(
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
pub fn ratchet(name: &str, count: usize) -> Option<String> {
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
