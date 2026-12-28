//! What converting a type says, and the error type each saying causes.

use cpl_base::ids::ItemId;
use cpl_base::msg::Msg;
use cpl_base::unbuilt::Unbuilt;
use cpl_ty::ty::{Cause, DiagRef, Layer, Ty};

/// `Str<1..=n>`: more type arguments than `name` declares parameters.
pub(crate) fn type_arg_count(
    item: Option<&ItemId>,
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
pub(crate) fn unknown(item: Option<&ItemId>, n: &str, errors: &mut Vec<Msg>) -> Ty {
    let m = Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, format!("unknown type `{n}`"));
    said_ty(item, errors, m)
}

pub(crate) fn unbuilt(item: Option<&ItemId>, kind: &str, errors: &mut Vec<Msg>) -> Ty {
    let kind = kind.to_string();
    said_ty(item, errors, Unbuilt::Type { kind }.into())
}

/// Says `m` while converting a type of `item`, and is the error type it causes.
pub(crate) fn said_ty(item: Option<&ItemId>, errors: &mut Vec<Msg>, m: Msg) -> Ty {
    let cause = items_said(item, errors.len());
    errors.push(m);
    Ty::Error(cause)
}

/// What `item` has at `span` the parser could not read: the parser said why, once.
pub(crate) fn items_unread(item: Option<&ItemId>, span: cpl_diag::Span) -> Cause {
    items_cause(item, |item| Cause::Parse(item.at(span)))
}

/// The `k`-th thing said by `item`'s declaration; an item not known yet is K3b's to place.
pub(crate) fn items_said(item: Option<&ItemId>, k: usize) -> Cause {
    items_cause(item, |item| {
        Cause::Said(DiagRef {
            item: item.clone(),
            layer: Layer::Items,
            k: u32::try_from(k).expect("an item says fewer than 2^32 things"),
        })
    })
}

/// `cause` of `item`; an item not known yet is K3b's to place.
fn items_cause(item: Option<&ItemId>, cause: impl FnOnce(&ItemId) -> Cause) -> Cause {
    item.map_or(Cause::Pending, cause)
}
