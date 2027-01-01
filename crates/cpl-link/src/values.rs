//! Run-time values that types carry (the size of a domain) are passed here. A function that
//! needs the size of a domain it did not declare gets a hidden leading parameter for it; a
//! closure captures it when it is made. Needs settle by key, except for event points,
//! whose extra edges are selected by the trace job.
use crate::Made;
use cpl_base::msg::Msg;
use cpl_base::unbuilt::Unbuilt;
use cpl_ir::ir::*;
use cpl_ir::prog::{CTy, InstKey, Program};
use cpl_ir::whole::{Dom, DomValue};
use cpl_ty::ty::*;
use std::collections::{BTreeMap, BTreeSet};

/// A body with its hidden size parameters, its callees still in local order.
#[derive(PartialEq)]
pub struct Threaded {
    pub func: Func<CTy>,
    pub callees: Vec<InstKey>,
    pub hidden: Vec<(DomValue, usize)>,
    consts: Vec<cpl_base::ids::ItemNo>,
    top: usize,
}

impl Threaded {
    /// Library constants follow the file's slots in instance-local order.
    pub fn is_const(&self, g: usize) -> bool {
        g >= self.top
    }

    /// Map a global read by this body to the program slot carrying its facts.
    pub fn slot(&self, g: usize, globals: &BTreeMap<cpl_base::ids::ItemNo, usize>) -> usize {
        if self.is_const(g) {
            globals[&self.consts[g - self.top]]
        } else {
            g
        }
    }

    /// Gives a later stage's body the job's numbers, including any new member calls.
    pub fn number(
        &self,
        f: &mut Func<CTy>,
        callees: &[InstKey],
        index: &BTreeMap<InstKey, usize>,
        globals: &BTreeMap<cpl_base::ids::ItemNo, usize>,
    ) {
        let calls: Vec<_> = callees.iter().map(|k| index[k]).collect();
        let slots: Vec<_> = self.consts.iter().map(|c| globals[c]).collect();
        crate::linker::renumber(f, &calls, &slots, self.top);
    }
}

impl cpl_base::show::Show for Threaded {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("hidden", self.hidden.len());
        out.count("callees", self.callees.len());
    }
}

/// Read only after reach has ruled out unbounded instantiation. Main includes the job's
/// constant initializers, so its calls are handed their arguments in the job's numbering.
pub(crate) fn by_key(
    p: &mut Program,
    keys: &[InstKey],
    globals: &BTreeMap<cpl_base::ids::ItemNo, usize>,
    bodies: &dyn crate::Reachable,
) {
    p.hidden.resize_with(keys.len(), Vec::new);
    for (i, k) in keys.iter().enumerate() {
        let t = match bodies.threaded(k) {
            Ok(t) => t,
            Err(e) => {
                p.errors.push(*e);
                return;
            }
        };
        p.hidden[i] = t.hidden.clone();
        if i != p.main {
            let mut f = t.func.clone();
            t.number(&mut f, &t.callees, &p.index, globals);
            p.insts[i] = f;
        }
    }
    if !p.hidden[p.main].is_empty() || rewrite(p, p.main, |rw, body| rw.block(body)) {
        p.errors.push(Msg::internal(
            "a domain's size is needed where the domain is not in scope",
        ));
    }
}

/// Hands every instance the domain sizes it and what it calls need. `shown` adds, per
/// instance, the instances its event points show (`events::shown_by`).
pub(crate) fn thread_values(p: &mut Program, shown: Option<Vec<BTreeSet<usize>>>) {
    let uses: Vec<Uses> = (p.insts.iter()).map(|f| Uses::of(&f.body)).collect();
    let bad = uses.iter().position(|u| u.bad);
    let (direct, mut calls): (Vec<_>, Vec<BTreeSet<usize>>) = (uses.into_iter())
        .map(|u| {
            (
                u.doms,
                u.calls
                    .into_iter()
                    .chain(u.clos.iter().map(|k| p.index[k]))
                    .collect(),
            )
        })
        .unzip();
    if let Some(shown) = shown {
        calls
            .iter_mut()
            .zip(shown)
            .for_each(|(js, ev)| js.extend(ev));
    }
    if let Some(i) = bad {
        let func = p.insts[i].shown.clone();
        p.errors
            .push(Unbuilt::DomainTypeArg { func, domain: None }.into());
        return;
    }
    let needs = needs(p, &direct, &calls);
    if !needs[p.main].is_empty() {
        p.errors.push(Msg::internal(
            "a domain's size is needed where the domain is not in scope",
        ));
        return;
    }
    p.hidden = hidden(p, &needs);
    for i in 0..p.insts.len() {
        if rewrite(p, i, |rw, body| rw.block(body)) {
            p.errors.push(Msg::internal(
                "a domain's size is used in a fn that neither declares it nor is handed it",
            ));
        }
    }
}

/// Hands each event call `events::add_events` placed the domain sizes its instance takes, as
/// `thread_values` hands every other call.
pub(crate) fn hand_events(p: &mut Program) {
    for i in 0..p.insts.len() {
        if rewrite(p, i, |rw, body| rw.events(body)) {
            p.errors.push(Msg::internal(
                "a domain's size an event shows is used in a fn that neither declares it nor is handed it",
            ));
        }
    }
}

/// What each instance must be handed: what it or anything it calls uses, less what it can
/// read itself.
fn needs(
    p: &Program,
    direct: &[BTreeSet<DomValue>],
    calls: &[BTreeSet<usize>],
) -> Vec<BTreeSet<DomValue>> {
    let mut needs: Vec<BTreeSet<DomValue>> = vec![BTreeSet::new(); p.insts.len()];
    loop {
        let mut changed = false;
        for i in 0..p.insts.len() {
            let mut want: BTreeSet<DomValue> = direct[i].clone();
            for j in &calls[i] {
                want.extend(needs[*j].iter().cloned());
            }
            let key = &p.insts[i].key;
            want.retain(|d| own_place(&p.domains, &p.global_rows, key, d.clone()).is_none());
            if want != needs[i] {
                needs[i] = want;
                changed = true;
            }
        }
        if !changed {
            return needs;
        }
    }
}

/// Adds each instance's hidden parameters: they come first, and count as captures, since a
/// closure holds them. Per instance, each value with the local it arrives in.
fn hidden(p: &mut Program, needs: &[BTreeSet<DomValue>]) -> Vec<Vec<(DomValue, usize)>> {
    let mut hidden = Vec::new();
    for (f, need) in p.insts.iter_mut().zip(needs) {
        hidden.push(hide(f, need));
    }
    hidden
}

/// Gives `f` a leading param for each value of `need`, counted as a capture since a closure
/// holds it; each value with the local it arrives in.
fn hide(f: &mut Func<CTy>, need: &BTreeSet<DomValue>) -> Vec<(DomValue, usize)> {
    let mut hs = Vec::new();
    for (at, d) in need.iter().enumerate() {
        f.locals.push(CTy::Int);
        let l = f.locals.len() - 1;
        f.params.insert(at, (l, Mode::Read));
        hs.push((d.clone(), l));
    }
    f.n_captures += hs.len();
    hs
}

/// Runs `go` over instance `i`'s body; whether it asked a size it has no source for.
fn rewrite(p: &mut Program, i: usize, go: impl FnOnce(&mut Rw, &mut [Stmt<CTy>])) -> bool {
    let mut body = std::mem::take(&mut p.insts[i].body);
    let sz = InProgram { p, me: i };
    let mut rw = Rw {
        sz: &sz,
        no_source: false,
    };
    go(&mut rw, &mut body);
    let no_source = rw.no_source;
    p.insts[i].body = body;
    no_source
}

/// One step of instance `m`'s needs, the per-key `thread_values`: what its body uses and
/// what the instances it calls or makes a closure of need, less what it reads itself. `None`
/// where it asks the size of a type that is not a domain.
pub fn needs_one(
    m: &Made,
    rows: &[GlobalRow],
    mut callee: impl FnMut(&InstKey) -> BTreeSet<DomValue>,
) -> Option<BTreeSet<DomValue>> {
    let Some(i) = &m.inst else {
        return Some(BTreeSet::new());
    };
    let u = Uses::of(&i.func.body);
    if u.bad {
        return None;
    }
    let mut want = u.doms;
    (u.calls.iter()).for_each(|j| want.extend(callee(&i.callees[*j])));
    u.clos.iter().for_each(|k| want.extend(callee(k)));
    want.retain(|d| own_place(&m.domains, rows, &i.func.key, d.clone()).is_none());
    Some(want)
}

/// Instance `m`'s body, in its own numbers, handed the sizes `mine` (its `needs_one`) as
/// leading params, with each call and closure it makes handed what `needs` says its callee
/// takes; an error where it reads a size it has no source for.
pub fn thread_one(
    m: &Made,
    rows: &[GlobalRow],
    mine: &BTreeSet<DomValue>,
    needs: &dyn Fn(&InstKey) -> BTreeSet<DomValue>,
) -> Option<Result<Threaded, Msg>> {
    let i = m.inst.as_ref()?;
    let mut f = i.func.clone();
    let hs = hide(&mut f, mine);
    let sz = ByKey {
        m,
        rows,
        mine: hs,
        callees: &i.callees,
        needs,
    };
    let mut rw = Rw {
        sz: &sz,
        no_source: false,
    };
    rw.block(&mut f.body);
    Some(match rw.no_source {
        true => Err(Msg::internal(
            "a domain's size is used in a fn that neither declares it nor is handed it",
        )),
        false => Ok(Threaded {
            func: f,
            hidden: sz.mine,
            callees: i.callees.clone(),
            consts: i.consts.clone(),
            top: i.top,
        }),
    })
}

/// One instance made by its key: its callees by key and the needs each one has.
struct ByKey<'a> {
    m: &'a Made,
    rows: &'a [GlobalRow],
    mine: Vec<(DomValue, usize)>,
    callees: &'a [InstKey],
    needs: &'a dyn Fn(&InstKey) -> BTreeSet<DomValue>,
}
impl Sizes for ByKey<'_> {
    fn mine(&self) -> &[(DomValue, usize)] {
        &self.mine
    }
    fn own_place(&self, d: DomValue) -> Option<Place> {
        let key = &self.m.inst.as_ref()?.func.key;
        own_place(&self.m.domains, self.rows, key, d)
    }
    fn handed(&self, j: usize) -> Vec<DomValue> {
        self.closure(&self.callees[j])
    }
    fn closure(&self, k: &InstKey) -> Vec<DomValue> {
        (self.needs)(k).into_iter().collect()
    }
}

/// Where instance `key` can read a domain's value without being handed it.
fn own_place(
    doms: &BTreeMap<DomId, Dom>,
    rows: &[GlobalRow],
    key: &FuncKey,
    v: DomValue,
) -> Option<Place> {
    use cpl_ir::whole::VarRef;
    let (DomValue::Len(d) | DomValue::Lo(d)) = &v;
    let dom = doms.get(d)?;
    let var = match v {
        DomValue::Len(_) => dom.len,
        DomValue::Lo(_) => dom.lo,
    };
    // A body checked by key names a fresh domain's end slot by its key (`Named::Top`).
    let var = match var {
        VarRef::Named(cpl_ir::whole::Named::Top(t)) => (rows.iter())
            .position(|r| r.binds == Some(t))
            .map_or(var, VarRef::Global),
        var => var,
    };
    match var {
        // A top-level domain of the file is one shared variable. One inside a block is not: a loop makes a new one.
        VarRef::Global(g) if dom.owner.is_none() => {
            let whole = matches!(key, FuncKey::Main | FuncKey::Case);
            (whole || rows.get(g).is_some_and(|x| x.top)).then_some(Place::Global(g))
        }
        VarRef::Global(_) | VarRef::Named(_) => None,
        VarRef::Local(l) => dom.declared_in(key).then_some(Place::Local(l)),
    }
}

/// What one instance's body reads: the domain values it uses, the instances it calls or makes
/// a closure of, and whether it asks the size of a type that is not a domain.
#[derive(Default)]
struct Uses {
    doms: BTreeSet<DomValue>,
    calls: BTreeSet<usize>,
    clos: BTreeSet<InstKey>,
    bad: bool,
}

impl Uses {
    fn of(body: &[Stmt<CTy>]) -> Uses {
        let mut u = Uses::default();
        u.block(body);
        u
    }

    fn args(&mut self, args: &[Arg<CTy>]) {
        for a in args {
            if let Arg::Value(v) = a {
                self.ex(v);
            }
        }
    }

    fn ex(&mut self, e: &Expr<CTy>) {
        match &e.kind {
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Kept(gen, ..) => match *gen {},
            EK::DomLen(CTy::Dom(d)) => {
                self.doms.insert(DomValue::Len(d.clone()));
            }
            EK::DomLo(CTy::Dom(d)) => {
                self.doms.insert(DomValue::Lo(d.clone()));
            }
            EK::DomLen(_) => self.bad = true,
            EK::MakeStruct(xs) => xs.iter().for_each(|x| self.ex(x)),
            EK::MakeClosure(xs) => {
                if let CTy::Clo(k) = &e.ty {
                    self.clos.insert((**k).clone());
                }
                xs.iter().for_each(|x| self.ex(x));
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.ex(x),
            EK::Intr(_, args, _) => self.args(args),
            EK::Call(t, args, _) => {
                if let Target::Inst(j) = t {
                    self.calls.insert(*j);
                }
                self.args(args);
            }
            EK::CallValue(c, args, _) => {
                self.ex(c);
                self.args(args);
            }
            EK::Int(..)
            | EK::TypeValue(..)
            | EK::F64(..)
            | EK::Bool(..)
            | EK::Unit
            | EK::Copy(..)
            | EK::Move(..)
            | EK::Pass(..)
            | EK::AddrOf(..)
            | EK::Lent(..)
            | EK::Text(..)
            | EK::Tag(..)
            | EK::DomLo(_)
            | EK::DomHeld(..)
            | EK::DomCounted(..)
            | EK::HasBound(..) => {}
        }
    }

    fn block(&mut self, b: &[Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                    self.ex(e)
                }
                Stmt::Check { cond, .. } => self.ex(cond),
                Stmt::If(c, a, b2) => {
                    self.ex(c);
                    self.block(a);
                    self.block(b2);
                }
                Stmt::Loop(a, b2, _) => {
                    self.block(a);
                    self.block(b2);
                }
                Stmt::Switch(c, arms) => {
                    self.ex(c);
                    arms.iter().for_each(|a| self.block(a));
                }
                Stmt::Yield(e) => self.ex(e),
                Stmt::Region {
                    target, args, body, ..
                } => {
                    if let Target::Inst(j) = target {
                        self.calls.insert(*j);
                    }
                    self.args(args);
                    self.block(body);
                }
                Stmt::Break
                | Stmt::Continue
                | Stmt::Return(None)
                | Stmt::LendOut(..)
                | Stmt::Drop(..)
                | Stmt::Event(..)
                | Stmt::Fact(..) => {}
            }
        }
    }
}

/// Rewrites one instance's body: each domain size read becomes the place it is handed in or
/// declared, and each call and closure gets the sizes its callee takes first.
/// What handing an instance's body its domain sizes reads: the sizes it is handed, each with
/// the local it arrives in, where it reads one it is not handed, the sizes each callee takes,
/// and a closure member's number in the body's numbering.
pub(crate) trait Sizes {
    fn mine(&self) -> &[(DomValue, usize)];
    fn own_place(&self, d: DomValue) -> Option<Place>;
    fn handed(&self, j: usize) -> Vec<DomValue>;
    fn closure(&self, k: &InstKey) -> Vec<DomValue>;
}

/// Instance `me` of a program whose hidden params are threaded, by the program's numbers.
struct InProgram<'p> {
    p: &'p Program,
    me: usize,
}
impl Sizes for InProgram<'_> {
    fn mine(&self) -> &[(DomValue, usize)] {
        &self.p.hidden[self.me]
    }
    fn own_place(&self, d: DomValue) -> Option<Place> {
        let p = self.p;
        own_place(&p.domains, &p.global_rows, &p.insts[self.me].key, d)
    }
    fn handed(&self, j: usize) -> Vec<DomValue> {
        self.p.hidden[j].iter().map(|(d, _)| d.clone()).collect()
    }
    fn closure(&self, k: &InstKey) -> Vec<DomValue> {
        self.handed(self.p.index[k])
    }
}

struct Rw<'a> {
    sz: &'a dyn Sizes,
    /// Set when a size is asked for and neither handed in nor declared here.
    no_source: bool,
}

impl Rw<'_> {
    fn size(&mut self, d: DomValue) -> Expr<CTy> {
        let place = match self.sz.mine().iter().find(|(x, _)| *x == d) {
            Some((_, l)) => Some(Place::Local(*l)),
            None => self.sz.own_place(d),
        };
        let kind = place.map(EK::Copy).unwrap_or_else(|| {
            self.no_source = true;
            EK::Int(0)
        });
        Expr {
            site: 0,
            kind,
            ty: CTy::Int,
        }
    }

    fn handed(&mut self, j: usize) -> Vec<Expr<CTy>> {
        let sz = self.sz;
        self.sizes(sz.handed(j))
    }

    fn sizes(&mut self, ds: Vec<DomValue>) -> Vec<Expr<CTy>> {
        ds.into_iter().map(|d| self.size(d)).collect()
    }

    fn args(&mut self, args: &mut [Arg<CTy>]) {
        for a in args {
            if let Arg::Value(v) = a {
                self.ex(v);
            }
        }
    }

    /// Puts the sizes instance `j` takes before `args`.
    fn hand(&mut self, j: usize, args: &mut Vec<Arg<CTy>>) {
        let mut all: Vec<Arg<CTy>> = self.handed(j).into_iter().map(Arg::Value).collect();
        all.append(args);
        *args = all;
    }

    fn ex(&mut self, e: &mut Expr<CTy>) {
        let ty = e.ty.clone();
        match &mut e.kind {
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Kept(gen, ..) => match *gen {},
            EK::DomLen(CTy::Dom(d)) => *e = self.size(DomValue::Len(d.clone())),
            EK::DomLo(CTy::Dom(d)) => *e = self.size(DomValue::Lo(d.clone())),
            // A type that is not a domain is its own integers.
            EK::DomLo(_) => e.kind = EK::Int(0),
            EK::MakeStruct(xs) => xs.iter_mut().for_each(|x| self.ex(x)),
            EK::MakeClosure(xs) => {
                xs.iter_mut().for_each(|x| self.ex(x));
                if let CTy::Clo(k) = &ty {
                    let sz = self.sz;
                    let mut all = self.sizes(sz.closure(k));
                    all.append(xs);
                    *xs = all;
                }
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.ex(x),
            EK::Intr(_, args, _) => self.args(args),
            EK::Call(t, args, _) => {
                self.args(args);
                if let Target::Inst(j) = t {
                    self.hand(*j, args);
                }
            }
            EK::CallValue(c, args, _) => {
                self.ex(c);
                self.args(args);
            }
            EK::Int(..)
            | EK::TypeValue(..)
            | EK::F64(..)
            | EK::Bool(..)
            | EK::Unit
            | EK::Copy(..)
            | EK::Move(..)
            | EK::Pass(..)
            | EK::AddrOf(..)
            | EK::Lent(..)
            | EK::Text(..)
            | EK::Tag(..)
            | EK::DomLen(_)
            | EK::DomHeld(..)
            | EK::DomCounted(..)
            | EK::HasBound(..) => {}
        }
    }

    /// Only the calls in event points'.
    fn events(&mut self, b: &mut [Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Event(ev) => ev.vals.iter_mut().for_each(|x| self.ex(x)),
                Stmt::If(_, a, b2) | Stmt::Loop(a, b2, _) => {
                    self.events(a);
                    self.events(b2);
                }
                Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| self.events(a)),
                Stmt::Region { body, .. } => self.events(body),
                Stmt::Let(..)
                | Stmt::Assign(..)
                | Stmt::Expr(..)
                | Stmt::Break
                | Stmt::Continue
                | Stmt::Return(..)
                | Stmt::Check { .. }
                | Stmt::Yield(..)
                | Stmt::LendOut(..)
                | Stmt::Drop(..)
                | Stmt::Fact(..) => {}
            }
        }
    }

    fn block(&mut self, b: &mut [Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                    self.ex(e)
                }
                Stmt::Check { cond, .. } => self.ex(cond),
                Stmt::If(c, a, b2) => {
                    self.ex(c);
                    self.block(a);
                    self.block(b2);
                }
                Stmt::Loop(a, b2, _) => {
                    self.block(a);
                    self.block(b2);
                }
                Stmt::Switch(c, arms) => {
                    self.ex(c);
                    arms.iter_mut().for_each(|a| self.block(a));
                }
                Stmt::Yield(e) => self.ex(e),
                Stmt::Region {
                    target, args, body, ..
                } => {
                    self.args(args);
                    if let Target::Inst(j) = target {
                        self.hand(*j, args);
                    }
                    self.block(body);
                }
                Stmt::Break
                | Stmt::Continue
                | Stmt::Return(None)
                | Stmt::LendOut(..)
                | Stmt::Drop(..)
                | Stmt::Event(..)
                | Stmt::Fact(..) => {}
            }
        }
    }
}
