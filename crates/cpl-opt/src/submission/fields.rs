//! A configuration flag can be fixed even on a mutable parameter. Prove
//! this for a closed set of locals of one concrete type. They come from
//! literal constructors, move or copy between locals, and pass directly
//! from caller to callee. A write to a sibling field is harmless.
use super::*;

#[derive(Default)]
pub(super) struct Fields(BTreeMap<CTy, Vec<Vec<usize>>>);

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

fn constructor(f: &Func<CTy>) -> Option<&Expr<CTy>> {
    let [Stmt::Return(Some(e))] = f.body.as_slice() else {
        return None;
    };
    (f.fast.is_none() && f.region.is_none() && matches!(e.kind, EK::MakeStruct(_))).then_some(e)
}

impl Fields {
    pub(super) fn new(fs: &[Func<CTy>]) -> Self {
        let mut fields = Self::default();
        // Intersect all initializers first. Once mutation checks start,
        // paths can only disappear, regardless of function order.
        for f in fs {
            borrow::any_stmt(&f.body, &mut |s| {
                if let Stmt::Let(l, e) = s {
                    fields.initializer(fs, f, *l, e);
                }
                false
            });
        }
        fields.0.retain(|_, paths| !paths.is_empty());
        for f in fs {
            fields.restrict(fs, f);
        }
        fields
    }

    fn initializer(&mut self, fs: &[Func<CTy>], f: &Func<CTy>, l: usize, e: &Expr<CTy>) {
        let ty = &f.locals[l];
        if !matches!(ty, CTy::Struct(..)) {
            return;
        }
        // A transfer within the set adds no new source of values.
        if let EK::Copy(Place::Local(i)) | EK::Move(Place::Local(i)) = e.kind {
            if f.locals[i] == *ty {
                return;
            }
        }
        let value = if let EK::Call(Target::Inst(i), ..) = e.kind {
            constructor(&fs[i])
        } else {
            Some(e)
        };
        // An unknown source contributes an empty intersection, even if
        // encountered before the first literal of this type.
        let mut paths = Vec::new();
        if let Some(v) = value {
            if v.ty == *ty && matches!(v.kind, EK::MakeStruct(_)) {
                collect(v, &mut Vec::new(), &mut paths);
            }
        }
        self.0
            .entry(ty.clone())
            .and_modify(|common| common.retain(|path| paths.contains(path)))
            .or_insert(paths);
    }

    fn restrict(&mut self, fs: &[Func<CTy>], f: &Func<CTy>) {
        for (i, &(l, _)) in f.params.iter().enumerate() {
            if f.fast.is_some() || i < f.n_captures {
                self.0.remove(&f.locals[l]);
            }
        }
        borrow::any_stmt(&f.body, &mut |s| {
            if let Stmt::Assign(p, _) = s {
                self.write(f, p);
            }
            if let Stmt::LendOut(p) = s {
                self.escape(f, p);
            }
            if let Stmt::Region {
                var, target, args, ..
            } = s
            {
                self.0.remove(&f.locals[*var]);
                self.call(fs, f, target, args);
                self.loans(f, args);
            }
            false
        });
        borrow::any_expr(&f.body, &mut |e| {
            if let EK::AddrOf(p) | EK::Lent(p) = &e.kind {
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

    fn write(&mut self, f: &Func<CTy>, p: &Place) {
        // Protect the whole top-level field, including nested flags.
        if let Place::Field(base, field) = p {
            if let Place::Local(l) = **base {
                if let Some(paths) = self.0.get_mut(&f.locals[l]) {
                    paths.retain(|path| path[0] != *field);
                }
                return;
            }
        }
        self.escape(f, p);
    }

    fn escape(&mut self, f: &Func<CTy>, p: &Place) {
        if let Some(l) = p.local() {
            self.0.remove(&f.locals[l]);
        }
    }

    fn loans(&mut self, f: &Func<CTy>, args: &[Arg<CTy>]) {
        for arg in args {
            if let Arg::Lend(p) = arg {
                self.escape(f, p);
            }
        }
    }

    /// Canonicalization expands callbacks into direct calls. A loan stays
    /// in the proof only if the entire local passes to a parameter subject
    /// to the same restrictions.
    fn call(
        &mut self,
        fs: &[Func<CTy>],
        caller: &Func<CTy>,
        target: &Target<CTy>,
        args: &[Arg<CTy>],
    ) {
        let Target::Inst(i) = target else {
            self.0.clear();
            return;
        };
        let callee = &fs[*i];
        if args.len() != callee.params.len() {
            self.0.clear();
            return;
        }
        for (&(l, _), arg) in callee.params.iter().zip(args) {
            let ty = &callee.locals[l];
            if let Arg::View(Place::Local(i)) | Arg::Lend(Place::Local(i)) = arg {
                if caller.locals[*i] == *ty {
                    continue;
                }
            }
            if let Arg::Lend(p) = arg {
                self.escape(caller, p);
            }
            self.0.remove(ty);
        }
    }

    pub(super) fn of(&self, f: &Func<CTy>) -> Vec<(Place, bool)> {
        let mut out = Vec::new();
        for &(l, _) in &f.params {
            if let Some(paths) = self.0.get(&f.locals[l]) {
                for path in paths {
                    let place = path
                        .iter()
                        .fold(Place::Local(l), |p, &i| Place::Field(Box::new(p), i));
                    out.push((place, false));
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
                vec![],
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
    fn every_initializer_must_agree_even_through_a_constructor_call() {
        let mut ctor = func(vec![Stmt::Return(Some(record(false)))]);
        ctor.ret = record(false).ty;
        let via_call = local(Expr {
            kind: EK::Call(Target::Inst(0), vec![], 0),
            ..record(false)
        });
        let mut fs = vec![ctor, via_call, reader()];
        assert_eq!(Fields::new(&fs).of(&reader()), vec![(field(0), false)]);
        fs.push(local(record(true)));
        assert!(Fields::new(&fs).of(&reader()).is_empty());
        fs[3] = local(Expr {
            kind: EK::Copy(Place::Global(0)),
            ..record(false)
        });
        assert!(Fields::new(&fs).of(&reader()).is_empty());
    }

    #[test]
    fn only_a_whole_local_can_be_lent_to_another_checked_parameter() {
        let call = |p| Stmt::Expr(e(EK::Call(Target::Inst(1), vec![Arg::Lend(p)], 0)));
        let mut caller = local(record(false));
        caller.body.push(call(Place::Local(0)));
        let mut f = reader();
        let facts = |f: &Func<CTy>| Fields::new(&[caller.clone(), f.clone()]).of(f);
        assert_eq!(facts(&f), vec![(field(0), false)]);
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
