//! Calls that select or repack storage from one viewed argument can
//! borrow it for a single read. Repacking can also transfer a fresh owner.
use super::*;

pub(super) struct Header {
    params: Vec<(usize, Mode)>,
    source: usize,
    result: Expr<CTy>,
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
        let Some((Stmt::Return(Some(result)), prefix)) = f.body.split_last() else {
            continue;
        };
        if !from_view(result, f.params[source].0, p) {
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
                result: result.clone(),
                scalar,
            },
        );
    }
    headers
}

/// Every owning field must come from the same viewed argument.
/// Explicitly lent slots already have a separate representation.
fn from_view(result: &Expr<CTy>, owner: usize, p: &Program) -> bool {
    let borrowed = if let EK::MakeStruct(fields) = &result.kind {
        fields
            .iter()
            .all(|e| p.plain(&e.ty) || matches!(&e.kind, EK::Copy(q) if q.local() == Some(owner)))
    } else {
        matches!(&result.kind, EK::Copy(Place::Field(base, _)) if *storage::field_base(base) == Place::Local(owner))
    };
    borrowed
        && p.stores(&result.ty)
        && !p
            .parts(&result.ty)
            .iter()
            .any(|t| matches!(t, CTy::Lent(_)))
}

impl Header {
    /// A callback can replace a mutable global even when the caller has
    /// no direct write to it. For locals we also check the use window.
    fn source<'a>(
        &self,
        args: &'a [Arg<CTy>],
        available: &[bool],
        globals: &[GlobalRow],
    ) -> Option<&'a Place> {
        let Arg::View(source) = args.get(self.source)? else {
            return None;
        };
        storage::stable_base(source, available, globals)?;
        Some(source)
    }

    fn at(&self, args: &[Arg<CTy>], site: Site, plain: &dyn Fn(&CTy) -> bool) -> Option<EK<CTy>> {
        if !args.iter().all(|arg| leaves::direct(arg, plain)) {
            return None;
        }
        let EK::MakeStruct(fields) = &self.result.kind else {
            return leaves::atom(&self.params, args, &self.result);
        };
        let mut fields = fields.clone();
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

/// Count the initialization, completed mutable calls and final view in
/// one block. If they account for every use, each execution (including
/// each loop turn) builds a new owner and no other read can retain it.
/// Stop at another storage binding so successive header checks scan
/// disjoint stretches of scalar work.
fn fresh(prefix: &[Stmt<CTy>], source: usize, dest: usize, uses: usize) -> bool {
    let prefix = prefix
        .strip_suffix(&[Stmt::Drop(Place::Local(dest))])
        .unwrap_or(prefix);
    let mut updates = 0;
    for stmt in prefix.iter().rev() {
        let Stmt::Let(slot, value) = stmt else { break };
        if *slot == source {
            return uses == updates + 2;
        }
        if value.ty == CTy::Unit {
            if let EK::Call(Target::Inst(_), args, _) = &value.kind {
                updates += args
                    .iter()
                    .filter(|a| matches!(a, Arg::Lend(Place::Local(l)) if *l == source))
                    .count();
            }
        } else if !scalar(&value.ty) {
            break;
        }
    }
    false
}

/// A single argument may expand into several fields. Move only a whole
/// owner used once, never a projection or a source also read by metadata.
/// Direct substitution above admits only copies as place reads.
fn take_source(result: &mut EK<CTy>, source: usize) -> bool {
    let EK::MakeStruct(fields) = result else {
        return false;
    };
    let mut owner = None;
    for field in fields {
        if field.kind == EK::Copy(Place::Local(source)) && owner.is_none() {
            owner = Some(field);
        } else if borrow::any_in(
            field,
            &mut |e| matches!(&e.kind, EK::Copy(p) if p.local() == Some(source)),
        ) {
            return false;
        }
    }
    let Some(field) = owner else { return false };
    field.kind = EK::Move(Place::Local(source));
    true
}

/// Lowering can wrap an argument in a one-field record, then save it
/// again while evaluating later arguments. Both forms transfer exactly
/// the same storage. A sibling field could own storage of its own.
fn handoff(value: &mut Expr<CTy>, slot: usize) -> Option<&mut EK<CTy>> {
    let mut kind = &mut value.kind;
    if let EK::MakeStruct(fields) = kind {
        let [field] = fields.as_mut_slice() else {
            return None;
        };
        kind = &mut field.kind;
    }
    (*kind == EK::Move(Place::Local(slot))).then_some(kind)
}

/// Follow a single-use argument within one basic block. Defer changing
/// moves to reads until the final consumer and all intervening statements
/// have been checked, including any callback in a walk.
fn borrow_argument(
    mut slot: usize,
    tail: &mut [Stmt<CTy>],
    source: &Place,
    locals: &[CTy],
    single_use: &dyn Fn(usize) -> bool,
    plain: &dyn Fn(&CTy) -> bool,
    lent: &mut BTreeSet<usize>,
) -> bool {
    let mut moves = Vec::new();
    for stmt in tail {
        let one = std::slice::from_ref(&*stmt);
        if source
            .local()
            .is_some_and(|l| borrow::written(one, l, source))
        {
            return false;
        }
        if matches!(stmt, Stmt::Drop(Place::Local(_))) {
            continue;
        }
        let consumed =
            if let Stmt::Let(dest, value) | Stmt::Assign(Place::Local(dest), value) = stmt {
                if !borrow::takes_view(value, slot) {
                    if let Some(kind) = handoff(value, slot) {
                        if !single_use(*dest) {
                            return false;
                        }
                        moves.push((slot, kind));
                        slot = *dest;
                    }
                    continue;
                }
                plain(&value.ty)
            } else if let Stmt::Expr(value) | Stmt::Return(Some(value)) = stmt {
                borrow::takes_view(value, slot) && plain(&value.ty)
            } else {
                storage::walk_views(stmt, slot, locals, plain) == 1
            };
        if !consumed {
            return false;
        }
        for (from, kind) in moves {
            *kind = EK::Copy(Place::Local(from));
            lent.insert(from);
        }
        lent.insert(slot);
        return true;
    }
    false
}

/// Even a mutable global stays valid for one immediate read.
fn immediate_global(
    receiver: &Place,
    tail: &mut [Stmt<CTy>],
    slot: usize,
    readers: &[bool],
) -> bool {
    matches!(storage::field_base(receiver), Place::Global(_))
        && tail
            .first_mut()
            .and_then(operands::consumer)
            .is_some_and(|e| readers::consumes(e, slot, readers))
}

pub(super) fn simplify(
    f: &mut Func<CTy>,
    headers: &BTreeMap<usize, Header>,
    readers: &[bool],
    globals: &[GlobalRow],
    plain: &dyn Fn(&CTy) -> bool,
) -> usize {
    let mut rewrites = 0;
    if headers.is_empty()
        || !borrow::any_expr(
            &f.body,
            &mut |e| matches!(e.kind, EK::Call(Target::Inst(i), ..) if headers.contains_key(&i)),
        )
    {
        return 0;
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
        for index in 0..block.len() {
            let (prefix, rest) = block.split_at_mut(index);
            let [Stmt::Let(l, value), tail @ ..] = rest else {
                continue;
            };
            let EK::Call(Target::Inst(i), args, _) = &value.kind else {
                continue;
            };
            let Some(header) = headers.get(i) else {
                continue;
            };
            if !available[*l] {
                continue;
            }
            let Some(Arg::View(receiver)) = args.get(header.source) else {
                continue;
            };
            let Some(mut result) = header.at(args, value.site, plain) else {
                continue;
            };
            if single_use(*l) && immediate_global(receiver, tail, *l, readers) {
                lent.insert(*l);
            } else {
                let Some(source) = header.source(args, &available, globals) else {
                    continue;
                };
                let taken = source.local().is_some_and(|src| {
                    !lent.contains(&src)
                        && fresh(prefix, src, *l, uses[src])
                        && take_source(&mut result, src)
                });
                let mut borrowed =
                    || borrow_argument(*l, tail, source, &f.locals, &single_use, plain, &mut lent);
                if !(taken || (single_use(*l) && borrowed())) {
                    continue;
                }
            }
            value.kind = result;
            rewrites += 1;
        }
    });
    storage::mark_lent(f, &lent);
    rewrites
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    const NO_READERS: &[bool] = &[false; 2];

    fn record_type(id: u64) -> CTy {
        CTy::Struct(
            cpl_ty::ty::StructId(cpl_base::ids::ItemNo(id)),
            Default::default(),
            vec![],
        )
    }

    #[test]
    fn only_completed_mutations_can_precede_the_transfer() {
        let owner = Place::Local(0);
        let build = Stmt::Let(0, e(EK::MakeStruct(vec![])));
        let update = |ty| {
            Stmt::Let(
                1,
                Expr {
                    ty,
                    ..e(EK::Call(Target::Inst(0), vec![Arg::Lend(owner.clone())], 0))
                },
            )
        };
        let prefix = [build.clone(), update(CTy::Unit)];
        assert!(fresh(&prefix, 0, 2, 3));
        assert!(!fresh(&prefix, 0, 2, 4));
        assert!(!fresh(&[build, update(record_type(0))], 0, 2, 3));
    }

    #[test]
    fn only_a_fresh_owner_used_by_one_field_can_transfer() {
        let owner = Place::Local(0);
        let source = |kind| Expr {
            ty: record_type(0),
            ..e(kind)
        };
        let pack = |kind| {
            Stmt::Let(
                1,
                Expr {
                    ty: record_type(1),
                    ..e(kind)
                },
            )
        };
        let field = source(EK::Copy(owner.clone()));
        let make = pack(EK::Call(Target::Inst(0), vec![Arg::View(owner.clone())], 0));
        let produce = Stmt::Let(0, source(EK::Call(Target::Inst(1), vec![], 0)));
        let run = |body, fields| {
            let header = Header {
                params: vec![(0, Mode::Read)],
                source: 0,
                result: e(EK::MakeStruct(fields)),
                scalar: None,
            };
            let mut f = func(body);
            f.locals = vec![record_type(0), record_type(1)];
            f.drops = vec![0, 1];
            simplify(
                &mut f,
                &BTreeMap::from([(0, header)]),
                NO_READERS,
                &[],
                &|t| *t == CTy::Bool,
            );
            assert_eq!(f.drops, [0, 1]);
            f.body
        };
        let body = vec![produce.clone(), Stmt::Drop(Place::Local(1)), make.clone()];
        let moved = run(body.clone(), vec![field.clone()]);
        assert_eq!(
            moved[2],
            pack(EK::MakeStruct(vec![source(EK::Move(owner.clone()))]))
        );
        let metadata = e(EK::Copy(Place::Field(Box::new(owner), 0)));
        for second in [field.clone(), metadata] {
            assert_eq!(run(body.clone(), vec![field.clone(), second]), body);
        }
        let mut reused = body;
        reused.push(Stmt::Return(Some(field.clone())));
        assert_eq!(run(reused.clone(), vec![field.clone()]), reused);
        let repeated = vec![produce, Stmt::Loop(vec![make], vec![], 0)];
        assert_eq!(run(repeated.clone(), vec![field]), repeated);
    }

    #[test]
    fn a_field_walk_can_only_borrow_a_fixed_global() {
        let field = |base| Place::Field(Box::new(base), 1);
        let header = Header {
            params: vec![(0, Mode::Read)],
            source: 0,
            result: e(EK::Copy(field(Place::Local(0)))),
            scalar: None,
        };
        let receiver = field(Place::Global(0));
        let args = [Arg::View(receiver.clone())];
        let mut row = GlobalRow {
            name: "record".into(),
            top: true,
            mutable: false,
            temp: false,
            binds: None,
        };
        let source = |row| header.source(&args, &[], &[row]);
        assert_eq!(source(row.clone()), Some(&receiver));
        assert_eq!(
            header.at(&args, 0, &|_| false),
            Some(EK::Copy(field(receiver.clone())))
        );
        for indirect in [
            Place::Through(Box::new(receiver.clone())),
            Place::Slot(Box::new(receiver.clone()), 0),
        ] {
            let args = [Arg::View(field(indirect))];
            assert_eq!(header.source(&args, &[], &[row.clone()]), None);
        }
        row.mutable = true;
        assert_eq!(source(row.clone()), None);
        row.mutable = false;
        row.temp = true;
        assert_eq!(source(row), None);
    }

    #[test]
    fn only_an_exclusive_read_can_borrow_the_header() {
        let record = record_type(0);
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
            result: typed(EK::MakeStruct(fields.to_vec())),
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
            simplify(&mut f, &headers, NO_READERS, &[], &|t| *t == CTy::Bool);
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
            simplify(&mut f, &headers, NO_READERS, &[], &|t| *t == CTy::Bool);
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
                Stmt::Assign(Place::Local(0), write.clone()),
            ],
        );
        let mut candidate = saved.clone();
        simplify(&mut candidate, &headers, NO_READERS, &[], &|t| {
            *t == CTy::Bool
        });
        assert_eq!(candidate, saved);
        // A packed argument can be staged again after evaluating a sibling.
        // A write anywhere in that chain must leave all the moves intact.
        let mut packed = caller(vec![Arg::View(Place::Local(5))], CTy::Bool);
        packed.locals.extend([record.clone(), record.clone()]);
        packed.drops.extend([4, 5]);
        packed.body.splice(
            2..2,
            [
                Stmt::Let(
                    4,
                    typed(EK::MakeStruct(vec![typed(EK::Move(temp.clone()))])),
                ),
                Stmt::Drop(Place::Local(5)),
                Stmt::Assign(Place::Local(5), typed(EK::Move(Place::Local(4)))),
            ],
        );
        let mut interrupted = packed.clone();
        interrupted
            .body
            .insert(3, Stmt::Assign(Place::Local(0), write));
        let before = interrupted.clone();
        simplify(&mut interrupted, &headers, NO_READERS, &[], &|t| {
            *t == CTy::Bool
        });
        assert_eq!(interrupted, before);
        simplify(&mut packed, &headers, NO_READERS, &[], &|t| *t == CTy::Bool);
        assert_eq!(packed.drops, [1]);
        assert!([2, 4, 5].into_iter().all(|l| packed.is_lent(l)));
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
