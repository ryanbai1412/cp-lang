//! The runs of keys a fn's result names, `-> [keys]T` or `-> [s.keys]T` (R04b.1.5): the
//! table the fn's body builds over one, and the per-call domain each call reads it as. Each
//! helper takes only what it reads; the steps that bind or declare stay at the call and body.

use super::*;
use cpl_next_ir::ty::RECEIVER;
use cpl_next_syntax::SyntaxToken;
use std::collections::BTreeSet;

pub(super) use super::ResultRun as ArgRun;

/// A variable, and the member of it an argument reads, as `s.keys`.
pub(super) type Place = (VarRef, Option<Box<str>>);

/// The runs `t` names, each once.
pub(super) fn named(t: &Ty) -> Vec<ArgRun> {
    let mut out = BTreeSet::new();
    arg_ranges_in(t, &mut out);
    out.into_iter().collect()
}

fn arg_ranges_in(t: &Ty, out: &mut BTreeSet<ArgRun>) {
    match t {
        Ty::ArgRange(i, m) => {
            out.insert((*i, m.clone()));
        }
        Ty::Struct(_, ts, _) => ts.iter().for_each(|t| arg_ranges_in(t, out)),
        Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) => arg_ranges_in(e, out),
        Ty::Fn(ps, r, _) => ps.iter().chain([&**r]).for_each(|t| arg_ranges_in(t, out)),
        _ => {}
    }
}

/// `t` with each `Ty::ArgRange` the type `d` gives its run.
pub(super) fn with_arg_ranges(t: &Ty, d: &dyn Fn(&ArgRun) -> Option<Ty>) -> Ty {
    let go = |t: &Ty| with_arg_ranges(t, d);
    match t {
        Ty::ArgRange(i, m) => d(&(*i, m.clone())).unwrap_or(Ty::Error),
        Ty::Struct(s, ts, ss) => Ty::Struct(*s, ts.iter().map(go).collect(), ss.clone()),
        Ty::Raw(e) => Ty::Raw(Box::new(go(e))),
        Ty::Ref(e) => Ty::Ref(Box::new(go(e))),
        Ty::Lent(e) => Ty::Lent(Box::new(go(e))),
        Ty::Fn(ps, r, set) => Ty::Fn(ps.iter().map(go).collect(), Box::new(go(r)), set.clone()),
        _ => t.clone(),
    }
}

/// `[w]` or `[w.m]`: the name and member a table's index type writes.
pub(super) fn run_path(ix: &next::Type) -> Option<(String, Option<String>)> {
    let next::Type::Path(p) = ix else {
        return None;
    };
    let segs: Vec<SyntaxToken> = p.segments().collect();
    match (&segs[..], p.generic_args()) {
        ([w], None) => Some((w.text().to_string(), None)),
        ([w, m], None) => Some((w.text().to_string(), Some(m.text().to_string()))),
        _ => None,
    }
}

/// The run of the fn's own result, `own`, that `v.m` reads: a table the body builds over it is
/// keyed by that run (R04b.1.5).
pub(super) fn own_run_of(
    own: &[(VarRef, Option<Box<str>>, ArgRun)],
    v: VarRef,
    m: Option<&str>,
) -> Option<Ty> {
    (own.iter())
        .find(|(o, om, _)| *o == v && om.as_deref() == m)
        .map(|(_, _, run)| Ty::ArgRange(run.0, run.1.clone()))
}

/// The key type of a range: `K` for `Range<K>`, where `range` is the `Range` struct.
pub(super) fn range_key(
    t: &Ty,
    range: Option<StructId>,
    shallow: &dyn Fn(&Ty) -> Ty,
) -> Option<Ty> {
    match shallow(t) {
        Ty::Struct(s, ts, _) if Some(s) == range && ts.len() == 1 => Some(ts[0].clone()),
        _ => None,
    }
}

/// The run `have` keys a table by where `want` keys it by anything else: `[s.keys]Int` where
/// `[K]Int` is wanted. The two are different tables (R04b.1.5).
pub(super) fn run_mismatch(have: &Ty, want: &Ty, shallow: &dyn Fn(&Ty) -> Ty) -> Option<Ty> {
    match (shallow(have), shallow(want)) {
        (r @ Ty::ArgRange(..), w) if r != w && !matches!(w, Ty::Var(_) | Ty::Error) => Some(r),
        (Ty::Struct(a, xs, _), Ty::Struct(b, ys, _)) if a == b && xs.len() == ys.len() => xs
            .iter()
            .zip(&ys)
            .find_map(|(x, y)| run_mismatch(x, y, shallow)),
        _ => None,
    }
}

/// E0301 for a table over the run `run` where one keyed by something else is wanted, with
/// `fix`, where the fn's result is wanted, writing that result over the run.
pub(super) fn not_key(
    want: &str,
    have: &str,
    run: &str,
    fix: Option<(cpl_next_ir::ids::SourceId, String)>,
) -> Msg {
    let mut msg = Msg::verdict(
        cpl_diag::codes::WRONG_DOMAIN,
        format!("expected `{want}`, found `{have}`: a table over the run `{run}` is keyed by its keys alone"),
    );
    if let Some((at, written)) = fix {
        msg.fixes.push(cpl_next_ir::msg::Fix {
            title: format!("write the result as `{written}`"),
            edits: vec![(at, written)],
        });
    }
    msg
}

/// The place an argument reads: a variable, or a member of one, as `s.keys`; `name_of` is a
/// fn's name.
pub(super) fn place_of(a: &TExpr, name_of: &dyn Fn(FnId) -> String) -> Option<Place> {
    let var = |r: &Option<Box<TArg>>| match r.as_deref() {
        Some(TArg::Value(TExpr {
            kind: TK::Var(v), ..
        })) => Some(*v),
        _ => None,
    };
    match &a.kind {
        TK::Var(v) => Some((*v, None)),
        TK::CallTrait { method, recv, .. } => Some((var(recv)?, Some(method.as_str().into()))),
        TK::Call { f, recv, .. } => Some((var(recv)?, Some(name_of(f.decl).into()))),
        _ => None,
    }
}

/// The run of the calling fn's own parameter that an argument at `place` gives for `run`:
/// `self_local` the receiver, `params` the parameters, in order.
pub(super) fn caller_run(
    place: Option<Place>,
    run: &ArgRun,
    self_local: Option<LocalId>,
    params: &[VarRef],
) -> Option<ArgRun> {
    let (v, m) = match (&run.1, place?) {
        (None, p) => p,
        (Some(m), (v, None)) => (v, Some(m.clone())),
        _ => return None,
    };
    let j = match self_local {
        Some(s) if VarRef::Local(s) == v => RECEIVER,
        _ => params.iter().position(|p| *p == v)?,
    };
    Some((j, m))
}

/// The key `K` of an `[K]T`, and a list's, `Int` (R04.8.11): what a table over exactly its keys
/// is keyed by (R04b.4.2).
pub(super) fn keyed_by(t: &Ty, array: Option<StructId>, list: Option<StructId>) -> Option<Ty> {
    match t {
        Ty::Struct(a, ts, _) if Some(*a) == array && ts.len() == 2 => Some(ts[0].clone()),
        Ty::Struct(l, ..) if Some(*l) == list => Some(Ty::Int),
        _ => None,
    }
}
