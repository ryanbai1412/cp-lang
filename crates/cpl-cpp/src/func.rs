//! One fn's C++: its signature, then the locals its body names, then the body. The body is
//! printed first so a local or `cpl_ret` the body never names is never declared.
use super::*;
use cpl_ir::run::Stack;
use std::ops::Range;

impl C {
    /// A condition, return value or assignment RHS needs no outer
    /// parentheses unless they protect a comma or group only part of it.
    pub(super) fn delimited(mut self) -> Self {
        let [Tok::Punct(left), inner @ .., Tok::Punct(right)] = self.0.as_slice() else {
            return self;
        };
        if left != "(" || right != ")" {
            return self;
        }
        let mut depth = 0;
        for token in inner {
            if let Tok::Punct(p) = token {
                if depth == 0 && (p == ")" || p == ",") {
                    return self;
                }
                if p == "(" {
                    depth += 1;
                } else if p == ")" {
                    depth -= 1;
                }
            }
        }
        self.0.pop();
        self.0.remove(0);
        self
    }
}

#[test]
fn delimited_operands_keep_subexpressions_and_commas_grouped() {
    for (before, after) in [
        ("(a < b)", "a < b"),
        ("(!pred(a, b))", "!pred(a, b)"),
        ("((a + b) * c)", "(a + b) * c"),
        ("(a < b) && (c < d)", "(a < b) && (c < d)"),
        ("(int)(x)", "(int)(x)"),
        ("(a, b)", "(a, b)"),
    ] {
        assert_eq!(C::from(before).delimited(), C::from(after));
    }
}

/// As we print each block, record the token interval where a binding
/// or a whole assignment could declare its local. Everything after that
/// statement in its block runs after it, so the block can own the local. Check it against all uses once the body is
/// complete, including other arms and code after the block.
#[derive(Default)]
pub(super) struct Locals {
    pub(super) label: usize,
    pub(super) pending: Vec<(usize, Range<usize>)>,
    bindings: BTreeMap<usize, (Range<usize>, usize)>,
    regions: BTreeMap<usize, Range<usize>>,
}

impl Locals {
    /// The first assignment in a block may declare the local. A later
    /// one in the same block only stores to it. An enclosing block ends
    /// after its children, so its candidate replaces theirs.
    pub(super) fn end_block(&mut self, base: usize, end: usize) {
        let mut first = BTreeSet::new();
        for (l, init) in self.pending.drain(base..) {
            if first.insert(l) {
                self.bindings.insert(l, (init.start..end, init.end));
            }
        }
    }

    pub(super) fn region(&mut self, var: usize, scope: Range<usize>) {
        self.regions.insert(var, scope);
    }

    pub(super) fn bind(&mut self, l: usize, rhs: C, s: &mut C) {
        let start = s.0.len();
        let declare = !rhs.0.contains(&Tok::Name(Name::Local(l)));
        stmt!(s, "{} = {};", Name::Local(l), rhs);
        if declare {
            self.pending.push((l, start..s.0.len()));
        }
    }

    /// Keep a declaration site only if every occurrence of that name
    /// lies in its scope. Region items already have a declaration (a
    /// lambda parameter or a reference in the lender's block).
    fn declarations<'t>(
        mut self,
        body: &mut C,
        params: &[(usize, Mode)],
        pinned: BTreeSet<usize>,
        ty: impl Fn(usize) -> &'t C,
    ) -> BTreeSet<usize> {
        let mut upfront = BTreeSet::new();
        for (i, token) in body.0.iter().enumerate() {
            if let Tok::Name(Name::Local(l)) = token {
                upfront.insert(*l);
                if self
                    .bindings
                    .get(l)
                    .is_some_and(|(scope, _)| !scope.contains(&i))
                {
                    self.bindings.remove(l);
                }
                if self.regions.get(l).is_some_and(|scope| !scope.contains(&i)) {
                    self.regions.remove(l);
                }
            }
        }
        for l in self
            .regions
            .keys()
            .copied()
            .chain(params.iter().map(|p| p.0))
        {
            upfront.remove(&l);
        }
        let mut insert = BTreeMap::new();
        for (l, (scope, end)) in self.bindings {
            if !pinned.contains(&l) && upfront.remove(&l) {
                insert.insert(scope.start, (ty(l), end));
            }
        }
        let mut out = C::default();
        // In C++ each declarator still initializes in order, with its
        // own full-expression. Join only adjacent bindings. A pointer's
        // star belongs to its name, so it cannot share the type prefix.
        let mut previous = None;
        for (i, token) in body.0.drain(..).enumerate() {
            if let Some((ty, end)) = insert.remove(&i) {
                if previous == Some((ty, i)) && ty.0.len() == 1 {
                    let [.., Tok::Punct(separator), Tok::Nl] = out.0.as_mut_slice() else {
                        unreachable!("a binding ends with a statement separator")
                    };
                    debug_assert_eq!(separator, ";");
                    *separator = ",".into();
                } else {
                    out.push(ty);
                }
                previous = Some((ty, end));
            }
            out.0.push(token);
        }
        *body = out;
        upfront
    }
}

impl<'a> Emit<'a> {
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

    pub(crate) fn func(&self, i: usize, f: &'a Func<CTy>, stack: &Stack, hints: bool) -> C {
        self.enter(f);
        let tail = self.tail[i];
        let region = f.region.is_some() && !tail;
        let ctx = Ctx {
            inner: Inner::None,
            in_lambda: false,
            fn_region: region,
        };
        let mut body = C::default();
        // A lender in `tail` returns the cell its last statement lends.
        let n = f.body.len() - usize::from(tail);
        let mut locals = Locals::default();
        self.block(&f.body[..n], &mut body, &mut locals, ctx);
        // Direct yields return the callback result immediately. Only a
        // nested callback or lender needs a slot to carry it out.
        let needs_code = region
            && body
                .0
                .iter()
                .any(|t| matches!(t, Tok::Word(w) if w == "cpl_code"));
        // A plain fn whose last statement returns has no end to fall off.
        let returned = !tail && !region && matches!(f.body.last(), Some(Stmt::Return(_)));
        if let (true, Some(Stmt::LendOut(p))) = (tail, f.body.last()) {
            stmt!(body, "return {};", self.place(p));
        } else if needs_code {
            stmt!(body, "return cpl_code;");
        } else if region {
            stmt!(body, "return 0;");
        } else if returned {
        } else if f.ret == CTy::Unit {
            stmt!(body, "return {{}};");
        } else {
            stmt!(body, "__builtin_unreachable();");
        }
        // Release guards run outside the body, and a stored pointer can
        // outlive its block even if the last direct use is inside it.
        let mut pinned = BTreeSet::from_iter(f.drops.iter().copied());
        visit_exprs(&f.body, &mut |e| {
            if let EK::AddrOf(p) | EK::Lent(p) = &e.kind {
                pinned.extend(p.local());
            }
        });
        let upfront =
            locals.declarations(&mut body, &f.params, pinned, |l| &self.names[&f.locals[l]]);
        let mut s = C(vec![Tok::Comment(f.name.clone())]);
        // A hint lets GCC budget more for ordinary helper calls. Templated
        // generators already specialize for each callback.
        if hints && !region && !self.calls.recursive[i] {
            s.push("inline");
        }
        stmt!(s, "{} {{", self.sig(i, f));
        if let Some(guard) = values::frame_guard(stack, i) {
            s.push(guard);
        }
        self.save_line(&mut s);
        s.push(values::local_decls(self, f, &upfront));
        if needs_code {
            stmt!(s, "int cpl_code = 0;");
        } else if body
            .0
            .iter()
            .any(|t| matches!(t,Tok::Word(w) if w=="cpl_ret"))
        {
            stmt!(s, "{} cpl_ret{{}};", &self.names[&f.ret]);
        }
        s.push(values::releases(f, &upfront));
        if let Some(cpp) = &f.cpp {
            foreign_body(&mut s, f, &cpp.text, &cpp.lists);
        } else {
            s.push(body);
        }
        stmt!(s, "}}");
        s
    }
}

fn foreign_body(out: &mut C, f: &Func<CTy>, text: &str, lists: &[usize]) {
    // Keep source identifiers inside a separate scope so parameter names cannot
    // capture a generated local or a global with the same spelling.
    let mut params = Vec::new();
    let mut args = Vec::new();
    for (l, _) in &f.params {
        let local = Name::Local(*l);
        let name = &f.names[*l];
        if name.is_empty() {
            continue;
        }
        params.push(c!("auto&& {}", name.as_str()));
        if lists.contains(l) {
            let buf = Name::Field(0);
            let lo = Name::Field(1);
            let hi = Name::Field(2);
            args.push(c!(
                "[](auto p, auto lo, auto hi) {{
                            struct View {{
                                decltype(p) a, b;
                                auto begin() const {{ return a; }}
                                auto end() const {{ return b; }}
                            }};
                            return View{{p+lo, p+hi}};
                        }}({}.{}.p, {}.{}, {}.{})",
                local,
                buf,
                local,
                lo,
                local,
                hi
            ));
        } else {
            args.push(local.into());
        }
    }
    let returns = if f.ret == CTy::Unit { "" } else { "return" };
    out.push(c!("{} ([]({}) {{", returns, joined(&params, ",")));
    out.0.push(Tok::Lit(format!("\n{}\n", text)));
    stmt!(out, "}})({});", joined(&args, ","));
    if f.ret == CTy::Unit {
        stmt!(out, "return {{}};");
    }
}

#[test]
fn adjacent_bindings_share_their_type_in_evaluation_order() {
    let mut locals = Locals::default();
    let mut body = C::default();
    let [a, b, p, q, c] = [0, 1, 2, 3, 4].map(Name::Local);
    locals.bind(0, "next()".into(), &mut body);
    locals.bind(1, c!("{} + next()", a), &mut body);
    locals.bind(2, c!("&{}", a), &mut body);
    locals.bind(3, c!("&{}", b), &mut body);
    stmt!(body, "work();");
    locals.bind(4, "next()".into(), &mut body);
    locals.end_block(0, body.0.len());
    let int = C::from("int");
    let ptr = C::from("int*");
    let upfront = locals.declarations(&mut body, &[], BTreeSet::new(), |l| {
        if matches!(l, 2 | 3) {
            &ptr
        } else {
            &int
        }
    });
    assert!(upfront.is_empty());
    let mut expected = C::default();
    stmt!(expected, "int {} = next(),", a);
    stmt!(expected, "{} = {} + next();", b, a);
    stmt!(expected, "int* {} = &{};", p, a);
    stmt!(expected, "int* {} = &{};", q, b);
    stmt!(expected, "work();");
    stmt!(expected, "int {} = next();", c);
    assert_eq!(body, expected);
}

#[test]
fn only_declare_locals_whose_whole_lifetime_fits_the_block() {
    let mut locals = Locals::default();
    let mut body = C::default();
    let [outer, inner, item, shared, owner, param, prior] = [0, 1, 2, 3, 4, 5, 6].map(Name::Local);
    locals.bind(0, "1".into(), &mut body);
    stmt!(body, "if ({}) {{", outer);
    let base = locals.pending.len();
    locals.bind(1, outer.into(), &mut body);
    let start = body.0.len();
    stmt!(body, "int& {} = {};", item, inner);
    locals.region(2, start..body.0.len());
    locals.bind(3, inner.into(), &mut body);
    locals.bind(4, "0".into(), &mut body);
    locals.bind(5, "0".into(), &mut body);
    locals.bind(6, prior.into(), &mut body);
    locals.end_block(base, body.0.len());
    stmt!(body, "}} return {};", shared);
    locals.end_block(0, body.0.len());
    let int = C::from("int");
    let upfront = locals.declarations(&mut body, &[(5, Mode::Read)], BTreeSet::from([4]), |_| &int);
    assert_eq!(upfront, BTreeSet::from([3, 4, 6]));
    let mut expected = C::default();
    stmt!(expected, "int {} = 1;", outer);
    stmt!(expected, "if ({}) {{", outer);
    stmt!(expected, "int {} = {};", inner, outer);
    stmt!(expected, "int& {} = {};", item, inner);
    stmt!(expected, "{} = {};", shared, inner);
    stmt!(expected, "{} = 0;", owner);
    stmt!(expected, "{} = 0;", param);
    stmt!(expected, "{} = {};", prior, prior);
    stmt!(expected, "}} return {};", shared);
    assert_eq!(body, expected);
}

#[test]
fn the_first_assignment_in_the_outermost_fitting_block_declares_the_local() {
    let mut locals = Locals::default();
    let mut body = C::default();
    let [twice, nested, carried] = [0, 1, 2].map(Name::Local);
    stmt!(body, "for (;;) {{");
    let base = locals.pending.len();
    stmt!(body, "use({});", carried);
    locals.bind(2, "next()".into(), &mut body);
    locals.bind(0, "1".into(), &mut body);
    locals.bind(1, "0".into(), &mut body);
    stmt!(body, "if ({}) {{", twice);
    let arm = locals.pending.len();
    locals.bind(1, "1".into(), &mut body);
    locals.bind(0, nested.into(), &mut body);
    locals.end_block(arm, body.0.len());
    stmt!(body, "}}");
    locals.bind(0, nested.into(), &mut body);
    locals.end_block(base, body.0.len());
    stmt!(body, "}}");
    locals.end_block(0, body.0.len());
    let int = C::from("int");
    let upfront = locals.declarations(&mut body, &[], BTreeSet::new(), |_| &int);
    // The next turn reads the carried value before this turn's assignment.
    assert_eq!(upfront, BTreeSet::from([2]));
    let mut expected = C::default();
    stmt!(expected, "for (;;) {{");
    stmt!(expected, "use({});", carried);
    stmt!(expected, "{} = next();", carried);
    stmt!(expected, "int {} = 1,", twice);
    stmt!(expected, "{} = 0;", nested);
    stmt!(expected, "if ({}) {{", twice);
    stmt!(expected, "{} = 1;", nested);
    stmt!(expected, "{} = {};", twice, nested);
    stmt!(expected, "}}");
    stmt!(expected, "{} = {};", twice, nested);
    stmt!(expected, "}}");
    assert_eq!(body, expected);
}
