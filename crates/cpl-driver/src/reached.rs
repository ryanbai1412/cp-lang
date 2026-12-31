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
