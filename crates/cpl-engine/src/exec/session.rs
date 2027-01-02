//! Engine runs as contract 7's sessions: a machine per run, driven by the loop over its blocks,
//! which stops between two steps when its steps run out or a cancel waits.
use super::*;
use crate::Stop;
use cpl_ir::ir::Func;
use cpl_ir::ops::InputMark;
use cpl_ir::prog::CTy;
use cpl_ir::run::{Io, Limits, RunInput, Storage, Value, WrittenMark};
use cpl_ir::session::{data, Called, Checkpoint, Foreign, Ran, Session};

/// The byte ranges read and written by one invocation of the multitest body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseSpan {
    pub input: std::ops::Range<usize>,
    pub output: std::ops::Range<usize>,
    pub complete: bool,
}

#[derive(Default)]
pub struct RunSpans {
    pub cases: Vec<CaseSpan>,
    /// UTF-8 stdout position, cumulative stderr end, and owning case if tracked.
    pub debug: Vec<(usize, usize, Option<usize>)>,
}

#[derive(Default)]
pub(super) struct Cases {
    pub(super) function: Option<u32>,
    limit: usize,
    spans: RunSpans,
}

impl Cases {
    pub(super) fn debug(&mut self, output: usize, end: usize) {
        let writes = &mut self.spans.debug;
        if self.limit == 0 || writes.len() > self.limit {
            return;
        }
        let owner = self
            .spans
            .cases
            .last()
            .filter(|c| !c.complete)
            .map(|_| self.spans.cases.len() - 1);
        if let Some(last) = writes
            .last_mut()
            .filter(|(at, _, case)| *at == output && *case == owner)
        {
            last.1 = end;
        } else {
            writes.push((output, end, owner));
        }
    }

    pub(super) fn enter(&mut self, f: u32, input: usize, output: usize) {
        if self.function == Some(f) && self.spans.cases.len() < self.limit {
            self.spans.cases.push(CaseSpan {
                input: input..input,
                output: output..output,
                complete: false,
            });
        }
    }

    pub(super) fn finish(&mut self, input: usize, output: usize, complete: bool) {
        if let Some(span) = self.spans.cases.last_mut().filter(|s| !s.complete) {
            span.input.end = input;
            span.output.end = output;
            span.complete = complete;
        }
    }
}

/// How far a run has got.
#[derive(Clone)]
enum State {
    /// `main` is not entered yet.
    Ready,
    Running,
    /// It ended, in its trap if it trapped.
    Ended(Option<Trap>),
}

/// How the loop over blocks stopped short of a trap.
enum Halt {
    /// The blocks it was to run ended.
    Done,
    Paused,
    Cancelled,
}

/// One engine run.
pub struct Run<'a> {
    m: M<'a>,
    funcs: &'a [Func<CTy>],
    state: State,
    /// Steps run, calls aside.
    steps: u64,
}

fn start(c: &Code, input: Option<RunInput>, calls: Calls) -> M<'_> {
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
            elem: 0,
            len: 0,
            packed: None,
            words: Arc::default(),
        }],
        free: Vec::new(),
        frames: Vec::new(),
        acts: Vec::new(),
        out: Written::to(out),
        input: io.input(),
        cases: Cases::default(),
        rand: ops::RAND_SEED,
        at: 0,
        texts: vec![0; c.texts.len()],
        scratch: Vec::new(),
        steps: 0,
        room: (c.stack).with(limits),
        memory: i64::try_from(limits.memory).unwrap_or(i64::MAX),
        closed,
        read: false,
        calls,
        cancel: Cancel::default(),
    }
}

impl<'a> Run<'a> {
    /// Opt in before stepping a forward-only run with fixed input.
    pub fn track_cases(&mut self, limit: usize) {
        self.m.cases.function = self
            .funcs
            .iter()
            .position(|f| f.key == cpl_ir::ir::FuncKey::Case)
            .map(|i| i as u32);
        self.m.cases.limit = limit;
    }

    /// A trap, cancellation or limit can stop the last body before it returns.
    pub fn take_spans(&mut self) -> RunSpans {
        self.m
            .cases
            .finish(self.m.input.position(), self.m.out.text.len(), false);
        let mut spans = std::mem::take(&mut self.m.cases.spans);
        // Never present a partial ordering as the full log.
        if spans.debug.len() > self.m.cases.limit {
            spans.debug.clear();
        }
        spans
    }

    /// Set the random stream of a fresh stress run before entering main.
    pub(crate) fn seed(&mut self, seed: u64) {
        self.m.rand = seed;
    }

    /// Set the recording budget before stepping the session.
    pub fn limit_events(&mut self, events: usize, bytes: usize) {
        self.m.out.limit_events(events, bytes);
    }

    /// Whether any event exceeded the recording budget.
    pub fn events_truncated(&self) -> bool {
        self.m.out.events_truncated()
    }

    pub(crate) fn new(
        c: &'a Code,
        funcs: &'a [Func<CTy>],
        input: Option<RunInput>,
        calls: Calls,
    ) -> Run<'a> {
        let m = start(c, input, calls);
        let state = match crate::verify::code(c) {
            Ok(()) => State::Ready,
            Err(rule) => State::Ended(Some(Fault::Internal(rule).into())),
        };
        Run {
            m,
            funcs,
            state,
            steps: 0,
        }
    }
    /// Runs on with the steps the machine has left: `main` entered first if it is not yet.
    fn go(&mut self) -> Ran {
        if let State::Ready = self.state {
            self.state = State::Running;
            let (main, fp) = (self.m.c.main, self.m.c.globals as usize);
            if let Err(t) = self.m.enter_host(main, fp) {
                return self.end(Err(t));
            }
        }
        match self.m.resume(0) {
            Ok(Halt::Done) => self.end(Ok(())),
            Ok(Halt::Paused) => Ran::Paused,
            Ok(Halt::Cancelled) => Ran::Cancelled,
            Err(t) => self.end(Err(t)),
        }
    }
    fn end(&mut self, r: R<()>) -> Ran {
        self.state = State::Ended(r.err().map(|t| self.m.trapped(t)));
        Ran::Ended
    }
    /// Lays the arguments of fn `f` out in a frame at `top`, its params' layouts back.
    fn pass(&mut self, f: usize, top: usize, args: &[Value]) -> Result<Vec<Lay>, Called> {
        let (c, func) = (self.m.c, &self.funcs[f]);
        let fc = &c.funcs[f];
        if args.len() != fc.params.len() || func.params.len() != fc.params.len() {
            return Err(Called::Refused(
                "arguments of another number than the fn's params",
            ));
        }
        let end = top + fc.frame as usize;
        if self.m.stack.len() < end {
            self.m.stack.resize(end, 0);
        }
        for &(at, lay) in &fc.drops {
            let (a, n) = (top + at as usize, self.m.size(lay));
            self.m.stack[a..a + n].fill(0);
        }
        let mut lays = Vec::with_capacity(args.len());
        for ((v, &(at, _)), &(local, _)) in args.iter().zip(&fc.params).zip(&func.params) {
            let lay = c
                .lays
                .get(&func.locals[local])
                .ok_or(Called::Refused(UNLAID))?;
            self.m
                .import(lay, v, top + at as usize)
                .map_err(Called::Refused)?;
            lays.push(lay);
        }
        Ok(lays)
    }
    /// The machine as it was before a call the cancel stopped: each frame the call made
    /// ends as if it returned.
    fn drop_call(&mut self, base: usize) -> R<()> {
        while self.m.acts.len() > base {
            let Some(a) = self.m.acts.pop() else { break };
            self.m.at = a.outside;
            match a.then {
                Then::Host | Then::Body => _ = self.m.leave_fn(Flow::Normal)?,
                Then::Region { was } => self.m.cur = was,
            }
        }
        Ok(())
    }
}

const UNLAID: &str = "a param of a type the engine laid out no layout for";

impl Session for Run<'_> {
    fn step(&mut self, steps: u64) -> Ran {
        if let State::Ended(_) = self.state {
            return Ran::Ended;
        }
        if steps == 0 {
            return Ran::Paused;
        }
        self.m.steps = steps;
        let ran = self.go();
        self.steps += steps - self.m.steps;
        self.m.steps = 0;
        ran
    }
    fn steps(&self) -> u64 {
        self.steps
    }
    fn snapshot(&self) -> Checkpoint {
        let m = &self.m;
        Checkpoint::new(
            m.c.prepared,
            Saved {
                cur: m.cur,
                trail: m.trail.clone(),
                stack: m.stack.clone(),
                heap: m.heap.clone(),
                free: m.free.clone(),
                frames: m.frames.clone(),
                acts: m.acts.clone(),
                out: m.out.saved(),
                input: m.input.saved(),
                rand: m.rand,
                at: m.at,
                texts: m.texts.clone(),
                room: m.room.clone(),
                read: m.read,
                state: self.state.clone(),
                steps: self.steps,
            },
        )
    }
    fn restore(&mut self, c: &Checkpoint) -> Result<(), Foreign> {
        let s: &Saved = c.of(self.m.c.prepared)?;
        let m = &mut self.m;
        m.cur = s.cur;
        m.trail.clone_from(&s.trail);
        m.stack.clone_from(&s.stack);
        m.heap.clone_from(&s.heap);
        m.free.clone_from(&s.free);
        m.frames.clone_from(&s.frames);
        m.acts.clone_from(&s.acts);
        m.out.back_to(&s.out);
        m.input.back_to(s.input);
        m.rand = s.rand;
        m.at = s.at;
        m.texts.clone_from(&s.texts);
        m.room.clone_from(&s.room);
        m.read = s.read;
        self.state = s.state.clone();
        self.steps = s.steps;
        Ok(())
    }
    fn cancel(&self) -> Cancel {
        self.m.cancel.clone()
    }
    fn call(&mut self, f: usize, args: &[Value]) -> Result<Value, Called> {
        if let State::Ended(Some(_)) = self.state {
            return Err(Called::Refused("the run ended in a trap"));
        }
        let c = self.m.c;
        let (Some(fc), Some(func)) = (c.funcs.get(f), self.funcs.get(f)) else {
            return Err(Called::Refused("no fn of the program"));
        };
        if !data(&func.ret) {
            return Err(Called::Refused(NOT_DATA));
        }
        let ret = c.lays.get(&func.ret).ok_or(Called::Refused(UNLAID))?;
        let top = self.m.frames.last().map_or(c.globals as usize, |fr| fr.end);
        let lays = self.pass(f, top, args)?;
        let base = self.m.acts.len();
        let left = std::mem::replace(&mut self.m.steps, u64::MAX);
        let ran = (self.m.enter_host(f as u32, top)).and_then(|()| self.m.resume(base));
        self.m.steps = left;
        match ran {
            Ok(Halt::Done) => {
                let v = self.m.export(ret, top);
                self.m.release(ret, Loc::stack(top));
                for ((&(at, _), &lent), lay) in fc.params.iter().zip(&fc.lent).zip(lays) {
                    if lent {
                        self.m.release(lay, Loc::stack(top + at as usize));
                    }
                }
                Ok(v)
            }
            Ok(Halt::Cancelled | Halt::Paused) => match self.drop_call(base) {
                Ok(()) => Err(Called::Cancelled),
                Err(t) => Err(self.trap_in_call(t)),
            },
            Err(t) => Err(self.trap_in_call(t)),
        }
    }
    fn outcome(self: Box<Self>) -> Outcome {
        let trap = match self.state {
            State::Ended(trap) => trap,
            State::Ready | State::Running => None,
        };
        self.m.outcome(trap)
    }
}

impl Run<'_> {
    /// A trap in a call ends the run in it.
    fn trap_in_call(&mut self, t: Trap) -> Called {
        let t = self.m.trapped(t);
        self.state = State::Ended(Some(t.clone()));
        Called::Trap(t)
    }
}

/// An engine run's whole state but its sinks: the run log and the output already handed out
/// are not taken back.
struct Saved {
    cur: usize,
    trail: Vec<(u32, usize, usize, u32)>,
    stack: Vec<u64>,
    heap: Vec<Obj>,
    free: Vec<u32>,
    frames: Vec<Frame>,
    acts: Vec<Act>,
    out: WrittenMark,
    input: InputMark,
    rand: u64,
    at: u32,
    texts: Vec<u32>,
    room: Stack,
    read: bool,
    state: State,
    steps: u64,
}

impl M<'_> {
    /// Fn `f`'s frame at `fp`, its parameters in place, entered from outside the program.
    fn enter_host(&mut self, f: u32, fp: usize) -> R<()> {
        self.enter_fn(f, 0, fp, None)?;
        if let Some(a) = self.acts.last_mut() {
            a.then = Then::Host;
        }
        Ok(())
    }
    /// Runs the blocks above the first `base`, and every call they make, until they end or
    /// the run stops between two steps: one loop over `acts`, so a CP call costs the host
    /// stack nothing and R0601 (`Stack::enter`) is what runs out.
    fn resume(&mut self, base: usize) -> R<Halt> {
        while self.acts.len() > base {
            if self.steps == 0 {
                return Ok(Halt::Paused);
            }
            if self.cancel.take() {
                return Ok(Halt::Cancelled);
            }
            let i = self.acts.len() - 1;
            let Act { b, mut pc, fr, .. } = self.acts[i];
            let ran = self.run_block(b, fr, &mut pc);
            self.acts[i].pc = pc;
            let mut flow = match ran {
                Ok(Some(flow)) => flow,
                Ok(None) => continue,
                Err(t) => return Err(self.unwind(t)),
            };
            loop {
                match self.finish(flow) {
                    Ok(Some(up)) => flow = up,
                    Ok(None) => break,
                    Err(t) => return Err(self.unwind(t)),
                }
            }
        }
        Ok(Halt::Done)
    }
    /// The trap as the run reports it: the site it stopped at and the calls it left.
    fn trapped(&self, t: Trap) -> Trap {
        Trap {
            origin: self.trail_origins().first().copied().unwrap_or(0),
            calls: self.call_stack(),
            ..t
        }
    }
    /// Lays `v` out as a value of layout `lay` at `to`, its storages made on the heap.
    fn import(&mut self, lay: Lay, v: &Value, to: usize) -> Result<(), &'static str> {
        let n = self.size(lay);
        if v.words.len() != n {
            return Err("an argument of another size than its param");
        }
        let mut words = v.words.clone();
        let mut made = vec![0; v.storages.len()];
        self.adopt(lay, &mut words, v, &mut made)?;
        self.stack[to..to + n].copy_from_slice(&words);
        Ok(())
    }
    /// `words`, a value of layout `lay`, with each handle naming one of `v`'s storages made
    /// a heap object: each made once (`made`), however many handles name it.
    fn adopt(
        &mut self,
        lay: Lay,
        words: &mut [u64],
        v: &Value,
        made: &mut [u32],
    ) -> Result<(), &'static str> {
        let c = self.c;
        if !data(&c.lays.ty[lay as usize]) {
            return Err(NOT_DATA);
        }
        match &c.lays.shape[lay as usize] {
            Shape::Zero | Shape::Word => {}
            Shape::Struct(fs) => {
                for &(at, f) in fs {
                    self.adopt(f, &mut words[at as usize..], v, made)?;
                }
            }
            Shape::Union(ls) => {
                let m = ls.get(words[0] as usize).ok_or("a tag no member has")?;
                self.adopt(*m, &mut words[1..], v, made)?;
            }
            Shape::Handle => {
                let Some(i) = (words[0] as usize).checked_sub(1) else {
                    return Err("a storage handle naming none");
                };
                let s = v.storages.get(i).ok_or("a handle naming no storage")?;
                match made[i] {
                    0 => {}
                    u32::MAX => return Err("a storage that holds itself"),
                    h => {
                        let temp = self.stack.len();
                        self.stack.push(u64::from(h));
                        self.retain(lay, Loc::stack(temp));
                        words[0] = self.stack.pop().unwrap();
                        return Ok(());
                    }
                }
                let CTy::Raw(elem) = &c.lays.ty[lay as usize] else {
                    return Err("a handle of a type that is not storage");
                };
                let el = c.lays.get(elem).ok_or(UNLAID)?;
                let (len, stride) = (s.len as usize, self.size(el));
                if s.cells.len() != len * stride {
                    return Err("a storage whose cells are not its length");
                }
                made[i] = u32::MAX;
                let mut cells = s.cells.clone();
                for k in 0..len {
                    self.adopt(el, &mut cells[k * stride..], v, made)?;
                }
                if let Some(pack) = self.packing(el) {
                    let mut packed = pack.filled(len, 0);
                    for (i, value) in cells.into_iter().enumerate() {
                        pack.store(&mut packed, i, value as i64);
                    }
                    cells = packed;
                }
                let h = self.alloc(el, len, cells);
                made[i] = h;
                words[0] = u64::from(h);
            }
        }
        Ok(())
    }
    /// The value of layout `lay` at `at` on the stack, as a value outside the run: each
    /// handle its own storage, as a value outside a run shares none.
    fn export(&self, lay: Lay, at: usize) -> Value {
        let mut words = self.stack[at..at + self.size(lay)].to_vec();
        let mut storages = Vec::new();
        self.lift(lay, &mut words, &mut storages);
        Value { words, storages }
    }
    fn lift(&self, lay: Lay, words: &mut [u64], out: &mut Vec<Storage>) {
        match &self.c.lays.shape[lay as usize] {
            Shape::Zero | Shape::Word => {}
            Shape::Struct(fs) => {
                for &(at, f) in fs {
                    self.lift(f, &mut words[at as usize..], out);
                }
            }
            Shape::Union(ls) => {
                if let Some(&m) = ls.get(words[0] as usize) {
                    self.lift(m, &mut words[1..], out);
                }
            }
            Shape::Handle if words[0] == 0 => {}
            Shape::Handle => {
                let o = &self.heap[words[0] as usize];
                let (elem, len, stride) = (o.elem, o.len, self.size(o.elem));
                let mut cells = if o.packed.is_some() {
                    (0..len).map(|i| o.word(i)).collect()
                } else {
                    o.words[..len * stride].to_vec()
                };
                out.push(Storage {
                    len: len as u64,
                    cells: Vec::new(),
                });
                let i = out.len();
                for k in 0..len {
                    self.lift(elem, &mut cells[k * stride..], out);
                }
                out[i - 1].cells = cells;
                words[0] = i as u64;
            }
        }
    }
}

const NOT_DATA: &str = "a value that is not data: a reference, fn, view or range";

/// Runs the program, then releases its globals and its kept text constants if it ended: what
/// it did, and how many storage objects are still held. Ownership releases every value it
/// makes, so that is 0.
pub(crate) fn run_held(mut run: Run<'_>) -> (Outcome, usize) {
    run.run();
    if let State::Ended(None) = run.state {
        let c = run.m.c;
        let m = &mut run.m;
        for (&at, &lay) in c.global_at.iter().zip(&c.global_lays) {
            m.release(lay, Loc::stack(at as usize));
        }
        let texts: Vec<u32> = m.texts.iter().copied().filter(|&h| h != 0).collect();
        m.dec(texts);
    }
    let held = run.m.heap.len() - 1 - run.m.free.len();
    (Box::new(run).outcome(), held)
}

/// Runs the program with no input for at most `steps` steps: the words global `g` holds when
/// it ends. A read of input stops it.
pub(crate) fn eval(c: &Code, gs: &[usize], steps: u64) -> Result<Vec<Vec<u64>>, Stop> {
    let mut run = Run::new(c, &[], None, Calls::OFF);
    // A run stops after its last step, and a program may end on its `steps`th.
    match run.step(steps.saturating_add(1)) {
        Ran::Ended => {}
        Ran::Paused | Ran::Cancelled | Ran::TooDeep => return Err(Stop::Budget),
    }
    match run.state {
        State::Ended(None) => Ok((gs.iter())
            .map(|&g| {
                let at = c.global_at[g] as usize;
                let end = (c.global_at.get(g + 1)).map_or(c.globals as usize, |&e| e as usize);
                run.m.stack[at..end].to_vec()
            })
            .collect()),
        State::Ended(Some(_)) if run.m.read => Err(Stop::Input),
        State::Ended(Some(t)) => Err(Stop::Trap(t)),
        State::Ready | State::Running => Err(Stop::Budget),
    }
}

impl M<'_> {
    /// Hands region `rg` the item at stack word `s` and runs its body: an owned item replaces,
    /// and releases, the one its variable held; a lent one is only read (R05.9.2).
    pub(super) fn hand(&mut self, rg: RegionAt, s: usize, lay: Lay, owned: bool) {
        let v = self.frames[rg.fr].fp + rg.var as usize;
        if owned {
            self.release(lay, Loc::stack(v));
        }
        let n = self.size(lay);
        self.stack.copy_within(s..s + n, v);
        let was = std::mem::replace(&mut self.cur, rg.fr);
        self.push(rg.body, rg.fr, Then::Region { was });
    }
}
