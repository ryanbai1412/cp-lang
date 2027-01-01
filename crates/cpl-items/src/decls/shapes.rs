//! `?mut` parameters (R05.4.5, decision 447): a fn with one is copied once for each set of them
//! a call can pass. In a copy each passed one is a `mut T` param, the caller's place; the fn
//! itself, called with none passed, holds each as an owned `None`.

use super::*;
use cpl_syntax::ast::Type;
use forms::TyForm;

#[derive(Default, Clone, PartialEq)]
pub struct Shape {
    /// The fn this copies, and which of its `?mut` params it is passed (bit `k`: the `k`-th).
    pub of: Option<(FnId, u32)>,
    /// The copies by the set passed: `twins[m - 1]` is passed set `m`.
    pub twins: Vec<FnId>,
}

pub(super) fn opt_mut(t: &Option<TyForm>) -> bool {
    matches!(t, Some(TyForm::Written(Type::Optional(o))) if o.is_mut())
}

/// A param written `Str of ".."` or `Str(len: ..)` (R02.3.2): its type, which a call checks the
/// argument against.
pub(super) fn spelled(t: &Option<TyForm>) -> Option<Type> {
    let Some(TyForm::Written(t)) = t else {
        return None;
    };
    let labelled = |p: &cpl_syntax::ast::PathType| {
        p.args()
            .is_some_and(|a| a.args().any(|a| a.label().is_some()))
    };
    let spelled = matches!(t, Type::Alphabet(_)) || matches!(t, Type::Path(p) if labelled(p));
    spelled.then(|| t.clone())
}

/// `Str of "01"` read as its base, which a call or constructor checks its characters against.
/// Per field: its written `Str of ".."` or `Str(len: ..)`, as `spelled`.
pub(super) fn spelled_fields(fs: &[forms::FieldForm]) -> Vec<Option<Type>> {
    fs.iter().map(|f| spelled(&Some(f.ty.clone()))).collect()
}
pub(super) fn unspelled(t: &TyForm) -> TyForm {
    match t {
        TyForm::Written(Type::Alphabet(a)) => a.base().map_or_else(|| t.clone(), TyForm::Written),
        TyForm::Written(_)
        | TyForm::Param(_)
        | TyForm::SelfTy
        | TyForm::SelfAssoc(_)
        | TyForm::Named(..)
        | TyForm::Tuple(_)
        | TyForm::Record(_)
        | TyForm::Default(_)
        | TyForm::Unread(_) => t.clone(),
    }
}

/// A param's written type, `?mut T` read as `?T`.
pub(super) fn param_ty(cx: &mut TyCx, t: &TyForm, errors: &mut Vec<Msg>) -> Ty {
    let inner = match t {
        TyForm::Written(Type::Optional(o)) if o.is_mut() => o.inner(),
        TyForm::Written(_)
        | TyForm::Param(_)
        | TyForm::SelfTy
        | TyForm::SelfAssoc(_)
        | TyForm::Named(..)
        | TyForm::Tuple(_)
        | TyForm::Record(_)
        | TyForm::Default(_)
        | TyForm::Unread(_) => None,
    };
    match (inner, cx.env.role_struct(Role::Option)) {
        (Some(inner), Some(d)) => Ty::Struct(d, vec![tyconv::conv(cx, &inner, errors)], Vec::new()),
        (None, _) | (_, None) => conv_form(cx, &unspelled(t), errors),
    }
}

/// `base`'s copies, one per nonempty set of its `?mut` params.
pub(super) fn add_shapes(d: &mut Decls, base: FnId) {
    let f = d.fns[base].clone();
    let opt: Vec<usize> = (f.params.iter().enumerate())
        .filter(|(_, p)| p.opt_mut)
        .map(|(k, _)| k)
        .collect();
    if opt.is_empty() || opt.len() > 4 {
        return;
    }
    for m in 1..(1u32 << opt.len()) {
        let mut t = f.clone();
        for (b, &k) in opt.iter().enumerate() {
            let p = &mut t.params[k];
            if m >> b & 1 == 1 {
                if let Some(t) = optional_inner(&p.ty) {
                    p.ty = t;
                }
                (p.mutable, p.owned) = (true, false);
            }
        }
        let id = d.fns.next_id(&f.item);
        let fns = d.item_fns.entry(f.item.clone()).or_default();
        t.at = fns.len() as u32;
        fns.push(id);
        t.shape.of = Some((base, m));
        d.fns.push(&f.item, t);
        d.fns[base].shape.twins.push(id);
    }
}

/// `T` of an optional parameter's `?T`.
fn optional_inner(t: &Ty) -> Option<Ty> {
    let Ty::Struct(_, a, _) = t else {
        return None;
    };
    a.first().cloned()
}

/// A read-only list can constrain each element by earlier parameters.
/// Use the scalar reach calculation, without binding the list as a scalar.
pub(super) fn jagged(
    cx: &TyCx,
    f: &forms::FnForm,
    mut written: Vec<(String, Option<Type>)>,
) -> Vec<Option<((i64, i64), Type)>> {
    let mut lists = Vec::new();
    for (k, (name, ty)) in written.iter_mut().enumerate() {
        let Some(Type::Path(p)) = ty else { continue };
        let param = &f.params[k];
        if param.mutable || param.owned || param.variadic {
            continue;
        }
        let args = tyconv::generic_args(p);
        let [cpl_syntax::ast::GenericArg::Type(inner @ Type::Range(_))] = args.as_slice() else {
            continue;
        };
        let Some(sym) = cx.syms.get(&tyconv::path_text(p)) else {
            continue;
        };
        let Some(Named::Struct(id)) = cx.names.named(sym) else {
            continue;
        };
        if cx.generics.contains(&sym) || Some(id) != cx.env.role_struct(Role::List) {
            continue;
        }
        name.clear();
        lists.push((k, Type::Path(p.clone())));
        *ty = Some(inner.clone());
    }
    let mut ranges = crate::synth::jagged(&written);
    for (k, list) in lists {
        if let Some((_, ty)) = &mut ranges[k] {
            *ty = list;
        }
    }
    ranges
}

pub(super) fn reach(cx: &mut TyCx, written: &Type, elem: Ty, errors: &mut Vec<Msg>) -> Ty {
    if let Type::Path(p) = written {
        tyconv::conv_path(cx, &p.segments().collect::<Vec<_>>(), vec![elem], errors)
    } else {
        elem
    }
}
