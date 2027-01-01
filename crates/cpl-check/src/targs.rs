//! Type arguments written on an expression: `id::<Int>`, `s.parse<Int>()` (R08.2.5).
use super::call::CallArg;
use super::expr::block;
use super::lambda::{LamBody, LamParam};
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

    /// Inside its own declaration and derived impls a constructor builds the fields directly.
    pub(super) fn visible_ctor(&self, d: StructId) -> Option<FnId> {
        self.items
            .s(d)
            .ctor
            .filter(|_| !match self.b.decl.and_then(|f| self.items.f(f).owner) {
                Some(decls::Owner::Struct(o)) => o == d,
                Some(decls::Owner::Impl(i)) => {
                    let im = self.items.imp(i);
                    im.derived && matches!(im.for_, Ty::Struct(o, ..) if o == d)
                }
                None | Some(decls::Owner::Trait(_)) => false,
            })
    }

    /// A bare name of overloaded fns as a value (R06.1.6): the one form whose count of
    /// positional parameters the wanted fn type takes, else an error naming the forms. `None`
    /// for a name of one form.
    pub(super) fn overloaded_value(
        &mut self,
        n: &str,
        want: Option<&Ty>,
        span: Span,
    ) -> Option<TExpr> {
        let first = self.fn_named(self.b.module, n)?;
        if self.facts.overloads(first).is_empty() {
            return None;
        }
        Some(match self.value_form(first, n, want, span) {
            Ok(d) => {
                let f = self.fnref(d, Vec::new(), Vec::new(), span);
                self.fn_item_value(f, span)
            }
            Err(said) => Self::error_said(span, said),
        })
    }

    /// Both named functions and constructors use the expected arity (R06.1.6).
    fn value_form(
        &mut self,
        first: FnId,
        n: &str,
        want: Option<&Ty>,
        span: Span,
    ) -> Result<FnId, Cause> {
        let rest = self.facts.overloads(first);
        if rest.is_empty() {
            return Ok(first);
        }
        let forms: Vec<FnId> = std::iter::once(first).chain(rest.iter().copied()).collect();
        let arity = want.and_then(|w| {
            let Ty::Fn(ps, ..) = self.shallow(w) else {
                return None;
            };
            Some(ps.len())
        });
        let fits: Vec<FnId> = (forms.iter().copied())
            .filter(|&f| {
                let fd = self.items.f(f);
                let own = usize::from(fd.self_ty.is_some() && fd.self_mode != SelfMode::None);
                decls::required_labels(self.items, f).is_empty()
                    && (arity.and_then(|k| k.checked_sub(own)))
                        .is_some_and(|k| decls::takes_positional(fd, k))
            })
            .collect();
        if let [f] = fits[..] {
            return Ok(f);
        }
        let shown: Vec<String> = (forms.iter())
            .map(|&f| {
                let ps: Vec<&str> = (self.items.f(f).params.iter())
                    .map(|p| p.name.as_str())
                    .collect();
                format!("`{n}({})`", ps.join(", "))
            })
            .collect();
        let text = format!("`{n}` names {} fns: {}", forms.len(), shown.join(", "));
        let help = format!("say which by the fn type it goes to: `let f: (Int, Int) -> Int = {n}`");
        let msg = Msg::verdict(cpl_diag::codes::AMBIGUOUS_METHOD, text);
        Err(self.fail_help(span, msg, Some(help)))
    }

    /// A constructor named with its type arguments (R08.2.5). Use the same
    /// field types and bound checks as a direct construction.
    fn constructor_value(
        &mut self,
        n: &str,
        ty: Ty,
        want: Option<&Ty>,
        span: Span,
    ) -> Option<TExpr> {
        let Ty::Struct(d, tys, sets) = &ty else {
            return None;
        };
        if let Some(new) = self.visible_ctor(*d) {
            let new = match self.value_form(new, n, want, span) {
                Ok(new) => new,
                Err(said) => return Some(Self::error_said(span, said)),
            };
            let f = self.fnref(new, tys.clone(), Vec::new(), span);
            return Some(self.fn_item_value(f, span));
        }
        let (d, fields) = self.field_tys(&ty)?;
        let params = fields
            .into_iter()
            .map(|ty| LamParam {
                pat: None,
                ty: Some(ty),
                mutable: false,
            })
            .collect();
        let build = |cx: &mut Infer, values: Vec<TExpr>, _: &Ty| {
            let args: Vec<_> = values
                .into_iter()
                .map(|v| CallArg::held(None, v, span))
                .collect();
            cx.construct(d, tys.clone(), sets.clone(), &args, span, None)
        };
        Some(self.lambda(
            params,
            Some(Want::bare(&ty)),
            LamBody::Built(Box::new(build)),
            None,
            span,
        ))
    }

    /// `f<A>` named as a value: the closure that calls `f` with `A`, as `f` alone is.
    pub(super) fn generic_value(
        &mut self,
        g: &next::GenericExpr,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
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
                    if let Some(v) = self.constructor_value(n, t, want, span) {
                        return block(pre, v);
                    }
                }
                let said = self.fail(span, Unbuilt::TypeArgsValue);
                return Self::error_said(span, said);
            }
            // Anything else is what the name alone is: unknown, the error, or a value that
            // takes no type arguments.
            let alone = self.expr(&base, None);
            if let Some(v) = self.nested_arguments(n, &alone, targs, span) {
                return v;
            }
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

    fn nested_arguments(
        &mut self,
        name: &str,
        v: &TExpr,
        written: &[next::Type],
        span: Span,
    ) -> Option<TExpr> {
        let TK::Itself(id) = v.kind else { return None };
        let (outer, names) = self.sticky.lambdas[&id].generic.as_ref()?;
        let Ty::Clo(c) = &v.ty else { return None };
        let CloRef::Lambda(_, args, _) = &**c else {
            return None;
        };
        if written.len() > names.len() {
            let said = self.fail(
                span,
                decls::wrong_type_arg_count(name, names.len(), written.len()),
            );
            return Some(Self::error_said(span, said));
        }
        let mut pre = Vec::new();
        for (t, hole) in written.iter().zip(&args[*outer..]) {
            let given = self.body_ty_open(t, &[], &mut pre, true);
            self.unify_said(span, &given, hole);
        }
        Some(block(pre, v.clone()))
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
