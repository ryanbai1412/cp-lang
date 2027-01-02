//! One module's items read into forms alone, against its own names, so a std module is read
//! again only when its own text changes, and an answer equal to the last stops there.
pub use super::collect::prepare_read;
use super::forms::{EnumForm, Form, Reader};
use crate::modules::Item;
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

/// What declarations can observe about a single item. A module visits
/// written declarations, literal unions and local structs in separate passes.
#[derive(Clone, Debug)]
pub struct ItemRead {
    id: ItemId,
    written: Vec<Form>,
    unknown: Vec<ast::Decorator>,
    unions: Vec<EnumForm>,
    locals: Vec<(ItemId, Form)>,
    public: Vec<String>,
    names: Syms,
    hash: u64,
}

impl PartialEq for ItemRead {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.hash == other.hash && self.names == other.names
    }
}
impl Eq for ItemRead {}

impl cpl_base::show::Show for ItemRead {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("forms", self.written.len());
        out.count("unions", self.unions.len());
        out.count("locals", self.locals.len());
    }
}

pub fn read_item(it: &Item) -> ItemRead {
    let mut names = Syms::default();
    let mut reader = Reader {
        syms: &mut names,
        unread: Vec::new(),
    };
    let (written, unknown) = reader.item(&it.item);
    let written = written.collect();
    let mut h = cpl_base::ids::StableHasher::new(0);
    it.id.hash(&mut h);
    it.item.syntax().each_token(|start, text| {
        let end = start + text.len() as u32;
        if !reader
            .unread
            .iter()
            .any(|u| u.start <= start && end <= u.end)
        {
            (start, text).hash(&mut h);
        }
    });
    // These declarations can be written inside an otherwise unread body.
    let unions = crate::lit_union::enums_in(it.item.syntax(), &mut names);
    for e in &unions {
        (e.name, e.span.start, e.span.end).hash(&mut h);
        for v in &e.variants {
            v.name.hash(&mut h);
        }
    }
    let locals = local_structs(std::slice::from_ref(it), &mut names);
    for (id, form) in &locals {
        id.hash(&mut h);
        if let Form::Struct(sd) = form {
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
    }
    let public = crate::items::head(it)
        .exports()
        .map(str::to_owned)
        .collect();
    ItemRead {
        id: it.id.clone(),
        written,
        unknown,
        unions,
        locals,
        public,
        names,
        hash: h.finish(),
    }
}

impl ModuleRead {
    pub fn from_items<'a>(items: impl IntoIterator<Item = &'a ItemRead>) -> Self {
        let mut out = Self::default();
        let mut unions = Vec::new();
        let mut locals = Vec::new();
        let mut h = cpl_base::ids::StableHasher::new(0);
        for item in items {
            item.hash.hash(&mut h);
            out.names.join(&item.names);
            out.forms
                .extend(item.written.iter().cloned().map(|f| (item.id.clone(), f)));
            out.unknown
                .extend(item.unknown.iter().cloned().map(|d| (item.id.clone(), d)));
            out.public.extend(item.public.iter().cloned());
            for e in &item.unions {
                add_union(&mut unions, &item.id, e);
            }
            locals.extend(item.locals.iter().cloned());
        }
        out.forms.extend(unions);
        out.forms.extend(locals);
        out.public.sort();
        out.public.dedup();
        out.hash = h.finish();
        out
    }
}

pub fn read_module(m: &crate::modules::Module) -> ModuleRead {
    let items: Vec<_> = m.items.iter().map(read_item).collect();
    ModuleRead::from_items(&items)
}

fn add_union(unions: &mut Vec<(ItemId, Form)>, id: &ItemId, e: &EnumForm) {
    if !unions.iter().any(|(_, f)| f.name() == Some(e.name)) {
        unions.push((id.clone(), Form::Enum(e.clone())));
    }
}

/// Each literal union `m`'s items write, bodies included, once, as its enum (R02.2.2).
pub(super) fn union_forms(m: &crate::modules::Module, syms: &mut Syms) -> Vec<(ItemId, Form)> {
    let mut unions: Vec<(ItemId, Form)> = Vec::new();
    for it in m.items.iter() {
        for e in crate::lit_union::enums_in(it.item.syntax(), syms) {
            add_union(&mut unions, &it.id, &e);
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
pub(super) fn local_structs(items: &[Item], syms: &mut Syms) -> Vec<(ItemId, Form)> {
    let mut reader = Reader {
        syms,
        unread: Vec::new(),
    };
    let mut forms = Vec::new();
    for it in items {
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
