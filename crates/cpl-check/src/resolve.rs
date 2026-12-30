//! `resolve(item)`: what an item's text decides of its names with no types (check.md §6.5,
//! K7a). Built beside the body's recording, which it must agree with until it replaces it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::ty::{LocalId, VarRef};
use crate::{Resolution, Resolved, Scoped};
use cpl_base::ids::{ItemId, NodeId, NodeRef};
use cpl_diag::Span;
use cpl_syntax::ast::{self as next, AstNode};
use cpl_syntax::tree::SyntaxNode;

/// What scope alone says of an item's name tokens: each read of a local and the binder it
/// meets, by item-relative node id, in source order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameFacts {
    pub locals: Vec<(NodeId, NodeId)>,
}

/// The name facts of the item whose syntax is `root`.
pub fn resolve(root: &SyntaxNode) -> NameFacts {
    let locals = (cpl_syntax::scope::meets(root).into_iter())
        .filter_map(|m| Some((m.read.id()?, m.binder.id()?)))
        .collect();
    NameFacts { locals }
}

/// Each read of an item scope decides, by node id, and the binder it meets.
pub(crate) type Decided = std::collections::BTreeMap<NodeId, NodeId>;

impl crate::Infer<'_> {
    /// The name facts recorded since `names_len` said `from`, taken out.
    pub(super) fn names_since(
        &mut self,
        from: (usize, usize),
        params: &[(String, LocalId)],
        decl: Option<Span>,
    ) -> (Vec<Resolved>, Vec<Scoped>) {
        (
            self.resolved_since(from.0, params, decl),
            self.scoped_since(from.1),
        )
    }
    /// The entries recorded since `from`, solved and in source order: one per token (R1), the
    /// reads scope decides named from their binders, the parameters `params` of the fn at
    /// `decl` among them.
    pub(super) fn resolved_since(
        &mut self,
        from: usize,
        params: &[(String, LocalId)],
        decl: Option<Span>,
    ) -> Vec<Resolved> {
        let mut out = self.b.recorded.resolved.split_off(from);
        for r in &mut out {
            self.solve_fact(&mut r.to);
        }
        self.derive_reads(&mut out, params, decl);
        let key = |r: &Resolved| r.at.clone();
        out.sort_by_key(key);
        debug_assert!(
            out.windows(2).all(|w| key(&w[0]) != key(&w[1])),
            "a token resolved twice: {:?}",
            out.windows(2).find(|w| key(&w[0]) == key(&w[1]))
        );
        out
    }
    /// Whether scope alone decides the read at `node` of the item at hand (K7b): the body
    /// records nothing for it, and `derive_reads` names it from its binder's fact.
    pub(super) fn scope_decides(&mut self, node: NodeId) -> bool {
        let bodies = self.bodies;
        let decided = &mut self.b.recorded.decided;
        let meets = (decided.entry(self.b.item.clone())).or_insert_with_key(|item| {
            let facts = bodies.item(item).map(|it| resolve(it.syntax()));
            Arc::new(facts.unwrap_or_default().locals.into_iter().collect())
        });
        meets.contains_key(&node)
    }

    /// Adds to `facts` each read `scope_decides` kept out, as the variable its binder's fact names,
    /// or as the parameter among `params` the header of the fn at `decl` declares.
    pub(super) fn derive_reads(
        &self,
        facts: &mut Vec<Resolved>,
        params: &[(String, LocalId)],
        decl: Option<Span>,
    ) {
        let mut out = Vec::new();
        // An item whose every fact was a read kept out has none in `facts`.
        let decided = self.b.recorded.decided.keys();
        let items: BTreeSet<&ItemId> = facts.iter().map(|r| &r.at.item).chain(decided).collect();
        for item in items {
            let Some(meets) = self.b.recorded.decided.get(item) else {
                continue;
            };
            let here = || facts.iter().filter(move |r| &r.at.item == item);
            let known: BTreeSet<NodeId> = here().map(|r| r.at.node).collect();
            let binds: BTreeMap<NodeId, Resolution> = here()
                .filter_map(|r| Some((r.at.node, read_of(&r.to)?)))
                .collect();
            let header = self.header(item, params, decl);
            for (&read, &binder) in meets.iter() {
                let header = || header.get(&binder).map(|v| Resolution::Var(*v));
                let to = binds.get(&binder).cloned().or_else(header);
                if let (false, Some(to)) = (known.contains(&read), to) {
                    let at = NodeRef {
                        item: item.clone(),
                        node: read,
                    };
                    out.push(Resolved { at, to });
                }
            }
        }
        facts.extend(out);
    }

    /// The variable of each parameter among `params` whose name a token of the header of
    /// `item`'s fn at `decl` writes, by that token's id.
    fn header(
        &self,
        item: &ItemId,
        params: &[(String, LocalId)],
        decl: Option<Span>,
    ) -> BTreeMap<NodeId, VarRef> {
        let it = decl.and_then(|d| Some((d, self.bodies.item(item)?)));
        let fd = it.and_then(|(d, it)| {
            (it.syntax().descendants())
                .filter_map(next::FnDecl::cast)
                .find(|f| f.syntax().span() == d)
        });
        let Some(list) = fd.and_then(|f| f.params()) else {
            return BTreeMap::new();
        };
        (list.syntax().tokens())
            .filter_map(|t| {
                let (_, l) = params.iter().find(|(n, _)| n == t.text())?;
                Some((t.id()?, VarRef::Local(*l)))
            })
            .collect()
    }
}

/// The fact a read of a binder whose fact is `to` gets: its variable, once per field where the
/// binder has one per field.
fn read_of(to: &Resolution) -> Option<Resolution> {
    let var = |r: &Resolution| {
        let Resolution::Binds(v) = r else {
            return None;
        };
        Some(Resolution::Var(*v))
    };
    let Resolution::PerField(each) = to else {
        return var(to);
    };
    Some(Resolution::PerField(
        each.iter().map(var).collect::<Option<_>>()?,
    ))
}

/// The span of the fn whose body is `body`: where `derive_reads` finds its header.
pub(super) fn decl_of(body: Option<&next::FnBody>) -> Option<Span> {
    let body = body.map(|b| match b {
        next::FnBody::Block(b) => b.syntax().clone(),
        next::FnBody::Expr(e) => e.syntax().clone(),
    });
    let fd = body.and_then(|b| b.ancestors().find_map(next::FnDecl::cast));
    fd.map(|fd| fd.syntax().span())
}

/// `f`'s parameters, its receiver among them, by name.
pub(super) fn params_of(f: &crate::TypedFn) -> Vec<(String, LocalId)> {
    (f.params.iter().chain(&f.self_local))
        .map(|&l| (f.locals[l].name.clone(), l))
        .collect()
}
