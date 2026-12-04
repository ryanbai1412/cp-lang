//! A program file's name index (editor/resolution.md §5): each name token its items and bodies
//! resolved, at its place in the file, with the declaration it names. Neither owner is redone
//! here: item names are `names(item)`'s, body names each checked body's.
use crate::check::{Local, Resolution, TypeFit, TypeRef, TypedFn, Wanted};
use crate::front::items::{ItemAt, ItemNames, ItemOf, Items};
use crate::linked::{Body, Declared, Scope};
use cpl_base::build::Build;
use cpl_base::ids::{DeclKey, FileId, ItemId, ItemNo, ItemPath, SourceId, Span, PROGRAM};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::{self, Decls};
use cpl_items::modules::Loaded;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{NodeKind, SyntaxElement, SyntaxNode, SyntaxToken, TokenKind};
use cpl_ty::ty::Ty;
use cpl_ty::ty::{self, VarRef};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod domains;
mod items;
mod kinds;
mod shows;
mod top;
mod types;
use domains::{body_domains, BodyDomains};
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
    /// For a name of an item (`DeclKey::Item`), what the item is.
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
    /// Each contextual word the program's file reads as a keyword (`repeat` of `repeat n:`), in
    /// order: the syntax's `Word` tokens.
    pub keywords: Vec<Span>,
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
    let mut out = Vec::new();
    let mut scopes = Vec::new();
    let mut written = Vec::new();
    let statements = item_names(db, root, (&mut out, &mut scopes, &mut written))?;
    let top = db.get::<crate::linked::Top>(&(root.clone(), build.clone()))?;
    let d = db.get::<Declared>(root)?.0;
    let consts: BTreeSet<ItemId> = d.consts.iter().map(|c| c.item.clone()).collect();
    let memos = memo_fns(db, &d, &consts)?;
    let top_doms = top.0.domains.clone();
    let top = Top::new(&top.0.typed, statements, (consts, memos.clone()));
    let program = (d.module_names.iter())
        .position(|m| m == PROGRAM)
        .map(decls::ModId);
    let loaded = crate::front::load(db, root);
    let scope = Scope::Program(root.clone());
    let fns = (d.fns.ids()).filter(|&f| Some(d.f(f).module) == program);
    let mut bodies = Vec::new();
    for f in fns.filter(|&f| crate::answered_alone(&*d, f)) {
        if let Some(a) = db.get::<Body>(&(scope.clone(), build.clone(), true, f))? {
            bodies.push((f, a));
        }
    }
    let domains = (top_doms.iter())
        .chain(bodies.iter().flat_map(|(_, a)| &a.0.domains))
        .map(|(i, info)| (i.clone(), info.shown()))
        .collect();
    let shows = Shows::new(db, &d, &loaded, program, domains);
    for n in out.iter_mut() {
        n.shown = n.decl.as_ref().and_then(|k| shows.of_key(k));
    }
    let typed = (bodies.iter()).map(|(f, a)| (Some(*f), &a.0.typed));
    let doms = body_domains((&d, &shows), &top, typed.chain([(None, top.typed)]));
    for (f, a) in &bodies {
        let keys = Keys::new((&d, &shows), Some(*f), &a.0.typed, (&top, &doms));
        body(db, &keys, &mut out, &mut scopes)?;
    }
    let top_keys = Keys::new((&d, &shows), None, top.typed, (&top, &doms));
    signature_types(db, &d, program, &top_keys, &mut out)?;
    body(db, &top_keys, &mut out, &mut scopes)?;
    let module = module_offers(&d, program, &top_keys);
    kinds::facts(db, (&d, &loaded), root, (&written, &memos), &mut out)?;
    merge(&mut out);
    scopes.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    scopes.dedup();
    Ok(Index {
        names: out,
        scopes,
        module,
        keywords: keywords(db, root)?,
    })
}

/// `out` sorted by place, one name per declaration at each: a program `const`'s is twice, its
/// item's name and the binder the checker records.
fn merge(out: &mut Vec<Indexed>) {
    out.sort_by_key(|n| (n.at.start, n.at.end, !n.declares));
    out.dedup_by(|later, kept| {
        let same = (later.at, &later.decl, later.declares) == (kept.at, &kept.decl, kept.declares);
        if same {
            kept.binding = kept.binding.or(later.binding);
            kept.shown = kept.shown.take().or_else(|| later.shown.take());
        }
        same
    });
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
    let mut roots: BTreeMap<ItemId, Option<SyntaxNode>> = BTreeMap::new();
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
        let declares = matches!(r.to, Resolution::Binds(_) | Resolution::BindsDomain { .. });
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
            overloads: keys.overloads(&r.to),
            item_kind: None,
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
}

impl<'a> Keys<'a> {
    fn new(
        (d, shows): (&'a Decls, &'a Shows<'a>),
        owner: Option<ty::FnId>,
        typed: &'a TypedFn,
        (top, doms): (&'a Top<'a>, &'a BodyDomains),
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
            doms,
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
            R::Const(c) => Some(DeclKey::Item(const_path(&d.consts[*c]))),
            R::TypeValue { .. } | R::Error { .. } => None,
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
            R::Type(TypeRef::Core(c)) => Some(shows::core(*c)),
            R::Type(TypeRef::Generic(p)) => self.shows.generic(self.owner?, *p),
            R::Type(TypeRef::Owned { owner, path, .. }) => self.owned_shown(owner, path),
            R::Param { fn_, index } => self.shows.param(*fn_, *index),
            R::Const(c) => self.shows.const_(*c),
            R::TypeValue { .. } | R::Error { .. } => None,
        }
    }

    /// What signature help shows besides `to`'s own: the other overloads of the fn it resolves
    /// to, or the candidates after the first; a struct's other ways to build one, its `new`s
    /// beside its conversion, and an alias's, the struct it names with its `new`s; `None` off
    /// one.
    fn overloads(&self, to: &Resolution) -> Option<Arc<[Arc<Shown>]>> {
        let d = self.d;
        let built = |s: ty::StructId| d.s(s).ctor.map(|c| self.overload_group(c));
        let others: Vec<Arc<Shown>> = match to {
            Resolution::Fn { fn_, .. } => {
                let group = self.overload_group(*fn_);
                let owner = match d.f(*fn_).owner {
                    Some(decls::Owner::Struct(s)) => Some(s),
                    Some(decls::Owner::Impl(_)) | Some(decls::Owner::Trait(_)) | None => None,
                };
                // `T(x)` converts `x` when a `new` of `T` takes nothing (R07.8.1).
                let converts = |news: &[ty::FnId]| news.iter().any(|&f| d.f(f).params.is_empty());
                let of = owner.filter(|&s| {
                    built(s).is_some_and(|news| news.contains(fn_) && converts(&news))
                });
                let rest = group.into_iter().filter(|f| f != fn_);
                (rest.map(|f| self.shows.fn_(f, &[])))
                    .chain(of.and_then(|s| self.shows.struct_(s)))
                    .collect()
            }
            Resolution::Type(TypeRef::Struct(s)) => {
                (built(*s)?.into_iter().map(|f| self.shows.fn_(f, &[]))).collect()
            }
            // `Z(x)` for `type Z = Mod<p>` builds the struct `Z` names (R02.6.2).
            Resolution::Type(TypeRef::Alias(a)) => {
                let s = kinds::alias_struct(d, &d.aliases[*a], d.aliases.len())?;
                let news = built(s).into_iter().flatten();
                (self.shows.struct_(s).into_iter())
                    .chain(news.map(|f| self.shows.fn_(f, &[])))
                    .collect()
            }
            Resolution::Candidates(fns) => fns
                .iter()
                .skip(1)
                .map(|f| self.shows.fn_(*f, &[]))
                .collect(),
            Resolution::Binds(_)
            | Resolution::Context(_)
            | Resolution::CtxField { .. }
            | Resolution::BindsDomain { .. }
            | Resolution::Var(_)
            | Resolution::Method { .. }
            | Resolution::Const(_)
            | Resolution::Field { .. }
            | Resolution::Variant { .. }
            | Resolution::Param { .. }
            | Resolution::Type(_)
            | Resolution::TypeValue { .. }
            | Resolution::Error { .. } => return None,
        };
        (!others.is_empty()).then(|| others.into())
    }

    /// Every fn of `f`'s overload group, `f` included, in declared order.
    fn overload_group(&self, f: ty::FnId) -> Vec<ty::FnId> {
        let groups = &self.d.overloads;
        let first = match groups.contains_key(&f) {
            true => Some(f),
            false => groups
                .iter()
                .find(|(_, rest)| rest.contains(&f))
                .map(|(k, _)| *k),
        };
        match first {
            Some(first) => std::iter::once(first)
                .chain(groups[&first].iter().copied())
                .collect(),
            None => vec![f],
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
                | Resolution::TypeValue { .. }
                | Resolution::Param { .. }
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
        let (Resolution::Binds(v) | Resolution::Var(v)) = r else {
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

    /// Domain `i`'s key: a top-level one's item's, or a body's own by its binder.
    fn domain(&self, i: &ty::DomId) -> Option<DeclKey> {
        top_domain(self.d, i).or_else(|| Some(self.doms.get(i)?.0.clone()))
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

/// Fn `f`'s path: a method's is its item's, then its own name (`names(item)`'s too).
pub(crate) fn fn_path(d: &Decls, f: ty::FnId) -> ItemPath {
    let f = d.f(f);
    let name = match f.owner {
        Some(_) => format!("{}.{}", f.item.name, f.name),
        None => f.item.name.to_string(),
    };
    ItemPath::new(&f.item.module, &name, Some(f.params.len() as u32))
}

/// The `domain` line that declares `i`; `None` for a domain a body or a signature declares.
fn top_domain(d: &Decls, i: &ty::DomId) -> Option<DeclKey> {
    let top = (d.top_doms.values()).any(|t| matches!(t, Ty::Dom(j) if j == i));
    top.then(|| DeclKey::Item(item_path(&i.item)))
}

/// Core type `c`, by its name in the docs' `builtin` module.
fn core_path(c: decls::CoreType) -> ItemPath {
    ItemPath::new(crate::docs::BUILTIN_MODULE, core_name(c), None)
}

pub(crate) fn core_name(c: decls::CoreType) -> &'static str {
    match c {
        decls::CoreType::Prim(p) => p.name(),
        decls::CoreType::Raw => cpl_ty::prim::RAW,
    }
}

fn item_path(id: &ItemId) -> ItemPath {
    ItemPath::new(&id.module, &id.name, None)
}

/// Const `c`'s path: a struct's const is named in its struct, as `Dir4.up`, the way its methods
/// are.
fn const_path(c: &decls::LibConst) -> ItemPath {
    ItemPath::new(&c.item.module, &c.name, None)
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
            decls::Named::Alias(a) => (kinds::alias(d, &d.aliases[a]), None, d.aliases[a].program),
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
