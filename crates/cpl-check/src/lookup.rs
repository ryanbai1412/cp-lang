//! Which member or extension fn a `recv.name` means: a member of the name first, passed over
//! for one the call's arguments fit (R06.1.6), then a free fn whose `self` the receiver fits
//! (R08.1.4).
use super::call::CallArg;
use super::resolved::Called;
use super::*;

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
    ) -> Option<decls::Member> {
        self.impls()
            .lookup_member_by(rt, name?, |fd| fits_call(fd, call))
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
    /// a method when `rt` has no member `name` (R08.1.4): one whose `self` is shaped like `rt`,
    /// then the module's own `name`, then any whose `self` `rt` fits, then one a `@coerce` fn
    /// converts `rt` to.
    /// A tuple's `p.first` is no extension: it is C++'s name for a part (`pair_part`).
    pub(super) fn extension(&self, rt: &Ty, name: Called<'_>) -> Option<decls::Named> {
        if self.pair_part(rt, None, name).is_some() {
            return None;
        }
        (name.sym)
            .and_then(|n| decls::shaped_member(self.items, self.methods, Some(self.values), rt, n))
            .map(decls::Named::Fn)
            .or_else(|| {
                // A free fn with no `self` in view does not hide the method a module declares.
                // Nor does one whose generic `self` bound `rt` has no impl of: the prelude's
                // `step` over a sequence does not hide the grid's `step` on a cell.
                (self.named(self.b.module, name.text))
                    .filter(|n| !matches!(n, decls::Named::Fn(f) if self.self_refuses(*f, rt)))
            })
            .or_else(|| {
                (name.sym)
                    .and_then(|n| self.method_for(n, rt))
                    .map(decls::Named::Fn)
            })
            .or_else(|| self.coerced_receiver(rt, name).map(decls::Named::Fn))
    }
    /// Whether `f` cannot take `rt` as `self`: it has none, or its `self` is a generic bounded
    /// by a trait the known type `rt` has no impl of.
    fn self_refuses(&self, f: FnId, rt: &Ty) -> bool {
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
