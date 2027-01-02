//! `cargo xtask arch`: the static rules of handbook/design/v2/08-enforcement.md. Each rule
//! yields (key, count) violations; `arch-allow.toml` holds what is known, and a count may
//! only go down.
use crate::allow::{self, Counts};
use crate::rules::Arch;
use crate::ws::{self, Crate};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

// By path: xtask depends on no crate (its Cargo.toml).
#[allow(dead_code)]
#[path = "../../crates/cpl-build-id/src/tree.rs"]
mod tree;

const MAX_FILE_LINES: usize = 800;
const MAX_FN_LINES: usize = 80;

pub fn main(root: &Path, args: &[String]) -> bool {
    if let [flag, tree, rest @ ..] = args {
        if flag == "--root" {
            return main(Path::new(tree), rest);
        }
    }
    let mut base = None;
    let (mut fix, mut seed) = (false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--base" => base = it.next().cloned(),
            "--fix" => fix = true,
            "--seed" => seed = true,
            "--near" => return near(root),
            "--staged" => return staged(root, it.as_slice()),
            other => {
                eprintln!("arch: unknown argument {other}");
                return false;
            }
        }
    }
    check(root, base.as_deref(), fix, seed)
}

/// `arch --staged`: the checks on what the commit holds, not on the working tree, so an
/// unstaged edit or untracked file neither fails nor passes an unrelated commit (the commit
/// hook). With nothing unstaged that is this tree; else the index is checked out under
/// `target/staged-tree` and checked there, git still reading this repository and its index.
fn staged(root: &Path, rest: &[String]) -> bool {
    let Some(tree) = staged_tree(root) else {
        eprintln!("arch: could not check out the staged tree");
        return false;
    };
    if tree == root {
        return main(root, rest);
    }
    let Some(git_dir) = crate::output(root, "git", &["rev-parse", "--absolute-git-dir"]) else {
        return false;
    };
    let exe = std::env::current_exe().expect("the running xtask");
    let status = std::process::Command::new(exe)
        .args(["arch", "--root"])
        .arg(&tree)
        .args(rest)
        .env("GIT_DIR", git_dir.trim())
        .env("GIT_WORK_TREE", &tree)
        .status();
    status.is_ok_and(|s| s.success())
}

/// The tree a commit would hold: `root` itself when it has no unstaged edit and no untracked
/// file, else the index written out under `target/staged-tree`.
fn staged_tree(root: &Path) -> Option<std::path::PathBuf> {
    let unstaged = crate::output(root, "git", &["diff", "--name-only"])?;
    let untracked = crate::output(root, "git", &["ls-files", "--others", "--exclude-standard"])?;
    if unstaged.trim().is_empty() && untracked.trim().is_empty() {
        return Some(root.to_path_buf());
    }
    let tree = root.join("target/staged-tree");
    let _ = std::fs::remove_dir_all(&tree);
    std::fs::create_dir_all(&tree).ok()?;
    let prefix = format!("{}/", tree.display());
    crate::run(
        root,
        "git",
        &["checkout-index", "-a", &format!("--prefix={prefix}")],
    )
    .then_some(tree)
}

pub fn check(root: &Path, base: Option<&str>, fix: bool, seed: bool) -> bool {
    let arch = match std::fs::read_to_string(root.join("arch.toml"))
        .map_err(|e| e.to_string())
        .and_then(|t| Arch::parse(&t))
    {
        Ok(a) => a,
        Err(e) => {
            eprintln!("arch: {e}");
            return false;
        }
    };
    let crates = ws::crates(root);
    let found = measure(root, &arch, &crates);
    let allow_path = root.join("arch-allow.toml");
    let allowed = allow::parse(&std::fs::read_to_string(&allow_path).unwrap_or_default());
    let mut ok = true;
    let mut lowered = false;
    let mut next = Counts::new();
    for (rule, keys) in &found {
        for (key, &n) in keys {
            let had = (allowed.get(rule).and_then(|k| k.get(key))).map(|&a| allowance(rule, a));
            let room = allowance(rule, n);
            match had {
                _ if seed => {
                    next.entry(rule.clone())
                        .or_default()
                        .insert(key.clone(), room);
                }
                Some(a) if n <= a => {
                    lowered |= room < allowed[rule][key];
                    next.entry(rule.clone())
                        .or_default()
                        .insert(key.clone(), room.min(a));
                }
                _ => {
                    ok = false;
                    let a = had.unwrap_or(0);
                    eprintln!("arch: [{rule}] {key}: {n} (allowed {a}): {}", hint(rule));
                    if rule == "doc-commands" {
                        for name in crate::doccmds::dead(root).remove(key).unwrap_or_default() {
                            eprintln!("arch:   {name}");
                        }
                    }
                    if a > 0 {
                        next.entry(rule.clone()).or_default().insert(key.clone(), a);
                    }
                }
            }
        }
    }
    let dropped = (allowed.iter()).any(|(r, ks)| {
        ks.keys()
            .any(|k| !found.get(r).is_some_and(|f| f.contains_key(k)))
    });
    if let Some(base) = base {
        for line in raised_since(root, base, &allowed) {
            ok = false;
            eprintln!("arch: {line}; fix the code instead");
        }
    }
    for e in crate::debt::check(root)
        .into_iter()
        .chain(crate::links::check(root))
        .chain(crate::derived::check(root))
        .chain(crate::skill::check(root))
        .chain(crate::suites::check(root))
        .chain(crate::surface::check(root, &crates, fix || seed))
        .chain(crate::forms::check(root, fix || seed))
        .chain(crate::coercions::check(root))
        .chain(crate::metrics::check(root, &arch.groups, base, fix || seed))
        .chain(
            (crate::exit::unreferenced_scripts(root).into_iter())
                .map(|s| format!("scripts/{s} is run by nothing; delete it (arch.no-dead)")),
        )
        .chain(crate::exit::missing_scripts(root))
    {
        ok = false;
        eprintln!("arch: {e}");
    }
    if seed || (fix && (lowered || dropped)) {
        let _ = crate::artifact::write(&allow_path, allow::render(&next));
        eprintln!("arch: wrote arch-allow.toml");
    } else if lowered || dropped {
        eprintln!("arch: some counts dropped; `cargo xtask arch --fix` lowers arch-allow.toml");
    }
    ok
}

/// Every raise of a rule's allowlist total: by the working tree over `base`, and by each commit
/// in `base..HEAD` over its parent, so a raise can't hide behind a later lowering in the same
/// push (6eca8701b raised a count from 1910 to 1925 inside a batch that netted lower).
fn raised_since(root: &Path, base: &str, now: &Counts) -> Vec<String> {
    let at = |rev: &str| {
        crate::output(root, "git", &["show", &format!("{rev}:arch-allow.toml")])
            .map(|t| allow::parse(&t))
    };
    let mut out = Vec::new();
    // A commit that adds a rule to this file seeds the rule's allowlist; that is no raise.
    let measures = |args: &[&str]| {
        let mut a = vec!["diff", "--name-only"];
        a.extend(args);
        a.extend(["--", "xtask/src/arch.rs"]);
        crate::output(root, "git", &a).is_some_and(|o| !o.trim().is_empty())
    };
    if let Some(old) = at(base) {
        let seeds = measures(&[base]);
        out.extend(
            raises(&old, now, seeds).map(|r| format!("arch-allow.toml raises {r} over {base}")),
        );
    }
    let range = format!("{base}..HEAD");
    let commits = crate::output(
        root,
        "git",
        &["rev-list", "--reverse", &range, "--", "arch-allow.toml"],
    )
    .unwrap_or_default();
    for c in commits.lines() {
        let parent = format!("{c}^");
        if let (Some(old), Some(new)) = (at(&parent), at(c)) {
            let short = &c[..c.len().min(9)];
            let seeds = measures(&[&parent, c]);
            out.extend(raises(&old, &new, seeds).map(|r| format!("commit {short} raises {r}")));
        }
    }
    out
}

/// `[rule] from N to M` for each rule whose allowlist total `new` raises over `old`; a rule
/// `old` lacks is a new one being seeded when `seeds` (its measure changed alongside).
fn raises<'a>(old: &'a Counts, new: &'a Counts, seeds: bool) -> impl Iterator<Item = String> + 'a {
    let seeded = move |rule: &String| seeds && !old.contains_key(rule);
    new.keys()
        .filter(move |r| !seeded(r))
        .filter_map(move |rule| {
            let total = |c: &Counts| -> usize {
                (c.get(rule).into_iter().flatten())
                    .map(|(_, &n)| allowance(rule, n))
                    .sum()
            };
            let (was, now) = (total(old), total(new));
            (now > was).then(|| format!("[{rule}] from {was} to {now}"))
        })
}

/// What the allowlist records for `n` violations: exact, except file sizes, which are
/// held to the next multiple of 25 lines and fn sizes to 10, so a reformat or an import split doesn't trip them.
fn allowance(rule: &str, n: usize) -> usize {
    match rule {
        "file-lines" => n.div_ceil(25) * 25,
        "fn-lines" => n.div_ceil(10) * 10,
        _ => n,
    }
}

/// Whether a line names cpl-items' `Decls` table (not `StdGroupDecls` or a `Stage::Decls`).
fn names_decls(l: &str) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    l.match_indices("Decls").any(|(i, _)| {
        let before = &l[..i];
        let variant = before.ends_with("Stage::") || before.ends_with("Topic::");
        !variant && !before.ends_with(ident) && !l[i + "Decls".len()..].starts_with(ident)
    })
}

fn hint(rule: &str) -> &'static str {
    match rule {
        "decls-reach" => {
            "a reach into cpl-items' `Decls` table: read the item through a query; the count only \
             falls, to 0 at I6 (arch.no-decls-reach, items.md)"
        }
        "decls-whole" => "return the row from the signature that covers the read",
        "get-covered" => "depend on a keyed answer cut off by value",
        "scope-match" => "key the query by library or module instead of branching on scope",
        "std-mirror" => "use the same declaration query for every library",
        "arch-deps" => "a dependency edge handbook/design/v2/01-crates.md doesn't allow",
        "doc-commands" => {
            "a live doc names a script, xtask or cpl command or just recipe that doesn't exist: \
             name what replaced it, or say **missing** (doc.commands)"
        }
        "purity" => {
            "layer crates are pure: no fs/env/process/net/thread/clock/print/global state (01, P1); \
             each has a copy of plan/next/clippy-stage.toml as clippy.toml"
        }
        "hash-order" => {
            "use BTreeMap/IndexMap or a sorted Vec; HashMap order must not reach an answer (01)"
        }
        "answer-hash-order" => {
            "the backends and the driver build answers too: carry what reaches one in a \
             BTreeMap or a Vec in cpl_ir::order, never a HashMap's order (01)"
        }
        "ids-by-value" => "a semantic id is a by-value key deriving Ord (11-amendments V2-A1)",
        "no-name-gates" => "no behaviour from names after parsing: use a declared role (03)",
        "text-decisions" => {
            "decide from structure (a token kind, a role, an id), not a literal prefix or Debug text (arch.no-text-decisions)"
        }
        "file-lines" => "split the file: at most 800 lines in a compiler crate (architecture.md, size caps)",
        "fn-lines" => "split the fn: at most 80 lines in a compiler crate (architecture.md, size caps)",
        "driver-surface" => "cpl-dev/src/lib.rs exposes only `pub mod api;` (01)",
        "ignored-tests" => "#[ignore] needs a reason: #[ignore = \"why\"]",
        "shims" => "a `// shim:` re-export is temporary; point users at the new path",
        "facade-uses" => {
            "call cpl-api's `Workspace`, not the old driver facade, which goes at p2.1's exit (arch.no-facade, decisions.md 795)"
        }
        "swallowed-db" => {
            "propagate a db read's error with `?`, or read it through the driver's `answered`, which says it in the log (api.no-swallowed-db)"
        }
        "file-uris" => {
            "map a URI to a file through cpl-lsp's `uri` module, which decodes it (lsp.uri-roundtrip)"
        }
        "line-index" => {
            "convert offsets to lines through cpl_diag::LineIndex, which breaks lines on \\n, \\r\\n and \\r as LSP does (api.line-index)"
        }
        "word-at" => {
            "answer from the checker's resolution facts, not the word under the cursor (arch.no-facade, editor/resolution.md)"
        }
        "rule-uncovered" => "a spec rule no case cites; add a case with `// rule:` (case.conformance)",
        "engine-disagree" => {
            "the interpreter and the engine judge this case differently; fix the engine (case.agree)"
        }
        "contract-edges" => {
            "plan/next/architecture.md's contracts table does not allow this edge (arch.contracts)"
        }
        "std-names" => {
            "a std item's name in a compiler stage hides std behind the compiler: use a role or an intrinsic table (03)"
        }
        "no-cell" => {
            "hold state in plain fields behind `&mut self`: a cell or `Rc` keeps the compiler off threads and wasm (p1.9)"
        }
        "wildcard-arms" => {
            "name every variant: a `_ =>` arm lets a new form compile unhandled (guardrails G2)"
        }
        "bare-truncates" => {
            "rewind checker output through `Infer::rewind` or `probe`, which keep errors, obligations and resolutions together (editor/resolution.md §3)"
        }
        "untraced" => {
            "call queries through Db::get and run optimizer passes through `pass`, which trace them (arch.traced)"
        }
        "link-debt" => "keep link per instance and use keyed inputs (link-layers/steps/L0.md)",
        "opt-debt" => "reuse IR analysis and keep backend decisions in the backend (opt-split/steps/O0.md)",
        "unclassified" => "add the crate to arch.toml",
        "answer-features" => {
            "an answer crate declares no cargo feature or optional dependency: BUILD_ID's build script cannot see one (arch.build-inputs, std-artifact.md 8)"
        }
        "answer-includes" => {
            "an answer crate includes only its own sources, std/ or a file in cpl-build-id's tree::INCLUDED, which BUILD_ID hashes (arch.build-inputs)"
        }
        _ => "see handbook/design/v2/08-enforcement.md",
    }
}

/// What `BUILD_ID` cannot see in an answer crate (`cpl-driver`'s closure; std-artifact.md §8):
/// a cargo feature, which another crate's build script never learns, and an `include_*` of a
/// file outside the hashed set (its crates' sources, `tree::INCLUDED`) other than `std/`, which
/// is an input. Each is a violation with no allowance (arch.build-inputs).
fn build_inputs(root: &Path, f: &mut Found) {
    let mut hashed: Vec<PathBuf> = (tree::files(root, "cpl-driver", &[], tree::Std::With))
        .iter()
        .map(|p| lexical(p))
        .collect();
    hashed.sort();
    for name in tree::crates(root, "cpl-driver") {
        let dir = root.join("crates").join(&name);
        let toml = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
        let features = |l: &str| l.trim() == "[features]" || declares_optional(l);
        add(
            f,
            "answer-features",
            name.clone(),
            count_lines(&toml, features),
        );
        for file in ws::sources(&dir) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let code = non_test_code(&file, &text);
            let outside = (included_paths(&code).into_iter())
                .map(|p| lexical(&file.parent().unwrap_or(root).join(p)))
                .filter(|p| hashed.binary_search(p).is_err())
                .count();
            let key = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .display()
                .to_string();
            add(f, "answer-includes", key, outside);
        }
    }
}

/// An optional dependency, which is a feature by another name.
fn declares_optional(line: &str) -> bool {
    line.replace(' ', "").contains("optional=true")
}

/// The literal paths `code`'s `include_str!`, `include_bytes!` and `include!` calls name; a
/// computed one (`concat!(env!("OUT_DIR"), ..)`, written by the crate's own build script) is
/// left out.
fn included_paths(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for mac in ["include_str!(", "include_bytes!(", "include!("] {
        for (at, _) in code.match_indices(mac) {
            let rest = code[at + mac.len()..].trim_start();
            if let Some(lit) = rest.strip_prefix('"') {
                out.extend(lit.split('"').next());
            }
        }
    }
    out
}

/// `path` with its `.` and `..` folded away, without asking the file system.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// The one place a document URI becomes a file (lsp.md 3).
const URI_MAP: &str = "crates/cpl-lsp/src/uri.rs";

/// The one converter from offsets to lines (editor/core.md 7).
const LINE_INDEX: &str = "crates/cpl-diag/src/source.rs";

/// The editor's own code, where a line counted on `\n` alone disagrees with the client.
fn editor_code(key: &str) -> bool {
    [
        "crates/cpl-api/",
        "crates/cpl-ide/",
        "crates/cpl-lsp/",
        "crates/cpl-wasm/",
        "crates/cpl-fmt/",
    ]
    .iter()
    .any(|c| key.starts_with(c))
}

/// The old driver facade, which p2.1 deletes (editor/core.md).
pub const FACADE: &str = "crates/cpl-driver/src/facade.rs";

type Found = BTreeMap<String, BTreeMap<String, usize>>;

fn names_facade(l: &str) -> bool {
    !l.trim_start().starts_with("//") && l.contains("facade::")
}

fn add(f: &mut Found, rule: &str, key: String, n: usize) {
    if n > 0 {
        *f.entry(rule.to_string())
            .or_default()
            .entry(key)
            .or_default() += n;
    }
}

/// The size-capped measures of a compiler crate's file: its lines and each fn's, with the cap.
fn sizes(key: &str, text: &str, code: &str) -> Vec<(&'static str, String, usize, usize)> {
    let mut out = vec![(
        "file-lines",
        key.to_string(),
        text.lines().count(),
        MAX_FILE_LINES,
    )];
    for (fname, n) in fn_lengths(code) {
        out.push(("fn-lines", format!("{key}::{fname}"), n, MAX_FN_LINES));
    }
    out
}

/// `arch --near`: every file and fn within a tenth of its size cap (or of its allowance, when
/// over the cap), so a change splits it before the commit hook refuses the change that crosses.
fn near(root: &Path) -> bool {
    let Ok(arch) = std::fs::read_to_string(root.join("arch.toml"))
        .map_err(|e| e.to_string())
        .and_then(|t| Arch::parse(&t))
    else {
        eprintln!("arch: arch.toml does not parse");
        return false;
    };
    let allowed =
        allow::parse(&std::fs::read_to_string(root.join("arch-allow.toml")).unwrap_or_default());
    let mut rows = Vec::new();
    for (name, c) in ws::crates(root) {
        if !arch
            .layers
            .get(&name)
            .is_some_and(|l| l.rank <= DRIVER_RANK)
        {
            continue;
        }
        for file in ws::sources(&c.dir) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let key = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .display()
                .to_string();
            let code = non_test_code(&file, &text);
            rows.extend(near_rows(&allowed, sizes(&key, &text, &code)));
        }
    }
    rows.sort();
    for (room, rule, key, n, limit) in &rows {
        println!("{room:>4} left  {rule} {key}: {n} of {limit}");
    }
    eprintln!("arch: {} near their size cap", rows.len());
    true
}

type NearRow = (usize, &'static str, String, usize, usize);

fn near_rows(allowed: &Counts, sizes: Vec<(&'static str, String, usize, usize)>) -> Vec<NearRow> {
    (sizes.into_iter())
        .filter_map(|(rule, key, n, cap)| {
            let limit = match allowed.get(rule).and_then(|k| k.get(&key)) {
                Some(&a) => allowance(rule, a).max(cap),
                None => cap,
            };
            let room = limit.saturating_sub(n);
            (room * 10 <= cap && n <= limit).then_some((room, rule, key, n, limit))
        })
        .collect()
}

/// Count the declaration facade's old paths across files, so a move
/// between modules needs no new allowance (decls-facade/steps/S0.md).
fn declaration_debt(f: &mut Found, key: &str, code: &str) {
    use crate::checkstate::{path_sites, tokens};
    let driver = key.strip_prefix("crates/cpl-driver/src/");
    if driver.is_none() && !code.contains("get_covered") {
        return;
    }
    let ts = tokens(code);
    let count = |path: &[&str]| path_sites(&ts, path) as usize;
    if !key.starts_with("crates/cpl-db/") {
        add(
            f,
            "get-covered",
            "calls".into(),
            count(&[".", "get_covered"]),
        );
    }
    let Some(path) = driver else { return };
    if path == "db_items.rs" || path.starts_with("db_items/") {
        add(
            f,
            "decls-whole",
            "calls".into(),
            count(&[".", "whole", "("]),
        );
    }
    for scope in ["Std", "Program"] {
        add(
            f,
            "scope-match",
            scope.into(),
            count(&["Scope", "::", scope]),
        );
    }
    let mirrors = ts
        .windows(4)
        .filter(|w| w[..3] == ["impl", "Query", "for"] && w[3].starts_with("Std"))
        .count();
    add(f, "std-mirror", "queries".into(), mirrors);
}

/// Count by dependency, so moving code between files cannot hide a new
/// whole-program path or force a temporary allowance for the destination.
fn link_debt(f: &mut Found, key: &str, code: &str) {
    use crate::checkstate::{path_sites, struct_fields, tokens};
    let ts = tokens(code);
    let mut count = |name: &str, n: u64| add(f, "link-debt", name.into(), n as usize);
    count("LinkCtx", path_sites(&ts, &["LinkCtx"]));
    for name in ["fit_cty", "to_lookup_ty", "strip_lent"] {
        count(name, path_sites(&ts, &[name, "("]));
    }
    count(
        "cpl_own::lower",
        path_sites(&ts, &["cpl_own", "::", "lower", "("]),
    );
    count(
        "cpl_opt::optimize",
        path_sites(&ts, &["cpl_opt", "::", "optimize", "("]),
    );
    if key.starts_with("crates/cpl-driver/src/linked/") {
        let calls = path_sites(&ts, &["home", "("]) - path_sites(&ts, &["fn", "home", "("]);
        count("home calls", calls);
    }
    if key.starts_with("crates/cpl-link/") {
        count("Making fields", struct_fields(&ts, "Making").unwrap_or(0));
        count(
            "errors.push",
            path_sites(&ts, &["errors", ".", "push", "("]),
        );
    }
}

/// Count local proofs by their current entry points and syntax. A Loop
/// arm binding its children is a proxy for a private structured IR walk.
fn opt_debt(f: &mut Found, key: &str, code: &str, text: &str) {
    use crate::checkstate::{path_sites, tokens};
    let ts = tokens(code);
    let mut count = |name: &str, n: usize| add(f, "opt-debt", name.into(), n);
    let definitions = |names: &[&str]| {
        ts.windows(2)
            .filter(|w| w[0] == "fn" && names.contains(&w[1]))
            .count()
    };
    let walks = path_sites(&ts, &["Stmt", "::", "Loop", "("])
        - path_sites(&ts, &["Stmt", "::", "Loop", "(", ".."]);
    count("loop arms", walks as usize);
    let pairs = crate::checkstate::pairs(&ts);
    let uses = ts
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == ["uses", "["])
        .filter_map(|(i, _)| pairs[i + 1])
        .filter(|end| matches!(&ts[end + 1..], ["==" | "!=", n, ..] if n.parse::<usize>().is_ok()))
        .count();
    count("literal use counts", uses);
    if key.starts_with("crates/cpl-opt/") {
        // The engine's register effects are a separate contract. Its
        // direct and read methods operate on addresses and memory.
        count(
            "purity",
            definitions(&["direct", "read", "local_writes_only", "pure"]),
        );
        count(
            "privacy",
            definitions(&["escaped", "unaddressed", "private_locals"]),
        );
        count("C++ mentions", text.matches("C++").count());
        if key.starts_with("crates/cpl-opt/src/submission/") {
            count(
                "submission code lines",
                count_lines(code, |l| !l.trim().is_empty()),
            );
        }
    }
}

fn measure(root: &Path, arch: &Arch, crates: &BTreeMap<String, Crate>) -> Found {
    let mut f = Found::new();
    for (doc, names) in crate::doccmds::dead(root) {
        add(&mut f, "doc-commands", doc, names.len());
    }
    let (tools, shared, infra) = (
        arch.group("tools"),
        arch.group("shared"),
        arch.group("infra"),
    );
    for (name, c) in crates {
        if let Some(layer) = arch.layers.get(name) {
            for d in c.deps.difference(&layer.deps) {
                add(&mut f, "arch-deps", format!("{name} -> {d}"), 1);
            }
            for d in &c.dev_deps {
                let fine = arch
                    .layers
                    .get(d)
                    .is_some_and(|l| l.rank < layer.rank || d == "cpl-testkit")
                    || shared.contains(d)
                    || layer.rank >= 12;
                if !fine {
                    add(&mut f, "arch-deps", format!("{name} -dev-> {d}"), 1);
                }
            }
            if (0..=11).contains(&layer.rank) {
                let conf = |p: &Path| std::fs::read_to_string(p).ok();
                if conf(&c.dir.join("clippy.toml")) != conf(&root.join(STAGE_CLIPPY)) {
                    add(&mut f, "purity", format!("{name}/clippy.toml"), 1);
                }
            }
        } else if tools.contains(name) {
            for d in &c.deps {
                if !(tools.contains(d) || shared.contains(d) || arch.tool_compiler_deps.contains(d))
                {
                    add(&mut f, "arch-deps", format!("{name} -> {d}"), 1);
                }
            }
        } else if shared.contains(name) {
            for d in c.deps.difference(&shared) {
                add(&mut f, "arch-deps", format!("{name} -> {d}"), 1);
            }
        } else if !infra.contains(name) {
            add(&mut f, "unclassified", name.clone(), 1);
        }
    }
    build_inputs(root, &mut f);
    let rel = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
    let std_names = std_item_names(root);
    for c in crates.values() {
        for file in ws::integration_tests(&c.dir) {
            if let Ok(text) = std::fs::read_to_string(&file) {
                add(
                    &mut f,
                    "facade-uses",
                    rel(&file),
                    count_lines(&text, names_facade),
                );
            }
        }
    }
    for (name, c) in crates {
        let layer = arch.layers.get(name);
        let rank = layer.map(|l| l.rank);
        for file in ws::sources(&c.dir) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let key = rel(&file);
            let code = non_test_code(&file, &text);
            declaration_debt(&mut f, &key, &code);
            if matches!(
                name.as_str(),
                "cpl-driver" | "cpl-ir" | "cpl-link" | "cpl-own"
            ) {
                link_debt(&mut f, &key, &code);
            }
            if matches!(name.as_str(), "cpl-opt" | "cpl-engine") {
                opt_debt(&mut f, &key, &code, &text);
            }
            add(
                &mut f,
                "ignored-tests",
                key.clone(),
                count_lines(&text, |l| l.trim_start().starts_with("#[ignore]")),
            );
            add(
                &mut f,
                "shims",
                key.clone(),
                count_lines(&text, |l| l.contains("// shim:")),
            );
            let checker = key.starts_with("xtask/");
            if key != FACADE && !checker {
                add(
                    &mut f,
                    "facade-uses",
                    key.clone(),
                    count_lines(&text, names_facade),
                );
            }
            if !checker {
                let n = count_lines(&text, |l| l.contains("word_at("));
                add(&mut f, "word-at", key.clone(), n);
            }
            if !checker && key != LINE_INDEX {
                let n = count_lines(&text, |l| l.contains("struct LineIndex"));
                let split = |l: &str| l.contains("match_indices('\\n')");
                let n = n + if editor_code(&key) {
                    count_lines(&text, split)
                } else {
                    0
                };
                add(&mut f, "line-index", key.clone(), n);
            }
            if !checker && key.starts_with("crates/") {
                let n = crate::swallowed::swallowed(&code).len();
                add(&mut f, "swallowed-db", key.clone(), n);
            }
            if !checker && key != URI_MAP {
                let n = count_lines(&text, |l| l.contains("strip_prefix(\"file:"));
                add(&mut f, "file-uris", key.clone(), n);
            }
            if rank.is_some_and(|r| r <= DRIVER_RANK)
                && !["crates/cpl-items/", "crates/cpl-base/", "crates/cpl-ty/"]
                    .iter()
                    .any(|c| key.starts_with(c))
            {
                add(
                    &mut f,
                    "decls-reach",
                    key.clone(),
                    count_lines(&code, names_decls),
                );
            }
            if rank.is_some_and(|r| r <= DRIVER_RANK) {
                let n = crate::traced::bypasses(&key, &code);
                add(&mut f, "untraced", key.clone(), n);
                add(
                    &mut f,
                    "wildcard-arms",
                    key.clone(),
                    count_lines(&code, |l| l.trim_start().starts_with("_ =>")),
                );
                add(
                    &mut f,
                    "no-cell",
                    key.clone(),
                    count_lines(&code, names_a_cell),
                );
                if key.starts_with("crates/cpl-check/") && !key.ends_with("/probe.rs") {
                    let bare = |l: &str| {
                        ["errors.", "obligations.", "refused_names.", "resolved."]
                            .iter()
                            .any(|v| {
                                ["truncate(", "drain(", "clear()"]
                                    .iter()
                                    .any(|op| l.contains(&format!("{v}{op}")))
                            })
                    };
                    add(
                        &mut f,
                        "bare-truncates",
                        key.clone(),
                        count_lines(&code, bare),
                    );
                }
                for (rule, key, n, cap) in sizes(&key, &text, &code) {
                    if n > cap {
                        add(&mut f, rule, key, n);
                    }
                }
            }
            if let (Some(r), Some(layer)) = (rank, layer) {
                if (0..=11).contains(&r) {
                    let n = count_lines(&code, |l| {
                        PURITY
                            .iter()
                            .any(|p| l.contains(p) && !layer.purity_exempt.iter().any(|e| e == p))
                    });
                    add(&mut f, "purity", key.clone(), n);
                }
                let hashed = |l: &str| {
                    !l.trim_start().starts_with("use ")
                        && (l.contains("HashMap") || l.contains("HashSet"))
                };
                if (11..=DRIVER_RANK).contains(&r) {
                    add(
                        &mut f,
                        "answer-hash-order",
                        key.clone(),
                        count_lines(&code, hashed),
                    );
                }
                if (3..=10).contains(&r) {
                    add(
                        &mut f,
                        "hash-order",
                        key.clone(),
                        count_lines(&code, hashed),
                    );
                    let n = count_lines(&code, |l| {
                        !is_spelling(l) && NAME_GATES.iter().any(|p| l.contains(p))
                    });
                    add(&mut f, "no-name-gates", key.clone(), n);
                    let n = count_lines(&code, |l| !is_spelling(l) && decides_from_text(l));
                    add(&mut f, "text-decisions", key.clone(), n);
                    let n: usize = (code.lines())
                        .map(|l| literals(l).filter(|w| std_names.contains(*w)).count())
                        .sum();
                    add(&mut f, "std-names", key.clone(), n);
                }
            }
        }
    }
    for rule in crate::coverage::uncovered(root) {
        add(&mut f, "rule-uncovered", rule, 1);
    }
    for case in crate::coverage::disagreeing(root) {
        add(&mut f, "engine-disagree", case, 1);
    }
    for edge in crate::contracts::violations(root, crates) {
        add(&mut f, "contract-edges", edge, 1);
    }
    for name in ID_CRATES {
        let Some(c) = crates.get(*name) else { continue };
        for file in ws::sources(&c.dir) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            add(&mut f, "ids-by-value", rel(&file), ids_without_ord(&text));
        }
    }
    if let Ok(lib) = std::fs::read_to_string(root.join("crates/cpl-driver/src/lib.rs")) {
        let n = count_lines(&non_test_code(Path::new("lib.rs"), &lib), |l| {
            l.starts_with("pub ") && l.trim() != "pub mod api;"
        });
        add(
            &mut f,
            "driver-surface",
            "crates/cpl-driver/src/lib.rs".into(),
            n,
        );
    }
    f
}

/// Crates defining the ids every answer is keyed by.
const ID_CRATES: &[&str] = &["cpl-base", "cpl-ty"];

/// `pub struct …Id` definitions whose derive list lacks `Ord`: an id must sort by what it
/// names, so ordered output never depends on discovery or interning order.
fn ids_without_ord(text: &str) -> usize {
    let mut derive = "";
    let mut n = 0;
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with("#[derive(") {
            derive = l;
        } else if let Some(rest) = l.strip_prefix("pub struct ") {
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
            if name.ends_with("Id") && !derive.contains(" Ord") {
                n += 1;
            }
            derive = "";
        } else if !l.starts_with("#[") && !l.starts_with("///") {
            derive = "";
        }
    }
    n
}

/// The clippy config every stage crate carries as its `clippy.toml` (check arch.purity).
const STAGE_CLIPPY: &str = "plan/next/clippy-stage.toml";

const PURITY: &[&str] = &[
    "std::fs",
    "std::env",
    "std::process",
    "std::net",
    "std::thread",
    "Instant::now",
    "SystemTime",
    "println!",
    "eprintln!",
    "print!(",
    "eprint!(",
    "dbg!(",
    "thread_local!",
    "static mut ",
    "Mutex",
    "clippy::disallowed",
];

/// The names std declares (`fn`, `struct`, `trait`, `enum`, `type` at a line's start), which a
/// compiler stage must reach by role, never by spelling; less the intrinsic ids std names. The
/// old pipeline's frozen std adds its ids until it goes (p2.9); an id then unnamed counts again.
fn std_item_names(root: &Path) -> std::collections::BTreeSet<String> {
    let (mut out, mut ids) = (
        std::collections::BTreeSet::new(),
        std::collections::BTreeSet::new(),
    );
    for file in crate::exit::files(&root.join("std"), "cp") {
        for line in std::fs::read_to_string(&file).unwrap_or_default().lines() {
            let line = line.strip_prefix("pub ").unwrap_or(line);
            for kw in ["fn ", "struct ", "trait ", "enum ", "type "] {
                if let Some(rest) = line.strip_prefix(kw) {
                    let name: String = (rest.chars())
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        out.insert(name);
                    }
                }
            }
        }
    }
    for file in crate::exit::files(&root.join("std"), "cp") {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        ids.extend(text.lines().flat_map(intrinsic_ids).map(str::to_owned));
    }
    &out - &ids
}

/// The ids a std line names with `@intrinsic("id")`: the intrinsic table, which the rule's
/// remedy points to, so a stage spelling one names an intrinsic, not a std item.
/// The primitive ids a std line names: `@intrinsic("id")` and `@fast(id)`.
fn intrinsic_ids(line: &str) -> impl Iterator<Item = &str> {
    let intrinsic = (line.split("@intrinsic(\"").skip(1)).filter_map(|r| r.split('"').next());
    let fast = (line.split("@fast(").skip(1)).filter_map(|r| r.split(')').next());
    intrinsic.chain(fast)
}

/// The string literals on a line that are bare identifiers: `"len"`, not `"a len"`.
fn literals(line: &str) -> impl Iterator<Item = &str> {
    line.split('"')
        .skip(1)
        .step_by(2)
        .filter(|w| !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

/// The driver's rank in arch.toml: it and every crate under it are the compiler.
const DRIVER_RANK: u32 = 12;

const NAME_GATES: &[&str] = &[
    "== \"",
    "!= \"",
    "\"std\"",
    "\"core\"",
    "\"prelude\"",
    "(\"std.",
    "\"std::",
];

/// A line that tests text against a literal, or tests `Debug` output (check
/// arch.no-text-decisions): after parsing, a stage decides from structure (a token kind, a role,
/// an id), never from how something is spelled or printed.
fn decides_from_text(line: &str) -> bool {
    const TESTS: [&str; 5] = [
        "starts_with(\"",
        "ends_with(\"",
        "strip_prefix(\"",
        "strip_suffix(\"",
        ".contains(\"",
    ];
    let debug = line.contains(":?}") || line.contains("{:?");
    let compares = [
        "==",
        "!=",
        ".contains(",
        "starts_with(",
        "ends_with(",
        "match ",
    ]
    .iter()
    .any(|c| line.contains(c));
    TESTS.iter().any(|t| line.contains(t)) || (debug && compares)
}

/// A row of a table spelling an enum (`Role::Core => "core",`): it names the variant, it does
/// not gate behaviour on a name.
fn is_spelling(line: &str) -> bool {
    let l = line.trim();
    let Some((pat, lit)) = l.split_once(" => ") else {
        return false;
    };
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == ':';
    !pat.is_empty()
        && pat.chars().all(ident)
        && lit.len() >= 3
        && lit.starts_with('"')
        && lit.ends_with("\",")
        && lit[1..lit.len() - 2].chars().all(|c| c != '"')
}

/// Whether `line` names shared mutable or thread-bound state: `Rc`, `Weak`, a std cell,
/// `thread_local!` or `static mut`. A type of the language's own named `Cell` is not one.
fn names_a_cell(line: &str) -> bool {
    const WORDS: [&str; 6] = [
        "Rc",
        "Weak",
        "RefCell",
        "OnceCell",
        "UnsafeCell",
        "thread_local",
    ];
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut words = line.split(|c: char| !ident(c));
    words.any(|w| WORDS.contains(&w))
        || ["std::cell::", "static mut "]
            .iter()
            .any(|p| line.contains(p))
        || line
            .match_indices("Cell<")
            .any(|(i, _)| !line[..i].ends_with(ident))
}

fn count_lines(text: &str, pred: impl Fn(&str) -> bool) -> usize {
    text.lines().filter(|l| pred(l)).count()
}

/// The file's code without comments and without its tests: test files are skipped whole,
/// and a file's text from a column-0 `#[cfg(test)]` on is its test module.
/// Each fn's name and its lines from the `fn` line to its closing brace, for code with comments
/// already stripped. Braces inside string and char literals are skipped.
fn fn_lengths(code: &str) -> Vec<(String, usize)> {
    let lines: Vec<&str> = code.lines().collect();
    let mut out = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let Some(name) = fn_name(line) else { continue };
        let mut depth = 0i64;
        let mut opened = false;
        'scan: for (i, l) in lines.iter().enumerate().skip(start) {
            for d in braces(l) {
                depth += d;
                opened |= d > 0;
                if opened && depth == 0 {
                    out.push((name.to_string(), i - start + 1));
                    break 'scan;
                }
            }
            if !opened && l.trim_end().ends_with(';') {
                break;
            }
        }
    }
    out
}

/// The fn a line declares, if it starts one: `[pub[(..)]] [const] [async] [unsafe] fn name`.
fn fn_name(line: &str) -> Option<&str> {
    let mut t = line.trim_start();
    if let Some(r) = t.strip_prefix("pub") {
        t = match r.strip_prefix('(') {
            Some(r) => r.split_once(')')?.1,
            None => r,
        }
        .trim_start();
    }
    for q in ["const ", "async ", "unsafe ", "extern \"C\" "] {
        t = t.strip_prefix(q).unwrap_or(t).trim_start();
    }
    let rest = t.strip_prefix("fn ")?;
    let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    (end > 0).then(|| &rest[..end])
}

/// +1 per `{` and -1 per `}` outside string and char literals, in order.
fn braces(line: &str) -> Vec<i64> {
    let b = line.as_bytes();
    let (mut out, mut i, mut in_str) = (Vec::new(), 0, false);
    while i < b.len() {
        match (in_str, b[i]) {
            (true, b'\\') => i += 1,
            (true, b'"') | (false, b'"') => in_str = !in_str,
            (false, b'\'') if b.get(i + 2) == Some(&b'\'') => i += 2,
            (false, b'\'') if b.get(i + 1) == Some(&b'\\') => {
                i += b[i + 2..]
                    .iter()
                    .position(|&c| c == b'\'')
                    .map_or(0, |p| p + 2)
            }
            (false, b'{') => out.push(1),
            (false, b'}') => out.push(-1),
            _ => {}
        }
        i += 1;
    }
    out
}

pub(crate) fn non_test_code(path: &Path, text: &str) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let in_tests_dir = path.components().any(|c| c.as_os_str() == "tests");
    if name == "tests.rs" || name.ends_with("_tests.rs") || in_tests_dir {
        return String::new();
    }
    let mut out = String::new();
    // Inside a `#[cfg(test)]` item: its brace depth so far. Only that item is test code; the
    // code after it is checked like any other.
    let mut test_item: Option<i64> = None;
    for line in text.lines() {
        if let Some(depth) = &mut test_item {
            *depth += brace_depth(line);
            if *depth <= 0 && (line.contains('}') || line.trim_end().ends_with(';')) {
                test_item = None;
            }
            continue;
        }
        if line.starts_with("#[cfg(test)]") {
            test_item = Some(0);
            continue;
        }
        let t = line.trim_start();
        if t.starts_with("//") {
            continue;
        }
        out.push_str(strip_trailing_comment(line));
        out.push('\n');
    }
    out
}

/// How far `line` opens braces, less how far it closes them, past strings, char literals and a
/// trailing `//` comment, so a test's `"{"` doesn't end its item early.
fn brace_depth(line: &str) -> i64 {
    let (mut depth, mut cs) = (0, line.chars().peekable());
    while let Some(c) = cs.next() {
        match c {
            '"' => {
                while let Some(c) = cs.next() {
                    match c {
                        '\\' => drop(cs.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '\'' => {
                let ahead: Vec<char> = cs.clone().take(3).collect();
                match ahead.as_slice() {
                    ['\\', _, '\''] => drop((cs.next(), cs.next(), cs.next())),
                    [_, '\'', ..] => drop((cs.next(), cs.next())),
                    _ => {}
                }
            }
            '/' if cs.peek() == Some(&'/') => break,
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn strip_trailing_comment(line: &str) -> &str {
    let mut in_str = false;
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'/' if !in_str && b.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The commit hook checks what the commit holds: a staged edit, not the unstaged one over it
    /// nor an untracked file.
    #[test]
    fn the_staged_tree_is_what_the_commit_holds() {
        let dir = std::env::temp_dir().join(format!("xtask-staged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| assert!(crate::run(&dir, "git", args), "git {args:?}");
        git(&["init", "-q"]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "a",
        ]);
        crate::artifact::write(dir.join("f"), "one\n").unwrap();
        git(&["add", "f"]);
        assert_eq!(
            staged_tree(&dir).unwrap(),
            dir,
            "nothing unstaged: the tree itself"
        );
        crate::artifact::write(dir.join("f"), "two\n").unwrap();
        crate::artifact::write(dir.join("new"), "x").unwrap();
        let tree = staged_tree(&dir).unwrap();
        assert_eq!(tree, dir.join("target/staged-tree"));
        assert_eq!(std::fs::read_to_string(tree.join("f")).unwrap(), "one\n");
        assert!(!tree.join("new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn near_lists_what_is_within_a_tenth_of_its_cap_or_allowance() {
        let mut allowed = Counts::new();
        allowed
            .entry("file-lines".into())
            .or_default()
            .insert("big.rs".into(), 1210);
        let sizes = vec![
            ("file-lines", "a.rs".to_string(), 790, 800),
            ("file-lines", "b.rs".to_string(), 700, 800),
            ("file-lines", "big.rs".to_string(), 1190, 800),
            ("fn-lines", "a.rs::f".to_string(), 75, 80),
            ("fn-lines", "a.rs::g".to_string(), 60, 80),
        ];
        let keys: Vec<String> = near_rows(&allowed, sizes)
            .into_iter()
            .map(|r| r.2)
            .collect();
        assert_eq!(keys, ["a.rs", "big.rs", "a.rs::f"]);
    }

    #[test]
    fn text_decisions_are_literal_prefix_tests_and_debug_comparisons() {
        for l in [
            "if !text.starts_with(\"Self.\") {",
            "let a = t.strip_prefix(\"Self.\")?;",
            "if format!(\"{ty:?}\") == want {",
            "(n.contains(\"$\")).then_some(1)",
        ] {
            assert!(decides_from_text(l), "{l}");
        }
        for l in [
            "let s = text.starts_with(|c: char| c.is_ascii_uppercase());",
            "let text = format!(\"bounds `{t:?}`\");",
            "Role::Core => \"core\",",
        ] {
            assert!(is_spelling(l) || !decides_from_text(l), "{l}");
        }
    }

    #[test]
    fn an_include_names_its_literal_path_folded_against_its_file() {
        let code = "const A: &str = include_str!(\"../../../spec/lib/inventory.md\");\n\
                    const B: &[u8] = include_bytes!( \"data.bin\");\n\
                    include!(concat!(env!(\"OUT_DIR\"), \"/gen.rs\"));\n";
        assert_eq!(
            included_paths(code),
            ["../../../spec/lib/inventory.md", "data.bin"]
        );
        let file = Path::new("/r/crates/cpl-std/src/inventory.rs");
        let at = lexical(
            &file
                .parent()
                .unwrap()
                .join("../../../spec/lib/inventory.md"),
        );
        assert_eq!(at, Path::new("/r/spec/lib/inventory.md"));
    }

    #[test]
    fn an_optional_dependency_is_a_feature() {
        assert!(declares_optional(
            "serde = { workspace = true, optional = true }"
        ));
        assert!(!declares_optional("serde.workspace = true"));
    }

    #[test]
    fn the_answer_crates_include_only_what_build_id_hashes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut f = Found::new();
        build_inputs(&root, &mut f);
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn code_after_a_test_only_item_is_still_checked() {
        let text = "fn a() {}\n#[cfg(test)]\nfn t() {\n    x(\"}\", '}');\n}\n#[cfg(test)]\nuse y;\nfn b() {}\n";
        let code = non_test_code(Path::new("lib.rs"), text);
        assert_eq!(code, "fn a() {}\nfn b() {}\n");
    }

    #[test]
    fn an_intrinsic_id_is_the_literal_inside_its_call() {
        let ids: Vec<_> =
            intrinsic_ids(r#"pub fn abs(x: Int) -> Int = @intrinsic("abs")"#).collect();
        assert_eq!(ids, ["abs"]);
        assert_eq!(intrinsic_ids("fn abs(x: Int) -> Int { x }").count(), 0);
    }

    #[test]
    fn a_cell_is_named_by_its_std_word_not_by_a_type_called_cell() {
        let named = [
            "made: HashMap<K, std::rc::Rc<F>>,",
            "seen: RefCell<Vec<u8>>,",
            "flag: std::cell::Cell<bool>,",
            "hit: Cell<bool>,",
            "thread_local! {",
            "static mut N: u32 = 0;",
        ];
        assert!(named.iter().all(|l| names_a_cell(l)));
        let not = [
            "made: HashMap<K, Arc<F>>,",
            "(true, _) => Hands::Cell,",
            "cells: Vec<cells::Cell>,",
            "fn lend_cell(&mut self, c: &Cell) {",
            "let rc = weak + 1;",
        ];
        assert!(!not.iter().any(|l| names_a_cell(l)));
    }

    #[test]
    fn a_raise_counts_by_rule_total_and_file_sizes_by_their_allowance() {
        let counts = |rows: &[(&str, &str, usize)]| {
            let mut c = Counts::new();
            for (r, k, n) in rows {
                c.entry(r.to_string())
                    .or_default()
                    .insert(k.to_string(), *n);
            }
            c
        };
        let old = counts(&[("shims", "a", 2), ("file-lines", "f", 1210)]);
        let moved = counts(&[("shims", "b", 2), ("file-lines", "f", 1220)]);
        assert_eq!(raises(&old, &moved, false).count(), 0);
        let raised = counts(&[
            ("shims", "a", 2),
            ("shims", "b", 1),
            ("file-lines", "f", 1210),
        ]);
        assert_eq!(
            raises(&old, &raised, false).collect::<Vec<_>>(),
            ["[shims] from 2 to 3"]
        );
        assert_eq!(
            literals(r#"f("len", "a b", x) == "Int""#).collect::<Vec<_>>(),
            ["len", "Int"]
        );
        let seeded = counts(&[
            ("shims", "a", 2),
            ("file-lines", "f", 1210),
            ("wild", "w", 9),
        ]);
        assert_eq!(raises(&old, &seeded, true).count(), 0);
        assert_eq!(raises(&old, &seeded, false).count(), 1);
    }

    #[test]
    fn declaration_counts_only_include_production_calls() {
        let file = "crates/cpl-driver/src/db_items/read.rs";
        let src = r#"
            impl Query for StdRead {}
            impl Query for Read {}
            fn whole() { self.whole(); db.get_covered::<T>(k); }
            match scope { Scope::Std => "Scope::Program", Scope::Program(_) => "" }
            // self.whole()
#[cfg(test)]
fn test() { self.whole(); }
        "#;
        let mut found = Found::new();
        declaration_debt(&mut found, file, &non_test_code(Path::new(file), src));
        declaration_debt(&mut found, "crates/cpl-db/src/db.rs", src);
        assert_eq!(found["decls-whole"]["calls"], 1);
        assert_eq!(found["get-covered"]["calls"], 1);
        assert_eq!(found["scope-match"]["Std"], 1);
        assert_eq!(found["scope-match"]["Program"], 1);
        assert_eq!(found["std-mirror"]["queries"], 1);
    }

    #[test]
    fn link_counts_exclude_test_paths_and_home_definitions() {
        let file = "crates/cpl-driver/src/linked/per.rs";
        let src = "fn home() {}\nfn f() { home(); cpl_own::lower(p); }\n#[cfg(test)]\nfn compare() { cpl_own::lower(p); }";
        let mut found = Found::new();
        link_debt(&mut found, file, &non_test_code(Path::new(file), src));
        assert_eq!(found["link-debt"]["home calls"], 1);
        assert_eq!(found["link-debt"]["cpl_own::lower"], 1);
    }

    #[test]
    fn optimizer_counts_indexed_uses_and_loop_destructuring() {
        let src = "uses[*l] == 2 || uses[args[i]] != 3 || uses[l] == other[l];\n\
                   Stmt::Loop(..) => false, Stmt::Loop(a, b, _) => visit(a, b)";
        let mut found = Found::new();
        opt_debt(&mut found, "crates/cpl-opt/src/lib.rs", src, src);
        assert_eq!(found["opt-debt"]["literal use counts"], 2);
        assert_eq!(found["opt-debt"]["loop arms"], 1);
    }

    #[test]
    fn fn_lengths_run_to_the_closing_brace() {
        let code = "pub(crate) fn a(x: u8) -> u8 {\n    let s = \"}\";\n    if x > 0 { '}' as u8 } else { b'{' }\n}\nfn decl();\nimpl T {\n    const fn b() {}\n}\nfn c()\nwhere\n    T: X,\n{\n}\n";
        assert_eq!(
            fn_lengths(code),
            [
                ("a".to_string(), 4),
                ("b".to_string(), 1),
                ("c".to_string(), 5)
            ]
        );
    }
}
