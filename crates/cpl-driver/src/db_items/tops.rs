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
