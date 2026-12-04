//! Contract 4: typed tree -> generic IR. No inference, no solver, no lookup:
//! everything it needs is on the typed tree.
mod call;
mod captures;
mod cond;
mod doms;
mod expr;
mod frame;
mod intrinsic;
mod konst;
mod ops;
mod place;
mod positions;
mod region;
mod show;
mod structs;

use call::TraitCall;
use cpl_base::build::{CheckName, Checks};
use cpl_base::ids::Span;
use cpl_base::ids::{FileId, ItemId, SourceId};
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
pub use doms::{lowered_dom, lowered_doms};
use expr::at;
use frame::{Body, Frame, Head, Lift, Named, Out, Scope};
pub use konst::lower_const;
use show::shown_name;
use std::collections::{BTreeSet, HashMap};

struct Lw<'a> {
    items: &'a dyn Signatures,
    /// Whether a fn has a checked body of its own.
    checked: &'a dyn Fn(FnId) -> bool,
    /// The lambdas the code being lowered owns, as the checker typed them.
    infos: &'a HashMap<LambdaId, LambdaInfo>,
    /// The globals' rows as the checker bound them.
    rows: &'a [Local],
    /// Where each line of the source starts, and how many of them are std.
    lines: &'a dyn cpl_items::views::Lines,
    /// The globals' types, a lent mark added where one is bound to a value that lends.
    globals: &'a [Ty],
    out: Out,
    body: Body,
    f: Frame,
    scope: Scope,
    lift: Lift,
}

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
pub fn lower(
    d: &dyn LowerInputs,
    top: &BodyAnswer,
    checks: Checks,
    values: &dyn Consts,
    lines: &dyn cpl_items::views::Lines,
) -> Lowered {
    let mut funcs: HashMap<FuncKey, Func<Ty>> = HashMap::new();
    let rows = &top.typed.locals;
    let main = top.stmts();
    let lambdas: HashMap<LambdaId, LambdaInfo> = top.lambdas.iter().cloned().collect();
    let checked = |f: FnId| cpl_check::has_body(d, f);
    let tys: Vec<Ty> = rows.iter().map(|g| g.ty.clone()).collect();
    let v = ItemIn {
        items: d,
        facts: d,
        lines,
        globals: &tys,
        rows,
        checked: &checked,
        lambdas: &lambdas,
        checks,
    };
    let mut lw = lw(&v);
    let mut body = Vec::new();
    // A keyed `@memo` fn at top level: a lambda in its body rebuilds it from its group's reads.
    lw.lift.group_free.extend(group_free(&lambdas, true, main));
    main.iter().for_each(|s| lw.stmt(s, &mut body));
    let main = lw.take_frame().into_func(
        &lw.body,
        lw.rows,
        Head {
            key: FuncKey::Main,
            name: "main".into(),
            params: vec![],
            n_captures: 0,
            body,
            ret: Ty::Unit,
            region: None,
            line: 0,
            maker: None,
            shown: "top level".into(),
            guards: Vec::new(),
            owned_result: false,
            moving: false,
            fast: None,
            named: Named::Around,
        },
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
    let mut errors = lw.out.errors;
    let globals: Vec<GlobalDecl<Ty>> = (lw.globals.iter().cloned().zip(&top.typed.locals))
        .map(|(ty, g)| GlobalDecl {
            ty,
            row: GlobalRow {
                name: g.name.clone(),
                top: g.top,
                mutable: g.mutable,
                temp: g.temp,
                binds: g.binds,
            },
        })
        .collect();
    // Generic IR is verified as lowered, before any later layer marks it (contract 3).
    use cpl_ir::verify::{self, Stage};
    let order: &dyn cpl_items::views::Signatures = d;
    let mut keys: Vec<FuncKey> = funcs.keys().cloned().collect();
    cpl_ir::order::sort_in(&mut keys, order);
    let fs = keys.iter().map(|k| &funcs[k]);
    let bad = verify::all(fs, Stage::Generic, &[], globals.len());
    let mut ss: Vec<StructId> = d.struct_ids();
    cpl_ir::order::sort_in(&mut ss, order);
    let laid: Vec<Vec<Ty>> = ss.iter().map(|s| fields(d, values, *s)).collect();
    let fields = verify::fields(laid.iter());
    errors.extend(bad);
    errors.extend(fields);
    Lowered {
        funcs: keys.iter().filter_map(|k| funcs.remove(k)).collect(),
        errors,
        globals,
    }
}

/// What lowering reads of the declarations: the items a body names and each fn's facts.
pub trait LowerInputs: Signatures + cpl_items::views::FnFacts {}
impl<T: Signatures + cpl_items::views::FnFacts + ?Sized> LowerInputs for T {}

/// What lowering one body reads beyond the body, each answered by its key: the items it names,
/// its lines, the globals' types as the top level left them, which fns have a checked body, the
/// lambdas it owns and the checks kept where it is.
pub struct ItemIn<'a> {
    pub items: &'a dyn Signatures,
    pub facts: &'a dyn cpl_items::views::FnFacts,
    pub lines: &'a dyn cpl_items::views::Lines,
    pub globals: &'a [Ty],
    pub rows: &'a [Local],
    pub checked: &'a dyn Fn(FnId) -> bool,
    pub lambdas: &'a HashMap<LambdaId, LambdaInfo>,
    pub checks: Checks,
}

/// One body lowered as `key`: its fn, the lambdas it makes and the intrinsic fns it names as
/// values, each keyed for link to merge, with lowering's errors. The top level's is `main`,
/// the case fn and what they make, in IR order, with the globals.
#[derive(Clone, Debug, PartialEq)]
pub struct Lowered {
    pub funcs: Vec<Func<Ty>>,
    pub errors: Vec<Msg>,
    /// The top level's globals, by `GlobalId`: each one's type and its binding's facts. None
    /// for a fn body, whose locals are its fn's.
    pub globals: Vec<GlobalDecl<Ty>>,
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
    for (p, pd) in tf.params.iter().zip(&fd.params) {
        params.push((*p, Mode::of(pd.mutable, pd.owned)));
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
                lw.out.errors.push(Unbuilt::Intrinsic { name }.into());
                Intr::RawGet
            })
    });
    let func = lw.take_frame().into_func(
        &lw.body,
        lw.rows,
        Head {
            key,
            name: fd.name.clone(),
            params,
            n_captures: 0,
            body,
            ret: tf.ret.clone(),
            region: (tf.region.clone()).map(|(cell, t)| (Hands::of(cell, fd.lends.is_some()), t)),
            line: lw.lines.program_line(&fd.span),
            maker: None,
            shown: shown_name(items, fd),
            guards: Vec::new(),
            owned_result: false,
            moving: false,
            fast,
            named: Named::Own,
        },
    );
    said.append(&mut lw.out.errors);
    let mut funcs = vec![func];
    funcs.extend(intrinsic::value_intrinsics(&mut lw));
    funcs.append(&mut lw.out.lambdas);
    Lowered {
        funcs,
        errors: said,
        globals: Vec::new(),
    }
}

/// Lowering of a body `tf` as `key`, written in item `off`: its locals as the check left them.
fn start(lw: &mut Lw, key: FuncKey, off: &ItemId, tf: &TypedFn) {
    let locals: Vec<Ty> = tf.locals.iter().map(|l| l.ty.clone()).collect();
    lw.scope.maker = key;
    lw.scope.off = off.clone();
    lw.f = Frame::of_body(locals.clone(), tf.ret.clone(), off);
    // R05.10.1: a closure shares `var`s, local heap values and heap parameters with the fn around it.
    let fields = cpl_items::fields::fields(lw.items);
    lw.body = Body {
        fn_locals: locals,
        tnames: tf.locals.iter().map(|l| l.name.clone()).collect(),
        ttemps: tf.locals.iter().map(|l| l.temp).collect(),
        mut_locals: (tf.locals.iter())
            .map(|l| l.mutable || !l.ty.copied(&fields))
            .collect(),
        var_locals: tf.locals.iter().map(|l| l.mutable).collect(),
        in_main: false,
        made: false,
    };
}

/// `tf`'s body lowered, ending in the return of its value.
fn finish(lw: &mut Lw, tf: &TypedFn) -> Vec<Stmt<Ty>> {
    let mut body = Vec::new();
    let v = lw.expr(&tf.body, &mut body);
    // A body that ends in `return` or a trap has no value of its own. (The design wants a
    // "never" type here.)
    if ends(&body) {
    } else if tf.ret != Ty::Unit {
        let v = returned(&mut lw.f, v, &mut body);
        body.push(Stmt::Return(Some(v)));
    } else {
        lw.effect(v, &mut body);
    }
    body
}

/// A lowering of the code `v` is around, at the top level.
fn lw<'a>(v: &ItemIn<'a>) -> Lw<'a> {
    Lw {
        items: v.items,
        checked: v.checked,
        infos: v.lambdas,
        rows: v.rows,
        lines: v.lines,
        globals: v.globals,
        out: Out::default(),
        body: Body {
            fn_locals: Vec::new(),
            tnames: Vec::new(),
            ttemps: Vec::new(),
            mut_locals: Vec::new(),
            var_locals: Vec::new(),
            in_main: true,
            made: false,
        },
        f: Frame::new(Ty::Unit),
        scope: Scope {
            maker: FuncKey::Main,
            kept: v.checks,
            off: nowhere().item,
            guards: Vec::new(),
        },
        lift: Lift::default(),
    }
}

impl Lw<'_> {
    fn stmt(&mut self, s: &TStmt, out: &mut Vec<Stmt<Ty>>) {
        /// A value of `lo..=hi` stored at `p` is in it, however it was made (R03.1.4).
        fn held(ty: &Ty, p: Place<Ty>, out: &mut Vec<Stmt<Ty>>) {
            let &Ty::Range(lo, hi) = ty else { return };
            let x = || Expr {
                site: 0,
                kind: EK::Copy(p.clone()),
                ty: Ty::Int,
            };
            let int = |v| Expr {
                site: 0,
                kind: EK::Int(v),
                ty: Ty::Int,
            };
            for (a, b) in [(int(lo), x()), (x(), int(hi))] {
                let le = EK::Intr(Intr::Le, vec![Arg::Value(a), Arg::Value(b)], 0);
                out.push(Stmt::Fact(Expr {
                    site: 0,
                    kind: le,
                    ty: Ty::Bool,
                }));
            }
        }
        match s {
            TStmt::Let(v, e) => {
                let val = self.expr(e, out);
                let place = self.bind(*v);
                // A value that never comes (`let x: Int = todo`) leaves nothing to store.
                if ends(out) {
                    return;
                }
                match place.clone() {
                    Place::Local(l) => out.push(Stmt::Let(l, val)),
                    p => out.push(Stmt::Assign(p, val)),
                }
                held(&e.ty, place, out);
            }
            TStmt::Assign(p, e) => {
                let val = self.expr(e, out);
                let val = self.spill(val, out);
                let place = self.place(p, out);
                if ends(out) {
                    return;
                }
                out.push(Stmt::Assign(place.clone(), val));
                held(&e.ty, place, out);
            }
            TStmt::Expr(e) => {
                let v = self.expr(e, out);
                self.effect(v, out);
            }
            TStmt::While(c, b) => {
                let mut body = Vec::new();
                self.branch(c, b, &[Stmt::Break], &mut body);
                let at = self.site(b.span);
                out.push(Stmt::Loop(body, vec![], at));
            }
            TStmt::For(v, lo, hi, b) => {
                // `for i in lo..hi`: both ends are evaluated once, before the loop.
                let lov = self.expr(lo, out);
                let var = self.bind(*v);
                // The start, kept for the fact that the variable is at or after it.
                let start = match lov.kind {
                    EK::Int(_) => lov,
                    _ => {
                        let l = self.temp(Ty::Int);
                        out.push(Stmt::Let(l, lov));
                        Expr {
                            site: 0,
                            kind: EK::Copy(Place::Local(l)),
                            ty: Ty::Int,
                        }
                    }
                };
                out.push(Stmt::Assign(var.clone(), start.clone()));
                let hiv = self.expr(hi, out);
                let h = self.temp(Ty::Int);
                out.push(Stmt::Let(h, hiv));
                let read = |p: Place<Ty>| Expr {
                    site: 0,
                    kind: EK::Copy(p),
                    ty: Ty::Int,
                };
                let cond = Expr {
                    site: 0,
                    kind: EK::Intr(
                        Intr::Lt,
                        vec![
                            Arg::Value(read(var.clone())),
                            Arg::Value(read(Place::Local(h))),
                        ],
                        0,
                    ),
                    ty: Ty::Bool,
                };
                let at_start = Expr {
                    site: 0,
                    kind: EK::Intr(
                        Intr::Le,
                        vec![Arg::Value(start), Arg::Value(read(var.clone()))],
                        0,
                    ),
                    ty: Ty::Bool,
                };
                let mut body = vec![
                    Stmt::If(cond, vec![], vec![Stmt::Break]),
                    Stmt::Fact(at_start),
                ];
                let bv = self.expr(b, &mut body);
                self.effect(bv, &mut body);
                // The step cannot overflow: the variable is below `hi`.
                let step = Expr {
                    site: 0,
                    kind: EK::Intr(
                        Intr::Add,
                        vec![
                            Arg::Value(read(var.clone())),
                            Arg::Value(Expr {
                                site: 0,
                                kind: EK::Int(1),
                                ty: Ty::Int,
                            }),
                        ],
                        0,
                    ),
                    ty: Ty::Int,
                };
                let at = self.site(b.span);
                out.push(Stmt::Loop(body, vec![Stmt::Assign(var, step)], at));
            }
            TStmt::Return(e) => {
                let v = e.as_ref().map(|e| {
                    let v = self.expr(e, out);
                    let v = returned(&mut self.f, v, out);
                    self.spill(v, out)
                });
                if !ends(out) {
                    out.push(Stmt::Return(v));
                }
            }
            TStmt::Assert(c, msg, span, kind) => {
                let cv = self.expr(c, out);
                let cv = self.spill(cv, out);
                if self.keeps(*kind) {
                    let site = self.site(*span);
                    out.push(Stmt::Check {
                        kind: *kind,
                        cond: cv,
                        msg: msg.clone(),
                        site,
                    });
                }
            }
            TStmt::Break => out.push(Stmt::Break),
            TStmt::Item(off) => self.scope.off = off.clone(),
            TStmt::Checks(kept) => self.scope.kept = *kept,
            TStmt::Cases(count, body) => {
                let mk = |kind, ty| Expr { site: 0, kind, ty };
                let call = Stmt::Expr(mk(EK::Call(Target::Case, vec![], 0), Ty::Unit));
                match count {
                    // The count is read once; the cases left are counted down.
                    Some(c) => {
                        let c = self.expr(c, out);
                        let left = self.temp(Ty::Int);
                        out.push(Stmt::Let(left, c));
                        let read = || mk(EK::Copy(Place::Local(left)), Ty::Int);
                        let int = |i| mk(EK::Int(i), Ty::Int);
                        let more = mk(
                            EK::Intr(Intr::Lt, vec![Arg::Value(int(0)), Arg::Value(read())], 0),
                            Ty::Bool,
                        );
                        // Cannot overflow: `left` is above 0.
                        let step = mk(
                            EK::Intr(Intr::Sub, vec![Arg::Value(read()), Arg::Value(int(1))], 0),
                            Ty::Int,
                        );
                        out.push(Stmt::Loop(
                            vec![Stmt::If(more, vec![], vec![Stmt::Break]), call],
                            vec![Stmt::Assign(Place::Local(left), step)],
                            0,
                        ));
                    }
                    None => {
                        let more = mk(EK::Intr(Intr::InputLeft, vec![], 0), Ty::Bool);
                        out.push(Stmt::Loop(
                            vec![Stmt::If(more, vec![], vec![Stmt::Break]), call],
                            vec![],
                            0,
                        ));
                    }
                }
                let (b, done) = self.scoped(|lw| {
                    lw.scope.maker = FuncKey::Case;
                    lw.nested(Frame::new(Ty::Unit), |lw| {
                        let mut b = Vec::new();
                        body.iter().for_each(|s| lw.stmt(s, &mut b));
                        b
                    })
                });
                self.out.case = Some(done.into_func(
                    &self.body,
                    self.rows,
                    Head {
                        key: FuncKey::Case,
                        name: "case".into(),
                        params: Vec::new(),
                        n_captures: 0,
                        body: b,
                        ret: Ty::Unit,
                        region: None,
                        line: 0,
                        maker: None,
                        shown: "case".into(),
                        guards: Vec::new(),
                        owned_result: false,
                        moving: false,
                        fast: None,
                        named: Named::Unnamed,
                    },
                ));
            }
            TStmt::Continue => out.push(Stmt::Continue),
            TStmt::Yield(e) => {
                let v = self.expr(e, out);
                let v = self.spill(v, out);
                out.push(Stmt::Yield(v));
            }
            TStmt::LendOut(p) => {
                let place = self.place(p, out);
                out.push(Stmt::LendOut(place));
            }
            TStmt::Region {
                callee,
                recv,
                args,
                var,
                lend,
                bound,
                body,
            } => {
                // A `for` is at the line of what it runs over.
                let first = recv.as_deref().or(args.first());
                let site = match first {
                    Some(TArg::Value(e) | TArg::Mut(e)) => self.site(e.span),
                    None => self.site(body.span),
                };
                let a = self.args(recv.as_deref(), args, out);
                let l = self.region_local(var);
                let body_site = self.site(body.span);
                let mut b = Vec::new();
                let v = self.expr(body, &mut b);
                self.effect(v, &mut b);
                let target = match (callee, recv.as_deref()) {
                    (Callee::Fn(f), _) => Target::Fn(f.clone()),
                    (Callee::Value(c), _) => {
                        let v = self.expr(c, out);
                        Target::Value(Box::new(v))
                    }
                    (Callee::Trait(tr, method), r) => Target::Trait {
                        tr: tr.tr,
                        args: tr.args.clone(),
                        method: *method,
                        self_ty: r.map_or(Ty::Error, Self::self_ty),
                        targs: Vec::new(),
                        sets: Vec::new(),
                        ret: Ty::Unit,
                        ctx: 0,
                    },
                };
                out.push(Stmt::Region {
                    target,
                    args: a,
                    var: l,
                    lend: *lend,
                    bound: *bound,
                    body: b,
                    site,
                    body_site,
                });
            }
        }
    }
    fn itself(&mut self, e: &TExpr, site: Site, id: &LambdaId) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        match self.lift.selves.last() {
            Some((group, caps)) if group.contains(id) => mk(EK::MakeClosure(caps.clone())),
            // A nested fn used above its statement: made here from what its group reads, all
            // of it set by now (R06.1.7).
            _ if self.lift.group_free.contains_key(id) => {
                let vars = self.lift.group_free[id].clone();
                let moving = self.infos.get(id).is_some_and(|i| i.moving);
                let caps = self.captured(vars.iter(), moving);
                mk(EK::MakeClosure(self.capture_args(caps, moving)))
            }
            _ => {
                (self.out.errors).push(Unbuilt::LambdaNamesOuter.into());
                mk(EK::MakeClosure(vec![]))
            }
        }
    }
    fn if_(
        &mut self,
        e: &TExpr,
        site: Site,
        c: &TExpr,
        a: &TExpr,
        b: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let ty = e.ty.clone();
        let mk = |kind| at(e, site, kind);
        if matches!(b.kind, TK::Unit) {
            self.branch(c, a, &[], out);
            return mk(EK::Unit);
        }
        let cv = self.expr(c, out);
        let cv = self.spill(cv, out);
        let (mut sa, mut sb) = (Vec::new(), Vec::new());
        // A bound test's branches: each lambda in one records which it is in.
        let g = if let TK::HasBound(t, r) = &c.kind {
            Some((t.clone(), r.tr, r.args.clone(), true))
        } else {
            None
        };
        let no = g.clone().map(|(t, tr, args, _)| (t, tr, args, false));
        let va = self.guarded(g, |lw| lw.expr(a, &mut sa));
        let vb = self.guarded(no, |lw| lw.expr(b, &mut sb));
        if ty == Ty::Unit {
            self.effect(va, &mut sa);
            self.effect(vb, &mut sb);
            out.push(Stmt::If(cv, sa, sb));
            mk(EK::Unit)
        } else {
            let t = self.temp(ty.clone());
            // A branch of no value in an `if` of one leaves, as does one whose statements
            // end, so it has nothing to store.
            if a.ty != Ty::Unit && !ends(&sa) {
                sa.push(Stmt::Assign(Place::Local(t), va));
            }
            if b.ty != Ty::Unit && !ends(&sb) {
                sb.push(Stmt::Assign(Place::Local(t), vb));
            }
            out.push(Stmt::If(cv, sa, sb));
            mk(EK::Copy(Place::Local(t)))
        }
    }
    fn block(
        &mut self,
        e: &TExpr,
        site: Site,
        ss: &[TStmt],
        v: Option<&TExpr>,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        self.lift
            .group_free
            .extend(group_free(self.infos, self.body.in_main, ss));
        self.scoped(|lw| {
            for s in ss {
                lw.stmt(s, out);
            }
            match v {
                Some(v) => lw.expr(v, out),
                None => mk(EK::Unit),
            }
        })
    }
    /// Lifts a lambda to a function of its own. Returns the locals it captures, by value.
    fn lambda(&mut self, id: LambdaId, params: &[usize], body: &TExpr) -> Vec<Expr<Ty>> {
        let info = &self.infos[&id];
        let moving = info.moving;
        let mut used = BTreeSet::new();
        let mut bound: BTreeSet<VarRef> = BTreeSet::new();
        free_vars(body, self.body.in_main, &mut used, &mut bound);
        used.extend(self.lift.group_free.get(&id).into_iter().flatten().copied());
        // A nested fn this lambda names, outside its own group, is rebuilt here from what that
        // fn's group reads, so the lambda holds those too.
        let mut named = Vec::new();
        body.each(&mut |x| {
            if let TK::Itself(g) = x.kind {
                named.push(g);
            }
        });
        cpl_ir::order::sort_in(&mut named, self.items as &dyn cpl_items::views::Items);
        named.dedup();
        for g in named
            .iter()
            .filter(|g| **g != id && !info.group.contains(g))
        {
            used.extend(self.lift.group_free.get(g).into_iter().flatten().copied());
        }
        let param_refs: Vec<VarRef> = params
            .iter()
            .map(|p| {
                if self.body.in_main {
                    VarRef::Global(*p)
                } else {
                    VarRef::Local(*p)
                }
            })
            .collect();
        let caps = self.captured(
            used.iter()
                .filter(|v| !bound.contains(v) && !param_refs.contains(v)),
            moving,
        );
        // The lambda's body is lowered with its own local table: captures first, then parameters.
        let mut inner = Frame::new(info.ret.clone());
        let mut fparams = Vec::new();
        for (key, _, ty, cap) in &caps {
            let l = inner.capture(*key, ty.clone(), *cap != Cap::Value);
            fparams.push((l, Mode::Read));
        }
        for (p, pty) in param_refs.iter().zip(&info.params) {
            let (pty, lent) = match pty {
                Ty::Mut(t) => (&**t, Mode::Mut),
                t => (t, Mode::Read),
            };
            let l = inner.temp(pty.clone());
            inner.map(*p, l);
            fparams.push((l, lent));
        }
        // Locals bound inside the body keep the numbers the checker gave them, in a fn or at top level.
        for b in &bound {
            let ty = match b {
                VarRef::Local(i) => match self.body.fn_locals.get(*i) {
                    Some(t) => t.clone(),
                    None => {
                        self.out.errors.push(Unbuilt::LambdaMakesLambda.into());
                        Ty::Error
                    }
                },
                VarRef::Global(i) => match self.rows.get(*i) {
                    Some(g) => g.ty.clone(),
                    None => {
                        self.out.errors.push(Unbuilt::LambdaMakesLambda.into());
                        Ty::Error
                    }
                },
                VarRef::Named(_) => {
                    self.out
                        .errors
                        .push(Msg::internal("a const bound in a body".to_string()));
                    Ty::Error
                }
            };
            let l = inner.temp(ty);
            inner.map(*b, l);
        }
        let itself = (caps.iter())
            .map(|(key, _, ty, _)| Expr {
                site: 0,
                kind: EK::Copy(Place::Local(inner.local_of(key))),
                ty: ty.clone(),
            })
            .collect();
        let group = if info.group.is_empty() {
            vec![id]
        } else {
            info.group.clone()
        };
        self.lift.selves.push((group, itself));
        let (stmts, done) = self.nested(inner, |lw| {
            let mut stmts = Vec::new();
            let v = lw.expr(body, &mut stmts);
            lw.lift.selves.pop();
            if ends(&stmts) {
            } else if info.ret != Ty::Unit {
                let v = returned(&mut lw.f, v, &mut stmts);
                stmts.push(Stmt::Return(Some(v)));
            } else {
                lw.effect(v, &mut stmts);
            }
            stmts
        });
        let lifted = done.into_func(
            &self.body,
            self.rows,
            Head {
                key: FuncKey::Lambda(id),
                name: match id.owner {
                    BodyOf::Fn(f) => {
                        format!("lambda{}_{}_{}", self.items.fn_place(f), id.copy, id.n)
                    }
                    BodyOf::Top => format!("lambda_{}_{}", id.copy, id.n),
                    BodyOf::Const(c) => format!("lambda_c{}_{}_{}", c.0, id.copy, id.n),
                },
                params: fparams,
                n_captures: caps.len(),
                body: stmts,
                ret: info.ret.clone(),
                region: info.yields.clone().map(|t| (Hands::Owned, t)),
                line: self.line(body.span),
                maker: Some(self.scope.maker.clone()),
                shown: "lambda".into(),
                guards: self.scope.guards.clone(),
                owned_result: info.owned,
                moving: info.moving,
                fast: None,
                named: Named::Around,
            },
        );
        self.out.lambdas.push(lifted);
        self.capture_args(caps, moving)
    }
}

/// How a closure holds a capture: its value, the address of a binding of the fn around it, or
/// the address a capture of that fn already holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cap {
    Value,
    Addr,
    Ptr,
}

/// The place of what no item holds: the program's file as a whole.
fn nowhere() -> SourceId {
    let program = cpl_items::modules::PROGRAM;
    ItemId::file(FileId::new(program), program.into()).at(Span::default())
}

/// A fn's site tables before its first site: site 0, which has no place.
/// Site 0 is the fn as a whole: where its calls enter and leave, and where compiler-made code is.
fn fresh_sites() -> (Vec<SourceId>, Vec<u32>) {
    (vec![nowhere()], vec![0])
}

/// `v` returned as `f`'s result type. A body domain the result names as its fresh `C`
/// (R02.9.3) is the body's own type until here: the value is held in a new local, then read as `C`.
fn returned(f: &mut Frame, v: Expr<Ty>, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
    if v.ty == *f.ret() {
        return v;
    }
    let (t, site) = (f.temp(v.ty.clone()), v.site);
    out.push(Stmt::Let(t, v));
    Expr {
        site,
        kind: EK::Copy(Place::Local(t)),
        ty: f.ret().clone(),
    }
}
