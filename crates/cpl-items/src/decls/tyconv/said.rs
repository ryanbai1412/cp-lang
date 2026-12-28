//! What converting a type says, and the error type each saying causes.

use cpl_base::ids::ItemId;
use cpl_base::msg::Msg;
use cpl_base::unbuilt::Unbuilt;
use cpl_ty::ty::{Cause, DiagRef, Layer, Ty};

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
        Msg::verdict(
            cpl_diag::codes::WRONG_ARG_COUNT,
            format!("`{name}` takes {takes} type arguments, found {found}"),
        ),
    )
}

/// `n` names no type where it is written.
pub(crate) fn unknown(item: &ItemId, n: &str, errors: &mut Vec<Msg>) -> Ty {
    let m = Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, format!("unknown type `{n}`"));
    said_ty(item, errors, m)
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
