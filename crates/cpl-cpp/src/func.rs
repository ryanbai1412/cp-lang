//! One fn's C++: its signature, then the locals its body names, then the body. The body is
//! printed first so a local or `cpl_ret` the body never names is never declared.
use super::*;
use crate::tokens::Tok;
use cpl_ir::run::Stack;

impl<'a> Emit<'a> {
    pub(crate) fn func(&self, i: usize, f: &'a Func<CTy>, stack: &Stack) -> C {
        self.enter(f);
        let tail = self.tail[i];
        let region = f.region.is_some() && !tail;
        let ctx = Ctx {
            inner: Inner::None,
            in_lambda: false,
            fn_region: region,
        };
        let (mut body, mut label) = (C::default(), 0);
        // A lender in `tail` returns the cell its last statement lends.
        let n = f.body.len() - usize::from(tail);
        self.block(&f.body[..n], &mut body, &mut label, ctx);
        // A plain fn whose last statement returns has no end to fall off.
        let returned = !tail && !region && matches!(f.body.last(), Some(Stmt::Return(_)));
        if let (true, Some(Stmt::LendOut(p))) = (tail, f.body.last()) {
            stmt!(body, "return {};", self.place(p));
        } else if region {
            stmt!(body, "return cpl_code;");
        } else if returned {
        } else if f.ret == CTy::Unit {
            stmt!(body, "return cpl_unit{{}};");
        } else {
            stmt!(body, "__builtin_unreachable();");
        }
        let used = used_locals(f);
        let mut s = C(vec![Tok::Comment(f.name.clone())]);
        stmt!(s, "{} {{", self.sig(i, f, !stack.checked(i)));
        if let Some(guard) = values::frame_guard(stack, i) {
            s.push(guard);
        }
        self.save_line(&mut s);
        s.push(values::local_decls(self, f, &used));
        if region {
            stmt!(s, "int cpl_code = 0;");
        } else if !tail && self.names_ret(&f.body) {
            stmt!(s, "{} cpl_ret{{}};", &self.names[&f.ret]);
        }
        s.push(values::releases(f, &used));
        s.push(body);
        stmt!(s, "}}");
        s
    }
}

/// The locals `f`'s body names: the rest are never declared or released.
fn used_locals(f: &Func<CTy>) -> BTreeSet<usize> {
    let mut used = BTreeSet::new();
    cpl_ir::ir::visit_places(&mut f.body.clone(), &mut |p| {
        if let Place::Local(l) = p {
            used.insert(*l);
        }
    });
    used
}

impl Emit<'_> {
    /// Whether printing `b` names `cpl_ret`: a region it calls hands a `return` back through it.
    fn names_ret(&self, b: &[Stmt<CTy>]) -> bool {
        b.iter().any(|s| match s {
            Stmt::Region {
                target: Target::Inst(f),
                body,
                ..
            } => !(self.tail[*f] && !regions::leaves(body, false)),
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => self.names_ret(x) || self.names_ret(y),
            Stmt::Switch(_, arms) => arms.iter().any(|a| self.names_ret(a)),
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Region { .. }
            | Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => false,
        })
    }
}
