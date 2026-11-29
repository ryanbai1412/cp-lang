//! One module's items read into forms alone, against its own names, so a std module is read
//! again only when its own text changes, and an answer equal to the last stops there.
pub use super::collect::prepare_read;
use super::forms::{Form, Reader};
use crate::sym::Syms;
use cpl_diag::Span;
use cpl_next_ir::ids::ItemId;
use cpl_next_syntax::ast::{self, AstNode};
use std::hash::{Hash, Hasher};

/// A module's forms, the decorators on them no attribute names, and the names they intern. A
/// name's id is its text's, so the forms join any declarations' names as they are.
#[derive(Clone, Debug)]
pub struct ModuleRead {
    forms: Vec<(ItemId, Form)>,
    /// The structs fn bodies declare, each with the item whose body it is in.
    locals: Vec<(ItemId, Form)>,
    unknown: Vec<(ItemId, ast::Decorator)>,
    names: Syms,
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
    let (mut forms, mut unknown, mut locals) = (Vec::new(), Vec::new(), Vec::new());
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for it in m.items.iter() {
        reader.unread.clear();
        let (form, other) = reader.item(&it.item);
        let (local, local_other) = reader.locals(&it.item);
        it.id.hash(&mut h);
        let within = |u: &Span, t: &Span| u.start <= t.start && t.end <= u.end;
        let read = (it.item.syntax().tokens()).filter(|t| {
            !reader.unread.iter().any(|u| within(u, &t.span()))
                || local.iter().any(|(u, _)| within(u, &t.span()))
        });
        for t in read {
            (t.span().start, t.text()).hash(&mut h);
        }
        unknown.extend((other.into_iter().chain(local_other)).map(|x| (it.id.clone(), x)));
        locals.extend(local.into_iter().map(|(_, f)| (it.id.clone(), f)));
        forms.push((it.id.clone(), form));
    }
    ModuleRead {
        forms,
        locals,
        unknown,
        names: syms,
        hash: h.finish(),
    }
}

impl ModuleRead {
    /// This read's names interned into `syms`.
    pub(crate) fn join_names(&self, syms: &mut Syms) {
        syms.join(&self.names);
    }
    /// This read's forms and unnamed decorators, its names interned into `syms`.
    pub(crate) fn joined(&self, syms: &mut Syms) -> super::collect::ReadForms {
        syms.join(&self.names);
        (
            self.forms.clone(),
            self.unknown.clone(),
            self.locals.clone(),
        )
    }
}
