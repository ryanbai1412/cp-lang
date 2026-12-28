//! A file's outline and folds, read from its syntax alone so a file whose bodies do not check
//! still shows them (editor/features/structure.md section 2). Both read a tree the parse query
//! already built; neither parses.
use cpl_base::tool::{Fold, FoldKind, OutlineItem, SymbolKind};
use cpl_diag::{LineIndex, Span};
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{NodeKind, SyntaxNode, TokenKind};

/// Each item under `root` with its fields, variants and fns, in source order. An item missing
/// its name is left out; its neighbours are not.
pub fn outline(root: &SyntaxNode) -> Vec<OutlineItem> {
    (root.children())
        .filter_map(ast::Item::cast)
        .filter_map(|i| item(&i))
        .collect()
}

fn item(it: &ast::Item) -> Option<OutlineItem> {
    use ast::Decl as D;
    let decl = it.decl()?;
    let kind = match &decl {
        D::Fn(_) => SymbolKind::Function,
        D::Struct(_) | D::Context(_) => SymbolKind::Struct,
        D::Enum(_) => SymbolKind::Enum,
        D::Trait(_) => SymbolKind::Trait,
        D::TypeAlias(_) => SymbolKind::TypeAlias,
        D::Const(_) => SymbolKind::Constant,
        D::Impl(_) => SymbolKind::Impl,
        D::Domain(_) => SymbolKind::TypeAlias,
        D::Mod(_) => SymbolKind::Module,
        D::Extern(_) => SymbolKind::Function,
        D::Use(_) => return None,
    };
    let (name, name_range) = if let D::Impl(i) = &decl {
        let ty = i.self_ty()?;
        (
            ty.syntax()
                .text()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            ty.syntax().span(),
        )
    } else {
        let n = it.name()?;
        (n.text().to_string(), n.span())
    };
    Some(OutlineItem {
        name,
        kind,
        range: it.syntax().span(),
        name_range,
        children: members(&decl),
    })
}

fn members(decl: &ast::Decl) -> Vec<OutlineItem> {
    use ast::Decl as D;
    let (variants, fields, block) = match decl {
        D::Struct(s) => (Vec::new(), s.fields(), s.members()),
        D::Enum(e) => (e.variants(), Vec::new(), e.members()),
        D::Trait(t) => (Vec::new(), t.fields(), t.members()),
        D::Context(c) => (Vec::new(), c.fields(), c.members()),
        D::Impl(i) => (Vec::new(), Vec::new(), i.members()),
        D::Mod(m) => return m.items().filter_map(|i| item(&i)).collect(),
        D::Fn(_) | D::TypeAlias(_) | D::Const(_) | D::Domain(_) | D::Extern(_) | D::Use(_) => {
            return Vec::new()
        }
    };
    let leaf = |kind, name: Option<cpl_syntax::SyntaxToken>, node: &SyntaxNode| {
        let name = name?;
        Some(OutlineItem {
            name: name.text().to_string(),
            kind,
            range: node.span(),
            name_range: name.span(),
            children: Vec::new(),
        })
    };
    let mut out: Vec<OutlineItem> = (variants.iter())
        .filter_map(|v| leaf(SymbolKind::Variant, v.name(), v.syntax()))
        .collect();
    out.extend(
        fields
            .iter()
            .filter_map(|f| leaf(SymbolKind::Field, f.name(), f.syntax())),
    );
    for f in block.iter().flat_map(|m| m.fns()) {
        out.extend(leaf(SymbolKind::Method, f.name(), f.syntax()));
    }
    out
}

/// Every indented block and bracket that spans lines, and every run of two or more comment
/// lines, sorted by start line; folds never start on the same line twice. `lines` indexes the
/// text `root` was parsed from.
pub fn folds(root: &SyntaxNode, lines: &LineIndex) -> Vec<Fold> {
    let line = |at: u32| lines.line_of(at);
    let mut out = Vec::new();
    let mut region = |span: Span, kind| {
        let (start, end) = (
            line(span.start),
            line(span.end.saturating_sub(1).max(span.start)),
        );
        if start < end {
            out.push(Fold {
                start_line: start,
                end_line: end,
                kind,
            });
        }
    };
    for n in root.descendants() {
        if folded(n.kind()) {
            region(trimmed(&n), FoldKind::Region);
        }
    }
    let mut run: Option<(u32, u32)> = None;
    let flush = |run: &mut Option<(u32, u32)>, out: &mut Vec<Fold>| {
        if let Some((start, end)) = run.take().filter(|(s, e)| s < e) {
            out.push(Fold {
                start_line: start,
                end_line: end,
                kind: FoldKind::Comment,
            });
        }
    };
    for t in root.tokens() {
        let at = line(t.span().start);
        if t.kind() == TokenKind::Comment {
            match &mut run {
                Some((_, end)) if *end + 1 >= at => *end = at,
                Some(_) | None => {
                    flush(&mut run, &mut out);
                    run = Some((at, at));
                }
            }
        } else if !matches!(t.kind(), TokenKind::Whitespace | TokenKind::Newline) {
            flush(&mut run, &mut out);
        }
    }
    flush(&mut run, &mut out);
    out.sort_by_key(|f| (f.start_line, std::cmp::Reverse(f.end_line)));
    out.dedup_by_key(|f| f.start_line);
    out
}

/// The node's span without the trailing whitespace and newlines a block owns.
fn trimmed(n: &SyntaxNode) -> Span {
    let span = n.span();
    let end = (n.tokens())
        .filter(|t| {
            !matches!(
                t.kind(),
                TokenKind::Whitespace | TokenKind::Newline | TokenKind::Dedent | TokenKind::Comment
            )
        })
        .map(|t| t.span().end)
        .last()
        .unwrap_or(span.end);
    Span::new(span.start, end)
}

fn folded(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Block
            | NodeKind::Members
            | NodeKind::ListExpr
            | NodeKind::MapExpr
            | NodeKind::ArgList
            | NodeKind::TupleExpr
            | NodeKind::RecordExpr
            | NodeKind::ParamList
    )
}
