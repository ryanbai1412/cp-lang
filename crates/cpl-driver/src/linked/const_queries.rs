//! The queries that work out the program's constants (structure.md change 1b): one library
//! const checked alone, and the runs that evaluate constant expressions (`crate::consts`).
use super::{Scope, Shared};
use cpl_base::build::Build;
use cpl_base::ids::ItemNo;
use cpl_base::log::Topic;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// `const_value(root, c)`: library const `c` checked alone, whichever body reads it
/// (structure.md change 1b).
pub struct ConstValue;
impl Query for ConstValue {
    type Key = (Scope, Build, cpl_base::ids::ItemNo);
    type Value = Option<Shared<crate::check::ConstAnswer>>;
    const NAME: &'static str = "const_value";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, c): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        // Each frame holds only direct reads. A back edge has no answer,
        // just like read_cycle, so the checker diagnoses it at the use.
        let mut pending = vec![(*c, Inputs::default())];
        let mut known = BTreeMap::new();
        known.insert(*c, None);
        while let Some((id, inputs)) = pending.last_mut() {
            let key = (scope.clone(), build.clone(), *id, inputs.clone());
            match db.get::<ConstStep>(&key)? {
                Ok(answer) => {
                    known.insert(*id, answer);
                    pending.pop();
                }
                Err(next) => {
                    if let Some(answer) = known.get(&next) {
                        inputs.0.insert(next, answer.clone());
                    } else {
                        known.insert(next, None);
                        pending.push((next, Inputs::default()));
                    }
                }
            }
        }
        Ok(known.remove(c).flatten())
    }
}

type Answer = Option<Shared<crate::check::ConstAnswer>>;

#[derive(Clone, Default, PartialEq, Eq)]
struct Inputs(BTreeMap<ItemNo, Answer>);

// An initializer normally has one set of inputs. Index by their names
// and compare the shared answers for equality across edits.
impl std::hash::Hash for Inputs {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for id in self.0.keys() {
            id.hash(state);
        }
    }
}

impl Show for Inputs {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.0.keys().copied().collect::<Vec<_>>().show(names, out);
    }
}

pub(super) struct Initializer<'a> {
    inputs: &'a Inputs,
    missing: OnceLock<ItemNo>,
}

impl Initializer<'_> {
    pub(super) fn read(&self, id: ItemNo) -> Option<Arc<crate::check::ConstAnswer>> {
        match self.inputs.0.get(&id) {
            Some(answer) => answer.as_ref().map(|a| a.0.clone()),
            None => {
                self.missing.get_or_init(|| id);
                None
            }
        }
    }
}

/// Cache each attempt across roots. Only a complete check contributes
/// diagnostics, since a missing input reads as a cycle during discovery.
struct ConstStep;
impl Query for ConstStep {
    type Key = (Scope, Build, ItemNo, Inputs);
    type Value = Result<Answer, ItemNo>;
    const NAME: &'static str = "const_step";
    const STAGE: Topic = Topic::Check;
    fn compute(
        db: &Computing<Self>,
        (scope, build, c, inputs): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let init = Initializer {
            inputs,
            missing: OnceLock::new(),
        };
        let mut keyed = super::DbKeyed::alone(db, scope.clone(), build);
        keyed.by_key = true;
        keyed.initializer = Some(&init);
        let answer = super::check_inside(keyed, build, |checker| checker.finish_const(*c));
        Ok(match init.missing.into_inner() {
            Some(id) => Err(id),
            None => Ok(answer.map(|a| Shared(Arc::new(a)))),
        })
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
        cpl_base::ids::SourceId,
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
