//! A lent view read where a lent value of its source's type is (R07.4.17, `Coercion::View`).

use super::call::{ArgValue, CallArg};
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

    /// The argument `a` to a read-only `[K]T` parameter `want` whose template is `t`: `t` is
    /// `want` when the argument fits it or coerces to it, else the argument's own type, which
    /// the bound makes `Indexed<K, T>`, read in place (R07.5.11).
    pub(super) fn indexed_arg(&mut self, a: &CallArg, want: &Ty, t: &Ty, array: bool) -> TArg {
        let x = match &a.value {
            ArgValue::Written(x) if !array && !matches!(x, next::Expr::Mut(_)) => x,
            _ => {
                let v = self.arg(a, want, false);
                self.unify(t, want);
                return v;
            }
        };
        let v = self.expr(x, Some(want));
        let v = self.lift_item(v, want);
        let (have, want_s) = (self.shallow(&v.ty), self.shallow(want));
        let own = matches!(have, Ty::Struct(..))
            && !self.fits(&have, &want_s)
            && self.coercion(&have, &want_s).is_none()
            && self.view_as(&have, &want_s).is_none();
        if own {
            self.unify(t, &have);
            return TArg::Value(v);
        }
        self.unify(t, want);
        TArg::Value(self.coerce(v, want))
    }

    /// Whether `have` is a type of the body's own read-only `[K]T` parameter, or has it as an
    /// argument (a slice of it), that reads as `want` with the parameter as the array itself:
    /// the body then reads it so everywhere, and its calls give it the array (R07.5.11,
    /// `needs_array`).
    pub(super) fn array_read(&mut self, have: &Ty, want: &Ty) -> bool {
        let Some(g) = self.b.decl.filter(|_| self.inst.is_none()) else {
            return false;
        };
        if !matches!(want, Ty::Struct(..)) || self.fits(have, want) {
            return false;
        }
        let have = &self.zonk(have);
        let fd = self.items.f(g);
        for (k, p) in fd.params.iter().enumerate() {
            let (Ty::Param(i), Some(array)) = (&p.ty, &p.indexed) else {
                continue;
            };
            let swap = |t: &Ty| if t == &p.ty { array.clone() } else { t.clone() };
            let read = match have {
                Ty::Param(j) if j == i => array.clone(),
                Ty::Struct(s, args, sets) if args.contains(&p.ty) => {
                    Ty::Struct(*s, args.iter().map(swap).collect(), sets.clone())
                }
                _ => continue,
            };
            let reads = self.fits(&read, want)
                || self.coercion(&read, want).is_some()
                || self.view_as(&read, want).is_some();
            if reads {
                self.needs_array.insert((g, k));
                self.b.arrays.push((*i, array.clone()));
                return true;
            }
        }
        false
    }

    /// The read-only `[K]T` parameters, by position, fn `g`'s body reads as the array itself.
    pub(super) fn array_reads(&self, g: FnId) -> Vec<usize> {
        let mut out: Vec<usize> =
            (self.needs_array.iter()).filter(|(f, _)| *f == g).map(|(_, k)| *k).collect();
        out.sort_unstable();
        out
    }
}
