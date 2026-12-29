//! What a body keeps for its answer while it is checked (check.md 5.1a).

use super::*;
use std::collections::BTreeMap;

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
    /// What this body puts in a parameter's set: the answer's adds until sets are answers (K6c).
    pub(super) param_adds: BTreeMap<(FnId, usize), Vec<Member>>,
    /// What the top level and each body put in a global's set (`SetTy::Global`).
    pub(super) global_adds: BTreeMap<(usize, usize), Vec<Member>>,
    /// The `let`s bound to the `None` value: comparing one with a `?T` tests presence (R02.4.5).
    pub(super) none_lets: std::collections::BTreeSet<VarRef>,
    pub(super) ranges: BTreeMap<cpl_ty::ty::BodyRange, RangeInfo>,
    /// Each library const a body read: its row and its initializer, checked as its own body.
    pub(super) consts: BTreeMap<cpl_base::ids::ItemNo, (Local, TypedFn)>,
    /// What each top-level `let` is known to hold, which a body reads its name as (R04.4.24).
    pub(super) top_lets: BTreeMap<cpl_ty::ty::TopValueId, (i64, i64)>,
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
            param_adds: Default::default(),
            global_adds: Default::default(),
            none_lets: Default::default(),
            ranges: Default::default(),
            consts: Default::default(),
            top_lets: Default::default(),
        }
    }
}
