//! A program file's name index (editor/resolution.md §5): each name token its items and bodies
//! resolved, at its place in the file, with the declaration it names. Neither owner is redone
//! here: item names are `names(item)`'s, body names each checked body's.
use crate::check::{Local, Resolution, Scoped, TypeFit, TypeRef, TypedFn, Wanted};
use crate::front::items::{ItemAt, ItemNames, ItemOf, ItemSpans, Items};
use crate::linked::{Body, Declared, Scope};
use cpl_base::build::Build;
use cpl_base::ids::{
    DeclKey, FileId, ItemId, ItemNo, ItemPath, NodeId, NodeRef, SourceId, Span, PROGRAM,
};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::{self, Decls};
use cpl_items::modules::Loaded;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{NodeKind, SyntaxElement, SyntaxNode, SyntaxToken, TokenKind};
use cpl_ty::ty::Ty;
use cpl_ty::ty::{self, VarRef};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod agree;
mod domains;
mod items;
pub(crate) use items::core_name;
use items::{const_path, core_path, in_program, item_path, merge, named_by_item};
mod kinds;
mod overloads;
mod places;
use places::{seen_from, shifted, Places};
mod shows;
mod top;
mod types;
use domains::{body_domains, body_types, BodyDomains, BodyTypes};
use items::{item_names, keywords, memo_fns};
use shows::Shows;
use top::{statement_key, written_name, Top};
use types::{generic_key, signature_types};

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
    /// At a fn whose name has overloads, what hover shows of the others, which a call giving
    /// other labels takes instead (R06.1.6).
    pub overloads: Option<Arc<[Arc<Shown>]>>,
    /// What the declaration is where its key does not say: an item's (`DeclKey::Item`), or a
    /// body's own type's (a `DeclKey::Local` of `type W = Mod(p)` or a product domain).
    pub item_kind: Option<OfferKind>,
    /// It names a declaration of std's.
    pub std: bool,
    /// Where the declaration it names writes its own name: in this file, std's or a library's.
    pub site: Option<(FileId, Span)>,
    /// For a variable, how it was bound; the same at every name of it.
    pub binding: Option<Binding>,
}

/// How a variable was bound: `let` never assigns it again, `var` may. A `mut` lend is neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Let,
    Var,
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
    /// The std names outside that view, each with the first std module that exports it, by
    /// name: completion offers one with the `use` that brings it in, as the unknown-name fix does.
    pub importable: Vec<(Offer, String)>,
    /// Every public std name with the std module that exports it, by module: a `use std.m.`
    /// path offers `m`'s, in the view or not.
    pub exports: Vec<(Offer, String)>,
    /// Each contextual word the program's file reads as a keyword (`repeat` of `repeat n:`), in
    /// order: the syntax's `Word` tokens.
    pub keywords: Vec<Span>,
    /// Each read `resolve(item)` and the body name differently (check.md §6.5, K7a).
    pub disagrees: Vec<Span>,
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
    /// One most types have and code rarely names: an `@operator` trait's (`eq` is `==`), a
    /// `@derive` trait's (`clone`), or a blanket impl's (`read_as`).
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
    /// `type Cell = (Int, Int)` (R02.6.2).
    Alias,
    /// A core type, `Int` (contract 9's `Prim`).
    Prim,
    /// A `context` (R09.1): read as a value, `io.answers`.
    Context,
}

impl OfferKind {
    /// What a bare name in an expression may name.
    pub fn is_value(self) -> bool {
        !matches!(self, Self::Trait | Self::Alias | Self::Prim)
    }

    /// Whether a bare name of this kind is a whole value, with no `(` or `.` after it: a fn, a
    /// const, a variant or a context, and a domain, whose name as a value is its whole range
    /// (R04.2.21). A type's name is a value only called (R02.6.3, R07.8.1) or as a path's head.
    pub fn is_bare_value(self) -> bool {
        use OfferKind::*;
        match self {
            Field | Method | Fn | Const | Variant | Context | Domain => true,
            Struct | Enum | Alias | Prim | Trait => false,
        }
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
    let build = &build.checking();
    let mut out = Vec::new();
    let mut scopes = Vec::new();
    let mut written = Vec::new();
    let statements = item_names(db, root, (&mut out, &mut scopes, &mut written))?;
    let linked = db.get::<crate::linked::Top>(&(root.clone(), build.clone()))?;
    let d = db.get::<Declared>(root)?.0;
    let consts: BTreeSet<ItemId> = d.consts.iter().map(|c| c.item.clone()).collect();
    let memos = memo_fns(db, &d, &consts)?;
    let top_doms = linked.0.domains.clone();
    let program = (d.module_names.iter())
        .position(|m| m == PROGRAM)
        .map(decls::ModId);
    let loaded = crate::front::load(db, root);
    let scope = Scope::Program(root.clone());
    let fns = (d.fns.ids()).filter(|&f| in_program(&d, program, d.f(f).module));
    let mut bodies = Vec::new();
    for f in fns.filter(|&f| crate::answered_alone(&*d, f)) {
        if let Some(a) = db.get::<Body>(&(scope.clone(), build.typing(), true, f))? {
            bodies.push((f, a));
        }
    }
    let checked = (bodies.iter()).map(|(_, a)| &a.0.typed);
    let places = Places::of(db, checked.chain([&linked.0.typed]))?;
    let top = Top::new(
        &linked.0.typed,
        statements,
        (consts, memos.clone()),
        &places,
    );
    let domains = (top_doms.iter())
        .chain(bodies.iter().flat_map(|(_, a)| &a.0.domains))
        .map(|(i, info)| (i.clone(), info.shown()))
        .collect();
    let shows = Shows::new(db, &d, &loaded, program, domains);
    for n in out.iter_mut() {
        n.shown = n.decl.as_ref().and_then(|k| shows.of_key(k));
    }
    let typed = (bodies.iter()).map(|(f, a)| (Some(*f), &a.0.typed));
    let all = typed.clone().chain([(None, top.typed)]);
    let doms = body_domains((&d, &shows), (&top, &places), all.clone());
    let types = body_types((&d, &shows), (&top, &places), all.clone());
    let read = (&top, &doms, &types, &places);
    for (f, a) in &bodies {
        let keys = Keys::new((&d, &shows), Some(*f), &a.0.typed, read);
        body(db, &keys, &mut out, &mut scopes)?;
    }
    let top_keys = Keys::new((&d, &shows), None, top.typed, read);
    signature_types(db, &d, program, &top_keys, &mut out)?;
    body(db, &top_keys, &mut out, &mut scopes)?;
    let (module, importable, exports) = module_offers(&d, program, &top_keys);
    merge(&mut out);
    kinds::facts(db, (&d, &loaded), root, (&written, &memos), &mut out)?;
    merge(&mut out);
    scopes.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    scopes.dedup();
    Ok(Index {
        names: out,
        scopes,
        module,
        importable,
        exports,
        keywords: keywords(db, root)?,
        disagrees: agree::disagrees(db, all, &places)?,
    })
}

/// Each name token of the checked body `keys` reads, in the program's file.
fn body(
    db: &Db,
    keys: &Keys,
    out: &mut Vec<Indexed>,
    scopes: &mut Vec<Span>,
) -> Result<(), DbError> {
    let program = (keys.typed.scopes.iter()).filter(|s| &*s.first.item.module == PROGRAM);
    scopes.extend(program.filter_map(|s| keys.places.covered(s)));
    let mut roots: BTreeMap<ItemId, Option<SyntaxNode>> = BTreeMap::new();
    for r in keys
        .typed
        .resolved
        .iter()
        .filter(|r| &*r.at.item.module == PROGRAM)
    {
        let (places, item) = (keys.places, &r.at.item);
        let (Some(at), Some(local)) = (places.file(&r.at), places.local(&r.at)) else {
            continue;
        };
        let start = at.start - local.start;
        if !roots.contains_key(item) {
            let root = db.get::<ItemOf>(item)?;
            roots.insert(item.clone(), root.map(|i| SyntaxNode::new_root(i.green)));
        }
        let token = match roots[item].as_ref().and_then(|s| s.element(r.at.node)) {
            Some(SyntaxElement::Token(t)) => Some(t),
            Some(SyntaxElement::Node(_)) | None => None,
        };
        let declares = matches!(
            r.to.first(),
            Resolution::Binds(_) | Resolution::BindsDomain { .. } | Resolution::BindsType { .. }
        );
        let hole = matches!(
            r.to.first(),
            Resolution::Error {
                wanted: Wanted::Member(_)
            }
        );
        let named = token.as_ref().map(|t| t.parent().kind());
        // A member hole is keyed to its `.`; what completes it is written right after.
        let dot = token.as_ref().is_some_and(|t| t.kind() == TokenKind::Dot);
        let at = if hole && dot {
            Span::new(at.end, at.end)
        } else {
            at
        };
        out.push(Indexed {
            at,
            decl: keys.of(&r.to),
            declares,
            member: hole || named == Some(NodeKind::FieldExpr),
            seen_from: start + seen_from(token.as_ref(), local),
            written: false,
            shown: keys.shown(&r.to),
            offered: keys.offered(&r.to),
            overloads: keys.overloads(&r.to),
            item_kind: keys.local_kind(&r.to),
            std: false,
            site: None,
            binding: keys.binding(&r.to),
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
    binders: BTreeMap<ty::LocalId, u32>,
    top: &'a Top<'a>,
    doms: &'a BodyDomains,
    types: &'a BodyTypes,
    places: &'a Places,
}

impl<'a> Keys<'a> {
    fn new(
        (d, shows): (&'a Decls, &'a Shows<'a>),
        owner: Option<ty::FnId>,
        typed: &'a TypedFn,
        (top, doms, types, places): (&'a Top<'a>, &'a BodyDomains, &'a BodyTypes, &'a Places),
    ) -> Keys<'a> {
        let binders = (typed.resolved.iter())
            .flat_map(|r| r.to.answers().iter().map(move |to| (r, to)))
            .filter_map(|(r, to)| {
                let Resolution::Binds(VarRef::Local(l)) = *to else {
                    return None;
                };
                Some((l, places.local(&r.at)?.start))
            })
            .collect();
        Keys {
            d,
            shows,
            owner,
            typed,
            binders,
            top,
            doms,
            types,
            places,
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
            R::Param { fn_, index } => Some(DeclKey::Param {
                fn_: fn_path(d, *fn_),
                name: d.f(*fn_).params.get(*index)?.name.clone(),
            }),
            R::Type(TypeRef::Struct(s)) => Some(DeclKey::Item(item_path(&d.s(*s).item))),
            R::Type(TypeRef::Domain(i)) | R::BindsDomain { dom: i, .. } => self.domain(i),
            R::Type(TypeRef::Alias(a)) => Some(DeclKey::Item(item_path(&d.aliases[*a].at.item))),
            R::Type(TypeRef::Made(item)) => Some(DeclKey::Item(item_path(item))),
            R::Type(TypeRef::Body(t)) | R::BindsType { ty: t, .. } => {
                Some(self.body_type(t)?.1.clone())
            }
            R::Type(TypeRef::Core(c)) => Some(DeclKey::Item(core_path(*c))),
            R::Type(TypeRef::Generic(p)) => generic_key(d, self.owner?, *p),
            R::Type(TypeRef::Owned { owner, path, .. }) => Some(DeclKey::Owned {
                owner: Box::new(self.var(owner)?),
                path: path.join("."),
            }),
            R::Candidates(fns) => Some(DeclKey::Item(fn_path(d, *fns.first()?))),
            R::Context(c) => Some(DeclKey::Item(item_path(&d.contexts[*c].item))),
            R::CtxField { ctx, index } => {
                let c = &d.contexts[*ctx];
                Some(DeclKey::CtxField {
                    ctx: item_path(&c.item),
                    name: d.text(c.fields.get(*index)?.name).to_string(),
                })
            }
            R::Const(c) => Some(DeclKey::Item(const_path(d, &d.consts[*c]))),
            R::TypeValue { .. } | R::Error { .. } => None,
            R::PerField(each) => self.agreed(each, |to| self.of(to)),
        }
    }

    /// What every one of `each` gives by `f`, when they agree; `None` when one differs.
    fn agreed<T: PartialEq>(
        &self,
        each: &[Resolution],
        f: impl Fn(&Resolution) -> Option<T>,
    ) -> Option<T> {
        let mut all = each.iter().map(f);
        let first = all.next()??;
        all.all(|t| t.as_ref() == Some(&first)).then_some(first)
    }

    /// What hover shows of a name that resolved to `to`.
    fn shown(&self, to: &Resolution) -> Option<Arc<Shown>> {
        use Resolution as R;
        match to {
            R::Binds(v) | R::Var(v) => self.var_shown(v),
            R::Fn { fn_, targs } | R::Method { fn_, targs } => Some(self.shows.fn_(*fn_, targs)),
            R::Field { struct_, index } => self.shows.field(*struct_, *index),
            R::Variant { enum_, index } => self.shows.variant(*enum_, *index),
            R::Type(TypeRef::Struct(s)) => self.shows.struct_(*s),
            R::Candidates(fns) => Some(self.shows.fn_(*fns.first()?, &[])),
            R::Context(c) => self.shows.named(&self.d.contexts[*c].item),
            R::CtxField { ctx, index } => self.shows.ctx_field(*ctx, *index),
            R::Type(TypeRef::Domain(i)) | R::BindsDomain { dom: i, .. } => {
                match top_domain(self.d, i) {
                    Some(_) => self.shows.named(&i.item),
                    None => Some(self.doms.get(i)?.1.clone()),
                }
            }
            R::Type(TypeRef::Alias(a)) => self.shows.named(&self.d.aliases[*a].at.item),
            R::Type(TypeRef::Made(item)) => self.shows.named(item),
            R::Type(TypeRef::Body(t)) | R::BindsType { ty: t, .. } => {
                Some(self.body_type(t)?.2.clone())
            }
            R::Type(TypeRef::Core(c)) => Some(shows::core(*c)),
            R::Type(TypeRef::Generic(p)) => self.shows.generic(self.owner?, *p),
            R::Type(TypeRef::Owned { owner, path, .. }) => self.owned_shown(owner, path),
            R::Param { fn_, index } => self.shows.param(*fn_, *index),
            R::Const(c) => self.shows.const_(*c),
            R::TypeValue { .. } | R::Error { .. } => None,
            R::PerField(each) => self.agreed(each, |to| self.shown(to)),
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
                Resolution::Fn { .. } | Resolution::Candidates(_) => OfferKind::Fn,
                Resolution::Binds(_) | Resolution::Var(_) | Resolution::Method { .. } => {
                    OfferKind::Method
                }
                Resolution::CtxField { .. } => OfferKind::Field,
                Resolution::Context(_) => OfferKind::Context,
                Resolution::Type(_)
                | Resolution::BindsDomain { .. }
                | Resolution::BindsType { .. }
                | Resolution::TypeValue { .. }
                | Resolution::Param { .. }
                | Resolution::PerField(_)
                | Resolution::Error { .. } => OfferKind::Method,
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
        // A blanket impl's (`impl<T> ReadsAs<T> for T`) is every type's alike.
        let blanket = matches!(fd.owner,
            Some(decls::Owner::Impl(k)) if matches!(self.d.imp(k).for_, Ty::Param(_)));
        if blanket || tr.is_some_and(|t| self.d.is_operator_trait(t) || self.d.t(t).derived) {
            return Standing::Common;
        }
        match (fd.getter, &fd.self_ty) {
            (true, _) => Standing::Read,
            (false, Some(Ty::Param(_))) => Standing::General,
            (false, _) => Standing::Called,
        }
    }

    fn var_shown(&self, v: &VarRef) -> Option<Arc<Shown>> {
        let global = match v {
            VarRef::Named(ty::Named::Const(c)) => return self.shows.const_(decls::ConstId(*c)),
            VarRef::Global(g) => Some(*g),
            VarRef::Named(ty::Named::Top(t)) => {
                self.top.locals.iter().position(|l| l.binds == Some(*t))
            }
            VarRef::Local(_) => None,
        };
        if let Some(item) = global.and_then(|g| self.top.const_item(g)) {
            return self.shows.named(item);
        }
        if let Some(at) = global.and_then(|g| self.top.memo_at(g)) {
            let (title, docs) = self.shows.written(&at);
            return Some(Arc::new(Shown {
                title,
                ty: None,
                docs,
            }));
        }
        let (local, param) = self.var_local(v)?;
        Some(self.shows.local(local, param))
    }

    fn binding(&self, r: &Resolution) -> Option<Binding> {
        let (Resolution::Binds(v) | Resolution::Var(v)) = r.first() else {
            return None;
        };
        let (local, _) = self.var_local(v)?;
        match (local.fixed, local.mutable) {
            (true, _) => Some(Binding::Let),
            (false, true) => Some(Binding::Var),
            (false, false) => None,
        }
    }

    /// The checker's record of variable `v`, and whether it is a parameter.
    fn var_local(&self, v: &VarRef) -> Option<(&'a Local, bool)> {
        Some(match v {
            VarRef::Local(l) => {
                let param = self.typed.params.contains(l) || self.typed.self_local == Some(*l);
                (self.typed.locals.get(*l)?, param)
            }
            VarRef::Global(g) => (self.top.locals.get(*g)?, false),
            VarRef::Named(ty::Named::Top(t)) => {
                (self.top.locals.iter().find(|l| l.binds == Some(*t))?, false)
            }
            VarRef::Named(ty::Named::Const(_)) => return None,
        })
    }

    /// A variable: a fn's parameter or local, a top-level value, or a local of a top-level
    /// statement, or a const. `self` has no key.
    fn var(&self, v: &VarRef) -> Option<DeclKey> {
        match v {
            VarRef::Local(l) => self.local(*l),
            VarRef::Global(g) => self.top.global(*g),
            VarRef::Named(ty::Named::Top(t)) => {
                let g = self.top.locals.iter().position(|l| l.binds == Some(*t))?;
                self.top.global(g)
            }
            VarRef::Named(ty::Named::Const(c)) => Some(DeclKey::Item(const_path(
                self.d,
                &self.d.consts[decls::ConstId(*c)],
            ))),
        }
    }

    /// What hover shows of the domain binding `owner` owns at `path`: `domain t.Pre`.
    fn owned_shown(&self, owner: &VarRef, path: &[String]) -> Option<Arc<Shown>> {
        let (DeclKey::Local { name, .. }
        | DeclKey::TopValue { name, .. }
        | DeclKey::Param { name, .. }) = self.var(owner)?
        else {
            return None;
        };
        Some(Arc::new(Shown {
            title: format!("domain {name}.{}", path.join(".")),
            ty: None,
            docs: Some(format!(
                "`{name}`'s own domain: no other value's positions mix with its (R02.9.3)."
            )),
        }))
    }

    /// The type a body makes, `t`: its key and what hover shows of it.
    fn body_type(&self, t: &Ty) -> Option<&(Ty, DeclKey, Arc<Shown>)> {
        self.types.iter().find(|(u, ..)| u == t)
    }

    /// What a name of a body's own type names, which its `Local` key does not say.
    fn local_kind(&self, to: &Resolution) -> Option<OfferKind> {
        let (Resolution::Type(TypeRef::Body(t)) | Resolution::BindsType { ty: t, .. }) = to else {
            return None;
        };
        Some(kinds::made_kind(self.d, t))
    }

    /// Domain `i`'s key: a top-level one's item's, or a body's own by its binder.
    fn domain(&self, i: &ty::DomId) -> Option<DeclKey> {
        top_domain(self.d, i).or_else(|| Some(self.doms.get(i)?.0.clone()))
    }

    fn local(&self, l: ty::LocalId) -> Option<DeclKey> {
        let path = fn_path(self.d, self.owner?);
        let name = self.typed.locals.get(l)?.name.clone();
        if self.typed.params.contains(&l) || self.typed.self_local == Some(l) {
            return Some(DeclKey::Param { fn_: path, name });
        }
        Some(DeclKey::Local {
            item: path,
            name,
            binder: *self.binders.get(&l)?,
        })
    }
}

/// Fn `f`'s path: a method's is its item's, then its own name (`names(item)`'s too), and its
/// `nth` counts the methods before it in its item with that name and parameter count.
pub(crate) fn fn_path(d: &Decls, id: ty::FnId) -> ItemPath {
    let f = d.f(id);
    // A fn of a block: a struct's, trait's or impl's, a shaped impl's too, which has no owner.
    let member =
        |f: &decls::FnDecl| f.owner.is_some() || !named_by_item(d, f.module, &f.item, &f.name);
    let name = match member(f) {
        true => format!("{}.{}", f.item.name, f.name),
        false => f.item.name.to_string(),
    };
    // A trait impl's receiver written as a plain name, `a` of `fn add(a, b)`, is a parameter
    // its text writes, which `names(item)` counts.
    let named_receiver = f.self_mode != decls::SelfMode::None && f.self_name != "self";
    let arity = f.params.len() + usize::from(named_receiver);
    let mut path = ItemPath::new(&f.item.module, &name, Some(arity as u32));
    if member(f) {
        let same = |g: &&ty::FnId| {
            let g = d.f(**g);
            member(g) && g.name == f.name && g.params.len() == f.params.len()
        };
        let before = d.fns_of(&f.item).iter().filter(same).position(|&g| g == id);
        path.nth = before.unwrap_or(0) as u32;
    }
    path
}

/// The `domain` line that declares `i`; `None` for a domain a body or a signature declares.
fn top_domain(d: &Decls, i: &ty::DomId) -> Option<DeclKey> {
    let top = (d.top_doms.values()).any(|t| matches!(t, Ty::Dom(j) if j == i));
    top.then(|| DeclKey::Item(item_path(&i.item)))
}

/// The names a bare name may name in module `program`'s view, as `Index::module` holds them;
/// the public std names outside it, as `Index::importable` does; and each std module's public
/// names, as `Index::exports` does.
#[allow(clippy::type_complexity)]
fn module_offers(
    d: &Decls,
    program: Option<decls::ModId>,
    keys: &Keys,
) -> (Vec<Offer>, Vec<(Offer, String)>, Vec<(Offer, String)>) {
    use cpl_items::views::{bare_variants, Names};
    let Some(m) = program else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let in_program = |item: &ItemId| &*item_path(item).module == PROGRAM;
    let item = |to: Resolution| {
        let own = matches!(keys.of(&to), Some(DeclKey::Item(p)) if &*p.module == PROGRAM);
        Some((keys.shown(&to), own))
    };
    let kind_of = |named: decls::Named| match named {
        decls::Named::Fn(_) => Some(OfferKind::Fn),
        decls::Named::Const(_) => Some(OfferKind::Const),
        decls::Named::Struct(s) if d.s(s).variants.is_empty() => Some(OfferKind::Struct),
        decls::Named::Struct(_) => Some(OfferKind::Enum),
        decls::Named::Trait(_) => Some(OfferKind::Trait),
        decls::Named::Alias(a) => Some(kinds::alias(d, &d.aliases[a])),
        decls::Named::Refused(_) | decls::Named::Context(_) | decls::Named::Module(_) => None,
    };
    let named = (d.names(m).into_iter()).filter_map(|(sym, named)| {
        let kind = kind_of(named)?;
        let (shown, own) = match named {
            decls::Named::Fn(fn_) => item(Resolution::Fn {
                fn_,
                targs: Vec::new(),
            })?,
            decls::Named::Const(c) => item(Resolution::Const(c))?,
            decls::Named::Struct(s) => (keys.shows.struct_(s), in_program(&d.s(s).item)),
            decls::Named::Trait(t) => (None, d.traits[t].module == m),
            decls::Named::Alias(a) => (None, d.aliases[a].program),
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
    // Each public std name the view lacks, from the first std module that exports it.
    let seen: BTreeSet<_> = offers.iter().map(|o| o.name.clone()).collect();
    let std = (0..d.module_names.len()).filter(|&i| d.of_std[i] && Some(decls::ModId(i)) != d.core);
    let mut importable: BTreeMap<String, (Offer, String)> = BTreeMap::new();
    let mut exports = Vec::new();
    for i in std {
        for (sym, (named, public)) in d.exports[i].iter() {
            let (name, Some(kind)) = (d.text(*sym).to_string(), kind_of(*named)) else {
                continue;
            };
            let offer = Offer::top(name.clone(), kind, None, false);
            if !*public || !ident(&offer) || name.starts_with('_') {
                continue;
            }
            exports.push((offer.clone(), d.module_names[i].clone()));
            if !seen.contains(&name) {
                (importable.entry(name)).or_insert_with(|| (offer, d.module_names[i].clone()));
            }
        }
    }
    exports.sort_by(|(a, m), (b, n)| (m, &a.name).cmp(&(n, &b.name)));
    (offers, importable.into_values().collect(), exports)
}
