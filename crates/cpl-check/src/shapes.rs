//! `?mut` parameters (R05.4.5, decision 447): which copy of a fn a call makes, and `if let s =
//! seen` in a copy that is passed `seen`, where `s` names the caller's place.

use super::*;
use call::CallArg;
use stmt::Test;

impl Infer<'_> {
    /// The copy of `f` passed the `?mut` params `args` give.
    pub(super) fn shaped(&self, mut f: FnRef, args: &[CallArg]) -> FnRef {
        let fd = self.items.f(f.decl);
        if fd.shape.twins.is_empty() {
            return f;
        }
        let positional = args.iter().filter(|a| a.label.is_none()).count();
        let passed = |k: usize, p: &decls::Param| {
            k < positional
                || args
                    .iter()
                    .any(|a| a.label.as_deref() == Some(p.label.as_str()))
        };
        let opt = fd.params.iter().enumerate().filter(|(_, p)| p.opt_mut);
        let m = (opt.enumerate()).fold(0u32, |m, (b, (k, p))| m | (u32::from(passed(k, p)) << b));
        if let Some(&t) = m
            .checked_sub(1)
            .and_then(|i| fd.shape.twins.get(i as usize))
        {
            f.decl = t;
        }
        f
    }
    /// `value` names a `?mut` param of the fn being checked: its local, and whether this copy is
    /// passed it.
    pub(super) fn opt_mut_param(&self, value: &next::Expr) -> Option<(LocalId, bool)> {
        let next::Expr::Name(n) = value else {
            return None;
        };
        let name = n.ident()?.text().to_string();
        let p = (self.items.f(self.b.decl?).params.iter()).find(|p| p.opt_mut && p.name == name)?;
        let (VarRef::Local(l), _) = self.lookup(&name)? else {
            return None;
        };
        let first = self.b.env.locals.iter().position(|x| x.name == name);
        (first == Some(l)).then_some((l, p.mutable))
    }
    /// What a read of `name`, which code reads as `v`, names: an alias's own local, a handed-on
    /// name's binder's variable, else `v`.
    pub(super) fn read_fact(&self, name: &str, v: VarRef) -> VarRef {
        let own = (self.b.env.scopes.iter().rev()).find_map(|s| s.get(name));
        match own.filter(|a| self.b.env.aliases.contains_key(a)) {
            Some(a) if matches!(v, VarRef::Global(_)) => VarRef::Global(*a),
            Some(a) => VarRef::Local(*a),
            None => self.b.env.handed_from.get(&v).copied().unwrap_or(v),
        }
    }
    /// `if let s = seen`: where this copy is passed `seen`, `s` is another name for it and the
    /// test holds; where it is not, the test fails and `s` is an unset owned slot.
    pub(super) fn opt_mut_cond(
        &mut self,
        unwrap: bool,
        pat: &next::Pattern,
        value: &next::Expr,
        more: &[Test],
        span: Span,
    ) -> Option<TExpr> {
        if !unwrap {
            return None;
        }
        let next::Pattern::Path(p) = pat else {
            return None;
        };
        let ((l, passed), t) = (self.opt_mut_param(value)?, pattern::bind_name(p)?);
        let name = t.text().to_string();
        let mk = |kind, ty| TExpr { kind, ty, span };
        if passed {
            // `s` reads `seen`'s local, but is its own binding to the editor: an alias.
            let alias = Local {
                name: name.clone(),
                ..self.b.env.locals[l].clone()
            };
            self.b.env.locals.push(alias);
            let a = self.b.env.locals.len() - 1;
            self.b.env.aliases.insert(a, l);
            self.binds(VarRef::Local(a), &t);
            self.b.env.scopes.last_mut()?.insert(name, a);
            return Some(self.cond_in(more, span));
        }
        let inner = self.optional_of(&self.b.env.locals[l].ty)?;
        let s = self.bind_as(&name, inner.clone(), true, span);
        self.binds(s, &t);
        let rest = self.cond_in(more, span);
        let test = mk(
            TK::If(
                Box::new(mk(TK::Bool(false), Ty::Bool)),
                Box::new(rest),
                Box::new(mk(TK::Bool(false), Ty::Bool)),
            ),
            Ty::Bool,
        );
        Some(mk(
            TK::Block(
                vec![TStmt::Let(s, mk(TK::Unset, inner))],
                Some(Box::new(test)),
            ),
            Ty::Bool,
        ))
    }
}
