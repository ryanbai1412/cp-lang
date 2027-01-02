//! The `@cache` rule on bodies as written.

use super::*;
use crate::calls::calls_in;
use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::FuncKey;
use cpl_ir::ir::Passed;

/// R05.10.12: a method holding a lend into a `@cache` field of `self` calls no fn value, which
/// could reach the struct and write the field under that lend. A rule on the body as written, so
/// it reads generic IR: an uncalled method has no instance.
pub(crate) fn cache_calls(d: &dyn Cx, funcs: &[&Func<Ty>]) -> Vec<(FuncKey, Msg)> {
    let mut fs = funcs.to_vec();
    fs.sort_by(|a, b| cpl_ir::order::Ordered::cmp_in(&a.key, &b.key, d));
    let mut out = Vec::new();
    for g in fs {
        let k = &g.key;
        let FuncKey::Decl(fid) = k else { continue };
        let (Some(s), true) = (d.method_of(*fid), d.has_receiver(*fid)) else {
            continue;
        };
        let cached = d.cached(s);
        let Some(me) = g.params.first().map(|p| p.0) else {
            continue;
        };
        let lends_cache = |p: &Place<Ty>| {
            let mut p = p;
            while let Place::Field(inner, i) = p {
                if matches!(**inner, Place::Local(l) if l == me) {
                    return cached.get(*i) == Some(&true);
                }
                p = inner;
            }
            false
        };
        let mut sites = Vec::new();
        holding(&g.body, &lends_cache, &mut sites);
        for site in sites {
            let msg = "this calls a fn value while a `@cache` field of `self` is lent: it could \
                       write the field under that lend (R05.10.12)";
            let e = Msg::at(
                g.sites[site as usize].clone(),
                Msg::verdict(codes::USED_WHILE_LENT, msg),
            );
            let e = (k.clone(), e);
            if !out.contains(&e) {
                out.push(e);
            }
        }
    }
    out
}

/// The sites of fn-value calls inside the regions of `b` that lend a place `lent` accepts.
fn holding(b: &[Stmt<Ty>], lent: &dyn Fn(&Place<Ty>) -> bool, out: &mut Vec<u32>) {
    for s in b {
        match s {
            Stmt::Walk { body, .. } => holding(body, lent, out),
            Stmt::If(_, a, b2) | Stmt::Loop(a, b2, _) => {
                holding(a, lent, out);
                holding(b2, lent, out);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| holding(a, lent, out)),
            Stmt::Region { args, body, .. } => {
                let held = args.iter().any(|a| match a {
                    Arg::Lend(p) | Arg::View(p) => lent(p),
                    Arg::Value(Passed(
                        _,
                        Expr {
                            kind: EK::Pass(p, ..),
                            ..
                        },
                    )) => lent(p),
                    Arg::Value(_) => false,
                });
                if held {
                    calls_in(body, &mut |t, c| match (t, c) {
                        (_, Some(c)) => out.push(c.site),
                        (Target::Value(v), None) => out.push(v.site),
                        (_, None) => {}
                    });
                } else {
                    holding(body, lent, out);
                }
            }
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Yield(_)
            | Stmt::Fact(_)
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Event(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::LendOut(_)
            | Stmt::Drop(_) => {}
        }
    }
}
