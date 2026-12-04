//! Broken code never breaks the editor (check recover.no-internal, editor/testing.md §1a, §3):
//! each damage of the longest corpus solutions answers diagnostics, outline, folds, format
//! edits and fixes with no panic and no E9999, every span in its file on char boundaries, every
//! named item in the outline (check api.outline-broken), the
//! same answer twice, and the same answer in a workspace that saw every earlier damage as in
//! a file it never saw before. A fix applied adds no syntax error. Every new diagnostic stays
//! by its cause (check recover.cause-local): in the damaged statement, its block and header (a
//! parse error anywhere in the damaged item), or about a name written there.
//!
//! The commit gate damages a sample of the solutions and fails on any finding. The nightly
//! (`CPL_RECOVER_ALL`) damages all 200 and fails on a panic, listing every other finding. The
//! solutions are dealt to `SHARDS` tests, so nextest runs them side by side and the nightly
//! runs each in its own job.

use cpl_api::{Change, Depth, FileId, Snapshot, Workspace};
use cpl_diag::{codes, Diagnostic, Span};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

/// Solutions damaged at all, longest first; the gate takes every `SAMPLE`-th.
const LONGEST: usize = 200;
const SAMPLE: usize = 50;
const SHARDS: usize = 8;
/// Places each damage kind is tried at in one solution, spread through it.
const PLACES: usize = 4;
/// The finding of a damage that panicked the editor.
const PANICKED: &str = "panicked";

/// One way to damage a solution: its name and the damaged texts it makes.
struct Kind {
    name: &'static str,
    damage: fn(&str) -> Vec<String>,
}

fn kinds() -> Vec<Kind> {
    vec![
        Kind {
            name: "token deleted",
            damage: |s| at_tokens(s, |s, t| cut(s, t.clone(), "")),
        },
        Kind {
            name: "opener only",
            damage: |s| at_chars(s, "([{", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "closer only",
            damage: |s| at_chars(s, ")]}", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "colon deleted",
            damage: |s| at_text(s, ":\n", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "arrow broken",
            damage: |s| at_text(s, "->", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "fat arrow broken",
            damage: |s| at_text(s, "=>", |s, i| cut(s, i..i + 1, "")),
        },
        Kind {
            name: "indent deleted",
            damage: |s| at_text(s, "\n    ", |s, i| cut(s, i + 1..i + 5, "")),
        },
        Kind {
            name: "indent added",
            damage: |s| at_text(s, "\n", |s, i| cut(s, i + 1..i + 1, "    ")),
        },
        Kind {
            name: "newline deleted",
            damage: |s| at_text(s, "\n", |s, i| cut(s, i..i + 1, " ")),
        },
        Kind {
            name: "keyword deleted",
            damage: |s| at_words(s, KEYWORDS, |s, w| cut(s, w, "")),
        },
        Kind {
            name: "keyword prefix",
            damage: |s| at_words(s, KEYWORDS, |s, w| cut(s, w.end - 1..w.end, "")),
        },
        Kind {
            name: "stray dot",
            damage: |s| at_tokens(s, |s, t| cut(s, t.end..t.end, ".")),
        },
        Kind {
            name: "stray paren",
            damage: |s| at_tokens(s, |s, t| cut(s, t.end..t.end, "(")),
        },
        Kind {
            name: "stray comma",
            damage: |s| at_tokens(s, |s, t| cut(s, t.end..t.end, ",")),
        },
        Kind {
            name: "stray equals",
            damage: |s| at_tokens(s, |s, t| cut(s, t.end..t.end, "=")),
        },
        Kind {
            name: "tab",
            damage: |s| at_text(s, "\n    ", |s, i| cut(s, i + 1..i + 1, "\t")),
        },
        Kind {
            name: "lone cr",
            damage: |s| at_text(s, "\n", |s, i| cut(s, i..i + 1, "\r")),
        },
        Kind {
            name: "non-ascii",
            damage: |s| at_tokens(s, |s, t| cut(s, t.end..t.end, "é")),
        },
        Kind {
            name: "line doubled",
            damage: |s| {
                at_text(s, "\n", |s, i| {
                    let end = s[i + 1..].find('\n').map_or(s.len(), |e| i + 1 + e);
                    cut(s, end..end, &format!("\n{}", &s[i + 1..end]))
                })
            },
        },
        Kind {
            name: "= for ==",
            damage: |s| at_text(s, "==", |s, i| cut(s, i..i + 2, "=")),
        },
        Kind {
            name: "== for =",
            damage: |s| at_text(s, " = ", |s, i| cut(s, i + 1..i + 2, "==")),
        },
        Kind {
            name: "= for :",
            damage: |s| at_text(s, ": ", |s, i| cut(s, i..i + 1, " =")),
        },
        Kind {
            name: "cut mid-signature",
            damage: |s| at_text(s, "fn ", |s, i| cut(s, mid_line(s, i)..s.len(), "")),
        },
        Kind {
            name: "cut mid-type-arguments",
            damage: |s| at_text(s, "<", |s, i| cut(s, i + 1..s.len(), "")),
        },
        Kind {
            name: "cut mid-decorator",
            damage: |s| at_text(s, "@", |s, i| cut(s, i + 2..s.len(), "")),
        },
        Kind {
            name: "cut mid-use",
            damage: |s| at_text(s, "use ", |s, i| cut(s, mid_line(s, i)..s.len(), "")),
        },
        Kind {
            name: "cut mid-string",
            damage: |s| at_text(s, "\"", |s, i| cut(s, i + 1..s.len(), "")),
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

/// `PLACES` of `all`, spread from first to last.
fn spread<T: Clone>(all: &[T]) -> Vec<T> {
    let n = all.len();
    let picks = (0..PLACES.min(n)).map(|k| all[k * n / PLACES.min(n).max(1)].clone());
    picks.collect()
}

fn at_text(s: &str, what: &str, f: fn(&str, usize) -> String) -> Vec<String> {
    let all: Vec<usize> = s.match_indices(what).map(|(i, _)| i).collect();
    spread(&all).into_iter().map(|i| f(s, i)).collect()
}

fn at_chars(s: &str, which: &str, f: fn(&str, usize) -> String) -> Vec<String> {
    let all: Vec<usize> = (s.char_indices())
        .filter(|(_, c)| which.contains(*c))
        .map(|(i, _)| i)
        .collect();
    spread(&all).into_iter().map(|i| f(s, i)).collect()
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

fn at_tokens(s: &str, f: fn(&str, &std::ops::Range<usize>) -> String) -> Vec<String> {
    spread(&tokens(s)).iter().map(|t| f(s, t)).collect()
}

fn at_words(s: &str, words: &[&str], f: fn(&str, std::ops::Range<usize>) -> String) -> Vec<String> {
    let all: Vec<_> = (tokens(s).into_iter())
        .filter(|t| words.contains(&&s[t.clone()]))
        .collect();
    spread(&all).into_iter().map(|w| f(s, w)).collect()
}

/// Shard `k`'s corpus solutions: the `LONGEST` longest, of those the gate's sample, and of
/// those every `SHARDS`-th from the `k`-th.
fn solutions(k: usize) -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/problems");
    let mut all: Vec<(PathBuf, String)> = (std::fs::read_dir(&root).unwrap())
        .map(|e| e.unwrap().path().join("port.cp"))
        .filter_map(|p| Some((p.clone(), std::fs::read_to_string(&p).ok()?)))
        .collect();
    all.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    all.truncate(LONGEST);
    let every = if cpl_env::RECOVER_ALL.is_set() {
        1
    } else {
        SAMPLE
    };
    let sample: Vec<_> = all.into_iter().step_by(every).collect();
    sample.into_iter().skip(k).step_by(SHARDS).collect()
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
) -> Vec<String> {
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
    out.extend(nonlocal(
        src,
        intact,
        text,
        &f.diagnostics(Depth::Full).unwrap(),
        &f.diagnostics(Depth::Syntax).unwrap(),
    ));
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
    out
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

fn words(s: &str) -> std::collections::BTreeSet<String> {
    s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Diagnostics of `text` that neither the intact `src` has nor the damage explains: each lies
/// outside the damaged lines and is not about a name written there.
fn nonlocal(
    src: &str,
    intact: &[Diagnostic],
    text: &str,
    damaged: &[Diagnostic],
    syntax: &[Diagnostic],
) -> Vec<String> {
    let lines = damaged_lines(src, text);
    let delta = text.len() as i64 - src.len() as i64;
    let src_end = (lines.end as i64 - delta) as usize;
    let names = words(&text[lines.clone()]);
    let src_names = words(src.get(lines.start..src_end.max(lines.start)).unwrap_or(""));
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
    let mut out = Vec::new();
    for d in damaged {
        let (s, e) = (d.span.start as usize, d.span.end as usize);
        // The parser says what it misses where it notices: anywhere in the damaged item.
        let parsed = (syntax.iter()).any(|x| x.code == d.code && x.span == d.span);
        let near = if parsed { &item } else { &lines };
        let touches = s <= near.end && e >= near.start;
        let said = text.get(s..e).unwrap_or("");
        let named = words(said)
            .iter()
            .any(|w| names.contains(w) || src_names.contains(w));
        if touches || named || old.contains(&(d.code, (d.span.start, d.span.end))) {
            continue;
        }
        let line = text[..s].matches('\n').count() + 1;
        out.push(format!(
            "recover.cause-local: {} at line {line} `{said}`: {}, away from damage at lines {}..{}",
            d.code.0,
            d.message,
            text[..lines.start].matches('\n').count() + 1,
            text[..lines.end].matches('\n').count() + 1
        ));
    }
    out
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
    let (mut warm, mut fresh) = (Workspace::closed(), Workspace::closed());
    let (mut broken, mut mutants) = (Vec::new(), 0);
    let started = std::time::Instant::now();
    for (path, src) in solutions(shard) {
        let intact = {
            let id = FileId::new("intact.cp");
            fresh.apply(vec![Change::SetText {
                file: id.clone(),
                text: src.clone().into(),
            }]);
            let d = fresh
                .snapshot()
                .file(&id)
                .unwrap()
                .diagnostics(Depth::Full)
                .unwrap();
            fresh.apply(vec![Change::Remove { file: id }]);
            d
        };
        eprintln!(
            "{:>6.1}s {mutants} mutants, {} findings; {}",
            started.elapsed().as_secs_f64(),
            broken.len(),
            path.display()
        );
        for kind in kinds() {
            for text in (kind.damage)(&src) {
                mutants += 1;
                let found = catch_unwind(AssertUnwindSafe(|| {
                    check(&mut warm, &mut fresh, mutants, &text, &src, &intact)
                }))
                .unwrap_or_else(|_| {
                    (warm, fresh) = (Workspace::closed(), Workspace::closed());
                    vec![PANICKED.into()]
                });
                if !found.is_empty() {
                    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("recovery-mutants");
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(dir.join(format!("{mutants}.cp")), &text).unwrap();
                    eprintln!("  mutant {mutants} kept in {}", dir.display());
                }
                for f in found {
                    eprintln!("  [{}] {f}", kind.name);
                    broken.push(format!("{} [{}]: {f}", path.display(), kind.name));
                }
            }
        }
    }
    eprintln!("{mutants} mutants, {} findings", broken.len());
    // The full set fails on a panic alone: its other findings are listed for triage.
    if cpl_env::RECOVER_ALL.is_set() {
        broken.retain(|f| f.ends_with(PANICKED));
    }
    assert!(
        broken.is_empty(),
        "{} findings over {mutants} mutants:\n{}",
        broken.len(),
        broken.join("\n")
    );
}
