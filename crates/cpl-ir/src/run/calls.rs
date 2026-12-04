//! Which fns a run's calls can come back to (`Stack::checked`), and the deepest chain of calls
//! to the others each makes.
use crate::ir::{Arg, Expr, Stmt, Target, EK};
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

/// Each instance's direct callees, and whether its calls are checked: it is on a cycle of
/// direct calls, makes a call through a value, is made a value, nothing calls it directly (an
/// entry, which a run starts in), or it calls a checked fn.
pub(super) fn recursion(p: &Program) -> (Vec<BTreeSet<usize>>, Vec<bool>) {
    let n = p.insts.len();
    let mut open = vec![false; n];
    let mut callees = Vec::with_capacity(n);
    for (i, f) in p.insts.iter().enumerate() {
        let mut c = CallsOf {
            p,
            to: BTreeSet::new(),
            open: false,
            values: Vec::new(),
        };
        c.block(&f.body);
        open[i] |= c.open;
        for v in c.values {
            open[v] = true;
        }
        callees.push(c.to);
    }
    let mut called = vec![false; n];
    callees.iter().flatten().for_each(|&g| called[g] = true);
    let cyclic = on_cycles(&callees);
    let mut checked: Vec<bool> = (0..n).map(|i| open[i] || cyclic[i] || !called[i]).collect();
    // A fn calling a checked one is checked too, so an unchecked call makes only unchecked ones.
    let mut grew = true;
    while grew {
        grew = false;
        for f in 0..n {
            if !checked[f] && callees[f].iter().any(|&g| checked[g]) {
                checked[f] = true;
                grew = true;
            }
        }
    }
    (callees, checked)
}

/// Which nodes of the graph `to` lie on a cycle: in a strongly connected component of more
/// than one node, or calling themselves (Tarjan).
fn on_cycles(to: &[BTreeSet<usize>]) -> Vec<bool> {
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
        fn visit(&mut self, v: usize) {
            self.index[v] = Some(self.next);
            self.low[v] = self.next;
            self.next += 1;
            self.stack.push(v);
            self.on[v] = true;
            for &w in self.to[v].iter() {
                match self.index[w] {
                    None => {
                        self.visit(w);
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
    for v in 0..n {
        if t.index[v].is_none() {
            t.visit(v);
        }
    }
    t.out
}

/// The calls one body makes: its direct callees, whether it calls through a value, and the
/// instances it makes values of.
struct CallsOf<'a> {
    p: &'a Program,
    to: BTreeSet<usize>,
    open: bool,
    values: Vec<usize>,
}
impl CallsOf<'_> {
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
                self.open = true;
                self.expr(v);
            }
            Target::Fn(_) | Target::Trait { .. } | Target::Case => self.open = true,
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
            self.open = true;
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
