//! Every path through a lender lends (R05.6.3), checked on each generic fn before link, and
//! no closure that shares a `var` outlives its frame (R05.10), checked over the linked
//! instances once own has walked them.

use crate::inputs::Cx;
use cpl_diag::codes;
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::{Arg, Expr, Func, FuncKey, IrStage, Stmt, Target, EK};
use cpl_next_ir::prog::{CTy, InstKey, Program};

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

/// A closure that shares a `var` of the fn around it is lent: it cannot be returned (spec R05.10).
/// Nor can it be stored through a `mut` parameter.
pub(crate) fn escape(d: &dyn Cx, p: &Program) -> Vec<Msg> {
    // `made` keeps the closures the returning fn itself makes: one passed in through a
    // container's `new` or `at` captures what its maker's frame holds, which outlives them.
    fn holds_ref(
        p: &Program,
        t: &CTy,
        seen: &mut Vec<CTy>,
        made: &dyn Fn(&InstKey) -> bool,
    ) -> bool {
        if seen.contains(t) {
            return false;
        }
        seen.push(t.clone());
        match t {
            CTy::Ref(_) => true,
            CTy::Raw(e) => holds_ref(p, e, seen, made),
            CTy::Struct(..) => p.parts(t).iter().any(|f| holds_ref(p, f, seen, made)),
            CTy::Fn(_, _, ms) => ms
                .iter()
                .any(|k| holds_ref(p, &CTy::Clo(Box::new(k.clone())), seen, made)),
            CTy::Clo(k) if made(k) => p.captures(k).iter().any(|c| holds_ref(p, c, seen, made)),
            _ => false,
        }
    }
    let mut bad = Vec::new();
    let yielded = yielded_closures(d, p);
    // A non-generic body's escapes are said before link (`escape_item`).
    let generic = crate::inst::generic_insts(p);
    for (me, f) in p.insts.iter().enumerate().filter(|(i, _)| generic[*i]) {
        let owner = match f.key {
            FuncKey::Decl(g) | FuncKey::Ctx(g, _) => Some(g),
            _ => None,
        };
        // A generator's frame ends with its walk, so a closure it yields outlives it anywhere.
        let made = |k: &InstKey| match (owner, &k.func) {
            (Some(g), FuncKey::Lambda(_)) => {
                let o = (p.index.get(k)).and_then(|&i| p.insts.get(i)?.maker.as_ref()?.decl());
                o == Some(g) || o.is_some_and(|o| d.generator(o)) && yielded.contains(k)
            }
            (Some(_), _) => false,
            (None, _) => true,
        };
        // Said where the fn makes the closure, or else where it is called.
        let at = |bad: &mut Vec<Msg>, m: String| {
            let made_here = |e: &Expr<CTy>| {
                matches!((&e.kind, &e.ty), (EK::MakeClosure(_), CTy::Clo(k))
                    if made(k) && p.captures(k).iter().any(|c| matches!(c, CTy::Ref(_))))
            };
            let calls_me =
                |e: &Expr<CTy>| matches!(&e.kind, EK::Call(Target::Inst(j), ..) if *j == me);
            let site = (site_of(&f.body, &made_here).and_then(|i| f.sites.get(i))).or_else(|| {
                (p.insts.iter())
                    .find_map(|g| site_of(&g.body, &calls_me).and_then(|i| g.sites.get(i)))
            });
            let m = Msg::verdict(codes::LENT_ESCAPES, m);
            bad.push(match site {
                Some(s) => Msg::at(s.clone(), m),
                None => m,
            });
        };
        if holds_ref(p, &f.ret, &mut Vec::new(), &made) {
            // A lambda's lowered name is no name the program wrote.
            let who = match f.key {
                FuncKey::Lambda(_) => "this lambda".to_string(),
                _ => format!("`{}`", f.name),
            };
            at(&mut bad, format!("{who} returns a function that uses a `var` of the fn that made it; the variable is gone by then"));
        }
        // What a `mut` parameter holds is the caller's, so a closure stored there outlives this fn too.
        let stored = (f.params.iter().filter(|(_, m)| m.lent())).any(|(l, _)| {
            let t = match &f.locals[*l] {
                CTy::Ref(t) => t,
                t => t,
            };
            owner.is_some() && holds_ref(p, t, &mut Vec::new(), &made)
        });
        if stored {
            at(&mut bad, format!("`{}` stores a function that uses one of its `var`s through a `mut` parameter; the variable is gone when it returns", f.name));
        }
    }
    bad
}

/// R05.10 before link: a fn that returns, or stores through a `mut` parameter, a fn value it made
/// from a lambda that captures one of its `var`s by reference. Which closures a fn-typed result
/// holds is closed at link, so this reads the lambdas the fn itself makes.
pub(crate) fn escape_item(b: &crate::generic::Bodies, i: usize) -> Vec<Msg> {
    use crate::shape::Shape;
    use cpl_next_ty::ty::Ty;
    fn holds_fn(t: &Ty) -> bool {
        match t {
            Ty::Fn(..) | Ty::Clo(_) => true,
            Ty::Struct(_, ts, _) => ts.iter().any(holds_fn),
            Ty::Ref(t) | Ty::Mut(t) | Ty::Raw(t) => holds_fn(t),
            _ => false,
        }
    }
    let Some(f) = b.get(i) else { return Vec::new() };
    let own = |l: &usize| !f.params.iter().any(|(p, _)| p == l);
    let by_ref = |e: &Expr<Ty>| match &e.kind {
        EK::MakeClosure(xs) => (xs.iter())
            .any(|x| matches!(&x.kind, EK::AddrOf(cpl_next_ir::ir::Place::Local(l)) if own(l))),
        _ => false,
    };
    let Some(site) = site_of(&f.body, &by_ref).and_then(|s| f.sites.get(s)) else {
        return Vec::new();
    };
    let who = match f.key {
        FuncKey::Lambda(_) => "this lambda".to_string(),
        _ => format!("`{}`", f.name),
    };
    let mut bad = Vec::new();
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

/// The closures some generator instance yields, and those they capture.
fn yielded_closures(d: &dyn Cx, p: &Program) -> Vec<InstKey> {
    let mut out = Vec::new();
    let gens = (p.insts.iter()).filter(|f| f.key.decl().is_some_and(|g| d.generator(g)));
    for f in gens {
        let mut tys = Vec::new();
        yields(&f.body, &mut tys);
        tys.iter().for_each(|t| closures_in(p, t, &mut out, 0));
    }
    out
}

/// The types of the values body `b` yields.
fn yields(b: &[Stmt<CTy>], out: &mut Vec<CTy>) {
    for s in b {
        match s {
            Stmt::Yield(e) => out.push(e.ty.clone()),
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                yields(x, out);
                yields(y, out);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| yields(a, out)),
            Stmt::Region { body, .. } => yields(body, out),
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Fact(_)
            | Stmt::Check { .. }
            | Stmt::Return(_)
            | Stmt::Event(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Break
            | Stmt::Continue => {}
        }
    }
}

/// The closures a value of `t` may hold, and those they capture.
fn closures_in(p: &Program, t: &CTy, out: &mut Vec<InstKey>, depth: usize) {
    if depth > 8 {
        return;
    }
    let mut go = |t: &CTy| closures_in(p, t, out, depth + 1);
    match t {
        CTy::Raw(e) | CTy::Ref(e) | CTy::Lent(e) => go(e),
        CTy::Struct(..) => p.parts(t).iter().for_each(go),
        CTy::Fn(_, _, ms) => (ms.iter()).for_each(|k| go(&CTy::Clo(Box::new(k.clone())))),
        CTy::Clo(k) => {
            if !out.contains(k) {
                out.push((**k).clone());
                p.captures(k)
                    .iter()
                    .for_each(|c| closures_in(p, c, out, depth + 1));
            }
        }
        CTy::Int
        | CTy::Bool
        | CTy::Char
        | CTy::U64
        | CTy::I128
        | CTy::F64
        | CTy::Unit
        | CTy::Dom(_)
        | CTy::Range(..)
        | CTy::RangeTo(..)
        | CTy::Const(_)
        | CTy::Error => {}
    }
}
