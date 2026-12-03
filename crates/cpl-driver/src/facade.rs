//! Contract 9 over the new pipeline (`handbook/design/next/facade.md`): the only way a tool
//! checks, builds and runs a program, over an immutable [`Snapshot`]. Each answer is computed
//! once, on the first query that needs it, and never changes.

pub use crate::docs::{
    files as doc_files, inventory_rows, DocItem, DocLink, DocModule, InventoryRow,
};
pub use crate::outline::{folds, outline};
use cpl_base::build::{Build, Judge};
pub use cpl_base::ids::FileId;
pub use cpl_base::tool::{Definition, Layer, Root, Text, World};
use cpl_base::tool::{Hover, Typed};
use cpl_diag::Diagnostic;
use cpl_items::modules;
pub use cpl_syntax::doc::{Example, Facts};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

pub use crate::dump::Dumped;
pub use cpl_base::build::{Checks, Entry};
pub use cpl_db::db::Row;

/// The hash of the std this build carries (`cpl-driver --std-hash`).
pub fn std_hash() -> String {
    cpl_std::hash()
}

use crate::front::items::{Libraries, ModuleFile, Source};
use crate::linked::BuildKey;
pub use crate::program::{Grown, Program, Verdict};
pub use crate::runs::{Sliced, Stop};
use crate::view::{items, types, TypedAt};
pub use crate::view::{Item, Type, Unit};
use crate::{std_unchecked, units, Diag, Front, IrStage, Roots, Stage};
use cpl_db::db::{Db, DbError};

/// The only input of every query (contract 0): the files, where the libraries they use are
/// found, and std. Cheap to clone; equal snapshots give equal answers.
#[derive(Clone)]
pub struct Snapshot(Arc<Held>);

#[derive(Clone)]
struct Held {
    /// In the order of their ids, each once.
    files: Vec<(FileId, Text)>,
    world: World,
    /// Std's texts by module name, the core first.
    std: StdTexts,
    events: bool,
    bodies: bool,
    judge: Option<Judge>,
    checks: Checks,
    opt_limit: Option<usize>,
}

impl Snapshot {
    /// No files yet; the libraries they use are found in `world`, and std is the one built in.
    pub fn new(world: World) -> Snapshot {
        Snapshot(Arc::new(Held {
            files: Vec::new(),
            world,
            std: crate::front::host::std_texts(None).into(),
            events: false,
            bodies: false,
            judge: None,
            checks: Checks::CHECKED,
            opt_limit: None,
        }))
    }

    /// This snapshot with `file` holding `text`.
    pub fn with_file(&self, file: impl AsRef<str>, text: impl AsRef<str>) -> Snapshot {
        let (file, text) = (FileId::new(file.as_ref()), Text::from(text.as_ref()));
        self.changed(|h| match h.files.binary_search_by(|(f, _)| f.cmp(&file)) {
            Ok(at) => h.files[at].1 = text,
            Err(at) => h.files.insert(at, (file, text)),
        })
    }

    /// This snapshot without `file`.
    pub fn without_file(&self, file: &FileId) -> Snapshot {
        self.changed(|h| h.files.retain(|(f, _)| f != file))
    }

    /// This snapshot checked against the std in the directory `dir`, read now.
    pub fn with_std_dir(&self, dir: &Path) -> Snapshot {
        let std: StdTexts = crate::front::host::std_texts(Some(dir)).into();
        self.changed(|h| h.std = std)
    }

    pub fn text(&self, file: &FileId) -> Option<&Text> {
        let files = &self.0.files;
        (files.binary_search_by(|(f, _)| f.cmp(file)))
            .ok()
            .map(|at| &files[at].1)
    }

    pub fn files(&self) -> impl Iterator<Item = (&FileId, &Text)> {
        self.0.files.iter().map(|(f, t)| (f, t))
    }

    pub fn world(&self) -> World {
        self.0.world
    }

    /// Its runs report the semantic events, for trace.
    pub fn traced(&self) -> Snapshot {
        self.changed(|h| h.events = true)
    }

    /// Every `@fast` fn runs its CP body, not its op.
    pub fn with_bodies(&self) -> Snapshot {
        self.changed(|h| h.bodies = true)
    }

    /// Built for the judge `name`, whose memory limit is `memory_mb`. The tool resolves which
    /// judge that is (a `// judge:` line, a project config, a flag); the compiler only reads it.
    pub fn with_judge(&self, name: &str, memory_mb: u64) -> Snapshot {
        let judge = Judge {
            name: name.into(),
            memory_mb,
        };
        self.changed(|h| h.judge = Some(judge))
    }

    /// This snapshot built keeping `checks`: a checked build keeps all, release what
    /// `with checks(..: on)` and the judge's `release_checks:` keep (contract 0).
    pub fn with_checks(&self, checks: Checks) -> Snapshot {
        self.changed(|h| h.checks = checks)
    }

    /// This snapshot built running only the optimizer's first `n` transforms (`--opt-limit`).
    pub fn with_opt_limit(&self, n: usize) -> Snapshot {
        self.changed(|h| h.opt_limit = Some(n))
    }

    fn changed(&self, change: impl FnOnce(&mut Held)) -> Snapshot {
        let mut held = Held::clone(&self.0);
        change(&mut held);
        Snapshot(Arc::new(held))
    }
}

/// What a session answers for one file of its snapshot, each computed once.
#[derive(Default)]
struct PerFile {
    units: OnceLock<(Vec<Unit>, Vec<Diag>)>,
    front: OnceLock<Front>,
    items: OnceLock<HashMap<String, Item>>,
    types: OnceLock<Vec<TypedAt>>,
}

/// Where the libraries `file` uses are: those the `cp.toml` at or above it on disk names, or
/// none in a closed world. Std is none of them: its modules are `h`'s std texts.
fn roots(h: &Held, file: &FileId) -> Roots {
    let std = Roots::std();
    match h.world {
        World::Disk => {
            let dir = Path::new(file.path())
                .parent()
                .filter(|d| !d.as_os_str().is_empty());
            std.with(crate::front::host::libs(dir.unwrap_or(Path::new("."))))
        }
        World::Closed => std,
    }
}

/// What a session and every session [`Session::at`] makes from it share: one database, the
/// snapshot files its inputs hold now, and the library files it read from disk.
pub(crate) struct Work {
    pub(crate) db: Db,
    files: Vec<(FileId, Text)>,
    read: Vec<FileId>,
    /// The std texts last set, so an unchanged std is not compared text by text again.
    std: Option<StdTexts>,
}

type StdTexts = Arc<[(String, Arc<str>)]>;

impl Default for Work {
    fn default() -> Work {
        Work {
            db: crate::host::db(),
            files: Vec::new(),
            read: Vec::new(),
            std: None,
        }
    }
}

impl Work {
    /// Sets the std of `h` as the database's inputs, which `std_decls()` reads.
    fn std(&mut self, h: &Held) -> Result<(), DbError> {
        if !self.std.as_ref().is_some_and(|s| Arc::ptr_eq(s, &h.std)) {
            crate::linked::set_std(&self.db, &h.std)?;
            self.std = Some(h.std.clone());
        }
        Ok(())
    }
}

/// The answers for one snapshot, per file. A file the snapshot does not hold is no program and
/// says nothing.
pub struct Session {
    snapshot: Snapshot,
    /// In the order of the snapshot's files.
    files: Vec<PerFile>,
    work: Arc<Mutex<Work>>,
}

impl Session {
    pub fn open(snapshot: Snapshot) -> Session {
        let files = snapshot
            .0
            .files
            .iter()
            .map(|_| PerFile::default())
            .collect();
        Session {
            snapshot,
            files,
            work: Arc::default(),
        }
    }

    /// [`Session::open`], with every query it computes logging to `sink` (signals.md 4.2).
    pub fn logged(snapshot: Snapshot, sink: Arc<dyn cpl_base::log::Sink + Send + Sync>) -> Session {
        let work = Work {
            db: (Db::logged(sink).named(crate::show::namer()))
                .spawning(Arc::new(crate::threads::Threads)),
            ..Work::default()
        };
        Session {
            work: Arc::new(Mutex::new(work)),
            ..Session::open(snapshot)
        }
    }

    /// [`Session::logged`] on the calling thread only, so each query's own time, as a timing
    /// sink measures it, never includes waiting on another thread (`cpl-dev perf`).
    pub fn timed(snapshot: Snapshot, sink: Arc<dyn cpl_base::log::Sink + Send + Sync>) -> Session {
        let work = Work {
            db: Db::logged(sink).named(crate::show::namer()),
            ..Work::default()
        };
        Session {
            work: Arc::new(Mutex::new(work)),
            ..Session::open(snapshot)
        }
    }

    /// A session for `snapshot` sharing this one's database: an answer whose inputs are the
    /// same in both is computed once. This session still answers for its own snapshot.
    /// [`Session::open`] on one thread: `Db::each` runs its keys in order (check
    /// case.parallel-agree compares the two).
    pub fn serial(snapshot: Snapshot) -> Session {
        let work = Work {
            db: Db::default().named(crate::show::namer()),
            ..Work::default()
        };
        Session {
            work: Arc::new(Mutex::new(work)),
            ..Session::open(snapshot)
        }
    }

    pub fn at(&self, snapshot: Snapshot) -> Session {
        Session {
            work: self.work.clone(),
            ..Session::open(snapshot)
        }
    }

    /// The shared database with its inputs this session's snapshot, holding every file the
    /// program `root` uses that can be read. Only the inputs that differ from what it held
    /// change: a file's text that changed, a file that went, a library file that changed on
    /// disk.
    /// The shared database as it is, its inputs unchanged.
    pub(crate) fn held(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn work(&self, root: &FileId) -> Result<MutexGuard<'_, Work>, DbError> {
        let mut w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let h = &self.snapshot.0;
        if w.files != h.files {
            let held = |f: &FileId| h.files.binary_search_by(|(g, _)| g.cmp(f)).is_ok();
            let mut read = Vec::new();
            for f in std::mem::take(&mut w.read).into_iter().filter(|f| !held(f)) {
                match std::fs::read_to_string(f.path()) {
                    Ok(text) => w.db.set::<Source>(f.clone(), text.into())?,
                    Err(_) => w.db.remove::<Source>(&f)?,
                }
                read.push(f);
            }
            for (f, _) in w.files.iter().filter(|(f, _)| !held(f)) {
                w.db.remove::<Source>(f)?;
                w.db.remove::<Libraries>(f)?;
            }
            for (f, t) in &h.files {
                w.db.set::<Source>(f.clone(), t.clone())?;
                (w.db).set::<Libraries>(f.clone(), roots(h, f).libraries())?;
            }
            (w.files, w.read) = (h.files.clone(), read);
        }
        w.std(h)?;
        let lacks = || {
            crate::front::load(&w.db, root)
                .missing
                .into_iter()
                .map(|(_, p)| p)
        };
        let read = crate::read_missing(&w.db, || lacks().collect())?;
        w.read.extend(read);
        Ok(w)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// How many keys each query answered in the shared database (check counter.check-work).
    pub fn keys(&self) -> BTreeMap<&'static str, usize> {
        let w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        w.db.keys().into_iter().collect()
    }

    /// `file`'s id, its text and its answers.
    fn file(&self, file: &str) -> Option<(&FileId, &str, &PerFile)> {
        let files = &self.snapshot.0.files;
        let at = files.binary_search_by(|(f, _)| f.path().cmp(file)).ok()?;
        Some((&files[at].0, &files[at].1, &self.files[at]))
    }

    /// `file` as a program, or every diagnostic that stops it, in layer order.
    pub fn program(&self, file: &str, entry: &Entry) -> Result<Arc<Program>, Arc<[Diag]>> {
        let Some((id, _, _)) = self.file(file) else {
            return Err(Arc::from(Vec::new()));
        };
        let h = &self.snapshot.0;
        let job = BuildKey {
            root: id.clone(),
            events: h.events,
            bodies: h.bodies,
            judge: h.judge.clone(),
            checks: h.checks,
            entry: entry.clone(),
            opt_limit: h.opt_limit,
        };
        match self.work(id) {
            Ok(w) => crate::host::program(&w.db, &job),
            Err(e) => Err(Arc::from(vec![Diag::internal(&e)])),
        }
    }

    /// `file`'s IR at `stage` as one text (`cpl-dev dump-ir`): [`Session::dump`]'s fns in
    /// label order.
    pub fn ir(&self, file: &str, stage: IrStage) -> Result<String, Arc<[Diag]>> {
        Ok(match stage {
            IrStage::Raw | IrStage::Owned | IrStage::Canonical | IrStage::Optimized => {
                let fs = self.dump(file, stage)?;
                fs.into_iter().map(|d| d.text + "\n").collect()
            }
        })
    }

    /// Every diagnostic of `file`, up to `upto`. `Built` says what `Program` does: every file
    /// is built here as the program it roots, a library module too.
    pub fn diagnostics(&self, file: impl AsRef<str>, upto: Layer) -> Vec<Diagnostic> {
        let Err(all) = self.program(file.as_ref(), &Entry::Program) else {
            return Vec::new();
        };
        let whole = |d: &&Diag| matches!(d.stage, Stage::Link);
        (all.iter())
            .filter(|d| upto != Layer::Typed || !whole(d))
            .map(Diag::diagnostic)
            .collect()
    }

    /// Every front-half diagnostic of `file` and the layer that found it: each layer through
    /// ownership checking, never link (editor features/diagnostics.md 1).
    pub fn checked(&self, file: &str) -> Vec<(Stage, Diagnostic)> {
        (self.checked_front(file)).map_or(Vec::new(), |f| crate::host::said(f.as_ref().copied()))
    }

    /// Each fn `file` declares and each of its statements, with its diagnostics, and every
    /// diagnostic of it: the editor's view of a program that need not compile.
    pub fn units(&self, file: &str) -> (&[Unit], &[Diag]) {
        let Some((id, _, f)) = self.file(file) else {
            return (&[], &[]);
        };
        let (units, diags) = f.units.get_or_init(|| {
            let h = &self.snapshot.0;
            match self.work(id) {
                Ok(mut w) => match w.std(h) {
                    Ok(()) => units(&w.db, id, h.judge.as_ref(), h.checks),
                    Err(e) => (Vec::new(), vec![Diag::internal(&e)]),
                },
                Err(e) => (Vec::new(), vec![Diag::internal(&e)]),
            }
        });
        (units, diags)
    }

    /// `file`'s checked front half, or the db error that stopped it; `None` for no such file.
    fn checked_front(&self, file: &str) -> Option<Result<&Front, DbError>> {
        let (id, _, f) = self.file(file)?;
        if let Some(front) = f.front.get() {
            return Some(Ok(front));
        }
        let built = self.work(id).and_then(|mut w| {
            let h = &self.snapshot.0;
            w.std(h)?;
            let build = Build::program(h.judge.clone(), h.checks);
            crate::front(&w.db, id, &build, None)
        });
        Some(built.map(|front| f.front.get_or_init(|| front)))
    }

    /// `file`'s checked front half, which hover, definition and types read; these answer
    /// nothing on a db error, which `checked` reports as an internal error.
    pub(crate) fn front(&self, file: &str) -> Option<&Front> {
        self.checked_front(file)?.ok()
    }

    /// The item the name at byte `at` of `file` names, if it names one.
    fn item_at(&self, file: &str, at: u32) -> Option<&Item> {
        let (_, text, f) = self.file(file)?;
        let (_, name) = word_at(text, at as usize)?;
        let front = self.front(file)?;
        f.items.get_or_init(|| items(front)).get(name)
    }

    /// The item named at byte `offset` of `file`: its declaration's first line, its doc and
    /// the cost the doc states.
    pub fn hover(&self, file: &str, offset: u32) -> Option<Hover> {
        let (_, text, _) = self.file(file)?;
        let (start, name) = word_at(text, offset as usize)?;
        let item = self.item_at(file, offset)?;
        let typed = match item.function {
            true => Some(Typed::Fn),
            false => self.type_at(file, offset).map(|t| match t.ty {
                cpl_ty::ty::Ty::Int => Typed::Int,
                cpl_ty::ty::Ty::Fn(..) => Typed::Fn,
                _ => Typed::Other,
            }),
        };
        let cost = (item.doc.as_deref())
            .and_then(|d| cpl_syntax::doc::Facts::parse(d).cost)
            .map(|c| cpl_diag::plain::text(&c));
        Some(Hover {
            span: cpl_diag::Span::new(start as u32, (start + name.len()) as u32),
            text: item.head.clone(),
            doc: item.doc.clone(),
            cost,
            typed,
            signature: item.function,
        })
    }

    fn typed(&self, file: &str) -> Option<(&Front, &[TypedAt])> {
        let (_, _, f) = self.file(file)?;
        let front = self.front(file)?;
        Some((front, f.types.get_or_init(|| types(front))))
    }

    /// The type of the innermost expression of `file` at byte `at`.
    pub fn type_at(&self, file: &str, at: u32) -> Option<Type<'_>> {
        let (front, typed) = self.typed(file)?;
        (typed.iter())
            .filter(|e| e.span.start <= at && at < e.span.end)
            .min_by_key(|e| e.span.end - e.span.start)
            .map(|e| Type::new(front, e))
    }

    /// Each expression of `file` inside `within`, outermost first, and its type.
    pub fn types_in(&self, file: &str, within: cpl_diag::Span) -> Vec<(cpl_diag::Span, Type<'_>)> {
        let Some((front, typed)) = self.typed(file) else {
            return Vec::new();
        };
        let mut out: Vec<_> = (typed.iter())
            .filter(|e| within.start <= e.span.start && e.span.end <= within.end)
            .map(|e| (e.span, Type::new(front, e)))
            .collect();
        out.sort_by_key(|(span, _)| (span.start, std::cmp::Reverse(span.end)));
        out
    }

    /// The names `file`'s scope gives items, that start with the identifier ending at byte
    /// `at`, by name: what typing there could complete to.
    pub fn complete(&self, file: &str, at: u32) -> Vec<(&str, &Item)> {
        let (Some((_, program, f)), Some(front)) = (self.file(file), self.front(file)) else {
            return Vec::new();
        };
        let items = f.items.get_or_init(|| items(front));
        let at = (at as usize).min(program.len());
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let start = program[..at].rfind(|c| !word(c)).map_or(0, |i| i + 1);
        let prefix = &program[start..at];
        let mut out: Vec<(&str, &Item)> = (items.iter())
            .filter(|(name, _)| name.starts_with(prefix))
            .map(|(name, item)| (name.as_str(), item))
            .collect();
        out.sort_by_key(|(name, _)| *name);
        out
    }

    /// Where the item named at byte `at` of `file` is declared.
    pub fn definition(&self, file: &str, offset: u32) -> Option<Definition> {
        let item = self.item_at(file, offset)?;
        let (id, _, _) = self.file(file)?;
        let path = match item.module.as_str() {
            modules::PROGRAM => file.to_string(),
            m => {
                // A module std read ahead is at its place in std; any other is its root's file.
                let file = (self.work(id)).and_then(|mut w| {
                    w.std(&self.snapshot.0)?;
                    match (w.db.get::<crate::front::StdIndexed>(&())?.names.iter()).any(|n| n == m)
                    {
                        true => Ok(None),
                        false => w.db.get::<ModuleFile>(&(id.clone(), m.into())),
                    }
                });
                match file {
                    Ok(Some(f)) => f.path().to_string(),
                    _ => modules::std_path(m),
                }
            }
        };
        Some(Definition {
            path,
            span: item.span,
        })
    }

    /// Std's documentation, module by module in `StdModules` order, with its links filled
    /// (plan/next/design/cli.md 10.1, `cpl doc`).
    pub fn std_docs(&self) -> Result<Vec<crate::docs::DocModule>, String> {
        let h = &self.snapshot.0;
        let mut w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        w.std(h).map_err(|e| e.to_string())?;
        crate::host::std_docs(&w.db)
    }

    /// Each std module and the diagnostics checking every one of its fns gives, not only those
    /// a program reaches (suite 4).
    pub fn std_unchecked(&self) -> Vec<(String, Vec<Diag>)> {
        let h = &self.snapshot.0;
        let mut w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        match w.std(h) {
            Ok(_) => std_unchecked(&w.db, h.judge.as_ref(), h.checks),
            Err(e) => vec![(modules::STD.into(), vec![Diag::internal(&e)])],
        }
    }

    pub fn verdict(&self, file: &str) -> Verdict {
        let Err(ds) = self.program(file, &Entry::Program) else {
            return Verdict::Accepted;
        };
        let syntax = |d: &Diag| d.stage == Stage::Syntax && !d.is_refusal();
        match ds.iter().any(Diag::is_refusal) && !ds.iter().any(syntax) {
            true => Verdict::Refused,
            false => Verdict::Rejected,
        }
    }
}

/// The identifier `at` is in, or ends at.
/// The name at byte `at`, and where it starts.
fn word_at(text: &str, at: usize) -> Option<(usize, &str)> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let at = at.min(text.len());
    let start = text[..at].rfind(|c| !word(c)).map_or(0, |i| i + 1);
    let end = text[at..].find(|c| !word(c)).map_or(text.len(), |i| at + i);
    let w = &text[start..end];
    (w.chars().next()?.is_ascii_alphabetic() || w.starts_with('_')).then_some((start, w))
}

#[cfg(test)]
mod tests;

/// The roots `text`, one file, declares: each free `@test` fn and its `@interactor`, by name.
/// A per-file fact, read from the file's own tree (R06.4.3, R06.4.17).
pub fn file_roots(text: &str) -> Vec<Root> {
    use cpl_syntax::{ast, ast::AstNode, grammar::Decorator};
    (cpl_syntax::parse(text).items())
        .filter_map(ast::Item::cast)
        .filter(|item| matches!(item.decl(), Some(ast::Decl::Fn(_))))
        .filter_map(|item| Some((item.name()?.text().to_string(), item.decorators())))
        .flat_map(|(name, ds)| {
            ds.into_iter().filter_map(move |d| {
                let d = d.name().and_then(|n| Decorator::of(n.text()))?;
                let at = [Decorator::Test, Decorator::Interactor]
                    .into_iter()
                    .position(|r| r == d)?;
                Some([Root::Test, Root::Interactor][at](name.clone()))
            })
        })
        .collect()
}

/// The name of `text`'s own `@interactor` fn, the judge's side of its runs (R06.4.3).
pub fn interactor(text: &str) -> Option<String> {
    file_roots(text).into_iter().find_map(|r| {
        let Root::Interactor(name) = r else {
            return None;
        };
        Some(name)
    })
}
