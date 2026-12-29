//! A parameter's default, read where its fn or struct is declared (R06.1.5).
use super::*;

impl Infer<'_> {
    /// A default is read where its fn or struct is declared: none of the caller's names are seen,
    /// and the declaration's type parameters name this call's types (`id: F = F.zero`). The
    /// call at `span` gets a block that names that item, so the default's spans are read in
    /// its text, not the caller's.
    pub(super) fn default_arg(
        &mut self,
        (e, m, item): (&next::Expr, ModId, ItemId),
        named: &[(Sym, Ty)],
        ty: &Ty,
        span: Span,
    ) -> TExpr {
        // The caller's type parameters stay unnamed but still number a lambda's: `by: T -> K =
        // x => x` read in a generic fn is an instance per the caller's type arguments.
        let blank = self.b.syms.intern(self.syms, "");
        let unnamed = vec![blank; self.b.generics.len()];
        let module = std::mem::replace(&mut self.b.module, m);
        let from = TStmt::Item(item.clone());
        let item = std::mem::replace(&mut self.b.item, item);
        // A per-call copy of the default records nothing (editor/resolution.md §4).
        let resolving = std::mem::replace(&mut self.b.recorded.on, false);
        let scopes = std::mem::replace(&mut self.b.scopes, vec![Default::default()]);
        let self_local = self.b.self_local.take();
        let generics = std::mem::replace(&mut self.b.generics, unnamed);
        let shown = self
            .b
            .shown
            .replace(self.b.shown.clone().unwrap_or_else(|| generics.clone()));
        let mut doms = self.b.doms.clone();
        doms.extend(named.iter().cloned());
        let doms = std::mem::replace(&mut self.b.doms, doms);
        let v = self.expr(e, Some(ty));
        let v = self.coerce(v, ty, Why::Unsaid);
        self.b.module = module;
        self.b.recorded.on = resolving;
        self.b.item = item;
        self.b.scopes = scopes;
        self.b.self_local = self_local;
        self.b.generics = generics;
        self.b.shown = shown;
        self.b.doms = doms;
        TExpr {
            ty: v.ty.clone(),
            kind: TK::Block(vec![from], Some(Box::new(v))),
            span,
        }
    }
}
