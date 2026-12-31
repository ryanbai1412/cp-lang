//! Lookups conversion shares with the views: a top-level type by name, and records by their
//! fields.
use super::*;

/// The statement making top-level type `name` among `types`, and the type.
pub fn top_type(types: &[(Sym, ItemId, Ty)], name: Sym) -> Option<(&ItemId, &Ty)> {
    (types.iter()).find_map(|(k, i, t)| (*k == name).then_some((i, t)))
}

/// The record struct whose fields are named `fields`, in that order, when `structs` has it.
pub(crate) fn record_struct<S: AsRef<str>>(
    structs: &Keyed<StructId, StructDecl>,
    home: Option<&ItemId>,
    fields: &[S],
) -> Option<StructId> {
    let s = crate::records::record_id(home?, structs.salt(), fields);
    structs.key_of(s.0).map(|_| s)
}

/// The record struct whose fields are `fields`, in that order.
pub(crate) fn record_of(
    structs: &Keyed<StructId, StructDecl>,
    home: Option<&ItemId>,
    syms: &Syms,
    fields: &[Sym],
) -> Option<StructId> {
    let names: Vec<&str> = fields.iter().map(|f| syms.text(*f)).collect();
    record_struct(structs, home, &names)
}

/// Record `s`'s field names, or `None` when `s` is not a record.
pub(crate) fn fields_of_record(
    structs: &Keyed<StructId, StructDecl>,
    s: StructId,
) -> Option<Vec<Sym>> {
    structs.key_of(s.0)?;
    let sd = &structs[s];
    sd.record
        .then(|| sd.fields.iter().map(|(f, _)| *f).collect())
}
