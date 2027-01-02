//! Liveness: the statement at which each local is read for the last time.
use crate::ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Where each local's current value is read for the last time (R05.5.3): a statement that
/// names it once, after which no path, including a loop back edge, reads that value again. A
/// compound statement's own reads (an `if`'s condition, a region's arguments) are never last.
#[derive(Default)]
pub struct Last {
    /// Per statement, in the order the walks visit them, the locals it reads for the last time.
    lasts: Vec<BTreeSet<usize>>,
    next: usize,
    pub here: BTreeSet<usize>,
}
impl Last {
    pub fn new<T: IrStage>(b: &[Stmt<T>]) -> Last {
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
    pub fn stmt<T: IrStage>(&mut self, _: &Stmt<T>) {
        self.here = self.lasts.get(self.next).cloned().unwrap_or_default();
        self.next += 1;
    }
}

/// How many statements `b` holds, nested ones included.
fn count<T: IrStage>(b: &[Stmt<T>]) -> usize {
    b.iter()
        .map(|s| 1 + inner(s).iter().map(|b| count(b)).sum::<usize>())
        .sum()
}

/// The blocks a statement holds, in the order the walks visit them.
fn inner<T: IrStage>(s: &Stmt<T>) -> Vec<&[Stmt<T>]> {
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
fn live_block<T: IrStage>(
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

/// Add just the operands of a compound statement. Its nested blocks
/// have already been visited with their own control-flow successors.
struct LiveReads<'a>(&'a mut BTreeSet<usize>);

impl<'f, T: IrStage + 'f> Walk<'f, T> for LiveReads<'_> {
    fn place(&mut self, place: &'f Place<T>) {
        self.0.extend(place.local());
        place.indices(|index| {
            self.0.insert(index);
        });
    }
}

fn condition<T: IrStage>(expr: &Expr<T>, mut live: BTreeSet<usize>) -> BTreeSet<usize> {
    LiveReads(&mut live).expr(expr);
    live
}

fn live_stmt<T: IrStage>(
    s: &Stmt<T>,
    i: usize,
    after: BTreeSet<usize>,
    exits: Option<&Exits>,
    lets: &Lets,
    lasts: &mut [BTreeSet<usize>],
) -> BTreeSet<usize> {
    match s {
        // Releasing a whole local accepts an empty slot after a move.
        // A projected drop still needs the enclosing value to be present.
        Stmt::Drop(Place::Local(l)) => {
            let mut live = after;
            live.remove(l);
            live
        }
        Stmt::Break => exits.map(|e| e.0.clone()).unwrap_or_default(),
        Stmt::Continue => exits.map(|e| e.1.clone()).unwrap_or_default(),
        Stmt::If(c, a, b) => {
            let ya = live_block(a, i + 1, after.clone(), exits, lets, lasts);
            let yb = live_block(b, i + 1 + count(a), after, exits, lets, lasts);
            condition(c, ya.union(&yb).copied().collect())
        }
        Stmt::Switch(c, arms) => {
            let (mut at, mut live) = (i + 1, BTreeSet::new());
            for a in arms {
                live.extend(live_block(a, at, after.clone(), exits, lets, lasts));
                at += count(a);
            }
            condition(c, live)
        }
        Stmt::Loop(body, step, _) => cycle(body, step, None, i, &after, lets, lasts),
        Stmt::Region {
            body,
            var,
            target,
            args,
            ..
        } => {
            let mut top = cycle(body, &[], Some(*var), i, &after, lets, lasts);
            let mut reads = LiveReads(&mut top);
            reads.target(target);
            reads.args(args);
            top.insert(*var);
            top
        }
        _ => {
            let mut n = BTreeMap::new();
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
/// never reads it. A region also binds its item anew on each entry, including after
/// a `continue`. An inner loop still sees the same outer item on every iteration.
fn cycle<T: IrStage>(
    body: &[Stmt<T>],
    step: &[Stmt<T>],
    item: Option<usize>,
    i: usize,
    after: &BTreeSet<usize>,
    lets: &Lets,
    lasts: &mut [BTreeSet<usize>],
) -> BTreeSet<usize> {
    let mut inside = BTreeMap::new();
    binds(body, &mut inside);
    binds(step, &mut inside);
    let round = |l: &usize| inside.contains_key(l) && inside.get(l) == lets.get(l);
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
        again.retain(|l| Some(*l) != item && !round(l));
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
fn binds<T: IrStage>(b: &[Stmt<T>], n: &mut Lets) {
    for s in b {
        if let Stmt::Let(l, _) = s {
            *n.entry(*l).or_default() += 1;
        }
        inner(s).into_iter().for_each(|b| binds(b, n));
    }
}

/// How many places in `b` each local is part of.
fn uses<T: IrStage>(b: &[Stmt<T>], n: &mut BTreeMap<usize, usize>) {
    read_places(b, &mut |p| {
        if let Some(l) = p.local() {
            *n.entry(l).or_default() += 1;
        }
    });
}
