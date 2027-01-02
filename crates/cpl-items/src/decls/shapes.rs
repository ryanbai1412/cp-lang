//! Parameter and field type spellings used when building declarations.

use super::*;
use cpl_syntax::ast::Type;
use forms::TyForm;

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
