//! Every path through a lender lends (R05.6.3), and no closure that shares a `var` outlives its
//! frame (R05.10): both checked on each generic fn before link.

use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Func, FuncKey, IrStage, Stmt, Target, EK};
use cpl_ty::ty::Ty;

/// A lender lends one place on every path through it: its one expression, or a `lend mut`
/// (R05.6.3). A path that leaves without one would lose the caller's write.
pub(crate) fn lenders_lend<'a>(
    funcs: impl IntoIterator<Item = &'a Func<Ty>>,
) -> Vec<(FuncKey, Msg)> {
    /// Whether a path through `b` reaches its end, and whether one leaves the fn, unlent.
    fn gap<T: IrStage>(b: &[Stmt<T>]) -> (bool, bool) {
        let (mut on, mut left) = (true, false);
        for s in b {
            if !on {
                break;
            }
            match s {
                Stmt::LendOut(_) | Stmt::Break | Stmt::Continue => on = false,
                Stmt::Return(_) => (on, left) = (false, true),
                Stmt::If(_, a, b) => {
                    let ((fa, la), (fb, lb)) = (gap(a), gap(b));
                    (on, left) = (fa || fb, left || la || lb);
                }
                Stmt::Switch(_, arms) if !arms.is_empty() => {
                    let gs: Vec<_> = arms.iter().map(|a| gap(a)).collect();
                    on = gs.iter().any(|g| g.0);
                    left |= gs.iter().any(|g| g.1);
                }
                // A lend's body runs once; a loop's or a walk's may not run, and lends nothing.
                Stmt::Region {
                    lend: true, body, ..
                } => {
                    let (f, l) = gap(body);
                    (on, left) = (f, left || l);
                }
                Stmt::Loop(body, step, _) => left |= gap(body).1 || gap(step).1,
                Stmt::Region { body, .. } => left |= gap(body).1,
                _ => {}
            }
        }
        (on, left)
    }
    let mut bad = Vec::new();
    for f in funcs {
        if !matches!(f.region, Some((cpl_ir::ir::Hands::Cell, _))) || gap(&f.body) == (false, false)
        {
            continue;
        }
        let last = f.body.last().map(std::slice::from_ref).unwrap_or_default();
        let site = site_of(last, &|_| true).or_else(|| site_of(&f.body, &|_| true));
        let m = Msg::verdict(
            codes::BAD_PROJECTION,
            format!(
                "`{}` is declared `lends mut`, so every path through it ends in `lend mut place`; \
                 a body that leaves without one would lose the caller's write (R05.6.3)",
                f.shown
            ),
        );
        let m = match site.and_then(|i| f.sites.get(i)) {
            Some(s) => Msg::at(s.clone(), m),
            None => m,
        };
        let m = (f.key.clone(), m);
        if !bad.contains(&m) {
            bad.push(m);
        }
    }
    bad
}

/// R05.10 before link: a fn that returns, or stores through a `mut` parameter, a fn value it made
/// from a lambda that captures one of its `var`s by reference. Which closures a fn-typed result
/// holds is closed at link, so this reads the lambdas the fn itself makes.
pub(crate) fn escape_item(b: &crate::generic::Bodies, i: usize) -> Vec<Msg> {
    let holds_fn = |t: &Ty| b.has_fn(t, 0);
    let Some(f) = b.get(i) else { return Vec::new() };
    let yields_refs = |k: &FuncKey| b.facts(k).is_some_and(|g| g.yields_refs);
    let walks_refs = |k: &FuncKey| {
        (b.facts(k)).is_some_and(|g| g.walks.iter().any(|w| yields_refs(&FuncKey::Decl(*w))))
    };
    let made = |e: &Expr<Ty>| {
        if let EK::Call(t, ..) = &e.kind {
            return b.direct(t).is_some_and(|k| yields_refs(&k));
        }
        matches!(&e.kind, EK::MakeClosure(_)) && b.closure(&e.ty).is_some_and(|k| walks_refs(&k))
    };
    let mut bad = Vec::new();
    if let Some(site) = site_of(&f.body, &made).and_then(|s| f.sites.get(s)) {
        let m = "a generator that yields functions using its `var`s is kept as a value here, so they can outlive it; walk it with a `for`".to_string();
        bad.push(Msg::at(site.clone(), Msg::verdict(codes::LENT_ESCAPES, m)));
    }
    if let Some(site) = kept_item(b, &f.body, &yields_refs).and_then(|s| f.sites.get(s)) {
        let m = "the generator yields a function that uses its `var`s, so it lives one turn of the `for`; it is kept past that here".to_string();
        bad.push(Msg::at(site.clone(), Msg::verdict(codes::LENT_ESCAPES, m)));
    }
    let own = |l: &usize| !f.params.iter().any(|(p, _)| p == l);
    let by_ref = |e: &Expr<Ty>| match &e.kind {
        EK::MakeClosure(xs) => (xs.iter())
            .any(|x| matches!(&x.kind, EK::AddrOf(cpl_ir::ir::Place::Local(l)) if own(l))),
        _ => false,
    };
    let Some(site) = site_of(&f.body, &by_ref).and_then(|s| f.sites.get(s)) else {
        return bad;
    };
    let who = match f.key {
        FuncKey::Lambda(_) => "this lambda".to_string(),
        _ => format!("`{}`", f.name),
    };
    if holds_fn(&f.ret) {
        let m = format!("{who} returns a function that uses a `var` of the fn that made it; the variable is gone by then");
        bad.push(Msg::at(site.clone(), Msg::verdict(codes::LENT_ESCAPES, m)));
    }
    if (f.params.iter().filter(|(_, m)| m.lent())).any(|(l, _)| holds_fn(&f.locals[*l])) {
        let m = format!("{who} stores a function that uses one of its `var`s through a `mut` parameter; the variable is gone when it returns");
        bad.push(Msg::at(site.clone(), Msg::verdict(codes::LENT_ESCAPES, m)));
    }
    bad
}

/// Whether body `g` is a generator that yields closures over its own `var`s.
pub(crate) fn yields_refs(b: &crate::generic::Bodies, g: &Func<Ty>) -> bool {
    g.key.decl().is_some_and(|d| b.d.generator(d))
        && yields_fn(b, &g.body)
        && site_of(&g.body, &|e| by_ref_in(g, e)).is_some()
}

/// The declared generators body `g`'s `for`s walk.
pub(crate) fn walked_fns(g: &Func<Ty>) -> std::collections::BTreeSet<cpl_ty::ty::FnId> {
    let mut ts = Vec::new();
    walked(&g.body, &mut ts);
    (ts.into_iter())
        .filter_map(|t| match t {
            Target::Fn(r) => Some(r.decl),
            Target::Trait { .. } | Target::Case | Target::Inst(_) | Target::Value(_) => None,
        })
        .collect()
}

// A closure over a fn's own `var`, made in body `g`.
fn by_ref_in(g: &Func<Ty>, e: &Expr<Ty>) -> bool {
    let own = |l: &usize| !g.params.iter().any(|(p, _)| p == l);
    matches!(&e.kind, EK::MakeClosure(xs) if xs.iter()
        .any(|x| matches!(&x.kind, EK::AddrOf(cpl_ir::ir::Place::Local(l)) if own(l))))
}

// A generator that yields closures over its own `var`s: a value of it, unlike a `for` over
// it, can keep them after its frame ends (R05.10.2).
// Whether body `ss` yields a value that can hold a fn.
fn yields_fn(b: &crate::generic::Bodies, ss: &[Stmt<Ty>]) -> bool {
    ss.iter().any(|s| {
        if let Stmt::Yield(e) = s {
            return b.has_fn(&e.ty, 0);
        }
        if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
            return yields_fn(b, x) || yields_fn(b, y);
        }
        if let Stmt::Switch(_, arms) = s {
            return arms.iter().any(|a| yields_fn(b, a));
        }
        matches!(s, Stmt::Region { body, .. } if yields_fn(b, body))
    })
}

// The site where a `for` over a generator `refs` names stores its item in a variable from
// outside the loop: the item holds closures over the generator's frame, which ends first.
fn kept_item(
    b: &crate::generic::Bodies,
    ss: &[Stmt<Ty>],
    refs: &dyn Fn(&FuncKey) -> bool,
) -> Option<usize> {
    fn binds(ss: &[Stmt<Ty>], out: &mut Vec<usize>) {
        for s in ss {
            if let Stmt::Let(l, _) = s {
                out.push(*l);
            } else if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
                binds(x, out);
                binds(y, out);
            } else if let Stmt::Switch(_, arms) = s {
                arms.iter().for_each(|a| binds(a, out));
            } else if let Stmt::Region { body, var, .. } = s {
                out.push(*var);
                binds(body, out);
            }
        }
    }
    fn holds(e: &Expr<Ty>, v: usize) -> bool {
        if let EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) = &e.kind {
            return matches!(p, cpl_ir::ir::Place::Local(l) if *l == v);
        }
        if let EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) = &e.kind {
            return holds(x, v);
        }
        matches!(&e.kind, EK::MakeStruct(xs) if xs.iter().any(|x| holds(x, v)))
    }
    fn stores(ss: &[Stmt<Ty>], v: usize, inner: &[usize]) -> Option<usize> {
        ss.iter().find_map(|s| {
            if let Stmt::Assign(cpl_ir::ir::Place::Local(l), e) = s {
                return (!inner.contains(l) && holds(e, v)).then_some(e.site as usize);
            }
            if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
                return stores(x, v, inner).or_else(|| stores(y, v, inner));
            }
            if let Stmt::Switch(_, arms) = s {
                return arms.iter().find_map(|a| stores(a, v, inner));
            }
            let Stmt::Region { body, .. } = s else {
                return None;
            };
            stores(body, v, inner)
        })
    }
    ss.iter().find_map(|s| {
        if let Stmt::Region {
            target, body, var, ..
        } = s
        {
            let hit = b.direct(target).is_some_and(|k| refs(&k)).then(|| {
                let mut inner = Vec::new();
                binds(body, &mut inner);
                stores(body, *var, &inner)
            });
            return hit.flatten().or_else(|| kept_item(b, body, refs));
        }
        if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
            return kept_item(b, x, refs).or_else(|| kept_item(b, y, refs));
        }
        let Stmt::Switch(_, arms) = s else {
            return None;
        };
        arms.iter().find_map(|a| kept_item(b, a, refs))
    })
}

// A generator value is a closure whose body walks the generator called.
fn walked<'s>(ss: &'s [Stmt<Ty>], out: &mut Vec<&'s Target<Ty>>) {
    for s in ss {
        if let Stmt::Region { target, body, .. } = s {
            out.push(target);
            walked(body, out);
        } else if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
            walked(x, out);
            walked(y, out);
        } else if let Stmt::Switch(_, arms) = s {
            arms.iter().for_each(|a| walked(a, out));
        }
    }
}

/// The site of the first expression of `b` that `hit` takes, outermost first.
fn site_of<T: IrStage>(b: &[Stmt<T>], hit: &dyn Fn(&Expr<T>) -> bool) -> Option<usize> {
    fn ex<T: IrStage>(e: &Expr<T>, hit: &dyn Fn(&Expr<T>) -> bool) -> Option<usize> {
        if hit(e) {
            return Some(e.site as usize);
        }
        let args = |xs: &[Arg<T>]| {
            xs.iter().find_map(|a| match a {
                Arg::Value(v) => ex(v, hit),
                Arg::View(_) | Arg::Lend(_) => None,
            })
        };
        match &e.kind {
            EK::WalkBuild { each, .. } => ex(each, hit),
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().find_map(|x| ex(x, hit)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => ex(x, hit),
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => args(xs),
            EK::CallValue(g, xs, _) => ex(g, hit).or_else(|| args(xs)),
            EK::Copy(_)
            | EK::Move(_)
            | EK::TypeValue(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Tag(_)
            | EK::Int(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => None,
        }
    }
    b.iter().find_map(|s| match s {
        Stmt::Walk { body, .. } => site_of(body, hit),
        Stmt::Let(_, e) | Stmt::Assign(_, e) => ex(e, hit),
        Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) | Stmt::Check { cond: e, .. } => ex(e, hit),
        Stmt::Return(e) => e.as_ref().and_then(|e| ex(e, hit)),
        Stmt::If(c, x, y) => ex(c, hit)
            .or_else(|| site_of(x, hit))
            .or_else(|| site_of(y, hit)),
        Stmt::Loop(x, y, _) => site_of(x, hit).or_else(|| site_of(y, hit)),
        Stmt::Switch(c, arms) => ex(c, hit).or_else(|| arms.iter().find_map(|a| site_of(a, hit))),
        Stmt::Region { args: xs, body, .. } => (xs.iter())
            .find_map(|a| match a {
                Arg::Value(v) => ex(v, hit),
                Arg::View(_) | Arg::Lend(_) => None,
            })
            .or_else(|| site_of(body, hit)),
        Stmt::Event(cpl_ir::ir::EventPoint { vals: xs, .. }) => xs.iter().find_map(|x| ex(x, hit)),
        Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Break | Stmt::Continue => None,
    })
}
