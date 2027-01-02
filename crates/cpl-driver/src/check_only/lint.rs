//! Lints over checked expressions. Count consumers of a binding, not mentions
//! of its spelling or the construction of another lazy view.
use crate::check::{Callee, TArg, TExpr, TStmt, TK};
use crate::host::LintFact;
use cpl_items::decls::{self, Role};
use cpl_items::views::Signatures;
use cpl_ty::ty::{Ty, VarRef};
use std::collections::BTreeMap;

type Rule = &'static cpl_diag::lint::Rule;
pub(super) type Walks<'a> = BTreeMap<VarRef, Walk<'a>>;

#[derive(Clone)]
pub(super) struct Walk<'a> {
    rule: Rule,
    seen: bool,
    view: Option<&'a TExpr>,
    repeated: bool,
    indices: std::collections::BTreeSet<i64>,
}

fn repeated<'a>(walks: &Walks<'a>) -> Walks<'a> {
    let mut inner = walks.clone();
    for walk in inner.values_mut() {
        walk.repeated = true;
    }
    inner
}

fn recomputed<'a>(walk: &mut Walk<'a>, hits: &mut Vec<(&'a TExpr, LintFact)>) {
    // Branches and loops have independent walk histories but share the
    // same binding. Report the work once at its definition.
    if let Some(view) = walk.view.take() {
        if !hits.iter().any(|(expr, _)| std::ptr::eq(*expr, view)) {
            hits.push((view, LintFact::Finding(&cpl_diag::lint::MAP_RECOMPUTED)));
        }
    }
}

pub(super) fn lint_expr<'a>(
    d: &dyn Signatures,
    expr: &'a TExpr,
    walks: &mut Walks<'a>,
    hits: &mut Vec<(&'a TExpr, LintFact)>,
) {
    use cpl_base::ops::CmpOp;
    if let TK::Call { recv, args, .. } | TK::CallTrait { recv, args, .. } = &expr.kind {
        for arg in recv.as_deref().into_iter().chain(args) {
            if let TArg::Mut(place) = arg {
                hits.push((place, LintFact::Mutation));
            }
        }
    }
    if matches!(&expr.kind, TK::Cmp(CmpOp::Eq | CmpOp::Ne, lhs, _) if lhs.ty == Ty::F64) {
        hits.push((expr, LintFact::Finding(&cpl_diag::lint::FLOAT_EQUALITY)));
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
        walks.retain(|var, walk| {
            let Some(also) = other.get(var) else {
                return false;
            };
            walk.seen &= also.seen;
            walk.indices.retain(|key| also.indices.contains(key));
            true
        });
    } else if let TK::Lambda { body, .. } = &expr.kind {
        lint_expr(d, body, &mut repeated(walks), hits);
    } else {
        if let TK::Elem(call) = &expr.kind {
            indexed_read(d, call, walks, hits);
        }
        if let Some(src) = consumer(d, expr) {
            record_walk(src, expr, walks, hits);
        } else if let Some(var) = indexed_receiver(d, expr) {
            if let Some(walk) = walks.get_mut(&var).filter(|w| w.repeated) {
                recomputed(walk, hits);
            }
        }
        expr.children(&mut |child| lint_expr(d, child, walks, hits));
    }
}

fn lint_stmt<'a>(
    d: &dyn Signatures,
    stmt: &'a TStmt,
    walks: &mut Walks<'a>,
    hits: &mut Vec<(&'a TExpr, LintFact)>,
) {
    if let TStmt::Let(var, value) = stmt {
        if let Some(rule) = lazy_walk(d, value) {
            let view =
                matches!(value.ty, Ty::Struct(id, ..) if Some(id) != d.role_struct(Role::Recipe))
                    .then_some(value);
            walks.insert(
                *var,
                Walk {
                    rule,
                    seen: false,
                    view,
                    repeated: false,
                    indices: Default::default(),
                },
            );
        }
    }
    if let TStmt::Region {
        callee,
        recv,
        lend: false,
        ..
    } = stmt
    {
        if let Some(TArg::Value(_, src)) = recv.as_deref() {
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
        stmt.children(&mut |child| {
            // For bounds and generator arguments run once, before the body.
            let repeats = matches!(stmt, TStmt::While(..))
                || matches!(stmt, TStmt::For(_, _, _, body, _) if std::ptr::eq(child, body.as_ref()))
                || matches!(stmt, TStmt::Region { body, lend: false, .. } if std::ptr::eq(child, body));
            if repeats {
                for walk in inner.values_mut() {
                    walk.repeated = true;
                }
            }
            lint_expr(d, child, &mut inner, hits);
        });
        return;
    }
    stmt.children(&mut |child| lint_expr(d, child, walks, hits));
}

fn record_walk<'a>(
    src: &TExpr,
    at: &'a TExpr,
    walks: &mut Walks<'a>,
    hits: &mut Vec<(&'a TExpr, LintFact)>,
) {
    if let TK::Var(var) = src.kind {
        if let Some(walk) = walks.get_mut(&var) {
            if walk.repeated && walk.view.is_some() {
                recomputed(walk, hits);
            } else if walk.seen {
                hits.push((at, LintFact::Finding(walk.rule)));
            }
            walk.seen = true;
        }
    }
}

/// An extension that takes an indexed receiver and produces an owned
/// result can consume it inside a callback (e.g. polynomial evaluation).
fn indexed_receiver(d: &dyn Signatures, expr: &TExpr) -> Option<VarRef> {
    let TK::Call { f, recv, .. } = &expr.kind else {
        return None;
    };
    let TArg::Value(_, src) = recv.as_deref()? else {
        return None;
    };
    let TK::Var(var) = src.kind else { return None };
    let decl = d.f(f.decl);
    let Ty::Param(i) = decl.self_ty.as_ref()? else {
        return None;
    };
    if decl.getter || decl.lends.is_some() || decl.region.is_some() {
        return None;
    }
    let indexed = d.role_trait(Role::Indexed)?;
    decl.bounds
        .iter()
        .any(|(j, r)| i == j && r.tr == indexed)
        .then_some(var)
}

// Range cuts and keyed prefixes produce the same view, including when
// passed through a parameter. A rebased view has a different constructor.
fn keeps_source_keys(d: &dyn Signatures, ty: &Ty) -> bool {
    let Some(prefix) = d.role_fn(Role::KeyPrefix) else {
        return false;
    };
    matches!((ty, &d.f(prefix).ret), (Ty::Struct(id, ..), Ty::Struct(view, ..)) if id == view)
}

fn indexed_read<'a>(
    d: &dyn Signatures,
    call: &'a TExpr,
    walks: &mut Walks<'a>,
    hits: &mut Vec<(&'a TExpr, LintFact)>,
) {
    let (TK::Call { recv, args, .. } | TK::CallTrait { recv, args, .. }) = &call.kind else {
        return;
    };
    let Some(TArg::Value(_, base)) = recv.as_deref() else {
        return;
    };
    if args.len() == 1 {
        if keeps_source_keys(d, &base.ty) {
            hits.push((call, LintFact::SliceIndex));
        } else if matches!(base.ty, Ty::Struct(id, ..) if Some(id) == d.role_struct(Role::List)) {
            hits.push((call, LintFact::ListIndex));
        }
    }
    let TK::Var(var) = base.kind else { return };
    let Some(walk) = walks.get_mut(&var) else {
        return;
    };
    // Distinct constant indices each compute one element. Outside a loop
    // only a repeated constant proves the same work is performed twice.
    if !walk.repeated {
        let Some(TArg::Value(_, key)) = args.first() else {
            return;
        };
        let TK::Int(index) = key.kind else { return };
        if walk.indices.insert(index) {
            return;
        }
    }
    recomputed(walk, hits);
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
    let TArg::Value(_, value) = recv.as_deref()? else {
        return None;
    };
    Some(value)
}
