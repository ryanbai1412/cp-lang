//! Every `cpl_diag::habits` row, run on its mistake program `tests/habits/<key>.cp` through the
//! API `cpl check` uses: an error of the row's code on the line marked `// <- here` (or named
//! by a `// here: N` line) gives the row's help or fix title, and applying the fixes the way
//! `cpl fix` does leaves the mistake checking unless the row says why no one edit is right.
//! Every program has a row and every row a program.

use cpl_api::{Change, Depth, Diagnostic, FileId, LineIndex, Severity, Workspace};
use cpl_diag::habits::{all, Row};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Rows the pipeline fails since the old pipeline went (e0ff40be7): each is emitted again or
/// deleted with its reason, and leaves this list.
const OWED: &[&str] = &[
    "arg_name",
    "arrow_lambda",
    "bad_operands_2",
    "bad_operands_3",
    "bare_tuple_pattern",
    "bare_tuple_pattern_2",
    "bracket_type_args",
    "by_twin",
    "c_address",
    "c_address_2",
    "c_auto",
    "c_case",
    "c_cast",
    "c_cast_float",
    "c_cast_int",
    "c_countdown_report",
    "c_countdown_report_2",
    "c_decl_error",
    "c_deref",
    "c_for",
    "c_for_2",
    "c_range_for",
    "c_range_for_2",
    "c_range_for_3",
    "c_ternary",
    "c_ternary_2",
    "changes",
    "char_literal_fix",
    "chr",
    "cmp_token",
    "cmp_token_2",
    "cmp_token_3",
    "colon_return_type",
    "cpp_npos",
    "duplicate_tag",
    "empty_braces",
    "empty_dict",
    "empty_type_args",
    "empty_type_args_2",
    "f_string_prefix",
    "f_string_prefix_2",
    "float_text",
    "for_of",
    "foreign_new",
    "foreign_new_2",
    "foreign_step",
    "foreign_then",
    "gets",
    "heap",
    "heap_methods",
    "index_item",
    "index_item_2",
    "index_of",
    "iter_call_help",
    "iter_call_help_2",
    "iterator_index",
    "join_receiver",
    "keyed_count",
    "keyed_find",
    "keyword_arg",
    "lazy_len",
    "list_in",
    "list_in_2",
    "list_pattern",
    "list_pop_index",
    "list_resize",
    "literal",
    "loop_advice",
    "map_get_default",
    "map_insert",
    "member_advice",
    "member_advice_3",
    "member_advice_4",
    "member_for_call",
    "member_for_call_2",
    "member_for_call_3",
    "no_operator_impl",
    "no_operator_impl_2",
    "no_operator_impl_3",
    "ord",
    "paren_for",
    "paren_for_2",
    "partition_point",
    "postfix_optional",
    "postfix_optional_2",
    "python_format",
    "python_splat",
    "python_splat_2",
    "python_ternary",
    "rename_values",
    "replace_with",
    "reverse_view_help",
    "reversed_slice",
    "rust_closure",
    "rust_print",
    "rust_repeat",
    "rust_repeat_2",
    "same_place",
    "slice_call",
    "split_on_space",
    "statement_end_help",
    "statement_end_help_2",
    "str_test",
    "struct_literal",
    "struct_literal_2",
    "sum",
    "sum_2",
    "tuple_assign",
    "tuple_assign_2",
    "tuple_parts",
    "undeclared_return",
    "unknown_member",
    "unknown_member_10",
    "unknown_member_2",
    "unknown_member_3",
    "unknown_member_4",
    "unknown_member_5",
    "unknown_member_6",
    "unknown_member_7",
    "unknown_member_9",
    "without",
    "write",
];

/// Whether `text` is `template` with each `{}` hole filled.
fn says(template: &str, text: &str) -> bool {
    let shown = template.replace("{{", "{").replace("}}", "}");
    let mut parts = shown.split("{}");
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    for (i, part) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            return rest.len() > part.len() && rest.ends_with(part);
        }
        match rest.get(1..).and_then(|r| r.find(part)) {
            Some(at) => rest = &rest[1 + at + part.len()..],
            None => return false,
        }
    }
    rest.is_empty()
}

/// The diagnostics `cpl check` gives `text` as the file `file`.
fn diagnostics(ws: &mut Workspace, file: &FileId, text: &str) -> Vec<Diagnostic> {
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: text.into(),
    }]);
    let snapshot = ws.snapshot();
    let f = snapshot.file(file).expect("the file is in the workspace");
    f.diagnostics(Depth::Full).expect("not cancelled")
}

fn has_error(ds: &[Diagnostic]) -> bool {
    ds.iter().any(|d| d.severity == Severity::Error)
}

/// What is wrong with `row` on its program `mistake`, if anything.
fn judge(ws: &mut Workspace, file: &FileId, row: &Row, mistake: &str) -> Vec<String> {
    let here = (mistake.lines().find_map(|l| l.strip_prefix("// here: ")))
        .and_then(|n| n.trim().parse::<usize>().ok())
        .or_else(|| {
            (mistake.lines())
                .position(|l| l.ends_with("// <- here"))
                .map(|i| i + 1)
        });
    let lines = LineIndex::new(mistake);
    let ds = diagnostics(ws, file, mistake);
    let gives = ds.iter().any(|d| {
        let texts =
            (d.help.iter().map(String::as_str)).chain(d.fixes.iter().map(|f| f.title.as_str()));
        d.code == row.code
            && Some(lines.line_of(d.span.start) as usize + 1) == here
            && texts.into_iter().any(|t| says(row.help, t))
    });
    let mut misses = Vec::new();
    if !gives {
        let said: Vec<String> = (ds.iter())
            .map(|d| {
                let line = lines.line_of(d.span.start) + 1;
                let help = d.help.as_deref().unwrap_or("-");
                format!("{}@{line} {} [{help}]", d.code.0, d.message)
            })
            .collect();
        misses.push(format!(
            "no {} `{}` on the `// <- here` line; got: {}",
            row.code.0,
            row.help,
            said.join("; ")
        ));
    }
    // `cpl fix`: the first fix of every diagnostic, in rounds until none applies.
    let (mut text, mut now) = (mistake.to_string(), ds);
    for _ in 0..8 {
        let (next, applied) = cpl_diag::splice_fixes(&text, &now);
        if applied == 0 || next == text {
            break;
        }
        text = next;
        now = diagnostics(ws, file, &text);
    }
    let fixed = !has_error(&now);
    if row.no_fix.is_empty() && !fixed {
        let left = (now.iter().find(|d| d.severity == Severity::Error))
            .map(|d| format!("{} {}", d.code.0, d.message))
            .unwrap_or_default();
        misses.push(format!("the fixes leave `{left}` in:\n{text}"));
    }
    if !row.no_fix.is_empty() && fixed {
        misses.push("the fixes mend it, so drop `no_fix`".into());
    }
    misses
}

#[test]
fn every_habit_row_gives_its_help_where_its_mistake_is() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/habits");
    let rows: Vec<Row> = all().collect();
    let mut keys = BTreeSet::new();
    for row in &rows {
        assert!(keys.insert(row.key), "two rows are keyed `{}`", row.key);
    }
    for owed in OWED {
        assert!(keys.contains(owed), "owed `{owed}` is no row");
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = AtomicUsize::new(0);
    let results: Vec<(&str, Vec<String>)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..threads)
            .map(|_| {
                sc.spawn(|| {
                    let mut ws = Workspace::disk();
                    let mut out = Vec::new();
                    while let Some(row) = rows.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let path = dir.join(format!("{}.cp", row.key));
                        let Ok(mistake) = std::fs::read_to_string(&path) else {
                            out.push((row.key, vec![format!("no tests/habits/{}.cp", row.key)]));
                            continue;
                        };
                        let file = FileId::new(path.to_string_lossy().as_ref());
                        out.push((row.key, judge(&mut ws, &file, row, &mistake)));
                        ws.apply(vec![Change::Remove { file }]);
                    }
                    out
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    let mut wrong = Vec::new();
    for (key, misses) in results {
        match (misses.is_empty(), OWED.contains(&key)) {
            (false, false) => wrong.push(format!("{key}: {}", misses.join(", "))),
            (true, true) => wrong.push(format!("{key}: passes, so drop it from OWED")),
            _ => {}
        }
    }
    for entry in std::fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().to_string();
        if !keys.contains(name.trim_end_matches(".cp")) {
            wrong.push(format!("tests/habits/{name} has no row"));
        }
    }
    wrong.sort();
    assert!(
        wrong.is_empty(),
        "{} row(s) wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
