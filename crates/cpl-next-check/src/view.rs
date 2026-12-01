//! A lent view read where a lent value of its source's type is (R07.4.17, `Coercion::View`).

use super::*;

impl Infer<'_> {
    /// The `@view` fn reading a lent `have` where a lent `want` is read (R07.4.17): `have` views
    /// a value that fits `want` and meets the fn's bounds, and `have` itself does not fit.
    pub(super) fn view_as(&self, have: &Ty, want: &Ty) -> Option<FnId> {
        let Ty::Struct(h, args, _) = have else {
            return None;
        };
        let f = self.marks.view(*h).filter(|_| !self.b.no_view)?;
        let viewed = args.first()?;
        let bounds = &self.items.f(f).bounds;
        let meets =
            (bounds.iter().filter(|(g, _)| *g == 0)).all(|(_, b)| self.has_impl(viewed, b.tr));
        (meets && self.fits(viewed, want) && !self.fits(have, want)).then_some(f)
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
