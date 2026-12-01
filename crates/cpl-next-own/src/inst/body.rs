//! A walk's state inside the one instance it is walking, reset whole per instance so nothing
//! one instance learns leaks into the next.
use crate::shape::Stage;
use crate::{Pl, Root};
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::Place;
use std::collections::{BTreeMap, BTreeSet};

/// What a walk knows inside the one instance it is walking; reset whole per instance.
pub(crate) struct Body<T: Stage> {
    /// Each local's provenance: the places its value lends (R6).
    pub lent: BTreeMap<Root, BTreeSet<Pl>>,
    /// A lender's cell and the root of the place it is a cell of: `b[0] = x` stores into `b`.
    pub cell_of: BTreeMap<Root, Root>,
    pub moved: BTreeSet<Pl>,
    /// Block nesting while walking, and each binding's scope path and order.
    pub scopes: Vec<u32>,
    pub decl: BTreeMap<Root, (Vec<u32>, u32)>,
    /// Temps bound to an integer literal: a cell lent at one is that element (R05.8.2).
    pub consts: BTreeMap<usize, i64>,
    /// Pairs of locals a condition the walk is inside proved unequal (`if i != j`).
    pub ne: Vec<(Root, Root)>,
    /// What each binding of a heap value borrows: written while it is used is E0602 (a fn
    /// value's captures are not frozen, R10).
    pub frozen: BTreeMap<Root, BTreeSet<Pl>>,
    /// A binding a pattern bound from an enum's payload, and that place: the binding is its
    /// copy, so writing the place leaves it as it was (R05.3.2).
    pub payloads: BTreeMap<Root, BTreeSet<Pl>>,
    /// A write to what a binding borrows, said if that binding is used later (E0602).
    pub pending: Vec<(Root, u32, Msg)>,
    /// A binding built as a struct from fields of a lent binding, and each such field with the
    /// site it is passed at: the struct borrows them (R05.4.4), which E0602 says.
    pub built: BTreeMap<Root, Vec<(Pl, u32)>>,
    /// Parameters of a type parameter's type the fn stores where they outlive the call.
    pub kept: BTreeSet<usize>,
    /// The locals holding one of this fn's fn-valued parameters, which it can call but not keep.
    pub closure_params: BTreeSet<usize>,
    /// A local bound to a closure: its instance and the places it captures, in order.
    pub caps: BTreeMap<Root, (usize, Vec<Place<T>>)>,
    /// A temp the lowering spilled a whole binding into, and that binding.
    pub spilled: BTreeMap<Root, Pl>,
    /// Temps holding an element read out by a call that declares no `lends`.
    pub elems: BTreeSet<Root>,
    /// Temps holding storage a call made, owned by no binding: they die with their statement.
    pub made: BTreeSet<Root>,
    /// Bindings last given a value holding lends that no call made: a view of one views what it
    /// holds (R05.3.6).
    pub holds: BTreeSet<Root>,
    /// Bindings last given a lent value whole: they re-lend it and own nothing to write through
    /// (R05.3.8).
    pub relent: BTreeSet<Root>,
}

// By hand: `derive` would ask `T: Default`, which no field needs.
impl<T: Stage> Body<T> {
    /// Joins the lends another way leaves pending: one per root, the first way's kept.
    pub fn join_pending(&mut self, from: Vec<(Root, u32, Msg)>) {
        for x in from {
            if !self.pending.iter().any(|y| y.0 == x.0) {
                self.pending.push(x);
            }
        }
    }
}

impl<T: Stage> Default for Body<T> {
    fn default() -> Self {
        Body {
            lent: Default::default(),
            cell_of: Default::default(),
            moved: Default::default(),
            decl: Default::default(),
            consts: Default::default(),
            ne: Default::default(),
            scopes: Default::default(),
            pending: Default::default(),
            frozen: Default::default(),
            built: Default::default(),
            payloads: Default::default(),
            kept: Default::default(),
            caps: Default::default(),
            spilled: Default::default(),
            elems: Default::default(),
            made: Default::default(),
            closure_params: Default::default(),
            holds: Default::default(),
            relent: Default::default(),
        }
    }
}
