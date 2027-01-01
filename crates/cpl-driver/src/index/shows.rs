//! What hover shows of each kind of declaration.

use super::*;

/// What hover shows of declarations, read from where each is written.
pub(super) struct Shows<'a> {
    db: &'a Db,
    d: &'a Decls,
    loaded: &'a Loaded,
    fns: BTreeMap<ItemPath, ty::FnId>,
    structs: BTreeMap<ItemPath, ty::StructId>,
    fields: BTreeMap<ty::StructId, std::sync::OnceLock<Arc<Fields>>>,
    /// The program's aliases and top-level domains.
    types: BTreeMap<ItemPath, ItemId>,
    consts: BTreeMap<ItemPath, decls::ConstId>,
    /// What a user calls each domain the program's bodies declare: its name or its ends.
    domains: BTreeMap<ty::DomId, String>,
}

impl<'a> Shows<'a> {
    pub(super) fn new(
        db: &'a Db,
        d: &'a Decls,
        loaded: &'a Loaded,
        program: Option<decls::ModId>,
        domains: BTreeMap<ty::DomId, String>,
    ) -> Self {
        let fns = (d.fns.ids())
            .filter(|&f| in_program(d, program, d.f(f).module))
            .map(|f| (fn_path(d, f), f))
            .collect();
        let payloads: BTreeSet<ty::StructId> = (d.structs.ids())
            .flat_map(|e| d.s(e).variants.iter().map(|(_, p)| *p))
            .collect();
        let structs = (d.structs.ids())
            .filter(|&s| in_program(d, program, d.s(s).module) && !payloads.contains(&s))
            .map(|s| (item_path(&d.s(s).item), s))
            .collect();
        let aliases = (d.aliases.iter())
            .filter(|a| in_program(d, program, a.module))
            .map(|a| a.at.item.clone());
        let top_domains = (d.top_doms.values()).filter_map(|t| {
            let Ty::Dom(i) = t else { return None };
            Some(i.item.clone())
        });
        let made = d.top_types.iter().map(|(_, item, _)| item.clone());
        let types = aliases
            .chain(top_domains)
            .chain(made)
            .map(|i| (item_path(&i), i))
            .collect();
        let consts = (d.consts.ids())
            .filter(|&c| in_program(d, program, d.consts[c].module))
            .map(|c| (const_path(d, &d.consts[c]), c))
            .collect();
        Shows {
            db,
            d,
            loaded,
            fns,
            structs,
            fields: d
                .structs
                .ids()
                .filter(|&s| {
                    let st = d.s(s);
                    !st.record && st.pub_fields.contains(&true)
                })
                .map(|s| (s, std::sync::OnceLock::new()))
                .collect(),
            types,
            consts,
            domains,
        }
    }

    /// A declaration's own name.
    pub(super) fn of_key(&self, key: &DeclKey) -> Option<Arc<Shown>> {
        let d = self.d;
        match key {
            DeclKey::Item(p) => match (self.fns.get(p), self.structs.get(p)) {
                (Some(f), _) => Some(self.fn_(*f, &[], None)),
                (None, Some(s)) => self.struct_(*s),
                (None, None) => match self.consts.get(p) {
                    Some(c) => self.const_(*c),
                    None => self.named(self.types.get(p)?),
                },
            },
            DeclKey::Param { fn_, name } => {
                let f = *self.fns.get(fn_)?;
                self.param(f, d.f(f).params.iter().position(|p| &p.name == name)?)
            }
            DeclKey::Field { owner, name } => {
                let s = *self.structs.get(owner)?;
                // An enum's field is its variants' payloads': the first that has it.
                let payloads = d.s(s).variants.iter().map(|(_, p)| *p);
                let mut holders = std::iter::once(s).chain(payloads);
                let at =
                    |s: ty::StructId| d.s(s).fields.iter().position(|(f, _)| d.text(*f) == name);
                let (s, i) = holders.find_map(|s| Some((s, at(s)?)))?;
                self.field(s, i)
            }
            DeclKey::Variant { owner, name } => {
                let e = *self.structs.get(owner)?;
                let i = d
                    .s(e)
                    .variants
                    .iter()
                    .position(|(v, _)| d.text(*v) == name)?;
                self.variant(e, i)
            }
            DeclKey::Generic { item, name } => {
                let own = |f: ty::FnId| {
                    let fd = d.f(f);
                    let mut gs = fd.generics.iter().enumerate().skip(fd.owner_generics);
                    gs.find(|(_, g)| d.text(**g) == name).map(|(p, _)| p)
                };
                match self.fns.get(item).and_then(|&f| Some((f, own(f)?))) {
                    Some((f, p)) => self.generic(f, p),
                    None => Some(Arc::new(Shown {
                        title: name.clone(),
                        members: Members::None,
                        ty: None,
                        docs: None,
                    })),
                }
            }
            DeclKey::Module(name) => self.module(name),
            DeclKey::Root(name) => Some(root(name)),
            DeclKey::Decorator(name) => decorator(name),
            DeclKey::Owned { .. } => None,
            DeclKey::TopValue { .. }
            | DeclKey::Local { .. }
            | DeclKey::CtxField { .. }
            | DeclKey::Label { .. }
            | DeclKey::Domain { .. } => None,
        }
    }

    /// Module `name` by the prose of its `//!` block.
    pub(super) fn module(&self, name: &str) -> Option<Arc<Shown>> {
        let text = &self.loaded.texts.get(*self.loaded.index.get(name)?)?.text;
        let prose = crate::docs::module_prose(text);
        Some(Arc::new(Shown {
            title: format!("mod {name}"),
            members: Members::None,
            ty: None,
            docs: (!prose.is_empty()).then_some(prose),
        }))
    }

    /// Fn `f` as declared, with the type arguments a call inside fn `within` solved.
    pub(super) fn fn_(&self, f: ty::FnId, targs: &[Ty], within: Option<ty::FnId>) -> Arc<Shown> {
        let decl = self.d.f(f);
        // A derived method has no written signature. Its synthetic span can land on
        // unrelated code in the receiver's file. Read the trait declaration instead.
        let signature = self.derived_signature(decl).unwrap_or(f);
        let source = &self.d.f(signature).span;
        let text = self.loaded.text_of(source);
        let title = crate::docs::head(&text.text, text.span(source).start as usize);
        let docs = self.fn_doc(signature);
        let generics = decl.generics.iter().map(|g| self.d.text(*g));
        let ty = (!targs.is_empty() && targs.len() == decl.generics.len()).then(|| {
            // A bound's implicit parameters (`g.impl`, `g.impl.Arc`) are how the checker
            // solved the call, not what the reader wrote; hover shows the written ones.
            // Nor is one the call left as declared (`V = V`), or one with a part only the
            // checker names: an error, a type not yet solved, a closure.
            let ts = (generics.zip(targs))
                .filter(|(g, t)| !g.contains('.') && told(t))
                .map(|(g, t)| (g, self.text_in(t, &self.generics(within))))
                .filter(|(g, t)| g != t)
                .map(|(g, t)| format!("{g} = {t}"));
            ts.collect::<Vec<_>>().join(", ")
        });
        let ty = ty.filter(|t| !t.is_empty());
        let members = if decl.region.is_some() {
            Members::None
        } else if !targs.is_empty() && targs.len() == decl.generics.len() {
            let ret = ty::Subst {
                tys: targs,
                sets: &[],
            }
            .ty(&decl.ret);
            self.value_fields(&ret, within, Members::Returns)
        } else {
            self.value_fields(&decl.ret, Some(f), Members::Returns)
        };
        Arc::new(Shown {
            title,
            ty,
            docs,
            members,
        })
    }

    /// Parameter `index` of fn `f`, a std fn's included: what an argument's label names.
    /// Type parameter `p` of fn `f`, with its bounds: `D: Index`.
    pub(super) fn generic(&self, f: ty::FnId, p: usize) -> Option<Arc<Shown>> {
        let (d, fd) = (self.d, self.d.f(f));
        let name = d.text(*fd.generics.get(p)?);
        let bounds: Vec<&str> = (fd.bounds.iter())
            .filter(|(i, _)| *i == p)
            .map(|(_, b)| d.traits[b.tr].name.as_str())
            .collect();
        let title = match bounds.is_empty() {
            true => name.to_string(),
            false => format!("{name}: {}", bounds.join(" + ")),
        };
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs: None,
            members: Members::None,
        }))
    }

    pub(super) fn param(&self, f: ty::FnId, index: usize) -> Option<Arc<Shown>> {
        let p = self.d.f(f).params.get(index)?;
        let ty = self.ty(&p.ty, Some(f));
        let title = format!("{}: {}", p.name, ty.as_deref().unwrap_or("_"));
        Some(Arc::new(Shown {
            title,
            ty,
            docs: None,
            members: Members::None,
        }))
    }

    /// A local of fn `within`, its type as that fn writes it: `T`, not `T0`.
    pub(super) fn local(&self, local: &Local, param: bool, within: Option<ty::FnId>) -> Arc<Shown> {
        let ty = self.ty(&local.ty, within);
        let title = match (param, local.mutable) {
            (true, _) => format!("{}: {}", local.name, ty.as_deref().unwrap_or("_")),
            (false, true) => format!("var {}", local.name),
            (false, false) => format!("let {}", local.name),
        };
        Arc::new(Shown {
            title,
            ty,
            docs: self.array_storage(&local.ty),
            members: self.value_fields(&local.ty, within, Members::Fields),
        })
    }

    /// Only report fixed arrays whose cell layout and extent are known before linking.
    fn array_storage(&self, t: &Ty) -> Option<String> {
        let Ty::Struct(id, args, _) = t else {
            return None;
        };
        if Some(*id) != self.d.sugar.array {
            return None;
        }
        let [Ty::Range(start, end), cell] = args.as_slice() else {
            return None;
        };
        let bytes = match cell {
            Ty::Range(lo, hi) => ty::IntCell::for_bounds(*lo, *hi).map_or(8, |c| c.bytes()),
            Ty::Bool | Ty::Char => 1,
            Ty::Int | Ty::U64 | Ty::F64 => 8,
            Ty::I128 => 16,
            Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::RangeTo(..)
            | Ty::RangeEnds { .. }
            | Ty::Const(_)
            | Ty::Unit
            | Ty::Raw(_)
            | Ty::Ref(_)
            | Ty::Lent(_)
            | Ty::Struct(..)
            | Ty::Fn(..)
            | Ty::Mut(_)
            | Ty::Lends(_)
            | Ty::Clo(_)
            | Ty::Param(_)
            | Ty::Walked(..)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::Error(_)
            | Ty::Hole => return None,
        };
        let count = (i128::from(*end) - i128::from(*start) + 1).max(0);
        let total = count * i128::from(bytes);
        Some(format!("{bytes} B per element, {total} B max"))
    }

    pub(super) fn struct_(&self, s: ty::StructId) -> Option<Arc<Shown>> {
        let mut shown = self.named(&self.d.s(s).item)?;
        if let Some(fields) = self.fields(s) {
            Arc::make_mut(&mut shown).members = Members::Fields(fields);
        }
        Some(shown)
    }

    fn value_fields(
        &self,
        ty: &Ty,
        within: Option<ty::FnId>,
        kind: fn(Arc<Fields>) -> Members,
    ) -> Members {
        let Ty::Struct(s, ts, sets) = ty else {
            return Members::None;
        };
        let Some(mut fields) = self.fields(*s) else {
            return Members::None;
        };
        if !ts.is_empty() && ts.len() == fields.args.len() && ts.iter().all(told) {
            let names = self.generics(within);
            let args = ts
                .iter()
                .map(|t| self.text_in(t, &names))
                .collect::<Vec<_>>();
            if args != fields.args {
                let fields = Arc::make_mut(&mut fields);
                fields.args = args;
                let sub = ty::Subst { tys: ts, sets };
                let st = self.d.s(*s);
                let public = st.fields.iter().zip(&st.pub_fields).filter(|(_, p)| **p);
                for (row, ((_, t), _)) in fields.rows.iter_mut().zip(public) {
                    row.ty = self.text_in(&sub.ty(t), &names);
                }
            }
        }
        kind(fields)
    }

    fn fields(&self, s: ty::StructId) -> Option<Arc<Fields>> {
        let fields = self.fields.get(&s)?.get_or_init(|| {
            let st = self.d.s(s);
            let owner = item_path(&st.item);
            let rows = st
                .fields
                .iter()
                .zip(&st.pub_fields)
                .filter(|(_, public)| **public)
                .map(|((sym, t), _)| {
                    let name = self.d.text(*sym).to_string();
                    let key = DeclKey::Field {
                        owner: owner.clone(),
                        name: name.clone(),
                    };
                    Field {
                        name,
                        ty: self.text_in(t, &st.generics),
                        docs: self.docs_of(&st.item, &key),
                    }
                })
                .collect();
            let mut methods = st
                .methods
                .values()
                .map(|&id| (id, self.d.f(id)))
                .filter(|(_, f)| f.public && f.self_mode != decls::SelfMode::None)
                .collect::<Vec<_>>();
            methods.sort_by_key(|(_, f)| f.span.span.start);
            let methods = methods
                .into_iter()
                .map(|(id, f)| Method {
                    name: f.name.clone(),
                    params: f.params.iter().map(|p| p.name.clone()).collect(),
                    docs: self.fn_doc(id),
                })
                .collect();
            Arc::new(Fields {
                owner,
                args: st.generics.clone(),
                rows,
                methods,
            })
        });
        Some(fields.clone())
    }

    /// Item `item` by the line that declares it: a struct, an alias, a const or a top-level domain.
    pub(super) fn named(&self, item: &ItemId) -> Option<Arc<Shown>> {
        let (title, docs) = self.declaration(item, &DeclKey::Item(item_path(item)))?;
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs,
            members: Members::None,
        }))
    }

    pub(super) fn const_(&self, c: decls::ConstId) -> Option<Arc<Shown>> {
        let lc = &self.d.consts[c];
        let (title, docs) = self.declaration(&lc.item, &DeclKey::Item(const_path(self.d, lc)))?;
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs,
            members: Members::None,
        }))
    }

    pub(super) fn field(&self, s: ty::StructId, i: usize) -> Option<Arc<Shown>> {
        let st = self.d.s(s);
        let (sym, t) = st.fields.get(i)?;
        let name = self.d.text(*sym).to_string();
        let title = format!("{}.{name}: {}", st.name, self.text_in(t, &st.generics));
        let key = DeclKey::Field {
            owner: item_path(&st.item),
            name,
        };
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs: self.docs_of(&st.item, &key),
            members: Members::Field,
        }))
    }

    pub(super) fn variant(&self, e: ty::StructId, i: usize) -> Option<Arc<Shown>> {
        let en = self.d.s(e);
        let (sym, payload) = en.variants.get(i)?;
        let name = self.d.text(*sym).to_string();
        let fields = (self.d.s(*payload).fields.iter())
            .map(|(f, t)| format!("{}: {}", self.d.text(*f), self.text(t)))
            .collect::<Vec<_>>();
        let title = match fields.is_empty() {
            true => format!("{}.{name}", en.name),
            false => format!("{}.{name}({})", en.name, fields.join(", ")),
        };
        let key = DeclKey::Variant {
            owner: item_path(&en.item),
            name,
        };
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs: self.docs_of(&en.item, &key),
            members: Members::None,
        }))
    }

    /// Where `item` writes the name declaring `key`.
    /// Field `index` of context `c`, as its declaration writes it.
    pub(super) fn ctx_field(&self, c: decls::ContextId, index: usize) -> Option<Arc<Shown>> {
        let cd = &self.d.contexts[c];
        let key = DeclKey::CtxField {
            ctx: item_path(&cd.item),
            name: self.d.text(cd.fields.get(index)?.name).to_string(),
        };
        let (title, docs) = self.declaration(&cd.item, &key)?;
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs,
            members: Members::None,
        }))
    }

    fn declaration(&self, item: &ItemId, key: &DeclKey) -> Option<(String, Option<String>)> {
        let (at, doc) = self.located(item, key)?;
        let text = self.loaded.text_of(&at);
        Some((
            crate::docs::head(&text.text, text.span(&at).start as usize),
            doc,
        ))
    }

    fn derived_signature(&self, decl: &decls::FnDecl) -> Option<ty::FnId> {
        use cpl_items::views::Items;
        let decls::Owner::Impl(id) = decl.owner? else {
            return None;
        };
        let imp = self.d.imp(id);
        if !imp.derived {
            return None;
        }
        self.d
            .t(imp.trait_.tr)
            .methods
            .get(&self.d.sym(&decl.name)?)
            .copied()
    }

    fn fn_doc(&self, f: ty::FnId) -> Option<String> {
        let decl = self.d.f(f);
        // An operator fn has no name token. For named functions the declaration
        // can start several lines before the signature, at the first decorator.
        match self.located(&decl.item, &DeclKey::Item(fn_path(self.d, f))) {
            Some((_, doc)) => doc,
            None => self.doc_at(&decl.span.item, decl.span.span.start),
        }
    }

    fn located(&self, item: &ItemId, key: &DeclKey) -> Option<(SourceId, Option<String>)> {
        let names = crate::answered::answered(self.db, self.db.get::<ItemNames>(item).map(Some))?;
        let name = names.iter().find(|n| &n.decl == key)?;
        Some((item.at(name.at), self.doc_at(item, name.start)))
    }

    fn doc_at(&self, item: &ItemId, start: u32) -> Option<String> {
        let at = item.at(Span::new(start, start));
        let text = self.loaded.text_of(&at);
        let doc = crate::docs::declaration_doc(&text.text, text.span(&at).start as usize);
        (!doc.is_empty()).then_some(doc)
    }

    fn docs_of(&self, item: &ItemId, key: &DeclKey) -> Option<String> {
        self.located(item, key)?.1
    }

    /// The declaration's line at `at` and the doc comment above it.
    pub(super) fn written(&self, at: &SourceId) -> (String, Option<String>) {
        let text = self.loaded.text_of(at);
        let start = text.span(at).start as usize;
        let docs = cpl_syntax::doc::doc_above(&text.text, start);
        let head = crate::docs::head(&text.text, start);
        (head, (!docs.is_empty()).then_some(docs))
    }

    /// `t` as the checker's one printer writes it, with domains and constants as written;
    /// `None` for an error type.
    pub(super) fn ty(&self, t: &Ty, within: Option<ty::FnId>) -> Option<String> {
        (!matches!(t, Ty::Error(_))).then(|| self.text_in(t, &self.generics(within)))
    }

    /// The type parameters fn `f` declares, its owner's first, as a `Ty::Param` counts them.
    fn generics(&self, f: Option<ty::FnId>) -> Vec<String> {
        let names = f.map(|f| {
            self.d
                .f(f)
                .generics
                .iter()
                .map(|g| self.d.text(*g).to_string())
        });
        names.into_iter().flatten().collect()
    }

    pub(super) fn text(&self, t: &Ty) -> String {
        let written = crate::show::AsWritten {
            loaded: self.loaded,
            items: self.d,
            domains: &self.domains,
        };
        cpl_ty::show::ty_text_with(t, &crate::show::ItemPaths(self.d), &written)
    }

    /// `t` as a declaration with type parameters `generics` writes it: `[V]?W`, not `[T0]?T1`.
    fn text_in(&self, t: &Ty, generics: &[String]) -> String {
        let written = crate::show::AsWritten {
            loaded: self.loaded,
            items: self.d,
            domains: &self.domains,
        };
        let within = crate::show::InDecl { written, generics };
        cpl_ty::show::ty_text_with(t, &crate::show::ItemPaths(self.d), &within)
    }
}

/// Whether every part of `t` is one a program can write.
fn told(t: &Ty) -> bool {
    let mut all = !matches!(t, Ty::Error(_) | Ty::Var(_) | Ty::Hole | Ty::Clo(_));
    t.each_part(&mut |p| {
        if let cpl_ty::walk::Part::Ty(t) = p {
            all &= told(t);
        }
    });
    all
}

/// Core type `c` by its line and doc in the docs' `builtin` module; `Raw` has neither.
pub(super) fn core(c: decls::CoreType) -> Arc<Shown> {
    static DOCS: std::sync::LazyLock<BTreeMap<String, String>> = std::sync::LazyLock::new(|| {
        let items = crate::docs::builtin().items.into_iter();
        items.map(|i| (i.name, i.doc)).collect()
    });
    let name = core_name(c);
    Arc::new(Shown {
        title: format!("type {name}"),
        members: Members::None,
        ty: None,
        docs: DOCS.get(name).filter(|d| !d.is_empty()).cloned(),
    })
}

/// Library root `name`: std, or a root `cp.toml` names (R11.2.1). A root has no text, so no
/// `//!` block; what it is says which.
fn root(name: &str) -> Arc<Shown> {
    let docs = match name == cpl_items::modules::STD {
        true => "The standard library, pinned to this compiler.",
        false => "A library root `cp.toml` names under `[libs]`.",
    };
    Arc::new(Shown {
        title: format!("lib {name}"),
        members: Members::None,
        ty: None,
        docs: Some(docs.to_string()),
    })
}

/// Decorator `@name`, by what the language's table of them says it does and the rule that
/// defines it (R06.4).
fn decorator(name: &str) -> Option<Arc<Shown>> {
    use cpl_syntax::grammar::{Decorator, DECORATORS};
    let (_, doc) = DECORATORS.iter().find(|(n, _)| *n == name)?;
    let rule = Decorator::live(name).map_or("", Decorator::rule);
    Some(Arc::new(Shown {
        title: format!("@{name}"),
        members: Members::None,
        ty: None,
        docs: Some(format!("{doc} ({rule}).")),
    }))
}
