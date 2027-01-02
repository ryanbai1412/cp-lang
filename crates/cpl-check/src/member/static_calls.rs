//! Calling inherent and trait methods without a receiver through a written type or an alias.
use super::*;

impl Infer<'_> {
    /// `T.MIN` where no bound of `T` gives `MIN` but a trait does: a body is checked against its
    /// bounds alone (R08.2.2), so the error names the bound to write.
    pub(super) fn unbound_static(
        &mut self,
        i: usize,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> TExpr {
        let t = self.show(&Ty::Param(i));
        let mut givers: Vec<&str> = (name
            .sym
            .map_or_else(Vec::new, |s| self.methods.traits_declaring(s))
            .into_iter())
        .map(|tr| self.items.t(tr))
        .filter(|tr| !tr.alias)
        .filter(|tr| {
            (member_of(&tr.methods, name))
                .is_some_and(|m| self.items.f(m).self_mode == SelfMode::None)
        })
        .map(|tr| tr.name.as_str())
        .collect();
        givers.sort_unstable();
        givers.dedup();
        let shown = givers
            .iter()
            .map(|g| format!("`{t}: {g}`"))
            .collect::<Vec<_>>();
        let m = &name.text;
        let has = match self.bound_traits(i).is_empty() {
            true => "has none",
            false => "has no bound that does",
        };
        let help = match shown.is_empty() {
            true => format!(
                "no trait gives a `fn {m}` without `self`: declare one and bound `{t}` by it"
            ),
            false => format!("write {}", shown.join(" or ")),
        };
        let mut msg = Msg::verdict(
            cpl_diag::codes::MISSING_IMPL,
            format!("`{t}.{m}` needs a bound on `{t}` that gives `{m}`, and `{t}` {has} (R08.2.2)"),
        );
        msg.fixes
            .extend(self.domain_member_fix(&Ty::Param(i), name, call, true));
        let said = self.fail_help(span, msg, Some(help));
        Self::error_said(span, said)
    }

    /// `Int.zero`, or `F.zero` in a default where `F` names the call's type: a self-less fn of a
    /// trait the named type implements. None for a name that is a value, a struct or no type.
    pub(super) fn named_type_static(
        &mut self,
        base: &next::Expr,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<TExpr> {
        let (t, id) = self.static_target(&bare_name(base)?)?;
        let alias = id.map(|id| (Self::first_tok(base), id));
        let out = self.struct_static(t, name, call, span);
        self.through_alias(alias, out)
    }

    pub(super) fn static_candidate(
        &self,
        ty: &Ty,
        tr: TraitId,
        name: Called<'_>,
        call: Option<&[CallArg]>,
    ) -> Option<(decls::TraitRef, FnId)> {
        let m = member_of(&self.items.t(tr).methods, name)?;
        let fd = self.items.f(m);
        (fd.self_mode == SelfMode::None).then_some(())?;
        let args = self.impls().trait_args(ty, tr)?;
        let bound = decls::TraitRef { tr, args };
        if !takes(fd, call) {
            let (concrete, _) = self.constructor_with_defaults(ty, &bound, m, name)?;
            takes(self.items.f(concrete), call).then_some(())?;
        }
        Some((bound, m))
    }

    /// A concrete implementation can extend a nullary constructor with
    /// optional arguments. Its defaults belong to the implementation, even
    /// when the caller omits every argument (R06.4.3).
    pub(super) fn constructor_with_defaults(
        &self,
        ty: &Ty,
        tr: &decls::TraitRef,
        method: FnId,
        name: Called<'_>,
    ) -> Option<(FnId, Vec<Ty>)> {
        let base = self.items.f(method);
        if !base.params.is_empty() || base.ret != Ty::Param(0) || matches!(ty, Ty::Param(_)) {
            return None;
        }
        let impls = self.impls();
        let chosen = impls.choose(ty, tr)?;
        let m = member_of(&impls.imp(chosen.imp).methods, name)?;
        let decls::Body::Synth(cpl_items::SynthBody::WithDefaults(written)) = self.items.f(m).body
        else {
            return None;
        };
        Some((written, chosen.binds))
    }

    /// A struct's static method precedes trait methods, whether the name
    /// is an alias, a product domain or a member type such as K.subsets.
    pub(crate) fn struct_static(
        &mut self,
        t: Ty,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<TExpr> {
        if let Ty::Struct(d, given, _) = &t {
            let own = member_of(&self.items.s(*d).methods, name)
                .filter(|&m| self.items.f(m).self_mode == SelfMode::None);
            let get = own.is_some_and(|m| self.items.f(m).getter);
            if let (Some(m), Some(args)) = (own, call.or(get.then_some(&[][..]))) {
                return Some(self.call_static_method(m, given.clone(), name, args, span, None));
            }
        }
        self.type_static(t, name, call, span)
    }

    pub(super) fn hidden_static(&mut self, m: FnId, name: Called<'_>, span: Span) -> Option<TExpr> {
        let (msg, help) =
            decls::hidden_method(self.items, self.names, m, name.text, self.b.module)?;
        let said = self.fail_help(span, msg, Some(help));
        Some(Self::error_said(span, said))
    }

    pub(super) fn call_static_method(
        &mut self,
        m: FnId,
        given: Vec<Ty>,
        name: Called<'_>,
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let m = match self.overload_for(m, args, None, false, span, name.id) {
            Ok(m) => m,
            Err(said) => return Self::error_said(span, said),
        };
        if let Some(error) = self.hidden_static(m, name, span) {
            return error;
        }
        let f = self.fnref(m, given, Vec::new(), span);
        let targs = f.targs.clone();
        self.resolve_member(name, Resolution::Method { fn_: m, targs });
        self.call_fn(f, None, args, span, want)
    }
}
