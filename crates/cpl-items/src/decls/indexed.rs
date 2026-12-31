//! Read-only `[K]T` parameters, each a template over its argument's type (R07.5.11).
use super::build::SigCx;
use super::*;
use crate::sym::{Added, SymLookup};
use cpl_syntax::ast::Type;
use cpl_ty::roles::Role;

/// Each read-only, not `var`, `[K]T` parameter of fn form `f` with a body, by its place among the
/// parameters after `self`, with the type parameter it is a template over and its name, which `heads`
/// bounds by the `@role(indexed)` trait. A trait fn's impl keeps its signature's types.
pub(super) fn params(
    cx: SigCx,
    syms: &mut Added,
    f: &forms::FnForm,
    from_sig: bool,
    generics: &mut Vec<Sym>,
    heads: &mut Vec<(Sym, usize, TraitId, usize)>,
) -> Vec<(usize, usize, Sym)> {
    let Some(tr) = cx.roles.role_trait(Role::Indexed).filter(|_| !from_sig) else {
        return Vec::new();
    };
    if !matches!(f.body, forms::BodyForm::Written(_)) {
        return Vec::new();
    }
    let one_axis =
        |t: &Type| matches!(t, Type::Array(a) if a.dims().is_some_and(|d| d.args().count() == 1));
    let mut out = Vec::new();
    for (k, p) in f.params.iter().filter(|p| !p.is_self).enumerate() {
        let written = matches!(&p.ty, Some(forms::TyForm::Written(t)) if one_axis(t));
        if p.mutable || p.owned || !written {
            continue;
        }
        let name = syms.intern(&format!("{}.indexed", syms.text(p.name)));
        out.push((k, generics.len(), name));
        generics.push(name);
        heads.push((name, 0, tr, 2));
    }
    out
}

/// Each template parameter typed as its type parameter, bounded by `Indexed<K, T>` of the
/// `[K]T` it is written as, which it keeps for calls.
pub(super) fn apply(
    cx: SigCx,
    templates: &[(usize, usize, Sym)],
    params: &mut [Param],
    hidden: &Hidden,
    (bounds, implied): (&mut bounds::Bounds, &mut bounds::Bounds),
) {
    let Some(tr) = cx.roles.role_trait(Role::Indexed) else {
        return;
    };
    for &(k, i, name) in templates {
        let Some(p) = params.get_mut(k) else {
            continue;
        };
        let Ty::Struct(_, args, _) = p.ty.clone() else {
            continue;
        };
        p.indexed = Some(std::mem::replace(&mut p.ty, Ty::Param(i)));
        let r = TraitRef { tr, args };
        bound_ref(cx, r, i, (name, 0), hidden, (&mut *bounds, &mut *implied));
    }
}
