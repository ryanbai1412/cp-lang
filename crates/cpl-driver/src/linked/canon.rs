//! Canonicalize an owned body, numbering closure calls after the body's direct calls.
use super::lower::{Owned, Read};
use super::per::{home, threaded};
use super::*;
use cpl_base::msg::Msg;
use cpl_ir::ir::Func;
use cpl_link::{CTy, InstKey, Members, Program};
use cpl_own::Types;

struct Local<'a> {
    read: Read<'a>,
    calls: Vec<InstKey>,
}
impl Members for Local<'_> {
    fn member(&mut self, k: &InstKey) -> cpl_own::Member {
        let caps = self.read.captures(k)?;
        let sig = self.read.signature(k);
        let views = caps
            .into_iter()
            .zip(sig.params)
            .map(|(t, (_, v, _))| (v, t))
            .collect();
        let index = self.calls.iter().position(|j| j == k).unwrap_or_else(|| {
            self.calls.push(k.clone());
            self.calls.len() - 1
        });
        Some((index, views))
    }
}

#[derive(PartialEq)]
pub(super) struct Canon {
    pub(super) func: Func<CTy>,
    pub(super) calls: Vec<InstKey>,
    pub(super) named: std::collections::BTreeSet<usize>,
    bad: Vec<String>,
}
impl cpl_base::show::Show for Canon {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        self.func.key.show(names, out);
        out.count("calls", self.calls.len());
        out.count("errors", self.bad.len());
    }
}

pub(super) struct Canonical;
impl Query for Canonical {
    type Key = (LinkCtx, InstKey);
    type Value = Option<Shared<Canon>>;
    const NAME: &'static str = "canonical_instance";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, at: &Self::Key) -> Result<Self::Value, DbError> {
        let Some(f) = db.get::<Owned>(at)? else {
            return Ok(None);
        };
        let (ctx, k) = at;
        let Ok(t) = threaded(db, ctx, k) else {
            return Ok(None);
        };
        let mut cx = Local {
            read: Read(db, ctx),
            calls: t.callees.clone(),
        };
        let mut bad = Vec::new();
        let mut func = cpl_link::canonical_body(f.0 .0.clone(), &mut cx, &mut bad);
        if cpl_own::expand_calls_by(&mut |k| cx.member(k), &mut func.body) > 0 {
            bad.push("a call through a fn value of a member the program lacks".into());
        }
        Ok(Some(Shared(Arc::new(Canon {
            named: cpl_opt::Shared::of(0, &func, usize::MAX).named,
            func,
            calls: cx.calls,
            bad,
        }))))
    }
}

pub(crate) fn assemble(
    db: &Db,
    ctx: &LinkCtx,
    p: &mut Program,
) -> Result<Vec<Func<CTy>>, Vec<Msg>> {
    if !p.errors.is_empty() {
        return Err(p.errors.clone());
    }
    let mut funcs = p.insts.clone();
    let mut bad = Vec::new();
    for (k, &i) in &p.index {
        if i == p.main {
            funcs[i] = cpl_link::canonical_main(p, &cpl_own::expand_calls, &mut bad);
            continue;
        }
        let at = (home(db, ctx, k), k.clone());
        let Some(c) = db
            .get::<Canonical>(&at)
            .map_err(|e| vec![Msg::internal(e.to_string())])?
        else {
            return Err(vec![Msg::internal("missing canonical instance")]);
        };
        bad.extend(c.0.bad.iter().cloned());
        let mut f = c.0.func.clone();
        f.origins.clone_from(&funcs[i].origins);
        let t = threaded(db, ctx, k).map_err(|e| vec![*e])?;
        t.number(&mut f, &c.0.calls, &p.index, &p.consts);
        funcs[i] = f;
    }
    if !bad.is_empty() {
        return Err(bad.into_iter().map(Msg::internal).collect());
    }
    p.shares = cpl_link::shares(p, &funcs);
    Ok(funcs)
}
