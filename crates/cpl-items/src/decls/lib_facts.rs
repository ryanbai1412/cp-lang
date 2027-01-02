//! A library's facts beside its items' and modules' answers (items.md 7a, A3 (c)): its roles,
//! its top level, its fresh domains and its names. Each is written in an order of its own
//! keys, so two builds of one library write the same bytes. A library has no program module and
//! no top-level statements, so neither is written.
use std::collections::BTreeMap;

use cpl_base::ids::{ItemId, ItemKey, SourceId};
use cpl_base::unbuilt::Unbuilt;
use cpl_ty::ty::DomId;

use super::{
    AliasId, ConstId, ContextId, Decls, FnId, ImplId, ModId, Roles, StructId, Sugar, TopRange,
    TopValue, TraitId,
};
use crate::diag::Msg;
use crate::sym::{Sym, SymMap};
use crate::ty::Ty;

/// The source order of rows of one kind within a load. Libraries are
/// ordered by first appearance, modules by load order. Generated items
/// without a source declaration follow written items in stable path order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrderKey {
    library: usize,
    module: usize,
    item: ItemOrder,
    at: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ItemOrder {
    Written(usize),
    Generated(ItemId),
}

/// Source order is local to a load. An inline item's id names its file's
/// outer module, so use the row's actual module for the module place.
pub struct SourceOrder {
    libraries: Vec<usize>,
    ordinals: BTreeMap<ItemId, usize>,
}

impl SourceOrder {
    pub fn new(map: &crate::modules::ModuleMap, modules: &[crate::modules::Module]) -> Self {
        assert_eq!(map.keys().len(), modules.len());
        let mut ranks = BTreeMap::new();
        let mut libraries = Vec::with_capacity(modules.len());
        let mut ordinals = BTreeMap::new();
        for (key, module) in map.keys().iter().zip(modules) {
            assert_eq!(key.path.as_ref(), module.name);
            let next = ranks.len();
            libraries.push(*ranks.entry(&key.lib).or_insert(next));
            for (i, item) in module.items.iter().enumerate() {
                ordinals.insert(item.id.clone(), i);
            }
        }
        Self {
            libraries,
            ordinals,
        }
    }

    pub fn key(&self, module: ModId, row: &ItemKey) -> OrderKey {
        let item = match self.ordinals.get(&row.item) {
            Some(&i) => ItemOrder::Written(i),
            None => ItemOrder::Generated(row.item.clone()),
        };
        OrderKey {
            library: self.libraries[module.0],
            module: module.0,
            item,
            at: row.at,
        }
    }
}

#[derive(Clone, PartialEq, Default)]
pub struct LibFacts {
    /// The salt its ids are hashed with: 0 but in a renumbering test.
    pub salt: u64,
    pub core: Option<ModId>,
    pub of_std: Vec<bool>,
    pub seen: Vec<bool>,
    pub roles: Roles,
    pub sugar: Sugar,
    pub operators: Vec<(Sym, TraitId)>,
    pub operator_methods: BTreeMap<TraitId, Sym>,
    pub literals: Vec<(Sym, TraitId)>,
    /// The core's first item, the home of its record structs (`Decls::record_home`).
    pub record_home: Option<ItemId>,
    /// Its tuple and member claims; `roles` are its roles.
    pub claims: crate::sig::StructClaims,
    pub refused: Vec<Unbuilt>,
    pub enum_rows: Vec<StructId>,
    pub unseen_records: Vec<StructId>,
    pub memo_homes: SymMap<(usize, Sym)>,
    pub top_doms: SymMap<Ty>,
    pub top_types: Vec<(Sym, ItemId, Ty)>,
    pub top_ranges: Vec<TopRange>,
    pub ranges_after: BTreeMap<ItemId, Vec<SourceId>>,
    pub top_values: Vec<TopValue>,
    pub fresh_doms: Vec<(DomId, String)>,
    pub dom_keys: Vec<DomId>,
    pub dom_rows_made: usize,
    pub dom_random: Vec<DomId>,
    pub dom_seen: Vec<DomId>,
    pub dom_made: BTreeMap<ItemId, u32>,
    pub errors: Vec<Msg>,
    /// Every name the library interns, by text: a name's number is its text's hash.
    pub names: Vec<String>,
    pub order: RowOrder,
}

/// A library's `program`: it has none.
pub const NO_PROGRAM: ModId = ModId(usize::MAX);

/// Each table's ids in row order: the order a reader walks its rows in.
#[derive(Clone, PartialEq, Default)]
pub struct RowOrder {
    pub fns: Vec<FnId>,
    pub structs: Vec<StructId>,
    pub traits: Vec<TraitId>,
    pub impls: Vec<ImplId>,
    pub consts: Vec<ConstId>,
    pub contexts: Vec<ContextId>,
    pub aliases: Vec<AliasId>,
}

impl LibFacts {
    pub fn of(d: &Decls) -> LibFacts {
        let mut unseen_records: Vec<StructId> = d.unseen_records.iter().copied().collect();
        unseen_records.sort();
        let mut dom_seen: Vec<DomId> = d.dom_seen.iter().cloned().collect();
        dom_seen.sort();
        LibFacts {
            salt: d.fns.salt(),
            core: d.core,
            of_std: d.of_std.clone(),
            seen: d.seen.clone(),
            roles: d.roles.clone(),
            sugar: d.sugar,
            operators: d.operators.clone(),
            operator_methods: d.operator_methods.iter().map(|(t, s)| (*t, *s)).collect(),
            literals: d.literals.clone(),
            record_home: d.record_home.clone(),
            claims: crate::sig::StructClaims::clone(&d.claims),
            refused: d.refused.clone(),
            enum_rows: d.enum_rows.clone(),
            unseen_records,
            memo_homes: d.memo_homes.iter().map(|(n, h)| (*n, *h)).collect(),
            top_doms: d.top_doms.iter().map(|(n, t)| (*n, t.clone())).collect(),
            top_types: d.top_types.clone(),
            top_ranges: d.top_ranges.to_vec(),
            ranges_after: (d.ranges_after.iter())
                .map(|(i, v)| (i.clone(), v.clone()))
                .collect(),
            top_values: d.top_values.to_vec(),
            fresh_doms: d.fresh_doms.clone(),
            dom_keys: d.dom_keys.clone(),
            dom_rows_made: d.dom_rows_made,
            dom_random: d.dom_random.clone(),
            dom_seen,
            dom_made: d.dom_made.iter().map(|(i, n)| (i.clone(), *n)).collect(),
            errors: d.errors.clone(),
            names: d.syms.texts().into_iter().map(str::to_string).collect(),
            order: RowOrder {
                fns: d.fns.ids().collect(),
                structs: d.structs.ids().collect(),
                traits: d.traits.ids().collect(),
                impls: d.impls.ids().collect(),
                consts: d.consts.ids().collect(),
                contexts: d.contexts.ids().collect(),
                aliases: d.aliases.ids().collect(),
            },
        }
    }
}
