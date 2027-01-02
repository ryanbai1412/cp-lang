//! `resolve(item)`: what an item's text decides of its names with no types (check.md §6.5,
//! K7a). Built beside the body's recording, which it must agree with until it replaces it.

use std::collections::{btree_map::Entry, BTreeMap};

use crate::resolved::Recorded;
use crate::ty::{LocalId, VarRef};
use crate::{Resolution, Resolved, Scoped};
use cpl_base::ids::{NodeId, NodeRef};
use cpl_diag::Span;
use cpl_syntax::ast::{self as next, AstNode};

impl Recorded {
    /// Adds to `facts` each read `scope_decides` kept out, as the variable its binder's fact names.
    fn derive_reads(&self, facts: &mut Vec<Resolved>) {
        let mut out = Vec::new();
        for (item, meets) in &self.decided {
            let binds: BTreeMap<NodeId, Resolution> = facts
                .iter()
                .filter(|r| &r.at.item == item)
                .filter_map(|r| Some((r.at.node, read_of(&r.to)?)))
                .collect();
            for &(read, binder) in &meets.locals {
                if let Some(to) = binds.get(&binder).cloned() {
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

    /// Adds what the per-field copies of one walk body recorded, one fact per token: their
    /// answer when every copy that resolved it agrees, else a `PerField` of theirs. The copies
    /// share their text, so the first one's scopes stand for all.
    pub(super) fn per_field(&mut self, copies: Vec<Recorded>) {
        let mut by = BTreeMap::<NodeRef, (usize, Vec<Resolution>)>::new();
        let mut duplicates = Vec::new();
        for (field, copy) in copies.into_iter().enumerate() {
            for r in copy.resolved {
                // A trial may still discard these facts, or keep them while
                // rewinding diagnostics. Let resolved_since report the duplicate
                // only if the body keeps it, even through nested field walks.
                match by.entry(r.at) {
                    Entry::Occupied(e) if e.get().0 == field => duplicates.push(Resolved {
                        at: e.key().clone(),
                        to: r.to,
                    }),
                    entry => {
                        let (last, answers) = entry.or_default();
                        *last = field;
                        answers.push(r.to);
                    }
                }
            }
            if field == 0 {
                self.scopes.extend(copy.scopes);
                self.unbound_reads.extend(copy.unbound_reads);
            }
        }
        for (at, (_, mut tos)) in by {
            let to = match tos.windows(2).all(|w| w[0] == w[1]) {
                true => tos.swap_remove(0),
                false => Resolution::PerField(tos),
            };
            self.resolved.push(Resolved { at, to });
        }
        self.resolved.extend(duplicates);
    }
}

impl crate::sink::Sink {
    /// Check the committed facts, after speculative reads have been discarded.
    /// Keep the first answer in source order so tools see one fact even on a bug.
    fn order_resolutions(&mut self, facts: &mut Vec<Resolved>) {
        facts.sort_by(|a, b| a.at.cmp(&b.at));
        facts.dedup_by(|later, first| {
            if later.at != first.at {
                return false;
            }
            let at = &later.at;
            let text = format!("a token resolved twice at node {}", at.node.0);
            self.say(crate::Msg::at(
                at.item.at(Span::default()),
                crate::Msg::internal(text),
            ));
            true
        });
    }
}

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
        self.b.recorded.derive_reads(&mut out);
        self.sink.order_resolutions(&mut out);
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

    pub(super) fn written_fn(
        &self,
        item: &cpl_base::ids::ItemId,
        decl: Span,
    ) -> Option<next::FnDecl> {
        self.bodies
            .item(item)?
            .syntax()
            .descendants()
            .filter_map(next::FnDecl::cast)
            .find(|f| f.syntax().span() == decl || f.signature_span() == decl)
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
        let fd = self.written_fn(item, decl);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sink::Sink;
    use cpl_base::ids::{FileId, ItemId};

    fn fact(file: &str, param: usize) -> Resolved {
        Resolved {
            at: NodeRef {
                item: ItemId::file(FileId::new(file), "program".into()),
                node: NodeId(7),
            },
            to: Resolution::TypeValue { param },
        }
    }

    #[test]
    fn a_second_resolution_is_an_internal_error_even_if_identical() {
        for second in [0, 1] {
            let mut sink = Sink::default();
            let mut facts = vec![fact("a", 0), fact("b", 0), fact("a", second)];
            sink.order_resolutions(&mut facts);
            assert_eq!(facts, [fact("a", 0), fact("b", 0)]);
            assert_eq!(sink.msgs().len(), 1);
            assert_eq!(sink.msgs()[0].code, cpl_diag::codes::INTERNAL);
        }
    }

    #[test]
    fn a_body_fact_cannot_mask_a_lexical_read() {
        let body = fact("a", 0);
        let mut binder = body.clone();
        binder.at.node = NodeId(2);
        binder.to = Resolution::Binds(VarRef::Local(0));
        let mut recorded = Recorded::default();
        recorded.decided.insert(
            body.at.item.clone(),
            crate::NameFacts {
                locals: vec![(body.at.node, binder.at.node)],
            }
            .into(),
        );
        let mut facts = vec![binder.clone(), body.clone()];
        recorded.derive_reads(&mut facts);
        let mut sink = Sink::default();
        sink.order_resolutions(&mut facts);
        assert_eq!(facts, [binder, body]);
        assert_eq!(sink.msgs().len(), 1);
        assert_eq!(sink.msgs()[0].code, cpl_diag::codes::INTERNAL);
    }

    #[test]
    fn a_field_walk_allows_one_resolution_per_copy() {
        let mut sink = Sink::default();
        let mut out = Recorded::default();
        let copy = |resolved| Recorded {
            resolved,
            ..Recorded::default()
        };
        out.per_field(vec![
            copy(vec![fact("a", 0), fact("a", 1)]),
            copy(vec![fact("a", 2)]),
        ]);
        sink.order_resolutions(&mut out.resolved);
        assert_eq!(sink.msgs().len(), 1);
        assert_eq!(sink.msgs()[0].code, cpl_diag::codes::INTERNAL);
        assert_eq!(out.resolved.len(), 1);
        assert_eq!(
            out.resolved[0].to.answers(),
            [fact("a", 0).to, fact("a", 2).to]
        );
    }
}
