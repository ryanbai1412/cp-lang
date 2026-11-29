//! The deep copies a program's C++ makes: each read of a heap value whole into a value of its
//! own, which `cpl-next --explain-copies` lists (R05.3.5) from the IR the C++ is emitted from.
use crate::ir::*;
use crate::prog::{CTy, Program};

/// Why a read is a copy: where the value it reads lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    Bound,
    Part,
    Passed,
    Returned,
}

impl Copied {
    pub fn why(self) -> &'static str {
        match self {
            Copied::Bound => "bound to a place of its own, the place it is read from kept",
            Copied::Part => "made part of another value, the place it is read from kept",
            Copied::Passed => "passed to a fn that owns its parameter",
            Copied::Returned => "returned from a place that outlives the call",
        }
    }
}

/// Each heap copy in `funcs`: its instance, the site it is read at, and why. A `Move` is no
/// copy, nor is a read a callee views or a local returned.
pub fn heap_copies(p: &Program, funcs: &[Func<CTy>]) -> Vec<(usize, Site, Copied)> {
    let mut out = Vec::new();
    for (i, f) in funcs.iter().enumerate() {
        let mut w = Walk {
            p,
            funcs,
            i,
            out: &mut out,
        };
        w.block(&f.body);
    }
    out
}

struct Walk<'a> {
    p: &'a Program,
    funcs: &'a [Func<CTy>],
    i: usize,
    out: &'a mut Vec<(usize, Site, Copied)>,
}

impl Walk<'_> {
    fn block(&mut self, b: &[Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Let(_, e) | Stmt::Assign(_, e) => self.value(e, Copied::Bound),
                Stmt::Return(Some(e)) if matches!(e.kind, EK::Copy(Place::Local(_))) => {}
                Stmt::Return(Some(e)) => self.value(e, Copied::Returned),
                Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) | Stmt::Check { cond: e, .. } => {
                    self.inner(e)
                }
                Stmt::If(c, a, b) => {
                    self.inner(c);
                    self.block(a);
                    self.block(b);
                }
                Stmt::Loop(a, b, _) => {
                    self.block(a);
                    self.block(b);
                }
                Stmt::Switch(c, arms) => {
                    self.inner(c);
                    arms.iter().for_each(|a| self.block(a));
                }
                Stmt::Region { body, .. } => self.block(body),
                Stmt::Event(ev) => ev.vals.iter().for_each(|v| self.inner(v)),
                _ => {}
            }
        }
    }
    /// `e` lands in a value of its own: a heap place read whole is copied into it.
    fn value(&mut self, e: &Expr<CTy>, why: Copied) {
        match &e.kind {
            EK::Copy(_) if !self.p.plain(&e.ty) => self.out.push((self.i, e.site, why)),
            _ => self.inner(e),
        }
    }
    fn inner(&mut self, e: &Expr<CTy>) {
        match &e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                xs.iter().for_each(|x| self.value(x, Copied::Part))
            }
            EK::MakeUnion(_, x) | EK::Inject(x) | EK::Widen(x) => self.value(x, Copied::Part),
            EK::Call(Target::Inst(g), xs, _) => {
                let f = &self.funcs[*g];
                for (k, a) in xs.iter().enumerate() {
                    let owns = (f.params.get(k)).is_some_and(|&(_, lent)| !lent)
                        && !f.views.get(k).copied().unwrap_or(false);
                    match a {
                        Arg::Value(v) if owns => self.value(v, Copied::Passed),
                        Arg::Value(v) => self.inner(v),
                        _ => {}
                    }
                }
            }
            EK::Intr(Intr::RawSet | Intr::RawNew, xs, _) => {
                if let Some(Arg::Value(v)) = xs.last() {
                    self.value(v, Copied::Part)
                }
            }
            EK::Call(_, xs, _) | EK::Intr(_, xs, _) | EK::CallValue(_, xs, _) => {
                for a in xs {
                    if let Arg::Value(v) = a {
                        self.inner(v)
                    }
                }
            }
            _ => {}
        }
    }
}
