//! Calling inherent methods without a receiver through a written type or an alias.
use super::*;

impl Infer<'_> {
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
        let f = self.fnref(m, given, Vec::new(), span);
        let targs = f.targs.clone();
        self.resolve_member(name, Resolution::Method { fn_: m, targs });
        self.call_fn(f, None, args, span, want)
    }
}
