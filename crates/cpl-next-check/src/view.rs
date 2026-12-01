//! A lent view read where a lent value of its source's type is (R07.4.17, `Coercion::View`).

use super::*;

impl Infer<'_> {
    /// The `@view` fn reading a lent `have` where a lent `want` is read (R07.4.17): `have` views
    /// a value that fits `want`, or coerces to it (`[K]T` of a list, R07.5.11), and meets the
    /// fn's bounds, and `have` itself does not fit. Also the viewed type, read first.
    pub(super) fn view_as(&self, have: &Ty, want: &Ty) -> Option<(FnId, Ty)> {
        let Ty::Struct(h, args, _) = have else {
            return None;
        };
        let f = self.marks.view(*h).filter(|_| !self.b.no_view)?;
        let viewed = &self.shallow(args.first()?);
        let bounds = &self.items.f(f).bounds;
        let meets =
            (bounds.iter().filter(|(g, _)| *g == 0)).all(|(_, b)| self.has_impl(viewed, b.tr));
        let reads = self.fits(viewed, want) || self.coercion(viewed, &self.shallow(want)).is_some();
        (meets && reads && !self.fits(have, want)).then(|| (f, viewed.clone()))
    }
    /// `e` read through the `@view` fn `f` as the `viewed` value it views, then as `want`.
    pub(super) fn read_view(&mut self, f: FnId, viewed: &Ty, e: TExpr, want: &Ty) -> TExpr {
        let v = self.coerce_by(f, e, viewed);
        self.coerce(v, want)
    }
    /// Whether `t` is written `List<T>` or `Str`: a container its holder may grow (R07.4.17).
    pub(super) fn grows(&self, t: &Ty) -> bool {
        let Ty::Struct(s, ..) = t else {
            return false;
        };
        [Role::List, Role::Str]
            .iter()
            .any(|r| self.role_structs.role_struct(*r) == Some(*s))
    }
}
