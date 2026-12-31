//! `decl_top_values`: the program's top-level values apart from the rest of `decls` (items.md I4c).

use crate::linked::Scope;
use cpl_base::log::Topic;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query, Shared};
use std::sync::Arc;

/// The program's top-level values, in `decls`' order.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct TopValuesOf(pub(super) Vec<cpl_items::decls::TopValue>);

impl Show for TopValuesOf {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("top_values", self.0.len());
    }
}

/// `decl_top_values(scope)`: `decls`' top-level values, cut off by value, apart from
/// `decl_basics` so a check that reads only domains stands through an added `let` (items.md I4c).
pub(crate) struct TopValues;
impl Query for TopValues {
    type Key = Scope;
    type Value = Shared<TopValuesOf>;
    const NAME: &'static str = "decl_top_values";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let d = crate::front::queries::declared(db, scope)?;
        Ok(Shared(Arc::new(TopValuesOf(d.top_values.to_vec()))))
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

/// The top-level value a name binds, the last one bound under it.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct TopValueNamed(pub(super) Option<cpl_items::decls::TopValue>);

impl Eq for TopValueNamed {}

impl Show for TopValueNamed {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `top_value_read((scope, name))`: the value `name` binds at the program's top level, cut off
/// by value, so a body reads only the top-level values it names (items.md I4c).
pub(crate) struct TopValueRead;
impl Query for TopValueRead {
    type Key = (Scope, TopName);
    type Value = TopValueNamed;
    const NAME: &'static str = "top_value_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, name): &Self::Key) -> Result<TopValueNamed, DbError> {
        let values = db.get::<TopValues>(scope)?.0;
        let v = cpl_items::decls::top_value(&values.0, name.0);
        Ok(TopValueNamed(v.cloned()))
    }
}
