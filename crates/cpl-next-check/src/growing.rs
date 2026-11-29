//! R08.2.10: a generic fn may not reach itself, directly or through other fns, with a type or a
//! set of closures that grows on every call, since everything monomorphizes (E0319).
use super::*;
use std::collections::{BTreeSet, HashSet};

/// A type parameter or a set parameter of a fn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Slot {
    Ty(usize),
    Set(usize),
}

type Node = (FnId, Slot);

/// A call passing a caller's parameter on to a callee's: how many types or closures deeper it
/// sits in what is passed. A call is where it is written.
struct Edge {
    from: Node,
    to: Node,
    grows: i64,
    at: Option<(Span, Option<Ty>)>,
}

/// The set parameters each lambda names, as link keys a lambda by (a set of the fn around it
/// that its body never mentions is no part of its identity); `None` while being worked out.
struct Named<'a> {
    bodies: HashMap<LambdaId, &'a TExpr>,
    lambdas: &'a HashMap<LambdaId, LambdaInfo>,
    memo: HashMap<LambdaId, Option<BTreeSet<usize>>>,
}

impl Named<'_> {
    /// The set parameters lambda `id` names; `None` for one met inside itself, which keeps all.
    fn of(&mut self, id: LambdaId) -> Option<BTreeSet<usize>> {
        if let Some(u) = self.memo.get(&id) {
            return u.clone();
        }
        self.memo.insert(id, None);
        let (mut tys, mut sets): (Vec<&Ty>, Vec<&SetTy>) = (Vec::new(), Vec::new());
        if let Some(l) = self.lambdas.get(&id) {
            tys.extend(l.params.iter().chain([&l.ret]).chain(l.yields.iter()));
        }
        if let Some(body) = self.bodies.get(&id).copied() {
            body.each(&mut |e| {
                tys.push(&e.ty);
                if let TK::Call { f, .. } | TK::FnItem(f) = &e.kind {
                    tys.extend(&f.targs);
                    sets.extend(&f.sets);
                }
                if let TK::CallTrait {
                    self_ty,
                    targs,
                    sets: ss,
                    ..
                } = &e.kind
                {
                    tys.extend(std::iter::once(&**self_ty).chain(targs.iter()));
                    sets.extend(ss.iter());
                }
            });
        }
        let mut out = Vec::new();
        tys.into_iter().for_each(|t| self.ty(t, 0, &mut out));
        sets.into_iter().for_each(|s| self.set(s, 0, &mut out));
        let named: BTreeSet<usize> = (out.into_iter())
            .filter_map(|(s, _)| match s {
                Slot::Set(i) => Some(i),
                Slot::Ty(_) => None,
            })
            .collect();
        self.memo.insert(id, Some(named.clone()));
        Some(named)
    }
    /// Each parameter `t` mentions, with how many types or closures deep it sits.
    fn ty(&mut self, t: &Ty, depth: i64, out: &mut Vec<(Slot, i64)>) {
        match t {
            Ty::Param(i) | Ty::AnyRange(i) => out.push((Slot::Ty(*i), depth)),
            Ty::Raw(t) | Ty::Ref(t) | Ty::Lent(t) | Ty::Mut(t) | Ty::RangeTo(t, ..) => {
                self.ty(t, depth + 1, out)
            }
            Ty::RangeEnds { lo, hi, .. } => {
                for e in [lo, hi] {
                    if let End::Of(t) = e {
                        self.ty(t, depth + 1, out);
                    }
                }
            }
            Ty::Struct(_, ts, ss) => {
                ts.iter().for_each(|t| self.ty(t, depth + 1, out));
                ss.iter().for_each(|s| self.set(s, depth + 1, out));
            }
            Ty::Fn(ps, r, s) => {
                ps.iter()
                    .chain([&**r])
                    .for_each(|t| self.ty(t, depth + 1, out));
                self.set(s, depth + 1, out);
            }
            Ty::Clo(c) => self.clo(c, depth + 1, out),
            _ => {}
        }
    }
    fn set(&mut self, s: &SetTy, depth: i64, out: &mut Vec<(Slot, i64)>) {
        match s {
            SetTy::Param(i) => out.push((Slot::Set(*i), depth)),
            SetTy::Closed(ms) => {
                for m in ms {
                    match m {
                        Member::Sub(s) => self.set(s, depth, out),
                        Member::Clo(c) => self.clo(c, depth + 1, out),
                    }
                }
            }
            _ => {}
        }
    }
    /// A closure's key: a fn item's arguments, or a lambda's, less the sets it never names.
    fn clo(&mut self, c: &CloRef, depth: i64, out: &mut Vec<(Slot, i64)>) {
        match c {
            CloRef::Item(f) => {
                f.targs.iter().for_each(|t| self.ty(t, depth, out));
                f.sets.iter().for_each(|s| self.set(s, depth, out));
            }
            CloRef::Lambda(id, ts, ss) => {
                ts.iter().for_each(|t| self.ty(t, depth, out));
                let named = self.of(*id);
                for (k, s) in ss.iter().enumerate() {
                    if named.as_ref().is_none_or(|u| u.contains(&k)) {
                        self.set(s, depth, out);
                    }
                }
            }
        }
    }
}

impl Cx<'_> {
    /// R08.2.10: each call passes its caller's type and set parameters to the callee's, as
    /// themselves or inside a larger type or closure. A cycle of calls that comes back deeper
    /// makes a new instance on every round, so its first such call is E0319. A call through a
    /// trait's fn is not followed to the impl it reaches yet: link's instance limit is the backstop.
    pub(super) fn growing_instantiation(&mut self) {
        let items = self.items;
        let mut callers: Vec<FnId> = self.fns.keys().copied().collect();
        callers.sort_by_key(|&f| items.fn_place(f));
        let mut bodies = HashMap::new();
        for f in self.fns.values() {
            f.body.each(&mut |e| {
                if let TK::Lambda { id, body, .. } = &e.kind {
                    bodies.insert(*id, &**body);
                }
            });
        }
        let mut named = Named {
            bodies,
            lambdas: &self.lambdas,
            memo: HashMap::new(),
        };
        let mut edges = Vec::new();
        for &caller in &callers {
            let mut calls = Vec::new();
            self.fns[&caller].body.each(&mut |e| calls.push(e));
            for e in calls {
                let mut pass =
                    |named: &mut Named, to: FnId, j: Slot, t: Option<&Ty>, s: Option<&SetTy>| {
                        let mut ps = Vec::new();
                        t.iter().for_each(|t| named.ty(t, 0, &mut ps));
                        s.iter().for_each(|s| named.set(s, 0, &mut ps));
                        for (p, grows) in ps {
                            let at = Some((e.span, t.cloned()));
                            edges.push(Edge {
                                from: (caller, p),
                                to: (to, j),
                                grows,
                                at,
                            });
                        }
                    };
                match &e.kind {
                    TK::Call { f, .. } | TK::FnItem(f) => {
                        for (j, t) in f.targs.iter().enumerate() {
                            pass(&mut named, f.decl, Slot::Ty(j), Some(t), None);
                        }
                        for (j, s) in f.sets.iter().enumerate() {
                            pass(&mut named, f.decl, Slot::Set(j), None, Some(s));
                        }
                    }
                    _ => {}
                }
            }
        }
        for e in growing_calls(&edges) {
            let (Some((span, t)), (caller, slot)) = (&e.at, e.from) else {
                continue;
            };
            let (caller_d, callee) = (items.f(caller), items.f(e.to.0));
            self.b.item = caller_d.item.clone();
            self.b.generics = caller_d.generics.clone();
            let name = &callee.name;
            let (text, help) = match (t, slot) {
                (Some(t), Slot::Ty(i)) => {
                    let (outer, inner) = (self.show(&Ty::Param(i)), self.show(t));
                    let text = cpl_diag::msgs::ir::GROWING_INSTANTIATION_CALLS_ITSELF_AT_A
                        .say(&[name, name, &outer, name, &inner]);
                    (text, "a generic fn is compiled once per type: recurse at the same type, or keep the growing part in a value of one fixed type (R08.2.10)")
                }
                _ => {
                    let text = cpl_diag::msgs::ir::GROWING_INSTANTIATION_WRAPS_ITS_OWN_CLOSURE
                        .say(&[name, name]);
                    (text, "a generic fn is compiled once per set of closures it is given: pass the closure on as it is, or keep what grows in a value of one fixed type (R08.2.10)")
                }
            };
            let code = cpl_diag::codes::GROWING_INSTANTIATION;
            self.err_help(*span, Msg::verdict(code, text), Some(help.to_string()));
        }
    }
}

/// The first call written in each cycle of edges that comes back deeper: a strongly connected
/// part of the graph with a cycle of positive total `grows` (Bellman-Ford, longest paths).
fn growing_calls(edges: &[Edge]) -> Vec<&Edge> {
    let mut nodes: Vec<Node> = edges.iter().flat_map(|e| [e.from, e.to]).collect();
    let mut met = HashSet::new();
    nodes.retain(|n| met.insert(*n));
    let index: HashMap<Node, usize> = nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for e in edges {
        out[index[&e.from]].push(index[&e.to]);
    }
    let part = parts(&out);
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for e in edges {
        let p = part[index[&e.from]];
        if part[index[&e.to]] != p || e.grows <= 0 || e.at.is_none() || !seen.insert(p) {
            continue;
        }
        let inner: Vec<&Edge> = (edges.iter())
            .filter(|x| part[index[&x.from]] == p && part[index[&x.to]] == p)
            .collect();
        let size = part.iter().filter(|q| **q == p).count();
        let mut dist: HashMap<Node, i64> = HashMap::new();
        let mut rounds = 0;
        let grows = loop {
            let mut changed = false;
            for x in &inner {
                let d = dist.get(&x.from).copied().unwrap_or(0) + x.grows;
                if d > dist.get(&x.to).copied().unwrap_or(0) {
                    dist.insert(x.to, d);
                    changed = true;
                }
            }
            if !changed {
                break false;
            }
            // Longest paths settle within one round per node unless a cycle adds on every round.
            rounds += 1;
            if rounds > size {
                break true;
            }
        };
        if grows {
            found.push(e);
        }
    }
    found
}

/// Each node's strongly connected part (Tarjan's), numbered from 0.
fn parts(out: &[Vec<usize>]) -> Vec<usize> {
    struct T<'a> {
        out: &'a [Vec<usize>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        stack: Vec<usize>,
        on: Vec<bool>,
        part: Vec<usize>,
        next: usize,
        parts: usize,
    }
    impl T<'_> {
        fn visit(&mut self, v: usize) {
            self.index[v] = Some(self.next);
            self.low[v] = self.next;
            self.next += 1;
            self.stack.push(v);
            self.on[v] = true;
            for &w in &self.out[v] {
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
                while let Some(w) = self.stack.pop() {
                    self.on[w] = false;
                    self.part[w] = self.parts;
                    if w == v {
                        break;
                    }
                }
                self.parts += 1;
            }
        }
    }
    let n = out.len();
    let mut t = T {
        out,
        index: vec![None; n],
        low: vec![0; n],
        stack: Vec::new(),
        on: vec![false; n],
        part: vec![0; n],
        next: 0,
        parts: 0,
    };
    for v in 0..n {
        if t.index[v].is_none() {
            t.visit(v);
        }
    }
    t.part
}
