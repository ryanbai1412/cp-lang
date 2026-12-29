//! The per-instance check (R08.2.13): a fn whose body walks or builds a type parameter's
//! fields is checked again at each list of concrete type arguments a concrete call reaches it
//! with, through any generic callers between. Each such check is a copy of the fn, numbered
//! with the context copies; link reads which copy an instance is and checks nothing itself.

use super::*;
use cpl_base::ids::SourceId;

impl Infer<'_> {
    /// `t`, settled in its caller's store, with each variable the caller left open a fresh one
    /// of the body at hand, the instance parameter of the fn written at `at`.
    pub(super) fn fresh_open(&mut self, t: &Ty, at: &SourceId) -> Ty {
        match t {
            Ty::Var(_) => self.new_ty_at(VarKind::Param, at.clone()),
            Ty::Raw(e) => Ty::Raw(Box::new(self.fresh_open(e, at))),
            Ty::Ref(e) => Ty::Ref(Box::new(self.fresh_open(e, at))),
            Ty::Lent(e) => Ty::Lent(Box::new(self.fresh_open(e, at))),
            Ty::Mut(e) => Ty::Mut(Box::new(self.fresh_open(e, at))),
            Ty::Lends(e) => Ty::Lends(Box::new(self.fresh_open(e, at))),
            Ty::Struct(s, ts, ss) => {
                let ts = ts.iter().map(|t| self.fresh_open(t, at)).collect();
                Ty::Struct(*s, ts, ss.clone())
            }
            Ty::Fn(ps, r, x) => {
                let ps = ps.iter().map(|t| self.fresh_open(t, at)).collect();
                Ty::Fn(ps, Box::new(self.fresh_open(r, at)), x.clone())
            }
            t => t.clone(),
        }
    }
    /// Checks `g`'s instance at `targs`, for the impl written at `im` when it does not write
    /// `g`: its copy and the type arguments its check fixed. What a walk finds wrong is said
    /// with the field it is wrong at; the driver says it at the call that reached the instance.
    pub(super) fn check_instance(
        &mut self,
        g: FnId,
        im: Option<SourceId>,
        targs: &[Ty],
        into: &mut Vec<(u64, FnId, TypedFn)>,
    ) -> (u64, Vec<Ty>) {
        let targs: Vec<Ty> = targs.iter().map(|t| self.concrete(t)).collect();
        let body = self.body_key(g, im);
        let k = copy_of(&body, Some(&targs));
        self.sticky.ids.insts.insert((body, targs.clone()), k);
        let (tf, inner) = self.said_in(|cx| cx.check_copy(g, k, Some(targs)));
        let fixed = std::mem::take(&mut self.copies.inst_done);
        let mut said = self.sink.take_held();
        said.extend(inner);
        for m in said {
            self.sink.say_once(m);
        }
        into.push((k, g, tf));
        (k, fixed)
    }
}

/// What check says of one instance link reaches of a fn walking a type parameter's fields
/// (R08.2.13).
#[derive(Default, PartialEq)]
pub struct InstanceAnswer {
    /// The copy it is checked as; `None` where it reaches itself at a type that grows (E0319).
    pub copy: Option<u64>,
    /// Its type arguments as its check fixed them, which the call that reached it unifies
    /// with its own.
    pub fixed: Vec<Ty>,
    /// Its body at the instance's types, when this answer made the copy: `None` with a copy is
    /// one another call made first.
    pub typed: Option<TypedFn>,
    pub msgs: Vec<Msg>,
    /// The lambdas its body makes, for the program's `Typed` it is lowered with.
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
    /// The context copies its body asks for.
    pub copies: Vec<CopyAsk>,
    /// The members its body gives sets, and its calls' `AddedAt`s (`settle_records`).
    pub adds: cpl_ty::ty::SetAdds,
    /// The domains its body declares or settles, each by its key.
    pub domains: Vec<(DomId, super::DomInfo)>,
}

/// What check says of one fn's body, or one context copy of it, that link reaches and the
/// program's check did not: its body, what is wrong in it, and the lambdas it makes.
#[derive(PartialEq)]
pub struct BodyAnswer {
    pub typed: TypedFn,
    pub msgs: Vec<Msg>,
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
    /// The context copies its body asks for, each checked by its own answer.
    pub copies: Vec<CopyAsk>,
    /// The members its body gives sets, and its calls' `AddedAt`s (`settle_records`).
    pub adds: cpl_ty::ty::SetAdds,
    /// Each call passing a parameter of its fn on, as `expansive` reads it (R08.2.10).
    pub grows: Vec<super::growing::Grows>,
    /// Whether it walks a type parameter's fields, so each instance link reaches is checked
    /// on its own (R08.2.13).
    pub per_instance: bool,
    /// Its read-only `[K]T` parameters, by position, it reads as the array itself (R07.5.11).
    pub needs_array: Vec<usize>,
    /// The domains its body declares or settles, each by its key.
    pub domains: Vec<(DomId, super::DomInfo)>,
    /// The top level's: the ranges with run-time ends it writes, which a global's type may name.
    pub ranges: Vec<(cpl_ty::ty::BodyRange, super::RangeInfo)>,
    /// The top level's: what each top-level `let` is known to hold (R04.4.24).
    pub lets: Vec<(cpl_ty::ty::TopValueId, (i64, i64))>,
}

/// What a body checked after the top level reads of the top level's answer (`read_top`): its own
/// answer, so a top-level edit that leaves these equal checks no body again.
#[derive(Clone, PartialEq)]
pub struct TopRead {
    pub ranges: Vec<(cpl_ty::ty::BodyRange, super::RangeInfo)>,
    pub domains: Vec<(DomId, super::DomInfo)>,
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
    pub lets: Vec<(cpl_ty::ty::TopValueId, (i64, i64))>,
}

impl BodyAnswer {
    /// What a later body reads of this top level's answer.
    pub fn top_read(&self) -> TopRead {
        TopRead {
            ranges: self.ranges.clone(),
            domains: self.domains.clone(),
            lambdas: self.lambdas.clone(),
            lets: self.lets.clone(),
        }
    }
    /// The statements of a top level's answer, `main`'s body; none for a fn's.
    pub fn stmts(&self) -> &[super::TStmt] {
        match &self.typed.body.kind {
            super::TK::Block(stmts, _) => stmts,
            _ => &[],
        }
    }
}

/// A context copy asked for and not yet checked: its fn, copy, frames, their key, and the
/// checks it keeps where they are not the build's.
pub(super) type CtxPending = (FnId, u64, Vec<CtxFrame>, Vec<CtxSetting>, Option<Checks>);

/// A context copy a body asks for: fn `id` checked under the `with` frames around the call.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyAsk {
    pub(super) id: FnId,
    pub(super) k: u64,
    pub(super) frames: Vec<CtxFrame>,
    pub(super) key: Vec<CtxSetting>,
    pub(super) checks: Option<Checks>,
}

impl CopyAsk {
    /// The fn and the copy it is checked as.
    pub fn copy(&self) -> (FnId, u64) {
        (self.id, self.k)
    }
    /// The checks its body keeps where they are not the build's (`uses checks`).
    pub fn checks(&self) -> Option<Checks> {
        self.checks
    }
}

impl CopyAsk {
    /// This copy with only the checks `reaches` names taken from its caller's, the rest the
    /// build's (R09.1.3): `None` where it then runs as declared.
    pub fn masked(
        &self,
        items: &dyn views::Signatures,
        build: Checks,
        reaches: Checks,
    ) -> Option<CopyAsk> {
        let checks = (self.checks)
            .map(|c| build.taking(c, reaches))
            .filter(|c| *c != build);
        if checks == self.checks {
            return Some(self.clone());
        }
        if self.frames.is_empty() && checks.is_none() {
            return None;
        }
        let mut key = body_key(items.f(self.id));
        key.checks = checks;
        key.frames = self.key.clone();
        Some(CopyAsk {
            k: copy_of(&key, None),
            checks,
            ..self.clone()
        })
    }
}

/// Whether fn `f` declares `uses checks`, so its body keeps its caller's checks (R09.1.3).
pub fn uses_checks(items: &dyn views::Signatures, f: FnId) -> bool {
    items.f(f).uses.iter().any(|n| crate::stmt::is_checks(n))
}

/// The fns a call of trait fn `f` can run: each live impl's fn of its name; none for a fn of
/// no trait.
pub fn run_by(items: &dyn views::Signatures, f: FnId) -> Vec<FnId> {
    let fd = items.f(f);
    let (Some(decls::Owner::Trait(t)), Some(s)) = (fd.owner, items.sym(&fd.name)) else {
        return Vec::new();
    };
    (items.impls_by_trait(t).iter())
        .filter(|&&k| items.live(k))
        .filter_map(|&k| items.imp(k).methods.get(&s).copied())
        .collect()
}

/// The copy of impl fn `m` that the trait fn's copy `ask` runs (R09.1.3): `m` checked under
/// the values of `ask` that its own `uses` name, or `None` where it uses none of them.
pub fn impl_ask(
    items: &dyn views::Signatures,
    names: &dyn views::Names,
    ask: &CopyAsk,
    m: FnId,
) -> Option<CopyAsk> {
    let f = items.f(m);
    let used: Vec<decls::ContextId> = (f.uses.iter())
        .filter_map(
            |n| match items.sym(n).and_then(|n| names.named(f.module, n)) {
                Some(Named::Context(c)) => Some(c),
                _ => None,
            },
        )
        .collect();
    let frames: Vec<CtxFrame> = (ask.frames.iter())
        .filter(|x| used.contains(&x.ctx))
        .cloned()
        .collect();
    let checks = ask
        .checks
        .filter(|_| f.uses.iter().any(|n| crate::stmt::is_checks(n)));
    if frames.is_empty() && checks.is_none() {
        return None;
    }
    let mut key = body_key(f);
    key.checks = checks;
    key.frames = (frames.iter())
        .map(|x| {
            let c = items.context_key(x.ctx).clone();
            (c, x.field.clone(), top::konst(&x.value))
        })
        .collect();
    key.frames.sort();
    Some(CopyAsk {
        id: m,
        k: copy_of(&key, None),
        frames,
        key: key.frames,
        checks,
    })
}

impl Infer<'_> {
    /// What `typed`'s check said (`msgs`) and the lambdas past `had` say of it.
    pub(super) fn answered(
        &mut self,
        typed: TypedFn,
        msgs: Vec<Msg>,
        had: &HashSet<LambdaId>,
        before: &super::Domains,
    ) -> BodyAnswer {
        let lambdas = made_lambdas(self, had);
        BodyAnswer {
            typed,
            msgs,
            lambdas,
            copies: self.asked_copies(),
            adds: self.own_adds(),
            grows: Vec::new(),
            per_instance: false,
            needs_array: Vec::new(),
            domains: self.sticky.domains.since(before),
            ranges: Vec::new(),
            lets: Vec::new(),
        }
    }
    /// What this checker's one body gave sets, written out as it closed: the answer's adds.
    pub(super) fn own_adds(&mut self) -> cpl_ty::ty::SetAdds {
        cpl_ty::ty::SetAdds {
            params: (std::mem::take(&mut self.sticky.param_adds).into_iter())
                .map(|(k, ms)| (k, SetTy::Closed(ms)))
                .collect(),
            globals: (std::mem::take(&mut self.sticky.global_adds).into_iter())
                .map(|(k, ms)| (k, SetTy::Closed(ms)))
                .collect(),
            calls: std::mem::take(&mut self.sticky.added),
        }
    }
    pub(super) fn asked_copies(&mut self) -> Vec<CopyAsk> {
        (self.copies.ctx_pending.drain(..))
            .map(|(id, k, frames, key, checks)| CopyAsk {
                id,
                k,
                frames,
                key,
                checks,
            })
            .collect()
    }
}

/// The lambdas checked since `had`.
pub(super) fn made_lambdas(cx: &Infer, had: &HashSet<LambdaId>) -> Vec<(LambdaId, LambdaInfo)> {
    let mut made: Vec<_> = (cx.sticky.lambdas.iter())
        .filter(|(id, _)| !had.contains(id))
        .map(|(id, l)| (*id, l.clone()))
        .collect();
    made.sort_by_key(|(id, _)| *id);
    made
}

/// What a body checked after the top level reads of the top level's answer.
impl Infer<'_> {
    /// The ranges with run-time ends the top level writes, by the globals that hold them.
    pub(super) fn top_written(&self) -> Vec<(cpl_ty::ty::BodyRange, super::RangeInfo)> {
        let mut top: Vec<_> = (self.sticky.ranges.iter())
            .filter(|(r, _)| r.owner == cpl_ty::ty::BodyOf::Top)
            .map(|(r, i)| (*r, i.clone()))
            .collect();
        top.sort_by_key(|(r, _)| (r.copy, r.n));
        top
    }
    /// The top level's answer read by a later body: the ranges and the domains its `let`s
    /// wrote, axes (`[0..n]`) and a value's fresh ones (`t`'s `Pre`), which a global's type may
    /// name, each by the globals that hold its ends, and the lambdas it made, which a global
    /// may hold.
    pub(super) fn read_top(&mut self, top: &TopRead) {
        self.sticky.ranges.extend(top.ranges.iter().cloned());
        self.sticky.top_lets.extend(top.lets.iter().copied());
        let doms: Vec<_> = (top.domains.iter())
            .filter(|(k, _)| self.sticky.domains.get(k).is_none())
            .cloned()
            .collect();
        for (k, _) in &doms {
            if !self
                .sticky
                .dom_rows
                .iter()
                .any(|r| r.for_ == cpl_ty::ty::Ty::Dom(k.clone()))
            {
                self.sticky.dom_rows.extend(self.items.dom_rows(k));
            }
        }
        self.sticky.domains.extend(doms);
        // A global may hold a lambda the top level made, which a body may call.
        for (id, l) in &top.lambdas {
            self.sticky.lambdas.entry(*id).or_insert_with(|| l.clone());
        }
    }
}
