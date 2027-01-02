//! Optimization sees only the globals a body names and the signatures it calls.
use super::canon::Canonical;
use super::lower::Read;
use super::per::{home, threaded};
use super::*;
use cpl_base::log::Level;
use cpl_base::msg::Msg;
use cpl_base::show::{Names, Show, Shown};
use cpl_ir::ir::{Func, Proved};
use cpl_ir::verify::{Callee, Signature};
use cpl_link::{CTy, InstKey, Program};
use cpl_opt::{optimize_one, Inputs, PASSES};
use cpl_own::Types;

#[derive(PartialEq)]
struct Contract(Callee, Signature<CTy>);
impl Show for Contract {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("params", self.0.views.len());
    }
}
struct ContractOf;
impl Query for ContractOf {
    type Key = (LinkCtx, InstKey);
    type Value = Option<Shared<Contract>>;
    const NAME: &'static str = "call_contract";
    const STAGE: Topic = Topic::Opt;
    fn compute(db: &Computing<Self>, at: &Self::Key) -> Result<Self::Value, DbError> {
        Ok(db.get::<Canonical>(at)?.map(|f| {
            let f = &f.0.func;
            let c = Callee {
                fast: f.fast.is_some(),
                views: f.views.clone(),
                shown: f.shown.clone(),
            };
            Shared(Arc::new(Contract(c, Signature::of(f))))
        }))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Global {
    slot: usize,
    ty: CTy,
    escaped: bool,
    foreign: bool,
    shared: bool,
}
#[derive(Clone, PartialEq, Eq, Hash)]
struct Globals(Vec<Global>);
impl Show for Globals {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("globals", self.0.len());
    }
}

#[derive(PartialEq)]
struct Body(cpl_opt::Optimized);
impl Show for Body {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.0.func.key.show(names, out);
        out.count("proved", self.0.proved.len());
    }
}

struct Optimize;
impl Query for Optimize {
    type Key = ((LinkCtx, InstKey), Globals, usize, bool);
    type Value = Option<Shared<Body>>;
    const NAME: &'static str = "optimized_instance";
    const STAGE: Topic = Topic::Opt;
    fn compute(
        db: &Computing<Self>,
        (at, globals, passes, debug): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let Some(c) = db.get::<Canonical>(at)? else {
            return Ok(None);
        };
        let mut callees = Vec::new();
        let mut insts = Vec::new();
        for k in &c.0.calls {
            let Some(sig) = db.get::<ContractOf>(&(home(db, &at.0, k), k.clone()))? else {
                return Ok(None);
            };
            callees.push(sig.0 .0.clone());
            insts.push(sig.0 .1.clone());
        }
        let mut shared = cpl_opt::Shared::default();
        let mut types = Vec::new();
        for g in &globals.0 {
            types.resize(g.slot + 1, CTy::Int);
            types[g.slot] = g.ty.clone();
            if g.escaped {
                shared.facts.escaped.insert(g.slot);
            }
            if g.foreign {
                shared.facts.foreign.insert(g.slot);
            }
            if g.shared {
                shared.named.insert(g.slot);
            }
        }
        let read = Read(db, &at.0);
        // Proofs are local to function zero until reach assigns its number.
        let inputs = Inputs {
            shared: &shared,
            globals: &types,
            main: usize::MAX,
            holds: &|t| cpl_ir::prog::holds(&|t| read.parts(t), &|k| read.captures(k), t),
            callees: &callees,
            insts: &insts,
        };
        let o = optimize_one(
            0,
            &c.0.func,
            &inputs,
            *debug,
            &|j| j < *passes,
            &mut |_, _| {},
        );
        Ok(Some(Shared(Arc::new(Body(o)))))
    }
}

type Output = (Vec<Func<CTy>>, Vec<Proved>, Vec<String>);
pub(crate) fn assemble(
    db: &Db,
    ctx: &LinkCtx,
    p: &Program,
    canon: &[Func<CTy>],
    label: &dyn Fn(usize) -> String,
    limit: Option<usize>,
) -> Result<Output, Box<Msg>> {
    cpl_opt::with_inputs(canon, p, |v| {
        let mut funcs = canon.to_vec();
        let mut proofs = Vec::new();
        let mut faults = Vec::new();
        let mut keys = vec![None; funcs.len()];
        for (k, &i) in &p.index {
            keys[i] = Some(k);
        }
        let log = db.log();
        for (i, f) in funcs.iter_mut().enumerate() {
            // Only the local prefix belongs to the cache key. A full prefix
            // is shared with unlimited builds, regardless of instance order.
            let passes = limit.map_or(PASSES.len(), |n| {
                n.saturating_sub(i * PASSES.len()).min(PASSES.len())
            });
            let name = log.wants(Topic::Opt, Level::Debug).then(|| label(i));
            let at_log = name.as_deref().map_or(log, |name| log.at(name));
            let debug = at_log.on(Topic::Opt, Level::Debug);
            if i == p.main {
                let o = optimize_one(i, f, v, debug, &|j| j < passes, &mut |_, _| {});
                o.report(at_log);
                *f = o.func;
                proofs.extend(o.proved);
                faults.extend(o.faults.into_iter().map(|e| format!("{}: {e}", label(i))));
                continue;
            }
            let k = keys[i].ok_or_else(|| Msg::internal("missing instance key"))?;
            let at = (home(db, ctx, k), k.clone());
            let c = db
                .get::<Canonical>(&at)
                .map_err(|e| Msg::internal(e.to_string()))?
                .ok_or_else(|| Msg::internal("missing canonical instance"))?;
            let t = threaded(db, ctx, k)?;
            let globals =
                c.0.named
                    .iter()
                    .map(|&slot| {
                        let g = t.slot(slot, &p.consts);
                        Global {
                            slot,
                            ty: p.globals[g].clone(),
                            escaped: v.shared.facts.escaped.contains(&g),
                            foreign: v.shared.facts.foreign.contains(&g),
                            shared: v.shared.named.contains(&g),
                        }
                    })
                    .collect();
            let body = db
                .get::<Optimize>(&(at, Globals(globals), passes, debug))
                .map_err(|e| Msg::internal(e.to_string()))?
                .ok_or_else(|| Msg::internal("missing optimized instance"))?;
            let o = &body.0 .0;
            o.report(at_log);
            let origins = std::mem::take(&mut f.origins);
            *f = o.func.clone();
            f.origins = origins;
            t.number(f, &c.0.calls, &p.index, &p.consts);
            if c.0.traced.is_some() {
                cpl_link::number_events(&mut f.body, i);
            }
            proofs.extend(o.proved.iter().map(|pr| Proved {
                func: i,
                ..pr.clone()
            }));
            faults.extend(o.faults.iter().map(|e| format!("{}: {e}", label(i))));
        }
        Ok((funcs, proofs, faults))
    })
}
