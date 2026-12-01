//! The driver's `check::Cx`: what a check reads, wired to the declarations and queries.

use crate::linked::{self, Scope};
use cpl_next_base::build::Build;
use cpl_next_check as check;
use cpl_next_db::db::{Db, DbError};
use cpl_next_decls::decls;

/// What a check reads, answered by the driver: the declarations, the loaded bodies and the
/// queries a keyed check asks.
pub(crate) struct CheckCx<'a> {
    pub d: &'a decls::Decls,
    pub bodies: &'a dyn cpl_next_decls::views::Bodies,
    pub consts: &'a dyn check::Consts,
    pub keyed: &'a dyn check::Keyed,
}

impl<'a> check::Cx<'a> for CheckCx<'a> {
    fn views(&self) -> check::Views<'a> {
        check::Views {
            items: self.d,
            names: self.d,
            item_errors: self.d,
            facts: self.d,
            rows: self.d,
            marks: self.d,
            role_structs: self.d,
            shapes: self.d,
            methods: self.d,
            doms: self.d,
            tables: self.d,
            top: self.d,
            syms: &self.d.syms,
            program: self.d.program,
        }
    }
    fn bodies(&self) -> &'a dyn cpl_next_decls::views::Bodies {
        self.bodies
    }
    fn consts(&self) -> &'a dyn check::Consts {
        self.consts
    }
    fn keyed(&self) -> &'a dyn check::Keyed {
        self.keyed
    }
}

/// The lambdas `targs` name, each from the answer of the body that makes it.
pub(crate) fn lambdas_named(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    targs: &[cpl_next_ty::ty::Ty],
) -> Result<Vec<(cpl_next_ty::ty::LambdaId, crate::check::LambdaInfo)>, DbError> {
    use cpl_next_ty::ty::BodyOf;
    let mut ids = Vec::new();
    targs.iter().for_each(|t| t.lambdas(&mut ids));
    let mut found = Vec::new();
    for id in ids {
        let made: Vec<_> = match (id.owner, scope) {
            (BodyOf::Top, Scope::Program(root)) => db
                .get::<linked::Top>(&(root.clone(), build.clone()))?
                .0
                .lambdas
                .clone(),
            (BodyOf::Top, Scope::Std) => Vec::new(),
            (BodyOf::Fn(f), _) => {
                (db.get::<linked::Body>(&(scope.clone(), build.clone(), tops, f))?)
                    .map_or_else(Vec::new, |a| a.0.lambdas.clone())
            }
            (BodyOf::Const(c), _) => {
                (db.get::<linked::ConstValue>(&(scope.clone(), build.clone(), c))?)
                    .map_or_else(Vec::new, |a| a.0.lambdas.clone().into_iter().collect())
            }
        };
        found.extend(made.into_iter().filter(|(l, _)| *l == id));
    }
    Ok(found)
}
