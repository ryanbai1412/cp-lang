//! Contract 7: the reference interpreter. Written for clarity, not speed. It
//! runs raw instance IR (calls through function values are dynamic) and
//! canonical IR (they are branches), so the two can be compared.
//! Each scalar op's meaning is its own (`model`), written from the spec and not
//! from `ops`; `F64` arithmetic and its fns (IEEE, the C library's) are the one
//! source it shares with the engine and the C++ (decision 731).
use cpl_ir::ir::*;
use cpl_ir::ops::{self, Fault};
use cpl_ir::prog::{CTy, Program};
use cpl_ir::run::{Calls, Room, RunInput, Written};
pub use cpl_ir::run::{Outcome, Trap};
use cpl_ir::session::{Backend, Ran};
use cpl_ty::intr::*;
use std::rc::Rc;

pub mod model;
mod session;
mod value;

pub use session::Interp;

#[derive(Clone, Debug, Default)]
pub enum V {
    #[default]
    Unit,
    Int(i64),
    Bool(bool),
    Char(u8),
    U64(u64),
    I128(Box<i128>),
    F64(f64),
    /// A struct's fields, shared until one is written, as storage is.
    Agg(Rc<Vec<V>>),
    /// Storage is shared until written, so a copy costs nothing until then.
    Raw(Rc<Vec<V>>),
    Clo(u32, Box<Vec<V>>),
    /// A `var` in a frame still on the stack (`None`: a global).
    Ref(Option<u32>, u32),
    Union(u32, Box<V>),
}

// Small values move in registers: the walk copies them at every node.
const _: () = assert!(std::mem::size_of::<V>() == 16);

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

struct Machine<'a> {
    p: &'a Program,
    funcs: &'a [Func<CTy>],
    globals: Vec<V>,
    frames: Vec<Frame<'a>>,
    out: Written,
    input: ops::Input,
    rand: u64,
    /// The origin of the innermost site of the user's file that is running.
    at: u32,
    /// The frame whose code is running: a region body runs in its caller's.
    cur: usize,
    room: Room,
    deep: usize,
    too_deep: bool,
    /// Emptied locals of returned calls, reused so a call allocates none.
    spare: Vec<Vec<V>>,
    calls: Calls,
    steps: session::Steps<'a>,
}
/// A trap on its way out, boxed: every node of the walk returns an `R`, so its error stays one
/// word and an `Ok` carries no trap-sized payload.
struct Stop(Box<Trap>);
impl From<Trap> for Stop {
    fn from(t: Trap) -> Stop {
        Stop(Box::new(t))
    }
}
impl From<Fault> for Stop {
    fn from(f: Fault) -> Stop {
        Trap::from(f).into()
    }
}
type R<T> = Result<T, Stop>;

/// A run past the depth cap (`Limits::oracle_depth`): no run to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooDeep;

/// One run to its end: `Interp::new(p, funcs).start(input)`, run.
pub fn run(p: &Program, funcs: &[Func<CTy>], input: RunInput) -> Result<Outcome, TooDeep> {
    let interp = Interp::new(p, funcs);
    let mut run = interp.start(input);
    match run.run() {
        Ran::TooDeep => Err(TooDeep),
        Ran::Ended | Ran::Paused | Ran::Cancelled => Ok(run.outcome()),
    }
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
    /// Runs a fn. Returns its result, what its lent parameters hold now, and how a region body left, if it did.
    fn call(
        &mut self,
        f: usize,
        args: Vec<V>,
        region: Option<Region<'a>>,
    ) -> R<(V, Vec<V>, Option<Flow>)> {
        // A replayed step was logged when it first ran.
        let logged = self.live();
        if logged {
            self.calls.enter(f, self.frames.len());
        }
        let ran = self.called(f, args, region);
        if logged {
            self.calls.leave(f);
        }
        ran
    }
    fn called(
        &mut self,
        f: usize,
        args: Vec<V>,
        region: Option<Region<'a>>,
    ) -> R<(V, Vec<V>, Option<Flow>)> {
        self.tick()?;
        let func: &'a Func<CTy> = &self.funcs[f];
        let mut locals = self.spare.pop().unwrap_or_default();
        locals.resize(func.locals.len(), V::Unit);
        let mut args = args;
        for ((l, _), a) in func.params.iter().zip(args.drain(..)) {
            locals[*l] = a;
        }
        self.spare.push(args);
        // Spec 9.6: no depth counting in the language; the stack runs out at the run's limit.
        self.room.stack.enter(f, self.frames.len())?;
        // Each call nests on the host stack; past the cap the oracle gives no run.
        if self.frames.len() >= self.deep {
            self.too_deep = true;
            return Err(Fault::StackExhausted.into());
        }
        let parent = (!self.frames.is_empty()).then_some(self.cur);
        self.frames.push(Frame {
            locals,
            f,
            parent,
            origin: self.at,
            region,
            pending: None,
        });
        let fp = self.frames.len() - 1;
        self.cur = fp;
        let flow = self.block(&func.body, fp)?;
        let Some(mut frame) = self.frames.pop() else {
            return broken("a call returned with no frame");
        };
        self.cur = frame.parent.unwrap_or(0);
        let (ret, exit) = match flow {
            Flow::Return(v) => (v, frame.pending.take()),
            Flow::Exit(f) => (V::Unit, Some(*f)),
            _ => (V::Unit, frame.pending.take()),
        };
        // What the lent parameters hold now goes back to the caller's places.
        let back = func
            .params
            .iter()
            .filter(|(_, m)| m.lent())
            .map(|(l, _)| std::mem::take(&mut frame.locals[*l]))
            .collect();
        frame.locals.clear();
        self.spare.push(frame.locals);
        Ok((ret, back, exit))
    }
    /// Contract 4 (a `lend` point): the lender's lent parameters and the region's lent places
    /// trade what they hold, around the region's code.
    fn lent_back(&mut self, fp: usize, r: Region<'a>) -> R<()> {
        let funcs: &'a [Func<CTy>] = self.funcs;
        let lent = funcs[self.frames[fp].f]
            .params
            .iter()
            .filter(|p| p.1.lent());
        for ((l, _), p) in lent.zip(lent_places(r.args)) {
            let v = std::mem::take(&mut self.frames[fp].locals[*l]);
            self.frames[fp].locals[*l] = std::mem::replace(self.place(r.fp, p)?, v);
        }
        Ok(())
    }
    /// `place` for a read: shared fields and storage stay shared, where `place` unshares them.
    fn peek(&self, fp: usize, p: &Place) -> R<&V> {
        Ok(match p {
            Place::Walked(gen, ..) => match *gen {},
            Place::Local(i) => &self.frames[fp].locals[*i],
            Place::Global(i) => &self.globals[*i],
            Place::Named(c) => match *c {},
            Place::Field(b, i) => {
                let fs: &[V] = match self.peek(fp, b)? {
                    V::Agg(fs) => fs,
                    V::Clo(_, fs) => fs,
                    V::Unit
                    | V::Int(_)
                    | V::Bool(_)
                    | V::Char(_)
                    | V::U64(_)
                    | V::I128(_)
                    | V::F64(_)
                    | V::Raw(_)
                    | V::Ref(..)
                    | V::Union(..) => {
                        return broken("field of a value of another kind");
                    }
                };
                &fs[*i]
            }
            Place::Through(b) => self.peek(fp, b)?,
            Place::Deref(b) => {
                let V::Ref(f, l) = self.peek(fp, b)? else {
                    return broken("deref of a value of another kind");
                };
                match f {
                    Some(f) => &self.frames[*f as usize].locals[*l as usize],
                    None => &self.globals[*l as usize],
                }
            }
            Place::Variant(b, _) => {
                let V::Union(_, v) = self.peek(fp, b)? else {
                    return broken("variant of a value of another kind");
                };
                v
            }
            Place::Slot(b, l) => {
                let V::Int(i) = self.frames[fp].locals[*l] else {
                    return broken("a cell index that is not an Int");
                };
                let V::Raw(r) = self.peek(fp, b)? else {
                    return broken("a cell of a value that is not storage");
                };
                match r.get(usize::try_from(i).unwrap_or(usize::MAX)) {
                    Some(v) => v,
                    None => return broken("a cell outside its storage"),
                }
            }
        })
    }
    fn place(&mut self, fp: usize, p: &Place) -> R<&mut V> {
        Ok(match p {
            Place::Walked(gen, ..) => match *gen {},
            Place::Local(i) => &mut self.frames[fp].locals[*i],
            Place::Global(i) => &mut self.globals[*i],
            Place::Named(c) => match *c {},
            Place::Field(b, i) => match self.place(fp, b)? {
                V::Agg(fs) => &mut Rc::make_mut(fs)[*i],
                V::Clo(_, fs) => &mut fs[*i],
                _ => return broken("field of a value of another kind"),
            },
            // A lent slot holds its source's shared storage, so reading through it is the slot.
            Place::Through(b) => self.place(fp, b)?,
            Place::Deref(b) => match self.peek(fp, b)?.clone() {
                V::Ref(Some(f), l) => &mut self.frames[f as usize].locals[l as usize],
                V::Ref(None, g) => &mut self.globals[g as usize],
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
                // A negative index is past the end too.
                match Rc::make_mut(r).get_mut(usize::try_from(i).unwrap_or(usize::MAX)) {
                    Some(v) => v,
                    None => return broken("a cell outside its storage"),
                }
            }
        })
    }
    /// Evaluates arguments: values first, then each lent place is handed over.
    fn pass(&mut self, args: &'a [Arg<CTy>], fp: usize) -> R<Vec<V>> {
        let mut vals = self.spare.pop().unwrap_or_default();
        for a in args {
            // Nothing writes a viewed place during the call, so its value is what the callee
            // would see through the view.
            vals.push(match a {
                Arg::Lend(_) => V::Unit,
                a => self.arg(a, fp)?,
            });
        }
        for (i, a) in args.iter().enumerate() {
            if let Arg::Lend(p) = a {
                vals[i] = std::mem::take(self.place(fp, p)?);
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
    /// A loop's step, then its jump back to the top, which is a step.
    fn step_back(&mut self, step: &'a [Stmt<CTy>], fp: usize) -> R<()> {
        self.block(step, fp)?;
        self.tick()
    }
    fn block(&mut self, b: &'a [Stmt<CTy>], fp: usize) -> R<Flow> {
        for s in b {
            match s {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(l, e) => self.frames[fp].locals[*l] = self.expr(e, fp)?,
                Stmt::Assign(p, e) => {
                    let v = self.expr(e, fp)?;
                    put(self.place(fp, p)?, v);
                }
                Stmt::Expr(e) => forget_scalar(self.expr(e, fp)?),
                Stmt::Drop(p) => put(self.place(fp, p)?, V::Unit),
                Stmt::Fact(c) => {
                    if !matches!(self.expr(c, fp)?, V::Bool(true)) {
                        return broken("a fact lowering states is false");
                    }
                }
                Stmt::If(c, a, b2) => {
                    let V::Bool(c) = self.expr(c, fp)? else {
                        return broken("if on a non-Bool");
                    };
                    match self.block(if c { a } else { b2 }, fp)? {
                        Flow::Normal => {}
                        f => return Ok(f),
                    }
                }
                Stmt::Loop(body, step, _) => loop {
                    match self.block(body, fp)? {
                        Flow::Break => break,
                        f @ (Flow::Return(_) | Flow::Exit(_)) => return Ok(f),
                        Flow::Normal | Flow::Continue => {}
                    }
                    self.step_back(step, fp)?;
                },
                Stmt::Switch(c, arms) => {
                    let V::Int(i) = self.expr(c, fp)? else {
                        return broken("switch on a non-Int");
                    };
                    match self.block(&arms[i as usize], fp)? {
                        Flow::Normal => {}
                        f => return Ok(f),
                    }
                }
                Stmt::Break => return Ok(Flow::Break),
                Stmt::Continue => return Ok(Flow::Continue),
                Stmt::Return(e) => {
                    let v = match e {
                        Some(e) => self.expr(e, fp)?,
                        None => V::Unit,
                    };
                    return Ok(Flow::Return(v));
                }
                Stmt::Check {
                    kind,
                    cond,
                    msg,
                    site,
                } => {
                    let V::Bool(ok) = self.expr(cond, fp)? else {
                        return broken("check on a non-Bool");
                    };
                    if !ok {
                        self.enter(*site);
                        return Err(check_failed(*kind, msg));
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
                    // A generator value's walk calls the closure it holds, captures first.
                    let (f, mut vals) = match target {
                        Target::Inst(f) => (*f, Vec::new()),
                        Target::Value(c) => match self.expr(c, fp)? {
                            V::Clo(f, caps) => (f as usize, *caps),
                            _ => return broken("a walk of a non-function"),
                        },
                        _ => return broken("an unresolved region call reached the interpreter"),
                    };
                    vals.extend(self.pass(args, fp)?);
                    let here = self.enter(*site);
                    let (_, back, exit) = self.call(
                        f,
                        vals,
                        Some(Region {
                            fp,
                            body,
                            var: *var,
                            args,
                        }),
                    )?;
                    self.at = here;
                    self.hand_back(args, fp, back)?;
                    match exit {
                        None => {}
                        // A generator's region is a loop body: `break` ends the loop.
                        Some(Flow::Break) if !*lend => {}
                        Some(f) => return Ok(f),
                    }
                }
                Stmt::Yield(e) => {
                    let v = self.expr(e, fp)?;
                    let Some(r) = self.frames[fp].region else {
                        return broken("yield with no caller code");
                    };
                    self.frames[r.fp].locals[r.var] = v;
                    let (here, was) = (self.at, self.cur);
                    self.cur = r.fp;
                    let flow = self.block(r.body, r.fp)?;
                    (self.at, self.cur) = (here, was);
                    match flow {
                        Flow::Normal | Flow::Continue => {}
                        other => return Ok(Flow::Exit(Box::new(other))),
                    }
                }
                Stmt::LendOut(p) => {
                    let Some(r) = self.frames[fp].region else {
                        return broken("lend with no caller code");
                    };
                    let v = std::mem::take(self.place(fp, p)?);
                    self.frames[r.fp].locals[r.var] = v;
                    self.lent_back(fp, r)?;
                    let (here, was) = (self.at, self.cur);
                    self.cur = r.fp;
                    let flow = self.block(r.body, r.fp)?;
                    (self.at, self.cur) = (here, was);
                    self.lent_back(fp, r)?;
                    let v = std::mem::take(&mut self.frames[r.fp].locals[r.var]);
                    *self.place(fp, p)? = v;
                    if let Some(f) = self.lent_out(fp, flow) {
                        return Ok(f);
                    }
                }
                Stmt::Event(_) if self.out.showing() => {}
                Stmt::Event(ev) => {
                    for v in &ev.vals {
                        self.out.mark();
                        self.expr(v, fp)?;
                    }
                    let n = ev.vals.len();
                    self.out.fire(ev.kind.clone(), ev.func, ev.site, n);
                }
            }
        }
        Ok(Flow::Normal)
    }
    fn do_call(&mut self, f: usize, args: &'a [Arg<CTy>], fp: usize) -> R<V> {
        let vals = self.pass(args, fp)?;
        let (ret, back, _) = self.call(f, vals, None)?;
        self.hand_back(args, fp, back)?;
        Ok(ret)
    }
    /// An operand's value: a value, or a viewed place's.
    fn arg(&mut self, a: &'a Arg<CTy>, fp: usize) -> R<V> {
        match a {
            Arg::Value(e) => self.expr(e, fp),
            Arg::View(p) => Ok(dup(self.peek(fp, p)?)),
            Arg::Lend(_) => broken("lent operand"),
        }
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
    /// The first `args[1]` characters of the storage `args[0]` (`ops::out_len`).
    fn text(&mut self, args: &'a [Arg<CTy>], fp: usize) -> R<String> {
        let (n, V::Raw(r)) = (self.int(&args[1], fp)?, self.arg(&args[0], fp)?) else {
            return broken("text of non-storage");
        };
        Ok(ops::text(n, r.iter().map(scalar))?)
    }
    fn int(&mut self, a: &'a Arg<CTy>, fp: usize) -> R<i64> {
        match self.arg(a, fp)? {
            V::Int(i) => Ok(i),
            _ => broken("an Int operand of another kind"),
        }
    }
    fn expr(&mut self, e: &'a Expr<CTy>, fp: usize) -> R<V> {
        Ok(match &e.kind {
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Kept(gen, ..) => match *gen {},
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
            EK::Copy(p) | EK::Move(p) | EK::Lent(p) => dup(self.peek(fp, p)?),
            EK::AddrOf(p) => match p {
                Place::Local(l) => V::Ref(Some(fp as u32), *l as u32),
                Place::Global(g) => V::Ref(None, *g as u32),
                _ => return broken("a reference to part of a variable"),
            },
            EK::Tag(p) => match self.peek(fp, p)? {
                V::Union(i, _) => V::Int(i64::from(*i)),
                _ => return broken("tag of a value of another kind"),
            },
            EK::MakeStruct(xs) => {
                let mut fs = Vec::with_capacity(xs.len());
                for x in xs {
                    fs.push(self.expr(x, fp)?);
                }
                V::Agg(Rc::new(fs))
            }
            EK::MakeClosure(xs) => {
                let mut fs = Vec::with_capacity(xs.len());
                for x in xs {
                    fs.push(self.expr(x, fp)?);
                }
                let CTy::Clo(k) = &e.ty else {
                    return broken("closure of a non-closure type");
                };
                V::Clo(self.p.index[&**k] as u32, Box::new(fs))
            }
            // In raw IR a function value is the closure itself: which set it sits in changes nothing.
            EK::Inject(x) | EK::Widen(x) => self.expr(x, fp)?,
            EK::MakeUnion(i, x) => V::Union(*i as u32, Box::new(self.expr(x, fp)?)),
            EK::Call(Target::Inst(f), args, site) => {
                let here = self.enter(*site);
                let v = self.do_call(*f, args, fp)?;
                self.at = here;
                v
            }
            EK::Call(..) => return broken("an unresolved call reached the interpreter"),
            EK::CallValue(c, args, site) => {
                let V::Clo(f, caps) = self.expr(c, fp)? else {
                    return broken("call of a non-function");
                };
                let mut vals = *caps;
                vals.extend(self.pass(args, fp)?);
                let here = self.enter(*site);
                let (v, back, _) = self.call(f as usize, vals, None)?;
                self.at = here;
                self.hand_back(args, fp, back)?;
                v
            }
            EK::Intr(op, args, site) => {
                if ops::can_fault(*op) {
                    self.enter(*site);
                }
                self.intr(*op, args, fp, &e.ty)?
            }
        })
    }
    /// A site of the user's file or a library's starts running; inside std (origin 0) the
    /// origin stays the caller's.
    /// After a `lend` whose caller's code left by `flow`: a steered generator stops when the
    /// loop leaves, as at a `yield`; the rest of a lender runs, and the caller leaves after it.
    fn lent_out(&mut self, fp: usize, flow: Flow) -> Option<Flow> {
        let steered = matches!(
            self.funcs[self.frames[fp].f].region,
            Some((Hands::Steered, _))
        );
        match flow {
            Flow::Normal => None,
            Flow::Continue if steered => None,
            other if steered => Some(Flow::Exit(Box::new(other))),
            other => self.frames[fp].pending.replace(other).and(None),
        }
    }
    fn enter(&mut self, site: Site) -> u32 {
        let o = self.funcs[self.frames[self.cur].f].origins[site as usize];
        if o != 0 {
            self.at = o;
        }
        self.at
    }
    /// A scalar operation: at most three operands, held without an allocation per operation.
    fn on_scalars(&mut self, op: Intr, args: &'a [Arg<CTy>], fp: usize) -> R<V> {
        let mut xs: [V; 3] = Default::default();
        let Some(held) = xs.get_mut(..args.len()) else {
            return broken("a scalar operation with more than three operands");
        };
        for (x, a) in held.iter_mut().zip(args) {
            *x = self.arg(a, fp)?;
        }
        let v = model::scalar(op, &xs[..args.len()]);
        for x in xs {
            forget_scalar(x);
        }
        let Some(v) = v else {
            return broken("operands of kinds the operation does not take");
        };
        v.map_err(|t| model::fault(t).into())
    }
    /// A machine row on scalar operands (at most three, held without an allocation); `None`
    /// when the row takes stores instead.
    fn on_machine(&mut self, op: Intr, args: &'a [Arg<CTy>], fp: usize) -> R<Option<V>> {
        let mut xs = [ops::Scalar::Int(0); 3];
        let mut n = 0;
        for a in args {
            let v = self.arg(a, fp)?;
            if let (Some(x), Some(s)) = (xs.get_mut(n), scalar(&v)) {
                *x = s;
                n += 1;
            }
            forget_scalar(v);
        }
        let m = ops::Machine {
            input: &mut self.input,
            out: &mut self.out,
            rand: &mut self.rand,
        };
        match (n == args.len()).then(|| ops::machine(op, &xs[..n], m)) {
            Some(Some(r)) => Ok(Some(r?.map_or(V::Unit, value))),
            Some(None) | None => Ok(None),
        }
    }
    fn intr(&mut self, op: Intr, args: &'a [Arg<CTy>], fp: usize, ty: &CTy) -> R<V> {
        if ops::on_scalars(op) {
            return self.on_scalars(op, args, fp);
        }
        if let Some(read) = model::reader(op) {
            let t = self.input.token(&mut self.out);
            let f = |f| Trap::at_token(model::fault(f), t.as_deref());
            return read(t.as_deref()).map_err(|e| f(e).into());
        }
        // A storage row's operands are stores, not scalars; `ops::machine` hands it back.
        if ops::MACHINE.contains(&op) && args.iter().all(|a| matches!(a, Arg::Value(_))) {
            if let Some(v) = self.on_machine(op, args, fp)? {
                return Ok(v);
            }
        }
        Ok(match op {
            Intr::RawEmpty => V::Raw(Rc::default()),
            Intr::RawNew | Intr::RawCap => {
                let n = self.int(&args[0], fp)?;
                let fill = match op {
                    Intr::RawNew => self.arg(&args[1], fp)?,
                    _ => V::Unit,
                };
                let n = self.room.cells(self.p, ty, n)?;
                V::Raw(Rc::new(vec![fill; n]))
            }
            Intr::RawTake => {
                let i = self.int(&args[1], fp)?;
                let xs = Rc::make_mut(self.lent_raw(&args[0], fp)?);
                let i = ops::cell(i, xs.len(), false)?;
                std::mem::take(&mut xs[i])
            }
            Intr::RawGet => {
                let V::Raw(r) = self.arg(&args[0], fp)? else {
                    return broken("read of non-storage");
                };
                let i = self.int(&args[1], fp)?;
                r[ops::cell(i, r.len(), false)?].clone()
            }
            Intr::Fail => {
                let text = self.text(args, fp)?;
                return Err(check_failed(CheckKind::Assert, &text));
            }
            Intr::Out | Intr::ErrOut => {
                let text = self.text(args, fp)?;
                let err = op == Intr::ErrOut;
                [&mut self.out.text, &mut self.out.err][err as usize].push_str(&text);
                V::Unit
            }
            Intr::ParseF64 => V::F64(ops::f64_token(&self.text(args, fp)?)?),
            Intr::RawSet => {
                let i = self.int(&args[1], fp)?;
                let x = self.arg(&args[2], fp)?;
                let xs = Rc::make_mut(self.lent_raw(&args[0], fp)?);
                let i = ops::cell(i, xs.len(), true)?;
                xs[i] = x;
                V::Unit
            }
            _ => return broken("a scalar operation outside `ops::scalar`"),
        })
    }
}

/// A failed `Check`: its fault with the message it states.
fn check_failed(kind: CheckKind, msg: &str) -> Stop {
    Trap {
        msg: msg.into(),
        ..Fault::Check(kind).into()
    }
    .into()
}

/// `v.clone()`, copying a scalar in place: most values the walk reads are scalars.
#[inline]
fn dup(v: &V) -> V {
    match *v {
        V::Unit => V::Unit,
        V::Int(i) => V::Int(i),
        V::Bool(b) => V::Bool(b),
        V::Char(c) => V::Char(c),
        V::U64(u) => V::U64(u),
        V::F64(x) => V::F64(x),
        V::I128(_) | V::Agg(_) | V::Raw(_) | V::Clo(..) | V::Ref(..) | V::Union(..) => v.clone(),
    }
}

/// Writes `v` to `slot`, dropping what it held as `forget_scalar` does.
#[inline]
fn put(slot: &mut V, v: V) {
    forget_scalar(std::mem::replace(slot, v));
}

/// Drops `v`, skipping the drop's call for a value that owns nothing: most operands are scalars.
#[inline]
fn forget_scalar(v: V) {
    match v {
        V::Unit | V::Int(_) | V::Bool(_) | V::Char(_) | V::U64(_) | V::F64(_) => {
            std::mem::forget(v)
        }
        V::I128(_) | V::Agg(_) | V::Raw(_) | V::Clo(..) | V::Ref(..) | V::Union(..) => drop(v),
    }
}

fn scalar(v: &V) -> Option<ops::Scalar> {
    Some(match *v {
        V::Int(i) => ops::Scalar::Int(i),
        V::U64(u) => ops::Scalar::U64(u),
        V::I128(ref w) => ops::Scalar::I128(**w),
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
        ops::Scalar::I128(w) => V::I128(Box::new(w)),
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
