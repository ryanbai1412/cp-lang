//! A context's declaration (R09.1), its fields' types and defaults named by their nodes.
use super::forms::{FieldForm, TyForm};
use super::ModId;
use crate::sym::Sym;
use crate::syntax_ref::{node_ref, refs};
use cpl_base::ids::ItemId;

/// `context opt:` with its fields and their defaults (R09.1): values a `with` line sets for the
/// rest of a block, read as `opt.k`.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextDecl {
    pub item: ItemId,
    pub module: ModId,
    pub name: String,
    pub fields: Vec<CtxField>,
}

/// A context's field, its written type and its default named by their nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct CtxField {
    pub name: Sym,
    pub ty: Option<cpl_base::ids::NodeRef>,
    pub default: Option<cpl_base::ids::NodeRef>,
}

/// The fields `fs` of a context in item `item`, each type and default by its node there.
pub(super) fn ctx_fields(item: &ItemId, fs: &[FieldForm]) -> Vec<CtxField> {
    fs.iter().map(|f| ctx_field(item, f)).collect()
}

/// Field `f` of a context in item `item`, its type and default by their nodes there.
fn ctx_field(item: &ItemId, f: &FieldForm) -> CtxField {
    let ty = match &f.ty {
        TyForm::Written(t) => Some(node_ref(item, t)),
        TyForm::Param(_)
        | TyForm::SelfTy
        | TyForm::SelfAssoc(_)
        | TyForm::Named(..)
        | TyForm::Tuple(_)
        | TyForm::Record(_)
        | TyForm::Default(_)
        | TyForm::Unread(_) => None,
    };
    CtxField {
        name: f.name,
        ty,
        default: refs(item, f.default.clone()),
    }
}
