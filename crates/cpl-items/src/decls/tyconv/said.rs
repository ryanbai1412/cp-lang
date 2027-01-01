//! What converting a type says, and the error type each saying causes.

use super::{path_text, Named, TyCx};
use cpl_base::ids::ItemId;
use cpl_base::msg::Msg;
use cpl_base::unbuilt::Unbuilt;
use cpl_syntax::ast::{self as next, AstNode, Expr, Type};
use cpl_ty::ty::{Cause, DiagRef, Layer, Ty};

/// Use the parameter kind of the enclosing type when known. A value read
/// from input in a type slot needs different advice from a runtime modulus.
pub(super) fn type_argument_error(cx: &TyCx, t: &Type, value: &str) -> Option<Msg> {
    let args = next::GenericArgs::cast(t.syntax().parent()?)?;
    let parent = args.syntax().parent()?;
    let name = if let Some(path) = next::PathType::cast(parent.clone()) {
        path_text(&path)
    } else {
        let Expr::Name(base) = next::GenericExpr::cast(parent.clone())?.base()? else {
            return None;
        };
        base.ident()?.text().to_string()
    };
    let Named::Struct(id) = cx.names.named(cx.syms.get(&name)?)? else {
        return None;
    };
    let id = cx.env.by_arity(id, args.args().count());
    if cx.env.n_params(id) != 1 || !cx.env.value_params(id).is_empty() {
        return None;
    }
    let text = format!("`{name}` expects a type, but `{value}` is a value");
    let mut msg = Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text);
    let mut use_type = format!("`{name}<D>`");
    if let Some(alias) = parent
        .parent()
        .and_then(next::DomainDecl::cast)
        .and_then(|d| d.name())
    {
        use_type = format!("`type {} = {name}<D>` to keep its operations", alias.text());
    }
    msg.help = Some(format!(
        "if `{value}` counts positions, declare `domain D = 0..{value}` and use {use_type}"
    ));
    Some(msg)
}

/// `Str<1..=n>`: more type arguments than `name` declares parameters.
pub(crate) fn type_arg_count(
    item: &ItemId,
    name: &str,
    takes: usize,
    found: usize,
    errors: &mut Vec<Msg>,
) -> Ty {
    said_ty(
        item,
        errors,
        super::wrong_type_arg_count(name, takes, found),
    )
}

/// `n` names no type where it is written.
pub(crate) fn unknown(item: &ItemId, n: &str, near: Option<String>, errors: &mut Vec<Msg>) -> Ty {
    if matches!(n, "I32" | "U32" | "U8") {
        let width = cpl_diag::msgs::check::NOT_A_TYPE_STORAGE_WIDTH;
        return said_ty(item, errors, Msg::verdict(width.code(), width.say(&[&n])));
    }
    let m = Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, format!("unknown type `{n}`"));
    let help = near.map(|c| format!("did you mean `{c}`?"));
    said_ty(item, errors, Msg { help, ..m })
}

/// `domain P` written where no fresh domain is bound: only a result, or what a `let` binds
/// from one, binds it (R02.9.3).
pub(crate) fn binder_elsewhere(item: &ItemId, errors: &mut Vec<Msg>) -> Ty {
    let text = "`domain P` binds a fresh domain only in a result or a `let` (R02.9.3)";
    said_ty(
        item,
        errors,
        Msg::verdict(cpl_diag::codes::EXPECTED_TYPE, text.to_string()),
    )
}

pub(crate) fn unbuilt(item: &ItemId, kind: &str, errors: &mut Vec<Msg>) -> Ty {
    let kind = kind.to_string();
    said_ty(item, errors, Unbuilt::Type { kind }.into())
}

/// Says `m` while converting a type of `item`, and is the error type it causes.
pub(crate) fn said_ty(item: &ItemId, errors: &mut Vec<Msg>, m: Msg) -> Ty {
    let cause = items_said(item, errors.len());
    errors.push(m);
    Ty::Error(cause)
}

/// What `item` has at `span` the parser could not read: the parser said why, once.
pub(crate) fn items_unread(item: &ItemId, span: cpl_diag::Span) -> Cause {
    Cause::Parse(item.at(span))
}

/// The `k`-th thing said by `item`'s declaration.
pub(crate) fn items_said(item: &ItemId, k: usize) -> Cause {
    Cause::Said(DiagRef {
        item: item.clone(),
        layer: Layer::Items,
        k: u32::try_from(k).expect("an item says fewer than 2^32 things"),
    })
}

/// The `k`-th thing collecting declarations found misdeclared about `item`.
pub(crate) fn decls_said(item: &ItemId, k: usize) -> Cause {
    Cause::Said(DiagRef {
        item: item.clone(),
        layer: Layer::Decls,
        k: u32::try_from(k).expect("an item is misdeclared fewer than 2^32 ways"),
    })
}

/// The names a type converts in: what each one names, and every one, for near-name help.
pub(crate) trait Scope {
    fn named(&self, n: super::Sym) -> Option<super::Named>;
    /// Every name an unknown one may be a slip for; none when the scope offers none.
    fn every(&self) -> Vec<(super::Sym, super::Named)> {
        Vec::new()
    }
}

impl<F: Fn(super::Sym) -> Option<super::Named>> Scope for F {
    fn named(&self, n: super::Sym) -> Option<super::Named> {
        self(n)
    }
}

impl Scope for crate::decls::View {
    fn named(&self, n: super::Sym) -> Option<super::Named> {
        self.get(&n).copied()
    }
    fn every(&self) -> Vec<(super::Sym, super::Named)> {
        self.iter().map(|(s, n)| (*s, *n)).collect()
    }
}

/// A scope that answers by its first part and offers its second's names.
pub(crate) struct Offering<F, G>(pub F, pub G);

impl<F, G> Scope for Offering<F, G>
where
    F: Fn(super::Sym) -> Option<super::Named>,
    G: Fn() -> Vec<(super::Sym, super::Named)>,
{
    fn named(&self, n: super::Sym) -> Option<super::Named> {
        (self.0)(n)
    }
    fn every(&self) -> Vec<(super::Sym, super::Named)> {
        (self.1)()
    }
}

/// The type (`trait_` false) or trait name in `cx`'s scope that `text`, unknown, is likely a
/// slip for: candidates sorted, so no map order picks among equally near ones.
pub(crate) fn near(cx: &super::TyCx, text: &str, trait_: bool) -> Option<String> {
    use super::Named as N;
    let mut kept: Vec<&str> = (cx.names.every().into_iter())
        .filter(|(_, n)| match n {
            N::Trait(_) => trait_,
            N::Struct(_) | N::Alias(_) => !trait_,
            N::Fn(_) | N::Refused(_) | N::Const(_) | N::Context(_) | N::Module(_) => false,
        })
        .map(|(s, _)| cx.syms.text(s))
        .collect();
    kept.sort_unstable();
    kept.dedup();
    cpl_diag::closest(text, kept.into_iter())
}
