//! Statements linked into an instance's terms; a tagged check is the arm its checks take.
use super::*;

impl Linker<'_> {
    pub(super) fn body_of(&mut self, f: &Func<Ty>, env: &Env) -> Func<CTy> {
        // A closure's lent captures stay pointers; every other local owns its value.
        let lent_caps: Vec<usize> = f.params[..f.n_captures].iter().map(|(l, _)| *l).collect();
        let locals: Vec<CTy> = (f.locals.iter().enumerate())
            .map(|(i, t)| match self.ty(t, env) {
                t if lent_caps.contains(&i) => t,
                t => t.unlent().clone(),
            })
            .collect();
        self.making.frame = locals.clone();
        (self.making.generic, self.making.copied) = (f.locals.clone(), Vec::new());
        self.making.slots.clear();
        let region = f
            .region
            .as_ref()
            .map(|(hands, t)| (*hands, self.ty(t, env).unlent().clone()));
        self.making.lent_item = match &region {
            Some((Hands::Lent, t)) => Some(t.clone()),
            Some((Hands::Owned | Hands::Steered | Hands::Cell, _)) | None => None,
        };
        let mut out = Func {
            cpp: f.cpp.clone(),
            key: f.key.clone(),
            name: f.name.clone(),
            params: f.params.clone(),
            n_captures: f.n_captures,
            names: f.names.clone(),
            vars: f.vars.clone(),
            temps: f.temps.clone(),
            locals,
            body: self.block(&f.body, env),
            ret: self.ty(&f.ret, env).unlent().clone(),
            region,
            written: f.written,
            sites: f.sites.clone(),
            origins: f.origins.clone(),
            views: Vec::new(),
            lent: f.lent.clone(),
            drops: Vec::new(),
            maker: f.maker.clone(),
            shown: f.shown.clone(),
            guards: Vec::new(),
            fast: f.fast,
            owned_result: f.owned_result,
            moving: f.moving,
            declared: (f.locals.iter())
                .map(|t| Declared::of(t, self.v.structs))
                .collect(),
        };
        self.walked_locals(&mut out);
        out
    }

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
            Stmt::Yield(e) => {
                let value = self.expr(e, env);
                Stmt::Yield(self.handoff(value))
            }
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

    /// The producer owns its frame for the entire turn. A forwarded item can
    /// therefore borrow the whole record even when some fields were borrowed
    /// separately inside that frame. Express that read in IR so every backend
    /// sees the declared item, without changing how the producer releases it.
    fn handoff(&self, mut value: Expr<CTy>) -> Expr<CTy> {
        let Some(item) = &self.making.lent_item else {
            return value;
        };
        self.cache.shapes.borrowed_value(&mut value, item);
        value
    }
}

impl Shapes {
    /// A yield can construct a tuple or record directly, with no local
    /// holding the whole value. Adapt its fields at the same boundary.
    fn borrowed_value(&self, value: &mut Expr<CTy>, item: &CTy) {
        if &value.ty == item {
            return;
        }
        if let EK::Copy(p) = &value.kind {
            if let Some(read) = self.borrowed(p.clone(), &value.ty, item, value.site) {
                *value = read;
            }
            return;
        }
        let EK::MakeStruct(fields) = &mut value.kind else {
            return;
        };
        let Some(types) = self.record_fields(&value.ty, item) else {
            return;
        };
        if fields.len() != types.len() {
            return;
        }
        for (field, ty) in fields.iter_mut().zip(types) {
            self.borrowed_value(field, ty);
        }
        if fields.iter().map(|e| &e.ty).eq(types) {
            value.ty = item.clone();
        }
    }

    fn record_fields<'a>(&'a self, from: &CTy, to: &CTy) -> Option<&'a [CTy]> {
        let (CTy::Struct(a, _, sa), CTy::Struct(b, _, sb)) = (from, to) else {
            return None;
        };
        if a != b || sa != sb || self.sums.contains_key(from) {
            return None;
        }
        Some(self.structs.get(to)?)
    }

    /// Only erase lent slots along fields of the same record. Any other
    /// mismatch stays visible to the verifier, including an owned yield.
    fn borrowed(&self, place: Place, from: &CTy, to: &CTy, site: Site) -> Option<Expr<CTy>> {
        let kind = if from == to {
            EK::Copy(place)
        } else if let CTy::Lent(inner) = from {
            return self.borrowed(Place::Through(Box::new(place)), inner, to, site);
        } else {
            let fields = self
                .structs
                .get(from)?
                .iter()
                .zip(self.record_fields(from, to)?);
            let values = fields
                .enumerate()
                .map(|(i, (src, dst))| {
                    self.borrowed(Place::Field(Box::new(place.clone()), i), src, dst, site)
                })
                .collect::<Option<_>>()?;
            EK::MakeStruct(values)
        };
        Some(Expr {
            kind,
            ty: to.clone(),
            site,
        })
    }
}
