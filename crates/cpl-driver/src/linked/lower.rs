//! Per-instance ownership: only lending is recursive. Callers read the signature, never
//! their callees' lowered bodies.
use super::per::{home, threaded, FixedGlobal};
use super::*;
use cpl_base::show::{Names, Show, Shown};
use cpl_ir::ir::Func;
use cpl_link::{CTy, InstKey};
use cpl_own::{Callee, Types};

type Key = (LinkCtx, InstKey);

#[derive(Clone, Eq, PartialEq, Hash)]
struct Shape(CTy);
impl Show for Shape {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        if let CTy::Struct(s, ts, ss) = &self.0 {
            s.0.show(names, out);
            out.count("targs", ts.len());
            out.count("sets", ss.len());
        }
    }
}
#[derive(Clone, Default, Eq, PartialEq)]
struct Fields(Vec<CTy>);
impl Show for Fields {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("fields", self.0.len());
    }
}
struct Parts;
impl Query for Parts {
    type Key = (LinkCtx, Shape);
    type Value = Fields;
    const NAME: &'static str = "linked_parts";
    const STAGE: Topic = Topic::Link;
    fn compute(db: &Computing<Self>, (ctx, t): &Self::Key) -> Result<Fields, DbError> {
        reach::in_link(db, ctx, |r, values, trace| {
            r.with_inputs(trace, values, |v| Fields(cpl_link::shape_parts(v, &t.0)))
        })
    }
}

struct Captures;
impl Query for Captures {
    type Key = Key;
    type Value = Option<Fields>;
    const NAME: &'static str = "captures";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, (ctx, k): &Key) -> Result<Self::Value, DbError> {
        let Ok(t) = threaded(db, ctx, k) else {
            return Ok(None);
        };
        let f = &t.func;
        Ok(Some(Fields(
            f.params[..f.n_captures]
                .iter()
                .map(|(l, _)| f.locals[*l].clone())
                .collect(),
        )))
    }
}
pub(super) struct Read<'a>(pub(super) &'a Db, pub(super) &'a LinkCtx);
impl Types for Read<'_> {
    fn parts(&self, t: &CTy) -> Vec<CTy> {
        if !matches!(t, CTy::Struct(..)) {
            return Vec::new();
        }
        answered(
            self.0,
            self.0.get::<Parts>(&(self.1.clone(), Shape(t.clone()))),
        )
        .0
    }
    fn captures(&self, k: &InstKey) -> Option<Vec<CTy>> {
        answered(
            self.0,
            self.0
                .get::<Captures>(&(home(self.0, self.1, k), k.clone())),
        )
        .map(|f| f.0)
    }
}

struct Lends;
impl Query for Lends {
    type Key = Key;
    type Value = bool;
    const NAME: &'static str = "instance_lends";
    const STAGE: Topic = Topic::Own;
    fn bottom(_: &Key) -> Option<bool> {
        Some(false)
    }
    fn compute(db: &Computing<Self>, (ctx, k): &Key) -> Result<bool, DbError> {
        let Ok(t) = threaded(db, ctx, k) else {
            return Ok(false);
        };
        Ok(cpl_own::lends(&t.func, &Read(db, ctx), &|j| {
            answered(
                db,
                db.get::<Lends>(&(home(db, ctx, &t.callees[j]), t.callees[j].clone())),
            )
        }))
    }
}

#[derive(Clone, Default, Eq, PartialEq)]
struct Signature(Callee);
impl Show for Signature {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("params", self.0.params.len());
    }
}
struct Views;
impl Query for Views {
    type Key = Key;
    type Value = Signature;
    const NAME: &'static str = "views";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, at: &Key) -> Result<Signature, DbError> {
        let (ctx, k) = at;
        let Ok(t) = threaded(db, ctx, k) else {
            return Ok(Signature::default());
        };
        Ok(Signature(Callee::of(
            &t.func,
            &Read(db, ctx),
            db.get::<Lends>(at)?,
        )))
    }
}

#[derive(PartialEq)]
pub(super) struct LoweredOne(pub(super) Func<CTy>);
impl Show for LoweredOne {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.0.key.show(names, out);
        out.count("locals", self.0.locals.len());
    }
}
pub(super) struct Owned;
impl Query for Owned {
    type Key = Key;
    type Value = Option<Shared<LoweredOne>>;
    const NAME: &'static str = "owned";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, at: &Key) -> Result<Self::Value, DbError> {
        let (ctx, k) = at;
        let Ok(t) = threaded(db, ctx, k) else {
            return Ok(None);
        };
        let mut f = t.func.clone();
        let read = Read(db, ctx);
        cpl_own::lower_one(
            &mut f,
            &read,
            &|g| t.is_const(g) || answered(db, db.get::<FixedGlobal>(&(ctx.clone(), g))),
            db.get::<Lends>(at)?,
            &|j| read.signature(&t.callees[j]),
        );
        Ok(Some(Shared(Arc::new(LoweredOne(f)))))
    }
}
impl Read<'_> {
    pub(super) fn signature(&self, k: &InstKey) -> Callee {
        answered(
            self.0,
            self.0.get::<Views>(&(home(self.0, self.1, k), k.clone())),
        )
        .0
    }
}

/// Main's initializer calls are chosen by reach, so only main uses program numbers here.
pub(crate) fn lower(db: &Db, ctx: &LinkCtx, p: &mut cpl_link::Program) -> Result<(), DbError> {
    let mut keys = vec![None; p.insts.len()];
    for (k, &i) in &p.index {
        keys[i] = Some(k);
    }
    let read = Read(db, ctx);
    for (i, f) in p.insts.iter_mut().enumerate() {
        let Some(k) = keys[i] else { continue };
        let at = (home(db, ctx, k), k.clone());
        if i == p.main {
            cpl_own::lower_one(
                f,
                &read,
                &|g| p.global_rows[g].fixed(),
                db.get::<Lends>(&at)?,
                &|j| keys[j].map(|k| read.signature(k)).unwrap_or_default(),
            );
        } else if let Some(one) = db.get::<Owned>(&at)? {
            let mut local = one.0 .0.clone();
            local.origins.clone_from(&f.origins);
            let t = threaded(db, ctx, k).expect("reach threaded every linked instance");
            t.number(&mut local, &t.callees, &p.index, &p.consts);
            *f = local;
        }
    }
    Ok(())
}
