//! The program's top-level items, and the library consts its code reads.

use super::*;
use cpl_ty::intr::Scalar;

impl Infer<'_> {
    /// A read of a library `const`, or of a struct's (`Dir4.up`).
    pub(super) fn const_read(&mut self, c: decls::ConstId, span: Span) -> TExpr {
        match self.library_const(c, span) {
            Ok((v, ty)) => TExpr {
                kind: TK::Var(v),
                ty,
                span,
            },
            Err(said) => Self::error_said(span, said),
        }
    }
    /// A library `const`'s global, checked once, when a read first reaches it: it is set at
    /// program start, above the program's code, after the consts its initializer reads (R01.6.1).
    /// `e`'s value at compile time, worked out by the driver (`Consts`): `None` when it reads
    /// something decided at run time or working it out failed, which is said; `Some(None)` for
    /// a value that is not a scalar.
    pub(super) fn const_value(&mut self, e: &next::Expr) -> Option<Option<Scalar>> {
        match self.values.value(self.b.item.at(e.syntax().span())) {
            Ok(v) => Some(v),
            Err(ConstError::Open | ConstError::Pending) => None,
            Err(ConstError::Failed(m)) => {
                self.sink.say_new(*m);
                None
            }
        }
    }
    /// Whether item `s` runs above the program, and the value it is known to have: a `const`
    /// with a scalar value (an `Int` is written in as its literal), or a domain whose ends have
    /// values.
    pub(super) fn hoisted(&mut self, s: &next::Item) -> Option<Option<Scalar>> {
        match s.decl()? {
            next::Decl::Const(c) => {
                let v = self.const_value(&c.value()?)??;
                Some(matches!(v, Scalar::Int(_)).then_some(v))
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
    pub(super) fn top_item(&mut self, s: &next::Item, known: Option<Scalar>, out: &mut Vec<TStmt>) {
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
    pub(super) fn library_const(
        &mut self,
        c: decls::ConstId,
        span: Span,
    ) -> Result<(VarRef, Ty), Cause> {
        if let Some((row, _)) = self.sticky.consts.get(&c.0) {
            return Ok((VarRef::Named(cpl_ty::ty::Named::Const(c.0)), row.ty.clone()));
        }
        let k = self.tables.konst(c);
        if self.const_busy.contains(&c) {
            let code = cpl_diag::codes::DEFINITION_CYCLE;
            let msg = Msg::verdict(
                code,
                format!("const `{}` is read by its own initializer", k.name),
            );
            return Err(self.fail(span, msg));
        }
        self.const_busy.insert(c);
        // Its own body, checked as top-level code of its module whatever body first read it:
        // no reader's variables, domains or scopes reach the const, nor the const's the reader.
        let mut own = Body::new(k.module);
        own.item = k.item.clone();
        own.konst = Some(c.0);
        own.env.scopes.push(HashMap::new());
        own.env.let_ranges = (self.b.env.let_ranges.iter())
            .filter(|(v, _)| matches!(v, VarRef::Global(_)))
            .map(|(v, r)| (*v, *r))
            .collect();
        let reader = std::mem::replace(&mut self.b, own);
        // Its lambdas, ranges and set calls are numbered from its own start, whoever read it.
        let made = std::mem::take(&mut self.sticky.made);
        let copy = std::mem::replace(&mut self.copies.copy, 0);
        let outer_said = self.sink.enter_body();
        let mut out = Vec::new();
        let want = (k.ty.as_ref()).map(|t| self.body_ty(t, &mut out));
        let mut e = self.expr(&k.init, want.as_ref());
        if let (Some(t), Some(w)) = (&want, k.ty.as_ref()) {
            e = self.coerce(e, t, Why::Written(self.at(w)));
        }
        self.close_body();
        self.zonk_expr(&mut e);
        for s in &mut out {
            self.zonk_stmt(s);
        }
        let mut locals = std::mem::take(&mut self.b.env.locals);
        for l in &mut locals {
            l.ty = self.zonk(&l.ty);
        }
        self.settle_records();
        self.rejected_defaults();
        for text in self.foreign_text(&format!("const `{}`", k.name)) {
            self.sink.say(Msg::internal(text));
        }
        // The editor's offers come after: their probes make variables past `close`.
        let resolved = self.resolved_since(0);
        let scopes = self.scoped_since(0);
        (self.sticky.made, self.copies.copy) = (made, copy);
        self.sink.leave_body(outer_said);
        let own = std::mem::replace(&mut self.b, reader);
        let tops = own.env.let_ranges.into_iter();
        (self.b.env.let_ranges).extend(tops.filter(|(v, _)| matches!(v, VarRef::Global(_))));
        let ty = e.ty.clone();
        let row = const_row(&k.name, &ty);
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
            resolved,
            scopes,
        };
        self.sticky.consts.insert(c.0, (row, init));
        self.const_busy.remove(&c);
        Ok((VarRef::Named(cpl_ty::ty::Named::Const(c.0)), ty))
    }
}

/// The row a library const's value takes, under its name.
fn const_row(name: &str, ty: &Ty) -> Local {
    Local {
        binds: None,
        name: name.into(),
        ty: ty.clone(),
        top: true,
        mutable: false,
        fixed: true,
        let_at: None,
        synthetic: false,
        temp: false,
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

/// The syntax of each of the program's top-level items `main`, in order.
pub(super) fn statements(
    bodies: &dyn views::Bodies,
    items: &[ItemId],
) -> Vec<(ItemId, next::Item)> {
    (items.iter())
        .filter_map(|id| Some((id.clone(), bodies.item(id)?)))
        .collect()
}

/// The name of the `const` item `item` is, when `e` is its value.
pub(super) fn const_name(item: &next::Item, e: &next::Expr) -> Option<String> {
    let Some(next::Decl::Const(c)) = item.decl() else {
        return None;
    };
    let value = c.value()?;
    (value.syntax().span() == e.syntax().span()).then_some(c.name()?.text().to_string())
}

/// Whether `e` holds a `yield` of its own.
pub(super) fn yields_in(e: &next::Expr) -> bool {
    (e.syntax().descendants()).any(|n| next::YieldStmt::cast(n).is_some())
}
