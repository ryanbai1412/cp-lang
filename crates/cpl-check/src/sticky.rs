//! What a body keeps for its answer while it is checked (check.md 5.1a).

use super::*;
use std::collections::BTreeMap;

/// The lambdas, ids, domains and added members a body's answer keeps.
pub(super) struct Sticky {
    /// The `Indexed` read each receiver type takes, by the type and the count of domain rows
    /// then (rows are only added): every `s[i]` of one type asks the same.
    pub(super) index_reads: super::IndexReads,
    /// The `Domain` and `Ordered` impls of each domain this check declares (R04.2).
    pub(super) dom_rows: cpl_items::decls::Rows,
    pub(super) lambdas: std::collections::BTreeMap<LambdaId, LambdaInfo>,
    /// Per table, the next id and how many the fn copy being checked has made.
    pub(super) made: [u32; 4],
    /// Per top-level item, what its statements have made of each table.
    pub(super) top_made: BTreeMap<cpl_base::ids::ItemNo, [u32; 4]>,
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
    /// What this checker's one body puts in fns' and globals' sets, written out as it closed:
    /// its answer's adds, which the program's sets union with every other body's (K6c).
    pub(super) adds: cpl_ty::ty::SetAdds,
    /// The `let`s bound to the `None` value: comparing one with a `?T` tests presence (R02.4.5).
    pub(super) none_lets: std::collections::BTreeSet<VarRef>,
    pub(super) ranges: BTreeMap<cpl_ty::ty::BodyRange, RangeInfo>,
    /// Each library const a body read: its row and its initializer, checked as its own body.
    pub(super) consts: BTreeMap<cpl_base::ids::ItemNo, (Local, TypedFn)>,
    /// What each top-level `let` is known to hold, which a body reads its name as (R04.4.24).
    pub(super) top_lets: BTreeMap<cpl_ty::ty::TopValueId, (i64, i64)>,
    /// The lambdas and set-passing calls this body made, written out as it closes.
    pub(super) records: (Vec<LambdaId>, Vec<AddedId>),
    /// The members this body gave fns' and globals' sets, which `adds` takes written out as
    /// it closes (`settle_records`).
    pub(super) body_adds: Adds,
}

impl Sticky {
    pub(super) fn new(checks: Checks) -> Sticky {
        Sticky {
            lambdas: Default::default(),
            index_reads: Default::default(),
            made: [0; 4],
            top_made: Default::default(),
            fn_at: ty::FnAt::Statements,
            added: Default::default(),
            domains: Domains::default(),
            fresh_eq: Vec::new(),
            dom_rows: Default::default(),
            checks_kept: checks,
            adds: Default::default(),
            none_lets: Default::default(),
            ranges: Default::default(),
            consts: Default::default(),
            top_lets: Default::default(),
            records: Default::default(),
            body_adds: Default::default(),
        }
    }
}
