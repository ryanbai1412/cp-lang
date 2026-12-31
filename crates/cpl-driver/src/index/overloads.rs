//! What signature help shows besides a call's own resolution: its overloads and other builds.
use super::*;

impl Keys<'_> {
    /// A hole offers the group's first declaration, not necessarily the one
    /// chosen by `xs.sort()` (the first form requires `cmp:`).
    pub(super) fn call_empty(&self, to: &Resolution) -> Option<bool> {
        use cpl_items::views::FnFacts;
        let &(Resolution::Fn { fn_, .. } | Resolution::Method { fn_, .. }) = to else {
            return None;
        };
        if self.d.f(fn_).getter {
            return None;
        }
        let accepts =
            |f| decls::takes_positional(self.d.f(f), 0) && self.d.required_labels(f).is_empty();
        Some(accepts(fn_) || self.d.overloads(fn_).iter().copied().any(accepts))
    }

    /// What signature help shows besides `to`'s own: the other overloads of the fn it resolves
    /// to, or the candidates after the first; a struct's other ways to build one, its `new`s
    /// beside its conversion, and an alias's, the struct it names with its `new`s; `None` off
    /// one.
    pub(super) fn overloads(&self, to: &Resolution) -> Option<Arc<[Arc<Shown>]>> {
        let d = self.d;
        let built = |s: ty::StructId| d.s(s).ctor.map(|c| self.overload_group(c));
        let others: Vec<Arc<Shown>> = match to {
            Resolution::Fn { fn_, .. } => {
                let group = self.overload_group(*fn_);
                let owner = match d.f(*fn_).owner {
                    Some(decls::Owner::Struct(s)) => Some(s),
                    Some(decls::Owner::Impl(_)) | Some(decls::Owner::Trait(_)) | None => None,
                };
                // `T(x)` converts `x` when a `new` of `T` takes nothing (R07.8.1).
                let converts = |news: &[ty::FnId]| news.iter().any(|&f| d.f(f).params.is_empty());
                let of = owner.filter(|&s| {
                    built(s).is_some_and(|news| news.contains(fn_) && converts(&news))
                });
                let rest = group.into_iter().filter(|f| f != fn_);
                (rest.map(|f| self.shows.fn_(f, &[], None)))
                    .chain(of.and_then(|s| self.shows.struct_(s)))
                    .collect()
            }
            Resolution::Type(TypeRef::Struct(s)) => {
                (built(*s)?.into_iter().map(|f| self.shows.fn_(f, &[], None))).collect()
            }
            // `Z(x)` for `type Z = Mod<p>` builds the struct `Z` names (R02.6.2).
            Resolution::Type(TypeRef::Alias(a)) => {
                let s = kinds::alias_struct(d, &d.aliases[*a], d.aliases.len())?;
                let news = built(s).into_iter().flatten();
                (self.shows.struct_(s).into_iter())
                    .chain(news.map(|f| self.shows.fn_(f, &[], None)))
                    .collect()
            }
            Resolution::Candidates(fns) => fns
                .iter()
                .skip(1)
                .map(|f| self.shows.fn_(*f, &[], None))
                .collect(),
            Resolution::Binds(_)
            | Resolution::Context(_)
            | Resolution::CtxField { .. }
            | Resolution::BindsDomain { .. }
            | Resolution::BindsType { .. }
            | Resolution::Var(_)
            | Resolution::Method { .. }
            | Resolution::Const(_)
            | Resolution::Field { .. }
            | Resolution::Variant { .. }
            | Resolution::Param { .. }
            | Resolution::Type(_)
            | Resolution::TypeValue { .. }
            | Resolution::PerField(_)
            | Resolution::Error { .. } => return None,
        };
        (!others.is_empty()).then(|| others.into())
    }

    /// Every fn of `f`'s overload group, `f` included, in declared order.
    fn overload_group(&self, f: ty::FnId) -> Vec<ty::FnId> {
        let groups = &self.d.overloads;
        let first = match groups.contains_key(&f) {
            true => Some(f),
            false => groups
                .iter()
                .find(|(_, rest)| rest.contains(&f))
                .map(|(k, _)| *k),
        };
        match first {
            Some(first) => std::iter::once(first)
                .chain(groups[&first].iter().copied())
                .collect(),
            None => vec![f],
        }
    }
}
