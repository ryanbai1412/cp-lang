//! Ownership's queries: each item's check before link (`own::check`), against the signatures
//! of what it calls, and the effects of a program's bodies on its top-level state.

use crate::linked::{declared, marked, MarkedTop, Scope, Shared, StdDeclared};
use cpl_next_base::build::Build;
use cpl_next_base::ids::FileId;
use cpl_next_db::db::{Db, DbError, Query};
use std::sync::Arc;

/// The bodies of fn `g`'s group in `scope`, lowered and marked.
fn group_fns(
    db: &Db,
    scope: &Scope,
    build: &Build,
    g: cpl_next_ty::ty::FnId,
) -> Result<Vec<cpl_next_ir::ir::Func<cpl_next_ty::ty::Ty>>, DbError> {
    let m = marked(db, &(scope.clone(), build.clone(), true, g))?;
    let mut fs: Vec<_> = m
        .map(|(group, _)| group.into_values().collect())
        .unwrap_or_default();
    fs.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(fs)
}

/// The fns of std's scope, which a program's calls name too.
fn std_fns(db: &Db) -> Result<std::collections::BTreeSet<cpl_next_ty::ty::FnId>, DbError> {
    Ok(db.get::<StdDeclared>(&())?.0.fns.ids().collect())
}

/// The bodies of the fns `fs` call by name, from the scope each is declared in: what a check
/// of `fs` reads their signatures from.
fn callee_fns(
    db: &Db,
    scope: &Scope,
    build: &Build,
    fs: &[cpl_next_ir::ir::Func<cpl_next_ty::ty::Ty>],
) -> Result<Vec<cpl_next_ir::ir::Func<cpl_next_ty::ty::Ty>>, DbError> {
    let of_std = std_fns(db)?;
    let mut out = Vec::new();
    for g in cpl_next_own::fns_called(&fs.iter().collect::<Vec<_>>()) {
        let at = if of_std.contains(&g) {
            Scope::Std
        } else {
            scope.clone()
        };
        out.extend(group_fns(db, &at, build, g)?);
    }
    Ok(out)
}

/// The program's groups: its top level (`None`) and each fn it declares.
fn program_groups(db: &Db, root: &FileId) -> Result<Vec<Option<cpl_next_ty::ty::FnId>>, DbError> {
    let d = declared(db, &Scope::Program(root.clone()))?;
    let of_std = std_fns(db)?;
    let fns = d.fns.ids().filter(|g| !of_std.contains(g)).map(Some);
    Ok(std::iter::once(None).chain(fns).collect())
}

/// The bodies of a program group: the top level's, or fn `g`'s.
fn program_group(
    db: &Db,
    root: &FileId,
    build: &Build,
    g: Option<cpl_next_ty::ty::FnId>,
) -> Result<Vec<cpl_next_ir::ir::Func<cpl_next_ty::ty::Ty>>, DbError> {
    match g {
        None => Ok(db
            .get::<MarkedTop>(&(root.clone(), build.clone()))?
            .0
            .funcs
            .clone()),
        Some(g) => group_fns(db, &Scope::Program(root.clone()), build, g),
    }
}

/// `own_effects(root, build)`: what each body of the program `root` does through its captures
/// and to its top-level state (decision 761), settled over the program's fns. Std declares no
/// top-level state, and a call into std follows the callee's signature.
pub struct OwnEffects;
impl Query for OwnEffects {
    type Key = (FileId, Build);
    type Value = Shared<cpl_next_own::Effects>;
    const NAME: &'static str = "own_effects";
    fn compute(db: &Db, (root, build): &Self::Key) -> Result<Self::Value, DbError> {
        let scope = Scope::Program(root.clone());
        let d = declared(db, &scope)?;
        let globals = db
            .get::<MarkedTop>(&(root.clone(), build.clone()))?
            .0
            .globals
            .clone();
        let mut item = Vec::new();
        for g in program_groups(db, root)? {
            item.extend(program_group(db, root, build, g)?);
        }
        let callees = callee_fns(db, &scope, build, &item)?;
        let view = crate::inputs::OwnView(&*d);
        let fx = cpl_next_own::effects(
            &view,
            item.iter().collect(),
            callees.iter().collect(),
            &globals,
        );
        Ok(Shared(Arc::new(fx)))
    }
}

/// `own_check(scope, build, g)`: the ownership errors of fn `g`'s group (`None`: a program's top
/// level), checked once before link against the signatures of what it calls (`own::check`).
pub struct OwnCheck;
impl Query for OwnCheck {
    type Key = (Scope, Build, Option<cpl_next_ty::ty::FnId>);
    type Value = Vec<cpl_next_decls::diag::Msg>;
    const NAME: &'static str = "own_check";
    fn compute(db: &Db, (scope, build, g): &Self::Key) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let (item, globals, effects) = match (scope, g) {
            (Scope::Program(root), _) => {
                let top = db.get::<MarkedTop>(&(root.clone(), build.clone()))?.0;
                let fx = db.get::<OwnEffects>(&(root.clone(), build.clone()))?.0;
                let item = program_group(db, root, build, *g)?;
                (item, top.globals.clone(), (*fx).clone())
            }
            (Scope::Std, Some(g)) => (
                group_fns(db, scope, build, *g)?,
                Vec::new(),
                Default::default(),
            ),
            (Scope::Std, None) => return Ok(Vec::new()),
        };
        let callees = callee_fns(db, scope, build, &item)?;
        let view = crate::inputs::OwnView(&*d);
        let said = cpl_next_own::check(
            &view,
            &effects,
            item.iter().collect(),
            callees.iter().collect(),
            &globals,
        );
        Ok(said.into_iter().map(|(_, m)| m).collect())
    }
}

/// The ownership errors of the program `root`: each of its groups', then those of each std fn
/// it reaches by name, once.
pub(crate) fn own_errors(
    db: &Db,
    root: &FileId,
    build: &Build,
) -> Result<Vec<cpl_next_decls::diag::Msg>, DbError> {
    let scope = Scope::Program(root.clone());
    let of_std = std_fns(db)?;
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut reached = Vec::new();
    let mut visit = |fs: &[cpl_next_ir::ir::Func<_>], reached: &mut Vec<_>| {
        let called = cpl_next_own::fns_called(&fs.iter().collect::<Vec<_>>());
        reached.extend(
            called
                .into_iter()
                .filter(|g| of_std.contains(g) && seen.insert(*g)),
        );
    };
    for g in program_groups(db, root)? {
        out.extend(db.get::<OwnCheck>(&(scope.clone(), build.clone(), g))?);
        visit(&program_group(db, root, build, g)?, &mut reached);
    }
    while let Some(g) = reached.pop() {
        out.extend(db.get::<OwnCheck>(&(Scope::Std, build.clone(), Some(g)))?);
        visit(&group_fns(db, &Scope::Std, build, g)?, &mut reached);
    }
    Ok(out)
}
