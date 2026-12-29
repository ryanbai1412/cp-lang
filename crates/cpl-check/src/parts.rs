//! `let (a, b): (T, U) = read()`: a call read part by part, so a later part's type may name an
//! earlier part (R10.2.3).

use super::call::CallArg;
use super::*;

impl Infer<'_> {
    /// Binds each of `ps` to its own call of `init` when `init` is a call read part by part and
    /// the let writes one type per part; false, binding nothing, otherwise. Every part calls the
    /// one written call, so only the first records its names, the callee's included.
    pub(super) fn let_read_parts(
        &mut self,
        ps: Vec<next::Pattern>,
        l: &next::LetStmt,
        init: &next::Expr,
        (mutable, at): (bool, Span),
        out: &mut Vec<TStmt>,
    ) -> bool {
        let Some((n, name_at, targ, args)) = self.per_part_call(init) else {
            return false;
        };
        let written = match (l.ty(), targ) {
            (Some(next::Type::Tuple(ts)), None) | (None, Some(next::Type::Tuple(ts))) => Some(ts),
            (Some(_) | None, _) => None,
        };
        let tys: Vec<next::Type> = written
            .map(|ts| ts.elems().into_iter().map(|(_, t)| t).collect())
            .unwrap_or_default();
        if tys.is_empty() || tys.len() != ps.len() {
            return false;
        }
        let span = self.at(init);
        for (k, (p, t)) in ps.iter().zip(tys).enumerate() {
            let t = self.body_ty(&t, out);
            let args: Vec<CallArg> = args.iter().map(CallArg::of).collect();
            let read = |s: &mut Self, callee| s.call_named(callee, &[], &args, span, Some(&t));
            let v = if k == 0 {
                read(self, CalleeName::written(&n, name_at))
            } else {
                self.unrecorded(|s| read(s, CalleeName::unwritten(&n)))
            };
            // The callee returns its one type parameter, which the call was given as `t`.
            let v = self.coerce(v, &t, Why::Checked);
            self.let_pattern_at(p, mutable, v, at, out);
        }
        true
    }
    /// `f(..)` or `f<T>(..)` for a fn whose parameters all have defaults and that gives its one
    /// type parameter, as `read(base: 1)`: its name and where it is written, the type argument
    /// if written, and the arguments. Bound to a tuple pattern with a tuple type it is called once per part, with
    /// the same arguments, so a later part's type may name an earlier part (R10.2.3).
    fn per_part_call(
        &self,
        e: &next::Expr,
    ) -> Option<(
        String,
        cpl_base::ids::NodeId,
        Option<next::Type>,
        Vec<next::Arg>,
    )> {
        let next::Expr::Call(c) = e else {
            return None;
        };
        let (base, targ) = match c.callee()? {
            next::Expr::Generic(g) => {
                let ts = super::member::written_types(&g);
                let [t] = &ts[..] else {
                    return None;
                };
                (g.base()?, Some(t.clone()))
            }
            callee => (callee, None),
        };
        let n = super::member::bare_name(&base)?;
        let f = self
            .fn_named(self.b.module, &n)
            .filter(|_| self.declared(&n))?;
        let fd = self.items.f(f);
        let shape = fd.params.iter().all(|p| p.default.is_some()) && fd.generics.len() == 1;
        let args = c.args().map(|a| a.args().collect()).unwrap_or_default();
        (shape && fd.ret == Ty::Param(0)).then_some((n, Self::first_tok(&base), targ, args))
    }
}
