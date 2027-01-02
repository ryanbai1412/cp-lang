//! `decl_top_values`: the program's top-level values apart from the rest of `decls` (items.md I4c).

use crate::linked::Scope;
use cpl_base::log::Topic;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query, Shared};
use cpl_items::decls::TopValue;
use cpl_items::sym::SymMap;
use cpl_ty::ty::TopValueId;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The program's top-level values, in `decls`' order.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct TopValuesOf(pub(super) Vec<cpl_items::decls::TopValue>);

impl Show for TopValuesOf {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("top_values", self.0.len());
    }
}

/// Top-level checking allocates every slot in source order. Body checks
/// select the slots they read, including shadowed bindings of the same name.
#[derive(Default, PartialEq)]
pub(crate) struct Slots {
    pub(super) values: Vec<TopValue>,
    names: SymMap<Vec<usize>>,
    ids: BTreeMap<TopValueId, usize>,
}

impl Show for Slots {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("top_values", self.values.len());
    }
}

/// `decl_top_values(scope)`: `decls`' top-level values, cut off by value, apart from
/// `decl_basics` so a check that reads only domains stands through an added `let` (items.md I4c).
pub(crate) struct TopValues;
impl Query for TopValues {
    type Key = Scope;
    type Value = Shared<Slots>;
    const NAME: &'static str = "decl_top_values";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let d = crate::front::queries::declared(db, scope)?;
        let mut slots = Slots {
            values: d.top_values.to_vec(),
            ..Slots::default()
        };
        for (i, value) in slots.values.iter().enumerate() {
            slots.names.entry(value.name).or_default().push(i);
            slots.ids.entry(value.id).or_insert(i);
        }
        Ok(Shared(Arc::new(slots)))
    }
}

/// A name a check reads the program's top-level value of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TopName(pub(super) cpl_items::sym::Sym);

impl Show for TopName {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("name", cpl_base::log::Val::Text(format!("{:?}", self.0)));
    }
}

/// A single top-level value read by id.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct TopValueNamed(pub(super) Option<cpl_items::decls::TopValue>);

impl Show for TopValueNamed {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `top_value_read((scope, name))`: the values `name` binds at the program's top level, cut off
/// by value, so a body reads only the top-level values it names (items.md I4c).
pub(crate) struct TopValueRead;
impl Query for TopValueRead {
    type Key = (Scope, TopName);
    type Value = TopValuesOf;
    const NAME: &'static str = "top_value_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, name): &Self::Key) -> Result<TopValuesOf, DbError> {
        let values = db.get::<TopValues>(scope)?.0;
        Ok(TopValuesOf(
            values
                .names
                .get(&name.0)
                .into_iter()
                .flatten()
                .map(|&i| values.values[i].clone())
                .collect(),
        ))
    }
}

/// A top-level value a check that does not read the top level names by id.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TopAt(pub(super) cpl_ty::ty::TopValueId);

impl Show for TopAt {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("id", cpl_base::log::Val::Text(format!("{:?}", self.0)));
    }
}

/// `top_value_at((scope, id))`: the top-level value `id` names, cut off by value, so a body
/// checked without the top level reads only the values it names (items.md I4c).
pub(crate) struct TopValueAt;
impl Query for TopValueAt {
    type Key = (Scope, TopAt);
    type Value = TopValueNamed;
    const NAME: &'static str = "top_value_at";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, at): &Self::Key) -> Result<TopValueNamed, DbError> {
        let values = db.get::<TopValues>(scope)?.0;
        Ok(TopValueNamed(
            values.ids.get(&at.0).map(|&i| values.values[i].clone()),
        ))
    }
}
