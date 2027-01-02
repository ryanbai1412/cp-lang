//! An item's marks, the modules contributing to each search, and the
//! ordered answer a body reads. Keep row order until the S4a order audit.
use super::*;
use cpl_items::decls::{Candidate, Mark, MarkBuckets, MarkKey, MarkMatches};

struct ItemMarks;
impl Query for ItemMarks {
    type Key = (Scope, ItemId);
    type Value = Arc<[Mark]>;
    const NAME: &'static str = "item_marks";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let sig = db.get::<SignatureOf>(key)?.0;
        let mut marks = Vec::new();
        for (f, fd, facts) in &sig.fns {
            Mark::publish(*f, fd, facts, &mut marks);
        }
        Ok(marks.into())
    }
}

/// Each layer publishes its own additions. Program-generated rows may
/// share a signature with a library function, so keep only new rows.
pub(crate) struct MarksOf;
impl Query for MarksOf {
    type Key = Scope;
    type Value = Shared<MarkBuckets>;
    const NAME: &'static str = "marks";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let mut marks = Vec::new();
        let items = match scope.base() {
            None => &lib.items,
            Some(_) => &db.get::<ProgramSignatureItems>(scope)?,
        };
        for item in items {
            let rows = db.get::<ItemMarks>(&(scope.clone(), item.clone()))?;
            marks.extend_from_slice(&rows);
        }
        if marks.is_empty() {
            return Ok(Shared(Arc::default()));
        }
        // The item map is ordered by name. Both layers must instead
        // follow row order, with the shared library prefix read once.
        let std = &lib.facts.order.fns;
        let program;
        let rows = if scope.base().is_some() {
            program = db.get::<ItemRowsOf>(scope)?.0;
            &program.fns()[std.len()..]
        } else {
            std.as_slice()
        };
        let order: BTreeMap<_, _> = rows.iter().enumerate().map(|(i, &f)| (f, i)).collect();
        marks.retain(|m| order.contains_key(&m.f));
        marks.sort_by_key(|m| order[&m.f]);
        let mut buckets = MarkBuckets::default();
        for mark in marks {
            buckets.add(mark);
        }
        Ok(Shared(Arc::new(buckets)))
    }
}

/// Route a search to just the modules with matching declarations.
struct MarkHomes;
impl Query for MarkHomes {
    type Key = (Scope, MarkKey);
    type Value = Arc<[ModRef]>;
    const NAME: &'static str = "mark_homes";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, key): &Self::Key) -> Result<Self::Value, DbError> {
        let buckets = db.get::<MarksOf>(scope)?.0;
        let rows = buckets.get(*key);
        if rows.is_empty() {
            return Ok(Arc::default());
        }
        let modules = scope.module_map(db)?;
        let homes: BTreeSet<_> = rows.iter().map(|r| r.home).collect();
        Ok(homes
            .into_iter()
            .map(|m| modules.keys()[m.0].clone())
            .collect())
    }
}

/// A rank belongs to one search. An edit to any other bucket leaves it equal.
struct ModIndex;
impl Query for ModIndex {
    type Key = (Scope, ModRef, MarkKey);
    type Value = Vec<(usize, Candidate)>;
    const NAME: &'static str = "mod_index";
    const STAGE: Topic = Topic::Decls;
    fn compute(
        db: &Computing<Self>,
        (scope, module, key): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let Some(m) = scope.module_map(db)?.position(module) else {
            return Ok(Vec::new());
        };
        let buckets = db.get::<MarksOf>(scope)?.0;
        Ok(buckets
            .get(*key)
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, row)| row.home == m)
            .collect())
    }
}

/// Merge just the matching modules of each layer in declaration order.
pub(crate) struct Lookup;
impl Query for Lookup {
    type Key = (Scope, MarkKey);
    type Value = MarkMatches;
    const NAME: &'static str = "mark_lookup";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, key): &Self::Key) -> Result<Self::Value, DbError> {
        let mut found = match scope.base() {
            None => MarkMatches::default(),
            Some(base) => db.get::<Self>(&(base, *key))?,
        };
        let mut hits = Vec::new();
        let homes = db.get::<MarkHomes>(&(scope.clone(), *key))?;
        for home in homes.iter() {
            hits.extend(db.get::<ModIndex>(&(scope.clone(), home.clone(), *key))?);
        }
        hits.sort_by_key(|(rank, _)| *rank);
        let rows: Vec<_> = hits.into_iter().map(|(_, row)| row).collect();
        found.extend(&rows);
        Ok(found)
    }
}
