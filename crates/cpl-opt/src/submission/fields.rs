//! A configuration flag can be fixed even on a mutable parameter. Prove
//! this for a closed set of slots of one concrete type. They come from
//! literal constructors, transfer between locals and globals, and pass
//! directly across calls and returns. A write to a sibling field is harmless.
use super::*;

pub(super) struct Fields<'a> {
    globals: &'a [CTy],
    paths: BTreeMap<CTy, Vec<Vec<usize>>>,
}

/// A constructor's literal false fields, including nested discriminants.
/// False is also the value in empty storage after a move.
fn collect(e: &Expr<CTy>, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if let EK::MakeStruct(fields) = &e.kind {
        for (i, field) in fields.iter().enumerate() {
            path.push(i);
            collect(field, path, out);
            path.pop();
        }
    } else if matches!(e.kind, EK::Bool(false)) {
        out.push(path.clone());
    }
}

impl<'a> Fields<'a> {
    pub(super) fn new(fs: &[Func<CTy>], globals: &'a [CTy]) -> Self {
        let mut fields = Self {
            globals,
            paths: BTreeMap::new(),
        };
        // Intersect all initializers first. Once mutation checks start,
        // paths can only disappear, regardless of function order.
        for f in fs {
            borrow::any_stmt(&f.body, &mut |s| {
                if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = s {
                    fields.initializer(fs, f, &f.locals[*l], e);
                } else if let Stmt::Assign(Place::Global(g), e) = s {
                    fields.initializer(fs, f, &globals[*g], e);
                } else if let Stmt::Return(Some(e)) = s {
                    fields.initializer(fs, f, &f.ret, e);
                }
                false
            });
        }
        fields.paths.retain(|_, paths| !paths.is_empty());
        for f in fs {
            fields.restrict(fs, f);
        }
        fields
    }

    fn slot<'b>(&self, f: &'b Func<CTy>, p: &Place) -> Option<&'b CTy>
    where
        'a: 'b,
    {
        if let Place::Local(i) = p {
            return Some(&f.locals[*i]);
        }
        if let Place::Global(i) = p {
            return self.globals.get(*i);
        }
        None
    }

    fn initializer(&mut self, fs: &[Func<CTy>], f: &Func<CTy>, ty: &CTy, e: &Expr<CTy>) {
        if !matches!(ty, CTy::Struct(..)) {
            return;
        }
        // A transfer within the set adds no new source of values.
        if let EK::Copy(p) | EK::Move(p) = &e.kind {
            if self.slot(f, p) == Some(ty) {
                return;
            }
        }
        // A constructor can rebuild a record field by field. Copying each
        // field from the same position in this type preserves every fact
        // common to its slots, even when the fields come from different slots.
        if let EK::MakeStruct(parts) = &e.kind {
            if &e.ty == ty
                && parts.iter().enumerate().all(|(i, part)| {
                    matches!(&part.kind, EK::Copy(Place::Field(base, j))
                    if i == *j && self.slot(f, base) == Some(ty))
                })
            {
                return;
            }
        }
        // Every return from an ordinary function participates above.
        if let EK::Call(Target::Inst(i), ..) = e.kind {
            let g = &fs[i];
            if &g.ret == ty && g.fast.is_none() && g.region.is_none() {
                return;
            }
        }
        // An unknown source contributes an empty intersection, even if
        // encountered before the first literal of this type.
        let mut paths = Vec::new();
        if &e.ty == ty && matches!(e.kind, EK::MakeStruct(_)) {
            collect(e, &mut Vec::new(), &mut paths);
        }
        self.paths
            .entry(ty.clone())
            .and_modify(|common| common.retain(|path| paths.contains(path)))
            .or_insert(paths);
    }

    fn restrict(&mut self, fs: &[Func<CTy>], f: &Func<CTy>) {
        for (i, &(l, _)) in f.params.iter().enumerate() {
            if f.fast.is_some() || i < f.n_captures {
                self.paths.remove(&f.locals[l]);
            }
        }
        borrow::any_stmt(&f.body, &mut |s| {
            if let Stmt::Assign(p, _) = s {
                if self.slot(f, p).is_none() {
                    self.escape(f, p);
                }
            }
            if let Stmt::LendOut(p) = s {
                self.escape(f, p);
            }
            if let Stmt::Region {
                var, target, args, ..
            } = s
            {
                self.paths.remove(&f.locals[*var]);
                self.call(fs, f, target, args);
                self.loans(f, args);
            }
            false
        });
        borrow::any_expr(&f.body, &mut |e| {
            // Lent copies the record header, sharing its buffers. Only a
            // reference can write back to an inline flag in the original.
            if let EK::AddrOf(p) = &e.kind {
                self.escape(f, p);
            }
            if let EK::Call(target, args, _) = &e.kind {
                self.call(fs, f, target, args);
            }
            if let EK::Intr(_, args, _) | EK::CallValue(_, args, _) = &e.kind {
                self.loans(f, args);
            }
            false
        });
    }

    fn escape(&mut self, f: &Func<CTy>, p: &Place) {
        let Some(ty) = self.slot(f, last::root(p)) else {
            return;
        };
        // Protect the whole top-level field, including nested flags.
        if let Place::Field(base, field) = p {
            if self.slot(f, base).is_some() {
                if let Some(paths) = self.paths.get_mut(ty) {
                    paths.retain(|path| path[0] != *field);
                }
                return;
            }
        }
        self.paths.remove(ty);
    }

    fn loans(&mut self, f: &Func<CTy>, args: &[Arg<CTy>]) {
        for arg in args {
            if let Arg::Lend(p) = arg {
                self.escape(f, p);
            }
        }
    }

    /// Canonicalization expands callbacks into direct calls. A loan stays
    /// in the proof only if the entire slot passes to a parameter subject
    /// to the same restrictions.
    fn call(
        &mut self,
        fs: &[Func<CTy>],
        caller: &Func<CTy>,
        target: &Target<CTy>,
        args: &[Arg<CTy>],
    ) {
        let Target::Inst(i) = target else {
            self.paths.clear();
            return;
        };
        let callee = &fs[*i];
        if args.len() != callee.params.len() {
            self.paths.clear();
            return;
        }
        for (&(l, _), arg) in callee.params.iter().zip(args) {
            let ty = &callee.locals[l];
            if let Arg::View(p) | Arg::Lend(p) = arg {
                if self.slot(caller, p) == Some(ty) {
                    continue;
                }
            }
            if let Arg::Lend(p) = arg {
                self.escape(caller, p);
            }
            self.paths.remove(ty);
        }
    }

    pub(super) fn of(&self, f: &Func<CTy>) -> Vec<(Place, Scalar)> {
        let mut out = Vec::new();
        for &(l, _) in &f.params {
            if let Some(paths) = self.paths.get(&f.locals[l]) {
                for path in paths {
                    let place = path
                        .iter()
                        .fold(Place::Local(l), |p, &i| Place::Field(Box::new(p), i));
                    out.push((place, Scalar::Bool(false)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    fn record(value: bool) -> Expr<CTy> {
        Expr {
            ty: CTy::Struct(
                cpl_ty::ty::StructId(cpl_base::ids::ItemNo(0)),
                Default::default(),
                vec![],
            ),
            ..e(EK::MakeStruct(vec![e(EK::Bool(value)), e(EK::Bool(false))]))
        }
    }

    fn local(init: Expr<CTy>) -> Func<CTy> {
        let mut f = func(vec![Stmt::Let(0, init)]);
        f.locals[0] = record(false).ty;
        f
    }

    fn field(i: usize) -> Place {
        Place::Field(Box::new(Place::Local(0)), i)
    }

    fn reader() -> Func<CTy> {
        let mut f = func(vec![Stmt::Assign(field(1), e(EK::Bool(true)))]);
        f.locals[0] = record(false).ty;
        f.params.push((0, Mode::Mut));
        f
    }

    #[test]
    fn removing_a_constructor_can_fix_a_flag_even_in_a_lent_record() {
        let mut caller = local(record(false));
        caller.body.push(Stmt::Expr(Expr {
            ty: CTy::Lent(Box::new(caller.locals[0].clone())),
            ..e(EK::Lent(Place::Local(0)))
        }));
        caller.body.push(Stmt::If(
            e(EK::Bool(false)),
            vec![Stmt::Assign(Place::Local(0), record(true))],
            vec![],
        ));
        let mut fs = [caller, reader()];
        assert!(Fields::new(&fs, &[]).of(&fs[1]).is_empty());
        fs[0].body.pop();
        assert_eq!(
            Fields::new(&fs, &[]).of(&fs[1]),
            [(field(0), Scalar::Bool(false))]
        );
    }

    #[test]
    fn a_call_can_change_an_accumulator_without_undoing_its_binding() {
        let acc = Place::Local(1);
        let mut body = vec![
            Stmt::Let(1, e(EK::Bool(false))),
            Stmt::Expr(e(EK::Call(
                Target::Inst(0),
                vec![Arg::Lend(acc.clone())],
                0,
            ))),
            Stmt::If(
                e(EK::Copy(field(0))),
                vec![Stmt::Assign(acc.clone(), e(EK::Bool(true)))],
                vec![],
            ),
            Stmt::If(e(EK::Copy(acc)), vec![Stmt::Return(None)], vec![]),
        ];
        let mut expected = body.clone();
        expected.remove(2);
        Conditions {
            func: 0,
            proved: &mut vec![],
            fixed: vec![(field(0), Scalar::Bool(false))],
            uses: local_uses(2, &[(0, Mode::Read)], &mut body),
            constants: &[None],
            globals: &BTreeMap::new(),
            origins: &[0],
        }
        .function(&mut body, false);
        assert_eq!(body, expected);
    }

    #[test]
    fn rebuilding_a_record_preserves_only_in_order_copies_from_the_same_type() {
        let repack = |first, second| {
            let mut f = local(record(false));
            f.body.push(Stmt::Return(Some(Expr {
                kind: EK::MakeStruct(vec![e(EK::Copy(first)), e(EK::Copy(second))]),
                ..record(false)
            })));
            f.ret = f.locals[0].clone();
            Fields::new(&[f, reader()], &[]).of(&reader())
        };
        assert_eq!(
            repack(field(0), field(1)),
            [(field(0), Scalar::Bool(false))]
        );
        assert!(repack(field(1), field(0)).is_empty());
        let nested = Place::Field(Box::new(field(0)), 0);
        assert!(repack(nested, field(1)).is_empty());
    }

    #[test]
    fn every_initializer_must_agree_even_through_a_constructor_call() {
        let mut ctor = func(vec![Stmt::Return(Some(record(false)))]);
        ctor.ret = record(false).ty;
        let via_call = local(Expr {
            kind: EK::Call(Target::Inst(0), vec![], 0),
            ..record(false)
        });
        let mut fs = vec![ctor, via_call, reader()];
        assert_eq!(
            Fields::new(&fs, &[]).of(&reader()),
            vec![(field(0), Scalar::Bool(false))]
        );
        fs.push(local(record(true)));
        assert!(Fields::new(&fs, &[]).of(&reader()).is_empty());
        fs[3] = local(Expr {
            kind: EK::Copy(Place::Global(0)),
            ..record(false)
        });
        assert!(Fields::new(&fs, &[]).of(&reader()).is_empty());
    }

    #[test]
    fn globals_follow_the_same_initializer_and_escape_rules_as_locals() {
        let slot = Place::Global(0);
        let globals = [record(false).ty];
        let mut f = local(Expr {
            kind: EK::Copy(slot.clone()),
            ..record(false)
        });
        f.body.insert(0, Stmt::Assign(slot.clone(), record(false)));
        f.body.push(Stmt::Expr(e(EK::Call(
            Target::Inst(1),
            vec![Arg::Lend(slot.clone())],
            0,
        ))));
        let facts = |f: &Func<CTy>| Fields::new(&[f.clone(), reader()], &globals).of(&reader());
        assert_eq!(facts(&f), vec![(field(0), Scalar::Bool(false))]);
        for write in [
            Stmt::Assign(slot.clone(), record(true)),
            Stmt::Assign(Place::Field(Box::new(slot.clone()), 0), e(EK::Bool(true))),
            Stmt::Expr(e(EK::AddrOf(slot))),
        ] {
            f.body.push(write);
            assert!(facts(&f).is_empty());
            f.body.pop();
        }
    }

    #[test]
    fn only_a_whole_local_can_be_lent_to_another_checked_parameter() {
        let call = |p| Stmt::Expr(e(EK::Call(Target::Inst(1), vec![Arg::Lend(p)], 0)));
        let mut caller = local(record(false));
        caller.body.push(call(Place::Local(0)));
        let mut f = reader();
        let facts = |f: &Func<CTy>| Fields::new(&[caller.clone(), f.clone()], &[]).of(f);
        assert_eq!(facts(&f), vec![(field(0), Scalar::Bool(false))]);
        for write in [
            Stmt::Assign(field(0), e(EK::Bool(true))),
            Stmt::Assign(Place::Field(Box::new(field(0)), 0), e(EK::Bool(true))),
            Stmt::Expr(e(EK::AddrOf(Place::Local(0)))),
            call(field(0)),
            call(Place::Global(0)),
            Stmt::LendOut(field(0)),
            Stmt::Region {
                target: Target::Inst(1),
                args: vec![Arg::Lend(Place::Local(0))],
                var: 0,
                lend: true,
                bound: false,
                body: vec![],
                site: 0,
                body_site: 0,
            },
        ] {
            f.body.push(write);
            assert!(facts(&f).is_empty());
            f.body.pop();
        }
        f.n_captures = 1;
        assert!(facts(&f).is_empty());
    }
}
