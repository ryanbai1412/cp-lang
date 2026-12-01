//! Every path through a lender lends (R05.6.3), checked on each generic fn before link.

use cpl_diag::codes;
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::{Arg, Expr, Func, IrStage, Stmt, EK};

/// A lender lends one place on every path through it: its one expression, or a `lend mut`
/// (R05.6.3). A path that leaves without one would lose the caller's write.
pub(crate) fn lenders_lend<'a, T: IrStage + 'a>(
    funcs: impl IntoIterator<Item = &'a Func<T>>,
) -> Vec<Msg> {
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
        if !matches!(f.region, Some((true, _))) || gap(&f.body) == (false, false) {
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
        if !bad.contains(&m) {
            bad.push(m);
        }
    }
    bad
}

/// The site of the first expression of `b` that `hit` takes, outermost first.
pub(crate) fn site_of<T: IrStage>(b: &[Stmt<T>], hit: &dyn Fn(&Expr<T>) -> bool) -> Option<usize> {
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
        Stmt::Event(cpl_next_ir::ir::EventPoint { vals: xs, .. }) => {
            xs.iter().find_map(|x| ex(x, hit))
        }
        Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Break | Stmt::Continue => None,
    })
}
