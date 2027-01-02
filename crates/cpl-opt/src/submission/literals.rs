//! A call that builds a value from literals alone builds the same value
//! every time. Where a function only reads the result in place, build it
//! once before main and read that one: `print(x)` in a loop then shares
//! one `"\n"` instead of allocating it per line.
use super::*;
use cpl_ty::intr::Intr;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Operand {
    Text(String),
    Int(i64),
    Bool(bool),
}

fn operand(arg: &Arg<CTy>) -> Option<Operand> {
    let Arg::Value(value) = arg else { return None };
    if let EK::Text(text) = &value.kind {
        return Some(Operand::Text(text.clone()));
    }
    if let EK::Int(i) = value.kind {
        return Some(Operand::Int(i));
    }
    if let EK::Bool(b) = value.kind {
        return Some(Operand::Bool(b));
    }
    None
}

/// Running before main must be unobservable: no global, loop, check or
/// trap, and no allocation the memory limit could refuse.
fn straight(f: &mut Func<CTy>) -> bool {
    let mut local = true;
    visit_places(&mut f.body, &mut |q| {
        local &= matches!(storage::field_base(q), Place::Local(_));
    });
    local
        && !borrow::any_stmt(&f.body, &mut |s| {
            matches!(
                s,
                Stmt::Loop(..) | Stmt::Check { .. } | Stmt::Switch(..) | Stmt::Walk { .. }
            )
        })
        && !borrow::any_expr(&f.body, &mut |e| {
            matches!(&e.kind, EK::Intr(op, ..)
                if cpl_ir::ops::can_fault(*op) || matches!(op, Intr::RawNew | Intr::RawCap))
        })
}

/// What a caller knows of each instance.
struct Insts {
    /// It builds its result from its arguments alone.
    fixed: Vec<bool>,
    /// It never returns: every run of it stops the program.
    never: Vec<bool>,
}

impl Insts {
    fn new(fs: &mut [Func<CTy>], p: &Program, stack: &Stack) -> Insts {
        let order = cpl_ir::run::CallOrder::new(p, fs).postorder;
        let mut insts = Insts {
            fixed: vec![false; fs.len()],
            never: vec![false; fs.len()],
        };
        for i in order {
            insts.fixed[i] = !stack.checked(i)
                && p.stores(&fs[i].ret)
                && invariant::closed(&mut fs[i], &insts.fixed, p)
                && straight(&mut fs[i]);
            insts.never[i] = halts(&fs[i].body, &insts.never);
        }
        insts
    }
}

type Key = (usize, Vec<Operand>);

fn key(value: &Expr<CTy>, fixed: &[bool]) -> Option<Key> {
    let EK::Call(Target::Inst(i), args, _) = &value.kind else {
        return None;
    };
    let operands = args.iter().map(operand).collect::<Option<Vec<_>>>()?;
    fixed[*i].then_some((*i, operands))
}

/// Whether the program stops in `b` whenever `b` runs to its end.
fn halts(b: &[Stmt<CTy>], never: &[bool]) -> bool {
    b.iter().any(|s| stops(s, never))
}

/// Whether the program stops at `s`; `never` marks the instances that
/// never return.
fn stops(s: &Stmt<CTy>, never: &[bool]) -> bool {
    match s {
        Stmt::Check { cond, .. } => matches!(cond.kind, EK::Bool(false)),
        Stmt::Let(_, e) | Stmt::Expr(e) => {
            matches!(&e.kind, EK::Intr(Intr::Fail, ..))
                || matches!(&e.kind, EK::Call(Target::Inst(i), ..) if never[*i])
        }
        Stmt::If(_, x, y) => halts(x, never) && halts(y, never),
        Stmt::Assign(..)
        | Stmt::Loop(..)
        | Stmt::Switch(..)
        | Stmt::Break
        | Stmt::Continue
        | Stmt::Return(_)
        | Stmt::Region { .. }
        | Stmt::Yield(_)
        | Stmt::LendOut(_)
        | Stmt::Drop(_)
        | Stmt::Event(_)
        | Stmt::Fact(_)
        | Stmt::Walk { .. } => false,
    }
}

/// The locals `b` binds at most once in a run: outside every loop, in a
/// block that runs `once` or that stops the program.
fn built_once(b: &[Stmt<CTy>], once: bool, never: &[bool], found: &mut BTreeSet<usize>) {
    let once = once || halts(b, never);
    for s in b {
        if let (Stmt::Let(l, _), true) = (s, once) {
            found.insert(*l);
        }
        if let Stmt::If(_, x, y) = s {
            built_once(x, once, never, found);
            built_once(y, once, never, found);
        }
        if let Stmt::Switch(_, arms) = s {
            arms.iter()
                .for_each(|arm| built_once(arm, once, never, found));
        }
        if let Stmt::Loop(x, y, _) = s {
            built_once(x, false, never, found);
            built_once(y, false, never, found);
        }
        if let Stmt::Region { body, .. } = s {
            built_once(body, false, never, found);
        }
    }
}

/// The locals of `f` that hold one literal value and are only viewed.
/// One the run builds at most once already is as cheap where it is.
fn shared(f: &mut Func<CTy>, insts: &Insts, main: bool) -> BTreeMap<usize, Expr<CTy>> {
    let fixed = &insts.fixed;
    let mut built: BTreeMap<usize, Vec<Expr<CTy>>> = BTreeMap::new();
    let mut other = vec![0usize; f.locals.len()];
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Let(l, value) = s {
            built.entry(*l).or_default().push(value.clone());
        }
        if let Stmt::Drop(Place::Local(l)) = s {
            other[*l] += 1;
        }
        false
    });
    borrow::any_expr(&f.body, &mut |e| {
        if let EK::Call(_, args, _) | EK::Intr(_, args, _) | EK::CallValue(_, args, _) = &e.kind {
            for arg in args {
                if let Arg::View(Place::Local(l)) = arg {
                    other[*l] += 1;
                }
            }
        }
        false
    });
    let mut found: BTreeMap<usize, Expr<CTy>> = built
        .into_iter()
        .filter_map(|(l, values)| {
            let [value] = <[_; 1]>::try_from(values).ok()?;
            key(&value, fixed).map(|_| (l, value))
        })
        .collect();
    if found.is_empty() {
        return found;
    }
    let mut once = BTreeSet::new();
    built_once(&f.body, main, &insts.never, &mut once);
    let private = copies::private_locals(f);
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    found.retain(|l, _| private[*l] && uses[*l] == other[*l] + 1 && !once.contains(l));
    found
}

fn unsited(mut value: Expr<CTy>) -> Expr<CTy> {
    value.site = 0;
    if let EK::Call(_, args, site) = &mut value.kind {
        *site = 0;
        for arg in args {
            if let Arg::Value(v) = arg {
                v.site = 0;
            }
        }
    }
    value
}

/// A local to the global that replaces it.
type Plan = BTreeMap<usize, usize>;

/// The value of each new global, and the plan of each function main
/// reaches that reads one. Equal literals share a global.
fn plan(
    fs: &mut [Func<CTy>],
    p: &Program,
    stack: &Stack,
) -> (Vec<Expr<CTy>>, BTreeMap<usize, Plan>) {
    let insts = Insts::new(fs, p, stack);
    let mut slots: BTreeMap<Key, usize> = BTreeMap::new();
    let mut made = Vec::new();
    let mut plans = BTreeMap::new();
    for i in cpl_ir::run::CallOrder::new(p, fs).postorder {
        let plan: Plan = shared(&mut fs[i], &insts, i == p.main)
            .into_iter()
            .filter_map(|(l, value)| {
                let next = p.globals.len() + made.len();
                let g = *slots.entry(key(&value, &insts.fixed)?).or_insert(next);
                if g == next {
                    made.push(unsited(value));
                }
                Some((l, g))
            })
            .collect();
        if !plan.is_empty() {
            plans.insert(i, plan);
        }
    }
    (made, plans)
}

/// Share the literals of the functions main reaches: the program with
/// one more global for each, which main fills first and `fs` then read.
/// `None` when there is none to share.
pub fn shared_literals(
    fs: &mut [Func<CTy>],
    p: &Program,
    stack: &Stack,
    log: Log,
) -> Option<Program> {
    let (made, mut plans) = plan(fs, p, stack);
    let returns_work = borrow::any_stmt(
        &fs[p.main].body,
        &mut |s| matches!(s, Stmt::Return(Some(value)) if !pure(value)),
    );
    if made.is_empty() || returns_work {
        return None;
    }
    plans.entry(p.main).or_default();
    let mut q = p.clone();
    for value in &made {
        q.globals.push(value.ty.clone());
        q.global_rows.push(GlobalRow {
            name: String::new(),
            top: true,
            mutable: false,
            temp: false,
            binds: None,
        });
    }
    let fill = made
        .into_iter()
        .enumerate()
        .map(|(k, value)| Stmt::Assign(Place::Global(p.globals.len() + k), value));
    let fill: Vec<_> = fill.collect();
    let release: Vec<_> = (p.globals.len()..q.globals.len())
        .map(|g| Stmt::Drop(Place::Global(g)))
        .collect();
    let sharing: Vec<(usize, Func<CTy>)> = with_inputs(fs, &q, |v| {
        (plans.iter())
            .map(|(&i, plan)| {
                let mut f = fs[i].clone();
                let mut runner = Runner {
                    i,
                    canon: &fs[i],
                    v,
                    log: log.at(&fs[i].shown),
                    keep: |_: &'static str, _: &Func<CTy>| {},
                    proved: Vec::new(),
                    faults: Vec::new(),
                };
                runner.pass(true, "literals", &mut f, |f, _| {
                    read_shared(f, plan);
                    if i == p.main {
                        release_on_return(&mut f.body, &release);
                        f.body.splice(0..0, fill.iter().cloned());
                    }
                });
                assert!(runner.faults.is_empty(), "{:?}", runner.faults);
                (i, f)
            })
            .collect()
    });
    for (i, f) in sharing {
        fs[i] = f;
    }
    Some(q)
}

/// A store nothing reads can be removed with its release, but not alone:
/// the buffer would leak. So main releases what it filled.
fn release_on_return(body: &mut Vec<Stmt<CTy>>, release: &[Stmt<CTy>]) {
    borrow::rewrite_blocks(body, &mut |block| {
        let mut k = 0;
        while k < block.len() {
            if matches!(block[k], Stmt::Return(_)) {
                block.splice(k..k, release.iter().cloned());
                k += release.len();
            }
            k += 1;
        }
    });
    if !ends(body) {
        body.extend(release.iter().cloned());
    }
}

fn read_shared(f: &mut Func<CTy>, plan: &Plan) {
    borrow::retain(
        &mut f.body,
        &|s| !matches!(s, Stmt::Let(l, _) | Stmt::Drop(Place::Local(l)) if plan.contains_key(l)),
    );
    visit_places(&mut f.body, &mut |q| {
        if let Place::Local(l) = q {
            if let Some(g) = plan.get(l) {
                *q = Place::Global(*g);
            }
        }
    });
    f.drops.retain(|l| !plan.contains_key(l));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    fn literal() -> Expr<CTy> {
        let args = [EK::Text("\n".into()), EK::Int(1)];
        e(EK::Call(
            Target::Inst(0),
            args.map(|kind| Arg::Value(e(kind))).into(),
            0,
        ))
    }

    fn reads(arg: Arg<CTy>) -> Stmt<CTy> {
        Stmt::Expr(e(EK::Call(Target::Inst(1), vec![arg], 0)))
    }

    fn insts(fixed: bool) -> Insts {
        Insts {
            fixed: vec![fixed, false, false],
            never: vec![false, false, true],
        }
    }

    fn pooled(body: Vec<Stmt<CTy>>, fixed: bool) -> Vec<usize> {
        let mut f = func(body);
        f.locals = vec![CTy::Int; 2];
        shared(&mut f, &insts(fixed), false).into_keys().collect()
    }

    #[test]
    fn keep_a_literal_the_run_builds_once() {
        let t = Place::Local(0);
        let view = reads(Arg::View(t));
        let turn = vec![Stmt::Let(0, literal()), view];
        let branch = Stmt::If(e(EK::Bool(true)), turn.clone(), vec![]);
        let repeat = Stmt::Loop(turn.clone(), vec![], 0);
        let fail = Stmt::Expr(e(EK::Intr(Intr::Fail, vec![], 0)));
        let gives_up = Stmt::Let(1, e(EK::Call(Target::Inst(2), vec![], 0)));
        let either = Stmt::If(e(EK::Bool(true)), vec![fail], vec![gives_up]);
        let mut failing = turn.clone();
        failing.push(either);
        let failing = Stmt::If(e(EK::Bool(true)), failing, vec![]);
        for (stmt, main, pools) in [
            (branch.clone(), true, false),
            (branch, false, true),
            (repeat.clone(), true, true),
            (repeat, false, true),
            (failing, false, false),
        ] {
            let mut f = func(vec![stmt]);
            f.locals = vec![CTy::Int; 2];
            let found = shared(&mut f, &insts(true), main);
            assert_eq!(!found.is_empty(), pools);
        }
    }

    #[test]
    fn share_a_literal_every_use_views() {
        let t = Place::Local(0);
        let body = vec![
            Stmt::Drop(t.clone()),
            Stmt::Let(0, literal()),
            reads(Arg::View(t.clone())),
            reads(Arg::View(t.clone())),
            Stmt::Drop(t),
        ];
        assert_eq!(pooled(body.clone(), true), [0]);
        assert!(pooled(body, false).is_empty());
    }

    #[test]
    fn keep_a_literal_the_function_owns_changes_or_rebuilds() {
        let t = Place::Local(0);
        let field = Place::Field(Box::new(t.clone()), 0);
        let mut varying = literal();
        if let EK::Call(_, args, _) = &mut varying.kind {
            args[1] = Arg::Value(e(EK::Copy(Place::Local(1))));
        }
        for other in [
            reads(Arg::Value(e(EK::Move(t.clone())))),
            reads(Arg::Value(e(EK::Copy(t.clone())))),
            reads(Arg::Lend(t.clone())),
            reads(Arg::View(field.clone())),
            Stmt::Assign(field, e(EK::Int(0))),
            Stmt::Let(0, literal()),
            Stmt::Return(Some(e(EK::Move(t.clone())))),
        ] {
            let body = vec![Stmt::Let(0, literal()), reads(Arg::View(t.clone())), other];
            assert!(pooled(body, true).is_empty());
        }
        let body = vec![Stmt::Let(0, varying), reads(Arg::View(t))];
        assert!(pooled(body, true).is_empty());
    }

    #[test]
    fn release_before_every_return_and_at_the_open_end() {
        let release = [Stmt::Drop(Place::Global(7))];
        let early = Stmt::If(e(EK::Bool(true)), vec![Stmt::Return(None)], vec![]);
        let mut open = vec![early.clone(), Stmt::Break];
        release_on_return(&mut open, &release);
        let released = Stmt::If(
            e(EK::Bool(true)),
            vec![release[0].clone(), Stmt::Return(None)],
            vec![],
        );
        assert_eq!(open, [released.clone(), Stmt::Break]);
        let mut closed = vec![early, Stmt::Return(None)];
        release_on_return(&mut closed, &release);
        assert_eq!(closed, [released, release[0].clone(), Stmt::Return(None)]);
        let mut falls = vec![];
        release_on_return(&mut falls, &release);
        assert_eq!(falls, release);
    }
}
