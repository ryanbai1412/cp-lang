//! Match the checker's mutable arguments to assignment places before
//! lowering separates evaluation of the RHS and the final write.
use cpl_base::ops::CmpOp;
use cpl_diag::Span;
use cpl_driver::host::{DeclKey, Index};
use cpl_syntax::ast::{self, AstNode, Expr};
use std::collections::BTreeSet;

pub fn overlapping_assignments(
    tree: &crate::Tree,
    names: &Index,
    mutations: &BTreeSet<Span>,
) -> Vec<Span> {
    if mutations.is_empty() {
        return Vec::new();
    }
    tree.0
        .descendants()
        .filter_map(ast::AssignStmt::cast)
        .filter_map(|stmt| {
            let target = stmt.target()?;
            let value = stmt.value()?;
            let changed = value
                .syntax()
                .descendants()
                .filter_map(Expr::cast)
                .any(|place| {
                    mutations.contains(&place.syntax().span())
                        && overlaps(names, target.clone(), place)
                });
            changed.then(|| target.syntax().span())
        })
        .collect()
}

pub(crate) fn entry(names: &Index, span: Span) -> Option<&cpl_driver::host::Indexed> {
    let i = names.names.partition_point(|n| n.at.start < span.start);
    names.names[i..]
        .iter()
        .take_while(|n| n.at.start == span.start)
        .find(|n| n.decl.is_some())
}

pub(crate) fn binding(names: &Index, span: Span) -> Option<&DeclKey> {
    entry(names, span)?.decl.as_ref()
}

fn projections(names: &Index, mut place: Expr) -> Option<(&DeclKey, Vec<Expr>)> {
    let mut path = Vec::new();
    loop {
        if matches!(place, Expr::Index(_) | Expr::Field(_)) {
            path.push(place.clone());
        }
        place = match place {
            Expr::Field(f) => f.base()?,
            Expr::Index(i) => i.base()?,
            Expr::Name(n) => {
                return Some((binding(names, n.syntax().span())?, path));
            }
            Expr::Paren(p) => p.inner()?,
            Expr::Mut(m) => m.inner()?,
            _ => return None,
        };
    }
}

fn overlaps(names: &Index, target: Expr, changed: Expr) -> bool {
    let (Some((a, left)), Some((b, right))) =
        (projections(names, target), projections(names, changed))
    else {
        return false;
    };
    if a != b {
        return false;
    }
    for (x, y) in left.into_iter().rev().zip(right.into_iter().rev()) {
        match (x, y) {
            (Expr::Field(x), Expr::Field(y)) => {
                if let (Some(x), Some(y)) = (x.name(), y.name()) {
                    if x.text() != y.text() {
                        return false;
                    }
                }
            }
            (Expr::Index(x), Expr::Index(y)) => {
                if x.indices()
                    .zip(y.indices())
                    .any(|(i, j)| apart(names, i, j))
                {
                    return false;
                }
            }
            _ => return true,
        }
    }
    true
}

fn key<'a>(names: &'a Index, expr: &Expr) -> Option<&'a DeclKey> {
    if let Expr::Name(n) = expr {
        let name = entry(names, n.syntax().span())?;
        // A mutable key can change between a guard and the assignment.
        if matches!(name.binding, Some(cpl_driver::host::Binding::Var)) {
            return None;
        }
        name.decl.as_ref()
    } else {
        None
    }
}

fn apart(names: &Index, i: Expr, j: Expr) -> bool {
    if let (Expr::Literal(x), Expr::Literal(y)) = (&i, &j) {
        let number = |l: &ast::Literal| l.token()?.text().parse::<i64>().ok();
        return matches!((number(x),number(y)), (Some(a), Some(b)) if a != b);
    }
    let (Some(a), Some(b)) = (key(names, &i), key(names, &j)) else {
        return false;
    };
    if a == b {
        return false;
    }
    let pair = |x, y| (x == Some(a) && y == Some(b)) || (x == Some(b) && y == Some(a));
    for node in i.syntax().ancestors() {
        if let Some(branch) = ast::IfStmt::cast(node.clone()) {
            let Some(body) = branch.body() else { continue };
            let span = body.syntax().span();
            if span.start > i.syntax().span().start || span.end < i.syntax().span().end {
                continue;
            }
            let Some(cond) = branch.cond() else { continue };
            for part in cond.parts() {
                let ast::CondPart::Expr(Expr::Compare(test)) = part else {
                    continue;
                };
                if matches!(test.ops().as_slice(), [CmpOp::Lt | CmpOp::Gt | CmpOp::Ne]) {
                    let mut operands = test.operands();
                    if pair(
                        operands.next().and_then(|x| key(names, &x)),
                        operands.next().and_then(|y| key(names, &y)),
                    ) {
                        return true;
                    }
                }
            }
        }
        if let Some(stmt) = ast::ForStmt::cast(node) {
            for clause in stmt.clauses() {
                let (Some(ast::Pattern::Path(p)), Some(Expr::Range(r))) =
                    (clause.pattern(), clause.iter())
                else {
                    continue;
                };
                if !r.is_inclusive()
                    && pair(
                        p.binding().and_then(|t| binding(names, t.span())),
                        r.hi().and_then(|x| key(names, &x)),
                    )
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Match a guard and its unwrap by declaration, so a shadowing parameter
/// with the same spelling cannot trigger the warning.
pub fn guarded_unwraps(tree: &crate::Tree, names: &Index) -> Vec<Span> {
    tree.0
        .descendants()
        .filter_map(ast::BinExpr::cast)
        .filter_map(|bin| guarded_unwrap(bin, names))
        .collect()
}

fn guarded_unwrap(bin: ast::BinExpr, names: &Index) -> Option<Span> {
    if bin.op()?.kind() != cpl_syntax::TokenKind::And {
        return None;
    }
    let Expr::Compare(test) = bin.lhs()? else {
        return None;
    };
    if test.ops() != [CmpOp::Ne] {
        return None;
    }
    let mut operands = test.operands();
    let (Expr::Name(a), Expr::Name(b)) = (operands.next()?, operands.next()?) else {
        return None;
    };
    let subject = match (a.is_none(), b.is_none()) {
        (true, false) => b,
        (false, true) => a,
        _ => return None,
    };
    let guarded = binding(names, subject.syntax().span())?;
    let rhs = bin.rhs()?;
    let mut unwraps = rhs.syntax().descendants().filter_map(ast::UnwrapExpr::cast);
    let same_binding = unwraps.any(|unwrap| {
        let Some(Expr::Name(name)) = unwrap.inner() else {
            return false;
        };
        binding(names, name.syntax().span()) == Some(guarded)
    });
    same_binding.then(|| test.syntax().span())
}

/// The checker identifies the view type. Syntax distinguishes a literal
/// position from a computed key and ties a loop counter to its own view.
pub fn positional_slice_reads(
    tree: &crate::Tree,
    names: &Index,
    reads: &BTreeSet<Span>,
) -> Vec<Span> {
    if reads.is_empty() {
        return Vec::new();
    }
    tree.0
        .descendants()
        .filter_map(ast::IndexExpr::cast)
        .filter_map(|index| {
            let span = index.syntax().span();
            if !reads.contains(&span) {
                return None;
            }
            let subscript = index.indices().next()?;
            if matches!(subscript, Expr::Literal(_)) {
                return Some(span);
            }
            let counter = key(names, &subscript)?;
            let view = key(names, &index.base()?)?;
            let mut loops = index.syntax().ancestors().filter_map(ast::ForStmt::cast);
            loops
                .any(|stmt| {
                    stmt.clauses().any(|clause| {
                        positions(names, clause)
                            .is_some_and(|(i, source, _)| i == counter && source == view)
                    })
                })
                .then_some(span)
        })
        .collect()
}

fn positions(names: &Index, clause: ast::ForClause) -> Option<(&DeclKey, &DeclKey, bool)> {
    let (ast::Pattern::Path(p), Expr::Range(range)) = (clause.pattern()?, clause.iter()?) else {
        return None;
    };
    let (Expr::Literal(start), Expr::Field(end)) = (range.lo()?, range.hi()?) else {
        return None;
    };
    if start.token()?.text() != "0" || end.name()?.text() != "len" {
        return None;
    }
    Some((
        binding(names, p.binding()?.span())?,
        key(names, &end.base()?)?,
        range.is_inclusive(),
    ))
}

/// Match an exclusive position loop only when every use of its counter
/// is a checked read from the same immutable list.
pub fn index_only_loops(tree: &crate::Tree, names: &Index, reads: &BTreeSet<Span>) -> Vec<Span> {
    if reads.is_empty() {
        return Vec::new();
    }
    tree.0
        .descendants()
        .filter_map(ast::ForStmt::cast)
        .filter_map(|stmt| {
            let mut clauses = stmt.clauses();
            let clause = clauses.next()?;
            if clauses.next().is_some() || clause.filters().next().is_some() {
                return None;
            }
            let (counter, list, inclusive) = positions(names, clause)?;
            if inclusive {
                return None;
            }
            let body = stmt.body()?;
            let mut seen = false;
            for name in body.syntax().descendants().filter_map(ast::NameRef::cast) {
                if binding(names, name.syntax().span()) != Some(counter) {
                    continue;
                }
                let indices = ast::IndexList::cast(name.syntax().parent()?)?;
                let index = ast::IndexExpr::cast(indices.syntax().parent()?)?;
                if !reads.contains(&index.syntax().span())
                    || key(names, &index.base()?) != Some(list)
                {
                    return None;
                }
                seen = true;
            }
            seen.then(|| stmt.syntax().span())
        })
        .collect()
}
