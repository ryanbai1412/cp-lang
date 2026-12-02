//! The queries that work out the program's constants (structure.md change 1b): one library
//! const checked alone, and the runs that evaluate constant expressions (`crate::consts`).
use super::{declared, loaded, DbKeyed, Scope, Shared};
use cpl_next_base::build::Build;
use cpl_next_base::log::Topic;
use cpl_next_db::db::{Computing, DbError, Query};
use std::sync::Arc;

/// `const_value(root, c)`: library const `c` checked alone, whichever body reads it
/// (structure.md change 1b).
pub struct ConstValue;
impl Query for ConstValue {
    type Key = (Scope, Build, cpl_next_base::ids::ItemNo);
    type Value = Option<Shared<crate::check::ConstAnswer>>;
    const NAME: &'static str = "const_value";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, c): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let loaded = loaded(db, scope);
        let build = build.clone();
        let keyed = DbKeyed::alone(db, scope.clone(), &build);
        let values = keyed.values();
        let ids = crate::check::Ids::default();
        let checker = crate::checker(
            crate::CheckCx {
                d: &d,
                bodies: &loaded,
                consts: &values,
                keyed: &keyed,
            },
            build,
            &ids,
            None,
        );
        Ok(checker.finish_const(*c).map(|a| Shared(Arc::new(a))))
    }
}

/// `const_at(scope, build, tops, at)`: the value of the program's constant expression at `at`
/// (`consts::const_at`), read inside the runs working out `running`.
pub struct ConstAt;
impl Query for ConstAt {
    type Key = (
        Scope,
        Build,
        bool,
        Vec<crate::consts::Key>,
        cpl_next_base::ids::SourceId,
    );
    type Value = crate::consts::Value;
    const NAME: &'static str = "const_at";
    const STAGE: Topic = Topic::Run;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, running, at): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        crate::consts::const_at(db, scope, build, *tops, running, at)
    }
}

/// `run_top(run)`: a constant's run's top level, checked as one answer (`consts::run_top`).
pub(crate) struct RunTop;
impl Query for RunTop {
    type Key = crate::consts::RunKey;
    type Value = Shared<crate::check::BodyAnswer>;
    const NAME: &'static str = "run_top";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, run: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Shared(Arc::new(crate::consts::run_top(db, run)?)))
    }
}

/// `marked_run_top(run)`: a constant's run's top level lowered and marked
/// (`consts::marked_run_top`).
pub(crate) struct MarkedRunTop;
impl Query for MarkedRunTop {
    type Key = crate::consts::RunKey;
    type Value = Shared<crate::lower::Lowered>;
    const NAME: &'static str = "marked_run_top";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, run: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Shared(Arc::new(crate::consts::marked_run_top(db, run)?)))
    }
}

/// `const_batch(scope, build, tops)`: the constants and domain ends that read only each other,
/// worked out by one run (`consts::const_batch`).
pub struct ConstBatch;
impl Query for ConstBatch {
    type Key = (Scope, Build, bool);
    type Value = Arc<std::collections::BTreeMap<crate::consts::Key, crate::consts::Value>>;
    const NAME: &'static str = "const_batch";
    const STAGE: Topic = Topic::Run;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        Ok(Arc::new(crate::consts::const_batch(
            db, scope, build, *tops,
        )?))
    }
}

/// `const_reads(scope, key)`: the constants the one at `key` reads by name, at any depth
/// (`consts::const_reads`); a cycle of them grows from none.
pub struct ConstReads;
impl Query for ConstReads {
    type Key = (Scope, crate::consts::Key);
    type Value = Arc<std::collections::BTreeSet<crate::consts::Key>>;
    const NAME: &'static str = "const_reads";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, (scope, key): &Self::Key) -> Result<Self::Value, DbError> {
        Ok(Arc::new(crate::consts::const_reads(db, scope, key)?))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(Arc::default())
    }
}
