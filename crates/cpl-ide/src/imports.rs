//! Redundant imports in programs. Libraries must spell their dependencies.
use cpl_diag::Span;
use cpl_syntax::ast::{self, AstNode};
use std::collections::BTreeMap;

pub fn redundant_imports(
    tree: &crate::Tree,
    text: &str,
    prelude: &BTreeMap<String, String>,
) -> Vec<(Span, String)> {
    let items = || tree.0.children().filter_map(ast::Item::cast);
    if items().any(|item| item.is_pub()) {
        return Vec::new();
    }
    items()
        .filter_map(|item| {
            let ast::Decl::Use(import) = item.decl()? else {
                return None;
            };
            if import.is_glob() || import.alias().is_some() {
                return None;
            }
            let mut path: Vec<_> = import.path().collect();
            let names = match import.names() {
                Some(group) => group.names().collect::<Vec<_>>(),
                None => vec![path.pop()?],
            };
            let module = path.iter().map(|t| t.text()).collect::<Vec<_>>().join(".");
            let keep: Vec<_> = names
                .iter()
                .map(|t| t.text())
                .filter(|name| prelude.get(*name) != Some(&module))
                .collect();
            if keep.len() == names.len() {
                return None;
            }
            rewrite(&import, text, &module, &keep)
        })
        .collect()
}

fn rewrite(
    import: &ast::UseDecl,
    text: &str,
    module: &str,
    keep: &[&str],
) -> Option<(Span, String)> {
    let mut tokens = import.syntax().tokens().filter(|t| !t.kind().is_trivia());
    let start = tokens.next()?.span().start;
    let mut end = tokens.last()?.span().end;
    // Never discard a comment in a grouped import.
    if text.get(start as usize..end as usize)?.contains("//") {
        return None;
    }
    let replacement = if keep.is_empty() {
        let tail = text.get(end as usize..)?;
        if let Some(rest) = tail
            .trim_start_matches([' ', '\t', '\r'])
            .strip_prefix('\n')
        {
            end += (tail.len() - rest.len()) as u32;
        }
        String::new()
    } else {
        format!("use {module}.{{{}}}", keep.join(", "))
    };
    Some((Span::new(start, end), replacement))
}
