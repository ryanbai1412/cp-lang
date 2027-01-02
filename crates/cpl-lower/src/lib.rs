//! Contract 4: typed tree -> generic IR. No inference, no solver, no lookup:
//! everything it needs is on the typed tree.
//!
//! What each module lowers: `expr` (the one match over expressions) hands each family to
//! `place`, `call`, `structs`, `ops`, `positions`, `control` or `lambda`; `stmt` (the one
//! match over statements) to `control`, `cases` or `region`. `frame` holds the state, by how
//! long it lives; `captures`, `cond`, `doms`, `intrinsic`, `konst` and `show` serve them.
mod call;
mod captures;
mod cases;
mod cond;
mod control;
mod doms;
mod expr;
mod frame;
mod intrinsic;
mod konst;
mod lambda;
mod ops;
mod place;
mod positions;
mod region;
mod show;
mod stmt;
mod structs;

use call::TraitCall;
use control::{finish, returned};
use cpl_base::build::{CheckName, Checks, Keeps};
use cpl_base::ids::{FileId, ItemId, SourceId, Span};
use cpl_base::ops::{BinOp, CmpOp};
use cpl_base::unbuilt::Unbuilt;
use cpl_check::*;
use cpl_ir::ir::ends;
use cpl_ir::ir::*;
use cpl_items::decls::SelfMode;
use cpl_items::diag::Msg;
use cpl_items::views::Signatures;
use cpl_ty::intr::*;
use cpl_ty::ty::*;
pub use doms::lowered_dom;
use expr::at;
use frame::{fresh_sites, global_decls, lw, Body, Frame, Head, Lw, Named};
pub use konst::lower_const;
use lambda::Cap;
use region::Region;
use show::shown_name;
use std::collections::{BTreeMap, BTreeSet};

/// Struct `s`'s fields as declared, the constants in them worked out by `values` (decision
/// 688): link asks each struct's by its id.
pub fn fields(d: &dyn cpl_items::views::Items, values: &dyn Consts, s: StructId) -> Vec<Ty> {
    (d.s(s).fields.iter())
        .map(|(_, t)| cpl_check::settled(values, t))
        .collect()
}

/// The top level's answer lowered: its body is `main`, its locals the globals.
/// What it gives sets and the domains it declares are the top answer's, which link reads as
/// it reads every body's.
pub fn lower(d: &dyn LowerInputs, top: &BodyAnswer, keeps: Keeps, values: &dyn Consts) -> Lowered {
    let mut funcs: BTreeMap<FuncKey, Func<Ty>> = BTreeMap::new();
    let rows = &top.typed.locals;
    let main = top.stmts();
    let lambdas: BTreeMap<LambdaId, LambdaInfo> = top.lambdas.iter().cloned().collect();
    let checked = |f: FnId| cpl_check::has_body(d, f);
    let tys: Vec<Ty> = rows.iter().map(|g| g.ty.clone()).collect();
    let v = ItemIn {
        items: d,
        facts: d,
        globals: &tys,
        rows,
        checked: &checked,
        lambdas: &lambdas,
        keeps,
    };
    let mut lw = lw(&v);
    let mut body = Vec::new();
    // A keyed `@memo` fn at top level: a lambda in its body rebuilds it from its group's reads.
    lw.lift.group_free.extend(group_free(&lambdas, true, main));
    main.iter().for_each(|s| lw.stmt(s, &mut body));
    let main = lw.take_frame().into_func(
        &lw.body,
        lw.rows,
        Head::unit(
            FuncKey::Main,
            "main".into(),
            "top level".into(),
            body,
            Named::Around,
        ),
    );
    funcs.insert(FuncKey::Main, main);
    if let Some(c) = lw.out.case.take() {
        funcs.insert(FuncKey::Case, c);
    }
    funcs.extend(
        intrinsic::value_intrinsics(&mut lw)
            .into_iter()
            .map(|f| (f.key.clone(), f)),
    );
    for f in lw.out.lambdas.drain(..) {
        funcs.insert(f.key.clone(), f);
    }
    let globals = global_decls(lw.globals, rows);
    let order: &dyn Signatures = d;
    let mut keys: Vec<FuncKey> = funcs.keys().cloned().collect();
    cpl_ir::order::sort_in(&mut keys, order);
    let funcs = keys.iter().filter_map(|k| funcs.remove(k)).collect();
    let reaches = lw.asked;
    Lowered {
        reaches,
        lambda_locals: lw.out.lambda_locals,
        ..verified(d, values, funcs, lw.out.errors, globals)
    }
}

/// The top level's fns, in IR order, with what verifying them as generic IR found.
fn verified(
    d: &dyn LowerInputs,
    values: &dyn Consts,
    funcs: Vec<Func<Ty>>,
    mut errors: Vec<Msg>,
    globals: Vec<GlobalDecl<Ty>>,
) -> Lowered {
    // Generic IR is verified as lowered, before any later layer marks it (contract 3).
    use cpl_ir::verify::{self, Stage};
    let order: &dyn cpl_items::views::Signatures = d;
    let bad = verify::all(funcs.iter(), Stage::Generic, &[], globals.len());
    let mut ss: Vec<StructId> = d.struct_ids();
    cpl_ir::order::sort_in(&mut ss, order);
    // A field whose constant failed was said there (`const P = f()` that reads `P` itself).
    let said = |s: &StructId| (d.s(*s).fields.iter()).any(|(_, t)| failed_const(values, t));
    let laid: Vec<Vec<Ty>> = (ss.iter().filter(|s| !said(s)))
        .map(|s| fields(d, values, *s))
        .collect();
    let fields = verify::fields(laid.iter());
    errors.extend(bad);
    errors.extend(fields);
    Lowered {
        funcs,
        errors,
        globals,
        lambda_locals: BTreeMap::new(),
        reaches: Checks::NONE,
    }
}

/// Whether a constant argument in `t` failed to work out, with its own diagnostic.
fn failed_const(values: &dyn Consts, t: &Ty) -> bool {
    if let Ty::Const(ConstArg::At(at)) = t {
        return matches!(values.value(at.clone()), Err(ConstError::Failed(_)));
    }
    if let Ty::Struct(_, ts, _) = t {
        return ts.iter().any(|t| failed_const(values, t));
    }
    if let Ty::Raw(t) | Ty::Ref(t) | Ty::Lent(t) | Ty::Mut(t) | Ty::Lends(t) = t {
        return failed_const(values, t);
    }
    false
}

/// What lowering reads of the declarations: the items a body names and each fn's facts.
pub trait LowerInputs: Signatures + cpl_items::views::FnFacts {}
impl<T: Signatures + cpl_items::views::FnFacts + ?Sized> LowerInputs for T {}

/// What lowering one body reads beyond the body, each answered by its key: the items it names,
/// the globals' types as the top level left them, which fns have a checked body, the
/// lambdas it owns and the checks kept where it is, relative to the build.
pub struct ItemIn<'a> {
    pub items: &'a dyn Signatures,
    pub facts: &'a dyn cpl_items::views::FnFacts,
    pub globals: &'a [Ty],
    pub rows: &'a [Local],
    pub checked: &'a dyn Fn(FnId) -> bool,
    pub lambdas: &'a BTreeMap<LambdaId, LambdaInfo>,
    pub keeps: Keeps,
}

/// One body lowered as `key`: its fn, the lambdas it makes and the intrinsic fns it names as
/// values, each keyed for link to merge, with lowering's errors. The top level's is `main`,
/// the case fn and what they make, in IR order, with the globals.
#[derive(Clone, Debug, PartialEq)]
pub struct Lowered {
    /// Bindings that moved to a lifted frame, by the checker's slot.
    /// Domain rows are read later, only when link reaches this body.
    lambda_locals: BTreeMap<VarRef, (LambdaId, usize)>,
    pub funcs: Vec<Func<Ty>>,
    pub errors: Vec<Msg>,
    /// The top level's globals, by `GlobalId`: each one's type and its binding's facts. None
    /// for a fn body, whose locals are its fn's.
    pub globals: Vec<GlobalDecl<Ty>>,
    /// The checks its code asks about, whether kept or not: what a caller's `uses checks`
    /// setting can change in it (R09.1.3).
    pub reaches: Checks,
}

/// Body `tf` of `g` lowered as `key` (`Decl(g)`, or `Ctx(g, copy)` for the copy an instance
/// check answered, R08.2.13).
pub fn lower_copy(v: &ItemIn, key: FuncKey, g: FnId, tf: &TypedFn) -> Lowered {
    let mut lw = lw(v);
    let (items, facts) = (v.items, v.facts);
    let fd = items.f(g);
    start(&mut lw, key.clone(), &fd.item, tf);
    lw.body.made =
        matches!(fd.owner, Some(cpl_items::decls::Owner::Impl(k)) if items.imp(k).derived);
    let mut params = Vec::new();
    if let Some(s) = tf.self_local {
        let m = fd.self_mode == SelfMode::Mut || facts.writes_cache(g);
        params.push((s, Mode::of(m, fd.self_owned)));
    }
    for (k, (p, pd)) in tf.params.iter().zip(&fd.params).enumerate() {
        let passed = tf.passed.binary_search(&k).is_ok();
        params.push((*p, Mode::of(pd.mutable || passed, pd.owned && !passed)));
    }
    for (l, m) in &params {
        if m.lent() {
            lw.body.var_locals[*l] = true;
        }
    }
    let body = finish(&mut lw, tf);
    let mut said = std::mem::take(&mut lw.out.errors);
    let fast = fd.fast.as_deref().map(|n| {
        cpl_ir::ops::Intrinsic::named(n)
            .and_then(cpl_ir::ops::Intrinsic::op)
            .unwrap_or_else(|| {
                let name = n.to_string();
                lw.refuse_item(Unbuilt::Intrinsic { name }, g);
                Intr::RawGet
            })
    });
    let mut func = lw.take_frame().into_func(
        &lw.body,
        lw.rows,
        Head {
            params,
            ret: tf.ret.clone(),
            region: (tf.region.clone())
                .map(|(cell, t)| (Hands::of(cell, fd.lends.is_some(), items.steers(g)), t)),
            written: written(&fd.span),
            fast,
            ..Head::unit(
                key,
                fd.name.clone(),
                shown_name(items, fd),
                body,
                Named::Own,
            )
        },
    );
    func.cpp.clone_from(&tf.cpp);
    said.append(&mut lw.out.errors);
    let mut funcs = vec![func];
    funcs.extend(intrinsic::value_intrinsics(&mut lw));
    funcs.append(&mut lw.out.lambdas);
    Lowered {
        funcs,
        lambda_locals: lw.out.lambda_locals,
        errors: said,
        globals: Vec::new(),
        reaches: lw.asked,
    }
}

/// Lowering of a body `tf` as `key`, written in item `off`: its locals as the check left them.
fn start(lw: &mut Lw, key: FuncKey, off: &ItemId, tf: &TypedFn) {
    let locals: Vec<Ty> = tf.locals.iter().map(|l| l.ty.clone()).collect();
    lw.scope.maker = key;
    lw.scope.off = off.clone();
    lw.f = Frame::of_body(locals.clone(), tf.ret.clone(), off);
    lw.body = Body::of_body(tf, lw.items);
}

/// Whether `at` is in the user's file (Rtrace.1).
fn written(at: &cpl_base::ids::SourceId) -> bool {
    &*at.item.module == cpl_items::modules::PROGRAM
}

impl Lowered {
    /// Whether a body lowered here reads what the program's top level binds: a global, a
    /// top-level name, a type whose range ends one, or a domain `fresh` says the top level
    /// fixes the ends of.
    pub fn reads_top(&self, fresh: &dyn Fn(&DomId) -> bool) -> bool {
        self.funcs.iter().any(|f| {
            let mut read = false;
            read_places(&f.body, &mut |p| {
                read |= matches!(
                    p,
                    Place::Global(_) | Place::Named(cpl_ty::ty::Named::Top(_))
                );
            });
            let mut tys = f.locals.iter().chain([&f.ret]);
            read || tys.any(|t| ends_top(t, fresh))
                || f.region.as_ref().is_some_and(|(_, t)| ends_top(t, fresh))
        })
    }
}

fn ends_top(t: &Ty, fresh: &dyn Fn(&DomId) -> bool) -> bool {
    let global = |e: &End| matches!(e, End::Global { .. });
    let mut found = matches!(t, Ty::RangeEnds { lo, hi, .. } if global(lo) || global(hi))
        || matches!(t, Ty::Dom(c) if fresh(c));
    t.each_part(&mut |p| {
        if let cpl_ty::walk::Part::Ty(t) = p {
            found |= ends_top(t, fresh);
        }
    });
    found
}
