//! A program in a database of its own, built and dumped as `cpl` and `cpl-dev` build it.
use super::*;
use crate::host::{BuildKey, Built, Entry, Program, Row};
use cpl_base::tool::World;
use cpl_diag::Diagnostic;

/// `src` as the program in a database of its own on std, built as `cpl` builds it.
pub(crate) struct Opened {
    db: Db,
    key: BuildKey,
}

impl Opened {
    pub(crate) fn new(src: &str) -> Opened {
        let (db, root) = alone(src, &Roots::std());
        Opened::on(db, root)
    }

    /// [`Opened::new`] in a fresh database whose every query logs to `log`.
    pub(crate) fn logged(src: &str, log: Arc<dyn cpl_base::log::Sink + Send + Sync>) -> Opened {
        let db = host::db_with(true, Some(log));
        host::set_std(&db, &host::std_texts(None)).unwrap();
        let root = FileId::new(PROGRAM);
        host::set_file(&db, &root, src.into(), World::Closed).unwrap();
        Opened::on(db, root)
    }

    fn on(db: Db, root: FileId) -> Opened {
        let key = BuildKey {
            root,
            events: false,
            bodies: false,
            judge: None,
            checks: Checks::CHECKED,
            entry: Entry::Program,
            opt_limit: None,
        };
        Opened { db, key }
    }

    pub(crate) fn with_checks(self, checks: Checks) -> Opened {
        let key = BuildKey { checks, ..self.key };
        Opened { key, ..self }
    }

    pub(crate) fn program(&self) -> Result<Arc<Program>, Arc<[Diag]>> {
        host::program(&self.db, &self.key)
    }

    /// How many answers query `name` computed in this database.
    pub(crate) fn computed(&self, name: &str) -> usize {
        self.db.computed().get(name).copied().unwrap_or(0)
    }

    pub(crate) fn built(&self) -> Built {
        Built::of(&self.db, &self.key)
    }

    /// The diagnostics that stop the program, but those of linking it.
    pub(crate) fn typed(&self) -> Vec<Diagnostic> {
        let all = self
            .program()
            .err()
            .unwrap_or_else(|| Arc::from(Vec::new()));
        (all.iter())
            .filter(|d| d.stage != Stage::Link)
            .map(Diag::diagnostic)
            .collect()
    }

    pub(crate) fn units(&self, judge: Option<&Judge>) -> (Vec<Unit>, Vec<Diag>) {
        host::units(&self.db, &self.key.root, judge, self.key.checks)
    }

    /// The answers query `name` holds once the program is built.
    pub(crate) fn query(&self, name: &str) -> Result<Vec<Row>, Vec<&'static str>> {
        let _ = self.program();
        host::rows(&self.db, name)
    }
}
