//! A method inherits the visibility of the declaration that owns it (R11.1.4).
use super::*;
use crate::views::{Items, Names};

pub fn hidden_member(
    items: &dyn Items,
    names: &dyn Names,
    member: &Member,
    rt: &Ty,
    name: &str,
    at: ModId,
) -> Option<(Msg, String)> {
    match (member, rt) {
        (Member::Field(i, _), Ty::Struct(s, ..)) if !items.s(*s).pub_fields[*i] => {
            private(names, items.s(*s).module, at, name, name)
        }
        (Member::Method(f, ..), _) => hidden_method(items, names, *f, name, at),
        (Member::Field(..), _) => None,
    }
}

pub fn hidden_method(
    items: &dyn Items,
    names: &dyn Names,
    f: FnId,
    name: &str,
    at: ModId,
) -> Option<(Msg, String)> {
    let method = items.f(f);
    let tr = match method.owner? {
        Owner::Struct(_) if method.public => return None,
        Owner::Struct(s) => return private(names, items.s(s).module, at, name, name),
        Owner::Trait(t) => items.t(t),
        Owner::Impl(i) => items.t(items.imp(i).trait_.tr),
    };
    if tr.public {
        return None;
    }
    private(names, tr.module, at, name, &tr.name)
}

fn private(
    names: &dyn Names,
    home: ModId,
    at: ModId,
    name: &str,
    declaration: &str,
) -> Option<(Msg, String)> {
    if at == home {
        return None;
    }
    let m = names.module_name(home);
    let text = format!("`{name}` is private to module `{m}`");
    let msg = Msg::verdict(cpl_diag::codes::PRIVATE_NAME, text);
    Some((msg, format!("mark `{declaration}` `pub` in `mod {m}`")))
}
