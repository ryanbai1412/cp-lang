//! Lent views and the lending conversions at read-only parameters.

use super::call::{ArgValue, CallArg};
use super::formal::Formal;
use super::index::unparen;
use super::*;

fn same_place(a: &TExpr, b: &TExpr) -> bool {
    let pair = (&a.kind, &b.kind);
    if let (TK::Field(a, i), TK::Field(b, j)) = pair {
        return i == j && same_place(a, b);
    }
    if let (TK::Unwrapped(a), TK::Unwrapped(b)) = pair {
        return same_place(a, b);
    }
    matches!(pair, (TK::Var(x), TK::Var(y)) if x == y)
}

/// Only literal bounds and a shared cut prove separation. Calls and
/// other expressions may evaluate differently even when spelled alike.
fn apart(cx: &Infer<'_>, a: &CallArg, b: &CallArg) -> bool {
    fn range(arg: &CallArg) -> Option<next::RangeExpr> {
        let (next::Expr::Index(ix), _, 0) = super::pair::lent_index(arg)? else {
            return None;
        };
        let mut indices = ix.indices();
        let next::Expr::Range(r) = unparen(indices.next()?) else {
            return None;
        };
        indices.next().is_none().then_some(r)
    }
    fn before(cx: &Infer<'_>, a: &next::RangeExpr, b: &next::RangeExpr) -> bool {
        let Some((end, start)) = a.hi().zip(b.lo()) else {
            return false;
        };
        match (unparen(end), unparen(start)) {
            (next::Expr::Name(x), next::Expr::Name(y)) => {
                !a.is_inclusive()
                    && x.ident().zip(y.ident()).is_some_and(|(x, y)| {
                        x.text() == y.text()
                            && cx.lookup(x.text()).is_some_and(|(v, _)| cx.row(v).fixed)
                    })
            }
            (x, y) => decls::literal_int(&x)
                .zip(decls::literal_int(&y))
                .is_some_and(|(x, y)| x < y || (x == y && !a.is_inclusive())),
        }
    }
    range(a)
        .zip(range(b))
        .is_some_and(|(a, b)| before(cx, &a, &b) || before(cx, &b, &a))
}
impl Infer<'_> {
    /// A freshly cut view lends its source for the duration of a mutable call.
    /// The slice descriptor itself is temporary, so check the source's binding.
    pub(super) fn view_source<'a>(&self, view: &'a TExpr) -> Option<&'a TExpr> {
        let Ty::Struct(s, ..) = self.shallow_ref(&view.ty) else {
            return None;
        };
        let TK::Call {
            f,
            recv: Some(recv),
            ..
        } = &view.kind
        else {
            return None;
        };
        let TArg::Value(src) = recv.as_ref() else {
            return None;
        };
        if !self.items.index_view(*s) || !self.marks.index_fns(&src.ty).contains(&f.decl) {
            return None;
        }
        if super::cell::named_place(src) {
            Some(src)
        } else {
            self.view_source(src)
        }
    }

    /// R05.8.2. Before argument reordering, the source place and the written
    /// bounds are both available. Lowering will give each slice its own local.
    pub(super) fn check_view_args(&mut self, args: &[CallArg], typed: &[Option<TArg>], span: Span) {
        for (i, arg) in typed.iter().enumerate() {
            let Some(arg) = arg else { continue };
            let (TArg::Mut(expr) | TArg::Value(expr)) = arg;
            let Some(source) = self.view_source(expr) else {
                continue;
            };
            for (j, other) in typed.iter().enumerate() {
                let Some(other) = other else { continue };
                if i == j || matches!((arg, other), (TArg::Value(_), TArg::Value(_))) {
                    continue;
                }
                let (TArg::Mut(other) | TArg::Value(other)) = other;
                let second = self.view_source(other);
                if !same_place(source, second.unwrap_or(other)) {
                    continue;
                }
                if second.is_some() && apart(self, &args[i], &args[j]) {
                    continue;
                }
                self.err(span, Msg::verdict(cpl_diag::codes::LENT_TWICE,
                    "a mutable slice overlaps another argument or their ranges cannot be proved apart"));
                return;
            }
        }
    }

    /// A view may expose its source's window, never a whole table.
    pub(super) fn view_as(&self, have: &Ty, want: &Ty) -> Option<(FnId, Ty)> {
        let Ty::Struct(h, args, _) = have else {
            return None;
        };
        if matches!(self.shallow_ref(want), Ty::Struct(s, ..) if Some(*s) == self.array_id()) {
            return None;
        }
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

    pub(super) fn formal_arg(&mut self, a: &CallArg, formal: &Formal<'_>) -> TArg {
        if formal.mutable || formal.owned {
            self.arg(a, &formal.ty, formal.mutable, formal.why)
        } else {
            self.read_arg(a, &formal.ty, formal.why)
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
}
