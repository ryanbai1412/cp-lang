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
}
