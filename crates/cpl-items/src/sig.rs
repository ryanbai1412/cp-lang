//! `struct_head(s)` (items.md 7a (l), 2a): what a struct's uses read before its fields are
//! converted, from its item's syntax alone: its parameters, the `const` ones among them, the
//! domains each value owns, and an enum's variants. Field types, sets and defaults come after.
use crate::attrs::Decorator;
use crate::decls::forms::Form;
pub use crate::decls::forms::StructForm;
use crate::decls::read::ModuleRead;
use crate::sym::{Sym, Syms};
use crate::ty::{StructId, Ty};
use cpl_base::ids::{ItemId, ItemKey, ItemNo, NodeRef, Numbered};
use cpl_ty::ty::DomId;

/// A struct's head.
#[derive(Clone, PartialEq, Debug)]
pub struct StructHead {
    pub name: String,
    pub generics: Vec<String>,
    /// Which of `generics` are `const P: Int` (R08.2.4).
    pub value_params: Vec<usize>,
    pub record: bool,
    /// The word `@word(w)` names it by too (R06.4.15).
    pub word: Option<String>,
    /// Each parameter that is each value's own domain, the domain, and its size's syntax
    /// (R04b.1.7).
    pub owned: Vec<(usize, Ty, NodeRef)>,
    /// An enum's variants, each its own struct (R02.7); none for a struct.
    pub variants: Vec<(Sym, StructId)>,
    /// An enum's variants' values, in order.
    pub values: Vec<i64>,
    /// Its fields' names, in order.
    pub fields: Vec<Sym>,
    /// The first struct of a name: each struct of the name and its parameter count, when another
    /// has a different count (R02.11.4).
    pub arity: Option<Vec<(StructId, usize)>>,
}

impl StructHead {
    /// What row `r` says of its struct's head: a struct no item writes (a record) has only a
    /// row until records are made by content (items.md 2c).
    pub fn of_row(
        r: &crate::decls::StructDecl,
        arity: Option<Vec<(StructId, usize)>>,
    ) -> StructHead {
        StructHead {
            name: r.name.clone(),
            generics: r.generics.clone(),
            value_params: r.value_params.clone(),
            record: r.record,
            word: r.word.clone(),
            owned: r.owned.clone(),
            variants: r.variants.clone(),
            values: r.values.clone(),
            fields: r.fields.iter().map(|(f, _)| *f).collect(),
            arity,
        }
    }
}

/// Each struct module `read` declares, an enum's own before its variants', with its head.
pub fn struct_heads(read: &ModuleRead, salt: u64) -> Vec<(StructId, StructHead)> {
    let mut syms = Syms::default();
    let (forms, _) = read.joined(&mut syms);
    let mut out = Vec::new();
    for (item, f) in &forms {
        match f {
            Form::Struct(sd) => out.push((id(salt, item, 0), head(&syms, item, sd))),
            Form::Enum(e) => {
                let structs = crate::synth::enum_structs(e, &mut syms);
                let ids: Vec<StructId> = (0..structs.len() as u32)
                    .map(|k| id(salt, item, k))
                    .collect();
                for (k, sd) in structs.iter().enumerate() {
                    let mut h = head(&syms, item, sd);
                    if k == 0 {
                        h.variants = (e.variants.iter().zip(&ids[1..]))
                            .map(|(v, s)| (v.name, *s))
                            .collect();
                        h.values = (0..e.variants.len() as i64).collect();
                    }
                    out.push((ids[k], h));
                }
            }
            Form::Fn(_)
            | Form::Trait(_)
            | Form::Impl(_)
            | Form::Alias(_)
            | Form::Const { .. }
            | Form::Context { .. }
            | Form::Domain(_)
            | Form::Use(_)
            | Form::Stmt(_)
            | Form::Other(_) => {}
        }
    }
    siblings(&mut out);
    out
}

/// The first struct of each name learns its siblings: each later one of a count no earlier one
/// has (one of the same count is a duplicate, said where it is declared).
fn siblings(heads: &mut [(StructId, StructHead)]) {
    let mut first: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for k in 0..heads.len() {
        let n = heads[k].1.generics.len();
        let Some(&f) = first.get(&heads[k].1.name) else {
            first.insert(heads[k].1.name.clone(), k);
            continue;
        };
        let (fid, fn_) = (heads[f].0, heads[f].1.generics.len());
        let id = heads[k].0;
        let arity = heads[f].1.arity.get_or_insert_with(|| vec![(fid, fn_)]);
        if !arity.iter().any(|(_, c)| *c == n) {
            arity.push((id, n));
        }
    }
}

/// The `at`-th struct `item` declares.
fn id(salt: u64, item: &ItemId, at: u32) -> StructId {
    let key = ItemKey {
        item: item.clone(),
        at,
    };
    StructId::of(ItemNo::of_key(salt, &key))
}

fn head(syms: &Syms, item: &ItemId, sd: &StructForm) -> StructHead {
    let word = sd.attrs.iter().find(|x| x.attr == Decorator::Word);
    // A struct's domains are the first its item declares, in order.
    let owned = (sd.domains.iter())
        .filter_map(|(n, size)| Some((sd.generics.iter().position(|g| g == n)?, size)))
        .zip(0u32..)
        .map(|((k, size), nth)| {
            let d = DomId {
                item: item.clone(),
                body: None,
                nth,
            };
            (k, Ty::Dom(d), crate::syntax_ref::node_ref(item, size))
        })
        .collect();
    StructHead {
        name: syms.text(sd.name).to_string(),
        generics: sd
            .generics
            .iter()
            .map(|g| syms.text(*g).to_string())
            .collect(),
        value_params: (sd.value_params.iter())
            .filter_map(|v| sd.generics.iter().position(|g| g == v))
            .collect(),
        record: sd.record,
        word: word.and_then(|x| x.name_arg()),
        owned,
        variants: Vec::new(),
        values: Vec::new(),
        fields: sd.fields.iter().map(|f| f.name).collect(),
        arity: None,
    }
}

/// Each struct module `read` declares, as its form, with the names the forms are read against:
/// what `struct_sets(s)` converts.
pub fn struct_forms(read: &ModuleRead, salt: u64) -> (Syms, Vec<(StructId, ItemId, StructForm)>) {
    let mut syms = Syms::default();
    let (forms, _) = read.joined(&mut syms);
    let mut out = Vec::new();
    for (item, f) in &forms {
        let structs = match f {
            Form::Struct(sd) => vec![sd.clone()],
            Form::Enum(e) => crate::synth::enum_structs(e, &mut syms),
            Form::Fn(_)
            | Form::Trait(_)
            | Form::Impl(_)
            | Form::Alias(_)
            | Form::Const { .. }
            | Form::Context { .. }
            | Form::Domain(_)
            | Form::Use(_)
            | Form::Stmt(_)
            | Form::Other(_) => Vec::new(),
        };
        for (k, sd) in structs.into_iter().enumerate() {
            out.push((id(salt, item, k as u32), item.clone(), sd));
        }
    }
    (syms, out)
}

impl cpl_base::show::Show for StructHead {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.field("name", cpl_base::log::Val::Text(self.name.clone()));
        out.count("parameters", self.generics.len());
    }
}

/// What a struct claims by its decorators (R11.6.1): a language role, the tuple of its field
/// count, or the type a `@member(name)` names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Claim {
    Role(cpl_ty::roles::Role),
    Tuple(usize),
    Member(Sym),
}

/// The language roles a struct fills; a struct's other `@role`s are misplaced.
const STRUCT_ROLES: [cpl_ty::roles::Role; 9] = {
    use cpl_ty::roles::Role;
    [
        Role::Option,
        Role::Recipe,
        Role::Cuts,
        Role::List,
        Role::Str,
        Role::Map,
        Role::Array,
        Role::Pack,
        Role::Interactor,
    ]
};

/// Each claim module `read`'s structs make, in the order they are written.
pub fn struct_claims(read: &ModuleRead, salt: u64) -> Vec<(StructId, Claim)> {
    use cpl_ty::roles::Role;
    let (_, forms) = struct_forms(read, salt);
    let mut out = Vec::new();
    for (s, _, sf) in forms {
        for x in sf.attrs.iter().filter(|x| x.attr == Decorator::Role) {
            match crate::decls::attr_rules::form_role(x) {
                Some(Role::Tuple) => out.push((s, Claim::Tuple(sf.fields.len()))),
                Some(r) if STRUCT_ROLES.contains(&r) => out.push((s, Claim::Role(r))),
                Some(_) | None => {}
            }
        }
        let member = sf.attrs.iter().find(|x| x.attr == Decorator::Member);
        if let Some(m) = member.and_then(crate::decls::forms::AttrForm::name_arg) {
            out.push((s, Claim::Member(Sym::of(&m))));
        }
    }
    out
}

/// The structs a scope's claims name: the first claim of a role or tuple holds (a second is
/// an error of its item), and the last `@member(name)` names the type.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StructClaims {
    pub roles: Vec<(cpl_ty::roles::Role, StructId)>,
    pub tuples: std::collections::BTreeMap<usize, StructId>,
    pub members: Vec<(Sym, StructId)>,
}

cpl_persist::persist!(StructClaims {
    roles,
    tuples,
    members,
});

impl StructClaims {
    /// A library's claims, from its facts.
    pub fn of_facts(f: &crate::decls::LibFacts) -> StructClaims {
        let mut out = StructClaims::default();
        for r in STRUCT_ROLES {
            if let Some(s) = crate::views::role_struct_of(&f.roles, &f.sugar, r) {
                out.roles.push((r, s));
            }
        }
        out.tuples = f.tuples.clone();
        let mut members: Vec<_> = f.member_types.iter().map(|(m, s)| (*m, *s)).collect();
        members.sort_by_key(|(m, _)| m.0);
        out.members = members;
        out
    }
    pub fn add(&mut self, s: StructId, c: Claim) {
        match c {
            Claim::Role(r) => match self.role(r) {
                Some(_) => {}
                None => self.roles.push((r, s)),
            },
            Claim::Tuple(n) => _ = self.tuples.entry(n).or_insert(s),
            Claim::Member(m) => match self.members.iter_mut().find(|(x, _)| *x == m) {
                Some(at) => at.1 = s,
                None => self.members.push((m, s)),
            },
        }
    }
    /// Keeps only the claims `keep` says the scope loads; `recipe` is the one role it drops.
    pub fn retain(&mut self, keep: impl Fn(StructId) -> bool) {
        let recipe = cpl_ty::roles::Role::Recipe;
        self.roles.retain(|(r, s)| *r != recipe || keep(*s));
        self.members.retain(|(_, s)| keep(*s));
    }
    pub fn role(&self, r: cpl_ty::roles::Role) -> Option<StructId> {
        self.roles.iter().find(|(x, _)| *x == r).map(|(_, s)| *s)
    }
    pub fn member(&self, m: Sym) -> Option<StructId> {
        self.members.iter().find(|(x, _)| *x == m).map(|(_, s)| *s)
    }
}

impl cpl_base::show::Show for StructClaims {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("roles", self.roles.len());
        out.count("tuples", self.tuples.len());
        out.count("members", self.members.len());
    }
}

/// The fns and traits a scope's roles, operators and literals name (R11.6.1): a library's
/// from its facts, then each item's claims in turn, the first claim of each holding.
#[derive(Clone, PartialEq, Default)]
pub struct RoleTable {
    pub roles: crate::decls::Roles,
    pub sugar: crate::decls::Sugar,
    pub operators: Vec<(Sym, crate::ty::TraitId)>,
    pub operator_methods: std::collections::BTreeMap<crate::ty::TraitId, Sym>,
    pub literals: Vec<(Sym, crate::ty::TraitId)>,
    /// Each `@operator` fn, by the operator it is.
    pub op_fns: Vec<(Sym, crate::ty::FnId)>,
}

impl Eq for RoleTable {}

cpl_persist::persist!(RoleTable {
    roles,
    sugar,
    operators,
    operator_methods,
    literals,
    op_fns,
});

impl RoleTable {
    pub fn of_facts(f: &crate::decls::LibFacts) -> RoleTable {
        RoleTable {
            roles: f.roles.clone(),
            sugar: f.sugar,
            operators: f.operators.clone(),
            operator_methods: f.operator_methods.clone(),
            literals: f.literals.clone(),
            op_fns: Vec::new(),
        }
    }
    pub fn add_fn(&mut self, f: crate::ty::FnId, facts: &crate::decls::FnFacts) {
        self.op_fns.extend(facts.ops.iter().map(|o| (*o, f)));
        for r in &facts.roles {
            if *r == cpl_ty::roles::Role::Trace {
                self.roles.trace.push(f);
            } else if let Some(slot) = crate::views::fn_slot(&mut self.roles, &mut self.sugar, *r) {
                slot.get_or_insert(f);
            }
        }
    }
    pub fn add_trait(&mut self, t: crate::ty::TraitId, facts: &crate::decls::TraitFacts) {
        for r in &facts.roles {
            if let Some(slot) = self.roles.trait_slot(*r) {
                slot.get_or_insert(t);
            }
        }
        for (op, m) in &facts.operators {
            let methods = &self.operator_methods;
            let same = |(o, x): &(Sym, crate::ty::TraitId)| o == op && methods.get(x) == m.as_ref();
            if !self.operators.iter().any(same) {
                self.operators.push((*op, t));
                self.operator_methods.extend(m.map(|m| (t, m)));
            }
        }
        for lit in &facts.literals {
            if !self.literals.iter().any(|(o, _)| o == lit) {
                self.literals.push((*lit, t));
            }
        }
    }
    pub fn role_fn(&self, r: cpl_ty::roles::Role) -> Option<crate::ty::FnId> {
        crate::views::role_fn_of(&self.roles, &self.sugar, r)
    }
}

impl cpl_base::show::Show for RoleTable {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("operators", self.operators.len());
        out.count("literals", self.literals.len());
    }
}
