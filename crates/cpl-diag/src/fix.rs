//! Splicing the fixes diagnostics carry as edits: the unchecked text step
//! under the one checked fix path (`cpl_lint::fix_rounds`, `cpl_ir::fix`),
//! which `cpl fix`, `cpl lint --fix`, the editor and `cpl migrate` share.

use crate::{Diagnostic, Span};

/// One action, with item-relative locations in the checker and file spans in a diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fix<S = Span> {
    pub title: String,
    pub edits: Vec<(S, String)>,
    pub preview: Option<FixPreview>,
}
cpl_persist::persist!(Fix<S> { title, edits, preview });

/// What the edited expression looks like, not necessarily what the edits insert.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FixPreview {
    pub code: String,
    pub when: Option<String>,
}
cpl_persist::persist!(FixPreview { code, when });

impl<S> Fix<S> {
    pub fn new(title: impl Into<String>, edits: Vec<(S, String)>) -> Self {
        Self {
            title: title.into(),
            edits,
            preview: None,
        }
    }

    pub fn write(code: &str, when: Option<&str>, edits: Vec<(S, String)>) -> Self {
        let mut title = crate::habits::WRITE.say(&[&code]);
        if let Some(reason) = when {
            title.push_str(": ");
            title.push_str(reason);
        }
        Self {
            title,
            edits,
            preview: Some(FixPreview {
                code: code.into(),
                when: when.map(str::to_owned),
            }),
        }
    }

    pub fn replace(at: S, code: &str) -> Self {
        Self::write(code, None, vec![(at, code.into())])
    }

    pub fn map_locations<T>(&self, locate: impl Fn(&S) -> T) -> Fix<T> {
        Fix {
            title: self.title.clone(),
            edits: self
                .edits
                .iter()
                .map(|(at, text)| (locate(at), text.clone()))
                .collect(),
            preview: self.preview.clone(),
        }
    }
}

/// Applies the first fix of every diagnostic that has one. Fixes that
/// overlap an earlier one are left for the next run; a fix with an edit
/// outside `src` (a span that ends before it starts, past the end, or inside
/// a character) is a producer bug and is skipped, never applied.
pub fn splice_fixes(src: &str, diagnostics: &[Diagnostic]) -> (String, usize) {
    let mut edits: Vec<(Span, String)> = Vec::new();
    let mut applied = 0;
    let mut fixes: Vec<_> = diagnostics.iter().filter_map(|d| d.fixes.first()).collect();
    crate::sort_by_key(&mut fixes, |fix| {
        fix.edits
            .iter()
            .map(|(span, _)| span.start as u64 + 1)
            .min()
            .unwrap_or(0)
    });
    for fix in fixes {
        let overlap = |a: &Span, b: &Span| a.start < b.end && b.start < a.end;
        let clashes = fix.edits.iter().enumerate().any(|(i, (span, _))| {
            edits.iter().any(|(taken, _)| overlap(span, taken))
                || fix.edits[..i].iter().any(|(other, _)| overlap(span, other))
        });
        let out_of_source = fix.edits.iter().any(|(span, _)| {
            span.start > span.end
                || !src.is_char_boundary(span.start as usize)
                || !src.is_char_boundary(span.end as usize)
        });
        if out_of_source || fix.edits.is_empty() {
            continue;
        }
        let fix_edits: Vec<(Span, String)> = (fix.edits.iter())
            .map(|(span, text)| crate::edit_like(src, *span, text))
            .collect();
        // Two errors can offer the same fix, e.g. one `.clone()` for every
        // later use of a moved value: it is applied once.
        if fix_edits.iter().all(|edit| edits.contains(edit)) {
            continue;
        }
        if clashes {
            continue;
        }
        edits.extend(fix_edits);
        applied += 1;
    }
    match splice(src, edits) {
        Some(out) => (out, applied),
        None => (src.to_string(), 0),
    }
}

/// Replaces each span of `src` with its text, all against the original
/// `src`: the one edit engine every fix, rename, refactor and editor change
/// goes through. An insertion at a replacement's start goes before it.
/// `None` when two edits overlap or one is outside `src` (ends before it
/// starts, past the end, or inside a character).
pub fn splice(src: &str, mut edits: Vec<(Span, String)>) -> Option<String> {
    crate::sort_by_key(&mut edits, |(span, _)| span.order());
    let mut out = String::with_capacity(src.len());
    let mut at = 0usize;
    for (span, text) in &edits {
        let (start, end) = (span.start as usize, span.end as usize);
        if start < at || start > end || !src.is_char_boundary(start) || !src.is_char_boundary(end) {
            return None;
        }
        out.push_str(&src[at..start]);
        out.push_str(text);
        at = end;
    }
    out.push_str(&src[at..]);
    Some(out)
}

/// Add a single name, grouping it with other imports from the same module.
pub fn import_edit(text: &str, module: &str, name: &str) -> (crate::Span, String) {
    use_edit(text, &format!("std.{module}"), name)
}

/// The edit that brings `name` in from the module named `path` (`std.seq`), as `import_edit`.
pub fn use_edit(text: &str, path: &str, name: &str) -> (crate::Span, String) {
    let head = format!("use {path}.");
    let mut after_uses = None;
    let mut first_code = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        let body = line
            .split_once("//")
            .map_or(line, |(code, _)| code)
            .trim_end();
        if let Some(tail) = body.strip_prefix(&head) {
            if let Some(group) = grouped_names(tail, name) {
                let range = Span::new((at + head.len()) as u32, (at + body.len()) as u32);
                return (range, group);
            }
        }
        if body.starts_with("use ") {
            // Never insert inside an unfinished or multiline group.
            after_uses = Some(if body.contains('{') && !body.contains('}') {
                at
            } else {
                end
            });
        } else if first_code.is_none() && !body.is_empty() {
            first_code = Some(at);
        }
        at = end;
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = format!("{head}{name}{newline}");
    let offset = after_uses.or(first_code).unwrap_or(text.len());
    let line = if offset > 0 && !text[..offset].ends_with('\n') {
        format!("{newline}{line}")
    } else {
        line
    };
    (Span::point(offset as u32), line)
}

/// Only rewrite a plain name or a complete, one-line list. Aliases, nested
/// modules and wildcards keep their own line.
fn grouped_names<'a>(tail: &'a str, name: &'a str) -> Option<String> {
    let names = match tail.strip_prefix('{') {
        Some(list) => {
            let list = list.strip_suffix('}')?.trim();
            if list.is_empty() {
                return Some(format!("{{{name}}}"));
            }
            list.strip_suffix(',').unwrap_or(list)
        }
        None => tail,
    };
    let mut group = Vec::new();
    for item in names.split(',').map(str::trim) {
        if item.is_empty() || !item.chars().all(|c| c == '_' || c.is_alphanumeric()) {
            return None;
        }
        group.push(item);
    }
    group.push(name);
    group.sort_unstable();
    group.dedup();
    Some(format!("{{{}}}", group.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_group_plain_names_and_preserve_comments() {
        let add = |text: &str| splice(text, vec![import_edit(text, "graph", "odd_cycle")]).unwrap();
        assert_eq!(
            add("// graph\nprint(1)"),
            "// graph\nuse std.graph.odd_cycle\nprint(1)"
        );
        assert_eq!(
            add("use std.graph.two_color  // }"),
            "use std.graph.{odd_cycle, two_color}  // }"
        );
        assert_eq!(
            add("use std.graph.{two_color, bfs,}"),
            "use std.graph.{bfs, odd_cycle, two_color}"
        );
        assert_eq!(add("use std.graph.{}"), "use std.graph.{odd_cycle}");
        assert_eq!(
            add("use std.tree.*\nuse std.graph.bfs\nprint(1)"),
            "use std.tree.*\nuse std.graph.{bfs, odd_cycle}\nprint(1)"
        );
        assert_eq!(
            add("use std.graph.bfs as visit\r\n"),
            "use std.graph.bfs as visit\r\nuse std.graph.odd_cycle\r\n"
        );
        let multiline = "use std.graph.{\n    bfs,\n}\n";
        assert_eq!(
            add(multiline),
            format!("use std.graph.odd_cycle\n{multiline}")
        );
    }

    #[test]
    fn edits_apply_against_the_original_text_in_one_pass() {
        let edits = vec![
            (Span::new(4, 5), "yy".to_string()),
            (Span::new(0, 1), "x".to_string()),
            (Span::new(4, 4), "<".to_string()),
        ];
        assert_eq!(splice("a = b + c", edits).as_deref(), Some("x = <yy + c"));
        assert_eq!(splice("abc", Vec::new()).as_deref(), Some("abc"));
    }

    #[test]
    fn overlapping_or_out_of_source_edits_apply_nothing() {
        let overlap = vec![
            (Span::new(0, 3), String::new()),
            (Span::new(2, 4), String::new()),
        ];
        assert_eq!(splice("abcdef", overlap), None);
        assert_eq!(splice("ab", vec![(Span::new(1, 9), String::new())]), None);
        assert_eq!(
            splice("ab", vec![(Span { start: 2, end: 1 }, String::new())]),
            None
        );
        assert_eq!(splice("é", vec![(Span::new(1, 2), String::new())]), None);
    }

    #[test]
    fn a_fix_two_errors_share_is_applied_once() {
        let moved = |at: u32| {
            let mut d = Diagnostic::error(
                crate::codes::UNCLOSED_DELIMITER,
                Span::new(at, at + 1),
                "test",
            );
            d.fix("clone", Span::point(1), ".clone()");
            d
        };
        let (out, applied) = splice_fixes("k f(k) g(k)", &[moved(4), moved(9)]);
        assert_eq!((out.as_str(), applied), ("k.clone() f(k) g(k)", 1));
    }
}
