//! What a body keeps for its answer while it is checked (check.md 5.1a).

use super::*;

/// The lambdas, ids, domains and added members a body's answer keeps.
pub(super) struct Sticky {
    /// The `Domain` and `Ordered` impls of each domain this check declares (R04.2).
    pub(super) dom_rows: cpl_items::decls::Rows,
    pub(super) lambdas: std::collections::BTreeMap<LambdaId, LambdaInfo>,
    /// Each lambda's, local domain's and range's id, by the copy of the fn it sits in and its
    /// place among that copy's: a body checked alone names them as the whole program's does.
    pub(super) ids: Ids,
    /// Per table, the next id and how many the fn copy being checked has made.
    pub(super) made: [u32; 4],
    /// The fn being checked's place among its item's fns, for the keys of its domains.
    pub(super) fn_at: ty::FnAt,
    /// `SetTy::AddedAt(i)`'s call and the slot of the set it passes there.
    pub(super) added: std::collections::BTreeMap<AddedId, (FnRef, usize)>,
    pub(super) domains: Domains,
    /// A body domain and the result's `domain C` it was returned as, which it then stands for;
    /// or a result's `domain C` and the domain its caller bound it to (R02.9.3).
    pub(super) fresh_eq: Vec<(DomId, DomId)>,
    /// The checks kept where the code being checked is (R09.4).
    pub(super) checks_kept: Checks,
}

impl Sticky {
    pub(super) fn new(ids: Ids, checks: Checks) -> Sticky {
        Sticky {
            lambdas: Default::default(),
            ids,
            made: [0; 4],
            fn_at: ty::FnAt::Statements,
            added: Default::default(),
            domains: Domains::default(),
            fresh_eq: Vec::new(),
            dom_rows: Default::default(),
            checks_kept: checks,
        }
    }
}
