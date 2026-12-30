//! What a nested fn reads from around it, on the typed tree.
use super::*;
use std::collections::BTreeSet;

/// What each nested fn a block binds reads from around it, together with what its siblings do:
/// a sibling's value is rebuilt from the same captures (R05.10.5).
pub fn group_free(
    lambdas: &std::collections::BTreeMap<LambdaId, LambdaInfo>,
    top: bool,
    ss: &[TStmt],
) -> HashMap<LambdaId, BTreeSet<VarRef>> {
    let mut own = HashMap::new();
    for s in ss {
        if let TStmt::Let(
            _,
            TExpr {
                kind: TK::Lambda { id, params, body },
                ..
            },
        ) = s
        {
            if lambdas[id].group.is_empty() {
                continue;
            }
            let (mut used, mut bound) = (BTreeSet::new(), BTreeSet::new());
            free_vars(body, top, &mut used, &mut bound);
            bound.extend(params.iter().map(|&p| param_ref(top, p)));
            own.insert(
                *id,
                used.difference(&bound).copied().collect::<BTreeSet<_>>(),
            );
        }
    }
    (own.keys())
        .map(|id| {
            let all = (lambdas[id].group.iter())
                .filter_map(|s| own.get(s))
                .flatten()
                .copied()
                .collect();
            (*id, all)
        })
        .collect()
}

/// `top`: the code is top-level, where every binding, a lambda's parameters too, is a global.
/// Adds to `used` each variable `e` reads and to `bound` each it binds.
pub fn free_vars(e: &TExpr, top: bool, used: &mut BTreeSet<VarRef>, bound: &mut BTreeSet<VarRef>) {
    e.each(&mut |x| {
        if let TK::Var(v) = &x.kind {
            used.insert(*v);
        }
        if let TK::Lambda { params, .. } = &x.kind {
            bound.extend(params.iter().map(|&p| param_ref(top, p)));
        }
        if let TK::Block(ss, _) = &x.kind {
            ss.iter().for_each(|s| binds(s, bound));
        }
    });
}

/// Adds to `bound` each variable statement `s` binds, in the statements it holds too.
fn binds(s: &TStmt, bound: &mut BTreeSet<VarRef>) {
    match s {
        TStmt::Let(v, _) | TStmt::For(v, ..) | TStmt::Region { var: v, .. } => {
            bound.insert(*v);
        }
        TStmt::Walk(_, _, ss) | TStmt::Cases(_, ss) => ss.iter().for_each(|s| binds(s, bound)),
        TStmt::Assign(..)
        | TStmt::Expr(_)
        | TStmt::While(..)
        | TStmt::Return(_)
        | TStmt::Assert(..)
        | TStmt::Break
        | TStmt::Continue
        | TStmt::Item(_)
        | TStmt::Checks(_)
        | TStmt::Yield(_)
        | TStmt::LendOut(_) => {}
    }
}

/// A lambda parameter's variable: a global at top level, a local in a fn.
fn param_ref(top: bool, p: usize) -> VarRef {
    match top {
        true => VarRef::Global(p),
        false => VarRef::Local(p),
    }
}
