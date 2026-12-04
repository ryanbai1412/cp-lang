//! An impl at every range type, `_..=_` written as its type or as one whole trait argument
//! (R08.4.5): where it may be written, its parameters, and how it meets other impls.
use super::forms::TyForm;
use super::*;
use cpl_syntax::ast::{self as next, AstNode};

/// `_..=_` or `_.._` as an impl's type: every range type.
pub(super) fn any_range(t: &TyForm) -> bool {
    let TyForm::Written(next::Type::Range(r)) = t else {
        return false;
    };
    let Some(next::Expr::Range(re)) = r.expr() else {
        return false;
    };
    let hole = |e: Option<next::Expr>| matches!(e, Some(next::Expr::Hole(_)));
    hole(re.lo()) && hole(re.hi())
}

/// The impl's parameters `_..=_` stands for: as its type, which its body names `Self`, and as
/// a whole trait argument, `impl Tr<_..=_> for X`, which no program can name.
/// `None`, said as E0501, when it is written anywhere else or more than once.
pub(super) fn range_params(
    d: &mut Decls,
    form: &super::forms::ImplForm,
    tr: &TyForm,
    item: &ItemId,
    generics: &mut Vec<Sym>,
) -> Option<(Option<usize>, Option<usize>)> {
    let in_type = any_range(&form.self_ty);
    let TyForm::Written(w) = tr else {
        return Some((in_type.then(|| push(d, generics, "Self")), None));
    };
    let anywhere = (w.syntax().descendants())
        .filter_map(next::RangeType::cast)
        .filter(|r| any_range(&TyForm::Written(next::Type::Range(r.clone()))))
        .count();
    let whole = if let next::Type::Path(p) = w {
        (super::tyconv::generic_args(p).into_iter())
            .filter(|a| matches!(a, next::GenericArg::Type(t) if any_range(&TyForm::Written(t.clone()))))
            .count()
    } else {
        0
    };
    if anywhere != whole || whole + usize::from(in_type) > 1 {
        let at = item.at(Span::new(form.span.start, form.span.start));
        let msg = "an impl writes `_..=_` once, as its type or as a whole trait argument (R08.4.5)";
        d.misdeclared
            .push((at, cpl_diag::codes::UNSUPPORTED, msg.into()));
        return None;
    }
    let in_type = in_type.then(|| push(d, generics, "Self"));
    Some((in_type, (whole == 1).then(|| push(d, generics, "_..=_"))))
}

fn push(d: &mut Decls, generics: &mut Vec<Sym>, name: &str) -> usize {
    generics.push(d.syms.intern(name));
    generics.len() - 1
}

/// The impl's trait as lookups and other impls see it: its `_..=_` argument, read as the
/// parameter `i`, fits every range type.
pub(super) fn at_every_range(d: &Decls, tref: &TraitRef, arg: Option<usize>) -> TraitRef {
    let n_inputs = d.traits[tref.tr].inputs(&tref.args).len();
    let wide = |k: usize, a: &Ty| arg.filter(|&i| k < n_inputs && *a == Ty::Param(i));
    let args = (tref.args.iter().enumerate())
        .map(|(k, a)| wide(k, a).map_or_else(|| a.clone(), Ty::AnyRange));
    TraitRef {
        tr: tref.tr,
        args: args.collect(),
    }
}

/// Whether a type may be one of the range types `_..=_` stands for.
pub(super) fn meets_any_range(t: &Ty) -> bool {
    t.is_int_range() || matches!(t, Ty::AnyRange(_))
}

/// A range type takes an impl at `Int` where no `_..=_` impl is written, so as trait arguments
/// `_..=_` and `Int` meet. As impl types they don't: the `_..=_` impl is taken first (R08.4.5).
pub(super) fn int_meets_range(x: &Ty, y: &Ty) -> bool {
    matches!(
        (x, y),
        (Ty::AnyRange(_), Ty::Int) | (Ty::Int, Ty::AnyRange(_))
    )
}
