//! Places: storage an expression names, and `let p = mut a[i]` bindings.

use super::*;
use cpl_syntax::visit;

impl Infer<'_> {
    /// An expression that names storage: a variable, or a field of one.
    /// The name of the `let` a place lies in, if it lies in one.
    /// The `let` keyword on the line of `near`, at or before it: where a `let` binding at
    /// `near` was written.
    pub(super) fn let_keyword(&self, near: Span) -> Option<cpl_base::ids::SourceId> {
        let at = self.b.item.at(near);
        let text = self.bodies.source(&at);
        let abs = text.span(&at);
        let end = (abs.start as usize + 3).min(text.text.len());
        let head = text.text.get(..end)?;
        let line = head.rfind('\n').map_or(0, |i| i + 1);
        let found = line + head[line..].rfind("let")?;
        let word = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let bounded =
            word(head[..found].chars().last()) && word(text.text[found + 3..].chars().next());
        let rel = (near.start + found as u32).checked_sub(abs.start)?;
        bounded.then(|| self.b.item.at(Span::new(rel, rel + 3)))
    }

    /// The `let` that bound the root of `place`, when a `let` did.
    pub(super) fn let_root_at(&self, place: &TExpr) -> Option<cpl_base::ids::SourceId> {
        let mut root = place;
        while let TK::Field(b, _) | TK::Unwrapped(b) = &root.kind {
            root = b;
        }
        let TK::Var(v) = &root.kind else { return None };
        self.row(*v).let_at.clone()
    }

    /// `msg` about writing the `let` binding `name` that is the root of `place`, pointing at
    /// the `let` and offering to write `var` there.
    pub(super) fn with_var_fix(&self, place: &TExpr, name: &str, mut msg: Msg) -> Msg {
        if let Some(at) = self.let_root_at(place) {
            msg.labels.push((at.clone(), "declared here".into()));
            msg.fixes.push(cpl_base::msg::Fix {
                title: format!("declare `{name}` with `var`"),
                edits: vec![(at, "var".into())],
            });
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
        while let TK::Field(b, _) | TK::Unwrapped(b) = &root.kind {
            if let (TK::Field(_, i), Ty::Struct(sid, ..)) = (&root.kind, self.shallow(&b.ty)) {
                if self.items.s(sid).cached.get(*i).copied().unwrap_or(false) {
                    found = Some(sid);
                }
            }
            root = b;
        }
        found
    }

    pub(super) fn let_root(&self, place: &TExpr) -> Option<String> {
        let mut root = place;
        while let TK::Field(b, _) | TK::Unwrapped(b) = &root.kind {
            root = b;
        }
        let TK::Var(v) = &root.kind else { return None };
        let local = self.row(*v);
        (local.fixed && !local.synthetic).then(|| local.name.clone())
    }

    /// `lend mut p` in a lender of `t`s: the checked place `p` (a written place or a lent
    /// cell, `lend mut s[k]`) is what its caller's body runs on.
    pub(super) fn lend_out(&mut self, p: TExpr, t: &Ty, span: Span, out: &mut Vec<TStmt>) {
        if !self.unify(&p.ty, t) {
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    format!("expected `{}`, found `{}`", self.show(t), self.show(&p.ty)),
                ),
            );
        }
        out.push(TStmt::LendOut(p));
    }

    pub(super) fn place(&mut self, e: &next::Expr) -> TExpr {
        let span = self.at(e);
        let v = self.expr_as_typed(e, None);
        if !matches!(
            v.kind,
            TK::Var(_) | TK::Field(..) | TK::Slot(..) | TK::Unwrapped(_) | TK::Error
        ) {
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    "this is not a place that can be assigned or lent",
                ),
            );
            return v;
        }
        // A field or cell is a place only in storage a name holds: `mk().f = v` writes nothing.
        let mut root = &v;
        while let TK::Field(b, _) | TK::Slot(b, _) | TK::Payload(b, _) | TK::Unwrapped(b) =
            &root.kind
        {
            root = b;
        }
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
    matches!(&place, next::Expr::Index(i) if i.indices().count() == 1).then(|| (name, place))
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

/// The names a place binding's lend hands on, each with the block binding it fills and its
/// type. A name bound inside the lend and used after it is handed on to a binding of the
/// block's, so the lend still ends at `p`'s last use; ownership refuses one that borrows the cell.
pub(super) type Handed = std::rc::Rc<std::cell::RefCell<Vec<(String, VarRef, Ty)>>>;

/// A `Handed` list, twice: one for the lend to fill, one to read after it.
pub(super) fn handed() -> (Handed, Handed) {
    let h = Handed::default();
    (std::rc::Rc::clone(&h), h)
}

impl Infer<'_> {
    /// `inside`, the statements after `let p = mut a[i]` through `p`'s last use, run while
    /// `a`'s `IndexedMut` lends cell `i`, with `p` naming that cell (R05.3.4).
    pub(super) fn place_rest(
        &mut self,
        (n, place): (String, next::Expr),
        at: Span,
        inside: InPlace<'_>,
        out: &mut Vec<TStmt>,
    ) {
        let next::Expr::Index(ix) = super::index::unparen(place) else {
            return;
        };
        let Some((root, keys)) = self.hoist_indices(&ix, out) else {
            return;
        };
        let sym = self.b.syms.of(self.syms, &n);
        let item = self.b.item.clone();
        let top = (self.top_keys.iter()).position(|(i, s, _)| *i == item && Some(*s) == sym);
        self.place_bound = true;
        self.through_cell(
            root,
            keys,
            at,
            out,
            Box::new(move |this, cell, body| {
                this.place_bound = false;
                let TK::Var(v) = cell.kind else {
                    return;
                };
                // At top level `p` is a top value (R02.10.3): its global is the cell's.
                if let (Some(i), VarRef::Global(g)) = (top, v) {
                    this.top_slots[i] = g;
                }
                // Diagnostics about the cell name `p`, not the lowering's temporary.
                if let Some(row) = this.row_mut(v) {
                    row.name = n.clone();
                }
                if let Some(id) = Self::bound_slot(v) {
                    this.scope().insert(n, id);
                }
                inside(this, body);
            }),
        );
        self.place_bound = false;
    }
    /// `s`, a `let p = mut a[i]` naming `named`, then the entries `lent` its lend holds;
    /// `later` the rest of the block.
    pub(super) fn place_block(
        &mut self,
        s: &next::Stmt,
        lent: &[next::BlockEntry],
        later: &[next::BlockEntry],
        named: (String, next::Expr),
        out: &mut Vec<TStmt>,
    ) {
        let rest = lent.to_vec();
        let names = handed_on(&rest, later);
        let span = self.at(s);
        let decl_at = out.len();
        let (outer, outer_in) = handed();
        let inside: InPlace<'_> = Box::new(move |this, body| {
            let v = this.scoped_block(span, |cx, out| {
                if let Some(v) = cx.entries(&rest, None, false, out) {
                    out.push(TStmt::Expr(v));
                }
                cx.hand_on(&names, span, &outer_in, out);
                None
            });
            body.push(TStmt::Expr(v));
        });
        self.place_rest(named, span, inside, out);
        self.declare_handed(&outer, decl_at, span, out);
    }
    /// At the end of a lend, copies each name of `handed` the lend bound to a new binding of the
    /// block's, recorded in `outer`.
    pub(super) fn hand_on(
        &mut self,
        handed: &[String],
        span: Span,
        outer: &Handed,
        out: &mut Vec<TStmt>,
    ) {
        for n in handed {
            let Some((inner, ty)) = self.lookup(n) else {
                continue;
            };
            let flags = (self.row_mut(inner)).map(|r| (r.mutable, r.fixed, r.let_at.clone()));
            let o = self.bind(n, ty.clone());
            if let (Some(r), Some((m, f, at))) = (self.row_mut(o), flags) {
                (r.mutable, r.fixed, r.let_at) = (m, f, at);
            }
            let var = |v: VarRef| TExpr {
                kind: TK::Var(v),
                ty: ty.clone(),
                span,
            };
            out.push(TStmt::Assign(var(o), var(inner)));
            outer.borrow_mut().push((n.clone(), o, ty.clone()));
        }
    }
    /// Declares at `at` the block bindings `outer` names, and puts them in scope.
    pub(super) fn declare_handed(
        &mut self,
        outer: &Handed,
        at: usize,
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        for (k, (n, o, ty)) in outer.take().into_iter().enumerate() {
            let kind = TK::Unset;
            out.insert(at + k, TStmt::Let(o, TExpr { kind, ty, span }));
            if let Some(id) = Self::bound_slot(o) {
                self.scope().insert(n, id);
            }
        }
    }
}
