//! The tables a conversion reads: what decls has collected so far, seen through the views
//! later stages read.
use super::*;

/// The tables as decls has built them so far, for the types it converts while building the rest.
pub(in crate::decls) struct Tables {
    aliases: Keyed<AliasId, AliasDecl>,
    consts: Keyed<ConstId, LibConst>,
    syntax: crate::decls::Syntax,
    structs: Keyed<StructId, StructDecl>,
    pub(in crate::decls) values: Arc<Vec<TopValue>>,
    pub(in crate::decls) syms: Syms,
    ops: Arc<Vec<(Sym, FnId)>>,
    getters: Arc<HashMap<Sym, FnId>>,
    struct_sets: Arc<HashMap<StructId, usize>>,
    struct_defaults: Arc<HashMap<StructId, Vec<Option<Ty>>>>,
    struct_arity: Arc<HashMap<StructId, Vec<(StructId, usize)>>>,
    tuples: Arc<HashMap<usize, StructId>>,
    sugar: Sugar,
    roles: Roles,
    record_home: Option<ItemId>,
    members: Arc<HashMap<Sym, StructId>>,
    core: Arc<HashMap<Sym, CoreType>>,
    top_types: Arc<Vec<(Sym, ItemId, Ty)>>,
}

impl Decls {
    /// Its tables as they are now, for the types decls converts while it builds the rest.
    pub(in crate::decls) fn tables(&self) -> Tables {
        Tables {
            aliases: self.aliases.clone(),
            consts: self.consts.clone(),
            syntax: self.syntax.clone(),
            structs: self.structs.clone(),
            values: self.top_values.clone(),
            syms: self.syms.clone(),
            ops: self.operator_fns(),
            getters: self.domain_getters(),
            struct_sets: self.struct_sets.clone(),
            struct_defaults: self.struct_defaults.clone(),
            struct_arity: self.struct_arity.clone(),
            tuples: self.tuples.clone(),
            sugar: self.sugar,
            roles: self.roles.clone(),
            record_home: self.record_home.clone(),
            members: self.member_types.clone(),
            core: self.core_types.clone(),
            top_types: Arc::new(self.top_types.clone()),
        }
    }
}

impl Texts for Tables {
    fn text(&self, s: Sym) -> &str {
        self.syms.text(s)
    }
}

impl TypeTables for Tables {
    fn alias(&self, id: AliasId) -> Arc<AliasDecl> {
        Arc::new(self.aliases[id].clone())
    }
    fn konst(&self, id: ConstId) -> Arc<LibConst> {
        Arc::new(self.consts[id].clone())
    }
    fn node(&self, at: &cpl_base::ids::NodeRef) -> Option<cpl_syntax::SyntaxNode> {
        self.syntax.node(at)
    }
    fn core_type(&self, n: Sym) -> Option<CoreType> {
        self.core.get(&n).copied()
    }
    fn top_value(&self, name: Sym) -> Option<(TopValueId, TopValue)> {
        let v = top_value(&self.values, name)?;
        Some((v.id, v.clone()))
    }
    fn operator(&self, op: Sym) -> Option<FnId> {
        self.ops.iter().find(|(o, _)| *o == op).map(|&(_, f)| f)
    }
    fn getter(&self, m: Sym) -> Option<FnId> {
        self.getters.get(&m).copied()
    }
    fn top_type(&self, name: Sym) -> Option<(ItemId, Ty)> {
        let (i, t) = top_type(&self.top_types, name)?;
        Some((i.clone(), t.clone()))
    }
}

impl RoleStructs for Tables {
    fn role_struct(&self, r: Role) -> Option<StructId> {
        crate::views::role_struct_of(&self.roles, &self.sugar, r)
    }
}

impl Shapes for Tables {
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
        by_arity(&self.struct_arity, s, n)
    }
    fn tuple(&self, n: usize) -> Option<StructId> {
        self.tuples.get(&n).copied()
    }
    fn record(&self, fields: &[Sym]) -> Option<StructId> {
        record_of(&self.structs, self.record_home.as_ref(), &self.syms, fields)
    }
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>> {
        fields_of_record(&self.structs, s)
    }
    fn field_names(&self, s: StructId) -> Vec<Sym> {
        self.structs[s].fields.iter().map(|(f, _)| *f).collect()
    }
    fn member(&self, m: Sym) -> Option<StructId> {
        self.members.get(&m).copied()
    }
    fn variant(&self, e: StructId, name: Sym) -> Option<usize> {
        (self.structs[e].variants.iter()).position(|(v, _)| *v == name)
    }
    fn variants(&self, e: StructId) -> Vec<Sym> {
        self.structs[e].variants.iter().map(|(v, _)| *v).collect()
    }
}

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
