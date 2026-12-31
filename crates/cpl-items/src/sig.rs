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
