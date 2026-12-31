//! Statements linked into an instance's terms; a tagged check is the arm its checks take.
use super::*;

impl Linker<'_> {
    pub(crate) fn block(&mut self, b: &[Stmt<Ty>], env: &Env) -> Vec<Stmt<CTy>> {
        let mut out = Vec::new();
        for s in b {
            // A tagged check is the arm the instance's checks take, in its place (W3c).
            if let Stmt::If(
                Expr {
                    kind: EK::Kept(_, n),
                    ..
                },
                on,
                off,
            ) = s
            {
                let arm = if env.checks.keeps(*n) { on } else { off };
                out.extend(self.block(arm, env));
            } else {
                out.push(self.stmt(s, env));
            }
        }
        out
    }
    fn stmt(&mut self, s: &Stmt<Ty>, env: &Env) -> Stmt<CTy> {
        match s {
            Stmt::Walk { walk, of, body, .. } => self.walk_stmt(*walk, of, body, env),
            Stmt::Let(l, e) => Stmt::Let(*l, self.expr(e, env)),
            Stmt::Assign(p, e) => Stmt::Assign(self.numbered(p), self.expr(e, env)),
            Stmt::Expr(e) => Stmt::Expr(self.expr(e, env)),
            Stmt::Fact(e) => Stmt::Fact(self.expr(e, env)),
            // A bound test is decided here; the branch it does not take is never linked,
            // so it may call what only the bound gives (R08.2.9).
            Stmt::If(c, a, b) => {
                let EK::HasBound(t, tr, args) = &c.kind else {
                    return Stmt::If(self.expr(c, env), self.block(a, env), self.block(b, env));
                };
                let v = self.has_bound(t, *tr, args, env);
                let cond = Expr {
                    kind: EK::Bool(v),
                    ty: self.ty(&c.ty, env),
                    site: c.site,
                };
                match v {
                    true => Stmt::If(cond, self.block(a, env), Vec::new()),
                    false => Stmt::If(cond, Vec::new(), self.block(b, env)),
                }
            }
            Stmt::Loop(a, b, s) => Stmt::Loop(self.block(a, env), self.block(b, env), *s),
            Stmt::Switch(c, arms) => Stmt::Switch(
                self.expr(c, env),
                arms.iter().map(|a| self.block(a, env)).collect(),
            ),
            Stmt::Break => Stmt::Break,
            Stmt::Continue => Stmt::Continue,
            Stmt::Return(e) => Stmt::Return(e.as_ref().map(|e| self.expr(e, env))),
            Stmt::Check {
                kind,
                cond,
                msg,
                site,
            } => self.check(*kind, cond, msg, *site, env),
            Stmt::Yield(e) => Stmt::Yield(self.expr(e, env)),
            Stmt::LendOut(p) => Stmt::LendOut(self.numbered(p)),
            Stmt::Drop(p) => Stmt::Drop(self.numbered(p)),
            Stmt::Event(ev) => Stmt::Event(EventPoint {
                kind: ev.kind.clone(),
                func: ev.func,
                site: ev.site,
                vals: ev.vals.iter().map(|v| self.expr(v, env)).collect(),
            }),
            Stmt::Region {
                target,
                args,
                var,
                lend,
                bound,
                body,
                site,
                body_site,
            } => {
                let args: Vec<Arg<CTy>> = args.iter().map(|a| self.arg(a, env)).collect();
                let body = self.block(body, env);
                let target = match target {
                    Target::Value(c) => Some(Target::Value(Box::new(self.expr(c, env)))),
                    t => self.target(t, &args, env).map(Target::Inst),
                };
                match target {
                    Some(target) => Stmt::Region {
                        target,
                        args,
                        var: *var,
                        lend: *lend,
                        bound: *bound,
                        body,
                        site: *site,
                        body_site: *body_site,
                    },
                    None => Stmt::Break,
                }
            }
        }
    }
}
