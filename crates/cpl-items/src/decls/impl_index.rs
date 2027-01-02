//! The scope's impl lookups: each trait's impls, by head and ranked, each member name's, and the
//! traits each head has impls of (items.md I5), folded from the signatures declaring the impls.

use super::{Decls, ImplDecl, ImplId, ModId};
use crate::sym::{Sym, SymMap};
use crate::ty::{StructId, TraitId, Ty};
use crate::views::RecvHead;
use std::collections::{BTreeMap, BTreeSet};

/// Each impl filed by trait, head and member name, in row order, and which ones no lookup finds.
#[derive(Default, Clone, PartialEq)]
pub struct ImplIndex {
    /// Each trait's impls, in row order.
    pub by_trait: BTreeMap<TraitId, Vec<ImplId>>,
    /// Each trait's impls by the struct they are for, `None` for any other head.
    pub by_trait_head: BTreeMap<(TraitId, Option<StructId>), Vec<ImplId>>,
    /// The impls writing a fn of each name, their own or their trait's.
    pub by_member: SymMap<Vec<ImplId>>,
    /// The traits each struct has an impl of headed by it: what `traits_at` asks at a type.
    pub by_head: BTreeMap<StructId, Vec<TraitId>>,
    /// The traits of every impl headed by no struct.
    pub unheaded: Vec<TraitId>,
    /// Each trait's live impls, most specific rank first and in row order within a rank.
    pub ranked: BTreeMap<TraitId, Vec<ImplId>>,
    /// What deciding whether a lookup finds an impl, and where it ranks, reads of it.
    pub homes: BTreeMap<ImplId, ImplHome>,
    /// The impls no lookup finds (R11.3.4).
    pub dead: BTreeSet<ImplId>,
    /// Each impl's row, and where it is among the impls in the order they were filed.
    pub decls: BTreeMap<ImplId, ImplDecl>,
    pub rows: BTreeMap<ImplId, usize>,
}

/// Where an impl is written and what it is for: whether a program finds it depends on these.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ImplHome {
    pub module: ModId,
    /// The struct it is for, and that struct's module.
    pub head: Option<(StructId, ModId)>,
    /// A program's written impl replaces this std-derived one (R08.1.6).
    pub replaced: bool,
    /// `impl_rank`: 0 for a concrete head, then a bounded and a bare blanket.
    pub rank: u8,
}

impl ImplIndex {
    /// Files impl `k` under its trait, its head, both, and each fn name it or its trait writes.
    pub fn add(&mut self, k: ImplId, im: &ImplDecl, trait_fns: &[Sym], home: ImplHome) {
        let tr = im.trait_.tr;
        self.by_trait.entry(tr).or_default().push(k);
        let head = if let Ty::Struct(s, ..) = im.for_ {
            self.by_head.entry(s).or_default().push(tr);
            Some(s)
        } else {
            self.unheaded.push(tr);
            None
        };
        self.by_trait_head.entry((tr, head)).or_default().push(k);
        for n in im.member_names(trait_fns.iter()) {
            self.by_member.entry(n).or_default().push(k);
        }
        self.homes.insert(k, home);
        self.rows.insert(k, self.decls.len());
        self.decls.insert(k, im.clone());
    }

    /// Marks dead each impl that is replaced or that `seen` hides: one from a module the program
    /// does not load, unless it is for a type that module declares, or one for a record the
    /// program never writes (`unseen_records`).
    pub fn bury(&mut self, seen: impl Fn(ModId) -> bool, unseen_records: &BTreeSet<StructId>) {
        let live = |h: &ImplHome| {
            !h.replaced
                && match h.head {
                    Some((s, at)) => {
                        (seen(h.module) || at == h.module) && !unseen_records.contains(&s)
                    }
                    None => seen(h.module),
                }
        };
        self.dead = (self.homes.iter())
            .filter(|(_, h)| !live(h))
            .map(|(k, _)| *k)
            .collect();
    }

    /// Leaves the dead impls out of the trait, head and name lookups: a program's lookups go
    /// through only the impls it sees.
    pub fn drop_dead(&mut self) {
        let dead = &self.dead;
        for ks in (self.by_trait.values_mut())
            .chain(self.by_member.values_mut())
            .chain(self.by_trait_head.values_mut())
        {
            ks.retain(|k| !dead.contains(k));
        }
    }

    /// Ranks each trait's live impls.
    pub fn rank(&mut self) {
        let (dead, homes) = (&self.dead, &self.homes);
        self.ranked = (self.by_trait.iter())
            .map(|(tr, ks)| {
                let mut ks: Vec<ImplId> =
                    ks.iter().copied().filter(|k| !dead.contains(k)).collect();
                ks.sort_by_key(|k| homes[k].rank);
                (*tr, ks)
            })
            .collect();
    }

    pub fn by_trait(&self, tr: TraitId) -> &[ImplId] {
        self.by_trait.get(&tr).map_or(&[], Vec::as_slice)
    }
    pub fn by_trait_head(&self, tr: TraitId, head: Option<StructId>) -> &[ImplId] {
        self.by_trait_head
            .get(&(tr, head))
            .map_or(&[], Vec::as_slice)
    }
    pub fn ranked(&self, tr: TraitId) -> &[ImplId] {
        self.ranked.get(&tr).map_or(&[], Vec::as_slice)
    }
    pub fn named(&self, name: Sym) -> &[ImplId] {
        self.by_member.get(&name).map_or(&[], Vec::as_slice)
    }
    pub fn live(&self, k: ImplId) -> bool {
        !self.dead.contains(&k)
    }
    /// Impl `k`'s row: every impl a lookup names has one.
    pub fn imp(&self, k: ImplId) -> &ImplDecl {
        &self.decls[&k]
    }
    /// Where impl `k` is among the impls, in the order they were filed.
    pub fn row(&self, k: ImplId) -> usize {
        self.rows[&k]
    }
    /// Trait `tr`'s impls of one head, each with its row and whether a lookup finds it.
    pub fn group(&self, tr: TraitId, head: Option<StructId>) -> Vec<(ImplId, ImplDecl, bool)> {
        (self.by_trait_head(tr, head).iter())
            .map(|&k| (k, self.imp(k).clone(), self.live(k)))
            .collect()
    }
    /// The live impls that write a fn named `name` and may fit a receiver of head `head`.
    pub fn named_for(&self, name: Sym, head: RecvHead) -> Vec<ImplDecl> {
        (self.named(name).iter())
            .filter(|&&k| self.live(k))
            .map(|&k| self.imp(k))
            .filter(|im| !matches!(im.for_, Ty::Struct(s, ..) if !head.fits(s)))
            .cloned()
            .collect()
    }
    /// The traits with an impl whose head may fit `t`, unordered and possibly repeated: a
    /// struct's own impls and the impls headed by anything else; a type not known yet fits all.
    pub fn traits_at(&self, t: &Ty) -> Vec<TraitId> {
        match t {
            Ty::Var(_) | Ty::Error(_) => self.by_trait.keys().copied().collect(),
            Ty::Struct(s, ..) => (self.by_head.get(s).into_iter().flatten())
                .chain(&self.unheaded)
                .copied()
                .collect(),
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::RangeTo(..)
            | Ty::RangeEnds { .. }
            | Ty::Const(_)
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Raw(_)
            | Ty::Ref(_)
            | Ty::Lent(_)
            | Ty::Fn(..)
            | Ty::Mut(_)
            | Ty::Lends(_)
            | Ty::Clo(_)
            | Ty::Param(_)
            | Ty::Walked(..)
            | Ty::Dom(_)
            | Ty::Hole => self.unheaded.clone(),
        }
    }
}

cpl_persist::persist!(ImplHome {
    module,
    head,
    replaced,
    rank,
});

cpl_persist::persist!(ImplIndex {
    by_trait,
    by_trait_head,
    by_member,
    by_head,
    unheaded,
    ranked,
    homes,
    dead,
    decls,
    rows,
});

impl cpl_base::show::Show for ImplIndex {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("impls", self.homes.len());
        out.count("traits", self.by_trait.len());
        out.count("dead", self.dead.len());
    }
}

impl Decls {
    /// The impl lookups, from the impls in their order.
    pub(in crate::decls) fn index_impls(&mut self) {
        for (k, im) in self.impls.ids().zip(self.impls.iter()) {
            self.impls_by_trait.entry(im.trait_.tr).or_default().push(k);
            let head = if let Ty::Struct(s, ..) = im.for_ {
                self.impls_by_head.entry(s).or_default().push(im.trait_.tr);
                Some(s)
            } else {
                self.impls_unheaded.push(im.trait_.tr);
                None
            };
            (self
                .impls_by_trait_head
                .entry((im.trait_.tr, head))
                .or_default())
            .push(k);
            for n in im.member_names(self.traits[im.trait_.tr].methods.keys()) {
                self.impls_by_member.entry(n).or_default().push(k);
            }
        }
    }
}

impl ImplDecl {
    /// Index each method once even when the impl overrides a trait default.
    fn member_names<'a>(&'a self, trait_fns: impl Iterator<Item = &'a Sym>) -> Vec<Sym> {
        let mut names: Vec<Sym> = self.methods.keys().copied().collect();
        for name in trait_fns {
            if !names.contains(name) {
                names.push(*name);
            }
        }
        names
    }
}
