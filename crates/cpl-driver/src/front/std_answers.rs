//! Std's answers (items.md A3 (f)): each item's signature, each module's answer and the library's
//! answers, and std's declarations made from them. A library artifact holds the answers, so a
//! database that preloads them makes std without reading its source.
use super::*;
use cpl_items::decls::{ItemRows, LibAnswers, ModuleAnswer, Prepared, Signature};
use cpl_items::scope::{Kind, OwnNames};

/// `std_decls()`: std's declarations, made from its answers.
pub struct StdDecls;
impl Query for StdDecls {
    type Key = ();
    type Value = Shared<Prepared>;
    const NAME: &'static str = "std_decls";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Shared<Prepared>, DbError> {
        let (lib, items, modules) = std_answers(db)?;
        let p = Prepared::loaded(&lib, &items, &modules)
            .unwrap_or_else(|e| panic!("std's answers do not make std: {}", e.0));
        Ok(Shared(Arc::new(p)))
    }
}

/// Std's library answers, each item's signature and each module's answer.
pub(crate) type StdAnswers = (
    Arc<LibAnswers>,
    Vec<(ItemId, Arc<Signature>)>,
    Vec<ModuleAnswer>,
);

pub(crate) fn std_answers(db: &Db) -> Result<StdAnswers, DbError> {
    let lib = db.get::<StdLibAnswers>(&())?.0;
    let items = (lib.items.iter())
        .map(|i| Ok((i.clone(), db.get::<StdSignature>(i)?.0)))
        .collect::<Result<_, DbError>>()?;
    let manifest = db.get::<LibManifest>(&LibId::Std)?;
    let modules = manifest
        .module_map
        .keys()
        .iter()
        .map(|key| Ok(ModuleAnswer::clone(&db.get::<StdModuleAnswer>(key)?.0)))
        .collect::<Result<_, DbError>>()?;
    Ok((lib, items, modules))
}

/// `std_lib_answers()`: what loading std reads once: its items, its syntax, its library facts
/// and the rest of its layer.
pub struct StdLibAnswers;
impl Query for StdLibAnswers {
    type Key = ();
    type Value = Shared<LibAnswers>;
    const NAME: &'static str = "std_lib_answers";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Shared<LibAnswers>, DbError> {
        let p = db.get::<StdCollected>(&())?.0;
        let (mods, _, _) = std_reads(db)?;
        Ok(Shared(Arc::new(LibAnswers::of(&p, &mods))))
    }
}

/// `std_item_rows()`: which rows each std item declares.
pub struct StdItemRows;
impl Query for StdItemRows {
    type Key = ();
    type Value = Shared<ItemRows>;
    const NAME: &'static str = "std_item_rows";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Shared<ItemRows>, DbError> {
        let p = db.get::<StdCollected>(&())?.0;
        Ok(Shared(Arc::new(ItemRows::of(&p.d))))
    }
}

/// `std_signature(item)`: std item `item`'s rows, facts and diagnostics.
pub struct StdSignature;
impl Query for StdSignature {
    type Key = ItemId;
    type Value = Shared<Signature>;
    const NAME: &'static str = "std_signature";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, item: &ItemId) -> Result<Shared<Signature>, DbError> {
        let p = db.get::<StdCollected>(&())?.0;
        let rows = db.get::<StdItemRows>(&())?.0;
        Ok(Shared(Arc::new(rows.signature(&p.d, item))))
    }
}

/// `std_module_answer(m)`: what each name means in std's module `m`, what it exports and its
/// errors.
pub struct StdModuleAnswer;
impl Query for StdModuleAnswer {
    type Key = ModRef;
    type Value = Shared<ModuleAnswer>;
    const NAME: &'static str = "std_module_answer";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, key: &ModRef) -> Result<Shared<ModuleAnswer>, DbError> {
        let manifest = db.get::<LibManifest>(&LibId::Std)?;
        let Some(m) = manifest.module_map.position(key) else {
            // A dependency can be revalidated after its module disappears.
            return Ok(Shared(Arc::new(ModuleAnswer::default())));
        };
        let p = db.get::<StdCollected>(&())?.0;
        Ok(Shared(Arc::new(ModuleAnswer::of(&p.d, m))))
    }
}

/// `std_own_names(m)`: the names std's module `m` declares, read from its forms alone
/// (items.md 7a (l)), from which every scope that sees the module is made.
pub struct StdOwnNames;
impl Query for StdOwnNames {
    type Key = ModRef;
    type Value = Shared<OwnNames>;
    const NAME: &'static str = "std_own_names";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, key: &ModRef) -> Result<Shared<OwnNames>, DbError> {
        let manifest = db.get::<LibManifest>(&LibId::Std)?;
        let Some(m) = manifest.module_map.position(key) else {
            return Ok(Shared(Arc::new(OwnNames::default())));
        };
        let StdForms(read) = db.get::<crate::front::StdRead>(&manifest.names[m.0])?;
        let salt = db.input::<crate::front::StdKeysSalt>(&())?.unwrap_or(0);
        let none = std::collections::BTreeSet::new();
        // The core makes a struct or trait of each record shape, row and form std writes.
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let mut syms = cpl_items::sym::Syms::default();
        let mut made = Vec::new();
        if let (Some(c), Some(at)) = (lib.facts.core, &lib.layer.core_first) {
            if c == m {
                let std = crate::front::queries::Scope::Std;
                let records = db.get::<crate::front::answers::MadeRecords>(&std)?.0;
                made = records.made(at, &mut syms);
            }
        }
        let own = cpl_items::scope::own_names(&read, (&made, &syms), Kind::Library, salt, &none);
        Ok(Shared(Arc::new(own)))
    }
}
