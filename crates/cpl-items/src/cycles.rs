//! Declarations that need themselves: an alias defined through its own name, a struct stored
//! inside itself.
use crate::decls::{AliasId, Named};
use crate::sym::Syms;
use crate::ty::*;
use crate::views::{Items, TypeTables};
use cpl_syntax::ast::{GenericArg, Type};
use std::collections::{BTreeMap, BTreeSet};

/// The types a written type is built from, read through the typed view.
pub(crate) fn parts(t: &Type) -> Vec<Type> {
    let args = |a: Option<cpl_syntax::ast::GenericArgs>| -> Vec<Type> {
        (a.into_iter().flat_map(|a| a.args().collect::<Vec<_>>()))
            .filter_map(|a| match a {
                GenericArg::Type(t) => Some(t),
                GenericArg::Param(_) => None,
            })
            .collect()
    };
    match t {
        Type::Path(p) => args(p.generic_args()),
        Type::Optional(o) => o.inner().into_iter().collect(),
        Type::Array(a) => {
            let dims = a
                .dims()
                .into_iter()
                .flat_map(|d| d.args().collect::<Vec<_>>());
            (dims.filter_map(|a| match a {
                GenericArg::Type(t) => Some(t),
                GenericArg::Param(_) => None,
            }))
            .chain(a.elem())
            .collect()
        }
        Type::Tuple(ts) => ts.elems().into_iter().map(|(_, t)| t).collect(),
        Type::Record(r) => r.fields().filter_map(|f| f.ty()).collect(),
        Type::Fn(f) => f
            .param()
            .into_iter()
            .chain(f.ret().and_then(|r| r.ty()))
            .collect(),
        Type::Alphabet(a) => a.base().into_iter().collect(),
        Type::DomainBinder(_)
        | Type::Range(_)
        | Type::Literal(_)
        | Type::Infer(_)
        | Type::TypeOf(_) => Vec::new(),
    }
}

/// `std.Pair` in `std.Pair<A, B>`: the path a written type names, as one name.
pub(crate) fn path_text(p: &cpl_syntax::ast::PathType) -> String {
    let segs: Vec<String> = p.segments().map(|t| t.text().to_string()).collect();
    segs.join(".")
}

/// Read direct references once, including generic arguments and the base of a record rest.
/// A generic or domain wins over an alias of the same name, as in type conversion.
pub(crate) fn alias_edges(
    d: &dyn TypeTables,
    syms: &Syms,
    id: AliasId,
    domain: impl Fn(crate::sym::Sym) -> bool,
) -> Vec<AliasId> {
    let decl = d.alias(id);
    let mut pending: Vec<Type> = crate::syntax_ref::cast(d.node(&decl.ty))
        .into_iter()
        .collect();
    let mut edges = Vec::new();
    while let Some(t) = pending.pop() {
        pending.extend(parts(&t));
        let Type::Path(path) = t else { continue };
        let Some(name) = syms.get(&path_text(&path)) else {
            continue;
        };
        if decl.generics.contains(&name) || domain(name) {
            continue;
        }
        if let Some(Named::Alias(other)) = decl.names.get(&name) {
            edges.push(*other);
        }
    }
    edges
}

/// E0323 belongs to every member of a cycle, never to aliases just using it.
pub(crate) fn alias_cycles(graph: &BTreeMap<AliasId, Vec<AliasId>>) -> BTreeSet<AliasId> {
    let mut cyclic = BTreeSet::new();
    for group in components(graph.keys().copied(), |id| &graph[&id]) {
        if group.len() > 1 || group.iter().any(|id| graph[id].contains(id)) {
            cyclic.extend(group);
        }
    }
    cyclic
}

/// The first field of struct `root` that stores a `root` inline, however deep (R03.2.9).
/// Storage (`Raw`), references and function values end the walk: they hold their contents elsewhere.
pub fn field_holding_itself(d: &dyn Items, root: StructId) -> Option<usize> {
    fn holds(d: &dyn Items, t: &Ty, root: StructId, stack: &mut Vec<StructId>) -> bool {
        let Ty::Struct(id, tys, sets) = t else {
            return false;
        };
        if *id == root {
            return true;
        }
        if stack.contains(id) {
            return false;
        }
        stack.push(*id);
        let sub = Subst { tys, sets };
        let found = d
            .s(*id)
            .fields
            .iter()
            .any(|(_, f)| holds(d, &sub.ty(f), root, stack));
        stack.pop();
        found
    }
    d.s(root)
        .fields
        .iter()
        .position(|(_, f)| holds(d, f, root, &mut Vec::new()))
}

/// Kosaraju's two traversals, visiting the reversed edges first so that
/// dependencies precede their users. Neither walk uses the call stack.
pub(crate) fn components<'a, K: Copy + Ord + 'a>(
    nodes: impl Iterator<Item = K> + Clone,
    edges: impl Fn(K) -> &'a [K],
) -> Vec<BTreeSet<K>> {
    let mut reverse = BTreeMap::<K, Vec<K>>::new();
    for id in nodes.clone() {
        for &field in edges(id) {
            reverse.entry(field).or_default().push(id);
        }
    }
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for root in nodes {
        let mut stack = vec![(root, false)];
        while let Some((id, finished)) = stack.pop() {
            if finished {
                order.push(id);
            } else if seen.insert(id) {
                stack.push((id, true));
                if let Some(users) = reverse.get(&id) {
                    stack.extend(users.iter().map(|&s| (s, false)));
                }
            }
        }
    }
    let mut groups = Vec::new();
    for root in order.into_iter().rev() {
        if !seen.contains(&root) {
            continue;
        }
        let mut group = BTreeSet::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if seen.remove(&id) {
                group.insert(id);
                stack.extend(edges(id));
            }
        }
        groups.push(group);
    }
    groups
}
