//! The program's shapes, tuples, records and member types, read from `Decls`.

use super::*;

impl Shapes for Decls {
    fn n_sets(&self, s: StructId) -> usize {
        self.struct_sets.get(&s).copied().unwrap_or(0)
    }
    fn value_params(&self, s: StructId) -> Vec<usize> {
        self.structs[s].value_params.clone()
    }
    fn n_params(&self, s: StructId) -> usize {
        self.structs[s].generics.len()
    }
    fn struct_defaults(&self, s: StructId) -> Option<Vec<Option<Ty>>> {
        self.struct_defaults.get(&s).cloned()
    }
    fn owned_params(&self, s: StructId) -> Vec<(usize, String, Ty)> {
        crate::decls::owned_params(&self.structs[s])
    }
    fn by_arity(&self, s: StructId, n: usize) -> StructId {
        crate::decls::by_arity(&self.struct_arity, s, n)
    }
    fn tuple(&self, n: usize) -> Option<StructId> {
        self.tuples.get(&n).copied()
    }
    fn record(&self, fields: &[Sym]) -> Option<StructId> {
        crate::decls::record_of(&self.structs, self.record_home.as_ref(), &self.syms, fields)
    }
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>> {
        crate::decls::fields_of_record(&self.structs, s)
    }
    fn field_names(&self, s: StructId) -> Vec<Sym> {
        self.structs[s].fields.iter().map(|(f, _)| *f).collect()
    }
    fn member(&self, m: Sym) -> Option<StructId> {
        self.member_types.get(&m).copied()
    }
    fn variant(&self, e: StructId, name: Sym) -> Option<usize> {
        (self.structs[e].variants.iter()).position(|(v, _)| *v == name)
    }
    fn variants(&self, e: StructId) -> Vec<Sym> {
        self.structs[e].variants.iter().map(|(v, _)| *v).collect()
    }
}
