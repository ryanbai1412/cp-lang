//! What a call lends to its result, from the callee's signature alone (R05.5.3, R05.6.1).
use crate::views::Signatures;
use cpl_next_ty::ty::{FnId, Ty};

/// The parameters a call to `f` lends to its result, receiver first, from its signature: the
/// heap or fn-holding ones it declares `lends` (R05.6.1), else each whose type mentions a type
/// parameter the result type keeps, directly, as a field or through generic arguments, and each
/// fn value over one where the result holds a fn (R05.5.3, decision 758). A domain parameter
/// names positions, which are plain, so a result keeping one lends nothing through it.
pub fn lends(d: &dyn Signatures, f: FnId) -> std::collections::BTreeSet<usize> {
    (through(d, f).into_iter().enumerate())
        .filter(|(_, t)| t.is_some())
        .map(|(i, _)| i)
        .collect()
}

/// For each parameter of `f`, receiver first, whether a call lends it to the result and through
/// which type parameters: `Some` of none when the signature declares it `lends`, so no call
/// makes it plain; `Some` of those its type shares with the result's otherwise, which a call
/// whose arguments make every one of them plain lends nothing through (decision 758).
pub fn through(d: &dyn Signatures, f: FnId) -> Vec<Option<std::collections::BTreeSet<usize>>> {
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
    // A trait's `-> Self` (`clone`) is a new value, and so is each impl's answer to it.
    let trait_self_result = matches!(
        fd.owner,
        Some(crate::decls::Owner::Trait(_) | crate::decls::Owner::Impl(_))
    ) && fd.self_ty.as_ref() == Some(&fd.ret);
    let mut held = std::collections::BTreeSet::new();
    if !trait_self_result {
        params_in(&fd.ret, &mut held);
    }
    for k in d.domain_params(f) {
        held.remove(k);
    }
    let recv = (fd.self_mode != SelfMode::None).then_some(fd.self_ty.as_ref());
    let tys: Vec<&Ty> = (recv.flatten().into_iter())
        .chain(fd.params.iter().map(|p| &p.ty))
        .collect();
    // Only a read parameter lends unasked: a `mut` one lends through a declared `lends` alone,
    // and a `var` one is the callee's.
    let read: Vec<bool> = (recv.flatten().map(|_| fd.self_mode == SelfMode::Value).into_iter())
        .chain(fd.params.iter().map(|p| !p.mutable && !p.owned))
        .collect();
    (tys.iter().enumerate())
        .map(|(i, t)| match &fd.lends {
            // A fn value is plain but lends what it captures.
            Some(ls) => (ls.contains(&i) && (!t.copied(&parts) || holds_fn(t, 0)))
                .then(std::collections::BTreeSet::new),
            None if !read[i] => None,
            None => {
                let mut ps = std::collections::BTreeSet::new();
                params_in(t, &mut ps);
                let shared: std::collections::BTreeSet<usize> =
                    ps.intersection(&held).copied().collect();
                // `map(xs, f)` keeps `f` in its view; `sorted(by: f)` keeps no fn.
                let kept = !shared.is_empty() && (!matches!(t, Ty::Fn(..)) || holds_fn(&fd.ret, 0));
                kept.then_some(shared)
            }
        })
        .collect()
}
