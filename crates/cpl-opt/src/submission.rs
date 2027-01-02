//! Whole-program reductions for the C++ file. Only the printer gets the result.
//! Keep the original instance numbers: stack charges, sites and event labels refer
//! to them. CallOrder visits just the bodies still reachable after these rewrites.
use super::*;
use cpl_ir::ops::{self, Scalar};
use cpl_ir::run::Stack;
use std::collections::BTreeMap;

mod copies;
mod fields;
mod headers;
mod indexed;
mod invariant;
mod leaves;
mod literals;
mod operands;
mod payloads;
mod readers;
mod results;
mod sinks;
mod snapshots;
mod storage;
mod values;
mod walks;
use values::{constant, Known, Scalars};

/// A parameter is fixed only if every call supplies the same literal. Canonicalization
/// has expanded indirect calls to their possible targets, including callbacks.
#[derive(Clone, Copy, Default, PartialEq)]
enum Parameter {
    #[default]
    Unseen,
    Fixed(Scalar),
    Varying,
}

impl Parameter {
    fn observe(&mut self, arg: &Arg<CTy>) {
        let literal = match arg {
            Arg::Value(e) => values::literal(e),
            Arg::View(_) | Arg::Lend(_) => None,
        };
        let Some(Known::Scalar(value)) = literal else {
            *self = Parameter::Varying;
            return;
        };
        let fixed = Parameter::Fixed(value);
        *self = if *self == Parameter::Unseen || *self == fixed {
            fixed
        } else {
            Parameter::Varying
        };
    }
}

/// Ownership can stage the result in an empty slot and immediately move it
/// out. The slot owns nothing on entry or exit, including on a failed call.
fn returned(f: &Func<CTy>) -> Option<&Expr<CTy>> {
    if let [Stmt::Return(Some(value))] = &f.body[..] {
        return f.drops.is_empty().then_some(value);
    }
    let [Stmt::Drop(Place::Local(l)), Stmt::Let(t, value), Stmt::Return(Some(ret))] = &f.body[..]
    else {
        return None;
    };
    (l == t
        && f.drops == [*l]
        && !f.params.iter().any(|(p, _)| p == l)
        && ret.kind == EK::Move(Place::Local(*l)))
    .then_some(value)
}

/// An unchecked wrapper may be bypassed if it forwards the exact incoming
/// values, in order, with no site, copy, drop, callback or change of mode.
fn forwards(f: &Func<CTy>, fs: &[Func<CTy>], plain: &dyn Fn(&CTy) -> bool) -> Option<usize> {
    let EK::Call(Target::Inst(to), args, site) = &returned(f)?.kind else {
        return None;
    };
    let g = &fs[*to];
    if f.origins[*site as usize] != 0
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

struct Conditions<'a> {
    func: usize,
    proved: &'a mut Vec<Proved>,
    fixed: Vec<(Place, Scalar)>,
    uses: Vec<usize>,
    constants: &'a [Option<Known>],
    globals: &'a BTreeMap<usize, Scalar>,
    origins: &'a [u32],
}

/// The bindings the initialization verifier sees, even along paths that return early.
fn binding(stmt: &Stmt<CTy>) -> Option<usize> {
    let (Stmt::Let(l, _) | Stmt::Assign(Place::Local(l), _) | Stmt::Region { var: l, .. }) = stmt
    else {
        return None;
    };
    Some(*l)
}

struct Unreachable {
    checks: Vec<Proved>,
    bindings: BTreeSet<usize>,
}

impl Conditions<'_> {
    /// Collect what a rewrite would remove, unless it would also remove
    /// a marker the verifier uses to allow subsequent uninitialized reads.
    fn unreachable(&self, dead: &[Stmt<CTy>]) -> Option<Unreachable> {
        let mut checks = Vec::new();
        let mut bindings = BTreeSet::new();
        let marker = borrow::any_stmt(dead, &mut |s| {
            if let Some(l) = binding(s) {
                bindings.insert(l);
            }
            if let Stmt::Check {
                kind, site, cond, ..
            } = s
            {
                checks.push(Proved {
                    func: self.func,
                    kind: *kind,
                    site: *site,
                });
                return matches!(cond.kind, EK::Bool(false));
            }
            matches!(s, Stmt::Switch(_, arms) if arms.is_empty())
        });
        (!marker).then_some(Unreachable { checks, bindings })
    }

    /// An if-expression may only store its result in the discarded arm
    /// because the chosen arm returns. Later code can still name it.
    fn discard_proofs(
        &self,
        dead: &mut [Stmt<CTy>],
        kept: &[Stmt<CTy>],
        before: &[Stmt<CTy>],
    ) -> Option<Vec<Proved>> {
        let Unreachable {
            checks,
            mut bindings,
        } = self.unreachable(dead)?;
        if !bindings.is_empty() {
            let local = local_uses(self.uses.len(), &[], dead);
            bindings.retain(|&l| local[l] != self.uses[l]);
            // A call can invalidate the value of a scalar without undoing
            // its binding. Check the retained prefix, including folded arms.
            bindings.retain(|&l| {
                !before
                    .iter()
                    .any(|s| matches!(s, Stmt::Let(i, e) if *i == l && matches!(e.ty, CTy::Int | CTy::Bool)))
            });
        }
        bindings.retain(|&l| !borrow::any_stmt(kept, &mut |s| binding(s) == Some(l)));
        bindings.is_empty().then_some(checks)
    }

    fn function(&mut self, body: &mut Vec<Stmt<CTy>>, region: bool) {
        self.simplify(body);
        // Only at function scope: no enclosing block can depend on stores
        // beyond this return. A region has a distinct callback convention.
        if region {
            return;
        }
        if let Some(last) = body.iter().position(|s| matches!(s, Stmt::Return(_))) {
            let tail = &body[last + 1..];
            if let Some(removed) = self.unreachable(tail) {
                self.proved.extend(removed.checks);
                body.truncate(last + 1);
            }
        }
    }

    /// A single-use binding immediately before the test can disappear
    /// with it. Only erase calls with no source line.
    fn removable(&self, cond: &Expr<CTy>, prev: Option<&Stmt<CTy>>) -> bool {
        let (EK::Copy(Place::Local(l)), Some(Stmt::Let(temp, e))) = (&cond.kind, prev) else {
            return false;
        };
        if temp != l || self.uses[*l] != 2 {
            return false;
        }
        matches!(e.kind, EK::Bool(_))
            || matches!(&e.kind, EK::Call(Target::Inst(i), args, site)
                if args.is_empty() && self.origins[*site as usize] == 0 && self.constants[*i].is_some())
    }

    fn known(&self, c: &Expr<CTy>, scalars: &Scalars) -> Option<bool> {
        let Scalar::Bool(value) = scalars.eval(c, self)? else {
            return None;
        };
        Some(value)
    }

    fn simplify(&mut self, b: &mut Vec<Stmt<CTy>>) {
        let mut scalars = Scalars::default();
        let mut out = Vec::with_capacity(b.len());
        for mut stmt in b.drain(..) {
            match &mut stmt {
                Stmt::If(c, yes, no) => {
                    self.simplify(yes);
                    self.simplify(no);
                    if let Some(taken) = self.known(c, &scalars) {
                        let (kept, dead) = if taken { (yes, no) } else { (no, yes) };
                        if let Some(checks) = self.discard_proofs(dead, kept, &out) {
                            self.proved.extend(checks);
                            if self.removable(c, out.last()) {
                                out.pop();
                            }
                            for stmt in kept.iter() {
                                scalars.observe(stmt, self);
                            }
                            out.append(kept);
                            continue;
                        }
                    }
                }
                Stmt::Loop(body, step, _) => {
                    self.simplify(body);
                    self.simplify(step);
                }
                Stmt::Region { body, .. } => self.simplify(body),
                Stmt::Switch(_, arms) => arms.iter_mut().for_each(|case| self.simplify(case)),
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(..)
                | Stmt::Expr(_)
                | Stmt::Assign(..)
                | Stmt::Check { .. }
                | Stmt::Break
                | Stmt::Continue
                | Stmt::Return(_)
                | Stmt::Yield(_)
                | Stmt::LendOut(_)
                | Stmt::Drop(_)
                | Stmt::Event(_)
                | Stmt::Fact(_) => {}
            }
            scalars.observe(&stmt, self);
            out.push(stmt);
        }
        *b = out;
    }
}

/// Calls to a shared body must all participate in the parameter proof. Compute
/// the redirect map first, then join the arguments at their final targets.
fn parameters(fs: &mut [Func<CTy>], to: &[usize]) -> Vec<Vec<Parameter>> {
    let mut parameters: Vec<_> = fs
        .iter()
        .map(|f| vec![Parameter::Unseen; f.params.len()])
        .collect();
    for f in fs {
        visit_calls(&mut f.body, &mut |t, args| {
            if let Target::Inst(i) = t {
                for (v, arg) in parameters[to[*i]].iter_mut().zip(args) {
                    v.observe(arg);
                }
            }
        });
    }
    parameters
}

fn fixed_inputs(
    f: &Func<CTy>,
    fields: &fields::Fields,
    parameters: &[Parameter],
) -> Vec<(Place, Scalar)> {
    let mut fixed = fields.of(f);
    for (&(l, mode), parameter) in f.params.iter().zip(parameters) {
        if let Parameter::Fixed(value) = parameter {
            if mode == Mode::Read
                && matches!(f.locals[l], CTy::Bool | CTy::Int)
                && !writes(&f.body, l)
            {
                fixed.push((Place::Local(l), *value));
            }
        }
    }
    fixed
}

fn constants(fs: &[Func<CTy>], stack: &Stack) -> Vec<Option<Known>> {
    fs.iter()
        .enumerate()
        .map(|(i, f)| if stack.checked(i) { None } else { constant(f) })
        .collect()
}

fn new_flags(
    f: &Func<CTy>,
    before: &fields::Fields,
    after: &fields::Fields,
) -> Vec<(Place, Scalar)> {
    let previous = before.of(f);
    let mut fixed = after.of(f);
    fixed.retain(|fact| !previous.contains(fact));
    fixed
}

/// Simplify scalar code first so storage decisions see all callees in
/// the same state, regardless of instance order.
pub fn submission(fs: &[Func<CTy>], p: &Program, stack: &Stack, log: Log) -> Vec<Func<CTy>> {
    let to = targets(fs, &|t| p.plain(t), |i| stack.checked(i));
    let constants = constants(fs, stack);
    let globals = values::globals(fs, &fs[p.main].body, &p.consts, &constants);
    let mut out = fs.to_vec();
    let fields = fields::Fields::new(fs, &p.globals);
    let parameters = parameters(&mut out, &to);
    with_inputs(fs, p, |v| {
        let runner = |i: usize, proved| Runner {
            i,
            canon: &fs[i],
            v,
            log: log.at(&fs[i].shown),
            keep: |_: &'static str, _: &Func<CTy>| {},
            proved,
            faults: Vec::new(),
        };
        let simplify = |i, f: &mut Func<CTy>, proved: &mut Vec<Proved>, fixed| {
            Conditions {
                func: i,
                proved,
                fixed,
                uses: local_uses(f.locals.len(), &f.params, &mut f.body),
                constants: &constants,
                globals: &globals,
                origins: &f.origins,
            }
            .function(&mut f.body, f.region.is_some());
        };
        let mut proofs = Vec::with_capacity(fs.len());
        for (i, f) in out.iter_mut().enumerate() {
            let fixed = fixed_inputs(f, &fields, &parameters[i]);
            let mut runner = runner(i, Vec::new());
            runner.pass(true, "submission", f, |f, proved| {
                visit_targets(&mut f.body, &mut |t| {
                    if let Target::Inst(j) = t {
                        *j = to[*j];
                    }
                });
                simplify(i, f, proved, fixed);
            });
            assert!(runner.faults.is_empty(), "{:?}", runner.faults);
            proofs.push(runner.proved);
        }
        // Removing a branch can remove the only constructor with a
        // different flag. Recheck once, before inlining, and revisit
        // only functions whose parameters acquired a new fact.
        let refined = fields::Fields::new(&out, &p.globals);
        for (i, (f, proof)) in out.iter_mut().zip(&mut proofs).enumerate() {
            let fixed = new_flags(f, &fields, &refined);
            let mut runner = runner(i, std::mem::take(proof));
            runner.pass(!fixed.is_empty(), "refine_flags", f, |f, proved| {
                simplify(i, f, proved, fixed);
            });
            runner.pass(true, "leaves", f, |f, _| leaves::inline(f, fs, stack, p));
            runner.pass(true, "copies", f, |f, _| {
                copies::forward(f, &|t| p.plain(t))
            });
            runner.pass(true, "operands", f, |f, _| operands::simplify(f, fs));
            runner.pass(true, "unused", f, |f, _| operands::discard_unused(f));
            assert!(runner.faults.is_empty(), "{:?}", runner.faults);
            *proof = runner.proved;
        }
        // A removed check can leave scalar computations in a constructor.
        // Discover headers only after eliminating those dead computations.
        let storage = storage::Analysis::new(&mut out, p, stack);
        for (i, (f, proved)) in out.iter_mut().zip(proofs).enumerate() {
            let mut runner = runner(i, proved);
            if !f.drops.is_empty() {
                storage.apply(&mut runner, f, p, fs);
            }
            runner.pass(true, "results", f, |f, _| {
                results::forward(f, fs, &|t| p.plain(t));
            });
            runner.pass(!f.drops.is_empty(), "consumed", f, |f, _| {
                storage::consumed(f, fs)
            });
            assert!(runner.faults.is_empty(), "{:?}", runner.faults);
        }
    });
    out
}

pub use literals::shared_literals;
pub use sinks::write_only;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn integer_parameters_require_agreement_at_every_call() {
        let arg = |kind| {
            Arg::Value(Expr {
                ty: CTy::Int,
                ..e(kind)
            })
        };
        for other in [
            arg(EK::Int(1)),
            arg(EK::Copy(Place::Local(0))),
            Arg::View(Place::Global(0)),
        ] {
            let mut param = Parameter::Unseen;
            param.observe(&arg(EK::Int(0)));
            param.observe(&arg(EK::Int(0)));
            assert!(matches!(param, Parameter::Fixed(Scalar::Int(0))));
            param.observe(&other);
            param.observe(&arg(EK::Int(0)));
            assert!(matches!(param, Parameter::Varying));
        }
    }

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
        let direct = wrapper.body.pop().unwrap();
        let Stmt::Return(Some(call)) = direct else {
            unreachable!()
        };
        wrapper.locals.push(CTy::Bool);
        wrapper.drops.push(1);
        wrapper.body = vec![
            Stmt::Drop(Place::Local(1)),
            Stmt::Let(1, call),
            Stmt::Return(Some(e(EK::Move(Place::Local(1))))),
        ];
        assert_eq!(forwards(&wrapper, fs, &|_| true), Some(0));
        wrapper.params[0].1 = Mode::Own;
        assert_eq!(forwards(&wrapper, fs, &|_| true), None);
        wrapper.params[0].1 = Mode::Read;
        wrapper.body[2] = Stmt::Return(Some(e(EK::Copy(Place::Local(1)))));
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
                func: 0,
                proved: &mut vec![],
                fixed: vec![],
                uses: vec![2],
                constants: &[],
                globals: &BTreeMap::new(),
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
    fn tag_proof_accounts_for_unreachable_checks_and_keeps_the_call() {
        let ty = |i| {
            CTy::Struct(
                cpl_ty::ty::StructId(cpl_base::ids::ItemNo(i)),
                Default::default(),
                vec![],
            )
        };
        let tagged = |kind| Expr {
            ty: ty(0),
            ..e(kind)
        };
        let payload = Expr {
            ty: ty(1),
            ..e(EK::MakeStruct(vec![]))
        };
        let mut choose = func(vec![Stmt::Return(Some(tagged(EK::MakeUnion(
            1,
            Box::new(payload),
        ))))]);
        choose.ret = ty(0);
        choose.locals[0] = CTy::Bool;
        choose.params.push((0, Mode::Read));
        let call = Stmt::Let(
            0,
            tagged(EK::Call(
                Target::Inst(0),
                vec![Arg::Value(e(EK::Bool(true)))],
                0,
            )),
        );
        let int = |kind| Expr {
            ty: CTy::Int,
            ..e(kind)
        };
        let test = e(EK::Intr(
            cpl_ty::intr::Intr::Eq,
            vec![
                Arg::Value(int(EK::Tag(Place::Local(0)))),
                Arg::Value(int(EK::Int(0))),
            ],
            0,
        ));
        let kind = cpl_ty::intr::CheckKind::Assert;
        let check = Stmt::Check {
            kind,
            site: 0,
            cond: e(EK::Copy(Place::Local(1))),
            msg: String::new(),
        };
        let branch = Stmt::If(test, vec![Stmt::Let(1, e(EK::Bool(false))), check], vec![]);
        let mut f = func(vec![call.clone(), branch]);
        f.locals = vec![ty(0), CTy::Bool];
        f.ret = CTy::Unit;
        let original = f.clone();
        let mut proved = Vec::new();
        Conditions {
            func: 1,
            proved: &mut proved,
            fixed: vec![],
            uses: local_uses(f.locals.len(), &f.params, &mut f.body),
            constants: &[constant(&choose)],
            globals: &BTreeMap::new(),
            origins: &[0],
        }
        .function(&mut f.body, false);
        assert_eq!(f.body, [call]);
        assert_eq!(
            proved,
            [Proved {
                func: 1,
                kind,
                site: 0
            }]
        );
        assert!(cpl_ir::verify::accounted(1, &original, &f, &proved).is_empty());
    }

    #[test]
    fn checks_after_a_function_return_are_accounted_for() {
        let check = Stmt::Check {
            kind: cpl_ty::intr::CheckKind::Assert,
            cond: e(EK::Bool(true)),
            msg: String::new(),
            site: 0,
        };
        let mut f = func(vec![check.clone(), Stmt::Return(None), check.clone()]);
        f.ret = CTy::Unit;
        let original = f.clone();
        let mut proved = Vec::new();
        Conditions {
            func: 0,
            proved: &mut proved,
            fixed: vec![],
            uses: vec![0],
            constants: &[],
            globals: &BTreeMap::new(),
            origins: &[0],
        }
        .function(&mut f.body, false);
        assert_eq!(f.body, [check, Stmt::Return(None)]);
        assert_eq!(proved.len(), 1);
        assert!(cpl_ir::verify::accounted(0, &original, &f, &proved).is_empty());
    }

    #[test]
    fn rejected_early_return_keeps_the_result_binding_and_its_checks() {
        let check = Stmt::Check {
            kind: cpl_ty::intr::CheckKind::Assert,
            cond: e(EK::Copy(Place::Local(0))),
            msg: String::new(),
            site: 0,
        };
        let store = Stmt::Assign(Place::Local(0), e(EK::Bool(true)));
        let mut body = vec![
            Stmt::If(
                e(EK::Bool(false)),
                vec![store, check],
                vec![Stmt::Return(Some(e(EK::Bool(false))))],
            ),
            Stmt::Return(Some(e(EK::Copy(Place::Local(0))))),
        ];
        let original = body.clone();
        let mut proved = Vec::new();
        Conditions {
            func: 0,
            proved: &mut proved,
            fixed: vec![],
            uses: local_uses(1, &[], &mut body),
            constants: &[],
            globals: &BTreeMap::new(),
            origins: &[0],
        }
        .function(&mut body, false);
        assert_eq!(body, original);
        assert!(proved.is_empty());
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
                func: 0,
                proved: &mut vec![],
                fixed: vec![],
                uses: vec![2],
                constants: &constants,
                globals: &BTreeMap::new(),
                origins: &[origin],
            }
            .simplify(&mut body);
            assert_eq!(matches!(body.as_slice(), [Stmt::Return(None)]), folded);
        }
    }
}
