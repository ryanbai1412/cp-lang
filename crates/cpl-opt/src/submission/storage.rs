//! The C++ frame starts with empty storage, and moving out of an owned
//! local empties it. Other engines can keep a holder until the next drop.
use super::*;

/// Summarize callees before rewriting any caller. Both reader and builder
/// proofs depend on the same reachable call graph.
pub(super) struct Analysis {
    headers: BTreeMap<usize, headers::Header>,
    readers: Vec<bool>,
    indexed: BTreeMap<usize, indexed::Access>,
    builders: Vec<bool>,
    stable: Vec<bool>,
    payload_globals: Vec<bool>,
}

impl Analysis {
    pub(super) fn new(fs: &mut [Func<CTy>], p: &Program, stack: &Stack) -> Self {
        let order = cpl_ir::run::CallOrder::new(p, fs).postorder;
        Self {
            indexed: indexed::accessors(fs, &order, stack, p),
            stable: walks::stable(fs, p),
            payload_globals: payloads::globals(fs, p),
            headers: headers::constructors(fs, p, stack),
            readers: readers::analyze(fs, p, &order),
            builders: invariant::builders(fs, p, &order, stack),
        }
    }

    pub(super) fn apply(
        &self,
        runner: &mut Runner<'_, '_, impl FnMut(&'static str, &Func<CTy>)>,
        f: &mut Func<CTy>,
        p: &Program,
        fs: &[Func<CTy>],
    ) {
        runner.recovery(true, "headers", f, |f| {
            headers::simplify(f, &self.headers, &self.readers, &p.global_rows, &|t| {
                p.plain(t)
            })
        });
        runner.recovery(true, "walks", f, |f| walks::borrow_source(f, &self.stable));
        runner.recovery(true, "moves", f, simplify);
        runner.recovery(true, "snapshots", f, |f| {
            snapshots::simplify(f, &self.readers, p)
        });
        runner.recovery(true, "payloads", f, |f| {
            payloads::simplify(f, fs, &self.payload_globals)
        });
        runner.recovery(true, "invariant", f, |f| {
            invariant::reuse(f, &self.builders, p)
        });
        runner.recovery(true, "indexed", f, |f| {
            indexed::project(f, &self.indexed, &self.readers)
        });
    }
}

/// Peel only record fields. A pointer, index or variant would need
/// a separate proof that the selected storage stays valid.
pub(super) fn field_base(mut place: &Place) -> &Place {
    while let Place::Field(base, _) = place {
        place = base;
    }
    place
}

/// A callback cannot replace a fixed global. Local owners also need a
/// write check over the lifetime of the loan. Indirect bases are unknown.
pub(super) fn stable_base<'a>(
    place: &'a Place,
    available: &[bool],
    globals: &[GlobalRow],
) -> Option<&'a Place> {
    let base = field_base(place);
    let stable = matches!(base, Place::Local(l) if available[*l])
        || matches!(base, Place::Global(g) if globals.get(*g).is_some_and(GlobalRow::fixed));
    stable.then_some(base)
}

/// A walk consumes these views by the end of the region. Plain items
/// cannot carry storage out. The caller must check the entire region
/// (including the loop body) for writes to the backing owner.
pub(super) fn walk_views(
    stmt: &Stmt<CTy>,
    slot: usize,
    locals: &[CTy],
    plain: &dyn Fn(&CTy) -> bool,
) -> usize {
    let Stmt::Region {
        var,
        args,
        lend: false,
        ..
    } = stmt
    else {
        return 0;
    };
    if !plain(&locals[*var]) {
        return 0;
    }
    args.iter()
        .filter(|arg| matches!(arg, Arg::View(Place::Local(l)) if *l == slot))
        .count()
}

/// Count each definition and use across all paths. Whole-slot drops
/// disappear with ownership, but projected drops still require it.
pub(super) fn uses(f: &mut Func<CTy>) -> Vec<usize> {
    let mut uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Drop(Place::Local(l)) = s {
            uses[*l] -= 1;
        }
        false
    });
    uses
}

/// Borrowed bindings copy the owner's bits. Neither an overwrite nor
/// frame cleanup may release the buffers they point to.
pub(super) fn mark_lent(f: &mut Func<CTy>, lent: &BTreeSet<usize>) -> usize {
    if lent.is_empty() {
        return 0;
    }
    f.lent.resize(f.locals.len(), false);
    let mut added = 0;
    for &l in lent {
        added += usize::from(!f.lent[l]);
        f.lent[l] = true;
    }
    remove_drops(f, lent);
    added
}

/// Count only the frame guards and explicit drops actually removed.
fn remove_drops(f: &mut Func<CTy>, slots: &BTreeSet<usize>) -> usize {
    let before = f.drops.len();
    f.drops.retain(|l| !slots.contains(l));
    let explicit = borrow::retain(
        &mut f.body,
        &|s| !matches!(s, Stmt::Drop(Place::Local(l)) if slots.contains(l)),
    );
    before - f.drops.len() + explicit
}

fn simplify(f: &mut Func<CTy>) -> usize {
    let mut owned = vec![false; f.locals.len()];
    for &l in &f.drops {
        owned[l] = true;
    }
    let mut fresh = owned.clone();
    for &(l, _) in &f.params {
        fresh[l] = false;
    }
    let mut rewrites = remove_empty_drops(&mut f.body, &mut fresh);
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let mut body = std::mem::take(&mut f.body);
    borrow::rewrite_blocks(&mut body, &mut |block| {
        rewrites += forward_moves(block, f, &owned, &uses);
    });
    f.body = body;
    rewrites + move_returned_fields(f, &owned)
}

/// A temporary defined and moved exactly once in a straight-line stretch
/// is empty at every exit, even when the stretch repeats in a callback.
/// Its frame guard and the drops before subsequent iterations are redundant.
/// Do this last, after the caller and callee conventions have settled.
pub(super) fn consumed(f: &mut Func<CTy>, fs: &[Func<CTy>]) -> usize {
    let counts = uses(f);
    let mut consumed = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut live = BTreeSet::new();
        for stmt in block {
            let effect = matches!(stmt, Stmt::Expr(_));
            let e = match stmt {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) => e,
                Stmt::Return(Some(e)) if f.region.is_none() => e,
                Stmt::Drop(Place::Local(l)) => {
                    live.remove(l);
                    continue;
                }
                Stmt::Drop(_) => continue,
                Stmt::Walk { .. }
                | Stmt::Region { .. }
                | Stmt::Check { .. }
                | Stmt::Break
                | Stmt::Continue
                | Stmt::Return(_)
                | Stmt::If(..)
                | Stmt::Switch(..)
                | Stmt::Loop(..)
                | Stmt::Yield(_)
                | Stmt::LendOut(_)
                | Stmt::Event(_)
                | Stmt::Fact(_) => {
                    live.clear();
                    continue;
                }
            };
            let mut take = |x: &Expr<CTy>| {
                if let EK::Move(Place::Local(l)) = x.kind {
                    if live.contains(&l) {
                        consumed.insert(l);
                    }
                }
            };
            if let EK::MakeStruct(xs) = &e.kind {
                xs.iter().for_each(take);
            } else if let EK::Call(Target::Inst(i), args, _) = &e.kind {
                let callee = &fs[*i];
                for (k, (arg, &(_, mode))) in args.iter().zip(&callee.params).enumerate() {
                    if callee.fast.is_none() && !mode.lent() && callee.views.get(k) != Some(&true) {
                        if let Arg::Value(x) = arg {
                            take(x);
                        }
                    }
                }
            } else if !effect {
                take(e);
            }
            if let Stmt::Let(l, _) = stmt {
                if counts[*l] == 2 && f.lent.get(*l) != Some(&true) {
                    live.insert(*l);
                }
            }
        }
    });
    if consumed.is_empty() {
        return 0;
    }
    remove_drops(f, &consumed)
}

/// A non-parameter slot cannot hold anything before its first mention.
/// Visit branches in order, conservatively counting all earlier arms as
/// possible uses. A loop or callback can run repeatedly, so keep its
/// drops and count every local it mentions as used.
fn remove_empty_drops(block: &mut Vec<Stmt<CTy>>, fresh: &mut [bool]) -> usize {
    let mut removed = 0;
    block.retain_mut(|s| {
        if matches!(s, Stmt::Drop(Place::Local(l)) if fresh[*l]) {
            removed += 1;
            return false;
        }
        let mut touch = |p: &Place| {
            if let Some(l) = p.local() {
                fresh[l] = false;
            }
        };
        if let Stmt::If(test, yes, no) = s {
            read_places_in(test, &mut touch);
            removed += remove_empty_drops(yes, fresh);
            removed += remove_empty_drops(no, fresh);
        } else if let Stmt::Switch(test, arms) = s {
            read_places_in(test, &mut touch);
            for arm in arms {
                removed += remove_empty_drops(arm, fresh);
            }
        } else {
            read_places(std::slice::from_ref(s), &mut touch);
        }
        true
    });
    removed
}

/// An overwrite normally evaluates its RHS before dropping the old value.
/// Moving a distinct owned local cannot trap or read the destination.
/// Delay just that move across the drop, keeping its producer in place.
fn forward_overwrite(
    out: &mut Vec<Stmt<CTy>>,
    stmt: &mut Stmt<CTy>,
    next: Option<&Stmt<CTy>>,
    owned: &[bool],
    uses: &[usize],
) -> bool {
    let [.., Stmt::Let(tmp, value), Stmt::Drop(Place::Local(old))] = &mut out[..] else {
        return false;
    };
    let EK::Move(Place::Local(src)) = value.kind else {
        return false;
    };
    let (Stmt::Assign(Place::Local(dst), rhs) | Stmt::Let(dst, rhs)) = stmt else {
        return false;
    };
    if old != dst
        || src == *dst
        || !owned[src]
        || !owned[*dst]
        || owned[*tmp]
        || uses[*tmp] != 3
        || rhs.ty != value.ty
        || rhs.kind != EK::Move(Place::Local(*tmp))
        || !matches!(next, Some(Stmt::Drop(Place::Local(l))) if l == tmp)
    {
        return false;
    }
    std::mem::swap(value, rhs);
    out.remove(out.len() - 2);
    true
}

fn forward_moves(
    block: &mut Vec<Stmt<CTy>>,
    f: &Func<CTy>,
    owned: &[bool],
    uses: &[usize],
) -> usize {
    // Without the empty drops a temporary often goes straight into the
    // next binding or return. The frame releases an ordinary owner. An
    // overwrite temporary has its own Drop immediately after the move
    // instead. In C++ that slot is already empty.
    let mut forwarded = 0;
    let mut out: Vec<Stmt<CTy>> = Vec::with_capacity(block.len());
    let mut input = std::mem::take(block).into_iter().peekable();
    while let Some(mut stmt) = input.next() {
        if forward_overwrite(&mut out, &mut stmt, input.peek(), owned, uses) {
            forwarded += 1;
            input.next();
        }
        if let (Some(Stmt::Let(t, value)), Some(dest)) =
            (out.last_mut(), receiver(&mut stmt, owned))
        {
            let released =
                matches!(input.peek(), Some(Stmt::Drop(Place::Local(slot))) if slot == t);
            if (owned[*t] || released)
                && uses[*t] == 2 + usize::from(released)
                && !f.is_lent(*t)
                && value.ty == f.locals[*t]
                && value.ty == dest.ty
                && dest.kind == EK::Move(Place::Local(*t))
            {
                std::mem::swap(value, dest);
                forwarded += 1;
                out.pop();
                if released {
                    input.next();
                }
            }
        }
        out.push(stmt);
    }
    *block = out;
    forwarded
}

/// Repacking an owned record at the end of a function can transfer its
/// buffers directly. Apart from disjoint fields, allow only literals and
/// scalar locals. A read through a borrow could observe an emptied field.
/// The frame still releases every field left behind.
fn move_returned_fields(f: &mut Func<CTy>, owned: &[bool]) -> usize {
    let Some(Stmt::Return(Some(Expr {
        kind: EK::MakeStruct(fields),
        ..
    }))) = f.body.last_mut()
    else {
        return 0;
    };
    let mut seen = BTreeSet::new();
    for field in fields.iter() {
        if scalar(&field.ty)
            && matches!(
                field.kind,
                EK::Int(_) | EK::Bool(_) | EK::Copy(Place::Local(_))
            )
        {
            continue;
        }
        let EK::Copy(Place::Field(base, index)) = &field.kind else {
            return 0;
        };
        let Place::Local(local) = **base else {
            return 0;
        };
        if !owned[local] || !seen.insert((local, *index)) {
            return 0;
        }
    }
    for field in fields {
        if let EK::Copy(place @ Place::Field(..)) = &field.kind {
            field.kind = EK::Move(place.clone());
        }
    }
    seen.len()
}

fn receiver<'a>(s: &'a mut Stmt<CTy>, owned: &[bool]) -> Option<&'a mut Expr<CTy>> {
    if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = s {
        return owned[*l].then_some(e);
    }
    if let Stmt::Return(e) = s {
        return e.as_mut();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    fn raw(kind: EK<CTy>) -> Expr<CTy> {
        Expr {
            ty: CTy::Raw(Box::new(CTy::Int)),
            ..e(kind)
        }
    }

    #[test]
    fn only_an_unconditional_transfer_empties_the_frame_slot() {
        let slot = Place::Local(0);
        let value = raw(EK::Copy(Place::Global(0)));
        let release = Stmt::Drop(slot.clone());
        let bind = Stmt::Let(0, value.clone());
        let give = Stmt::Expr(e(EK::Call(
            Target::Inst(0),
            vec![Arg::Value(raw(EK::Move(slot)))],
            0,
        )));
        let mut callee = func(vec![]);
        callee.params = vec![(0, Mode::Own)];
        callee.locals = vec![value.ty.clone()];
        let mut f = func(vec![
            release.clone(),
            bind.clone(),
            give.clone(),
            release.clone(),
        ]);
        f.locals = vec![value.ty];
        f.drops = vec![0];

        let mut borrowed = f.clone();
        callee.views = vec![true];
        assert_eq!(consumed(&mut borrowed, std::slice::from_ref(&callee)), 0);
        assert_eq!(borrowed, f);
        callee.views = vec![false];
        for barrier in [
            release,
            Stmt::If(e(EK::Bool(true)), vec![Stmt::Return(None)], vec![]),
        ] {
            let mut kept = f.clone();
            kept.body.insert(2, barrier);
            let before = kept.clone();
            consumed(&mut kept, std::slice::from_ref(&callee));
            assert_eq!(kept, before);
        }
        assert_eq!(consumed(&mut f, std::slice::from_ref(&callee)), 3);
        assert_eq!(consumed(&mut f, &[callee]), 0);
        assert!(f.drops.is_empty());
        assert_eq!(f.body, [bind, give]);
    }

    #[test]
    fn only_a_distinct_owner_can_move_across_the_old_drop() {
        let transfer = |src| raw(EK::Move(Place::Local(src)));
        let old = Stmt::Drop(Place::Local(0));
        let overwrite = |src| Stmt::Assign(Place::Local(0), transfer(src));
        let mut f = func(vec![
            Stmt::Let(2, transfer(0)),
            old.clone(),
            overwrite(2),
            Stmt::Drop(Place::Local(2)),
        ]);
        f.locals = vec![transfer(0).ty; 3];
        f.params = vec![(0, Mode::Own), (1, Mode::Own)];
        f.drops = vec![0, 1];
        let before = f.clone();
        simplify(&mut f);
        assert_eq!(f, before);
        f.body[0] = Stmt::Let(2, transfer(1));
        simplify(&mut f);
        assert_eq!(f.body, [old, overwrite(1)]);
    }

    #[test]
    fn repacking_transfers_only_distinct_owned_fields() {
        let field = |i| Place::Field(Box::new(Place::Local(0)), i);
        let pack = |parts| Stmt::Return(Some(e(EK::MakeStruct(parts))));
        let first = raw(EK::Copy(field(0)));
        let second = raw(EK::Copy(field(1)));
        let distinct = pack(vec![first.clone(), second]);
        let mut f = func(vec![distinct.clone()]);
        assert_eq!(simplify(&mut f), 0);
        assert_eq!(f.body, [distinct]);

        f.drops = vec![0];
        assert_eq!(simplify(&mut f), 2);
        assert_eq!(
            f.body,
            [pack(vec![raw(EK::Move(field(0))), raw(EK::Move(field(1)))])]
        );

        let repeated = pack(vec![first.clone(), first]);
        f.body = vec![repeated.clone()];
        simplify(&mut f);
        assert_eq!(f.body, [repeated]);
    }

    #[test]
    fn an_overwrite_can_skip_its_staging_slot_only_after_the_old_drop_is_gone() {
        let call = raw(EK::Call(Target::Inst(1), vec![], 0));
        let stage = Stmt::Let(1, call.clone());
        let drop_old = Stmt::Drop(Place::Local(0));
        let take = Stmt::Assign(Place::Local(0), raw(EK::Move(Place::Local(1))));
        let release = Stmt::Drop(Place::Local(1));
        let mut f = func(vec![stage, drop_old, take, release]);
        f.locals = vec![call.ty.clone(); 2];
        f.drops = vec![0];
        f.params = vec![(0, Mode::Own)];
        let original = f.body.clone();
        simplify(&mut f);
        assert_eq!(f.body, original);

        f.params.clear();
        simplify(&mut f);
        assert_eq!(f.body, [Stmt::Assign(Place::Local(0), call)]);
    }

    #[test]
    fn a_fresh_owner_can_receive_the_result_directly() {
        let call = raw(EK::Call(Target::Inst(1), vec![], 0));
        let mut f = func(vec![
            Stmt::Drop(Place::Local(0)),
            Stmt::Let(0, call.clone()),
            Stmt::Drop(Place::Local(1)),
            Stmt::Let(1, raw(EK::Move(Place::Local(0)))),
            Stmt::Return(Some(raw(EK::Move(Place::Local(1))))),
        ]);
        f.locals = vec![call.ty.clone(); 2];
        f.ret = call.ty.clone();
        f.drops = vec![0, 1];
        simplify(&mut f);
        assert_eq!(f.body, [Stmt::Return(Some(call))]);
    }

    #[test]
    fn keep_storage_across_a_branch_borrow_or_possible_trap() {
        let place = Place::Local(0);
        let produce = Stmt::Let(0, raw(EK::Call(Target::Inst(1), vec![], 0)));
        let take = Stmt::Let(1, raw(EK::Move(place.clone())));
        let mut f = func(vec![
            Stmt::If(e(EK::Bool(true)), vec![produce.clone()], vec![]),
            Stmt::Drop(place.clone()),
            produce,
            Stmt::Expr(e(EK::Call(
                Target::Inst(2),
                vec![Arg::View(place.clone())],
                0,
            ))),
            take,
            Stmt::Return(Some(raw(EK::Copy(Place::Local(1))))),
        ]);
        f.locals = vec![CTy::Raw(Box::new(CTy::Int)); 2];
        f.drops = vec![0, 1];
        let original = f.clone();
        simplify(&mut f);
        assert_eq!(f, original);
    }

    #[test]
    fn a_branch_can_return_a_fresh_owner_but_must_release_a_previous_value() {
        let call = raw(EK::Call(Target::Inst(1), vec![], 0));
        let produce = Stmt::Let(0, call.clone());
        let drop = Stmt::Drop(Place::Local(0));
        let take = Stmt::Return(Some(raw(EK::Move(Place::Local(0)))));
        let test = e(EK::Bool(true));
        let branch = Stmt::If(
            test.clone(),
            vec![drop.clone(), produce.clone(), take],
            vec![],
        );
        let mut f = func(vec![branch.clone()]);
        f.locals = vec![call.ty.clone()];
        f.ret = call.ty.clone();
        f.drops = vec![0];
        simplify(&mut f);
        assert_eq!(
            f.body,
            [Stmt::If(test, vec![Stmt::Return(Some(call))], vec![])]
        );

        f.body = vec![produce, branch];
        let before = f.body.clone();
        simplify(&mut f);
        assert_eq!(f.body, before);
    }

    #[test]
    fn params_repeated_writes_and_loop_carried_values_keep_their_drops() {
        let write = Stmt::Let(1, raw(EK::Copy(Place::Local(0))));
        let mut f = func(vec![
            write.clone(),
            Stmt::Drop(Place::Local(1)),
            write,
            Stmt::Loop(
                vec![
                    Stmt::Drop(Place::Local(2)),
                    Stmt::Let(2, raw(EK::Copy(Place::Local(1)))),
                ],
                vec![],
                0,
            ),
            Stmt::Drop(Place::Local(2)),
            Stmt::Drop(Place::Local(3)),
        ]);
        f.locals = vec![CTy::Raw(Box::new(CTy::Int)); 4];
        f.params = vec![(0, Mode::Read), (3, Mode::Own)];
        f.drops = vec![1, 2, 3];
        let original = f.clone();
        simplify(&mut f);
        assert_eq!(f, original);
    }
}
