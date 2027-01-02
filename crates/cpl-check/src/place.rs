//! Places: storage an expression names, and `let p = mut a[i]` bindings.

use super::cell::Step;
use super::*;
use cpl_syntax::tree::SyntaxNode;
use cpl_syntax::visit;

impl TExpr {
    /// The base of a field or optional projection. Stop at a cell or a
    /// lender call: acquiring that storage is a separate operation.
    pub(super) fn projection(&self) -> Option<(Step, &Self)> {
        if let TK::Field(base, i) = &self.kind {
            Some((Step::Field(*i), base))
        } else if let TK::Unwrapped(base) = &self.kind {
            Some((Step::Unwrap, base))
        } else {
            None
        }
    }

    pub(super) fn projection_root(&self) -> &Self {
        let mut root = self;
        while let Some((_, base)) = root.projection() {
            root = base;
        }
        root
    }

    /// Raw slots share the loan of the storage they index.
    fn slot_root(&self) -> &Self {
        let mut root = self.projection_root();
        while let TK::Slot(base, _) = &root.kind {
            root = base.projection_root();
        }
        root
    }

    /// A write must reach a binding, even through a variant payload.
    /// Keep the expression so diagnostics can distinguish an earlier
    /// error from a fresh value such as the receiver in `make().field`.
    fn place_root(&self) -> Option<&Self> {
        if !matches!(self.kind, TK::Var(_) | TK::Slot(..) | TK::Error)
            && self.projection().is_none()
        {
            return None;
        }
        let mut root = self.slot_root();
        while let TK::Payload(base, _) = &root.kind {
            root = base.slot_root();
        }
        Some(root)
    }

    /// A method can write a named place. Raw slots are lent separately.
    pub(super) fn is_receiver_place(&self) -> bool {
        !matches!(self.kind, TK::Slot(..))
            && self
                .place_root()
                .is_some_and(|root| matches!(root.kind, TK::Var(_)))
    }

    /// The root of a plain field path. Repeating such a path evaluates
    /// no index, unwrap check or call.
    pub fn field_root(&self) -> &Self {
        let mut root = self;
        while let TK::Field(base, _) = &root.kind {
            root = base;
        }
        root
    }
}

impl Infer<'_> {
    /// The `let` keyword on the line of `near`, at or before it: where a `let` binding at
    /// `near` was written.
    pub(super) fn let_keyword(&self, near: Span) -> Option<cpl_base::ids::SourceId> {
        let item = self.bodies.item(&self.b.item)?;
        let text = item.syntax().text().to_string();
        let end = (near.start as usize + 3).min(text.len());
        let head = text.get(..end)?;
        let line = head.rfind('\n').map_or(0, |i| i + 1);
        let found = line + head[line..].rfind("let")?;
        let word = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let bounded = word(head[..found].chars().last()) && word(text[found + 3..].chars().next());
        let at = found as u32;
        bounded.then(|| self.b.item.at(Span::new(at, at + 3)))
    }

    /// The `let` that bound the root of `place`, when a `let` did.
    pub(super) fn let_root_at(&self, place: &TExpr) -> Option<cpl_base::ids::SourceId> {
        let root = place.projection_root();
        let TK::Var(v) = &root.kind else { return None };
        self.row(*v).let_at.clone()
    }

    /// `msg` about writing the `let` binding `name` that is the root of `place`, pointing at
    /// the `let` and offering to write `var` there.
    pub(super) fn with_var_fix(&self, place: &TExpr, name: &str, mut msg: Msg) -> Msg {
        if let Some(at) = self.let_root_at(place) {
            msg.labels.push((at.clone(), "declared here".into()));
            msg.fixes.push(cpl_base::msg::Fix::new(
                format!("declare `{name}` with `var`"),
                vec![(at, "var".into())],
            ));
        }
        msg
    }

    /// The error for writing `place` through its fixed root, a `let` or a plain parameter,
    /// as `{root}{cannot}`, with the fix the root takes: `None` when the root may be written.
    pub(super) fn fixed_root(
        &self,
        place: &TExpr,
        code: cpl_diag::Code,
        cannot: &str,
    ) -> Option<Msg> {
        if let Some(sid) = self.cached_struct(place) {
            let me = self.self_expr(Span::new(0, 0)).map(|s| self.shallow(&s.ty));
            let text = "a `@cache` field is written only by its type's own methods";
            let code = cpl_diag::codes::CACHE_FIELD_WRITTEN_OUTSIDE;
            let inside = matches!(me, Some(Ty::Struct(m, ..)) if m == sid);
            return (!inside).then(|| Msg::verdict(code, text.to_string()));
        }
        if let Some(msg) = self.owned_capture_written(place) {
            return Some(msg);
        }
        if self.reads_lent(place) {
            let name = self.root_name(place)?;
            let text = format!(
                "`{name}` reads the place a `lends mut` call lends{cannot}; bind it with \
                 `let {name} = mut ...` to write the place"
            );
            return Some(Msg::verdict(code, text));
        }
        let name = self.let_root(place)?;
        let text = match self.let_root_at(place) {
            Some(_) => format!("`{name}` is bound by `let`{cannot}; declare it with `var`"),
            None => {
                format!("`{name}` is a parameter{cannot}; declare it `mut {name}` or `var {name}`")
            }
        };
        Some(self.with_var_fix(place, &name, Msg::verdict(code, text)))
    }

    /// The struct whose `@cache` field `place` is in, if it is in one (R05.10.10).
    fn cached_struct(&self, place: &TExpr) -> Option<StructId> {
        let mut root = place;
        let mut found = None;
        while let Some((step, base)) = root.projection() {
            if let (Step::Field(i), Ty::Struct(sid, ..)) = (step, self.shallow(&base.ty)) {
                if self.items.s(sid).cached.get(i).copied().unwrap_or(false) {
                    found = Some(sid);
                }
            }
            root = base;
        }
        found
    }

    /// The name of the binding at the root of `place`.
    fn root_name(&self, place: &TExpr) -> Option<String> {
        let root = place.slot_root();
        let TK::Var(v) = &root.kind else { return None };
        Some(self.row(*v).name.clone())
    }

    pub(super) fn let_root(&self, place: &TExpr) -> Option<String> {
        let root = place.projection_root();
        let TK::Var(v) = &root.kind else { return None };
        let local = self.row(*v);
        (local.fixed && !local.synthetic).then(|| local.name.clone())
    }

    /// `lend mut p` in a lender of `t`s: the checked place `p` (a written place or a lent
    /// cell, `lend mut s[k]`) is what its caller's body runs on.
    pub(super) fn lend_out(&mut self, p: TExpr, t: &Ty, span: Span, out: &mut Vec<TStmt>) {
        self.unify_said(span, &p.ty, t);
        out.push(TStmt::LendOut(p));
    }

    pub(super) fn place(&mut self, e: &next::Expr) -> TExpr {
        let v = self.expr_as_typed(e, None);
        self.checked_place(v)
    }

    /// Validate a place after its operands have been checked.
    pub(super) fn checked_place(&mut self, v: TExpr) -> TExpr {
        let span = v.span;
        if self.view_source(&v).is_some() {
            return self.writable_view(v);
        }
        let Some(root) = v.place_root() else {
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    "this is not a place that can be assigned or lent",
                ),
            );
            return v;
        };
        if !matches!(root.kind, TK::Var(_) | TK::Error) {
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::ASSIGN_TO_LET,
                    "only a variable, a field, or an element can be assigned to",
                ),
            );
        }
        v
    }
}

/// `let p = mut a[i]`: the name and the indexed place it names.
/// What runs inside a place binding's lend.
pub(super) type InPlace<'a> = Box<dyn FnOnce(&mut Infer<'_>, &mut Vec<TStmt>) + 'a>;

pub(super) fn place_binding(s: &next::Stmt) -> Option<(String, next::Expr)> {
    let next::Stmt::Let(l) = s else {
        return None;
    };
    if l.ty().is_some() || l.is_var() || l.else_clause().is_some() {
        return None;
    }
    let mut pats = l.patterns();
    let (Some(p), None) = (pats.next(), pats.next()) else {
        return None;
    };
    let name = super::plain_name(&p)?;
    let Some(next::Expr::Mut(m)) = l.value() else {
        return None;
    };
    let place = super::index::unparen(m.inner()?);
    // `let p = mut c.at(i)`, the place a `lends mut` call lends, and `let q = mut p`, a `mut`
    // re-lend of what `p` names, as well as a cell (decision 757).
    let named = matches!(&place, next::Expr::Index(i) if i.indices().count() == 1)
        || matches!(&place, next::Expr::Call(_) | next::Expr::Name(_));
    named.then_some((name, place))
}

/// `let x = f(..)`: the name and the value, a call, which binds a read lend of a place when `f`
/// lends one `mut` (decision 757).
fn read_binding(s: &next::Stmt) -> Option<(String, next::Expr)> {
    let next::Stmt::Let(l) = s else {
        return None;
    };
    if l.ty().is_some() || l.is_var() || l.else_clause().is_some() {
        return None;
    }
    let mut pats = l.patterns();
    let (Some(p), None) = (pats.next(), pats.next()) else {
        return None;
    };
    let name = super::plain_name(&p)?;
    let value = l.value()?;
    let call = matches!(super::index::unparen(value.clone()), next::Expr::Call(_));
    call.then_some((name, value))
}

/// Top-level items a place binding holds, each with the item its spans count from.
pub(super) fn held_items(items: &[(ItemId, next::Item)]) -> Vec<(Option<ItemId>, SyntaxNode)> {
    (items.iter())
        .map(|(i, s)| (Some(i.clone()), s.syntax().clone()))
        .collect()
}

/// How many of `rest` a `let p = mut a[i]` lends its cell through: to the last that mentions `p`.
/// A place binding inside the lend can't be handed on as a value, so the lend holds its uses too.
pub(super) fn place_last<N: AstNode>(p: &str, rest: &[N]) -> usize {
    let last = |p: &str| {
        (rest.iter())
            .rposition(|s| visit::mentions_any(s.syntax(), &[p]))
            .map_or(0, |k| k + 1)
    };
    let mut held = last(p);
    let mut k = 0;
    while k < held {
        let n = rest[k].syntax();
        let inner = next::LetStmt::cast(n.clone())
            .or_else(|| n.children().find_map(next::LetStmt::cast))
            .and_then(|l| place_binding(&next::Stmt::Let(l)));
        if let Some((q, _)) = inner {
            held = held.max(last(&q));
        }
        k += 1;
    }
    held
}

/// The names the `let`s of `held` bind that a statement of `later` mentions: what the
/// statements of a lend hand on past its end.
pub(super) fn handed_on<N: AstNode>(held: &[N], later: &[N]) -> Vec<String> {
    let mut names = Vec::new();
    for s in held {
        let n = s.syntax();
        let lets =
            next::LetStmt::cast(n.clone()).or_else(|| n.children().find_map(next::LetStmt::cast));
        for pat in lets.iter().flat_map(next::LetStmt::patterns) {
            visit::pattern_names(&pat, &mut names);
        }
    }
    names.retain(|n| (later.iter()).any(|s| visit::mentions_any(s.syntax(), &[n.as_str()])));
    names.dedup();
    names
}

/// The place binding (`let p = mut a[i]`) being checked.
#[derive(Default)]
pub(super) struct Placing {
    pub(super) receivers: Vec<super::pair::ReceiverUse>,
    /// Lending the path: its cells are bound (R05.7.7).
    pub(super) bound: bool,
    /// The bindings that read a place a `lends mut` call lends (`let x = c.at(i)`).
    reads: Vec<VarRef>,
    /// The bindings the innermost lend hands on to its block (`hand_on`).
    handing: Vec<(String, VarRef, Ty)>,
    /// What follows the enclosing lends: a nested lend hands on a name used only after them.
    after: Vec<next::BlockEntry>,
    /// The right side of a `let x = f(..)` `place_of` checked, by its span: the `let` that binds
    /// it, or the lend that holds it, takes it, so it is checked once.
    pub(super) typed: Option<(Span, TExpr)>,
}

impl Infer<'_> {
    /// The top-level items from a place binding naming `p` through `p`'s last use, placed:
    /// how many follow the binding.
    pub(super) fn items_through(
        &mut self,
        p: &str,
        items: &[(ItemId, next::Item)],
        out: &mut Vec<TStmt>,
    ) -> usize {
        let rest: Vec<next::Item> = items[1..].iter().map(|(_, s)| s.clone()).collect();
        let held = place_last(p, &rest);
        self.items_placed(&items[..=held], out);
        held
    }
    /// Top-level items, each from its own item, with what a `let p = mut a[i]` among them
    /// holds run inside its lend.
    pub(super) fn items_placed(&mut self, items: &[(ItemId, next::Item)], out: &mut Vec<TStmt>) {
        let mut k = 0;
        while let Some((off, s)) = items.get(k) {
            self.b.item = off.clone();
            out.push(TStmt::Item(off.clone()));
            k += 1;
            let Some((named, read)) = s.stmt().and_then(|s| self.place_of(&s)) else {
                self.top_item(s, None, out);
                continue;
            };
            let rest: Vec<next::Item> = items[k..].iter().map(|(_, s)| s.clone()).collect();
            let held = place_last(&named.0, &rest);
            let inner = items[k..k + held].to_vec();
            let at = self.at(s);
            // The held items stay top-level items: their `let`s fill their own top values.
            let inside: InPlace<'_> = Box::new(move |this, body| {
                let depth = std::mem::replace(&mut this.b.env.top_depth, this.b.env.scopes.len());
                this.items_placed(&inner, body);
                this.b.env.top_depth = depth;
            });
            let lent = held_items(&items[k..k + held]);
            self.place_rest(named, at, lent, read, inside, out);
            k += held;
        }
    }
    /// The place binding `s` is, if it is one, and whether it reads the place: `let p = mut a[i]`,
    /// or `let x = c.at(i)` where `at` lends `mut` a place that holds storage, read as a lend
    /// held through `x`'s last use (decision 757); a scalar one is read into a copy instead.
    pub(super) fn place_of(&mut self, s: &next::Stmt) -> Option<((String, next::Expr), bool)> {
        if let Some(named) = place_binding(s) {
            return Some((named, false));
        }
        let (n, value) = read_binding(s)?;
        let at = self.at(&value);
        let v = match self.b.env.place.typed.take_if(|(t, _)| *t == at) {
            Some((_, v)) => v,
            None => {
                let call = super::index::unparen(value.clone());
                let mode = super::Mode {
                    held_read: Some(self.at(&call)),
                    ..self.b.mode
                };
                self.with_mode(mode, |cx| cx.expr_for(&value, None))
            }
        };
        let held = self.is_lender(&v) && !self.is_error(&v.ty);
        self.b.env.place.typed = Some((at, v));
        held.then_some(((n, value), true))
    }
    /// The right side `place_of` checked at `at`, if it did.
    pub(super) fn typed_at(&mut self, at: Span) -> Option<TExpr> {
        (self.b.env.place.typed.take_if(|(t, _)| *t == at)).map(|(_, v)| v)
    }
    /// Whether the root of `place` reads a place a `lends mut` call lends (`let x = c.at(i)`).
    pub(super) fn reads_lent(&self, place: &TExpr) -> bool {
        let root = place.slot_root();
        matches!(&root.kind, TK::Var(v) if self.b.env.place.reads.contains(v))
    }
    /// `inside`, the statements after `let p = mut a[i]` through `p`'s last use, run while
    /// `a`'s `IndexedMut` lends cell `i`, with `p` naming that cell (R05.3.4); after
    /// `let p = mut c.at(i)`, while the `lends mut` call lends its place (R05.3.7).
    pub(super) fn place_rest(
        &mut self,
        (n, place): (String, next::Expr),
        at: Span,
        lent: Vec<(Option<ItemId>, SyntaxNode)>,
        read: bool,
        inside: InPlace<'_>,
        out: &mut Vec<TStmt>,
    ) {
        let binder = (place.syntax().ancestors().find_map(next::LetStmt::cast))
            .and_then(|l| l.patterns().next())
            .and_then(|p| {
                let next::Pattern::Path(p) = p else {
                    return None;
                };
                let name = p.segments().next();
                name
            });
        let sym = self.b.env.syms.of(self.syms, &n);
        let item = self.b.item.clone();
        let top = (self.tops.top_keys.iter()).position(|(i, s, ..)| *i == item && Some(*s) == sym);
        if let next::Expr::Name(_) = super::index::unparen(place.clone()) {
            return self.relend((n, place), binder, top, &lent, inside, out);
        }
        let named: super::cell::InCell<'_, Self> = Box::new(move |this, cell, body| {
            this.b.env.place.bound = false;
            let TK::Var(v) = cell.kind else {
                return;
            };
            // At top level `p` is a top value (R02.10.3): its global is the cell's.
            if let (Some(i), VarRef::Global(g)) = (top, v) {
                this.tops.top_slots[i] = g;
            }
            // Diagnostics about the cell name `p`, not the lowering's temporary.
            if let Some(row) = this.row_mut(v) {
                row.name = n.clone();
                row.fixed |= read;
            }
            if read {
                this.b.env.place.reads.push(v);
            }
            if let Some(t) = &binder {
                this.binds(v, t);
            }
            if let Some(id) = Self::bound_slot(v) {
                this.scope().insert(n, id);
            }
            inside(this, body);
        });
        let key = self.at(&place);
        match super::index::unparen(place) {
            next::Expr::Index(ix) => {
                let Ok((root, keys)) = self.hoist_indices(&ix, out) else {
                    return;
                };
                self.b.env.place.bound = true;
                self.through_cell(root, keys, at, out, named);
            }
            call => {
                let typed = self.typed_at(key);
                let Some(root) = typed.or_else(|| self.lender_root(&call).ok()) else {
                    return;
                };
                self.b.env.place.bound = true;
                self.through_lender(root, at, out, named);
            }
        }
        self.b.env.place.bound = false;
    }
    /// `let q = mut p`: `q` names what `p` names, and `p` is lent to `q` until `q`'s last use
    /// (R05.3.7): a statement before then that uses `p` is E0602.
    fn relend(
        &mut self,
        (q, place): (String, next::Expr),
        binder: Option<cpl_syntax::tree::SyntaxToken>,
        top: Option<usize>,
        later: &[(Option<ItemId>, SyntaxNode)],
        inside: InPlace<'_>,
        out: &mut Vec<TStmt>,
    ) {
        let p = place.syntax().text().to_string();
        let found = self
            .lookup(&p)
            .and_then(|(v, _)| Some((v, Self::bound_slot(v)?)));
        let Some((v, id)) = found else {
            self.expr(&place, None);
            return inside(self, out);
        };
        self.names_only(|cx| {
            cx.expr(&place, None);
        });
        if let (Some(i), VarRef::Global(g)) = (top, v) {
            self.tops.top_slots[i] = g;
        }
        // `q` reads `p`'s slot, but is its own binding to the editor: an alias.
        let row = Local {
            name: q.clone(),
            ..self.row(v).clone()
        };
        let (a, alias) = match v {
            VarRef::Global(_) => {
                self.tops.globals.push(row);
                let a = self.tops.globals.len() - 1;
                (VarRef::Global(a), a)
            }
            VarRef::Local(_) | VarRef::Named(_) => {
                self.b.env.locals.push(row);
                let a = self.b.env.locals.len() - 1;
                (VarRef::Local(a), a)
            }
        };
        self.b.env.aliases.insert(alias, id);
        if let Some(t) = &binder {
            self.binds(a, t);
        }
        self.scope().insert(q.clone(), alias);
        let held = (later.iter())
            .rposition(|(_, s)| visit::mentions_any(s, &[&q]))
            .map_or(0, |k| k + 1);
        let used = (later[..held].iter()).find(|(_, s)| visit::mentions_any(s, &[&p]));
        if let Some((item, s)) = used {
            let text = format!(
                "`{p}` is used here, but `{q}` re-lends it `mut` and is used after; use `{q}` first"
            );
            let code = cpl_diag::codes::USED_WHILE_LENT;
            // A top-level statement is its own item, which its span counts from.
            let was = item.clone().map(|i| std::mem::replace(&mut self.b.item, i));
            self.err(s.span(), Msg::verdict(code, text));
            if let Some(was) = was {
                self.b.item = was;
            }
        }
        inside(self, out);
    }
    /// `s`, a `let p = mut a[i]` naming `named`, then the entries `lent` its lend holds;
    /// `later` the rest of the block.
    pub(super) fn place_block(
        &mut self,
        s: &next::Stmt,
        lent: &[next::BlockEntry],
        later: &[next::BlockEntry],
        (named, read): ((String, next::Expr), bool),
        out: &mut Vec<TStmt>,
    ) {
        let rest = lent.to_vec();
        let after: Vec<_> = (later.iter())
            .chain(&self.b.env.place.after)
            .cloned()
            .collect();
        let names = handed_on(&rest, &after);
        let span = self.at(s);
        let decl_at = out.len();
        let held = std::mem::take(&mut self.b.env.place.handing);
        let inside: InPlace<'_> = Box::new(move |this, body| {
            let was = std::mem::replace(&mut this.b.env.place.after, after);
            let v = this.scoped_block(span, |cx, out| {
                if let Some(v) = cx.entries(&rest, None, false, out) {
                    out.push(TStmt::Expr(v));
                }
                cx.hand_on(&names, span, out);
                None
            });
            this.b.env.place.after = was;
            body.push(TStmt::Expr(v));
        });
        let lent = lent.iter().map(|e| (None, e.syntax().clone())).collect();
        self.place_rest(named, span, lent, read, inside, out);
        let outer = std::mem::replace(&mut self.b.env.place.handing, held);
        self.declare_handed(outer, decl_at, span, out);
    }
    /// At the end of a lend, copies each name of `handed` the lend bound to a new binding of the
    /// block's, recorded in `handing`: a name bound inside the lend and used after it is handed
    /// on, so the lend still ends at `p`'s last use; ownership refuses one that borrows the cell.
    pub(super) fn hand_on(&mut self, handed: &[String], span: Span, out: &mut Vec<TStmt>) {
        for n in handed {
            let Some((inner, ty)) = self.lookup(n) else {
                continue;
            };
            let flags = (self.row_mut(inner)).map(|r| (r.mutable, r.fixed, r.let_at.clone()));
            let o = self.bind(n, ty.clone());
            let from = self.b.env.handed_from.get(&inner).copied();
            self.b.env.handed_from.insert(o, from.unwrap_or(inner));
            if let (Some(r), Some((m, f, at))) = (self.row_mut(o), flags) {
                (r.mutable, r.fixed, r.let_at) = (m, f, at);
            }
            let var = |v: VarRef| TExpr {
                kind: TK::Var(v),
                ty: ty.clone(),
                span,
            };
            out.push(TStmt::Assign(var(o), var(inner)));
            self.b.env.place.handing.push((n.clone(), o, ty.clone()));
        }
    }
    /// Declares at `at` the block bindings `outer` names, and puts them in scope.
    pub(super) fn declare_handed(
        &mut self,
        outer: Vec<(String, VarRef, Ty)>,
        at: usize,
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        for (k, (n, o, ty)) in outer.into_iter().enumerate() {
            let kind = TK::Unset;
            out.insert(at + k, TStmt::Let(o, TExpr { kind, ty, span }));
            if let Some(id) = Self::bound_slot(o) {
                self.scope().insert(n, id);
            }
        }
    }
}
