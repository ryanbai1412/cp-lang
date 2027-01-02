//! A function type written in a field needs one implicit set parameter.
//! A field of another struct type needs that struct's parameters, once
//! per occurrence. Recursive references forward their component's sets.

use super::forms::StructForm;
use super::tyconv::{conv_form, Doms, TyCx};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SetInputs {
    pub direct: usize,
    pub fields: Vec<StructId>,
}

impl cpl_base::show::Show for SetInputs {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("written callbacks", self.direct);
        out.count("struct references", self.fields.len());
    }
}

/// The set for one function type written here: a parameter of the signature, a result slot, or a
/// placeholder the checker replaces in a body.
pub(super) fn slot(cx: &mut TyCx) -> SetTy {
    match (&mut cx.next_set, &mut cx.ret_slots) {
        (Some(n), _) => {
            *n += 1;
            SetTy::Param(*n - 1)
        }
        (None, Some(k)) => {
            *k += 1;
            SetTy::RetSlot(*k - 1)
        }
        (None, None) => SetTy::Open,
    }
}

#[derive(Default)]
pub(super) enum FieldSets<'a> {
    #[default]
    Ordinary,
    Gather(&'a mut Vec<StructId>),
    Assign(&'a Layout),
}

impl FieldSets<'_> {
    pub(super) fn reborrow(&mut self) -> FieldSets<'_> {
        match self {
            Self::Ordinary => FieldSets::Ordinary,
            Self::Gather(fields) => FieldSets::Gather(fields),
            Self::Assign(layout) => FieldSets::Assign(layout),
        }
    }
}

pub(super) fn arguments(cx: &mut TyCx, id: StructId) -> Vec<SetTy> {
    match &mut cx.field_sets {
        FieldSets::Gather(fields) => {
            fields.push(id);
            Vec::new()
        }
        FieldSets::Assign(layout) if layout.group.contains(&id) => {
            (0..layout.count).map(SetTy::Param).collect()
        }
        FieldSets::Ordinary | FieldSets::Assign(_) => {
            (0..cx.env.n_sets(id)).map(|_| slot(cx)).collect()
        }
    }
}

/// Convert the written types once without expanding any nested set vector.
/// Recording at the point of use also covers aliases and implicit tuple types.
pub fn set_inputs(
    item: &ItemId,
    sd: &StructForm,
    names: &View,
    env: &dyn crate::views::TypeTables,
    syms: &dyn crate::sym::SymLookup,
    doms: Doms<'_>,
) -> SetInputs {
    let mut fields = Vec::new();
    let mut cx = TyCx {
        next_set: Some(0),
        field_sets: FieldSets::Gather(&mut fields),
        ..TyCx::new(item, &sd.generics, names, env, syms, doms)
    };
    let mut errors = Vec::new();
    for f in &sd.fields {
        conv_form(&mut cx, &super::shapes::unspelled(&f.ty), &mut errors);
    }
    SetInputs {
        direct: cx.next_set.unwrap_or(0),
        fields,
    }
}

pub(super) struct Layout {
    pub count: usize,
    pub offset: usize,
    group: Arc<BTreeSet<StructId>>,
}

type Graph = BTreeMap<StructId, SetInputs>;

/// The caller supplies any already compiled libraries as leaves.
pub(super) fn layouts(
    graph: &Graph,
    base: impl Fn(StructId) -> usize,
) -> BTreeMap<StructId, Layout> {
    let mut solved = BTreeMap::<StructId, Layout>::new();
    for group in crate::cycles::components(graph.keys().copied(), |s| &graph[&s].fields) {
        let mut count = 0;
        let mut offsets = Vec::new();
        for &s in &group {
            offsets.push((s, count));
            count += graph[&s].direct;
            for &field in &graph[&s].fields {
                if !group.contains(&field) {
                    count += solved.get(&field).map_or_else(|| base(field), |l| l.count);
                }
            }
        }
        let group = Arc::new(group);
        for (s, offset) in offsets {
            solved.insert(
                s,
                Layout {
                    count,
                    offset,
                    group: group.clone(),
                },
            );
        }
    }
    solved
}

/// Read only the field types reachable from this struct. A library row
/// contributes its final count directly, with no edges to its source.
pub fn set_count<E>(
    root: StructId,
    mut read: impl FnMut(StructId) -> Result<SetInputs, E>,
) -> Result<usize, E> {
    let mut graph = Graph::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if let std::collections::btree_map::Entry::Vacant(entry) = graph.entry(id) {
            let inputs = read(id)?;
            pending.extend(&inputs.fields);
            entry.insert(inputs);
        }
    }
    Ok(layouts(&graph, |_| unreachable!("all field inputs were read"))[&root].count)
}
