//! A check's reads of the scope's impl lookups, each a query cut off by value: a body that writes
//! a record changes the scope's impls, and reruns only the checks whose lookup it changed
//! (items.md I5).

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
    /// A trait's impls of one head, with their rows and whether a lookup finds each: what
    /// reading any one of them depends on.
    Group(TraitId, Option<StructId>),
    Row(ImplId),
}

/// The lookup an [`ImplAsk`] reads.
#[derive(Clone, PartialEq, Default)]
pub(crate) enum ImplPart {
    #[default]
    Gone,
    Ids(Vec<ImplId>),
    Traits(Vec<TraitId>),
    Rows(Vec<ImplDecl>),
    Group(Vec<(ImplId, ImplDecl, bool)>),
    Row(Option<usize>),
}

impl Eq for ImplPart {}

impl Show for ImplAsk {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        let ask = match self {
            ImplAsk::ByTrait(_) => "by_trait",
            ImplAsk::ByTraitHead(..) => "by_trait_head",
            ImplAsk::Ranked(_) => "ranked",
            ImplAsk::Named(_) => "named",
            ImplAsk::NamedFor(..) => "named_for",
            ImplAsk::Traits(_) => "traits",
            ImplAsk::Group(..) => "group",
            ImplAsk::Row(_) => "row",
        };
        out.field("ask", Val::Text(ask.to_string()));
    }
}

impl Show for ImplPart {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `impl_read((scope, ask))`: one lookup of the scope's `impls`.
pub(crate) struct ImplRead;
impl Query for ImplRead {
    type Key = (Scope, ImplAsk);
    type Value = ImplPart;
    const NAME: &'static str = "impl_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, ask): &Self::Key) -> Result<ImplPart, DbError> {
        let ix = db.get::<ImplsOf>(scope)?.0;
        Ok(match ask {
            ImplAsk::ByTrait(tr) => ImplPart::Ids(ix.by_trait(*tr).to_vec()),
            ImplAsk::ByTraitHead(tr, head) => ImplPart::Ids(ix.by_trait_head(*tr, *head).to_vec()),
            ImplAsk::Ranked(tr) => ImplPart::Ids(ix.ranked(*tr).to_vec()),
            ImplAsk::Named(name) => ImplPart::Ids(ix.named(*name).to_vec()),
            ImplAsk::NamedFor(name, head) => ImplPart::Rows(ix.named_for(*name, *head)),
            ImplAsk::Traits(t) => ImplPart::Traits(ix.traits_at(t)),
            ImplAsk::Group(tr, head) => ImplPart::Group(ix.group(*tr, *head)),
            ImplAsk::Row(k) => ImplPart::Row(ix.rows.get(k).copied()),
        })
    }
}
