//! Which fn, trait or struct fills a role, operator or `for` walk, over any `Items`.

use super::*;

/// The struct `roles` and `sugar` say fills role `r`.
pub(crate) fn role_struct_of(roles: &Roles, sugar: &Sugar, r: Role) -> Option<StructId> {
    match r {
        Role::Option => roles.option,
        Role::Recipe => roles.recipe,
        Role::Comprehension => roles.comprehension,
        Role::Entry => roles.entry,
        Role::Cuts => roles.cut,
        Role::Pack => roles.pack,
        Role::Interactor => roles.interactor,
        Role::List => sugar.list,
        Role::Str => sugar.str,
        Role::Map => sugar.map,
        Role::Array => sugar.array,
        Role::Show
        | Role::Print
        | Role::Write
        | Role::Iteration
        | Role::Todo
        | Role::Debug
        | Role::DebugAll
        | Role::Prelude
        | Role::Trace
        | Role::Positions
        | Role::Order
        | Role::Convert
        | Role::BatchSource
        | Role::ReadsAs
        | Role::Counted
        | Role::RangeBounds
        | Role::Endpoint
        | Role::Tuple
        | Role::StrLiteral
        | Role::RangeLiteral
        | Role::BoundsLiteral
        | Role::Interpolation
        | Role::DeriveFields
        | Role::DeriveParts
        | Role::DeriveNamed
        | Role::Fields
        | Role::VariantCheck
        | Role::VariantTag
        | Role::TokenInput
        | Role::Materialize
        | Role::WalkEqual
        | Role::WriteSlice
        | Role::RowViews
        | Role::ColumnViews
        | Role::ProjectRow
        | Role::ProjectColumn
        | Role::MemoTable
        | Role::FromInt
        | Role::Random
        | Role::Uniform
        | Role::Core
        | Role::Lawful
        | Role::Views
        | Role::Indexed
        | Role::Plain
        | Role::Clone
        | Role::Finite
        | Role::Alphabet
        | Role::LawSample
        | Role::Fail
        | Role::KeyPrefix
        | Role::KeySuffix
        | Role::SkipPrefix
        | Role::SkipSuffix => None,
    }
}

/// The fn operator `op` calls: its `@operator` fn, else the method of the first of `traits`
/// whose arity fits (`binary` takes a receiver and one argument).
pub fn operator_fn_in<I: Items + ?Sized>(
    items: &I,
    op_fns: &[(Sym, FnId)],
    mut traits: impl Iterator<Item = TraitId>,
    op: Sym,
    binary: bool,
) -> Option<FnId> {
    if let Some(&(_, f)) = op_fns.iter().find(|(o, _)| *o == op) {
        return (items.f(f).params.len() == usize::from(binary) + 1).then_some(f);
    }
    traits.find_map(|tr| {
        let (_, m) = operator_method_in(items, tr)?;
        (items.f(m).params.len() == usize::from(binary)).then_some(m)
    })
}

/// `Domain`'s getter `m` when a range type's end `D.m` can name it: static, giving an `Int`.
pub fn count_getter<I: Items + ?Sized>(items: &I, domain: Option<TraitId>, m: Sym) -> Option<FnId> {
    let f = *items.t(domain?).methods.get(&m)?;
    let d = items.f(f);
    (d.getter && d.self_ty.is_none() && d.ret == Ty::Int).then_some(f)
}

/// An operator trait's method: the one it declares first.
pub fn operator_method_in<I: Items + ?Sized>(items: &I, tr: TraitId) -> Option<(Sym, FnId)> {
    (items.t(tr).methods.iter())
        .min_by_key(|&(_, &m)| items.f(m).at)
        .map(|(&n, &m)| (n, m))
}

/// Trait `tr`'s yielding method a `for` walks: the bodiless one, or with `own` the one with a
/// default body that yields what it does.
pub fn walk_in<I: Items + Texts + ?Sized>(
    items: &I,
    tr: TraitId,
    own: bool,
) -> Option<(Sym, FnId)> {
    let yields = |f: FnId| items.f(f).region.as_ref().map(|r| r.1.clone());
    let mut ms: Vec<(Sym, FnId)> = (items.t(tr).methods.iter())
        .filter_map(|(&n, &f)| yields(f).map(|_| (n, f)))
        .collect();
    ms.sort_by(|a, b| items.text(a.0).cmp(items.text(b.0)));
    let walk = ms.iter().find(|p| items.f(p.1).bodiless());
    let want = walk.and_then(|p| yields(p.1));
    let fits = |f| !own || want.is_none() || yields(f) == want;
    ms.into_iter()
        .find(|&(_, f)| items.f(f).bodiless() != own && fits(f))
}

/// Role trait member `m`: the method its role's trait declares by that name.
pub fn role_member_in<I: Items + RoleRows + ?Sized>(
    items: &I,
    m: RoleMember,
) -> Option<(Sym, FnId)> {
    let (role, name) = m.spelling();
    let role = Role::ALL.into_iter().find(|r| r.name() == role)?;
    let tr = items.role_trait(role)?;
    let s = Sym::of(name);
    items.t(tr).methods.get(&s).map(|f| (s, *f))
}

pub(crate) fn role_fn_of(roles: &Roles, sugar: &Sugar, r: Role) -> Option<FnId> {
    let mut roles = roles.clone();
    let mut sugar = *sugar;
    *fn_slot(&mut roles, &mut sugar, r)?
}

/// Whether a fn fills role `r`: [`fn_slot`]'s roles, and `trace`, which many fns fill.
pub(crate) fn fn_role(r: Role) -> bool {
    matches!(
        r,
        Role::Trace
            | Role::Print
            | Role::Write
            | Role::Todo
            | Role::Debug
            | Role::DebugAll
            | Role::Alphabet
            | Role::LawSample
            | Role::Fail
            | Role::KeyPrefix
            | Role::KeySuffix
            | Role::SkipPrefix
            | Role::SkipSuffix
            | Role::Fields
            | Role::Interpolation
            | Role::VariantCheck
            | Role::VariantTag
            | Role::TokenInput
            | Role::Materialize
            | Role::WalkEqual
            | Role::WriteSlice
            | Role::RowViews
            | Role::ColumnViews
            | Role::ProjectRow
            | Role::ProjectColumn
            | Role::StrLiteral
            | Role::RangeLiteral
            | Role::BoundsLiteral
    )
}

/// The slot of fn role `r`, or `None` when a fn cannot fill it (`trace` is a list).
pub(crate) fn fn_slot<'a>(
    roles: &'a mut Roles,
    sugar: &'a mut Sugar,
    r: Role,
) -> Option<&'a mut Option<FnId>> {
    Some(match r {
        Role::Print => &mut roles.print,
        Role::Write => &mut roles.write,
        Role::Todo => &mut roles.todo,
        Role::Debug => &mut roles.debug,
        Role::DebugAll => &mut roles.debug_all,
        Role::Alphabet => &mut roles.alphabet,
        Role::LawSample => &mut roles.law_sample,
        Role::Fail => &mut roles.fail,
        Role::KeyPrefix => &mut roles.key_prefix,
        Role::KeySuffix => &mut roles.key_suffix,
        Role::SkipPrefix => &mut roles.skip_prefix,
        Role::SkipSuffix => &mut roles.skip_suffix,
        Role::Fields => &mut roles.fields,
        Role::Interpolation => &mut roles.interpolate,
        Role::VariantCheck => &mut roles.variant_check,
        Role::VariantTag => &mut roles.variant_tag,
        Role::TokenInput => &mut roles.token_input,
        Role::Materialize => &mut roles.collect,
        Role::WalkEqual => &mut roles.walk_equal,
        Role::WriteSlice => &mut roles.write_slice,
        Role::RowViews => &mut roles.row_views,
        Role::ColumnViews => &mut roles.column_views,
        Role::ProjectRow => &mut roles.project_row,
        Role::ProjectColumn => &mut roles.project_column,
        Role::StrLiteral => &mut sugar.str_literal,
        Role::RangeLiteral => &mut sugar.range_literal,
        Role::BoundsLiteral => &mut sugar.bounds_literal,
        Role::Option
        | Role::Show
        | Role::Iteration
        | Role::Prelude
        | Role::Recipe
        | Role::Comprehension
        | Role::Entry
        | Role::Trace
        | Role::Positions
        | Role::Order
        | Role::Convert
        | Role::BatchSource
        | Role::ReadsAs
        | Role::Counted
        | Role::RangeBounds
        | Role::Endpoint
        | Role::Tuple
        | Role::List
        | Role::Str
        | Role::Map
        | Role::Array
        | Role::Cuts
        | Role::Pack
        | Role::DeriveFields
        | Role::DeriveParts
        | Role::DeriveNamed
        | Role::MemoTable
        | Role::FromInt
        | Role::Random
        | Role::Uniform
        | Role::Core
        | Role::Interactor
        | Role::Lawful
        | Role::Views
        | Role::Indexed
        | Role::Plain
        | Role::Clone
        | Role::Finite => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fn_role_is_one_a_fn_slot_holds_or_trace() {
        for r in Role::ALL {
            let (mut roles, mut sugar) = (Roles::default(), Sugar::default());
            let slot = fn_slot(&mut roles, &mut sugar, r).is_some();
            assert_eq!(fn_role(r), slot || r == Role::Trace, "{r:?}");
        }
    }
}
