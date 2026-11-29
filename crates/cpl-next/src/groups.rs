//! A group's bodies checked whole (contract 03, R11.2.6): std's groups over std alone, and each
//! library module over what it reads, each once, with the same answer whichever program imports
//! it. What a command says of an answer is the facade's to choose.

use cpl_contract::FileId;
use cpl_next_db::db::{Db, DbError, Query, Shared};
use cpl_next_db::items::LibraryModule;
use cpl_next_decls::{decls, modules};
use cpl_next_ir::build::{Build, Checks, Judge};
use std::sync::Arc;

use super::{check, checker, consts, staged, Diag, Stage};

/// A group of modules checked whole: std's `StdComponents` group `c` (no `root`), or the `c`th
/// of the library modules the program at `root` reads (`LibModules`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GroupKey {
    pub root: Option<FileId>,
    pub c: usize,
}

impl GroupKey {
    pub fn std(c: usize) -> GroupKey {
        GroupKey { root: None, c }
    }
    pub fn lib(root: FileId, c: usize) -> GroupKey {
        GroupKey {
            root: Some(root),
            c,
        }
    }
}

/// `lib_modules(root)`: the library modules the file `root` reads, in load order, each inline
/// module with its file's, and `root` itself when it is a library module. Imports are acyclic
/// (R11.2.2), so each is its own group.
pub struct LibModules;
impl Query for LibModules {
    type Key = FileId;
    type Value = Arc<[String]>;
    const NAME: &'static str = "lib_modules";
    fn compute(db: &Db, root: &FileId) -> Result<Arc<[String]>, DbError> {
        let std = db.get::<modules::StdIndexed>(&())?;
        let l = match db.get::<LibraryModule>(root)? {
            Some(m) => modules::load_library(db, root, &m),
            None => modules::load(db, root),
        };
        Ok((l.modules.iter().skip(std.names.len()))
            .filter(|m| m.within.is_none() && m.name != modules::PROGRAM)
            .map(|m| m.name.clone())
            .collect())
    }
}

/// `group_bodies(key)`: the diagnostics of each of the group's own modules, by place (std's in
/// `StdModules`, a library's in `LibModules`), every body of the group checked.
pub struct GroupBodies;
impl Query for GroupBodies {
    type Key = (GroupKey, Option<Judge>, Checks);
    type Value = Shared<Vec<(usize, Vec<Diag>)>>;
    const NAME: &'static str = "group_bodies";
    fn compute(db: &Db, (key, judge, checks): &Self::Key) -> Result<Self::Value, DbError> {
        let ds = match &key.root {
            None => super::std_group_unchecked(db, key.c, judge.as_ref(), *checks),
            Some(root) => lib_group(db, root, key.c, judge.as_ref(), *checks)?,
        };
        Ok(Shared(Arc::new(ds)))
    }
}

/// Library module `c` of `root`'s, loaded over what it reads with no program, every body of it
/// and of its inline modules checked.
fn lib_group(
    db: &Db,
    root: &FileId,
    c: usize,
    judge: Option<&Judge>,
    checks: Checks,
) -> Result<Vec<(usize, Vec<Diag>)>, DbError> {
    let names = db.get::<LibModules>(root)?;
    let Some(m) = names.get(c) else {
        return Ok(Vec::new());
    };
    let std = db.get::<modules::StdDecls>(&())?;
    let loaded = modules::load_library(db, root, m);
    let places = loaded.group_of(m);
    let d = decls::collect(
        &std.0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
        &places,
    );
    let at: Vec<decls::ModId> = places.into_iter().map(decls::ModId).collect();
    let values = consts::Evaluator::new(&d, &loaded);
    let build = Build::program(judge.cloned(), checks);
    let t = checker(
        &d,
        &loaded,
        &values,
        build,
        &at,
        &check::Ids::default(),
        &[],
    )
    .finish()
    .0;
    let own: Vec<&str> = at.iter().map(|i| d.module_names[i.0].as_str()).collect();
    let of = |x: &Diag| (x.at.as_ref().map(|a| a.file.clone())).or(x.module.clone());
    let ds = (staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(staged(Stage::Check, &t.errors, &loaded, &[]))
        .filter(|x| of(x).is_some_and(|f| own.contains(&f.as_str())))
        .collect();
    Ok(vec![(c, ds)])
}
