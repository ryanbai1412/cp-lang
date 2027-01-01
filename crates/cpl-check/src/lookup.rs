//! Which member or extension fn a `recv.name` means: a member of the name first, passed over
//! for one the call's arguments fit (R06.1.6), then a free fn whose `self` the receiver fits
//! (R08.1.4).
use super::call::CallArg;
use super::resolved::Called;
use super::*;
use cpl_base::ids::NodeId;
use cpl_ty::ty::Cause;

impl<'a> Infer<'a> {
    /// The impls of `r` that fit `t`, of the most specific rank: one written for the type
    /// beats a blanket one (R08.1.2). `Int` has `Into<Char>` and `Into<U64>`: the trait's
    /// arguments, where known, choose among them.
    pub(super) fn fitting(&self, t: &Ty, r: &TraitRef) -> Vec<(ImplIdx, Vec<Ty>)> {
        let r = TraitRef {
            tr: r.tr,
            args: r.args.iter().map(|a| self.zonk(a)).collect(),
        };
        self.impls().best(t, &r)
    }
    /// A range wildcard fits an open input during candidate search, but cannot
    /// decide its type. Wait for the argument before taking this impl's
    /// associated types over a blanket impl's (R08.4.5).
    pub(super) fn waits_for_range(&self, k: ImplIdx, r: &TraitRef) -> bool {
        let candidate = &self.impls().imp(k).trait_;
        self.items.t(r.tr).range_inputs(candidate).any(|i| {
            r.args
                .get(i)
                .is_some_and(|arg| matches!(self.shallow_ref(arg), Ty::Var(_)))
        })
    }
    /// `rt`'s member named `name`; none when nothing anywhere declares that name.
    pub(super) fn member_named(&self, rt: &Ty, name: Option<Sym>) -> Option<decls::Member> {
        self.impls().lookup_member(rt, name?)
    }
    /// The library method `name` whose `self` can be `recv` ([`decls::method_for`]), each
    /// constant argument read by its value.
    pub(super) fn method_for(&self, name: Sym, recv: &Ty) -> Option<FnId> {
        decls::method_for(self.items, self.methods, Some(self.values), name, recv)
    }
    /// Whether `recv` can be `f`'s `self` ([`decls::self_fits`]), constants read by value.
    pub(super) fn self_fits(&self, f: FnId, recv: &Ty) -> bool {
        decls::self_fits(self.items, Some(self.values), f, recv)
    }
    /// The member `name` a call with `call`'s arguments takes: a method whose count of
    /// positional parameters the call does not fit is passed over for one that fits (R06.1.6).
    pub(super) fn member_called(
        &self,
        rt: &Ty,
        name: Option<Sym>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<decls::Member> {
        let name = name?;
        self.impls()
            .lookup_member_by(rt, name, |fd| fits_call(fd, call))
            .or_else(|| self.index_pair(rt, name, call, self.writes_place(span)))
    }

    /// Explicit calls of the index operator use the same place pair as
    /// brackets (R05.6.5). An unrelated trait remains an ambiguity.
    pub(super) fn index_pair(
        &self,
        rt: &Ty,
        name: Sym,
        call: Option<&[CallArg]>,
        write: bool,
    ) -> Option<decls::Member> {
        let op = self.syms.get("[]")?;
        let read = *self.rows.operator_traits(op).first()?;
        if self.rows.operator_method(read)?.0 != name {
            return None;
        }
        let choices = self
            .impls()
            .impl_choices(rt, name, None, |f| fits_call(f, call));
        let [a, b] = choices.as_slice() else {
            return None;
        };
        let (get, lend) = if a.0.tr == read { (a, b) } else { (b, a) };
        let decls::Member::Method(m, ..) = &lend.1 else {
            return None;
        };
        if get.0.tr != read
            || !self.items.t(lend.0.tr).supers.iter().any(|s| s.tr == read)
            || !matches!(self.items.f(*m).region, Some((true, _)))
        {
            return None;
        }
        Some(if write { lend } else { get }.1.clone())
    }
    /// Whether `recv.name(..)` with `call`'s arguments means extension `e` when no member of the
    /// name fits the call: a member is found first (R08.1.4), so `e` is passed over for it unless
    /// `e` fits the call (R06.1.6). An unfinished `seg.fold(` means `RangeFold.fold`, as
    /// `seg.fold(..r)` does, not `Seq.fold`.
    pub(super) fn extends(
        &self,
        rt: &Ty,
        name: Option<Sym>,
        e: &decls::Named,
        call: Option<&[CallArg]>,
    ) -> bool {
        let decls::Named::Fn(f) = *e else {
            return true;
        };
        // A struct that reads as another type takes the member of that type over an extension
        // refusing it as `self` (R06.4.12).
        if self.reads_by_coerce(rt) && self.self_refuses(f, rt) {
            return false;
        }
        let mut forms = std::iter::once(f).chain(self.facts.overloads(f).iter().copied());
        self.member_named(rt, name).is_none() || forms.any(|f| fits_call(self.items.f(f), call))
    }
    /// The free fn `name` whose `self` the receiver type `rt` fits, so `x.name(..)` calls it as
    /// a method when `rt` has no member `name` (R08.1.4): the module's own `name`,
    /// then any whose `self` `rt` fits, then one a `@coerce` fn
    /// converts `rt` to.
    /// A tuple's `p.first` is no extension: it is C++'s name for a part (`pair_part`).
    pub(super) fn extension(&self, rt: &Ty, name: Called<'_>) -> Option<decls::Named> {
        if self.pair_part(rt, None, name).is_some() {
            return None;
        }
        // A local getter has a receiver name even when a plain call of the
        // same spelling resolves to a different function (R06.4.2).
        if let Some((decls::Named::Fn(f), _)) =
            name.sym.and_then(|n| self.names.export(self.b.module, n))
        {
            if self.items.f(f).getter && self.self_fits(f, rt) {
                return Some(decls::Named::Fn(f));
            }
        }
        // A free fn with no `self` in view does not hide the method a module declares.
        // Nor does one whose generic `self` bound `rt` has no impl of: the prelude's
        // `step` over a sequence does not hide the grid's `step` on a cell.
        let local = self.named(self.b.module, name.text);
        let library = || name.sym.and_then(|n| self.method_for(n, rt));
        let fallback = match local {
            Some(decls::Named::Fn(first)) => {
                let mut forms =
                    std::iter::once(first).chain(self.facts.overloads(first).iter().copied());
                if forms.any(|f| !self.self_refuses(f, rt) && self.self_fits(f, rt)) {
                    return local;
                }
                // A local specialization leaves the library's other receivers in scope.
                // Keep the local declaration for coercion and diagnostics if none fit.
                (!self.self_refuses(first, rt)).then_some(first)
            }
            Some(_) => return local,
            None => None,
        };
        library()
            .or(fallback)
            .or_else(|| self.coerced_receiver(rt, name))
            .map(decls::Named::Fn)
    }
    /// The overload of `first`'s name the labels `args` give pick, or else E0310 (R06.1.6), with
    /// every fn of the name as what the callee written at `at` names.
    pub(super) fn overload_for(
        &mut self,
        first: FnId,
        args: &[CallArg],
        receiver: Option<&Ty>,
        by_name: bool,
        span: Span,
        at: Option<NodeId>,
    ) -> Result<FnId, Cause> {
        let given: Vec<&str> = (args.iter()).filter_map(|a| a.label.as_deref()).collect();
        let positional = args.iter().filter(|a| a.label.is_none()).count();
        let call = (positional, by_name);
        let found = decls::choose_overload(
            self.items,
            self.facts,
            first,
            &given,
            call,
            self.log,
            |forms| {
                if let Some(rt) = receiver {
                    return self.best_receiver(forms, rt, args);
                }
                if by_name {
                    let arg = args.first()?;
                    return self.probe(|cx| {
                        let value = cx.arg_expr(arg, None);
                        let ty = cx.recv_ty(&value.ty);
                        cx.best_receiver(forms, &ty, &args[1..])
                    });
                }
                forms.first().copied()
            },
        );
        let Some(found) = found else {
            let msg = self.no_form_takes(first, args, &given, call, span);
            let said = self.fail(span, msg);
            self.resolve_candidates(at, first);
            return Err(said);
        };
        Ok(found)
    }
    /// Pick the extension whose receiver is more specific than every other
    /// fitting receiver, after labels and arity have narrowed the call.
    fn best_receiver(&mut self, forms: &[FnId], rt: &Ty, args: &[CallArg]) -> Option<FnId> {
        let mut candidates: Vec<_> = forms
            .iter()
            .copied()
            .filter(|&f| self.self_fits(f, rt) && !self.self_refuses(f, rt))
            .collect();
        if let [arg] = args {
            let callback = |f: FnId| matches!(self.items.f(f).params.as_slice(), [p] if matches!(p.ty, Ty::Fn(..)));
            if candidates.iter().any(|&f| callback(f)) && candidates.iter().any(|&f| !callback(f)) {
                let is_fn = matches!(arg.written(), Some(next::Expr::Lambda(_)))
                    || self.probe(|cx| {
                        let value = cx.arg_expr(arg, None);
                        matches!(cx.shallow(&value.ty), Ty::Clo(_) | Ty::Fn(..))
                    });
                candidates.retain(|&f| callback(f) == is_fn);
            }
        }
        candidates.iter().copied().find(|&a| {
            candidates
                .iter()
                .all(|&b| a == b || decls::more_specific_receiver(self.items.f(a), self.items.f(b)))
        })
    }
    /// Whether `f` cannot take `rt` as `self`: it has none, or its `self` is a generic bounded
    /// by a trait the known type `rt` has no impl of.
    pub(super) fn self_refuses(&self, f: FnId, rt: &Ty) -> bool {
        let fd = self.items.f(f);
        match fd.self_ty {
            None => true,
            Some(Ty::Param(i)) if !matches!(rt, Ty::Var(_) | Ty::Error(_) | Ty::Param(_)) => {
                (fd.bounds.iter()).any(|(g, r)| *g == i && !self.impls().has_impl(rt, r.tr))
            }
            Some(_) => false,
        }
    }
    /// A free fn whose `self` a `@coerce` fn converts `rt` to, taking `self` by value: a list
    /// is a `[D]T` receiver as it is a `[D]T` argument (R04.8.10, R04b.1.7). A `mut self`
    /// would write to the converted copy, so it is never found this way.
    fn coerced_receiver(&self, rt: &Ty, name: Called<'_>) -> Option<FnId> {
        let n = name.sym?;
        (self.methods.methods_named(n).iter().copied()).find(|&f| {
            let fd = self.items.f(f);
            fd.self_mode == decls::SelfMode::Value
                && (fd.self_ty.as_ref()).is_some_and(|st| self.coercion(rt, st).is_some())
        })
    }
}

/// Whether a call with `call`'s arguments fits `fd`'s parameters by count and label (R06.1.6);
/// any fn fits a member read with no call.
fn fits_call(fd: &decls::FnDecl, call: Option<&[CallArg]>) -> bool {
    let Some(args) = call else {
        return true;
    };
    let given: Vec<&str> = args.iter().filter_map(|a| a.label.as_deref()).collect();
    let n = args.iter().filter(|a| a.label.is_none()).count();
    decls::takes_call(fd, n, &given)
}
