//! Simplify scalar operations and fold a temporary into the next operation
//! or call. C++ may evaluate arguments in any order, so every argument must be a read or a
//! reference to a place. Only the outer operation may trap or have effects.
use super::*;
use cpl_ty::intr::Intr;

// Keep generated expressions shallow even for long chains of bindings.
pub(super) const MAX_DEPTH: usize = 8;

/// Positions evaluated once on entry to the statement. Exclude stores
/// through projections and tests that a switch may evaluate repeatedly.
pub(super) fn consumer(stmt: &mut Stmt<CTy>) -> Option<&mut Expr<CTy>> {
    let (Stmt::Let(_, expr)
    | Stmt::Assign(Place::Local(_), expr)
    | Stmt::Expr(expr)
    | Stmt::If(expr, ..)
    | Stmt::Return(Some(expr))) = stmt
    else {
        return None;
    };
    Some(expr)
}

pub(super) fn simplify(f: &mut Func<CTy>, fs: &[Func<CTy>]) {
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let private = copies::private_locals(f);
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut out = Vec::with_capacity(block.len());
        for mut stmt in block.drain(..) {
            let Some(expr) = consumer(&mut stmt) else {
                out.push(stmt);
                continue;
            };
            // An argument list may have many adjacent bindings. Bound
            // the number of scans so work stays linear in its arity.
            for i in (out.len().saturating_sub(MAX_DEPTH)..out.len()).rev() {
                let (prefix, crossed) = out.split_at_mut(i + 1);
                let Some(Stmt::Let(l, value)) = prefix.last_mut() else {
                    continue;
                };
                if uses[*l] != 2
                    || f.locals[*l] != value.ty
                    || !read(value, MAX_DEPTH)
                    || !crossed.is_empty() && !stable(value, crossed, &private)
                    || !substitute(expr, fs, *l, value)
                {
                    continue;
                }
                out.remove(i);
            }
            reduce_division(expr);
            let store = select_extreme(&mut stmt, &mut f.locals)
                .or_else(|| select_count(&mut stmt, &mut f.locals, &f.params));
            out.push(stmt);
            out.extend(store);
        }
        *block = out;
    });
}

/// A non-faulting scalar read may also cross other statements when
/// every input is a private local and stays unchanged throughout.
fn stable(value: &Expr<CTy>, crossed: &[Stmt<CTy>], private: &[bool]) -> bool {
    if let EK::Copy(Place::Local(l)) = value.kind {
        return private[l] && !borrow::written(crossed, l, &Place::Local(l));
    }
    if let EK::Intr(_, xs, _) = &value.kind {
        return xs
            .iter()
            .all(|x| matches!(x, Arg::Value(v) if stable(v, crossed, private)));
    }
    matches!(value.kind, EK::Int(_) | EK::Bool(_))
}

/// Turn `if p: n += 1` into `n += (if p: 1 else: 0)` so C++ can add
/// the comparison result without branching. The extra read and write on
/// false are safe for an initialized integer local, never an indirect
/// destination. Keep the condition in place and only move wrapping adds.
fn select_count(
    stmt: &mut Stmt<CTy>,
    locals: &mut Vec<CTy>,
    params: &[(usize, Mode)],
) -> Option<Stmt<CTy>> {
    let Stmt::If(_, yes, no) = stmt else {
        return None;
    };
    let ([set], []) = (yes.as_mut_slice(), no.as_slice()) else {
        return None;
    };
    let Stmt::Assign(Place::Local(dst), sum) = set else {
        return None;
    };
    let EK::Intr(Intr::AddWrap, args, _) = &mut sum.kind else {
        return None;
    };
    let [Arg::Value(old), Arg::Value(step)] = args.as_mut_slice() else {
        return None;
    };
    if locals[*dst] != CTy::Int
        || old.kind != EK::Copy(Place::Local(*dst))
        || step.kind != EK::Int(1)
        || params.iter().any(|(l, _)| l == dst)
    {
        return None;
    }
    let delta = Place::Local(locals.len());
    locals.push(CTy::Int);
    let assign = |n| {
        Stmt::Assign(
            delta.clone(),
            Expr {
                kind: EK::Int(n),
                ..step.clone()
            },
        )
    };
    no.push(assign(0));
    let one = assign(1);
    step.kind = EK::Copy(delta);
    Some(std::mem::replace(set, one))
}

/// Turn a conditional integer store into a selection followed by one
/// store, so C++ can use a conditional move for a dense min/max update.
/// Copy forwarding can leave the candidate live outside a lender. Select
/// into a fresh local so neither operand is clobbered. Both paths already
/// read the destination and only set a boolean before the final store.
fn select_extreme(stmt: &mut Stmt<CTy>, locals: &mut Vec<CTy>) -> Option<Stmt<CTy>> {
    let Stmt::If(cond, yes, no) = stmt else {
        return None;
    };
    let EK::Intr(Intr::Lt | Intr::Gt, args, _) = &cond.kind else {
        return None;
    };
    let [Arg::Value(new), Arg::Value(old)] = args.as_slice() else {
        return None;
    };
    let [Stmt::Assign(Place::Local(dst), rhs), _] = yes.as_slice() else {
        return None;
    };
    let (flag, true) = flag_set(yes)? else {
        return None;
    };
    if no.len() != 1
        || flag_set(no) != Some((flag, false))
        || new.ty != CTy::Int
        || !matches!(new.kind, EK::Copy(Place::Local(_)))
        || rhs.kind != new.kind
        || old.kind != EK::Copy(Place::Local(*dst))
    {
        return None;
    }
    let selected = Place::Local(locals.len());
    locals.push(CTy::Int);
    let store = Stmt::Assign(
        Place::Local(*dst),
        Expr {
            kind: EK::Copy(selected.clone()),
            ..rhs.clone()
        },
    );
    yes[0] = Stmt::Assign(selected.clone(), new.clone());
    no.insert(0, Stmt::Assign(selected, old.clone()));
    Some(store)
}

/// For positive 2^k the Euclidean quotient rounds down, exactly like
/// arithmetic right shift, and the low k bits give the nonnegative
/// remainder even for a negative dividend (R01.5.2). Keep the dividend
/// and its evaluation order. No new fault is possible: k is in 1..=62.
fn reduce_division(e: &mut Expr<CTy>) {
    let EK::Intr(op @ (Intr::Div | Intr::Rem | Intr::DivOrZero | Intr::RemOrZero), args, _) =
        &mut e.kind
    else {
        return;
    };
    let [Arg::Value(x), Arg::Value(y)] = args.as_mut_slice() else {
        return;
    };
    let EK::Int(d) = y.kind else { return };
    if x.ty != CTy::Int || y.ty != CTy::Int || d <= 1 || d.count_ones() != 1 {
        return;
    }
    if matches!(op, Intr::Div | Intr::DivOrZero) {
        *op = Intr::Shr;
        y.kind = EK::Int(i64::from(d.trailing_zeros()));
    } else {
        *op = Intr::BitAnd;
        y.kind = EK::Int(d - 1);
    }
}

/// A short-circuit test may use its own partial result to decide whether
/// to finish computing it. That read disappears with the result.
fn guarded(s: &Stmt<CTy>) -> Option<usize> {
    let Stmt::If(test, yes, no) = s else {
        return None;
    };
    let EK::Copy(Place::Local(l)) = test.kind else {
        return None;
    };
    let (([set], []) | ([], [set])) = (yes.as_slice(), no.as_slice()) else {
        return None;
    };
    matches!(set, Stmt::Assign(Place::Local(to), e) if *to == l && read(e, MAX_DEPTH)).then_some(l)
}

/// A removed check can leave a whole chain of bounds computations.
/// A read in a discardable store is needed only if its destination is.
/// Every other mention roots the search, including parameters, lends,
/// callback captures and indices in slots that are still used.
pub(super) fn discard_unused(f: &mut Func<CTy>) {
    let mut reads = local_uses(f.locals.len(), &f.params, &mut f.body);
    let mut inputs = vec![Vec::new(); reads.len()];
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        for s in block {
            if let Some(l) = guarded(s) {
                // Its assignment is visited separately in the nested block.
                reads[l] -= 1;
            }
            let (Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e)) = s else {
                continue;
            };
            let dst = *l;
            if !scalar(&f.locals[dst]) || !read(e, MAX_DEPTH) {
                reads[dst] -= 1;
                continue;
            }
            visit_places(std::slice::from_mut(s), &mut |p| {
                if let Some(src) = p.local() {
                    reads[src] -= 1;
                    if src != dst {
                        inputs[dst].push(src);
                    }
                }
            });
        }
    });
    let mut live: Vec<_> = (0..reads.len()).filter(|&l| reads[l] != 0).collect();
    while let Some(l) = live.pop() {
        for &src in &inputs[l] {
            if reads[src] == 0 {
                reads[src] = 1;
                live.push(src);
            }
        }
    }
    borrow::retain(&mut f.body, &|s| {
        if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = s {
            return reads[*l] != 0 || !scalar(&f.locals[*l]) || !read(e, MAX_DEPTH);
        }
        guarded(s).is_none_or(|l| reads[l] != 0)
    });
}

pub(super) fn read(e: &Expr<CTy>, depth: usize) -> bool {
    if depth == 0 || !scalar(&e.ty) || e.ty == CTy::F64 {
        return false;
    }
    if let EK::Intr(op, args, _) = &e.kind {
        return ops::on_scalars(*op)
            && !ops::can_fault(*op)
            && !op.effectful()
            && args
                .iter()
                .all(|a| matches!(a, Arg::Value(x) if read(x, depth - 1)));
    }
    matches!(e.kind, EK::Copy(_) | EK::Tag(_) | EK::Bool(_))
        || matches!(e.kind, EK::Int(_)) && matches!(e.ty, CTy::Int | CTy::Dom(_))
}

fn substitute(e: &mut Expr<CTy>, fs: &[Func<CTy>], l: usize, value: &mut Expr<CTy>) -> bool {
    let reads_slot = |x: &Expr<CTy>| x.kind == EK::Copy(Place::Local(l)) && x.ty == value.ty;
    if reads_slot(e) {
        std::mem::swap(e, value);
        return true;
    }
    if let EK::MakeStruct(fields) = &mut e.kind {
        if !fields.iter().all(|x| read(x, MAX_DEPTH)) {
            return false;
        }
        if let Some(x) = fields.iter_mut().find(|x| reads_slot(x)) {
            std::mem::swap(x, value);
            return true;
        }
        return false;
    }
    argument(
        e,
        fs,
        l,
        value,
        |a| !matches!(a, Arg::Value(x) if !read(x, MAX_DEPTH)),
    )
}

/// Each sibling argument must be safe to evaluate on either side of
/// the substituted value, which is always passed by value.
pub(super) fn argument(
    e: &mut Expr<CTy>,
    fs: &[Func<CTy>],
    l: usize,
    value: &mut Expr<CTy>,
    stable: impl Fn(&Arg<CTy>) -> bool,
) -> bool {
    let (args, callee) = if let EK::Call(Target::Inst(i), args, _) = &mut e.kind {
        (args, Some(&fs[*i]))
    } else if let EK::Intr(op, args, _) = &mut e.kind {
        if !ops::on_scalars(*op) {
            return false;
        }
        (args, None)
    } else {
        return false;
    };
    if !args.iter().all(stable) {
        return false;
    }
    for (k, arg) in args.iter_mut().enumerate() {
        let Arg::Value(x) = arg else { continue };
        if x.kind != EK::Copy(Place::Local(l)) || x.ty != value.ty {
            continue;
        }
        // A reference could observe writes by the callee instead of the
        // original snapshot. Fast calls have their own intrinsic lowering.
        if let Some(g) = callee {
            if g.fast.is_some() || g.params[k].1.lent() || g.views.get(k) == Some(&true) {
                return false;
            }
        }
        std::mem::swap(x, value);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    fn int(kind: EK<CTy>) -> Expr<CTy> {
        Expr {
            ty: CTy::Int,
            ..e(kind)
        }
    }

    fn pair(x: Expr<CTy>, y: Expr<CTy>) -> Vec<Arg<CTy>> {
        vec![Arg::Value(x), Arg::Value(y)]
    }

    #[test]
    fn a_discarded_check_can_leave_a_short_circuit_computation() {
        let flag = Place::Local(0);
        let test = e(EK::Copy(flag.clone()));
        let set = Stmt::Assign(flag.clone(), e(EK::Bool(false)));
        for (yes, no) in [(vec![set.clone()], vec![]), (vec![], vec![set.clone()])] {
            let body = vec![
                Stmt::Let(0, e(EK::Bool(true))),
                Stmt::If(test.clone(), yes, no),
            ];
            let mut f = func(body.clone());
            f.locals[0] = CTy::Bool;
            discard_unused(&mut f);
            assert!(f.body.is_empty());

            f.body = body;
            f.body.push(Stmt::Return(Some(test.clone())));
            let before = f.body.clone();
            discard_unused(&mut f);
            assert_eq!(f.body, before);
        }
    }

    #[test]
    fn bounds_inputs_stay_live_only_when_their_result_is_used() {
        let copy = |l| int(EK::Copy(Place::Local(l)));
        let mut f = func(vec![
            Stmt::Let(0, int(EK::Int(1))),
            Stmt::Let(1, copy(0)),
            Stmt::Let(2, int(EK::Intr(Intr::SubWrap, pair(copy(1), copy(0)), 0))),
        ]);
        f.locals = vec![CTy::Int; 3];
        let mut dead = f.clone();
        discard_unused(&mut dead);
        assert!(dead.body.is_empty());

        let slot = Place::Slot(Box::new(Place::Global(0)), 2);
        f.body.push(Stmt::Return(Some(int(EK::Copy(slot)))));
        let before = f.body.clone();
        discard_unused(&mut f);
        assert_eq!(f.body, before);
    }

    #[test]
    fn keep_writes_through_parameters_calls_and_potential_faults() {
        let div = int(EK::Intr(
            Intr::Div,
            pair(int(EK::Int(1)), int(EK::Int(0))),
            0,
        ));
        let call = int(EK::Call(Target::Inst(0), vec![], 0));
        let mut f = func(vec![
            Stmt::Assign(Place::Local(0), int(EK::Int(1))),
            Stmt::Let(1, div),
            Stmt::Let(2, call),
        ]);
        f.locals = vec![CTy::Int; 3];
        f.params = vec![(0, Mode::Mut)];
        let before = f.body.clone();
        discard_unused(&mut f);
        assert_eq!(f.body, before);
    }

    #[test]
    fn a_conditional_count_selects_the_increment_only_for_a_local_counter() {
        let counter = Place::Local(0);
        let old = int(EK::Copy(counter.clone()));
        let test = e(EK::Intr(Intr::Gt, pair(old.clone(), int(EK::Int(3))), 0));
        let add = |op, x| {
            let sum = int(EK::Intr(op, pair(old.clone(), int(x)), 0));
            Stmt::Assign(counter.clone(), sum)
        };
        let count = |op| {
            func(vec![Stmt::If(
                test.clone(),
                vec![add(op, EK::Int(1))],
                vec![],
            )])
        };
        let mut f = count(Intr::AddWrap);
        let mut by_ref = f.clone();
        by_ref.params.push((0, Mode::Mut));
        for mut unchanged in [by_ref, count(Intr::Add)] {
            let before = unchanged.clone();
            simplify(&mut unchanged, &[]);
            assert_eq!(unchanged, before);
        }

        simplify(&mut f, &[]);
        let delta = |n| Stmt::Assign(Place::Local(1), int(EK::Int(n)));
        assert_eq!(f.locals, [CTy::Int, CTy::Int]);
        assert_eq!(
            f.body,
            [
                Stmt::If(test, vec![delta(1)], vec![delta(0)]),
                add(Intr::AddWrap, EK::Copy(Place::Local(1))),
            ]
        );
    }

    #[test]
    fn an_extreme_update_preserves_a_forwarded_candidate_and_the_result_flag() {
        let dst = Place::Local(0);
        let candidate = int(EK::Copy(Place::Local(1)));
        let old = int(EK::Copy(dst.clone()));
        let set = Stmt::Assign(dst, candidate.clone());
        let flag = |v| Stmt::Assign(Place::Local(2), e(EK::Bool(v)));
        for op in [Intr::Lt, Intr::Gt] {
            let cmp = e(EK::Intr(op, pair(candidate.clone(), old.clone()), 0));
            let branch = Stmt::If(
                cmp.clone(),
                vec![set.clone(), flag(true)],
                vec![flag(false)],
            );
            let ret = Stmt::Return(Some(candidate.clone()));
            let mut f = func(vec![branch, ret.clone()]);
            f.locals.extend([CTy::Int, CTy::Bool]);
            f.params.push((1, Mode::Read));
            simplify(&mut f, &[]);
            let take = Stmt::Assign(Place::Local(3), candidate.clone());
            let keep = Stmt::Assign(Place::Local(3), old.clone());
            let select = Stmt::If(cmp, vec![take, flag(true)], vec![keep, flag(false)]);
            let store = Stmt::Assign(Place::Local(0), int(EK::Copy(Place::Local(3))));
            assert_eq!(f.body, [select, store, ret]);
        }
    }

    #[test]
    fn power_of_two_division_preserves_euclidean_results_and_faults() {
        let x = int(EK::Copy(Place::Local(0)));
        let binary = |op, d| int(EK::Intr(op, pair(x.clone(), int(EK::Int(d))), 0));
        for op in [Intr::Div, Intr::Rem, Intr::DivOrZero, Intr::RemOrZero] {
            for k in 1..=62 {
                let d = 1_i64 << k;
                let mut f = func(vec![Stmt::Return(Some(binary(op, d)))]);
                simplify(&mut f, &[]);
                let (reduced, rhs) = if matches!(op, Intr::Div | Intr::DivOrZero) {
                    (Intr::Shr, k)
                } else {
                    (Intr::BitAnd, d - 1)
                };
                assert_eq!(f.body, [Stmt::Return(Some(binary(reduced, rhs)))]);
                for n in [-i64::MAX, -d - 1, -d, -1, 0, 1, d - 1, d, i64::MAX] {
                    assert_eq!(ops::int(op, n, d), ops::int(reduced, n, rhs));
                }
            }
            for d in [-8, -1, 0, 1, 3, i64::MAX] {
                let mut expr = binary(op, d);
                reduce_division(&mut expr);
                assert_eq!(expr, binary(op, d));
            }
        }
    }

    #[test]
    fn only_the_outer_operation_can_fault() {
        let local = int(EK::Copy(Place::Local(0)));
        let one = int(EK::Int(1));
        let binary = |op, x, y| int(EK::Intr(op, pair(x, y), 0));
        let sum = binary(Intr::AddWrap, one.clone(), one.clone());
        let div = binary(Intr::Div, one.clone(), int(EK::Int(0)));
        for (left, right, fold) in [
            (sum.clone(), one.clone(), true),
            (sum.clone(), local.clone(), false),
            (sum, div.clone(), false),
            (div, one, false),
        ] {
            let result = binary(Intr::Sub, local.clone(), right.clone());
            let mut f = func(vec![Stmt::Let(0, left.clone()), Stmt::Return(Some(result))]);
            let before = f.body.clone();
            simplify(&mut f, &[]);
            if fold {
                assert_eq!(f.body, [Stmt::Return(Some(binary(Intr::Sub, left, right)))]);
            } else {
                assert_eq!(f.body, before);
            }
        }
    }

    #[test]
    fn adjacent_scalar_reads_can_feed_a_record_but_never_cross_a_write() {
        let src = int(EK::Copy(Place::Global(0)));
        let local = |i| int(EK::Copy(Place::Local(i)));
        let ty = CTy::Struct(
            cpl_ty::ty::StructId(cpl_base::ids::ItemNo(0)),
            Default::default(),
            vec![],
        );
        let record = |x, y| {
            Stmt::Return(Some(Expr {
                ty: ty.clone(),
                ..e(EK::MakeStruct(vec![x, y]))
            }))
        };
        let mut f = func(vec![
            Stmt::Let(0, src.clone()),
            Stmt::Let(1, local(0)),
            Stmt::Let(2, int(EK::Int(2))),
            record(local(1), local(2)),
        ]);
        f.locals = vec![CTy::Int; 3];
        f.ret = ty.clone();
        let mut changed = f.clone();
        changed
            .body
            .insert(2, Stmt::Assign(Place::Global(0), int(EK::Int(3))));
        simplify(&mut f, &[]);
        assert_eq!(f.body, [record(src.clone(), int(EK::Int(2)))]);
        simplify(&mut changed, &[]);
        assert_eq!(changed.body[0], Stmt::Let(1, src));
        assert_eq!(changed.body[2], record(local(1), int(EK::Int(2))));
    }

    #[test]
    fn only_a_stable_input_can_cross_an_intervening_statement() {
        let read = |l| int(EK::Copy(Place::Local(l)));
        let sum = int(EK::Intr(Intr::AddWrap, pair(read(0), int(EK::Int(3))), 0));
        let write = |l| Stmt::Assign(Place::Local(l), int(EK::Int(0)));
        for (dst, mode) in [(2, Mode::Read), (0, Mode::Read), (2, Mode::Mut)] {
            let mut f = func(vec![
                Stmt::Let(1, sum.clone()),
                write(dst),
                Stmt::Return(Some(read(1))),
            ]);
            f.locals = vec![CTy::Int; 3];
            f.params = vec![(0, mode)];
            let before = f.body.clone();
            simplify(&mut f, &[]);
            if dst == 2 && mode == Mode::Read {
                assert_eq!(f.body, [write(2), Stmt::Return(Some(sum.clone()))]);
            } else {
                assert_eq!(f.body, before);
            }
        }
    }

    #[test]
    fn a_snapshot_must_not_turn_into_a_reference() {
        let source = int(EK::Copy(Place::Global(0)));
        let call = |x| Stmt::Return(Some(int(EK::Call(Target::Inst(0), vec![Arg::Value(x)], 0))));
        let mut g = func(vec![]);
        g.params = vec![(0, Mode::Read)];
        for viewed in [true, false] {
            g.views = vec![viewed];
            let mut f = func(vec![
                Stmt::Let(0, source.clone()),
                call(int(EK::Copy(Place::Local(0)))),
            ]);
            let before = f.body.clone();
            simplify(&mut f, std::slice::from_ref(&g));
            if viewed {
                assert_eq!(f.body, before);
            } else {
                assert_eq!(f.body, [call(source.clone())]);
            }
        }
    }
}
