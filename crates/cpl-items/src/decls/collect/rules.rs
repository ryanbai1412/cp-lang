//! The forms a program's layer reads of the modules it does not build.

use super::Prepared;
use crate::attrs::Decorator;
use crate::decls::forms::{AttrForm, Form};
use cpl_base::ids::ItemId;
use std::sync::Arc;

/// The prepared modules contribute their rules, the rest contribute all their forms.
pub(super) fn forms_of<'a>(
    base: Option<&'a Prepared>,
    read: &'a [Vec<(ItemId, Form)>],
) -> Vec<&'a [(ItemId, Form)]> {
    let rules = base.map_or(&[][..], |b| &b.rules[..]);
    rules
        .iter()
        .chain(&read[rules.len()..])
        .map(Vec::as_slice)
        .collect()
}

/// Each module's rule forms, which a program's layer reads beside its own.
pub(super) fn rules_of(forms_of: &[&[(ItemId, Form)]]) -> Arc<Vec<Vec<(ItemId, Form)>>> {
    let rules = (forms_of.iter()).map(|fs| (fs.iter()).filter(|(_, f)| rule_form(f)).cloned());
    Arc::new(rules.map(Iterator::collect).collect())
}

/// Whether a program's layer reads `f` of a module it does not build: every trait, the structs
/// and fns that fill a role or mark a memo table, and top-level `let`s. Its derives, laws,
/// comparisons, conversions, positions and memo tables read std through these alone.
fn rule_form(f: &Form) -> bool {
    let roled = |attrs: &[AttrForm]| {
        (attrs.iter())
            .any(|a| crate::decls::form_role(a).is_some() || a.attr == Decorator::MemoTable)
    };
    match f {
        Form::Trait(_) => true,
        Form::Struct(s) => roled(&s.attrs),
        Form::Fn(f) => roled(&f.attrs),
        Form::Stmt(s) => matches!(s, cpl_syntax::ast::Stmt::Let(_)),
        Form::Enum(_)
        | Form::Impl(_)
        | Form::Alias(_)
        | Form::Const { .. }
        | Form::Context { .. }
        | Form::Domain(_)
        | Form::Use(_)
        | Form::Other(_) => false,
    }
}

/// Records belong to core even when the structural impl comes from another module.
pub(super) fn derived_target(
    d: &super::Decls,
    own: &super::OwnNames,
    mi: usize,
    name: &str,
    form: &Form,
) -> Option<super::StructId> {
    use super::{Named, TyForm};
    let found = own[mi].get(name).or_else(|| {
        own[d.core?.0]
            .get(name)
            .filter(|n| matches!(n, Named::Struct(s) if d.structs[s].record))
    });
    let Named::Struct(id) = found.copied()? else {
        return None;
    };
    let arity = if let Form::Impl(super::ImplForm {
        self_ty: TyForm::Named(_, args),
        ..
    }) = form
    {
        args.len()
    } else {
        0
    };
    Some(super::super::tyconv::by_arity(&d.struct_arity, id, arity))
}
