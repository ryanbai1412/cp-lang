//! Whole-program reductions for the C++ file. Only the printer gets the result.
//! Keep the original instance numbers: stack charges, sites and event labels refer
//! to them. CallOrder visits just the bodies still reachable after these rewrites.
use super::*;
use cpl_ir::ops::{self, Scalar};
use cpl_ir::run::Stack;
use std::collections::BTreeMap;

mod storage;

/// A flag is fixed only if every call supplies the same literal. Canonicalization
/// has expanded indirect calls to their possible targets, including callbacks.
#[derive(Clone, Copy, Default, PartialEq)]
enum Flag {
    #[default]
    Unseen,
    Fixed(bool),
    Varying,
}

impl Flag {
    fn observe(&mut self, arg: &Arg<CTy>) {
        let Arg::Value(Expr {
            kind: EK::Bool(value),
            ..
        }) = arg
        else {
            *self = Flag::Varying;
            return;
        };
        let fixed = Flag::Fixed(*value);
        *self = if *self == Flag::Unseen || *self == fixed {
            fixed
        } else {
            Flag::Varying
        };
    }
}

/// An unchecked wrapper may be bypassed if it forwards the exact incoming
/// values, in order, with no site, copy, drop, callback or change of mode.
fn forwards(f: &Func<CTy>, fs: &[Func<CTy>], plain: &dyn Fn(&CTy) -> bool) -> Option<usize> {
    let [Stmt::Return(Some(Expr {
        kind: EK::Call(Target::Inst(to), args, site),
        ..
    }))] = &f.body[..]
    else {
        return None;
    };
    let g = &fs[*to];
    if f.origins[*site as usize] != 0
        || !f.drops.is_empty()
        || f.views != g.views
        || f.ret != g.ret
        || g.fast.is_some()
        || g.region.is_some()
        || args.len() != f.params.len()
        || args.len() != g.params.len()
    {
        return None;
    }
    for ((&(l, mode), &(other, next)), arg) in f.params.iter().zip(&g.params).zip(args) {
        if mode != next || f.locals[l] != g.locals[other] || f.is_lent(l) != g.is_lent(other) {
            return None;
        }
        let direct = match arg {
            Arg::View(place) | Arg::Lend(place) => *place == Place::Local(l),
            Arg::Value(e) => plain(&f.locals[l]) && e.kind == EK::Copy(Place::Local(l)),
        };
        if !direct {
            return None;
        }
    }
    Some(*to)
}

/// Only unchecked functions can share an implementation: the original checked
/// caller still pays for the whole chain. Compare the entire lowered function,
/// including ownership, cleanup, origins and all call targets, within one declaration.
fn targets(
    fs: &[Func<CTy>],
    plain: &dyn Fn(&CTy) -> bool,
    checked: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut groups = BTreeMap::<_, Vec<usize>>::new();
    let mut to: Vec<_> = (0..fs.len()).collect();
    for (i, f) in fs.iter().enumerate() {
        if checked(i) || f.fast.is_some() || f.region.is_some() {
            continue;
        }
        if let Some(j) = forwards(f, fs, plain) {
            to[i] = j;
            continue;
        }
        let group = groups.entry(&f.key).or_default();
        if let Some(&j) = group.iter().find(|&&j| fs[j] == *f) {
            to[i] = j;
        } else {
            group.push(i);
        }
    }
    to
}

/// A zero-argument function returning a literal has no argument evaluation,
/// observable effects or cleanup. Its stack cost is already paid by the caller.
fn constant(f: &Func<CTy>) -> Option<bool> {
    let [Stmt::Return(Some(Expr {
        kind: EK::Bool(v), ..
    }))] = &f.body[..]
    else {
        return None;
    };
    (f.params.is_empty() && f.fast.is_none() && f.region.is_none() && f.drops.is_empty())
        .then_some(*v)
}

struct Conditions<'a> {
    params: BTreeMap<usize, bool>,
    uses: Vec<usize>,
    constants: &'a [Option<bool>],
    origins: &'a [u32],
}

/// Facts for a straight-line run of scalar bindings. Stop at any unknown
/// operation (including calls, lends and control flow), so no fact crosses a
/// possible mutation. Only track locals defined here, never reference params.
#[derive(Default)]
struct Scalars(BTreeMap<usize, Scalar>);

impl Scalars {
    fn eval(&self, e: &Expr<CTy>, origins: &[u32]) -> Option<Scalar> {
        if !matches!(e.ty, CTy::Int | CTy::Bool) {
            return None;
        }
        if let EK::Int(i) = e.kind {
            return Some(Scalar::Int(i));
        }
        if let EK::Bool(b) = e.kind {
            return Some(Scalar::Bool(b));
        }
        if let EK::Copy(Place::Local(l)) = e.kind {
            return self.0.get(&l).copied();
        }
        let EK::Intr(op, args, site) = &e.kind else {
            return None;
        };
        if !ops::on_scalars(*op) || origins[*site as usize] != 0 {
            return None;
        }
        let arg = |a: &Arg<CTy>| {
            let Arg::Value(x) = a else { return None };
            self.eval(x, origins)
        };
        match &args[..] {
            [x] => ops::scalar(*op, &[arg(x)?])?.ok(),
            [x, y] => ops::scalar(*op, &[arg(x)?, arg(y)?])?.ok(),
            [] | [_, _, _, ..] => None,
        }
    }

    fn observe(&mut self, stmt: &Stmt<CTy>, origins: &[u32]) {
        if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = stmt {
            if let Some(v) = self.eval(e, origins) {
                if matches!(stmt, Stmt::Let(..)) || self.0.contains_key(l) {
                    self.0.insert(*l, v);
                    return;
                }
            }
        }
        self.0.clear();
    }
}

/// A check must keep its proof-ledger entry. An if-expression stores its
/// result with Assign, except on paths that leave (e.g. return). Removing
/// its only store would leave a syntactically uninitialized read after the
/// branch. Let bindings and region arguments are local to their own blocks.
#[derive(Default)]
struct Arm {
    checks: bool,
    assigns: BTreeSet<usize>,
}

impl Arm {
    fn include(&mut self, other: Self) {
        self.checks |= other.checks;
        self.assigns.extend(other.assigns);
    }

    fn can_replace(&self, discarded: &Self) -> bool {
        !discarded.checks && discarded.assigns.is_subset(&self.assigns)
    }
}

impl Conditions<'_> {
    /// Simplify the function before computing which callees are reachable.
    fn function(&self, body: &mut Vec<Stmt<CTy>>, region: bool) {
        let summary = self.simplify(body);
        // A now unconditional return can make a whole fallback unreachable.
        // Only prune at function scope, where no later block depends on
        // stores here, and keep the proof ledger.
        if !summary.checks && !region {
            if let Some(last) = body.iter().position(|s| matches!(s, Stmt::Return(_))) {
                body.truncate(last + 1);
            }
        }
    }

    /// A single-use binding immediately before the test can disappear
    /// with it. Only erase calls with no source line.
    fn binding(&self, cond: &Expr<CTy>, prev: Option<&Stmt<CTy>>) -> Option<bool> {
        let EK::Copy(Place::Local(l)) = cond.kind else {
            return None;
        };
        if self.uses[l] != 2 {
            return None;
        }
        let Stmt::Let(temp, e) = prev? else {
            return None;
        };
        if *temp != l {
            return None;
        }
        if let EK::Bool(v) = e.kind {
            return Some(v);
        }
        let EK::Call(Target::Inst(i), args, site) = &e.kind else {
            return None;
        };
        if !args.is_empty() || self.origins[*site as usize] != 0 {
            return None;
        }
        self.constants[*i]
    }

    fn known(&self, c: &Expr<CTy>, scalars: &Scalars) -> Option<bool> {
        if let EK::Copy(Place::Local(l)) = c.kind {
            if let Some(&v) = self.params.get(&l) {
                return Some(v);
            }
        }
        let Scalar::Bool(value) = scalars.eval(c, self.origins)? else {
            return None;
        };
        Some(value)
    }

    fn simplify(&self, b: &mut Vec<Stmt<CTy>>) -> Arm {
        let mut arm = Arm::default();
        let mut scalars = Scalars::default();
        let mut out = Vec::with_capacity(b.len());
        for mut stmt in b.drain(..) {
            match &mut stmt {
                Stmt::If(c, yes, no) => {
                    let a = self.simplify(yes);
                    let b = self.simplify(no);
                    let binding = self.binding(c, out.last());
                    let known = binding.or_else(|| self.known(c, &scalars));
                    if let Some(taken) = known {
                        let (keep, discard) = if taken { (&a, &b) } else { (&b, &a) };
                        if keep.can_replace(discard) {
                            if binding.is_some() {
                                out.pop();
                            }
                            let selected = if taken { yes } else { no };
                            for stmt in selected.iter() {
                                scalars.observe(stmt, self.origins);
                            }
                            out.append(selected);
                            arm.include(if taken { a } else { b });
                            continue;
                        }
                    }
                    arm.include(a);
                    arm.include(b);
                }
                Stmt::Loop(body, step, _) => {
                    arm.include(self.simplify(body));
                    arm.include(self.simplify(step));
                }
                Stmt::Region { body, .. } => arm.include(self.simplify(body)),
                Stmt::Switch(_, arms) => {
                    for case in arms {
                        arm.include(self.simplify(case));
                    }
                }
                Stmt::Check { .. } => arm.checks = true,
                Stmt::Assign(Place::Local(l), _) => {
                    arm.assigns.insert(*l);
                }
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(..)
                | Stmt::Expr(_)
                | Stmt::Assign(..)
                | Stmt::Break
                | Stmt::Continue
                | Stmt::Return(_)
                | Stmt::Yield(_)
                | Stmt::LendOut(_)
                | Stmt::Drop(_)
                | Stmt::Event(_)
                | Stmt::Fact(_) => {}
            }
            scalars.observe(&stmt, self.origins);
            out.push(stmt);
        }
        *b = out;
        arm
    }
}

/// Calls to a shared body must all participate in the flag proof. Compute
/// the redirect map first, then join the arguments at their final targets.
pub fn submission(fs: &[Func<CTy>], p: &Program, stack: &Stack, log: Log) -> Vec<Func<CTy>> {
    let to = targets(fs, &|t| p.plain(t), |i| stack.checked(i));
    let constants: Vec<_> = fs
        .iter()
        .enumerate()
        .map(|(i, f)| if stack.checked(i) { None } else { constant(f) })
        .collect();
    let mut flags: Vec<_> = fs
        .iter()
        .map(|f| vec![Flag::Unseen; f.params.len()])
        .collect();
    let mut out = fs.to_vec();
    for f in &mut out {
        visit_calls(&mut f.body, &mut |t, args| {
            if let Target::Inst(i) = t {
                for (v, arg) in flags[to[*i]].iter_mut().zip(args) {
                    v.observe(arg);
                }
            }
        });
    }
    with_inputs(fs, p, |v| {
        for (i, f) in out.iter_mut().enumerate() {
            let mut fixed = BTreeMap::new();
            for (&(l, mode), flag) in f.params.iter().zip(&flags[i]) {
                if let Flag::Fixed(value) = flag {
                    if mode == Mode::Read && f.locals[l] == CTy::Bool && !writes(&f.body, l) {
                        fixed.insert(l, *value);
                    }
                }
            }
            let mut runner = Runner {
                i,
                canon: &fs[i],
                v,
                log: log.at(&fs[i].shown),
                keep: &mut |_, _| {},
                proved: Vec::new(),
                faults: Vec::new(),
            };
            runner.pass(true, "submission", f, |f| {
                visit_targets(&mut f.body, &mut |t| {
                    if let Target::Inst(j) = t {
                        *j = to[*j];
                    }
                });
                Conditions {
                    params: fixed,
                    uses: local_uses(f.locals.len(), &f.params, &mut f.body),
                    constants: &constants,
                    origins: &f.origins,
                }
                .function(&mut f.body, f.region.is_some());
            });
            runner.pass(!f.drops.is_empty(), "storage", f, storage::simplify);
            assert!(runner.faults.is_empty(), "{:?}", runner.faults);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn forwarding_requires_the_same_storage_and_call_contract() {
        let mut callee = func(vec![]);
        callee.params.push((0, Mode::Read));
        callee.locals[0] = CTy::Bool;
        callee.ret = CTy::Bool;
        let mut wrapper = callee.clone();
        let args = vec![Arg::Value(e(EK::Copy(Place::Local(0))))];
        wrapper
            .body
            .push(Stmt::Return(Some(e(EK::Call(Target::Inst(0), args, 0)))));
        let fs = &[callee];
        assert_eq!(forwards(&wrapper, fs, &|_| true), Some(0));
        assert_eq!(forwards(&wrapper, fs, &|_| false), None);
        wrapper.drops.push(0);
        assert_eq!(forwards(&wrapper, fs, &|_| true), None);
        wrapper.drops.clear();
        wrapper.params[0].1 = Mode::Own;
        assert_eq!(forwards(&wrapper, fs, &|_| true), None);
    }

    #[test]
    fn sharing_excludes_checked_frames_regions_and_different_cleanup() {
        let f = func(vec![]);
        let mut fs = vec![f; 6];
        fs[3].drops.push(0);
        fs[4].region = Some((Hands::Owned, CTy::Int));
        fs[5] = fs[4].clone();
        assert_eq!(targets(&fs, &|_| true, |i| i == 1), [0, 1, 0, 3, 4, 5]);
    }

    #[test]
    fn constant_arithmetic_can_cut_off_a_fallback_but_a_fault_or_call_cannot() {
        use cpl_ty::intr::Intr;
        let int = |kind| Expr {
            ty: CTy::Int,
            ..e(kind)
        };
        let pair = |a, b| vec![Arg::Value(int(a)), Arg::Value(int(b))];
        let read = || EK::Copy(Place::Local(0));
        for (divisor, origin, intervening, result) in [
            (4, 0, None, Some(1)),
            (3, 0, None, Some(2)),
            (0, 0, None, None),
            (4, 1, None, None),
            (
                4,
                0,
                Some(Stmt::Expr(e(EK::Call(
                    Target::Inst(0),
                    vec![Arg::Lend(Place::Local(0))],
                    0,
                )))),
                None,
            ),
        ] {
            let rem = int(EK::Intr(Intr::Rem, pair(EK::Int(8), EK::Int(divisor)), 0));
            let test = e(EK::Intr(Intr::Eq, pair(read(), EK::Int(0)), 0));
            let mut f = func(vec![Stmt::Let(0, rem)]);
            f.body.extend(intervening);
            f.body.push(Stmt::If(
                test,
                vec![Stmt::Return(Some(int(EK::Int(1))))],
                vec![],
            ));
            f.body.push(Stmt::Return(Some(int(EK::Int(2)))));
            Conditions {
                params: BTreeMap::new(),
                uses: vec![2],
                constants: &[],
                origins: &[origin],
            }
            .function(&mut f.body, false);
            if let Some(value) = result {
                assert_eq!(f.body[1..], [Stmt::Return(Some(int(EK::Int(value))))]);
            } else {
                assert!(matches!(
                    f.body.as_slice(),
                    [.., Stmt::If(..), Stmt::Return(_)]
                ));
            }
        }
    }

    #[test]
    fn a_literal_call_can_disappear_only_without_a_site_or_a_discarded_check() {
        let mut f = func(vec![Stmt::Return(Some(e(EK::Bool(false))))]);
        f.ret = CTy::Bool;
        let constants = [constant(&f)];
        let check = Stmt::Check {
            kind: cpl_ty::intr::CheckKind::Assert,
            cond: e(EK::Bool(false)),
            msg: String::new(),
            site: 0,
        };
        for (origin, arm, folded) in [
            (0, vec![], true),
            (1, vec![], false),
            (0, vec![check], false),
        ] {
            let mut body = vec![
                Stmt::Let(0, e(EK::Call(Target::Inst(0), vec![], 0))),
                Stmt::If(e(EK::Copy(Place::Local(0))), arm, vec![Stmt::Return(None)]),
            ];
            Conditions {
                params: BTreeMap::new(),
                uses: vec![2],
                constants: &constants,
                origins: &[origin],
            }
            .simplify(&mut body);
            assert_eq!(matches!(body.as_slice(), [Stmt::Return(None)]), folded);
        }
    }
}
