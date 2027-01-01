//! Lints over checked expressions. Count consumers of a binding, not mentions
//! of its spelling or the construction of another lazy view.
use crate::check::{Callee, TArg, TExpr, TStmt, TK};
use cpl_items::decls::{self, Role};
use cpl_items::views::Signatures;
use cpl_ty::ty::{Ty, VarRef};
use std::collections::BTreeMap;

type Rule = &'static cpl_diag::lint::Rule;
pub(super) type Walks = BTreeMap<VarRef, (Rule, bool)>;

pub(super) fn lint_expr<'a>(
    d: &dyn Signatures,
    expr: &'a TExpr,
    walks: &mut Walks,
    hits: &mut Vec<(&'a TExpr, Rule)>,
) {
    use cpl_base::ops::CmpOp;
    if matches!(&expr.kind, TK::Cmp(CmpOp::Eq | CmpOp::Ne, lhs, _) if lhs.ty == Ty::F64) {
        hits.push((expr, &cpl_diag::lint::FLOAT_EQUALITY));
    }
    if let TK::Block(stmts, tail) = &expr.kind {
        for stmt in stmts {
            lint_stmt(d, stmt, walks, hits);
        }
        if let Some(tail) = tail {
            lint_expr(d, tail, walks, hits);
        }
    } else if let TK::If(cond, yes, no) = &expr.kind {
        lint_expr(d, cond, walks, hits);
        // Only a walk on both paths is guaranteed to have run afterward.
        let mut other = walks.clone();
        lint_expr(d, yes, walks, hits);
        lint_expr(d, no, &mut other, hits);
        walks.retain(|var, (_, seen)| {
            let Some((_, also)) = other.get(var) else {
                return false;
            };
            *seen &= also;
            true
        });
    } else if let TK::Lambda { body, .. } = &expr.kind {
        lint_expr(d, body, &mut walks.clone(), hits);
    } else {
        if let Some(src) = consumer(d, expr) {
            record_walk(src, expr, walks, hits);
        }
        expr.children(&mut |child| lint_expr(d, child, walks, hits));
    }
}

fn lint_stmt<'a>(
    d: &dyn Signatures,
    stmt: &'a TStmt,
    walks: &mut Walks,
    hits: &mut Vec<(&'a TExpr, Rule)>,
) {
    if let TStmt::Let(var, value) = stmt {
        if let Some(rule) = lazy_walk(d, value) {
            walks.insert(*var, (rule, false));
        }
    }
    if let TStmt::Region {
        callee,
        recv,
        lend: false,
        ..
    } = stmt
    {
        if let Some(TArg::Value(src)) = recv.as_deref() {
            record_walk(src, src, walks, hits);
        } else if let Callee::Value(run) = callee {
            // A generator value walks by invoking its stored closure.
            if let TK::Field(src, 0) = &run.kind {
                record_walk(src, src, walks, hits);
            }
        }
    }
    // A loop may have no iterations. Reads in its body cannot establish
    // that the sequence has been walked on the following line.
    if matches!(
        stmt,
        TStmt::For(..) | TStmt::While(..) | TStmt::Region { .. }
    ) {
        let mut inner = walks.clone();
        stmt.children(&mut |child| lint_expr(d, child, &mut inner, hits));
        return;
    }
    stmt.children(&mut |child| lint_expr(d, child, walks, hits));
}

fn record_walk<'a>(
    src: &TExpr,
    at: &'a TExpr,
    walks: &mut Walks,
    hits: &mut Vec<(&'a TExpr, Rule)>,
) {
    if let TK::Var(var) = src.kind {
        if let Some((rule, seen)) = walks.get_mut(&var) {
            if *seen {
                hits.push((at, *rule));
            }
            *seen = true;
        }
    }
}

fn lazy_walk(d: &dyn Signatures, value: &TExpr) -> Option<Rule> {
    use cpl_diag::lint;
    let Ty::Struct(id, ..) = value.ty else {
        return None;
    };
    if Some(id) == d.role_struct(Role::Recipe) {
        let mut mutable = false;
        value.each(&mut |expr| {
            if let TK::Block(stmts, _) = &expr.kind {
                for stmt in stmts {
                    if let TStmt::Region { recv, args, .. } = stmt {
                        mutable |= recv
                            .as_deref()
                            .into_iter()
                            .chain(args)
                            .any(|a| matches!(a, TArg::Mut(_)));
                    }
                }
            }
        });
        return Some(if mutable {
            &lint::MUT_GENERATOR_REWALKED
        } else {
            &lint::CHAIN_WALKED_TWICE
        });
    }
    // A lazy adapter keeps its mapping function or predicate for the walk.
    d.s(id)
        .fields
        .iter()
        .any(|(_, ty)| matches!(ty, Ty::Fn(..)))
        .then_some(&lint::CHAIN_WALKED_TWICE)
}

fn consumer<'a>(d: &dyn Signatures, expr: &'a TExpr) -> Option<&'a TExpr> {
    let seq = d.role_trait(Role::Iteration)?;
    let recv = if let TK::Call { f, recv, .. } = &expr.kind {
        let decl = d.f(f.decl);
        if decl.owner != Some(decls::Owner::Trait(seq)) || decl.region.is_some() {
            return None;
        }
        recv
    } else if let TK::CallTrait {
        tr, recv, method, ..
    } = &expr.kind
    {
        if tr.tr != seq || d.f(*d.t(seq).methods.get(method)?).region.is_some() {
            return None;
        }
        recv
    } else {
        return None;
    };
    let TArg::Value(value) = recv.as_deref()? else {
        return None;
    };
    Some(value)
}
