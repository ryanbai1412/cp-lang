//! Call order, which fns a run's calls can come back to (`Stack::checked`), and the deepest
//! chain of calls to the others each makes.
use crate::ir::{Arg, Expr, Func, Stmt, Target, EK};
use crate::prog::{CTy, Program};
use std::collections::BTreeSet;

/// The words of the deepest chain of calls fn `f` makes to fns that cannot recur, memoized
/// in `deepest`; such calls never come back to `f`, so the chains end.
pub(super) fn chain(
    f: usize,
    callees: &[BTreeSet<usize>],
    checked: &[bool],
    words: &[u64],
    deepest: &mut Vec<Option<u64>>,
) -> u64 {
    if let Some(d) = deepest[f] {
        return d;
    }
    let mut d = 0;
    for &g in callees[f].iter().filter(|&&g| !checked[g]) {
        d = d.max(words[g] + chain(g, callees, checked, words, deepest));
    }
    deepest[f] = Some(d);
    d
}

/// Each instance's callees, and whether its calls are checked: it is on a cycle of calls, nothing
/// calls it (an entry, which a run starts in), or it calls a checked fn. A call through a value
/// calls each instance of the value's closure set; when a value's type names no set, that call
/// and every instance made a value are checked.
pub(super) fn recursion(p: &Program) -> (Vec<BTreeSet<usize>>, Vec<bool>) {
    let n = p.insts.len();
    let mut open = vec![false; n];
    let mut made = Vec::new();
    let mut unknown = false;
    let mut callees = Vec::with_capacity(n);
    for (i, f) in p.insts.iter().enumerate() {
        let c = CallsOf::of(p, f);
        open[i] |= c.open;
        unknown |= c.open;
        made.extend(c.values);
        callees.push(c.to);
    }
    if unknown {
        made.into_iter().for_each(|v| open[v] = true);
    }
    let mut called = vec![false; n];
    callees.iter().flatten().for_each(|&g| called[g] = true);
    let cyclic = on_cycles(&callees, 0..n, &mut |_| {});
    let mut checked: Vec<bool> = (0..n).map(|i| open[i] || cyclic[i] || !called[i]).collect();
    propagate(&callees, &mut checked);
    (callees, checked)
}

/// Include every caller of a marked body, including cycles.
fn propagate(callees: &[BTreeSet<usize>], checked: &mut [bool]) {
    let mut grew = true;
    while grew {
        grew = false;
        for f in 0..callees.len() {
            if !checked[f] && callees[f].iter().any(|&g| checked[g]) {
                checked[f] = true;
                grew = true;
            }
        }
    }
}

/// The call graph of the bodies being emitted. Optimisation can change their edges, so
/// this order is computed from those bodies, independently of the run's stack accounting.
pub struct CallOrder {
    /// Each reachable body once, callees before callers except for edges back up the DFS path.
    pub postorder: Vec<usize>,
    /// Instances used before their definition in this order, excluding self calls.
    pub forward: BTreeSet<usize>,
    /// Whether each instance can reach itself, including by a self call.
    pub recursive: Vec<bool>,
}

impl CallOrder {
    pub fn new(p: &Program, funcs: &[Func<CTy>]) -> Self {
        // The backends use the intrinsic at each fast call. Its reference body and
        // callees are only needed by the interpreter. Stack accounting above still
        // uses the original program, including every reference body.
        let edges: Vec<_> = funcs
            .iter()
            .map(|f| {
                let mut calls = CallsOf::of(p, f).to;
                calls.retain(|&i| funcs[i].fast.is_none());
                calls
            })
            .collect();
        Self::from_edges(&edges, p.main)
    }

    /// Which bodies can enter one of the marked functions? An unresolved
    /// call may reach any of them. Use the edges of the current program.
    pub fn reaches(p: &Program, funcs: &[Func<CTy>], mut marked: Vec<bool>) -> Vec<bool> {
        assert_eq!(funcs.len(), marked.len());
        let mut edges = Vec::with_capacity(funcs.len());
        for (flag, f) in marked.iter_mut().zip(funcs) {
            let calls = CallsOf::of(p, f);
            *flag |= calls.open;
            edges.push(calls.to);
        }
        propagate(&edges, &mut marked);
        marked
    }

    fn from_edges(edges: &[BTreeSet<usize>], main: usize) -> Self {
        let mut postorder = Vec::with_capacity(edges.len());
        let mut forward = BTreeSet::new();
        let mut defined = vec![false; edges.len()];
        let recursive = on_cycles(edges, [main], &mut |caller| {
            // A definition introduces its own name before its body.
            defined[caller] = true;
            forward.extend(edges[caller].iter().copied().filter(|&f| !defined[f]));
            postorder.push(caller);
        });
        Self {
            postorder,
            forward,
            recursive,
        }
    }
}

#[test]
fn only_calls_to_a_later_definition_need_a_forward_declaration() {
    // 0 calls two helpers that share a leaf. One recurs directly, the other via 4.
    let order = CallOrder::from_edges(
        &[
            BTreeSet::from([1, 2]),
            BTreeSet::from([1, 3]),
            BTreeSet::from([3, 4]),
            BTreeSet::new(),
            BTreeSet::from([2]),
            BTreeSet::from([5]),
        ],
        0,
    );
    assert_eq!(order.postorder, [3, 1, 4, 2, 0]);
    assert_eq!(order.forward, BTreeSet::from([2]));
    assert_eq!(order.recursive, [false, true, true, false, true, false]);
}

/// Which nodes reachable from `roots` lie on a cycle: in a strongly connected component of more
/// than one node, or calling themselves (Tarjan). Report each node as its DFS visit ends.
fn on_cycles(
    to: &[BTreeSet<usize>],
    roots: impl IntoIterator<Item = usize>,
    finish: &mut impl FnMut(usize),
) -> Vec<bool> {
    struct T<'a> {
        to: &'a [BTreeSet<usize>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<bool>,
    }
    impl T<'_> {
        fn visit(&mut self, v: usize, finish: &mut impl FnMut(usize)) {
            self.index[v] = Some(self.next);
            self.low[v] = self.next;
            self.next += 1;
            self.stack.push(v);
            self.on[v] = true;
            for &w in self.to[v].iter() {
                match self.index[w] {
                    None => {
                        self.visit(w, finish);
                        self.low[v] = self.low[v].min(self.low[w]);
                    }
                    Some(i) if self.on[w] => self.low[v] = self.low[v].min(i),
                    Some(_) => {}
                }
            }
            if Some(self.low[v]) == self.index[v] {
                let mut part = Vec::new();
                while let Some(w) = self.stack.pop() {
                    self.on[w] = false;
                    part.push(w);
                    if w == v {
                        break;
                    }
                }
                let cycle = part.len() > 1 || self.to[v].contains(&v);
                part.into_iter().for_each(|w| self.out[w] = cycle);
            }
            finish(v);
        }
    }
    let n = to.len();
    let mut t = T {
        to,
        index: vec![None; n],
        low: vec![0; n],
        on: vec![false; n],
        stack: Vec::new(),
        next: 0,
        out: vec![false; n],
    };
    for v in roots {
        if t.index[v].is_none() {
            t.visit(v, finish);
        }
    }
    t.out
}

/// The calls one body makes: its callees, whether it calls what no instance names, and the
/// instances it makes values of.
struct CallsOf<'a> {
    p: &'a Program,
    to: BTreeSet<usize>,
    open: bool,
    values: Vec<usize>,
}
impl<'a> CallsOf<'a> {
    fn of(p: &'a Program, f: &Func<CTy>) -> Self {
        let mut calls = Self {
            p,
            to: BTreeSet::new(),
            open: false,
            values: Vec::new(),
        };
        calls.block(&f.body);
        calls
    }

    fn block(&mut self, b: &[Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Let(_, e)
                | Stmt::Assign(_, e)
                | Stmt::Expr(e)
                | Stmt::Yield(e)
                | Stmt::Fact(e)
                | Stmt::Return(Some(e))
                | Stmt::Check { cond: e, .. } => self.expr(e),
                Stmt::If(c, x, y) => {
                    self.expr(c);
                    self.block(x);
                    self.block(y);
                }
                Stmt::Loop(x, y, _) => {
                    self.block(x);
                    self.block(y);
                }
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Switch(c, arms) => {
                    self.expr(c);
                    arms.iter().for_each(|a| self.block(a));
                }
                Stmt::Region {
                    target, args, body, ..
                } => {
                    self.target(target);
                    self.args(args);
                    self.block(body);
                }
                Stmt::Event(ev) => ev.vals.iter().for_each(|x| self.expr(x)),
                Stmt::Return(None)
                | Stmt::Drop(_)
                | Stmt::LendOut(_)
                | Stmt::Break
                | Stmt::Continue => {}
            }
        }
    }
    fn target(&mut self, t: &Target<CTy>) {
        match t {
            Target::Inst(j) => {
                self.to.insert(*j);
            }
            Target::Value(v) => {
                self.value(&v.ty);
                self.expr(v);
            }
            Target::Fn(_) | Target::Trait { .. } | Target::Case => self.open = true,
        }
    }
    /// A call through a value of type `t`: one of its closure set's instances.
    fn value(&mut self, t: &CTy) {
        let set = match t {
            CTy::Lent(t) | CTy::Ref(t) => return self.value(t),
            CTy::Fn(_, _, set) => set.iter().map(|k| self.p.index.get(k).copied()).collect(),
            CTy::Clo(k) => self.p.index.get(&**k).map(|&i| vec![i]),
            CTy::Int
            | CTy::Bool
            | CTy::Char
            | CTy::U64
            | CTy::I128
            | CTy::F64
            | CTy::Unit
            | CTy::Raw(_)
            | CTy::Struct(..)
            | CTy::Dom(_)
            | CTy::Packed(_)
            | CTy::Range(..)
            | CTy::RangeTo(..)
            | CTy::Const(_)
            | CTy::Error => None,
        };
        match set {
            Some(set) => self.to.extend(set),
            None => self.open = true,
        }
    }
    fn args(&mut self, xs: &[Arg<CTy>]) {
        for a in xs {
            if let Arg::Value(v) = a {
                self.expr(v);
            }
        }
    }
    fn expr(&mut self, e: &Expr<CTy>) {
        if let EK::Call(t, xs, _) = &e.kind {
            self.target(t);
            self.args(xs);
        } else if let EK::CallValue(g, xs, _) = &e.kind {
            self.value(&g.ty);
            self.expr(g);
            self.args(xs);
        } else if let EK::Intr(_, xs, _) = &e.kind {
            self.args(xs);
        } else if let EK::MakeStruct(xs) | EK::MakeClosure(xs) = &e.kind {
            if let (EK::MakeClosure(_), CTy::Clo(k)) = (&e.kind, &e.ty) {
                self.values.extend(self.p.index.get(&**k).copied());
            }
            xs.iter().for_each(|x| self.expr(x));
        } else if let EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) = &e.kind {
            self.expr(x);
        }
    }
}
