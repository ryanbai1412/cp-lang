//! Which values are lent rather than moved in (R05.5.3), marked on one body as it is lowered:
//! link makes one instance per mode, so it reads these marks to key them.
//!
//! A held argument (`plain::lends`) that lives in a place lends its type argument; a fresh one
//! is moved in. A struct literal stores a held parameter of its fn lent, a variadic pack
//! lends each place it reads for the call, and a closure is lent each binding it holds the
//! address of that nothing can reassign (R05.10.1). The marks then follow the values: a call's result,
//! a struct's type arguments, the locals they are bound to and a closure's captures.
//!
//! A body reads what each fn it calls lends from that fn's own answer ([`LendSigs`]), so a
//! body is marked alone; a recursive cycle of fns settles as the answers' least fixpoint.
use crate::calls::each_call;
use crate::inputs::Cx;
use cpl_ir::ir::{
    visit_places, Arg, Expr, Func, FuncKey, GlobalDecl, Hands, IrStage, Mode, Place, Stmt, Target,
    EK,
};
use cpl_ty::ty::*;
use std::collections::{BTreeMap, BTreeSet};

mod group;
mod shape;
mod storage;
mod yields;
pub use group::{lent_copy, mark_group, mark_top, signature};
pub(crate) use shape::has_marks;
use shape::mark_lent;

/// What a declared fn lends its callers: its parameter types as lowered, receiver first, its
/// result type and what it hands the caller's code, each with the lent marks its body gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LendSig {
    pub params: Vec<Ty>,
    /// How the fn takes each param.
    pub modes: Vec<Mode>,
    pub ret: Ty,
    pub yields: Option<Ty>,
}

/// Each declared fn's [`LendSig`], answered from its own body marked; `None` for a fn with no
/// body, and while a cycle it is in settles from nothing.
pub trait LendSigs {
    fn sig(&self, f: FnId, shapes: &[Option<Ty>]) -> Option<LendSig>;
    /// The type as the top level holds it, including lent fields.
    fn global(&self, id: TopValueId) -> Option<Ty>;
}

/// Marks one body group: a body and the lambdas it makes (the top level's, a fn's, or a
/// copy's), each lambda through the fn it is written in; `globals` are the globals' types,
/// marked where the group puts a lent value in one, and `decls` describes their bindings.
pub(crate) fn mark(
    d: &dyn Cx,
    funcs: &mut BTreeMap<FuncKey, Func<Ty>>,
    globals: &mut [Ty],
    decls: &[GlobalDecl<Ty>],
    sigs: &dyn LendSigs,
) {
    let mut keys: Vec<FuncKey> = funcs.keys().cloned().collect();
    cpl_ir::order::sort_in(&mut keys, d);
    let mut w = Lw {
        d,
        sigs,
        funcs,
        globals,
        decls,
        done: BTreeSet::new(),
    };
    for k in keys.iter().filter(|k| !matches!(k, FuncKey::Lambda(_))) {
        w.decl_body(k);
    }
    // A lambda no body of the group makes is still marked on its own.
    for k in keys.iter().filter(|k| matches!(k, FuncKey::Lambda(_))) {
        w.func(k, Vec::new());
    }
}

/// What fn body `lowered` lends, once marked as `marked`.
fn sig_of(lowered: &Func<Ty>, marked: &Func<Ty>) -> LendSig {
    let params = (lowered.params.iter())
        .map(|(l, _)| lowered.locals[*l].clone())
        .collect();
    let yields = match (&lowered.region, &marked.region) {
        (Some((_, y)), Some((_, m))) => Some(mark_lent(y, m)),
        (Some((_, y)), None) => Some(y.clone()),
        _ => None,
    };
    LendSig {
        params,
        modes: lowered.params.iter().map(|(_, m)| *m).collect(),
        ret: mark_lent(&lowered.ret, &marked.ret),
        yields,
    }
}

/// A fn's declared parameter types, receiver first, and its result type.
struct Lw<'a> {
    d: &'a dyn Cx,
    sigs: &'a dyn LendSigs,
    funcs: &'a mut BTreeMap<FuncKey, Func<Ty>>,
    globals: &'a mut [Ty],
    decls: &'a [GlobalDecl<Ty>],
    done: BTreeSet<LambdaId>,
}

/// One fn being marked: its locals and the parameters its result holds.
struct Fr {
    locals: Vec<Ty>,
    names: Vec<String>,
    vars: Vec<bool>,
    held: Vec<usize>,
    /// The temps a variadic argument is spilled to before its call: their struct is a pack.
    packs: BTreeSet<usize>,
    params: Vec<usize>,
    /// Region items cannot move before linking. Unlike function parameters,
    /// lender cells must still relay storage marks to the caller's place.
    items: Vec<usize>,
    last: cpl_ir::last::Last,
    /// Last-use views moved into a result on the first walk. A later
    /// write can require the result to use the borrowed representation.
    moved_in: BTreeSet<(usize, u32)>,
    storage_changed: bool,
    revisit: bool,
    has_closures: bool,
}

impl Lw<'_> {
    /// Marks a declared fn's body (or the top level's): its held parameters are the read ones
    /// its signature lends.
    fn decl_body(&mut self, k: &FuncKey) {
        let held = match k {
            FuncKey::Decl(id) | FuncKey::Ctx(id, _) => {
                let holds = self.d.lends(*id);
                let Some(f) = self.funcs.get(k) else { return };
                // A `var` parameter is the body's own: what it holds is stored, not lent.
                (f.params.iter().enumerate())
                    .filter(|&(i, &(_, m))| holds.contains(&i) && m != Mode::Own)
                    .map(|(_, (l, _))| *l)
                    .collect()
            }
            _ => Vec::new(),
        };
        self.func(k, held);
    }

    fn func(&mut self, k: &FuncKey, held: Vec<usize>) {
        if let FuncKey::Lambda(id) = k {
            if !self.done.insert(*id) {
                return;
            }
        }
        let Some(mut f) = self.funcs.remove(k) else {
            return;
        };
        let mut packs = BTreeSet::new();
        each_call(&f.body, &mut |t, args| {
            if let Some(Arg::Value(Expr {
                kind: EK::Copy(Place::Local(l)),
                ..
            })) = self.pack(t).and_then(|i| args.get(i))
            {
                packs.insert(*l);
            }
        });
        yields::borrow_views(self.d, &mut f);
        let last = cpl_ir::last::Last::new(&f.body);
        let original_slots = f.locals.len();
        let mut fr = Fr {
            locals: std::mem::take(&mut f.locals),
            names: f.names.clone(),
            vars: f.vars.clone(),
            held,
            packs,
            items: Vec::new(),
            params: f.params.iter().map(|(l, _)| *l).collect(),
            last,
            moved_in: BTreeSet::new(),
            storage_changed: false,
            revisit: false,
            has_closures: false,
        };
        self.block(&mut fr, &mut f.body);
        // A write can add marks to a binding after an earlier use (e.g.
        // reserve before push). Revisit its calls, keeping the first walk's
        // move decisions unless a shared slot requires a view.
        // Only adding a nested mark can request another walk.
        while fr.storage_changed {
            fr.storage_changed = false;
            fr.revisit = true;
            self.block(&mut fr, &mut f.body);
        }
        // A closure can precede the write that determines a captured
        // container's layout. Mark its body once the captures have settled.
        if fr.has_closures {
            cpl_ir::ir::visit_exprs(&f, &mut |e| {
                if let (EK::MakeClosure(xs), Ty::Clo(c)) = (&e.kind, &e.ty) {
                    if let CloRef::Lambda(id, ..) = **c {
                        self.lambda(&fr, id, xs);
                    }
                }
            });
        }
        // keep_result appends backing owners. They live for the enclosing
        // scope even when the call itself was spilled to a temporary.
        if fr.locals.len() > original_slots {
            f.temps.resize(original_slots, true);
            f.temps.resize(fr.locals.len(), false);
        }
        f.locals = fr.locals;
        // A local lent whole is the source's (`Func::lent`); one holding lent parts owns the
        // rest, so it is released, and the release skips the lent parts (ownership.md 3d).
        f.lent = f.locals.iter().map(|t| matches!(t, Ty::Lent(_))).collect();
        self.mark_outputs(&mut f);
        self.funcs.insert(k.clone(), f);
    }

    fn mark_outputs(&self, f: &mut Func<Ty>) {
        // The result takes the marks of each value returned: a view of a held param is lent.
        let mut yielded = None;
        let mut consistent = true;
        outputs(&f.body, &mut |stmt| {
            if let Stmt::Return(Some(e)) = stmt {
                if self.d.strip_lent(&e.ty) == self.d.strip_lent(&f.ret) {
                    f.ret = mark_lent(&f.ret, &e.ty).unlent().clone();
                }
            } else if let Stmt::Yield(e) = stmt {
                let t = e.ty.unlent();
                consistent &= yielded.is_none_or(|previous| previous == t);
                yielded = Some(t);
            }
        });
        // A borrowed walk has one item layout for all exits. Keep nested
        // borrows only when every yield agrees, including early yields.
        if let (Some((Hands::Lent, item)), Some(t)) = (&mut f.region, yielded) {
            // A lambda must match its function set, including generator adapters.
            if f.key.decl().is_some() && consistent && has_marks(t) && self.d.strip_lent(t) == *item
            {
                *item = t.clone();
            }
        }
    }

    fn block(&mut self, fr: &mut Fr, b: &mut Vec<Stmt<Ty>>) {
        if !fr.revisit {
            for s in b {
                self.stmt(fr, s);
            }
            return;
        }
        // A later write has constrained an earlier initializer. An owned
        // result may now need a backing local in this same scope.
        for mut s in std::mem::take(b) {
            self.stmt(fr, &mut s);
            if let Some(owner) = self.keep_result(fr, &mut s) {
                b.push(owner);
            }
            b.push(s);
        }
    }
    fn stmt(&mut self, fr: &mut Fr, s: &mut Stmt<Ty>) {
        if !fr.revisit {
            fr.last.stmt(s);
        }
        match s {
            Stmt::Walk { body, .. } => self.block(fr, body),
            Stmt::Let(l, v) => {
                self.initializer(fr, &Place::Local(*l), v);
                let pack = fr.packs.contains(l);
                self.expr_in(fr, v, pack);
                // A binding takes the marks of the value it is bound to, keeping its own
                // domains: `let t = s.rebase` owns `t.Idx` (R04b.1.7).
                if let Some(t) = fr.locals.get_mut(*l) {
                    let marked = mark_lent(t, &v.ty);
                    if marked != *t && self.d.strip_lent(&marked) == *t {
                        *t = marked;
                    }
                }
            }
            Stmt::Assign(p, v) => {
                self.initializer(fr, p, v);
                self.expr(fr, v);
                // A binding takes the marks of each value put in it.
                let slot = match p {
                    Place::Global(g) => self.globals.get_mut(*g),
                    Place::Local(l) => fr.locals.get_mut(*l),
                    Place::Field(..) if has_marks(&v.ty) => {
                        self.stored_at(fr, p, &v.ty);
                        return;
                    }
                    _ => None,
                };
                if let Some(t) = slot {
                    let marked = mark_lent(t, &v.ty);
                    if marked != *t && self.d.strip_lent(&marked) == *t {
                        // An earlier initializer (including None) must have
                        // the same representation as a later assignment.
                        fr.storage_changed = true;
                        *t = marked;
                    }
                }
            }
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) | Stmt::Check { cond: e, .. } => {
                self.expr(fr, e)
            }
            Stmt::Return(e) => e.iter_mut().for_each(|e| self.expr(fr, e)),
            Stmt::Event(cpl_ir::ir::EventPoint { vals: es, .. }) => {
                es.iter_mut().for_each(|e| self.expr(fr, e))
            }
            Stmt::If(c, a, b) => {
                self.expr(fr, c);
                self.block(fr, a);
                self.block(fr, b);
            }
            Stmt::Loop(a, b, _) => {
                self.block(fr, a);
                self.block(fr, b);
            }
            Stmt::Switch(c, arms) => {
                self.expr(fr, c);
                arms.iter_mut().for_each(|a| self.block(fr, a));
            }
            Stmt::Region {
                target,
                args,
                var,
                lend,
                body,
                ..
            } => {
                self.args(fr, target, args);
                self.target(fr, target, args);
                if let Target::Fn(f) = target {
                    self.region_item(fr, f, args, *var, *lend);
                }
                fr.items.push(*var);
                self.block(fr, body);
                fr.items.pop();
            }
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
        }
    }
    /// The item takes the callee's marks. A lender cell also carries
    /// the caller's writes back through the callee's mutable parameters.
    fn region_item(
        &mut self,
        fr: &mut Fr,
        f: &mut FnRef,
        args: &[Arg<Ty>],
        var: usize,
        lend: bool,
    ) {
        let Some(LendSig {
            params,
            yields: Some(y),
            ..
        }) = self.sigs.sig(f.decl, &f.lent)
        else {
            return;
        };
        if lend && fr.revisit && self.d.rebind(&y, &fr.locals[var], &mut f.targs) {
            self.mutated(fr, &params, f, args);
        }
        let y = Subst {
            tys: &f.targs,
            sets: &f.sets,
        }
        .ty(&y);
        let t = &mut fr.locals[var];
        *t = mark_lent(t, &y).unlent().clone();
    }
    /// Which argument of a call to `target` is its variadic pack.
    fn pack(&self, target: &Target<Ty>) -> Option<usize> {
        let Target::Fn(f) = target else { return None };
        self.d.variadic(f.decl)
    }
    fn args(&mut self, fr: &mut Fr, target: &Target<Ty>, args: &mut [Arg<Ty>]) {
        let pack = self.pack(target);
        for (i, a) in args.iter_mut().enumerate() {
            if let Arg::Value(v) = a {
                self.expr_in(fr, v, pack == Some(i));
            }
        }
    }
    /// The callee with each type argument a held argument fills from a place lent, and the
    /// receiver type a bound's method is picked by lent where the receiver is.
    fn target(&mut self, fr: &mut Fr, target: &mut Target<Ty>, args: &mut [Arg<Ty>]) {
        match target {
            Target::Fn(f) => self.lent_targs(fr, f, args),
            Target::Trait {
                tr,
                method,
                self_ty,
                args: tr_args,
                targs,
                ..
            } => {
                // Use the declaration to locate each argument, even if two
                // different parameters happen to have the same written type.
                let mut marked = args
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        let t = self.arg_ty(fr, a)?;
                        has_marks(&t).then_some((i, t))
                    })
                    .peekable();
                if marked.peek().is_none() {
                    return;
                }
                let Some(id) = self.d.trait_method(*tr, *method) else {
                    return;
                };
                let params = self.d.param_tys(id);
                let mut slots = std::iter::once(self_ty.clone())
                    .chain(tr_args.iter().chain(targs.iter()).cloned())
                    .collect::<Vec<_>>();
                let mut stored = false;
                for (i, ty) in marked {
                    if let Some(param) = params.get(i) {
                        stored |= self.d.rebind(param, &ty, &mut slots);
                    }
                }
                if stored {
                    if let Some(Arg::Lend(place)) = args.first() {
                        self.trait_storage(fr, place, *tr, &mut slots[..1 + tr_args.len()]);
                    }
                    if fr.revisit {
                        self.inputs(
                            fr,
                            &params,
                            Subst {
                                tys: &slots,
                                sets: &[],
                            },
                            args,
                        );
                    }
                }
                let (head, method_args) = slots.split_at_mut(1 + tr_args.len());
                *self_ty = head[0].clone();
                tr_args.clone_from_slice(&head[1..]);
                targs.clone_from_slice(method_args);
            }
            Target::Value(v) => self.expr(fr, v),
            Target::Case | Target::Inst(_) => {}
        }
    }
    fn lent_targs(&mut self, fr: &mut Fr, f: &mut FnRef, args: &mut [Arg<Ty>]) {
        let holds = self.d.lends(f.decl);
        if !fr.revisit {
            for &i in &holds {
                if let Some(Arg::Value(v)) = args.get_mut(i) {
                    move_in(fr, v);
                }
            }
        }
        let Some(LendSig {
            params: ps,
            modes,
            ret,
            yields,
        }) = self.sigs.sig(f.decl, &[])
        else {
            return;
        };
        let mut stored = false;
        for (i, (decl, a)) in ps.iter().zip(args.iter()).enumerate() {
            if let Some(t) = self.arg_ty(fr, a) {
                if f.ctx == 0 && modes.get(i) == Some(&Mode::Read) {
                    // A read that produces an owned value of the same type
                    // needs the borrow on its input alone. Binding that mark
                    // to a type argument would also lend the fresh result.
                    let owned = decl == &ret && !holds.contains(&i);
                    if let Some(s) = self.d.lent_shape(decl, &t, owned) {
                        f.lent.resize(ps.len(), None);
                        f.lent[i] = Some(s);
                    }
                }
                let input = FnRef::param_layout(&f.lent, i, decl);
                stored |= self.d.rebind(input, &t, &mut f.targs);
            }
            // A held argument that lives in a place is lent; a fresh one, or one a `var`
            // parameter takes, is moved in.
            if let Ty::Param(k) = decl {
                // A direct T result is a value, even when it borrows from
                // the argument. Its type has no enclosing slot to mark.
                // Marking T itself would lend unrelated T fields throughout
                // the body, including the result of a trait method.
                if ret.unlent() == decl && yields.is_none() {
                    continue;
                }
                if holds.contains(&i) && placed(a) && modes.get(i) != Some(&Mode::Own) {
                    if let Some(t) = f.targs.get_mut(*k).filter(|t| !matches!(t, Ty::Lent(_))) {
                        *t = Ty::Lent(Box::new(t.clone()));
                    }
                }
            }
        }
        if stored {
            self.mutated(fr, &ps, f, args);
            if fr.revisit && modes.contains(&Mode::Mut) {
                self.inputs(
                    fr,
                    &ps,
                    Subst {
                        tys: &f.targs,
                        sets: &f.sets,
                    },
                    args,
                );
            }
        }
    }

    fn expr(&mut self, fr: &mut Fr, e: &mut Expr<Ty>) {
        self.expr_in(fr, e, false)
    }
    /// `pack` when `e` is a variadic argument: a place it reads is lent for the call.
    fn expr_in(&mut self, fr: &mut Fr, e: &mut Expr<Ty>, pack: bool) {
        match &mut e.kind {
            EK::WalkBuild { each, .. } => self.expr(fr, each),
            EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) => {
                if let Some(t) = self.place_ty(fr, p) {
                    // A whole binding is read as it is held; a lent field, where it points.
                    let whole = matches!(p, Place::Local(_) | Place::Global(_) | Place::Named(_));
                    e.ty = match (&e.ty, t) {
                        (Ty::Ref(_), t @ Ty::Lent(_)) if whole => t,
                        (_, t) if whole => mark_lent(&e.ty, &t),
                        (_, t) => mark_lent(&e.ty, &t).unlent().clone(),
                    };
                }
            }
            EK::MakeStruct(xs) => {
                xs.iter_mut().for_each(|x| self.expr(fr, x));
                self.make_struct(fr, e, pack);
            }
            EK::MakeClosure(xs) => {
                xs.iter_mut().for_each(|x| self.capture(fr, x));
                fr.has_closures = true;
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(fr, x),
            EK::Intr(_, args, _) => (args.iter_mut()).for_each(|a| match a {
                Arg::Value(v) => self.expr(fr, v),
                Arg::View(_) | Arg::Lend(_) => {}
            }),
            EK::Call(target, args, _) => {
                self.args(fr, target, args);
                self.target(fr, target, args);
                if let Target::Fn(f) = target {
                    if let Some(LendSig { ret, .. }) = self.sigs.sig(f.decl, &f.lent) {
                        let ret = Subst {
                            tys: &f.targs,
                            sets: &f.sets,
                        }
                        .ty(&ret);
                        // A result held directly is its own storage, not a lent slot.
                        e.ty = mark_lent(&e.ty, &ret).unlent().clone();
                    }
                }
            }
            EK::CallValue(c, xs, _) => {
                self.expr(fr, c);
                (xs.iter_mut()).for_each(|a| match a {
                    Arg::Value(v) => self.expr(fr, v),
                    Arg::View(_) | Arg::Lend(_) => {}
                });
            }
            EK::Int(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Tag(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::TypeValue(_)
            | EK::HasBound(..) => {}
        }
    }
    /// A capture keeps the marks of the place it reads, or points at. One that points at a
    /// binding nothing can reassign is lent: the closure only reads it (R05.10.1).
    fn capture(&mut self, fr: &mut Fr, x: &mut Expr<Ty>) {
        // A binding whose address the closure holds is lent where nothing can reassign it, else
        // held by reference (R05.10.1); an address a capture already holds is copied as it is.
        if let (EK::AddrOf(p), false) = (&x.kind, fr.revisit) {
            let var = match p {
                Place::Local(l) => fr.vars.get(*l).copied(),
                Place::Global(g) => self.decls.get(*g).map(|d| d.row.mutable),
                _ => None,
            };
            let t = Box::new(x.ty.clone());
            if var == Some(false) {
                x.ty = Ty::Lent(t);
                x.kind = EK::Lent(p.clone());
            } else {
                x.ty = Ty::Ref(t);
            }
        } else if let EK::Copy(Place::Local(l)) = &x.kind {
            if let Some(t @ (Ty::Ref(_) | Ty::Lent(_))) = fr.locals.get(*l) {
                x.ty = t.clone();
                return;
            }
        }
        match (&x.kind, &mut x.ty) {
            (EK::AddrOf(p) | EK::Lent(p), Ty::Ref(t) | Ty::Lent(t)) => {
                if let Some(u) = self.place_ty(fr, p) {
                    **t = mark_lent(t, &u);
                }
            }
            _ => self.expr(fr, x),
        }
    }
    /// The lambda `id`, made here: its captures take the marks of what they hold, and the
    /// parameters of the fn around it its result holds stay held in it.
    fn lambda(&mut self, fr: &Fr, id: LambdaId, xs: &[Expr<Ty>]) {
        let k = FuncKey::Lambda(id);
        if self.done.contains(&id) {
            return;
        }
        let Some(f) = self.funcs.get_mut(&k) else {
            return;
        };
        let mut held = Vec::new();
        let mut lent = Vec::new();
        for (x, (c, _)) in xs.iter().zip(&f.params[..f.n_captures]) {
            if let Some(t) = f.locals.get_mut(*c) {
                if let Ty::Lent(_) = x.ty {
                    *t = x.ty.clone();
                    lent.push(*c);
                } else if let Ty::Ref(_) = x.ty {
                    *t = x.ty.clone();
                } else {
                    *t = mark_lent(t, &x.ty);
                }
            }
            if let EK::Copy(Place::Local(l)) | EK::Lent(Place::Local(l)) = x.kind {
                if fr.held.contains(&l) {
                    held.push(*c);
                }
            }
        }
        // The body reads a lent capture where it points, not through a reference.
        if !lent.is_empty() {
            visit_places(&mut f.body, &mut |p| through(p, &lent));
        }
        self.func(&k, held);
    }
    /// A struct built from `e`'s fields: a held parameter of the fn is stored lent, as is a
    /// place a pack reads, and a field filled lent makes its type argument lent too.
    fn make_struct(&self, fr: &Fr, e: &mut Expr<Ty>, pack: bool) {
        let EK::MakeStruct(xs) = &mut e.kind else {
            return;
        };
        for (i, x) in xs.iter_mut().enumerate() {
            // A positional receiver passes its fields by view for the call.
            let passed = matches!(x.kind, EK::Pass(_, true, _));
            let (EK::Copy(p) | EK::Pass(p, true, _)) = &x.kind else {
                continue;
            };
            let temp =
                matches!(p, Place::Local(l) if fr.names.get(*l).is_none_or(String::is_empty));
            let held = matches!(p, Place::Local(l) if fr.held.contains(l));
            if held || passed || pack && !temp {
                x.kind = EK::Lent(p.clone());
                // A held type parameter gets its mark at the call. A concrete
                // source stored in a generic slot must supply the mark here.
                let concrete = held
                    && matches!(x.ty, Ty::Struct(..))
                    && matches!(&e.ty, Ty::Struct(d, ..) if self.d.independent_slot(*d, i));
                if (pack || passed || concrete) && !matches!(x.ty, Ty::Lent(_)) {
                    x.ty = Ty::Lent(Box::new(x.ty.clone()));
                }
            }
        }
        let Ty::Struct(d, ts, ss) = &e.ty else {
            return;
        };
        let mut ts = ts.clone();
        for (i, x) in xs.iter_mut().enumerate() {
            let t = match &x.kind {
                EK::Copy(p) => self.place_ty(fr, p),
                _ => None,
            };
            // A lent place stays lent: the slot points where the place points.
            if let (EK::Copy(p), Some(lent @ Ty::Lent(_))) = (&x.kind, &t) {
                x.kind = EK::Lent(p.clone());
                x.ty = lent.clone();
            }
            self.d
                .bind_field(*d, &mut ts, ss, i, t.as_ref().unwrap_or(&x.ty));
        }
        e.ty = Ty::Struct(*d, ts, ss.clone());
    }
    /// The type a lowered argument has, including marks on its place.
    fn arg_ty(&self, fr: &Fr, a: &Arg<Ty>) -> Option<Ty> {
        match a {
            Arg::Value(Expr {
                kind: EK::Pass(p, true, _),
                ..
            })
            | Arg::View(p)
            | Arg::Lend(p) => self.place_ty(fr, p),
            Arg::Value(e) => Some(e.ty.clone()),
        }
    }
    /// The type of a place, a lent mark kept where a slot on its path holds one.
    fn place_ty(&self, fr: &Fr, p: &Place<Ty>) -> Option<Ty> {
        match p {
            Place::Local(l) => fr.locals.get(*l).cloned(),
            Place::Global(g) => self.globals.get(*g).cloned(),
            Place::Named(Named::Top(id)) => self.sigs.global(*id),
            Place::Field(b, i) => {
                let Ty::Struct(d, ts, ss) = self.place_ty(fr, b)?.unlent().clone() else {
                    return None;
                };
                self.d.field_ty(d, &ts, &ss, *i)
            }
            // A lent capture read where it points, or a reference followed, is its pointee.
            Place::Through(b) | Place::Deref(b) => match self.place_ty(fr, b)? {
                Ty::Lent(t) | Ty::Ref(t) => Some(*t),
                _ => None,
            },
            _ => None,
        }
    }
}

/// `p` reading each capture in `lent` through its lent slot rather than a reference.
fn through(p: &mut Place<Ty>, lent: &[usize]) {
    if let Place::Deref(b) = p {
        if let Place::Local(c) = **b {
            if lent.contains(&c) {
                *p = Place::Through(Box::new(Place::Local(c)));
                return;
            }
        }
    }
    match p {
        Place::Field(b, _)
        | Place::Walked(_, b, _)
        | Place::Variant(b, _)
        | Place::Deref(b)
        | Place::Through(b)
        | Place::Slot(b, _) => through(b, lent),
        Place::Local(_) | Place::Global(_) | Place::Named(_) => {}
    }
}

/// R05.5.3: move a held local into the result at its last read.
fn move_in(fr: &mut Fr, v: &mut Expr<Ty>) {
    let EK::Pass(Place::Local(l), view, site) = &mut v.kind else {
        return;
    };
    if *view
        && fr.last.here.contains(l)
        && !fr.params.contains(l)
        && !fr.items.contains(l)
        && !fr.packs.contains(l)
        && !matches!(fr.locals.get(*l), Some(Ty::Lent(_)))
    {
        fr.moved_in.insert((*l, *site));
        *view = false;
    }
}
/// Whether an argument is read where the caller has it, not made fresh for the call.
fn placed<T: IrStage>(a: &Arg<T>) -> bool {
    match a {
        Arg::View(_) | Arg::Lend(_) => true,
        Arg::Value(v) => matches!(v.kind, EK::Pass(_, true, _)),
    }
}

/// Visit return and yield sites, including those inside a nested walk.
fn outputs<'a>(b: &'a [Stmt<Ty>], f: &mut impl FnMut(&'a Stmt<Ty>)) {
    for s in b {
        match s {
            Stmt::Return(Some(_)) | Stmt::Yield(_) => f(s),
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                outputs(a, f);
                outputs(b, f);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| outputs(a, f)),
            Stmt::Region { body, .. } => outputs(body, f),
            _ => {}
        }
    }
}
