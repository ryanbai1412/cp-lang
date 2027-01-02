//! Declaration syntax and operator heads, keyed independently of module positions.
use super::items::ItemOf;
use super::*;

/// The forms visible to declarations for a single offset-free item.
pub(crate) struct ItemForms;
impl Query for ItemForms {
    type Key = ItemId;
    type Value = Option<Arc<cpl_items::decls::read::ItemRead>>;
    const NAME: &'static str = "item_forms";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        let Some(node) = db.get::<ItemOf>(id)? else {
            return Ok(None);
        };
        let item = ast::Item::cast(SyntaxNode::new_root(node.green));
        Ok(item.map(|item| {
            Arc::new(cpl_items::decls::read::read_item(&Item {
                id: id.clone(),
                item,
            }))
        }))
    }
}

/// Item membership changes only if items are added, removed or reordered.
/// Inline modules take their own items from the load, not their parent's.
pub(crate) struct ModuleItems;
impl Query for ModuleItems {
    type Key = ModRef;
    type Value = Arc<[ItemId]>;
    const NAME: &'static str = "module_items";
    const STAGE: Topic = Topic::Parse;

    fn compute(db: &Computing<Self>, key: &ModRef) -> Result<Self::Value, DbError> {
        let items = match &key.lib {
            LibId::Std => db.get::<StdParsed>(&key.path.to_string())?.0.items.clone(),
            LibId::Named { root, .. } | LibId::Program(root) => {
                let load = db.get::<Loads>(root)?.0;
                let Some(m) = load.module_map.position(key) else {
                    return Ok(Arc::default());
                };
                load.modules[m.0].items.clone()
            }
        };
        Ok(items.iter().map(|it| it.id.clone()).collect())
    }
}

/// A change in the base library can change the meaning of a written
/// operator. Cut that dependency off at the selected trait and method.
struct OperatorOf;
impl Query for OperatorOf {
    type Key = (String, bool);
    type Value = Option<cpl_items::decls::read::OperatorHead>;
    const NAME: &'static str = "operator_head";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, (op, binary): &Self::Key) -> Result<Self::Value, DbError> {
        let base = db.get::<StdDecls>(&())?;
        Ok(cpl_items::decls::read::OperatorHead::lookup(
            &base.0.d, op, *binary,
        ))
    }
}

/// The module fold depends on declaration inputs, so an ordinary body
/// edit stops at ItemForms even in the edited module.
pub(crate) struct ModuleForms;
impl Query for ModuleForms {
    type Key = ModRef;
    type Value = Arc<cpl_items::decls::read::ModuleRead>;
    const NAME: &'static str = "module_forms";
    const STAGE: Topic = Topic::Decls;

    fn compute(db: &Computing<Self>, key: &ModRef) -> Result<Self::Value, DbError> {
        let items = db.get::<ModuleItems>(key)?;
        let mut forms = Vec::with_capacity(items.len());
        for id in items.iter() {
            let Some(item) = db.get::<ItemForms>(id)? else {
                continue;
            };
            let head = item
                .operator()
                .filter(|_| key.lib != LibId::Std)
                .map(|op| db.get::<OperatorOf>(&op))
                .transpose()?
                .flatten();
            forms.push((item, head));
        }
        Ok(Arc::new(cpl_items::decls::read::ModuleRead::from_items(
            forms.iter().map(|(item, head)| (item.as_ref(), *head)),
        )))
    }
}
