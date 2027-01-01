//! The driver's answers to the layers' input traits, read from the declarations.
use cpl_base::ids::SourceId;
use cpl_base::sym::Sym;
use cpl_ir::ir::{Func, FuncKey};
use cpl_ir::ops::Intrinsic;
use cpl_items::decls::{
    borrowed_default, Choice, ConstInts, FnDecl, Impls, Owner, Rows, SelfMode, TraitRef,
};
use cpl_items::views::Signatures;
use cpl_items::views::{ImplChoice, Items, Names};
use cpl_link::{Chosen, ImplHead};
use cpl_ty::roles::Role;
use cpl_ty::ty::{DomId, FnId, ImplIdx, StructId, TraitId, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// Ownership's view of the declarations.
pub(crate) struct OwnView<'a>(pub &'a dyn Signatures);

impl cpl_ir::order::Keys for OwnView<'_> {
    fn fn_place(&self, f: FnId) -> usize {
        self.0.fn_place(f)
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.0.struct_place(s)
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.0.trait_place(t)
    }
}

impl OwnView<'_> {
    /// Whether a bound on `tr` makes a type plain: `Plain` or `Positions`, or a trait over one
    /// (`D: Ordered`, R05.2.4).
    fn plain_trait(&self, tr: cpl_ty::ty::TraitId) -> bool {
        let plain = [Role::Plain, Role::Positions].map(|r| self.0.role_trait(r));
        let (mut todo, mut seen) = (vec![tr], BTreeSet::new());
        while let Some(t) = todo.pop() {
            if plain.contains(&Some(t)) {
                return true;
            }
            if seen.insert(t) {
                todo.extend(self.0.t(t).supers.iter().map(|s| s.tr));
            }
        }
        false
    }
    /// The type parameters `t` passes where a struct's parameter is bounded plain.
    fn domain_params(&self, t: &Ty, plain: &dyn Fn(&TraitRef) -> bool, out: &mut BTreeSet<usize>) {
        let Ty::Struct(s, args, _) = t else {
            return;
        };
        let bounds = &self.0.s(*s).bounds;
        for (j, a) in args.iter().enumerate() {
            // A domain argument's parameters are domains, a product's `(V, V)` included.
            match bounds.iter().any(|(k, b)| *k == j && plain(b)) {
                true => params_in(a, out),
                false => self.domain_params(a, plain, out),
            }
        }
    }
}

/// The type parameters `t` names, through the structs and tuples it builds.
fn params_in(t: &Ty, out: &mut BTreeSet<usize>) {
    if let Ty::Param(i) = t {
        out.insert(*i);
    } else if let Ty::Struct(_, args, _) = t {
        args.iter().for_each(|a| params_in(a, out));
    }
}

/// Each parameter's declared type of fn `fd`, receiver first.
fn param_tys(fd: &FnDecl) -> Vec<Ty> {
    let recv = (fd.self_mode != SelfMode::None).then_some(fd.self_ty.as_ref());
    (recv.flatten().into_iter())
        .chain(fd.params.iter().map(|p| &p.ty))
        .cloned()
        .collect()
}

impl cpl_own::Cx for OwnView<'_> {
    fn param_tys(&self, f: FnId) -> Vec<Ty> {
        param_tys(self.0.f(f))
    }
    fn cell_params(&self, f: FnId, k: usize) -> BTreeSet<usize> {
        use cpl_ty::ty::params_in;
        let fd = self.0.f(f);
        let bounds = fd
            .bounds
            .iter()
            .chain(&fd.implied)
            .filter(|(i, _)| *i == k)
            .map(|(_, bound)| bound.clone())
            .collect();
        let mut out = BTreeSet::new();
        // A supertrait may declare the lender. Substitute its arguments
        // back into the enclosing function's parameter numbering.
        for bound in cpl_items::solve::with_supers(self.0, &Ty::Param(k), bounds) {
            let mut slots = BTreeSet::new();
            for (_, &id) in self.0.t(bound.tr).methods.in_name_order() {
                let method = self.0.f(id);
                if let (SelfMode::Mut, Some((true, item))) = (method.self_mode, &method.region) {
                    params_in(item, &mut slots);
                }
            }
            // Slot zero is Self. Parameters after the trait arguments
            // belong to the method and have no binding here.
            for (i, arg) in bound.args.iter().enumerate() {
                if slots.contains(&(i + 1)) {
                    params_in(arg, &mut out);
                }
            }
        }
        out
    }
    fn copy_params(&self, f: FnId) -> BTreeSet<usize> {
        let is_plain = |b: &TraitRef| self.plain_trait(b.tr);
        let fd = self.0.f(f);
        let mut out: BTreeSet<usize> = (fd.bounds.iter().chain(&fd.implied))
            .filter(|(_, b)| is_plain(b))
            .map(|(i, _)| *i)
            .collect();
        // A parameter a written type puts where a struct needs a domain (`[V]Int` is
        // `Array<V, Int>`, whose `D: Domain`) is a domain too; so is one the owner bounds.
        let mut tys: Vec<&Ty> = fd.params.iter().map(|p| &p.ty).collect();
        tys.extend(fd.self_ty.as_ref());
        if let Some(Owner::Struct(s)) = fd.owner {
            let sd = self.0.s(s);
            out.extend(
                sd.bounds
                    .iter()
                    .filter(|(_, b)| is_plain(b))
                    .map(|(i, _)| *i),
            );
            tys.extend(sd.fields.iter().map(|(_, t)| t));
        }
        for t in tys {
            self.domain_params(t, &is_plain, &mut out);
        }
        out
    }
    fn domains_in(&self, t: &Ty, out: &mut BTreeSet<usize>) {
        self.domain_params(t, &|b: &TraitRef| self.plain_trait(b.tr), out);
    }
    fn lends(&self, f: FnId) -> BTreeSet<usize> {
        cpl_items::lends::lends(self.0, f)
    }
    fn modes(&self, f: FnId) -> Vec<cpl_ir::ir::Mode> {
        use cpl_ir::ir::Mode;
        let fd = self.0.f(f);
        let recv = match fd.self_mode {
            SelfMode::None => None,
            SelfMode::Value if fd.self_owned => Some(Mode::Own),
            SelfMode::Value => Some(Mode::Read),
            SelfMode::Mut => Some(Mode::Mut),
        };
        let param = |p: &cpl_items::decls::Param| match (p.owned, p.mutable) {
            (true, _) => Mode::Own,
            (false, true) => Mode::Mut,
            (false, false) => Mode::Read,
        };
        recv.into_iter()
            .chain(fd.params.iter().map(param))
            .collect()
    }
    fn trait_modes(&self, tr: TraitId, m: Sym) -> Vec<cpl_ir::ir::Mode> {
        let f = self.0.t(tr).methods.get(&m).copied();
        f.map(|f| cpl_own::Cx::modes(self, f)).unwrap_or_default()
    }
    fn trait_method(&self, tr: TraitId, m: Sym) -> Option<FnId> {
        self.0.t(tr).methods.get(&m).copied()
    }
    fn declares_lends(&self, f: FnId) -> bool {
        self.0.f(f).lends.is_some()
    }
    fn steers(&self, f: FnId) -> bool {
        cpl_items::views::Items::steers(self.0, f)
    }
    fn index_view(&self, s: StructId) -> bool {
        self.0.index_view(s)
    }
    fn indexed(&self, ty: &Ty) -> bool {
        let Some(tr) = self.0.role_trait(Role::Indexed) else {
            return false;
        };
        Impls::of(self.0)
            .choose(ty.unlent(), &TraitRef { tr, args: vec![] })
            .is_some()
    }
    fn reads_key(&self, f: FnId) -> bool {
        let tr = match self.0.f(f).owner {
            Some(Owner::Trait(tr)) => tr,
            Some(Owner::Impl(i)) => self.0.imp(i).trait_.tr,
            Some(Owner::Struct(_)) | None => return false,
        };
        (self.0.sym("[]")).is_some_and(|op| self.0.operator_traits(op).contains(&tr))
    }
    fn has_receiver(&self, f: FnId) -> bool {
        self.0.f(f).self_mode != SelfMode::None
    }
    fn method_of(&self, f: FnId) -> Option<StructId> {
        match self.0.f(f).owner {
            Some(Owner::Struct(s)) => Some(s),
            _ => None,
        }
    }
    fn variadic(&self, f: FnId) -> Option<usize> {
        let fd = self.0.f(f);
        let recv = (fd.self_mode != SelfMode::None) as usize;
        fd.params.iter().position(|p| p.variadic).map(|i| i + recv)
    }
    fn bodiless(&self, f: FnId) -> bool {
        self.0.f(f).bodiless()
    }
    fn generator(&self, f: FnId) -> bool {
        matches!(self.0.f(f).region, Some((false, _)))
    }
    fn list_literal(&self) -> Option<TraitId> {
        self.0.literal_trait(self.0.sym("[]")?)
    }
    fn impl_shape(&self, tr: TraitId, ty: &Ty, args: &[Ty]) -> Option<cpl_own::ImplShape<'_>> {
        let impls = Impls::of(self.0);
        let choice = impls.choose(
            ty,
            &TraitRef {
                tr,
                args: args.to_vec(),
            },
        )?;
        let head = impls.imp(choice.imp);
        Some(cpl_own::ImplShape {
            receiver: &head.for_,
            args: &head.trait_.args,
            binds: choice.binds,
        })
    }
    fn fields(&self, s: StructId) -> &[(Sym, Ty)] {
        &self.0.s(s).fields
    }
    fn struct_arity(&self, s: StructId) -> usize {
        self.0.s(s).generics.len()
    }
    fn payloads(&self, s: StructId) -> Vec<StructId> {
        self.0.s(s).variants.iter().map(|(_, p)| *p).collect()
    }
    fn cached(&self, s: StructId) -> &[bool] {
        &self.0.s(s).cached
    }
    fn text(&self, s: Sym) -> &str {
        self.0.text(s)
    }
    fn role_struct(&self, r: Role) -> Option<StructId> {
        self.0.role_struct(r)
    }
    fn role_fn(&self, r: Role) -> Option<FnId> {
        self.0.role_fn(r)
    }
}

/// The program's lowered fns, which link reads by key.
#[derive(PartialEq)]
pub(crate) struct Given(pub BTreeMap<FuncKey, Func<Ty>>);

impl Given {
    pub(crate) fn of(fs: &[Func<Ty>]) -> Self {
        Given(fs.iter().map(|f| (f.key.clone(), f.clone())).collect())
    }
}

impl cpl_link::Generics for Given {
    fn generic(&self, key: &FuncKey) -> Option<&Func<Ty>> {
        self.0.get(key)
    }
}

/// Link's view of the declarations, with the one impl choice over them and the rows of the
/// domains link reaches.
pub(crate) struct LinkView<'a> {
    d: &'a dyn Items,
    names: &'a dyn Names,
    choice: Choice<'a>,
    rows: &'a Rows,
}

impl<'a> LinkView<'a> {
    /// Over `consts`, the values of the constant type arguments written by name, when link
    /// chooses impls: an impl written for `Mod<P>` is the one `Mod<7>` takes.
    pub(crate) fn new(
        d: &'a dyn Items,
        names: &'a dyn Names,
        rows: &'a Rows,
        consts: Option<&'a dyn ConstInts>,
    ) -> Self {
        let impls = Impls {
            items: d,
            rows: Some(rows),
            memo: None,
            log: cpl_base::log::Log::OFF,
            consts,
        };
        LinkView {
            d,
            names,
            choice: Choice::new(impls),
            rows,
        }
    }
}

impl cpl_ir::order::Keys for LinkView<'_> {
    fn fn_place(&self, f: FnId) -> usize {
        self.d.fn_place(f)
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.d.struct_place(s)
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.d.trait_place(t)
    }
}

impl cpl_link::LinkInputs for LinkView<'_> {
    fn fn_name(&self, f: FnId) -> &str {
        &self.d.f(f).name
    }
    fn shown(&self, ts: &[Ty]) -> String {
        let names = crate::show::ItemPaths(self.d);
        let ts: Vec<String> = ts
            .iter()
            .map(|t| cpl_ty::show::ty_text(t, &names))
            .collect();
        format!("[{}]", ts.join(", "))
    }
    fn fn_span(&self, f: FnId) -> SourceId {
        self.d.f(f).span.clone()
    }
    fn trait_of(&self, f: FnId) -> Option<TraitId> {
        match self.d.f(f).owner {
            Some(Owner::Trait(t)) => Some(t),
            _ => None,
        }
    }
    fn n_generics(&self, f: FnId) -> usize {
        self.d.f(f).generics.len()
    }
    fn first_param(&self, f: FnId) -> Option<&Ty> {
        self.d.f(f).params.first().map(|p| &p.ty)
    }
    fn param_tys(&self, f: FnId) -> Vec<Ty> {
        param_tys(self.d.f(f))
    }
    fn bounds(&self, f: FnId) -> Vec<(usize, TraitId, Vec<Ty>)> {
        let bounds = self.d.f(f).bounds.iter();
        bounds.map(|(i, b)| (*i, b.tr, b.args.clone())).collect()
    }
    fn has_uses(&self, f: FnId) -> bool {
        !self.d.f(f).uses.is_empty()
    }
    fn intrinsic(&self, f: FnId) -> Option<Intrinsic> {
        self.d.f(f).intrinsic
    }
    fn self_ty(&self, f: FnId) -> Option<&Ty> {
        self.d.f(f).self_ty.as_ref()
    }
    fn bodiless(&self, f: FnId) -> bool {
        self.d.f(f).bodiless()
    }
    fn n_sets(&self, f: FnId) -> usize {
        self.d.f(f).n_sets
    }
    fn n_ret_sets(&self, f: FnId) -> usize {
        self.d.f(f).n_ret_sets
    }
    fn ret(&self, f: FnId) -> &Ty {
        &self.d.f(f).ret
    }
    fn of_program(&self, f: FnId) -> bool {
        self.names.of_program(self.d.f(f).module)
    }
    fn struct_arity(&self, s: StructId) -> usize {
        self.d.s(s).generics.len()
    }
    fn payloads(&self, s: StructId) -> Vec<StructId> {
        self.d.s(s).variants.iter().map(|(_, p)| *p).collect()
    }
    fn record_field(&self, s: StructId, name: Sym) -> Option<usize> {
        let sd = self.d.s(s);
        let fields = sd.record.then_some(&sd.fields)?;
        fields.iter().position(|(n, _)| *n == name)
    }
    fn trait_method(&self, tr: TraitId, name: Sym) -> Option<FnId> {
        self.d.t(tr).methods.get(&name).copied()
    }
    fn method_slot(&self, tr: TraitId, f: FnId) -> Option<(Sym, usize)> {
        let td = self.d.t(tr);
        td.methods
            .iter()
            .find_map(|(&name, &m)| (m == f).then_some((name, td.defaults.len())))
    }
    fn row_trait(&self, tr: TraitId) -> bool {
        self.d.t(tr).row
    }
    fn row_update(&self, s: StructId, tr: TraitId, method: Sym) -> Option<(usize, usize)> {
        let f = *self.d.t(tr).methods.get(&method)?;
        let field = &self.d.f(f).params.first()?.name;
        let sd = self.d.s(s);
        let fields = sd.record.then_some(&sd.fields)?;
        let i = fields.iter().position(|(n, _)| self.text(*n) == field)?;
        Some((i, fields.len()))
    }
    fn n_inputs(&self, tr: TraitId, n: usize) -> usize {
        n.saturating_sub(self.d.t(tr).assoc.len())
    }
    fn text(&self, s: Sym) -> &str {
        self.d.text(s)
    }
    fn item_fn(&self, item: &cpl_base::ids::ItemId, k: usize) -> Option<FnId> {
        self.d.fns_of(item).get(k).copied()
    }
    fn add_dom(&self, i: &DomId) {
        self.rows.extend(self.d.dom_rows(i));
    }
    fn impl_for(&self, tr: TraitId, args: &[Ty], t: &Ty) -> Option<Chosen> {
        let c = self.choice.impl_for(tr, args, t)?;
        Some(Chosen {
            imp: c.imp,
            binds: c.binds,
        })
    }
    fn impl_head(&self, imp: ImplIdx) -> ImplHead<'_> {
        let im = self.choice.impls.imp(imp);
        ImplHead {
            n_generics: im.generics.len(),
            for_: &im.for_,
            trait_args: &im.trait_.args,
        }
    }
    fn impl_method(&self, imp: ImplIdx, name: Sym) -> Option<(FnId, bool)> {
        let im = self.choice.impls.imp(imp);
        let m = im.methods.get(&name).copied()?;
        Some((m, borrowed_default(self.d, im, m)))
    }
    fn row_holds(&self, t: &Ty, tr: TraitId, args: &[Ty]) -> bool {
        let r = TraitRef {
            tr,
            args: args.to_vec(),
        };
        self.choice.impls.row_holds(t, &r)
    }
}
