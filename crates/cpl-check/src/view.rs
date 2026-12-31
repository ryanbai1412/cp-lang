//! A lent view read where a lent value of its source's type is (R07.4.17, `Coercion::View`),
//! and a read-only `[K]T` parameter's template (R07.5.11).

use super::call::{ArgValue, CallArg};
use super::formal::Formal;
use super::member::Called;
use super::*;

impl Infer<'_> {
    /// The `@view` fn reading a lent `have` where a lent `want` is read (R07.4.17): `have` views
    /// a value that fits `want`, or coerces to it (`[K]T` of a list, R07.5.11), and meets the
    /// fn's bounds, and `have` itself does not fit. Also the viewed type, read first.
    pub(super) fn view_as(&self, have: &Ty, want: &Ty) -> Option<(FnId, Ty)> {
        let Ty::Struct(h, args, _) = have else {
            return None;
        };
        let f = self.marks.view(*h).filter(|_| !self.b.mode.no_view)?;
        let viewed = &self.shallow(args.first()?);
        let bounds = &self.items.f(f).bounds;
        let meets =
            (bounds.iter().filter(|(g, _)| *g == 0)).all(|(_, b)| self.has_impl(viewed, b.tr));
        let reads = !self.fit(viewed, want).is_err_and(|c| c.is_shape())
            || self.coercion(viewed, &self.shallow(want)).is_some();
        (meets && reads && self.fit(have, want).is_err_and(|c| c.is_shape()))
            .then(|| (f, viewed.clone()))
    }
    /// `e` read through the `@view` fn `f` as the `viewed` value it views, then as `want`.
    pub(super) fn read_view(&mut self, f: FnId, viewed: &Ty, e: TExpr, want: Want) -> TExpr {
        let v = self.coerce_by(f, e, viewed);
        self.coerce(v, want.ty, want.why)
    }
    /// A compared view is the value it views, read (R07.4.17): `a[1..3] == [1, 4]` compares
    /// lists, so the literal takes the source's element type.
    pub(super) fn compared_view(&mut self, e: TExpr) -> TExpr {
        let t = self.shallow_ref(&e.ty);
        let Ty::Struct(_, args, _) = &t else {
            return e;
        };
        let Some(src) = args.first().map(|a| self.shallow(a)) else {
            return e;
        };
        match self.view_as(t, &src) {
            Some((f, viewed)) => self.read_view(f, &viewed, e, Want::new(&src, Why::Checked)),
            None => e,
        }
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

    /// How `have` reads where `want` is wanted, when it does not fit it.
    pub(super) fn reading(&mut self, have: &Ty, want: &Ty) -> Option<Read> {
        if let Some((f, viewed)) = self.view_as(have, want) {
            return Some(Read::View(f, viewed));
        }
        self.array_read(have, want).then_some(Read::Array)
    }

    /// `e` read as `want` the way `read` says.
    pub(super) fn read_through(&mut self, read: Read, e: TExpr, want: &Ty, why: Why) -> TExpr {
        match read {
            Read::View(f, viewed) => self.read_view(f, &viewed, e, Want::new(want, why)),
            Read::Array => {
                let ty = self.zonk(&e.ty);
                self.coerce(TExpr { ty, ..e }, want, why)
            }
        }
    }

    /// The argument `a` to `formal`: a read-only `[K]T` fills its template (R07.5.11).
    pub(super) fn formal_arg(&mut self, a: &CallArg, formal: &Formal<'_>) -> TArg {
        match (&formal.indexed, formal.mutable) {
            (Some((want, array)), false) => {
                self.indexed_arg(a, Want::new(want, formal.why), &formal.ty, *array)
            }
            (None, false) if !formal.owned => self.read_arg(a, &formal.ty, formal.why),
            (Some(_), true) | (None, _) => self.arg(a, &formal.ty, formal.mutable, formal.why),
        }
    }

    /// The written argument `a` to a read-only parameter `want`: by the lending `@coerce` fn
    /// when there is one, so a list read as `[V]V` is lent, not moved (R05.3.1).
    fn read_arg(&mut self, a: &CallArg, want: &Ty, why: super::why::Why) -> TArg {
        match &a.value {
            ArgValue::Written(x) if !matches!(x, next::Expr::Mut(_)) => {
                let v = self.expr_for(x, Some(Want::new(want, why)));
                let v = self.lift_item(v, want);
                let v = self.read_at_open(v, want);
                TArg::Value(self.coerce_read_why(v, want, why))
            }
            ArgValue::Written(_) | ArgValue::Checked(_) | ArgValue::Punned | ArgValue::Missing => {
                self.arg(a, want, false, why)
            }
        }
    }

    /// For each parameter of fn `f`, whether its body reads it as the array itself, so a call
    /// fills its template with `[K]T` (R07.5.11): every one, for a call inside that body.
    pub(super) fn array_params(&self, f: FnId, fd: &decls::FnDecl) -> Vec<bool> {
        if fd.params.iter().all(|p| p.indexed.is_none()) {
            return vec![false; fd.params.len()];
        }
        let reads = (self.b.decl != Some(f))
            .then(|| self.keyed.needs_array(f))
            .flatten();
        (0..fd.params.len())
            .map(|k| reads.as_ref().is_none_or(|r| r.contains(&k)))
            .collect()
    }

    /// The argument `a` to a read-only `[K]T` parameter `want` whose template is `t`: `t` is
    /// `want` when the argument fits or coerces to it, or the callee reads it as the array
    /// (`array`); else the argument's own type, which the bound makes `Indexed<K, T>`, read in
    /// place (R07.5.11).
    pub(super) fn indexed_arg(&mut self, a: &CallArg, w: Want, t: &Ty, array: bool) -> TArg {
        let (want, why) = (w.ty, w.why);
        let written = match &a.value {
            ArgValue::Written(x) => Some(x).filter(|x| !array && !matches!(x, next::Expr::Mut(_))),
            ArgValue::Checked(_) | ArgValue::Punned | ArgValue::Missing => None,
        };
        let Some(x) = written else {
            let v = self.read_arg(a, want, why);
            self.guide(t, want);
            return v;
        };
        let v = self.expr(x, Some(want));
        let v = self.lift_item(v, want);
        let (have, want_s) = (self.shallow(&v.ty), self.shallow(want));
        let own = matches!(have, Ty::Struct(..) | Ty::Param(..))
            && self.fit(&have, &want_s).is_err_and(|c| c.is_shape())
            && self.coercion(&have, &want_s).is_none()
            && self.view_as(&have, &want_s).is_none();
        if own {
            self.guide(t, &have);
            return TArg::Value(v);
        }
        self.guide(t, want);
        TArg::Value(self.coerce_read_why(v, want, why))
    }

    /// The body's own read-only `[K]T` parameter whose template `t` is: its position, its type
    /// parameter and the `[K]T` it is written as.
    fn template_of(&self, t: &Ty) -> Option<(usize, usize, Ty)> {
        let g = self.b.decl?;
        let Ty::Param(i) = self.shallow(t) else {
            return None;
        };
        (self.items.f(g).params.iter().enumerate()).find_map(|(k, p)| {
            (p.ty == Ty::Param(i))
                .then(|| p.indexed.clone())
                .flatten()
                .map(|a| (k, i, a))
        })
    }

    /// The body reads its parameter `k`, of template `i`, as the array itself from here on.
    fn read_as_array(&mut self, k: usize, i: usize, array: Ty) {
        if let Some(g) = self.b.decl {
            self.copies.needs_array.insert((g, k));
        }
        self.b.env.arrays.push((i, array));
    }

    /// Whether `have` is the body's own read-only `[K]T` parameter's template, or has it as an
    /// argument (a slice of it), and reads as `want` with it the array itself: the body then
    /// reads it so everywhere, and its calls give it the array (R07.5.11, `needs_array`).
    pub(super) fn array_read(&mut self, have: &Ty, want: &Ty) -> bool {
        if !matches!(want, Ty::Struct(..)) || !self.fit(have, want).is_err_and(|c| c.is_shape()) {
            return false;
        }
        let have = self.zonk(have);
        let mut parts = vec![have.clone()];
        if let Ty::Struct(_, args, _) = &have {
            parts.extend(args.iter().cloned());
        }
        for part in parts {
            let Some((k, i, array)) = self.template_of(&part) else {
                continue;
            };
            let read = swapped(&have, &Ty::Param(i), &array);
            let reads = !self.fit(&read, want).is_err_and(|c| c.is_shape())
                || self.coercion(&read, want).is_some()
                || self.view_as(&read, want).is_some();
            if reads {
                self.read_as_array(k, i, array);
                return true;
            }
        }
        false
    }

    /// Whether `rt` is the body's own read-only `[K]T` parameter's template, lacking member
    /// `name` the array has (`a.ring`): the body then reads it as the array (R07.5.11).
    fn array_member(&mut self, rt: &Ty, name: &Called) -> bool {
        let Some((k, i, array)) = self.template_of(rt) else {
            return false;
        };
        let has = self.has_member(&array, name);
        if has {
            self.read_as_array(k, i, array);
        }
        has
    }

    /// Whether the body's own `[K]T` template `rt` reads as the array for member `name`: it has
    /// none, or reaches `found` only through a blanket impl it does not meet (R07.5.11).
    pub(super) fn reads_as_array(
        &mut self,
        rt: &Ty,
        found: Option<&decls::Member>,
        name: &Called,
    ) -> bool {
        let misses = found.is_none_or(
            |f| matches!(f, decls::Member::Method(m, ..) if self.template_misses(rt, *m)),
        );
        misses && self.array_member(rt, name)
    }

    /// Whether method `m` reaches the body's own `[K]T` template `rt` only through a blanket
    /// impl whose bounds it does not meet, as `impl<D: Domain> Clone for D` (R07.5.11).
    fn template_misses(&self, rt: &Ty, m: FnId) -> bool {
        let Some(decls::Owner::Impl(i)) = &self.items.f(m).owner else {
            return false;
        };
        let im = self.items.imp(*i);
        let Some((_, t, _)) = self.template_of(rt).filter(|_| im.blanket()) else {
            return false;
        };
        let met = self.bound_traits(t);
        (im.bounds.iter())
            .filter(|(k, _)| im.for_ == Ty::Param(*k))
            .any(|(_, b)| !met.iter().any(|r| r.tr == b.tr))
    }

    /// Whether `t` has a member or an extending fn named `name`.
    fn has_member(&self, t: &Ty, name: &Called) -> bool {
        let sym = self.syms.get(name.text);
        self.member_named(t, name.sym).is_some()
            || sym.is_some_and(|n| self.method_for(n, t).is_some())
    }

    /// The read-only `[K]T` parameters, by position, fn `g`'s body reads as the array itself.
    pub(super) fn array_reads(&self, g: FnId) -> Vec<usize> {
        let mut out: Vec<usize> = (self.copies.needs_array.iter())
            .filter(|(f, _)| *f == g)
            .map(|(_, k)| *k)
            .collect();
        out.sort_unstable();
        out
    }
}

/// How a value reads where a type it does not fit is wanted.
pub(super) enum Read {
    /// Through the `@view` fn, as the value it views (R07.4.17).
    View(FnId, Ty),
    /// With the body's own `[K]T` parameter's template as the array itself (R07.5.11).
    Array,
}

/// `t` with `from` read as `to`, itself or as one of its arguments.
fn swapped(t: &Ty, from: &Ty, to: &Ty) -> Ty {
    let swap = |a: &Ty| if a == from { to.clone() } else { a.clone() };
    match t {
        Ty::Struct(s, args, sets) => Ty::Struct(*s, args.iter().map(swap).collect(), sets.clone()),
        t => swap(t),
    }
}
