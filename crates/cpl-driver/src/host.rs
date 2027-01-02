//! The driver's side of `cpl-api`'s workspace (plan/next/design/editor/core.md §3): the database
//! a workspace keeps, the inputs only its writer sets, and the answers read from it under a
//! lease. Nothing here keeps an answer outside the database or reads a file while answering.
pub use crate::check::TypeFit;
pub use crate::check_only::{CheckOnly, CheckedBody};
pub use crate::docs::{
    files as doc_files, inventory_rows, DocArgument, DocItem, DocLink, DocModule, InventoryRow,
};
pub use crate::dump::{Built, Dumped, Passes};
pub use crate::front::{preload_std, std_text_hash, Unloaded};
#[cfg(not(target_arch = "wasm32"))]
pub use crate::front::{std_artifact, Unwritten};
pub use crate::index::{
    Binding, Field, Fields, Foreign, Index, Indexed, Members, Method, Offer, OfferKind, Shown,
    Standing,
};
pub use crate::linked::BuildKey;
pub use crate::program::{Grown, Program, Verdict};
pub use crate::runs::{RunOptions, Sliced, Stop};
pub use crate::view::Unit;
pub use crate::{Diag, IrStage};
pub use cpl_base::build::{Checks, Entry, Judge};
pub use cpl_base::ids::{DeclKey, ItemPath};
pub use cpl_cpp::Style as CppStyle;
pub use cpl_db::db::Row;
pub use cpl_engine::{CaseSpan, RunSpans};
pub use cpl_syntax::doc::{Example, Facts};

use crate::front::items::{Libraries, Source};
use crate::linked::Linked;
pub use crate::Stage;
use crate::{Front, Roots};
use cpl_base::build::Build;
use cpl_base::ids::{FileId, PROGRAM};
use cpl_base::log::Sink;
use cpl_base::tool::{Root, World};
use cpl_db::db::{Db, DbError};
use cpl_diag::{Diagnostic, Span};
use cpl_syntax::TokenKind;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Std's texts by module name, the core first.
pub type StdTexts = Arc<[(String, Arc<str>)]>;

/// A database for a workspace, its query keys named and `Db::each` on threads.
pub fn db() -> Db {
    db_with(true, None)
}

/// A database for a workspace: `Db::each` on threads or, without `threads`, in key order on
/// the calling thread; every query logging to `log` if given (signals.md 4.2).
pub fn db_with(threads: bool, log: Option<Arc<dyn Sink + Send + Sync>>) -> Db {
    let db = match log {
        Some(sink) => Db::logged(sink),
        None => Db::default(),
    };
    let db = db.named(crate::show::namer());
    match threads {
        true => db.spawning(Arc::new(crate::threads::Threads)),
        false => db,
    }
}

/// The answers query `name` holds; `Err` lists the queries that hold any, for a name none
/// matches.
pub fn rows(db: &Db, name: &str) -> Result<Vec<Row>, Vec<&'static str>> {
    db.rows(name).ok_or_else(|| db.queries())
}

/// Every lowering answer the build `key` computed, whether or not it builds (`cpl-dev emitted
/// --lowered`).
pub fn lowered(db: &Db, key: &BuildKey) -> String {
    let _ = program(db, key);
    crate::linked::answers(db, Some(&key.root))
}

/// Impl lookup in resolution order by trait, plus the derived impls
/// superseded by written ones. Use stable ids so the dump is independent
/// of table positions and of the order programs enter a workspace.
pub fn coherence(db: &Db, root: Option<&FileId>) -> Result<String, Box<Diag>> {
    use crate::front::answers::ImplsOf;
    use std::fmt::Write;

    let scope = crate::linked::Scope::for_root(root);
    let index = db
        .get::<ImplsOf>(&scope)
        .map_err(|e| Box::new(Diag::internal(&e)))?
        .0;
    let mut out = String::new();
    for (tr, ranked) in &index.ranked {
        writeln!(out, "trait {tr:?} {ranked:?}").unwrap();
    }
    for (id, home) in &index.homes {
        if home.replaced {
            writeln!(out, "replaced {id:?}").unwrap();
        }
    }
    Ok(out)
}

/// `lowered` for every std fn, checked over std alone (`cpl-dev emitted --std`).
pub fn lowered_std(db: &Db) -> String {
    crate::linked::std_answers(db)
}

/// How many answers each query has computed, not taken from its memo: what an edit cost.
pub fn computed(db: &Db) -> BTreeMap<&'static str, usize> {
    db.computed().into_iter().collect()
}

/// Each fn the program `root` declares and each of its statements, with its diagnostics, and
/// every diagnostic of it: the view of a program that need not compile (contract 3).
pub fn units(
    db: &Db,
    root: &FileId,
    judge: Option<&Judge>,
    checks: Checks,
) -> (Vec<Unit>, Vec<Diag>) {
    crate::units(db, root, judge, checks)
}

/// How many keys each query has answered (check counter.check-work).
pub fn keys(db: &Db) -> BTreeMap<&'static str, usize> {
    db.keys().into_iter().collect()
}

/// Each std module and the diagnostics checking every one of its fns gives, not only those a
/// program reaches (suite 4).
pub fn std_unchecked(db: &Db, judge: Option<&Judge>, checks: Checks) -> Vec<(String, Vec<Diag>)> {
    crate::std_said::std_unchecked(db, judge, checks)
}

/// Std's texts: those built in, or those of the directory `dir`, read now.
pub fn std_texts(dir: Option<&Path>) -> StdTexts {
    crate::front::host::std_texts(dir).into()
}

/// The text `file` was given, std's module texts included; a db error, which `diagnostics`
/// says, gives none.
pub fn source(db: &Db, file: &FileId) -> Option<Arc<str>> {
    crate::answered::answered(db, db.input::<Source>(file))
}

/// Files declaring possible library lints for this program, including std.
pub fn lint_sources(db: &Db, root: &FileId) -> Vec<FileId> {
    let loaded = crate::front::load(db, root);
    loaded
        .modules
        .iter()
        .zip(&loaded.texts)
        .filter(|(_, text)| text.text.contains("@lint"))
        .filter_map(|(module, _)| module.file.clone())
        .collect()
}

/// The modules supplying each name available to programs without an import.
pub fn prelude(db: &Db) -> Arc<BTreeMap<String, String>> {
    crate::answered::answered(
        db,
        db.get::<crate::front::LibManifest>(&cpl_base::ids::LibId::Std)
            .map(|std| std.prelude.clone()),
    )
}

/// Sets `texts` as the database's std.
pub fn set_std(db: &Db, texts: &StdTexts) -> Result<(), DbError> {
    crate::front::set_std(db, texts)
}

/// Sets `file`'s text, and where the libraries it uses are: the folders the `cp.toml` at or
/// above it names on disk, or none in a closed world.
pub fn set_file(db: &Db, file: &FileId, text: Arc<str>, world: World) -> Result<(), DbError> {
    let roots = match world {
        World::Disk => {
            let dir = Path::new(file.path())
                .parent()
                .filter(|d| !d.as_os_str().is_empty());
            Roots::std().with(crate::front::host::libs(dir.unwrap_or(Path::new("."))))
        }
        World::Closed => Roots::std(),
    };
    db.set::<Source>(file.clone(), text)?;
    db.set::<Libraries>(file.clone(), roots.libraries())
}

/// `file`'s text set to `text`, its libraries kept: a rename tried on a fork of the database.
pub fn retext(db: &Db, file: &FileId, text: Arc<str>) -> Result<(), DbError> {
    db.set::<Source>(file.clone(), text)
}

/// Whether `text` is one name as the lexer reads it: an identifier, not a keyword.
pub fn is_name(text: &str) -> bool {
    let lexed = cpl_syntax::lex(text);
    let mut written = lexed.tokens.iter().filter(|t| !t.span.is_empty());
    let whole = Span::new(0, text.len() as u32);
    let one = written
        .next()
        .is_some_and(|t| t.kind == TokenKind::Ident && t.span == whole);
    one && written.next().is_none() && lexed.diagnostics.is_empty()
}

pub fn remove_file(db: &Db, file: &FileId) -> Result<(), DbError> {
    db.remove::<Source>(file)?;
    db.remove::<Libraries>(file)
}

/// Reads from disk the library files `roots` use that the database lacks, after reading again
/// each of `again` (files read before, so an edit on disk is seen); the files it holds after.
/// Only a writer calls it: a reader never sets an input.
pub fn read_libraries(db: &Db, roots: &[FileId], again: &[FileId]) -> Result<Vec<FileId>, DbError> {
    let mut read = Vec::new();
    for f in again {
        match std::fs::read_to_string(f.path()) {
            Ok(text) => {
                db.set::<Source>(f.clone(), text.into())?;
                read.push(f.clone());
            }
            Err(_) => db.remove::<Source>(f)?,
        }
    }
    let lacks = || {
        (roots.iter())
            .flat_map(|r| {
                (crate::front::load(db, r).missing.iter())
                    .map(|(_, p)| p.clone())
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    read.extend(crate::read_missing(db, lacks)?);
    Ok(read)
}

/// Every front-half diagnostic of the program `root` and the layer that found it: each layer
/// through ownership checking, never link (editor features/diagnostics.md 1).
pub fn checked(
    db: &Db,
    root: &FileId,
    judge: Option<Judge>,
    checks: Checks,
) -> Vec<(Stage, Diagnostic)> {
    let build = Build::program(judge, checks);
    let mut diagnostics = said(crate::front(db, root, &build, None).as_ref());
    if diagnostics.is_empty() {
        match crate::check_only::unused_values(db, root, &build) {
            Ok(spans) => diagnostics.extend(spans.into_iter().map(|span| {
                let warning = Diagnostic::warning(
                    cpl_diag::codes::UNUSED_VALUE,
                    span,
                    "this expression discards its value",
                )
                .with_help("use the value or allow `discarded_result` in this scope");
                (Stage::Check, warning)
            })),
            Err(e) => diagnostics.push((Stage::Check, internal(&e))),
        }
    }
    diagnostics
}

/// Evidence from checking, before matching mutations to written assignments.
#[derive(Clone, Copy)]
pub enum LintFact {
    Finding(&'static cpl_diag::lint::Rule),
    Mutation,
    SliceIndex,
    ListIndex,
}

/// Lint findings that require resolved calls and inferred types.
pub fn typed_lints(
    db: &Db,
    root: &FileId,
    judge: Option<Judge>,
    checks: Checks,
) -> Result<Vec<(Span, crate::host::LintFact)>, DbError> {
    crate::check_only::typed_lints(db, root, &Build::program(judge, checks))
}

/// The root of `file`'s memoized parse, which a cursor's syntax is read from; `None` for a file
/// the database does not hold.
pub fn tree(db: &Db, file: &FileId) -> Option<cpl_syntax::SyntaxNode> {
    let parsed = crate::answered::answered(db, db.get::<crate::front::items::Parse>(file));
    parsed.map(|p| cpl_syntax::SyntaxNode::new_root(p.green))
}

/// What the parser rejects in `file`, from its memoized parse alone: no later layer runs
/// (editor/core.md 3, `Depth::Syntax`). A db error is one internal error.
pub fn syntax(db: &Db, file: &FileId) -> Vec<Diagnostic> {
    match db.get::<crate::front::items::Parse>(file) {
        Ok(parsed) => parsed.map_or_else(Vec::new, |p| p.diagnostics.to_vec()),
        Err(e) => vec![internal(&e)],
    }
}

/// Each name token of program `root`'s file and the declaration it names
/// (editor/resolution.md §5).
pub fn names(
    db: &Db,
    root: &FileId,
    judge: Option<Judge>,
    checks: Checks,
) -> Result<Index, DbError> {
    crate::index::index(db, root, &Build::program(judge, checks))
}

/// The diagnostics of a checked front half by stage, every span in the program's file; a db
/// error is one internal error, never an empty list that would show broken code as clean
/// (editor/core.md 3, audit B2).
pub(crate) fn said(front: Result<&Front, &DbError>) -> Vec<(Stage, Diagnostic)> {
    let internal;
    let diags: &[Diag] = match front {
        Ok(front) => &front.diags,
        Err(e) => {
            internal = [Diag::internal(e)];
            &internal
        }
    };
    in_program(diags)
}

/// `diags` with every span in the program's file.
pub(crate) fn in_program(diags: &[Diag]) -> Vec<(Stage, Diagnostic)> {
    fn elsewhere(d: &Diag) -> Option<&crate::At> {
        d.at.as_ref().filter(|a| a.file != PROGRAM)
    }
    let own = diags
        .iter()
        .any(|d| d.at.is_some() && elsewhere(d).is_none());
    (diags.iter())
        .filter_map(|d| match elsewhere(d) {
            None => Some((d.stage, d.diagnostic())),
            Some(_) if own => None,
            Some(at) => Some((d.stage, placed_elsewhere(d, at))),
        })
        .collect()
}

/// A diagnostic placed in another module, said at the start of the program's file and naming
/// where it is: one beside a diagnostic of the program's own follows from it (recovery.md R4),
/// and is dropped instead.
fn placed_elsewhere(d: &Diag, at: &crate::At) -> Diagnostic {
    Diagnostic {
        message: format!("in `{}` at {}:{}: {}", at.file, at.line, at.col, d.message),
        span: cpl_diag::Span::new(0, 0),
        labels: Vec::new(),
        fixes: Vec::new(),
        ..d.diagnostic()
    }
}

/// A db error as the internal-error diagnostic a tool shows for it.
pub fn internal(e: &DbError) -> Diagnostic {
    Diag::internal(e).diagnostic()
}

/// The program `key` builds, or every diagnostic that stops it, in layer order.
pub fn program(db: &Db, key: &BuildKey) -> Result<Arc<Program>, Arc<[Diag]>> {
    match db.get::<Linked>(key) {
        Ok(crate::linked::Built(built)) => built,
        Err(e) => Err(Arc::from(vec![Diag::internal(&e)])),
    }
}

/// Std's documentation, module by module in `StdModules` order, with its links filled
/// (plan/next/design/cli.md 10.1, `cpl doc`).
pub fn std_docs(db: &Db) -> Result<Vec<DocModule>, String> {
    let index = (db.get::<crate::front::LibManifest>(&cpl_base::ids::LibId::Std))
        .map_err(|e| e.to_string())?;
    let mut out = vec![crate::docs::builtin()];
    for n in index.names.iter() {
        let m = (db.get::<crate::docs::StdDocs>(n)).map_err(|e| e.to_string())?;
        out.push((*m).clone());
    }
    crate::docs::link(&mut out);
    Ok(out)
}

/// The hash of the std this build carries (`cpl-dev --std-hash`).
pub fn std_hash() -> String {
    cpl_std::hash()
}

/// The roots `text`, one file, declares: each free `@test`, `@check` and `@interactor`, by name.
/// A per-file fact, read from the file's own tree (R06.4.3, R06.4.17).
pub fn file_roots(text: &str) -> Vec<Root> {
    use cpl_syntax::{ast, ast::AstNode, grammar::Decorator};
    (cpl_syntax::parse(text).items())
        .filter_map(ast::Item::cast)
        .filter(|item| matches!(item.decl(), Some(ast::Decl::Fn(_))))
        .filter_map(|item| Some((item.name()?.text().to_string(), item.decorators())))
        .flat_map(|(name, ds)| {
            ds.into_iter().filter_map(move |d| {
                let mark = d.name().and_then(|n| Decorator::of(n.text()))?;
                if mark == Decorator::Alt {
                    return d.targets_program().then(|| Root::Alt(name.clone()));
                }
                if mark == Decorator::Gen {
                    return Some(Root::Generator(name.clone(), 0));
                }
                let d = mark;
                let roots = [
                    (Decorator::Test, Root::Test as fn(String) -> Root),
                    (Decorator::Interactor, Root::Interactor),
                    (Decorator::Check, Root::Checker),
                ];
                roots
                    .into_iter()
                    .find(|(mark, _)| *mark == d)
                    .map(|(_, root)| root(name.clone()))
            })
        })
        .collect()
}

/// Whether `text` declares a `@cache` field, whose writes stress reruns cold (R09.3.8).
pub fn has_cache(text: &str) -> bool {
    use cpl_syntax::{ast, ast::AstNode, grammar::Decorator};
    (cpl_syntax::parse(text).root.descendants())
        .filter_map(ast::Decorator::cast)
        .any(|d| d.name().and_then(|n| Decorator::of(n.text())) == Some(Decorator::Cache))
}

/// Whether `text` marks a `@grader` fn or mod, whose fns cross to the judge's grader (R10.1.3).
pub fn has_grader(text: &str) -> bool {
    use cpl_syntax::{ast, ast::AstNode, grammar::Decorator};
    (cpl_syntax::parse(text).root.descendants())
        .filter_map(ast::Decorator::cast)
        .any(|d| d.name().and_then(|n| Decorator::of(n.text())) == Some(Decorator::Grader))
}

/// Each inner `@alt(f)` fn of `text` with the fn it stands in for, `(alt, f)` (Rstress.1).
pub fn inner_alts(text: &str) -> Vec<(String, String)> {
    use cpl_syntax::{ast, ast::AstNode, grammar::Decorator};
    (cpl_syntax::parse(text).items())
        .filter_map(ast::Item::cast)
        .filter(|item| matches!(item.decl(), Some(ast::Decl::Fn(_))))
        .filter_map(|item| {
            let alt = item.name()?.text().to_string();
            let d = (item.decorators().into_iter())
                .find(|d| d.name().and_then(|n| Decorator::of(n.text())) == Some(Decorator::Alt))?;
            let Some(ast::Expr::Name(of)) = d.args()?.args().next()?.value() else {
                return None;
            };
            let of = of.ident()?.text().to_string();
            (of != "program").then_some((alt, of))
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

/// `root` checked and no further (check.md 8, K0): the isolated check harness's answer. A query
/// that fails is the answer's one diagnostic, an internal error.
pub fn check_only(
    db: &Db,
    root: &FileId,
    judge: Option<crate::Judge>,
    checks: crate::Checks,
) -> CheckOnly {
    let build = Build::program(judge, checks);
    crate::check_only::check_only(db, root, &build).unwrap_or_else(|e| CheckOnly {
        diagnostics: in_program(&[Diag {
            stage: Stage::Check,
            ..Diag::internal(&e)
        }]),
        bodies: Vec::new(),
    })
}

/// The inclusive bounds for direct integer inputs, in program order. Resolve
/// @input through the checker so an ordinary call with the same name never
/// supplies a draw. More complex input shapes need an explicit generator.
pub fn stress_ranges(db: &Db, key: &BuildKey) -> Result<Option<Vec<(i64, i64)>>, DbError> {
    use crate::{
        check::Resolution,
        linked::{Declared, Top},
    };
    use cpl_ty::ty::Ty;
    let build = cpl_base::build::Build::program(key.judge.clone(), key.checks).checking();
    let top = db.get::<Top>(&(key.root.clone(), build))?.0;
    let decls = db.get::<Declared>(&key.root)?.0;
    let mut ranges = Vec::new();
    for r in &top.typed.resolved {
        let Resolution::Fn { fn_, .. } = &r.to else {
            continue;
        };
        if !decls.input_fns.contains(fn_) {
            continue;
        }
        let mut bindings = decls.top_values.iter().filter(|v| v.item == r.at.item);
        let (Some(v), None) = (bindings.next(), bindings.next()) else {
            return Ok(None);
        };
        let Some(local) = top.typed.locals.iter().find(|l| l.binds == Some(v.id)) else {
            return Ok(None);
        };
        let range = if let Ty::Range(lo, hi) = local.ty {
            (lo, hi)
        } else if local.ty == Ty::Int {
            v.within
        } else {
            return Ok(None);
        };
        ranges.push(range);
    }
    Ok(Some(ranges))
}

/// Random access to the CLI stress stream, with zero-based draw numbers.
pub fn case_seed(seed: u64, index: u64) -> u64 {
    let mut state = seed.wrapping_add(index.wrapping_mul(cpl_ir::ops::RAND_STEP));
    draw(&mut state)
}

/// Derive one case seed or one bounded input from the same stream as rand().
pub fn draw(state: &mut u64) -> u64 {
    cpl_ir::ops::rand_word(state)
}
