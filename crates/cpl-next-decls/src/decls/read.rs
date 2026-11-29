//! One module's items read into forms alone, against its own names, so a std module is read
//! again only when its own text changes, and an answer equal to the last stops there.
pub use super::collect::prepare_read;
use super::forms::{Form, Reader};
use resym::Resym;

mod resym;
use crate::sym::{Sym, Syms};
use cpl_next_ir::ids::ItemId;
use cpl_next_syntax::ast::{self, AstNode};
use std::hash::{Hash, Hasher};

/// A module's forms, the decorators on them no attribute names, and the names they intern,
/// in name order: `Sym(i)` in its forms is `names[i]`.
#[derive(Clone, Debug)]
pub struct ModuleRead {
    forms: Vec<(ItemId, Form)>,
    unknown: Vec<(ItemId, ast::Decorator)>,
    names: Vec<String>,
    /// Each item's text the forms are read from, with where it sits in its item; the bodies
    /// they leave out are not in it.
    hash: u64,
}

/// Two reads of one module's text that leaves out only its unread bodies are the same read.
impl PartialEq for ModuleRead {
    fn eq(&self, o: &Self) -> bool {
        self.hash == o.hash
            && self.names == o.names
            && (self.forms.iter().map(|(i, _)| i)).eq(o.forms.iter().map(|(i, _)| i))
    }
}
impl Eq for ModuleRead {}

/// Module `m`'s items as forms, read once against names of its own.
pub fn read_module(m: &crate::modules::Module) -> ModuleRead {
    let mut syms = Syms::default();
    let mut reader = Reader {
        syms: &mut syms,
        unread: Vec::new(),
    };
    let (mut forms, mut unknown) = (Vec::new(), Vec::new());
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for it in m.items.iter() {
        reader.unread.clear();
        let (form, other) = reader.item(&it.item);
        it.id.hash(&mut h);
        let read = (it.item.syntax().tokens()).filter(|t| {
            !reader
                .unread
                .iter()
                .any(|u| u.start <= t.span().start && t.span().end <= u.end)
        });
        for t in read {
            (t.span().start, t.text()).hash(&mut h);
        }
        unknown.extend(other.into_iter().map(|x| (it.id.clone(), x)));
        forms.push((it.id.clone(), form));
    }
    let mut names: Vec<String> = (0..syms.len() as u32)
        .map(|i| syms.text(Sym(i)).to_string())
        .collect();
    names.sort();
    let mut to = vec![Sym(0); names.len()];
    for (k, n) in names.iter().enumerate() {
        to[syms.get(n).map_or(0, |s| s.0 as usize)] = Sym(k as u32);
    }
    forms.iter_mut().for_each(|(_, f)| f.resym(&to));
    ModuleRead {
        forms,
        unknown,
        names,
        hash: h.finish(),
    }
}

impl ModuleRead {
    /// This read's forms and unnamed decorators, its names interned into `syms`.
    pub(crate) fn joined(&self, syms: &mut Syms) -> super::collect::ReadForms {
        let to: Vec<Sym> = self.names.iter().map(|n| syms.intern(n)).collect();
        let mut forms = self.forms.clone();
        forms.iter_mut().for_each(|(_, f)| f.resym(&to));
        (forms, self.unknown.clone())
    }
}
