//! What check answers of one body or context copy link reaches, each checked alone.

use super::*;

/// A binding can constrain an integer value or the keys of a sequence.
/// Integer ranges include both ends. Key intervals exclude the upper end.
#[derive(Clone, Copy, PartialEq)]
pub enum LetFact {
    Integer(i64, i64),
    Keys(i128, i128),
}

impl Env {
    pub(super) fn range_cell(
        &self,
        lo: Option<VarRef>,
        hi: Option<VarRef>,
    ) -> Option<cpl_ty::ty::IntCell> {
        let min = self.let_ranges.get(&lo?)?.0;
        let max = self.let_ranges.get(&hi?)?.1;
        cpl_ty::ty::IntCell::for_bounds(min, max)
    }

    pub(super) fn keep_fact(&mut self, v: VarRef, fact: LetFact) {
        match fact {
            LetFact::Integer(lo, hi) => {
                self.let_ranges.insert(v, (lo, hi));
            }
            LetFact::Keys(lo, hi) => {
                self.held.view_keys.insert(v, (lo, hi));
            }
        }
    }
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
    /// The domains its body declares or settles, each by its key.
    pub domains: Vec<(DomId, super::DomInfo)>,
    /// The top level's: the ranges with run-time ends it writes, which a global's type may name.
    pub ranges: Vec<(cpl_ty::ty::BodyRange, super::RangeInfo)>,
    /// The top level's: what each top-level `let` is known to hold (R04.4.24).
    pub lets: Vec<(cpl_ty::ty::TopValueId, LetFact)>,
    /// The arrays it binds the input alone can fill (R03.1.9), each measured at the input
    /// bounds: E0904 against the judge's memory is said of them, not by the check.
    pub peaks: Vec<Peak>,
}

/// One array's peak at the input bounds, where its `let` binds it (R03.1.9).
#[derive(Clone, PartialEq, Debug)]
pub struct Peak {
    pub at: SourceId,
    pub name: String,
    pub bytes: u128,
}

/// What a body checked after the top level reads of the top level's answer (`read_top`): its own
/// answer, so a top-level edit that leaves these equal checks no body again.
#[derive(Clone, Default, PartialEq)]
pub struct TopRead {
    pub ranges: Vec<(cpl_ty::ty::BodyRange, super::RangeInfo)>,
    pub domains: Vec<(DomId, super::DomInfo)>,
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
    pub lets: Vec<(cpl_ty::ty::TopValueId, LetFact)>,
}

impl BodyAnswer {
    /// What the check said of it, and E0904 at each array over `judge`'s memory (R03.1.9).
    pub fn said(&self, judge: Option<&cpl_base::build::Judge>) -> Vec<Msg> {
        let mut out = self.msgs.clone();
        let Some(judge) = judge else { return out };
        let (mb, limit) = (judge.memory_mb, u128::from(judge.memory_mb) << 20);
        for p in self.peaks.iter().filter(|p| p.bytes > limit) {
            // A peak one byte past the limit must not display as fitting it.
            let size = format!("{} MB", p.bytes.div_ceil(1 << 20));
            let array = format!("`{}` {size}", p.name);
            let row = cpl_diag::msgs::check::MEMORY_OVER_PROFILE;
            let text = row.say(&[&size, &mb, &judge.name, &array]);
            out.push(Msg::at(p.at.clone(), Msg::verdict(row.code(), text)));
        }
        out
    }
    /// What every later body reads of this top level's answer: its domains. A body reads the
    /// lambdas, ranges and known `let` values of each top-level value it names
    /// ([`Self::value_read`]), so a new one reruns no other.
    pub fn top_read(&self) -> TopRead {
        let keyed = |v: &VarRef| match v {
            VarRef::Global(g) => match self.typed.locals.get(*g).and_then(|l| l.binds) {
                Some(t) => VarRef::Named(cpl_ty::ty::Named::Top(t)),
                None => *v,
            },
            VarRef::Local(_) | VarRef::Named(_) => *v,
        };
        let domains = (self.domains.iter())
            .filter(|(_, i)| !i.undeclared())
            .map(|(k, i)| {
                let (lo, len) = (keyed(&i.lo), keyed(&i.len));
                (
                    k.clone(),
                    super::DomInfo {
                        lo,
                        len,
                        ..i.clone()
                    },
                )
            })
            .collect();
        TopRead {
            domains,
            ..TopRead::default()
        }
    }
    /// What a body naming a top-level value of type `ty` reads of this answer: the lambdas the
    /// type names, through their own types and fn groups too (items.md I4c).
    pub fn value_read(&self, t: cpl_ty::ty::TopValueId, ty: &Ty) -> TopRead {
        let (mut todo, mut ranges) = (Vec::new(), Vec::new());
        named_lambdas(cpl_ty::walk::Part::Ty(ty), &mut todo);
        named_ranges(cpl_ty::walk::Part::Ty(ty), &mut ranges);
        let mut seen = std::collections::BTreeMap::new();
        while let Some(id) = todo.pop() {
            let Some((_, l)) = self.lambdas.iter().find(|(k, _)| *k == id) else {
                continue;
            };
            if seen.insert(id, l.clone()).is_some() {
                continue;
            }
            todo.extend(l.group.iter().copied());
            for x in l.params.iter().chain([&l.ret]).chain(&l.yields) {
                named_lambdas(cpl_ty::walk::Part::Ty(x), &mut todo);
                named_ranges(cpl_ty::walk::Part::Ty(x), &mut ranges);
            }
        }
        TopRead {
            ranges: (self.ranges.iter())
                .filter(|(r, _)| ranges.contains(r))
                .cloned()
                .collect(),
            domains: Vec::new(),
            lambdas: seen.into_iter().collect(),
            lets: self.lets.iter().filter(|(k, _)| *k == t).copied().collect(),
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

/// The ranges a body writes that a type names, into `out`.
fn named_ranges(p: cpl_ty::walk::Part<'_>, out: &mut Vec<cpl_ty::ty::BodyRange>) {
    match p {
        cpl_ty::walk::Part::Ty(Ty::RangeOf(cpl_ty::ty::RangeRef::Body(r))) => out.push(*r),
        cpl_ty::walk::Part::Ty(t) => t.each_part(&mut |p| named_ranges(p, out)),
        cpl_ty::walk::Part::Set(_) => {}
    }
}

/// The lambdas a type or set names, a closed set's members too, into `out`.
fn named_lambdas(p: cpl_ty::walk::Part<'_>, out: &mut Vec<LambdaId>) {
    let clo = |c: &cpl_ty::ty::CloRef, out: &mut Vec<LambdaId>| {
        if let cpl_ty::ty::CloRef::Lambda(id, ..) = c {
            out.push(*id);
        }
        c.each_part(&mut |p| named_lambdas(p, out));
    };
    match p {
        cpl_ty::walk::Part::Ty(Ty::Clo(c)) => clo(c, out),
        cpl_ty::walk::Part::Ty(t) => t.each_part(&mut |p| named_lambdas(p, out)),
        cpl_ty::walk::Part::Set(cpl_ty::ty::SetTy::Closed(ms)) => {
            for m in ms {
                match m {
                    cpl_ty::ty::Member::Clo(c) => clo(c, out),
                    cpl_ty::ty::Member::Sub(s) => named_lambdas(cpl_ty::walk::Part::Set(s), out),
                }
            }
        }
        cpl_ty::walk::Part::Set(_) => {}
    }
}

/// A context copy a body asks for: fn `id` checked under the `with` frames around the call.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyAsk {
    pub(super) id: FnId,
    pub(super) k: u64,
    pub(super) frames: Vec<CtxFrame>,
    pub(super) key: Vec<CtxSetting>,
    pub(super) checks: Option<Keeps>,
    /// Positions of the optional mutable parameters supplied by this call, in declaration order.
    pub(super) passed: Vec<usize>,
}

impl CopyAsk {
    /// The fn and the copy it is checked as.
    pub fn copy(&self) -> (FnId, u64) {
        (self.id, self.k)
    }
    /// The checks its body keeps where they are not the build's (`uses checks`).
    pub fn checks(&self) -> Option<Keeps> {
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
            .map(|c| c.only(reaches).against(build))
            .filter(|c| !c.as_built());
        if checks == self.checks {
            return Some(self.clone());
        }
        if self.passed.is_empty() && self.frames.is_empty() && checks.is_none() {
            return None;
        }
        let mut key = body_key(items.f(self.id));
        key.checks = checks;
        key.frames = self.key.clone();
        Some(CopyAsk {
            k: copy_of(&key, &self.frames, &self.passed),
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
    copy_request(items, m, &ask.frames, ask.checks, &ask.passed, |n| {
        names.named(items.f(m).module, items.sym(n)?)
    })
}

/// Calls and trait dispatch must derive the same copy from the same settings.
/// Frames arrive innermost first, or already reduced to one value per field.
fn copy_request(
    items: &dyn Items,
    id: FnId,
    around: &[CtxFrame],
    checks: Option<Keeps>,
    passed: &[usize],
    named: impl Fn(&str) -> Option<Named>,
) -> Option<CopyAsk> {
    let f = items.f(id);
    let used: Vec<_> = f
        .uses
        .iter()
        .filter_map(|n| match named(n) {
            Some(Named::Context(c)) => Some(c),
            _ => None,
        })
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut frames: Vec<_> = around
        .iter()
        .filter(|x| used.contains(&x.ctx) && seen.insert((items.context_place(x.ctx), &x.field)))
        .cloned()
        .collect();
    let checks = checks.filter(|_| f.uses.iter().any(|n| stmt::is_checks(n)));
    if passed.is_empty() && frames.is_empty() && checks.is_none() {
        return None;
    }
    frames.sort_by(|a, b| {
        (items.context_place(a.ctx), &a.field).cmp(&(items.context_place(b.ctx), &b.field))
    });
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
        id,
        k: copy_of(&key, &frames, passed),
        passed: passed.to_vec(),
        frames,
        key: key.frames,
        checks,
    })
}

impl Infer<'_> {
    /// A trait's fn's copy has each impl's checked under the same values; lower pairs them.
    pub(crate) fn ctx_copy(&mut self, id: FnId) -> u64 {
        self.call_copy(id, &[])
    }

    pub(super) fn call_copy(&mut self, id: FnId, passed: &[usize]) -> u64 {
        let around: Vec<CtxFrame> = self.b.env.frames.iter().rev().cloned().collect();
        let k = self.copy_under(id, &around, passed);
        let f = self.items.f(id);
        if let (Some(Owner::Trait(t)), true) = (f.owner, k != 0) {
            for im in live_impls(self.items, t) {
                if let Some(m) = self.method_in(&im.methods, &f.name) {
                    self.copy_under(m, &around, passed);
                }
            }
        }
        k
    }
    /// The copy of `id` checked under the innermost of `around` that it `uses`, and under the
    /// checks kept here where it `uses checks` and they are not the build's, or 0 for none.
    fn copy_under(&mut self, id: FnId, around: &[CtxFrame], passed: &[usize]) -> u64 {
        let checks = self.sticky.checks_kept;
        let module = self.items.f(id).module;
        let Some(ask) = copy_request(
            self.items,
            id,
            around,
            (!checks.as_built()).then_some(checks),
            passed,
            |n| self.named(module, n),
        ) else {
            return 0;
        };
        let k = ask.k;
        if self.copies.ctx_made.insert(k) {
            self.copies.ctx_pending.push(ask);
        }
        k
    }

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
            domains: self.sticky.domains.since(before),
            ranges: Vec::new(),
            lets: Vec::new(),
            peaks: std::mem::take(&mut self.peaks),
        }
    }
    /// What this checker's one body gave sets, written out as it closed: the answer's adds.
    pub(super) fn own_adds(&mut self) -> cpl_ty::ty::SetAdds {
        cpl_ty::ty::SetAdds {
            calls: std::mem::take(&mut self.sticky.added),
            ..std::mem::take(&mut self.sticky.adds)
        }
    }
    pub(super) fn asked_copies(&mut self) -> Vec<CopyAsk> {
        std::mem::take(&mut self.copies.ctx_pending)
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
            .filter(|(r, _)| matches!(r.owner, cpl_ty::ty::BodyOf::Top(_)))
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
        for &(t, r) in &top.lets {
            self.sticky.top_lets.insert(t, r);
            self.b
                .env
                .keep_fact(VarRef::Named(cpl_ty::ty::Named::Top(t)), r);
        }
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
        for (_, i) in &doms {
            for end in [&i.lo, &i.len] {
                if let VarRef::Named(cpl_ty::ty::Named::Top(t)) = end {
                    self.load_top(*t, None);
                }
            }
        }
        self.sticky.domains.extend(doms);
        // A global may hold a lambda the top level made, which a body may call.
        for (id, l) in &top.lambdas {
            self.sticky.lambdas.entry(*id).or_insert_with(|| l.clone());
        }
    }
}
