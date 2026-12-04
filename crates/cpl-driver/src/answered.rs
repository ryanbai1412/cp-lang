//! A db answer read where the reader can only answer plain data (check api.no-swallowed-db).
//!
//! A `DbError` is a cycle through a query that may not read itself, or a table holding another
//! type. The query that meets one fails with it, every query reading that one fails too (`?`),
//! and the request reports it as an internal diagnostic (`Diag::internal`). A reader whose
//! contract answers plain data (a check's view: `Keyed`, `Bodies`, `Lines`, `LendSigs`; one
//! name's hover; a file's text) can't return the error, so it reads the failed answer as its
//! none here, which says so in the log (`query` topic, `db.unread`): the default is never
//! silent. Every other reader propagates the error. Cancellation is no `DbError`: a cancelled
//! read unwinds (`cpl_db::Cancelled`) past all of these.
use cpl_db::db::{Db, DbError};

/// `got`, or `T`'s default where it failed, said in the log.
#[track_caller]
pub(crate) fn answered<T: Default>(db: &Db, got: Result<T, DbError>) -> T {
    answered_or(db, got, T::default())
}

/// `got`, or `none` where it failed, said in the log with the reader's place.
#[track_caller]
pub(crate) fn answered_or<T>(db: &Db, got: Result<T, DbError>, none: T) -> T {
    match got {
        Ok(v) => v,
        Err(e) => {
            let at = std::panic::Location::caller();
            cpl_base::ev!(
                db.log(),
                Query,
                Info,
                "db.unread",
                error = e.to_string(),
                reader = format!("{}:{}", at.file(), at.line())
            );
            none
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_base::log::{Event, Level, Sink, Topic};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Kept(Mutex<Vec<String>>);

    impl Sink for Kept {
        fn on(&self, topic: Topic, _: Level, _: Option<&str>) -> bool {
            topic == Topic::Query
        }
        fn emit(&self, e: &Event<'_>) {
            let fields: Vec<String> = (e.fields.iter()).map(|(k, v)| format!("{k}={v}")).collect();
            let line = format!("{} {}", e.what, fields.join(" "));
            self.0.lock().unwrap().push(line);
        }
    }

    /// A failed answer read as a default says so, with the error and the reader's place; an
    /// answer reads as itself and says nothing.
    #[test]
    fn a_failed_answer_read_as_none_is_said_in_the_log() {
        let kept = Arc::new(Kept::default());
        let db = Db::logged(kept.clone());
        let cycle = DbError::Cycle {
            query: "body",
            key: "f".into(),
        };
        assert_eq!(answered::<Option<u32>>(&db, Ok(Some(3))), Some(3));
        assert_eq!(kept.0.lock().unwrap().len(), 0);
        assert_eq!(answered::<Option<u32>>(&db, Err(cycle)), None);
        let table = DbError::Table { of: "items" };
        assert_eq!(answered_or(&db, Err(table), 7), 7);
        let said = kept.0.lock().unwrap().clone();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with("db.unread error=query body(f) reads its own answer reader="));
        assert!(said[0].contains("answered.rs:"), "{said:?}");
        assert!(said[1].contains("error=the table of items holds another type"));
    }
}
