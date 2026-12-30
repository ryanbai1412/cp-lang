//! The queries a build's program is made in, one per stage (core-plan.md M).

use super::BuildKey;
use crate::Diag;
use cpl_base::build::Build;
use cpl_base::log::Topic;
use cpl_db::db::{Computing, DbError, Query};
use std::sync::Arc;

/// A stage's answer for a build, or every diagnostic that stops it. Two are the same answer
/// only as the same allocation, like [`Built`].
pub(crate) struct Staged<T>(pub Result<Arc<T>, Arc<[Diag]>>);

impl<T> Clone for Staged<T> {
    fn clone(&self) -> Self {
        Staged(self.0.clone())
    }
}

impl<T> PartialEq for Staged<T> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Ok(a), Ok(b)) => Arc::ptr_eq(a, b),
            (Err(a), Err(b)) => Arc::ptr_eq(a, b),
            (Ok(_), Err(_)) | (Err(_), Ok(_)) => false,
        }
    }
}

impl<T> Eq for Staged<T> {}

impl BuildKey {
    /// The key of the link and canonical answers this build's program reads: the optimizer's
    /// limit and `@fast` bodies come after them.
    pub(super) fn staged(&self) -> BuildKey {
        BuildKey {
            bodies: false,
            opt_limit: None,
            ..self.clone()
        }
    }
    pub(super) fn build(&self) -> Build {
        Build {
            judge: self.judge.clone(),
            checks: self.checks,
            entry: self.entry.clone(),
        }
    }
}

fn staged<T>(r: Result<T, Vec<Diag>>) -> Staged<T> {
    Staged(r.map(Arc::new).map_err(Arc::from))
}

/// `link(BuildKey)`: the root file checked, linked and lowered by ownership. Its key never
/// has an optimizer limit or `@fast` bodies (`BuildKey::staged`).
pub(crate) struct Link;
impl Query for Link {
    type Key = BuildKey;
    type Value = Staged<crate::staged::Linkage>;
    const NAME: &'static str = "link";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, job: &BuildKey) -> Result<Self::Value, DbError> {
        Ok(staged(crate::staged::link(
            db,
            &job.root,
            job.events,
            &job.build(),
        )))
    }
}

/// `own_lower(BuildKey)`: `link`'s program lowered by ownership.
pub(crate) struct OwnLower;
impl Query for OwnLower {
    type Key = BuildKey;
    type Value = Staged<crate::staged::Owned>;
    const NAME: &'static str = "own_lower";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, job: &BuildKey) -> Result<Self::Value, DbError> {
        Ok(Staged(
            (db.get::<Link>(job)?.0).map(|l| Arc::new(crate::staged::owned(l))),
        ))
    }
}

/// `canonical(BuildKey)`: `own_lower`'s program canonicalized, with its events where the key
/// asks.
pub(crate) struct Canonical;
impl Query for Canonical {
    type Key = BuildKey;
    type Value = Staged<crate::staged::Canonical>;
    const NAME: &'static str = "canonical";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, job: &BuildKey) -> Result<Self::Value, DbError> {
        Ok(match db.get::<OwnLower>(job)?.0 {
            Ok(o) => staged(crate::staged::canonicalized(db, &o, job.events)),
            Err(ds) => Staged(Err(ds)),
        })
    }
}
