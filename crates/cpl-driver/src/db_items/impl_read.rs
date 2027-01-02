//! A check's reads of the scope's impl lookups, each a query cut off by value: a body that writes
//! a record changes the scope's impls, and reruns only the checks whose lookup it changed
//! (items.md I5).

use super::read::{got, optional, Got};
use crate::front::answers::ImplsOf;
use crate::linked::Scope;
use cpl_base::log::{Topic, Val};
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query};
use cpl_items::decls::{ImplDecl, ImplId};
use cpl_items::sym::Sym;
use cpl_items::views::RecvHead;
use cpl_ty::ty::{StructId, TraitId, Ty};

/// What a check asks of the scope's impls.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum ImplAsk {
    ByTrait(TraitId),
    ByTraitHead(TraitId, Option<StructId>),
    Ranked(TraitId),
    Named(Sym),
    NamedFor(Sym, RecvHead),
    /// The traits with an impl whose head may fit the type.
    Traits(Ty),
    /// An implementation and its visibility change independently of its position.
    Decl(ImplId),
    Row(ImplId),
}

impl Show for ImplAsk {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        let ask = match self {
            ImplAsk::ByTrait(_) => "by_trait",
            ImplAsk::ByTraitHead(..) => "by_trait_head",
            ImplAsk::Ranked(_) => "ranked",
            ImplAsk::Named(_) => "named",
            ImplAsk::NamedFor(..) => "named_for",
            ImplAsk::Traits(_) => "traits",
            ImplAsk::Decl(_) => "decl",
            ImplAsk::Row(_) => "row",
        };
        out.field("ask", Val::Text(ask.to_string()));
    }
}

/// `impl_read((scope, ask))`: one lookup of the scope's `impls`.
pub(crate) struct ImplRead;
impl Query for ImplRead {
    type Key = (Scope, ImplAsk);
    type Value = Got;
    const NAME: &'static str = "impl_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, ask): &Self::Key) -> Result<Got, DbError> {
        let ix = db.get::<ImplsOf>(scope)?.0;
        Ok(match ask {
            ImplAsk::ByTrait(tr) => got(ix.by_trait(*tr).to_vec()),
            ImplAsk::ByTraitHead(tr, head) => got(ix.by_trait_head(*tr, *head).to_vec()),
            ImplAsk::Ranked(tr) => got(ix.ranked(*tr).to_vec()),
            ImplAsk::Named(name) => got(ix.named(*name).to_vec()),
            ImplAsk::NamedFor(name, head) => got(ix.named_for(*name, *head)),
            ImplAsk::Traits(t) => got(ix.traits_at(t)),
            ImplAsk::Decl(id) => {
                optional(ix.decls.get(id).map(|decl| (decl.clone(), ix.live(*id))))
            }
            ImplAsk::Row(k) => optional(ix.rows.get(k).copied()),
        })
    }
}

impl super::DbItems<'_> {
    pub(super) fn ask_impls<T: 'static>(&self, ask: ImplAsk) -> Option<&T> {
        self.cached::<ImplRead, _>(&self.impl_asks, ask)
            .and_then(Got::live)
    }

    pub(super) fn impl_ids(&self, ask: ImplAsk) -> &[ImplId] {
        self.ask_impls::<Vec<ImplId>>(ask)
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn impl_decl(&self, id: ImplId) -> &(ImplDecl, bool) {
        self.ask_impls(ImplAsk::Decl(id))
            .expect("missing impl declaration")
    }
}
