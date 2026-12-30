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
    /// The row of library const `c`, read at `span`: its own query's answer (`const_value`),
    /// never a check of it inside the reader's body. A const its own initializer reads is in
    /// that query's cycle (E0209).
    pub(super) fn library_const(
        &mut self,
        c: decls::ConstId,
        span: Span,
    ) -> Result<(VarRef, Ty), Cause> {
        let named = VarRef::Named(cpl_ty::ty::Named::Const(c.0));
        if let Some((row, _)) = self.sticky.consts.get(&c.0) {
            return Ok((named, row.ty.clone()));
        }
        let Some(a) = self.keyed.konst(c.0) else {
            let code = cpl_diag::codes::DEFINITION_CYCLE;
            let name = &self.tables.konst(c).name;
            let msg = Msg::verdict(
                code,
                format!("const `{name}` is read by its own initializer"),
            );
            return Err(self.fail(span, msg));
        };
        for m in &a.msgs {
            self.sink.say_kth(m.clone());
        }
        self.sticky.lambdas.extend(a.lambdas.clone());
        self.sticky
            .consts
            .insert(c.0, (a.row.clone(), a.typed.clone()));
        Ok((named, a.row.ty.clone()))
    }
    /// Library const `c`'s initializer, checked as top-level code of its module by this
    /// checker, which checks nothing else (`const_value`).
    pub(super) fn const_body(&mut self, c: decls::ConstId) {
        let k = self.tables.konst(c);
        self.b = Body::new(k.module);
        self.b.item = k.item.clone();
        self.b.konst = Some(c.0);
        self.b.env.scopes.push(HashMap::new());
        let mut out = Vec::new();
        let written = (k.ty.as_ref())
            .and_then(|t| self.bodies.node(t))
            .and_then(next::Type::cast);
        let Some(init) = self.bodies.node(&k.init).and_then(next::Expr::cast) else {
            self.sink.say(Msg::internal(format!(
                "const `{}` has no initializer to read",
                k.name
            )));
            return;
        };
        let want = (written.as_ref()).map(|t| self.body_ty(t, &mut out));
        let mut e = self.expr(&init, want.as_ref());
        if let (Some(t), Some(w)) = (&want, written.as_ref()) {
            e = self.coerce(e, t, Why::Written(self.at(w)));
        }
        self.close_body();
        self.zonk_expr(&mut e);
        for s in &mut out {
            self.zonk_stmt(s);
        }
        let mut locals = std::mem::take(&mut self.b.env.locals);
        for l in &mut locals {
            l.ty = self.zonk_out(&l.ty);
        }
        self.settle_records();
        self.rejected_defaults();
        for text in self.foreign_text(&format!("const `{}`", k.name)) {
            self.sink.say(Msg::internal(text));
        }
        // The editor's offers come after: their probes make variables past `close`.
        let resolved = self.resolved_since(0);
        let scopes = self.scoped_since(0);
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
