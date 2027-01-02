//! The workspace, its revisions and the snapshots tools ask (core.md §3). One writer: `apply`
//! sets the database's inputs inside `Db::write`, which first cancels and waits out every
//! reader; a snapshot asks under a `Db::lease`, so no answer mixes two revisions, and a
//! snapshot older than the last `apply` answers `Cancelled` instead of the newer inputs.
use crate::{Answer, LineIndex, ProgramApi};
use cpl_base::build::{Checks, Judge};
use cpl_base::tool::{Fold, OutlineItem, World};
use cpl_db::db::{Cancelled, Db, DbError};
use cpl_diag::lint::Level;
use cpl_diag::{Diagnostic, FileId, Span};
use cpl_driver::host;
use cpl_driver::Stage;
use cpl_fmt::{FormatError, Style};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};

mod lint;
mod rename;
pub use rename::{Edit, RenameError};

/// How many changes a workspace has taken: each `apply` makes one more.
pub type Revision = u64;

/// One change to a workspace's inputs.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub enum Change {
    SetText { file: FileId, text: Arc<str> },
    Remove { file: FileId },
}

/// Where std's texts come from; read once, in `Workspace::new`, never per query.
#[derive(Clone, Debug)]
pub enum StdSource {
    Embedded,
    Dir(PathBuf),
}

/// What every answer of a workspace is built for (core.md §3a).
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct Config {
    /// Where the libraries a file `use`s are found.
    pub world: World,
    pub checks: Checks,
    /// The judge a program is built for; the tool resolves which (a flag, a project file).
    pub judge: Option<Judge>,
}

impl Config {
    /// Built for no judge, keeping every check, its libraries found in `world`.
    pub fn new(world: World) -> Config {
        Config {
            world,
            checks: Checks::CHECKED,
            judge: None,
        }
    }

    /// This config built for the judge `name`, whose memory limit is `memory_mb`.
    pub fn with_judge(self, name: &str, memory_mb: u64) -> Config {
        let judge = Some(Judge {
            name: name.into(),
            memory_mb,
        });
        Config { judge, ..self }
    }

    pub fn with_checks(self, checks: Checks) -> Config {
        Config { checks, ..self }
    }
}

/// How far `FileApi::diagnostics` checks (features/diagnostics.md 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// What the parser rejects.
    Syntax,
    /// Every layer through ownership checking.
    Full,
}

/// The files a tool edits and the compiler's answers on them, kept warm across edits.
pub struct Workspace {
    db: Arc<Db>,
    config: Config,
    files: BTreeMap<FileId, Arc<str>>,
    /// Each file's layout and lints: the `[fmt]` and `[lints]` of the `cp.toml` nearest it on disk, read when its text
    /// is set, as its libraries are; the defaults in a closed world.
    settings: BTreeMap<FileId, ProjectSettings>,
    /// The library files read from disk for the files' `use`s, read again on each `apply`.
    read: Vec<FileId>,
    revision: Revision,
    /// The revision whose inputs the database holds, set while no reader runs.
    committed: Arc<AtomicU64>,
    /// The last error setting an input: a compiler bug every answer reports.
    fault: Option<Diagnostic>,
}

impl Workspace {
    /// No files; every answer is built for `config`, std comes from `std`.
    pub fn new(config: Config, std: StdSource) -> Workspace {
        Workspace::on(host::db(), config, std)
    }

    /// [`Workspace::new`] on the database `db`.
    pub(crate) fn on(db: Db, config: Config, std: StdSource) -> Workspace {
        let texts = host::std_texts(match &std {
            StdSource::Embedded => None,
            StdSource::Dir(dir) => Some(dir),
        });
        let db = Arc::new(db);
        let fault = db.write(|db| host::set_std(db, &texts)).err();
        Workspace {
            db,
            config,
            files: BTreeMap::new(),
            settings: BTreeMap::new(),
            read: Vec::new(),
            revision: 0,
            committed: Arc::default(),
            fault: fault.as_ref().map(host::internal),
        }
    }

    /// No files; nothing outside the workspace is read (the browser's world).
    pub fn closed() -> Workspace {
        Workspace::new(Config::new(World::Closed), StdSource::Embedded)
    }

    /// No files yet; a `use` reads the folders `cp.toml` and `lib.toml` name, on disk (the CLI's
    /// world). The library files are read by `apply`, never while answering.
    pub fn disk() -> Workspace {
        Workspace::new(Config::new(World::Disk), StdSource::Embedded)
    }

    /// Applies `changes` in order, as one revision.
    pub fn apply(&mut self, changes: Vec<Change>) -> Revision {
        self.revision += 1;
        for c in &changes {
            match c {
                Change::SetText { file, text } => {
                    if self.config.world == World::Disk {
                        let settings = settings_of(std::path::Path::new(file.path()));
                        self.settings.insert(file.clone(), settings);
                    }
                    self.files.insert(file.clone(), text.clone());
                }
                Change::Remove { file } => {
                    self.settings.remove(file);
                    self.files.remove(file);
                }
            }
        }
        let (revision, world, committed) = (self.revision, self.config.world, &self.committed);
        let roots: Vec<FileId> = self.files.keys().cloned().collect();
        let again = std::mem::take(&mut self.read);
        let set = self.db.write(|db| -> Result<Vec<FileId>, DbError> {
            committed.store(revision, SeqCst);
            for c in changes {
                match c {
                    Change::SetText { file, text } => host::set_file(db, &file, text, world)?,
                    Change::Remove { file } => host::remove_file(db, &file)?,
                }
            }
            match world {
                World::Disk => host::read_libraries(db, &roots, &again),
                World::Closed => Ok(Vec::new()),
            }
        });
        match set {
            Ok(read) => self.read = read,
            Err(e) => self.fault = Some(host::internal(&e)),
        }
        self.revision
    }

    /// An independent copy: the same files on a fork of this one's database, every answer it
    /// already holds kept (`Db::fork`).
    pub(crate) fn fork(&self) -> Workspace {
        Workspace {
            db: Arc::new(self.db.fork()),
            config: self.config.clone(),
            files: self.files.clone(),
            settings: self.settings.clone(),
            read: self.read.clone(),
            revision: self.revision,
            committed: Arc::new(AtomicU64::new(self.committed.load(SeqCst))),
            fault: self.fault.clone(),
        }
    }

    /// The hash of std's texts: with the build, what names std's artifact.
    pub fn std_text_hash(&self) -> u64 {
        host::std_text_hash(&self.db).unwrap_or(0)
    }

    /// Std's answers loaded from `bytes`, an artifact build `build` wrote, counting the answers
    /// held; why not, holding nothing, when it is another build's, another std's or damaged.
    pub fn preload_std(&self, build: u64, bytes: &[u8]) -> Result<usize, String> {
        host::preload_std(&self.db, build, bytes).map_err(|e| format!("{e:?}"))
    }

    /// Std's answers written as an artifact for build `build`, made on a fork if not held.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn std_artifact(&self, build: u64) -> Option<Vec<u8>> {
        host::std_artifact(&self.db.fork(), build).ok()
    }

    /// The workspace as it is now; later changes do not reach it.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot::new(Held {
            db: self.db.clone(),
            config: self.config.clone(),
            files: self.files.clone(),
            settings: self.settings.clone(),
            revision: self.revision,
            committed: self.committed.clone(),
            fault: self.fault.clone(),
            per: BTreeMap::new(),
        })
    }
}

/// The workspace at one revision: every answer from it is of that revision.
#[derive(Clone)]
pub struct Snapshot(Arc<Held>);

struct Held {
    db: Arc<Db>,
    config: Config,
    files: BTreeMap<FileId, Arc<str>>,
    settings: BTreeMap<FileId, ProjectSettings>,
    revision: Revision,
    committed: Arc<AtomicU64>,
    fault: Option<Diagnostic>,
    per: BTreeMap<FileId, PerFile>,
}

/// What a snapshot answers for one file, each computed once.
#[derive(Default)]
struct PerFile {
    lines: OnceLock<LineIndex>,
    syntax: OnceLock<Vec<Diagnostic>>,
    outline: OnceLock<Vec<OutlineItem>>,
    folds: OnceLock<Vec<Fold>>,
    checked: OnceLock<Vec<(Stage, Diagnostic)>>,
    names: OnceLock<host::Index>,
    library_lints: OnceLock<Vec<String>>,
}

/// What hover shows of the name at a cursor (editor/features/hover.md).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hover {
    pub range: Span,
    pub title: String,
    pub ty: Option<String>,
    pub docs: Option<String>,
    /// The doc in parts, for a client that lays a card out (handbook/design/ux/editor-hover.md).
    pub card: Option<cpl_ide::Card>,
    /// The costs and checks of the cursor's expression; none yet (hover.md §1).
    pub notes: Vec<String>,
    pub decl: Option<DeclRef>,
}

/// A name that names a declaration (editor/features/navigation.md §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub file: FileId,
    pub range: Span,
    pub kind: UseKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseKind {
    /// The declaration's own name.
    Decl,
    Read,
    /// The variable an assignment writes.
    Write,
}

/// A declaration as an answer names it: its key, and the revision that answered
/// (editor/resolution.md §2a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclRef {
    pub key: host::DeclKey,
    pub revision: Revision,
    /// Where its own name is written: in a workspace file, or in std's module text when `std`
    /// (`std/graph.cp` for `std.graph`, which [`Snapshot::source`] reads).
    pub at: Option<(FileId, Span)>,
    pub std: bool,
}

impl Snapshot {
    fn new(mut held: Held) -> Self {
        held.per = held
            .files
            .keys()
            .map(|id| (id.clone(), PerFile::default()))
            .collect();
        Self(Arc::new(held))
    }

    /// Preview the first non-overlapping fixes on all requested files together.
    /// Recheck against a private database so imports see the other edited files.
    pub fn fixed(&self, roots: &[FileId]) -> Answer<(Snapshot, BTreeMap<FileId, usize>)> {
        self.preview_fixes(roots, |file| file.lint())
    }

    /// Recheck only the rewrites for removed syntax, leaving lint suggestions alone.
    pub fn migrated(&self, roots: &[FileId]) -> Answer<(Snapshot, BTreeMap<FileId, usize>)> {
        self.preview_fixes(roots, |file| {
            let mut diagnostics = file.diagnostics(Depth::Full)?;
            diagnostics.retain(|d| d.code == cpl_diag::codes::REMOVED_SYNTAX);
            Ok(diagnostics)
        })
    }

    fn preview_fixes(
        &self,
        roots: &[FileId],
        collect: impl Fn(&FileApi<'_>) -> Answer<Vec<Diagnostic>>,
    ) -> Answer<(Snapshot, BTreeMap<FileId, usize>)> {
        let mut edits = BTreeMap::new();
        for id in roots {
            if let Some(file) = self.file(id) {
                let diagnostics = collect(&file)?;
                let (text, count) = cpl_diag::splice_fixes(file.text(), &diagnostics);
                if count != 0 && text != **file.text() {
                    edits.insert(id.clone(), (Arc::<str>::from(text), count));
                }
            }
        }
        if edits.is_empty() {
            return Ok((self.clone(), BTreeMap::new()));
        }
        let db = self.ask(|db| db.fork())?;
        let mut files = self.0.files.clone();
        let mut applied = BTreeMap::new();
        let mut fault = self.0.fault.clone();
        for (id, (text, count)) in edits {
            if let Err(e) = host::retext(&db, &id, text.clone()) {
                fault = Some(host::internal(&e));
                applied.clear();
                files = self.0.files.clone();
                break;
            }
            applied.insert(id.clone(), count);
            files.insert(id, text);
        }
        let preview = Snapshot::new(Held {
            db: if applied.is_empty() {
                self.0.db.clone()
            } else {
                Arc::new(db)
            },
            config: self.0.config.clone(),
            files,
            settings: self.0.settings.clone(),
            revision: self.revision(),
            committed: self.0.committed.clone(),
            fault,
            per: BTreeMap::new(),
        });
        // An edit can uncover a new error in another requested file. Keep
        // the original batch intact in that case, including its diagnostics.
        for id in roots {
            if let (Some(old), Some(new)) = (self.file(id), preview.file(id)) {
                let before = old.diagnostics(Depth::Full)?;
                let after = new.diagnostics(Depth::Full)?;
                if rename::remaining_codes(&before, &after).is_err() {
                    return Ok((self.clone(), BTreeMap::new()));
                }
            }
        }
        Ok((preview, applied))
    }

    pub fn revision(&self) -> Revision {
        self.0.revision
    }

    /// `f` on the database under a lease; `Cancelled` if a newer revision was applied, before
    /// `f` starts or while it runs. Only the `Cancelled` payload is caught: a compiler panic
    /// goes on to the host.
    pub(crate) fn ask<T>(&self, f: impl FnOnce(&Db) -> T) -> Answer<T> {
        let _lease = self.0.db.lease();
        if self.0.committed.load(SeqCst) != self.0.revision {
            return Err(Cancelled);
        }
        match catch_unwind(AssertUnwindSafe(|| f(&self.0.db))) {
            Ok(answer) => Ok(answer),
            Err(payload) if payload.is::<Cancelled>() => Err(Cancelled),
            Err(payload) => resume_unwind(payload),
        }
    }

    /// The text `file` holds at this snapshot: a workspace file's, or a std module's that a
    /// [`DeclRef::at`] names.
    pub fn source(&self, file: &FileId) -> Answer<Option<Arc<str>>> {
        self.ask(|db| host::source(db, file))
    }

    /// `root` built as a program, or the diagnostics that stop it, sorted like `diagnostics`.
    pub fn program(&self, root: &FileId) -> Answer<Result<ProgramApi, Vec<Diagnostic>>> {
        self.build_program(root, false)
    }

    pub(crate) fn build_program(
        &self,
        root: &FileId,
        events: bool,
    ) -> Answer<Result<ProgramApi, Vec<Diagnostic>>> {
        self.build_entry(
            root,
            crate::dev::Build {
                events,
                ..Default::default()
            },
        )
    }

    pub(crate) fn build_entry(
        &self,
        root: &FileId,
        build: crate::dev::Build,
    ) -> Answer<Result<ProgramApi, Vec<Diagnostic>>> {
        let key = self.key(root, &build);
        let built = self.ask(|db| host::program(db, &key))?;
        Ok(match built {
            Ok(program) => Ok(ProgramApi {
                entry: build.entry,
                program,
                root: root.clone(),
                snapshot: self.clone(),
            }),
            Err(diags) => Err(self.sorted(diags.iter().map(|d| d.diagnostic()).collect())),
        })
    }

    pub(crate) fn config(&self) -> &Config {
        &self.0.config
    }

    /// The key of `root` built as `build` asks, for the snapshot's config.
    pub(crate) fn key(&self, root: &FileId, build: &crate::dev::Build) -> host::BuildKey {
        let config = &self.0.config;
        host::BuildKey {
            root: root.clone(),
            events: build.events,
            bodies: build.bodies,
            judge: build.judge.clone().or_else(|| config.judge.clone()),
            checks: config.checks,
            entry: build.entry.clone(),
            roots: cpl_base::build::RootSet::Main,
            opt_limit: build.opt_limit,
        }
    }

    /// The documentation of each of `files` the snapshot holds, in order.
    pub fn docs(&self, files: &[FileId]) -> Vec<crate::DocModule> {
        let texts: Vec<(&str, &str)> = (files.iter())
            .filter_map(|f| self.0.files.get(f).map(|t| (f.path(), &**t)))
            .collect();
        host::doc_files(&texts)
    }

    /// Std's documentation, module by module, as `cpl doc` and the site's reference read it;
    /// `Err` says why std could not be read.
    pub fn std_docs(&self) -> Answer<Result<Vec<crate::DocModule>, String>> {
        self.ask(host::std_docs)
    }

    /// `file`'s answers, if the workspace holds it.
    pub fn file(&self, file: &FileId) -> Option<FileApi<'_>> {
        let (id, text) = self.0.files.get_key_value(file)?;
        Some(FileApi {
            snapshot: self,
            id,
            text,
            per: &self.0.per[id],
        })
    }

    /// `diags` with the workspace's fault, if any, sorted by `(span.start, code)`, each once.
    pub(crate) fn sorted(&self, mut diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
        diags.extend(self.0.fault.clone());
        diags.sort_by_key(|d| (d.span.start, d.code.0));
        diags.dedup();
        diags
    }
}

/// The answers on one file of a snapshot.
pub struct FileApi<'a> {
    snapshot: &'a Snapshot,
    id: &'a FileId,
    text: &'a Arc<str>,
    per: &'a PerFile,
}

impl<'a> FileApi<'a> {
    /// Compare the file's solution and whole-program alternates on generated tests.
    pub fn stress(
        &self,
        seed: u64,
        cases: u64,
        saved: &[(String, String)],
        laws: bool,
    ) -> Answer<Result<crate::StressResult, Vec<Diagnostic>>> {
        crate::stress::compare(self.snapshot, self.id, self.text, seed, cases, saved, laws)
    }

    /// Run the file's checker once per test. A trap rejects the candidate.
    pub fn judge(
        &self,
        test: Vec<u8>,
        candidate: Vec<u8>,
    ) -> Answer<Result<Option<Diagnostic>, Vec<Diagnostic>>> {
        use crate::dev::{file_roots, Build, Entry, Root};
        let mut names = file_roots(self.text)
            .into_iter()
            .filter_map(|root| match root {
                Root::Checker(name) => Some(name),
                _ => None,
            });
        let (Some(name), None) = (names.next(), names.next()) else {
            return Ok(Err(vec![Diagnostic::error(
                cpl_diag::codes::BAD_TOOL_FN,
                Span::new(0, 0),
                "expected exactly one `@check` function in this file",
            )]));
        };
        let build = Build::of(Entry::Checker(name));
        let program = match self.snapshot.build(self.id, &build)? {
            Ok(p) => p,
            Err(ds) => {
                return Ok(Err(self
                    .snapshot
                    .sorted(ds.iter().map(|d| d.diagnostic()).collect())))
            }
        };
        let outcome = program.judge(test, candidate);
        Ok(Ok(outcome.trap.map(|trap| {
            Diagnostic::error(
                cpl_diag::Code(trap.code()),
                program.site(&trap).unwrap_or(Span::new(0, 0)),
                trap.msg,
            )
        })))
    }

    /// Whether the file marks a `@grader` fn or mod, so a local run links the judge's grader
    /// (R10.1.3).
    pub fn crosses_to_grader(&self) -> bool {
        host::has_grader(self.text())
    }

    pub fn text(&self) -> &Arc<str> {
        self.text
    }

    pub fn line_index(&self) -> LineIndex {
        self.lines().clone()
    }

    fn lines(&self) -> &'a LineIndex {
        (self.per.lines).get_or_init(|| LineIndex::new(self.text.clone()))
    }

    /// The layout the file's project asks for (`cp.toml [fmt]`), or the defaults.
    pub fn style(&self) -> Style {
        self.style_or(Style::default())
    }

    /// The layout the file's project asks for, or `fallback` for a file in no project.
    fn style_or(&self, fallback: Style) -> Style {
        self.snapshot
            .0
            .settings
            .get(self.id)
            .and_then(|s| s.style)
            .unwrap_or(fallback)
    }

    /// The file laid out in its `style`: the one formatter `cpl fmt` and the editor share.
    pub fn format(&self) -> Result<String, FormatError> {
        cpl_fmt::format_with(self.text, &self.style())
    }

    /// The edits that format the file, in source order; `None` on a
    /// file with syntax errors, which formatting would have to guess at (structure.md 3).
    pub fn format_edits(&self) -> Answer<Option<Vec<(Span, String)>>> {
        self.format_edits_or(Style::default())
    }

    /// [`File::format_edits`] in `fallback` when no `cp.toml` sets the layout: the width an
    /// editor or the playground picked applies only outside a project.
    pub fn format_edits_or(&self, fallback: Style) -> Answer<Option<Vec<(Span, String)>>> {
        if !self.diagnostics(Depth::Syntax)?.is_empty() {
            return Ok(None);
        }
        let new = cpl_fmt::format_with(self.text, &self.style_or(fallback)).ok();
        Ok(new.map(|new| crate::diff::format_edits(self.text, &new)))
    }

    /// The file's items and their members, read from its syntax, so a file whose bodies do
    /// not check still shows them (editor/features/structure.md section 2).
    /// Read from the parse the snapshot already holds, never parsed again.
    pub fn outline(&self) -> Answer<&'a [OutlineItem]> {
        if let Some(outline) = self.per.outline.get() {
            return Ok(outline);
        }
        let found = (self.snapshot.ask(|db| host::tree(db, self.id))?)
            .map_or_else(Vec::new, |r| cpl_ide::outline(&r));
        Ok(self.per.outline.get_or_init(|| found))
    }

    /// The file's indented blocks, multi-line brackets and comment runs, by the lines of
    /// [`FileApi::line_index`], from the parse the snapshot already holds.
    pub fn folds(&self) -> Answer<&'a [Fold]> {
        if let Some(folds) = self.per.folds.get() {
            return Ok(folds);
        }
        let lines = self.lines();
        let found = (self.snapshot.ask(|db| host::tree(db, self.id))?)
            .map_or_else(Vec::new, |r| cpl_ide::folds(&r, lines));
        Ok(self.per.folds.get_or_init(|| found))
    }

    /// Each local read where `resolve(item)` and the checked body name different variables
    /// (check.md §6.5, K7a): none, once they agree.
    pub fn resolve_disagrees(&self) -> Answer<Vec<Span>> {
        Ok(self.names()?.disagrees.clone())
    }

    /// The name token at byte `at`, a cursor just after it included, and the declaration it
    /// names (editor/resolution.md §5).
    pub fn name_at(&self, at: u32) -> Answer<Option<(Span, DeclRef)>> {
        let revision = self.snapshot.revision();
        let names = &self.names()?.names;
        Ok(touching(names, at).and_then(|n| {
            let (key, at, std) = (n.decl.clone()?, n.site.clone(), n.std);
            Some((
                n.at,
                DeclRef {
                    key,
                    revision,
                    at,
                    std,
                },
            ))
        }))
    }

    /// What hover shows of the name at `at`: none off a name and on one that resolved to
    /// nothing, whose diagnostic says why.
    pub fn hover(&self, at: u32) -> Answer<Option<Hover>> {
        let names = &self.names()?.names;
        let Some((n, shown)) = touching(names, at).and_then(|n| Some((n, n.shown.clone()?))) else {
            return Ok(None);
        };
        Ok(Some(Hover {
            range: n.at,
            title: shown.title.clone(),
            ty: shown.ty.clone(),
            docs: shown.docs.as_deref().map(cpl_ide::plain::hover),
            card: cpl_ide::shown_card(&shown),
            notes: Vec::new(),
            decl: self.declaration_at(at)?,
        }))
    }

    /// The signature of the innermost call whose argument list holds `at`
    /// (editor/features/signature.md).
    pub fn signature_at(&self, at: u32) -> Answer<Option<crate::SignatureHelp>> {
        let Some(root) = self
            .snapshot
            .ask(|db| host::tree(db, self.id))?
            .map(cpl_ide::Tree::new)
        else {
            return Ok(None);
        };
        let names = &self.names()?.names;
        Ok(cpl_ide::help(&root, self.text, names, at))
    }

    /// Every name in this file that names `decl`, its own name included, in order.
    pub fn uses(&self, decl: &DeclRef) -> Answer<Vec<Use>> {
        let names = &self.names()?.names;
        let named = names.iter().filter(|n| n.decl.as_ref() == Some(&decl.key));
        Ok(named
            .map(|n| Use {
                file: self.id.clone(),
                range: n.at,
                kind: match (n.declares, n.written) {
                    (true, _) => UseKind::Decl,
                    (false, true) => UseKind::Write,
                    (false, false) => UseKind::Read,
                },
            })
            .collect())
    }

    /// What each name in this file names, for semantic tokens.
    pub fn highlights(&self) -> Answer<Vec<crate::Highlight>> {
        Ok(cpl_ide::highlights(self.names()?))
    }

    /// Inferred type labels and insertion offsets in the requested source range.
    pub fn inlay_hints(&self, range: Span) -> Answer<Vec<(u32, String)>> {
        let Some(root) = self.snapshot.ask(|db| host::tree(db, self.id))? else {
            return Ok(Vec::new());
        };
        Ok(cpl_ide::inlay_hints(
            &cpl_ide::Tree::new(root),
            self.names()?,
            range,
        ))
    }

    /// What completion offers at `at` (editor/features/complete.md): at a member hole, the
    /// members its receiver offers; at a bare name or where a value may go, the names seen
    /// there. Best first.
    pub fn complete(&self, at: u32) -> Answer<crate::Completions> {
        let Some(root) = self
            .snapshot
            .ask(|db| host::tree(db, self.id))?
            .map(cpl_ide::Tree::new)
        else {
            return Ok(crate::Completions::default());
        };
        Ok(cpl_ide::complete(&root, self.text, self.names()?, at))
    }

    /// `decl` named `to` everywhere the snapshot's files name it, or why not
    /// (editor/features/navigation.md §1).
    pub fn rename(&self, decl: &DeclRef, to: &str) -> Answer<Result<Vec<Edit>, RenameError>> {
        rename::rename(self.snapshot, decl, to)
    }

    /// The snapshot these answers are of.
    pub fn snapshot(&self) -> &Snapshot {
        self.snapshot
    }

    /// The declaration the name at `at` names: what go to definition reads.
    pub fn declaration_at(&self, at: u32) -> Answer<Option<DeclRef>> {
        Ok(self.name_at(at)?.map(|(_, decl)| decl))
    }

    /// The file's name index; a db error, which `diagnostics` says, leaves it empty.
    fn names(&self) -> Answer<&host::Index> {
        if let Some(names) = self.per.names.get() {
            return Ok(names);
        }
        let config = self.snapshot.config();
        let (judge, checks) = (config.judge.clone(), config.checks);
        let found = (self.snapshot).ask(|db| host::names(db, self.id, judge, checks))?;
        Ok(self.per.names.get_or_init(|| found.unwrap_or_default()))
    }

    /// The file's diagnostics up to `depth`, sorted by `(span.start, code)`, spans absolute.
    pub fn diagnostics(&self, depth: Depth) -> Answer<Vec<Diagnostic>> {
        if depth == Depth::Syntax {
            let syntax = match self.per.syntax.get() {
                Some(syntax) => syntax,
                None => {
                    let found = self.snapshot.ask(|db| host::syntax(db, self.id))?;
                    self.per.syntax.get_or_init(|| found)
                }
            };
            return Ok(self.snapshot.sorted(syntax.clone()));
        }
        let checked = match self.per.checked.get() {
            Some(checked) => checked,
            None => {
                let found = self.snapshot.ask(|db| self.checked(db))?;
                self.per.checked.get_or_init(|| found)
            }
        };
        let kept = checked.iter().map(|(_, d)| d.clone()).collect();
        Ok(self.snapshot.sorted(kept))
    }
}

/// The name a cursor at `at` touches: one ending at `at` counts, and of two the later.
fn touching(names: &[host::Indexed], at: u32) -> Option<&host::Indexed> {
    (names.iter())
        .filter(|n| n.at.start <= at && at <= n.at.end)
        .max_by_key(|n| n.at.start)
}

#[cfg(test)]
mod tests;

/// Format a disk file without loading a workspace or compiling the standard library.
/// The project style is discovered as for a file opened in a disk workspace.
pub fn format_file(path: &std::path::Path, text: &str) -> Result<String, FormatError> {
    cpl_fmt::format_with(text, &settings_of(path).style.unwrap_or_default())
}

#[derive(Clone, Default)]
struct ProjectSettings {
    /// `None` outside any project: no `cp.toml` was found.
    style: Option<Style>,
    lints: BTreeMap<String, Level>,
    unknown: Option<Arc<lint::UnknownSettings>>,
}

fn settings_of(source: &std::path::Path) -> ProjectSettings {
    if cfg!(target_family = "wasm") {
        return ProjectSettings::default();
    }
    let Some((path, text)) = cpl_config::discover(source) else {
        return ProjectSettings::default();
    };
    let table = cpl_config::table(&text, "lints");
    let unknown = lint::unknown_settings(path, &text, &table);
    let lints = table
        .into_iter()
        .filter_map(|line| {
            let (name, value) = line.pair?;
            let level = Level::parse(value.trim_matches('"'))?;
            Some((name.to_owned(), level))
        })
        .collect();
    ProjectSettings {
        style: Some(Style::from_toml(&text).0),
        lints,
        unknown,
    }
}
