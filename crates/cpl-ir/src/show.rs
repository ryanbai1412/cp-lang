//! IR as text, a line per statement, for reading a stage by eye (`cpl-dev dump-ir`) and for
//! tests that pin a body's shape. Names come from the caller; ids stand in without them.
use crate::ir::*;
use crate::prog::CTy;
use crate::ty::{FnId, StructId, Ty};
use std::fmt::Write;

/// What the text calls a fn or a struct.
pub trait Names {
    fn func(&self, f: FnId) -> String {
        format!("{f:?}")
    }
    fn strukt(&self, s: StructId) -> String {
        format!("{s:?}")
    }
    /// A method's name.
    fn sym(&self, s: crate::sym::Sym) -> String {
        format!("{s:?}")
    }
    /// What a linked call (`Target::Inst`) names.
    fn inst(&self, i: usize) -> String {
        format!("inst{i}")
    }
}

/// `t` as a signature writes it, type parameters as `T0`, `T1`.
pub fn ty(t: &Ty, n: &dyn Names) -> String {
    let list = |ts: &[Ty]| ts.iter().map(|t| ty(t, n)).collect::<Vec<_>>().join(", ");
    match t {
        Ty::Int => "Int".into(),
        Ty::Range(lo, hi) => format!("{lo}..={hi}"),
        Ty::Bool => "Bool".into(),
        Ty::Char => "Char".into(),
        Ty::U64 => "U64".into(),
        Ty::I128 => "I128".into(),
        Ty::F64 => "F64".into(),
        Ty::Unit => "()".into(),
        Ty::Raw(t) => format!("Raw<{}>", ty(t, n)),
        Ty::Ref(t) => format!("&{}", ty(t, n)),
        Ty::Lent(t) => format!("lent {}", ty(t, n)),
        Ty::Mut(t) => format!("mut {}", ty(t, n)),
        Ty::Lends(t) => format!("lends {}", ty(t, n)),
        Ty::Struct(s, ts, _) if ts.is_empty() => n.strukt(*s),
        Ty::Struct(s, ts, _) => format!("{}<{}>", n.strukt(*s), list(ts)),
        Ty::Fn(ps, r, _) => format!("({}) -> {}", list(ps), ty(r, n)),
        Ty::Clo(_) => "<closure>".into(),
        Ty::Param(i) => format!("T{i}"),
        Ty::Walked(t, w) => format!("{}.walk{w}", ty(t, n)),
        Ty::Var(i) => format!("?{i}"),
        Ty::Error(_) => "error".into(),
        Ty::Hole => "_".into(),
        Ty::RangeOf(_)
        | Ty::AnyRange(_)
        | Ty::RangeTo(..)
        | Ty::RangeEnds { .. }
        | Ty::Const(_)
        | Ty::Dom(_) => format!("{t:?}"),
    }
}

/// A linked type as a signature writes it.
pub fn cty(t: &CTy, n: &dyn Names) -> String {
    let list = |ts: &[CTy]| ts.iter().map(|t| cty(t, n)).collect::<Vec<_>>().join(", ");
    match t {
        CTy::Int => "Int".into(),
        CTy::Bool => "Bool".into(),
        CTy::Char => "Char".into(),
        CTy::U64 => "U64".into(),
        CTy::I128 => "I128".into(),
        CTy::F64 => "F64".into(),
        CTy::Unit => "()".into(),
        CTy::Raw(t) => format!("Raw<{}>", cty(t, n)),
        CTy::Ref(t) => format!("&{}", cty(t, n)),
        CTy::Lent(t) => format!("lent {}", cty(t, n)),
        CTy::Struct(s, ts, _) if ts.is_empty() => n.strukt(*s),
        CTy::Struct(s, ts, _) => format!("{}<{}>", n.strukt(*s), list(ts)),
        CTy::Fn(ps, r, _) => format!("({}) -> {}", list(ps), cty(r, n)),
        CTy::Clo(_) => "<closure>".into(),
        CTy::Packed(cell) => format!("Int[{cell:?}]"),
        CTy::Range(lo, hi) => format!("{lo}..={hi}"),
        CTy::Const(k) => k.to_string(),
        CTy::Error => "error".into(),
        CTy::Dom(_) | CTy::RangeTo(..) => format!("{t:?}"),
    }
}

/// Fn `f` as text, `t` writing its types.
pub fn func<T: IrStage>(f: &Func<T>, n: &dyn Names, t: &dyn Fn(&T) -> String) -> String {
    let s = Shower { f, n, t };
    let params: Vec<String> = (f.params.iter())
        .map(|&(l, m)| {
            let mode = match m {
                Mode::Read => "",
                Mode::Mut => "mut ",
                Mode::Own => "var ",
            };
            format!("{mode}{}: {}", s.local(l), t(&f.locals[l]))
        })
        .collect();
    let mut out = format!("fn {}({}) -> {}:\n", f.name, params.join(", "), t(&f.ret));
    s.block(&f.body, 1, &mut out);
    out
}

struct Shower<'a, T: IrStage> {
    f: &'a Func<T>,
    n: &'a dyn Names,
    t: &'a dyn Fn(&T) -> String,
}

impl<T: IrStage> Shower<'_, T> {
    fn local(&self, l: usize) -> String {
        (self.f.names.get(l).filter(|x| !x.is_empty()).cloned()).unwrap_or_else(|| format!("%{l}"))
    }

    fn place(&self, p: &Place<T>) -> String {
        match p {
            Place::Local(l) => self.local(*l),
            Place::Global(g) => format!("g{g}"),
            Place::Named(_) => "named".into(),
            Place::Field(p, i) => format!("{}.{i}", self.place(p)),
            Place::Variant(p, i) => format!("{} as #{i}", self.place(p)),
            Place::Deref(p) => format!("*{}", self.place(p)),
            Place::Slot(p, l) => format!("{}[slot {}]", self.place(p), self.local(*l)),
            Place::Through(p) => format!("{}^", self.place(p)),
            Place::Walked(_, p, w) => format!("{}.walk{w}", self.place(p)),
        }
    }

    fn target(&self, t: &Target<T>) -> String {
        match t {
            Target::Fn(r) if r.targs.is_empty() => self.n.func(r.decl),
            Target::Fn(r) => {
                let ts: Vec<_> = r.targs.iter().map(|t| ty(t, self.n)).collect();
                format!("{}<{}>", self.n.func(r.decl), ts.join(", "))
            }
            Target::Case => "case".into(),
            Target::Trait {
                method, self_ty, ..
            } => {
                format!("({}).{}", (self.t)(self_ty), self.n.sym(*method))
            }
            Target::Inst(i) => self.n.inst(*i),
            Target::Value(e) => format!("({})", self.expr(e)),
        }
    }

    fn args(&self, xs: &[Arg<T>]) -> String {
        let one = |a: &Arg<T>| match a {
            Arg::Value(e) => self.expr(e.as_ref()),
            Arg::View(p) => format!("view {}", self.place(p)),
            Arg::Lend(p) => format!("mut {}", self.place(p)),
        };
        xs.iter().map(one).collect::<Vec<_>>().join(", ")
    }

    fn exprs(&self, xs: &[Expr<T>]) -> String {
        xs.iter()
            .map(|e| self.expr(e))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn expr(&self, e: &Expr<T>) -> String {
        match &e.kind {
            EK::Int(k) => k.to_string(),
            EK::F64(b) => f64::from_bits(*b).to_string(),
            EK::Bool(b) => b.to_string(),
            EK::Kept(_, n) => format!("kept({n:?})"),
            EK::Unit => "()".into(),
            EK::Copy(p) => self.place(p),
            EK::Move(p) => format!("move {}", self.place(p)),
            EK::Pass(p, true, _) => format!("view {}", self.place(p)),
            EK::Pass(p, false, _) => format!("pass {}", self.place(p)),
            EK::AddrOf(p) => format!("&{}", self.place(p)),
            EK::Lent(p) => format!("lent {}", self.place(p)),
            EK::Text(s) => format!("{s:?}"),
            EK::MakeStruct(xs) => format!("{} {{{}}}", (self.t)(&e.ty), self.exprs(xs)),
            EK::MakeClosure(xs) => format!("closure {{{}}}", self.exprs(xs)),
            EK::WalkBuild { walk, each, .. } => {
                let t = (self.t)(&e.ty);
                format!("{t} {{{} for walk{walk}}}", self.expr(each))
            }
            EK::Inject(x) => format!("inject {}", self.expr(x)),
            EK::Widen(x) => format!("widen {}", self.expr(x)),
            EK::MakeUnion(i, x) => format!("#{i}({})", self.expr(x)),
            EK::Tag(p) => format!("tag {}", self.place(p)),
            EK::Intr(i, xs, _) => format!("{i:?}({})", self.args(xs)),
            EK::Call(t, xs, _) => format!("{}({})", self.target(t), self.args(xs)),
            EK::CallValue(c, xs, _) => format!("({})({})", self.expr(c), self.args(xs)),
            EK::TypeValue(t) => format!("value of {}", (self.t)(t)),
            EK::DomLen(t) => format!("len of {}", (self.t)(t)),
            EK::DomLo(t) => format!("lo of {}", (self.t)(t)),
            EK::DomHeld(t) => format!("held of {}", (self.t)(t)),
            EK::DomCounted(t) => format!("counted {}", (self.t)(t)),
            EK::HasBound(t, tr, _) => format!("{}: {tr:?}", (self.t)(t)),
        }
    }

    fn block(&self, b: &[Stmt<T>], depth: usize, out: &mut String) {
        for s in b {
            self.stmt(s, depth, out);
        }
    }

    fn stmt(&self, s: &Stmt<T>, d: usize, out: &mut String) {
        let pad = "    ".repeat(d);
        let mut line = |text: String| writeln!(out, "{pad}{text}").unwrap();
        match s {
            Stmt::Let(l, e) => {
                let t = (self.t)(&self.f.locals[*l]);
                line(format!("let {}: {t} = {}", self.local(*l), self.expr(e)))
            }
            Stmt::Assign(p, e) => line(format!("{} = {}", self.place(p), self.expr(e))),
            Stmt::Expr(e) => line(self.expr(e)),
            Stmt::If(c, a, b) => {
                line(format!("if {}:", self.expr(c)));
                self.block(a, d + 1, out);
                if !b.is_empty() {
                    writeln!(out, "{pad}else:").unwrap();
                    self.block(b, d + 1, out);
                }
            }
            Stmt::Loop(body, step, _) => {
                line("loop:".into());
                self.block(body, d + 1, out);
                if !step.is_empty() {
                    writeln!(out, "{pad}step:").unwrap();
                    self.block(step, d + 1, out);
                }
            }
            Stmt::Switch(e, arms) => {
                line(format!("switch {}:", self.expr(e)));
                for (i, a) in arms.iter().enumerate() {
                    writeln!(out, "{pad}case #{i}:").unwrap();
                    self.block(a, d + 1, out);
                }
            }
            Stmt::Break => line("break".into()),
            Stmt::Continue => line("continue".into()),
            Stmt::Return(None) => line("return".into()),
            Stmt::Return(Some(e)) => line(format!("return {}", self.expr(e))),
            Stmt::Check { cond, .. } => line(format!("check {}", self.expr(cond))),
            Stmt::Region {
                target,
                args,
                var,
                lend,
                body,
                ..
            } => {
                let how = if *lend { "with" } else { "for" };
                let call = format!("{}({})", self.target(target), self.args(args));
                line(format!("{how} {} in {call}:", self.local(*var)));
                self.block(body, d + 1, out);
            }
            Stmt::Yield(e) => line(format!("yield {}", self.expr(e))),
            Stmt::LendOut(p) => line(format!("lend {}", self.place(p))),
            Stmt::Drop(p) => line(format!("drop {}", self.place(p))),
            Stmt::Event(_) => line("event".into()),
            Stmt::Fact(e) => line(format!("fact {}", self.expr(e))),
            Stmt::Walk { walk, of, body, .. } => {
                line(format!("walk{walk} of {}:", (self.t)(of)));
                self.block(body, d + 1, out);
            }
        }
    }
}
