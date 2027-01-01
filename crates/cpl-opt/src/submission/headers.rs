//! Borrow a buffer when a call only repacks it with scalar metadata and
//! the resulting record is consumed by a single read. The ordinary owning
//! constructor remains available to callers that keep the result.
use super::*;

pub(super) struct Header<'a> {
    constructor: &'a Func<CTy>,
    fields: &'a [Expr<CTy>],
    scalar: Option<(usize, &'a Expr<CTy>)>,
}

pub(super) fn constructors<'a>(
    fs: &'a [Func<CTy>],
    p: &Program,
    stack: &Stack,
) -> BTreeMap<usize, Header<'a>> {
    let mut headers = BTreeMap::new();
    for (i, f) in fs.iter().enumerate() {
        let [(_, Mode::Read)] = f.params.as_slice() else {
            continue;
        };
        if f.views != [true] || f.fast.is_some() || f.region.is_some() || stack.checked(i) {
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
        if !fields.iter().any(|e| matches!(e.ty, CTy::Raw(_)))
            || !p
                .parts(&f.ret)
                .iter()
                .all(|t| scalar(t) || matches!(t, CTy::Raw(_)))
        {
            continue;
        }
        let scalar = if let [Stmt::Let(l, v)] = prefix {
            if !scalar(&v.ty) || !pure(v) {
                continue;
            }
            Some((*l, v))
        } else if prefix.is_empty() {
            None
        } else {
            continue;
        };
        headers.insert(
            i,
            Header {
                constructor: f,
                fields,
                scalar,
            },
        );
    }
    headers
}

impl Header<'_> {
    // Borrow only direct buffer fields of the viewed argument. Scalar
    // metadata follows the same substitution rules as other leaf calls.
    fn at(&self, args: &[Arg<CTy>], site: Site) -> Option<EK<CTy>> {
        let [Arg::View(source)] = args else {
            return None;
        };
        let mut fields = self.fields.to_vec();
        for field in &mut fields {
            field.site = site;
            if matches!(field.ty, CTy::Raw(_)) {
                let EK::Copy(Place::Field(base, _)) = &mut field.kind else {
                    return None;
                };
                if **base != Place::Local(self.constructor.params[0].0) {
                    return None;
                }
                **base = source.clone();
                continue;
            }
            let input = self
                .scalar
                .filter(|(l, _)| field.kind == EK::Copy(Place::Local(*l)))
                .map_or(&*field, |(_, value)| value);
            field.kind = leaves::scalar_expr(self.constructor, args, input)?;
        }
        Some(EK::MakeStruct(fields))
    }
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
    // Count definitions and reads across every path. Only whole-slot drops
    // can disappear along with the temporary's ownership.
    let mut uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Drop(Place::Local(l)) = s {
            uses[*l] -= 1;
        }
        false
    });
    let owned = last::private_storage(f);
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
            let [Arg::View(place @ Place::Local(source))] = &args[..] else {
                continue;
            };
            let Some(next) = tail.first_chunk::<1>() else {
                continue;
            };
            // The definition and the immediately following read must be
            // the only mentions. Both slots must be private to this frame.
            if uses[*l] == 2
                && owned[*l]
                && owned[*source]
                && borrow::read_before_write(next, *l, *source, place, plain)
            {
                let Some(fields) = header.at(args, value.site) else {
                    continue;
                };
                value.kind = fields;
                lent.insert(*l);
            }
        }
    });
    if !lent.is_empty() {
        f.lent.resize(f.locals.len(), false);
        for &l in &lent {
            f.lent[l] = true;
        }
        f.drops.retain(|l| !lent.contains(l));
        borrow::retain(
            &mut f.body,
            &|s| !matches!(s, Stmt::Drop(Place::Local(l)) if lent.contains(l)),
        );
    }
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
        let mut constructor = func(vec![]);
        constructor.params = vec![(0, Mode::Read)];
        let header = Header {
            constructor: &constructor,
            fields: &fields,
            scalar: None,
        };
        let headers = BTreeMap::from([(0, header)]);
        let source = Place::Local(1);
        let temp = Place::Local(2);
        let view = Arg::View(temp.clone());
        let run = |args, result: CTy, after: Vec<Stmt<CTy>>| {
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
            f.locals = vec![CTy::Int, record.clone(), record.clone(), result];
            f.drops = vec![1, 2];
            f.body.extend(after);
            let before = f.clone();
            borrow(&mut f, &headers, &|t| *t == CTy::Bool);
            (before, f)
        };
        let (_, f) = run(vec![view.clone()], CTy::Bool, vec![]);
        assert_eq!(f.drops, [1]);
        assert!(f.is_lent(2));
        assert_eq!(f.body.len(), 2);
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
