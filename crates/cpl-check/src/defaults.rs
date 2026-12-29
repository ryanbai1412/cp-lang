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
        // The caller's type parameters stay unnamed but still number a lambda's: `by: T -> K =
        // x => x` read in a generic fn is an instance per the caller's type arguments.
        let blank = self.b.env.syms.intern(self.syms, "");
        let unnamed = vec![blank; self.b.generics.len()];
        let module = std::mem::replace(&mut self.b.module, m);
        let from = TStmt::Item(item.clone());
        let item = std::mem::replace(&mut self.b.item, item);
        // A per-call copy of the default records nothing (editor/resolution.md §4).
        let resolving = std::mem::replace(&mut self.b.recorded.on, false);
        let scopes = std::mem::replace(&mut self.b.env.scopes, vec![Default::default()]);
        let self_local = self.b.env.self_local.take();
        let generics = std::mem::replace(&mut self.b.generics, unnamed);
        let shown = self
            .b
            .shown
            .replace(self.b.shown.clone().unwrap_or_else(|| generics.clone()));
        let mut doms = self.b.env.doms.clone();
        doms.extend(named.iter().cloned());
        let doms = std::mem::replace(&mut self.b.env.doms, doms);
        let v = self.expr_to(e, want.ty, want.why);
        self.b.module = module;
        self.b.recorded.on = resolving;
        self.b.item = item;
        self.b.env.scopes = scopes;
        self.b.env.self_local = self_local;
        self.b.generics = generics;
        self.b.shown = shown;
        self.b.env.doms = doms;
        TExpr {
            ty: v.ty.clone(),
            kind: TK::Block(vec![from], Some(Box::new(v))),
            span,
        }
    }
    /// The argument a call leaves out: its parameter's default, read where declared, after
    /// the parameter's reject (if any) is owed for the call at `span`.
    pub(super) fn missing_arg(&mut self, f: &super::formal::Formal, span: Span) -> TArg {
        if let Some(r) = &f.reject {
            let at = self.b.item.at(span);
            let r = super::formal::Rejected {
                when: r.when.clone(),
                code: r.code,
                text: r.text.clone(),
            };
            self.b.close.rejects.push((at, r));
        }
        TArg::Value(match f.default {
            Some((e, m, ref item, ref named, owner)) => {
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
