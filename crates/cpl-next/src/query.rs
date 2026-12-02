//! Any query's held answers for a program (`cpl-next query`, signals.md 4.4): the program is
//! built first, so every query it needs holds its answers, and only those are shown.
use crate::facade::{Entry, Session};
use cpl_next_db::db::Row;

impl Session {
    /// The answers query `name` holds once `file` is built, whether or not it builds; `Err`
    /// lists the queries that hold any, for a name none matches.
    pub fn query(&self, file: &str, name: &str) -> Result<Vec<Row>, Vec<&'static str>> {
        let _ = self.program(file, &Entry::Program);
        let w = self.held();
        w.db.rows(name).ok_or_else(|| w.db.queries())
    }
}
