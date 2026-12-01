//! Ownership: what each instance link made reads, writes and holds, and which passed places
//! are copies (spec chapter 5, R7, R9, R10, R12). Before link, `lend` marks which values are lent
//! rather than moved on one body at a time, since link keys an instance by those marks; each body
//! reads what its callees lend from their own answers.
//!
//! A fn's summary names the places it touches: top-level bindings and its own parameters,
//! with the field path kept, so `p.a` and `p.b` do not overlap (R05.8.1). A call through a
//! function value is the join of the closures its set can hold; a set that is a parameter
//! of the fn stays symbolic in the summary and is filled in at each call.
use cpl_next_ir::ir::{sets, Arg, Expr, Func, Mode, Place, Site, Stmt, Target, EK};
use cpl_next_ir::last::Last;
use cpl_next_ir::prog::{CTy, Program};
use cpl_next_ty::ty::*;
use std::collections::{BTreeSet, HashMap};
mod drops;
mod escape;
mod generic;
mod inputs;
pub use drops::expand_calls;
mod inst;
mod lend;
mod pointers;
mod shape;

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
                .map(|(&(_, m), &v)| m.lent() || v)
                .collect()
        })
        .collect();
    let mut insts = std::mem::take(&mut p.insts);
    for f in &mut insts {
        let movable: Vec<bool> = (0..f.locals.len())
            .map(|l| {
                let kept = (f.params.iter().zip(&f.views))
                    .any(|(&(x, m), &view)| x == l && (m.lent() || view));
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
        .map(|(l, m)| *m == Mode::Read && !sets(&f.body, *l) && !p.plain(&f.locals[*l]))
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

pub use inputs::Cx;
pub use inst::{lower, Bound, Owned};
pub use lend::{mark as lend_marks, LendSig, LendSigs};
/// What one body group, as written, breaks: the `@cache` rule (R05.10.12) and the lender
/// rule (R05.6.3), read on generic IR one body at a time, so the editor says them as typed.
pub fn written<'a>(
    d: &dyn Cx,
    funcs: impl IntoIterator<Item = &'a Func<Ty>>,
) -> Vec<cpl_next_base::msg::Msg> {
    let funcs: Vec<&Func<Ty>> = funcs.into_iter().collect();
    let mut found = inst::cache_calls(d, &funcs);
    // A trait's required method has no body to check; each impl's has its own.
    let bodied = |f: &&Func<Ty>| !f.key.decl().is_some_and(|g| d.bodiless(g));
    let mut fs: Vec<_> = funcs.iter().copied().filter(bodied).collect();
    fs.sort_by_key(|f| (f.line, &f.shown));
    found.extend(escape::lenders_lend(fs));
    found
}

/// The fns `funcs` call by name: the bodies their lend walk reads what they do to its places.
pub fn fns_called(funcs: &[&Func<Ty>]) -> BTreeSet<FnId> {
    let mut out = BTreeSet::new();
    for f in funcs {
        inst::calls_in(&f.body, &mut |t, _| {
            if let Target::Fn(r) = t {
                out.insert(r.decl);
            }
        });
    }
    out
}

/// What each body does that its signature does not say, by key: what a closure does to its
/// captures and what a main-program fn does to top-level state (decision 761). Read from bodies
/// by design: a closure is part of the body that makes it, and the main program is one body.
/// No call reads whether a callee body is legal or what it lends; that is its signature's.
#[derive(Clone, Default, PartialEq)]
pub struct Effects(std::collections::BTreeMap<cpl_next_ir::ir::FuncKey, inst::Summary>);
impl Eq for Effects {}

/// `effects(scc)`: what the bodies of `item` do through captures and to top-level state,
/// settled over the calls among them; `callees`' bodies are read for their signatures only.
pub fn effects(
    d: &dyn Cx,
    item: Vec<&Func<Ty>>,
    callees: Vec<&Func<Ty>>,
    globals: &[cpl_next_ir::ir::GlobalDecl<Ty>],
) -> Effects {
    let (effects, _) = walk_items(d, &Effects::default(), item, callees, globals, false);
    effects
}

/// `own::check(item)`: the ownership errors of `item`'s bodies (a fn with the closures it
/// makes, or the top level), each with its body's key. A generic body is checked once, here,
/// with its type parameters heap values (R08.2.2); a call reads the callee's signature and
/// what `effects` says it does to top-level state, never whether the callee's body is legal.
/// The only ownership pass that says anything: lowering an instance assumes this passed.
pub fn check(
    d: &dyn Cx,
    effects: &Effects,
    item: Vec<&Func<Ty>>,
    callees: Vec<&Func<Ty>>,
    globals: &[cpl_next_ir::ir::GlobalDecl<Ty>],
) -> Vec<(cpl_next_ir::ir::FuncKey, cpl_next_base::msg::Msg)> {
    walk_items(d, effects, item, callees, globals, true).1
}

type Keyed = Vec<(cpl_next_ir::ir::FuncKey, cpl_next_base::msg::Msg)>;

fn walk_items(
    d: &dyn Cx,
    effects: &Effects,
    item: Vec<&Func<Ty>>,
    callees: Vec<&Func<Ty>>,
    globals: &[cpl_next_ir::ir::GlobalDecl<Ty>],
    report: bool,
) -> (Effects, Keyed) {
    let mine: BTreeSet<_> = item.iter().map(|f| &f.key).collect();
    let callees: Vec<&Func<Ty>> = callees
        .into_iter()
        .filter(|f| !mine.contains(&f.key))
        .collect();
    let outside = (callees.iter())
        .map(|f| {
            (
                f.key.clone(),
                effects.0.get(&f.key).cloned().unwrap_or_default(),
            )
        })
        .collect();
    let tys = globals.iter().map(|g| g.ty.clone()).collect();
    let rows: Vec<_> = globals.iter().map(|g| g.row.clone()).collect();
    let funcs = item.into_iter().chain(callees).collect();
    let b = generic::Bodies::new(d, funcs, tys, &rows);
    let (sums, errors) = inst::walk_items(d, &b, &rows, &outside, report);
    let keyed = errors.into_iter().map(|(i, m)| (b.funcs[i].key.clone(), m));
    (Effects(sums), keyed.collect())
}
