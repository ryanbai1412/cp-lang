//! Runs engine code. Registers are words of one stack; storage is counted heap objects,
//! copied when written while shared. Flows, origins and events follow the reference
//! interpreter's rules step for step.
use crate::compile::*;
use crate::layout::Lay;
use crate::Stop;
use cpl_next_ir::ops::{self, Fault};
use cpl_next_ir::run::{Io, Limits, RunInput, Stack};

/// Host stack a call may still take before [`SEGMENT`] more is mapped for it.
use cpl_next_ir::run::{Outcome, Trap, Written};

struct Obj {
    rc: u32,
    elem: Lay,
    len: usize,
    words: Vec<u64>,
}

enum Flow {
    Normal,
    Break,
    Continue,
    /// The value is in the result words of the frame the `return` ran in.
    Return,
    /// The caller's region body left early, so this generator stops here.
    Exit(Box<Flow>),
}

#[derive(Clone, Copy)]
struct RegionAt {
    fr: usize,
    body: u32,
    var: Reg,
    /// The region's call, whose lent places the body has back while a lend runs.
    c: u32,
}
struct Frame {
    fp: usize,
    /// Its fn and the frame that called it: a trap's call stack.
    f: u32,
    parent: Option<usize>,
    end: usize,
    region: Option<RegionAt>,
    pending: Option<Flow>,
}

/// What follows when an activation's block ends.
#[derive(Clone, Copy)]
enum Then {
    /// A fn's body: its frame ends, and the call op that ran it resumes.
    Body,
    /// A region body a generator's `yield` or a lender's `lend` runs in its caller's frame;
    /// `was` is the frame that ran it, and the op resumes.
    Region { was: usize },
}

/// A block running: the engine's own stack of them holds a CP call, not the host's.
#[derive(Clone, Copy)]
struct Act {
    b: u32,
    pc: usize,
    fr: usize,
    /// The origin outside the block, back when it ends.
    outside: u32,
    then: Then,
}

/// Where a word is: `i` into the stack when `h` is 0, else into storage `h`'s words. Handle 0
/// is never storage.
#[derive(Clone, Copy)]
struct Loc {
    h: u32,
    i: usize,
}
impl Loc {
    fn stack(i: usize) -> Loc {
        Loc { h: 0, i }
    }
    fn heap(h: u32, i: usize) -> Loc {
        Loc { h, i }
    }
    fn off(self, n: usize) -> Loc {
        Loc {
            i: self.i + n,
            ..self
        }
    }
}

struct M<'a> {
    /// The frame whose code is running: a region body runs in its caller's.
    cur: usize,
    /// Each block run a trap left, innermost first: the block, its op, the frame and `at`.
    trail: Vec<(u32, usize, usize, u32)>,
    c: &'a Code,
    stack: Vec<u64>,
    /// Object 0 is no object: a handle of 0 has none yet.
    heap: Vec<Obj>,
    free: Vec<u32>,
    frames: Vec<Frame>,
    acts: Vec<Act>,
    out: Written,
    input: ops::Input,
    rand: u64,
    at: u32,
    texts: Vec<u32>,
    scratch: Vec<u32>,
    /// Steps left: each fn entered and each jump taken back is one.
    steps: u64,
    room: Stack,
    /// `Limits::memory`, which each storage is made under.
    memory: i64,
    /// No input: a read stops the run, its value being decided at run time.
    closed: bool,
    /// Whether a run with no input tried to read.
    read: bool,
    /// Each event value being shown, innermost last (`Op::Guard`).
    guards: Vec<ShowGuard>,
    /// What showing a guarded value changed in the heap, undone if it traps.
    undo: Vec<Undo>,
}
type R<T> = Result<T, Trap>;

/// Where a value an event shows began: a trap in it resumes there (Rtrace.9).
struct ShowGuard {
    acts: usize,
    frames: usize,
    cur: usize,
    at: u32,
    undo: usize,
}
/// A heap change made while a value is shown, as `M::undo_to` reverts it.
enum Undo {
    /// An object's count before it changed.
    Rc(u32, u32),
    /// An object made, in a freed slot or at the end.
    Alloc(u32, bool),
    /// An object freed, as it was.
    Freed(u32, Obj),
    /// A text constant's object before it was made.
    Text(u32, u32),
}

fn broken<T>(rule: &'static str) -> R<T> {
    Err(Fault::Internal(rule).into())
}

fn start(c: &Code, input: Option<RunInput>, steps: u64) -> M<'_> {
    let closed = input.is_none();
    let (io, limits, out) = input.map_or((Io::Fixed(Vec::new()), Limits::default(), None), |i| {
        (i.io, i.limits, i.out)
    });
    M {
        c,
        cur: 0,
        trail: Vec::new(),
        stack: vec![0; c.globals as usize],
        heap: vec![Obj {
            rc: 0,
            elem: 0,
            len: 0,
            words: Vec::new(),
        }],
        free: Vec::new(),
        frames: Vec::new(),
        acts: Vec::new(),
        out: Written::to(out),
        input: io.input(),
        rand: ops::RAND_SEED,
        at: 0,
        texts: vec![0; c.texts.len()],
        scratch: Vec::new(),
        steps,
        room: (c.stack).with(limits),
        memory: i64::try_from(limits.memory).unwrap_or(i64::MAX),
        closed,
        read: false,
        guards: Vec::new(),
        undo: Vec::new(),
    }
}

pub(crate) fn run(c: &Code, input: RunInput) -> Outcome {
    let (m, trap) = ran(c, input);
    m.outcome(trap)
}

/// Runs the program, then releases its globals and its kept text constants if it ended: what
/// it did, and how many storage objects are still held. Ownership releases every value it makes, so that is 0.
pub(crate) fn run_held(c: &Code, input: RunInput) -> (Outcome, usize) {
    let (mut m, trap) = ran(c, input);
    if trap.is_none() {
        for (&at, &lay) in c.global_at.iter().zip(&c.global_lays) {
            m.release(lay, Loc::stack(at as usize));
        }
        let texts: Vec<u32> = m.texts.iter().copied().filter(|&h| h != 0).collect();
        m.dec(texts);
    }
    let held = m.heap.len() - 1 - m.free.len();
    (m.outcome(trap), held)
}

fn ran(c: &Code, input: RunInput) -> (M<'_>, Option<Trap>) {
    let mut m = start(c, Some(input), u64::MAX);
    if let Err(rule) = crate::verify::code(c) {
        return (m, Some(Fault::Internal(rule).into()));
    }
    let fp = c.globals as usize;
    let trap = m.run_fn(c.main, fp).err().map(|t| Trap {
        origin: m.trail_origins().first().copied().unwrap_or(0),
        calls: m.call_stack(),
        ..t
    });
    (m, trap)
}

/// Runs the program with no input for at most `steps` steps: the words global `g` holds when
/// it ends. A read of input stops it.
pub(crate) fn eval(c: &Code, gs: &[usize], steps: u64) -> Result<Vec<Vec<u64>>, Stop> {
    let mut m = start(c, None, steps);
    crate::verify::code(c).map_err(|rule| Stop::Trap(Fault::Internal(rule).into()))?;
    match m.run_fn(c.main, c.globals as usize) {
        Ok(_) => Ok((gs.iter())
            .map(|&g| {
                let at = c.global_at[g] as usize;
                let end = (c.global_at.get(g + 1)).map_or(c.globals as usize, |&e| e as usize);
                m.stack[at..end].to_vec()
            })
            .collect()),
        Err(_) if m.read => Err(Stop::Input),
        Err(_) if m.steps == 0 => Err(Stop::Budget),
        Err(t) => Err(Stop::Trap(Trap {
            origin: m.trail_origins().first().copied().unwrap_or(0),
            calls: m.call_stack(),
            ..t
        })),
    }
}

impl M<'_> {
    /// A machine row other than a guard, out of the dispatch loop: `ops::machine` on the run's
    /// input, output and random stream.
    #[inline(never)]
    fn machine(
        &mut self,
        op: cpl_next_ir::ir::Intr,
        d: Option<Reg>,
        a: Option<(Reg, ops::Operand)>,
        fp: usize,
    ) -> R<()> {
        let x = a.and_then(|(a, k)| ops::load(k, [self.stack[fp + a as usize], 0]));
        let m = ops::Machine {
            input: &mut self.input,
            out: &mut self.out,
            rand: &mut self.rand,
        };
        let Some(v) = ops::machine(op, x.as_slice(), m) else {
            return broken("a storage row as a machine op");
        };
        if let (Some(d), Some(v)) = (d, v?) {
            self.stack[fp + d as usize] = ops::words(v)[0];
        }
        Ok(())
    }
    fn outcome(self, trap: Option<Trap>) -> Outcome {
        self.out.end(trap)
    }
    /// One step of the budget.
    fn step(&mut self) -> R<()> {
        if self.steps == 0 {
            return broken("the step budget ran out");
        }
        self.steps -= 1;
        Ok(())
    }
    fn alloc(&mut self, elem: Lay, len: usize, words: Vec<u64>) -> u32 {
        let o = Obj {
            rc: 1,
            elem,
            len,
            words,
        };
        let (h, reused) = match self.free.pop() {
            Some(h) => {
                self.heap[h as usize] = o;
                (h, true)
            }
            None => {
                self.heap.push(o);
                ((self.heap.len() - 1) as u32, false)
            }
        };
        self.note(Undo::Alloc(h, reused));
        h
    }
    /// Keeps `u` to undo while a value is shown (`Op::Guard`).
    fn note(&mut self, u: Undo) {
        if !self.guards.is_empty() {
            self.undo.push(u);
        }
    }
    fn rc_set(&mut self, h: u32, rc: u32) {
        self.note(Undo::Rc(h, self.heap[h as usize].rc));
        self.heap[h as usize].rc = rc;
    }
    fn rc_add(&mut self, h: u32, n: u32) {
        let rc = self.heap[h as usize].rc + n;
        self.rc_set(h, rc);
    }
    /// Reverts the heap changes past the first `n` kept.
    fn undo_to(&mut self, n: usize) {
        while self.undo.len() > n {
            match self.undo.pop() {
                Some(Undo::Rc(h, rc)) => self.heap[h as usize].rc = rc,
                Some(Undo::Alloc(h, true)) => {
                    self.heap[h as usize] = Obj {
                        rc: 0,
                        elem: 0,
                        len: 0,
                        words: Vec::new(),
                    };
                    self.free.push(h);
                }
                Some(Undo::Alloc(_, false)) => drop(self.heap.pop()),
                Some(Undo::Freed(h, o)) => {
                    self.free.pop();
                    self.heap[h as usize] = o;
                }
                Some(Undo::Text(t, h)) => self.texts[t as usize] = h,
                None => {}
            }
        }
    }
    /// A trap while an event shows a value (`Op::Guard`): the calls it made leave, what they
    /// changed in the heap is undone, the trap shows in the value's place, and the code after
    /// the value's `Unguard` runs next, as untraced (Rtrace.9).
    fn recover(&mut self, t: Trap) -> R<()> {
        if !t.shown() || self.read {
            return Err(t);
        }
        let Some(g) = self.guards.pop() else {
            return Err(t);
        };
        self.undo_to(g.undo);
        if self.guards.is_empty() {
            self.undo.clear();
        }
        self.acts.truncate(g.acts);
        self.frames.truncate(g.frames);
        (self.cur, self.at) = (g.cur, g.at);
        let c = self.c;
        let Some(a) = self.acts.last_mut() else {
            return Err(t);
        };
        let ops = &c.blocks[a.b as usize];
        let Some(end) = (a.pc..ops.len()).find(|&i| matches!(ops[i], Op::Unguard)) else {
            return broken("a shown value with no end");
        };
        a.pc = end + 1;
        self.out.caught(&t);
        Ok(())
    }
    /// Counts one more holder of each handle in the value at stack address `a`.
    fn retain(&mut self, lay: Lay, a: usize) {
        let c = self.c;
        if let Some(at) = &c.lays.flat[lay as usize] {
            for &o in at {
                let h = self.stack[a + o as usize];
                if h != 0 {
                    self.rc_add(h as u32, 1);
                }
            }
            return;
        }
        let mut hs = std::mem::take(&mut self.scratch);
        self.c.lays.handles(lay, &self.stack[a..], &mut hs);
        for h in hs.drain(..) {
            self.rc_add(h, 1);
        }
        self.scratch = hs;
    }
    fn retain_heap(&mut self, lay: Lay, h: u32, i: usize, times: usize) {
        if times == 0 {
            return;
        }
        let mut hs = std::mem::take(&mut self.scratch);
        self.c
            .lays
            .handles(lay, &self.heap[h as usize].words[i..], &mut hs);
        for x in hs.drain(..) {
            self.rc_add(x, times as u32);
        }
        self.scratch = hs;
    }
    /// Drops the value at `loc`: what it holds loses a holder, and an object with none is freed.
    fn release(&mut self, lay: Lay, loc: Loc) {
        let c = self.c;
        if let Some(at) = &c.lays.flat[lay as usize] {
            for &o in at {
                let h = self.word(loc.off(o as usize));
                if h == 0 {
                    continue;
                }
                let rc = self.heap[h as usize].rc;
                if rc > 1 {
                    self.rc_set(h as u32, rc - 1);
                } else {
                    self.dec(vec![h as u32]);
                }
            }
            return;
        }
        let mut hs = Vec::new();
        let words = match loc.h {
            0 => &self.stack[loc.i..],
            h => &self.heap[h as usize].words[loc.i..],
        };
        c.lays.handles(lay, words, &mut hs);
        self.dec(hs);
    }
    fn dec(&mut self, mut hs: Vec<u32>) {
        while let Some(h) = hs.pop() {
            let rc = self.heap[h as usize].rc - 1;
            self.rc_set(h, rc);
            if rc > 0 {
                continue;
            }
            let o = &mut self.heap[h as usize];
            let words = std::mem::take(&mut o.words);
            let (elem, len) = (o.elem, o.len);
            let stride = self.c.lays.size[elem as usize] as usize;
            match &self.c.lays.flat[elem as usize] {
                Some(at) => {
                    for &o in at {
                        let hs_at = (0..len).map(|i| words[i * stride + o as usize]);
                        hs.extend(hs_at.filter(|&x| x != 0).map(|x| x as u32));
                    }
                }
                None => {
                    for i in 0..len {
                        self.c.lays.handles(elem, &words[i * stride..], &mut hs);
                    }
                }
            }
            self.free.push(h);
            self.note(Undo::Freed(
                h,
                Obj {
                    rc: 0,
                    elem,
                    len,
                    words,
                },
            ));
        }
    }
    fn word(&self, loc: Loc) -> u64 {
        match loc.h {
            0 => self.stack[loc.i],
            h => self.heap[h as usize].words[loc.i],
        }
    }
    fn set_word(&mut self, loc: Loc, v: u64) {
        match loc.h {
            0 => self.stack[loc.i] = v,
            h => self.heap[h as usize].words[loc.i] = v,
        }
    }
    /// Copies `n` stack words at `s` to `d`.
    fn copy(&mut self, s: usize, d: usize, n: usize) {
        if n == 1 {
            self.stack[d] = self.stack[s];
        } else {
            self.stack.copy_within(s..s + n, d);
        }
    }
    /// Copies `n` words at `loc` to stack address `a`.
    fn read(&mut self, loc: Loc, a: usize, n: usize) {
        match loc.h {
            0 => self.copy(loc.i, a, n),
            h => {
                self.stack[a..a + n].copy_from_slice(&self.heap[h as usize].words[loc.i..loc.i + n])
            }
        }
    }
    /// Copies `n` words at stack address `a` to `loc`.
    fn write(&mut self, loc: Loc, a: usize, n: usize) {
        match loc.h {
            0 => self.copy(a, loc.i, n),
            h => {
                self.heap[h as usize].words[loc.i..loc.i + n].copy_from_slice(&self.stack[a..a + n])
            }
        }
    }
    /// The storage whose handle is at `loc`, made this holder's own first.
    fn unique(&mut self, loc: Loc) -> R<u32> {
        let h = self.word(loc) as u32;
        if h == 0 {
            return broken("a cell of a value that is not storage");
        }
        if self.heap[h as usize].rc == 1 {
            return Ok(h);
        }
        let o = &self.heap[h as usize];
        let (elem, len, words) = (o.elem, o.len, o.words.clone());
        let rc = self.heap[h as usize].rc - 1;
        self.rc_set(h, rc);
        let n = self.alloc(elem, len, words);
        let stride = self.c.lays.size[elem as usize] as usize;
        for i in 0..len {
            self.retain_heap(elem, n, i * stride, 1);
        }
        self.set_word(loc, u64::from(n));
        Ok(n)
    }
    /// Where place `p` is, each storage on the way made this holder's own: it will be written.
    #[inline(always)]
    fn loc(&mut self, fp: usize, p: u32) -> R<Loc> {
        self.place(fp, p, true)
    }
    /// Where place `p` is, to be read: storage shared with another holder stays shared.
    #[inline(always)]
    fn look(&mut self, fp: usize, p: u32) -> R<Loc> {
        self.place(fp, p, false)
    }
    #[inline(always)]
    fn place(&mut self, fp: usize, p: u32, own: bool) -> R<Loc> {
        let pc = &self.c.places[p as usize];
        let mut loc = match pc.root {
            Root::Local(r) => Loc::stack(fp + r as usize),
            Root::Global(g) => Loc::stack(g as usize),
        };
        for st in &pc.steps {
            loc = match *st {
                Step::Off(at) => loc.off(at as usize),
                Step::Deref => Loc::stack(self.word(loc) as usize),
                Step::Slot { i, stride } => {
                    let idx = self.stack[fp + i as usize] as i64;
                    let h = match own {
                        true => self.unique(loc)?,
                        false => match self.word(loc) as u32 {
                            0 => return broken("a cell of a value that is not storage"),
                            h => h,
                        },
                    };
                    match usize::try_from(idx) {
                        Ok(idx) if idx < self.heap[h as usize].len => {
                            Loc::heap(h, idx * stride as usize)
                        }
                        _ => return broken("a cell outside its storage"),
                    }
                }
            };
        }
        Ok(loc)
    }
    /// The first `n` characters of the storage in `s`, registers of the frame at `fp` (`ops::out_len`).
    fn text(&self, fp: usize, s: Reg, n: Reg) -> R<String> {
        let h = self.stack[fp + s as usize] as u32;
        if h == 0 {
            return broken("text of non-storage");
        }
        let o = &self.heap[h as usize];
        let stride = self.size(o.elem).max(1);
        let n = ops::out_len(self.stack[fp + n as usize] as i64, o.len)?;
        o.words
            .iter()
            .step_by(stride)
            .take(n)
            .map(|&w| byte(w).map(char::from))
            .collect()
    }
    fn size(&self, lay: Lay) -> usize {
        self.c.lays.size[lay as usize] as usize
    }

    /// Runs fn `f` in a frame at `fp` whose parameters are already in place, and every call it
    /// makes, to its end: one loop over `acts`, so a CP call costs the host stack nothing and
    /// R0601 (`Stack::enter`) is what runs out.
    fn run_fn(&mut self, f: u32, fp: usize) -> R<()> {
        self.enter_fn(f, 0, fp, None)?;
        while let Some(&Act { b, mut pc, fr, .. }) = self.acts.last() {
            let i = self.acts.len() - 1;
            let ran = self.run_block(b, fr, &mut pc);
            self.acts[i].pc = pc;
            let mut flow = match ran {
                Ok(Some(flow)) => flow,
                Ok(None) => continue,
                Err(t) => match self.recover(t) {
                    Ok(()) => continue,
                    Err(t) => return Err(self.unwind(t)),
                },
            };
            loop {
                match self.finish(flow) {
                    Ok(Some(up)) => flow = up,
                    Ok(None) => break,
                    Err(t) => match self.recover(t) {
                        Ok(()) => break,
                        Err(t) => return Err(self.unwind(t)),
                    },
                }
            }
        }
        Ok(())
    }
    /// Fn `f`'s frame at `fp`, its parameters already in place, and its body next to run.
    fn enter_fn(&mut self, f: u32, inlined: u64, fp: usize, region: Option<RegionAt>) -> R<()> {
        self.step()?;
        let fc = &self.c.funcs[f as usize];
        // Spec 9.6: no depth counting in the language; the stack runs out at the run's limit.
        let end = fp + fc.frame as usize;
        self.room
            .enter_past(f as usize, inlined, self.frames.len())?;
        if self.stack.len() < end {
            self.stack.resize(end.max(self.stack.len() * 2), 0);
        }
        let parent = (!self.frames.is_empty()).then_some(self.cur);
        self.frames.push(Frame {
            fp,
            f,
            parent,
            end,
            region,
            pending: None,
        });
        let fr = self.frames.len() - 1;
        self.cur = fr;
        self.push(fc.block, fr, Then::Body);
        Ok(())
    }
    /// Block `b` next to run, in frame `fr`.
    fn push(&mut self, b: u32, fr: usize, then: Then) {
        let outside = std::mem::replace(&mut self.at, INHERIT);
        self.acts.push(Act {
            b,
            pc: 0,
            fr,
            outside,
            then,
        });
    }
    /// The running block ended with `flow`: its frame ends if it was a fn's body, and the op
    /// that ran it resumes. The flow the block under it ends with, if that ends too.
    fn finish(&mut self, flow: Flow) -> R<Option<Flow>> {
        let Some(done) = self.acts.pop() else {
            return broken("a block ended with none running");
        };
        self.at = done.outside;
        match done.then {
            Then::Body => {
                let (exit, top) = self.leave_fn(flow)?;
                let Some(&Act { b, pc, fr, .. }) = self.acts.last() else {
                    return Ok(None);
                };
                match self.c.blocks[b as usize][pc - 1] {
                    Op::Call { c } => self.returned(c, fr, top, false).map(|()| None),
                    Op::Region { c, lend, jumps, .. } => {
                        self.returned(c, fr, top, true)?;
                        let to = match exit {
                            None | Some(Flow::Normal) => return Ok(None),
                            // A generator's region is a loop body: `break` ends the loop.
                            Some(Flow::Break) if !lend => return Ok(None),
                            Some(Flow::Break) => jumps.brk,
                            Some(Flow::Continue) => jumps.cont,
                            Some(Flow::Return | Flow::Exit(_)) => jumps.other,
                        };
                        if to == LEAVE {
                            return Ok(exit);
                        }
                        if let Some(up) = self.acts.last_mut() {
                            up.pc = to as usize;
                        }
                        Ok(None)
                    }
                    _ => broken("a fn returned to an op that calls none"),
                }
            }
            Then::Region { was } => {
                self.cur = was;
                let Some(&Act { b, pc, fr, .. }) = self.acts.last() else {
                    return broken("a region body ended with no generator running");
                };
                match self.c.blocks[b as usize][pc - 1] {
                    Op::Yield { .. } => Ok(match flow {
                        Flow::Normal | Flow::Continue => None,
                        other => Some(Flow::Exit(Box::new(other))),
                    }),
                    Op::LendOut { p, lay } => {
                        let Some(rg) = self.frames[fr].region else {
                            return broken("lend with no caller code");
                        };
                        let (v, n) = (self.frames[rg.fr].fp + rg.var as usize, self.size(lay));
                        self.lent_back(self.frames[fr].fp, rg, false)?;
                        let loc = self.loc(self.frames[fr].fp, p)?;
                        self.write(loc, v, n);
                        self.stack[v..v + n].fill(0);
                        // The rest of the lender still runs; the caller leaves after it.
                        if !matches!(flow, Flow::Normal) {
                            self.frames[fr].pending = Some(flow);
                        }
                        Ok(None)
                    }
                    _ => broken("a region body returned to an op that runs none"),
                }
            }
        }
    }
    /// The running fn's frame ends, its drops released: how a region body left, if one did,
    /// and where the frame began.
    fn leave_fn(&mut self, flow: Flow) -> R<(Option<Flow>, usize)> {
        let Some(frame) = self.frames.pop() else {
            return broken("a call returned with no frame");
        };
        self.cur = frame.parent.unwrap_or(0);
        let c = self.c;
        for &(at, lay) in &c.funcs[frame.f as usize].drops {
            self.release(lay, Loc::stack(frame.fp + at as usize));
        }
        let exit = match flow {
            Flow::Exit(f) => Some(*f),
            _ => frame.pending,
        };
        Ok((exit, frame.fp))
    }
    /// A trap leaves each block still running on the trail with the op it stopped at,
    /// innermost first, as `call_stack` reads them.
    fn unwind(&mut self, t: Trap) -> Trap {
        while let Some(a) = self.acts.pop() {
            self.trail
                .push((a.b, a.pc.saturating_sub(1), a.fr, self.at));
            self.at = a.outside;
        }
        t
    }
    /// Contract 4 (LendOut): while a lend's region body runs, the lender's lent parameters,
    /// the cell moved out of them, are back in the region call's lent places; `out` moves
    /// them there, and after the body they move back to the lender at `fp`.
    fn lent_back(&mut self, fp: usize, rg: RegionAt, out: bool) -> R<()> {
        let cc = &self.c.calls[rg.c as usize];
        let fc = &self.c.funcs[cc.f as usize];
        let lent = fc.params.iter().zip(&fc.lent).filter(|(_, l)| **l);
        let places = cc.args.iter().filter_map(|a| match a {
            ArgCode::Lend { p } => Some(*p),
            ArgCode::Move { .. } => None,
        });
        let moves: Vec<_> = places
            .zip(lent)
            .map(|(p, (&(at, n), _))| (p, at, n))
            .collect();
        let caller = self.frames[rg.fr].fp;
        for (p, at, n) in moves {
            let loc = self.loc(caller, p)?;
            match out {
                true => self.write(loc, fp + at as usize, n as usize),
                false => self.read(loc, fp + at as usize, n as usize),
            }
        }
        Ok(())
    }
    /// A call from frame `fr`: the arguments to a new frame on top, and the callee next to run.
    fn call(&mut self, c: u32, fr: usize, region: Option<RegionAt>) -> R<()> {
        let cc = &self.c.calls[c as usize];
        let fc = &self.c.funcs[cc.f as usize];
        let fp = self.frames[fr].fp;
        let Some(top) = self.frames.last().map(|f| f.end) else {
            return broken("a call with no frame");
        };
        let end = top + fc.frame as usize;
        if self.stack.len() < end {
            self.stack.resize(end.max(self.stack.len() * 2), 0);
        }
        for &(at, lay) in &fc.drops {
            let a = top + at as usize;
            let n = self.size(lay);
            self.stack[a..a + n].fill(0);
        }
        for (a, &(at, n)) in cc.args.iter().zip(&fc.params) {
            let to = top + at as usize;
            match *a {
                ArgCode::Move { s, n } => {
                    let s = fp + s as usize;
                    self.stack.copy_within(s..s + n as usize, to);
                }
                ArgCode::Lend { p } => {
                    let loc = self.loc(fp, p)?;
                    self.read(loc, to, n as usize);
                }
            }
        }
        self.enter_fn(cc.f, cc.inlined, top, region)
    }
    /// Call `c` from frame `fr` ended, its frame at `top`: lent values back, and its result
    /// unless it ran a region.
    fn returned(&mut self, c: u32, fr: usize, top: usize, region: bool) -> R<()> {
        let cc = &self.c.calls[c as usize];
        let fc = &self.c.funcs[cc.f as usize];
        let fp = self.frames[fr].fp;
        let lent = fc.params.iter().zip(&fc.lent).filter(|(_, l)| **l);
        let lends = cc.args.iter().filter_map(|a| match a {
            ArgCode::Lend { p } => Some(*p),
            ArgCode::Move { .. } => None,
        });
        for (p, (&(at, n), _)) in lends.zip(lent) {
            let loc = self.loc(fp, p)?;
            self.write(loc, top + at as usize, n as usize);
        }
        if !region && fc.ret > 0 {
            let d = fp + cc.d as usize;
            self.stack.copy_within(top..top + fc.ret as usize, d);
        }
        Ok(())
    }
    /// The calls a trap left, innermost first: each frame's fn, and each call inlined into
    /// it, from the chain of the op it stopped at, with the origin running in it.
    fn call_stack(&self) -> Vec<(usize, u32)> {
        let origins = self.trail_origins();
        let mut calls = Vec::new();
        let (mut k, mut pos) = (Some(self.cur), 0);
        while let Some(fr) = k.and_then(|i| self.frames.get(i)) {
            let mut origin = 0;
            if let Some(i) = self.trail[pos..].iter().position(|t| Some(t.2) == k) {
                let (b, pc, _, _) = self.trail[pos + i];
                let outside = origins.get(pos + i + 1).copied().unwrap_or(0);
                origin = origins[pos + i];
                pos += i + 1;
                let marks = &self.c.marks[b as usize];
                let at = marks
                    .partition_point(|m| m.0 as usize <= pc)
                    .saturating_sub(1);
                let chain = marks
                    .get(at)
                    .map_or(&[][..], |m| &self.c.chains[m.1 as usize]);
                let saved = self.c.origins[b as usize]
                    .get(pc)
                    .map(|&(_, s)| &self.c.saved[s as usize]);
                for (j, &(g, save)) in chain.iter().enumerate().rev() {
                    calls.push((g as usize, origin));
                    origin = match saved.map(|s| s[j]) {
                        Some(SAVED) | None => self.stack[fr.fp + save as usize] as u32,
                        Some(l) => l,
                    };
                    if origin == INHERIT {
                        origin = outside;
                    }
                }
            }
            calls.push((fr.f as usize, origin));
            k = fr.parent;
        }
        calls
    }
    /// The origin each block run of the trail stopped at, innermost first: from the block's
    /// table, or `at` for a block with none. A block that set none has the origin outside it.
    fn trail_origins(&self) -> Vec<u32> {
        let mut origins = vec![0; self.trail.len()];
        let mut outside = 0;
        for (i, &(b, pc, _, at)) in self.trail.iter().enumerate().rev() {
            let own = self.c.origins[b as usize].get(pc).map_or(at, |&(l, _)| l);
            if own != INHERIT {
                outside = own;
            }
            origins[i] = outside;
        }
        origins
    }
    fn enter(&mut self, origin: u32) -> u32 {
        if origin != 0 {
            self.at = origin;
        }
        self.at
    }

    #[inline(always)]
    /// Block `b` from `pc` in frame `fr`: how it ends, or nothing where it starts a block
    /// (a call, a region body) on `acts` and stops, to resume when that ends.
    fn run_block(&mut self, b: u32, fr: usize, pc: &mut usize) -> R<Option<Flow>> {
        let c = self.c;
        let ops = &c.blocks[b as usize];
        let fp = self.frames[fr].fp;
        while let Some(&op) = ops.get(*pc) {
            *pc += 1;
            let r = |x: Reg| fp + x as usize;
            match op {
                Op::Imm { d, v } => self.stack[r(d)] = v,
                Op::Addr { d, s } => self.stack[r(d)] = r(s) as u64,
                Op::Move { d, s, n } => self.copy(r(s), r(d), n as usize),
                Op::Load { d, p, lay } => {
                    let loc = self.look(fp, p)?;
                    self.read(loc, r(d), self.size(lay));
                }
                Op::Peek { d, p } => {
                    let loc = self.look(fp, p)?;
                    self.stack[r(d)] = self.word(loc);
                }
                Op::Drop { s, lay } => self.release(lay, Loc::stack(r(s))),
                Op::Text { d, t } => {
                    let mut h = self.texts[t as usize];
                    if h == 0 {
                        let s = &c.texts[t as usize];
                        h = self.alloc(c.char_lay, s.len(), s.bytes().map(u64::from).collect());
                        self.note(Undo::Text(t, 0));
                        self.texts[t as usize] = h;
                    }
                    self.rc_add(h, 1);
                    self.stack[r(d)] = u64::from(h);
                }
                Op::Row { op, k, d, a, b } => {
                    let (d, a, b, s) = (r(d), r(a), r(b), &mut self.stack);
                    let f = f64::from_bits;
                    match k {
                        ops::Kernel::Int => s[d] = ops::int(op, s[a] as i64, s[b] as i64)? as u64,
                        ops::Kernel::Word => s[d] = ops::word(op, s[a], s[b])?,
                        ops::Kernel::Float => s[d] = ops::float(op, f(s[a]), f(s[b]))?.to_bits(),
                        ops::Kernel::Wide { narrow } => {
                            let y = if narrow {
                                i128::from(s[b] as i64)
                            } else {
                                wide(s, b)
                            };
                            let v = ops::wide(op, wide(s, a), y)?;
                            set_wide(s, d, v);
                        }
                        ops::Kernel::WideCmp => {
                            s[d] = u64::from(ops::compare(op, wide(s, a), wide(s, b))?);
                        }
                        ops::Kernel::Cmp(ops::Operand::F64) => {
                            s[d] = u64::from(ops::compare_float(op, f(s[a]), f(s[b]))?);
                        }
                        ops::Kernel::Cmp(o) => {
                            let (x, y) = match o {
                                ops::Operand::Int => {
                                    (i128::from(s[a] as i64), i128::from(s[b] as i64))
                                }
                                _ => (i128::from(s[a]), i128::from(s[b])),
                            };
                            s[d] = u64::from(ops::compare(op, x, y)?);
                        }
                        ops::Kernel::Unary(sig) => {
                            let hi = if sig.arg.words() == 2 { s[a + 1] } else { 0 };
                            let v = ops::unary(op, sig, [s[a], hi])?;
                            let n = sig.res.words();
                            s[d..d + n].copy_from_slice(&v[..n]);
                        }
                    }
                }
                Op::At { origin } => self.at = origin,
                Op::Enter { origin, save } => self.stack[r(save)] = u64::from(self.enter(origin)),
                Op::Fits { words } => self.room.fits(words, self.frames.len())?,
                Op::Call { c: k } => {
                    self.call(k, fr, None)?;
                    return Ok(None);
                }
                Op::Region {
                    c: k, body, var, ..
                } => {
                    self.enter(c.calls[k as usize].origin);
                    self.call(
                        k,
                        fr,
                        Some(RegionAt {
                            fr,
                            body,
                            var,
                            c: k,
                        }),
                    )?;
                    return Ok(None);
                }
                Op::Yield { s, lay } => {
                    let Some(rg) = self.frames[fr].region else {
                        return broken("yield with no caller code");
                    };
                    let v = self.frames[rg.fr].fp + rg.var as usize;
                    self.release(lay, Loc::stack(v));
                    let n = self.size(lay);
                    self.stack.copy_within(r(s)..r(s) + n, v);
                    let was = std::mem::replace(&mut self.cur, rg.fr);
                    self.push(rg.body, rg.fr, Then::Region { was });
                    return Ok(None);
                }
                Op::LendOut { p, lay } => {
                    let Some(rg) = self.frames[fr].region else {
                        return broken("lend with no caller code");
                    };
                    let (v, n) = (self.frames[rg.fr].fp + rg.var as usize, self.size(lay));
                    let loc = self.loc(fp, p)?;
                    self.read(loc, v, n);
                    self.lent_back(fp, rg, true)?;
                    let was = std::mem::replace(&mut self.cur, rg.fr);
                    self.push(rg.body, rg.fr, Then::Region { was });
                    return Ok(None);
                }
                Op::Jump { t } => {
                    if (t as usize) < *pc {
                        self.step()?;
                    }
                    *pc = t as usize
                }
                Op::JumpUnless { c: x, t } => {
                    if self.stack[r(x)] == 0 {
                        if (t as usize) < *pc {
                            self.step()?;
                        }
                        *pc = t as usize;
                    }
                }
                Op::JumpIf { c: x, t } => {
                    if self.stack[r(x)] != 0 {
                        if (t as usize) < *pc {
                            self.step()?;
                        }
                        *pc = t as usize;
                    }
                }
                Op::Switch { c: x, table } => {
                    match c.tables[table as usize].get(self.stack[r(x)] as usize) {
                        Some(&t) => *pc = t as usize,
                        None => return broken("a switch on a tag past its arms"),
                    }
                }
                Op::Leave(how) => {
                    return Ok(Some(match how {
                        Leave::Break => Flow::Break,
                        Leave::Continue => Flow::Continue,
                        Leave::Return => Flow::Return,
                    }))
                }
                Op::Check {
                    c: x,
                    kind,
                    origin,
                    msg,
                } => {
                    if self.stack[r(x)] == 0 {
                        self.enter(origin);
                        return Err(Trap {
                            msg: c.msgs[msg as usize].clone(),
                            ..Fault::Check(kind).into()
                        });
                    }
                }
                Op::Out { r: s, n, owned } => {
                    let text = self.text(fp, s, n)?;
                    self.out.text.push_str(&text);
                    if owned {
                        self.dec(vec![self.stack[r(s)] as u32]);
                    }
                }
                Op::ParseF64 { d, r: s, n, owned } => {
                    let x = ops::f64_token(&self.text(fp, s, n)?)?;
                    if owned {
                        self.dec(vec![self.stack[r(s)] as u32]);
                    }
                    self.stack[r(d)] = x.to_bits();
                }
                Op::Showing { d } => self.stack[r(d)] = u64::from(self.out.showing()),
                Op::Capture => self.out.mark(),
                Op::Guard => self.guards.push(ShowGuard {
                    acts: self.acts.len(),
                    frames: self.frames.len(),
                    cur: self.cur,
                    at: self.at,
                    undo: self.undo.len(),
                }),
                Op::Unguard => {
                    self.guards.pop();
                    if self.guards.is_empty() {
                        self.undo.clear();
                    }
                }
                Op::Event { e } => {
                    let ev = &c.events[e as usize];
                    (self.out).fire(ev.kind.clone(), ev.func, ev.site, ev.vals);
                }
                Op::RawEmpty { d, elem } => {
                    self.stack[r(d)] = u64::from(self.alloc(elem, 0, Vec::new()))
                }
                Op::RawNew { d, n, fill, elem } => {
                    let cell = self.c.lays.cell_bytes(elem);
                    let len = ops::storage_size(self.stack[r(n)] as i64, cell, self.memory)?;
                    let stride = self.size(elem);
                    let cell = &self.stack[r(fill)..r(fill) + stride];
                    let words = if stride == 1 {
                        vec![cell[0]; len]
                    } else {
                        cell.repeat(len)
                    };
                    let mut hs = Vec::new();
                    c.lays.handles(elem, cell, &mut hs);
                    for h in &hs {
                        self.rc_add(*h, len as u32);
                    }
                    self.dec(hs);
                    self.stack[r(d)] = u64::from(self.alloc(elem, len, words));
                }
                Op::RawGet {
                    d,
                    r: s,
                    i,
                    elem,
                    owned,
                } => {
                    let h = self.stack[r(s)] as u32;
                    if h == 0 {
                        return broken("read of non-storage");
                    }
                    let len = self.heap[h as usize].len;
                    let at = ops::cell(self.stack[r(i)] as i64, len, false)? * self.size(elem);
                    self.read(Loc::heap(h, at), r(d), self.size(elem));
                    self.retain(elem, r(d));
                    if owned {
                        self.dec(vec![h]);
                    }
                }
                Op::RawSet { p, i, x, elem } => {
                    let loc = self.loc(fp, p)?;
                    let h = self.word(loc) as u32;
                    if h == 0 {
                        return broken("write to non-storage");
                    }
                    let len = self.heap[h as usize].len;
                    let at = ops::cell(self.stack[r(i)] as i64, len, true)? * self.size(elem);
                    let h = self.unique(loc)?;
                    self.release(elem, Loc::heap(h, at));
                    self.write(Loc::heap(h, at), r(x), self.size(elem));
                }
                Op::RawTake { d, p, i, elem } => {
                    let loc = self.loc(fp, p)?;
                    if self.word(loc) == 0 {
                        return broken("move from non-storage");
                    }
                    let len = self.heap[self.word(loc) as usize].len;
                    let size = self.size(elem);
                    let at = ops::cell(self.stack[r(i)] as i64, len, false)? * size;
                    let h = self.unique(loc)?;
                    self.read(Loc::heap(h, at), r(d), size);
                    self.heap[h as usize].words[at..at + size].fill(0);
                }
                Op::RawCap { d, n, elem } => {
                    let cell = self.c.lays.cell_bytes(elem);
                    let len = ops::storage_size(self.stack[r(n)] as i64, cell, self.memory)?;
                    let words = vec![0; len * self.size(elem)];
                    self.stack[r(d)] = u64::from(self.alloc(elem, len, words));
                }
                Op::Machine { op, .. } if self.closed && ops::reads_input(op) => {
                    self.read = true;
                    return broken("a read with no input");
                }
                // A guard, the one machine row a loop runs hot: `ops::machine`'s own `check`.
                Op::Machine {
                    op,
                    d: None,
                    a: Some((x, ops::Operand::Bool)),
                } => ops::check(op, self.stack[r(x)] != 0)?,
                Op::Machine { op, d, a } => self.machine(op, d, a, fp)?,
                Op::Fail { rule } => return broken(rule),
                Op::GetG { d, a, n } => {
                    self.copy(a as usize, r(d), n as usize);
                }
                Op::PutG { a, s, n } => {
                    self.copy(r(s), a as usize, n as usize);
                }
                Op::Retain { s, lay } => self.retain(lay, r(s)),
                Op::Zero { d, n } => self.stack[r(d)..r(d) + n as usize].fill(0),
                Op::Restore { save } => self.at = self.stack[r(save)] as u32,
                Op::Take { d, p, n } => {
                    let loc = self.loc(fp, p)?;
                    self.read(loc, r(d), n as usize);
                }
                Op::Put { p, s, n } => {
                    let loc = self.loc(fp, p)?;
                    self.write(loc, r(s), n as usize);
                }
            }
        }
        Ok(Some(Flow::Normal))
    }
}

/// A `Char`'s word as its byte.
/// The `I128` at `r`: two words, low first.
fn wide(s: &[u64], r: usize) -> i128 {
    (u128::from(s[r]) | (u128::from(s[r + 1]) << 64)) as i128
}
fn set_wide(s: &mut [u64], r: usize, v: i128) {
    (s[r], s[r + 1]) = (v as u64, ((v as u128) >> 64) as u64);
}

fn byte(w: u64) -> R<u8> {
    u8::try_from(w).or_else(|_| broken("a Char word past a byte"))
}

#[cfg(test)]
mod tests {
    use crate::compile::Op;

    /// Ops that only move words, jump, reach the heap or mark the output an event keeps; every other op computes a value or
    /// decides a trap, and takes that from `ops`, so the engine never writes an operation the
    /// reference interpreter and the C++ read from there.
    fn plumbing(op: &Op) -> bool {
        matches!(
            op,
            Op::GetG { .. }
                | Op::PutG { .. }
                | Op::Retain { .. }
                | Op::Zero { .. }
                | Op::Restore { .. }
                | Op::Take { .. }
                | Op::Put { .. }
                | Op::Imm { .. }
                | Op::Addr { .. }
                | Op::Move { .. }
                | Op::Load { .. }
                | Op::Peek { .. }
                | Op::Drop { .. }
                | Op::Text { .. }
                | Op::At { .. }
                | Op::Enter { .. }
                | Op::Fits { .. }
                | Op::Call { .. }
                | Op::Region { .. }
                | Op::Yield { .. }
                | Op::LendOut { .. }
                | Op::Jump { .. }
                | Op::JumpUnless { .. }
                | Op::JumpIf { .. }
                | Op::Switch { .. }
                | Op::Leave { .. }
                | Op::Check { .. }
                | Op::Out { .. }
                | Op::Showing { .. }
                | Op::Capture
                | Op::Guard
                | Op::Unguard
                | Op::Event { .. }
                | Op::RawEmpty { .. }
        )
    }
    /// Not an operation: the IR broke its contract.
    fn not_an_op(op: &Op) -> bool {
        matches!(op, Op::Fail { .. })
    }
    /// The variants a `matches!` of fn `f` in this file names.
    fn named(f: &str) -> Vec<String> {
        let src = include_str!("exec.rs");
        let at = src.find(&format!("fn {f}(op: &Op)")).unwrap_or(0);
        let body = &src[at..];
        let body = &body[..body.find("\n    }\n").unwrap_or(body.len())];
        body.split("Op::")
            .skip(1)
            .map(|v| v.chars().take_while(char::is_ascii_alphanumeric).collect())
            .collect()
    }

    fn variants() -> Vec<String> {
        let src = include_str!("compile.rs");
        let start = src.find("pub(crate) enum Op {").unwrap_or(0);
        let body = &src[start..];
        let body = &body[..body.find("\n}\n").unwrap_or(body.len())];
        body.lines()
            .filter_map(|l| {
                let name = l.strip_prefix("    ")?;
                let end = name.find(|c: char| !c.is_ascii_alphanumeric())?;
                (name.starts_with(|c: char| c.is_ascii_uppercase()))
                    .then(|| name[..end].to_string())
            })
            .collect()
    }

    #[test]
    fn every_op_that_computes_takes_its_meaning_from_ops() {
        let src = include_str!("exec.rs");
        let start = src.find("fn run_block(").unwrap_or(0);
        let end = src.find("\n#[cfg(test)]").unwrap_or(src.len());
        let body = &src[start..end];
        let arm_start = "                Op::";
        let mut arms = std::collections::HashMap::new();
        let mut name = String::new();
        for l in body.lines() {
            if let Some(rest) = l.strip_prefix(arm_start) {
                let n = rest
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(rest.len());
                name = rest[..n].to_string();
            }
            if !name.is_empty() {
                arms.entry(name.clone())
                    .or_insert_with(String::new)
                    .push_str(l);
            }
        }
        let _typed: [fn(&Op) -> bool; 2] = [plumbing, not_an_op];
        let (plumbing, fail) = (named("plumbing"), named("not_an_op"));
        assert_eq!((plumbing.len(), fail.len()), (34, 1), "read the matches");
        let variants = variants();
        assert!(variants.len() > 30, "found the Op enum: {variants:?}");
        for v in &variants {
            if plumbing.contains(v) || fail.contains(v) {
                continue;
            }
            let arm = arms.get(v).map_or("", String::as_str);
            assert!(
                arm.contains("ops::"),
                "Op::{v} computes without `ops`: {arm}"
            );
        }
        for word in [
            "checked_",
            "wrapping_",
            "parse",
            "to_string",
            " as u8",
            "format!(\"{",
        ] {
            assert!(
                !body.contains(word),
                "exec.rs writes an operation itself: `{word}`"
            );
        }
    }
}
