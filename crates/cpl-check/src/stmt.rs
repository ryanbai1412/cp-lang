//! Statements: scopes, blocks, lets, conditions, `const`, `lend`, `with`, checks and checked
//! reads. Loops are in `loops.rs` and assignment in `assign.rs`.
mod assert;
use cpl_ty::ty::Cause;

mod ctx_frames;
mod reads_two_ways;
mod value_case;

use super::place::{held_items, place_binding, place_last, InPlace};
use super::*;
use cpl_base::unbuilt::Unbuilt;
use cpl_syntax::grammar::{BuiltinContext, Decorator};
use cpl_syntax::SyntaxToken;
use cpl_ty::intr::Scalar;

impl<'a> Infer<'a> {
    /// The innermost scope.
    pub(super) fn scope(&mut self) -> &mut HashMap<String, usize> {
        if self.b.env.scopes.is_empty() {
            self.b.env.scopes.push(HashMap::new());
        }
        let last = self.b.env.scopes.len() - 1;
        &mut self.b.env.scopes[last]
    }
    pub(super) fn add_local(&mut self, name: &str, ty: Ty) -> LocalId {
        self.b.env.locals.push(Local {
            binds: None,
            name: name.to_string(),
            ty,
            top: false,
            mutable: false,
            fixed: false,
            let_at: None,
            synthetic: false,
            temp: false,
        });
        let id = self.b.env.locals.len() - 1;
        self.scope().insert(name.to_string(), id);
        id
    }
    /// A new binding: a global at top level, a local in a fn.
    pub(super) fn bind(&mut self, name: &str, ty: Ty) -> VarRef {
        if self.at_top() {
            let local = Local {
                binds: None,
                name: name.to_string(),
                ty,
                top: true,
                mutable: false,
                fixed: false,
                let_at: None,
                synthetic: false,
                temp: false,
            };
            let g = match self.top_at(name) {
                Some(i) => {
                    self.tops.top_filled[i] = true;
                    self.tops.globals[self.tops.top_slots[i]] = local;
                    self.tops.top_slots[i]
                }
                None => {
                    self.tops.globals.push(local);
                    self.tops.globals.len() - 1
                }
            };
            self.tops.global_names.insert(name.to_string(), g);
            VarRef::Global(g)
        } else if self.top_code() {
            // A binding inside a top-level block lives in the globals too, under its scope.
            self.tops.globals.push(Local {
                binds: None,
                name: name.to_string(),
                ty,
                top: false,
                mutable: false,
                fixed: false,
                let_at: None,
                synthetic: false,
                temp: false,
            });
            let id = self.tops.globals.len() - 1;
            self.scope().insert(name.to_string(), id);
            VarRef::Global(id)
        } else {
            VarRef::Local(self.add_local(name, ty))
        }
    }
    /// Whether a binding here is one of the program's top-level ones, not a block's in them.
    pub(super) fn at_top(&self) -> bool {
        self.top_code() && self.b.env.scopes.len() == self.b.env.top_depth
    }
    /// Whether the code being checked is the program's top level (or a module's), whose
    /// bindings are globals: not a fn's body nor a const's initializer.
    pub(super) fn top_code(&self) -> bool {
        self.b.decl.is_none() && self.b.konst.is_none()
    }
    /// The global the top-level value `t` binds, made before any body is checked.
    pub(super) fn top_slot(&self, t: cpl_ty::ty::TopValueId) -> usize {
        self.top_global(t).unwrap_or(self.tops.globals.len())
    }
    /// The global this check holds top-level value `t` in, loaded by key or made up front.
    pub(super) fn top_global(&self, t: cpl_ty::ty::TopValueId) -> Option<usize> {
        if let Some((g, _)) = self.tops.named.get(&t) {
            return Some(*g);
        }
        let i = (self.tops.top_keys.iter()).position(|k| k.2 == t)?;
        Some(self.tops.top_slots[i])
    }
    /// The variable a range type's end at the top-level value `t` reads: its global at the top
    /// level, its key in a body, so a top-level item added before it renames none (items.md I4c).
    pub(super) fn top_end(&mut self, t: cpl_ty::ty::TopValueId) -> Option<VarRef> {
        if !self.top_code() {
            self.load_top(t, None);
        }
        let g = self.top_global(t)?;
        Some(match self.top_code() {
            true => VarRef::Global(g),
            false => VarRef::Named(cpl_ty::ty::Named::Top(t)),
        })
    }
    /// Which top-level value (R02.10.3) `name` bound by the current item is: its global was
    /// made before checking, found by item and Sym.
    fn top_at(&self, name: &str) -> Option<usize> {
        let sym = self.b.env.syms.of(self.syms, name);
        let item = &self.b.item;
        (self.tops.top_keys.iter()).position(|(i, n, ..)| i == item && Some(*n) == sym)
    }
    /// A slot the checker made and holds by its id: no name in scope reaches it. `role` is
    /// only what a trace shows; storage with no name is a temporary to ownership.
    pub(super) fn slot(&mut self, ty: Ty, role: &str) -> VarRef {
        let local = Local {
            binds: None,
            name: role.to_string(),
            ty,
            top: self.at_top(),
            mutable: false,
            fixed: false,
            let_at: None,
            synthetic: true,
            temp: true,
        };
        match self.b.decl {
            None => {
                self.tops.globals.push(local);
                VarRef::Global(self.tops.globals.len() - 1)
            }
            Some(_) => {
                self.b.env.locals.push(local);
                VarRef::Local(self.b.env.locals.len() - 1)
            }
        }
    }
    pub(super) fn lookup(&self, name: &str) -> Option<(VarRef, Ty)> {
        for (depth, s) in self.b.env.scopes.iter().enumerate().rev() {
            if let Some(id) = s.get(name) {
                let id = self.b.env.aliases.get(id).unwrap_or(id);
                return Some(if self.top_code() {
                    let _ = depth;
                    (VarRef::Global(*id), self.tops.globals[*id].ty.clone())
                } else {
                    (VarRef::Local(*id), self.b.env.locals[*id].ty.clone())
                });
            }
        }
        // A field of `self` is nearer than a top-level binding, and only the program sees its own.
        if self.self_field(name).is_some() || self.b.module != self.program {
            return None;
        }
        // A body names a top-level value by key; only link gives it its global (structure.md 1b).
        let sym = self.b.env.syms.of(self.syms, name);
        let top = sym.and_then(|s| self.names.top_value(self.program, s));
        if let (false, Some(t)) = (self.top_code(), top) {
            let ty = self.tops.globals[self.top_global(t)?].ty.clone();
            return Some((VarRef::Named(cpl_ty::ty::Named::Top(t)), ty));
        }
        self.tops
            .global_names
            .get(name)
            .map(|id| (VarRef::Global(*id), self.tops.globals[*id].ty.clone()))
    }
    pub(super) fn self_expr(&self, span: Span) -> Option<TExpr> {
        if let Some(v) = self.b.env.made {
            let ty = self.var_ty(v);
            return Some(TExpr {
                kind: TK::Var(v),
                ty,
                span,
            });
        }
        let id = self.b.env.self_local?;
        Some(TExpr {
            kind: TK::Var(VarRef::Local(id)),
            ty: self.b.env.locals[id].ty.clone(),
            span,
        })
    }
    /// Opens a scope, which `close_scope` closes.
    pub(super) fn open_scope(&mut self) {
        self.b.env.scopes.push(HashMap::new());
    }

    /// What a block does around its statements: a scope of their own, the checks and
    /// contexts they set kept to it, and its value, what `fill` gives (`None` for none). A
    /// value whose type mentions a domain declared inside leaves neither as the block's value
    /// nor in a binding made before it (R02.9.2).
    pub(super) fn scoped_block(
        &mut self,
        span: Span,
        fill: impl FnOnce(&mut Self, &mut Vec<TStmt>) -> Option<TExpr>,
    ) -> TExpr {
        self.open_scope();
        let mut out = Vec::new();
        let outer = self.b.nest.group.len();
        let (doms_at, locals_at) = (self.b.env.block_doms.len(), self.b.env.locals.len());
        let globals_at = self.tops.globals.len();
        let checks_kept = self.sticky.checks_kept;
        let frames = self.b.env.frames.len();
        let value = fill(self, &mut out);
        self.sticky.checks_kept = checks_kept;
        self.b.env.frames.truncate(frames);
        self.captures_set(outer, &out);
        self.b.nest.group.truncate(outer);
        self.close_scope(span);
        let ty = value
            .as_ref()
            .map(|v: &TExpr| v.ty.clone())
            .unwrap_or(Ty::Unit);
        let mine = self.b.env.block_doms.split_off(doms_at);
        if !mine.is_empty() {
            let local = |t: &Ty| {
                let mut ds = Vec::new();
                super::domain::doms_in(t, &mut ds);
                ds.into_iter().find(|d| mine.contains(d))
            };
            let mut found = local(&self.zonk(&ty)).map(|d| (d, "as the block's value".to_string()));
            // A fn's block can't reach a global's type: that is the top level's, fixed there.
            let globals = if self.top_code() {
                &self.tops.globals[..globals_at]
            } else {
                &[]
            };
            let before = self.b.env.locals[..locals_at].iter().chain(globals);
            for l in before {
                if found.is_some() {
                    break;
                }
                found = local(&self.zonk(&l.ty))
                    .map(|d| (d, format!("in `{}`, made before it", l.name)));
            }
            if let Some((d, how)) = found {
                let msg = cpl_diag::msgs::check::DOMAIN_ESCAPES_A_VALUE_OF_FRESH;
                let text = msg.say(&[&self.sticky.domains[&d].shown(), &how]);
                self.err(span, Msg::verdict(cpl_diag::codes::DOMAIN_ESCAPES, text));
            }
        }
        TExpr {
            kind: TK::Block(out, value.map(Box::new)),
            ty,
            span,
        }
    }
    pub(super) fn block(&mut self, b: &next::Block, want: Option<Want<'_>>) -> TExpr {
        let entries: Vec<next::BlockEntry> = b.entries().collect();
        let span = self.at(b);
        // A block whose statements the parser could not read has no value to check.
        if entries.is_empty() && b.syntax().is_unread() {
            return self.unread(span);
        }
        self.scoped_block(span, |cx, out| cx.entries(&entries, want, true, out))
    }
    /// `{ .. }` written where a value goes: its entries in a scope of their own.
    pub(super) fn block_expr(&mut self, b: &next::BlockExpr, want: Option<Want<'_>>) -> TExpr {
        let entries: Vec<next::BlockEntry> = b.entries().collect();
        let span = self.at(b);
        let valued = !b.ends_with_semi();
        self.scoped_block(span, |cx, out| cx.entries(&entries, want, valued, out))
    }
    /// `stmts` then `tail`, in a scope of their own: a fn's `= e` body is
    /// `tail_block(&[], Some(e), ..)`. With no `tail`, a last expression statement is the value.
    pub(super) fn tail_block(
        &mut self,
        stmts: &[next::Stmt],
        tail: Option<&next::Expr>,
        want: Option<Want<'_>>,
    ) -> TExpr {
        let spans: Vec<Span> = (stmts.iter().map(|s| self.at(s)))
            .chain(tail.map(|e| self.at(e)))
            .collect();
        let span = match (spans.first(), spans.last()) {
            (Some(a), Some(b)) => Span::new(a.start, b.end),
            _ => Span::new(0, 0),
        };
        let entries: Vec<next::BlockEntry> =
            stmts.iter().cloned().map(next::BlockEntry::Stmt).collect();
        self.scoped_block(span, |cx, out| {
            let v = cx.entries(&entries, want, tail.is_none(), out);
            match tail {
                Some(e) => cx.tail_value(e, want, out),
                None => v,
            }
        })
    }
    /// A block's entries in order, the last expression its value when `valued`.
    pub(super) fn entries(
        &mut self,
        entries: &[next::BlockEntry],
        want: Option<Want<'_>>,
        valued: bool,
        out: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        self.declare_nested(entries);
        let stmts_after = |i: usize| -> Vec<next::Stmt> {
            (entries[i + 1..].iter())
                .filter_map(|e| match e {
                    next::BlockEntry::Stmt(s) => Some(s.clone()),
                    next::BlockEntry::Decl(_) => None,
                })
                .collect()
        };
        let mut placed = 0;
        for (i, e) in entries.iter().enumerate() {
            if i < placed {
                continue;
            }
            let s = match e {
                next::BlockEntry::Decl(next::Decl::Fn(f)) if is_memo(f) => {
                    self.memo_fn(f, &stmts_after(i), out);
                    continue;
                }
                next::BlockEntry::Decl(next::Decl::Fn(f)) => {
                    let name = f.name().map_or_else(String::new, |t| t.text().to_string());
                    self.nested_fn(f, Some(&name), out);
                    continue;
                }
                next::BlockEntry::Decl(d @ next::Decl::Domain(_)) => {
                    self.domain_stmt(d, out);
                    continue;
                }
                next::BlockEntry::Decl(d @ next::Decl::TypeAlias(a))
                    if a.ty().is_some_and(|t| decls::takes_values(&t)) =>
                {
                    self.domain_stmt(d, out);
                    continue;
                }
                next::BlockEntry::Decl(d) => {
                    self.local_decl(d, out);
                    continue;
                }
                next::BlockEntry::Stmt(s) => s,
            };
            // A bare `with` line sets a context for the rest of its block (R09.1.1).
            if let next::Stmt::With(w) = s {
                if w.body().is_none() && i > 0 {
                    let msg = Msg::verdict(
                        cpl_diag::codes::WITH_NOT_FIRST,
                        "a bare `with` line comes first in its block",
                    );
                    self.err(self.at(s), msg);
                    continue;
                }
            }
            // `let p = mut a[i]` names the cell: the statements through `p`'s last use run while
            // `a`'s `IndexedMut` lends it, `p` that cell (R05.3.4). A block value the lend would
            // hold is refused below with the bare `mut`.
            let unit = want.is_none_or(|w| self.shallow(w.ty) == Ty::Unit);
            let named = place_binding(s)
                .map(|n| (place_last(&n.0, &entries[i + 1..]), n))
                .filter(|(held, _)| unit || i + 1 + held < entries.len());
            if let Some((held, named)) = named {
                let (lent, later) = entries[i + 1..].split_at(held);
                self.place_block(s, lent, later, named, out);
                placed = i + 1 + held;
                continue;
            }
            if valued && i + 1 == entries.len() {
                // A last `if` with an `else` gives the block's value, wanted or still to be
                // joined, as `else:` then `if c: a else: b` does in a valued `if`.
                if let next::Stmt::If(x) = s {
                    let unit = want.is_some_and(|w| self.shallow(w.ty) == Ty::Unit);
                    if !unit && x.else_clause().is_some() {
                        let v = self.if_stmt(x, want);
                        return Some(want.map_or(v.clone(), |w| self.coerce(v, w.ty, w.why)));
                    }
                }
                if let Some(e) = (match s {
                    next::Stmt::Expr(x) => Some(x),
                    _ => None,
                })
                .and_then(next::ExprStmt::expr)
                {
                    return self.tail_value(&e, want, out);
                }
            }
            self.stmt(s, out);
        }
        None
    }
    /// A block's last expression: its value, against `want`. One that never gives a value is a
    /// statement, as `return` is.
    fn tail_value(
        &mut self,
        e: &next::Expr,
        want: Option<Want<'_>>,
        out: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        if e.leaves(&|n| self.traps(n)) {
            self.expr_stmt(e, out);
            return None;
        }
        // `a[i].push(x)` last in a block that gives no value writes the cell, as the same line
        // anywhere else in the block does.
        let unit = want.is_none_or(|w| self.shallow(w.ty) == Ty::Unit);
        if unit && self.cell_method(e, out) {
            return None;
        }
        let v = self.expr_for(e, want);
        Some(match want {
            Some(w) if self.shallow(w.ty) != Ty::Unit => self.coerce(v, w.ty, w.why),
            _ => v,
        })
    }
    /// A declaration written in a block that a block does not hold: what its name meant outside
    /// is shadowed, so its uses are the error, not another declaration's.
    fn local_decl(&mut self, d: &next::Decl, out: &mut Vec<TStmt>) {
        let span = self.at(d);
        let name = decl_name(d);
        // `type Z = Mod<7>` in a body names its type for the rest of the body.
        if let (next::Decl::TypeAlias(a), Some(n)) = (d, &name) {
            if let (Some(t), None) = (a.ty(), a.generics()) {
                let ty = self.body_ty(&t, out);
                let sym = self.b.env.syms.intern(self.syms, n);
                self.b.env.types.insert(sym, ty);
                return;
            }
        }
        let kind = super::kind_name(d);
        let said = self.fail(span, Unbuilt::Statement { kind });
        if let Some(n) = &name {
            self.refuse_name(n, said.clone());
            if !self.top_code() {
                self.bind(n, Ty::Error(said));
            }
        }
    }
    /// Why a `let ... else` over `t` is refused: an error `t` holds, or the refusal said here.
    fn let_else_refused(&mut self, t: &Ty, at: Span) -> Cause {
        let clash = self.clash_in(t);
        let ty = self.show(t);
        self.report(at, Unbuilt::LetElse { ty }, clash)
    }
    /// Top-level items, each from its own item, with what a `let p = mut a[i]` among them
    /// holds run inside its lend.
    pub(super) fn items_placed(&mut self, items: &[(ItemId, next::Item)], out: &mut Vec<TStmt>) {
        let mut k = 0;
        while let Some((off, s)) = items.get(k) {
            self.b.item = off.clone();
            out.push(TStmt::Item(off.clone()));
            k += 1;
            let Some(named) = s.stmt().as_ref().and_then(place_binding) else {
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
            self.place_rest(named, at, held_items(&items[k..k + held]), inside, out);
            k += held;
        }
    }
    /// A condition, in a scope of its own that holds the names its `let`s bind: the caller
    /// checks what the condition guards, then pops the scope.
    pub(super) fn cond(&mut self, c: &next::Condition) -> TExpr {
        self.cond_binding(c, true)
    }
    /// Condition `c` in a scope it opens: each `let` binds there, and so does each `is` when
    /// `header`; in a comprehension's filter an `is` is a value, its names only its own (decision 111).
    fn cond_binding(&mut self, c: &next::Condition, header: bool) -> TExpr {
        self.b.env.scopes.push(HashMap::new());
        let mut tests = Vec::new();
        for part in c.parts() {
            match part {
                next::CondPart::Let(l) => tests.push(match (l.pattern(), l.value()) {
                    (Some(pat), Some(value)) => Test::Match(pat, value, true),
                    _ => Test::Broken,
                }),
                next::CondPart::Expr(e) if header => tests_of(e, &mut tests),
                next::CondPart::Expr(e) => tests.push(Test::Bool(e)),
                next::CondPart::Bound(b) => tests.push(Test::Bound(b)),
            }
        }
        let span = self.at(c);
        self.cond_in(&tests, span)
    }
    /// An expression a condition tests: a `Bool`, never an integer or optional read as one (R02.11.1).
    pub(super) fn bool_cond(&mut self, e: &next::Expr) -> TExpr {
        if let Some(c) = self.question_in_cond(e) {
            return Self::error_said(self.at(e), c);
        }
        let v = self.expr(e, Some(&Ty::Bool));
        let t = self.shallow_ref(&v.ty);
        if matches!(t, Ty::Bool | Ty::Var(_) | Ty::Error(_))
            || self.coercion(t, &Ty::Bool).is_some()
        {
            return self.coerce(v, &Ty::Bool, Why::Checked);
        }
        let code = cpl_diag::codes::CONDITION_NOT_BOOL;
        let shown = self.show(t);
        self.err(
            v.span,
            Msg::verdict(code, format!("this condition is a `{shown}`, not a `Bool`")),
        );
        TExpr {
            kind: TK::Error,
            ty: Ty::Bool,
            span: v.span,
        }
    }
    /// `tests`, each tested once those before it hold.
    pub(super) fn cond_in(&mut self, tests: &[Test], span: Span) -> TExpr {
        let mk = |kind, span| TExpr {
            kind,
            ty: Ty::Bool,
            span,
        };
        let Some((test, more)) = tests.split_first() else {
            return mk(TK::Bool(true), span);
        };
        let t = match test {
            // `let p = e` or `e is p`: holds when `e` matches `p`, whose names then name its
            // parts; on an optional `e`, a `let` pattern of no optional matches the value it has
            // (R01.7.1).
            Test::Match(pat, value, unwrap) => return self.pattern_cond(pat, value, *unwrap, more),
            Test::Bool(e) => self.bool_cond(e),
            Test::Bound(b) => {
                let at = self.at(b);
                self.has_bound(b, at)
            }
            Test::Broken => return mk(TK::Error, span),
        };
        if more.is_empty() {
            return t;
        }
        let rest = self.cond_in(more, span);
        let span = t.span;
        mk(
            TK::If(
                Box::new(t),
                Box::new(rest),
                Box::new(mk(TK::Bool(false), span)),
            ),
            span,
        )
    }
    /// `value` against `pat` with `more` tested once it matches, the names `pat` binds in scope.
    /// With `unwrap`, as `let p = e` has it, a pattern of no optional matches an optional's value.
    fn pattern_cond(
        &mut self,
        pat: &next::Pattern,
        value: &next::Expr,
        unwrap: bool,
        more: &[Test],
    ) -> TExpr {
        let span = self.at(value);
        if let Some(t) = self.opt_mut_cond(unwrap, pat, value, more, span) {
            return t;
        }
        let mutable = self.opt_mut_param(value).is_some();
        let v = self.expr(value, None);
        let mk = |kind| TExpr {
            kind,
            ty: Ty::Bool,
            span,
        };
        let inner = (self.optional_of(&v.ty)).filter(|_| unwrap && !self.optional_pattern(pat));
        if unwrap && inner.is_none() && Self::name_pattern(pat) {
            let clash = self.clash_in(&v.ty);
            let ty = self.show(&v.ty);
            let cause = self.report(span, Unbuilt::IfLet { ty }, clash);
            // Its names are the error, so their uses say nothing more.
            self.bind_unknown(pat, false, &mut Vec::new(), &cause);
            return TExpr {
                kind: TK::Error,
                ty: Ty::Error(cause),
                span,
            };
        }
        let (hold, read) = self.held(v);
        let mut binds = pattern::Binds::default();
        let mutable = mutable && inner.is_some();
        let test = self.refute_in(pat, read, inner, mutable, &mut binds);
        let rest = self.cond_in(more, span);
        let then = mk(TK::Block(binds.lets, Some(Box::new(rest))));
        let body = match test {
            Some(t) => mk(TK::If(
                Box::new(t),
                Box::new(then),
                Box::new(mk(TK::Bool(false))),
            )),
            None => then,
        };
        mk(TK::Block(hold, Some(Box::new(body))))
    }
    /// `e is p` as a value, alone or in an `and` chain whose later operands see its names: whether
    /// each test holds (R01.7.1).
    pub(super) fn matched_value(&mut self, e: &next::Expr, span: Span) -> TExpr {
        let mut tests = Vec::new();
        tests_of(e.clone(), &mut tests);
        self.b.env.scopes.push(HashMap::new());
        let t = self.cond_in(&tests, span);
        let scope = self.b.env.scopes.pop().unwrap_or_default();
        let first = tests.iter().find_map(|t| match t {
            Test::Match(p, v, _) => Some((self.at(v), self.at(p))),
            _ => None,
        });
        if let (Some(names), Some((v, p))) = (&mut self.b.env.filter_is, first) {
            names.extend(scope.into_keys().map(|n| (n, v, p)));
        }
        t
    }
    /// A comprehension filter's `if cond:` around what `then` checks, its `let` names in scope.
    pub(super) fn if_then(
        &mut self,
        cond: &next::Condition,
        then: impl FnOnce(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let outer = self.b.env.filter_is.replace(Vec::new());
        let test = self.cond_binding(cond, false);
        let own = std::mem::replace(&mut self.b.env.filter_is, outer).unwrap_or_default();
        let mark = self.b.env.is_only.len();
        self.b.env.is_only.extend(own);
        let mut body = Vec::new();
        then(self, &mut body);
        self.b.env.is_only.truncate(mark);
        self.close_scope(at);
        let unit = |kind| TExpr {
            kind,
            ty: Ty::Unit,
            span: at,
        };
        let then = unit(TK::Block(body, None));
        let none = unit(TK::Block(Vec::new(), None));
        out.push(TStmt::Expr(unit(TK::If(
            Box::new(test),
            Box::new(then),
            Box::new(none),
        ))));
    }
    /// The body of a match arm, a lambda, a table or an `if` value's branch.
    pub(super) fn arm_body(&mut self, b: &next::ArmBody, want: Option<Want<'_>>) -> TExpr {
        match b {
            next::ArmBody::Block(b) => self.block(b, want),
            next::ArmBody::Expr(e) => self.expr_for(e, want),
            next::ArmBody::Stmt(s) => self.tail_block(std::slice::from_ref(s), None, want),
        }
    }
    /// `let p = v`: `v` bound to the names `p` gives (R01.6.3); `at` is the statement, which a
    /// pattern that may not match is refused at.
    pub(super) fn let_pattern(
        &mut self,
        p: &next::Pattern,
        mutable: bool,
        v: TExpr,
        out: &mut Vec<TStmt>,
    ) {
        let at = self.at(p);
        self.let_pattern_at(p, mutable, v, at, out)
    }
    pub(super) fn let_pattern_at(
        &mut self,
        p: &next::Pattern,
        mutable: bool,
        v: TExpr,
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let span = self.at(p);
        let refused = |cx: &mut Self| {
            let code = cpl_diag::codes::EXPECTED_PATTERN;
            let text = "this pattern may not match; give the `let` an `else` that leaves";
            cx.err(at, Msg::verdict(code, text));
        };
        match p {
            next::Pattern::Paren(q) => match q.pattern() {
                Some(q) => self.let_pattern_at(&q, mutable, v, at, out),
                None => out.push(TStmt::Expr(v)),
            },
            // `let _ = e` runs `e` for its effects and drops its value.
            next::Pattern::Wildcard(_) => out.push(TStmt::Expr(v)),
            next::Pattern::Path(q) => {
                if let Some(n) = super::pattern::bind_name(q) {
                    // `var x` in a pattern binds a name that may change.
                    let ty = v.ty.clone();
                    self.let_bind_named(&n, mutable || q.is_var(), ty, v, span, out);
                    return;
                }
                let segs: Vec<_> = q.segments().collect();
                match (&segs[..], q.args()) {
                    ([n], None) if !super::expr::none_word(n) => {
                        self.value_case(n, mutable, &v, span)
                    }
                    _ => refused(self),
                }
            }
            next::Pattern::Literal(_) | next::Pattern::Or(_) => refused(self),
            // A record pattern without `..` names every field (R02.5.5).
            next::Pattern::Record(r) => {
                let parts = r.fields().map(|f| (f.name(), f.pattern())).collect();
                self.let_parts(p, parts, mutable, v, at, out)
            }
            next::Pattern::Tuple(t) => {
                let parts = t.patterns().map(|q| (None, Some(q))).collect();
                self.let_parts(p, parts, mutable, v, at, out)
            }
        }
    }
    /// `let (a, b) = v` or `let {x, y: q} = v`: `v` held once, then each part bound to its
    /// field. A tuple pattern reads a record's fields in order (R02.5.5): `let (tree, used) =
    /// kruskal(..)` of `-> (tree: Rooted<V, _, _>, used: [E]Bool)`.
    fn let_parts(
        &mut self,
        p: &next::Pattern,
        parts: Vec<(Option<SyntaxToken>, Option<next::Pattern>)>,
        mutable: bool,
        v: TExpr,
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let exact = matches!(p, next::Pattern::Record(r) if !r.has_rest());
        let span = self.at(p);
        let held = format!("$parts{}", span.start);
        let whole = self.temp(&held, v.ty.clone());
        let read = TExpr {
            kind: TK::Var(whole),
            ty: v.ty.clone(),
            span,
        };
        let callee = match &v.kind {
            TK::Call { f, .. } => Some((f.decl, v.span.end)),
            _ => None,
        };
        out.push(TStmt::Let(whole, v));
        let read = self.opened_as(p, read);
        let Some((s, tys)) = self.field_tys(&read.ty) else {
            let said = self.cannot_open(p, parts.len(), callee, &read.ty, span);
            return self.bind_unknown(p, mutable, out, &said);
        };
        let names = self.field_names(s);
        let record = self.items.s(s).record;
        // A tuple pattern opens a tuple, a record or a struct it can read, unless the callee's
        // `@on_destructure` says its result is one value (R02.5.5).
        let refused = callee.is_some_and(|(f, _)| self.items.f(f).on_destructure.is_some());
        let readable = !refused && self.tuple_opens(s) && names.len() == parts.len();
        if matches!(p, next::Pattern::Tuple(_)) && !(record || readable) {
            let said = self.cannot_open(p, parts.len(), callee, &read.ty, span);
            return self.bind_unknown(p, mutable, out, &said);
        }
        if exact && record && names.len() != parts.len() {
            let (n, have) = (parts.len(), names.len());
            let code = cpl_diag::codes::TYPE_MISMATCH;
            let text =
                format!("this names {n} of the record's {have} fields; write `..` for the rest");
            self.err(span, Msg::verdict(code, text));
        }
        for (k, (label, q)) in parts.into_iter().enumerate() {
            let i = match &label {
                Some(l) => match names.iter().position(|n| n == l.text()) {
                    Some(i) => i,
                    None => {
                        let t = self.show(&read.ty);
                        let code = cpl_diag::codes::TYPE_MISMATCH;
                        let text = format!("`{t}` has no field `{}`", l.text());
                        let said = self.fail(l.span(), Msg::verdict(code, text));
                        if let Some(q) = &q {
                            self.bind_unknown(q, mutable, out, &said);
                        }
                        continue;
                    }
                },
                None => k,
            };
            let Some(t) = tys.get(i).cloned() else {
                let code = cpl_diag::codes::TYPE_MISMATCH;
                let text = format!(
                    "this pattern has {} parts, more than the value's {}",
                    k + 1,
                    tys.len()
                );
                self.err(span, Msg::verdict(code, text));
                break;
            };
            let part_at = q.as_ref().map_or(span, |q| self.at(q));
            let part = TExpr {
                kind: TK::Field(Box::new(read.clone()), i),
                ty: t,
                span: part_at,
            };
            let bound = match &q {
                Some(next::Pattern::Path(x)) => super::pattern::bind_name(x),
                Some(_) => None,
                None => label.clone(),
            };
            match (&q, &label) {
                (Some(q), _) => self.let_pattern_at(q, mutable, part, at, out),
                (None, Some(l)) => {
                    let ty = part.ty.clone();
                    self.let_bind_named(l, mutable, ty, part, l.span(), out);
                }
                (None, None) => {
                    let text = "a record pattern's field has neither a pattern nor a name";
                    self.err(part_at, Msg::internal(text));
                }
            }
            // `tree.Pre` is the domain the whole value owns as its `tree.Pre`.
            if let (Some(n), Some(field)) = (bound, names.get(i)) {
                let field = self.b.env.syms.intern(self.syms, field);
                let part = self.b.env.syms.intern(self.syms, n.text());
                let held = self.b.env.syms.intern(self.syms, &held);
                self.hand_down(held, field, part);
            }
        }
    }
    /// `name`, bound to `v` of type `ty` (what is declared is the binding's type even when
    /// the value is not one), with what a `let` knows of its value.
    pub(super) fn let_bind(
        &mut self,
        name: &str,
        mutable: bool,
        ty: Ty,
        v: TExpr,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> VarRef {
        self.memory_peak(name, &v.ty, span);
        let var = self.bind(name, ty);
        self.bound_lambda(var, &v);
        if !mutable && self.is_none_value(&v) {
            self.sticky.none_lets.insert(var);
        }
        if let (false, Some(r)) = (
            mutable,
            super::unify::known_range(&self.b.env.let_ranges, &|v| self.var_ty(v), &v),
        ) {
            self.b.env.let_ranges.insert(var, r);
            self.keep_top_let(var, r);
        }
        let let_at = (!mutable).then(|| self.let_keyword(span)).flatten();
        if let Some(row) = self.row_mut(var) {
            (row.mutable, row.fixed, row.let_at) = (mutable, !mutable, let_at);
        }
        let fresh = self.fresh_args(&v.ty);
        out.push(TStmt::Let(var, v));
        self.own_fresh(name, var, fresh, span, out);
        var
    }
    /// `let name = value`, as an item of the program writes it.
    pub(super) fn let_name(
        &mut self,
        name: &str,
        value: &next::Expr,
        span: Span,
        out: &mut Vec<TStmt>,
    ) -> VarRef {
        let v = self.expr(value, None);
        let ty = v.ty.clone();
        let var = self.let_bind(name, false, ty, v, span, out);
        if let Some(keys) = super::index::literal_cut(value) {
            self.b.env.held.view_keys.insert(var, keys);
        }
        var
    }
    /// `var p = mut x`: a `mut` lend is bound only by `let`, since `=` on it writes the place
    /// (R05.3.7).
    fn var_binds_mut_lend(&mut self, l: &next::LetStmt, at: Span) -> Option<Cause> {
        let bad = l.is_var() && matches!(l.value(), Some(next::Expr::Mut(_)));
        if bad {
            let m = "a `mut` lend is bound only by `let`, since `=` on it writes the place";
            let code = cpl_diag::codes::MUT_OF_IMMUTABLE;
            return Some(self.fail(at, Msg::verdict(code, m.to_string())));
        }
        None
    }
    /// `let p: T = v`, `var p = v`, `let p = v else: leave` and `var a: T` (R01.6).
    fn let_stmt(&mut self, l: &next::LetStmt, out: &mut Vec<TStmt>) {
        let at = self.at(l);
        let mutable = l.is_var();
        let pats: Vec<next::Pattern> = l.patterns().collect();
        if pats.is_empty() {
            return self.err(at, Unbuilt::LetPattern);
        }
        // `let n, m: T = read()`: each name gets the type and its own run of the value, left
        // to right (R01.6.1); the first run's names stand for the type and value written once.
        for (i, pat) in pats.iter().enumerate() {
            let ((), run) = self.trial(|cx| cx.let_one(l, pat, mutable, at, out));
            let ((lo, hi), item) = (Self::ids(pat), self.b.item.clone());
            let own = |at: &cpl_base::ids::NodeRef| at.item == item && (lo..=hi).contains(&at.node);
            self.commit_where(run, |at| i == 0 || own(at));
        }
    }
    /// One name or pattern of `let_stmt`'s, bound to its own run of the value.
    fn let_one(
        &mut self,
        l: &next::LetStmt,
        pat: &next::Pattern,
        mutable: bool,
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        if let Some(said) = self.var_binds_mut_lend(l, at) {
            return self.bind_unknown(pat, mutable, out, &said);
        }
        let Some(init) = l.value() else {
            // `var a: T` with no value: the parser has said so, and `a` is still declared, so
            // what names it below is checked as if the value were there.
            let unread = Cause::Parse(self.b.item.at(at));
            let t = (l.ty()).map_or(Ty::Error(unread.clone()), |t| self.body_ty(&t, out));
            match pat {
                next::Pattern::Path(p) => match super::pattern::bind_name(p) {
                    Some(n) => {
                        self.bind_named(&n, t);
                    }
                    None => self.bind_unknown(pat, mutable, out, &unread),
                },
                _ => self.bind_unknown(pat, mutable, out, &unread),
            }
            return;
        };
        if let Some(e) = l.else_clause() {
            return self.let_else(l, pat, &init, &e, at, out);
        }
        let name = match pat {
            next::Pattern::Path(p) => super::pattern::bind_name(p),
            _ => None,
        };
        if let next::Pattern::Tuple(t) = pat {
            if self.let_read_parts(t.patterns().collect(), l, &init, (mutable, at), out) {
                return;
            }
        }
        let (declared, spelled) = l.ty().map(|t| self.spelled_ty(&t, out)).unzip();
        let spelled = spelled.flatten();
        if let Some(c) = self.reads_two_ways(&init, l.ty().as_ref(), declared.as_ref()) {
            let v = Self::error_said(at, c);
            return self.let_pattern_at(pat, mutable, v, at, out);
        }
        let wanted =
            (declared.as_ref().zip(l.ty())).map(|(d, t)| Want::new(d, Why::Written(self.at(&t))));
        let v = self.let_value(&init, wanted, mutable, name.as_ref().map(|n| n.text()), at);
        let v = self.spelled_let(v, spelled.as_ref(), &init);
        match (name, pat) {
            (Some(n), next::Pattern::Path(p)) => {
                let v = self.held_as(v, (mutable || p.is_var()) && declared.is_none());
                let ty = declared.unwrap_or_else(|| v.ty.clone());
                let var = self.let_bind_named(&n, mutable || p.is_var(), ty, v, at, out);
                if let Some(keys) = super::index::literal_cut(&init) {
                    self.b.env.held.view_keys.insert(var, keys);
                }
                (self.b.env.held.spelled).extend(spelled.map(|s| ((self.b.decl, var), s)));
            }
            _ => self.let_pattern_at(pat, mutable, v, at, out),
        }
    }
    /// A `let`'s value: checked against what is declared, a declared array of a literal its
    /// fill, and a `var` holding a function given a set so it can be reassigned.
    fn let_value(
        &mut self,
        init: &next::Expr,
        want: Option<Want<'_>>,
        mutable: bool,
        name: Option<&str>,
        span: Span,
    ) -> TExpr {
        // A literal, tuple or record is never an array, so where one is declared it is the
        // fill: its cell's type, as a range of cuts filling `[V]Range<V>` is a piece (R04.4.4).
        let literal = match super::index::unparen(init.clone()) {
            next::Expr::Literal(_)
            | next::Expr::Range(_)
            | next::Expr::Tuple(_)
            | next::Expr::Record(_) => true,
            next::Expr::Name(n) => n.ident().is_some_and(|t| super::expr::none_word(&t)),
            _ => false,
        };
        let declared = want.map(|w| w.ty);
        let mut cell = None;
        while let (Some(Ty::Struct(d, ts, _)), Some(arr)) =
            (cell.as_ref().or(declared), self.array_id())
        {
            if !literal || *d != arr {
                break;
            }
            cell = Some(ts[1].clone());
        }
        if let (false, Some(n), next::Expr::Lambda(_)) = (mutable, name, init) {
            self.b.nest.recur = Some(n.to_string());
        }
        let cell = (cell.as_ref().zip(want)).map(|(c, w)| Want::new(c, w.why));
        let v = self.expr_for(init, cell.or(want));
        self.mark_owned(&v, declared);
        self.b.nest.recur = None;
        // `var a: [V]Int = 0` fills every slot: it is `Array.filled(0)`.
        let fill = match (want, self.array_id()) {
            (
                Some(
                    w @ Want {
                        ty: Ty::Struct(d, ts, _),
                        ..
                    },
                ),
                Some(arr),
            ) if *d == arr
                && (!matches!(self.shallow_ref(&v.ty), Ty::Struct(..))
                    || !self.fit(&v.ty, &ts[1]).is_err_and(|c| c.is_shape())) =>
            {
                Some(w)
            }
            _ => None,
        };
        let v = match fill {
            Some(w) => {
                self.took(super::coerce::Row::Fill, &v.ty, w.ty);
                self.fill(v, w.ty.clone(), span, w.why)
            }
            None => v,
        };
        match want {
            Some(w) => self.coerce(v, w.ty, w.why),
            // A `var` holding a function can be reassigned, so it gets a set; a `let` keeps the
            // closure's own type.
            None if mutable => match self.shallow(&v.ty) {
                Ty::Clo(c) => {
                    let (ps, r) = self.clo_sig(&c);
                    let slot = Ty::Fn(ps, Box::new(r), self.new_set());
                    self.coerce(v, &slot, Why::Checked)
                }
                Ty::Fn(ps, r, set) if !matches!(self.shallow_set(&set), SetTy::Var(_)) => {
                    let slot = Ty::Fn(ps, r, self.new_set());
                    self.coerce(v, &slot, Why::Checked)
                }
                _ => v,
            },
            None => v,
        }
    }
    /// `let p = x else: leave`: the block runs when `x` does not match `p`, whose names are
    /// bound after it (R01.6.2).
    fn let_else(
        &mut self,
        l: &next::LetStmt,
        pat: &next::Pattern,
        init: &next::Expr,
        e: &next::ElseClause,
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let (mutable, ty) = (l.is_var(), l.ty());
        let ty = ty.as_ref();
        let body = e.body();
        if !body.as_ref().is_some_and(|b| b.leaves(&|n| self.traps(n))) {
            let code = cpl_diag::codes::ELSE_FALLS_THROUGH;
            let text = "this `else` block can reach its end; end it with `return`, `break`, `continue` or a trap";
            self.err(at, Msg::verdict(code, text));
        }
        let otherwise = |cx: &mut Self| match &body {
            Some(b) => cx.arm_body(b, None),
            None => TExpr {
                kind: TK::Block(Vec::new(), None),
                ty: Ty::Unit,
                span: at,
            },
        };
        let unit = TExpr {
            kind: TK::Unit,
            ty: Ty::Unit,
            span: at,
        };
        let declared = ty.map(|t| (self.body_ty(t, out), Why::Written(self.at(t))));
        let name = match pat {
            next::Pattern::Path(p) => super::pattern::bind_name(p).map(|n| (n, p.is_var())),
            _ => None,
        };
        let Some((name, var)) = name else {
            let v = self.expr_for(init, declared.as_ref().map(|(t, why)| Want::new(t, *why)));
            let v = match &declared {
                Some((t, why)) => self.coerce(v, t, *why),
                None => v,
            };
            let (hold, read) = self.held(v);
            out.extend(hold);
            let none = otherwise(self);
            let mut binds = pattern::Binds::default();
            // `let (a, b) = o else:` unwraps `o` as `let x = o else:` does (R02.4.2).
            let inner = self
                .optional_of(&read.ty)
                .filter(|_| !self.optional_pattern(pat));
            let test = self.refute_in(pat, read, inner, mutable, &mut binds);
            if let Some(test) = test {
                out.push(TStmt::Expr(TExpr {
                    kind: TK::If(Box::new(test), Box::new(unit), Box::new(none)),
                    ty: Ty::Unit,
                    span: at,
                }));
            }
            return out.extend(binds.lets);
        };
        let mutable = mutable || var;
        let want = declared.map(|(t, why)| (self.optional_ty(t, at), why));
        let v = self.expr(init, want.as_ref().map(|(w, _)| w));
        let v = match &want {
            Some((w, why)) => self.coerce(v, w, *why),
            None => v,
        };
        let Some(inner) = self.optional_of(&v.ty) else {
            let cause = self.let_else_refused(&v.ty, self.at(init));
            // Its name is the error, so its uses say nothing more.
            otherwise(self);
            self.bind_named(&name, Ty::Error(cause));
            return;
        };
        let (hold, flag, val) = self.opened(v, inner.clone());
        out.extend(hold);
        let none = otherwise(self);
        out.push(TStmt::Expr(TExpr {
            kind: TK::If(Box::new(flag), Box::new(unit), Box::new(none)),
            ty: Ty::Unit,
            span: at,
        }));
        let var = self.bind_named(&name, inner);
        if let Some(row) = self.row_mut(var) {
            (row.mutable, row.fixed) = (mutable, !mutable);
        }
        out.push(TStmt::Let(var, val));
    }
    /// A `const` of the program: a `let` its value fixes (R01.6.1); `known` the value it has
    /// when it runs above the program, written in as its literal.
    pub(super) fn const_stmt(
        &mut self,
        c: &next::ConstDecl,
        known: Option<Scalar>,
        out: &mut Vec<TStmt>,
    ) {
        let span = self.at(c);
        let (Some(name), Some(value)) = (c.name(), c.value()) else {
            return;
        };
        let declared = c
            .ty()
            .map(|t| (self.body_ty(&t, out), Why::Written(self.at(&t))));
        let v = match known {
            Some(Scalar::Int(k)) => TExpr {
                kind: TK::Int(k),
                ty: Ty::Int,
                span: self.at(&value),
            },
            _ => self.expr_for(&value, declared.as_ref().map(|(t, why)| Want::new(t, *why))),
        };
        let v = match &declared {
            Some((t, why)) => self.coerce(v, t, *why),
            None => v,
        };
        let ty = declared.map_or_else(|| v.ty.clone(), |(t, _)| t);
        let var = self.let_bind_named(&name, false, ty, v, span, out);
        if let Some(keys) = super::index::literal_cut(&value) {
            self.b.env.held.view_keys.insert(var, keys);
        }
    }
    /// An expression run for its effects.
    pub(super) fn expr_stmt(&mut self, e: &next::Expr, out: &mut Vec<TStmt>) {
        if self.dropped_question(e) || self.cell_method(e, out) {
            return;
        }
        // A statement's value is dropped: a statement `match`'s arms need not agree (R01.6.5), and
        // a statement's `recv.` wants `()`, as dropping another result is a lint (R06.4.8).
        let bare = super::index::unparen(e.clone());
        let unit = matches!(&bare, next::Expr::Match(_))
            || matches!(&bare, next::Expr::Field(f) if f.name().is_none());
        let v = self.expr(e, unit.then_some(&Ty::Unit));
        out.push(TStmt::Expr(v));
    }
    /// `lend place`: a lender's one lend of its place (R05.6); in a read lend, the place's
    /// value is returned (R05.6.3).
    pub(super) fn lend_stmt(&mut self, place: &next::Expr, span: Span, out: &mut Vec<TStmt>) {
        match self.b.env.region.clone() {
            // Every path through a lender reaches one `lend`; inside a loop it could run twice.
            Some((true, _)) if self.b.env.loops > 0 => {
                let code = cpl_diag::codes::BAD_PROJECTION;
                let text = "`lend` inside a loop: a lender lends one place once";
                self.err(span, Msg::verdict(code, text))
            }
            Some((true, t)) => {
                // `lend mut s[k]` of a cell that is no slot lends on the cell `s`'s `IndexMut`
                // lends (R12.4.6), and `lend mut s[k].f!` a step of that cell (R02.4.10).
                let lent = match super::index::unparen(place.clone()) {
                    next::Expr::Index(ix) => Some((ix, 0)),
                    p => super::cell::cell_path(&p),
                };
                if let Some((ix, n)) = lent {
                    let probe = self.probe(|cx| cx.expr_as_typed(place, None));
                    let steps = match n {
                        0 => (!matches!(probe.kind, TK::Slot(..))).then(Vec::new),
                        n => super::cell::lent_fields(&probe, n),
                    };
                    if let Some(steps) = steps {
                        let Ok((root, keys)) = self.hoist_indices(&ix, out) else {
                            return;
                        };
                        let inner = move |cx: &mut Self, cell: TExpr, out: &mut Vec<TStmt>| {
                            let p = super::cell::on_fields(cell, &steps);
                            cx.lend_out(p, &t, span, out)
                        };
                        return self.through_cell(root, keys, span, out, Box::new(inner));
                    }
                }
                let p = self.place(place);
                self.lend_out(p, &t, span, out);
            }
            None if (self.b.decl).is_some_and(|f| self.items.f(f).lends.is_some()) => {
                let super::Ret(ret, why) = self.b.env.ret.clone();
                let v = self.expr_to(place, &ret, why);
                out.push(TStmt::Return(Some(v)));
            }
            _ => {
                let code = cpl_diag::codes::BAD_PROJECTION;
                self.err(span, Msg::verdict(code, "`lend` outside a fn that `lends`"))
            }
        }
    }
    pub(super) fn stmt(&mut self, s: &next::Stmt, out: &mut Vec<TStmt>) {
        let (mark, at) = (self.b.close.list_doms.len(), out.len());
        let rhs = match s {
            next::Stmt::Let(l) if l.else_clause().is_none() => l.value(),
            next::Stmt::Assign(a) => a.value(),
            next::Stmt::Return(r) => r.value(),
            _ => None,
        };
        let extent = rhs.and_then(|e| {
            e.bare_try()
                .map(|_| self.at(&super::index::unparen(e.clone())))
        });
        let mode = Mode {
            rhs_extent: extent,
            ..self.b.mode
        };
        self.with_mode(mode, |cx| cx.stmt_kind(s, out));
        let pre = self.settle_list_doms(mark);
        self.b.close.recv_doms = None;
        out.splice(at..at, pre);
    }
    fn stmt_kind(&mut self, s: &next::Stmt, out: &mut Vec<TStmt>) {
        let span = self.at(s);
        let refused = |cx: &mut Self| {
            let kind = crate::kind_name(s);
            cx.err(span, Unbuilt::Statement { kind })
        };
        match s {
            next::Stmt::Let(l) => self.let_stmt(l, out),
            next::Stmt::Expr(e) => {
                if let Some(e) = e.expr() {
                    self.expr_stmt(&e, out)
                }
            }
            next::Stmt::Assign(a) => self.assign(a, out),
            next::Stmt::For(_) | next::Stmt::While(_) if self.b.env.framed != Some(span.start) => {
                self.framed_loop(s, out)
            }
            next::Stmt::While(w) => {
                let (Some(c), Some(body)) = (w.cond(), w.body()) else {
                    return;
                };
                let c = self.cond(&c);
                self.b.env.loops += 1;
                let b = self.block(&body, Some(Want::UNIT));
                self.b.env.loops -= 1;
                self.close_scope(Span::new(c.span.start, b.span.end));
                out.push(TStmt::While(c, b));
            }
            next::Stmt::For(f) => {
                let clauses: Vec<next::ForClause> = f.clauses().collect();
                let (false, Some(body)) = (clauses.is_empty(), f.body()) else {
                    return self.err(span, Unbuilt::ForForm);
                };
                self.for_clauses(&clauses, &body, span, out);
            }
            next::Stmt::Repeat(r) => {
                let (Some(count), Some(body)) = (r.count(), r.body()) else {
                    return;
                };
                let lo = TExpr {
                    kind: TK::Int(0),
                    ty: Ty::Int,
                    span,
                };
                let hi = self.expr_to(&count, &Ty::Int, Why::Repeat);
                self.b.env.loops += 1;
                self.b.env.scopes.push(HashMap::new());
                let var = self.temp("$each", Ty::Int);
                let b = self.block(&body, None);
                self.b.env.scopes.pop();
                self.b.env.loops -= 1;
                out.push(TStmt::For(var, lo, hi, Box::new(b), false));
            }
            next::Stmt::Return(r) => self.return_stmt(r, out),
            next::Stmt::Break(b) => {
                if b.label().is_none() && self.exits_a_walk(span) {
                    return;
                }
                let label = b.label().map(|l| l.text().to_string());
                self.break_to(label.as_deref(), span, out)
            }
            next::Stmt::Continue(c) if c.label().is_none() => self.continue_here(span, out),
            next::Stmt::Yield(y) => {
                let Some(v) = y.value() else {
                    return;
                };
                if y.is_from() {
                    return self.yield_all(&v, span, out);
                }
                match self.b.env.region.clone() {
                    Some((false, t)) => {
                        let v = self.expr_to(&v, &t, Why::Yields(self.b.decl));
                        out.push(TStmt::Yield(v));
                    }
                    _ => {
                        let code = cpl_diag::codes::TYPE_MISMATCH;
                        self.err(
                            span,
                            Msg::verdict(code, "`yield` outside a fn that `yields`"),
                        )
                    }
                }
            }
            next::Stmt::Lend(l) => {
                if let Some(p) = l.place() {
                    self.lend_stmt(&p, span, out)
                }
            }
            next::Stmt::Assert(a) => {
                let Some(c) = a.cond() else {
                    return;
                };
                let c = self.bool_cond(&c);
                let text = a.message().map(|m| (assert::assert_text(&m), m));
                let built = match &text {
                    Some((None, m)) => self.failed_with(m, span).map(Box::new),
                    Some((Some(_), _)) | None => None,
                };
                let msg = (text.and_then(|(t, _)| t)).unwrap_or_else(|| "assertion failed".into());
                out.push(TStmt::Assert(c, msg, span, CheckKind::Assert, built));
            }
            // Only a block's last line gives its value (R01.6.5): a statement `if` drops its
            // arms' values, so they need not agree.
            next::Stmt::If(i) => {
                let e = self.if_stmt(i, Some(Want::UNIT));
                out.push(TStmt::Expr(e));
            }
            next::Stmt::With(w) => self.with_stmt(w, out),
            // `unchecked:` turns every check off in its block, in every build (R09.4.3).
            next::Stmt::Unchecked(u) => {
                if let Some(body) = u.body() {
                    let b = self.block_keeping(Keeps::NONE, &body, span);
                    out.push(TStmt::Expr(b));
                }
            }
            next::Stmt::Continue(_) | next::Stmt::Trusted(_) => refused(self),
        }
    }
    /// `body`'s statements and value, checked into `out` as one block.
    /// A loop's body gives no value, so its last line is a statement too.
    pub(super) fn block_into(&mut self, body: &next::Block, out: &mut Vec<TStmt>) {
        let b = self.block(body, Some(Want::UNIT));
        out.push(TStmt::Expr(b));
    }
    /// `with checks(..)`, `with ctx(f: v)` and several at once: a block's own, or a bare line
    /// the program's, for the rest of the file (R09.1.1).
    fn with_stmt(&mut self, w: &next::WithStmt, out: &mut Vec<TStmt>) {
        let span = self.at(w);
        let (mut kept, mut frames) = (None, Vec::new());
        for c in w.contexts() {
            let (head, args) = match &c {
                next::Expr::Call(call) => (
                    call.callee(),
                    call.args().map(|a| a.args().collect()).unwrap_or_default(),
                ),
                e => (Some(e.clone()), Vec::new()),
            };
            let name = head.as_ref().and_then(super::member::bare_name);
            let Some(name) = name else {
                return self.err(
                    span,
                    Unbuilt::Statement {
                        kind: crate::kind_name(w),
                    },
                );
            };
            if is_checks(&name) {
                match self.checks(&args, span, kept.unwrap_or(self.sticky.checks_kept)) {
                    Some(k) => kept = Some(k),
                    None => return,
                }
                continue;
            }
            match self.ctx_frames(&name, head.as_ref(), &args) {
                Some(fs) => frames.extend(fs),
                None => {
                    return self.err(
                        span,
                        Unbuilt::Statement {
                            kind: crate::kind_name(w),
                        },
                    )
                }
            }
        }
        let Some(body) = w.body() else {
            if let Some(k) = kept {
                self.sticky.checks_kept = k;
                out.push(TStmt::Checks(k));
            }
            return self.b.env.frames.extend(frames);
        };
        let n = self.b.env.frames.len();
        self.b.env.frames.extend(frames);
        let b = match kept {
            Some(k) => self.block_keeping(k, &body, span),
            None => self.block(&body, None),
        };
        self.b.env.frames.truncate(n);
        out.push(TStmt::Expr(b));
    }
    /// The checks kept under `with checks(...)` here (R09.4): each field keeps its check on or
    /// turns it off, from the checks kept around it.
    fn checks(&mut self, args: &[next::Arg], span: Span, from: Keeps) -> Option<Keeps> {
        let mut kept = from;
        for a in args {
            let on = match a
                .value()
                .as_ref()
                .and_then(super::member::bare_name)
                .as_deref()
            {
                Some("on") => true,
                Some("off") => false,
                _ => {
                    self.err(span, Unbuilt::ChecksValue);
                    return None;
                }
            };
            match a.label().and_then(|n| CheckName::named(n.text())) {
                Some(c) => kept = kept.with(c, on),
                None => {
                    self.err(span, Unbuilt::ChecksField);
                    return None;
                }
            }
        }
        Some(kept)
    }
    /// `body` checked and lowered with `kept` its checks: the block opens by saying so.
    fn block_keeping(&mut self, kept: Keeps, body: &next::Block, span: Span) -> TExpr {
        let outer = std::mem::replace(&mut self.sticky.checks_kept, kept);
        let b = self.block(body, None);
        self.sticky.checks_kept = outer;
        TExpr {
            kind: TK::Block(vec![TStmt::Checks(kept), TStmt::Expr(b)], None),
            ty: Ty::Unit,
            span,
        }
    }
    pub(super) fn body_ty(&mut self, t: &next::Type, out: &mut Vec<TStmt>) -> Ty {
        self.body_ty_open(t, &[], out, false)
    }
    /// `t` read with `holes` as type parameters past the fn's own, each then a fresh variable
    /// for the checker to infer.
    /// With `arg`, `t` is a written type argument, and a literal or a `const` is that value.
    pub(super) fn body_ty_open(
        &mut self,
        t: &next::Type,
        holes: &[String],
        out: &mut Vec<TStmt>,
        arg: bool,
    ) -> Ty {
        let span = self.at(t);
        let axes = self.name_ranges(t, out);
        let mut generics = self.b.generics.clone();
        for h in holes {
            let h = self.b.env.syms.intern(self.syms, h);
            generics.push(h);
        }
        let at = decls::BodyScope {
            tables: self.tables,
            names: self.names,
            syms: &self.b.env.syms.over(self.syms),
            m: self.b.module,
            generics: &generics,
            doms: self.b_doms(),
            scoped: &|n: &str| self.owned_named(n),
            item: self.b.item.clone(),
            seen: true,
        };
        let (ty, errs, seen) = decls::body_type(&at, &axes, t, arg);
        for (at, name) in seen {
            self.resolve(at, Resolution::written(name));
        }
        self.resolve_owned_paths(t);
        for e in errs {
            self.err(span, e);
        }
        super::unify::const_errors(self.values, &ty, &mut self.sink);
        let ty = self.fresh_sets(&ty);
        let ty = if holes.is_empty() {
            ty
        } else {
            let tys: Vec<Ty> = (0..self.b.generics.len())
                .map(Ty::Param)
                .chain(holes.iter().map(|_| self.new_ty(VarKind::Hole, span)))
                .collect();
            Subst {
                tys: &tys,
                sets: &[],
            }
            .ty(&ty)
        };
        let mut needs = Vec::new();
        super::oblige::struct_bounds(self.items, &ty, true, &mut needs);
        let at = self.b.item.at(span);
        (self.b.close.obligations).extend(
            needs
                .into_iter()
                .map(|(t, r)| (t, r, at.clone(), Origin::Bound)),
        );
        ty
    }
    /// The peak of an array the input alone can fill, at the input bounds (R03.1.9): E0904
    /// compares it with the judge's memory. Only one-domain arrays of fixed-width cells are
    /// measured; nothing else is claimed.
    fn memory_peak(&mut self, name: &str, t: &Ty, span: Span) {
        let Some(arr) = self.array_id() else {
            return;
        };
        let Ty::Struct(a, ts, _) = self.shallow(t) else {
            return;
        };
        let (Some(key), Some(elem)) = (ts.first().map(|d| self.shallow(d)), ts.get(1)) else {
            return;
        };
        let (lo, hi) = match key {
            Ty::Dom(i) => self.sticky.domains[&i].within,
            Ty::Range(lo, hi) => (Some(lo), Some(hi)),
            _ => return,
        };
        let width: u128 = match self.shallow_ref(elem) {
            Ty::I128 => 16,
            Ty::Int | Ty::U64 | Ty::Dom(_) => 8,
            Ty::Bool | Ty::Char => 1,
            _ => return,
        };
        let (Some(lo), Some(hi)) = (lo, hi) else {
            return;
        };
        let cells = u128::try_from(hi - lo + 1).unwrap_or(0);
        let at = self.b.item.at(span);
        if a == arr && !self.peaks.iter().any(|p| p.at == at) {
            let (name, bytes) = (name.to_string(), cells * width);
            self.peaks.push(Peak { at, name, bytes });
        }
    }
    /// Whether `v` is input: a value an `@input` fn gives, or a part of one (R10.2.2).
    pub(super) fn is_input(&self, v: &TExpr) -> bool {
        match &v.kind {
            TK::Call { f, .. } => self.rows.marked(f.decl, Decorator::Input),
            TK::Field(b, _) => matches!(&b.kind, TK::Var(t) if self.b.env.input_parts.contains(t)),
            _ => false,
        }
    }
    /// `v`, after a check that it is between the two ends, each inclusive.
    pub(super) fn checked_between(
        &mut self,
        v: TExpr,
        lo: Option<TExpr>,
        hi: Option<TExpr>,
        span: Span,
    ) -> TExpr {
        let kind = if self.is_input(&v) {
            CheckKind::ReadRange
        } else {
            CheckKind::RangeStore
        };
        self.checked_as(v, (lo, hi), span, kind)
    }
    /// `v`, trapping as `kind` unless it lies within `lo..=hi`.
    pub(super) fn checked_as(
        &mut self,
        v: TExpr,
        (lo, hi): (Option<TExpr>, Option<TExpr>),
        span: Span,
        kind: CheckKind,
    ) -> TExpr {
        self.b.env.scopes.push(HashMap::new());
        let tmp = self.temp("$ranged", Ty::Int);
        let var = TExpr {
            kind: TK::Var(tmp),
            ty: Ty::Int,
            span,
        };
        let mut stmts = vec![TStmt::Let(tmp, v)];
        for (bound, op) in [(lo, CmpOp::Ge), (hi, CmpOp::Le)] {
            if let Some(b) = bound {
                let c = TExpr {
                    kind: TK::Cmp(op, Box::new(var.clone()), Box::new(b)),
                    ty: Ty::Bool,
                    span,
                };
                stmts.push(TStmt::Assert(
                    c,
                    "value outside its range".to_string(),
                    span,
                    kind,
                    None,
                ));
            }
        }
        self.b.env.scopes.pop();
        TExpr {
            kind: TK::Block(stmts, Some(Box::new(var))),
            ty: Ty::Int,
            span,
        }
    }
    /// `i` as a position of the domain `dty`; a literal that is never one is E0306 (R04.4.25).
    pub(super) fn position(&mut self, dty: Ty, i: TExpr, kind: CheckKind) -> TExpr {
        let span = i.span;
        let within = match &dty {
            Ty::Dom(d) => Some((
                self.sticky.domains[&d].within,
                self.sticky.domains[&d].name.clone(),
            )),
            Ty::Range(lo, hi) => Some(((Some(*lo), Some(*hi)), self.show(&dty))),
            _ => None,
        };
        if let (Some(((least, most), name)), TK::Int(k)) = (within, &i.kind) {
            if least.is_some_and(|l| *k < l) || most.is_some_and(|m| *k > m) {
                self.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::RANGE_STORE_CONST,
                        format!("`{k}` is never a position of `{name}`"),
                    ),
                );
            }
        }
        TExpr {
            kind: TK::DomFrom(dty.clone(), Box::new(i), kind),
            ty: dty,
            span,
        }
    }
    /// The Int `i` as a cut of the domain `dty`, the count of positions before it; a literal
    /// that is never one is E0306 (R04.4.25).
    pub(super) fn cut_ordinal(&mut self, dty: Ty, i: TExpr) -> TExpr {
        let span = i.span;
        let within = match &dty {
            Ty::Dom(d) => Some((
                self.sticky.domains[&d].within,
                self.sticky.domains[&d].name.clone(),
            )),
            Ty::Range(lo, hi) => Some(((Some(*lo), Some(*hi)), self.show(&dty))),
            _ => None,
        };
        if let (Some(((least, most), name)), TK::Int(k)) = (within, &i.kind) {
            if least.is_some_and(|l| *k < l) || most.is_some_and(|m| *k > m.saturating_add(1)) {
                self.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::RANGE_STORE_CONST,
                        format!("`{k}` is never a cut of `{name}`"),
                    ),
                );
            }
        }
        TExpr {
            kind: TK::CutOrd(dty, Box::new(i)),
            ty: Ty::Int,
            span,
        }
    }
}

/// Whether an arm's body leaves (returns, breaks, continues or traps) rather than giving a value.
pub(super) fn arm_leaves(b: &next::ArmBody, todo: cpl_syntax::fall_through::Traps) -> bool {
    b.leaves(todo)
}

/// Whether `f` is a `@memo` fn: its table and clear are made around its body (R06.4.1).
pub(super) fn is_memo(f: &next::FnDecl) -> bool {
    (f.decorators()).any(|x| {
        x.name()
            .and_then(|n| cpl_syntax::grammar::Decorator::of(n.text()))
            == Some(cpl_syntax::grammar::Decorator::Memo)
    })
}

/// The name a declaration written in a block gives, when it gives one.
fn decl_name(d: &next::Decl) -> Option<String> {
    use next::Decl as D;
    let n = match d {
        D::Fn(x) => x.name(),
        D::Struct(x) => x.name(),
        D::Enum(x) => x.name(),
        D::Trait(x) => x.name(),
        D::TypeAlias(x) => x.name(),
        D::Domain(x) => x.name(),
        D::Const(x) => x.name(),
        D::Context(x) => x.name(),
        D::Mod(x) => x.name(),
        D::Impl(_) | D::Extern(_) | D::Use(_) => None,
    };
    n.map(|t| t.text().to_string())
}

/// One test of a condition: a pattern match, with `let`'s unwrapping of an optional or without,
/// a `Bool`, or a bound.
pub(super) enum Test {
    Match(next::Pattern, next::Expr, bool),
    Bool(next::Expr),
    Bound(next::BoundCond),
    Broken,
}
/// Whether `e` is an `is` test, or an `and` chain holding one, whose names the rest of the chain
/// and what the condition guards see.
pub(super) fn binds_names(e: &next::Expr) -> bool {
    match e {
        next::Expr::Is(_) => true,
        next::Expr::Bin(b) if b.op_kind() == Some(BinOp::And) => {
            b.lhs().is_some_and(|l| binds_names(&l)) || b.rhs().is_some_and(|r| binds_names(&r))
        }
        _ => false,
    }
}
/// The tests `e` makes, in order: one per operand of an `and` chain that binds names.
fn tests_of(e: next::Expr, out: &mut Vec<Test>) {
    if binds_names(&e) {
        match &e {
            next::Expr::Is(i) => {
                out.push(match (i.pattern(), i.value()) {
                    (Some(pat), Some(value)) => Test::Match(pat, value, false),
                    _ => Test::Broken,
                });
                return;
            }
            next::Expr::Bin(b) => {
                if let (Some(l), Some(r)) = (b.lhs(), b.rhs()) {
                    tests_of(l, out);
                    tests_of(r, out);
                    return;
                }
            }
            _ => {}
        }
    }
    out.push(Test::Bool(e));
}

/// Whether a context name is `checks`, the built-in context `with checks(..)` sets and
/// `uses checks` passes on (R09.1.3, R09.3).
pub(crate) fn is_checks(name: &str) -> bool {
    BuiltinContext::of(name) == Some(BuiltinContext::Checks)
}
