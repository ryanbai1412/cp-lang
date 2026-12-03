//! A program file's name index (editor/resolution.md §5): each name token its items and bodies
//! resolved, at its place in the file, with the declaration it names. Neither owner is redone
//! here: item names are `names(item)`'s, body names each checked body's.
use crate::check::{Local, Resolution, TypeFit, TypedFn, Wanted};
use crate::front::items::{ItemAt, ItemNames, ItemOf, Items};
use crate::linked::{Body, Declared, Scope};
use cpl_base::build::Build;
use cpl_base::ids::{DeclKey, FileId, ItemId, ItemNo, ItemPath, SourceId, Span, PROGRAM};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::{self, Decls};
use cpl_items::modules::Loaded;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{NodeKind, SyntaxElement, SyntaxNode, SyntaxToken};
use cpl_ty::ty::Ty;
use cpl_ty::ty::{self, VarRef};
use std::collections::HashMap;
use std::sync::Arc;

/// A name token in its file and the declaration it names: `None` for a token that resolved to
/// nothing, or to what has no key yet (a const).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexed {
    pub at: Span,
    pub decl: Option<DeclKey>,
    /// It is the declaration's own name, not a use of it.
    pub declares: bool,
    /// A member's name, after `recv.`, or the hole there: the receiver's members go there.
    pub member: bool,
    /// Where a declared name is first seen: after its `let` statement, else after the name.
    pub seen_from: u32,
    /// It is the variable an assignment writes: `a` of `a[i] += 1`.
    pub written: bool,
    /// What hover shows of it; `None` where it shows nothing.
    pub shown: Option<Arc<Shown>>,
    /// At a member hole (`recv.`, or a name `recv` lacks), the members `recv` offers there.
    pub offered: Option<Arc<[Offer]>>,
}

/// A file's name index: each name token, and each scope names are seen in, a body's or a
/// whole item's (editor/resolution.md §5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub names: Vec<Indexed>,
    /// Sorted by start, an outer scope before the scopes it holds.
    pub scopes: Vec<Span>,
    /// The names the program module's view holds, its own, imported and std's, by name: the
    /// fns, consts, structs, enums, bare variants and top-level domains a bare name may name,
    /// and the traits, aliases and core types a written type may.
    pub module: Vec<Offer>,
}

/// A name a hole offers (editor/features/complete.md §1a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub name: String,
    pub kind: OfferKind,
    pub shown: Option<Arc<Shown>>,
    /// A module-level name declared in the file being edited: it ranks before a library's.
    /// Members rank by kind alone.
    pub own: bool,
    /// How a member is written, which ranks members; every other name is `Called`.
    pub standing: Standing,
    /// How a member's type meets the type its place wants; every other name is `Open`.
    pub fit: TypeFit,
}

impl Offer {
    /// A module-level name, which ranks by `own` alone.
    fn top(name: String, kind: OfferKind, shown: Option<Arc<Shown>>, own: bool) -> Offer {
        let (standing, fit) = (Standing::Called, TypeFit::Open);
        Offer {
            name,
            kind,
            shown,
            own,
            standing,
            fit,
        }
    }
}

/// How a member is written, in the order completion ranks members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Standing {
    /// A variant or const a type's name offers: `Dir.Up`, `P.ORIGIN`.
    Named,
    /// Read like a field: a field, or a getter (`xs.len`).
    Read,
    /// Called by name: a method of the receiver's own type or of a trait it has.
    Called,
    /// A library method every receiver meeting its bounds has (`self: S` with `S: Seq<T>`).
    General,
    /// One most types have and code rarely names: an `@operator` trait's (`eq` is `==`) or a
    /// `@derive` trait's (`clone`).
    Common,
}

/// What a hole's offer names: a member after `recv.`, or a module-level name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferKind {
    Field,
    Method,
    Fn,
    Const,
    Struct,
    Enum,
    /// An enum's variant named bare (R02.7.1).
    Variant,
    /// A top-level `domain` line's name (R02.9).
    Domain,
    Trait,
    /// `type Cell = (Int, Int)` (R02.8).
    Alias,
    /// A core type, `Int` (contract 9's `Prim`).
    Prim,
}

impl OfferKind {
    /// What a bare name in an expression may name.
    pub fn is_value(self) -> bool {
        !matches!(self, Self::Trait | Self::Alias | Self::Prim)
    }

    /// What a written type may name.
    pub fn is_type(self) -> bool {
        use OfferKind::*;
        matches!(self, Struct | Enum | Domain | Alias | Prim)
    }
}

/// What hover shows of a name (editor/features/hover.md §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// One line of CP Lang: a signature or declaration head as written, `let x`, `x: T`.
    pub title: String,
    /// Its type, or a call's type arguments (`T := Int`).
    pub ty: Option<String>,
    pub docs: Option<String>,
}

/// Each name token of program `root`'s own file under `build`, sorted by place.
pub(crate) fn index(db: &Db, root: &FileId, build: &Build) -> Result<Index, DbError> {
    let mut out = Vec::new();
    let mut scopes = Vec::new();
    let mut statements = HashMap::new();
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut written = Vec::new();
    for item in db.get::<Items>(&(root.clone(), PROGRAM.into()))? {
        let Some(start) = db.get::<ItemAt>(&item)? else {
            continue;
        };
        let syntax = db
            .get::<ItemOf>(&item)?
            .map(|i| SyntaxNode::new_root(i.green));
        // A fn's params are seen in the whole fn.
        scopes.extend((syntax.iter()).map(|s| shifted(s.span(), start)));
        let assigns = syntax.iter().flat_map(|s| s.descendants());
        let targets = assigns
            .filter_map(ast::AssignStmt::cast)
            .filter_map(|a| a.target());
        written.extend(
            targets
                .filter_map(written_name)
                .map(|t| shifted(t.span(), start)),
        );
        let stmt = syntax.and_then(ast::Item::cast).and_then(|i| i.stmt());
        if let Some(stmt) = stmt.filter(|_| item.name.is_empty()) {
            let key = statement_key(&stmt);
            let nth = seen.entry(key.clone()).or_default();
            statements.insert(item.clone(), ItemPath::statement(PROGRAM, &key, *nth));
            *nth += 1;
        }
        out.extend(db.get::<ItemNames>(&item)?.iter().map(|n| Indexed {
            at: shifted(n.at, start),
            decl: Some(n.decl.clone()),
            declares: true,
            member: false,
            seen_from: start + n.at.end,
            written: false,
            shown: None,
            offered: None,
        }));
    }
    let top = db.get::<crate::linked::Top>(&(root.clone(), build.clone()))?;
    let top = Top::new(&top.0.typed, statements);
    let d = db.get::<Declared>(root)?.0;
    let program = (d.module_names.iter())
        .position(|m| m == PROGRAM)
        .map(decls::ModId);
    let loaded = crate::front::load(db, root);
    let shows = Shows::new(db, &d, &loaded, program);
    for n in out.iter_mut() {
        n.shown = n.decl.as_ref().and_then(|k| shows.of_key(k));
    }
    let scope = Scope::Program(root.clone());
    let fns = (d.fns.ids()).filter(|&f| Some(d.f(f).module) == program);
    for f in fns.filter(|&f| crate::answered_alone(&*d, f)) {
        if let Some(a) = db.get::<Body>(&(scope.clone(), build.clone(), true, f))? {
            let keys = Keys::new((&d, &shows), Some(f), &a.0.typed, &top);
            body(db, &keys, &mut out, &mut scopes)?;
        }
    }
    let top_keys = Keys::new((&d, &shows), None, top.typed, &top);
    body(db, &top_keys, &mut out, &mut scopes)?;
    let module = module_offers(&d, program, &top_keys);
    for n in out.iter_mut() {
        n.written = !n.declares && written.contains(&n.at);
    }
    out.sort_by_key(|n| (n.at.start, n.at.end, !n.declares));
    out.dedup();
    scopes.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    scopes.dedup();
    Ok(Index {
        names: out,
        scopes,
        module,
    })
}

/// Each name token of the checked body `keys` reads, in the program's file.
fn body(
    db: &Db,
    keys: &Keys,
    out: &mut Vec<Indexed>,
    scopes: &mut Vec<Span>,
) -> Result<(), DbError> {
    for s in (keys.typed.scopes.iter()).filter(|s| &*s.item.module == PROGRAM) {
        if let Some(start) = db.get::<ItemAt>(&s.item)? {
            scopes.push(shifted(s.span, start));
        }
    }
    let mut roots: HashMap<ItemId, Option<SyntaxNode>> = HashMap::new();
    for r in keys
        .typed
        .resolved
        .iter()
        .filter(|r| &*r.item.module == PROGRAM)
    {
        let Some(start) = db.get::<ItemAt>(&r.item)? else {
            continue;
        };
        if !roots.contains_key(&r.item) {
            let root = db.get::<ItemOf>(&r.item)?;
            roots.insert(r.item.clone(), root.map(|i| SyntaxNode::new_root(i.green)));
        }
        let token = roots[&r.item].as_ref().and_then(|s| token_at(s, r.at));
        let declares = matches!(r.to, Resolution::Binds(_));
        let hole = matches!(
            &r.to,
            Resolution::Error {
                wanted: Wanted::Member(_)
            }
        );
        let named = token.as_ref().map(|t| t.parent().kind());
        out.push(Indexed {
            at: shifted(r.at, start),
            decl: keys.of(&r.to),
            declares,
            member: hole || named == Some(NodeKind::FieldExpr),
            seen_from: start + seen_from(token.as_ref(), r.at),
            written: false,
            shown: keys.shown(&r.to),
            offered: keys.offered(&r.to),
        });
    }
    Ok(())
}

/// What turns a body's resolutions, whose ids are this revision's, into declaration keys
/// (editor/resolution.md §2a): the one place that does.
struct Keys<'a> {
    d: &'a Decls,
    shows: &'a Shows<'a>,
    /// The fn whose body it is; `None` for the top level.
    owner: Option<ty::FnId>,
    typed: &'a TypedFn,
    /// Where each local's binder starts in the body's item.
    binders: HashMap<ty::LocalId, u32>,
    top: &'a Top<'a>,
}

impl<'a> Keys<'a> {
    fn new(
        (d, shows): (&'a Decls, &'a Shows<'a>),
        owner: Option<ty::FnId>,
        typed: &'a TypedFn,
        top: &'a Top<'a>,
    ) -> Keys<'a> {
        let binders = (typed.resolved.iter())
            .filter_map(|r| {
                let Resolution::Binds(VarRef::Local(l)) = r.to else {
                    return None;
                };
                Some((l, r.at.start))
            })
            .collect();
        Keys {
            d,
            shows,
            owner,
            typed,
            binders,
            top,
        }
    }

    fn of(&self, to: &Resolution) -> Option<DeclKey> {
        use Resolution as R;
        let d = self.d;
        match to {
            R::Binds(v) | R::Var(v) => self.var(v),
            R::Fn { fn_, .. } | R::Method { fn_, .. } => Some(DeclKey::Item(fn_path(d, *fn_))),
            R::Field { struct_, index } => {
                let s = d.s(*struct_);
                Some(DeclKey::Field {
                    owner: item_path(&s.item),
                    name: d.text(s.fields.get(*index)?.0).to_string(),
                })
            }
            R::Variant { enum_, index } => {
                let e = d.s(*enum_);
                Some(DeclKey::Variant {
                    owner: item_path(&e.item),
                    name: d.text(e.variants.get(*index)?.0).to_string(),
                })
            }
            R::Const(_) | R::TypeValue { .. } | R::Error { .. } => None,
        }
    }

    /// What hover shows of a name that resolved to `to`.
    fn shown(&self, to: &Resolution) -> Option<Arc<Shown>> {
        use Resolution as R;
        match to {
            R::Binds(v) | R::Var(v) => self.var_shown(v),
            R::Fn { fn_, targs } | R::Method { fn_, targs } => Some(self.shows.fn_(*fn_, targs)),
            R::Field { struct_, index } => self.shows.field(*struct_, *index),
            R::Variant { enum_, index } => self.shows.variant(*enum_, *index),
            R::Const(_) | R::TypeValue { .. } | R::Error { .. } => None,
        }
    }

    /// The members a hole that resolved to `to` offers; `None` off a member hole.
    fn offered(&self, to: &Resolution) -> Option<Arc<[Offer]>> {
        let Resolution::Error {
            wanted: Wanted::Member(hole),
        } = to
        else {
            return None;
        };
        let offer = |o: &crate::check::Offered| Offer {
            name: o.name.clone(),
            kind: match o.to {
                Resolution::Field { .. } => OfferKind::Field,
                Resolution::Variant { .. } => OfferKind::Variant,
                Resolution::Const(_) => OfferKind::Const,
                Resolution::Fn { .. } => OfferKind::Fn,
                Resolution::Binds(_) | Resolution::Var(_) | Resolution::Method { .. } => {
                    OfferKind::Method
                }
                Resolution::TypeValue { .. } | Resolution::Error { .. } => OfferKind::Method,
            },
            shown: self.shown(&o.to),
            own: false,
            standing: self.standing(&o.to),
            fit: o.fit,
        };
        Some(hole.offered.iter().map(offer).collect())
    }

    /// How the member `to` resolves to is written (`Standing`).
    fn standing(&self, to: &Resolution) -> Standing {
        use cpl_items::views::{Items, RoleRows};
        if let Resolution::Variant { .. } | Resolution::Const(_) = to {
            return Standing::Named;
        }
        if let Resolution::Field { .. } = to {
            return Standing::Read;
        }
        let Resolution::Method { fn_, .. } = to else {
            return Standing::Called;
        };
        let fd = self.d.f(*fn_);
        let tr = match fd.owner {
            Some(decls::Owner::Trait(t)) => Some(t),
            Some(decls::Owner::Impl(k)) => Some(self.d.imp(k).trait_.tr),
            Some(decls::Owner::Struct(_)) | None => None,
        };
        if tr.is_some_and(|t| self.d.is_operator_trait(t) || self.d.t(t).derived) {
            return Standing::Common;
        }
        match (fd.getter, &fd.self_ty) {
            (true, _) => Standing::Read,
            (false, Some(Ty::Param(_))) => Standing::General,
            (false, _) => Standing::Called,
        }
    }

    fn var_shown(&self, v: &VarRef) -> Option<Arc<Shown>> {
        let (local, param) = match v {
            VarRef::Local(l) => {
                let param = self.typed.params.contains(l) || self.typed.self_local == Some(*l);
                (self.typed.locals.get(*l)?, param)
            }
            VarRef::Global(g) => (self.top.locals.get(*g)?, false),
            VarRef::Named(ty::Named::Top(t)) => {
                (self.top.locals.iter().find(|l| l.binds == Some(*t))?, false)
            }
            VarRef::Named(ty::Named::Const(_)) => return None,
        };
        Some(self.shows.local(local, param))
    }

    /// A variable: a fn's parameter or local, a top-level value, or a local of a top-level
    /// statement. `self` and a library const have no key.
    fn var(&self, v: &VarRef) -> Option<DeclKey> {
        match v {
            VarRef::Local(l) => self.local(*l),
            VarRef::Global(g) => self.top.global(*g),
            VarRef::Named(ty::Named::Top(t)) => {
                let g = self.top.locals.iter().position(|l| l.binds == Some(*t))?;
                self.top.global(g)
            }
            VarRef::Named(ty::Named::Const(_)) => None,
        }
    }

    fn local(&self, l: ty::LocalId) -> Option<DeclKey> {
        let path = fn_path(self.d, self.owner?);
        let name = self.typed.locals.get(l)?.name.clone();
        if self.typed.params.contains(&l) {
            return Some(DeclKey::Param { fn_: path, name });
        }
        Some(DeclKey::Local {
            item: path,
            name,
            binder: *self.binders.get(&l)?,
        })
    }
}

/// What hover shows of declarations, read from where each is written.
struct Shows<'a> {
    db: &'a Db,
    d: &'a Decls,
    loaded: &'a Loaded,
    fns: HashMap<ItemPath, ty::FnId>,
    structs: HashMap<ItemPath, ty::StructId>,
}

impl<'a> Shows<'a> {
    fn new(db: &'a Db, d: &'a Decls, loaded: &'a Loaded, program: Option<decls::ModId>) -> Self {
        let fns = (d.fns.ids())
            .filter(|&f| Some(d.f(f).module) == program)
            .map(|f| (fn_path(d, f), f))
            .collect();
        let structs = (d.structs.ids())
            .filter(|&s| Some(d.s(s).module) == program)
            .map(|s| (item_path(&d.s(s).item), s))
            .collect();
        Shows {
            db,
            d,
            loaded,
            fns,
            structs,
        }
    }

    /// A declaration's own name.
    fn of_key(&self, key: &DeclKey) -> Option<Arc<Shown>> {
        let d = self.d;
        match key {
            DeclKey::Item(p) => match (self.fns.get(p), self.structs.get(p)) {
                (Some(f), _) => Some(self.fn_(*f, &[])),
                (None, Some(s)) => self.struct_(*s),
                (None, None) => None,
            },
            DeclKey::Param { fn_, name } => {
                let p = d
                    .f(*self.fns.get(fn_)?)
                    .params
                    .iter()
                    .find(|p| &p.name == name)?;
                let ty = self.ty(&p.ty);
                let title = format!("{name}: {}", ty.as_deref().unwrap_or("_"));
                Some(Arc::new(Shown {
                    title,
                    ty,
                    docs: None,
                }))
            }
            DeclKey::Field { owner, name } => {
                let s = *self.structs.get(owner)?;
                let i = d.s(s).fields.iter().position(|(f, _)| d.text(*f) == name)?;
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
            DeclKey::TopValue { .. }
            | DeclKey::Local { .. }
            | DeclKey::CtxField { .. }
            | DeclKey::Label { .. } => None,
        }
    }

    /// Fn `f` as declared, with the type arguments a call solved.
    fn fn_(&self, f: ty::FnId, targs: &[Ty]) -> Arc<Shown> {
        let decl = self.d.f(f);
        let (title, docs) = self.written(&decl.span);
        let generics = decl.generics.iter().map(|g| self.d.text(*g));
        let ty = (!targs.is_empty() && targs.len() == decl.generics.len()).then(|| {
            let ts = generics
                .zip(targs)
                .map(|(g, t)| format!("{g} := {}", self.text(t)));
            ts.collect::<Vec<_>>().join(", ")
        });
        Arc::new(Shown { title, ty, docs })
    }

    fn local(&self, local: &Local, param: bool) -> Arc<Shown> {
        let ty = self.ty(&local.ty);
        let title = match (param, local.mutable) {
            (true, _) => format!("{}: {}", local.name, ty.as_deref().unwrap_or("_")),
            (false, true) => format!("var {}", local.name),
            (false, false) => format!("let {}", local.name),
        };
        Arc::new(Shown {
            title,
            ty,
            docs: None,
        })
    }

    fn struct_(&self, s: ty::StructId) -> Option<Arc<Shown>> {
        let st = self.d.s(s);
        let at = self.name_at(&st.item, &DeclKey::Item(item_path(&st.item)))?;
        let (title, docs) = self.written(&at);
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs,
        }))
    }

    fn field(&self, s: ty::StructId, i: usize) -> Option<Arc<Shown>> {
        let st = self.d.s(s);
        let (sym, t) = st.fields.get(i)?;
        let name = self.d.text(*sym).to_string();
        let title = format!("{}.{name}: {}", st.name, self.text(t));
        let key = DeclKey::Field {
            owner: item_path(&st.item),
            name,
        };
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs: self.docs_of(&st.item, &key),
        }))
    }

    fn variant(&self, e: ty::StructId, i: usize) -> Option<Arc<Shown>> {
        let en = self.d.s(e);
        let name = self.d.text(en.variants.get(i)?.0).to_string();
        let title = format!("{}.{name}", en.name);
        let key = DeclKey::Variant {
            owner: item_path(&en.item),
            name,
        };
        Some(Arc::new(Shown {
            title,
            ty: None,
            docs: self.docs_of(&en.item, &key),
        }))
    }

    /// Where `item` writes the name declaring `key`.
    fn name_at(&self, item: &ItemId, key: &DeclKey) -> Option<SourceId> {
        let names = self.db.get::<ItemNames>(item).ok()?;
        names.iter().find(|n| &n.decl == key).map(|n| item.at(n.at))
    }

    fn docs_of(&self, item: &ItemId, key: &DeclKey) -> Option<String> {
        self.written(&self.name_at(item, key)?).1
    }

    /// The declaration's line at `at` and the doc comment above it.
    fn written(&self, at: &SourceId) -> (String, Option<String>) {
        let text = self.loaded.text_of(at);
        let start = text.span(at).start as usize;
        let docs = cpl_syntax::doc::doc_above(&text.text, start);
        let head = crate::docs::head(&text.text, start);
        (head, (!docs.is_empty()).then_some(docs))
    }

    /// `t` as the checker's one printer writes it; `None` for an error type.
    fn ty(&self, t: &Ty) -> Option<String> {
        (!matches!(t, Ty::Error)).then(|| self.text(t))
    }

    fn text(&self, t: &Ty) -> String {
        cpl_ty::show::ty_text(t, &crate::show::ItemPaths(self.d))
    }
}

/// What the top level's check says of its variables, which every body's names read.
struct Top<'a> {
    typed: &'a TypedFn,
    locals: &'a [Local],
    /// Where each global's binder is: its statement and its offset there.
    binders: HashMap<usize, (ItemId, u32)>,
    statements: HashMap<ItemId, ItemPath>,
}

impl<'a> Top<'a> {
    fn new(typed: &'a TypedFn, statements: HashMap<ItemId, ItemPath>) -> Top<'a> {
        let mut binders = HashMap::new();
        for r in &typed.resolved {
            if let Resolution::Binds(VarRef::Global(g)) = r.to {
                binders.entry(g).or_insert((r.item.clone(), r.at.start));
            }
        }
        Top {
            typed,
            locals: &typed.locals,
            binders,
            statements,
        }
    }

    /// Global `g`: a top-level value, or a local inside a top-level statement.
    fn global(&self, g: usize) -> Option<DeclKey> {
        let local = self.locals.get(g)?;
        let (item, binder) = self.binders.get(&g)?;
        let item = self.statements.get(item)?.clone();
        let name = local.name.clone();
        Some(match local.top {
            true => DeclKey::TopValue { item, name },
            false => DeclKey::Local {
                item,
                name,
                binder: *binder,
            },
        })
    }
}

/// The variable assignment target `e` writes: the name at its root, through fields and
/// indices.
fn written_name(mut e: ast::Expr) -> Option<cpl_syntax::SyntaxToken> {
    loop {
        if let ast::Expr::Name(n) = &e {
            return n.ident();
        }
        e = if let ast::Expr::Field(f) = &e {
            f.base()?
        } else if let ast::Expr::Index(i) = &e {
            i.base()?
        } else {
            return None;
        };
    }
}

/// A top-level statement's key: the name its `let` binds first, else a hash of its text.
fn statement_key(stmt: &ast::Stmt) -> String {
    let named = || {
        let ast::Stmt::Let(l) = stmt else {
            return None;
        };
        let Some(ast::Pattern::Path(p)) = l.patterns().next() else {
            return None;
        };
        p.binding()
    };
    if let Some(t) = named() {
        return format!("let {}", t.text());
    }
    let text = stmt.syntax().text().to_string();
    format!("#{:016x}", ItemNo::of_key(0, &text).0)
}

/// Fn `f`'s path: a method's is its item's, then its own name (`names(item)`'s too).
fn fn_path(d: &Decls, f: ty::FnId) -> ItemPath {
    let f = d.f(f);
    let name = match f.owner {
        Some(_) => format!("{}.{}", f.item.name, f.name),
        None => f.item.name.to_string(),
    };
    ItemPath::new(&f.item.module, &name, Some(f.params.len() as u32))
}

fn item_path(id: &ItemId) -> ItemPath {
    ItemPath::new(&id.module, &id.name, None)
}

/// The names a bare name may name in module `program`'s view, as `Index::module` holds them.
fn module_offers(d: &Decls, program: Option<decls::ModId>, keys: &Keys) -> Vec<Offer> {
    use cpl_items::views::{bare_variants, Names};
    let Some(m) = program else {
        return Vec::new();
    };
    let in_program = |item: &ItemId| &*item_path(item).module == PROGRAM;
    let item = |to: Resolution, kind| {
        let own = matches!(keys.of(&to), Some(DeclKey::Item(p)) if &*p.module == PROGRAM);
        Some((kind, keys.shown(&to), own))
    };
    let named = (d.names(m).into_iter()).filter_map(|(sym, named)| {
        let (kind, shown, own) = match named {
            decls::Named::Fn(fn_) => item(
                Resolution::Fn {
                    fn_,
                    targs: Vec::new(),
                },
                OfferKind::Fn,
            )?,
            decls::Named::Const(c) => item(Resolution::Const(c), OfferKind::Const)?,
            decls::Named::Struct(s) => {
                let st = d.s(s);
                let kind = match st.variants.is_empty() {
                    true => OfferKind::Struct,
                    false => OfferKind::Enum,
                };
                (kind, keys.shows.struct_(s), in_program(&st.item))
            }
            decls::Named::Trait(t) => (OfferKind::Trait, None, d.traits[t].module == m),
            decls::Named::Alias(a) => (OfferKind::Alias, None, d.aliases[a].program),
            decls::Named::Refused(_) | decls::Named::Context(_) | decls::Named::Module(_) => {
                return None
            }
        };
        Some(Offer::top(d.text(sym).to_string(), kind, shown, own))
    });
    let variants = bare_variants(d, d, m).into_iter().map(|(v, e, i)| {
        let (name, own) = (d.text(v).to_string(), in_program(&d.s(e).item));
        Offer::top(name, OfferKind::Variant, keys.shows.variant(e, i), own)
    });
    let domains = (d.top_doms.keys())
        .map(|k| Offer::top(d.text(*k).to_string(), OfferKind::Domain, None, true));
    // A variant's payload struct is in the view as `Shape.Circle`, a fresh domain as `$1`: no
    // bare name names either.
    let prims = (cpl_ty::prim::Prim::ALL.into_iter())
        .map(|p| Offer::top(p.name().to_string(), OfferKind::Prim, None, false));
    let ident = |o: &Offer| {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        o.name.starts_with(|c: char| c.is_alphabetic() || c == '_') && o.name.chars().all(word)
    };
    let mut offers: Vec<_> = (named.chain(variants).chain(domains).chain(prims))
        .filter(ident)
        .collect();
    offers.sort_by(|a, b| a.name.cmp(&b.name));
    offers
}

/// Where binder `token` at `at` is first seen: after its `let` statement, so `let x = x` reads
/// an outer `x`, else after the binder.
/// Where the name bound at `at` is first seen: after the whole `let` or the whole `for` clause
/// whose own binder it is, else right after it (a lambda's or an arm's binder inside a value).
fn seen_from(token: Option<&SyntaxToken>, at: Span) -> u32 {
    let holds = |p: Option<ast::Pattern>| {
        p.is_some_and(|p| p.syntax().span().start <= at.start && at.end <= p.syntax().span().end)
    };
    let ancestors = || token.into_iter().flat_map(|t| t.parent().ancestors());
    let stmt = ancestors().find_map(ast::LetStmt::cast);
    let lets = stmt.filter(|s| s.patterns().any(|p| holds(Some(p))));
    let clause = ancestors()
        .find_map(ast::ForClause::cast)
        .filter(|c| holds(c.pattern()));
    let lets = lets.map(|s| s.syntax().span().end);
    (lets.or(clause.map(|c| c.syntax().span().end))).unwrap_or(at.end)
}

/// The token of `node` written at `at`, found by descending into the child that holds it.
fn token_at(node: &SyntaxNode, at: Span) -> Option<SyntaxToken> {
    let mut node = node.clone();
    loop {
        let holds = |s: Span| s.start <= at.start && at.end <= s.end && s.start < s.end;
        let child = node.children_with_tokens().find(|e| match e {
            SyntaxElement::Node(n) => holds(n.span()),
            SyntaxElement::Token(t) => holds(t.span()),
        })?;
        match child {
            SyntaxElement::Node(n) => node = n,
            SyntaxElement::Token(t) => return (t.span() == at).then_some(t),
        }
    }
}

fn shifted(at: Span, start: u32) -> Span {
    Span::new(start + at.start, start + at.end)
}
