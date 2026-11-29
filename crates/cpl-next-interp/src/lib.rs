//! Contract 7: the reference interpreter. Written for clarity, not speed. It
//! runs raw instance IR (calls through function values are dynamic) and
//! canonical IR (they are branches), so the two can be compared.
//! Each scalar op's meaning is its own (`model`), written from the spec and not
//! from `ops`; `F64` arithmetic and its fns (IEEE, the C library's) are the one
//! source it shares with the engine and the C++ (decision 731).
use cpl_next_ir::ir::*;
use cpl_next_ir::ops::{self, Fault};
use cpl_next_ir::prog::{CTy, Program};
pub use cpl_next_ir::run::{Outcome, Trap};
use cpl_next_ir::run::{Room, RunInput, Written};
use std::rc::Rc;

pub mod model;

#[derive(Clone, Debug, Default)]
pub enum V {
    #[default]
    Unit,
    Int(i64),
    Bool(bool),
    Char(u8),
    U64(u64),
    I128(i128),
    F64(f64),
    Agg(Vec<V>),
    /// Storage is shared until written, so a copy costs nothing until then.
    Raw(Rc<Vec<V>>),
    Clo(usize, Vec<V>),
    /// A `var` in a frame still on the stack (`None`: a global).
    Ref(Option<usize>, usize),
    Union(usize, Box<V>),
}

enum Flow {
    Normal,
    Break,
    Continue,
    Return(V),
    /// The caller's region body left early, so this generator stops here.
    Exit(Box<Flow>),
}

/// The caller's code a generator or lender runs: where it is, whose frame it runs in, what it binds.
#[derive(Clone, Copy)]
struct Region<'a> {
    fp: usize,
    body: &'a [Stmt<CTy>],
    var: usize,
    args: &'a [Arg<CTy>],
}
struct Frame<'a> {
    locals: Vec<V>,
    /// Its fn, the frame that called it and the origin of the call: a trap's call stack.
    f: usize,
    parent: Option<usize>,
    origin: u32,
    region: Option<Region<'a>>,
    /// A lender whose region left early finishes its own code first, then leaves this way.
    pending: Option<Flow>,
}

/// What is left to do, innermost last, each in the frame it names: a call's code is data, not
/// a host call, so a run's depth is the language's (R0601), not the host stack's (decision 748).
#[derive(Clone, Copy)]
enum K<'a> {
    Block(&'a [Stmt<CTy>], usize),
    /// A statement whose operands are on `vals`.
    Done(&'a Stmt<CTy>, usize),
    /// A loop's body ended: its step runs, then its body again.
    Loop(&'a [Stmt<CTy>], &'a [Stmt<CTy>], usize),
    Expr(&'a Expr<CTy>, usize),
    Arg(&'a Arg<CTy>, usize),
    /// An expression whose operands are on `vals`, with its call's origin.
    Node(&'a Expr<CTy>, usize, u32),
    Mark,
    /// A generator's region body ended: it goes on at its yield.
    Resume(u32, usize),
    /// A lender's region body ended: the lent place takes back what it holds.
    Lent(&'a Place, usize, u32),
    /// A call ends: its lent operands, its caller's frame, origin, and for a region, whether it lends.
    End(&'a [Arg<CTy>], usize, u32, Option<bool>),
}

struct Machine<'a> {
    p: &'a Program,
    funcs: &'a [Func<CTy>],
    globals: Vec<V>,
    frames: Vec<Frame<'a>>,
    ks: Vec<K<'a>>,
    vals: Vec<V>,
    out: Written,
    input: ops::Input,
    rand: u64,
    /// The origin of the innermost site of the user's file that is running.
    at: u32,
    /// The frame whose code is running: a region body runs in its caller's.
    cur: usize,
    room: Room,
}
type R<T> = Result<T, Trap>;

pub fn run(p: &Program, funcs: &[Func<CTy>], input: RunInput) -> Outcome {
    let mut m = Machine {
        p,
        funcs,
        globals: vec![V::Unit; p.globals.len()],
        frames: Vec::new(),
        ks: Vec::new(),
        vals: Vec::new(),
        out: Written::to(input.out),
        input: input.io.input(),
        rand: ops::RAND_SEED,
        at: 0,
        cur: 0,
        room: Room::new(p, input.limits),
    };
    let ran = m.call(p.main, Vec::new(), None, K::End(&[], 0, 0, None));
    let trap = ran.and_then(|()| m.go()).err().map(|t| Trap {
        origin: m.at,
        calls: m.calls(),
        ..t
    });
    m.out.end(trap)
}

/// The IR broke a rule the layers before this one keep. Never the program's fault. The origin
/// is filled in where the run ends: it is `Machine::at` then.
fn broken<T>(rule: &'static str) -> R<T> {
    Err(Fault::Internal(rule).into())
}

impl<'a> Machine<'a> {
    /// The calls a trap left, innermost first: each frame's fn and the origin running in it.
    fn calls(&self) -> Vec<(usize, u32)> {
        let mut calls = Vec::new();
        let (mut k, mut o) = (Some(self.cur), self.at);
        while let Some(fr) = k.and_then(|i| self.frames.get(i)) {
            calls.push((fr.f, o));
            (k, o) = (fr.parent, fr.origin);
        }
        calls
    }
    fn go(&mut self) -> R<()> {
        while let Some(k) = self.ks.pop() {
            self.step(k)?;
        }
        Ok(())
    }
    /// Starts a fn's code, `end` to run when it leaves.
    fn call(&mut self, f: usize, args: Vec<V>, region: Option<Region<'a>>, end: K<'a>) -> R<()> {
        let func: &'a Func<CTy> = &self.funcs[f];
        let mut locals = vec![V::Unit; func.locals.len()];
        for ((l, _), a) in func.params.iter().zip(args) {
            locals[*l] = a;
        }
        // Spec 9.6: no depth counting in the language; the stack runs out at the run's limit.
        self.room.stack.enter(f, self.frames.len())?;
        let parent = (!self.frames.is_empty()).then_some(self.cur);
        self.frames.push(Frame {
            locals,
            f,
            parent,
            origin: self.at,
            region,
            pending: None,
        });
        self.ks.push(end);
        self.ks.push(K::Block(&func.body, self.frames.len() - 1));
        Ok(())
    }
    /// A call leaves `flow`: its caller takes the result and its lent parameters back, and a
    /// region's caller leaves the way its region body did.
    fn ret(&mut self, flow: Flow, end: K<'a>) -> R<()> {
        let (K::End(args, fp, here, lend), Some(mut frame)) = (end, self.frames.pop()) else {
            return broken("a call returned with no frame");
        };
        let (v, exit) = match flow {
            Flow::Return(v) => (v, frame.pending.take()),
            Flow::Exit(f) => (V::Unit, Some(*f)),
            _ => (V::Unit, frame.pending.take()),
        };
        let lent = self.funcs[frame.f].params.iter().filter(|(_, lent)| *lent);
        let back: Vec<V> = lent
            .map(|(l, _)| std::mem::take(&mut frame.locals[*l]))
            .collect();
        (self.at, self.cur) = (here, fp);
        self.hand_back(args, fp, back)?;
        match (lend, exit) {
            (None, _) => self.vals.push(v),
            // A generator's region is a loop body: `break` ends the loop.
            (Some(_), None) | (Some(false), Some(Flow::Break)) => {}
            (Some(_), Some(f)) => return self.leave(f),
        }
        Ok(())
    }
    /// Leaves by `flow` up to what takes it: a loop, a region body's end, a call's end.
    fn leave(&mut self, mut flow: Flow) -> R<()> {
        while let Some(k) = self.ks.pop() {
            match k {
                K::Loop(..) if matches!(flow, Flow::Break) => return Ok(()),
                K::Loop(..) | K::Resume(..) if matches!(flow, Flow::Continue) => {
                    return self.step(k)
                }
                K::Resume(here, fp) => {
                    (self.at, self.cur) = (here, fp);
                    flow = Flow::Exit(Box::new(flow));
                }
                K::Lent(_, fp, _) => {
                    self.step(k)?;
                    // The rest of the lender still runs; the caller leaves after it.
                    self.frames[fp].pending = Some(flow);
                    return Ok(());
                }
                K::End(..) => return self.ret(flow, k),
                _ => {}
            }
        }
        broken("a way out with nothing to take it")
    }
    fn step(&mut self, k: K<'a>) -> R<()> {
        match k {
            K::Block(b, fp) => {
                self.cur = fp;
                if let Some((s, rest)) = b.split_first() {
                    self.ks.push(K::Block(rest, fp));
                    self.stmt(s, fp)?;
                }
            }
            K::Done(s, fp) => self.done(s, fp)?,
            K::Loop(body, step, fp) => {
                self.ks.extend([k, K::Block(body, fp), K::Block(step, fp)]);
            }
            K::Expr(e, fp) => self.expr(e, fp)?,
            K::Arg(Arg::Value(e), fp) => self.expr(e, fp)?,
            // Nothing writes a viewed place during the call, so its value is what the callee
            // would see through the view.
            K::Arg(Arg::View(p), fp) => {
                let v = self.place(fp, p)?.clone();
                self.vals.push(v);
            }
            K::Arg(Arg::Lend(_), _) => self.vals.push(V::Unit),
            K::Node(e, fp, here) => self.node(e, fp, here)?,
            K::Mark => self.out.mark(),
            K::Resume(here, fp) => (self.at, self.cur) = (here, fp),
            K::Lent(p, fp, here) => {
                (self.at, self.cur) = (here, fp);
                let Some(r) = self.frames[fp].region else {
                    return broken("lend with no caller code");
                };
                self.lent_back(fp, r)?;
                let v = std::mem::take(&mut self.frames[r.fp].locals[r.var]);
                *self.place(fp, p)? = v;
            }
            K::End(..) => self.ret(Flow::Normal, k)?,
        }
        Ok(())
    }
    /// Contract 4 (a `lend` point): the lender's lent parameters and the region's lent places
    /// trade what they hold, around the region's code.
    fn lent_back(&mut self, fp: usize, r: Region<'a>) -> R<()> {
        let funcs: &'a [Func<CTy>] = self.funcs;
        let lent = funcs[self.frames[fp].f].params.iter().filter(|p| p.1);
        for ((l, _), p) in lent.zip(lent_places(r.args)) {
            let v = std::mem::take(&mut self.frames[fp].locals[*l]);
            self.frames[fp].locals[*l] = std::mem::replace(self.place(r.fp, p)?, v);
        }
        Ok(())
    }
    fn place(&mut self, fp: usize, p: &Place) -> R<&mut V> {
        Ok(match p {
            Place::Local(i) => &mut self.frames[fp].locals[*i],
            Place::Global(i) => &mut self.globals[*i],
            Place::Field(b, i) => match self.place(fp, b)? {
                V::Agg(fs) | V::Clo(_, fs) => &mut fs[*i],
                _ => return broken("field of a value of another kind"),
            },
            // A lent slot holds its source's shared storage, so reading through it is the slot.
            Place::Through(b) => self.place(fp, b)?,
            Place::Deref(b) => match self.place(fp, b)?.clone() {
                V::Ref(Some(f), l) => &mut self.frames[f].locals[l],
                V::Ref(None, g) => &mut self.globals[g],
                _ => return broken("deref of a value of another kind"),
            },
            Place::Variant(b, _) => match self.place(fp, b)? {
                V::Union(_, v) => v,
                _ => return broken("variant of a value of another kind"),
            },
            Place::Slot(b, l) => {
                let V::Int(i) = self.frames[fp].locals[*l] else {
                    return broken("a cell index that is not an Int");
                };
                let V::Raw(r) = self.place(fp, b)? else {
                    return broken("a cell of a value that is not storage");
                };
                match usize::try_from(i)
                    .ok()
                    .and_then(|i| Rc::make_mut(r).get_mut(i))
                {
                    Some(v) => v,
                    None => return broken("a cell outside its storage"),
                }
            }
        })
    }
    /// The operands on `vals`, with each lent place handed over.
    fn take_args(&mut self, args: &'a [Arg<CTy>], fp: usize) -> R<Vec<V>> {
        let mut vals = self.vals.split_off(self.vals.len() - args.len());
        for (v, a) in vals.iter_mut().zip(args) {
            if let Arg::Lend(p) = a {
                *v = std::mem::take(self.place(fp, p)?);
            }
        }
        Ok(vals)
    }
    fn hand_back(&mut self, args: &'a [Arg<CTy>], fp: usize, back: Vec<V>) -> R<()> {
        for (p, v) in lent_places(args).zip(back) {
            *self.place(fp, p)? = v;
        }
        Ok(())
    }
    fn pop(&mut self) -> R<V> {
        self.vals
            .pop()
            .map_or_else(|| broken("an operand that was never worked out"), Ok)
    }
    /// A statement starts: what it needs worked out first goes on above it.
    fn stmt(&mut self, s: &'a Stmt<CTy>, fp: usize) -> R<()> {
        match s {
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Fact(e)
            | Stmt::If(e, ..)
            | Stmt::Switch(e, _)
            | Stmt::Return(Some(e))
            | Stmt::Check { cond: e, .. }
            | Stmt::Yield(e) => self.ks.extend([K::Done(s, fp), K::Expr(e, fp)]),
            Stmt::Drop(p) => *self.place(fp, p)? = V::Unit,
            Stmt::Loop(body, step, _) => self
                .ks
                .extend([K::Loop(body, step, fp), K::Block(body, fp)]),
            Stmt::Break => return self.leave(Flow::Break),
            Stmt::Continue => return self.leave(Flow::Continue),
            Stmt::Return(None) => return self.leave(Flow::Return(V::Unit)),
            Stmt::Region { target, args, .. } => {
                self.ks.push(K::Done(s, fp));
                self.ks.extend(args.iter().rev().map(|a| K::Arg(a, fp)));
                // A generator value's walk calls the closure it holds, captures first.
                if let Target::Value(c) = target {
                    self.ks.push(K::Expr(c, fp));
                }
            }
            Stmt::LendOut(p) => {
                let Some(r) = self.frames[fp].region else {
                    return broken("lend with no caller code");
                };
                let v = std::mem::take(self.place(fp, p)?);
                self.frames[r.fp].locals[r.var] = v;
                self.lent_back(fp, r)?;
                self.ks
                    .extend([K::Lent(p, fp, self.at), K::Block(r.body, r.fp)]);
            }
            Stmt::Event(_) if self.out.showing() => {}
            Stmt::Event(ev) => {
                self.ks.push(K::Done(s, fp));
                self.ks
                    .extend(ev.vals.iter().rev().flat_map(|v| [K::Expr(v, fp), K::Mark]));
            }
        }
        Ok(())
    }
    /// A statement whose operands are worked out ends.
    fn done(&mut self, s: &'a Stmt<CTy>, fp: usize) -> R<()> {
        match s {
            Stmt::Let(l, _) => self.frames[fp].locals[*l] = self.pop()?,
            Stmt::Assign(p, _) => {
                let v = self.pop()?;
                *self.place(fp, p)? = v;
            }
            Stmt::Expr(_) => _ = self.pop()?,
            Stmt::Fact(_) => {
                if !matches!(self.pop()?, V::Bool(true)) {
                    return broken("a fact lowering states is false");
                }
            }
            Stmt::If(_, a, b) => {
                let V::Bool(c) = self.pop()? else {
                    return broken("if on a non-Bool");
                };
                self.ks.push(K::Block(if c { a } else { b }, fp));
            }
            Stmt::Switch(_, arms) => {
                let V::Int(i) = self.pop()? else {
                    return broken("switch on a non-Int");
                };
                self.ks.push(K::Block(&arms[i as usize], fp));
            }
            Stmt::Return(_) => {
                let v = self.pop()?;
                return self.leave(Flow::Return(v));
            }
            Stmt::Check {
                kind, msg, site, ..
            } => {
                let V::Bool(ok) = self.pop()? else {
                    return broken("check on a non-Bool");
                };
                if !ok {
                    self.enter(*site);
                    return Err(Trap {
                        msg: msg.clone(),
                        ..Fault::Check(*kind).into()
                    });
                }
            }
            Stmt::Region {
                target,
                args,
                var,
                lend,
                body,
                site,
                ..
            } => {
                let vals = self.take_args(args, fp)?;
                let (f, mut caps) = match target {
                    Target::Inst(f) => (*f, Vec::new()),
                    Target::Value(_) => match self.pop()? {
                        V::Clo(f, caps) => (f, caps),
                        _ => return broken("a walk of a non-function"),
                    },
                    _ => return broken("an unresolved region call reached the interpreter"),
                };
                caps.extend(vals);
                let here = self.enter(*site);
                let r = Region {
                    fp,
                    body,
                    var: *var,
                    args,
                };
                self.call(f, caps, Some(r), K::End(args, fp, here, Some(*lend)))?;
            }
            Stmt::Yield(_) => {
                let v = self.pop()?;
                let Some(r) = self.frames[fp].region else {
                    return broken("yield with no caller code");
                };
                self.frames[r.fp].locals[r.var] = v;
                self.ks
                    .extend([K::Resume(self.at, fp), K::Block(r.body, r.fp)]);
            }
            Stmt::Event(ev) => {
                let n = ev.vals.len();
                self.vals.truncate(self.vals.len() - n);
                self.out.fire(ev.kind.clone(), ev.func, ev.site, n);
            }
            _ => return broken("a statement with no operands ended"),
        }
        Ok(())
    }
    /// An expression starts: a leaf's value goes on `vals`, a node's operands go on above it.
    fn expr(&mut self, e: &'a Expr<CTy>, fp: usize) -> R<()> {
        let v = match &e.kind {
            EK::Int(i) => V::Int(*i),
            EK::F64(b) => V::F64(f64::from_bits(*b)),
            EK::Bool(b) => V::Bool(*b),
            EK::Text(t) => V::Raw(Rc::new(t.bytes().map(V::Char).collect())),
            EK::Unit => V::Unit,
            EK::DomLen(_) | EK::DomLo(_) | EK::DomHeld(_) | EK::DomCounted(_) => {
                return broken("a domain value the link step did not resolve")
            }
            EK::HasBound(..) | EK::TypeValue(_) => return broken("a node the link step removes"),
            EK::Pass(..) => return broken("a place passed before ownership decided how"),
            EK::Copy(p) | EK::Move(p) | EK::Lent(p) => self.place(fp, p)?.clone(),
            EK::AddrOf(p) => match p {
                Place::Local(l) => V::Ref(Some(fp), *l),
                Place::Global(g) => V::Ref(None, *g),
                _ => return broken("a reference to part of a variable"),
            },
            EK::Tag(p) => match self.place(fp, p)? {
                V::Union(i, _) => V::Int(*i as i64),
                _ => return broken("tag of a value of another kind"),
            },
            // In raw IR a function value is the closure itself: which set it sits in changes nothing.
            EK::Inject(x) | EK::Widen(x) => return Ok(self.ks.push(K::Expr(x, fp))),
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                self.ks.push(K::Node(e, fp, 0));
                return Ok(self.ks.extend(xs.iter().rev().map(|x| K::Expr(x, fp))));
            }
            EK::MakeUnion(_, x) => return Ok(self.ks.extend([K::Node(e, fp, 0), K::Expr(x, fp)])),
            EK::Call(Target::Inst(_), args, site) => {
                let here = self.enter(*site);
                self.ks.push(K::Node(e, fp, here));
                return Ok(self.ks.extend(args.iter().rev().map(|a| K::Arg(a, fp))));
            }
            EK::Call(..) => return broken("an unresolved call reached the interpreter"),
            EK::CallValue(c, args, _) => {
                self.ks.push(K::Node(e, fp, 0));
                self.ks.extend(args.iter().rev().map(|a| K::Arg(a, fp)));
                return Ok(self.ks.push(K::Expr(c, fp)));
            }
            EK::Intr(op, args, site) => {
                if op.checked() {
                    self.enter(*site);
                }
                self.ks.push(K::Node(e, fp, 0));
                return Ok(self.ks.extend(args.iter().rev().map(|a| K::Arg(a, fp))));
            }
        };
        self.vals.push(v);
        Ok(())
    }
    /// A node whose operands are worked out: its value, or the call that gives it.
    fn node(&mut self, e: &'a Expr<CTy>, fp: usize, here: u32) -> R<()> {
        let v = match &e.kind {
            EK::MakeStruct(xs) => V::Agg(self.vals.split_off(self.vals.len() - xs.len())),
            EK::MakeClosure(xs) => {
                let CTy::Clo(k) = &e.ty else {
                    return broken("closure of a non-closure type");
                };
                V::Clo(
                    self.p.index[&**k],
                    self.vals.split_off(self.vals.len() - xs.len()),
                )
            }
            EK::MakeUnion(i, _) => V::Union(*i, Box::new(self.pop()?)),
            EK::Call(Target::Inst(f), args, _) => {
                let vals = self.take_args(args, fp)?;
                return self.call(*f, vals, None, K::End(args, fp, here, None));
            }
            EK::CallValue(_, args, site) => {
                let vals = self.take_args(args, fp)?;
                let V::Clo(f, mut caps) = self.pop()? else {
                    return broken("call of a non-function");
                };
                caps.extend(vals);
                let here = self.enter(*site);
                return self.call(f, caps, None, K::End(args, fp, here, None));
            }
            EK::Intr(op, args, _) => self.intr(*op, args, fp, &e.ty)?,
            _ => return broken("a leaf with operands"),
        };
        self.vals.push(v);
        Ok(())
    }
    /// A site of the user's file starts running; inside std (origin 0) the origin stays the
    /// caller's.
    fn enter(&mut self, site: Site) -> u32 {
        let o = self.funcs[self.frames[self.cur].f].origins[site as usize];
        if o != 0 {
            self.at = o;
        }
        self.at
    }
    /// The storage a lent operand names, to take from or write.
    fn lent_raw(&mut self, a: &'a Arg<CTy>, fp: usize) -> R<&mut Rc<Vec<V>>> {
        match a {
            Arg::Lend(p) => match self.place(fp, p)? {
                V::Raw(r) => Ok(r),
                _ => broken("a lent operand that is not storage"),
            },
            _ => broken("storage written without a lend"),
        }
    }
    /// `op` on its operands' values `xs` (a lent operand's is its place, in `args`).
    fn intr(&mut self, op: Intr, args: &'a [Arg<CTy>], fp: usize, ty: &CTy) -> R<V> {
        let mut xs = self.vals.split_off(self.vals.len() - args.len());
        if ops::on_scalars(op) {
            let Some(v) = model::scalar(op, &xs) else {
                return broken("operands of kinds the operation does not take");
            };
            return v.map_err(|t| model::fault(t).into());
        }
        if op == Intr::ReadInt {
            let t = self.input.token(&mut self.out);
            let f = |f| Trap::at_token(model::fault(f), t.as_deref());
            return model::read_int(t.as_deref()).map_err(f);
        }
        // A storage row's operands are stores, not scalars; `ops::machine` hands it back.
        if ops::MACHINE.contains(&op) && args.iter().all(|a| matches!(a, Arg::Value(_))) {
            let xs: Vec<_> = xs.iter().filter_map(scalar).collect();
            let m = ops::Machine {
                input: &mut self.input,
                out: &mut self.out,
                rand: &mut self.rand,
            };
            let r = (xs.len() == args.len()).then(|| ops::machine(op, &xs, m));
            if let Some(Some(r)) = r {
                return Ok(r?.map_or(V::Unit, value));
            }
        }
        Ok(match op {
            Intr::RawEmpty => V::Raw(Rc::default()),
            Intr::RawNew | Intr::RawCap => {
                let n = int(&xs[0])?;
                let fill = match op {
                    Intr::RawNew => std::mem::take(&mut xs[1]),
                    _ => V::Unit,
                };
                let n = self.room.cells(self.p, ty, n)?;
                V::Raw(Rc::new(vec![fill; n]))
            }
            Intr::RawTake => {
                let i = int(&xs[1])?;
                let xs = Rc::make_mut(self.lent_raw(&args[0], fp)?);
                let i = ops::cell(i, xs.len(), false)?;
                std::mem::take(&mut xs[i])
            }
            Intr::RawGet => {
                let V::Raw(r) = &xs[0] else {
                    return broken("read of non-storage");
                };
                let i = int(&xs[1])?;
                r[ops::cell(i, r.len(), false)?].clone()
            }
            Intr::Out => {
                let text = text(&xs)?;
                self.out.text.push_str(&text);
                V::Unit
            }
            Intr::ParseF64 => V::F64(ops::f64_token(&text(&xs)?)?),
            Intr::RawSet => {
                let i = int(&xs[1])?;
                let x = std::mem::take(&mut xs[2]);
                let xs = Rc::make_mut(self.lent_raw(&args[0], fp)?);
                let i = ops::cell(i, xs.len(), true)?;
                xs[i] = x;
                V::Unit
            }
            _ => return broken("a scalar operation outside `ops::scalar`"),
        })
    }
}

fn int(v: &V) -> R<i64> {
    match v {
        V::Int(i) => Ok(*i),
        _ => broken("an Int operand of another kind"),
    }
}
/// The first `xs[1]` characters of the storage `xs[0]` (`ops::out_len`).
fn text(xs: &[V]) -> R<String> {
    let (V::Int(n), V::Raw(r)) = (&xs[1], &xs[0]) else {
        return broken("text of non-storage");
    };
    Ok(ops::text(*n, r.iter().map(scalar))?)
}

fn scalar(v: &V) -> Option<ops::Scalar> {
    Some(match *v {
        V::Int(i) => ops::Scalar::Int(i),
        V::U64(u) => ops::Scalar::U64(u),
        V::I128(w) => ops::Scalar::I128(w),
        V::F64(x) => ops::Scalar::F64(x.to_bits()),
        V::Bool(b) => ops::Scalar::Bool(b),
        V::Char(c) => ops::Scalar::Char(c),
        _ => return None,
    })
}

fn value(s: ops::Scalar) -> V {
    match s {
        ops::Scalar::Int(i) => V::Int(i),
        ops::Scalar::U64(u) => V::U64(u),
        ops::Scalar::I128(w) => V::I128(w),
        ops::Scalar::F64(x) => V::F64(f64::from_bits(x)),
        ops::Scalar::Bool(b) => V::Bool(b),
        ops::Scalar::Char(c) => V::Char(c),
    }
}

fn lent_places(args: &[Arg<CTy>]) -> impl Iterator<Item = &Place> {
    args.iter().filter_map(|a| match a {
        Arg::Lend(p) => Some(p),
        Arg::Value(_) | Arg::View(_) => None,
    })
}
