//! What other libraries call a std item (`spec/lib/inventory.md`), for the names a hole offers:
//! typing `lower_bound` offers `first_ge`.
use crate::index::OfferKind;
use cpl_base::ids::{ItemPath, PROGRAM};
pub use cpl_std::inventory::Foreign;

/// The foreign names of the item at `path`, as `cpl doc` gives aliases: the program's own
/// items have none, and a member takes its name's only where no std module declares that
/// name (`Monoid.rev` is not `seq.rev`).
pub(crate) fn of_item(path: &ItemPath) -> &'static [Foreign] {
    if &*path.module == PROGRAM {
        return &[];
    }
    match path.name.rsplit_once('.') {
        Some((_, member)) if cpl_std::inventory::module_level(member) => &[],
        Some((_, member)) => cpl_std::inventory::foreign(member),
        None => cpl_std::inventory::foreign(&path.name),
    }
}

/// The foreign names of a module-level name: one of the library's that the inventory lists.
pub(crate) fn of_top(name: &str, kind: OfferKind, own: bool) -> &'static [Foreign] {
    use OfferKind::*;
    match kind {
        Fn | Const | Struct | Enum | Trait | Alias if !own => cpl_std::inventory::foreign(name),
        Fn | Const | Struct | Enum | Trait | Alias => &[],
        Field | Method | Variant | Domain | Prim | Context => &[],
    }
}
