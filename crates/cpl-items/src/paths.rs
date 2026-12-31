//! Items by path from their numbers, for logs and query keys (signals.md 1a).
use crate::decls::Decls;
use cpl_base::ids::ItemNo;
use cpl_base::show::path_of;

/// Item number `no`'s path, when it numbers a fn, struct, trait, impl, constant or context.
pub trait Paths {
    fn path(&self, no: ItemNo) -> Option<String>;
}

impl Paths for Decls {
    fn path(&self, no: ItemNo) -> Option<String> {
        (self.fns.key_of(no))
            .or_else(|| self.structs.key_of(no))
            .or_else(|| self.traits.key_of(no))
            .or_else(|| self.impls.key_of(no))
            .or_else(|| self.consts.key_of(no))
            .or_else(|| self.contexts.key_of(no))
            .map(|k| path_of(&k.item))
    }
}

/// Item paths as query keys and logs name items.
pub struct ItemPaths<'a>(pub &'a dyn crate::views::Items);

impl cpl_base::show::Names for ItemPaths<'_> {
    fn item(&self, no: ItemNo) -> Option<String> {
        self.0.path(no)
    }
}

/// Items by their own names, as a diagnostic writes them: `Entry<Int, Int>`.
pub(crate) struct ItemNames<'a>(pub(crate) &'a dyn crate::views::Items);

impl cpl_base::show::Names for ItemNames<'_> {
    fn item(&self, no: ItemNo) -> Option<String> {
        let path = self.0.path(no)?;
        Some(
            path.rsplit_once('.')
                .map_or(path.clone(), |(_, name)| name.into()),
        )
    }
}
