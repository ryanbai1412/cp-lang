//! One fn's C++: its signature, then the locals its body names, then the body. The body is
//! printed first so a local or `cpl_ret` the body never names is never declared.
use super::*;
use cpl_ir::run::Stack;

/// Only a first binding in the outer block can double as a declaration.
/// It precedes all uses, and every goto and its target lie inside one loop.
/// Parameters already exist and the release guard needs owners up front.
#[derive(Default)]
pub(super) struct Locals {
    upfront: BTreeSet<usize>,
    inline: BTreeSet<usize>,
    needs_return_slot: bool,
}

impl Locals {
    pub(super) fn observe(&mut self, statement: &[Tok]) {
        for t in statement {
            if let Tok::Name(Name::Local(l)) = t {
                if !self.inline.contains(l) {
                    self.upfront.insert(*l);
                }
            } else if matches!(t, Tok::Word(w) if w == "cpl_ret") {
                self.needs_return_slot = true;
            }
        }
    }

    fn declare(&mut self, l: usize, rhs: &C, drops: &[usize]) -> bool {
        !self.upfront.contains(&l)
            && !drops.contains(&l)
            && !rhs.0.contains(&Tok::Name(Name::Local(l)))
            && self.inline.insert(l)
    }
}

impl<'a> Emit<'a> {
    pub(super) fn binding(&self, l: usize, rhs: C, s: &mut C, locals: Option<&mut Locals>) {
        if locals.is_some_and(|ls| ls.declare(l, &rhs, self.drops.get())) {
            s.push(&self.names[&self.locals.get()[l]]);
        }
        stmt!(s, "{} = {};", Name::Local(l), rhs);
    }

    /// C++ evaluates just the selected operand. Keep separate blocks when
    /// either arm needs a diagnostic line or a second statement (e.g. a drop).
    pub(super) fn selection(
        &self,
        test: &Expr<CTy>,
        yes: &[Stmt<CTy>],
        no: &[Stmt<CTy>],
    ) -> Option<(usize, C)> {
        fn value(st: &Stmt<CTy>) -> Option<(usize, &Expr<CTy>)> {
            let (Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e)) = st else {
                return None;
            };
            Some((*l, e))
        }
        let ([a], [b]) = (yes, no) else { return None };
        let (l, x) = value(a)?;
        let (r, y) = value(b)?;
        if l != r
            || x.ty == CTy::Unit
            || x.ty != y.ty
            || self.statement_line(a) != 0
            || self.statement_line(b) != 0
        {
            return None;
        }
        Some((
            l,
            c!(
                "{} ? {} : {}",
                self.expr(test),
                self.bound(l, x),
                self.bound(l, y)
            ),
        ))
    }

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
        let mut locals = Locals {
            inline: f.params.iter().map(|(l, _)| *l).collect(),
            ..Locals::default()
        };
        self.print_block(&f.body[..n], &mut body, &mut label, ctx, Some(&mut locals));
        // A plain fn whose last statement returns has no end to fall off.
        let returned = !tail && !region && matches!(f.body.last(), Some(Stmt::Return(_)));
        let end = body.0.len();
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
        locals.observe(&body.0[end..]);
        let mut s = C(vec![Tok::Comment(f.name.clone())]);
        stmt!(s, "{} {{", self.sig(i, f, !stack.checked(i)));
        if let Some(guard) = values::frame_guard(stack, i) {
            s.push(guard);
        }
        self.save_line(&mut s);
        s.push(values::local_decls(self, f, &locals.upfront));
        if region {
            stmt!(s, "int cpl_code = 0;");
        } else if locals.needs_return_slot {
            stmt!(s, "{} cpl_ret{{}};", &self.names[&f.ret]);
        }
        s.push(values::releases(f, &locals.upfront));
        s.push(body);
        stmt!(s, "}}");
        s
    }
}

#[test]
fn a_binding_can_only_declare_a_fresh_slot_outside_the_release_guard() {
    let mut locals = Locals::default();
    locals.observe(&c!("if (x) {{ {} = 1; }}", Name::Local(0)).0);
    let rhs = c!("{}", Name::Local(1));
    assert!(!locals.declare(0, &rhs, &[]));
    assert!(!locals.declare(1, &rhs, &[]));
    assert!(!locals.declare(2, &rhs, &[2]));
    assert!(locals.declare(3, &rhs, &[]));
    locals.observe(&c!("{} = {};", Name::Local(3), rhs).0);
    assert!(!locals.declare(3, &c!("0"), &[]));
    assert_eq!(locals.upfront, BTreeSet::from([0, 1]));
}
