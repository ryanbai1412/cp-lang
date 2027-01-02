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
        want: Want,
        span: Span,
    ) -> TExpr {
        let from = TStmt::Item(item.clone());
        let v = self.in_decl(m, item, |cx| {
            let mut doms = cx.b.env.doms.clone();
            doms.extend(named.iter().cloned());
            let doms = std::mem::replace(&mut cx.b.env.doms, doms);
            let v = cx.expr_to(e, want.ty, want.why);
            cx.b.env.doms = doms;
            v
        });
        TExpr {
            ty: v.ty.clone(),
            kind: TK::Block(vec![from], Some(Box::new(v))),
            span,
        }
    }
    /// The parameter defaults of `id`, the fn checked now, each at its type as `assume` reads
    /// it, for their names.
    pub(super) fn defaults_names(&mut self, id: FnId, assume: &dyn Fn(&Ty) -> Ty) {
        let items = self.items;
        for (k, p) in items.f(id).params.iter().enumerate() {
            let e = (p.default.as_ref().filter(|_| self.recording()))
                .and_then(|e| self.bodies.node(e))
                .and_then(next::Expr::cast);
            if let Some(e) = e {
                self.default_names(&e, &assume(&p.ty), Why::Param(id, k));
            }
        }
    }
    /// Default `e` of a parameter of the fn checked now, at the parameter's type `ty`,
    /// checked once for its name facts: each call reads its own copy, which records none.
    pub(super) fn default_names(&mut self, e: &next::Expr, ty: &Ty, why: Why) {
        self.names_only(|cx| {
            let scopes = std::mem::replace(&mut cx.b.env.scopes, vec![Default::default()]);
            let self_local = cx.b.env.self_local.take();
            let made = cx.b.env.locals.len();
            cx.expr_to(e, ty, why);
            // Its locals keep their ids, which its facts name, but no tree reads them, and what
            // fails only generically said nothing: such a slot holds `()`, not an error.
            for k in made..cx.b.env.locals.len() {
                let t = cx.zonk(&cx.b.env.locals[k].ty);
                cx.b.env.locals[k].ty = if cx.mentions_error(&t) { Ty::Unit } else { t };
            }
            cx.b.env.scopes = scopes;
            cx.b.env.self_local = self_local;
        });
    }
    /// `f` run where `item` of module `m` is declared: none of the caller's names are seen, and
    /// it records nothing, as a per-call copy (editor/resolution.md §4). The caller's type
    /// parameters stay unnamed but still number a lambda's: `by: T -> K = x => x` read in a
    /// generic fn is an instance per the caller's type arguments.
    pub(super) fn in_decl<R>(
        &mut self,
        m: ModId,
        item: ItemId,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let blank = self.b.env.syms.intern(self.syms, "");
        let unnamed = vec![blank; self.b.generics.len()];
        let module = std::mem::replace(&mut self.b.module, m);
        let item = std::mem::replace(&mut self.b.item, item);
        let resolving = std::mem::replace(&mut self.b.recorded.on, false);
        let scopes = std::mem::replace(&mut self.b.env.scopes, vec![Default::default()]);
        let self_local = self.b.env.self_local.take();
        let generics = std::mem::replace(&mut self.b.generics, unnamed);
        let shown = self.b.shown.clone();
        self.b.shown.get_or_insert_with(|| generics.clone());
        let r = f(self);
        self.b.module = module;
        self.b.recorded.on = resolving;
        self.b.item = item;
        self.b.env.scopes = scopes;
        self.b.env.self_local = self_local;
        self.b.generics = generics;
        self.b.shown = shown;
        r
    }
    /// An omitted argument takes its default in the declaring module.
    pub(super) fn missing_arg(&mut self, f: &super::formal::Formal, span: Span) -> TArg {
        TArg::read(match f.default {
            Some((ref e, m, ref item, ref named, owner)) => {
                if let Some(s) = owner {
                    let targs: Vec<Ty> = named.iter().map(|n| n.1.clone()).collect();
                    self.settle_defaults(s, &targs);
                }
                self.b.close.default_int.push(f.ty.clone());
                let want = Want::new(&f.ty, f.why);
                self.default_arg((e, m, item.clone()), named, want, span)
            }
            None => self.unsaid_node(span),
        })
    }
}

impl Infer<'_> {
    pub(super) fn bind_params(&mut self, id: FnId, assume: &dyn Fn(&Ty) -> Ty) -> Vec<LocalId> {
        let f = self.items.f(id);
        let mut params = Vec::new();
        for (k, p) in f.params.iter().enumerate() {
            let mut ty = assume(&p.ty);
            if self.copies.passed.binary_search(&k).is_ok() {
                ty = self.optional_of(&ty).unwrap_or(ty);
            }
            let ty = self.fresh_sets(&ty);
            let l = self.add_local(&p.name, ty);
            // A `_` parameter: decls gives it no name. Only a `mut` or `var` parameter is a
            // place the body may write (R3, R05.4.3).
            self.b.env.locals[l].temp = p.name.is_empty();
            self.b.env.locals[l].fixed = !p.mutable && !p.owned;
            params.push(l);
        }
        params
    }
}
