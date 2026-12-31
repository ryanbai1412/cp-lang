//! What other libraries call a std item (`spec/lib/inventory.md`), for the names a hole offers:
//! typing `lower_bound` offers `first_ge`.
use crate::index::OfferKind;
use cpl_base::ids::{ItemPath, PROGRAM};
pub use cpl_std::inventory::Foreign;

/// The foreign names of the item at `path`: the program's own items have none, and a member
/// takes its name's. `cpl doc` keeps a member's off its search aliases where a std module
/// declares the name (`Monoid.rev` is not `seq.rev`); a member hole is narrower, as only the
/// receiver's members are offered, so `xs.push_b` finds `List.push` though `Counter` has a
/// free `push`.
pub(crate) fn of_item(path: &ItemPath) -> &'static [Foreign] {
    if &*path.module == PROGRAM {
        return &[];
    }
    let name = path
        .name
        .rsplit_once('.')
        .map_or(&*path.name, |(_, member)| member);
    cpl_std::inventory::typed(name)
}

/// The foreign names of a module-level name: one of the library's that the inventory lists.
pub(crate) fn of_top(name: &str, kind: OfferKind, own: bool) -> &'static [Foreign] {
    use OfferKind::*;
    match kind {
        Fn | Const | Struct | Enum | Trait | Alias if !own => cpl_std::inventory::typed(name),
        Fn | Const | Struct | Enum | Trait | Alias => &[],
        Field | Method | Variant | Domain | Prim | Context => &[],
    }
}
