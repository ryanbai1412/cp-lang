//! Borrow storage when a call only repacks it with plain metadata and
//! the resulting record is consumed by a single read. The ordinary owning
//! constructor remains available to callers that keep the result.
use super::*;

pub(super) struct Header {
    params: Vec<(usize, Mode)>,
    source: usize,
    fields: Vec<Expr<CTy>>,
    scalar: Option<(usize, Expr<CTy>)>,
}

pub(super) fn constructors(
    fs: &[Func<CTy>],
    p: &Program,
    stack: &Stack,
) -> BTreeMap<usize, Header> {
    let mut headers = BTreeMap::new();
    for (i, f) in fs.iter().enumerate() {
        let Some(source) = f.views.iter().position(|&view| view) else {
            continue;
        };
        if f.fast.is_some()
            || f.region.is_some()
            || stack.checked(i)
            || !f.drops.is_empty()
            || !f
                .params
                .iter()
                .enumerate()
                .all(|(k, &(l, mode))| !mode.lent() && (k == source || p.plain(&f.locals[l])))
        {
            continue;
        }
        let Some((
            Stmt::Return(Some(Expr {
                kind: EK::MakeStruct(fields),
                ..
            })),
            prefix,
        )) = f.body.split_last()
        else {
            continue;
        };
        // Every owning field must come from the same viewed argument.
        // Explicitly lent slots already have a separate representation.
        let owner = f.params[source].0;
        if !p.stores(&f.ret)
            || p.parts(&f.ret).iter().any(|t| matches!(t, CTy::Lent(_)))
            || fields.iter().any(|e| {
                !p.plain(&e.ty) && !matches!(&e.kind, EK::Copy(q) if q.local() == Some(owner))
            })
        {
            continue;
        }
        let scalar = if let [Stmt::Let(l, v)] = prefix {
            if !scalar(&v.ty) || !pure(v) {
                continue;
            }
            Some((*l, v.clone()))
        } else if prefix.is_empty() {
            None
        } else {
            continue;
        };
        headers.insert(
            i,
            Header {
                params: f.params.clone(),
                source,
                fields: fields.clone(),
                scalar,
            },
        );
    }
    headers
}

impl Header {
    fn at(&self, args: &[Arg<CTy>], site: Site, plain: &dyn Fn(&CTy) -> bool) -> Option<EK<CTy>> {
        if !args.iter().all(|arg| leaves::direct(arg, plain)) {
            return None;
        }
        let mut fields = self.fields.clone();
        for field in &mut fields {
            field.site = site;
            let input = self
                .scalar
                .as_ref()
                .filter(|(l, _)| field.kind == EK::Copy(Place::Local(*l)))
                .map_or(&*field, |(_, value)| value);
            field.kind = if scalar(&input.ty) {
                leaves::scalar_expr(&self.params, args, input)?
            } else {
                leaves::atom(&self.params, args, input)?
            };
        }
        Some(EK::MakeStruct(fields))
    }
}

/// A later argument can make lowering save the first operand into
/// another slot. Follow only an immediate handoff, optionally preceded
/// by cleanup of the receiving slot. Both slots must be single-use.
struct SavedOperand<'a> {
    slot: usize,
    value: &'a mut Expr<CTy>,
    rest: &'a [Stmt<CTy>],
}

fn saved_operand(temp: usize, tail: &mut [Stmt<CTy>]) -> Option<SavedOperand<'_>> {
    let (drop, rest) = if let [Stmt::Drop(Place::Local(l)), rest @ ..] = tail {
        (Some(*l), rest)
    } else {
        (None, tail)
    };
    let [Stmt::Let(saved, value), rest @ ..] = rest else {
        return None;
    };
    if drop.is_some_and(|l| l != *saved) || value.kind != EK::Move(Place::Local(temp)) {
        return None;
    }
    Some(SavedOperand {
        slot: *saved,
        value,
        rest,
    })
}

pub(super) fn borrow(
    f: &mut Func<CTy>,
    headers: &BTreeMap<usize, Header>,
    plain: &dyn Fn(&CTy) -> bool,
) {
    if headers.is_empty()
        || !borrow::any_expr(
            &f.body,
            &mut |e| matches!(e.kind, EK::Call(Target::Inst(i), ..) if headers.contains_key(&i)),
        )
    {
        return;
    }
    let uses = storage::uses(f);
    // A viewed parameter stays stable throughout the call (R4).
    // local_uses excludes parameters as destinations.
    let views = f
        .params
        .iter()
        .zip(&f.views)
        .filter_map(|(&(l, _), &view)| view.then_some(l));
    let available = borrow::unaddressed(f, f.drops.iter().copied().chain(views));
    let single_use = |l: usize| available[l] && uses[l] == 2;
    let mut lent = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut tail = block.as_mut_slice();
        while let Some((stmt, rest)) = tail.split_first_mut() {
            tail = rest;
            let Stmt::Let(l, value) = stmt else { continue };
            let EK::Call(Target::Inst(i), args, _) = &value.kind else {
                continue;
            };
            let Some(header) = headers.get(i) else {
                continue;
            };
            let Some(Arg::View(place @ Place::Local(source))) = args.get(header.source) else {
                continue;
            };
            if !single_use(*l) || !available[*source] {
                continue;
            }
            let Some(fields) = header.at(args, value.site, plain) else {
                continue;
            };
            let read = |slot, rest: &[Stmt<CTy>]| {
                // A walk is one call, but the caller's loop body runs
                // inside it. Check the entire region for source writes.
                if let Some(
                    stmt @ Stmt::Region {
                        var,
                        args,
                        lend: false,
                        ..
                    },
                ) = rest.first()
                {
                    return plain(&f.locals[*var])
                        && args
                            .iter()
                            .any(|a| matches!(a, Arg::View(Place::Local(l)) if *l == slot))
                        && !borrow::written(std::slice::from_ref(stmt), *source, place);
                }
                borrow::read_before_write(rest, slot, *source, place, plain)
            };
            if let Some(saved) = saved_operand(*l, tail) {
                if !single_use(saved.slot) || !read(saved.slot, saved.rest) {
                    continue;
                }
                // Both locals now borrow the same fields. Never move out
                // of a borrowed slot, even when the old owner was dead.
                saved.value.kind = EK::Copy(Place::Local(*l));
                lent.insert(saved.slot);
            } else if !read(*l, tail) {
                continue;
            }
            value.kind = fields;
            lent.insert(*l);
        }
    });
    storage::mark_lent(f, &lent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn only_an_exclusive_read_can_borrow_the_header() {
        let record = CTy::Struct(
            cpl_ty::ty::StructId(cpl_base::ids::ItemNo(0)),
            vec![],
            vec![],
        );
        let typed = |kind| Expr {
            ty: record.clone(),
            ..e(kind)
        };
        let fields = [Expr {
            ty: CTy::Raw(Box::new(CTy::Int)),
            ..e(EK::Copy(Place::Field(Box::new(Place::Local(0)), 0)))
        }];
        let header = Header {
            params: vec![(0, Mode::Read)],
            source: 0,
            fields: fields.to_vec(),
            scalar: None,
        };
        let headers = BTreeMap::from([(0, header)]);
        let source = Place::Local(1);
        let temp = Place::Local(2);
        let view = Arg::View(temp.clone());
        let caller = |args, result: CTy| {
            let make = typed(EK::Call(
                Target::Inst(0),
                vec![Arg::View(source.clone())],
                0,
            ));
            let mut f = func(vec![
                Stmt::Drop(temp.clone()),
                Stmt::Let(2, make),
                Stmt::Let(
                    3,
                    Expr {
                        ty: result.clone(),
                        ..e(EK::Call(Target::Inst(1), args, 0))
                    },
                ),
            ]);
            f.locals = vec![CTy::Bool, record.clone(), record.clone(), result];
            f.drops = vec![1, 2];
            f
        };
        let run = |args, result, after: Vec<Stmt<CTy>>| {
            let mut f = caller(args, result);
            f.body.extend(after);
            let before = f.clone();
            borrow(&mut f, &headers, &|t| *t == CTy::Bool);
            (before, f)
        };
        let (_, f) = run(vec![view.clone()], CTy::Bool, vec![]);
        assert_eq!(f.drops, [1]);
        assert!(f.is_lent(2));
        assert_eq!(f.body.len(), 2);
        // A generator can call back more than once. A write inside the
        // callback would invalidate the storage before the next yield.
        let walk = |body| {
            let mut f = caller(vec![], CTy::Bool);
            f.body[2] = Stmt::Region {
                target: Target::Inst(1),
                args: vec![view.clone()],
                var: 3,
                lend: false,
                bound: false,
                body,
                site: 0,
                body_site: 0,
            };
            borrow(&mut f, &headers, &|t| *t == CTy::Bool);
            f
        };
        assert!(walk(vec![]).is_lent(2));
        let overwrite = Stmt::Assign(source.clone(), typed(EK::MakeStruct(vec![])));
        assert!(!walk(vec![overwrite]).is_lent(2));
        // The call now reaches its argument through a saved operand.
        // An intervening write in the index calculation needs a snapshot.
        let mut saved = caller(vec![Arg::View(Place::Local(4))], CTy::Bool);
        saved.locals.push(record.clone());
        saved.drops.push(4);
        let write = e(EK::Call(
            Target::Inst(2),
            vec![Arg::Lend(source.clone())],
            0,
        ));
        saved.body.splice(
            2..2,
            [
                Stmt::Let(4, typed(EK::Move(temp.clone()))),
                Stmt::Assign(Place::Local(0), write),
            ],
        );
        let mut candidate = saved.clone();
        borrow(&mut candidate, &headers, &|t| *t == CTy::Bool);
        assert_eq!(candidate, saved);
        let again = Stmt::Return(Some(typed(EK::Move(temp.clone()))));
        let alias = Stmt::Expr(Expr {
            ty: CTy::Ref(Box::new(record.clone())),
            ..e(EK::AddrOf(source.clone()))
        });
        for (before, after) in [
            run(vec![view.clone()], record.clone(), vec![]),
            run(
                vec![view.clone(), Arg::Lend(source.clone())],
                CTy::Bool,
                vec![],
            ),
            run(vec![view.clone()], CTy::Bool, vec![again]),
            run(vec![view], CTy::Bool, vec![alias]),
            run(
                vec![Arg::Value(typed(EK::Move(temp.clone())))],
                CTy::Bool,
                vec![],
            ),
        ] {
            assert_eq!(before, after);
        }
    }
}
