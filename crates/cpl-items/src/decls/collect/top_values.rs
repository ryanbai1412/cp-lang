//! R02.10.3: the names a program's top-level `let`s bind, each a top value every fn reads.

use super::{Form, ItemId, TopValue, TopValueId};
use crate::decls::forms::TyForm;
use cpl_syntax::ast::{Pattern, Stmt, Type};

pub(super) fn collect(
    syms: &mut crate::sym::Syms,
    salt: u64,
    forms: &[(ItemId, Form)],
    memo: &std::collections::BTreeSet<&ItemId>,
) -> std::sync::Arc<Vec<TopValue>> {
    let values: Vec<_> = forms
        .iter()
        .flat_map(|(item, f)| top_values_of(syms, memo.contains(item), salt, item, f))
        .collect();
    let ids: std::collections::BTreeSet<_> = values.iter().map(|v| v.id).collect();
    assert_eq!(
        ids.len(),
        values.len(),
        "internal error: two top-level values hash to one id"
    );
    std::sync::Arc::new(values)
}

/// What a top-level `let` (or `let (domain N, ..) = e`) binds, each name with its id: what
/// `top_values` holds. A destructured `let (n, q) = e` binds a top value per name (R05.11.1).
/// A keyed `@memo` fn is a statement whose table lives per test case, so it is a top value too.
fn top_values_of(
    syms: &mut crate::sym::Syms,
    keyed: bool,
    salt: u64,
    item: &ItemId,
    form: &Form,
) -> Vec<TopValue> {
    let (pats, var, ty): (Vec<Pattern>, bool, _) = if let Form::Stmt(Stmt::Let(l)) = form {
        (l.patterns().collect(), l.is_var(), l.ty())
    } else if let Form::Domain(d) = form {
        (d.patterns().collect(), false, None)
    } else if let Form::Fn(f) = form {
        if !keyed {
            return Vec::new();
        }
        return vec![TopValue {
            id: TopValueId(cpl_base::ids::ItemNo::of_key(salt, item)),
            name: f.name,
            item: item.clone(),
            mutable: false,
            within: (i64::MIN + 1, i64::MAX),
            spelled: None,
        }];
    } else {
        return Vec::new();
    };
    let mut names = Vec::new();
    if let ([p], Form::Stmt(_)) = (pats.as_slice(), form) {
        named(p, ty, &mut names);
    } else {
        pats.iter().for_each(|p| named(p, None, &mut names));
    }
    let single = names.len() == 1 && matches!(pats.as_slice(), [Pattern::Path(_)]);
    (names.into_iter().enumerate())
        .map(|(k, (n, is_var, ty))| TopValue {
            id: TopValueId(match single {
                true => cpl_base::ids::ItemNo::of_key(salt, item),
                false => cpl_base::ids::ItemNo::of_key(salt, &(item, k)),
            }),
            name: syms.intern(&n),
            item: item.clone(),
            mutable: var || is_var,
            spelled: crate::decls::shapes::spelled(&ty.clone().map(TyForm::Written)).map(|t| {
                cpl_base::ids::NodeRef {
                    item: item.clone(),
                    node: cpl_syntax::ast::AstNode::syntax(&t).id(),
                }
            }),
            within: declared_within(ty),
        })
        .collect()
}

/// Each name pattern `p` binds, whether it is `var`, and its written type when `t` gives one.
fn named(p: &Pattern, t: Option<Type>, out: &mut Vec<(String, bool, Option<Type>)>) {
    match p {
        Pattern::Path(p) => {
            if let Some(n) = p.binding() {
                out.push((n.text().to_string(), p.is_var(), t));
            }
        }
        Pattern::Paren(q) => {
            if let Some(q) = q.pattern() {
                named(&q, t, out);
            }
        }
        Pattern::Tuple(ps) => {
            let tys: Vec<Type> = match t {
                Some(Type::Tuple(ts)) => ts.elems().into_iter().map(|(_, t)| t).collect(),
                Some(_) | None => Vec::new(),
            };
            for (k, q) in ps.patterns().enumerate() {
                named(&q, tys.get(k).cloned(), out);
            }
        }
        Pattern::Wildcard(_) | Pattern::Record(_) | Pattern::Or(_) | Pattern::Literal(_) => {}
    }
}

/// The range a top-level value's written type declares, by its literal ends.
fn declared_within(t: Option<Type>) -> (i64, i64) {
    use crate::decls::tyconv::literal_int;
    use cpl_syntax::ast::Expr;
    let all = (i64::MIN + 1, i64::MAX);
    let Some(Type::Range(t)) = t else {
        return all;
    };
    let Some(Expr::Range(r)) = t.expr() else {
        return all;
    };
    let lo = r.lo().map_or(Some(all.0), |e| literal_int(&e));
    let hi = match r.hi() {
        None => Some(all.1),
        Some(e) => literal_int(&e).and_then(|k| {
            if r.is_inclusive() {
                Some(k)
            } else {
                k.checked_sub(1)
            }
        }),
    };
    (lo.unwrap_or(all.0), hi.unwrap_or(all.1))
}
