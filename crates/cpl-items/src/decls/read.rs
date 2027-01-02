//! One module's items read into forms alone, against its own names, so a std module is read
//! again only when its own text changes, and an answer equal to the last stops there.
pub use super::collect::prepare_read;
use super::forms::{Form, Reader};
use crate::sym::Syms;
use cpl_base::ids::ItemId;
use cpl_syntax::ast::{self, AstNode};
use std::hash::{Hash, Hasher};

/// Collect a library in the order its modules were supplied.
pub fn prepare_library<C: crate::Cx>(cx: &C) -> Result<super::Prepared, C::Error> {
    let (modules, forms, records) = cx.reads()?;
    Ok(prepare_read(&modules, &forms, &records, cx.salt()?))
}

/// A module's forms, the decorators on them no attribute names, and the names they intern. A
/// name's id is its text's, so the forms join any declarations' names as they are.
#[derive(Clone, Debug, Default)]
pub struct ModuleRead {
    forms: Vec<(ItemId, Form)>,
    unknown: Vec<(ItemId, ast::Decorator)>,
    names: Syms,
    /// The names its `pub` declarations give, of every kind.
    public: Vec<String>,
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
    let mut h = cpl_base::ids::StableHasher::new(0);
    for it in m.items.iter() {
        reader.unread.clear();
        let (written, other) = reader.item(&it.item);
        it.id.hash(&mut h);
        it.item.syntax().each_token(|start, text| {
            let end = start + text.len() as u32;
            if !(reader.unread.iter()).any(|u| u.start <= start && end <= u.end) {
                (start, text).hash(&mut h);
            }
        });
        unknown.extend(other.into_iter().map(|x| (it.id.clone(), x)));
        forms.extend(written.map(|form| (it.id.clone(), form)));
    }
    let unions = union_forms(m, reader.syms);
    for (_, f) in &unions {
        f.name().map(|n| reader.syms.text(n)).hash(&mut h);
    }
    forms.extend(unions);
    for (id, form) in local_structs(m, reader.syms) {
        if let Form::Struct(sd) = &form {
            for field in &sd.fields {
                (
                    field.name,
                    field.public,
                    field.var,
                    field.span.start,
                    field.span.end,
                )
                    .hash(&mut h);
            }
        }
        forms.push((id, form));
    }
    let mut public: Vec<String> = (crate::items::items(m).iter())
        .flat_map(|h| h.exports().map(str::to_string).collect::<Vec<_>>())
        .collect();
    public.sort();
    public.dedup();
    ModuleRead {
        forms,
        unknown,
        names: syms,
        public,
        hash: h.finish(),
    }
}

/// Each literal union `m`'s items write, bodies included, once, as its enum (R02.2.2).
pub(super) fn union_forms(m: &crate::modules::Module, syms: &mut Syms) -> Vec<(ItemId, Form)> {
    let mut unions: Vec<(ItemId, Form)> = Vec::new();
    for it in m.items.iter() {
        for e in crate::lit_union::enums_in(it.item.syntax(), syms) {
            if !unions.iter().any(|(_, f)| f.name() == Some(e.name)) {
                unions.push((it.id.clone(), Form::Enum(e)));
            }
        }
    }
    unions
}

impl ModuleRead {
    /// This read's names interned into `syms`.
    pub(crate) fn join_names(&self, syms: &mut Syms) {
        syms.join(&self.names);
    }
    /// The names its `pub` declarations give, sorted.
    pub fn public(&self) -> &[String] {
        &self.public
    }
    /// This read's forms and unnamed decorators, its names interned into `syms`.
    pub(crate) fn joined(&self, syms: &mut Syms) -> super::collect::ReadForms {
        syms.join(&self.names);
        (self.forms.clone(), self.unknown.clone())
    }
}

impl cpl_base::show::Show for ModuleRead {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("forms", self.forms.len());
        out.count("unknown", self.unknown.len());
    }
}

/// The source name is visible only inside the block. The declaration key
/// distinguishes two blocks defining the same name with the same fields.
pub fn local_name(item: &ItemId, sd: &ast::StructDecl) -> Option<String> {
    let name = sd.name()?;
    Some(format!(
        "#local:{}#{}@{}::{}",
        item.name,
        item.nth,
        sd.syntax().id().0,
        name.text()
    ))
}

/// R01.9.1. Give each field a type parameter. The checker fills them at
/// the declaration, where local domains and the enclosing generics exist.
pub(super) fn local_structs(m: &crate::modules::Module, syms: &mut Syms) -> Vec<(ItemId, Form)> {
    let mut reader = Reader {
        syms,
        unread: Vec::new(),
    };
    let mut forms = Vec::new();
    for it in m.items.iter() {
        for sd in it
            .item
            .syntax()
            .descendants()
            .filter_map(ast::StructDecl::cast)
        {
            let Some(parent) = sd.syntax().parent() else {
                continue;
            };
            if ast::Block::cast(parent.clone()).is_none() && ast::BlockExpr::cast(parent).is_none()
            {
                continue;
            }
            let Some(name) = local_name(&it.id, &sd) else {
                continue;
            };
            let fields = sd.fields();
            if sd.decorators().next().is_some()
                || sd.is_pub()
                || sd.generics().is_some()
                || sd.members().is_some()
                || fields.iter().any(|f| {
                    f.name().is_none()
                        || f.default().is_some()
                        || f.ty().is_none()
                        || f.decorators().next().is_some()
                })
            {
                continue;
            }
            let (mut form, _) = reader.struct_(&sd, Vec::new());
            form.local_name = Some(form.name);
            form.name = reader.syms.intern(&name);
            form.public = false;
            for (i, field) in form.fields.iter_mut().enumerate() {
                form.generics.push(reader.syms.intern(&format!("Field{i}")));
                form.generic_defaults.push(None);
                field.ty = super::forms::TyForm::Param(i);
            }
            let id = ItemId {
                name: name.into(),
                ..it.id.clone()
            };
            forms.push((id, Form::Struct(form)));
        }
    }
    forms
}
