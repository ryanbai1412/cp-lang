//! `resolve(item)`: what an item's text decides of its names with no types (check.md §6.5,
//! K7a). Built beside the body's recording, which it must agree with until it replaces it.

use std::collections::{BTreeMap, BTreeSet};

use crate::ty::{LocalId, VarRef};
use crate::{Resolution, Resolved, Scoped};
use cpl_base::ids::{ItemId, NodeId, NodeRef};
use cpl_diag::Span;
use cpl_syntax::ast::{self as next, AstNode};

impl crate::Infer<'_> {
    /// The name facts recorded since `names_len` said `from`, taken out.
    pub(super) fn names_since(&mut self, from: (usize, usize)) -> (Vec<Resolved>, Vec<Scoped>) {
        (self.resolved_since(from.0), self.scoped_since(from.1))
    }
    /// The entries recorded since `from`, solved and in source order: one per token (R1), the
    /// reads scope decides named from their binders.
    pub(super) fn resolved_since(&mut self, from: usize) -> Vec<Resolved> {
        let mut out = self.b.recorded.resolved.split_off(from);
        for r in &mut out {
            self.solve_fact(&mut r.to);
        }
        self.derive_reads(&mut out);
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
        let facts = (decided.entry(self.b.item.clone())).or_insert_with_key(|i| bodies.names(i));
        facts.binder(node).is_some()
    }

    /// Adds to `facts` each read `scope_decides` kept out, as the variable its binder's fact names.
    pub(super) fn derive_reads(&self, facts: &mut Vec<Resolved>) {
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
            for &(read, binder) in &meets.locals {
                if let (false, Some(to)) = (known.contains(&read), binds.get(&binder).cloned()) {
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

    /// Records that each parameter's name in the header of fn `id`, whose body is `body`, binds
    /// its variable, the receiver's among them: a read of one is then named from that fact.
    pub(super) fn bind_header(
        &mut self,
        id: crate::FnId,
        slots: &[LocalId],
        body: Option<&next::FnBody>,
    ) -> Vec<crate::TStmt> {
        self.load_fresh_in(&self.b.env.ret.0.clone());
        let f = self.items.f(id);
        let (item, decl) = (&f.item, decl_of(body).unwrap_or(f.span.span));
        let env = &self.b.env;
        let params: Vec<(String, LocalId)> = (slots.iter().chain(&env.self_local))
            .map(|&l| (env.locals[l].name.clone(), l))
            .collect();
        let fd = self.bodies.item(item).and_then(|it| {
            (it.syntax().descendants())
                .filter_map(next::FnDecl::cast)
                .find(|f| f.syntax().span() == decl || f.signature_span() == decl)
        });
        let Some(list) = fd.and_then(|f| f.params()) else {
            return Vec::new();
        };
        // A read of one is named from this fact, though the body may check none (a getter
        // default the fn does not check, as `= self`).
        let bodies = self.bodies;
        let decided = &mut self.b.recorded.decided;
        decided
            .entry(item.clone())
            .or_insert_with_key(|i| bodies.names(i));
        for t in list.params().filter_map(|p| p.name()) {
            if let Some((_, l)) = params.iter().find(|(n, _)| n == t.text()) {
                self.resolve(t.id(), Resolution::Binds(VarRef::Local(*l)));
            }
        }
        if body.is_none() || params.iter().all(|(name, _)| !name.is_empty()) {
            return Vec::new();
        }
        // R06.1.3: a destructured argument occupies one parameter slot. Open
        // that slot at body entry just as a lambda opens its pattern parameters.
        let mut pre = Vec::new();
        for (p, &slot) in list.params().filter(|p| !p.is_self()).zip(slots) {
            let Some(
                pattern @ (next::Pattern::Tuple(_)
                | next::Pattern::Record(_)
                | next::Pattern::Paren(_)),
            ) = p.pattern()
            else {
                continue;
            };
            self.b.env.locals[slot].name = pattern.syntax().text().trim().to_owned();
            let read = crate::TExpr {
                kind: crate::TK::Var(VarRef::Local(slot)),
                ty: self.b.env.locals[slot].ty.clone(),
                span: self.at(&pattern),
            };
            self.let_pattern(&pattern, false, read, &mut pre);
        }
        pre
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

/// The span of the fn whose body is `body`: where `bind_header` finds its header.
pub(super) fn decl_of(body: Option<&next::FnBody>) -> Option<Span> {
    let body = body.map(|b| match b {
        next::FnBody::Block(b) => b.syntax().clone(),
        next::FnBody::Expr(e) => e.syntax().clone(),
    });
    let fd = body.and_then(|b| b.ancestors().find_map(next::FnDecl::cast));
    fd.map(|fd| fd.syntax().span())
}
