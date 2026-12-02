//! What a call lends to its result, from the callee's signature alone (R05.5.3, R05.6.1).
use crate::views::Signatures;
use cpl_next_ty::ty::{FnId, Ty};

/// The parameters a call to `f` lends to its result, receiver first, from its signature: the
/// heap or fn ones it declares `lends` (R05.6.1), else each whose type is a type parameter the result
/// type holds, each fn value over one, and, for a result whose type is a type parameter, each
/// that holds it: the result may be a cell of it (R05.5.3).
pub fn lends(d: &dyn Signatures, f: FnId) -> std::collections::BTreeSet<usize> {
    use crate::decls::SelfMode;
    use cpl_next_ty::ty::params_in;
    let parts = crate::fields::fields(d);
    let holds_fn = |t: &Ty, depth| -> bool {
        fn go(parts: &dyn Fn(&Ty) -> Vec<Ty>, t: &Ty, depth: usize) -> bool {
            matches!(t, Ty::Fn(..)) || depth < 8 && parts(t).iter().any(|f| go(parts, f, depth + 1))
        }
        go(&parts, t, depth)
    };
    let fd = d.f(f);
    let mut held = std::collections::BTreeSet::new();
    params_in(&fd.ret, &mut held);
    let recv = (fd.self_mode != SelfMode::None).then_some(fd.self_ty.as_ref());
    let tys: Vec<&Ty> = (recv.flatten().into_iter())
        .chain(fd.params.iter().map(|p| &p.ty))
        .collect();
    (tys.iter().enumerate())
        .filter(|(i, t)| match &fd.lends {
            // A named fn value lends what its captures borrow (decision 772).
            Some(ls) => ls.contains(i) && (!t.copied(&parts) || holds_fn(t, 0)),
            None => {
                let mut ps = std::collections::BTreeSet::new();
                params_in(t, &mut ps);
                // `map(xs, f)` keeps `f` in its view; `sorted(by: f)` keeps no fn.
                if let Ty::Param(k) = t {
                    held.contains(k)
                } else if let Ty::Fn(..) = t {
                    !ps.is_disjoint(&held) && holds_fn(&fd.ret, 0)
                } else if let Ty::Param(k) = &fd.ret {
                    ps.contains(k)
                } else {
                    false
                }
            }
        })
        .map(|(i, _)| i)
        .collect()
}
