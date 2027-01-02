//! Broken code never breaks the editor (check recover.no-internal, editor/testing.md §1a, §3):
//! each damage of the longest corpus solutions answers diagnostics, outline, folds, format
//! edits and fixes with no panic and no E9999 shown, every span in its file on char boundaries, every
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
//!
//! The prefix family (check.md 8, K0) is the dominant typing state: `PREFIXED` of the frozen
//! files, spread over them, each cut after every token, typed forward in one warm workspace. A
//! prefix keeps every answer invariant above, and the stability checks, with all it cut off as
//! its damage; it is not held to recover.cause-local, since a name used before the code that
//! declares it is typed is unresolved where it is used. The gate runs one prefix of each
//! solution, drawn by the commit hash; the nightly runs every prefix and ratchets each count as
//! `CHECK.prefix.N`.

use cpl_api::dev::CheckOnly;
use cpl_api::{Change, Depth, FileId, Snapshot, Workspace};
use cpl_base::tool::OutlineItem;
use cpl_diag::{codes, Diagnostic, Span};
use std::collections::BTreeSet;
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

mod mutants;
use mutants::*;

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

const SHARDS: usize = 8;
/// The checks whose findings the gate leaves to the nightly's ratchet, each counted per shard
/// as `CHECK.N` in `tests/metrics.toml`.
const CAUSE_LOCAL: &str = "recover.cause-local";
const STABLE_BEFORE: &str = "recover.stable-before";
const STABLE_CROSS: &str = "recover.stable-cross-item";
const MISSING_TYPED: &str = "recover.missing-typed";
const RATCHETED: [&str; 4] = [CAUSE_LOCAL, STABLE_BEFORE, STABLE_CROSS, MISSING_TYPED];
/// The finding of a damage that panicked the editor.
const PANICKED: &str = "panicked";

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
        "the files {FROZEN} lists at its commit are not the ones its hash froze (an edit to \
         the list or the pin by hand?); {refreeze}"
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
    let Frozen { commit, files, .. } = Frozen::read();
    let kept = vec![files[3].clone(), files[0].clone()];
    assert_eq!(frozen_files(&commit, Some(kept.clone())), kept);
    let gone = vec![files[0].clone(), "corpus/problems/gone/port.cp".to_string()];
    assert_eq!(frozen_files(&commit, Some(gone)).len(), LONGEST);
    let picked = frozen_files(&commit, None);
    assert_eq!(picked.len(), LONGEST);
}

#[test]
fn the_mutants_read_the_pinned_commit_not_the_working_tree() {
    let frozen = Frozen::read();
    let file = &frozen.files[0];
    let shown = git(&["show", &format!("{}:{file}", frozen.commit)], None).unwrap();
    let corpus = frozen.corpus();
    assert_eq!((&corpus[0].0, corpus[0].1.as_bytes()), (file, &shown[..]));
    let gone = "0000000000000000000000000000000000000001";
    let err = std::panic::catch_unwind(|| at_commit(gone, &frozen.files[..1])).unwrap_err();
    let msg = (err.downcast_ref::<String>()).expect("a formatted panic");
    assert!(
        msg.contains(&format!("git fetch --depth=1 origin {gone}")),
        "an unreadable pin names the fetch to run: {msg}"
    );
}

#[test]
fn the_prefix_family_types_its_solutions_forward() {
    let picked = Frozen::read().prefixed();
    assert_eq!(picked.len(), PREFIXED);
    assert!(
        picked.windows(2).all(|w| w[0] < w[1]),
        "a solution is picked twice"
    );
    let src = "fn f(a: Int) -> Int:\n    a + 1\n";
    let cut = prefixes(src);
    assert_eq!(cut.len(), tokens(src).len());
    assert_eq!(cut.first().map(String::as_str), Some("fn"));
    assert_eq!(cut.last().map(String::as_str), Some(src.trim_end()));
    assert!(cut.iter().all(|p| src.starts_with(p.as_str())));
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
    cause_local: bool,
) -> (Vec<String>, Tally) {
    let (mut out, mut tally) = (Vec::new(), Tally::default());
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
    if cause_local {
        let (far, added) = nonlocal(
            src,
            &intact.diags,
            text,
            &f.diagnostics(Depth::Full).unwrap(),
            &f.diagnostics(Depth::Syntax).unwrap(),
        );
        out.extend(far);
        tally.added = added;
    }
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
    let checked = s.check_only(&file).unwrap();
    let missing = untyped(&checked, src, text);
    if let Some(first) = &missing.2 {
        out.push(format!(
            "{MISSING_TYPED}: {} of {} missing expressions at the damage have no type; {first}",
            missing.0, missing.1
        ));
    }
    tally.before = (before.0, before.1);
    tally.cross = (cross.0, cross.1);
    tally.missing = (missing.0, missing.1);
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
/// answers alone and in the top level's items, as `(without a type, asked, the first said)`:
/// each should be a node whose type is not `<error>` (check.md 4.3, 4.4).
fn untyped(checked: &CheckOnly, src: &str, text: &str) -> (usize, usize, Option<String>) {
    let lines = damaged_lines(src, text);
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

/// The file's items as the parser cuts them (`split_items`: a statement with its block, its
/// `elif`/`else` branches and its decorators), each running to the next so the lines between
/// belong to one; an item holding a declaration the outline lists is `true`.
fn items(src: &str, outline: &[OutlineItem]) -> Vec<(Range<usize>, bool)> {
    let starts: Vec<usize> = (cpl_syntax::split_items(&cpl_syntax::lex(src).tokens).iter())
        .map(|i| i.span.start as usize)
        .collect();
    let ends = starts.iter().skip(1).copied().chain([src.len()]);
    (starts.iter().zip(ends).enumerate())
        .map(|(k, (&start, end))| {
            let r = if k == 0 { 0 } else { start }..end;
            let decl = (outline.iter()).any(|o| r.contains(&(o.name_range.start as usize)));
            (r, decl)
        })
        .collect()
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
    let marks = brackets(src);
    // A name in the expression the damage is inside reads it: `max(` resolves by its arguments.
    let cut = enclosing(&marks, lines.start).map_or(lines.start, |open| {
        src[..open].rfind('\n').map_or(0, |i| i + 1)
    });
    let mut out = [(0, 0, None), (0, 0, None)];
    for (k, n) in intact.names.iter().enumerate() {
        if intact.facts[k].is_none() {
            continue;
        }
        let reads_damaged = intact.decls[k].is_some_and(|d| within(d.start as usize, &damaged));
        // So does one whose statement names what another damaged item declares: a prefix cuts
        // off every item after it, and `map(v => g(v))` resolves by the `g` it cut off.
        let reads_cut = || {
            let read = words(&src[statement(src, &marks, n.start)]);
            (all.iter().zip(&damaged).zip(&declares))
                .any(|(((r, _), &d), decl)| d && !r.contains(&n.start) && !read.is_disjoint(decl))
        };
        let check = if n.end <= cut && within(n.start, &damaged) && !reads_damaged && !reads_cut() {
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

/// Each bracket outside comments and strings: where it is, and 1 opening or -1 closing.
fn brackets(src: &str) -> Vec<(usize, i32)> {
    let (mut out, mut chars) = (Vec::new(), src.char_indices().peekable());
    while let Some((i, c)) = chars.next() {
        match c {
            '(' | '[' | '{' => out.push((i, 1)),
            ')' | ']' | '}' => out.push((i, -1)),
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
    out
}

/// Where the outermost bracket still open at `at` opens, of `brackets`.
fn enclosing(marks: &[(usize, i32)], at: usize) -> Option<usize> {
    let mut open = Vec::new();
    for &(i, d) in marks.iter().take_while(|(i, _)| *i < at) {
        if d > 0 {
            open.push(i);
        } else {
            open.pop();
        }
    }
    open.first().copied()
}

/// The lines of the statement `at` is in: from the line its outermost open bracket opens on
/// through the first line end after `at` that closes every bracket opened since.
fn statement(src: &str, marks: &[(usize, i32)], at: usize) -> Range<usize> {
    let from = enclosing(marks, at).unwrap_or(at);
    let start = src[..from].rfind('\n').map_or(0, |i| i + 1);
    let (mut depth, mut next, mut end) = (0, marks.partition_point(|(i, _)| *i < start), at);
    loop {
        end = src[end..].find('\n').map_or(src.len(), |i| end + i);
        while let Some(&(_, d)) = marks.get(next).filter(|(i, _)| *i < end) {
            depth += d;
            next += 1;
        }
        if depth <= 0 || end == src.len() {
            return start..end;
        }
        end += 1;
    }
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
    // A top-level `if` is one item with its branches: damage in one branch reaches the others.
    let chain = "let n = 3\nif n == 3:\n    print(1)\nelif n > 3:\n    print(2)\nelse: print(3)\nprint(n)\n";
    let all: Vec<&str> = (items(chain, &[]).into_iter())
        .map(|(r, _)| chain[r].trim())
        .collect();
    let branches = "if n == 3:\n    print(1)\nelif n > 3:\n    print(2)\nelse: print(3)";
    assert_eq!(all, ["let n = 3", branches, "print(n)"]);
    // A comment above a declaration may sit in the outline's range; the name decides the item.
    let doc = "let n = 1\n// doubles\nfn f() -> Int:\n    2\n";
    let outline = Intact::of(&mut Workspace::closed(), doc).outline;
    let all: Vec<(&str, bool)> = (items(doc, &outline).into_iter())
        .map(|(r, decl)| (doc[r].trim(), decl))
        .collect();
    assert_eq!(
        all,
        [
            ("let n = 1\n// doubles", false),
            ("fn f() -> Int:\n    2", true)
        ]
    );
    let (at, marks) = (src.find("1, 2").unwrap(), brackets(src));
    assert_eq!(enclosing(&marks, at), src.find("add(\n").map(|i| i + 3));
    assert_eq!(enclosing(&marks, src.find("print").unwrap()), None);
    assert_eq!(enclosing(&brackets("\"(\" x"), 5), None);
    assert_eq!(&src[statement(src, &marks, at)], "let n = add(\n    1, 2)");
    let print = src.find("print").unwrap();
    assert_eq!(&src[statement(src, &marks, print)], "print(n)");
}

#[test]
fn a_name_reading_an_item_the_prefix_cut_off_reads_the_damage() {
    let src = "fn f(xs: List<Int>):\n    let t = xs.len()\n    let s = xs.map(v => g(v)).sum()\n    if t > 0:\n        print(s + t)\n\nfn g(v: Int) -> Int:\n    v * 2\n";
    let intact = Intact::of(&mut Workspace::closed(), src);
    let text = &src[..src.find("s + t").unwrap() + 1];
    let (mut warm, mut fresh) = (Workspace::closed(), Workspace::closed());
    let (found, tally) = check(&mut warm, &mut fresh, 0, text, src, &intact, false);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(tally.before.0, 0);
    assert!(
        tally.before.1 > 0,
        "`len` is before the cut and reads nothing cut off"
    );
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_0() {
    sweep(Family::Mutants, 0);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_1() {
    sweep(Family::Mutants, 1);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_2() {
    sweep(Family::Mutants, 2);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_3() {
    sweep(Family::Mutants, 3);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_4() {
    sweep(Family::Mutants, 4);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_5() {
    sweep(Family::Mutants, 5);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_6() {
    sweep(Family::Mutants, 6);
}

#[test]
fn slow_no_damage_breaks_an_editor_answer_7() {
    sweep(Family::Mutants, 7);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_0() {
    sweep(Family::Prefixes, 0);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_1() {
    sweep(Family::Prefixes, 1);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_2() {
    sweep(Family::Prefixes, 2);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_3() {
    sweep(Family::Prefixes, 3);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_4() {
    sweep(Family::Prefixes, 4);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_5() {
    sweep(Family::Prefixes, 5);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_6() {
    sweep(Family::Prefixes, 6);
}

#[test]
fn slow_no_prefix_breaks_an_editor_answer_7() {
    sweep(Family::Prefixes, 7);
}

/// The broken texts a sweep runs: the mutants, or the prefix family.
#[derive(Clone, Copy, PartialEq)]
enum Family {
    Mutants,
    Prefixes,
}

/// One shard of `family`: the gate's sample of it, or with `CPL_RECOVER_ALL` all of it.
fn sweep(family: Family, shard: usize) {
    let frozen = Frozen::read();
    let (corpus, kinds) = (frozen.corpus(), kinds());
    let full = cpl_env::RECOVER_ALL.is_set();
    let seed = (!full).then(|| {
        let seed = commit_seed();
        eprintln!("sample seed {seed:016x}; replay with CPL_RECOVER_SEED={seed:016x}");
        seed
    });
    let mutants = family == Family::Mutants;
    let chosen = (seed.filter(|_| mutants)).map(|seed| sample(&frozen, &corpus, &kinds, seed));
    let files: Vec<usize> = match family {
        Family::Mutants => (0..corpus.len()).filter(|i| i % SHARDS == shard).collect(),
        Family::Prefixes => (frozen.prefixed().into_iter().enumerate())
            .filter(|(j, _)| j % SHARDS == shard)
            .map(|(_, i)| i)
            .collect(),
    };
    // Each broken text of one solution the sweep runs, with what broke it.
    let texts = |i: usize| -> Vec<(&'static str, String)> {
        let (path, src) = &corpus[i];
        let mut out = Vec::new();
        match family {
            Family::Mutants => {
                for (ki, kind) in kinds.iter().enumerate() {
                    for (k, text) in frozen.mutants(path, src, kind).into_iter().enumerate() {
                        if chosen.as_ref().is_none_or(|c| c.contains(&(i, ki, k))) {
                            out.push((kind.name, text));
                        }
                    }
                }
            }
            Family::Prefixes => {
                let all = prefixes(src);
                let keep = seed.map(|seed| Rng(seed ^ fnv(&[path.as_bytes()])).pick(all.len(), 1));
                for (k, text) in all.into_iter().enumerate() {
                    if keep.as_ref().is_none_or(|p| p.contains(&k)) {
                        out.push(("prefix", text));
                    }
                }
            }
        }
        out
    };
    let (label, key) = if mutants {
        ("mutants", "")
    } else {
        ("prefixes", "prefix.")
    };
    let (mut warm, mut fresh) = (Workspace::closed(), Workspace::closed());
    let (mut broken, mut n, mut total) = (Vec::new(), 0, Tally::default());
    let started = std::time::Instant::now();
    for i in files {
        let (path, src) = &corpus[i];
        let texts = texts(i);
        if texts.is_empty() {
            continue;
        }
        eprintln!(
            "{:>6.1}s {n} {label}, {} findings; {path}",
            started.elapsed().as_secs_f64(),
            broken.len(),
        );
        let intact = Intact::of(&mut fresh, src);
        for (kind, text) in texts {
            n += 1;
            if let Some(dir) = cpl_env::RECOVER_WRITE.path() {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(format!("{label}-{shard}-{n}.cp")), &text).unwrap();
                continue;
            }
            let (found, tally) = catch_unwind(AssertUnwindSafe(|| {
                check(&mut warm, &mut fresh, n, &text, src, &intact, mutants)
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
                let kept = dir.join(format!("{key}{shard}-{n}.cp"));
                std::fs::write(&kept, &text).unwrap();
                eprintln!("  {label} kept in {}", kept.display());
            }
            for f in found {
                eprintln!("  [{kind}] {f}");
                broken.push(format!("{path} [{kind}]: {f}"));
            }
        }
    }
    let of = |f: &str, check: &str| f.contains(&format!("]: {check}:"));
    let far = broken.iter().filter(|f| of(f, CAUSE_LOCAL)).count();
    let (added, before, cross, missing) = (total.added, total.before, total.cross, total.missing);
    eprintln!(
        "{n} {label} in {:.1}s, {} findings",
        started.elapsed().as_secs_f64(),
        broken.len()
    );
    if mutants {
        eprintln!("recover.far: {far}; metric.diag-cascade baseline: {far} of {added} new diagnostics away from their damage");
    }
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
        let mut counts = vec![
            (STABLE_BEFORE, before.0),
            (STABLE_CROSS, cross.0),
            (MISSING_TYPED, missing.0),
        ];
        if mutants {
            counts.insert(0, ("recover.far", far));
        }
        let risen = (counts.into_iter())
            .filter_map(|(m, count)| ratchet(&format!("{m}.{key}{shard}"), count));
        panics.chain(risen).collect()
    } else {
        let ratcheted = |f: &String| RATCHETED.iter().any(|c| of(f, c));
        broken.into_iter().filter(|f| !ratcheted(f)).collect()
    };
    assert!(
        failed.is_empty(),
        "{} findings over {n} {label}:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
