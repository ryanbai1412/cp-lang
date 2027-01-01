//! Type arguments written on an expression: `id::<Int>`, `s.parse<Int>()` (R08.2.5).
use super::call::CallArg;
use super::expr::block;
use super::member::{bare_name, written_types, Called};
use super::*;
use cpl_base::unbuilt::Unbuilt;

impl Infer<'_> {
    pub(super) fn path_axis(
        &mut self,
        path: &next::PathType,
        arity: usize,
        k: usize,
        t: &next::Type,
        out: &mut Vec<TStmt>,
    ) -> Option<Ty> {
        let next::Type::Range(_) = t else { return None };
        let mut segments = path.segments();
        let name = segments.next()?;
        if segments.next().is_some() {
            return None;
        }
        let owner = self.struct_named(self.b.module, name.text())?;
        self.argument_axis(Some(self.shapes.by_arity(owner, arity)), k, t, out)
    }
    /// A range passed as a constructor's domain needs its first position and
    /// count, just like an array axis. Other parameters keep their storage type.
    fn argument_axis(
        &mut self,
        owner: Option<StructId>,
        k: usize,
        t: &next::Type,
        out: &mut Vec<TStmt>,
    ) -> Option<Ty> {
        let next::Type::Range(_) = t else { return None };
        let ctor = self.items.s(owner?).ctor?;
        if !self.facts.domain_params(ctor).contains(&k) {
            return None;
        }
        self.array_axis(t, out)
    }

    pub(super) fn written_argument(
        &mut self,
        owner: Option<StructId>,
        k: usize,
        t: &next::Type,
        out: &mut Vec<TStmt>,
    ) -> Ty {
        self.argument_axis(owner, k, t, out)
            .unwrap_or_else(|| self.body_ty_open(t, &[], out, true))
    }

    /// `f<A>` named as a value: the closure that calls `f` with `A`, as `f` alone is.
    pub(super) fn generic_value(&mut self, g: &next::GenericExpr, span: Span) -> TExpr {
        let targs = &written_types(g);
        let Some((base, n)) = g
            .base()
            .and_then(|b| Some((bare_name(&b)?, b)))
            .map(|(n, b)| (b, n))
        else {
            let said = self.fail(span, Unbuilt::Expression { kind: kind_name(g) });
            return Self::error_said(span, said);
        };
        let n = n.as_str();
        let fd = (self.lookup(n).is_none())
            .then(|| self.fn_named(self.b.module, n))
            .flatten();
        let Some(d) = fd.filter(|d| !self.items.f(*d).generics.is_empty()) else {
            if fd.is_none()
                && self.lookup(n).is_none()
                && self.struct_named(self.b.module, n).is_some()
            {
                // `Pair<V>` named as a value, as `for p in Pair<V>`: the domain of its
                // positions, as a domain's name alone is (R04.2.27).
                let mut pre = Vec::new();
                if let Some(t) = self.struct_at(&base, g.args(), None, span, &mut pre) {
                    if matches!(t, Ty::Error(_)) || self.is_domain(&t) {
                        let v = self.domain_value(t, span);
                        return block(pre, v);
                    }
                }
                let said = self.fail(span, Unbuilt::TypeArgsValue);
                return Self::error_said(span, said);
            }
            // Anything else is what the name alone is: unknown, the error, or a value that
            // takes no type arguments.
            let alone = self.expr(&base, None);
            if self.is_error(&alone.ty) {
                return Self::error_said(span, self.error_of(&alone.ty, span));
            }
            let said = self.fail(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    format!("`{n}` takes no type arguments"),
                ),
            );
            return Self::error_said(span, said);
        };
        let mut pre = Vec::new();
        let given: Vec<Ty> = (targs.iter())
            .map(|t| self.body_ty_open(t, &[], &mut pre, true))
            .collect();
        let given = self.written_targs(d, Vec::new(), &given, span);
        let f = self.fnref(d, given, Vec::new(), span);
        let v = self.fn_item_value(f, span);
        block(pre, v)
    }

    /// `recv.m<A>(args)`: the written arguments are `m`'s own, after its owner's.
    pub(super) fn generic_method(
        &mut self,
        g: &next::GenericExpr,
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let targs = &written_types(g);
        let field = match g.base() {
            Some(next::Expr::Field(f)) => f.base().zip(f.name()),
            _ => None,
        };
        let Some((base, name)) = field else {
            let said = self.fail(span, Unbuilt::Expression { kind: kind_name(g) });
            return TExpr {
                kind: TK::Error,
                ty: Ty::Error(said),
                span,
            };
        };
        let mut pre = Vec::new();
        let given: Vec<Ty> = (targs.iter())
            .map(|t| self.body_ty_open(t, &[], &mut pre, true))
            .collect();
        let name = Called::written(self.syms, name.text(), name.span(), Self::tok(&name));
        let v = self.member(&base, name, Some(args), span, want, &given);
        block(pre, v)
    }

    /// The type arguments of `m` with the written ones after those already fixed (`ts`).
    /// Type arguments written on a member that has no type parameters of its own: a field, a
    /// variant, a domain's member.
    pub(super) fn no_targs(&mut self, name: Called<'_>, written: &[Ty], span: Span) {
        if !written.is_empty() {
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    format!("`{}` takes no type arguments", name.text),
                ),
            );
        }
    }
    pub(super) fn written_targs(
        &mut self,
        m: FnId,
        mut ts: Vec<Ty>,
        written: &[Ty],
        span: Span,
    ) -> Vec<Ty> {
        let fd = self.items.f(m);
        let takes = fd.generics.len().saturating_sub(ts.len());
        if written.len() > takes {
            self.err(
                span,
                decls::wrong_type_arg_count(&fd.name, takes, written.len()),
            );
            return ts;
        }
        ts.extend(written.iter().cloned());
        for e in decls::targ_kinds(&fd.name, &fd.value_params, &ts) {
            self.err(span, e);
        }
        ts
    }
}
