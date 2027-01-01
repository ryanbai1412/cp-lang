//! A value must have a finite size. A closure that captures a function value whose set
//! contains that closure does not.
use cpl_ir::prog::{CTy, Growth, Program};

/// Reports, once, a value type that holds itself through function values.
pub(crate) fn check_finite(p: &mut Program) {
    let mut bad = None;
    for f in &p.insts {
        for t in &f.locals {
            visit(p, t, &mut Vec::new(), &mut bad);
        }
    }
    for t in &p.globals {
        visit(p, t, &mut Vec::new(), &mut bad);
    }
    if let Some(growth) = bad {
        p.growth.push(growth);
    }
}

fn visit(p: &Program, t: &CTy, stack: &mut Vec<CTy>, bad: &mut Option<Growth>) {
    if bad.is_some() {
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
        CTy::Packed(_) | CTy::Range(..) | CTy::RangeTo(..) | CTy::Const(..) => Vec::new(),
    };
    if stack.contains(t) {
        let at = stack.iter().rev().find_map(|t| {
            let CTy::Clo(k) = t else { return None };
            p.insts[p.index[k.as_ref()]].sites.get(1).cloned()
        });
        *bad = Some(Growth::Capture { at });
        return;
    }
    stack.push(t.clone());
    for c in &inner {
        visit(p, c, stack, bad);
    }
    stack.pop();
}
