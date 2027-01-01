//! Single-purpose loops immediately following an accumulator declaration.
use crate::overlap::{binding, entry};
use cpl_base::ops::BinOp;
use cpl_diag::{lint, Span};
use cpl_driver::host::{DeclKey, Index};
use cpl_syntax::ast::{self, AstNode, Expr, Stmt};

pub fn accumulations(tree: &crate::Tree, names: &Index) -> Vec<(Span, &'static lint::Rule)> {
    let mut hits = Vec::new();
    for scope in tree.0.descendants().filter(|node| {
        matches!(
            node.kind(),
            cpl_syntax::NodeKind::File
                | cpl_syntax::NodeKind::Block
                | cpl_syntax::NodeKind::BlockExpr
        )
    }) {
        let mut previous = None;
        for node in scope.children() {
            let stmt = match ast::Item::cast(node.clone()) {
                Some(item) => item.stmt(),
                None => Stmt::cast(node),
            };
            match (previous.take(), stmt) {
                (_, Some(Stmt::Let(init))) => previous = Some(init),
                (Some(init), Some(Stmt::For(stmt))) => {
                    if let Some(rule) = accumulator(names, &init, stmt) {
                        hits.push((init.syntax().span(), rule));
                    }
                }
                _ => {}
            }
        }
    }
    hits
}

fn accumulator(
    names: &Index,
    init: &ast::LetStmt,
    stmt: ast::ForStmt,
) -> Option<&'static lint::Rule> {
    if !init.is_var() || stmt.else_clause().is_some() || stmt.clauses().count() != 1 {
        return None;
    }
    let ast::Pattern::Path(p) = init.patterns().next()? else {
        return None;
    };
    let target = binding(names, p.binding()?.span())?;
    // A running total or a list used to choose the next element is stateful.
    // Only the assignment target or push receiver may refer to the accumulator.
    let span = stmt.syntax().span();
    let start = names
        .names
        .partition_point(|name| name.at.start < span.start);
    let uses = names.names[start..]
        .iter()
        .take_while(|name| name.at.start < span.end)
        .filter(|name| name.decl.as_ref() == Some(target));
    if uses.count() != 1 {
        return None;
    }
    let body = stmt.body()?;
    let mut entries = body.entries();
    let ast::BlockEntry::Stmt(step) = entries.next()? else {
        return None;
    };
    if entries.next().is_some() {
        return None;
    }
    match (init.value()?, step) {
        (Expr::Literal(zero), Stmt::Assign(add))
            if zero.token()?.text() == "0"
                && matches!(add.op(), Some(ast::AssignOp::Op(BinOp::Add)))
                && refers_to(names, add.target()?, target) =>
        {
            // A direct sum or count needs no mapping. In particular, summing
            // w[i] over positions may use the wrong keys for a slice.
            let value = add.value()?;
            if let Expr::Literal(one) = value {
                return (one.token()?.text() == "1").then_some(&lint::LOOP_REDUCTION);
            }
            element(names, &stmt, value).then_some(&lint::LOOP_REDUCTION)
        }
        (Expr::Name(none), Stmt::Expr(expr)) if none.ident()?.text() == "None" => {
            let Expr::Keep(keep) = expr.expr()? else {
                return None;
            };
            (refers_to(names, keep.target()?, target) && element(names, &stmt, keep.value()?))
                .then_some(&lint::LOOP_REDUCTION)
        }
        (Expr::List(empty), Stmt::Expr(push)) if empty.elems().next().is_none() => {
            let Expr::Call(call) = push.expr()? else {
                return None;
            };
            let Expr::Field(field) = call.callee()? else {
                return None;
            };
            let name = field.name()?;
            (name.text() == "push"
                && entry(names, name.span())?.std
                && refers_to(names, field.base()?, target))
            .then_some(&lint::PUSH_LOOP)
        }
        _ => None,
    }
}

fn element(names: &Index, stmt: &ast::ForStmt, expr: Expr) -> bool {
    let Some(ast::Pattern::Path(p)) = stmt.clauses().next().and_then(|c| c.pattern()) else {
        return false;
    };
    p.binding()
        .and_then(|token| binding(names, token.span()))
        .is_some_and(|item| refers_to(names, expr, item))
}

fn refers_to(names: &Index, expr: Expr, target: &DeclKey) -> bool {
    matches!(expr, Expr::Name(name) if binding(names, name.syntax().span()) == Some(target))
}
