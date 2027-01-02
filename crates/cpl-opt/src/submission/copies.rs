//! Read a plain copy directly from its source if neither slot changes
//! before its last read. The original binding must dominate every use.
use super::*;

/// Exclude aliases of caller storage, callback binders and every local
/// whose address could reach a callee, including via a closure.
pub(super) fn private_locals(f: &Func<CTy>) -> Vec<bool> {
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

pub(super) fn forward(f: &mut Func<CTy>, plain: &dyn Fn(&CTy) -> bool) -> usize {
    let mut rewrites = 0;
    let mut uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    let private = private_locals(f);
    let mut removed = vec![false; uses.len()];
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        let mut tail = block.as_mut_slice();
        while let Some((stmt, rest)) = tail.split_first_mut() {
            tail = rest;
            let Stmt::Let(l, e) = stmt else { continue };
            // A closure holding one plain local can disappear if every
            // use reads exactly that capture, never the whole closure.
            let (value, capture) = if let EK::MakeClosure(xs) = &e.kind {
                let [x] = xs.as_slice() else { continue };
                (x, true)
            } else {
                (&*e, false)
            };
            let EK::Copy(Place::Local(src)) = value.kind else {
                continue;
            };
            let l = *l;
            if !private[l]
                || !private[src]
                || !(2..usize::MAX).contains(&uses[l])
                || l == src
                || f.locals[src] != value.ty
                || e.ty != f.locals[l]
                || !plain(&f.locals[l])
            {
                continue;
            }
            // Include the binding itself. A loop or branch is one unit:
            // a write anywhere inside it can precede the last read.
            let mut seen = 1;
            for (i, next) in tail.iter_mut().take(operands::MAX_DEPTH).enumerate() {
                let one = std::slice::from_mut(next);
                if borrow::written(one, src, &Place::Local(src))
                    || borrow::written(one, l, &Place::Local(l))
                {
                    break;
                }
                visit_places(one, &mut |q| {
                    if q.local() == Some(l) && (!capture || reads_capture(q, l)) {
                        seen += 1;
                    }
                });
                if seen == uses[l] {
                    visit_places(&mut tail[..=i], &mut |q| {
                        if q.local() == Some(l) {
                            if capture {
                                *q = Place::Local(src);
                            } else {
                                *q.root_mut() = Place::Local(src);
                            }
                        }
                    });
                    rewrites += 1;
                    removed[l] = true;
                    // A later binding may itself copy this source. Its
                    // uses now replace one read of the source.
                    uses[src] = uses[src].saturating_add(seen - 2);
                    break;
                }
            }
        }
        block.retain(|s| !matches!(s, Stmt::Let(l, _) if removed[*l]));
    });
    rewrites
}

fn reads_capture(p: &Place<CTy>, l: usize) -> bool {
    matches!(p, Place::Field(base, 0) if **base == Place::Local(l))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};

    #[test]
    fn only_forward_a_capture_when_all_reads_see_the_original_local() {
        let read = |p| e(EK::Copy(p));
        let bind = Stmt::Let(1, e(EK::MakeClosure(vec![read(Place::Local(0))])));
        let field = Place::Field(Box::new(Place::Local(1)), 0);
        let get = Stmt::Return(Some(read(field)));
        let run = |body| {
            let mut f = func(body);
            f.locals = vec![CTy::Bool; 2];
            f.params = vec![(0, Mode::Read)];
            forward(&mut f, &|_| true);
            f.body
        };
        assert_eq!(
            run(vec![bind.clone(), get.clone()]),
            [Stmt::Return(Some(read(Place::Local(0))))]
        );
        let write = Stmt::Assign(Place::Local(0), e(EK::Bool(false)));
        let escape = Stmt::Return(Some(read(Place::Local(1))));
        for before in [vec![bind.clone(), write, get], vec![bind, escape]] {
            assert_eq!(run(before.clone()), before);
        }
    }

    #[test]
    fn a_copy_can_feed_several_reads_before_a_write_but_never_span_it() {
        let read = |l| e(EK::Copy(Place::Local(l)));
        let bind = Stmt::Let(1, read(0));
        let use_twice = |l| Stmt::If(read(l), vec![Stmt::Return(Some(read(l)))], vec![]);
        let write = |l| Stmt::Assign(Place::Local(l), e(EK::Bool(false)));
        let run = |body| {
            let mut f = func(body);
            f.locals = vec![CTy::Bool; 2];
            f.params = vec![(0, Mode::Read)];
            forward(&mut f, &|_| true);
            f.body
        };
        assert_eq!(
            run(vec![bind.clone(), use_twice(1), write(0)]),
            [use_twice(0), write(0)]
        );
        for slot in [0, 1] {
            let repeat = Stmt::Loop(vec![use_twice(1), write(slot)], vec![], 0);
            let before = vec![bind.clone(), repeat];
            assert_eq!(run(before.clone()), before);
        }
        assert_eq!(run(vec![bind.clone()]), [bind]);
    }
}
