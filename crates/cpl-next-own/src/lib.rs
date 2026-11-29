//! Ownership: what each instance link made reads, writes and holds, and which passed places
//! are copies (spec chapter 5, R7, R9, R10, R12). Before link, `lent` decides which values are
//! lent rather than moved, since link keys an instance by those marks; lowering makes none.
//!
//! A fn's summary names the places it touches: top-level bindings and its own parameters,
//! with the field path kept, so `p.a` and `p.b` do not overlap (R05.8.1). A call through a
//! function value is the join of the closures its set can hold; a set that is a parameter
//! of the fn stays symbolic in the summary and is filled in at each call.
use cpl_next_decls::views::Signatures;
use cpl_next_ir::ir::{sets, Arg, Expr, Func, FuncKey, GlobalDecl, Place, Site, Stmt, Target, EK};
use cpl_next_ir::prog::{CTy, Program};
use cpl_next_ir::ty::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
mod drops;
mod escape;
pub use drops::expand_calls;
mod inst;
mod lent;
mod pointers;

/// The variable a place starts at: a top-level one, or a local of the instance.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Root {
    Global(usize),
    Local(usize),
}
/// A variable and a path under it. An element at a computed key is the whole container; one at
/// a literal key is apart from the container's other literal keys (R05.8.2).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Pl {
    pub root: Root,
    pub path: Vec<Step>,
}
impl Pl {
    fn whole(root: Root) -> Pl {
        Pl { root, path: vec![] }
    }
}
/// One step under a variable: a field, or an element at a literal key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Step {
    Field(usize),
    Key(i64),
    /// An element at the key a local holds: apart from another only where the walk knows the
    /// two keys differ (`if i != j`, R05.8.2).
    At(Root),
}
/// A summary through a call that recurses on a field (`Desc<Desc<T>>`'s `lt` calling `T`'s) would
/// name ever deeper places; past this depth it names the place holding them, which overlaps all.
fn overlap(a: &Pl, b: &Pl) -> bool {
    let same = |x: &Step, y: &Step| x == y || matches!((x, y), (Step::At(_), _) | (_, Step::At(_)));
    a.root == b.root && a.path.iter().zip(&b.path).all(|(x, y)| same(x, y))
}
/// Whether `a` and `b` are elements at keys the walk knows differ: `ne` holds the pairs of
/// locals a condition proved unequal.
fn apart(ne: &[(Root, Root)], a: &Pl, b: &Pl) -> bool {
    let first = a.path.iter().zip(&b.path).find(|(x, y)| x != y);
    match first {
        Some((Step::At(x), Step::At(y))) => ne.contains(&(*x, *y)) || ne.contains(&(*y, *x)),
        _ => false,
    }
}

#[derive(Default, Clone, PartialEq, Debug)]
struct Fx {
    reads: BTreeSet<Pl>,
    writes: BTreeSet<Pl>,
    /// Lent to something that is still running when this fn yields or lends.
    held: BTreeSet<Pl>,
    /// Cells lent by a lender's region (`mut a[i]`), so a second one is a second lend (R05.8.2).
    cells: BTreeSet<Pl>,
    /// Function values it calls whose set is a parameter of the fn.
    calls: std::collections::HashSet<SetTy>,
    /// It yields a value that borrows its own locals, so a walk's item lends from the walk.
    yields_own: bool,
}
impl Fx {
    fn add(&mut self, o: &Fx) {
        self.reads.extend(o.reads.iter().cloned());
        self.writes.extend(o.writes.iter().cloned());
        self.held.extend(o.held.iter().cloned());
        self.cells.extend(o.cells.iter().cloned());
        self.calls.extend(o.calls.iter().cloned());
        self.yields_own |= o.yields_own;
    }
}

/// Settles each place passed to a call (`EK::Pass`) in the linked program: a copy taken in its
/// turn where ownership found the call also writes it (R4), else a view from the call's start
/// (R11) or a read. Then marks the params each instance reads in place (`Func::views`), and
/// places every release (`Func::drops`, `Stmt::Drop`).
pub(crate) fn place_copies(p: &mut Program, copies: &BTreeSet<(usize, Site)>) {
    for (i, f) in p.insts.iter_mut().enumerate() {
        Settle {
            locals: &mut f.locals,
            copy: |s: Site| copies.contains(&(i, s)),
            saved: HashMap::new(),
        }
        .block(&mut f.body);
    }
    let views: Vec<Vec<bool>> = p.insts.iter().map(|f| views(p, f)).collect();
    for (f, v) in p.insts.iter_mut().zip(views) {
        f.views = v;
    }
    drops::place(p);
    mark_moves(p);
}

/// The last read of an owned local's heap value moves it (R05.5.3): `EK::Move`. A local whose
/// address a closure or a lent slot holds, or a param the caller keeps, is only ever copied.
fn mark_moves(p: &mut Program) {
    // Per fn, its params the caller keeps: a `var` param is a lend and a viewed one is read
    // where the caller has it, so an argument passed to either is never moved.
    let kept: Vec<Vec<bool>> = (p.insts.iter())
        .map(|f| {
            (f.params.iter().zip(&f.views))
                .map(|(&(_, lent), &v)| lent || v)
                .collect()
        })
        .collect();
    let mut insts = std::mem::take(&mut p.insts);
    for f in &mut insts {
        let movable: Vec<bool> = (0..f.locals.len())
            .map(|l| {
                let kept = (f.params.iter().zip(&f.views))
                    .any(|(&(x, lent), &view)| x == l && (lent || view));
                let t = &f.locals[l];
                !kept
                    && !p.plain(t)
                    && !matches!(t, CTy::Lent(_) | CTy::Ref(_))
                    && !cpl_next_ir::ir::addressed(&f.body, l)
            })
            .collect();
        let mut last = Last::new(&f.body);
        moves_in(&mut f.body, &mut last, &movable, &kept);
    }
    p.insts = insts;
}
/// Marks the moves in `b`, its statements stepped through in `Last`'s order.
fn moves_in(b: &mut [Stmt<CTy>], last: &mut Last, movable: &[bool], kept: &[Vec<bool>]) {
    for s in b {
        last.stmt(s);
        let lasts: Vec<usize> = (last.here.iter())
            .copied()
            .filter(|&l| movable[l])
            .collect();
        match s {
            // C++ already moves a returned local.
            Stmt::Return(Some(e)) if matches!(e.kind, EK::Copy(Place::Local(_))) => {}
            Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                moves_expr(e, &lasts, kept)
            }
            _ => {}
        }
        match s {
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                moves_in(x, last, movable, kept);
                moves_in(y, last, movable, kept);
            }
            Stmt::Switch(_, arms) => arms
                .iter_mut()
                .for_each(|a| moves_in(a, last, movable, kept)),
            Stmt::Region { body, .. } => moves_in(body, last, movable, kept),
            _ => {}
        }
    }
}
fn moves_expr(e: &mut Expr<CTy>, lasts: &[usize], kept: &[Vec<bool>]) {
    match &mut e.kind {
        EK::Copy(Place::Local(l)) if lasts.contains(l) => e.kind = EK::Move(Place::Local(*l)),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
            xs.iter_mut().for_each(|x| moves_expr(x, lasts, kept))
        }
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => moves_expr(x, lasts, kept),
        EK::Call(t, xs, _) => {
            let keeps = match t {
                Target::Inst(f) => kept.get(*f).map_or(&[][..], |k| k.as_slice()),
                _ => &[],
            };
            for (k, a) in xs.iter_mut().enumerate() {
                if let Arg::Value(v) = a {
                    if !keeps.get(k).copied().unwrap_or(false) {
                        moves_expr(v, lasts, kept);
                    }
                }
            }
        }
        // A fn value called is read where it is (`canonicalize`), so only its args move.
        EK::Intr(_, xs, _) | EK::CallValue(_, xs, _) => {
            for a in xs {
                if let Arg::Value(v) = a {
                    moves_expr(v, lasts, kept);
                }
            }
        }
        _ => {}
    }
}
/// Which params the callee reads where the caller has them: nothing writes one and it has a
/// heap part, so passing it takes no copy (R1).
fn views(p: &Program, f: &Func<CTy>) -> Vec<bool> {
    (f.params.iter())
        .map(|(l, lent)| !lent && !sets(&f.body, *l) && !p.plain(&f.locals[*l]))
        .collect()
}
struct Settle<'a, C> {
    locals: &'a mut Vec<CTy>,
    copy: C,
    /// A passed place saved before a later operand ran, by site: the temporary its copy is in.
    saved: HashMap<Site, usize>,
}
impl<C: Fn(Site) -> bool> Settle<'_, C> {
    fn block(&mut self, b: &mut Vec<Stmt<CTy>>) {
        for mut st in std::mem::take(b) {
            if let Stmt::Let(t, e) = &mut st {
                if let EK::Pass(p, view, s) = &e.kind {
                    if *view && !(self.copy)(*s) {
                        continue;
                    }
                    if *view {
                        self.saved.insert(*s, *t);
                    }
                    e.kind = EK::Copy(p.clone());
                    b.push(st);
                    continue;
                }
            }
            let mut pre = Vec::new();
            self.stmt(&mut st, &mut pre);
            b.extend(pre);
            b.push(st);
        }
    }
    fn stmt(&mut self, st: &mut Stmt<CTy>, pre: &mut Vec<Stmt<CTy>>) {
        match st {
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Return(Some(e))
            | Stmt::Yield(e)
            | Stmt::Fact(e)
            | Stmt::Check { cond: e, .. } => self.expr(e, pre),
            Stmt::If(c, a, b) => {
                self.expr(c, pre);
                self.block(a);
                self.block(b);
            }
            Stmt::Loop(a, b, _) => {
                self.block(a);
                self.block(b);
            }
            Stmt::Switch(e, bs) => {
                self.expr(e, pre);
                bs.iter_mut().for_each(|b| self.block(b));
            }
            Stmt::Event(cpl_next_ir::ir::EventPoint { vals: xs, .. }) => {
                xs.iter_mut().for_each(|x| self.expr(x, pre))
            }
            Stmt::Region { args, body, .. } => {
                self.args(args, pre);
                self.block(body);
            }
            Stmt::Return(None)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Break
            | Stmt::Continue => {}
        }
    }
    fn args(&mut self, xs: &mut [Arg<CTy>], pre: &mut Vec<Stmt<CTy>>) {
        for a in xs {
            let Arg::Value(v) = a else { continue };
            match &v.kind {
                EK::Pass(p, true, s) if !(self.copy)(*s) => *a = Arg::View(p.clone()),
                EK::Pass(_, true, s) if self.saved.contains_key(s) => {
                    v.kind = EK::Copy(Place::Local(self.saved[s]));
                }
                _ => self.expr(v, pre),
            }
        }
    }
    fn expr(&mut self, e: &mut Expr<CTy>, pre: &mut Vec<Stmt<CTy>>) {
        if let EK::Pass(p, _, s) = &e.kind {
            let p = p.clone();
            e.kind = if (self.copy)(*s) {
                let t = self.locals.len();
                self.locals.push(e.ty.clone());
                let ty = e.ty.clone();
                pre.push(Stmt::Let(
                    t,
                    Expr {
                        site: 0,
                        kind: EK::Copy(p),
                        ty,
                    },
                ));
                EK::Copy(Place::Local(t))
            } else {
                EK::Copy(p)
            };
            return;
        }
        match &mut e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                xs.iter_mut().for_each(|x| self.expr(x, pre))
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x, pre),
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => self.args(xs, pre),
            EK::CallValue(c, xs, _) => {
                self.expr(c, pre);
                self.args(xs, pre);
            }
            _ => {}
        }
    }
}

pub use inst::{after, Bound, Owned};

/// What ownership found before link that its check after link reports: the generic fns'
/// verify errors, and the `@cache` rule's and the lender rule's findings on the bodies as
/// written.
pub struct Before {
    pub(crate) generic: Vec<cpl_next_ir::msg::Msg>,
    pub(crate) cache: Vec<cpl_next_ir::msg::Msg>,
}

/// Ownership before link (contract 4): marks what the generic fns lend (`lent`), since link
/// keys an instance by those marks, and checks the `@cache` rule and that every path through a
/// lender lends (R05.6.3) on the bodies as written.
/// `globals` is each lowered global; a lent mark goes on its type.
pub fn before(
    d: &dyn Signatures,
    funcs: &mut HashMap<FuncKey, Func<Ty>>,
    globals: &mut [GlobalDecl<Ty>],
    structs: &HashMap<StructId, Vec<Ty>>,
) -> Before {
    use cpl_next_ir::verify::{all, Stage};
    let mutable: Vec<bool> = globals.iter().map(|g| g.row.mutable).collect();
    let mut tys: Vec<Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    let mut generic = all(funcs.values(), Stage::Generic, &[], tys.len());
    generic.extend(cpl_next_ir::verify::fields(structs.values()));
    lent::mark(d, funcs, &mut tys, &mutable);
    for (g, t) in globals.iter_mut().zip(tys) {
        g.ty = t;
    }
    let mut cache = inst::cache_calls(d, funcs);
    // A trait's required method has no body to check; each impl's has its own.
    let bodied = |f: &&Func<Ty>| !f.key.decl().is_some_and(|g| d.f(g).bodiless());
    let mut fs: Vec<_> = funcs.values().filter(bodied).collect();
    fs.sort_by_key(|f| (f.line, &f.shown));
    cache.extend(escape::lenders_lend(fs));
    Before { generic, cache }
}

/// The parameters a call to `f` lends to its result, receiver first, from its signature: the
/// heap ones it declares `lends` (R05.6.1), else each whose type is a type parameter the result
/// type holds, and, for a result whose type is a type parameter, each that holds it: the result
/// may be a cell of it (R05.5.3).
fn lends(d: &dyn Signatures, f: FnId) -> BTreeSet<usize> {
    use cpl_next_decls::decls::SelfMode;
    use cpl_next_ir::ty::params_in;
    let fd = d.f(f);
    let mut held = BTreeSet::new();
    params_in(&fd.ret, &mut held);
    let recv = (fd.self_mode != SelfMode::None).then_some(fd.self_ty.as_ref());
    let tys: Vec<&Ty> = (recv.flatten().into_iter())
        .chain(fd.params.iter().map(|p| &p.ty))
        .collect();
    (tys.iter().enumerate())
        .filter(|(i, t)| match &fd.lends {
            Some(ls) => ls.contains(i) && !t.copied(&cpl_next_decls::fields::fields(d)),
            None => match (t, &fd.ret) {
                (Ty::Param(k), _) => held.contains(k),
                (_, Ty::Param(k)) => {
                    let mut ps = BTreeSet::new();
                    params_in(t, &mut ps);
                    ps.contains(k)
                }
                _ => false,
            },
        })
        .map(|(i, _)| i)
        .collect()
}

/// Where each local is read for the last time (R05.5.3): a statement that names it once, after
/// which no way on through the fn, round the loops it is in included, names it again. A
/// compound statement's own reads (an `if`'s condition, a region's arguments) are never last.
#[derive(Default)]
pub(crate) struct Last {
    /// Per statement, in the order the walks visit them, the locals it reads for the last time.
    lasts: Vec<BTreeSet<usize>>,
    next: usize,
    pub here: BTreeSet<usize>,
}
impl Last {
    pub fn new<T: Clone>(b: &[Stmt<T>]) -> Last {
        let mut lasts = vec![BTreeSet::new(); count(b)];
        let mut lets = BTreeMap::new();
        binds(b, &mut lets);
        live_block(b, 0, BTreeSet::new(), None, &lets, &mut lasts);
        Last {
            lasts,
            ..Last::default()
        }
    }
    /// Steps to `s`, the next statement of the walk: `here` is what it reads for the last time.
    pub fn stmt<T: Clone>(&mut self, _: &Stmt<T>) {
        self.here = self.lasts.get(self.next).cloned().unwrap_or_default();
        self.next += 1;
    }
}

/// How many statements `b` holds, nested ones included.
fn count<T>(b: &[Stmt<T>]) -> usize {
    b.iter()
        .map(|s| 1 + inner(s).iter().map(|b| count(b)).sum::<usize>())
        .sum()
}

/// The blocks a statement holds, in the order the walks visit them.
fn inner<T>(s: &Stmt<T>) -> Vec<&[Stmt<T>]> {
    match s {
        Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => vec![a, b],
        Stmt::Switch(_, arms) => arms.iter().map(|a| a.as_slice()).collect(),
        Stmt::Region { body, .. } => vec![body],
        _ => Vec::new(),
    }
}

/// Where a `break` and a `continue` go: the locals live there.
type Exits = (BTreeSet<usize>, BTreeSet<usize>);

/// The locals live before `b`, whose first statement is number `at`, given those live after it;
/// notes in `lasts` what each of its statements reads for the last time.
fn live_block<T: Clone>(
    b: &[Stmt<T>],
    at: usize,
    mut live: BTreeSet<usize>,
    exits: Option<&Exits>,
    lets: &Lets,
    lasts: &mut [BTreeSet<usize>],
) -> BTreeSet<usize> {
    let mut ats = Vec::with_capacity(b.len());
    let mut i = at;
    for s in b {
        ats.push(i);
        i += count(std::slice::from_ref(s));
    }
    for (s, i) in b.iter().zip(ats).rev() {
        live = live_stmt(s, i, live, exits, lets, lasts);
    }
    live
}

fn live_stmt<T: Clone>(
    s: &Stmt<T>,
    i: usize,
    after: BTreeSet<usize>,
    exits: Option<&Exits>,
    lets: &Lets,
    lasts: &mut [BTreeSet<usize>],
) -> BTreeSet<usize> {
    let head = |s: &Stmt<T>, mut live: BTreeSet<usize>| {
        let mut n = HashMap::new();
        uses(std::slice::from_ref(s), &mut n);
        live.extend(n.into_keys());
        live
    };
    match s {
        Stmt::Break => exits.map(|e| e.0.clone()).unwrap_or_default(),
        Stmt::Continue => exits.map(|e| e.1.clone()).unwrap_or_default(),
        Stmt::If(c, a, b) => {
            let ya = live_block(a, i + 1, after.clone(), exits, lets, lasts);
            let yb = live_block(b, i + 1 + count(a), after, exits, lets, lasts);
            head(&Stmt::Expr(c.clone()), ya.union(&yb).copied().collect())
        }
        Stmt::Switch(c, arms) => {
            let (mut at, mut live) = (i + 1, BTreeSet::new());
            for a in arms {
                live.extend(live_block(a, at, after.clone(), exits, lets, lasts));
                at += count(a);
            }
            head(&Stmt::Expr(c.clone()), live)
        }
        Stmt::Loop(body, step, _) => cycle(body, step, i, &after, lets, lasts),
        // A region runs its body once for each value the callee hands it.
        Stmt::Region { body, .. } => {
            let top = cycle(body, &[], i, &after, lets, lasts);
            let mut h = s.clone();
            if let Stmt::Region { body, .. } = &mut h {
                body.clear();
            }
            head(&h, top)
        }
        _ => {
            let mut n = HashMap::new();
            uses(std::slice::from_ref(s), &mut n);
            let mut live = if matches!(s, Stmt::Return(_)) {
                BTreeSet::new()
            } else {
                after
            };
            if let Stmt::Let(l, _) = s {
                live.remove(l);
            }
            lasts[i] = (n.iter())
                .filter(|(l, k)| **k == 1 && !live.contains(l))
                .map(|(l, _)| *l)
                .collect();
            live.extend(n.into_keys());
            if let Stmt::Let(l, _) = s {
                live.remove(l);
            }
            live
        }
    }
}

/// The locals live at the top of a loop (statement `i`) that runs `body` then `step` until a
/// `break`, which goes to what is live `after` it. A local bound only inside the loop is a new
/// binding each round (R05.7.1), so none of it is live at the top: a way that skips its `let`
/// never reads it.
fn cycle<T: Clone>(
    body: &[Stmt<T>],
    step: &[Stmt<T>],
    i: usize,
    after: &BTreeSet<usize>,
    lets: &Lets,
    lasts: &mut [BTreeSet<usize>],
) -> BTreeSet<usize> {
    let mut inside = BTreeMap::new();
    binds(body, &mut inside);
    binds(step, &mut inside);
    let round = |l: &usize| inside.get(l) == lets.get(l);
    let mut top = after.clone();
    loop {
        let exits = (after.clone(), top.clone());
        let at_step = live_block(
            step,
            i + 1 + count(body),
            top.clone(),
            Some(&exits),
            lets,
            lasts,
        );
        let exits = (after.clone(), at_step.clone());
        let mut again = live_block(body, i + 1, at_step, Some(&exits), lets, lasts);
        again.retain(|l| !round(l));
        again.extend(top.iter().copied());
        if again == top {
            return top;
        }
        top = again;
    }
}
/// How many `let`s bind each local.
type Lets = BTreeMap<usize, usize>;

/// Counts in `n` the `let`s of `b`, nested blocks included.
fn binds<T>(b: &[Stmt<T>], n: &mut Lets) {
    for s in b {
        if let Stmt::Let(l, _) = s {
            *n.entry(*l).or_default() += 1;
        }
        inner(s).into_iter().for_each(|b| binds(b, n));
    }
}

/// How many places in `b` each local is part of.
fn uses<T: Clone>(b: &[Stmt<T>], n: &mut HashMap<usize, usize>) {
    let mut b = b.to_vec();
    cpl_next_ir::ir::visit_places(&mut b, &mut |p| {
        if let Some(l) = p.local() {
            *n.entry(l).or_default() += 1;
        }
    });
}
