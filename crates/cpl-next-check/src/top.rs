//! The program's top-level items, and the library consts its code reads.

use super::*;

impl Cx<'_> {
    /// A read of a library `const`, or of a struct's (`Dir4.up`).
    pub(super) fn const_read(&mut self, c: decls::ConstId, span: Span) -> TExpr {
        match self.library_const(c, span) {
            Some((v, ty)) => TExpr {
                kind: TK::Var(v),
                ty,
                span,
            },
            None => Self::error_node(span),
        }
    }
    /// A library `const`'s global, checked once, when a read first reaches it: it is set at
    /// program start, above the program's code, after the consts its initializer reads (R01.6.1).
    /// `e`'s value at compile time, worked out by the driver (`Consts`): `None` when it reads
    /// something decided at run time or working it out failed, which is said; `Some(None)` for
    /// a value that is not a scalar.
    pub(super) fn const_value(&mut self, e: &next::Expr) -> Option<Option<ops::Scalar>> {
        match self.values.value(self.b.item.at(e.syntax().span())) {
            Ok(v) => Some(v),
            Err(ConstError::Open | ConstError::Pending) => None,
            Err(ConstError::Failed(m)) => {
                if !self.errors.iter().any(|x| x.at == m.at && x.code == m.code) {
                    self.errors.push(*m);
                }
                None
            }
        }
    }
    /// Whether item `s` runs above the program, and the value it is known to have: a `const`
    /// with a scalar value (an `Int` is written in as its literal), or a domain whose ends have
    /// values.
    pub(super) fn hoisted(&mut self, s: &next::Item) -> Option<Option<ops::Scalar>> {
        match s.decl()? {
            next::Decl::Const(c) => {
                let v = self.const_value(&c.value()?)??;
                Some(matches!(v, ops::Scalar::Int(_)).then_some(v))
            }
            next::Decl::Domain(dom) => {
                let ends: Vec<next::Expr> = match dom.size()? {
                    next::Expr::Range(r) if r.step().is_none() => vec![r.lo()?, r.hi()?],
                    next::Expr::List(l) => {
                        let xs: Vec<next::Expr> = l.elems().collect();
                        if xs.len() != 1 {
                            return None;
                        }
                        xs
                    }
                    _ => return None,
                };
                for e in &ends {
                    self.const_value(e)??;
                }
                Some(None)
            }
            _ => None,
        }
    }
    /// One item of the program's top level, `known` the value a hoisted `const` has.
    pub(super) fn top_item(
        &mut self,
        s: &next::Item,
        known: Option<ops::Scalar>,
        out: &mut Vec<TStmt>,
    ) {
        if let Some(st) = s.stmt() {
            return self.stmt(&st, out);
        }
        match s.decl() {
            Some(next::Decl::Const(c)) => self.const_stmt(&c, known, out),
            Some(d @ (next::Decl::Domain(_) | next::Decl::TypeAlias(_))) => {
                self.domain_stmt(&d, out)
            }
            // Decls lists a top-level fn here only when it is a `@memo` fn (R06.4.1).
            Some(next::Decl::Fn(fd)) if stmt::is_memo(&fd) => {
                let me = s.syntax().span();
                let file = s.syntax().parent();
                let later = file.iter().flat_map(|f| f.children().collect::<Vec<_>>());
                let later = later.filter(|n| n.span().start > me.start);
                let rest: Vec<next::Stmt> = (later.filter_map(next::Item::cast))
                    .filter_map(|i| i.stmt())
                    .collect();
                self.memo_fn(&fd, &rest, out)
            }
            _ => {}
        }
    }
    pub(super) fn library_const(&mut self, c: decls::ConstId, span: Span) -> Option<(VarRef, Ty)> {
        if let Some((row, _)) = self.consts.get(&c.0) {
            return Some((
                VarRef::Named(cpl_next_ir::whole::Named::Const(c.0)),
                row.ty.clone(),
            ));
        }
        let k = self.tables.konst(c);
        if self.const_busy.contains(&c) {
            let code = cpl_diag::codes::DEFINITION_CYCLE;
            let msg = Msg::verdict(
                code,
                format!("const `{}` is read by its own initializer", k.name),
            );
            self.err(span, msg);
            return None;
        }
        self.const_busy.insert(c);
        // Checked as top-level code of its module, whatever body first read it.
        let mut ranges = self.b.let_ranges.clone();
        (self.b.let_ranges).retain(|v, _| matches!(v, VarRef::Global(_)));
        let body = (
            self.b.decl.take(),
            std::mem::take(&mut self.b.generics),
            std::mem::take(&mut self.b.n_sets),
            std::mem::take(&mut self.b.locals),
            std::mem::replace(&mut self.b.scopes, vec![HashMap::new(), HashMap::new()]),
            self.b.self_local.take(),
            std::mem::replace(&mut self.b.ret, Ty::Unit),
            self.b.region.take(),
            (
                std::mem::take(&mut self.b.loops),
                std::mem::take(&mut self.b.in_for),
            ),
            (
                std::mem::take(&mut self.b.allow_region),
                self.b.recur.take(),
            ),
            (
                std::mem::take(&mut self.b.selves),
                std::mem::take(&mut self.b.group),
            ),
            (std::mem::take(&mut self.b.ahead), self.b.nested.take()),
            std::mem::take(&mut self.b.joining),
            std::mem::replace(&mut self.b.item, k.item.clone()),
            std::mem::replace(&mut self.b.module, k.module),
        );
        // Its own body: no reader's variables reach the const's type, nor its variables the reader.
        let was_const = self.b.konst.replace(c.0);
        // Its lambdas, ranges and set calls are numbered from its own start, whoever read it.
        let made = std::mem::take(&mut self.made);
        let copy = std::mem::replace(&mut self.copy, 0);
        let outer = self.b.open();
        let errs = self.errors.len();
        let mut out = Vec::new();
        let want = (k.ty.as_ref()).map(|t| self.body_ty(t, &mut out));
        let mut e = self.expr(&k.init, want.as_ref());
        if let Some(t) = &want {
            e = self.coerce(e, t);
        }
        let mut calls = self.top_calls(&out);
        calls.extend(self.body_calls(&e));
        self.close_body(calls);
        self.zonk_expr(&mut e);
        for s in &mut out {
            self.zonk_stmt(s);
        }
        let mut locals = std::mem::take(&mut self.b.locals);
        for l in &mut locals {
            l.ty = self.zonk(&l.ty);
        }
        self.settle_records();
        self.unfixed_targs(errs);
        self.rejected_defaults();
        for text in self.foreign_text(&format!("const `{}`", k.name)) {
            self.errors.push(Msg::internal(text));
        }
        self.b.reopen(outer);
        self.b.konst = was_const;
        (self.made, self.copy) = (made, copy);
        (
            self.b.decl,
            self.b.generics,
            self.b.n_sets,
            self.b.locals,
            self.b.scopes,
        ) = (body.0, body.1, body.2, body.3, body.4);
        (self.b.self_local, self.b.ret, self.b.region) = (body.5, body.6, body.7);
        (
            (self.b.loops, self.b.in_for),
            (self.b.allow_region, self.b.recur),
        ) = (body.8, body.9);
        ((self.b.selves, self.b.group), (self.b.ahead, self.b.nested)) = (body.10, body.11);
        (self.b.joining, self.b.item, self.b.module) = (body.12, body.13, body.14);
        let tops = std::mem::take(&mut self.b.let_ranges);
        ranges.extend(
            tops.into_iter()
                .filter(|(v, _)| matches!(v, VarRef::Global(_))),
        );
        self.b.let_ranges = ranges;
        self.name_types(&out);
        let ty = e.ty.clone();
        let row = Local {
            name: k.name.clone(),
            ty: ty.clone(),
            top: true,
            mutable: false,
            fixed: true,
            let_at: None,
            synthetic: false,
            temp: false,
        };
        let body = TExpr {
            span: e.span,
            ty: ty.clone(),
            kind: TK::Block(out, Some(Box::new(e))),
        };
        let init = TypedFn {
            self_local: None,
            params: Vec::new(),
            locals,
            body,
            ret: ty.clone(),
            region: None,
            requires: Vec::new(),
            calls: Vec::new(),
            ctx: Vec::new(),
        };
        self.consts.insert(c.0, (row, init));
        self.const_busy.remove(&c);
        Some((VarRef::Named(cpl_next_ir::whole::Named::Const(c.0)), ty))
    }
}

/// A context value written out, so two `with` lines that set the same value make one copy.
pub(super) fn konst(e: &next::Expr) -> String {
    let words: Vec<String> = (e.syntax().tokens())
        .filter(|t| !t.kind().is_trivia())
        .map(|t| t.text().to_string())
        .collect();
    words.join(" ")
}
