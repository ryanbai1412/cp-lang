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

/// Rows the pipeline fails since the old pipeline went (e0ff40be7), each with the work that owes
/// it: each is emitted again or deleted with its reason, and leaves this list.
const LINT: &str = "p2.6 (lint rebuild)";
const K1: &str = "K1 (an omitted result is `Ty::Hole`, its span items' `signature_syntax`)";
const STD_AKA: &str = "habits: `@aka` on the std member";
const AKA_ARGS: &str = "habits: `@aka(name, args: n)`, spec first";
const CHECKER: &str = "habits: checker port at the cause";
const PARSER: &str = "habits: parser recovery, by construct family";

const OWED: &[(&str, &str)] = &[
    ("arg_name", CHECKER),
    ("arrow_lambda", PARSER),
    ("bad_operands_2", CHECKER),
    ("bare_tuple_pattern_2", PARSER),
    ("bracket_type_args", PARSER),
    ("by_twin", CHECKER),
    ("c_address", PARSER),
    ("c_address_2", PARSER),
    ("c_auto", PARSER),
    ("c_case", PARSER),
    ("c_cast", PARSER),
    ("c_cast_float", PARSER),
    ("c_cast_int", PARSER),
    ("c_countdown_report", PARSER),
    ("c_countdown_report_2", PARSER),
    ("c_decl_error", PARSER),
    ("c_deref", PARSER),
    ("c_for", PARSER),
    ("c_for_2", PARSER),
    ("c_range_for", PARSER),
    ("c_range_for_2", PARSER),
    ("c_range_for_3", PARSER),
    ("c_ternary", PARSER),
    ("c_ternary_2", PARSER),
    ("changes", PARSER),
    ("char_literal_fix", CHECKER),
    ("cmp_token", PARSER),
    ("cmp_token_2", PARSER),
    ("cmp_token_3", PARSER),
    ("colon_return_type", PARSER),
    ("cpp_npos", PARSER),
    ("duplicate_tag", CHECKER),
    ("empty_braces", CHECKER),
    ("empty_dict", CHECKER),
    ("empty_type_args", PARSER),
    ("empty_type_args_2", PARSER),
    ("f_string_prefix", PARSER),
    ("f_string_prefix_2", PARSER),
    ("float_text", STD_AKA),
    ("for_of", PARSER),
    ("foreign_new", PARSER),
    ("foreign_new_2", PARSER),
    ("foreign_step", PARSER),
    ("foreign_then", PARSER),
    ("gets", PARSER),
    ("heap", STD_AKA),
    ("heap_methods", STD_AKA),
    ("index_item", PARSER),
    ("index_item_2", PARSER),
    ("index_of", STD_AKA),
    ("iter_call_help", CHECKER),
    ("iter_call_help_2", CHECKER),
    ("iterator_index", STD_AKA),
    ("join_receiver", STD_AKA),
    ("keyed_count", CHECKER),
    ("keyed_find", STD_AKA),
    ("keyword_arg", PARSER),
    ("lazy_len", CHECKER),
    ("list_in", CHECKER),
    ("list_in_2", CHECKER),
    ("list_pattern", PARSER),
    ("list_pop_index", AKA_ARGS),
    ("list_resize", AKA_ARGS),
    ("literal", CHECKER),
    ("map_get_default", AKA_ARGS),
    ("map_insert", STD_AKA),
    ("member_advice", CHECKER),
    ("member_advice_3", CHECKER),
    ("member_advice_4", CHECKER),
    ("member_for_call_2", CHECKER),
    ("member_for_call_3", CHECKER),
    ("no_operator_impl_2", CHECKER),
    ("no_operator_impl_3", CHECKER),
    ("paren_for", PARSER),
    ("paren_for_2", PARSER),
    ("partition_point", STD_AKA),
    ("postfix_optional", PARSER),
    ("postfix_optional_2", PARSER),
    ("python_format", PARSER),
    ("python_splat", PARSER),
    ("python_splat_2", PARSER),
    ("python_ternary", PARSER),
    ("rename_values", CHECKER),
    ("replace_with", PARSER),
    ("reverse_view_help", LINT),
    ("reversed_slice", PARSER),
    ("rust_closure", PARSER),
    ("rust_print", PARSER),
    ("rust_repeat", PARSER),
    ("rust_repeat_2", PARSER),
    ("same_place", LINT),
    ("slice_call", CHECKER),
    ("split_on_space", AKA_ARGS),
    ("statement_end_help", PARSER),
    ("statement_end_help_2", PARSER),
    ("str_test", STD_AKA),
    ("struct_literal_2", PARSER),
    ("sum", LINT),
    ("sum_2", LINT),
    ("tuple_assign", PARSER),
    ("tuple_assign_2", PARSER),
    ("tuple_parts", CHECKER),
    ("undeclared_return", K1),
    ("unknown_member_10", CHECKER),
    ("unknown_member_3", STD_AKA),
    ("unknown_member_4", CHECKER),
    ("unknown_member_5", CHECKER),
    ("unknown_member_9", CHECKER),
    ("without", K1),
    ("write", LINT),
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
    for (owed, _) in OWED {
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
        match (misses.is_empty(), OWED.iter().find(|(k, _)| *k == key)) {
            (false, None) => wrong.push(format!("{key}: {}", misses.join(", "))),
            (true, Some((_, by))) => {
                wrong.push(format!("{key}: passes, so drop it from OWED ({by})"))
            }
            (false, Some((_, by))) => eprintln!("owed by {by}: {key}"),
            (true, None) => {}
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
