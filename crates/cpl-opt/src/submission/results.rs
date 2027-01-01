//! A single-use call result can feed the next statement directly. The
//! call still runs exactly once, before its consumer. C++ may evaluate
//! sibling arguments first, so those must be independent of the call.
use super::*;

/// Exclude aliases of caller storage, callback binders and every local
/// whose address could reach a callee, including via a closure.
fn private_locals(f: &Func<CTy>) -> Vec<bool> {
    let mut private = borrow::unaddressed(f, (0..f.locals.len()).filter(|&l| !f.is_lent(l)));
    for (k, &(l, mode)) in f.params.iter().enumerate() {
        if mode.lent() || f.views.get(k) == Some(&true) {
            private[l] = false;
        }
    }
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Region { var, .. } = s {
            private[*var] = false;
        }
        false
    });
    borrow::any_expr(&f.body, &mut |e| {
        if let EK::Call(_, args, _) | EK::Intr(_, args, _) = &e.kind {
            for arg in args {
                if let Arg::Lend(p) = arg {
                    if let Some(l) = p.local() {
                        private[l] = false;
                    }
                }
            }
        }
        false
    });
    private
}

pub(super) fn forward(f: &mut Func<CTy>, fs: &[Func<CTy>], plain: &dyn Fn(&CTy) -> bool) {
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let private = private_locals(f);
    let stable = |a: &Arg<CTy>| match a {
        Arg::Value(x) => {
            if let EK::Copy(place) = &x.kind {
                return by_fields(place)
                    && place
                        .local()
                        .is_some_and(|l| private[l] && plain(&f.locals[l]));
            }
            matches!(x.kind, EK::Int(_) | EK::Bool(_) | EK::Unit)
        }
        // Binding a reference to the slot itself cannot read its contents.
        Arg::View(p) | Arg::Lend(p) => matches!(p, Place::Local(_) | Place::Global(_)),
    };
    let fold = |prev: &mut Stmt<CTy>, stmt: &mut Stmt<CTy>| {
        let Stmt::Let(l, value) = prev else {
            return false;
        };
        let l = *l;
        let EK::Call(Target::Inst(i), _, site) = &value.kind else {
            return false;
        };
        // A generator returns a control code, not the return operand.
        if (f.region.is_some() && matches!(stmt, Stmt::Return(_)))
            || uses[l] != 2
            || !private[l]
            || f.locals[l] != value.ty
            || fs[*i].fast.is_some()
            || !plain(&value.ty)
            || value.ty == CTy::Unit
        {
            return false;
        }
        let origin = f.origins[*site as usize];
        // A conditional sets no call site. In every other position a
        // top-level call sets its line before evaluating its arguments.
        if origin != 0 && matches!(stmt, Stmt::If(..)) {
            return false;
        }
        let Some(e) = operands::consumer(stmt) else {
            return false;
        };
        if e.kind == EK::Copy(Place::Local(l)) && e.ty == value.ty {
            std::mem::swap(value, e);
            return true;
        }
        // A line set by the consumer must not become the call's trap site.
        let same_site = matches!(e.kind, EK::Call(_, _, s) if f.origins[s as usize] == origin)
            || matches!(e.kind, EK::Intr(_, _, s) if origin == 0 && f.origins[s as usize] == 0);
        same_site && operands::argument(e, fs, l, value, stable)
    };
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut out = Vec::with_capacity(block.len());
        let mut depth = 0;
        for mut stmt in block.drain(..) {
            if depth < operands::MAX_DEPTH
                && out.last_mut().is_some_and(|prev| fold(prev, &mut stmt))
            {
                depth += 1;
                out.pop();
            } else {
                depth = 0;
            }
            out.push(stmt);
        }
        *block = out;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};
    use cpl_ty::intr::Intr;

    fn pair(sibling: EK<CTy>) -> Func<CTy> {
        let read = Arg::Value(e(EK::Copy(Place::Local(0))));
        let args = vec![read, Arg::Value(e(sibling))];
        let mut f = func(vec![
            Stmt::Let(0, e(EK::Call(Target::Inst(0), vec![], 0))),
            Stmt::Return(Some(e(EK::Intr(Intr::Eq, args, 1)))),
        ]);
        f.locals = vec![CTy::Bool; 2];
        f.origins = vec![0, 0];
        f.ret = CTy::Bool;
        f
    }

    fn folded(mut f: Func<CTy>) -> bool {
        let n = f.body.len();
        forward(&mut f, &[func(vec![])], &scalar);
        f.body.len() < n
    }

    #[test]
    fn a_sibling_read_must_be_independent_of_the_call() {
        let p = Place::Local(1);
        let f = pair(EK::Copy(p.clone()));
        assert!(folded(f.clone()));
        assert!(!folded(pair(EK::Copy(Place::Global(0)))));
        assert!(!folded(pair(EK::Call(Target::Inst(0), vec![], 0))));
        let mut alias = f.clone();
        alias.params.push((1, Mode::Mut));
        assert!(!folded(alias));
        let mut captured = f.clone();
        captured
            .body
            .insert(0, Stmt::Expr(e(EK::AddrOf(p.clone()))));
        assert!(!folded(captured));
        let mut lent = f;
        let Stmt::Let(
            _,
            Expr {
                kind: EK::Call(_, args, _),
                ..
            },
        ) = &mut lent.body[0]
        else {
            unreachable!()
        };
        args.push(Arg::Lend(p));
        assert!(!folded(lent));
    }

    #[test]
    fn keep_a_call_at_its_own_line_and_only_in_an_eager_position() {
        let mut f = pair(EK::Bool(true));
        f.origins[0] = 3;
        assert!(!folded(f.clone()));
        let read = e(EK::Copy(Place::Local(0)));
        f.body[1] = Stmt::Return(Some(read.clone()));
        assert!(folded(f.clone()));
        f.body[1] = Stmt::If(read.clone(), vec![], vec![]);
        assert!(!folded(f.clone()));
        f.origins[0] = 0;
        assert!(folded(f.clone()));
        f.body[1] = Stmt::Switch(read, vec![vec![], vec![]]);
        assert!(!folded(f));
    }
}
