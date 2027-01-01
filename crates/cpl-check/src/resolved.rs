//! What each name token of a body resolved to, recorded where the checker decides
//! (editor/resolution.md). Tools read these facts; none of them looks a name up again.

use super::*;
use cpl_base::ids::{NodeId, NodeRef};
use cpl_syntax::{SyntaxToken, TokenKind};

/// One name token and what the committed check resolved it to (editor/resolution.md §2).
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// The token, in the item whose text holds it: a fn's own, or a top-level run's or const's.
    pub at: NodeRef,
    pub to: Resolution,
}

/// What a name token resolved to. Its ids are this revision's; the driver keys them across
/// revisions (editor/resolution.md §2a).
#[derive(Clone, Debug, PartialEq)]
pub enum Resolution {
    /// A binder token: the local or top-level value it declares.
    Binds(VarRef),
    /// A `domain` binder token: the domain `domain N = ..` or `let (domain N, i) = ..` declares,
    /// and its name.
    BindsDomain {
        dom: cpl_ty::ty::DomId,
        name: String,
    },
    /// A binder token of a type a body makes: `W` of `type W = Mod(p)` or `E` of a product
    /// `domain E = (u: V, v: V)` in a block, and its name. The top level's are its items'.
    BindsType {
        ty: Ty,
        name: String,
    },
    /// A read or write of a local, a parameter or a top-level value.
    Var(VarRef),
    /// A fn named as a value or called, with the type arguments the body solved.
    Fn {
        fn_: FnId,
        targs: Vec<Ty>,
    },
    /// The method a member token calls or reads, with the type arguments the body solved.
    Method {
        fn_: FnId,
        targs: Vec<Ty>,
    },
    Const(decls::ConstId),
    /// Field `index` of a struct, named bare in its own method.
    Field {
        struct_: StructId,
        index: usize,
    },
    /// An argument's label naming parameter `index` of the fn its call takes.
    Param {
        fn_: FnId,
        index: usize,
    },
    /// Variant `index` of an enum, named bare.
    Variant {
        enum_: StructId,
        index: usize,
    },
    /// A type named where a value goes: a constructor or conversion `T(..)`.
    Type(TypeRef),
    /// A context a `with` line sets: `io` of `with io(answers: ..)` (R09.1).
    Context(decls::ContextId),
    /// Field `index` of a context, as a `with` line's label names it.
    CtxField {
        ctx: decls::ContextId,
        index: usize,
    },
    /// A call no fn of a name takes (E0310): every fn of the name, the first first, for hover
    /// and signature help (R06.1.6).
    Candidates(Vec<FnId>),
    /// Value parameter `param` of the fn, `P` of `Mod<P>` read as a value.
    TypeValue {
        param: usize,
    },
    /// Looked up and not found, with what its place accepts: what completion offers there.
    Error {
        wanted: Wanted,
    },
    /// A token of a concrete field walk's body, checked once per field, whose checks answered
    /// differently: each answer, in field order (editor/resolution.md R1).
    PerField(Vec<Resolution>),
}

/// The type a name names.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeRef {
    /// A struct or an enum.
    Struct(StructId),
    /// A domain: a `domain` line's, a body's, or a signature's.
    Domain(cpl_ty::ty::DomId),
    /// `Z` of `type Z = Mod(p)`, `E` of `domain E = (u: V, v: V)`: a type the program's top
    /// level makes, by the statement making it.
    Made(ItemId),
    /// `W` of a body's own `type W = Mod(p)` or product domain, by the type it makes.
    Body(Ty),
    /// A `type` alias, as written, not the type it stands for.
    Alias(decls::AliasId),
    /// `Int`, `Bool`, `Raw`: a type no item declares.
    Core(decls::CoreType),
    /// The `.0`th type parameter of the fn whose body or signature writes it.
    Generic(usize),
    /// `Pre` of `t.Pre`: the domain binding `owner` owns at `path` (R02.9.3).
    Owned {
        dom: cpl_ty::ty::DomId,
        owner: VarRef,
        path: Vec<String>,
    },
}

impl Resolution {
    /// The answers it stands for: a `PerField`'s, else itself.
    pub fn answers(&self) -> &[Resolution] {
        match self {
            Resolution::PerField(each) => each,
            one => std::slice::from_ref(one),
        }
    }
    /// The first of its answers: what is the same in every one, as whether it binds.
    pub fn first(&self) -> &Resolution {
        self.answers().first().unwrap_or(self)
    }
    /// What a name written in a type names.
    pub fn written(name: decls::TypeName) -> Resolution {
        match name {
            decls::TypeName::Struct(s) => Resolution::Type(TypeRef::Struct(s)),
            decls::TypeName::Domain(i) => Resolution::Type(TypeRef::Domain(i)),
            decls::TypeName::Made(item) => Resolution::Type(TypeRef::Made(item)),
            decls::TypeName::Body(t) => Resolution::Type(TypeRef::Body(t)),
            decls::TypeName::Alias(a) => Resolution::Type(TypeRef::Alias(a)),
            decls::TypeName::Core(c) => Resolution::Type(TypeRef::Core(c)),
            decls::TypeName::Generic(p) => Resolution::Type(TypeRef::Generic(p)),
            decls::TypeName::Field(struct_, index) => Resolution::Field { struct_, index },
            decls::TypeName::Const(c) => Resolution::Const(c),
            decls::TypeName::Top(t) => Resolution::Var(VarRef::Named(cpl_ty::ty::Named::Top(t))),
        }
    }
}

/// What an unresolved name's place accepts.
#[derive(Clone, Debug, PartialEq)]
pub enum Wanted {
    /// A value, where a bare name names none.
    Value,
    /// A member, after `recv.` with no name yet.
    Member(Box<MemberHole>),
}

/// `recv.` with no name yet: what the receiver is, and the members it offers there.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberHole {
    pub recv: Ty,
    pub(super) base: MemberBase,
    /// The type the place wants, which each offer's `fit` meets.
    pub want: Option<Ty>,
    pub offered: Vec<Offered>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MemberBase {
    Value,
    /// A struct may also be a value, for example an enum's range.
    Struct(StructId),
    /// A primitive names only the type, never an instance.
    Primitive,
}

/// A member's name and where it is written: `m` of `x.m`, or one a form calls for the program.
#[derive(Clone, Copy)]
pub(super) struct Called<'n> {
    pub text: &'n str,
    /// Its id, when a declaration has the name: what members are looked up by.
    pub sym: Option<Sym>,
    pub span: Span,
    /// The name token's id, when the program wrote it: its resolution is recorded there.
    pub id: Option<NodeId>,
}

impl<'n> Called<'n> {
    /// The member name `text` written at `span`, its token's id `id`.
    pub fn written(
        syms: &dyn cpl_items::sym::SymLookup,
        text: &'n str,
        span: Span,
        id: NodeId,
    ) -> Self {
        Called {
            text,
            sym: syms.get(text),
            span,
            id: Some(id),
        }
    }
    /// A member name the checker made for a form, at the text the form stands for.
    pub fn made(syms: &dyn cpl_items::sym::SymLookup, text: &'n str, span: Span) -> Self {
        Called {
            text,
            sym: syms.get(text),
            span,
            id: None,
        }
    }
}

/// A callee written as a bare name, with its token when that token resolves to the callee.
#[derive(Clone, Copy)]
pub(super) struct CalleeName<'a> {
    pub(super) name: &'a str,
    /// The token's id, when the program wrote one that resolves to the callee.
    pub(super) id: Option<NodeId>,
}

impl<'a> CalleeName<'a> {
    /// A name the program wrote, its token's id `id`.
    pub(super) fn written(name: &'a str, id: NodeId) -> Self {
        CalleeName { name, id: Some(id) }
    }
    /// A name with no token of its own to resolve: one the checker made, as a record's type,
    /// or one whose token resolves as something else, as a member call's.
    pub(super) fn unwritten(name: &'a str) -> Self {
        CalleeName { name, id: None }
    }
}

/// A scope a body opened for names it binds: a block, a walk, a lambda, an arm, what a
/// condition guards. Its names are seen from its `first` node through id `last` of that item,
/// after their binders (§5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scoped {
    pub first: NodeRef,
    pub last: NodeId,
}

/// The name facts a body records: what each name token resolved to and each scope it closed.
/// While `on` is false, as in a copy or a check whose result is thrown away, it records none.
#[derive(Clone, Debug)]
pub(super) struct Recorded {
    pub(super) resolved: Vec<Resolved>,
    pub(super) scopes: Vec<Scoped>,
    /// Each name read as a lambda no `let` has bound yet (a fn's own name in its body, a nested
    /// `fn` used above its statement), and where: it names the binding, once a `let` makes one.
    pub(super) unbound_reads: Vec<(LambdaId, NodeRef)>,
    /// Each item's reads scope decides, as `scope_decides` found them; kept across copies.
    pub(super) decided: std::collections::BTreeMap<ItemId, std::sync::Arc<super::NameFacts>>,
    pub(super) on: bool,
}

impl Recorded {
    /// An empty sink that records as this one does, for a check that may be discarded.
    pub(super) fn scratch(&self) -> Recorded {
        Recorded {
            on: self.on,
            decided: self.decided.clone(),
            ..Recorded::default()
        }
    }
    /// Adds what `later`, recorded after all of this, holds.
    pub(super) fn append(&mut self, later: Recorded) {
        self.append_where(later, |_| true);
    }
    /// Adds the facts of `later` whose token, or first id, `keep` takes.
    pub(super) fn append_where(&mut self, later: Recorded, keep: impl Fn(&NodeRef) -> bool) {
        let Recorded {
            resolved,
            scopes,
            unbound_reads,
            decided,
            on: _,
        } = later;
        self.decided.extend(decided);
        self.resolved
            .extend(resolved.into_iter().filter(|r| keep(&r.at)));
        self.scopes
            .extend(scopes.into_iter().filter(|s| keep(&s.first)));
        self.unbound_reads
            .extend(unbound_reads.into_iter().filter(|r| keep(&r.1)));
    }
}

impl Recorded {
    /// How much it holds: what a copy's facts start at, for `since`.
    pub(super) fn mark(&self) -> [usize; 3] {
        [
            self.resolved.len(),
            self.scopes.len(),
            self.unbound_reads.len(),
        ]
    }
    /// What it recorded since `mark`, taken out.
    pub(super) fn since(&mut self, [r, s, u]: [usize; 3]) -> Recorded {
        Recorded {
            resolved: self.resolved.split_off(r),
            scopes: self.scopes.split_off(s),
            unbound_reads: self.unbound_reads.split_off(u),
            decided: self.decided.clone(),
            on: self.on,
        }
    }
    /// Adds what the per-field copies of one walk body recorded, one fact per token: their
    /// answer when every copy that resolved it agrees, else a `PerField` of theirs. The copies
    /// share their text, so the first one's scopes stand for all.
    pub(super) fn per_field(&mut self, copies: Vec<Recorded>) {
        let mut by: std::collections::BTreeMap<NodeRef, Vec<Resolution>> = Default::default();
        let mut copies = copies.into_iter();
        if let Some(first) = copies.next() {
            for r in first.resolved {
                by.entry(r.at).or_default().push(r.to);
            }
            self.scopes.extend(first.scopes);
            self.unbound_reads.extend(first.unbound_reads);
        }
        for r in copies.flat_map(|c| c.resolved) {
            by.entry(r.at).or_default().push(r.to);
        }
        for (at, mut tos) in by {
            let to = match tos.windows(2).all(|w| w[0] == w[1]) {
                true => tos.swap_remove(0),
                false => Resolution::PerField(tos),
            };
            self.resolved.push(Resolved { at, to });
        }
    }
}

impl Default for Recorded {
    fn default() -> Recorded {
        let (resolved, scopes) = (Vec::new(), Vec::new());
        Recorded {
            resolved,
            scopes,
            unbound_reads: Vec::new(),
            decided: std::collections::BTreeMap::new(),
            on: true,
        }
    }
}

impl Infer<'_> {
    /// How many name reads this body has recorded: those resolved, and those of a lambda not
    /// yet bound.
    pub(super) fn reads_len(&self) -> (usize, usize) {
        (
            self.b.recorded.resolved.len(),
            self.b.recorded.unbound_reads.len(),
        )
    }
    pub(super) fn names_len(&self) -> (usize, usize) {
        (self.b.recorded.resolved.len(), self.b.recorded.scopes.len())
    }
    /// Records that the token at `at` resolved `to`. A copy, of an instance or a context, records
    /// nothing (§4), and neither does a concrete walk's body, checked once per field; a generic
    /// walk's body, checked once, records as any other.
    pub(super) fn resolve(&mut self, at: impl Into<Option<NodeId>>, to: Resolution) {
        if let (Some(node), true) = (at.into(), self.recording()) {
            if matches!(to, Resolution::Var(_)) && self.scope_decides(node) {
                return;
            }
            let at = NodeRef {
                item: self.b.item.clone(),
                node,
            };
            self.b.recorded.resolved.push(Resolved { at, to });
        }
    }
    /// Whether this body records name facts now: a copy, and a check whose result is thrown
    /// away, do not.
    pub(super) fn recording(&self) -> bool {
        self.b.recorded.on && self.copies.copy == 0
    }
    /// Closes the innermost scope, recording that its names are seen over `span`, as the ids of
    /// what lies there in the item's tree; a copy records nothing, as for `resolve`.
    pub(super) fn close_scope(&mut self, span: Span) {
        self.b.env.scopes.pop();
        if !self.recording() {
            return;
        }
        let ids = (self.bodies.item(&self.b.item)).and_then(|it| it.syntax().ids_within(span));
        if let Some((node, last)) = ids {
            let first = NodeRef {
                item: self.b.item.clone(),
                node,
            };
            self.b.recorded.scopes.push(Scoped { first, last });
        }
    }
    /// The first and the last id of `n`, under its item's root.
    pub(super) fn ids(n: &impl AstNode) -> (NodeId, NodeId) {
        (n.syntax().id(), n.syntax().last_id())
    }
    /// Name token `t`'s id.
    /// The id of `n`'s first token that is no trivia: a name's own, for a name; `n`'s, when it
    /// has none.
    pub(super) fn first_tok(n: &impl AstNode) -> NodeId {
        (n.syntax().tokens().find_map(|t| t.id())).unwrap_or(n.syntax().id())
    }

    pub(super) fn tok(t: &SyntaxToken) -> NodeId {
        t.id().expect("a name token is no trivia")
    }
    pub(super) fn scoped_since(&mut self, from: usize) -> Vec<Scoped> {
        self.b.recorded.scopes.split_off(from)
    }
    /// Records that binder token `name` declares `var` (editor/resolution.md R3).
    pub(super) fn binds(&mut self, var: VarRef, name: &SyntaxToken) {
        self.resolve(Self::tok(name), Resolution::Binds(var));
    }
    /// Records that name `e` read its lambda before a `let` bound it; `bound_lambda` gives the
    /// read its fact.
    pub(super) fn read_unbound(&mut self, e: &TExpr, at: Option<NodeId>) {
        if let (TK::Itself(id), Some(at), true) = (&e.kind, at, self.recording()) {
            let item = self.b.item.clone();
            let at = NodeRef { item, node: at };
            self.b.recorded.unbound_reads.push((*id, at));
        }
    }
    /// Records that each name that read lambda `v` before `let` bound it to `var` names `var`.
    pub(super) fn bound_lambda(&mut self, var: VarRef, v: &TExpr) {
        let mut e = v;
        while let TK::Inject(x) | TK::Widen(x) = &e.kind {
            e = x;
        }
        let TK::Lambda { id, .. } = &e.kind else {
            return;
        };
        let (mine, rest) = std::mem::take(&mut self.b.recorded.unbound_reads)
            .into_iter()
            .partition(|r| r.0 == *id);
        self.b.recorded.unbound_reads = rest;
        let mine: Vec<(LambdaId, NodeRef)> = mine;
        for (_, at) in mine {
            let to = Resolution::Var(var);
            self.b.recorded.resolved.push(Resolved { at, to });
        }
    }
    /// Records that binder token `name` declares the domain it now names, when it names one.
    pub(super) fn binds_domain(&mut self, name: &SyntaxToken) {
        let sym = self.b.env.syms.of(self.syms, name.text());
        if let Some(Ty::Dom(dom)) = sym.and_then(|s| self.b.env.doms.get(&s)).cloned() {
            let name_ = name.text().to_string();
            self.resolve(
                Self::tok(name),
                Resolution::BindsDomain { dom, name: name_ },
            );
        }
    }
    /// Records that binder token `name` declares the type a body makes under it, `type W =
    /// Mod(p)`'s or a product domain's; the top level's items name theirs already.
    pub(super) fn binds_type(&mut self, name: &SyntaxToken) {
        let Some(sym) = self.b.env.syms.of(self.syms, name.text()) else {
            return;
        };
        if self.b.decl.is_none() && self.tables.top_type(sym).is_some() {
            return;
        }
        let env = &self.b.env;
        let ty = env.local_type(sym).or_else(|| env.doms.get(&sym));
        if let Some(ty @ Ty::Struct(..)) = ty.cloned() {
            let name_ = name.text().to_string();
            self.resolve(Self::tok(name), Resolution::BindsType { ty, name: name_ });
        }
    }

    /// Binds the local named by binder token `name`, recording what it declares.
    pub(super) fn bind_named(&mut self, name: &SyntaxToken, ty: Ty) -> VarRef {
        let var = self.bind(name.text(), ty);
        self.binds(var, name);
        var
    }

    /// `let_bind` for binder token `name`, recording what it declares.
    pub(super) fn let_bind_named(
        &mut self,
        name: &SyntaxToken,
        mutable: bool,
        ty: Ty,
        v: TExpr,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> VarRef {
        let var = self.let_bind(name.text(), mutable, ty, v, span, out);
        self.binds(var, name);
        var
    }

    /// Records at `at` that a call names every fn of `first`'s name and takes none of them.
    pub(super) fn resolve_candidates(&mut self, at: Option<NodeId>, first: FnId) {
        if let Some(at) = at {
            let all = std::iter::once(first).chain(self.facts.overloads(first).iter().copied());
            self.resolve(at, Resolution::Candidates(all.collect()));
        }
    }
    /// Records what member token `name` resolved to; a name the checker made records nothing.
    pub(super) fn resolve_member(&mut self, name: Called<'_>, to: Resolution) {
        if let Some(id) = name.id {
            self.resolve(id, to);
        }
    }
    /// Runs `f` without recording: a per-call or per-field copy of text whose authoritative
    /// facts come from its own check (editor/resolution.md §4).
    pub(super) fn unrecorded<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let resolving = std::mem::replace(&mut self.b.recorded.on, false);
        let out = f(self);
        self.b.recorded.on = resolving;
        out
    }

    /// `a.` with no name yet, spanning `span`: the receiver still checks, and the `.`, by its id,
    /// records what the hole after it accepts, a member of the receiver's type
    /// (editor/resolution.md §6).
    pub(super) fn member_hole(
        &mut self,
        base: Option<next::Expr>,
        dot: Option<NodeId>,
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        if let Some(base) = base {
            if let Some(n) = super::member::bare_name(&base) {
                if let Some(p) = self
                    .static_target(&n)
                    .and_then(|(t, _)| super::members::primitive(&t))
                {
                    self.primitive_hole(p, dot, want);
                    return self.unread(span);
                }
            }
            let of_type = self.type_named(&base);
            let value = of_type.is_none()
                || self.probe(|c| !matches!(c.expr(&base, None).ty, Ty::Error(_)));
            let recv = match value {
                true => self.expr(&base, None).ty,
                false => Ty::Error(self.unsaid(self.at(&base))),
            };
            let wanted = Wanted::Member(Box::new(MemberHole {
                recv,
                base: of_type.map_or(MemberBase::Value, MemberBase::Struct),
                want: want.cloned(),
                offered: Vec::new(),
            }));
            self.resolve(dot, Resolution::Error { wanted });
        }
        self.unread(span)
    }

    /// The parts of `e`, a form this checker refuses unchecked: each still checks, so its names
    /// resolve (editor/recovery.md), and what it says is dropped, since the form would have
    /// given it the type it lacks.
    pub(super) fn check_parts(&mut self, e: &next::Expr) {
        if !self.recording() {
            return;
        }
        for x in e.syntax().children().filter_map(next::Expr::cast) {
            let mark = self.mark();
            self.expr(&x, None);
            self.unsay(mark);
        }
    }

    /// `[D] k => e`, refused before its body: the body still checks, its keys of no type, so
    /// its names resolve, and what that says is dropped (editor/recovery.md).
    pub(super) fn check_refused_table(&mut self, t: &next::TableExpr, span: Span) {
        let (Some(body), true) = (t.body(), self.recording()) else {
            return;
        };
        let mark = self.mark();
        self.open_scope();
        for k in super::range::table_keys(t) {
            let unseen = self.unsaid_node(span);
            self.let_pattern(&k, false, unseen, &mut Vec::new());
        }
        self.arm_body(&body, None);
        self.close_scope(span);
        self.unsay(mark);
    }

    /// `f(args)`, refused as `e` before it checked its arguments: each written one that names
    /// something still checks, so those names resolve (editor/recovery.md), and what that says
    /// is dropped, since the call would have given it the type it lacks. One that recorded a
    /// name since `from` (as `reads_len` said) was checked; one naming nothing records nothing,
    /// and checking it again could only repeat its errors.
    pub(super) fn check_refused_args(
        &mut self,
        c: &next::CallExpr,
        e: &TExpr,
        from: (usize, usize),
    ) {
        if !matches!(e.kind, TK::Error) || !self.recording() {
            return;
        }
        let written: Vec<next::Expr> = (c.args())
            .map(|l| l.args().filter_map(|a| a.value()).collect())
            .unwrap_or_default();
        for x in written {
            let (lo, hi) = Self::ids(&x);
            let names = x.syntax().tokens().any(|t| t.kind() == TokenKind::Ident);
            let r = &self.b.recorded;
            let here = |at: &NodeRef| at.item == self.b.item && (lo..=hi).contains(&at.node);
            let seen = (r.resolved.get(from.0..).unwrap_or_default().iter()).any(|r| here(&r.at))
                || (r.unbound_reads.get(from.1..).unwrap_or_default().iter()).any(|r| here(&r.1));
            if names && !seen {
                let mark = self.mark();
                self.expr(&x, None);
                self.unsay(mark);
            }
        }
    }

    /// The error node of a name looked up and not found, recorded with what its place accepts.
    pub(super) fn unresolved(
        &mut self,
        at: Span,
        id: Option<NodeId>,
        wanted: Wanted,
        cause: Cause,
    ) -> TExpr {
        self.resolve(id, Resolution::Error { wanted });
        Self::error_said(at, cause)
    }
    /// Records that the name at `at`, when written, names the alias `a`.
    pub(super) fn resolve_alias(&mut self, at: Option<NodeId>, a: decls::AliasId) {
        if let Some(at) = at {
            self.resolve(at, Resolution::Type(TypeRef::Alias(a)));
        }
    }
    /// Records each label of a record literal as the field of record `ty` it sets.
    pub(super) fn resolve_record_fields(&mut self, fields: &[next::RecordField], ty: &Ty) {
        let Ty::Struct(d, ..) = self.shallow(ty) else {
            return;
        };
        for n in fields.iter().filter_map(|f| f.name()) {
            let syms = self.syms;
            let i = (self.items.s(d).fields.iter()).position(|(s, _)| syms.text(*s) == n.text());
            if let Some(index) = i {
                self.resolve(Self::tok(&n), Resolution::Field { struct_: d, index });
            }
        }
    }
    /// Records that the name at `at` names the domain `t`, when `t` is one.
    pub(super) fn resolve_domain(&mut self, at: impl Into<Option<NodeId>>, t: &Ty) {
        if let Ty::Dom(i) = t {
            self.resolve(at, Resolution::Type(TypeRef::Domain(i.clone())));
        }
    }
    /// Records what the type path `e` (`D`, or `D.m` for a `@member(m)` struct) names, as
    /// `type_path` read it to `t`.
    pub(super) fn resolve_domain_path(&mut self, e: &next::Expr, t: &Ty) {
        if let next::Expr::Name(n) = e {
            self.resolve_domain(Self::first_tok(n), t);
        }
        if let (next::Expr::Field(f), Ty::Struct(id, of, _)) = (e, t) {
            let (Some(m), Some(base), [d]) = (f.name(), f.base(), &of[..]) else {
                return;
            };
            self.resolve(Self::tok(&m), Resolution::Type(TypeRef::Struct(*id)));
            self.resolve_domain_path(&base, d);
        }
    }
    /// `t.Pre`: the domain `t` owns as its result's fresh `Pre`, if `t` is such a binding.
    pub(super) fn owned_domain(&self, base: &next::Expr, name: &SyntaxToken) -> Option<Ty> {
        let next::Expr::Name(b) = base else {
            return None;
        };
        self.owned_at(b.ident()?.text(), &[name.text().to_string()])
    }
    /// `owned_domain`, the path read as it: `t` recorded as the binding, `Pre` as its domain.
    pub(super) fn read_owned(&mut self, base: &next::Expr, name: &SyntaxToken) -> Option<Ty> {
        let found = self.owned_domain(base, name)?;
        let next::Expr::Name(b) = base else {
            return Some(found);
        };
        let head = b.ident()?;
        if let (Some((v, _)), Ty::Dom(dom)) = (self.lookup(head.text()), &found) {
            self.resolve(head.id(), Resolution::Var(self.read_fact(head.text(), v)));
            let (dom, owner, path) = (dom.clone(), v, vec![name.text().to_string()]);
            self.resolve(
                name.id(),
                Resolution::Type(TypeRef::Owned { dom, owner, path }),
            );
        }
        Some(found)
    }
    /// `t.Pre` written in a type: the domain the binding `t` owns as its `Pre`; or `Z`, the
    /// type `type Z = Mod(p)` made (R03.5.1).
    pub(super) fn owned_named(&self, n: &str) -> Option<Ty> {
        if let Some(t) = self.made_type(n) {
            return Some(t);
        }
        let mut parts = n.split('.');
        let head = parts.next()?;
        let path: Vec<String> = parts.map(str::to_string).collect();
        self.owned_at(head, &path)
    }
    pub(super) fn owned_at(&self, binding: &str, path: &[String]) -> Option<Ty> {
        if path.is_empty() {
            return None;
        }
        let (v, _) = self.lookup(binding)?;
        self.b
            .env
            .owned
            .get(&(v, path.to_vec()))
            .map(|i| Ty::Dom(i.clone()))
    }
    /// Records each `t.Pre` written type `t` holds: `t` as the binding that owns the domain,
    /// `Pre` as that domain (R02.9.3), found as reading the type found it, by the binding.
    pub(super) fn resolve_owned_paths(&mut self, t: &next::Type) {
        for p in t.syntax().descendants().filter_map(next::PathType::cast) {
            let segs: Vec<_> = p.segments().collect();
            let [head, rest @ .., last] = &segs[..] else {
                continue;
            };
            let path: Vec<String> = (rest.iter().chain([last]))
                .map(|s| s.text().to_string())
                .collect();
            let Some((owner, _)) = self.lookup(head.text()) else {
                continue;
            };
            let Some(dom) = self.b.env.owned.get(&(owner, path.clone())).cloned() else {
                continue;
            };
            self.resolve(Self::tok(head), Resolution::Var(owner));
            let to = Resolution::Type(TypeRef::Owned { dom, owner, path });
            self.resolve(Self::tok(last), to);
        }
    }
    /// `out`, a member found through a type head, with that head recorded as alias `id` when
    /// `alias` says it is one and the member was found: `Z` of `Z.zero`.
    pub(super) fn through_alias<T>(
        &mut self,
        alias: Option<(NodeId, decls::AliasId)>,
        out: Option<T>,
    ) -> Option<T> {
        if let (Some((at, id)), Some(_)) = (alias, &out) {
            self.resolve(at, Resolution::Type(TypeRef::Alias(id)));
        }
        out
    }
    /// A name that is a domain, noting a top-level statement's use of one declared on a later
    /// line (`early`).
    pub(super) fn domain_named(&mut self, n: &str, span: Span) -> Option<Ty> {
        let (mut t, errors) = self.domain_ty(n)?;
        for error in errors {
            t = Ty::Error(self.push_said(error));
        }
        if let Ty::Dom(i) = &t {
            if self.top_code() && self.sticky.domains[i].name.is_empty() {
                self.tops.early.get_or_insert_with(|| (i.clone(), span));
            }
        }
        Some(t)
    }
    /// The domain the name `t` names, recorded as what `t` resolves to.
    pub(super) fn domain_named_at(&mut self, t: &SyntaxToken) -> Option<Ty> {
        let d = self.domain_named(t.text(), t.span())?;
        self.resolve_domain(Self::tok(t), &d);
        Some(d)
    }
    /// The domain `e`, a bare name, names, recorded as what `e` resolves to.
    pub(super) fn domain_of_name(&mut self, e: &next::Expr) -> Option<Ty> {
        let next::Expr::Name(n) = e else {
            return None;
        };
        self.domain_named_at(&n.ident()?)
    }
    /// The domain `d` read as a value by its name at `span`, the token `id` when written.
    pub(super) fn domain_read(&mut self, d: Ty, span: Span, id: Option<NodeId>) -> TExpr {
        self.resolve_domain(id, &d);
        self.domain_value(d, span)
    }
    /// `to` with the types its check solved since, and a member hole's offers.
    pub(super) fn solve_fact(&mut self, to: &mut Resolution) {
        match to {
            Resolution::Fn { targs, .. } | Resolution::Method { targs, .. } => {
                for t in targs.iter_mut() {
                    *t = self.zonk(t);
                }
            }
            Resolution::Error {
                wanted: Wanted::Member(hole),
            } => self.offer_members(hole),
            Resolution::PerField(each) => each.iter_mut().for_each(|t| self.solve_fact(t)),
            Resolution::Binds(_)
            | Resolution::BindsDomain { .. }
            | Resolution::BindsType { .. }
            | Resolution::Var(_)
            | Resolution::Field { .. }
            | Resolution::Param { .. }
            | Resolution::Variant { .. }
            | Resolution::Type(_)
            | Resolution::Const(_)
            | Resolution::Context(_)
            | Resolution::CtxField { .. }
            | Resolution::Candidates(_)
            | Resolution::TypeValue { .. }
            | Resolution::Error { .. } => {}
        }
    }
}
