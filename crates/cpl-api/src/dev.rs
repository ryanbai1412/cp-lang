//! The door of the case runner and `cpl-dev` (core.md §3d): the same workspace and snapshots as
//! every tool, plus what only a compiler developer asks of a build (an entry other than the top
//! level, traced runs, `@fast` bodies, an optimizer cut short, IR dumps, query logs and counts).
//! No shipped tool names it (`dev-uses` in `arch-allow.toml` is 0 outside `cpl-cases-bin`).
use crate::{Answer, Config, Snapshot, StdSource, Workspace};
use cpl_diag::FileId;
use cpl_driver::host;
use std::collections::BTreeMap;
use std::sync::Arc;

pub use cpl_base::log::Sink;
pub use cpl_base::tool::Root;
pub use cpl_driver::host::{
    file_roots, interactor, std_hash, Built, CheckOnly, CheckedBody, Checks, Diag, Dumped, Entry,
    Grown, IrStage, Judge, Passes, Program, Row, Sliced, Stop, Verdict,
};

/// What one build asks beyond the workspace's config.
#[derive(Clone, Debug)]
pub struct Build {
    pub entry: Entry,
    /// Its runs report the semantic events, for trace.
    pub events: bool,
    /// Every `@fast` fn runs its CP body, not its op.
    pub bodies: bool,
    /// Only the optimizer's first `n` transforms run (`--opt-limit`).
    pub opt_limit: Option<usize>,
    /// Built for this judge, not the workspace's (a case's own `JUDGE=MB`).
    pub judge: Option<Judge>,
}

impl Default for Build {
    fn default() -> Build {
        Build {
            entry: Entry::Program,
            events: false,
            bodies: false,
            opt_limit: None,
            judge: None,
        }
    }
}

impl Build {
    pub fn of(entry: Entry) -> Build {
        Build {
            entry,
            ..Build::default()
        }
    }
}

/// How a workspace's database runs its queries.
#[derive(Clone)]
pub struct DbSetup {
    /// `Db::each` on threads; without, in key order on the calling thread, so a query's own
    /// time never includes waiting on another (`cpl-dev perf`, check case.parallel-agree).
    pub threads: bool,
    /// Where every query logs (signals.md 4.2).
    pub log: Option<Arc<dyn Sink + Send + Sync>>,
}

impl Default for DbSetup {
    fn default() -> DbSetup {
        DbSetup {
            threads: true,
            log: None,
        }
    }
}

impl Workspace {
    /// [`Workspace::closed`] on a fork of one database per process whose std answers a small
    /// program already asked for, so a test making a workspace per case derives std once, not
    /// per case (the warm std cpl-driver's own tests share).
    pub fn closed_warm() -> Workspace {
        static WARM: std::sync::OnceLock<Workspace> = std::sync::OnceLock::new();
        WARM.get_or_init(|| warmed(Workspace::closed())).fork()
    }

    /// [`Workspace::disk`], warm as [`Workspace::closed_warm`] is.
    pub fn disk_warm() -> Workspace {
        static WARM: std::sync::OnceLock<Workspace> = std::sync::OnceLock::new();
        WARM.get_or_init(|| warmed(Workspace::disk())).fork()
    }

    /// Like [`Workspace::disk_warm`], with the checks of `cpl-dev --release`.
    pub fn disk_release_warm() -> Workspace {
        static WARM: std::sync::OnceLock<Workspace> = std::sync::OnceLock::new();
        WARM.get_or_init(|| {
            let config = Config::new(cpl_base::tool::World::Disk).with_checks(Checks::NONE);
            warmed(Workspace::new(config, StdSource::Embedded))
        })
        .fork()
    }

    /// [`Workspace::new`] on a database set up as `setup` asks.
    pub fn with_db(config: Config, std: StdSource, setup: DbSetup) -> Workspace {
        Workspace::on(host::db_with(setup.threads, setup.log), config, std)
    }
}

impl Snapshot {
    /// `root` built as `build` asks, or every diagnostic that stops it, in layer order.
    pub fn build(&self, root: &FileId, build: &Build) -> Answer<Result<Arc<Program>, Arc<[Diag]>>> {
        let key = self.key(root, build);
        self.ask(|db| host::program(db, &key))
    }

    /// `root`'s top level built as `build` asks, with the names its dumps label IR by.
    pub fn built(&self, root: &FileId, build: &Build) -> Answer<Built> {
        let key = self.key(root, build);
        self.ask(|db| Built::of(db, &key))
    }

    /// What `root`'s build as `build` asks says of it.
    pub fn verdict(&self, root: &FileId, build: &Build) -> Answer<Verdict> {
        Ok(Verdict::of(&self.build(root, build)?))
    }

    /// The answers query `name` holds once `root` is built as `build` asks, whether or not it
    /// builds; `Err` lists the queries that hold any, for a name none matches.
    pub fn query(
        &self,
        root: &FileId,
        build: &Build,
        name: &str,
    ) -> Answer<Result<Vec<Row>, Vec<&'static str>>> {
        let _ = self.build(root, build)?;
        self.ask(|db| host::rows(db, name))
    }

    /// Every lowering answer `root`'s build as `build` asks computed, whether or not it builds.
    pub fn lowered(&self, root: &FileId, build: &Build) -> Answer<String> {
        let key = self.key(root, build);
        self.ask(|db| host::lowered(db, &key))
    }

    /// Ranked and replaced impls for a program or for std alone.
    pub fn coherence(&self, root: Option<&FileId>) -> Answer<Result<String, Box<Diag>>> {
        self.ask(|db| host::coherence(db, root))
    }

    /// Every std fn's body lowered over std alone.
    pub fn lowered_std(&self) -> Answer<String> {
        self.ask(host::lowered_std)
    }

    /// Each std module and the diagnostics checking every one of its fns gives.
    pub fn std_unchecked(&self) -> Answer<Vec<(String, Vec<Diag>)>> {
        let config = self.config();
        self.ask(|db| host::std_unchecked(db, config.judge.as_ref(), config.checks))
    }

    /// `root` checked and no further (check.md 8, K0): its diagnostics, and the node types and
    /// names of its fn bodies and top-level items, with nothing lowered, linked or
    /// ownership-checked.
    pub fn check_only(&self, root: &FileId) -> Answer<CheckOnly> {
        let config = self.config();
        self.ask(|db| host::check_only(db, root, config.judge.clone(), config.checks))
    }

    /// How many answers each query has computed rather than taken from its memo, over the
    /// database's life: what each edit cost.
    pub fn computed(&self) -> Answer<BTreeMap<&'static str, usize>> {
        self.ask(host::computed)
    }

    /// How many keys each query has answered in the workspace's database.
    pub fn keys(&self) -> Answer<BTreeMap<&'static str, usize>> {
        self.ask(host::keys)
    }
}

/// `ws` once a small program's std answers are in it, and the program gone again.
fn warmed(mut ws: Workspace) -> Workspace {
    let file = FileId::new("warm.cp");
    let text: Arc<str> = "let xs = [3, 1, 2]\nprint(xs.len())\n".into();
    ws.apply(vec![crate::Change::SetText {
        file: file.clone(),
        text,
    }]);
    let snap = ws.snapshot();
    if let Some(f) = snap.file(&file) {
        let _ = f.diagnostics(crate::Depth::Full);
    }
    drop(snap);
    ws.apply(vec![crate::Change::Remove { file }]);
    ws
}
