//! Which impl a type has of a trait, and which member a receiver reaches through one.
use super::*;
use crate::views::{Chosen, ImplChoice, Items, Methods};
use std::cell::RefCell;

/// Which impl a type takes when several fit: one for its written type (0) before one for
/// every record with some fields (1), before any other blanket one (2) (R08.1.2, R08.4.5).
pub fn impl_rank(items: &dyn Items, im: &ImplDecl) -> u8 {
    rank_of(items, &im.for_, &im.bounds)
}
/// `impl_rank` of an impl for `for_` with `bounds`.
pub fn rank_of(items: &dyn Items, for_: &Ty, bounds: &[(usize, TraitRef)]) -> u8 {
    let Ty::Param(i) = *for_ else { return 0 };
    match (bounds.iter()).any(|(k, b)| *k == i && items.t(b.tr).row) {
        true => 1,
        false => 2,
    }
}
/// Which of struct `s`'s fields is named `name`.
fn field(items: &dyn Items, s: StructId, name: Sym) -> Option<usize> {
    (items.s(s).fields.iter()).position(|(f, _)| *f == name)
}

/// An impl's place in one lookup: decls' impl `i`, or row `i` of the layer checking a body. It
/// keys one answer, never a stored table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImplIdx {
    Decl(ImplId),
    Row(usize),
}

impl Decls {
    /// `r` with each parameter it leaves out given its default, for `self_ty` as `Self` (R08.1.1).
    pub fn with_defaults(&self, r: TraitRef, self_ty: &Ty) -> TraitRef {
        with_defaults(self, r, self_ty)
    }
    /// Whether an impl this module sees may give `tr` at `t`: its head fits `t` and its own
    /// bounds may hold there, looked through four impls deep before it is taken to (R08.1.2).
    pub(super) fn may_hold(&self, tr: TraitId, t: &Ty) -> bool {
        self.may_hold_in(tr, t, 4)
    }
    fn may_hold_in(&self, tr: TraitId, t: &Ty, depth: usize) -> bool {
        let td = &self.traits[tr];
        depth == 0
            || matches!(t, Ty::Param(_) | Ty::Var(_) | Ty::Error)
            || td.alias
            || td.row
            || td.derived
            || (self.field_trait(tr)
                && matches!(t, Ty::Struct(s, ..)
                    if td.methods.keys().all(|&n| self.field(*s, self.text(n)).is_some())))
            || (self.impls.iter()).any(|im| {
                im.trait_.tr == tr
                    && self.live(im)
                    && self.gives(&im.for_, &im.bounds, t, depth - 1)
            })
    }
    /// Whether an impl for `head` with `bounds` may give its trait at `t`.
    pub(super) fn gives(
        &self,
        head: &Ty,
        bounds: &[(usize, TraitRef)],
        t: &Ty,
        depth: usize,
    ) -> bool {
        let mut sub = HashMap::new();
        bind(head, t, &mut sub)
            && (bounds.iter())
                .all(|(k, r)| sub.get(k).is_none_or(|u| self.may_hold_in(r.tr, u, depth)))
    }
    /// Where impl `im` and one of `tref` for `head` with `bounds` and rank `rank` meet, each
    /// bound of either as the trait it asks there: `None` when they never meet.
    pub(super) fn meets(
        &self,
        im: &ImplDecl,
        rank: u8,
        tref: &TraitRef,
        head: &Ty,
        bounds: &[(usize, TraitRef)],
    ) -> Option<Vec<(TraitId, Ty)>> {
        if im.trait_.tr != tref.tr || self.impl_rank(im) != rank {
            return None;
        }
        let tr = &self.traits[tref.tr];
        met_bounds(
            (&im.for_, tr.inputs(&im.trait_.args), &im.bounds),
            (head, tr.inputs(&tref.args), bounds),
        )
    }
    /// The bounds of `bs` no impl this module sees may give: two impls that meet with one of
    /// them left are apart (R08.1.2).
    pub(super) fn never_held(&self, bs: Vec<(TraitId, Ty)>) -> Vec<(TraitId, Ty)> {
        (bs.into_iter())
            .filter(|(tr, t)| !self.may_hold(*tr, t))
            .collect()
    }
    /// A trait made only of bodiless `@get` members, met by fields of those names (R12.11.3).
    pub(super) fn field_trait(&self, tr: TraitId) -> bool {
        let t = &self.traits[tr];
        let bodiless = |m: &FnId| self.f(*m).getter && self.f(*m).bodiless();
        !t.alias && !t.methods.is_empty() && t.methods.values().all(bodiless)
    }
    /// The impls every domain has, `Domain` and `Ordered`, for domain `dom` declared at `at`:
    /// they write no members, so each member is the trait's default (R04.2, R04.2.31).
    pub fn domain_rows(
        &self,
        dom: cpl_next_ir::ty::DomId,
        at: SourceId,
        module: ModId,
    ) -> Vec<ImplDecl> {
        domain_rows(self, self, dom, at, module)
    }
    /// Whether a lookup finds an impl of the `random` role written for `head`, which a derived
    /// row of it for `head` would clash with (R08.1.6).
    fn random_written(&self, head: &Ty) -> bool {
        let ks = (self.roles.random).and_then(|r| self.impls_by_trait.get(&r));
        (ks.into_iter().flatten())
            .any(|&k| self.impls[k].for_ == *head && self.live(&self.impls[k]))
    }
    /// Where domain `k`'s rows are declared: its item, in its module.
    pub(crate) fn dom_home(&self, k: &cpl_next_ir::ty::DomId) -> (SourceId, ModId) {
        let module = (self.module_names.iter())
            .position(|m| **m == *k.item.module)
            .map_or(self.program, ModId);
        (k.item.at(Span::default()), module)
    }
    fn push_rows(&mut self, rows: Vec<ImplDecl>) {
        for im in rows {
            if Some(im.trait_.tr) == self.roles.random && self.random_written(&im.for_) {
                continue;
            }
            self.push_impl(im);
        }
    }
    /// The rows of each domain decls declared since the last call (`domain_rows`).
    pub(super) fn add_domain_rows(&mut self) {
        let random = [Role::Random, Role::Uniform]
            .iter()
            .all(|r| crate::views::RoleRows::role_trait(self, *r).is_some());
        // The `Uniform` and `Random` rows of domains made where the random roles were not seen.
        if random && self.dom_random.len() < self.dom_rows_made {
            let had: std::collections::HashSet<_> = self.dom_random.iter().cloned().collect();
            for at in 0..self.dom_rows_made {
                let k = self.dom_keys[at].clone();
                if had.contains(&k) {
                    continue;
                }
                let (at, module) = self.dom_home(&k);
                let rows = random_rows(self, self, Ty::Dom(k.clone()), &at, module);
                self.push_rows(rows);
                self.dom_random.push(k);
            }
        }
        for at in self.dom_rows_made..self.dom_keys.len() {
            let k = self.dom_keys[at].clone();
            let (at, module) = self.dom_home(&k);
            let rows = self.domain_rows(k.clone(), at, module);
            self.push_rows(rows);
            if random {
                self.dom_random.push(k);
            }
        }
        self.dom_rows_made = self.dom_keys.len();
        // An enum without payloads is a domain through its derived `Domain` impl (R02.7), so it
        // draws as a declared domain does.
        let ks = (self.roles.domain).and_then(|tr| self.impls_by_trait.get(&tr));
        let enums: Vec<(StructId, SourceId, ModId)> = (ks.into_iter().flatten())
            .filter_map(|&k| match &self.impls[k].for_ {
                Ty::Struct(s, args, _)
                    if args.is_empty() && !self.structs[s].variants.is_empty() =>
                {
                    Some((*s, self.impls[k].at.clone(), self.impls[k].module))
                }
                _ => None,
            })
            .collect();
        for (s, at, module) in enums {
            if self.enum_rows.contains(&s) {
                continue;
            }
            let rows = random_rows(
                self,
                self,
                Ty::Struct(s, Vec::new(), Vec::new()),
                &at,
                module,
            );
            if rows.is_empty() {
                continue;
            }
            self.enum_rows.push(s);
            self.push_rows(rows);
        }
    }
    /// Fills `impls_ranked` from the impls a lookup may find now, each domain's rows with them.
    pub fn rank_impls(&mut self) {
        self.add_domain_rows();
        let rank = |ks: &[ImplId]| {
            let mut ks: Vec<ImplId> = (ks.iter().copied())
                .filter(|&k| self.live(&self.impls[k]))
                .collect();
            ks.sort_by_key(|&k| self.impl_rank(&self.impls[k]));
            ks
        };
        let by_trait = (self.impls_by_trait.iter())
            .map(|(tr, ks)| (*tr, rank(ks)))
            .collect();
        self.impls_ranked = Some(by_trait);
    }
    /// The library method `name` whose `self` can be `recv` ([`method_for`]).
    pub fn method_for(&self, name: &str, recv: &Ty) -> Option<FnId> {
        method_for(self, self, self.sym(name)?, recv)
    }
    /// [`shaped_member`], by text.
    pub fn shaped_member(&self, recv: &Ty, name: &str) -> Option<FnId> {
        shaped_member(self, self, recv, self.sym(name)?)
    }
    pub fn self_fits(&self, f: FnId, recv: &Ty) -> bool {
        self_fits(self, f, recv)
    }
}

/// The one impl lookup (R08.1.2): decls' impls, then the rows the layer checking a body adds,
/// the `Domain` and `Ordered` impls of each domain it declares.
#[derive(Clone, Copy)]
pub struct Impls<'a> {
    pub items: &'a dyn Items,
    pub rows: Option<&'a Rows>,
    /// The answers of the one impl search a caller keeps, when it keeps them.
    pub memo: Option<&'a ImplMemo>,
}

/// The impl rows the layer checking or linking bodies adds, each domain's as it is first
/// seen. Rows are only ever added, and a row once added stays where it is, so a lookup can lend
/// out the rows it found while later bodies add more.
#[derive(Default)]
pub struct Rows {
    len: std::cell::Cell<usize>,
    head: std::cell::OnceCell<Box<RowGroup>>,
}

/// One domain's rows, added together, and the groups added after it.
struct RowGroup {
    rows: Box<[ImplDecl]>,
    next: std::cell::OnceCell<Box<RowGroup>>,
}

impl Rows {
    pub fn len(&self) -> usize {
        self.len.get()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Adds `rows` after every row added before.
    pub fn extend(&self, rows: Vec<ImplDecl>) {
        if rows.is_empty() {
            return;
        }
        self.len.set(self.len() + rows.len());
        let mut at = &self.head;
        while let Some(g) = at.get() {
            at = &g.next;
        }
        let _ = at.set(Box::new(RowGroup {
            rows: rows.into_boxed_slice(),
            next: Default::default(),
        }));
    }
    pub fn iter(&self) -> impl Iterator<Item = &ImplDecl> + Clone {
        std::iter::successors(self.head.get(), |g| g.next.get()).flat_map(|g| g.rows.iter())
    }
    /// The group holding row `j`, and `j`'s place in it: the last group where `j` is past them all.
    fn group_of(&self, mut j: usize) -> (&[ImplDecl], usize) {
        let mut last: &[ImplDecl] = &[];
        for g in std::iter::successors(self.head.get(), |g| g.next.get()) {
            if j < g.rows.len() {
                return (&g.rows, j);
            }
            j -= g.rows.len();
            last = &g.rows;
        }
        (last, j)
    }
}

impl std::ops::Index<usize> for Rows {
    type Output = ImplDecl;
    fn index(&self, j: usize) -> &ImplDecl {
        let (rows, at) = self.group_of(j);
        &rows[at]
    }
}

impl FromIterator<ImplDecl> for Rows {
    fn from_iter<I: IntoIterator<Item = ImplDecl>>(rows: I) -> Rows {
        let out = Rows::default();
        out.extend(rows.into_iter().collect());
        out
    }
}

/// The one impl search's answers (`best_in`), each kept by the trait reference and the type it
/// was asked at. An answer reads only decls' impls and the rows, and rows are only ever added,
/// so the count of rows it saw is in its key; a variable is opaque to the search, so a type not
/// known yet keys an answer too. A body's check keeps one: never a table shared between bodies.
#[derive(Default)]
pub struct ImplMemo(RefCell<HashMap<BestKey, Choices>>);

/// The impls that apply, each with its parameters' types.
type Choices = Vec<(ImplIdx, Vec<Ty>)>;

/// The trait reference and type asked, the cap, whether blanket impls apply by their bounds or
/// by their heads, and the count of rows.
type BestKey = (TraitRef, Ty, usize, bool, usize);

impl<'a> Impls<'a> {
    /// Decls' impls alone.
    pub fn of(items: &'a dyn Items) -> Impls<'a> {
        Impls {
            items,
            rows: None,
            memo: None,
        }
    }
    /// The impls of `tr` a lookup may find, decls' in order and then the rows.
    pub fn trait_impls(
        &self,
        tr: TraitId,
    ) -> impl Iterator<Item = (ImplIdx, &'a ImplDecl)> + Clone {
        let items = self.items;
        let rows = (self.rows.into_iter().flat_map(Rows::iter).enumerate())
            .filter(move |(_, im)| im.trait_.tr == tr)
            .map(|(j, im)| (ImplIdx::Row(j), im));
        (items.impls_by_trait(tr).iter())
            .filter(move |&&k| items.live(k))
            .map(move |&k| (ImplIdx::Decl(k), items.imp(k)))
            .chain(rows)
    }
    /// Impl `k`: decls' by index, then the rows.
    pub fn imp(&self, k: ImplIdx) -> &'a ImplDecl {
        match k {
            ImplIdx::Decl(i) => self.items.imp(i),
            ImplIdx::Row(j) => match self.rows {
                Some(rows) => &rows[j],
                None => &[][j],
            },
        }
    }
    pub fn lookup_member(&self, recv: &Ty, name: Sym) -> Option<Member> {
        self.lookup_member_by(recv, name, |_| true)
    }
    /// [`Self::lookup_member`], passing over a method `pick` refuses: a call of two positional
    /// arguments skips the inherent `take()` for a `take(self, k)` (R06.1.6).
    pub fn lookup_member_by(
        &self,
        recv: &Ty,
        name: Sym,
        pick: impl Fn(&FnDecl) -> bool,
    ) -> Option<Member> {
        if let Ty::Struct(d, targs, sets) = recv {
            let s = self.items.s(*d);
            if let Some(i) = field(self.items, *d, name) {
                let sub = Subst { tys: targs, sets };
                return Some(Member::Field(i, sub.ty(&s.fields[i].1)));
            }
            let own = s.methods.get(&name).copied();
            if let Some(m) = own.filter(|m| pick(self.items.f(*m))) {
                return Some(Member::Method(m, targs.clone(), sets.clone()));
            }
        }
        self.impl_member_with(recv, name, None, pick)
    }
    /// The fn `name` of an impl for `recv`, of trait `trait_` when one is given,
    /// or the trait's default when the impl does not write it (R08.1.2).
    pub fn impl_member(&self, recv: &Ty, name: Sym, trait_: Option<TraitId>) -> Option<Member> {
        self.impl_member_with(recv, name, trait_, |_| true)
    }
    /// The fn `name` of an impl for `recv` whose declaration `pick` takes: the `at` that reads
    /// (`Indexed`) or the one that lends a place (`IndexedMut`), told apart by signature.
    pub fn impl_member_by(
        &self,
        recv: &Ty,
        name: Sym,
        pick: impl Fn(&FnDecl) -> bool,
    ) -> Option<Member> {
        self.impl_member_with(recv, name, None, pick)
    }
    pub(super) fn impl_member_with(
        &self,
        recv: &Ty,
        name: Sym,
        trait_: Option<TraitId>,
        pick: impl Fn(&FnDecl) -> bool,
    ) -> Option<Member> {
        let mut choices = self.impl_choices(recv, name, trait_, &pick);
        if choices.len() > 1 {
            return None;
        }
        choices.pop().map(|(_, m)| m)
    }
    /// Each fn `name` an impl for `recv` gives, of trait `trait_` when one is given,
    /// with the trait the impl is of: the fitting impls of the most specific rank, so an impl
    /// for a written type beats a blanket one of another trait (R08.1.4). More than one is no
    /// choice: the call says which trait or arguments it means.
    pub fn impl_choices(
        &self,
        recv: &Ty,
        name: Sym,
        trait_: Option<TraitId>,
        pick: impl Fn(&FnDecl) -> bool,
    ) -> Vec<(TraitRef, Member)> {
        // A value's member has a `self`: `Domain.at(x)` is not `Int`'s `at`.
        let pick = |f: &FnDecl| f.self_mode != SelfMode::None && pick(f);
        let live = (self.items.impls_named(name).iter())
            .filter(|&&k| self.items.live(k))
            .map(|&k| self.items.imp(k))
            .chain(
                (self.rows.into_iter().flat_map(Rows::iter))
                    .filter(|im| (self.items.t(im.trait_.tr).methods).contains_key(&name)),
            );
        let mut found: Vec<(u8, TraitRef, Member)> = Vec::new();
        for im in live {
            let sets = match recv {
                Ty::Struct(_, _, ss) => ss.clone(),
                _ => {
                    let mut sets = Vec::new();
                    head_sets(&im.for_, recv, &mut sets);
                    sets
                }
            };
            let Some(member) = self.impl_gives(im, recv, name, trait_, &pick, &sets) else {
                continue;
            };
            let rank = impl_rank(self.items, im);
            match found.first().map(|f| f.0) {
                Some(best) if best < rank => continue,
                Some(best) if best > rank => found.clear(),
                _ => {}
            }
            found.push((rank, im.trait_.clone(), member));
        }
        found.into_iter().map(|(_, r, m)| (r, m)).collect()
    }
    /// The member `name` impl `im` gives `recv`: its own fn, or its trait's default.
    fn impl_gives(
        &self,
        im: &ImplDecl,
        recv: &Ty,
        name: Sym,
        trait_: Option<TraitId>,
        pick: &impl Fn(&FnDecl) -> bool,
        sets: &[SetTy],
    ) -> Option<Member> {
        let tr = self.items.t(im.trait_.tr);
        if trait_.is_some_and(|t| t != im.trait_.tr) {
            return None;
        }
        if let Some(m) = im
            .methods
            .get(&name)
            .copied()
            .filter(|&m| pick(self.items.f(m)))
        {
            let targs = match borrowed_default(self.items, im, m) {
                true => vec![recv.clone()],
                false => self.fits_impl(im, recv)?,
            };
            return Some(Member::Method(m, targs, sets.to_vec()));
        }
        let tm = tr.methods.get(&name).copied()?;
        if self.items.f(tm).bodiless() || !pick(self.items.f(tm)) {
            return None;
        }
        let binds = self.fits_impl(im, recv)?;
        let sub = Subst {
            tys: &binds,
            sets: &[],
        };
        let mut targs = vec![recv.clone()];
        targs.extend(im.trait_.args.iter().map(|t| sub.ty(t)));
        Some(Member::Method(tm, targs, Vec::new()))
    }
    /// What a derived impl of `r` for `s` asks of `s`'s parameters: each field's type, or each
    /// variant's, takes its impl of `r`, whose bounds go down to the parameters they name
    /// (`Range<R>: Read` asks `R: Ordered`). Its `@cache` fields count only when it `caches`.
    /// `None` when a field has no impl (R08.1.6).
    pub(super) fn derived_bounds(
        &self,
        s: StructId,
        r: &TraitRef,
        caches: bool,
    ) -> Option<Vec<(usize, TraitRef)>> {
        let sd = self.items.s(s);
        let mut out = Vec::new();
        // A derived impl meets its supertraits' derived bounds too: `<` compares the leading
        // fields with `==` (R08.1.1).
        let arity = self.items.t(r.tr).defaults.len();
        let supers = (self.items.t(r.tr).supers.iter())
            .filter(|sup| self.items.t(sup.tr).defaults.len() == arity)
            .map(|sup| TraitRef {
                tr: sup.tr,
                args: r.args.clone(),
            });
        let asks: Vec<TraitRef> = std::iter::once(r.clone()).chain(supers).collect();
        for ((_, t), cached) in sd.fields.iter().zip(&sd.cached) {
            if (caches || !*cached) && !asks.iter().all(|a| self.needs(t, a, &mut out, 32)) {
                return None;
            }
        }
        for (_, v) in &sd.variants {
            for b in self.derived_bounds(*v, r, caches)? {
                if !out.contains(&b) {
                    out.push(b);
                }
            }
        }
        Some(out)
    }
    /// Whether `t` can have `r`, pushing to `out` what that asks of the parameters `t` names:
    /// the impl the one search chooses (`best_in`) and what its bounds ask in turn. A chosen
    /// impl's unmet bound is a miss, never a fall-back (R08.1.2). The cap only guards a blanket
    /// impl bounded by its own trait.
    fn needs(&self, t: &Ty, r: &TraitRef, out: &mut Vec<(usize, TraitRef)>, cap: usize) -> bool {
        match t {
            Ty::Param(i) => {
                let b = (*i, r.clone());
                if !out.contains(&b) {
                    out.push(b);
                }
                return true;
            }
            Ty::Var(_) | Ty::Error => return true,
            _ if cap == 0 => return false,
            _ => {}
        }
        let mut top = self.best_in(t, r, cap, Applies::Bounds);
        let (Some((k, targs)), true) = (top.pop(), top.is_empty()) else {
            return false;
        };
        let sub = Subst {
            tys: &targs,
            sets: &[],
        };
        (self.imp(k).bounds.iter()).all(|(i, b)| {
            let b = TraitRef {
                tr: b.tr,
                args: b.args.iter().map(|x| sub.ty(x)).collect(),
            };
            (targs.get(*i)).is_none_or(|a| self.needs(a, &b, out, cap - 1))
        })
    }
    /// The impls of `tr`, in the order a type takes them (`impl_rank`).
    pub fn impls_of(&self, tr: TraitId) -> impl Iterator<Item = &'a ImplDecl> {
        self.ranked_impls(tr).map(|(_, im)| im)
    }
    /// `impls_of`, each with its index.
    pub fn ranked_impls(&self, tr: TraitId) -> impl Iterator<Item = (ImplIdx, &'a ImplDecl)> {
        let items = self.items;
        let rows = (self.rows.into_iter().flat_map(Rows::iter).enumerate())
            .filter(move |(_, im)| im.trait_.tr == tr)
            .map(|(j, im)| (ImplIdx::Row(j), im));
        let ranked = items.ranked(tr);
        let unranked = ranked.is_none().then(|| {
            (0..3).flat_map(move |r| {
                (Impls::of(items).trait_impls(tr)).filter(move |(_, im)| impl_rank(items, im) == r)
            })
        });
        rows.chain(
            ranked
                .into_iter()
                .flatten()
                .map(move |&k| (ImplIdx::Decl(k), items.imp(k))),
        )
        .chain(unranked.into_iter().flatten())
    }
    /// The impl's type arguments for `t`; a blanket impl only where `t` meets its bounds.
    pub fn fits_impl(&self, im: &ImplDecl, t: &Ty) -> Option<Vec<Ty>> {
        let targs = self.impl_args(im, t)?;
        (!im.blanket() || self.bounds_met(im, &targs)).then_some(targs)
    }
    fn bounds_met(&self, im: &ImplDecl, targs: &[Ty]) -> bool {
        self.bounds_hold(im, targs, CAP)
    }
    /// The impls of `r` whose head and trait arguments fit `t`, of the most specific rank
    /// (R08.1.9): one is the choice, more than one is no choice, none is no impl. A headed
    /// impl's bounds are not asked here, so an unmet one on the choice is E0606 and never a fall
    /// back to an impl of a later rank. A blanket impl's bounds are all its head says, so one
    /// applies only where they hold.
    pub fn best(&self, t: &Ty, r: &TraitRef) -> Vec<(ImplIdx, Vec<Ty>)> {
        self.best_in(t, r, CAP, Applies::Bounds)
    }
    /// `best` at type parameter `t`, which has the traits `have`: a blanket impl applies where
    /// `have` holds what it bounds its head by (`impl<D: Domain> Eq for D` for a `D: Domain`).
    pub fn best_given(&self, t: &Ty, r: &TraitRef, have: &[TraitId]) -> Vec<(ImplIdx, Vec<Ty>)> {
        self.best_in(t, r, CAP, Applies::Given(have))
    }
    /// The one impl search (S11): the impls of `r` whose heads fit `t`, of the most specific
    /// rank, with the blanket impls that apply as `how` says.
    fn best_in(&self, t: &Ty, r: &TraitRef, cap: usize, how: Applies) -> Vec<(ImplIdx, Vec<Ty>)> {
        let heads = match how {
            Applies::Bounds => false,
            Applies::Heads => true,
            Applies::Given(_) => return self.search(t, r, cap, how),
        };
        let Some(memo) = self.memo else {
            return self.search(t, r, cap, how);
        };
        let key = (
            r.clone(),
            t.clone(),
            cap,
            heads,
            self.rows.map_or(0, Rows::len),
        );
        if let Some(a) = memo.0.borrow().get(&key) {
            return a.clone();
        }
        let a = self.search(t, r, cap, how);
        memo.0.borrow_mut().insert(key, a.clone());
        a
    }
    fn search(&self, t: &Ty, r: &TraitRef, cap: usize, how: Applies) -> Vec<(ImplIdx, Vec<Ty>)> {
        let mut found: Vec<(u8, ImplIdx, Vec<Ty>)> = (self.trait_impls(r.tr))
            .filter_map(|(k, im)| {
                let binds = self.args_in(im, t, &r.args, cap)?;
                let applies = !im.blanket()
                    || match how {
                        Applies::Heads => true,
                        Applies::Bounds => cap > 0 && self.bounds_hold(im, &binds, cap - 1),
                        Applies::Given(have) => (im.bounds.iter())
                            .filter(|(k, _)| im.for_ == Ty::Param(*k))
                            .all(|(_, b)| have.contains(&b.tr)),
                    };
                applies.then(|| (impl_rank(self.items, im), k, binds))
            })
            .collect();
        if let Some(top) = found.iter().map(|f| f.0).min() {
            found.retain(|f| f.0 == top);
        }
        // Two of one rank both fit only where a bound of one never holds, so the one whose
        // bounds hold is the choice (R08.1.2).
        if found.len() > 1 && cap > 0 {
            let held: Vec<bool> = (found.iter())
                .map(|f| self.bounds_hold(self.imp(f.1), &f.2, cap - 1))
                .collect();
            if held.iter().any(|&h| h) {
                let mut held = held.into_iter();
                found.retain(|_| held.next().unwrap_or(false));
            }
        }
        found.sort_by_key(|f| match f.1 {
            ImplIdx::Decl(i) => (0, self.items.impl_row(i)),
            ImplIdx::Row(j) => (1, j),
        });
        found.into_iter().map(|(_, k, b)| (k, b)).collect()
    }
    /// The impl of `r` that `t` takes: the one `best` gives, with its bounds met.
    pub fn choose(&self, t: &Ty, r: &TraitRef) -> Option<Chosen> {
        self.choose_in(t, r, CAP)
    }
    fn choose_in(&self, t: &Ty, r: &TraitRef, cap: usize) -> Option<Chosen> {
        let mut best = self.best_in(t, r, cap, Applies::Bounds);
        let (imp, binds) = best.pop().filter(|_| best.is_empty() && cap > 0)?;
        (self.bounds_hold(self.imp(imp), &binds, cap - 1)).then_some(Chosen { imp, binds })
    }
    /// Whether `t` meets `r`: by an impl of the most specific rank that fits, with its bounds
    /// met; trait arguments left out are any (`Int` meets `Into`). A parameter or a type not
    /// known yet is taken to meet it, and an alias trait is met by each of its supertraits.
    pub fn holds(&self, t: &Ty, r: &TraitRef) -> bool {
        self.holds_in(t, r, CAP)
    }
    fn holds_in(&self, t: &Ty, r: &TraitRef, cap: usize) -> bool {
        if matches!(t, Ty::Param(_) | Ty::Var(_) | Ty::Error) {
            return true;
        }
        let tr = self.items.t(r.tr);
        if tr.row {
            return self.row_holds(t, r);
        }
        if tr.alias {
            let sub = Subst {
                tys: &r.args,
                sets: &[],
            };
            return (tr.supers.iter()).all(|s| {
                let s = TraitRef {
                    tr: s.tr,
                    args: s.args.iter().map(|a| sub.ty(a)).collect(),
                };
                cap > 0 && self.holds_in(t, &s, cap - 1)
            });
        }
        (self.best_in(t, r, cap, Applies::Bounds).iter())
            .any(|(k, binds)| cap > 0 && self.bounds_hold(self.imp(*k), binds, cap - 1))
    }
    /// Whether `t` meets row trait `r`, `(to:, ..)<V>`, by its fields: a record with a field of
    /// each name the row's getters read, of the type its argument gives (R08.4.1).
    pub fn row_holds(&self, t: &Ty, r: &TraitRef) -> bool {
        (self.row_fields(t, r)).is_some_and(|fs| {
            (fs.iter()).all(|(i, ft)| {
                (r.args.get(*i)).is_none_or(|a| matches!(a, Ty::Param(_)) || agree(a, ft))
            })
        })
    }
    /// The type of each field row trait `r` reads of record `t`, by the row argument it gives:
    /// `None` when `t` is no record or lacks one of the fields.
    pub fn row_fields(&self, t: &Ty, r: &TraitRef) -> Option<Vec<(usize, Ty)>> {
        let Ty::Struct(s, targs, _) = t else {
            return None;
        };
        let sd = self.items.s(*s);
        if !sd.record {
            return None;
        }
        let sub = Subst {
            tys: targs,
            sets: &[],
        };
        let mut out = Vec::new();
        for (name, f) in &self.items.t(r.tr).methods {
            let (_, ft) = sd.fields.iter().find(|(n, _)| n == name)?;
            // The trait's parameter 0 is `Self`; argument `i` of `r` is its parameter `i + 1`.
            if let Ty::Param(i @ 1..) = self.items.f(*f).ret {
                out.push((i - 1, sub.ty(ft)));
            }
        }
        out.sort_by_key(|f| f.0);
        Some(out)
    }
    /// Whether impl `im`'s bounds hold at its type arguments `targs` (`holds`).
    fn bounds_hold(&self, im: &ImplDecl, targs: &[Ty], cap: usize) -> bool {
        let sub = Subst {
            tys: targs,
            sets: &[],
        };
        (im.bounds.iter()).all(|(i, b)| {
            let b = TraitRef {
                tr: b.tr,
                args: b.args.iter().map(|x| sub.ty(x)).collect(),
            };
            targs.get(*i).is_none_or(|a| self.holds_in(a, &b, cap))
        })
    }
    /// The bound at the root of `t` not meeting `r`: `Tuple1<List<?Int>>` misses `ShowAll`
    /// because `?Int` misses `Show`. It goes down while one impl alone of the most specific
    /// rank has the head `t` and its trait arguments, through the first of that impl's bounds
    /// left unmet.
    pub fn unmet_root(&self, t: &Ty, r: &TraitRef) -> (Ty, TraitRef) {
        let (mut t, mut r) = (t.clone(), r.clone());
        // An impl's bound names a part of its type, so each step is a smaller type; the cap
        // only guards a blanket impl bounded by its own trait.
        for _ in 0..32 {
            let mut heads = self.best_in(&t, &r, CAP, Applies::Heads);
            let (Some((k, targs)), true) = (heads.pop(), heads.is_empty()) else {
                break;
            };
            let im = self.imp(k);
            let sub = Subst {
                tys: &targs,
                sets: &[],
            };
            let unmet = im.bounds.iter().find_map(|(i, b)| {
                let a = targs.get(*i)?;
                let b = TraitRef {
                    tr: b.tr,
                    args: b.args.iter().map(|x| sub.ty(x)).collect(),
                };
                (!self.meets(a, &b)).then(|| (a.clone(), b))
            });
            // A blanket impl stands for the trait only when it is the trait's one impl at these
            // arguments (`impl<T: Show, M> ShowPart<M> for T`); one among many (a `Show` for
            // every `Domain`) is not why `?Int` lacks `Show`.
            let sole = || {
                (self.impls_of(r.tr))
                    .filter(|o| self.impl_args_for(o, &Ty::Error, &r.args).is_some())
                    .count()
                    == 1
            };
            let unmet = unmet.filter(|_| !im.blanket() || sole());
            let Some(next) = unmet else {
                break;
            };
            (t, r) = next;
        }
        (t, r)
    }
    /// Whether `t` has an impl of `r` with its trait arguments, its bounds met as `has_impl`
    /// meets them.
    fn meets(&self, t: &Ty, r: &TraitRef) -> bool {
        self.holds(t, r)
    }
    /// Whether `t` has an impl of `tr` at any arguments, its parameters taken to meet the
    /// impl's bounds.
    pub fn has_impl(&self, t: &Ty, tr: TraitId) -> bool {
        let r = TraitRef {
            tr,
            args: Vec::new(),
        };
        self.holds(t, &r)
    }
    /// An impl for `_..=_` is for every range type and never `Int`; one for `Int` is for a range
    /// type only when its trait has none for `_..=_`.
    pub fn head_fits(&self, im: &ImplDecl, t: &Ty) -> bool {
        match t {
            t if t.is_int_range() && im.for_ == Ty::Int => {
                !(self.impls_of(im.trait_.tr)).any(|o| matches!(o.for_, Ty::AnyRange(_)))
            }
            _ => true,
        }
    }
    /// The impl's type arguments when it is for `t`; a type not known yet fits any.
    pub fn impl_args(&self, im: &ImplDecl, t: &Ty) -> Option<Vec<Ty>> {
        self.impl_args_for(im, t, &[])
    }
    /// The impl's type arguments when it is for `t` and of the trait with arguments `trait_args`
    /// (`impl Into<Char> for Int` and not `impl Into<U64> for Int`); fewer are not checked.
    pub fn impl_args_for(&self, im: &ImplDecl, t: &Ty, trait_args: &[Ty]) -> Option<Vec<Ty>> {
        self.args_in(im, t, trait_args, CAP)
    }
    fn args_in(&self, im: &ImplDecl, t: &Ty, trait_args: &[Ty], cap: usize) -> Option<Vec<Ty>> {
        // A struct's impl fits only that struct or a type not known yet, as `fit` would say.
        if let Ty::Struct(d, ..) = im.for_ {
            if !matches!(t, Ty::Struct(e, ..) if *e == d) && !matches!(t, Ty::Var(_) | Ty::Error) {
                return None;
            }
        }
        if !self.head_fits(im, t) {
            return None;
        }
        let mut binds = vec![None; im.generics.len()];
        if !fit(&im.for_, t, &mut binds)
            || !(self.items.t(im.trait_.tr).inputs(&im.trait_.args).iter())
                .zip(self.items.t(im.trait_.tr).inputs(trait_args))
                .all(|(p, a)| fit(p, a, &mut binds))
        {
            return None;
        }
        // A parameter only a bound names (`D` of `Mapped<S: Indexed<D, T>, T, U>`) is what
        // the impl meeting that bound fixes it to (R08.1.2).
        loop {
            let unbound = binds.iter().filter(|b| b.is_none()).count();
            for (i, r) in &im.bounds {
                // A bound fixes only the parameters its arguments name that are not fixed yet:
                // one naming none fixes nothing here, and `bounds_hold` asks it.
                let mut named = std::collections::BTreeSet::new();
                (r.args.iter()).for_each(|a| cpl_next_ir::ty::params_in(a, &mut named));
                if !named
                    .iter()
                    .any(|p| binds.get(*p).is_some_and(Option::is_none))
                {
                    continue;
                }
                // A type not known yet fits every impl, so none fixes the parameter yet.
                let Some(bt) = binds[*i]
                    .clone()
                    .filter(|t| !matches!(t, Ty::Var(_) | Ty::Error))
                else {
                    continue;
                };
                // Only the one impl of the most specific rank that meets it fixes them (R08.1.4).
                let any = TraitRef {
                    tr: r.tr,
                    args: Vec::new(),
                };
                let mut top = match cap {
                    0 => Vec::new(),
                    _ => self.best_in(&bt, &any, cap - 1, Applies::Bounds),
                };
                let (Some((k, b)), true) = (top.pop(), top.is_empty()) else {
                    continue;
                };
                let sub = Subst { tys: &b, sets: &[] };
                for (p, a) in r.args.iter().zip(&self.imp(k).trait_.args) {
                    fit(p, &sub.ty(a), &mut binds);
                }
            }
            if unbound == 0 || binds.iter().filter(|b| b.is_none()).count() == unbound {
                break;
            }
        }
        Some(binds.into_iter().map(|b| b.unwrap_or(Ty::Error)).collect())
    }
}

/// Which blanket impls `best_in` takes: those whose bounds hold, every one whose head fits (a
/// diagnosis of why a type misses a trait), or at a type parameter those whose head bounds the
/// parameter's own traits give.
#[derive(Clone, Copy)]
enum Applies<'b> {
    Bounds,
    Heads,
    Given(&'b [TraitId]),
}

/// How deep an impl's bounds are followed: each bound names a part of the impl's type, so each
/// step is a smaller type, and the cap only guards a blanket impl bounded by its own trait.
const CAP: usize = 32;

/// `Impls::choose`, each answer kept by the trait reference and the type it was asked at. An
/// answer is `choose`'s, which reads only the impls, so the order of the questions never changes
/// one (R08.1.9). A type with a part not known yet is asked afresh each time.
pub struct Choice<'a> {
    pub impls: Impls<'a>,
    memo: RefCell<HashMap<(TraitRef, Ty), Option<Chosen>>>,
}

impl<'a> Choice<'a> {
    pub fn new(impls: Impls<'a>) -> Choice<'a> {
        Choice {
            impls,
            memo: RefCell::new(HashMap::new()),
        }
    }
}

impl ImplChoice for Choice<'_> {
    fn impl_for(&self, tr: TraitId, args: &[Ty], t: &Ty) -> Option<Chosen> {
        let r = &TraitRef {
            tr,
            args: args.to_vec(),
        };
        if !known(t) || !args.iter().all(known) {
            return self.impls.choose(t, r);
        }
        let key = (r.clone(), t.clone());
        if let Some(a) = self.memo.borrow().get(&key) {
            return a.clone();
        }
        let a = self.impls.choose(t, r);
        self.memo.borrow_mut().insert(key, a.clone());
        a
    }
    fn impls_on(&self, t: &Ty) -> Vec<(TraitId, Chosen)> {
        let mut trs = self.impls.items.impl_traits(t);
        trs.extend((self.impls.rows.into_iter().flat_map(Rows::iter)).map(|im| im.trait_.tr));
        trs.sort_by_key(|&tr| self.impls.items.trait_place(tr));
        trs.dedup();
        trs.into_iter()
            .filter_map(|tr| Some((tr, self.impl_for(tr, &[], t)?)))
            .collect()
    }
}

/// Whether `t` has no part a check has yet to fix and names no checker table: no variable,
/// parameter or error, and no `RangeOf`/`Dom` index, which means another type in another run.
fn known(t: &Ty) -> bool {
    match t {
        Ty::Var(_) | Ty::Param(_) | Ty::Error | Ty::RangeOf(_) | Ty::Dom(_) => false,
        Ty::RangeTo(t, ..) | Ty::Raw(t) | Ty::Ref(t) | Ty::Lent(t) | Ty::Mut(t) => known(t),
        Ty::Struct(_, ts, _) => ts.iter().all(known),
        Ty::Fn(ps, r, _) => ps.iter().all(known) && known(r),
        _ => true,
    }
}

/// An impl of a trait for a type needs one of each of its supertraits for that type (R08.1.1).
/// The library's are checked with it; here one the slice refuses would read as missing.
pub(super) fn supertraits_unmet(
    impls: &Impls<'_>,
    im: &ImplDecl,
) -> Vec<(SourceId, cpl_diag::Code, String)> {
    let mut out = Vec::new();
    {
        let tr = impls.items.t(im.trait_.tr);
        for sup in &tr.supers {
            let met = match &im.for_ {
                Ty::Param(i) => im.bounds.iter().any(|(j, r)| j == i && r.tr == sup.tr),
                // Every range type meets the same impls.
                Ty::AnyRange(_) => (impls
                    .ranked_impls(sup.tr)
                    .map(|(k, _)| k)
                    .collect::<Vec<_>>()
                    .into_iter())
                .any(|o| impls.impl_args(impls.imp(o), &Ty::Range(0, 0)).is_some()),
                t => (impls
                    .ranked_impls(sup.tr)
                    .map(|(k, _)| k)
                    .collect::<Vec<_>>()
                    .into_iter())
                .any(|o| impls.impl_args(impls.imp(o), t).is_some()),
            };
            if !met {
                out.push((
                    im.at.clone(),
                    cpl_diag::codes::MISSING_IMPL,
                    format!(
                        "`impl {}` needs an `impl {}` for the same type (R08.1.1)",
                        tr.name,
                        impls.items.t(sup.tr).name
                    ),
                ));
            }
        }
        // Its choice for an associated type has the traits the trait's bound names (R08.1.1).
        for (a, ab) in &tr.assoc_bounds {
            let Some(t) = im.trait_.args.get(a - 1) else {
                continue;
            };
            let met = match t {
                // A parameter has it by its bound, or by a blanket impl its bounds meet.
                Ty::Param(i) => {
                    let has = |tr: TraitId| {
                        (im.bounds.iter()).any(|(j, r)| j == i && implies(impls.items, r.tr, tr))
                    };
                    has(ab.tr)
                        || (impls
                            .ranked_impls(ab.tr)
                            .map(|(k, _)| k)
                            .collect::<Vec<_>>()
                            .into_iter())
                        .any(|o| match impls.imp(o).for_ {
                            Ty::Param(k) => (impls.imp(o).bounds.iter())
                                .filter(|(j, _)| *j == k)
                                .all(|(_, r)| has(r.tr)),
                            _ => false,
                        })
                }
                Ty::Error => true,
                t => impls.has_impl(t, ab.tr),
            };
            if !met {
                let k = a - (tr.defaults.len() + 1 - tr.assoc.len());
                out.push((
                    im.assoc_at.get(k).cloned().unwrap_or(im.at.clone()),
                    cpl_diag::codes::MISSING_IMPL,
                    format!(
                        "`impl {}` chooses a type for `{}` with no `impl {}` (R08.1.1)",
                        tr.name,
                        tr.assoc[k],
                        impls.items.t(ab.tr).name
                    ),
                ));
            }
        }
    }
    out
}
/// Whether a bound of trait `a` gives trait `b`: it is `b`, or one of its supertraits gives it.
fn implies(items: &dyn Items, a: TraitId, b: TraitId) -> bool {
    a == b || (items.t(a).supers.iter()).any(|s| implies(items, s.tr, b))
}
/// Whether one type could fit both impl headers with the trait arguments each gives it. A bare
/// parameter and a written type don't: the impl for the written type is more specific and is the
/// one chosen (R08.1.2). Otherwise one substitution of both impls' parameters must make the
/// headers and the arguments equal, so `IndexGet<Cut<D>, T>` and `IndexGet<D, T>` for
/// `Prefix<D, T>` never meet. The answer is that substitution.
fn meet<'a>(a: (&'a Ty, &'a [Ty]), b: (&'a Ty, &'a [Ty])) -> Option<Meet<'a>> {
    if matches!(a.0, Ty::Param(_)) != matches!(b.0, Ty::Param(_)) {
        return None;
    }
    let mut m = Meet::default();
    let met = m.unify((false, a.0), (true, b.0))
        && a.1.len() == b.1.len()
        && (a.1.iter().zip(b.1)).all(|(x, y)| m.unify((false, x), (true, y)));
    met.then_some(m)
}
/// Where two impls' headers meet, each bound of either as the trait it asks of the type there,
/// a parameter left open as itself: `None` when they never meet.
fn met_bounds(
    a: (&Ty, &[Ty], &[(usize, TraitRef)]),
    b: (&Ty, &[Ty], &[(usize, TraitRef)]),
) -> Option<Vec<(TraitId, Ty)>> {
    let m = meet((a.0, a.1), (b.0, b.1))?;
    let side = |s: bool, bs: &[(usize, TraitRef)]| {
        (bs.iter())
            .map(|(k, r)| (r.tr, m.var((s, *k))))
            .collect::<Vec<_>>()
    };
    let mut out = side(false, a.2);
    out.extend(side(true, b.2));
    Some(out)
}
/// Whether `head` fits `t`, each of its parameters taking one type throughout.
fn bind(head: &Ty, t: &Ty, sub: &mut HashMap<usize, Ty>) -> bool {
    use Ty::*;
    match (head, t) {
        (Param(p), _) => match sub.get(p) {
            Some(u) => could_fit(u, t),
            None => {
                sub.insert(*p, t.clone());
                true
            }
        },
        (Raw(a), Raw(b)) | (Ref(a), Ref(b)) | (Mut(a), Mut(b)) => bind(a, b, sub),
        (Struct(d1, a, _), Struct(d2, b, _)) => {
            d1 == d2 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| bind(x, y, sub))
        }
        _ => could_fit(head, t),
    }
}
/// Whether a type of `t`'s shape may be one an impl for `head` is for: a parameter on either
/// side may be any type, and kinds of type this does not take apart may meet.
pub(super) fn could_fit(head: &Ty, t: &Ty) -> bool {
    use Ty::*;
    match (head, t) {
        (Param(_) | Var(_) | Error, _) | (_, Param(_) | Var(_) | Error) => true,
        (Raw(a), Raw(b)) | (Ref(a), Ref(b)) | (Mut(a), Mut(b)) => could_fit(a, b),
        (Struct(d1, a, _), Struct(d2, b, _)) => {
            d1 == d2 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| could_fit(x, y))
        }
        (Clo(x), Clo(y)) => same_item(x, y),
        (Struct(..) | Raw(_) | Ref(_) | Mut(_) | Clo(_), _)
        | (_, Struct(..) | Raw(_) | Ref(_) | Mut(_) | Clo(_))
        | (Int | Bool | Char | U64 | I128 | F64 | Unit, _)
        | (_, Int | Bool | Char | U64 | I128 | F64 | Unit) => head == t,
        _ => true,
    }
}
/// A substitution of two impls' parameters, each named by its impl's side and its number.
#[derive(Default)]
struct Meet<'a> {
    bound: HashMap<(bool, usize), (bool, &'a Ty)>,
}
impl<'a> Meet<'a> {
    fn resolve(&self, (s, t): (bool, &'a Ty)) -> (bool, &'a Ty) {
        match t {
            Ty::Param(p) => self
                .bound
                .get(&(s, *p))
                .map_or((s, t), |&u| self.resolve(u)),
            _ => (s, t),
        }
    }
    fn unify(&mut self, a: (bool, &'a Ty), b: (bool, &'a Ty)) -> bool {
        let ((sa, a), (sb, b)) = (self.resolve(a), self.resolve(b));
        match (a, b) {
            (Ty::Param(p), Ty::Param(q)) if (sa, p) == (sb, q) => true,
            (Ty::Param(p), _) => self.bind((sa, *p), (sb, b)),
            (_, Ty::Param(q)) => self.bind((sb, *q), (sa, a)),
            (Ty::Raw(x), Ty::Raw(y)) | (Ty::Ref(x), Ty::Ref(y)) | (Ty::Mut(x), Ty::Mut(y)) => {
                self.unify((sa, x), (sb, y))
            }
            (Ty::Struct(d1, x, _), Ty::Struct(d2, y, _)) => {
                d1 == d2
                    && x.len() == y.len()
                    && x.iter().zip(y).all(|(x, y)| self.unify((sa, x), (sb, y)))
            }
            (Ty::Clo(x), Ty::Clo(y)) => same_item(x, y),
            _ => a == b,
        }
    }
    /// Parameter `v` with the substitution applied all through.
    fn var(&self, v: (bool, usize)) -> Ty {
        (self.bound.get(&v)).map_or(Ty::Param(v.1), |&u| self.apply(u))
    }
    fn apply(&self, (s, t): (bool, &'a Ty)) -> Ty {
        match t {
            Ty::Param(p) => self.var((s, *p)),
            Ty::Raw(x) => Ty::Raw(Box::new(self.apply((s, x)))),
            Ty::Ref(x) => Ty::Ref(Box::new(self.apply((s, x)))),
            Ty::Mut(x) => Ty::Mut(Box::new(self.apply((s, x)))),
            Ty::Struct(d, xs, sets) => Ty::Struct(
                *d,
                xs.iter().map(|x| self.apply((s, x))).collect(),
                sets.clone(),
            ),
            _ => t.clone(),
        }
    }
    fn bind(&mut self, v: (bool, usize), t: (bool, &'a Ty)) -> bool {
        if self.occurs(v, t) {
            return false;
        }
        self.bound.insert(v, t);
        true
    }
    fn occurs(&self, v: (bool, usize), t: (bool, &'a Ty)) -> bool {
        let (s, t) = self.resolve(t);
        match t {
            Ty::Param(q) => (s, *q) == v,
            Ty::Raw(x) | Ty::Ref(x) | Ty::Mut(x) => self.occurs(v, (s, x)),
            Ty::Struct(_, xs, _) => xs.iter().any(|x| self.occurs(v, (s, x))),
            _ => false,
        }
    }
}

// Two types that may yet be one: `Optional<Int>` and `Optional<_>`.
fn agree(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Var(_) | Ty::Error, _) | (_, Ty::Var(_) | Ty::Error) => true,
        (Ty::Raw(a), Ty::Raw(b)) | (Ty::Ref(a), Ty::Ref(b)) | (Ty::Mut(a), Ty::Mut(b)) => {
            agree(a, b)
        }
        (Ty::Struct(d1, a, _), Ty::Struct(d2, b, _)) => {
            d1 == d2 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| agree(x, y))
        }
        (Ty::Clo(x), Ty::Clo(y)) => same_item(x, y),
        _ => a == b,
    }
}
fn fit(p: &Ty, t: &Ty, binds: &mut [Option<Ty>]) -> bool {
    match (p, t) {
        (Ty::AnyRange(i), t) if t.is_int_range() || matches!(t, Ty::Var(_) | Ty::Error) => {
            fit(&Ty::Param(*i), t, binds)
        }
        (Ty::AnyRange(_), _) => false,
        // A parameter binds even to a type not known yet, so the method's own
        // arguments follow it once it is.
        (Ty::Param(i), _) => match &binds[*i] {
            Some(b) => agree(b, t),
            None if *t == Ty::Error => true,
            None => {
                binds[*i] = Some(t.clone());
                true
            }
        },
        (_, Ty::Var(_) | Ty::Error) => true,
        (Ty::Raw(a), Ty::Raw(b)) | (Ty::Ref(a), Ty::Ref(b)) | (Ty::Mut(a), Ty::Mut(b)) => {
            fit(a, b, binds)
        }
        (Ty::RangeTo(a, m, x, k), Ty::RangeTo(b, n, y, j)) => {
            m == n && x == y && k == j && fit(a, b, binds)
        }
        (Ty::Struct(d1, a, _), Ty::Struct(d2, b, _)) => {
            d1 == d2 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| fit(x, y, binds))
        }
        (r, Ty::Int) | (Ty::Int, r) if r.is_int_range() => true,
        (Ty::Clo(x), Ty::Clo(y)) => same_item(x, y),
        // A fn type is a type like any other: `impl<T> Op<T> for (T, T) -> T` fits any set.
        (Ty::Fn(pa, ra, _), Ty::Fn(pb, rb, _)) => {
            pa.len() == pb.len()
                && pa.iter().zip(pb).all(|(x, y)| fit(x, y, binds))
                && fit(ra, rb, binds)
        }
        _ => p == t,
    }
}
/// One fn item, whatever its instance: a generic fn has one `type_of` (R08.1.10).
fn same_item(a: &CloRef, b: &CloRef) -> bool {
    match (a, b) {
        (CloRef::Item(x), CloRef::Item(y)) => x.decl == y.decl,
        _ => a == b,
    }
}

/// The closure sets an impl's fn-type head takes from `recv`: each `SetTy::Param(k)` it holds
/// is the set at that place in `recv` (`impl Named for (Int, Int) -> Int` on a lambda's type).
fn head_sets(head: &Ty, recv: &Ty, out: &mut Vec<SetTy>) {
    let (Ty::Fn(hp, hr, hs), Ty::Fn(rp, rr, rs)) = (head, recv) else {
        return;
    };
    if let SetTy::Param(k) = hs {
        if out.len() <= *k {
            out.resize(*k + 1, SetTy::Closed(Vec::new()));
        }
        out[*k] = rs.clone();
    }
    for (h, r) in hp.iter().zip(rp) {
        head_sets(h, r, out);
    }
    head_sets(hr, rr, out);
}

/// The library method `name` whose `self` can be `recv`, from any std module whether the
/// program loads it or not: a method call needs no import (R11.3.4).
pub fn method_for(items: &dyn Items, m: &dyn Methods, name: Sym, recv: &Ty) -> Option<FnId> {
    (m.methods_named(name).iter().copied()).find(|f| self_fits(items, *f, recv))
}

/// The fn of an impl over a shape of `recv`'s struct (`impl Rev<[D]T>:`) named `name` whose
/// `self` `recv` fits, as a trait impl's header is matched (R08.1.3).
pub fn shaped_member(items: &dyn Items, m: &dyn Methods, recv: &Ty, name: Sym) -> Option<FnId> {
    let Ty::Struct(s, ..) = recv else {
        return None;
    };
    (m.shaped(*s, name).iter().copied()).find(|f| {
        let f = items.f(*f);
        let mut binds = vec![None; f.generics.len()];
        f.self_ty
            .as_ref()
            .is_some_and(|st| fit(st, recv, &mut binds))
    })
}

/// Whether `recv` has the shape of `f`'s `self`: a struct whose arguments fit it, or the same kind of type.
pub fn self_fits(items: &dyn Items, f: FnId, recv: &Ty) -> bool {
    let f = items.f(f);
    match (f.self_ty.as_ref(), recv) {
        (Some(Ty::Param(_)), _) | (_, Ty::Var(_) | Ty::Error) => true,
        (Some(st @ Ty::Struct(..)), _) => fit(st, recv, &mut vec![None; f.generics.len()]),
        // `self: 0..` takes an `Int` receiver as a parameter of that type takes an argument.
        (Some(st), Ty::Int) if st.is_int_range() => true,
        // A fn-typed `self` takes a closure's own type, coerced in as an argument is.
        (Some(Ty::Fn(..)), Ty::Clo(_)) => true,
        (Some(t), r) => std::mem::discriminant(t) == std::mem::discriminant(r),
        (None, _) => false,
    }
}

/// `r` with its trait's defaulted arguments filled in for `self_ty`.
pub fn with_defaults(items: &dyn Items, mut r: TraitRef, self_ty: &Ty) -> TraitRef {
    let defaults = &items.t(r.tr).defaults;
    while let Some(Some(t)) = defaults.get(r.args.len()) {
        let mut tys = vec![self_ty.clone()];
        tys.extend(r.args.iter().cloned());
        let t = Subst {
            tys: &tys,
            sets: &[],
        }
        .ty(t);
        r.args.push(t);
    }
    r
}

/// The impls every domain has, `Domain` and `Ordered`, for domain `dom` declared at `at`:
/// they write no members, so each member is the trait's default (R04.2, R04.2.31).
pub fn domain_rows(
    rows: &dyn crate::views::RoleRows,
    items: &dyn Items,
    dom: cpl_next_ir::ty::DomId,
    at: SourceId,
    module: ModId,
) -> Vec<ImplDecl> {
    let traits = [Role::Positions, Role::Order].map(|r| rows.role_trait(r));
    let mut out: Vec<ImplDecl> = (traits.into_iter().flatten())
        .map(|tr| role_row(tr, Ty::Dom(dom.clone()), HashMap::new(), &at, module))
        .collect();
    out.extend(random_rows(rows, items, Ty::Dom(dom), &at, module));
    out
}
/// Whether impl `im`'s member `m` is another trait's default, as a domain row's `Random.gen` is
/// `Uniform.gen`: it runs with the receiver as its `Self`, not under `im`'s binds.
pub fn borrowed_default(items: &dyn Items, im: &ImplDecl, m: FnId) -> bool {
    matches!(items.f(m).owner, Some(Owner::Trait(t)) if t != im.trait_.tr)
}
/// A domain's `Uniform` row, and its `Random` row whose `gen` is `Uniform`'s default: a position
/// drawn uniformly (decision 702). A written `Random` impl for `head` replaces the second.
pub fn random_rows(
    rows: &dyn crate::views::RoleRows,
    items: &dyn Items,
    head: Ty,
    at: &SourceId,
    module: ModId,
) -> Vec<ImplDecl> {
    let (Some(random), Some(uniform)) = (
        rows.role_trait(Role::Random),
        rows.role_trait(Role::Uniform),
    ) else {
        return Vec::new();
    };
    let gen = items.t(uniform).methods.clone();
    vec![
        role_row(uniform, head.clone(), HashMap::new(), at, module),
        role_row(random, head, gen, at, module),
    ]
}
fn role_row(
    tr: TraitId,
    for_: Ty,
    methods: HashMap<Sym, FnId>,
    at: &SourceId,
    module: ModId,
) -> ImplDecl {
    ImplDecl {
        trait_: TraitRef {
            tr,
            args: Vec::new(),
        },
        generics: Vec::new(),
        bounds: Vec::new(),
        for_,
        methods,
        at: at.clone(),
        assoc_at: Vec::new(),
        module,
        derived: false,
        replaced: false,
    }
}

/// E0207 and its fix, when member `m` (named `name`) of a struct is private to a module
/// other than `at` (R11.1.4).
pub fn hidden_member(
    items: &dyn Items,
    names: &dyn crate::views::Names,
    m: &Member,
    rt: &Ty,
    name: &str,
    at: ModId,
) -> Option<(Msg, String)> {
    let s = match (m, rt) {
        (Member::Field(i, _), Ty::Struct(s, ..)) if !items.s(*s).pub_fields[*i] => *s,
        (Member::Method(f, ..), _) => match items.f(*f).owner {
            Some(Owner::Struct(s)) if !items.f(*f).public => s,
            _ => return None,
        },
        _ => return None,
    };
    let home = items.s(s).module;
    if at == home {
        return None;
    }
    let m = names.module_name(home);
    let text = format!("`{name}` is private to module `{m}`");
    let msg = Msg::verdict(cpl_diag::codes::PRIVATE_NAME, text);
    Some((msg, format!("mark `{name}` `pub` in `mod {m}`")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trait_named(d: &Decls, name: &str) -> TraitId {
        (d.traits.ids())
            .find(|&t| d.traits[t].name == name)
            .expect(name)
    }

    fn list_of(d: &Decls, t: Ty) -> Ty {
        let s = (d.structs.ids())
            .find(|&s| d.structs[s].name == "List")
            .expect("List");
        Ty::Struct(s, vec![t], vec![])
    }

    fn at(tr: TraitId, args: Vec<Ty>) -> TraitRef {
        TraitRef { tr, args }
    }

    /// `Int` has `Into<Char>` and `Into<U64>`: the trait's arguments pick one, and with none
    /// given the two fit alike, so neither is the choice.
    #[test]
    fn a_traits_arguments_pick_its_impl() {
        let std = (crate::modules::std_db())
            .and_then(|db| db.get::<crate::modules::StdDecls>(&()))
            .unwrap();
        let d = &std.0.d;
        let c = Choice::new(Impls {
            items: d,
            rows: None,
            memo: None,
        });
        let into = trait_named(d, "Into");
        let to_char = c.impl_for(into, &[Ty::Char], &Ty::Int);
        let to_u64 = c.impl_for(into, &[Ty::U64], &Ty::Int);
        assert!(to_char.is_some() && to_u64.is_some());
        assert_ne!(to_char, to_u64);
        assert_eq!(c.impl_for(into, &[], &Ty::Int), None);
        assert!(c.impls.holds(&Ty::Int, &at(into, vec![])));
    }

    /// The memo keeps `choose`'s answers, so asking in another order gives the same ones.
    #[test]
    fn choices_do_not_depend_on_the_order_they_are_asked() {
        let std = (crate::modules::std_db())
            .and_then(|db| db.get::<crate::modules::StdDecls>(&()))
            .unwrap();
        let d = &std.0.d;
        let (show, into) = (trait_named(d, "Show"), trait_named(d, "Into"));
        let qs = [
            (at(show, vec![]), list_of(d, list_of(d, Ty::Int))),
            (at(show, vec![]), list_of(d, Ty::Int)),
            (at(show, vec![]), Ty::Int),
            (at(into, vec![Ty::Char]), Ty::Int),
            (at(into, vec![Ty::U64]), Ty::Int),
            (at(into, vec![]), Ty::Int),
            (at(show, vec![]), list_of(d, Ty::Bool)),
        ];
        let ask = |order: Vec<usize>| {
            let c = Choice::new(Impls {
                items: d,
                rows: None,
                memo: None,
            });
            let mut got: Vec<_> = (order.into_iter())
                .map(|i| (i, c.impl_for(qs[i].0.tr, &qs[i].0.args, &qs[i].1)))
                .collect();
            got.sort_by_key(|g| g.0);
            got
        };
        let fwd = ask((0..qs.len()).collect());
        assert_eq!(fwd, ask((0..qs.len()).rev().collect()));
        let found: Vec<bool> = fwd.iter().map(|g| g.1.is_some()).collect();
        // `Bool` has no `Show`, so `List<Bool>` takes no impl rather than a later one.
        assert_eq!(found, [true, true, true, true, true, false, false]);
        let fresh = Impls {
            items: d,
            rows: None,
            memo: None,
        };
        assert!(fwd
            .iter()
            .all(|(i, a)| fresh.choose(&qs[*i].1, &qs[*i].0) == *a));
    }

    /// `impls_on` asks only the traits an impl's head may fit, and answers as asking every one.
    #[test]
    fn impls_on_answers_as_asking_every_trait() {
        let std = (crate::modules::std_db())
            .and_then(|db| db.get::<crate::modules::StdDecls>(&()))
            .unwrap();
        let d = &std.0.d;
        let c = Choice::new(Impls::of(d));
        let every = |t: &Ty| -> Vec<(TraitId, Chosen)> {
            (d.traits.ids())
                .filter_map(|tr| Some((tr, c.impl_for(tr, &[], t)?)))
                .collect()
        };
        let mut tys = vec![
            Ty::Int,
            Ty::Bool,
            Ty::Char,
            Ty::U64,
            Ty::Error,
            list_of(d, Ty::Int),
        ];
        tys.extend((d.structs.ids()).map(|s| Ty::Struct(s, vec![], vec![])));
        let mut some = 0;
        for t in &tys {
            let got = c.impls_on(t);
            assert_eq!(got, every(t), "{t:?}");
            some += usize::from(!got.is_empty());
        }
        assert!(some > 3);
    }
}
