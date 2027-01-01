//! Binding facts for lints, keyed by resolved declaration so shadowing and
//! writes in another item agree with navigation.
use cpl_diag::Span;
use cpl_driver::host::{Binding, DeclKey, Index};
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{NodeKind, TokenKind};
use std::collections::BTreeSet;

pub fn shadows(index: &Index) -> Vec<Span> {
    let globals: BTreeSet<_> = index
        .names
        .iter()
        .filter_map(|entry| {
            if let (true, Some(Binding::Let), Some(DeclKey::TopValue { name, .. })) =
                (entry.declares, entry.binding, entry.decl.as_ref())
            {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    index
        .names
        .iter()
        .filter_map(|entry| {
            let DeclKey::Local { name, .. } = entry.decl.as_ref()? else {
                return None;
            };
            (entry.declares && entry.binding.is_some() && globals.contains(name))
                .then_some(entry.at)
        })
        .collect()
}

/// A simple initialized var with no write. Until the index carries receiver
/// modes, a field access may be a mutating method, including a bare getter.
pub fn unchanged_vars(tree: &crate::Tree, index: &Index) -> Vec<(Span, bool)> {
    let mut candidates = Vec::new();
    let mut changed = BTreeSet::new();
    let lookup = |span: Span| {
        let i = index.names.partition_point(|n| n.at.start < span.start);
        index.names[i..]
            .iter()
            .take_while(|n| n.at.start == span.start)
            .find(|n| n.at == span && n.binding == Some(Binding::Var))
    };
    for node in tree.0.descendants() {
        if let Some(stmt) = ast::LetStmt::cast(node.clone()) {
            if !stmt.is_var() || stmt.value().is_none() {
                continue;
            }
            let mut pats = stmt.patterns();
            let (Some(ast::Pattern::Path(p)), None) = (pats.next(), pats.next()) else {
                continue;
            };
            let Some(decl) = p.binding().and_then(|t| lookup(t.span())) else {
                continue;
            };
            let Some(keyword) = node.tokens().find(|t| t.kind() == TokenKind::Var) else {
                continue;
            };
            if let Some(key) = &decl.decl {
                // Inferred var types may read through a coercion, unlike let.
                let fixable =
                    stmt.ty().is_some() || matches!(stmt.value(), Some(ast::Expr::Literal(_)));
                candidates.push((key, (keyword.span(), fixable)));
            }
        }
        let Some(name) = ast::NameRef::cast(node.clone()).and_then(|n| n.ident()) else {
            continue;
        };
        let Some(entry) = lookup(name.span()) else {
            continue;
        };
        if entry.written || may_write(&node) {
            changed.extend(entry.decl.as_ref());
        }
    }
    candidates
        .into_iter()
        .filter_map(|(key, at)| (!changed.contains(key)).then_some(at))
        .collect()
}

fn may_write(node: &cpl_syntax::SyntaxNode) -> bool {
    for parent in node.ancestors().skip(1) {
        match parent.kind() {
            NodeKind::MutExpr | NodeKind::FieldExpr | NodeKind::KeepExpr | NodeKind::FillExpr => {
                return true
            }
            NodeKind::Arg => return ast::Arg::cast(parent).is_some_and(|a| a.is_mut()),
            NodeKind::ParenExpr | NodeKind::UnwrapExpr | NodeKind::IndexExpr => continue,
            NodeKind::AssignStmt => {
                return ast::AssignStmt::cast(parent)
                    .and_then(|a| a.target())
                    .is_some_and(|target| target.syntax().span().contains(node.span()))
            }
            _ => return false,
        }
    }
    false
}

pub struct LintSetting {
    pub scope: Span,
    pub label: Span,
    pub name: String,
    pub level: cpl_diag::lint::Level,
}

/// Settings in source order. An inner setting overrides the surrounding
/// one only over its own body. A bare setting ends with its enclosing block.
pub fn lint_settings(tree: &crate::Tree) -> Vec<LintSetting> {
    use cpl_syntax::grammar::{lint_setting, BuiltinContext};
    let mut settings = Vec::new();
    for stmt in tree.0.descendants().filter_map(ast::WithStmt::cast) {
        let scope = match stmt.body() {
            Some(body) => body.syntax().span(),
            None => {
                let block = stmt.syntax().ancestors().find_map(ast::Block::cast);
                let end = block.map_or(tree.0.span().end, |b| b.syntax().span().end);
                Span::new(stmt.syntax().span().end, end)
            }
        };
        for expr in stmt.contexts() {
            let ast::Expr::Call(call) = expr else {
                continue;
            };
            let Some(ast::Expr::Name(head)) = call.callee() else {
                continue;
            };
            if head.ident().and_then(|t| BuiltinContext::of(t.text())) != Some(BuiltinContext::Lint)
            {
                continue;
            }
            if let Some(args) = call.args() {
                settings.extend(args.args().filter_map(|a| {
                    let (name, level) = lint_setting(&a)?;
                    Some(LintSetting {
                        scope,
                        label: a.label()?.span(),
                        name,
                        level,
                    })
                }));
            }
        }
    }
    settings
}

/// Preserve boolean expressions in value position and inside nested operands.
pub fn header_tests(tree: &crate::Tree, text: &str) -> Vec<(Span, Option<String>)> {
    let mut edits = Vec::new();
    for cond in tree.0.descendants().filter_map(ast::Condition::cast) {
        if !matches!(
            cond.syntax().parent().map(|p| p.kind()),
            Some(NodeKind::IfStmt | NodeKind::ElifClause | NodeKind::IfExpr | NodeKind::WhileStmt)
        ) {
            continue;
        }
        for part in cond.parts() {
            let ast::CondPart::Expr(expr) = part else {
                continue;
            };
            if cpl_syntax::grammar::binds_names(&expr) {
                edits.push((expr.syntax().span(), guard_text(&expr, text)));
            }
        }
    }
    edits
}

fn guard_text(expr: &ast::Expr, text: &str) -> Option<String> {
    let source = |at: Span| text.get(at.start as usize..at.end as usize);
    let gap = |left: Span, right: Span| source(Span::new(left.end, right.start)).map(str::trim);
    match expr {
        ast::Expr::Is(test) => {
            let value = test.value()?.syntax().span();
            // A binding or wildcard in `if let` can implicitly unwrap an
            // optional. Only rewrite explicit constructor matches here.
            let ast::Pattern::Path(pattern) = test.pattern()? else {
                return None;
            };
            pattern.args()?;
            let pat = pattern.syntax().span();
            if gap(value, pat)? != "is" {
                return None;
            }
            Some(format!("let {} = {}", source(pat)?, source(value)?))
        }
        ast::Expr::Bin(bin) if cpl_syntax::grammar::binds_names(expr) => {
            let (left, right) = (bin.lhs()?, bin.rhs()?);
            if gap(left.syntax().span(), right.syntax().span())? != "and" {
                return None;
            }
            Some(format!(
                "{}, {}",
                guard_text(&left, text)?,
                guard_text(&right, text)?
            ))
        }
        _ => Some(source(expr.syntax().span())?.to_owned()),
    }
}

/// Lints a library declares beside its functions (R06.4.9).
pub fn declared_lints(tree: &crate::Tree) -> Vec<String> {
    use cpl_syntax::grammar::Decorator;
    tree.0
        .descendants()
        .filter_map(ast::Decorator::cast)
        .filter_map(|attr| {
            if Decorator::of(attr.name()?.text()) != Some(Decorator::Lint) {
                return None;
            }
            let arg = attr.args()?.args().find(|a| a.label().is_none())?;
            let ast::Expr::Name(name) = arg.value()? else {
                return None;
            };
            Some(name.ident()?.text().to_owned())
        })
        .collect()
}

/// Count distinct lines, so both endpoints of -1e9..=1e9 are one fact.
pub fn repeated_literals(tree: &crate::Tree, lines: &cpl_diag::LineIndex) -> Vec<Span> {
    let mut counts = std::collections::BTreeMap::new();
    let mut hits = Vec::new();
    for token in tree.0.tokens().filter(|t| t.kind() == TokenKind::Int) {
        let Some(value) = cpl_syntax::literal::int_value(token.text()) else {
            continue;
        };
        if value < 1000 || input_or_test(&token) {
            continue;
        }
        let span = token.span();
        let line = lines.line_of(span.start);
        let (last, count) = counts.entry(value).or_insert((None, 0));
        if *last != Some(line) {
            *last = Some(line);
            *count += 1;
            let threshold = if value >= 1_000_000 { 2 } else { 3 };
            if *count == threshold {
                hits.push(span);
            }
        }
    }
    hits
}

fn input_or_test(token: &cpl_syntax::SyntaxToken) -> bool {
    use cpl_syntax::grammar::Decorator;
    for node in token.parent().ancestors() {
        if node.kind() == NodeKind::FieldDecl {
            return true;
        }
        if let Some(f) = ast::FnDecl::cast(node.clone()) {
            if f.decorators()
                .filter_map(|d| d.name())
                .any(|n| Decorator::of(n.text()) == Some(Decorator::Test))
            {
                return true;
            }
        }
        if let Some(g) = ast::GenericExpr::cast(node.clone()) {
            if is_read(g.base()) {
                return true;
            }
        }
        if let Some(binding) = ast::LetStmt::cast(node) {
            if binding
                .ty()
                .is_some_and(|ty| ty.syntax().span().contains(token.span()))
            {
                if let Some(ast::Expr::Call(call)) = binding.value() {
                    return is_read(call.callee());
                }
            }
        }
    }
    false
}

fn is_read(expr: Option<ast::Expr>) -> bool {
    matches!(expr, Some(ast::Expr::Name(name)) if name.ident().is_some_and(|n| n.text() == "read"))
}

/// Field labels in constructors and direct stores do not read the field.
/// A bare field inside an impl does, even without a receiver.
pub fn unread_fields(tree: &crate::Tree, index: &Index) -> Vec<Span> {
    let mut candidates = BTreeSet::new();
    let mut stores = BTreeSet::new();
    for node in tree.0.descendants() {
        if let Some(record) = ast::StructDecl::cast(node.clone()) {
            for field in record.fields() {
                if !(record.is_pub() && field.is_pub()) {
                    candidates.extend(field.name().map(|n| n.span()));
                }
            }
        } else if let Some(arg) = ast::Arg::cast(node.clone()) {
            stores.extend(arg.label().map(|n| n.span()));
        } else if let Some(stmt) = ast::AssignStmt::cast(node) {
            if matches!(stmt.op(), Some(ast::AssignOp::Set)) {
                match stmt.target() {
                    Some(ast::Expr::Field(f)) => stores.extend(f.name().map(|n| n.span())),
                    Some(ast::Expr::Name(n)) => stores.extend(n.ident().map(|n| n.span())),
                    _ => {}
                }
            }
        }
    }
    let mut reads = BTreeSet::new();
    let mut declared = Vec::new();
    for entry in &index.names {
        let Some(field @ DeclKey::Field { .. }) = &entry.decl else {
            continue;
        };
        if entry.declares && candidates.contains(&entry.at) {
            declared.push((entry.at, field));
        } else if !entry.declares && !stores.contains(&entry.at) {
            reads.insert(field);
        }
    }
    declared
        .into_iter()
        .filter_map(|(span, field)| (!reads.contains(field)).then_some(span))
        .collect()
}
