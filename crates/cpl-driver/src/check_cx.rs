//! The driver's `check::Cx`: what a check reads, wired to the declarations and queries.

use crate::answered::answered;
use crate::linked::{self, Scope};
use cpl_base::build::Build;
use cpl_check as check;
use cpl_db::db::{Db, DbError};
use cpl_items::decls;
use cpl_items::modules::{Loaded, Text};
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::SyntaxNode;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Bodies read through the per-item queries, so a check depends only on the items it reads and
/// an edit inside one item leaves every other item's check standing (db.md, early cutoff). A
/// module's whole text is loaded only for a fix that edits outside the items, such as an added
/// `use` line.
pub(crate) struct DbBodies<'a> {
    db: &'a Db,
    scope: Scope,
    whole: OnceLock<std::sync::Arc<Loaded>>,
    /// Per program item read for its lines: the line it starts on and where each later line
    /// starts within it.
    lines: Mutex<BTreeMap<cpl_base::ids::ItemId, ItemLines>>,
}

/// The line an item starts on, and where each later line starts within it.
type ItemLines = (u32, Arc<[u32]>);

impl<'a> DbBodies<'a> {
    pub fn new(db: &'a Db, scope: &Scope) -> DbBodies<'a> {
        DbBodies {
            db,
            scope: scope.clone(),
            whole: OnceLock::new(),
            lines: Mutex::default(),
        }
    }
}

impl cpl_items::views::Lines for DbBodies<'_> {
    fn program_line(&self, at: &cpl_base::ids::SourceId) -> u32 {
        // Only the program's own lines are shown (Rtrace.1).
        if &*at.item.module != cpl_base::ids::PROGRAM {
            return 0;
        }
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        let (first, within) = lines.entry(at.item.clone()).or_insert_with(|| {
            let first = answered(
                self.db,
                self.db.get::<crate::front::items::ItemLine>(&at.item),
            );
            let text = cpl_items::views::Bodies::item(self, &at.item)
                .map(|i| i.syntax().text().to_string())
                .unwrap_or_default();
            let within = text
                .match_indices('\n')
                .map(|(i, _)| i as u32 + 1)
                .collect();
            (first.unwrap_or(0), within)
        });
        *first + within.partition_point(|s| *s <= at.span.start) as u32
    }
}

impl cpl_items::views::Bodies for DbBodies<'_> {
    fn item(&self, id: &cpl_base::ids::ItemId) -> Option<ast::Item> {
        // An item the db cannot read is one the file does not hold, as the loaded bodies say.
        let item = answered(self.db, self.db.get::<crate::front::items::ItemOf>(id))?;
        ast::Item::cast(SyntaxNode::new_root(item.green))
    }
    fn source(&self, at: &cpl_base::ids::SourceId) -> &Text {
        let whole =
            (self.whole).get_or_init(|| crate::front::queries::loaded(self.db, &self.scope));
        whole.text_of(at)
    }
}

/// What a check reads, answered by the driver: the declarations, the loaded bodies and the
/// queries a keyed check asks.
pub(crate) struct CheckCx<'a> {
    pub d: &'a decls::Decls,
    pub bodies: &'a dyn cpl_items::views::Bodies,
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
    fn bodies(&self) -> &'a dyn cpl_items::views::Bodies {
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
    targs: &[cpl_ty::ty::Ty],
) -> Result<Vec<(cpl_ty::ty::LambdaId, crate::check::LambdaInfo)>, DbError> {
    use cpl_ty::ty::BodyOf;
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
