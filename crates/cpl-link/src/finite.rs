//! A value must have a finite size. A closure that captures a function value whose set
//! contains that closure does not.
use cpl_base::msg::Msg;
use cpl_ir::prog::{CTy, Program};

/// Reports, once, a value type that holds itself through function values.
pub(crate) fn check_finite(p: &mut Program) {
    let mut bad = false;
    for f in &p.insts {
        for t in &f.locals {
            visit(p, t, &mut Vec::new(), &mut bad);
        }
    }
    for t in &p.globals {
        visit(p, t, &mut Vec::new(), &mut bad);
    }
    if bad {
        p.errors.push(Msg::internal("a function value captures a function value that can hold itself, so it has no fixed size; keep the steps in a list and apply them in a loop"));
    }
}

fn visit(p: &Program, t: &CTy, stack: &mut Vec<CTy>, bad: &mut bool) {
    if *bad {
        return;
    }
    let inner: Vec<CTy> = match t {
        CTy::Int
        | CTy::Bool
        | CTy::Char
        | CTy::U64
        | CTy::I128
        | CTy::F64
        | CTy::Unit
        | CTy::Raw(_)
        | CTy::Ref(_)
        | CTy::Lent(_)
        | CTy::Dom(_)
        | CTy::Error => return,
        CTy::Struct(..) => p.parts(t),
        CTy::Fn(_, _, ms) => (ms.iter()).map(|k| CTy::Clo(Box::new(k.clone()))).collect(),
        CTy::Clo(k) => p.captures(k).into_iter().collect(),
        CTy::Range(..) | CTy::RangeTo(..) | CTy::Const(..) => Vec::new(),
    };
    if stack.contains(t) {
        *bad = true;
        return;
    }
    stack.push(t.clone());
    for c in &inner {
        visit(p, c, stack, bad);
    }
    stack.pop();
}
