//! Locate a written struct before any signature is available. The module
//! fold assigns item-local ordinals and joins siblings of different arities.
use super::*;
use cpl_items::sig::WrittenStruct;
use cpl_ty::ty::StructId;

pub(super) struct ModuleStructs;
impl Query for ModuleStructs {
    type Key = ModRef;
    type Value = Shared<Vec<(StructId, Arc<WrittenStruct>)>>;
    const NAME: &'static str = "module_structs";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, key: &ModRef) -> Result<Self::Value, DbError> {
        let read = db.get::<ModuleForms>(key)?;
        let salt = db.input::<StdKeysSalt>(&())?.unwrap_or(0);
        let rows = cpl_items::sig::written_structs(&read, salt)
            .into_iter()
            .map(|(id, row)| (id, Arc::new(row)))
            .collect();
        Ok(Shared(Arc::new(rows)))
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct ProgramStruct {
    module: ModRef,
    last: bool,
    pub(super) written: Arc<WrittenStruct>,
}

impl cpl_base::show::Show for ProgramStruct {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        self.written.show(names, out);
    }
}

struct ProgramStructs;
impl Query for ProgramStructs {
    type Key = Scope;
    type Value = Shared<BTreeMap<StructId, ProgramStruct>>;
    const NAME: &'static str = "program_structs";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let modules = scope.module_map(db)?;
        let mut rows = BTreeMap::new();
        for module in modules.keys().iter().filter(|m| m.lib != LibId::Std) {
            let last = Some(module) == modules.keys().last();
            let structs = db.get::<ModuleStructs>(module)?.0;
            for (id, written) in structs.iter() {
                rows.entry(*id).or_insert_with(|| ProgramStruct {
                    module: module.clone(),
                    last,
                    written: written.clone(),
                });
            }
        }
        Ok(Shared(Arc::new(rows)))
    }
}

/// Cut off changes to other structs before converting fields or defaults.
pub(super) struct ProgramStructOf;
impl Query for ProgramStructOf {
    type Key = (Scope, StructId);
    type Value = Shared<Option<ProgramStruct>>;
    const NAME: &'static str = "program_struct";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, (scope, s): &Self::Key) -> Result<Self::Value, DbError> {
        let rows = db.get::<ProgramStructs>(scope)?.0;
        Ok(Shared(Arc::new(rows.get(s).cloned())))
    }
}

impl ProgramStruct {
    /// `f` of the struct, its module's view, the tables and the domains its types may name.
    pub(super) fn with<T>(
        &self,
        db: &Db,
        scope: &Scope,
        f: impl FnOnce(
            &ItemId,
            &cpl_items::sig::StructForm,
            &cpl_items::decls::View,
            &crate::db_items::DbItems,
            cpl_items::decls::Doms,
        ) -> T,
    ) -> Result<T, DbError> {
        let view = db
            .get::<ScopeOf>(&(scope.clone(), self.module.clone()))?
            .0
            .view
            .clone();
        let items = crate::db_items::DbItems::new(db, scope);
        let none = Default::default();
        let doms = cpl_items::decls::Doms {
            own: &none,
            top: self
                .last
                .then_some(&items as &dyn cpl_items::views::DomFacts),
        };
        Ok(f(
            &self.written.item,
            &self.written.form,
            &view,
            &items,
            doms,
        ))
    }
}

/// A field edit changes this answer only if it changes which sets a struct needs.
pub(super) struct SetInputsOf;
impl Query for SetInputsOf {
    type Key = (Scope, StructId);
    type Value = cpl_items::decls::SetInputs;
    const NAME: &'static str = "struct_set_inputs";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, (scope, s): &Self::Key) -> Result<Self::Value, DbError> {
        let std_owner = db.get::<RowOwnersOf>(&Scope::Std)?.0;
        if let Some(item) = std_owner.of_struct(*s) {
            let sig = db.get::<SignatureOf>(&(Scope::Std, item.clone()))?.0;
            let row = sig.structs.iter().find(|(x, _, _)| x == s);
            return Ok(cpl_items::decls::SetInputs {
                direct: row.map_or(0, |(_, r, _)| r.n_sets),
                fields: Vec::new(),
            });
        }
        let source = db.get::<ProgramStructOf>(&(scope.clone(), *s))?.0;
        let Some(p) = source.as_ref() else {
            return Ok(Default::default());
        };
        p.with(db, scope, |item, sd, view, items, doms| {
            cpl_items::decls::set_inputs(item, sd, view, items, items, doms)
        })
    }
}
