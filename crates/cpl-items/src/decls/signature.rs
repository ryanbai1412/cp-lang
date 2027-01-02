//! An item's signature (items.md I6): the rows it declares, each by its id, with the facts its
//! own attributes write and its own diagnostics. Its rows name syntax by node, so two
//! databases' signatures of one item are equal, and an edit inside another item leaves it equal.
use std::collections::BTreeMap;
use std::sync::Arc;

use cpl_base::ids::{ItemId, ItemKey, ItemNo, Numbered, SourceId};
use cpl_base::show::{Names, Show, Shown};

use super::layer::Keyed;
use super::{
    Absent, AliasDecl, AliasId, ConstId, ContextDecl, ContextId, Decls, DecoratorNames, FnDecl,
    FnId, ImplDecl, ImplId, LibConst, ModId, StructDecl, StructId, TraitDecl, TraitId, TypeNames,
    UseNames,
};
use crate::diag::Msg;
use crate::sym::Sym;
use crate::ty::Ty;
use cpl_ty::roles::Role;

#[derive(Clone, PartialEq, Default)]
pub struct Signature {
    pub fns: Vec<(FnId, FnDecl, FnFacts)>,
    pub structs: Vec<(StructId, StructDecl, StructFacts)>,
    pub traits: Vec<(TraitId, TraitDecl, TraitFacts)>,
    pub impls: Vec<(ImplId, ImplDecl)>,
    pub consts: Vec<(ConstId, LibConst)>,
    pub contexts: Vec<(ContextId, ContextDecl)>,
    pub aliases: Vec<(AliasId, AliasDecl)>,
    pub misdeclared: Vec<(SourceId, cpl_diag::Code, String)>,
    /// What the names written in its types, `use` line and decorators name, for the editor.
    pub type_names: Vec<(ModId, TypeNames)>,
    pub use_names: Vec<(ModId, UseNames)>,
    pub decorator_names: Vec<(ModId, DecoratorNames)>,
}

/// A free function that can be run independently (R06.4.3, R06.4.17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Test,
    Interactor,
    Check,
    Gen,
    Alt,
}

impl Tool {
    pub fn decorator(self) -> crate::attrs::Decorator {
        use crate::attrs::Decorator;
        match self {
            Self::Test => Decorator::Test,
            Self::Interactor => Decorator::Interactor,
            Self::Check => Decorator::Check,
            Self::Gen => Decorator::Gen,
            Self::Alt => Decorator::Alt,
        }
    }
}

/// What a fn's own attributes and checks write of it beside its row, each `Decls` table's entry.
#[derive(Clone, PartialEq, Default)]
pub struct FnFacts {
    pub rejected_body: bool,
    pub refused: bool,
    pub domain_params: Option<Vec<usize>>,
    pub coercion: bool,
    pub view: bool,
    pub from_op: bool,
    pub ops: Vec<Sym>,
    pub pattern: bool,
    pub input: bool,
    pub tools: Vec<Tool>,
    pub index: bool,
    pub fresh_slots: Option<Vec<usize>>,
    pub ret_hole: bool,
    pub memo_clear: Option<FnId>,
    pub free_form: Option<(TraitId, Sym)>,
    pub errors: Vec<Msg>,
    /// The name a call `x.name(..)` finds it by, when it is a `pub` fn with a `self`.
    pub method: Option<Sym>,
    /// The language roles it claims (R11.6.1).
    pub roles: Vec<Role>,
    /// The later fns of its name in its scope a call chooses among with it, when it is the first
    /// (R06.1.6).
    pub overloads: Vec<FnId>,
    /// The method its place pair joins it with (R05.6.5).
    pub place_pair: Option<FnId>,
}

#[derive(Clone, PartialEq, Default)]
pub struct StructFacts {
    pub sets: Option<usize>,
    pub defaults: Option<Vec<Option<Ty>>>,
    pub arity: Option<Vec<(StructId, usize)>>,
    pub errors: Vec<Msg>,
}

impl StructFacts {
    /// The struct among `s`'s same-named structs with `n` type parameters, else `s` (R02.11.4).
    pub fn by_arity(&self, s: StructId, n: usize) -> StructId {
        of_arity(self.arity.as_deref().unwrap_or(&[]), s, n)
    }
}

/// The struct among the same-named `arity` with `n` type parameters, else `s`.
pub(super) fn of_arity(arity: &[(StructId, usize)], s: StructId, n: usize) -> StructId {
    arity.iter().find(|(_, k)| *k == n).map_or(s, |(o, _)| *o)
}

#[derive(Clone, PartialEq, Default)]
pub struct TraitFacts {
    pub absent: Vec<Absent>,
    pub errors: Vec<Msg>,
    /// The language roles it claims (R11.6.1).
    pub roles: Vec<Role>,
    /// The operators it is the trait of, each with its method's name.
    pub operators: Vec<(Sym, Option<Sym>)>,
    /// The literals it is the trait of (`@literal("[]")`).
    pub literals: Vec<Sym>,
}

/// Which rows each item declares, and the order in which the scope's
/// searches must consider function, trait and impl candidates.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct ItemRows {
    by_item: BTreeMap<ItemId, Rows>,
    owners: Arc<RowOwners>,
    fns: Vec<FnId>,
    traits: Vec<TraitId>,
    impls: Vec<ImplId>,
}

#[derive(Clone, PartialEq, Eq, Default)]
struct Rows {
    fns: Vec<FnId>,
    structs: Vec<StructId>,
    traits: Vec<TraitId>,
    impls: Vec<ImplId>,
    consts: Vec<ConstId>,
    contexts: Vec<ContextId>,
    aliases: Vec<AliasId>,
    type_names: Vec<usize>,
    use_names: Vec<usize>,
    decorator_names: Vec<usize>,
}

fn rows_of<I: Numbered, T>(
    k: &Keyed<I, T>,
    rows: &mut BTreeMap<ItemId, Rows>,
    pick: fn(&mut Rows) -> &mut Vec<I>,
) -> Locations {
    let mut locations = Locations::new();
    for (place, id) in k.ids().enumerate() {
        let key = k.key(id);
        pick(rows.entry(key.item.clone()).or_default()).push(id);
        locations.insert(id.no().0, (key.clone(), place));
    }
    locations
}

fn picked<I: Numbered, T: Clone>(k: &Keyed<I, T>, ids: &[I]) -> Vec<(I, T)> {
    ids.iter().map(|&i| (i, k[i].clone())).collect()
}

impl ItemRows {
    pub fn of(d: &Decls) -> ItemRows {
        let mut rows = BTreeMap::new();
        let owners = RowOwners {
            fns: rows_of(&d.fns, &mut rows, |r| &mut r.fns),
            structs: rows_of(&d.structs, &mut rows, |r| &mut r.structs),
            traits: rows_of(&d.traits, &mut rows, |r| &mut r.traits),
            impls: rows_of(&d.impls, &mut rows, |r| &mut r.impls),
            consts: rows_of(&d.consts, &mut rows, |r| &mut r.consts),
            contexts: rows_of(&d.contexts, &mut rows, |r| &mut r.contexts),
            aliases: rows_of(&d.aliases, &mut rows, |r| &mut r.aliases),
            struct_ids: d.structs.ids().collect(),
        };
        for (i, (_, item, _)) in d.item_type_names.iter().enumerate() {
            rows.entry(item.clone()).or_default().type_names.push(i);
        }
        for (i, (_, item, _)) in d.use_names.iter().enumerate() {
            rows.entry(item.clone()).or_default().use_names.push(i);
        }
        for (i, (_, item, _)) in d.decorator_names.iter().enumerate() {
            rows.entry(item.clone())
                .or_default()
                .decorator_names
                .push(i);
        }
        ItemRows {
            by_item: rows,
            owners: Arc::new(owners),
            fns: d.fns.ids().collect(),
            traits: d.traits.ids().collect(),
            impls: d.impls.ids().collect(),
        }
    }

    /// Whether `item` declares here exactly the rows of `sig`, its signature elsewhere.
    pub fn holds_rows_of(&self, item: &ItemId, sig: &Signature) -> bool {
        fn ids<I: Copy, T>(v: &[(I, T)]) -> Vec<I> {
            v.iter().map(|x| x.0).collect()
        }
        let r = self.by_item.get(item).cloned().unwrap_or_default();
        r.fns == sig.fns.iter().map(|x| x.0).collect::<Vec<_>>()
            && r.structs == sig.structs.iter().map(|x| x.0).collect::<Vec<_>>()
            && r.traits == sig.traits.iter().map(|x| x.0).collect::<Vec<_>>()
            && r.impls == ids(&sig.impls)
            && r.consts == ids(&sig.consts)
            && r.contexts == ids(&sig.contexts)
            && r.aliases == ids(&sig.aliases)
    }

    /// The reverse index built alongside the item inventory, before converting signatures.
    pub fn owners(&self) -> Arc<RowOwners> {
        self.owners.clone()
    }

    /// Every item that declares a row, in item order.
    pub fn items(&self) -> impl Iterator<Item = &ItemId> {
        self.by_item.keys()
    }

    /// Function rows in declaration order, independent of item names.
    pub fn fns(&self) -> &[FnId] {
        &self.fns
    }

    /// Trait rows in declaration order for method lookup.
    pub fn traits(&self) -> &[TraitId] {
        &self.traits
    }

    /// The scope's impl rows, in row order.
    pub fn impls(&self) -> &[ImplId] {
        &self.impls
    }

    /// `item`'s rows in `d`, which these were read from; none if it declares none.
    pub fn signature(&self, d: &Decls, item: &ItemId) -> Signature {
        let Some(r) = self.by_item.get(item) else {
            return Signature::default();
        };
        let fns = r.fns.iter().map(|&f| (f, d.fns[f].clone(), fn_facts(d, f)));
        let structs = r.structs.iter().map(|&s| {
            let facts = StructFacts {
                sets: d.struct_sets.get(&s).copied(),
                defaults: d.struct_defaults.get(&s).cloned(),
                arity: d.struct_arity.get(&s).cloned(),
                errors: d.item_errors.structs.get(&s).cloned().unwrap_or_default(),
            };
            (s, d.structs[s].clone(), facts)
        });
        let traits = r.traits.iter().map(|&t| {
            let facts = TraitFacts {
                absent: d.absent.iter().filter(|a| a.of == t).cloned().collect(),
                errors: d.item_errors.traits.get(&t).cloned().unwrap_or_default(),
                roles: (Role::ALL.into_iter())
                    .filter(|r| d.roles.trait_of(*r) == Some(t))
                    .collect(),
                operators: (d.operators.iter())
                    .filter(|(_, x)| *x == t)
                    .map(|(o, _)| (*o, d.operator_methods.get(&t).copied()))
                    .collect(),
                literals: (d.literals.iter())
                    .filter(|(_, x)| *x == t)
                    .map(|(o, _)| *o)
                    .collect(),
            };
            (t, d.traits[t].clone(), facts)
        });
        Signature {
            fns: fns.collect(),
            structs: structs.collect(),
            traits: traits.collect(),
            impls: picked(&d.impls, &r.impls),
            consts: picked(&d.consts, &r.consts),
            contexts: picked(&d.contexts, &r.contexts),
            aliases: picked(&d.aliases, &r.aliases),
            misdeclared: (d.misdeclared.iter())
                .filter(|(at, ..)| at.item == *item)
                .cloned()
                .collect(),
            type_names: names(&d.item_type_names, &r.type_names),
            use_names: names(&d.use_names, &r.use_names),
            decorator_names: names(&d.decorator_names, &r.decorator_names),
        }
    }
}

fn names<T: Clone>(all: &[(ModId, ItemId, T)], at: &[usize]) -> Vec<(ModId, T)> {
    at.iter().map(|&i| (all[i].0, all[i].2.clone())).collect()
}

fn fn_facts(d: &Decls, f: FnId) -> FnFacts {
    FnFacts {
        rejected_body: d.rejected_bodies.contains(&f),
        refused: d.refused_fns.contains(&f),
        domain_params: d.domain_params.get(&f).cloned(),
        coercion: d.coercions.contains(&f),
        view: d.view_fns.contains(&f),
        from_op: d.from_op.contains(&f),
        ops: (d.op_fns.iter())
            .filter(|(_, g)| *g == f)
            .map(|(o, _)| *o)
            .collect(),
        pattern: d.pattern_fns.contains(&f),
        input: d.input_fns.contains(&f),
        tools: d
            .tool_fns
            .iter()
            .filter_map(|&(id, tool)| (id == f).then_some(tool))
            .collect(),
        index: d.index_fns.contains(&f),
        fresh_slots: (d.fresh_slots.iter())
            .find(|(g, _)| *g == f)
            .map(|(_, s)| s.clone()),
        ret_hole: d.ret_holes.contains(&f),
        memo_clear: d.memo_clears.get(&f).copied(),
        free_form: d.free_forms.get(&f).copied(),
        method: (d.methods.iter())
            .find(|(_, fs)| fs.contains(&f))
            .map(|(s, _)| *s),
        errors: d.item_errors.fns.get(&f).cloned().unwrap_or_default(),
        overloads: d.overloads.get(&f).cloned().unwrap_or_default(),
        place_pair: d.place_pairs.get(&f).copied(),
        roles: (Role::ALL.into_iter())
            .filter(|r| {
                let traced = *r == Role::Trace && d.roles.trace.contains(&f);
                traced || crate::views::role_fn_of(&d.roles, &d.sugar, *r) == Some(f)
            })
            .collect(),
    }
}

impl Show for Signature {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("fns", self.fns.len());
        out.count("structs", self.structs.len());
        out.count("traits", self.traits.len());
        out.count("impls", self.impls.len());
    }
}

impl Show for ItemRows {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("items", self.by_item.len());
    }
}

impl Decls {
    /// Each item's type, `use` and decorator names in item order, whatever order collected them.
    pub(crate) fn sort_names(&mut self) {
        self.item_type_names.sort_by(|a, b| a.1.cmp(&b.1));
        self.use_names.sort_by(|a, b| a.1.cmp(&b.1));
        self.decorator_names.sort_by(|a, b| a.1.cmp(&b.1));
    }
}

/// Row number to its stable key and its current position in one declaration table.
/// A row number alone does not distinguish tables.
type Locations = BTreeMap<u64, (ItemKey, usize)>;

#[derive(Clone, PartialEq, Eq, Default)]
pub struct RowOwners {
    fns: Locations,
    structs: Locations,
    traits: Locations,
    impls: Locations,
    consts: Locations,
    contexts: Locations,
    aliases: Locations,
    pub struct_ids: Vec<StructId>,
}

cpl_persist::persist!(RowOwners {
    fns,
    structs,
    traits,
    impls,
    consts,
    contexts,
    aliases,
    struct_ids,
});

impl RowOwners {
    /// The item that declares the fn, struct, trait, impl, const or context numbered `no`.
    pub fn of_row(&self, no: ItemNo) -> Option<&ItemId> {
        [
            &self.fns,
            &self.structs,
            &self.traits,
            &self.impls,
            &self.consts,
            &self.contexts,
        ]
        .into_iter()
        .find_map(|rows| rows.get(&no.0))
        .map(|(key, _)| &key.item)
    }
    pub fn context_row(&self, id: ContextId) -> Option<&(ItemKey, usize)> {
        self.contexts.get(&id.no().0)
    }
    pub fn of_const(&self, id: ConstId) -> Option<&ItemId> {
        self.consts.get(&id.no().0).map(|(key, _)| &key.item)
    }
    pub fn of_alias(&self, id: AliasId) -> Option<&ItemId> {
        self.aliases.get(&id.no().0).map(|(key, _)| &key.item)
    }
    pub fn of_fn(&self, id: FnId) -> Option<&ItemId> {
        self.fns.get(&id.no().0).map(|(key, _)| &key.item)
    }
    pub fn of_struct(&self, id: StructId) -> Option<&ItemId> {
        self.structs.get(&id.no().0).map(|(key, _)| &key.item)
    }
    pub fn of_trait(&self, id: TraitId) -> Option<&ItemId> {
        self.traits.get(&id.no().0).map(|(key, _)| &key.item)
    }
    pub fn fn_place(&self, id: FnId) -> Option<usize> {
        self.fns.get(&id.no().0).map(|(_, place)| *place)
    }
    pub fn struct_place(&self, id: StructId) -> Option<usize> {
        self.structs.get(&id.no().0).map(|(_, place)| *place)
    }
    pub fn trait_place(&self, id: TraitId) -> Option<usize> {
        self.traits.get(&id.no().0).map(|(_, place)| *place)
    }
}

impl Show for RowOwners {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("fns", self.fns.len());
        out.count("structs", self.structs.len());
        out.count("traits", self.traits.len());
        out.count("impls", self.impls.len());
        out.count("consts", self.consts.len());
        out.count("contexts", self.contexts.len());
        out.count("aliases", self.aliases.len());
    }
}
