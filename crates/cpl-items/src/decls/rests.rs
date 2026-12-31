//! The record forms a fn's `..rest` parameters name through aliases (R06.1.5).

use super::build::SigCx;
use super::*;
use cpl_syntax::ast::{GenericArg, Type};

pub(super) fn rest_forms(
    cx: SigCx,
    names: &View,
    f: &forms::FnForm,
) -> Vec<(Sym, crate::records::Form)> {
    let env = AliasScope {
        names,
        sub: Vec::new(),
    };
    let mut out = Vec::new();
    let sig = (f.params.iter().filter_map(|p| p.ty.as_ref())).chain(f.ret.as_ref());
    for t in sig {
        if let forms::TyForm::Written(t) = t {
            walk(cx, f, &env, t, &mut out);
        }
    }
    out
}

/// What an alias's parameters stand for while its body is walked: each one's argument,
/// with where that argument is written.
struct AliasScope<'e> {
    names: &'e View,
    sub: Vec<(Sym, (Type, &'e AliasScope<'e>))>,
}
fn bare(cx: SigCx, t: &Type) -> Option<Sym> {
    let Type::Path(p) = t else { return None };
    if p.generic_args().is_some_and(|a| a.args().next().is_some()) {
        return None;
    }
    let text: Vec<_> = p.segments().map(|s| s.text().to_string()).collect();
    cx.syms.get(&text.join("."))
}
fn walk(
    cx: SigCx,
    f: &forms::FnForm,
    env: &AliasScope,
    t: &Type,
    out: &mut Vec<(Sym, crate::records::Form)>,
) {
    match t {
        Type::Path(p) => walk_path(cx, f, env, p, out),
        Type::Record(r) => walk_record(cx, f, env, r, out),
        Type::Array(a) => {
            let dims = types(a.dims().map(|x| x.args().collect()).unwrap_or_default());
            dims.iter()
                .chain(a.elem().iter())
                .for_each(|t| walk(cx, f, env, t, out));
        }
        Type::Optional(o) => o.inner().iter().for_each(|t| walk(cx, f, env, t, out)),
        Type::Tuple(ts) => ts
            .elems()
            .iter()
            .for_each(|(_, t)| walk(cx, f, env, t, out)),
        Type::Fn(ft) => {
            ft.param().iter().for_each(|t| walk(cx, f, env, t, out));
            ft.ret()
                .and_then(|r| r.ty())
                .iter()
                .for_each(|t| walk(cx, f, env, t, out));
        }
        Type::Alphabet(_)
        | Type::DomainBinder(_)
        | Type::Range(_)
        | Type::Literal(_)
        | Type::Infer(_)
        | Type::TypeOf(_) => {}
    }
}

fn types(args: Vec<GenericArg>) -> Vec<Type> {
    (args.into_iter())
        .filter_map(|a| match a {
            GenericArg::Type(t) => Some(t),
            GenericArg::Param(_) => None,
        })
        .collect()
}

fn walk_path(
    cx: SigCx,
    f: &forms::FnForm,
    env: &AliasScope,
    p: &cpl_syntax::ast::PathType,
    out: &mut Vec<(Sym, crate::records::Form)>,
) {
    let args = types(
        p.generic_args()
            .map(|a| a.args().collect())
            .unwrap_or_default(),
    );
    args.iter().for_each(|a| walk(cx, f, env, a, out));
    let text: Vec<_> = p.segments().map(|s| s.text().to_string()).collect();
    let Some(n) = cx.syms.get(&text.join(".")) else {
        return;
    };
    if env.sub.iter().any(|(k, _)| *k == n) || f.generics.contains(&n) {
        return;
    }
    if let Some(Named::Alias(id)) = env.names.get(&n).copied() {
        let a = cx.tables.alias(id);
        let Some(ty) = cx
            .tables
            .node(&a.ty)
            .and_then(<cpl_syntax::ast::Type as cpl_syntax::ast::AstNode>::cast)
        else {
            return;
        };
        if a.generics.len() == args.len() {
            let sub = (a.generics.iter().copied())
                .zip(args.iter().map(|t| (t.clone(), env)))
                .collect();
            walk(
                cx,
                f,
                &AliasScope {
                    names: &a.names,
                    sub,
                },
                &ty,
                out,
            );
        }
    }
}

fn walk_record(
    cx: SigCx,
    f: &forms::FnForm,
    env: &AliasScope,
    r: &cpl_syntax::ast::RecordType,
    out: &mut Vec<(Sym, crate::records::Form)>,
) {
    let fields: Vec<_> = r.fields().collect();
    fields
        .iter()
        .filter_map(|x| x.ty())
        .for_each(|t| walk(cx, f, env, &t, out));
    let Some(rest) = fields.iter().find(|x| x.is_rest()) else {
        return;
    };
    let Some(mut base) = rest.ty() else { return };
    // `R`, through the aliases that pass it on.
    let mut at = env;
    let r = loop {
        let Some(n) = bare(cx, &base) else { return };
        match at.sub.iter().find(|(k, _)| *k == n).map(|(_, v)| v) {
            Some((t, outer)) => {
                base = t.clone();
                at = outer;
            }
            None => break n,
        }
    };
    let row = (f.bounds.iter().filter(|b| b.param == r)).find_map(|b| {
        let forms::TyForm::Written(Type::Record(rr)) = &b.tr else {
            return None;
        };
        (rr.fields().any(|x| x.is_rest() && x.ty().is_none())).then(|| {
            (rr.fields().filter_map(|x| x.name()))
                .map(|t| t.text().to_string())
                .collect::<Vec<_>>()
        })
    });
    let removed: Vec<String> = rest
        .removed()
        .iter()
        .map(|t| t.text().to_string())
        .collect();
    if !row.is_some_and(|row| removed.iter().all(|n| row.contains(n))) {
        return;
    }
    let prefix = (fields.iter().filter(|x| !x.is_rest()))
        .map(|x| x.name().map_or(String::new(), |t| t.text().to_string()))
        .collect();
    let form = (prefix, removed);
    if !out.iter().any(|(x, g)| *x == r && *g == form) {
        out.push((r, form));
    }
}
