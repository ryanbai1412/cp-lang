//! A body as link reaches it: its answer lowered and marked, and what it says.

use super::*;

impl Reached<'_> {
    /// Body `k` as this build reaches it, lowered and marked (`link_body`).
    pub(crate) fn reach_body(&self, k: &ir::FuncKey) -> Option<Arc<inst::Reached>> {
        let (keyed, build) = (self.keyed, &self.build);
        match k {
            ir::FuncKey::Main => Some(self.top.clone()),
            ir::FuncKey::Decl(g) => {
                let a = keyed.body_answer(build, *g)?;
                self.ask(&a.copies);
                let l = keyed.lowered_answer(build, *g);
                Some(self.reached(l.as_deref(), &a.domains, &a.adds))
            }
            ir::FuncKey::Ctx(g, c) => {
                let ask = self.copy_ask(*g, *c)?;
                let a = keyed.copy_answer(build, &ask)?;
                self.ask(&a.copies);
                let l = keyed.lowered_copy(build, &ask);
                Some(self.reached(l.as_deref(), &a.domains, &a.adds))
            }
            ir::FuncKey::Lent(g, c) => {
                let (_, shapes) = self.keyed.db().interned::<LentAsk>(*c)?;
                let a = keyed.body_answer(build, *g)?;
                self.ask(&a.copies);
                let mut l = (*keyed.lowered_answer(build, *g)?).clone();
                l.funcs = vec![own::lent_copy(&l.funcs, k, &shapes)?];
                Some(self.reached(Some(&l), &a.domains, &a.adds))
            }
            ir::FuncKey::Const(c) => {
                let (a, l) = (keyed.const_answer(*c)?, keyed.lowered_const(*c)?);
                Some(Arc::new(inst::Reached {
                    funcs: l.funcs.clone(),
                    domains: Vec::new(),
                    adds: a.adds.clone(),
                    globals: Vec::new(),
                }))
            }
            ir::FuncKey::Case | ir::FuncKey::Lambda(_) => None,
        }
    }
    /// What `f` makes of the inputs link reads for this build: `trace` the fns filling
    /// `@role(trace)`, `values` the consts.
    pub(crate) fn with_inputs<T>(
        &self,
        trace: &[ty::FnId],
        values: &dyn check::Consts,
        f: impl FnOnce(inst::Inputs) -> T,
    ) -> T {
        let rows = Default::default();
        f(inst::Inputs {
            decls: &inputs::LinkView::new(self.items, self.names, &rows, Some(values)),
            globals: &self.puts,
            trace,
            fns: &*self.given,
            bodies: self,
            structs: &|s| lower::fields(self.items, values, s),
            checks: self.build.checks,
        })
    }
}

/// What every link from one top level shares (`link_top`): the top level as a body, its
/// domains lowered, what every body puts in each global's sets, and its fns by key.
#[derive(PartialEq)]
pub(crate) struct LinkTop {
    pub(crate) top: Arc<inst::Reached>,
    pub(crate) puts: Arc<std::collections::BTreeMap<(usize, usize), ty::SetTy>>,
    pub(crate) given: Arc<inputs::Given>,
}
impl cpl_base::show::Show for LinkTop {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("funcs", self.top.funcs.len());
        out.count("puts", self.puts.len());
    }
}
impl LinkTop {
    /// The top level `top`, lowered `low`, with `puts`; keeps the context copies it asks for.
    /// A shared home's (`LinkCtx::Shared`): no top level, nothing put in a global.
    pub(crate) fn none() -> Self {
        LinkTop {
            top: Arc::default(),
            puts: Arc::default(),
            given: Arc::new(inputs::Given(Default::default())),
        }
    }
    pub(crate) fn of(
        db: &cpl_db::db::Db,
        d: &dyn cpl_items::views::Signatures,
        top: &check::BodyAnswer,
        low: &lower::Lowered,
        puts: std::collections::BTreeMap<(usize, usize), ty::SetTy>,
    ) -> Self {
        for c in &top.copies {
            db.intern(c.copy().1, c.clone());
        }
        let domains = (top.domains.iter())
            .map(|(i, x)| (i.clone(), lower::lowered_dom(d, i, x)))
            .collect();
        LinkTop {
            top: Arc::new(inst::Reached {
                funcs: low.funcs.clone(),
                domains,
                adds: top.adds.clone(),
                globals: low.globals.clone(),
            }),
            puts: Arc::new(puts),
            given: Arc::new(inputs::Given::of(&low.funcs)),
        }
    }
}

impl inst::Reachable for Reached<'_> {
    /// Made in the shared home where making it reads no top level, else in the job's context.
    fn instance(&self, key: &inst::InstKey) -> Arc<inst::Made> {
        let (db, home) = (self.keyed.db(), self.ctx.shared());
        if !matches!(key.func, ir::FuncKey::Main | ir::FuncKey::Const(_)) {
            let m = linked::instance(db, &home, key);
            if !m.reads_job || home == self.ctx {
                return m;
            }
        }
        linked::instance(db, &self.ctx, key)
    }
    /// Grown in the shared home where growing reads no top level, else in the job's context;
    /// a global's sets are what the job's bodies put there.
    fn grown(&self, at: &inst::Pend) -> inst::Grown {
        let (db, home) = (self.keyed.db(), self.ctx.shared());
        match at {
            inst::Pend::Global(..) if home == self.ctx => inst::Grown {
                reads_job: true,
                ..inst::Grown::default()
            },
            inst::Pend::Global(..) => linked::grown(db, &self.ctx, at),
            inst::Pend::Grow(..) | inst::Pend::Call(..) => {
                let g = linked::grown(db, &home, at);
                match !g.reads_job || home == self.ctx {
                    true => g,
                    false => linked::grown(db, &self.ctx, at),
                }
            }
        }
    }
    fn lacks(&self, k: &ir::FuncKey) -> bool {
        self.ctx.shared() == self.ctx && self.job_only(k)
    }
    fn log(&self) -> cpl_base::log::Log<'_> {
        check::Keyed::log(self.keyed)
    }
    fn top(&self) -> Arc<inst::Reached> {
        self.top.clone()
    }
    fn body(&self, k: &ir::FuncKey) -> Option<Arc<inst::Reached>> {
        let home = self.ctx.shared();
        let at = if self.job_only(k) { &self.ctx } else { &home };
        match k {
            ir::FuncKey::Main => Some(self.top.clone()),
            ir::FuncKey::Decl(_)
            | ir::FuncKey::Ctx(..)
            | ir::FuncKey::Const(_)
            | ir::FuncKey::Case
            | ir::FuncKey::Lent(..)
            | ir::FuncKey::Lambda(_) => linked::link_body(self.keyed.db(), at, k).or_else(|| {
                (at != &self.ctx).then(|| linked::link_body(self.keyed.db(), &self.ctx, k))?
            }),
        }
    }
    fn lent_copy(
        &self,
        g: ty::FnId,
        shapes: &[Option<ty::Ty>],
    ) -> Option<(u64, Arc<inst::Reached>)> {
        let ask: LentAsk = (g, shapes.to_vec());
        let mut h = cpl_base::ids::StableHasher::new(0);
        std::hash::Hash::hash(&ask, &mut h);
        let c = std::hash::Hasher::finish(&h);
        self.keyed.db().intern(c, ask);
        let r = inst::Reachable::body(self, &ir::FuncKey::Lent(g, c))?;
        Some((c, r))
    }
    fn masked(&self, k: &ir::FuncKey) -> ir::FuncKey {
        self.mask(k)
    }
    fn impl_copy(&self, copy: &ir::FuncKey, g: ty::FnId) -> Option<ir::FuncKey> {
        let ir::FuncKey::Ctx(t, c) = copy else {
            return None;
        };
        let ask = self.copy_ask(*t, *c)?;
        let a = check::impl_ask(self.items, self.names, &ask, g)?;
        self.ask(std::slice::from_ref(&a));
        let (g, c) = a.copy();
        Some(ir::FuncKey::Ctx(g, c))
    }
}
